//! OpenAI-compatible `/audio/transcriptions` client (Groq, OpenAI, local faster-whisper
//! servers such as speaches). TODO(audio agent).

use super::{SttOptions, Transcriber, Transcript};
use crate::audio::AudioClip;
use crate::{Error, Result};

pub struct CloudTranscriber {
    pub url: String,
    pub model: String,
    pub api_key: String,
}

impl Transcriber for CloudTranscriber {
    fn transcribe(&self, clip: &AudioClip, opts: &SttOptions) -> Result<Transcript> {
        let _ = (clip, opts);
        Err(Error::Stt("cloud STT not implemented".into()))
    }
}
