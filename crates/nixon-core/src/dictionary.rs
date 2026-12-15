//! Personal dictionary: canonical spellings for names, jargon and custom words.
//! OWNER: text agent. Contract below is fixed; implementation TODO.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct DictEntry {
    #[serde(default)]
    pub id: i64,
    /// Canonical spelling, e.g. "Okuno", "Tauri", "kubectl".
    pub word: String,
    /// Misheard variants that should become `word`, e.g. ["oh kuno", "okono"].
    #[serde(default)]
    pub sounds_like: Vec<String>,
    /// True when learned from a user correction rather than typed in.
    #[serde(default)]
    pub auto_learned: bool,
}

/// Replace every `sounds_like` variant (case-insensitive, whole words/phrases) with the
/// canonical `word`, and fix the casing of exact case-insensitive matches of `word`.
pub fn apply(text: &str, entries: &[DictEntry]) -> String {
    let _ = entries;
    text.to_string()
}

/// Comma-separated vocabulary hint for STT initial prompts and the LLM prompt.
pub fn vocabulary_hint(entries: &[DictEntry]) -> String {
    entries
        .iter()
        .map(|e| e.word.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}
