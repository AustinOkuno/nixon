//! Hotkey state machine: push-to-talk (hold), hands-free (double-tap to start, tap to stop)
//! and command mode (hold a second chord). Pure and clock-free: the shell feeds key events
//! with timestamps and acts on the returned [`Action`]s.
//!
//! Keys are normalized names: "Ctrl", "Alt", "AltGr", "Shift", "Meta" (Win/Super), "Fn",
//! "Space", "Escape", "F1".."F24", "A".."Z", "0".."9" and any other name the shell chooses to use.

use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chord(BTreeSet<String>);

impl Chord {
    /// Parse "Ctrl+Meta", "ctrl + win", "Alt+Space". Aliases: Win/Super/Cmd -> Meta,
    /// Control -> Ctrl, Option -> Alt, Esc -> Escape.
    pub fn parse(s: &str) -> Option<Chord> {
        let keys: BTreeSet<String> = s
            .split('+')
            .map(normalize_key)
            .filter(|k| !k.is_empty())
            .collect();
        (!keys.is_empty()).then_some(Chord(keys))
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }

    fn satisfied_by(&self, held: &BTreeSet<String>) -> bool {
        self.0.is_subset(held)
    }
}

pub fn normalize_key(k: &str) -> String {
    let t = k.trim();
    let lower = t.to_ascii_lowercase();
    let n = match lower.as_str() {
        "" => return String::new(),
        "ctrl" | "control" | "controlleft" | "controlright" | "lctrl" | "rctrl" => "Ctrl",
        "alt" | "option" | "lalt" | "ralt" => "Alt",
        // Its own key: on Windows AltGr arrives as fake Ctrl + right Alt, which must not
        // look like a Ctrl+Alt chord to users of European layouts.
        "altgr" | "altgraph" => "AltGr",
        "shift" | "shiftleft" | "shiftright" | "lshift" | "rshift" => "Shift",
        "meta" | "win" | "windows" | "super" | "cmd" | "command" | "metaleft" | "metaright" => {
            "Meta"
        }
        "esc" | "escape" => "Escape",
        "space" | "spacebar" => "Space",
        "fn" | "function" => "Fn",
        _ => {
            let mut c = lower.chars();
            return match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            };
        }
    };
    n.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    PushToTalk,
    HandsFree,
    Command,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Start capturing audio (and show the pill).
    Start(Mode),
    /// A push-to-talk recording became hands-free (no restart of capture needed).
    Upgrade(Mode),
    /// Stop capturing and process the recording.
    Stop,
    /// Stop capturing and throw the recording away.
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Idle,
    /// Chord held, recording.
    Holding {
        mode: Mode,
        since: u64,
    },
    /// A short tap just ended; a second press soon after starts hands-free.
    TapPending {
        at: u64,
    },
    HandsFree,
    /// Ignore everything until all chord keys are released.
    WaitRelease,
}

#[derive(Debug, Clone)]
pub struct HotkeyMachine {
    dictate: Chord,
    command: Option<Chord>,
    double_tap_ms: u64,
    /// Holds shorter than this count as taps (not dictation).
    pub tap_ms: u64,
    held: BTreeSet<String>,
    state: State,
}

impl HotkeyMachine {
    pub fn new(dictate: Chord, command: Option<Chord>, double_tap_ms: u64) -> Self {
        Self {
            dictate,
            command,
            double_tap_ms,
            tap_ms: 250,
            held: BTreeSet::new(),
            state: State::Idle,
        }
    }

    pub fn is_recording(&self) -> bool {
        matches!(self.state, State::Holding { .. } | State::HandsFree)
    }

    /// Feed a key-down. `now` is a monotonic timestamp in milliseconds.
    pub fn key_down(&mut self, key: &str, now: u64) -> Option<Action> {
        let key = normalize_key(key);
        let fresh = self.held.insert(key.clone());
        if !fresh {
            return None; // OS auto-repeat
        }
        if key == "Escape" && self.is_recording() {
            self.state = if self.any_chord_held() {
                State::WaitRelease
            } else {
                State::Idle
            };
            return Some(Action::Cancel);
        }
        match self.state {
            State::Idle => self.try_start(now),
            State::TapPending { at } => {
                let in_time = now.saturating_sub(at) <= self.double_tap_ms;
                if in_time && self.dictate.satisfied_by(&self.held) {
                    self.state = State::HandsFree;
                    Some(Action::Start(Mode::HandsFree))
                } else if in_time && self.held.iter().all(|k| self.dictate.0.contains(k)) {
                    // Second tap under way: the chord is being pressed again key by key.
                    None
                } else {
                    self.state = State::Idle;
                    self.try_start(now)
                }
            }
            State::Holding { mode, since } => {
                let chord = if mode == Mode::Command {
                    self.command.as_ref()
                } else {
                    Some(&self.dictate)
                };
                if chord.is_some_and(|c| c.0.contains(&key)) {
                    return None;
                }
                // Another key while holding: the user is typing a shortcut, not dictating.
                // Exception: the command chord may extend the dictation chord (e.g. Ctrl+Meta then Alt).
                if mode == Mode::PushToTalk {
                    if let Some(c) = &self.command {
                        if c.satisfied_by(&self.held) && now.saturating_sub(since) < self.tap_ms {
                            self.state = State::Holding {
                                mode: Mode::Command,
                                since,
                            };
                            return Some(Action::Upgrade(Mode::Command));
                        }
                    }
                }
                self.state = State::WaitRelease;
                Some(Action::Cancel)
            }
            State::HandsFree => {
                if self.dictate.satisfied_by(&self.held) {
                    self.state = State::WaitRelease;
                    Some(Action::Stop)
                } else {
                    None
                }
            }
            State::WaitRelease => None,
        }
    }

    pub fn key_up(&mut self, key: &str, now: u64) -> Option<Action> {
        let key = normalize_key(key);
        self.held.remove(&key);
        match self.state {
            State::Holding { mode, since } => {
                let chord = if mode == Mode::Command {
                    self.command.as_ref()
                } else {
                    Some(&self.dictate)
                };
                if chord.is_some_and(|c| c.satisfied_by(&self.held)) {
                    return None;
                }
                let held_for = now.saturating_sub(since);
                if mode == Mode::PushToTalk && held_for < self.tap_ms {
                    self.state = State::TapPending { at: now };
                    return Some(Action::Cancel);
                }
                self.state = if self.any_chord_held() {
                    State::WaitRelease
                } else {
                    State::Idle
                };
                Some(Action::Stop)
            }
            State::WaitRelease => {
                if !self.any_chord_held() {
                    self.state = State::Idle;
                }
                None
            }
            _ => None,
        }
    }

    fn any_chord_held(&self) -> bool {
        self.dictate.keys().any(|k| self.held.contains(k))
            || self
                .command
                .as_ref()
                .is_some_and(|c| c.keys().any(|k| self.held.contains(k)))
    }

    fn try_start(&mut self, now: u64) -> Option<Action> {
        // Prefer the more specific chord when both are satisfied.
        let cmd = self
            .command
            .as_ref()
            .is_some_and(|c| c.satisfied_by(&self.held));
        let dic = self.dictate.satisfied_by(&self.held);
        let extra_keys = |c: &Chord| self.held.len() > c.0.len();
        if cmd && (!dic || self.command.as_ref().unwrap().0.len() >= self.dictate.0.len()) {
            if extra_keys(self.command.as_ref().unwrap()) {
                return None;
            }
            self.state = State::Holding {
                mode: Mode::Command,
                since: now,
            };
            return Some(Action::Start(Mode::Command));
        }
        if dic && !extra_keys(&self.dictate) {
            self.state = State::Holding {
                mode: Mode::PushToTalk,
                since: now,
            };
            return Some(Action::Start(Mode::PushToTalk));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m() -> HotkeyMachine {
        HotkeyMachine::new(
            Chord::parse("Ctrl+Win").unwrap(),
            Chord::parse("Ctrl+Alt"),
            350,
        )
    }

    #[test]
    fn parse_aliases() {
        assert_eq!(Chord::parse("ctrl + super"), Chord::parse("Control+Meta"));
        assert_eq!(
            Chord::parse("Alt+space")
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            vec!["Alt", "Space"]
        );
        assert!(Chord::parse("  ").is_none());
    }

    #[test]
    fn push_to_talk() {
        let mut h = m();
        assert_eq!(h.key_down("Ctrl", 0), None);
        assert_eq!(
            h.key_down("Meta", 10),
            Some(Action::Start(Mode::PushToTalk))
        );
        assert_eq!(h.key_down("Meta", 50), None, "auto-repeat ignored");
        assert_eq!(h.key_up("Meta", 2000), Some(Action::Stop));
        assert_eq!(h.key_up("Ctrl", 2010), None);
        assert!(!h.is_recording());
    }

    #[test]
    fn double_tap_hands_free_then_tap_stops() {
        let mut h = m();
        h.key_down("Ctrl", 0);
        assert_eq!(h.key_down("Meta", 0), Some(Action::Start(Mode::PushToTalk)));
        assert_eq!(h.key_up("Meta", 100), Some(Action::Cancel));
        assert_eq!(
            h.key_down("Meta", 250),
            Some(Action::Start(Mode::HandsFree))
        );
        h.key_up("Meta", 300);
        h.key_up("Ctrl", 300);
        assert!(h.is_recording(), "hands-free keeps recording after release");
        h.key_down("Ctrl", 9000);
        assert_eq!(h.key_down("Meta", 9000), Some(Action::Stop));
        h.key_up("Meta", 9050);
        h.key_up("Ctrl", 9050);
        assert_eq!(h.key_down("Ctrl", 20000), None);
        assert_eq!(
            h.key_down("Meta", 20000),
            Some(Action::Start(Mode::PushToTalk))
        );
    }

    #[test]
    fn double_tap_of_whole_chord_is_hands_free() {
        // Natural double-tap: both keys go down and up twice.
        let mut h = m();
        h.key_down("Ctrl", 0);
        assert_eq!(h.key_down("Meta", 5), Some(Action::Start(Mode::PushToTalk)));
        assert_eq!(h.key_up("Meta", 90), Some(Action::Cancel));
        assert_eq!(h.key_up("Ctrl", 95), None);
        assert_eq!(h.key_down("Ctrl", 180), None);
        assert_eq!(
            h.key_down("Meta", 185),
            Some(Action::Start(Mode::HandsFree))
        );
        h.key_up("Meta", 250);
        h.key_up("Ctrl", 250);
        assert!(h.is_recording());
    }

    #[test]
    fn other_key_after_tap_resets_double_tap() {
        let mut h = m();
        h.key_down("Ctrl", 0);
        h.key_down("Meta", 0);
        h.key_up("Meta", 80);
        h.key_up("Ctrl", 80);
        assert_eq!(h.key_down("A", 100), None);
        h.key_up("A", 120);
        h.key_down("Ctrl", 150);
        assert_eq!(
            h.key_down("Meta", 160),
            Some(Action::Start(Mode::PushToTalk))
        );
    }

    #[test]
    fn altgr_is_not_alt() {
        // Windows reports AltGr as a fake left Ctrl + right Alt; typing "@" on a German
        // layout must not start command mode (Ctrl+Alt).
        let mut h = m();
        assert_eq!(h.key_down("Ctrl", 0), None);
        assert_eq!(h.key_down("AltGr", 0), None);
        assert_eq!(h.key_down("Q", 30), None);
        assert_eq!(normalize_key("altgr"), "AltGr");
    }

    #[test]
    fn slow_second_tap_is_new_push_to_talk() {
        let mut h = m();
        h.key_down("Ctrl", 0);
        h.key_down("Meta", 0);
        h.key_up("Meta", 100);
        assert_eq!(
            h.key_down("Meta", 1000),
            Some(Action::Start(Mode::PushToTalk))
        );
    }

    #[test]
    fn other_key_cancels_shortcut_use() {
        let mut h = m();
        h.key_down("Ctrl", 0);
        h.key_down("Meta", 0);
        assert_eq!(h.key_down("D", 400), Some(Action::Cancel));
        assert_eq!(h.key_up("D", 450), None);
        assert_eq!(h.key_up("Meta", 500), None);
        assert_eq!(h.key_up("Ctrl", 500), None);
        assert_eq!(h.key_down("Ctrl", 600), None);
        assert_eq!(
            h.key_down("Meta", 600),
            Some(Action::Start(Mode::PushToTalk))
        );
    }

    #[test]
    fn escape_cancels_hands_free() {
        let mut h = m();
        h.key_down("Ctrl", 0);
        h.key_down("Meta", 0);
        h.key_up("Meta", 50);
        h.key_down("Meta", 100);
        h.key_up("Meta", 150);
        h.key_up("Ctrl", 150);
        assert_eq!(h.key_down("Esc", 5000), Some(Action::Cancel));
        assert!(!h.is_recording());
    }

    #[test]
    fn command_chord() {
        let mut h = m();
        h.key_down("Ctrl", 0);
        assert_eq!(h.key_down("Alt", 0), Some(Action::Start(Mode::Command)));
        assert_eq!(h.key_up("Alt", 3000), Some(Action::Stop));
    }

    #[test]
    fn short_command_hold_still_stops() {
        // Command mode has no tap/double-tap semantics.
        let mut h = m();
        h.key_down("Ctrl", 0);
        h.key_down("Alt", 0);
        assert_eq!(h.key_up("Alt", 100), Some(Action::Stop));
    }

    #[test]
    fn single_key_chord() {
        let mut h = HotkeyMachine::new(Chord::parse("F9").unwrap(), None, 350);
        assert_eq!(h.key_down("f9", 0), Some(Action::Start(Mode::PushToTalk)));
        assert_eq!(h.key_up("F9", 1000), Some(Action::Stop));
    }

    #[test]
    fn chord_with_extra_key_already_held_does_not_start() {
        let mut h = m();
        h.key_down("Shift", 0);
        h.key_down("Ctrl", 0);
        assert_eq!(h.key_down("Meta", 0), None);
    }
}
