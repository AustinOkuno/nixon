//! Read the text around the caret of the focused text field: Windows UI Automation, Linux
//! AT-SPI2. Used for two things:
//! - nearby text (`settings.read_nearby_text`): names on screen bias STT and LLM spelling;
//! - learning from edits (`settings.learn_from_edits`): after Nixon inserts text, a later
//!   read of the same field shows what the user corrected (see `nixon_core::learn`).
//!
//! Privacy: password fields are never read, and field text only lives in memory for the
//! moment it is used. Reads run on one worker thread with timeouts, so a hung app can delay
//! nothing but that worker.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use nixon_core::learn::{self, Correction};

/// Chars of text before the caret used as nearby-text context.
pub const NEARBY_CHARS: usize = 1000;
/// Hard budget for nearby text at hotkey-down; later results are dropped.
pub const NEARBY_BUDGET: Duration = Duration::from_millis(80);
/// Chars read on each side of the caret when looking for an edited dictation.
const LEARN_WINDOW: usize = 3000;
/// Longest wait for a read that is not on the hotkey path.
pub const READ_TIMEOUT: Duration = Duration::from_secs(1);
/// Check for edits this long after inserting, unless the next dictation starts first.
pub const LEARN_AFTER: Duration = Duration::from_secs(20);

/// Text around the caret of the focused control.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FieldText {
    /// Identity of the control (UIA runtime id, AT-SPI bus name + object path).
    pub id: String,
    /// Text before the caret (the whole value when the control has no caret).
    pub before: String,
    pub after: String,
}

pub trait FieldReader: Send + Sync {
    /// Up to `before` chars before the caret and `after` chars after it. `None` for password
    /// fields, controls without text, no accessibility support, or when `timeout` passes.
    fn read(&self, before: usize, after: usize, timeout: Duration) -> Option<FieldText>;

    /// Connect now instead of at the first read (AT-SPI only learns the focus from events).
    fn warm_up(&self) {}
}

/// The last char-count chars of `s`.
fn tail(s: &str, chars: usize) -> &str {
    let skip = s.chars().count().saturating_sub(chars);
    s.char_indices().nth(skip).map_or("", |(i, _)| &s[i..])
}

/// Text Nixon inserted that the user may still correct.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingEdit {
    pub inserted: String,
    pub field_id: String,
    gen: u64,
}

/// Holds at most one [`PendingEdit`]: the latest insertion.
#[derive(Default)]
pub struct EditTracker {
    pending: Mutex<Option<PendingEdit>>,
    gen: AtomicU64,
}

impl EditTracker {
    /// Remember an insertion (replacing any older one). Returns its generation for [`take_if`].
    ///
    /// [`take_if`]: EditTracker::take_if
    pub fn remember(&self, inserted: &str, field_id: String) -> u64 {
        let gen = self.gen.fetch_add(1, Ordering::SeqCst) + 1;
        *self.pending.lock().unwrap() = Some(PendingEdit {
            inserted: inserted.to_string(),
            field_id,
            gen,
        });
        gen
    }

    pub fn take(&self) -> Option<PendingEdit> {
        self.pending.lock().unwrap().take()
    }

    /// Take the pending edit only if it is still the one from generation `gen`.
    pub fn take_if(&self, gen: u64) -> Option<PendingEdit> {
        let mut p = self.pending.lock().unwrap();
        if p.as_ref().is_some_and(|p| p.gen == gen) {
            p.take()
        } else {
            None
        }
    }
}

/// What the user's edit of an insertion taught us.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Learned {
    /// The edited version of the inserted text, as it is in the field now.
    pub edited: String,
    pub corrections: Vec<Correction>,
}

/// Compare a pending insertion with a fresh read of the focused field.
pub fn check_edit(p: &PendingEdit, snap: &FieldText) -> Option<Learned> {
    if snap.id != p.field_id {
        return None;
    }
    let text = format!("{}{}", snap.before, snap.after);
    let edited = learn::locate_edit(&p.inserted, &text)?;
    let corrections = learn::corrections(&p.inserted, &edited);
    (!corrections.is_empty()).then_some(Learned {
        edited,
        corrections,
    })
}

/// Read the focused field now and check it against `p` (the timer path, off the hotkey).
pub fn check_now(reader: &dyn FieldReader, p: &PendingEdit) -> Option<Learned> {
    let snap = reader.read(LEARN_WINDOW, LEARN_WINDOW, READ_TIMEOUT)?;
    check_edit(p, &snap)
}

/// Called with what was learned, on a helper thread.
pub type LearnSink = Arc<dyn Fn(&PendingEdit, Learned) + Send + Sync>;

/// Nearby text being read at hotkey-down.
pub struct NearbyRead {
    rx: Receiver<String>,
    deadline: Instant,
}

impl NearbyRead {
    /// The nearby text if it arrives before the hotkey-down budget runs out.
    pub fn wait(self) -> Option<String> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        self.rx.recv_timeout(left).ok()
    }
}

/// Hotkey-down: one read on a helper thread serves both the nearby text (if wanted) and the
/// check of the previous insertion (if any). Returns immediately; recording is never delayed.
pub fn on_hotkey_down(
    reader: Arc<dyn FieldReader>,
    want_nearby: bool,
    pending: Option<PendingEdit>,
    sink: LearnSink,
) -> Option<NearbyRead> {
    if !want_nearby && pending.is_none() {
        return None;
    }
    let (tx, rx) = mpsc::sync_channel::<String>(1);
    let deadline = Instant::now() + NEARBY_BUDGET;
    let spawned = std::thread::Builder::new()
        .name("nixon-field-read".into())
        .spawn(move || {
            let (before, after) = match pending {
                Some(_) => (LEARN_WINDOW, LEARN_WINDOW),
                None => (NEARBY_CHARS, 0),
            };
            let Some(snap) = reader.read(before, after, READ_TIMEOUT) else {
                return;
            };
            if want_nearby {
                let near = tail(&snap.before, NEARBY_CHARS).trim();
                if !near.is_empty() {
                    let _ = tx.try_send(near.to_string());
                }
            }
            drop(tx);
            if let Some(p) = pending {
                if let Some(l) = check_edit(&p, &snap) {
                    sink(&p, l);
                }
            }
        });
    match spawned {
        Ok(_) => want_nearby.then_some(NearbyRead { rx, deadline }),
        Err(e) => {
            log::error!("spawn field reader: {e}");
            None
        }
    }
}

// ---- system reader: one worker thread around the platform backend ---------------------

struct Request {
    before: usize,
    after: usize,
    deadline: Instant,
    reply: SyncSender<Option<FieldText>>,
}

/// The platform reader. The worker (and any accessibility connection) starts on first use or
/// [`FieldReader::warm_up`], so users with both features off never touch UIA / AT-SPI.
#[derive(Default)]
pub struct SystemReader {
    tx: OnceLock<Mutex<mpsc::Sender<Request>>>,
}

/// How often to retry connecting when the accessibility backend was unavailable.
const BACKEND_RETRY: Duration = Duration::from_secs(10);

impl SystemReader {
    fn sender(&self) -> mpsc::Sender<Request> {
        self.tx
            .get_or_init(|| {
                let (tx, rx) = mpsc::channel::<Request>();
                let spawned = std::thread::Builder::new()
                    .name("nixon-field-text".into())
                    .spawn(move || worker(rx));
                if let Err(e) = spawned {
                    log::error!("spawn field text worker: {e}");
                }
                Mutex::new(tx)
            })
            .lock()
            .unwrap()
            .clone()
    }
}

fn worker(rx: Receiver<Request>) {
    let mut backend = guard(platform::Backend::new).flatten();
    let mut last_try = Some(Instant::now());
    for req in rx {
        if Instant::now() >= req.deadline {
            continue; // the caller gave up while an earlier read was slow
        }
        if backend.is_none() && last_try.is_none_or(|t| t.elapsed() >= BACKEND_RETRY) {
            last_try = Some(Instant::now());
            backend = guard(platform::Backend::new).flatten();
        }
        let result = backend
            .as_ref()
            .and_then(|b| guard(|| b.read(req.before, req.after)).flatten());
        let _ = req.reply.try_send(result);
    }
}

/// Accessibility APIs run code from other processes' providers: never let a panic in our
/// handling of their answers take the worker down.
fn guard<T>(f: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}

impl FieldReader for SystemReader {
    fn read(&self, before: usize, after: usize, timeout: Duration) -> Option<FieldText> {
        let (reply, rx) = mpsc::sync_channel(1);
        let req = Request {
            before,
            after,
            deadline: Instant::now() + timeout,
            reply,
        };
        self.sender().send(req).ok()?;
        rx.recv_timeout(timeout).ok().flatten()
    }

    fn warm_up(&self) {
        self.sender();
    }
}

/// A note for the system check when field reading can't work on this machine.
pub fn system_note() -> Option<String> {
    platform::system_note()
}

#[cfg(windows)]
mod platform {
    //! UI Automation: focused element → TextPattern(2) caret range, else ValuePattern.

    use uiautomation::patterns::{UITextPattern, UIValuePattern};
    use uiautomation::types::{TextPatternRangeEndpoint, TextUnit};
    use uiautomation::UIAutomation;

    use super::{tail, FieldText};

    pub struct Backend {
        auto: UIAutomation,
    }

    impl Backend {
        /// Initializes COM (multithreaded) on the worker thread.
        pub fn new() -> Option<Self> {
            match UIAutomation::new() {
                Ok(auto) => Some(Self { auto }),
                Err(e) => {
                    log::warn!("UI Automation unavailable: {e}");
                    None
                }
            }
        }

        pub fn read(&self, before: usize, after: usize) -> Option<FieldText> {
            let el = self.auto.get_focused_element().ok()?;
            // Unknown counts as a password: never risk reading one.
            if el.is_password().unwrap_or(true) {
                return None;
            }
            let id = el
                .get_runtime_id()
                .ok()?
                .iter()
                .map(i32::to_string)
                .collect::<Vec<_>>()
                .join(".");
            if let Ok(tp) = el.get_pattern::<UITextPattern>() {
                if let Some((b, a)) = around_caret(&tp, before, after) {
                    return Some(FieldText {
                        id,
                        before: b,
                        after: a,
                    });
                }
                // No caret (TextPattern2 missing): the start of the document.
                let max = i32::try_from(before + after).unwrap_or(i32::MAX);
                let text = tp.get_document_range().ok()?.get_text(max).ok()?;
                return Some(FieldText {
                    id,
                    before: text,
                    after: String::new(),
                });
            }
            let value = el.get_pattern::<UIValuePattern>().ok()?.get_value().ok()?;
            Some(FieldText {
                id,
                before: tail(&value, before + after).to_string(),
                after: String::new(),
            })
        }
    }

    /// Each `get_caret_range` call returns a fresh degenerate range at the caret; widen one
    /// backwards and one forwards.
    fn around_caret(tp: &UITextPattern, before: usize, after: usize) -> Option<(String, String)> {
        let chars = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
        let (_, r) = tp.get_caret_range().ok()?;
        r.move_endpoint_by_unit(
            TextPatternRangeEndpoint::Start,
            TextUnit::Character,
            -chars(before),
        )
        .ok()?;
        let b = r.get_text(-1).ok()?;
        let a = if after == 0 {
            String::new()
        } else {
            let (_, r) = tp.get_caret_range().ok()?;
            r.move_endpoint_by_unit(
                TextPatternRangeEndpoint::End,
                TextUnit::Character,
                chars(after),
            )
            .ok()?;
            r.get_text(-1).ok()?
        };
        Some((b, a))
    }

    pub fn system_note() -> Option<String> {
        None
    }
}

#[cfg(target_os = "linux")]
mod platform {
    //! AT-SPI2 over D-Bus. AT-SPI has no "get focused object" call, so a listener thread
    //! follows `object:state-changed:focused` events; reads then query that object's Text
    //! interface. Apps only expose AT-SPI when accessibility is on (see [`system_note`]).

    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use zbus::blocking::{Connection, MessageIterator};
    use zbus::message::Type as MsgType;
    use zbus::zvariant::OwnedValue;
    use zbus::MatchRule;

    use super::FieldText;

    /// Per D-Bus call; a read makes about five.
    const CALL_TIMEOUT: Duration = Duration::from_millis(300);
    /// `ATSPI_ROLE_PASSWORD_TEXT`.
    const ROLE_PASSWORD_TEXT: u32 = 40;
    /// `ATSPI_STATE_FOCUSED`, a bit index into the 64-bit state set.
    const STATE_FOCUSED: u32 = 12;
    const TEXT: &str = "org.a11y.atspi.Text";

    type Focus = Arc<Mutex<Option<(String, String)>>>;

    pub struct Backend {
        conn: Connection,
        focus: Focus,
    }

    /// Address of the accessibility bus (a separate bus started by at-spi-bus-launcher).
    fn a11y_address() -> zbus::Result<String> {
        let session = zbus::blocking::connection::Builder::session()?
            .method_timeout(CALL_TIMEOUT)
            .build()?;
        session
            .call_method(
                Some("org.a11y.Bus"),
                "/org/a11y/bus",
                Some("org.a11y.Bus"),
                "GetAddress",
                &(),
            )?
            .body()
            .deserialize::<String>()
    }

    fn connect() -> zbus::Result<(Connection, Focus)> {
        let addr = a11y_address()?;
        let conn = zbus::blocking::connection::Builder::address(addr.as_str())?
            .method_timeout(CALL_TIMEOUT)
            .build()?;
        let rule = MatchRule::builder()
            .msg_type(MsgType::Signal)
            .interface("org.a11y.atspi.Event.Object")?
            .member("StateChanged")?
            .build();
        let events = MessageIterator::for_match_rule(rule, &conn, Some(64))?;
        // Apps only emit events someone registered for. Newer registries take (s, as, s).
        let event = "object:state-changed:focused";
        register_event(&conn, &(event,))
            .or_else(|_| register_event(&conn, &(event, Vec::<String>::new(), "")))?;
        let focus: Focus = Default::default();
        let f = focus.clone();
        std::thread::Builder::new()
            .name("nixon-atspi-focus".into())
            .spawn(move || follow_focus(events, f))
            .map_err(|e| zbus::Error::Failure(e.to_string()))?;
        Ok((conn, focus))
    }

    fn register_event<B>(conn: &Connection, body: &B) -> zbus::Result<zbus::Message>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        conn.call_method(
            Some("org.a11y.atspi.Registry"),
            "/org/a11y/atspi/registry",
            Some("org.a11y.atspi.Registry"),
            "RegisterEvent",
            body,
        )
    }

    fn follow_focus(events: MessageIterator, focus: Focus) {
        for msg in events.flatten() {
            let Ok((kind, gained, _)) = msg.body().deserialize_unchecked::<(String, i32, i32)>()
            else {
                continue;
            };
            if kind != "focused" || gained != 1 {
                continue;
            }
            let h = msg.header();
            if let (Some(sender), Some(path)) = (h.sender(), h.path()) {
                *focus.lock().unwrap() = Some((sender.to_string(), path.to_string()));
            }
        }
    }

    impl Backend {
        pub fn new() -> Option<Self> {
            match connect() {
                Ok((conn, focus)) => Some(Self { conn, focus }),
                Err(e) => {
                    log::warn!("AT-SPI unavailable: {e}");
                    None
                }
            }
        }

        fn call<B>(
            &self,
            dest: &str,
            path: &str,
            iface: &str,
            method: &str,
            body: &B,
        ) -> Option<zbus::Message>
        where
            B: serde::Serialize + zbus::zvariant::DynamicType,
        {
            self.conn
                .call_method(Some(dest), path, Some(iface), method, body)
                .ok()
        }

        fn text_prop(&self, dest: &str, path: &str, name: &str) -> Option<i32> {
            let m = self.call(
                dest,
                path,
                "org.freedesktop.DBus.Properties",
                "Get",
                &(TEXT, name),
            )?;
            let v: OwnedValue = m.body().deserialize().ok()?;
            i32::try_from(v).ok()
        }

        fn get_text(&self, dest: &str, path: &str, start: i32, end: i32) -> Option<String> {
            if start >= end {
                return Some(String::new());
            }
            let m = self.call(dest, path, TEXT, "GetText", &(start, end))?;
            m.body().deserialize::<String>().ok()
        }

        pub fn read(&self, before: usize, after: usize) -> Option<FieldText> {
            let (dest, path) = self.focus.lock().unwrap().clone()?;
            let acc = "org.a11y.atspi.Accessible";
            let role: u32 = self
                .call(&dest, &path, acc, "GetRole", &())?
                .body()
                .deserialize()
                .ok()?;
            if role == ROLE_PASSWORD_TEXT {
                return None;
            }
            // The last focus event may be stale (focus moved to an app without AT-SPI).
            let state: Vec<u32> = self
                .call(&dest, &path, acc, "GetState", &())?
                .body()
                .deserialize()
                .ok()?;
            if state.first().is_none_or(|w| w & (1 << STATE_FOCUSED) == 0) {
                return None;
            }
            let count = self.text_prop(&dest, &path, "CharacterCount")?;
            let caret = match self.text_prop(&dest, &path, "CaretOffset")? {
                c if c < 0 || c > count => count,
                c => c,
            };
            let n = |x: usize| i32::try_from(x).unwrap_or(i32::MAX);
            let start = caret.saturating_sub(n(before)).max(0);
            let end = caret.saturating_add(n(after)).min(count);
            Some(FieldText {
                before: self.get_text(&dest, &path, start, caret)?,
                after: self.get_text(&dest, &path, caret, end)?,
                id: format!("{dest}{path}"),
            })
        }
    }

    /// `org.a11y.Status.IsEnabled`: toolkits only expose their widgets when it is on.
    fn is_enabled() -> Option<bool> {
        let c = zbus::blocking::connection::Builder::session()
            .ok()?
            .method_timeout(CALL_TIMEOUT)
            .build()
            .ok()?;
        let m = c
            .call_method(
                Some("org.a11y.Bus"),
                "/org/a11y/bus",
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &("org.a11y.Status", "IsEnabled"),
            )
            .ok()?;
        let v: OwnedValue = m.body().deserialize().ok()?;
        bool::try_from(v).ok()
    }

    pub fn system_note() -> Option<String> {
        let enabled = a11y_address().ok().map(|_| is_enabled().unwrap_or(false));
        match enabled {
            None => Some(
                "Accessibility bus (AT-SPI) not found: \"Read nearby text\" and \"Learn from my \
                 edits\" can't see text fields. Install at-spi2-core."
                    .into(),
            ),
            Some(false) => Some(
                "Accessibility is off, so most apps don't share their text with Nixon (needed \
                 for \"Read nearby text\" and \"Learn from my edits\"). Turn it on with \
                 `gsettings set org.gnome.desktop.interface toolkit-accessibility true` and log \
                 in again. Chrome, Slack and VS Code also need --force-renderer-accessibility."
                    .into(),
            ),
            Some(true) => None,
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::FieldText;

    pub struct Backend;

    impl Backend {
        pub fn new() -> Option<Self> {
            None
        }

        pub fn read(&self, _: usize, _: usize) -> Option<FieldText> {
            None
        }
    }

    pub fn system_note() -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns a fixed snapshot after a delay, counting calls.
    struct FakeReader {
        snap: Option<FieldText>,
        delay: Duration,
        calls: Mutex<Vec<(usize, usize)>>,
    }

    impl FakeReader {
        fn new(snap: Option<FieldText>, delay: Duration) -> Arc<Self> {
            Arc::new(Self {
                snap,
                delay,
                calls: Mutex::new(vec![]),
            })
        }
    }

    impl FieldReader for FakeReader {
        fn read(&self, before: usize, after: usize, _: Duration) -> Option<FieldText> {
            self.calls.lock().unwrap().push((before, after));
            std::thread::sleep(self.delay);
            self.snap.clone()
        }
    }

    fn snap(id: &str, before: &str, after: &str) -> FieldText {
        FieldText {
            id: id.into(),
            before: before.into(),
            after: after.into(),
        }
    }

    fn pending(inserted: &str, field: &str) -> PendingEdit {
        let t = EditTracker::default();
        t.remember(inserted, field.into());
        t.take().unwrap()
    }

    type Seen = Arc<Mutex<Vec<(PendingEdit, Learned)>>>;

    fn sink() -> (LearnSink, Seen) {
        let seen: Seen = Default::default();
        let s = seen.clone();
        (
            Arc::new(move |p: &PendingEdit, l| s.lock().unwrap().push((p.clone(), l))),
            seen,
        )
    }

    fn wait_for(seen: &Seen) {
        let t = Instant::now();
        while seen.lock().unwrap().is_empty() && t.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn tail_counts_chars() {
        assert_eq!(tail("héllo", 3), "llo");
        assert_eq!(tail("hé", 5), "hé");
        assert_eq!(tail("abc", 0), "");
    }

    #[test]
    fn tracker_keeps_latest_and_respects_generation() {
        let t = EditTracker::default();
        let g1 = t.remember("one", "f".into());
        let g2 = t.remember("two", "f".into());
        assert_eq!(
            t.take_if(g1),
            None,
            "an older timer must not steal a newer insertion"
        );
        let p = t.take_if(g2).unwrap();
        assert_eq!(p.inserted, "two");
        assert_eq!(t.take(), None);
    }

    #[test]
    fn check_edit_needs_same_field_and_a_correction() {
        let p = pending("Ask tory about it.", "field-1");
        let edited = snap("field-1", "Hi. Ask Tauri ab", "out it.\nBye");
        let l = check_edit(&p, &edited).unwrap();
        assert_eq!(l.edited, "Ask Tauri about it.");
        assert_eq!(l.corrections[0].corrected, "Tauri");
        assert_eq!(l.corrections[0].heard, "tory");

        assert_eq!(
            check_edit(&p, &snap("field-2", "Ask Tauri about it.", "")),
            None
        );
        assert_eq!(
            check_edit(&p, &snap("field-1", "Ask tory about it.", "")),
            None
        );
    }

    #[test]
    fn hotkey_down_without_work_reads_nothing() {
        let r = FakeReader::new(Some(snap("f", "x", "")), Duration::ZERO);
        let (s, _) = sink();
        assert!(on_hotkey_down(r.clone(), false, None, s).is_none());
        std::thread::sleep(Duration::from_millis(20));
        assert!(r.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn nearby_text_is_the_tail_before_the_caret() {
        let long = format!("{}Hi Priya", "x".repeat(2000));
        let r = FakeReader::new(Some(snap("f", &long, " after")), Duration::ZERO);
        let (s, _) = sink();
        let near = on_hotkey_down(r.clone(), true, None, s)
            .unwrap()
            .wait()
            .unwrap();
        assert_eq!(near.chars().count(), NEARBY_CHARS);
        assert!(near.ends_with("Hi Priya"));
        assert_eq!(r.calls.lock().unwrap()[0], (NEARBY_CHARS, 0));
    }

    #[test]
    fn slow_read_misses_the_budget_but_still_learns() {
        let r = FakeReader::new(
            Some(snap("f", "Ask Tauri about it.", "")),
            NEARBY_BUDGET * 3,
        );
        let (s, seen) = sink();
        let t = Instant::now();
        let near = on_hotkey_down(r, true, Some(pending("Ask tory about it.", "f")), s).unwrap();
        assert_eq!(near.wait(), None);
        assert!(
            t.elapsed() < NEARBY_BUDGET * 2,
            "must give up at the budget"
        );
        wait_for(&seen);
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0].0.inserted, "Ask tory about it.");
        assert_eq!(seen[0].1.edited, "Ask Tauri about it.");
    }

    #[test]
    fn learning_alone_returns_no_nearby_text() {
        let r = FakeReader::new(Some(snap("f", "Ask Tauri about it.", "")), Duration::ZERO);
        let (s, seen) = sink();
        assert!(on_hotkey_down(
            r.clone(),
            false,
            Some(pending("Ask tory about it.", "f")),
            s
        )
        .is_none());
        wait_for(&seen);
        assert_eq!(seen.lock().unwrap().len(), 1);
        assert_eq!(r.calls.lock().unwrap()[0], (LEARN_WINDOW, LEARN_WINDOW));
    }

    #[test]
    fn check_now_reads_a_wide_window() {
        let r = FakeReader::new(Some(snap("f", "Ask Tauri about it.", "")), Duration::ZERO);
        let l = check_now(r.as_ref(), &pending("Ask tory about it.", "f")).unwrap();
        assert_eq!(l.corrections.len(), 1);
        assert_eq!(r.calls.lock().unwrap()[0], (LEARN_WINDOW, LEARN_WINDOW));
    }

    #[test]
    fn unreadable_field_gives_nothing() {
        let r = FakeReader::new(None, Duration::ZERO);
        let (s, seen) = sink();
        let near = on_hotkey_down(r, true, Some(pending("a b", "f")), s).unwrap();
        assert_eq!(near.wait(), None);
        std::thread::sleep(Duration::from_millis(20));
        assert!(seen.lock().unwrap().is_empty());
    }

    #[test]
    fn system_reader_times_out_quietly() {
        // No display/a11y bus in CI: the real reader must answer None within its timeout.
        let r = SystemReader::default();
        let t = Instant::now();
        let _ = r.read(10, 0, Duration::from_millis(50));
        assert!(t.elapsed() < Duration::from_millis(500));
    }
}
