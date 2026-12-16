//! Put text into the focused app: clipboard + simulated paste, typing as the fallback.
//! Selection capture for command mode lives here too, since it uses the same primitives.
//!
//! The ordering (wait for the hotkey to be released, save clipboard, paste, wait, restore)
//! is written against [`InputBackend`] so it is unit-tested with a fake.

use std::sync::Arc;
use std::time::Duration;

use crate::hotkeys::Hotkeys;

const MODIFIER_WAIT: Duration = Duration::from_millis(800);
/// Time the target app gets to read the clipboard before we restore it.
const PASTE_SETTLE: Duration = Duration::from_millis(150);
const COPY_POLL: Duration = Duration::from_millis(20);
const COPY_TIMEOUT: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteCombo {
    /// Ctrl+V to paste, Ctrl+C to copy.
    CtrlV,
    /// Terminals: Ctrl+Shift+V / Ctrl+Shift+C (plain Ctrl+C would interrupt the running program).
    CtrlShiftV,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Pasted,
    Typed,
}

pub trait InputBackend {
    /// Block until the user lets go of all modifiers or `max` passes; returns those still held.
    fn wait_modifiers_released(&mut self, max: Duration) -> Vec<&'static str>;
    fn release_modifiers(&mut self, mods: &[&'static str]);
    fn get_clipboard(&mut self) -> Option<String>;
    fn set_clipboard(&mut self, text: &str) -> Result<(), String>;
    fn paste(&mut self, combo: PasteCombo) -> Result<(), String>;
    fn copy(&mut self, combo: PasteCombo) -> Result<(), String>;
    fn type_text(&mut self, text: &str) -> Result<(), String>;
    fn sleep(&mut self, d: Duration);
}

fn release_hotkey<B: InputBackend + ?Sized>(b: &mut B) {
    let still = b.wait_modifiers_released(MODIFIER_WAIT);
    if !still.is_empty() {
        // Otherwise our Ctrl+V becomes Ctrl+Win+V.
        b.release_modifiers(&still);
    }
}

pub fn insert_text<B: InputBackend + ?Sized>(
    b: &mut B,
    text: &str,
    combo: PasteCombo,
) -> Result<Method, String> {
    if text.is_empty() {
        return Ok(Method::Pasted);
    }
    release_hotkey(b);
    let saved = b.get_clipboard();
    let pasted = b.set_clipboard(text).and_then(|_| b.paste(combo));
    if pasted.is_ok() {
        b.sleep(PASTE_SETTLE);
    }
    if let Some(s) = &saved {
        if let Err(e) = b.set_clipboard(s) {
            log::warn!("restoring clipboard: {e}");
        }
    }
    match pasted {
        Ok(()) => Ok(Method::Pasted),
        Err(e) => {
            log::warn!("paste failed ({e}); typing instead");
            b.type_text(text).map(|_| Method::Typed)
        }
    }
}

/// Selected text for command mode: save clipboard → copy → read → restore.
/// (X11 PRIMARY is not used: it keeps stale text after the selection is gone.)
pub fn capture_selection<B: InputBackend + ?Sized>(b: &mut B, combo: PasteCombo) -> Option<String> {
    release_hotkey(b);
    let saved = b.get_clipboard();
    // Clear first so we can tell "nothing selected" from "selection equals old clipboard".
    b.set_clipboard("").ok()?;
    let copied = b.copy(combo);
    let mut got = None;
    if copied.is_ok() {
        let mut waited = Duration::ZERO;
        while waited < COPY_TIMEOUT {
            b.sleep(COPY_POLL);
            waited += COPY_POLL;
            if let Some(t) = b.get_clipboard().filter(|t| !t.is_empty()) {
                got = Some(t);
                break;
            }
        }
    }
    if let Some(s) = &saved {
        let _ = b.set_clipboard(s);
    }
    got
}

/// Which paste shortcut the focused app expects.
pub fn paste_combo(process: &str, title: &str) -> PasteCombo {
    if cfg!(windows) {
        const WIN_TERMINALS: &[&str] = &[
            "windowsterminal",
            "wt.exe",
            "cmd.exe",
            "powershell",
            "pwsh",
            "conhost",
            "wezterm",
            "alacritty",
        ];
        let p = process.to_lowercase();
        let p = p.rsplit(['\\', '/']).next().unwrap_or(&p);
        return if WIN_TERMINALS.iter().any(|t| p.starts_with(t)) {
            PasteCombo::CtrlShiftV
        } else {
            PasteCombo::CtrlV
        };
    }
    const TERMINALS: &[&str] = &[
        "gnome-terminal",
        "mate-terminal",
        "xfce4-terminal",
        "x-terminal-emulator",
        "konsole",
        "tilix",
        "terminator",
        "alacritty",
        "kitty",
        "wezterm",
        "xterm",
        "uxterm",
        "urxvt",
        "rxvt",
        "foot",
        "guake",
        "tilda",
        "sakura",
        "lxterminal",
        "qterminal",
        "terminology",
        "ghostty",
        "st-256color",
    ];
    let p = process.to_lowercase();
    let p = p.rsplit('/').next().unwrap_or(&p);
    let is_term = TERMINALS.iter().any(|t| p.starts_with(t))
        || p == "st"
        || (p.is_empty() && title.to_lowercase().contains("terminal"));
    if is_term {
        PasteCombo::CtrlShiftV
    } else {
        PasteCombo::CtrlV
    }
}

/// The real backend: arboard + enigo. Create one per insertion on a worker thread
/// (enigo connections are not `Send` on every platform).
pub struct SystemInput {
    hotkeys: Arc<Hotkeys>,
    clipboard: Option<arboard::Clipboard>,
    enigo: Option<enigo::Enigo>,
}

impl SystemInput {
    pub fn new(hotkeys: Arc<Hotkeys>) -> Self {
        let clipboard = arboard::Clipboard::new()
            .map_err(|e| log::warn!("clipboard unavailable: {e}"))
            .ok();
        let enigo = enigo::Enigo::new(&enigo::Settings::default())
            .map_err(|e| log::warn!("key injection unavailable: {e}"))
            .ok();
        Self {
            hotkeys,
            clipboard,
            enigo,
        }
    }

    fn keys(&mut self, mods: &[enigo::Key], key: enigo::Key) -> Result<(), String> {
        use enigo::{Direction, Keyboard};
        let e = self.enigo.as_mut().ok_or("key injection unavailable")?;
        let mut r = Ok(());
        for m in mods {
            r = r.and(e.key(*m, Direction::Press));
        }
        r = r.and(e.key(key, Direction::Click));
        for m in mods.iter().rev() {
            r = r.and(e.key(*m, Direction::Release));
        }
        r.map_err(|e| e.to_string())
    }
}

/// On X11 the clipboard only lives as long as its owner: when the last arboard `Clipboard`
/// is dropped, restored contents vanish unless a clipboard manager takes them. Keep one
/// instance for the life of the process.
static KEEPALIVE: std::sync::Mutex<Option<arboard::Clipboard>> = std::sync::Mutex::new(None);

pub fn keep_clipboard_alive() {
    match arboard::Clipboard::new() {
        Ok(c) => *KEEPALIVE.lock().unwrap() = Some(c),
        Err(e) => log::warn!("clipboard unavailable: {e}"),
    }
}

/// Whether key injection can work at all (for the system check).
pub fn input_control_available() -> bool {
    enigo::Enigo::new(&enigo::Settings::default()).is_ok()
}

fn letter(c: char) -> enigo::Key {
    #[cfg(windows)]
    {
        match c {
            'c' => enigo::Key::C,
            _ => enigo::Key::V,
        }
    }
    #[cfg(not(windows))]
    {
        enigo::Key::Unicode(c)
    }
}

fn modifier_key(name: &str) -> Option<enigo::Key> {
    Some(match name {
        "Ctrl" => enigo::Key::Control,
        "Alt" => enigo::Key::Alt,
        "Shift" => enigo::Key::Shift,
        "Meta" => enigo::Key::Meta,
        _ => return None,
    })
}

impl InputBackend for SystemInput {
    fn wait_modifiers_released(&mut self, max: Duration) -> Vec<&'static str> {
        self.hotkeys.wait_modifiers_released(max)
    }

    fn release_modifiers(&mut self, mods: &[&'static str]) {
        use enigo::{Direction, Keyboard};
        if let Some(e) = self.enigo.as_mut() {
            for k in mods.iter().filter_map(|m| modifier_key(m)) {
                let _ = e.key(k, Direction::Release);
            }
        }
    }

    fn get_clipboard(&mut self) -> Option<String> {
        self.clipboard.as_mut()?.get_text().ok()
    }

    fn set_clipboard(&mut self, text: &str) -> Result<(), String> {
        self.clipboard
            .as_mut()
            .ok_or("clipboard unavailable")?
            .set_text(text)
            .map_err(|e| e.to_string())
    }

    fn paste(&mut self, combo: PasteCombo) -> Result<(), String> {
        match combo {
            PasteCombo::CtrlV => self.keys(&[enigo::Key::Control], letter('v')),
            PasteCombo::CtrlShiftV => {
                self.keys(&[enigo::Key::Control, enigo::Key::Shift], letter('v'))
            }
        }
    }

    fn copy(&mut self, combo: PasteCombo) -> Result<(), String> {
        match combo {
            PasteCombo::CtrlV => self.keys(&[enigo::Key::Control], letter('c')),
            PasteCombo::CtrlShiftV => {
                self.keys(&[enigo::Key::Control, enigo::Key::Shift], letter('c'))
            }
        }
    }

    fn type_text(&mut self, text: &str) -> Result<(), String> {
        use enigo::Keyboard;
        self.enigo
            .as_mut()
            .ok_or("key injection unavailable")?
            .text(text)
            .map_err(|e| e.to_string())
    }

    fn sleep(&mut self, d: Duration) {
        std::thread::sleep(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records every call; the clipboard is a plain string.
    #[derive(Default)]
    struct Fake {
        log: Vec<String>,
        clipboard: Option<String>,
        held: Vec<&'static str>,
        clipboard_broken: bool,
        paste_broken: bool,
        /// What the focused app "copies" when it receives Ctrl+C.
        selection: Option<String>,
    }

    impl InputBackend for Fake {
        fn wait_modifiers_released(&mut self, _: Duration) -> Vec<&'static str> {
            self.log.push("wait".into());
            self.held.clone()
        }
        fn release_modifiers(&mut self, mods: &[&'static str]) {
            self.log.push(format!("release {}", mods.join("+")));
            self.held.clear();
        }
        fn get_clipboard(&mut self) -> Option<String> {
            self.log.push("get".into());
            self.clipboard.clone()
        }
        fn set_clipboard(&mut self, text: &str) -> Result<(), String> {
            if self.clipboard_broken {
                return Err("broken".into());
            }
            self.log.push(format!("set {text}"));
            self.clipboard = Some(text.into());
            Ok(())
        }
        fn paste(&mut self, combo: PasteCombo) -> Result<(), String> {
            if self.paste_broken {
                return Err("no paste".into());
            }
            self.log.push(format!("paste {combo:?}"));
            Ok(())
        }
        fn copy(&mut self, combo: PasteCombo) -> Result<(), String> {
            self.log.push(format!("copy {combo:?}"));
            if let Some(s) = &self.selection {
                self.clipboard = Some(s.clone());
            }
            Ok(())
        }
        fn type_text(&mut self, text: &str) -> Result<(), String> {
            self.log.push(format!("type {text}"));
            Ok(())
        }
        fn sleep(&mut self, d: Duration) {
            self.log.push(format!("sleep {}", d.as_millis()));
        }
    }

    #[test]
    fn pastes_then_restores_clipboard() {
        let mut f = Fake {
            clipboard: Some("old".into()),
            ..Default::default()
        };
        let m = insert_text(&mut f, "Hello.", PasteCombo::CtrlV).unwrap();
        assert_eq!(m, Method::Pasted);
        assert_eq!(
            f.log,
            [
                "wait",
                "get",
                "set Hello.",
                "paste CtrlV",
                "sleep 150",
                "set old"
            ]
        );
        assert_eq!(f.clipboard.as_deref(), Some("old"));
    }

    #[test]
    fn releases_stuck_modifiers_before_paste() {
        let mut f = Fake {
            held: vec!["Ctrl", "Meta"],
            ..Default::default()
        };
        insert_text(&mut f, "x", PasteCombo::CtrlShiftV).unwrap();
        assert_eq!(f.log[..2], ["wait", "release Ctrl+Meta"]);
        assert!(f.log.contains(&"paste CtrlShiftV".to_string()));
    }

    #[test]
    fn types_when_clipboard_fails() {
        let mut f = Fake {
            clipboard_broken: true,
            ..Default::default()
        };
        assert_eq!(
            insert_text(&mut f, "hi", PasteCombo::CtrlV).unwrap(),
            Method::Typed
        );
        assert_eq!(f.log.last().unwrap(), "type hi");
        assert!(!f.log.iter().any(|l| l.starts_with("paste")));
    }

    #[test]
    fn types_and_restores_when_paste_fails() {
        let mut f = Fake {
            clipboard: Some("old".into()),
            paste_broken: true,
            ..Default::default()
        };
        assert_eq!(
            insert_text(&mut f, "hi", PasteCombo::CtrlV).unwrap(),
            Method::Typed
        );
        assert_eq!(f.clipboard.as_deref(), Some("old"));
        assert_eq!(f.log.last().unwrap(), "type hi");
    }

    #[test]
    fn empty_text_does_nothing() {
        let mut f = Fake::default();
        insert_text(&mut f, "", PasteCombo::CtrlV).unwrap();
        assert!(f.log.is_empty());
    }

    #[test]
    fn terminal_selection_copies_with_shift() {
        let mut f = Fake {
            selection: Some("ls -la".into()),
            ..Default::default()
        };
        assert_eq!(
            capture_selection(&mut f, PasteCombo::CtrlShiftV).as_deref(),
            Some("ls -la")
        );
        assert!(f.log.contains(&"copy CtrlShiftV".to_string()));
    }

    #[test]
    fn selection_via_copy_restores_clipboard() {
        let mut f = Fake {
            clipboard: Some("old".into()),
            selection: Some("selected text".into()),
            ..Default::default()
        };
        assert_eq!(
            capture_selection(&mut f, PasteCombo::CtrlV).as_deref(),
            Some("selected text")
        );
        assert_eq!(f.clipboard.as_deref(), Some("old"));
    }

    #[test]
    fn no_selection_is_none() {
        let mut f = Fake {
            clipboard: Some("old".into()),
            ..Default::default()
        };
        assert_eq!(capture_selection(&mut f, PasteCombo::CtrlV), None);
        assert_eq!(f.clipboard.as_deref(), Some("old"));
    }

    #[test]
    fn terminal_paste_combo() {
        if cfg!(windows) {
            assert_eq!(
                paste_combo("WindowsTerminal.exe", ""),
                PasteCombo::CtrlShiftV
            );
            assert_eq!(paste_combo("C:\\x\\pwsh.exe", ""), PasteCombo::CtrlShiftV);
            assert_eq!(paste_combo("slack.exe", ""), PasteCombo::CtrlV);
            return;
        }
        let want = PasteCombo::CtrlShiftV;
        assert_eq!(paste_combo("gnome-terminal-server", ""), want);
        assert_eq!(paste_combo("/usr/bin/kitty", "~"), want);
        assert_eq!(paste_combo("st", ""), want);
        assert_eq!(paste_combo("firefox", "Terminal tips"), PasteCombo::CtrlV);
        assert_eq!(paste_combo("code", "bash - nixon"), PasteCombo::CtrlV);
        assert_eq!(paste_combo("stellarium", ""), PasteCombo::CtrlV);
    }
}
