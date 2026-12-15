//! Learn dictionary words from the user's corrections of inserted text.
//! OWNER: text agent.

/// A word Nixon got wrong and the spelling the user changed it to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Correction {
    pub heard: String,
    pub corrected: String,
}

/// Most words a single learned correction may span on either side.
const MAX_PHRASE_WORDS: usize = 3;

struct Word {
    core: String,
    sentence_start: bool,
}

fn words(s: &str) -> Vec<Word> {
    let mut out = Vec::new();
    let mut sentence_start = true;
    for raw in s.split_whitespace() {
        let core = raw.trim_matches(|c: char| !c.is_alphanumeric());
        if !core.is_empty() {
            out.push(Word {
                core: core.to_string(),
                sentence_start,
            });
        }
        sentence_start = raw.ends_with(['.', '!', '?', ':']) || (core.is_empty() && sentence_start);
    }
    out
}

/// Levenshtein distance in characters.
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(ca != cb))
                .min(prev[j + 1] + 1)
                .min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Changed regions of a word-level LCS diff: (deleted range in `a`, inserted range in `b`).
fn diff_regions(a: &[Word], b: &[Word]) -> Vec<(std::ops::Range<usize>, std::ops::Range<usize>)> {
    let (n, m) = (a.len(), b.len());
    let mut lcs = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a[i].core == b[j].core {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let mut regions = Vec::new();
    let (mut i, mut j) = (0, 0);
    let (mut di, mut dj) = (0, 0);
    let mut open = false;
    while i < n || j < m {
        if i < n && j < m && a[i].core == b[j].core {
            if open {
                regions.push((di..i, dj..j));
                open = false;
            }
            i += 1;
            j += 1;
            continue;
        }
        if !open {
            (di, dj, open) = (i, j, true);
        }
        if j < m && (i == n || lcs[i][j + 1] >= lcs[i + 1][j]) {
            j += 1;
        } else {
            i += 1;
        }
    }
    if open {
        regions.push((di..n, dj..m));
    }
    regions
}

/// Does this token look like a name or jargon rather than an ordinary word?
fn looks_special(w: &Word) -> bool {
    let has_letter = w.core.chars().any(char::is_alphabetic);
    let has_digit = w.core.chars().any(|c| c.is_ascii_digit());
    let inner_upper = w.core.chars().skip(1).any(char::is_uppercase);
    let first_upper = w.core.chars().next().is_some_and(char::is_uppercase);
    has_letter && (has_digit || inner_upper || (first_upper && !w.sentence_start))
}

/// Compare what Nixon inserted with what the field contains after the user edited it,
/// and return likely vocabulary corrections (names, jargon), not ordinary rewrites.
pub fn corrections(inserted: &str, edited: &str) -> Vec<Correction> {
    let a = words(inserted);
    let b = words(edited);
    let regions = diff_regions(&a, &b);
    let changed: usize = regions.iter().map(|(d, i)| d.len().max(i.len())).sum();
    let total = a.len().max(b.len());
    if regions.is_empty() || changed * 10 > (total * 4).max(10) {
        return Vec::new();
    }
    let mut out: Vec<Correction> = Vec::new();
    for (del, ins) in regions {
        if del.is_empty()
            || ins.is_empty()
            || del.len() > MAX_PHRASE_WORDS
            || ins.len() > MAX_PHRASE_WORDS
        {
            continue;
        }
        let new = &b[ins];
        let heard = a[del]
            .iter()
            .map(|w| w.core.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let corrected = new
            .iter()
            .map(|w| w.core.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        if corrected.chars().filter(|c| c.is_alphanumeric()).count() < 2
            || !corrected.chars().any(char::is_alphabetic)
        {
            continue;
        }
        let (hl, cl) = (heard.to_lowercase(), corrected.to_lowercase());
        let accept = if hl == cl {
            // Casing-only change: learn "tauri" -> "Tauri" mid-sentence, not "the" -> "The".
            corrected.chars().any(char::is_uppercase) && !new[0].sentence_start
        } else {
            let close = edit_distance(&hl, &cl) <= (cl.chars().count() / 3).max(1);
            let capitalized = corrected.chars().next().is_some_and(char::is_uppercase);
            new.iter().any(looks_special) || (close && capitalized)
        };
        let c = Correction { heard, corrected };
        if accept && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(heard: &str, corrected: &str) -> Correction {
        Correction {
            heard: heard.into(),
            corrected: corrected.into(),
        }
    }

    #[test]
    fn learns_vocabulary_corrections() {
        let cases: Vec<(&str, &str, Vec<Correction>)> = vec![
            (
                "ask tory about it",
                "ask Tauri about it",
                vec![c("tory", "Tauri")],
            ),
            (
                "we use tauri for the app.",
                "we use Tauri for the app.",
                vec![c("tauri", "Tauri")],
            ),
            (
                "Ping oh kuno about the build.",
                "Ping Okuno about the build.",
                vec![c("oh kuno", "Okuno")],
            ),
            ("Jon said hi.", "John said hi.", vec![c("Jon", "John")]),
            (
                "use gpt for this task",
                "use GPT-4 for this task",
                vec![c("gpt", "GPT-4")],
            ),
            (
                "store it in s three please",
                "store it in S3 please",
                vec![c("s three", "S3")],
            ),
            (
                "Tell tory and tory again",
                "Tell Tauri and Tauri again",
                vec![c("tory", "Tauri")],
            ),
            ("the meeting is at noon", "The meeting is at noon.", vec![]),
            ("i went home", "I went home", vec![]),
            ("call me at 5 today", "call me at 6 today", vec![]),
            ("I think we should go", "I believe we should go", vec![]),
            (
                "I think we should go now",
                "Honestly let us leave the office",
                vec![],
            ),
            ("Hello there, friend.", "Hello there friend!", vec![]),
            ("their going home", "they're going home", vec![]),
            ("", "", vec![]),
        ];
        for (inserted, edited, want) in cases {
            assert_eq!(
                corrections(inserted, edited),
                want,
                "{inserted:?} -> {edited:?}"
            );
        }
    }

    #[test]
    fn edit_distance_works() {
        assert_eq!(edit_distance("okono", "okuno"), 1);
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(edit_distance("zoë", "zoe"), 1);
    }
}
