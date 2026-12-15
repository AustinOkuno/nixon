//! Personal dictionary: canonical spellings for names, jargon and custom words.
//! OWNER: text agent.

use std::collections::HashMap;

use regex::Regex;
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
    let mut pairs = Vec::new();
    for e in entries {
        let word = e.word.trim();
        if word.is_empty() {
            continue;
        }
        for v in &e.sounds_like {
            pairs.push((v.trim().to_string(), word.to_string()));
        }
        pairs.push((word.to_string(), word.to_string()));
    }
    replace_phrases(text, &pairs)
}

/// Comma-separated vocabulary hint for STT initial prompts and the LLM prompt.
pub fn vocabulary_hint(entries: &[DictEntry]) -> String {
    entries
        .iter()
        .map(|e| e.word.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Lowercased words of a phrase, split on whitespace and hyphens: the lookup key that
/// makes "Oh-Kuno", "oh  kuno" and "OH KUNO" the same phrase.
fn phrase_key(s: &str) -> String {
    s.split(|c: char| c.is_whitespace() || c == '-')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Regex for one phrase: words separated by whitespace or hyphens, with `\b` at either end
/// that is a word character (so "C++" and "node.js" still work).
fn phrase_pattern(phrase: &str) -> Option<String> {
    let words: Vec<String> = phrase
        .split(|c: char| c.is_whitespace() || c == '-')
        .filter(|w| !w.is_empty())
        .map(regex::escape)
        .collect();
    let first = phrase.trim().chars().next()?;
    let last = phrase.trim().chars().last()?;
    if words.is_empty() {
        return None;
    }
    Some(format!(
        "{}{}{}",
        if is_word_char(first) { r"\b" } else { "" },
        words.join(r"[\s\-]+"),
        if is_word_char(last) { r"\b" } else { "" }
    ))
}

/// Replace `(phrase, replacement)` pairs in one left-to-right pass: case-insensitive, whole
/// words only, longest phrase first, and replacements are never re-scanned. Matches that are
/// part of a URL, e-mail address, path or file name ("tauri.app", "/tory/") are left alone.
pub fn replace_phrases(text: &str, pairs: &[(String, String)]) -> String {
    let mut sorted: Vec<&(String, String)> = pairs
        .iter()
        .filter(|(p, _)| !phrase_key(p).is_empty())
        .collect();
    sorted.sort_by_key(|(p, _)| std::cmp::Reverse(phrase_key(p).chars().count()));
    let mut lookup: HashMap<String, &str> = HashMap::new();
    let mut alternatives = Vec::new();
    for (p, r) in sorted {
        let key = phrase_key(p);
        if lookup.contains_key(&key) {
            continue;
        }
        if let Some(pat) = phrase_pattern(p) {
            lookup.insert(key, r.as_str());
            alternatives.push(format!("(?:{pat})"));
        }
    }
    if alternatives.is_empty() {
        return text.to_string();
    }
    let Ok(re) = Regex::new(&format!("(?i){}", alternatives.join("|"))) else {
        return text.to_string();
    };
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut pos = 0;
    while let Some(m) = re.find_at(text, pos) {
        let before = text[..m.start()].chars().next_back();
        let mut after = text[m.end()..].chars();
        let (a1, a2) = (after.next(), after.next());
        let embedded = before.is_some_and(|c| "/@.#\\".contains(c))
            || (a1.is_some_and(|c| "./@".contains(c)) && a2.is_some_and(is_word_char));
        let replacement = lookup.get(&phrase_key(m.as_str()));
        match replacement {
            Some(r) if !embedded => {
                out.push_str(&text[copied..m.start()]);
                out.push_str(r);
                copied = m.end();
                pos = m.end();
            }
            _ => {
                // Retry one character later so a shorter phrase can still match here.
                pos = m.start() + text[m.start()..].chars().next().map_or(1, char::len_utf8);
            }
        }
        if pos > text.len() {
            break;
        }
    }
    out.push_str(&text[copied..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(word: &str, sounds_like: &[&str]) -> DictEntry {
        DictEntry {
            word: word.into(),
            sounds_like: sounds_like.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    fn dict() -> Vec<DictEntry> {
        vec![
            entry("Okuno", &["oh kuno", "okono"]),
            entry("Tauri", &["tory", "towery"]),
            entry("kubectl", &["cube cuddle", "cube control"]),
            entry("Claude Code", &["clod code"]),
            entry("VS", &["visual studio"]),
            entry("Visual Studio Code", &["visual studio code"]),
            entry("Zoë", &["zoe"]),
            entry("C++", &["c plus plus"]),
        ]
    }

    #[test]
    fn applies_dictionary() {
        let cases = [
            ("ask oh kuno about it", "ask Okuno about it"),
            ("Oh Kuno said hi.", "Okuno said hi."),
            ("ping oh-kuno and okono", "ping Okuno and Okuno"),
            ("built with tauri.", "built with Tauri."),
            ("tory's docs are good", "Tauri's docs are good"),
            ("the story is long", "the story is long"),
            ("history repeats", "history repeats"),
            ("run cube cuddle get pods", "run kubectl get pods"),
            ("Kubectl is great", "kubectl is great"),
            ("open clod code now", "open Claude Code now"),
            (
                "I use visual studio code daily",
                "I use Visual Studio Code daily",
            ),
            ("I use visual studio daily", "I use VS daily"),
            ("tell zoe hi", "tell Zoë hi"),
            ("ZOË is here", "Zoë is here"),
            ("I write c plus plus", "I write C++"),
            ("see tauri.app for docs", "see tauri.app for docs"),
            ("mail okono@example.com", "mail okono@example.com"),
            ("", ""),
        ];
        let d = dict();
        for (input, want) in cases {
            assert_eq!(apply(input, &d), want, "input: {input:?}");
        }
    }

    #[test]
    fn idempotent_and_empty() {
        let d = dict();
        let once = apply("tory and oh kuno use cube control", &d);
        assert_eq!(once, "Tauri and Okuno use kubectl");
        assert_eq!(apply(&once, &d), once);
        assert_eq!(apply("tory", &[]), "tory");
        assert_eq!(apply("tory", &[entry("  ", &["tory"])]), "tory");
    }

    #[test]
    fn vocabulary_hint_lists_words() {
        assert_eq!(
            vocabulary_hint(&[entry("Okuno", &[]), entry("Tauri", &[])]),
            "Okuno, Tauri"
        );
    }
}
