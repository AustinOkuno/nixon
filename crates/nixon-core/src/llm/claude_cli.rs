//! Claude Code CLI backend: `claude -p` in headless mode on the user's own subscription.
//!
//! The process is spawned in `prepare` (at hotkey-down) and receives the user message on
//! stdin in `finish`, which hides the CLI's start-up time behind the user's speech.

use std::io::{Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::time::Duration;

use serde::Deserialize;
use wait_timeout::ChildExt;

use super::{Llm, Prepared};
use crate::{Error, Result};

pub struct ClaudeCli {
    pub bin: String,
    pub model: String,
}

impl ClaudeCli {
    /// Arguments for a fast, tool-less, stateless call. Public for tests and docs.
    pub fn args(&self, system: &str) -> Vec<String> {
        let mut a: Vec<String> = vec![
            "-p".into(),
            "--output-format".into(),
            "json".into(),
            "--tools".into(),
            String::new(),
            "--no-session-persistence".into(),
            "--disable-slash-commands".into(),
            "--strict-mcp-config".into(),
            // Skip project/user settings (hooks, CLAUDE.md permissions) for speed and isolation.
            "--setting-sources".into(),
            String::new(),
            "--system-prompt".into(),
            system.into(),
        ];
        if !self.model.trim().is_empty() {
            a.push("--model".into());
            a.push(self.model.clone());
        }
        a
    }
}

impl Llm for ClaudeCli {
    fn prepare(&self, system: &str) -> Result<Box<dyn Prepared>> {
        let (program, prefix) = resolve_program(&self.bin);
        let mut cmd = Command::new(program);
        cmd.args(prefix)
            .args(self.args(system))
            // Run from the temp dir so no project CLAUDE.md is picked up.
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| {
            Error::Llm(format!(
                "could not start `{}` (is Claude Code installed and on PATH?): {e}",
                self.bin
            ))
        })?;
        let stdin = child.stdin.take();
        Ok(Box::new(PreparedClaude { child, stdin }))
    }
}

/// Find how to launch the CLI. On Windows an npm install only provides `claude.cmd`, which
/// `Command` can't run directly and which mangles multi-line arguments through cmd.exe, so we
/// run its `cli.js` with node instead. The native installer's `claude.exe` is preferred.
pub fn resolve_program(bin: &str) -> (std::path::PathBuf, Vec<String>) {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<std::path::PathBuf> = std::env::split_paths(&path).collect();
    let mut extra = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        extra.push(std::path::PathBuf::from(home).join(".local").join("bin"));
    }
    resolve_with(bin, cfg!(windows), &dirs, &extra, &|p| p.is_file())
}

pub fn resolve_with(
    bin: &str,
    windows: bool,
    path_dirs: &[std::path::PathBuf],
    extra_dirs: &[std::path::PathBuf],
    exists: &dyn Fn(&std::path::Path) -> bool,
) -> (std::path::PathBuf, Vec<String>) {
    use std::path::PathBuf;
    let plain = || (PathBuf::from(bin), Vec::new());
    let has_dir = bin.contains('/') || bin.contains('\\');
    if !windows || std::path::Path::new(bin).extension().is_some() && !bin.ends_with(".cmd") {
        return plain();
    }
    let candidates: Vec<PathBuf> = if has_dir {
        vec![PathBuf::from(bin)]
    } else {
        path_dirs
            .iter()
            .chain(extra_dirs)
            .map(|d| d.join(bin))
            .collect()
    };
    for c in &candidates {
        let base = c.with_extension("");
        let exe = base.with_extension("exe");
        if exists(&exe) {
            return (exe, Vec::new());
        }
        let cmd = base.with_extension("cmd");
        if exists(&cmd) {
            let dir = cmd.parent().map(PathBuf::from).unwrap_or_default();
            for js in ["cli.js", "cli.mjs"] {
                let script = dir
                    .join("node_modules")
                    .join("@anthropic-ai")
                    .join("claude-code")
                    .join(js);
                if exists(&script) {
                    return (
                        PathBuf::from("node"),
                        vec![script.to_string_lossy().into_owned()],
                    );
                }
            }
        }
    }
    plain()
}

struct PreparedClaude {
    child: Child,
    stdin: Option<ChildStdin>,
}

impl Drop for PreparedClaude {
    fn drop(&mut self) {
        // Unused or timed-out calls must not leave processes behind.
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

impl Prepared for PreparedClaude {
    fn finish(mut self: Box<Self>, user: &str, timeout: Duration) -> Result<String> {
        if let Some(mut stdin) = self.stdin.take() {
            stdin.write_all(user.as_bytes())?;
            // Dropping stdin closes it, which tells `claude -p` the prompt is complete.
        }
        let mut stdout = self.child.stdout.take().expect("stdout piped");
        let reader = std::thread::spawn(move || {
            let mut s = String::new();
            let _ = stdout.read_to_string(&mut s);
            s
        });
        match self.child.wait_timeout(timeout)? {
            None => return Err(Error::Timeout(timeout.as_millis() as u64)),
            Some(_status) => {}
        }
        let out = reader.join().unwrap_or_default();
        let mut err = String::new();
        if let Some(mut e) = self.child.stderr.take() {
            let _ = e.read_to_string(&mut err);
        }
        parse_output(&out).map_err(|e| {
            if err.trim().is_empty() {
                e
            } else {
                Error::Llm(format!("{e}; stderr: {}", err.trim()))
            }
        })
    }
}

#[derive(Deserialize)]
struct CliResult {
    #[serde(default)]
    result: String,
    #[serde(default)]
    is_error: bool,
}

/// Parse `claude -p --output-format json` output.
pub fn parse_output(stdout: &str) -> Result<String> {
    // The JSON object is the last non-empty line (warnings may precede it).
    let line = stdout
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))
        .unwrap_or("");
    let r: CliResult = serde_json::from_str(line.trim()).map_err(|e| {
        Error::Llm(format!(
            "unexpected claude output ({e}): {}",
            truncate(stdout, 200)
        ))
    })?;
    if r.is_error {
        return Err(Error::Llm(r.result));
    }
    Ok(r.result)
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_success() {
        let out = r#"{"type":"result","is_error":false,"result":"Meet at 3pm."}"#;
        assert_eq!(parse_output(out).unwrap(), "Meet at 3pm.");
    }

    #[test]
    fn parses_error() {
        let out = r#"{"type":"result","is_error":true,"result":"Not logged in"}"#;
        assert!(matches!(parse_output(out), Err(Error::Llm(m)) if m.contains("Not logged in")));
    }

    #[test]
    fn garbage_is_error() {
        assert!(parse_output("Segmentation fault").is_err());
    }

    #[test]
    fn args_are_toolless_and_stateless() {
        let c = ClaudeCli {
            bin: "claude".into(),
            model: "haiku".into(),
        };
        let a = c.args("SYS");
        let i = a.iter().position(|x| x == "--tools").unwrap();
        assert_eq!(a[i + 1], "");
        assert!(a.contains(&"--no-session-persistence".to_string()));
        assert!(a.ends_with(&["--model".to_string(), "haiku".to_string()]));
    }

    #[test]
    fn windows_resolution() {
        use std::path::{Path, PathBuf};
        let npm = PathBuf::from("C:/npm");
        let js = npm
            .join("node_modules")
            .join("@anthropic-ai")
            .join("claude-code")
            .join("cli.js");
        let files = [npm.join("claude.cmd"), js.clone()];
        let exists = |p: &Path| files.iter().any(|f| f == p);
        let (prog, pre) = resolve_with("claude", true, std::slice::from_ref(&npm), &[], &exists);
        assert_eq!(prog, PathBuf::from("node"));
        assert_eq!(pre, vec![js.to_string_lossy().into_owned()]);

        let native = PathBuf::from("C:/u/.local/bin");
        let files2 = [native.join("claude.exe")];
        let exists2 = |p: &Path| files2.iter().any(|f| f == p);
        let (prog, pre) = resolve_with(
            "claude",
            true,
            std::slice::from_ref(&npm),
            std::slice::from_ref(&native),
            &exists2,
        );
        assert_eq!(prog, native.join("claude.exe"));
        assert!(pre.is_empty());

        // Non-Windows: untouched.
        assert_eq!(
            resolve_with("claude", false, &[npm], &[], &exists).0,
            PathBuf::from("claude")
        );
    }

    #[test]
    fn missing_binary_is_clear_error() {
        let c = ClaudeCli {
            bin: "definitely-not-claude-xyz".into(),
            model: String::new(),
        };
        let e = c.prepare("x").err().unwrap();
        assert!(e.to_string().contains("Claude Code"));
    }

    /// Fake CLI: a shell script that echoes a JSON result containing its stdin.
    #[cfg(unix)]
    #[test]
    fn end_to_end_with_fake_cli() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("claude");
        std::fs::write(
            &bin,
            "#!/bin/sh\nin=$(cat)\nprintf '{\"is_error\":false,\"result\":\"%s!\"}\\n' \"$in\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let c = ClaudeCli {
            bin: bin.to_string_lossy().into(),
            model: String::new(),
        };
        let out = c.complete("sys", "hello", Duration::from_secs(5)).unwrap();
        assert_eq!(out, "hello!");
    }

    #[cfg(unix)]
    #[test]
    fn times_out_and_kills() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("claude");
        std::fs::write(&bin, "#!/bin/sh\nsleep 5\n").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let c = ClaudeCli {
            bin: bin.to_string_lossy().into(),
            model: String::new(),
        };
        let t = std::time::Instant::now();
        let r = c.complete("sys", "hello", Duration::from_millis(200));
        assert!(matches!(r, Err(Error::Timeout(_))));
        assert!(t.elapsed() < Duration::from_secs(3));
    }
}
