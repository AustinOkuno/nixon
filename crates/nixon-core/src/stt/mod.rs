//! Speech-to-text backends behind one trait. OWNER: audio agent.

pub mod cloud;
pub mod models;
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

/// Phrases Whisper-family models emit on silence or noise (YouTube subtitle artefacts).
const HALLUCINATIONS: &[&str] = &[
    "thank you",
    "thank you very much",
    "thanks",
    "thanks for watching",
    "thank you for watching",
    "thanks for watching and see you next time",
    "please subscribe",
    "subscribe to my channel",
    "like and subscribe",
    "bye",
    "you",
    "blank audio",
    "blank_audio",
    "silence",
    "music",
    "music playing",
    "applause",
    "laughter",
    "noise",
    "inaudible",
    "subtitles by the amaraorg community",
    "untertitel im auftrag des zdf für funk 2017",
    "untertitel der amaraorg-community",
    "sous-titres réalisés par la communauté damaraorg",
    "ご視聴ありがとうございました",
];

/// Empty when the whole transcript is a well-known silence hallucination ("Thank you.",
/// "[BLANK_AUDIO]", "(music)", "♪"...), otherwise the trimmed transcript. Only whole-output
/// matches are dropped: "Thank you, see you tomorrow" is kept.
pub fn drop_hallucination(text: &str) -> String {
    let text = text.trim();
    let key: String = text
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace() || *c == '_' || *c == '-')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    if key.is_empty() || HALLUCINATIONS.contains(&key.as_str()) {
        String::new()
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_whole_output_hallucinations() {
        for h in [
            "Thank you.",
            " thank you! ",
            "Thanks for watching!",
            "[BLANK_AUDIO]",
            "(music)",
            "[Music]",
            "♪",
            "♪♪",
            "...",
            "(silence)",
            "*applause*",
            "Thank you for watching.",
            "you",
            "Sous-titres réalisés par la communauté d'Amara.org",
            "Untertitel der Amara.org-Community",
        ] {
            assert_eq!(drop_hallucination(h), "", "{h}");
        }
    }

    #[test]
    fn keeps_real_speech() {
        for t in [
            "Thank you, see you tomorrow.",
            "Thanks for the music recommendation",
            "Hello world.",
            "Bye for now",
        ] {
            assert_eq!(drop_hallucination(t), t);
        }
        assert_eq!(drop_hallucination("  Hi.  "), "Hi.");
    }
}
