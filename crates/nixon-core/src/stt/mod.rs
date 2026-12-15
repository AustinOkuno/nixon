//! Speech-to-text backends behind one trait. OWNER: audio agent.

pub mod cloud;
#[cfg(feature = "local-whisper")]
pub mod whisper;

use crate::audio::AudioClip;
use crate::Result;

#[derive(Debug, Clone, Default)]
pub struct SttOptions {
    /// "auto" or a language code.
    pub language: String,
    /// Vocabulary/names to bias recognition (dictionary words, names on screen).
    pub prompt: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Transcript {
    pub text: String,
    /// Detected language code when known.
    pub language: Option<String>,
}

pub trait Transcriber: Send + Sync {
    fn transcribe(&self, clip: &AudioClip, opts: &SttOptions) -> Result<Transcript>;
}
