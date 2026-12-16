//! The dictation pipeline, independent of any OS: audio clip in, final text out.
//!
//! ```text
//! hotkey down ─► Engine::begin (classify app, pick tone, pre-spawn LLM)
//! hotkey up   ─► Engine::finish_dictation / finish_command
//!                 audio prep ─► STT ─► rules cleanup ─► LLM cleanup (guarded, with timeout)
//!                 ─► dictionary ─► developer mode ─► snippets ─► Outcome
//! ```
//! Inserting the text, saving history and sounds are the shell's job.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::audio::{self, AudioClip};
use crate::cleanup::{prompt, rules, CleanupRequest};
use crate::context::{self, AppCategory, AppContext};
use crate::dictionary::{self, DictEntry};
use crate::hotkey::Mode;
use crate::llm::{Llm, Prepared};
use crate::settings::Settings;
use crate::snippets::{self, Snippet};
use crate::store::HistoryEntry;
use crate::stt::{SttOptions, Transcriber};
use crate::styles::{self, Tone};
use crate::{devmode, Result};

/// Shortest clip worth sending to STT.
const MIN_CLIP_MS: u64 = 250;

pub struct Engine {
    pub settings: Settings,
    pub stt: Arc<dyn Transcriber>,
    pub llm: Arc<dyn Llm>,
    pub dictionary: Vec<DictEntry>,
    pub snippets: Vec<Snippet>,
}

/// One recording in flight, created at hotkey-down.
pub struct Session {
    pub mode: Mode,
    pub ctx: AppContext,
    pub category: AppCategory,
    pub tone: Tone,
    started: Instant,
    prepared: Option<Box<dyn Prepared>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Timings {
    pub stt_ms: u64,
    pub llm_ms: u64,
    /// From `finish_*` call (key release) to final text.
    pub total_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    pub raw: String,
    /// Final text to insert. Empty means nothing to insert.
    pub text: String,
    pub category: Option<AppCategory>,
    pub used_llm: bool,
    /// Why the LLM result was not used, for the log and the history view.
    pub llm_note: Option<String>,
    pub audio_ms: u64,
    pub timings: Timings,
}

impl Engine {
    /// Call at hotkey-down. Never fails: LLM spawn errors just mean rules-only cleanup.
    pub fn begin(&self, mode: Mode, ctx: AppContext) -> Session {
        let category = context::classify(&ctx, &self.settings.app_overrides);
        let tone = styles::tone_for(&ctx, category, &self.settings);
        let disabled =
            context::find_override(&ctx, &self.settings.app_overrides).is_some_and(|o| o.disabled);
        let system = match mode {
            Mode::Command => prompt::command_system_prompt(),
            _ => prompt::cleanup_system_prompt(&self.request("", category, tone, &ctx)),
        };
        let prepared = if disabled {
            None
        } else {
            self.llm.prepare(&system).ok()
        };
        Session {
            mode,
            ctx,
            category,
            tone,
            started: Instant::now(),
            prepared,
        }
    }

    fn request<'a>(
        &'a self,
        raw: &'a str,
        category: AppCategory,
        tone: Tone,
        ctx: &'a AppContext,
    ) -> CleanupRequest<'a> {
        CleanupRequest {
            raw,
            category,
            tone,
            dictionary: &self.dictionary,
            developer_mode: self.settings.developer_mode || category == AppCategory::Code,
            nearby_text: ctx.nearby_text.as_deref(),
            language: &self.settings.language,
        }
    }

    fn timeout(&self) -> Duration {
        Duration::from_millis(self.settings.llm.timeout_ms.max(200))
    }

    /// Prepare audio and run STT. Returns `None` for silence/too-short clips.
    fn transcribe(&self, clip: &AudioClip, ctx: &AppContext) -> Result<Option<(String, u64)>> {
        let mut clip = audio::resample_to_16k(clip);
        if self.settings.whisper_mode {
            audio::normalize(&mut clip, 0.9);
        }
        let clip = audio::trim_silence(&clip);
        if clip.duration_ms() < MIN_CLIP_MS || audio::is_silent(&clip) {
            return Ok(None);
        }
        let mut prompt = dictionary::vocabulary_hint(&self.dictionary);
        let names = context_names(ctx);
        if !names.is_empty() {
            if !prompt.is_empty() {
                prompt.push_str(", ");
            }
            prompt.push_str(&names);
        }
        let t = Instant::now();
        let tr = self.stt.transcribe(
            &clip,
            &SttOptions {
                language: self.settings.language.clone(),
                prompt,
            },
        )?;
        let text = tr.text.trim().to_string();
        Ok((!text.is_empty()).then_some((text, t.elapsed().as_millis() as u64)))
    }

    pub fn finish_dictation(&self, session: Session, clip: &AudioClip) -> Result<Outcome> {
        let t0 = Instant::now();
        let mut out = Outcome {
            category: Some(session.category),
            audio_ms: clip.duration_ms(),
            ..Default::default()
        };
        let Some((raw, stt_ms)) = self.transcribe(clip, &session.ctx)? else {
            return Ok(out);
        };
        out.timings.stt_ms = stt_ms;
        out.raw = raw.clone();

        // A whole utterance that is just a snippet trigger skips cleanup entirely.
        let expanded = snippets::expand(&raw, &self.snippets);
        // `expand` returns exactly the expansion when the whole utterance is a trigger.
        if expanded != raw && self.snippets.iter().any(|s| s.expansion == expanded) {
            out.text = expanded;
            out.timings.total_ms = t0.elapsed().as_millis() as u64;
            return Ok(out);
        }

        let req = self.request(&raw, session.category, session.tone, &session.ctx);
        let ruled = rules::clean(&req);
        let mut text = ruled.clone();
        if let Some(p) = session.prepared {
            let t = Instant::now();
            match p.finish(&prompt::cleanup_user_message(&req), self.timeout()) {
                Ok(llm_text) => match prompt::accept_cleanup(&raw, &llm_text) {
                    Some(t) => {
                        text = t;
                        out.used_llm = true;
                    }
                    None => out.llm_note = Some("LLM output rejected by guard".into()),
                },
                Err(e) => out.llm_note = Some(e.to_string()),
            }
            out.timings.llm_ms = t.elapsed().as_millis() as u64;
        }
        // Snippets first, so dictionary/dev-mode rewrites can't break a trigger phrase.
        text = snippets::expand(&text, &self.snippets);
        text = dictionary::apply(&text, &self.dictionary);
        if req.developer_mode {
            text = devmode::apply(&text);
        }
        out.text = text;
        out.timings.total_ms = t0.elapsed().as_millis() as u64;
        Ok(out)
    }

    /// Command mode: `selection` is the text that was selected at hotkey-down (None = ask a question).
    pub fn finish_command(
        &self,
        session: Session,
        clip: &AudioClip,
        selection: Option<&str>,
    ) -> Result<Outcome> {
        let t0 = Instant::now();
        let mut out = Outcome {
            category: Some(session.category),
            audio_ms: clip.duration_ms(),
            ..Default::default()
        };
        let Some((raw, stt_ms)) = self.transcribe(clip, &session.ctx)? else {
            return Ok(out);
        };
        out.timings.stt_ms = stt_ms;
        out.raw = raw.clone();
        let selection = selection.filter(|s| !s.trim().is_empty());
        match session.prepared {
            Some(p) => {
                let t = Instant::now();
                // Commands are allowed more time than cleanup: they rewrite or answer.
                match p.finish(
                    &prompt::command_user_message(selection, &raw),
                    self.timeout() * 3,
                ) {
                    Ok(r) if !r.trim().is_empty() => {
                        out.text = r.trim().to_string();
                        out.used_llm = true;
                    }
                    Ok(_) => out.llm_note = Some("empty LLM response".into()),
                    Err(e) => out.llm_note = Some(e.to_string()),
                }
                out.timings.llm_ms = t.elapsed().as_millis() as u64;
            }
            None => out.llm_note = Some("command mode needs an LLM provider".into()),
        }
        out.timings.total_ms = t0.elapsed().as_millis() as u64;
        Ok(out)
    }

    /// How long ago the session started (for the pill timer and audio length sanity checks).
    pub fn elapsed(session: &Session) -> Duration {
        session.started.elapsed()
    }
}

impl Outcome {
    pub fn history_entry(&self, ctx: &AppContext, kind: &str, now_ms: i64) -> HistoryEntry {
        HistoryEntry {
            id: 0,
            created_at: now_ms,
            raw: self.raw.clone(),
            cleaned: self.text.clone(),
            app: if ctx.process.is_empty() {
                ctx.window_title.clone()
            } else {
                ctx.process.clone()
            },
            category: self
                .category
                .and_then(|c| serde_json::to_value(c).ok())
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_default(),
            duration_ms: self.audio_ms,
            words: self.text.split_whitespace().count() as u32,
            kind: kind.into(),
            audio_path: None,
            stt_ms: self.timings.stt_ms,
            llm_ms: self.timings.llm_ms,
            total_ms: self.timings.total_ms,
            used_llm: self.used_llm,
        }
    }
}

/// Capitalized words from on-screen text (names, products) to bias STT spelling. Max 30.
pub fn proper_nouns(text: &str) -> String {
    let mut seen: Vec<&str> = Vec::new();
    let mut prev_end_of_sentence = true;
    for w in text.split_whitespace() {
        let clean = w.trim_matches(|c: char| !c.is_alphanumeric());
        let starts_upper = clean.chars().next().is_some_and(char::is_uppercase);
        if starts_upper && !prev_end_of_sentence && clean.len() > 1 && !seen.contains(&clean) {
            seen.push(clean);
            if seen.len() >= 30 {
                break;
            }
        }
        prev_end_of_sentence = w.ends_with(['.', '!', '?', ':']);
    }
    seen.join(", ")
}

/// Words in window titles that are capitalized but are not names.
const TITLE_STOPWORDS: &[&str] = &[
    "re", "fw", "fwd", "inbox", "new", "untitled", "document", "draft", "home", "chat", "message",
    "messages", "settings", "the", "a", "an", "and", "of", "for", "to", "in", "on", "with",
];

/// Names from the window title ("Priya Sharma | Tauri roadmap - Slack" → Priya, Sharma, Tauri).
/// The last " - " part is usually the app's own name, so it is skipped. Max 10.
fn title_names(title: &str) -> Vec<String> {
    let title = [" | ", " — ", " – ", " · "]
        .iter()
        .fold(title.to_string(), |t, sep| t.replace(sep, " - "));
    let mut parts: Vec<&str> = title
        .split(" - ")
        .filter(|p| !p.trim().is_empty())
        .collect();
    if parts.len() > 1 {
        parts.pop();
    }
    let mut out: Vec<String> = Vec::new();
    for w in parts.iter().flat_map(|p| p.split_whitespace()) {
        let core = w.trim_matches(|c: char| !c.is_alphanumeric());
        let name_like = core.chars().count() > 1
            && core.chars().next().is_some_and(char::is_uppercase)
            && core.chars().all(char::is_alphanumeric)
            && !TITLE_STOPWORDS.contains(&core.to_lowercase().as_str());
        if name_like && !out.iter().any(|o| o == core) {
            out.push(core.to_string());
            if out.len() >= 10 {
                break;
            }
        }
    }
    out
}

/// STT prompt names: proper nouns from nearby text, then from the window title.
fn context_names(ctx: &AppContext) -> String {
    let nearby = ctx
        .nearby_text
        .as_deref()
        .map(proper_nouns)
        .unwrap_or_default();
    let mut names: Vec<String> = nearby
        .split(", ")
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .collect();
    for n in title_names(&ctx.window_title) {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    names.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::NoLlm;
    use crate::stt::Transcript;
    use crate::Error;
    use std::sync::Mutex;

    struct FakeStt(String);
    impl Transcriber for FakeStt {
        fn transcribe(&self, _: &AudioClip, _: &SttOptions) -> Result<Transcript> {
            Ok(Transcript {
                text: self.0.clone(),
                language: None,
            })
        }
    }

    /// Records the system prompt and returns a canned reply (or an error).
    struct FakeLlm {
        reply: Result<String>,
        seen_user: Arc<Mutex<Vec<String>>>,
    }
    struct FakePrepared(std::result::Result<String, String>, Arc<Mutex<Vec<String>>>);
    impl Prepared for FakePrepared {
        fn finish(self: Box<Self>, user: &str, _: Duration) -> Result<String> {
            self.1.lock().unwrap().push(user.to_string());
            self.0.map_err(Error::Llm)
        }
    }
    impl Llm for FakeLlm {
        fn prepare(&self, _system: &str) -> Result<Box<dyn Prepared>> {
            let r = match &self.reply {
                Ok(s) => Ok(s.clone()),
                Err(e) => Err(e.to_string()),
            };
            Ok(Box::new(FakePrepared(r, self.seen_user.clone())))
        }
    }

    fn speech() -> AudioClip {
        // 1 s of a 220 Hz tone at 16 kHz: "not silent".
        let samples = (0..16000)
            .map(|i| (i as f32 * 220.0 * std::f32::consts::TAU / 16000.0).sin() * 0.5)
            .collect();
        AudioClip {
            samples,
            sample_rate: 16000,
        }
    }

    fn engine(stt: &str, llm: Arc<dyn Llm>) -> Engine {
        Engine {
            settings: Settings::default(),
            stt: Arc::new(FakeStt(stt.into())),
            llm,
            dictionary: vec![],
            snippets: vec![],
        }
    }

    #[test]
    fn uses_llm_result() {
        let seen = Arc::new(Mutex::new(vec![]));
        let e = engine(
            "meet at 2 actually 3pm",
            Arc::new(FakeLlm {
                reply: Ok("Meet at 3pm.".into()),
                seen_user: seen.clone(),
            }),
        );
        let s = e.begin(Mode::PushToTalk, AppContext::default());
        let o = e.finish_dictation(s, &speech()).unwrap();
        assert_eq!(o.raw, "meet at 2 actually 3pm");
        assert_eq!(o.text, "Meet at 3pm.");
        assert!(o.used_llm);
        assert!(seen.lock().unwrap()[0].contains("meet at 2 actually 3pm"));
    }

    #[test]
    fn falls_back_to_rules_on_llm_error() {
        let e = engine(
            "hello there",
            Arc::new(FakeLlm {
                reply: Err(Error::Llm("boom".into())),
                seen_user: Default::default(),
            }),
        );
        let s = e.begin(Mode::PushToTalk, AppContext::default());
        let o = e.finish_dictation(s, &speech()).unwrap();
        assert!(!o.used_llm);
        assert!(!o.text.is_empty());
        assert!(o.llm_note.unwrap().contains("boom"));
    }

    #[test]
    fn rules_only_provider() {
        let e = engine("hello there", Arc::new(NoLlm));
        let o = e
            .finish_dictation(e.begin(Mode::PushToTalk, AppContext::default()), &speech())
            .unwrap();
        assert!(!o.used_llm);
        assert!(o.text.to_lowercase().contains("hello there"));
    }

    #[test]
    fn silence_yields_nothing() {
        let e = engine("thank you", Arc::new(NoLlm));
        let quiet = AudioClip {
            samples: vec![0.0; 16000],
            sample_rate: 16000,
        };
        let o = e
            .finish_dictation(e.begin(Mode::PushToTalk, AppContext::default()), &quiet)
            .unwrap();
        assert_eq!(o.text, "");
        assert_eq!(o.raw, "");
    }

    #[test]
    fn whole_utterance_snippet_skips_llm() {
        let seen = Arc::new(Mutex::new(vec![]));
        let mut e = engine(
            "My calendar link.",
            Arc::new(FakeLlm {
                reply: Ok("WRONG".into()),
                seen_user: seen.clone(),
            }),
        );
        e.snippets.push(Snippet {
            id: 1,
            trigger: "my calendar link".into(),
            expansion: "https://cal.com/x".into(),
        });
        let o = e.finish_dictation(e.begin(Mode::PushToTalk, AppContext::default()), &speech());
        let o = o.unwrap();
        assert_eq!(o.text, "https://cal.com/x");
        assert!(seen.lock().unwrap().is_empty());
    }

    #[test]
    fn dictionary_cannot_break_snippet_trigger() {
        // "calendar" -> "Kalendar" in the dictionary must not stop the trigger from matching.
        let mut e = engine(
            "Here is my calendar link.",
            Arc::new(FakeLlm {
                reply: Ok("Here is my calendar link.".into()),
                seen_user: Default::default(),
            }),
        );
        e.snippets.push(Snippet {
            id: 1,
            trigger: "my calendar link".into(),
            expansion: "https://cal.com/x".into(),
        });
        e.dictionary.push(DictEntry {
            word: "Kalendar".into(),
            sounds_like: vec!["calendar".into()],
            ..Default::default()
        });
        let o = e
            .finish_dictation(e.begin(Mode::PushToTalk, AppContext::default()), &speech())
            .unwrap();
        assert!(o.text.contains("https://cal.com/x"), "{}", o.text);
    }

    #[test]
    fn command_mode_with_selection() {
        let seen = Arc::new(Mutex::new(vec![]));
        let e = engine(
            "make this shorter",
            Arc::new(FakeLlm {
                reply: Ok("Short.".into()),
                seen_user: seen.clone(),
            }),
        );
        let s = e.begin(Mode::Command, AppContext::default());
        let o = e
            .finish_command(s, &speech(), Some("A very long sentence."))
            .unwrap();
        assert_eq!(o.text, "Short.");
        let u = &seen.lock().unwrap()[0];
        assert!(u.contains("A very long sentence.") && u.contains("make this shorter"));
    }

    #[test]
    fn command_mode_without_llm_inserts_nothing() {
        let e = engine("make this shorter", Arc::new(NoLlm));
        let o = e
            .finish_command(
                e.begin(Mode::Command, AppContext::default()),
                &speech(),
                Some("x"),
            )
            .unwrap();
        assert_eq!(o.text, "");
        assert!(o.llm_note.is_some());
    }

    #[test]
    fn disabled_app_override_skips_llm() {
        let seen = Arc::new(Mutex::new(vec![]));
        let mut e = engine(
            "hi",
            Arc::new(FakeLlm {
                reply: Ok("X".into()),
                seen_user: seen.clone(),
            }),
        );
        e.settings.app_overrides.push(crate::settings::AppOverride {
            matcher: "keepass".into(),
            category: AppCategory::Other,
            tone: None,
            disabled: true,
        });
        let ctx = AppContext {
            process: "KeePassXC".into(),
            ..Default::default()
        };
        let o = e
            .finish_dictation(e.begin(Mode::PushToTalk, ctx), &speech())
            .unwrap();
        assert!(!o.used_llm);
        assert!(seen.lock().unwrap().is_empty());
    }

    /// Records the STT prompt it was given.
    struct PromptStt(Arc<Mutex<Vec<String>>>);
    impl Transcriber for PromptStt {
        fn transcribe(&self, _: &AudioClip, o: &SttOptions) -> Result<Transcript> {
            self.0.lock().unwrap().push(o.prompt.clone());
            Ok(Transcript {
                text: "hi".into(),
                language: None,
            })
        }
    }

    fn stt_prompt(ctx: AppContext) -> String {
        let seen = Arc::new(Mutex::new(vec![]));
        let mut e = engine("", Arc::new(NoLlm));
        e.stt = Arc::new(PromptStt(seen.clone()));
        e.finish_dictation(e.begin(Mode::PushToTalk, ctx), &speech())
            .unwrap();
        let p = seen.lock().unwrap()[0].clone();
        p
    }

    #[test]
    fn stt_prompt_uses_window_title_names() {
        let p = stt_prompt(AppContext {
            process: "slack".into(),
            window_title: "Priya Sharma | Tauri roadmap - Slack".into(),
            nearby_text: None,
        });
        assert_eq!(p, "Priya, Sharma, Tauri");

        let p = stt_prompt(AppContext {
            window_title: "Inbox - austin@example.com - Mozilla Thunderbird".into(),
            ..Default::default()
        });
        assert_eq!(p, "", "generic title words and the app name are not names");

        // nearby text first, title names added without repeats
        let p = stt_prompt(AppContext {
            window_title: "Re: Okuno budget - Outlook".into(),
            nearby_text: Some("Thanks, see you Okuno and Priya.".into()),
            ..Default::default()
        });
        assert_eq!(p, "Okuno, Priya");
    }

    #[test]
    fn proper_nouns_skip_sentence_starts() {
        let n = proper_nouns("Hey Austin, did Priya send the Tauri doc? Thanks. The end");
        assert_eq!(n, "Austin, Priya, Tauri");
    }

    #[test]
    fn history_entry_counts_words() {
        let o = Outcome {
            raw: "a b".into(),
            text: "A b c.".into(),
            audio_ms: 900,
            ..Default::default()
        };
        let h = o.history_entry(
            &AppContext {
                process: "slack".into(),
                ..Default::default()
            },
            "dictation",
            5,
        );
        assert_eq!(h.words, 3);
        let o = Outcome {
            category: Some(AppCategory::PersonalMessage),
            ..o
        };
        assert_eq!(
            o.history_entry(&AppContext::default(), "dictation", 5)
                .category,
            "personal-message"
        );
        assert_eq!(h.app, "slack");
    }
}
