//! In-process whisper.cpp via whisper-rs (feature `local-whisper`).

use std::path::Path;
use std::sync::Mutex;

use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use super::{drop_hallucination, SttOptions, Transcriber, Transcript};
use crate::audio::{self, AudioClip, WHISPER_RATE};
use crate::{Error, Result};

/// whisper.cpp ignores input shorter than 1 s; pad to a little more.
const MIN_SAMPLES: usize = WHISPER_RATE as usize * 1100 / 1000;

/// A loaded ggml model. Load once at startup (or model change) and reuse: loading takes
/// 0.1-2 s depending on model size. Transcriptions are serialized on one decoder state.
pub struct WhisperTranscriber {
    /// Keeps the model alive (it holds an `Arc` to the context).
    state: Mutex<whisper_rs::WhisperState>,
    threads: i32,
}

impl WhisperTranscriber {
    pub fn new(model_path: &Path) -> Result<Self> {
        if !model_path.is_file() {
            return Err(Error::Stt(format!(
                "model not found: {} (download it in Settings)",
                model_path.display()
            )));
        }
        whisper_rs::install_logging_hooks();
        let ctx = WhisperContext::new_with_params(model_path, WhisperContextParameters::default())
            .map_err(|e| Error::Stt(format!("can't load model {}: {e}", model_path.display())))?;
        let state = ctx
            .create_state()
            .map_err(|e| Error::Stt(format!("can't create whisper state: {e}")))?;
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .min(8) as i32;
        Ok(Self {
            state: Mutex::new(state),
            threads,
        })
    }
}

impl Transcriber for WhisperTranscriber {
    fn transcribe(&self, clip: &AudioClip, opts: &SttOptions) -> Result<Transcript> {
        let mut samples = audio::resample_to_16k(clip).samples;
        if samples.is_empty() {
            return Ok(Transcript::default());
        }
        if samples.len() < MIN_SAMPLES {
            samples.resize(MIN_SAMPLES, 0.0);
        }

        let lang = opts.language.trim().to_lowercase();
        let auto = lang.is_empty() || lang == "auto";
        let prompt = opts.prompt.replace('\0', "");

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_n_threads(self.threads);
        params.set_language(Some(if auto { "auto" } else { &lang }));
        if !prompt.trim().is_empty() {
            params.set_initial_prompt(prompt.trim());
        }
        params.set_no_context(true);
        params.set_no_timestamps(true);
        params.set_suppress_blank(true);
        params.set_suppress_nst(true);
        params.set_translate(false);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);

        let mut state = self
            .state
            .lock()
            .map_err(|_| Error::Stt("whisper state poisoned".into()))?;
        state
            .full(params, &samples)
            .map_err(|e| Error::Stt(format!("whisper: {e}")))?;
        let mut text = String::new();
        for seg in state.as_iter() {
            let s = seg
                .to_str_lossy()
                .map_err(|e| Error::Stt(format!("whisper: {e}")))?;
            let s = s.trim();
            if !s.is_empty() {
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(s);
            }
        }
        let language = if auto {
            whisper_rs::get_lang_str(state.full_lang_id_from_state()).map(str::to_string)
        } else {
            Some(lang)
        };
        Ok(Transcript {
            text: drop_hallucination(&text),
            language,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_model_is_a_clear_error() {
        let e = WhisperTranscriber::new(Path::new("/nonexistent/ggml-base.bin"))
            .err()
            .unwrap();
        assert!(e.to_string().contains("model not found"), "{e}");
    }

    #[test]
    fn invalid_model_file_fails_to_load() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("ggml-bad.bin");
        std::fs::write(&p, b"not a model").unwrap();
        assert!(WhisperTranscriber::new(&p).is_err());
    }

    /// Real-model smoke test: `NIXON_TEST_WHISPER_MODEL=/path/ggml-tiny.en.bin cargo test
    /// -p nixon-core --features local-whisper -- --ignored`.
    #[test]
    #[ignore = "needs a downloaded ggml model"]
    fn silence_transcribes_to_nothing() {
        let path = std::env::var("NIXON_TEST_WHISPER_MODEL").expect("NIXON_TEST_WHISPER_MODEL");
        let w = WhisperTranscriber::new(Path::new(&path)).unwrap();
        let clip = AudioClip {
            samples: vec![0.0; 32000],
            sample_rate: 16000,
        };
        let t = w
            .transcribe(
                &clip,
                &SttOptions {
                    language: "auto".into(),
                    prompt: String::new(),
                },
            )
            .unwrap();
        assert_eq!(t.text, "");
    }
}
