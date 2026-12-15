//! Dictation controller: turns hotkey/tray actions into recording sessions.
//!
//! Runs on its own thread and receives [`Msg`]s over a channel, so the key listener only
//! ever does a channel send. Start/stop of the mic happen here (fast); STT, LLM, selection
//! capture and insertion run on a per-dictation worker thread.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nixon_core::audio::{self, AudioClip};
use nixon_core::context::AppContext;
use nixon_core::hotkey::{Action, Mode};
use nixon_core::pipeline::{Engine, Outcome, Session};
use tauri::{AppHandle, Emitter, Manager};

use crate::events::{self, DictationResult, PillState};
use crate::insert::{self, SystemInput};
use crate::state::AppState;
use crate::{active_window, audio_capture, tray, windows};

const ERROR_SHOWN: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Msg {
    Hotkey(Action),
    /// Tray item / `nixon --toggle`: start or stop a hands-free session.
    Toggle,
}

#[derive(Clone)]
pub struct Controller {
    tx: Sender<Msg>,
}

impl Controller {
    pub fn from_sender(tx: Sender<Msg>) -> Self {
        Self { tx }
    }

    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
    }
}

/// What the controller does for a message, given whether a session is active.
/// Pure so the toggle/ignore rules are unit-tested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Start(Mode),
    Remode(Mode),
    Stop,
    Cancel,
    Ignore,
}

fn step(msg: Msg, active: bool) -> Step {
    match (msg, active) {
        (Msg::Toggle, false) => Step::Start(Mode::HandsFree),
        (Msg::Toggle, true) => Step::Stop,
        // A hotkey press during a tray/--toggle session is ignored; its release stops it.
        (Msg::Hotkey(Action::Start(m)), false) => Step::Start(m),
        (Msg::Hotkey(Action::Upgrade(m)), true) => Step::Remode(m),
        (Msg::Hotkey(Action::Stop), true) => Step::Stop,
        (Msg::Hotkey(Action::Cancel), true) => Step::Cancel,
        _ => Step::Ignore,
    }
}

struct Active {
    mode: Mode,
    session: Session,
    engine: Arc<Engine>,
}

/// Bumped on every pill change so a delayed "back to idle" never hides a newer state.
static PILL_GEN: AtomicU64 = AtomicU64::new(0);

pub fn set_pill(app: &AppHandle, p: PillState) {
    PILL_GEN.fetch_add(1, Ordering::SeqCst);
    let _ = app.emit(events::PILL_STATE, &p);
    match p.state {
        "idle" => windows::hide_pill(app),
        _ => {
            let pos = app.state::<AppState>().settings().pill_position;
            windows::show_pill(app, pos);
        }
    }
}

fn pill_error(app: &AppHandle, msg: String) {
    set_pill(app, PillState::error(msg));
    let gen = PILL_GEN.load(Ordering::SeqCst);
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(ERROR_SHOWN);
        if PILL_GEN.load(Ordering::SeqCst) == gen {
            set_pill(&app, PillState::idle());
        }
    });
}

pub fn spawn(app: AppHandle, rx: Receiver<Msg>) {
    std::thread::Builder::new()
        .name("nixon-controller".into())
        .spawn(move || {
            let recorder = audio_capture::Recorder::default();
            let mut active: Option<Active> = None;
            for msg in rx {
                match step(msg, active.is_some()) {
                    Step::Start(mode) => active = start(&app, &recorder, mode),
                    Step::Remode(mode) => {
                        if let Some(a) = active.as_mut() {
                            remode(&app, a, mode)
                        }
                    }
                    Step::Stop => {
                        if let Some(a) = active.take() {
                            stop(&app, &recorder, a)
                        }
                    }
                    Step::Cancel => {
                        recorder.cancel();
                        active = None;
                        set_pill(&app, PillState::idle());
                    }
                    Step::Ignore => {}
                }
                tray::set_recording(&app, active.is_some());
            }
        })
        .expect("spawn controller thread");
}

fn start(app: &AppHandle, recorder: &audio_capture::Recorder, mode: Mode) -> Option<Active> {
    let st = app.state::<AppState>();
    // Context first: it must describe the app the user is dictating into.
    let ctx = active_window::capture();
    let engine = st.engine();
    let session = engine.begin(mode, ctx); // pre-spawns the LLM while the user speaks
    let mic = st.settings().microphone;
    let level_app = app.clone();
    let sink: audio_capture::LevelSink = Arc::new(move |l: f32| {
        let _ = level_app.emit(events::AUDIO_LEVEL, l);
    });
    match recorder.start(mic.as_deref(), sink) {
        Ok(()) => {
            set_pill(app, PillState::recording(mode));
            Some(Active {
                mode,
                session,
                engine,
            })
        }
        Err(e) => {
            log::error!("{e}");
            pill_error(app, e);
            None
        }
    }
}

fn remode(app: &AppHandle, a: &mut Active, mode: Mode) {
    if (mode == Mode::Command) != (a.mode == Mode::Command) {
        // Command mode needs a different LLM system prompt: re-prepare.
        let ctx = a.session.ctx.clone();
        a.session = a.engine.begin(mode, ctx);
    } else {
        a.session.mode = mode;
    }
    a.mode = mode;
    set_pill(app, PillState::recording(mode));
}

fn stop(app: &AppHandle, recorder: &audio_capture::Recorder, a: Active) {
    let clip = recorder.stop().unwrap_or_default();
    set_pill(app, PillState::processing(a.mode));
    let app = app.clone();
    std::thread::Builder::new()
        .name("nixon-dictation".into())
        .spawn(move || process(&app, a, clip))
        .map_err(|e| log::error!("spawn dictation worker: {e}"))
        .ok();
}

fn process(app: &AppHandle, a: Active, clip: AudioClip) {
    let st = app.state::<AppState>();
    let ctx = a.session.ctx.clone();
    let mut input = SystemInput::new(st.hotkeys.clone());
    let result = match a.mode {
        Mode::Command => {
            let selection = insert::capture_selection(&mut input);
            a.engine
                .finish_command(a.session, &clip, selection.as_deref())
                .map(|o| (o, "command"))
        }
        _ => a
            .engine
            .finish_dictation(a.session, &clip)
            .map(|o| (o, "dictation")),
    };
    let (outcome, kind) = match result {
        Ok(r) => r,
        Err(e) => {
            let msg = e.to_string();
            log::error!("dictation failed: {msg}");
            let _ = app.emit(
                events::DICTATION_RESULT,
                DictationResult::failed(msg.clone()),
            );
            pill_error(app, msg);
            return;
        }
    };
    log::info!(
        "dictation: stt {} ms, llm {} ms, total {} ms, llm used: {}",
        outcome.timings.stt_ms,
        outcome.timings.llm_ms,
        outcome.timings.total_ms,
        outcome.used_llm
    );

    let mut error = None;
    if !outcome.text.is_empty() {
        let _guard = st.insert_lock.lock().unwrap();
        let combo = insert::paste_combo(&ctx.process, &ctx.window_title);
        if let Err(e) = insert::insert_text(&mut input, &outcome.text, combo) {
            error = Some(format!("Could not insert text: {e}"));
        }
    }
    drop(input);
    save_history(app, &st, &outcome, &ctx, kind, &clip);
    let _ = app.emit(
        events::DICTATION_RESULT,
        DictationResult::from_outcome(&outcome, error.clone()),
    );
    match (error, empty_reason(&outcome, a.mode)) {
        (Some(e), _) | (None, Some(e)) => pill_error(app, e),
        (None, None) => set_pill(app, PillState::idle()),
    }
}

/// Why nothing was inserted, if that deserves a message in the pill.
fn empty_reason(o: &Outcome, mode: Mode) -> Option<String> {
    if !o.text.is_empty() {
        return None;
    }
    if o.raw.is_empty() {
        return Some("Didn't catch that".into());
    }
    match (&o.llm_note, mode) {
        (Some(n), Mode::Command) => Some(n.clone()),
        _ => None,
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn save_history(
    app: &AppHandle,
    st: &AppState,
    o: &Outcome,
    ctx: &AppContext,
    kind: &str,
    clip: &AudioClip,
) {
    let privacy = st.settings().privacy;
    if privacy.zero_retention || o.raw.is_empty() {
        return;
    }
    let mut entry = o.history_entry(ctx, kind, now_ms());
    if privacy.store_audio {
        let path = st.paths.audio.join(format!("{}.wav", entry.created_at));
        match std::fs::write(&path, audio::encode_wav(clip)) {
            Ok(()) => entry.audio_path = Some(path.to_string_lossy().into_owned()),
            Err(e) => log::error!("saving audio: {e}"),
        }
    }
    let added = st.store.lock().unwrap().add_history(&entry);
    match added {
        Ok(_) => {
            let _ = app.emit(events::HISTORY_CHANGED, ());
        }
        Err(e) => log::error!("saving history: {e}"),
    }
}

/// Insert `text` into whatever app has focus now (History → re-insert).
pub fn insert_into_focused(app: &AppHandle, text: &str) -> Result<(), String> {
    let st = app.state::<AppState>();
    let ctx = active_window::capture();
    let mut input = SystemInput::new(st.hotkeys.clone());
    let _guard = st.insert_lock.lock().unwrap();
    insert::insert_text(
        &mut input,
        text,
        insert::paste_combo(&ctx.process, &ctx.window_title),
    )
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_starts_and_stops_hands_free() {
        assert_eq!(step(Msg::Toggle, false), Step::Start(Mode::HandsFree));
        assert_eq!(step(Msg::Toggle, true), Step::Stop);
    }

    #[test]
    fn hotkey_actions() {
        let a = |x| Msg::Hotkey(x);
        assert_eq!(
            step(a(Action::Start(Mode::Command)), false),
            Step::Start(Mode::Command)
        );
        assert_eq!(step(a(Action::Start(Mode::PushToTalk)), true), Step::Ignore);
        assert_eq!(
            step(a(Action::Upgrade(Mode::Command)), true),
            Step::Remode(Mode::Command)
        );
        assert_eq!(step(a(Action::Stop), true), Step::Stop);
        assert_eq!(step(a(Action::Stop), false), Step::Ignore);
        assert_eq!(step(a(Action::Cancel), true), Step::Cancel);
        assert_eq!(step(a(Action::Cancel), false), Step::Ignore);
    }

    #[test]
    fn empty_reasons() {
        let mut o = Outcome::default();
        assert_eq!(
            empty_reason(&o, Mode::PushToTalk).as_deref(),
            Some("Didn't catch that")
        );
        o.raw = "make it shorter".into();
        o.llm_note = Some("command mode needs an LLM provider".into());
        assert_eq!(
            empty_reason(&o, Mode::Command).as_deref(),
            Some("command mode needs an LLM provider")
        );
        assert_eq!(empty_reason(&o, Mode::PushToTalk), None);
        o.text = "x".into();
        assert_eq!(empty_reason(&o, Mode::Command), None);
    }
}
