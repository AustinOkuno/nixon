//! "Speak messy, get clean text." Two layers:
//! - `rules`: fast deterministic cleanup, always run, and the fallback when the LLM is
//!   slow, missing or misbehaves.
//! - `prompt`: the LLM system prompt and output validation.
//!
//! OWNER: text agent.

pub mod prompt;
pub mod rules;

use crate::context::AppCategory;
use crate::dictionary::DictEntry;
use crate::styles::Tone;

/// Everything the cleaners need to know about one dictation.
#[derive(Debug, Clone)]
pub struct CleanupRequest<'a> {
    pub raw: &'a str,
    pub category: AppCategory,
    pub tone: Tone,
    pub dictionary: &'a [DictEntry],
    pub developer_mode: bool,
    pub nearby_text: Option<&'a str>,
    /// Detected or configured language code ("en", "es", "auto").
    pub language: &'a str,
}
