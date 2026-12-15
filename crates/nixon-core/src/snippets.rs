//! Snippets: spoken trigger phrases that expand to saved text.
//! OWNER: text agent.

use serde::{Deserialize, Serialize};

use crate::dictionary::replace_phrases;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Snippet {
    #[serde(default)]
    pub id: i64,
    /// Spoken phrase, e.g. "my calendar link".
    pub trigger: String,
    /// Inserted text, e.g. "https://cal.com/austin".
    pub expansion: String,
}

/// Lowercase words only: "My calendar-link!" and "my calendar link" compare equal.
fn words_only(s: &str) -> String {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Replace trigger phrases (case-insensitive, ignoring surrounding punctuation) with expansions.
/// When the whole utterance is a trigger, the result is exactly the expansion (the cleanup's
/// capital letter and final period are dropped). Longest trigger wins; expansions are never
/// expanded again.
pub fn expand(text: &str, snippets: &[Snippet]) -> String {
    let whole = words_only(text);
    if !whole.is_empty() {
        if let Some(s) = snippets.iter().find(|s| words_only(&s.trigger) == whole) {
            return s.expansion.clone();
        }
    }
    let pairs: Vec<(String, String)> = snippets
        .iter()
        .map(|s| (s.trigger.clone(), s.expansion.clone()))
        .collect();
    replace_phrases(text, &pairs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snip(trigger: &str, expansion: &str) -> Snippet {
        Snippet {
            id: 0,
            trigger: trigger.into(),
            expansion: expansion.into(),
        }
    }

    #[test]
    fn expands_triggers() {
        let s = vec![
            snip("my calendar link", "https://cal.com/x"),
            snip("sign off", "Best,\nAustin"),
            snip("formal sign off", "Kind regards,\nAustin Smith"),
            snip("my email", "a@b.co (sign off)"),
        ];
        let cases = [
            ("My calendar link.", "https://cal.com/x"),
            ("my calendar link", "https://cal.com/x"),
            ("MY CALENDAR LINK!", "https://cal.com/x"),
            ("Here is my calendar link.", "Here is https://cal.com/x."),
            (
                "Book via my calendar link, thanks",
                "Book via https://cal.com/x, thanks",
            ),
            ("my calendar links are old", "my calendar links are old"),
            (
                "Thanks! Formal sign off",
                "Thanks! Kind regards,\nAustin Smith",
            ),
            ("Thanks, sign off.", "Thanks, Best,\nAustin."),
            ("Send my email.", "Send a@b.co (sign off)."),
            ("Nothing to see here.", "Nothing to see here."),
            ("", ""),
        ];
        for (input, want) in cases {
            assert_eq!(expand(input, &s), want, "input: {input:?}");
        }
    }

    #[test]
    fn no_snippets_is_identity() {
        assert_eq!(expand("my calendar link", &[]), "my calendar link");
    }
}
