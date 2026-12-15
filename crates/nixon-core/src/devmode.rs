//! Developer mode: spoken code formatting ("camel case user id" -> userId,
//! "at file utils dot ts" -> @utils.ts). OWNER: text agent.
//!
//! Runs after the LLM/rules cleanup, so it must be idempotent on already formatted text
//! ("userId", "@utils.ts") and leave ordinary prose alone.

use once_cell::sync::Lazy;
use regex::{Captures, Regex};

/// File extensions recognised after a spoken "dot". Longer alternatives first.
const EXT: &str = "tsx|ts|jsx|json|js|py|rs|md|toml|yaml|yml|go|java|cpp|c|h|css|html|sh";

/// Max words a casing command consumes ("camel case a b c d e" -> "aBCD e").
const MAX_CASED_WORDS: usize = 4;

static DOT_EXT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&format!(
        r"(?i)\b([\p{{L}}\p{{N}}_\-]+)((?:\s+dot\s+[\p{{L}}\p{{N}}_\-]+)*?)\s+dot\s+({EXT})\b"
    ))
    .unwrap()
});
static INNER_DOT: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\s+dot\s+").unwrap());
static FILE_TAG: Lazy<Regex> = Lazy::new(|| {
    Regex::new(&format!(
        r"(?i)\bat\s+(file\s+)?([\p{{L}}\p{{N}}_\-./]+\.(?:{EXT}))\b"
    ))
    .unwrap()
});
static CASING: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)\b(camel\s*case|pascal\s*case|snake\s*case|kebab\s*case|constant\s*case|screaming\s+snake\s*case|all\s+caps)\b",
    )
    .unwrap()
});
static WORD: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[ \t]+([\p{L}\p{N}']+)").unwrap());
static SUFFIX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\.[\p{L}\p{N}]+").unwrap());

/// "look at main.rs" is prose, not a file mention.
const LOOK_VERBS: &[&str] = &[
    "look", "looks", "looked", "looking", "glance", "stare", "staring", "see", "point", "pointing",
];
/// "the camel case style", "use camel case for ..." talk about the convention itself.
const NOT_A_COMMAND_AFTER: &[&str] = &[
    "the", "a", "an", "in", "using", "use", "uses", "prefer", "of", "with",
];
/// Words that end a casing command ("camel case user id and ...").
const STOP_WORDS: &[&str] = &[
    "and", "or", "then", "please", "but", "because", "so", "in", "inside", "into", "from", "with",
    "for",
];

/// Apply spoken code-formatting commands. Only called when developer mode is on or the
/// focused app is a code editor / AI IDE.
pub fn apply(text: &str) -> String {
    let t = DOT_EXT.replace_all(text, |c: &Captures| {
        format!(
            "{}{}.{}",
            &c[1],
            INNER_DOT.replace_all(&c[2], "."),
            c[3].to_lowercase()
        )
    });
    let t = file_tags(&t);
    casing(&t)
}

fn last_word_before(text: &str, idx: usize) -> String {
    text[..idx]
        .split_whitespace()
        .next_back()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .unwrap_or_default()
}

fn file_tags(text: &str) -> String {
    let mut out = String::new();
    let mut copied = 0;
    for c in FILE_TAG.captures_iter(text) {
        let m = c.get(0).unwrap();
        let explicit = c.get(1).is_some();
        if !explicit && LOOK_VERBS.contains(&last_word_before(text, m.start()).as_str()) {
            continue;
        }
        out.push_str(&text[copied..m.start()]);
        out.push('@');
        out.push_str(&c[2]);
        copied = m.end();
    }
    out.push_str(&text[copied..]);
    out
}

#[derive(Clone, Copy)]
enum Case {
    Camel,
    Pascal,
    Snake,
    Kebab,
    Constant,
    Upper,
}

impl Case {
    fn parse(command: &str) -> Self {
        let c: String = command
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphabetic())
            .collect();
        match c.as_str() {
            "camelcase" => Case::Camel,
            "pascalcase" => Case::Pascal,
            "snakecase" => Case::Snake,
            "kebabcase" => Case::Kebab,
            "allcaps" => Case::Upper,
            _ => Case::Constant,
        }
    }

    fn format(self, words: &[String]) -> String {
        let lower: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
        let cap = |w: &String| {
            let mut ch = w.chars();
            ch.next()
                .map(|f| f.to_uppercase().chain(ch).collect::<String>())
                .unwrap_or_default()
        };
        match self {
            Case::Camel => lower
                .iter()
                .enumerate()
                .map(|(i, w)| if i == 0 { w.clone() } else { cap(w) })
                .collect(),
            Case::Pascal => lower.iter().map(cap).collect(),
            Case::Snake => lower.join("_"),
            Case::Kebab => lower.join("-"),
            Case::Constant => lower.join("_").to_uppercase(),
            Case::Upper => lower.join(" ").to_uppercase(),
        }
    }
}

fn casing(text: &str) -> String {
    let mut out = String::new();
    let mut copied = 0;
    let mut pos = 0;
    while let Some(m) = CASING.find_at(text, pos) {
        pos = m.end();
        if NOT_A_COMMAND_AFTER.contains(&last_word_before(text, m.start()).as_str()) {
            continue;
        }
        let case = Case::parse(m.as_str());
        let max = if matches!(case, Case::Upper) {
            1
        } else {
            MAX_CASED_WORDS
        };
        let mut words: Vec<String> = Vec::new();
        let mut end = m.end();
        let mut suffix = "";
        while words.len() < max {
            let Some(w) = WORD.captures(&text[end..]) else {
                break;
            };
            let word = w.get(1).unwrap().as_str();
            if !words.is_empty() && STOP_WORDS.contains(&word.to_lowercase().as_str()) {
                break;
            }
            words.push(word.replace('\'', ""));
            end += w.get(0).unwrap().end();
            if let Some(s) = SUFFIX.find(&text[end..]) {
                suffix = s.as_str();
                end += s.end();
                break;
            }
        }
        if words.is_empty() {
            continue;
        }
        out.push_str(&text[copied..m.start()]);
        out.push_str(&case.format(&words));
        out.push_str(suffix);
        copied = end;
        pos = end;
    }
    out.push_str(&text[copied..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spoken_code_formatting() {
        let cases = [
            ("camel case user id", "userId"),
            ("Camel case user ID.", "userId."),
            ("snake case user id", "user_id"),
            ("pascal case user profile card", "UserProfileCard"),
            ("kebab case main nav bar", "main-nav-bar"),
            ("constant case max retries", "MAX_RETRIES"),
            ("screaming snake case max retries", "MAX_RETRIES"),
            ("all caps hello world", "HELLO world"),
            (
                "rename it to camel case user id please",
                "rename it to userId please",
            ),
            (
                "set camel case user id and snake case user name",
                "set userId and user_name",
            ),
            ("camel case a b c d e f", "aBCD e f"),
            (
                "call camel case get user, then stop",
                "call getUser, then stop",
            ),
            ("snake case my file dot py", "my_file.py"),
            ("open at file utils dot ts", "open @utils.ts"),
            ("At file utils dot ts.", "@utils.ts."),
            ("check at utils dot ts", "check @utils.ts"),
            ("check at utils.ts", "check @utils.ts"),
            ("look at main dot rs", "look at main.rs"),
            ("edit index dot test dot ts", "edit index.test.ts"),
            ("the config dot json file", "the config.json file"),
            ("open App dot TSX now", "open App.tsx now"),
            ("I like the camel case style", "I like the camel case style"),
            (
                "use camel case for variables",
                "use camel case for variables",
            ),
            ("we write it in camel case.", "we write it in camel case."),
            ("connect the dots at noon", "connect the dots at noon"),
            (
                "meet me at the dot com party",
                "meet me at the dot com party",
            ),
            ("Hello there.", "Hello there."),
        ];
        for (input, want) in cases {
            let got = apply(input);
            assert_eq!(got, want, "input: {input:?}");
            assert_eq!(apply(&got), got, "not idempotent: {input:?}");
        }
    }

    #[test]
    fn keeps_line_breaks() {
        assert_eq!(
            apply("Steps:\n1. Open at file main dot rs\n2. Done"),
            "Steps:\n1. Open @main.rs\n2. Done"
        );
    }
}
