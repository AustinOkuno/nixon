//! Snippets: spoken trigger phrases that expand to saved text.
//! OWNER: text agent. Contract fixed; implementation TODO.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Snippet {
    #[serde(default)]
    pub id: i64,
    /// Spoken phrase, e.g. "my calendar link".
    pub trigger: String,
    /// Inserted text, e.g. "https://cal.com/austin".
    pub expansion: String,
}

/// Replace trigger phrases (case-insensitive, ignoring surrounding punctuation) with expansions.
pub fn expand(text: &str, snippets: &[Snippet]) -> String {
    let _ = snippets;
    text.to_string()
}
