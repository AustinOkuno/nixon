//! Tauri commands: the IPC contract in docs/ARCHITECTURE.md.
//!
//! Anything that can block (process spawns, sleeps, key injection, LLM calls) is an
//! `async` command that moves the work to a blocking thread, so the UI thread never waits.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nixon_core::cleanup::{prompt, CleanupRequest};
use nixon_core::context::AppCategory;
use nixon_core::dictionary::DictEntry;
use nixon_core::settings::Settings;
use nixon_core::snippets::Snippet;
use nixon_core::stats::{self, Stats};
use nixon_core::store::HistoryEntry;
use nixon_core::styles::Tone;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;

use crate::events::{self, ModelProgress};
use crate::state::AppState;
use crate::{audio_capture, controller, engine, field_text, hotkeys, insert, windows};

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)
}

// ---- settings -------------------------------------------------------------------------

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> Settings {
    state.settings()
}

#[tauri::command]
pub fn save_settings(app: AppHandle, state: State<AppState>, settings: Settings) -> CmdResult<()> {
    state
        .store
        .lock()
        .unwrap()
        .save_settings(&settings)
        .map_err(err)?;
    let old = std::mem::replace(&mut *state.settings.write().unwrap(), settings.clone());
    state.rebuild_engine();
    state.warm_up_field_reader();
    if old.launch_at_login != settings.launch_at_login {
        let al = app.autolaunch();
        let r = if settings.launch_at_login {
            al.enable()
        } else {
            al.disable()
        };
        if let Err(e) = r {
            log::error!("autostart: {e}");
        }
    }
    windows::reposition_pill(&app, settings.pill_position);
    let _ = app.emit(events::SETTINGS_CHANGED, &settings);
    Ok(())
}

// ---- history --------------------------------------------------------------------------

#[tauri::command]
pub fn list_history(
    state: State<AppState>,
    query: Option<String>,
    limit: u32,
    offset: u32,
) -> CmdResult<Vec<HistoryEntry>> {
    let q = query.as_deref().map(str::trim).filter(|q| !q.is_empty());
    state
        .store
        .lock()
        .unwrap()
        .list_history(q, limit, offset)
        .map_err(err)
}

#[tauri::command]
pub fn delete_history(app: AppHandle, state: State<AppState>, id: i64) -> CmdResult<()> {
    state
        .store
        .lock()
        .unwrap()
        .delete_history(id)
        .map_err(err)?;
    let _ = app.emit(events::HISTORY_CHANGED, ());
    Ok(())
}

#[tauri::command]
pub fn clear_history(app: AppHandle, state: State<AppState>) -> CmdResult<()> {
    state.store.lock().unwrap().clear_history().map_err(err)?;
    let _ = app.emit(events::HISTORY_CHANGED, ());
    Ok(())
}

/// The user edited the cleaned text of a dictation: save it and learn vocabulary from the diff.
#[tauri::command]
pub fn update_history(
    app: AppHandle,
    state: State<AppState>,
    id: i64,
    cleaned: String,
) -> CmdResult<()> {
    let learned = {
        let store = state.store.lock().unwrap();
        let old = store
            .get_history(id)
            .map_err(err)?
            .ok_or_else(|| format!("history entry {id} not found"))?;
        if !store.update_history_cleaned(id, &cleaned).map_err(err)? {
            return Err(format!("history entry {id} not found"));
        }
        let mut learned = 0;
        for c in nixon_core::learn::corrections(&old.cleaned, &cleaned) {
            match store.add_learned_word(&c.corrected, &c.heard) {
                Ok(_) => learned += 1,
                Err(e) => log::error!("learning {:?}: {e}", c.corrected),
            }
        }
        learned
    };
    if learned > 0 {
        state.rebuild_engine();
    }
    let _ = app.emit(events::HISTORY_CHANGED, ());
    Ok(())
}

#[tauri::command]
pub fn copy_text(text: String) -> CmdResult<()> {
    arboard::Clipboard::new()
        .and_then(|mut c| c.set_text(text))
        .map_err(err)
}

/// Re-insert a history entry into the app that had focus before the main window.
#[tauri::command]
pub async fn reinsert(app: AppHandle, text: String) -> CmdResult<()> {
    windows::hide_main(&app);
    blocking(move || {
        // Give the window manager time to refocus the previous app.
        std::thread::sleep(Duration::from_millis(300));
        controller::insert_into_focused(&app, &text)
    })
    .await?
}

// ---- dictionary & snippets ------------------------------------------------------------

#[tauri::command]
pub fn list_dictionary(state: State<AppState>) -> CmdResult<Vec<DictEntry>> {
    state.store.lock().unwrap().list_dictionary().map_err(err)
}

#[tauri::command]
pub fn upsert_dictionary(state: State<AppState>, entry: DictEntry) -> CmdResult<i64> {
    let id = state
        .store
        .lock()
        .unwrap()
        .upsert_dictionary(&entry)
        .map_err(err)?;
    state.rebuild_engine();
    Ok(id)
}

#[tauri::command]
pub fn delete_dictionary(state: State<AppState>, id: i64) -> CmdResult<()> {
    state
        .store
        .lock()
        .unwrap()
        .delete_dictionary(id)
        .map_err(err)?;
    state.rebuild_engine();
    Ok(())
}

#[tauri::command]
pub fn list_snippets(state: State<AppState>) -> CmdResult<Vec<Snippet>> {
    state.store.lock().unwrap().list_snippets().map_err(err)
}

#[tauri::command]
pub fn upsert_snippet(state: State<AppState>, snippet: Snippet) -> CmdResult<i64> {
    let id = state
        .store
        .lock()
        .unwrap()
        .upsert_snippet(&snippet)
        .map_err(err)?;
    state.rebuild_engine();
    Ok(id)
}

#[tauri::command]
pub fn delete_snippet(state: State<AppState>, id: i64) -> CmdResult<()> {
    state
        .store
        .lock()
        .unwrap()
        .delete_snippet(id)
        .map_err(err)?;
    state.rebuild_engine();
    Ok(())
}

// ---- stats, devices, system -----------------------------------------------------------

#[tauri::command]
pub fn get_stats(state: State<AppState>) -> CmdResult<Stats> {
    let history = state
        .store
        .lock()
        .unwrap()
        .list_history(None, u32::MAX, 0)
        .map_err(err)?;
    let offset_min = chrono::Local::now().offset().local_minus_utc() / 60;
    let now_s = chrono::Utc::now().timestamp();
    Ok(stats::compute(
        &history,
        local_day(now_s, offset_min),
        offset_min,
    ))
}

/// Days since the Unix epoch in local time.
pub fn local_day(unix_secs: i64, utc_offset_minutes: i32) -> i64 {
    (unix_secs + utc_offset_minutes as i64 * 60).div_euclid(86_400)
}

#[tauri::command]
pub async fn list_microphones() -> CmdResult<Vec<String>> {
    blocking(audio_capture::list_microphones).await
}

#[derive(Debug, Serialize, PartialEq)]
pub struct ClaudeCliCheck {
    pub found: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct ModelCheck {
    pub name: String,
    pub present: bool,
    pub path: String,
}

#[derive(Debug, Serialize)]
pub struct SystemCheck {
    pub os: &'static str,
    pub session: &'static str,
    pub microphone_ok: bool,
    pub input_control_ok: bool,
    pub claude_cli: ClaudeCliCheck,
    pub model: ModelCheck,
    pub notes: Vec<String>,
}

#[tauri::command]
pub async fn system_check(app: AppHandle) -> CmdResult<SystemCheck> {
    blocking(move || {
        let st = app.state::<AppState>();
        let settings = st.settings();
        let session = hotkeys::current_session();
        let mut notes = st.notes.lock().unwrap().clone();
        if let Some(e) = st.hotkeys.error() {
            notes.push(e);
        }
        if session == "wayland" {
            notes.push(
                "Wayland session: global hotkeys and auto-paste only work in X11/XWayland apps. \
                 Bind a desktop shortcut to `nixon --toggle` to start/stop dictation, or log in \
                 with an X11 session (Cinnamon on Xorg)."
                    .into(),
            );
        }
        let path = engine::model_path(&st.paths.models, &settings);
        let microphone_ok = audio_capture::has_microphone();
        if settings.read_nearby_text || settings.learn_from_edits {
            notes.extend(field_text::system_note());
        }
        if !microphone_ok {
            notes.push("No microphone found.".into());
        }
        SystemCheck {
            os: if cfg!(windows) { "windows" } else { "linux" },
            session,
            microphone_ok,
            input_control_ok: session != "wayland" && insert::input_control_available(),
            claude_cli: claude_version(&settings.llm.claude_bin),
            model: ModelCheck {
                name: settings.stt.local_model.clone(),
                present: path.is_file(),
                path: path.to_string_lossy().into_owned(),
            },
            notes,
        }
    })
    .await
}

/// `<claude_bin> --version`, killed after 5 s.
fn claude_version(bin: &str) -> ClaudeCliCheck {
    let mut cmd = Command::new(bin);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let Ok(mut child) = cmd.spawn() else {
        return ClaudeCliCheck {
            found: false,
            version: None,
        };
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return ClaudeCliCheck {
                    found: true,
                    version: None,
                };
            }
        }
    }
    let out = child
        .wait_with_output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    ClaudeCliCheck {
        found: true,
        version: parse_version(&out),
    }
}

/// "2.1.3 (Claude Code)" → "2.1.3 (Claude Code)"; empty output → None.
pub fn parse_version(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

/// Fixed messy sample for the "Test" button in Settings → LLM.
pub const TEST_SAMPLE: &str =
    "um so i was thinking we could uh meet at 2 actually 3pm tomorrow and and go over the the roadmap";

/// Run the configured LLM cleanup on [`TEST_SAMPLE`]. Returns the result or the error text.
#[tauri::command]
pub async fn test_llm(app: AppHandle) -> CmdResult<String> {
    blocking(move || {
        let engine = app.state::<AppState>().engine();
        let req = CleanupRequest {
            raw: TEST_SAMPLE,
            category: AppCategory::Other,
            tone: Tone::Formal,
            dictionary: &engine.dictionary,
            developer_mode: false,
            nearby_text: None,
            language: &engine.settings.language,
        };
        let timeout = Duration::from_millis(engine.settings.llm.timeout_ms.max(200) * 2);
        match engine.llm.complete(
            &prompt::cleanup_system_prompt(&req),
            &prompt::cleanup_user_message(&req),
            timeout,
        ) {
            Ok(text) => text.trim().to_string(),
            Err(e) => format!("Error: {e}"),
        }
    })
    .await
}

/// Download a speech model. Resolves when the download finishes (or fails); progress arrives
/// as `model-progress` events meanwhile.
#[tauri::command]
pub async fn download_model(app: AppHandle, name: String) -> CmdResult<()> {
    let dir = app.state::<AppState>().paths.models.clone();
    blocking(move || {
        let mut last = Instant::now() - Duration::from_secs(1);
        let mut latest = (0, None);
        let r = nixon_core::stt::models::download(&name, &dir, |done, total| {
            latest = (done, total);
            if last.elapsed() >= Duration::from_millis(100) {
                last = Instant::now();
                let _ = app.emit(
                    events::MODEL_PROGRESS,
                    ModelProgress {
                        name: name.clone(),
                        downloaded: done,
                        total,
                        error: None,
                    },
                );
            }
        });
        let (event, result) = match r {
            Ok(path) => {
                let size = std::fs::metadata(&path)
                    .map(|m| m.len())
                    .unwrap_or(latest.0);
                app.state::<AppState>().rebuild_engine();
                (
                    ModelProgress {
                        name,
                        downloaded: size,
                        total: Some(size),
                        error: None,
                    },
                    Ok(()),
                )
            }
            Err(e) => (
                ModelProgress {
                    name,
                    downloaded: latest.0,
                    total: latest.1,
                    error: Some(e.to_string()),
                },
                Err(e.to_string()),
            ),
        };
        let _ = app.emit(events::MODEL_PROGRESS, event);
        result
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_day_handles_offsets() {
        assert_eq!(local_day(0, 0), 0);
        assert_eq!(local_day(86_399, 0), 0);
        assert_eq!(local_day(86_399, 60), 1, "UTC+1 crosses midnight");
        assert_eq!(local_day(3_600, -120), -1, "UTC-2 is still yesterday");
    }

    #[test]
    fn version_parsing() {
        assert_eq!(
            parse_version("\n2.1.3 (Claude Code)\n").as_deref(),
            Some("2.1.3 (Claude Code)")
        );
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn missing_claude_is_not_found() {
        let c = claude_version("definitely-not-claude-xyz");
        assert!(!c.found);
    }

    #[test]
    fn system_check_shape() {
        let s = SystemCheck {
            os: "linux",
            session: "x11",
            microphone_ok: true,
            input_control_ok: true,
            claude_cli: ClaudeCliCheck {
                found: true,
                version: Some("2.0".into()),
            },
            model: ModelCheck {
                name: "ggml-base.bin".into(),
                present: false,
                path: "/m/ggml-base.bin".into(),
            },
            notes: vec![],
        };
        let v = serde_json::to_value(s).unwrap();
        assert_eq!(v["claude_cli"]["version"], "2.0");
        assert_eq!(v["model"]["present"], false);
        assert_eq!(v["session"], "x11");
    }
}

/// The UI is recording a new hotkey: stop the global listener from starting dictation.
#[tauri::command]
pub fn set_hotkey_capture(state: State<AppState>, active: bool) {
    state.hotkeys.set_capturing(active);
}
