//! Global key listener. `rdev::listen` (Windows low-level hook, X11 XRecord) runs on its own
//! thread and feeds every key event into `nixon_core::hotkey::HotkeyMachine`. The callback
//! does no real work: it updates the held-key set, steps the state machine and sends the
//! resulting `Action` over a channel to the controller thread.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nixon_core::hotkey::{normalize_key, Action, Chord, HotkeyMachine};
use nixon_core::settings::{self, Settings};
use rdev::{EventType, Key};

const MODIFIERS: [&str; 4] = ["Ctrl", "Alt", "Shift", "Meta"];

/// Shared with the listener thread.
pub struct Hotkeys {
    machine: Mutex<HotkeyMachine>,
    /// Freshly configured machine, restored on resume so no stale key state survives a pause.
    fresh: Mutex<HotkeyMachine>,
    held: Mutex<BTreeSet<String>>,
    paused: AtomicBool,
    /// Set when the listener could not start (e.g. Wayland without XWayland access).
    error: Mutex<Option<String>>,
}

impl Hotkeys {
    pub fn new(s: &Settings) -> (Arc<Self>, Vec<String>) {
        let (machine, notes) = machine_for(s);
        (
            Arc::new(Self {
                fresh: Mutex::new(machine.clone()),
                machine: Mutex::new(machine),
                held: Mutex::new(BTreeSet::new()),
                paused: AtomicBool::new(false),
                error: Mutex::new(None),
            }),
            notes,
        )
    }

    /// Apply new chords (save_settings). Returns notes about invalid chords.
    pub fn reconfigure(&self, s: &Settings) -> Vec<String> {
        let (m, notes) = machine_for(s);
        *self.fresh.lock().unwrap() = m.clone();
        *self.machine.lock().unwrap() = m;
        notes
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::SeqCst);
        if !paused {
            *self.machine.lock().unwrap() = self.fresh.lock().unwrap().clone();
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    pub fn error(&self) -> Option<String> {
        self.error.lock().unwrap().clone()
    }

    /// Modifier keys the user is physically holding right now.
    pub fn held_modifiers(&self) -> Vec<&'static str> {
        let held = self.held.lock().unwrap();
        MODIFIERS
            .into_iter()
            .filter(|m| held.contains(*m))
            .collect()
    }

    /// Block until no modifier is held, or `max` elapses. Returns the ones still held.
    pub fn wait_modifiers_released(&self, max: Duration) -> Vec<&'static str> {
        let deadline = Instant::now() + max;
        loop {
            let held = self.held_modifiers();
            if held.is_empty() || Instant::now() >= deadline {
                return held;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Feed one event (already mapped to a normalized key name). Pure apart from locks.
    fn on_key(&self, name: &str, down: bool, now_ms: u64) -> Option<Action> {
        {
            let mut held = self.held.lock().unwrap();
            if down {
                held.insert(name.to_string());
            } else {
                held.remove(name);
            }
        }
        if self.is_paused() {
            return None;
        }
        let mut m = self.machine.lock().unwrap();
        if down {
            m.key_down(name, now_ms)
        } else {
            m.key_up(name, now_ms)
        }
    }

    /// Start the listener thread. `on_action` must only hand the action off (e.g. a channel send).
    pub fn spawn_listener(self: &Arc<Self>, on_action: impl Fn(Action) + Send + 'static) {
        let me = self.clone();
        let spawned = std::thread::Builder::new()
            .name("nixon-hotkeys".into())
            .spawn(move || {
                let start = Instant::now();
                let me2 = me.clone();
                let result = rdev::listen(move |ev| {
                    let (key, down) = match ev.event_type {
                        EventType::KeyPress(k) => (k, true),
                        EventType::KeyRelease(k) => (k, false),
                        _ => return,
                    };
                    let name = key_name(key);
                    let now = start.elapsed().as_millis() as u64;
                    if let Some(action) = me2.on_key(&name, down, now) {
                        on_action(action);
                    }
                });
                if let Err(e) = result {
                    let msg = format!("Global hotkeys unavailable: {e:?}");
                    log::error!("{msg}");
                    *me.error.lock().unwrap() = Some(msg);
                }
            });
        if let Err(e) = spawned {
            *self.error.lock().unwrap() = Some(format!("could not start hotkey thread: {e}"));
        }
    }
}

/// Build the state machine from settings, falling back to the defaults for chords that
/// don't parse.
pub fn machine_for(s: &Settings) -> (HotkeyMachine, Vec<String>) {
    let mut notes = Vec::new();
    let dictate = Chord::parse(&s.hotkey).unwrap_or_else(|| {
        notes.push(format!(
            "Hotkey \"{}\" is not valid; using {}.",
            s.hotkey,
            settings::default_hotkey()
        ));
        Chord::parse(settings::default_hotkey()).expect("default hotkey parses")
    });
    let command = if s.command_hotkey.trim().is_empty() {
        None
    } else {
        let c = Chord::parse(&s.command_hotkey);
        if c.is_none() {
            notes.push(format!(
                "Command hotkey \"{}\" is not valid; command mode is off.",
                s.command_hotkey
            ));
        }
        c
    };
    (HotkeyMachine::new(dictate, command, s.double_tap_ms), notes)
}

/// rdev key → normalized key name (see `nixon_core::hotkey::normalize_key`).
pub fn key_name(key: Key) -> String {
    use Key::*;
    let s = match key {
        ControlLeft | ControlRight => "Ctrl",
        Alt | AltGr => "Alt",
        ShiftLeft | ShiftRight => "Shift",
        MetaLeft | MetaRight => "Meta",
        Function => "Fn",
        Space => "Space",
        Escape => "Escape",
        Return | KpReturn => "Enter",
        Tab => "Tab",
        Backspace => "Backspace",
        Delete => "Delete",
        Insert => "Insert",
        Home => "Home",
        End => "End",
        PageUp => "PageUp",
        PageDown => "PageDown",
        UpArrow => "Up",
        DownArrow => "Down",
        LeftArrow => "Left",
        RightArrow => "Right",
        CapsLock => "CapsLock",
        PrintScreen => "PrintScreen",
        ScrollLock => "ScrollLock",
        Pause => "Pause",
        NumLock => "NumLock",
        F1 => "F1",
        F2 => "F2",
        F3 => "F3",
        F4 => "F4",
        F5 => "F5",
        F6 => "F6",
        F7 => "F7",
        F8 => "F8",
        F9 => "F9",
        F10 => "F10",
        F11 => "F11",
        F12 => "F12",
        KeyA => "A",
        KeyB => "B",
        KeyC => "C",
        KeyD => "D",
        KeyE => "E",
        KeyF => "F",
        KeyG => "G",
        KeyH => "H",
        KeyI => "I",
        KeyJ => "J",
        KeyK => "K",
        KeyL => "L",
        KeyM => "M",
        KeyN => "N",
        KeyO => "O",
        KeyP => "P",
        KeyQ => "Q",
        KeyR => "R",
        KeyS => "S",
        KeyT => "T",
        KeyU => "U",
        KeyV => "V",
        KeyW => "W",
        KeyX => "X",
        KeyY => "Y",
        KeyZ => "Z",
        Num0 | Kp0 => "0",
        Num1 | Kp1 => "1",
        Num2 | Kp2 => "2",
        Num3 | Kp3 => "3",
        Num4 | Kp4 => "4",
        Num5 | Kp5 => "5",
        Num6 | Kp6 => "6",
        Num7 | Kp7 => "7",
        Num8 | Kp8 => "8",
        Num9 | Kp9 => "9",
        BackQuote => "Backquote",
        Minus | KpMinus => "Minus",
        Equal => "Equal",
        KpPlus => "Plus",
        KpMultiply => "Multiply",
        KpDivide => "Divide",
        KpDelete => "Delete",
        LeftBracket => "BracketLeft",
        RightBracket => "BracketRight",
        SemiColon => "Semicolon",
        Quote => "Quote",
        BackSlash | IntlBackslash => "Backslash",
        Comma => "Comma",
        Dot => "Period",
        Slash => "Slash",
        Unknown(code) => {
            return match high_function_key(code) {
                Some(n) => format!("F{n}"),
                None => format!("Key{code}"),
            }
        }
    };
    // Same spelling as `Chord::parse` produces from the user's settings string.
    normalize_key(s)
}

/// rdev 0.5 reports F13–F24 as `Unknown(code)`: Windows virtual-key codes 0x7C–0x87,
/// X11 keycodes 191–202 (evdev + 8).
fn high_function_key(code: u32) -> Option<u32> {
    let (first, last) = if cfg!(windows) {
        (0x7C, 0x87)
    } else {
        (191, 202)
    };
    (first..=last).contains(&code).then(|| code - first + 13)
}

/// Graphical session kind, from environment variables.
pub fn session_type(get: impl Fn(&str) -> Option<String>) -> &'static str {
    if cfg!(windows) {
        return "windows";
    }
    let nonempty = |k: &str| get(k).filter(|v| !v.is_empty());
    match nonempty("XDG_SESSION_TYPE").as_deref() {
        Some("wayland") => return "wayland",
        Some("x11") => return "x11",
        _ => {}
    }
    if nonempty("WAYLAND_DISPLAY").is_some() && nonempty("DISPLAY").is_none() {
        "wayland"
    } else if nonempty("DISPLAY").is_some() {
        "x11"
    } else {
        "unknown"
    }
}

pub fn current_session() -> &'static str {
    session_type(|k| std::env::var(k).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nixon_core::hotkey::Mode;

    #[test]
    fn names_match_parsed_chords() {
        for (setting, key) in [
            ("PageUp", Key::PageUp),
            ("CapsLock", Key::CapsLock),
            ("Win", Key::MetaRight),
            ("AltGr", Key::AltGr),
            ("esc", Key::Escape),
            ("F12", Key::F12),
            ("space", Key::Space),
        ] {
            let chord = Chord::parse(setting).unwrap();
            let keys: Vec<&str> = chord.keys().collect();
            assert_eq!(keys, vec![key_name(key).as_str()], "{setting}");
        }
    }

    #[test]
    fn maps_core_names() {
        assert_eq!(key_name(Key::ControlRight), "Ctrl");
        assert_eq!(key_name(Key::MetaLeft), "Meta");
        assert_eq!(key_name(Key::AltGr), "Alt");
        assert_eq!(key_name(Key::Function), "Fn");
        assert_eq!(key_name(Key::KeyQ), "Q");
        assert_eq!(key_name(Key::Num7), "7");
        assert_eq!(key_name(Key::F9), "F9");
    }

    #[test]
    fn high_f_keys() {
        let (f13, f24) = if cfg!(windows) {
            (0x7C, 0x87)
        } else {
            (191, 202)
        };
        assert_eq!(key_name(Key::Unknown(f13)), "F13");
        assert_eq!(key_name(Key::Unknown(f24)), "F24");
        assert_eq!(key_name(Key::Unknown(f24 + 1)), format!("Key{}", f24 + 1));
    }

    #[cfg(not(windows))]
    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn detects_session() {
        assert_eq!(
            session_type(env(&[("XDG_SESSION_TYPE", "wayland")])),
            "wayland"
        );
        assert_eq!(
            session_type(env(&[
                ("XDG_SESSION_TYPE", "x11"),
                ("WAYLAND_DISPLAY", "w")
            ])),
            "x11"
        );
        assert_eq!(
            session_type(env(&[("WAYLAND_DISPLAY", "wayland-0")])),
            "wayland"
        );
        assert_eq!(
            session_type(env(&[("WAYLAND_DISPLAY", "wayland-0"), ("DISPLAY", ":0")])),
            "x11"
        );
        assert_eq!(session_type(env(&[("DISPLAY", ":0")])), "x11");
        assert_eq!(session_type(env(&[])), "unknown");
    }

    #[test]
    fn feeds_machine_tracks_modifiers_and_pauses() {
        let (h, notes) = Hotkeys::new(&Settings::default());
        assert!(notes.is_empty());
        assert_eq!(h.on_key("Ctrl", true, 0), None);
        assert_eq!(h.held_modifiers(), vec!["Ctrl"]);
        assert_eq!(
            h.on_key("Meta", true, 5),
            Some(Action::Start(Mode::PushToTalk))
        );
        assert_eq!(h.on_key("Meta", false, 1000), Some(Action::Stop));
        assert_eq!(h.on_key("Ctrl", false, 1001), None);
        assert!(h.held_modifiers().is_empty());
        assert!(h
            .wait_modifiers_released(Duration::from_millis(1))
            .is_empty());

        h.set_paused(true);
        assert_eq!(h.on_key("Ctrl", true, 5000), None);
        assert_eq!(h.on_key("Meta", true, 5001), None);
        assert_eq!(h.held_modifiers(), vec!["Ctrl", "Meta"], "still tracked");
    }

    #[test]
    fn bad_chord_falls_back() {
        let s = Settings {
            hotkey: " + ".into(),
            command_hotkey: String::new(),
            ..Default::default()
        };
        let (_, notes) = machine_for(&s);
        assert_eq!(notes.len(), 1);
    }
}
