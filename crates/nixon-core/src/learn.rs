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

/// Most inserted words `locate_edit` aligns (longer dictations are not worth the work).
const MAX_LOCATE_WORDS: usize = 400;
/// Bound on the alignment table (inserted words × field words).
const MAX_LOCATE_CELLS: usize = 2_000_000;

/// Whitespace-separated tokens of `s`: (comparison key, byte range).
fn tokens(s: &str) -> Vec<(String, std::ops::Range<usize>)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, ch) in s.char_indices().chain(std::iter::once((s.len(), ' '))) {
        match (ch.is_whitespace(), start) {
            (false, None) => start = Some(i),
            (true, Some(st)) => {
                let raw = &s[st..i];
                let core = raw.trim_matches(|c: char| !c.is_alphanumeric());
                let key = if core.is_empty() { raw } else { core };
                out.push((key.to_lowercase(), st..i));
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// Find the user-edited version of `inserted` inside `field_text` (the text of the field it
/// was inserted into, read some time later). Aligns words, free to skip the field text around
/// the span, so unchanged words before and after an edit anchor it. Returns the field's text
/// for the span, or `None` when too little of the inserted text survives to be sure.
pub fn locate_edit(inserted: &str, field_text: &str) -> Option<String> {
    const MATCH: i32 = 2;
    const MISMATCH: i32 = -1;
    const GAP: i32 = -1;
    let a = tokens(inserted);
    let b = tokens(field_text);
    let (n, m) = (a.len(), b.len());
    if n == 0 || m == 0 || n > MAX_LOCATE_WORDS || n * m > MAX_LOCATE_CELLS {
        return None;
    }
    let score = |i: usize, j: usize| if a[i].0 == b[j].0 { MATCH } else { MISMATCH };
    // d[i][j]: best score aligning a[..i] so that it ends at b[..j]; field text before is free.
    let w = m + 1;
    let mut d = vec![0i32; (n + 1) * w];
    for i in 1..=n {
        d[i * w] = d[(i - 1) * w] + GAP;
        for j in 1..=m {
            d[i * w + j] = (d[(i - 1) * w + j - 1] + score(i - 1, j - 1))
                .max(d[(i - 1) * w + j] + GAP)
                .max(d[i * w + j - 1] + GAP);
        }
    }
    // Field text after the span is free too; on ties take the span nearest the end (caret).
    let mut j = (0..=m).max_by_key(|&j| d[n * w + j]).unwrap_or(m);
    let mut i = n;
    let (mut first, mut last, mut matches) = (None, None, 0);
    while i > 0 && j > 0 {
        let here = d[i * w + j];
        if here == d[(i - 1) * w + j - 1] + score(i - 1, j - 1) {
            matches += usize::from(a[i - 1].0 == b[j - 1].0);
            last.get_or_insert(j - 1);
            first = Some(j - 1);
            i -= 1;
            j -= 1;
        } else if here == d[(i - 1) * w + j] + GAP {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    let (first, last) = (first?, last?);
    if matches == 0 || matches * 2 < n {
        return None;
    }
    Some(field_text[b[first].1.start..b[last].1.end].to_string())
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
    fn locates_the_edited_span() {
        let cases: Vec<(&str, &str, Option<&str>)> = vec![
            // untouched, surrounded by other text
            (
                "Ask tory about it.",
                "Hi team. Ask tory about it. Thanks",
                Some("Ask tory about it."),
            ),
            // word replaced in the middle
            (
                "Ask tory about the build.",
                "Earlier text.\nAsk Tauri about the build.\nMore",
                Some("Ask Tauri about the build."),
            ),
            // first and last words edited: span still covers them
            (
                "tory said the build is green",
                "Status: Tauri said the build is green!!",
                Some("Tauri said the build is green!!"),
            ),
            // two words merged into one, one word split into two
            (
                "Ping oh kuno about s3 today.",
                "x Ping Okuno about S 3 today. y",
                Some("Ping Okuno about S 3 today."),
            ),
            // word added inside the span
            (
                "send the doc to Priya",
                "please send the final doc to Priya now",
                Some("send the final doc to Priya"),
            ),
            // last word edited, nothing after it
            (
                "we should tell tory",
                "Ok. we should tell Tauri",
                Some("we should tell Tauri"),
            ),
            // the field is exactly the edit
            ("meet at noon", "Meet at noon.", Some("Meet at noon.")),
            // inserted text deleted or rewritten: nothing to learn from
            (
                "Ask tory about the build.",
                "Something else entirely here.",
                None,
            ),
            ("Ask tory about the build.", "", None),
            ("", "anything", None),
        ];
        for (inserted, field, want) in cases {
            assert_eq!(
                locate_edit(inserted, field).as_deref(),
                want,
                "{inserted:?} in {field:?}"
            );
        }
    }

    #[test]
    fn located_edit_feeds_corrections() {
        let field = "Notes from today.\nAsk Tauri about the build tomorrow.\n";
        let inserted = "Ask tory about the build tomorrow.";
        let edited = locate_edit(inserted, field).unwrap();
        assert_eq!(corrections(inserted, &edited), vec![c("tory", "Tauri")]);
    }

    #[test]
    fn locate_prefers_an_untouched_copy() {
        // The same sentence twice: an exact copy beats an edited one.
        let field = "Ask tory about it. Ask Tauri about it.";
        assert_eq!(
            locate_edit("Ask tory about it.", field).as_deref(),
            Some("Ask tory about it.")
        );
    }

    #[test]
    fn edit_distance_works() {
        assert_eq!(edit_distance("okono", "okuno"), 1);
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(edit_distance("zoë", "zoe"), 1);
    }
}
