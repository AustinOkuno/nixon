//! Settings → `Engine`: pick the STT and LLM backends and enforce local-only mode.
//! The choice is a pure function ([`plan`]) so the privacy rules are unit-tested.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use nixon_core::audio::AudioClip;
use nixon_core::llm::claude_cli::ClaudeCli;
use nixon_core::llm::openai::OpenAiCompatible;
use nixon_core::llm::{Llm, NoLlm};
use nixon_core::pipeline::Engine;
use nixon_core::settings::{LlmProvider, Settings, SttProvider};
use nixon_core::store::Store;
use nixon_core::stt::cloud::CloudTranscriber;
use nixon_core::stt::{SttOptions, Transcriber, Transcript};
use nixon_core::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SttChoice {
    Local,
    Cloud,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LlmChoice {
    ClaudeCli,
    OpenAi,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub stt: SttChoice,
    pub llm: LlmChoice,
    /// Why a setting was overridden (shown in system_check notes).
    pub notes: Vec<String>,
}

pub fn plan(s: &Settings) -> Plan {
    let local_only = s.privacy.local_only;
    let mut notes = Vec::new();
    let stt = match s.stt.provider {
        SttProvider::Cloud if local_only && !is_local_url(&s.stt.cloud_url) => {
            notes
                .push("Local-only mode: using the local speech model instead of cloud STT.".into());
            SttChoice::Local
        }
        SttProvider::Cloud => SttChoice::Cloud,
        SttProvider::Local => SttChoice::Local,
    };
    let llm = match s.llm.provider {
        LlmProvider::RulesOnly => LlmChoice::None,
        LlmProvider::ClaudeCli if local_only => {
            notes.push(
                "Local-only mode: Claude Code sends text to Anthropic, so cleanup is rules-only."
                    .into(),
            );
            LlmChoice::None
        }
        LlmProvider::ClaudeCli => LlmChoice::ClaudeCli,
        LlmProvider::OpenAiCompatible if local_only && !is_local_url(&s.llm.openai_url) => {
            notes.push(
                "Local-only mode: the LLM URL is not on this machine, so cleanup is rules-only."
                    .into(),
            );
            LlmChoice::None
        }
        LlmProvider::OpenAiCompatible => LlmChoice::OpenAi,
    };
    Plan { stt, llm, notes }
}

/// True when the URL's host is this machine (localhost, 127.0.0.0/8, ::1).
pub fn is_local_url(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if let Some(v6) = host_port.strip_prefix('[') {
        v6.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    let host = host.to_ascii_lowercase();
    host == "localhost"
        || host.ends_with(".localhost")
        || host == "::1"
        || host
            .parse::<std::net::Ipv4Addr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// Transcriber that always fails with a fixed reason (e.g. model missing), so the pill
/// shows a useful error instead of the app refusing to start.
struct Unavailable(String);

impl Transcriber for Unavailable {
    fn transcribe(&self, _: &AudioClip, _: &SttOptions) -> Result<Transcript> {
        Err(Error::Stt(self.0.clone()))
    }
}

pub fn model_path(models_dir: &Path, s: &Settings) -> std::path::PathBuf {
    models_dir.join(&s.stt.local_model)
}

/// Build the engine. Returns the engine plus notes for the system check.
pub fn build(s: &Settings, store: &Store, models_dir: &Path) -> (Engine, Vec<String>) {
    let p = plan(s);
    let mut notes = p.notes;
    let stt: Arc<dyn Transcriber> = match p.stt {
        SttChoice::Cloud => {
            let api_key = if s.stt.cloud_api_key.is_empty() {
                std::env::var("NIXON_STT_API_KEY").unwrap_or_default()
            } else {
                s.stt.cloud_api_key.clone()
            };
            Arc::new(CloudTranscriber {
                url: s.stt.cloud_url.clone(),
                model: s.stt.cloud_model.clone(),
                api_key,
            })
        }
        SttChoice::Local => {
            let path = model_path(models_dir, s);
            if !path.exists() {
                let msg = format!(
                    "Speech model {} is not downloaded yet (Settings → Model).",
                    s.stt.local_model
                );
                notes.push(msg.clone());
                Arc::new(Unavailable(msg))
            } else {
                match cached_local(&path, local_transcriber) {
                    Ok(t) => t,
                    Err(e) => {
                        let msg = format!("Could not load the speech model: {e}");
                        notes.push(msg.clone());
                        Arc::new(Unavailable(msg))
                    }
                }
            }
        }
    };
    let llm: Arc<dyn Llm> = match p.llm {
        LlmChoice::ClaudeCli => Arc::new(ClaudeCli {
            bin: s.llm.claude_bin.clone(),
            model: s.llm.claude_model.clone(),
        }),
        LlmChoice::OpenAi => Arc::new(OpenAiCompatible {
            url: s.llm.openai_url.clone(),
            model: s.llm.openai_model.clone(),
            api_key: s.llm.openai_api_key.clone(),
        }),
        LlmChoice::None => Arc::new(NoLlm),
    };
    let dictionary = store.list_dictionary().unwrap_or_else(|e| {
        log::error!("loading dictionary: {e}");
        Vec::new()
    });
    let snippets = store.list_snippets().unwrap_or_else(|e| {
        log::error!("loading snippets: {e}");
        Vec::new()
    });
    (
        Engine {
            settings: s.clone(),
            stt,
            llm,
            dictionary,
            snippets,
        },
        notes,
    )
}

/// The loaded local model, keyed by path and file identity. `build` runs on every settings
/// save and dictionary edit; reloading whisper each time froze the UI thread for seconds and
/// briefly held two copies of the model in memory.
type LocalCache = Option<(PathBuf, Option<(u64, SystemTime)>, Arc<dyn Transcriber>)>;
static LOCAL_STT: Mutex<LocalCache> = Mutex::new(None);

fn file_id(path: &Path) -> Option<(u64, SystemTime)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.len(), m.modified().ok()?))
}

fn cached_local(
    path: &Path,
    load: impl FnOnce(&Path) -> nixon_core::Result<Arc<dyn Transcriber>>,
) -> nixon_core::Result<Arc<dyn Transcriber>> {
    let id = file_id(path);
    let mut cache = LOCAL_STT.lock().unwrap();
    if let Some((p, i, t)) = cache.as_ref() {
        if p == path && *i == id {
            return Ok(t.clone());
        }
    }
    *cache = None; // drop the old model before loading the next one

    // whisper.cpp can kill the process outright (e.g. SIGILL on a CPU without the SIMD
    // instructions it was built for). A marker written before loading and removed after lets
    // the next launch notice that and start without the model instead of crashing forever.
    let marker = crash_marker(path);
    let stamp = format!("{id:?}");
    if std::fs::read_to_string(&marker).is_ok_and(|m| m == stamp) {
        return Err(nixon_core::Error::Stt(format!(
            "Loading the speech model {} crashed Nixon last time, so it was skipped. \
             Pick another model in Settings, or delete {} to try again.",
            path.display(),
            marker.display()
        )));
    }
    let _ = std::fs::write(&marker, &stamp);
    let loaded = load(path);
    let _ = std::fs::remove_file(&marker);
    let t = loaded?;
    *cache = Some((path.to_path_buf(), id, t.clone()));
    Ok(t)
}

fn crash_marker(model: &Path) -> PathBuf {
    let mut name = model.file_name().unwrap_or_default().to_os_string();
    name.push(".loading");
    model.with_file_name(name)
}

/// In-process whisper.cpp transcriber for a local model file.
#[cfg(feature = "local-whisper")]
fn local_transcriber(model_path: &Path) -> nixon_core::Result<Arc<dyn Transcriber>> {
    Ok(Arc::new(nixon_core::stt::whisper::WhisperTranscriber::new(
        model_path,
    )?))
}

#[cfg(not(feature = "local-whisper"))]
fn local_transcriber(model_path: &Path) -> nixon_core::Result<Arc<dyn Transcriber>> {
    Err(nixon_core::Error::Stt(format!(
        "this build has no local whisper (model {}); rebuild with --features local-whisper or use cloud STT",
        model_path.display()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_urls() {
        assert!(is_local_url("http://localhost:11434/v1/chat/completions"));
        assert!(is_local_url("http://127.0.0.1:8080/x"));
        assert!(is_local_url("http://[::1]:11434/v1"));
        assert!(is_local_url("http://user:pw@LOCALHOST/v1"));
        assert!(!is_local_url("https://api.groq.com/openai/v1"));
        assert!(!is_local_url("http://localhost.evil.com/v1"));
        assert!(!is_local_url("http://192.168.1.5:11434/v1"));
    }

    #[test]
    fn defaults_use_local_stt_and_claude() {
        let p = plan(&Settings::default());
        assert_eq!(p.stt, SttChoice::Local);
        assert_eq!(p.llm, LlmChoice::ClaudeCli);
        assert!(p.notes.is_empty());
    }

    #[test]
    fn local_only_forbids_network() {
        let mut s = Settings::default();
        s.privacy.local_only = true;
        s.stt.provider = SttProvider::Cloud;
        let p = plan(&s);
        assert_eq!(p.stt, SttChoice::Local);
        assert_eq!(p.llm, LlmChoice::None, "claude CLI is a network call");
        assert_eq!(p.notes.len(), 2);

        s.llm.provider = LlmProvider::OpenAiCompatible;
        assert_eq!(
            plan(&s).llm,
            LlmChoice::OpenAi,
            "default Ollama URL is local"
        );
        s.llm.openai_url = "https://api.openai.com/v1/chat/completions".into();
        assert_eq!(plan(&s).llm, LlmChoice::None);
    }

    #[test]
    fn local_only_allows_local_stt_server() {
        let mut s = Settings::default();
        s.privacy.local_only = true;
        s.stt.provider = SttProvider::Cloud;
        s.stt.cloud_url = "http://localhost:8000/v1/audio/transcriptions".into();
        assert_eq!(plan(&s).stt, SttChoice::Cloud);
    }

    #[test]
    fn local_model_is_loaded_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ggml-test.bin");
        std::fs::write(&path, b"model").unwrap();
        let loads = std::sync::atomic::AtomicUsize::new(0);
        let load = |_: &Path| -> nixon_core::Result<Arc<dyn Transcriber>> {
            loads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(Arc::new(Unavailable("fake".into())))
        };
        let a = cached_local(&path, load).unwrap();
        let b = cached_local(&path, load).unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!(loads.load(std::sync::atomic::Ordering::SeqCst), 1);

        let other = dir.path().join("ggml-other.bin");
        std::fs::write(&other, b"other model").unwrap();
        cached_local(&other, load).unwrap();
        assert_eq!(loads.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    #[test]
    fn model_that_crashed_last_time_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ggml-crash.bin");
        std::fs::write(&path, b"model").unwrap();
        // Simulate a load that killed the process: marker left behind for this exact file.
        std::fs::write(crash_marker(&path), format!("{:?}", file_id(&path))).unwrap();
        let called = std::sync::atomic::AtomicBool::new(false);
        let load = |_: &Path| -> nixon_core::Result<Arc<dyn Transcriber>> {
            called.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(Arc::new(Unavailable("fake".into())))
        };
        let e = cached_local(&path, load).err().unwrap();
        assert!(e.to_string().contains("crashed"));
        assert!(!called.load(std::sync::atomic::Ordering::SeqCst));

        // A re-downloaded (changed) file is tried again, and a clean load removes the marker.
        std::fs::write(&path, b"model v2!").unwrap();
        cached_local(&path, load).unwrap();
        assert!(called.load(std::sync::atomic::Ordering::SeqCst));
        assert!(!crash_marker(&path).exists());
    }

    #[test]
    fn missing_model_still_builds() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_in_memory().unwrap();
        let (e, notes) = build(&Settings::default(), &store, dir.path());
        assert!(notes.iter().any(|n| n.contains("not downloaded")));
        let err = e
            .stt
            .transcribe(&AudioClip::default(), &SttOptions::default())
            .unwrap_err();
        assert!(err.to_string().contains("not downloaded"));
    }
}
