//! Deterministic cleanup: runs before the LLM and is the inserted text when the LLM is off,
//! slow or rejected. Conservative by design: when a rule is unsure it leaves the words alone.
//!
//! English only: fillers, stutters, self-corrections, "new line"/"new paragraph", spoken lists,
//! "I" and question marks. Any language: whitespace, repeated words, sentence capitals,
//! terminal punctuation, tone. Dictionary, developer mode and snippets are applied later by
//! the pipeline, so they are not touched here.

use super::CleanupRequest;
use crate::styles::Tone;

/// One whitespace-separated word split into leading punctuation, core and trailing
/// punctuation, or a line break (`brk` = number of newlines).
#[derive(Debug, Clone, Default, PartialEq)]
struct Tok {
    lead: String,
    core: String,
    trail: String,
    brk: u8,
}

const ABBREVIATIONS: &[&str] = &[
    "mr", "mrs", "ms", "dr", "st", "vs", "etc", "jr", "sr", "prof", "approx",
];

impl Tok {
    fn word(s: &str) -> Tok {
        let Some(start) = s.find(|c: char| c.is_alphanumeric()) else {
            return Tok {
                lead: s.to_string(),
                ..Default::default()
            };
        };
        let end = s
            .char_indices()
            .rev()
            .find(|(_, c)| c.is_alphanumeric())
            .map(|(i, c)| i + c.len_utf8())
            .unwrap_or(s.len());
        Tok {
            lead: s[..start].to_string(),
            core: s[start..end].to_string(),
            trail: s[end..].to_string(),
            brk: 0,
        }
    }

    fn brk(n: u8) -> Tok {
        Tok {
            brk: n,
            ..Default::default()
        }
    }

    fn marker(lead: &str, core: &str, trail: &str) -> Tok {
        Tok {
            lead: lead.into(),
            core: core.into(),
            trail: trail.into(),
            brk: 0,
        }
    }

    fn lc(&self) -> String {
        self.core.to_lowercase()
    }

    fn is_word(&self) -> bool {
        self.brk == 0 && !self.core.is_empty()
    }

    /// Ends with . ! ? (not an abbreviation like "U.S." or "Dr."), or is a line break.
    fn ends_sentence(&self) -> bool {
        if self.brk > 0 {
            return true;
        }
        if !self.trail.contains(['.', '!', '?']) {
            return false;
        }
        let only_dot = !self.trail.contains(['!', '?']);
        !(only_dot && (self.core.contains('.') || ABBREVIATIONS.contains(&self.lc().as_str())))
    }

    fn has_punct(&self) -> bool {
        self.brk > 0 || self.trail.contains(['.', ',', ';', ':', '!', '?'])
    }

    fn render(&self) -> String {
        format!("{}{}{}", self.lead, self.core, self.trail)
    }
}

fn tokenize(s: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut blank = 0u8;
    for (n, line) in s.lines().enumerate() {
        if line.trim().is_empty() {
            blank = 2;
            continue;
        }
        if n > 0 && !out.is_empty() {
            out.push(Tok::brk(blank.max(1)));
        }
        blank = 0;
        out.extend(line.split_whitespace().map(Tok::word));
    }
    out
}

fn render(toks: &[Tok]) -> String {
    let mut s = String::new();
    let mut prev_word = false;
    for t in toks {
        if t.brk > 0 {
            while s.ends_with(' ') {
                s.pop();
            }
            s.push_str(&"\n".repeat(t.brk as usize));
            prev_word = false;
        } else {
            if prev_word {
                s.push(' ');
            }
            s.push_str(&t.render());
            prev_word = true;
        }
    }
    s.trim().to_string()
}

fn is_lc(t: Option<&Tok>, words: &[&str]) -> bool {
    t.is_some_and(|t| t.is_word() && words.contains(&t.lc().as_str()))
}

// ---------------------------------------------------------------------------------------
// Language

/// Frequent function words of other Latin-script languages (es, fr, de, it, pt, nl).
const FOREIGN_COMMON: &[&str] = &[
    "que", "qué", "de", "la", "el", "los", "las", "y", "es", "por", "para", "con", "una", "un",
    "pues", "pero", "muy", "está", "estoy", "le", "les", "et", "est", "je", "tu", "pas", "des",
    "du", "une", "nous", "vous", "c'est", "und", "der", "die", "das", "ist", "ich", "nicht", "ein",
    "eine", "zu", "mit", "auf", "wir", "il", "di", "che", "non", "per", "sono", "não", "com",
    "uma", "os", "het", "een", "van", "niet", "ik", "wat",
];

/// Frequent English words that are not also frequent in other Latin-script languages.
const EN_COMMON: &[&str] = &[
    "the", "and", "you", "it", "is", "are", "to", "of", "that", "this", "we", "with", "for",
    "have", "what", "my", "be", "can", "just", "but", "not", "it's", "i'm", "i'll", "i've", "they",
    "she", "at", "if", "or", "your", "our", "there", "how", "when", "where", "why", "who", "about",
    "would", "could", "should", "think", "want", "know", "like", "get", "going", "need", "yes",
    "yeah", "okay", "hello", "thanks", "please", "from", "all", "out", "up", "did", "does",
    "don't", "can't", "some", "been", "had", "has", "were", "them", "then", "than", "him", "her",
    "his", "send", "make", "let's", "it", "us", "these", "those", "will", "do",
];

fn looks_english(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    if letters == 0 {
        return true;
    }
    let ascii = text.chars().filter(|c| c.is_ascii_alphabetic()).count();
    if ascii * 10 < letters * 9 {
        return false;
    }
    let words: Vec<String> = text
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
                .replace('’', "'")
        })
        .filter(|w| !w.is_empty())
        .collect();
    // Clearly non-English needs evidence: more foreign function words than English ones.
    let count = |list: &[&str]| words.iter().filter(|w| list.contains(&w.as_str())).count();
    count(FOREIGN_COMMON) <= count(EN_COMMON)
}

fn is_english(language: &str, text: &str) -> bool {
    let l = language.trim().to_lowercase();
    let en_or_auto =
        l.is_empty() || l == "auto" || l == "en" || l.starts_with("en-") || l.starts_with("en_");
    en_or_auto && looks_english(text)
}

// ---------------------------------------------------------------------------------------
// Spoken line breaks

const DETERMINERS: &[&str] = &[
    "a", "an", "the", "this", "that", "our", "your", "my", "their", "his", "her", "its", "each",
    "every", "another", "one", "first", "any", "no", "whole", "entire", "same",
];

fn spoken_breaks(t: Vec<Tok>) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::new();
    let mut i = 0;
    while i < t.len() {
        let a = t[i].lc();
        let b = t.get(i + 1).map(Tok::lc).unwrap_or_default();
        let n = match (a.as_str(), b.as_str()) {
            ("new", "line") | ("next", "line") => 1,
            ("new", "paragraph") => 2,
            _ => 0,
        };
        let prose = is_lc(out.last(), DETERMINERS)
            || is_lc(
                t.get(i + 2),
                &[
                    "of", "for", "from", "to", "in", "on", "at", "is", "was", "are", "will",
                    "item", "items",
                ],
            )
            || !t[i].trail.is_empty();
        if n > 0 && !prose {
            out.push(Tok::brk(n));
            i += 2;
            continue;
        }
        out.push(t[i].clone());
        i += 1;
    }
    out
}

// ---------------------------------------------------------------------------------------
// Fillers

const FILLERS: &[&str] = &[
    "um", "umm", "ummm", "uh", "uhh", "uhm", "er", "erm", "ah", "ahh", "hmm", "hmmm", "hm", "mm",
    "mmm",
];

/// Start of text or right after punctuation or a line break.
fn at_boundary(prev: Option<&Tok>) -> bool {
    prev.is_none_or(Tok::has_punct)
}

/// Remove `count` tokens starting at `i` (already known to be filler), fixing punctuation:
/// a sentence end moves to the previous word, a filler wrapped in commas takes one comma along.
fn drop_filler(out: &mut [Tok], removed: &[Tok], keep_question: bool) {
    let trail = &removed[removed.len() - 1].trail;
    // "Hey, um, can you" and "John, uh, call me" keep their comma; "I went, uh, home" doesn't.
    let n = out.len();
    let opener = n == 1 || (n >= 2 && out[n - 2].ends_sentence());
    let Some(prev) = out.last_mut().filter(|p| p.is_word()) else {
        return;
    };
    let keeps_comma = opener || prev.core.starts_with(char::is_uppercase);
    if trail.contains(['.', '!', '?']) {
        if !prev.ends_sentence() {
            let end = if keep_question && trail.contains('?') {
                '?'
            } else if trail.contains('!') {
                '!'
            } else {
                '.'
            };
            prev.trail = prev.trail.trim_end_matches([',', ';', ':']).to_string();
            prev.trail.push(end);
        }
    } else if trail.contains(',') && prev.trail.ends_with(',') && !keeps_comma {
        prev.trail.pop();
    }
}

fn remove_fillers(t: Vec<Tok>) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::new();
    let mut i = 0;
    while i < t.len() {
        let tok = &t[i];
        let lc = tok.lc();
        let next = t.get(i + 1);
        let prev = out.last();
        let span = if tok.is_word() && FILLERS.contains(&lc.as_str()) {
            1
        } else if lc == "you"
            && next.is_some_and(|n| n.lc() == "know")
            && (next.is_some_and(Tok::has_punct) || t.get(i + 2).is_none_or(|n| n.brk > 0))
            && (at_boundary(prev) || is_lc(prev, &["and", "but", "so", "like"]))
            && tok.trail.is_empty()
        {
            2
        } else if lc == "like"
            && ((tok.trail.starts_with(',')
                && (at_boundary(prev) || is_lc(prev, &["so", "and", "but"])))
                || (is_lc(prev, &["so"])
                    && prev.is_some_and(|p| p.trail.is_empty())
                    && next.is_some_and(Tok::is_word)
                    && (tok.trail.is_empty() || tok.trail == ",")))
        {
            1
        } else {
            0
        };
        if span == 0 {
            out.push(tok.clone());
            i += 1;
            continue;
        }
        let keep_question = span == 1;
        drop_filler(&mut out, &t[i..i + span], keep_question);
        i += span;
    }
    out
}

// ---------------------------------------------------------------------------------------
// Stutters

/// Short function words and pronouns that are never meaningfully doubled.
const STUTTER: &[&str] = &[
    "i", "i'm", "i'll", "i've", "i'd", "the", "a", "an", "to", "and", "we", "we're", "you",
    "you're", "he", "she", "it", "it's", "they", "they're", "my", "in", "on", "at", "of", "for",
    "with", "so", "but", "or", "if", "this", "there", "me", "our", "your", "his", "their", "can",
    "will", "just", "what", "when", "where", "how", "why", "is", "are", "was",
];

/// Collapse "the the" -> "the" and "I think I think" -> "I think". `any_word` allows every
/// word (language-neutral mode); otherwise only `STUTTER` words. Single-word repeats of "is"
/// and "was" are kept ("what it is is").
fn collapse_stutters(mut t: Vec<Tok>, any_word: bool) -> Vec<Tok> {
    let soft = |x: &Tok| x.trail.is_empty() || x.trail == "," || x.trail == "-";
    let eligible = |x: &Tok| {
        x.is_word()
            && !x.core.chars().any(|c| c.is_ascii_digit())
            && (any_word || STUTTER.contains(&x.lc().as_str()))
    };
    let mut i = 0;
    while i + 1 < t.len() {
        let (a, b) = (&t[i], &t[i + 1]);
        if eligible(a)
            && b.is_word()
            && a.lc() == b.lc()
            && soft(a)
            && (any_word || !["is", "was"].contains(&a.lc().as_str()))
        {
            t[i].trail = t[i + 1].trail.clone();
            t.remove(i + 1);
            continue;
        }
        if !any_word
            && i + 3 < t.len()
            && eligible(&t[i])
            && t[i + 1].is_word()
            && t[i + 2].is_word()
            && t[i + 3].is_word()
            && t[i].lc() == t[i + 2].lc()
            && t[i + 1].lc() == t[i + 3].lc()
            && t[i].trail.is_empty()
            && soft(&t[i + 1])
            && t[i + 2].trail.is_empty()
        {
            t[i + 1].trail = t[i + 3].trail.clone();
            t.drain(i + 2..i + 4);
            continue;
        }
        i += 1;
    }
    t
}

// ---------------------------------------------------------------------------------------
// Self-corrections

#[derive(Clone, Copy, PartialEq)]
enum Marker {
    /// "actually", "sorry", "I mean": only same-kind replacements (number, day, "to X").
    Weak,
    /// "no wait", "wait no", "or rather": also anchored or short generic replacements.
    Strong,
    /// "scratch that", "delete that": drop the previous sentence.
    Scratch,
}

const CONJUNCTIONS: &[&str] = &[
    "and", "but", "or", "so", "because", "then", "while", "although",
];
const PREPOSITIONS: &[&str] = &[
    "to", "at", "on", "in", "for", "with", "from", "by", "into", "onto",
];
const DAYS: &[&str] = &[
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "today",
    "tomorrow",
    "tonight",
    "yesterday",
];
const NUMBER_WORDS: &[&str] = &[
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    "eleven", "twelve", "fifteen", "twenty", "thirty", "forty", "fifty", "sixty", "hundred",
    "thousand", "noon", "midnight", "half",
];
const NUMBER_SUFFIXES: &[&str] = &["am", "pm", "a.m", "p.m", "o'clock", "percent"];
/// "sorry to say", "to be honest": "to" + verb is not a corrected destination.
const TO_VERBS: &[&str] = &[
    "be",
    "say",
    "hear",
    "bother",
    "tell",
    "see",
    "ask",
    "interrupt",
    "keep",
    "have",
    "do",
    "make",
    "get",
    "disappoint",
];
/// Words before "scratch that"/"delete that" that make it literal ("I need to scratch that").
const SCRATCH_LITERAL_AFTER: &[&str] = &[
    "to", "can't", "cannot", "can", "will", "would", "could", "should", "must", "may", "might",
    "i", "you", "we", "they", "he", "she", "just", "don't", "didn't", "please", "gonna", "wanna",
    "and", "or", "then", "never", "also", "always", "not", "let's", "dogs", "cats",
];

fn is_number(t: &Tok) -> bool {
    t.is_word()
        && (t.core.starts_with(|c: char| c.is_ascii_digit())
            || NUMBER_WORDS.contains(&t.lc().as_str()))
}

/// Words after "no wait" that make "wait" a verb ("no, wait for it").
const WAIT_AS_VERB_NEXT: &[&str] = &["for", "until", "till", "a", "up", "and", "around"];

fn marker_at(t: &[Tok], i: usize) -> Option<(usize, Marker)> {
    let lc = |k: usize| {
        t.get(k)
            .filter(|x| x.is_word())
            .map(Tok::lc)
            .unwrap_or_default()
    };
    let prev = i.checked_sub(1).map(&lc).unwrap_or_default();
    let first_open = !t[i].ends_sentence();
    let m = match (lc(i).as_str(), lc(i + 1).as_str()) {
        // "no, wait for it" / "wait until Monday": "wait" is the verb, not a correction.
        ("no", "wait") if WAIT_AS_VERB_NEXT.contains(&lc(i + 2).as_str()) => return None,
        ("no", "wait") | ("wait", "no") | ("or", "rather") if first_open => (2, Marker::Strong),
        ("scratch", "that") | ("delete", "that") if first_open => (2, Marker::Scratch),
        ("i", "mean")
            if t[i].trail.is_empty()
                && !["what", "that's", "which", "you", "know", "if", "thats"]
                    .contains(&prev.as_str()) =>
        {
            (2, Marker::Weak)
        }
        ("actually", _) => (1, Marker::Weak),
        ("sorry", _)
            if ![
                "i'm", "im", "am", "so", "very", "really", "i", "be", "feel", "was", "were", "are",
                "is", "not", "say", "said",
            ]
            .contains(&prev.as_str()) =>
        {
            (1, Marker::Weak)
        }
        _ => return None,
    };
    // A marker that ends its own sentence ("Actually." / "Sorry.") is not a correction.
    if t[i + m.0 - 1].trail.contains(['.', '!', '?']) && m.1 == Marker::Weak {
        return None;
    }
    Some(m)
}

/// Lowercase the first correction word when it is only capitalized because the speech
/// recognizer started a new sentence ("No wait. To Sarah.").
fn decapitalize(t: &mut Tok) {
    let lc = t.lc();
    if lc != t.core
        && (PREPOSITIONS.contains(&lc.as_str())
            || NUMBER_WORDS.contains(&lc.as_str())
            || DETERMINERS.contains(&lc.as_str()))
    {
        t.core = lc;
    }
}

fn self_corrections(mut t: Vec<Tok>) -> Vec<Tok> {
    let mut i = 1;
    while i < t.len() {
        let Some((mlen, kind)) = marker_at(&t, i) else {
            i += 1;
            continue;
        };
        if !t[i - 1].is_word() {
            i += 1;
            continue;
        }
        // Start of the sentence the marker corrects (the word right before may end it).
        let clause_start = (0..i.saturating_sub(1))
            .rev()
            .find(|&j| t[j].ends_sentence())
            .map_or(0, |j| j + 1);
        let c0 = i + mlen;
        if kind == Marker::Scratch {
            if is_lc(t.get(i - 1), SCRATCH_LITERAL_AFTER) {
                i += 1;
                continue;
            }
            t.drain(clause_start..c0);
            i = clause_start.max(1);
            continue;
        }
        if c0 >= t.len() || !t[c0].is_word() {
            i += 1;
            continue;
        }
        let c_end = (c0..t.len())
            .find(|&k| !t[k].is_word() || t[k].has_punct())
            .map_or(t.len(), |k| if t[k].is_word() { k + 1 } else { k });
        let c_len = c_end - c0;
        let c_first = t[c0].lc();
        let after_sentence_end = t[i - 1].ends_sentence();
        let c_is_fragment = c_end == t.len() || t[c_end - 1].ends_sentence();
        let back = |n: usize| clause_start.max(i.saturating_sub(n));
        let has_conj = |r: std::ops::Range<usize>| {
            t[r].iter().any(|x| CONJUNCTIONS.contains(&x.lc().as_str()))
        };

        // (start of replaced span, tokens of C to keep in place of the old span's number)
        let mut target: Option<usize> = None;
        let mut number_only = None;
        if is_number(&t[c0]) {
            if let Some(j) = (back(3)..i).rev().find(|&j| is_number(&t[j])) {
                let np_old = 1 + usize::from(is_lc(t.get(j + 1), NUMBER_SUFFIXES) && j + 1 < i);
                let np_new = 1 + usize::from(is_lc(t.get(c0 + 1), NUMBER_SUFFIXES));
                let ok = !has_conj(j..i) && !(after_sentence_end && c_len > np_new);
                if ok {
                    target = Some(j);
                    if i - j > np_old && c_len == np_new {
                        number_only = Some(np_old);
                    }
                }
            }
        } else if DAYS.contains(&c_first.as_str()) {
            target = (back(3)..i)
                .rev()
                .find(|&j| DAYS.contains(&t[j].lc().as_str()))
                .filter(|&j| !has_conj(j..i) && !(after_sentence_end && c_len > 1));
        } else if PREPOSITIONS.contains(&c_first.as_str())
            && !(c_first == "to" && is_lc(t.get(c0 + 1), TO_VERBS))
        {
            target = (back(6)..i)
                .rev()
                .find(|&j| t[j].lc() == c_first)
                .filter(|&j| {
                    kind == Marker::Strong
                        || (!has_conj(j..i) && (!after_sentence_end || c_is_fragment))
                });
        }
        if target.is_none() && kind == Marker::Strong {
            target = (back(8)..i).rev().find(|&j| t[j].lc() == c_first);
            if target.is_none() {
                let k = (c0..c_end)
                    .position(|x| CONJUNCTIONS.contains(&t[x].lc().as_str()))
                    .unwrap_or(c_len);
                // Only a one-word swap ("left no wait right"): for longer corrections the
                // replaced span is a guess that can delete words the speaker meant to keep.
                if k == 1 && i - clause_start >= k {
                    target = Some(i - k);
                }
            }
        }
        let Some(j) = target else {
            i += 1;
            continue;
        };
        decapitalize(&mut t[c0]);
        if let Some(np_old) = number_only {
            // "at 2 tomorrow actually 3" -> "at 3 tomorrow": swap only the number.
            let new: Vec<Tok> = t[c0..c_end].to_vec();
            let mid: Vec<Tok> = t[j + np_old..i].to_vec();
            let mut repl = new;
            if let Some(last) = repl.last_mut() {
                last.trail.clear();
            }
            repl.extend(mid);
            if let (Some(last), Some(c_last)) = (repl.last_mut(), t.get(c_end - 1)) {
                last.trail = c_last.trail.clone();
            }
            t.splice(j..c_end, repl);
        } else {
            t.drain(j..c0);
        }
        i = j.max(1);
    }
    t
}

// ---------------------------------------------------------------------------------------
// Spoken lists

const ORDINALS: &[&[&str]] = &[
    &["first", "firstly"],
    &["second", "secondly"],
    &["third", "thirdly"],
    &["fourth", "fourthly"],
    &["fifth", "fifthly"],
    &["sixth"],
    &["seventh"],
    &["eighth"],
    &["ninth"],
    &["tenth"],
];
const CARDINALS: &[&str] = &[
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
];
const LIST_INTRO: &[&str] = &[
    "are", "is", "were", "be", "follows", "steps", "things", "items", "points", "reasons", "need",
    "so", "okay", "ok", "and", "then", "list", "agenda", "plan",
];
const NOT_ORDINAL_AFTER: &[&str] = &[
    "a", "the", "one", "per", "every", "this", "that", "my", "your", "his", "her", "our", "their",
    "its", "each", "in", "came", "come", "comes", "coming", "finished", "finish", "place", "half",
    "split", "wait", "just", "at", "for",
];
const NOT_ORDINAL_BEFORE: &[&str] = &[
    "time", "place", "half", "floor", "grade", "hand", "quarter", "class", "person", "day", "week",
    "year", "name", "round", "line", "page", "draft", "version", "chapter", "row", "column", "and",
    "or", "to", "of",
];

/// A marker span: (start token, number of tokens).
type Span = (usize, usize);

fn ordinal_markers(t: &[Tok]) -> Vec<Span> {
    for p in 0..t.len() {
        if !is_lc(t.get(p), ORDINALS[0]) {
            continue;
        }
        let prev = p.checked_sub(1).and_then(|k| t.get(k));
        let first_of_all = is_lc(t.get(p + 1), &["of"]) && is_lc(t.get(p + 2), &["all"]);
        let first_ok = (at_boundary(prev) || is_lc(prev, LIST_INTRO))
            && (first_of_all || !is_lc(t.get(p + 1), NOT_ORDINAL_BEFORE))
            && t.get(p + 1).is_some_and(Tok::is_word);
        if !first_ok {
            continue;
        }
        let mut markers = vec![(p, if first_of_all { 3 } else { 1 })];
        let mut q = p + markers[0].1 + 1;
        while q < t.len() {
            let n = markers.len();
            let is_next = n < ORDINALS.len() && is_lc(t.get(q), ORDINALS[n]);
            let is_final = n >= 2 && is_lc(t.get(q), &["finally", "lastly"]);
            let ok = (is_next || is_final)
                && !is_lc(t.get(q - 1), NOT_ORDINAL_AFTER)
                && !is_lc(t.get(q + 1), NOT_ORDINAL_BEFORE)
                && t.get(q + 1).is_some_and(Tok::is_word);
            if ok {
                markers.push((q, 1));
                q += 2;
                if is_final {
                    break;
                }
            } else {
                q += 1;
            }
        }
        if markers.len() >= 2 {
            return markers;
        }
    }
    Vec::new()
}

/// "number one ... number two", "One, ... Two, ... Three, ..." (bare words need 3 items),
/// "1. ... 2. ...".
fn cardinal_markers(t: &[Tok]) -> Vec<Span> {
    let mut markers: Vec<Span> = Vec::new();
    let mut bare = false;
    let mut q = 0;
    while q < t.len() {
        let n = markers.len();
        if n >= CARDINALS.len() {
            break;
        }
        let digit = (n + 1).to_string();
        let is_n = |x: Option<&Tok>| {
            x.is_some_and(|x| x.is_word() && (x.lc() == CARDINALS[n] || x.core == digit))
        };
        let prev = q.checked_sub(1).and_then(|k| t.get(k));
        let content_after = |k: usize| t.get(k).is_some_and(Tok::is_word);
        if is_lc(t.get(q), &["number"]) && is_n(t.get(q + 1)) && content_after(q + 2) {
            markers.push((q, 2));
            q += 3;
        } else if is_n(t.get(q))
            && t[q].core == digit
            && (t[q].trail.starts_with('.') || t[q].trail.starts_with(')'))
            && at_boundary(prev)
            && content_after(q + 1)
        {
            markers.push((q, 1));
            q += 2;
        } else if is_n(t.get(q))
            && t[q].lc() == CARDINALS[n]
            && t[q].trail.starts_with([',', '.', ':'])
            && (at_boundary(prev) || (n == 0 && is_lc(prev, LIST_INTRO)))
            && content_after(q + 1)
        {
            markers.push((q, 1));
            bare = true;
            q += 2;
        } else {
            q += 1;
        }
    }
    if markers.len() >= if bare { 3 } else { 2 } {
        markers
    } else {
        Vec::new()
    }
}

fn bullet_markers(t: &[Tok]) -> Vec<Span> {
    let mut markers: Vec<Span> = Vec::new();
    let mut q = 0;
    while q < t.len() {
        let one = is_lc(t.get(q), &["bullet-point", "bulletpoint"]);
        let two = is_lc(t.get(q), &["bullet"]) && is_lc(t.get(q + 1), &["point"]);
        let len = if two { 2 } else { usize::from(one) };
        if len > 0 && t.get(q + len).is_some_and(Tok::is_word) {
            markers.push((q, len));
            q += len + 1;
        } else {
            q += 1;
        }
    }
    if markers.len() >= 2 {
        markers
    } else {
        Vec::new()
    }
}

/// Turn marker spans into list lines. Returns the tokens and whether the text ends inside
/// the list (then no terminal period is added).
fn build_list(t: &[Tok], markers: &[Span], numbered: bool) -> Option<(Vec<Tok>, bool)> {
    let mut out: Vec<Tok> = t[..markers[0].0].to_vec();
    if is_lc(out.last(), &["and"]) {
        out.pop();
    }
    if let Some(last) = out.last_mut().filter(|l| l.is_word()) {
        if !last.trail.contains(['.', ':', '?', '!']) {
            last.trail = last.trail.trim_end_matches([',', ';']).to_string();
            last.trail.push(':');
        }
    }
    let mut ends_in_list = true;
    for (k, &(s, len)) in markers.iter().enumerate() {
        let end = markers.get(k + 1).map_or(t.len(), |m| m.0);
        let mut item: Vec<Tok> = t[s + len..end].to_vec();
        let mut rest: Vec<Tok> = Vec::new();
        if k + 1 == markers.len() {
            if let Some(cut) = item.iter().position(Tok::ends_sentence) {
                if cut + 1 < item.len() {
                    rest = item.split_off(cut + 1);
                    while rest.first().is_some_and(|x| x.brk > 0) {
                        rest.remove(0);
                    }
                }
            }
        }
        while item.last().is_some_and(|x| x.brk > 0) {
            item.pop();
        }
        if k + 1 < markers.len() && is_lc(item.last(), &["and"]) {
            let and_trail = item.pop().map(|a| a.trail).unwrap_or_default();
            if let Some(l) = item.last_mut() {
                l.trail = and_trail;
            }
        }
        if let Some(l) = item.last_mut() {
            l.trail = l.trail.trim_end_matches([',', ';', ':']).to_string();
        }
        if !item.iter().any(Tok::is_word) {
            return None;
        }
        if !out.is_empty() {
            out.push(Tok::brk(1));
        }
        out.push(if numbered {
            Tok::marker("", &(k + 1).to_string(), ".")
        } else {
            Tok::marker("-", "", "")
        });
        out.extend(item);
        if !rest.is_empty() {
            out.push(Tok::brk(2));
            out.extend(rest);
            ends_in_list = false;
        }
    }
    Some((out, ends_in_list))
}

fn spoken_lists(t: Vec<Tok>) -> (Vec<Tok>, bool) {
    let bullets = bullet_markers(&t);
    let built = if !bullets.is_empty() {
        build_list(&t, &bullets, false)
    } else {
        let ord = ordinal_markers(&t);
        let markers = if ord.is_empty() {
            cardinal_markers(&t)
        } else {
            ord
        };
        if markers.is_empty() {
            None
        } else {
            build_list(&t, &markers, true)
        }
    };
    match built {
        Some(r) => r,
        None => (t, false),
    }
}

// ---------------------------------------------------------------------------------------
// Capitalization, punctuation, questions

const SUBJECTS: &[&str] = &["i", "we", "you", "they", "he", "she", "it"];
const WH: &[&str] = &[
    "what", "who", "where", "when", "why", "how", "which", "whose", "whom", "what's", "who's",
    "where's", "when's", "how's", "why's",
];
const AUX: &[&str] = &[
    "is",
    "are",
    "am",
    "was",
    "were",
    "can",
    "could",
    "would",
    "should",
    "do",
    "does",
    "did",
    "will",
    "have",
    "has",
    "shall",
    "may",
    "might",
    "isn't",
    "aren't",
    "can't",
    "couldn't",
    "wouldn't",
    "shouldn't",
    "don't",
    "doesn't",
    "didn't",
    "won't",
    "haven't",
    "hasn't",
    "wasn't",
    "weren't",
];
const AUX_FOLLOWERS: &[&str] = &[
    "i",
    "we",
    "you",
    "they",
    "he",
    "she",
    "it",
    "there",
    "anyone",
    "anybody",
    "someone",
    "somebody",
    "everyone",
    "everybody",
    "any",
    "that",
    "this",
    "these",
    "those",
    "not",
    "the",
    "a",
    "an",
    "my",
    "your",
    "our",
    "his",
    "her",
    "their",
    "its",
    "we're",
    "it's",
];
const LEAD_INS: &[&str] = &[
    "so", "and", "but", "okay", "ok", "hey", "also", "then", "well", "oh",
];

/// Does this English sentence (unpunctuated words) read as a question?
fn tokens_are_question(words: &[&Tok]) -> bool {
    let mut w: Vec<&Tok> = words.iter().copied().filter(|t| t.is_word()).collect();
    // "Hey John, can you ..." -> start after a short vocative/lead-in ending with a comma.
    if let Some(k) = w.iter().take(4).position(|t| t.trail.contains(',')) {
        if k + 1 < w.len() {
            w.drain(..=k);
        }
    }
    while w.len() > 1 && LEAD_INS.contains(&w[0].lc().as_str()) {
        w.remove(0);
    }
    let Some(first) = w.first() else {
        return false;
    };
    let w0 = first.lc().replace('’', "'");
    let w1 = w
        .get(1)
        .map(|t| t.lc().replace('’', "'"))
        .unwrap_or_default();
    if ["do", "don't", "have"].contains(&w0.as_str()) {
        // "do it now", "have a nice day" are imperatives.
        return SUBJECTS.contains(&w1.as_str()) && w1 != "it"
            || [
                "anyone",
                "anybody",
                "someone",
                "somebody",
                "everyone",
                "everybody",
            ]
            .contains(&w1.as_str());
    }
    if WH.contains(&w0.as_str()) {
        if w0 == "what" && (w1 == "a" || w1 == "an") {
            return false;
        }
        return !SUBJECTS.contains(&w1.as_str());
    }
    AUX.contains(&w0.as_str()) && AUX_FOLLOWERS.contains(&w1.as_str())
}

/// Whether a (possibly punctuated) English utterance looks like a question. Used by the LLM
/// output guard to spot answers.
pub fn looks_like_question(text: &str) -> bool {
    if text.contains('?') {
        return true;
    }
    let toks = remove_fillers(tokenize(text));
    let refs: Vec<&Tok> = toks.iter().collect();
    tokens_are_question(&refs)
}

fn is_i(lc: &str) -> bool {
    matches!(
        lc,
        "i" | "i'm" | "i'll" | "i've" | "i'd" | "i’m" | "i’ll" | "i’ve" | "i’d"
    )
}

/// Leave identifiers, URLs, file names and mixed-case brands ("iPhone") as typed.
fn is_technical(core: &str) -> bool {
    core.chars().skip(1).any(char::is_uppercase)
        || core.contains(['/', '@', '_'])
        || (core.contains('.') && core.chars().filter(|c| c.is_alphabetic()).count() > 3)
}

fn capitalize_first(s: &mut String) {
    if let Some(f) = s.chars().next() {
        if f.is_lowercase() {
            *s = f.to_uppercase().chain(s.chars().skip(1)).collect();
        }
    }
}

fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}')
}

fn finish(mut t: Vec<Tok>, english: bool, ends_in_list: bool) -> Vec<Tok> {
    // Tidy line breaks: none at the edges, never two in a row.
    let mut tidy: Vec<Tok> = Vec::new();
    for tok in t.drain(..) {
        if tok.brk > 0 {
            match tidy.last_mut() {
                None => continue,
                Some(l) if l.brk > 0 => l.brk = l.brk.max(tok.brk),
                Some(_) => tidy.push(tok),
            }
        } else {
            tidy.push(tok);
        }
    }
    while tidy.last().is_some_and(|x| x.brk > 0) {
        tidy.pop();
    }
    let mut t = tidy;
    // A sentence before a new paragraph gets its period ("I'll be late.\n\nSee you").
    let mut since_boundary = 0;
    for k in 0..t.len() {
        if t[k].brk == 2 && k > 0 && since_boundary >= 3 {
            let p = &mut t[k - 1];
            if p.is_word() && p.trail.is_empty() {
                p.trail.push('.');
            }
        }
        since_boundary = if t[k].ends_sentence() || t[k].has_punct() {
            0
        } else {
            since_boundary + 1
        };
    }
    // Capitals.
    let mut cap = true;
    for tok in t.iter_mut() {
        if tok.brk > 0 {
            cap = true;
            continue;
        }
        if english && is_i(&tok.lc()) {
            capitalize_first(&mut tok.core);
        }
        if tok.core.chars().any(char::is_alphabetic) {
            if cap && tok.lead.is_empty() && !is_technical(&tok.core) {
                capitalize_first(&mut tok.core);
            }
            cap = false;
        }
        if tok.ends_sentence() {
            cap = true;
        }
    }
    // Terminal punctuation.
    if !ends_in_list {
        let start = (0..t.len().saturating_sub(1))
            .rev()
            .find(|&k| t[k].ends_sentence())
            .map_or(0, |k| k + 1);
        let question = english && tokens_are_question(&t[start..].iter().collect::<Vec<_>>());
        if let Some(last) = t.last_mut().filter(|l| l.is_word()) {
            last.trail = last
                .trail
                .trim_end_matches([',', ';', ':', '-'])
                .to_string();
            let ends_alnum = last
                .render()
                .chars()
                .last()
                .is_some_and(char::is_alphanumeric);
            if ends_alnum {
                let c = last.core.chars().last().unwrap_or('a');
                last.trail.push_str(if question {
                    "?"
                } else if !english && is_cjk(c) {
                    "。"
                } else {
                    "."
                });
            }
        }
    }
    t
}

// ---------------------------------------------------------------------------------------
// Tone

fn single_short_sentence(s: &str) -> bool {
    let body = s.trim_end_matches(['.', '!', '?']);
    !s.contains('\n') && !body.contains(['.', '!', '?']) && s.split_whitespace().count() <= 20
}

fn apply_tone(s: String, tone: Tone) -> String {
    match tone {
        Tone::Formal => s,
        Tone::Casual | Tone::Excited => {
            if single_short_sentence(&s) && s.ends_with('.') && !s.ends_with("..") {
                s[..s.len() - 1].to_string()
            } else {
                s
            }
        }
        Tone::VeryCasual => {
            let lowered: String = s
                .split_inclusive(char::is_whitespace)
                .map(|w| {
                    let core = w.trim_matches(|c: char| !c.is_alphanumeric());
                    let letters: Vec<char> = core.chars().filter(|c| c.is_alphabetic()).collect();
                    let acronym = letters.len() >= 2 && letters.iter().all(|c| c.is_uppercase());
                    if acronym || is_technical(core) {
                        w.to_string()
                    } else {
                        w.to_lowercase()
                    }
                })
                .collect();
            match lowered.strip_suffix('.') {
                Some(x) if !x.ends_with('.') => x.to_string(),
                _ => lowered,
            }
        }
    }
}

pub fn clean(req: &CleanupRequest) -> String {
    let raw = req.raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    let english = is_english(req.language, raw);
    let mut t = tokenize(raw);
    let mut ends_in_list = false;
    if english {
        t = spoken_breaks(t);
        t = remove_fillers(t);
        t = collapse_stutters(t, false);
        t = self_corrections(t);
        (t, ends_in_list) = spoken_lists(t);
    } else {
        t = collapse_stutters(t, true);
    }
    let t = finish(t, english, ends_in_list);
    apply_tone(render(&t), req.tone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::AppCategory;

    fn req<'a>(raw: &'a str, tone: Tone, language: &'a str) -> CleanupRequest<'a> {
        CleanupRequest {
            raw,
            category: AppCategory::Other,
            tone,
            dictionary: &[],
            developer_mode: false,
            nearby_text: None,
            language,
        }
    }

    fn check(cases: &[(&str, &str)], tone: Tone, language: &str) {
        let mut failures = Vec::new();
        for (input, want) in cases {
            let got = clean(&req(input, tone, language));
            if got != *want {
                failures.push(format!("{input:?}\n   want {want:?}\n    got {got:?}"));
            }
        }
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }

    #[test]
    fn fillers() {
        check(
            &[
                ("um so I think we should uh go", "So I think we should go."),
                (
                    "Um, so I think we should, uh, go.",
                    "So I think we should go.",
                ),
                ("I like pizza", "I like pizza."),
                ("it looks like rain", "It looks like rain."),
                ("it was, like, really good", "It was really good."),
                ("so like we should leave", "So we should leave."),
                ("Like, I don't know.", "I don't know."),
                ("like I said we're done", "Like I said we're done."),
                ("things I like, such as tea", "Things I like, such as tea."),
                ("she was like no way", "She was like no way."),
                ("I was, you know, tired", "I was tired."),
                ("It's hard, you know?", "It's hard."),
                ("you know the answer", "You know the answer."),
                ("do you know where it is", "Do you know where it is?"),
                ("Is it ready, um?", "Is it ready?"),
                ("Yeah, um.", "Yeah."),
                ("um", ""),
                ("uh-huh that works", "Uh-huh that works."),
                ("hmm let me think", "Let me think."),
            ],
            Tone::Formal,
            "auto",
        );
    }

    #[test]
    fn stutters() {
        check(
            &[
                ("the the cat sat", "The cat sat."),
                ("I I think so", "I think so."),
                ("I, I think so", "I think so."),
                ("we we we should go", "We should go."),
                ("I think that that is wrong", "I think that that is wrong."),
                ("what it is is a mess", "What it is is a mess."),
                ("I think I think we should go", "I think we should go."),
                ("it is very very good", "It is very very good."),
                ("bye bye", "Bye bye."),
                ("it's 2 2 hours", "It's 2 2 hours."),
            ],
            Tone::Formal,
            "en",
        );
    }

    #[test]
    fn self_corrections() {
        check(
            &[
                ("meet at 2 actually 3pm", "Meet at 3pm."),
                ("meet at 2 tomorrow actually 3", "Meet at 3 tomorrow."),
                ("Meet at 2. Actually, 3pm.", "Meet at 3pm."),
                (
                    "Meet at 2. Actually, 3pm works better.",
                    "Meet at 2. Actually, 3pm works better.",
                ),
                ("send it to John, no wait, to Sarah", "Send it to Sarah."),
                ("Send it to John. No wait. To Sarah.", "Send it to Sarah."),
                (
                    "send it to John no wait to Sarah tomorrow",
                    "Send it to Sarah tomorrow.",
                ),
                (
                    "let's meet on Tuesday sorry Wednesday",
                    "Let's meet on Wednesday.",
                ),
                ("it costs 5 dollars I mean 6 dollars", "It costs 6 dollars."),
                (
                    "we should go left no wait right and then straight",
                    "We should go right and then straight.",
                ),
                ("it's blue or rather teal", "It's teal."),
                // Unanchored multi-word corrections are left for the LLM: guessing the
                // replaced span used to delete words the speaker meant to keep.
                (
                    "it's red or rather dark red",
                    "It's red or rather dark red.",
                ),
                (
                    "I'm going home or rather to the office",
                    "I'm going home or rather to the office.",
                ),
                (
                    "let's meet tomorrow, no wait, on Friday",
                    "Let's meet tomorrow, no wait, on Friday.",
                ),
                ("blue or rather teal", "Teal."),
                ("I'll send it no wait I'll email it", "I'll email it."),
                (
                    "give the book to the man no wait the woman",
                    "Give the book to the woman.",
                ),
                (
                    "I'll be there at 5. Scratch that. I'll be there at 6.",
                    "I'll be there at 6.",
                ),
                (
                    "send the report today scratch that send it tomorrow",
                    "Send it tomorrow.",
                ),
                ("I actually like it", "I actually like it."),
                ("it was actually 3 hours", "It was actually 3 hours."),
                ("I'm sorry to hear that", "I'm sorry to hear that."),
                (
                    "I went to the party, sorry to say",
                    "I went to the party, sorry to say.",
                ),
                (
                    "I went to the store, actually to be honest I didn't",
                    "I went to the store, actually to be honest I didn't.",
                ),
                (
                    "we sold 5 units and actually 10 more were returned",
                    "We sold 5 units and actually 10 more were returned.",
                ),
                (
                    "what I mean is we need more time",
                    "What I mean is we need more time.",
                ),
                (
                    "do you know what I mean by that",
                    "Do you know what I mean by that?",
                ),
                (
                    "I need to scratch that itch",
                    "I need to scratch that itch.",
                ),
                ("please delete that file", "Please delete that file."),
                ("I said no. Wait, what?", "I said no. Wait, what?"),
                // "wait" used as a verb is not a correction marker: keep every word.
                (
                    "the answer is no, wait for it",
                    "The answer is no, wait for it.",
                ),
                (
                    "tell them no, wait until Monday",
                    "Tell them no, wait until Monday.",
                ),
                (
                    "the answer is no wait a minute",
                    "The answer is no wait a minute.",
                ),
                ("Sorry, I'm late.", "Sorry, I'm late."),
                ("Actually, I agree.", "Actually, I agree."),
            ],
            Tone::Formal,
            "en",
        );
    }

    #[test]
    fn line_breaks_and_lists() {
        check(
            &[
                ("dear John new paragraph thanks for the update", "Dear John\n\nThanks for the update."),
                ("I'll be late new paragraph see you soon", "I'll be late.\n\nSee you soon."),
                ("first line new line second line", "First line\nSecond line."),
                ("we launched a new line of shoes", "We launched a new line of shoes."),
                ("put it on the next line", "Put it on the next line."),
                (
                    "the steps are first install node second run npm install third start the server",
                    "The steps are:\n1. Install node\n2. Run npm install\n3. Start the server",
                ),
                (
                    "First, install node. Second, run the tests. Then we're done.",
                    "1. Install node.\n2. Run the tests.\n\nThen we're done.",
                ),
                (
                    "So the plan is, first, we ship it, second, we test it, and finally, we celebrate.",
                    "So the plan is:\n1. We ship it\n2. We test it\n3. We celebrate.",
                ),
                ("I came first and she came second", "I came first and she came second."),
                ("first of all wait a second", "First of all wait a second."),
                ("shopping list bullet point milk bullet point eggs", "Shopping list:\n- Milk\n- Eggs"),
                ("number one buy milk number two call mom", "1. Buy milk\n2. Call mom"),
                ("One, buy milk. Two, call mom. Three, pay rent.", "1. Buy milk.\n2. Call mom.\n3. Pay rent."),
                ("I have one dog and two cats", "I have one dog and two cats."),
                ("one two three four", "One two three four."),
                ("bullet point milk", "Bullet point milk."),
            ],
            Tone::Formal,
            "en",
        );
    }

    #[test]
    fn punctuation_and_capitals() {
        check(
            &[
                ("how are you doing", "How are you doing?"),
                ("can you send me the file", "Can you send me the file?"),
                (
                    "hey John, are you coming tonight",
                    "Hey John, are you coming tonight?",
                ),
                ("so what do you think", "So what do you think?"),
                ("do it now", "Do it now."),
                ("will is here", "Will is here."),
                (
                    "when I get home I'll call you",
                    "When I get home I'll call you.",
                ),
                ("what a day", "What a day."),
                (
                    "what's the capital of france",
                    "What's the capital of france?",
                ),
                ("hello, how are you?", "Hello, how are you?"),
                ("Hello. How are you?", "Hello. How are you?"),
                ("i think i'm ready", "I think I'm ready."),
                ("the U.S. team won", "The U.S. team won."),
                ("talk to Dr. Smith today", "Talk to Dr. Smith today."),
                ("iPhone sales are up", "iPhone sales are up."),
                ("check https://example.com", "Check https://example.com."),
                ("camel case user id", "Camel case user id."),
                ("at file utils dot ts", "At file utils dot ts."),
                ("my calendar link", "My calendar link."),
                ("great work 🎉", "Great work 🎉"),
                ("  lots   of   space  ", "Lots of space."),
                ("ends with a comma,", "Ends with a comma."),
            ],
            Tone::Formal,
            "auto",
        );
    }

    #[test]
    fn tones() {
        check(
            &[
                ("sounds good see you there", "Sounds good see you there"),
                ("are you coming", "Are you coming?"),
                ("I'm here. Where are you?", "I'm here. Where are you?"),
                ("I'm here. See you soon.", "I'm here. See you soon."),
            ],
            Tone::Casual,
            "en",
        );
        check(
            &[("that is awesome", "That is awesome")],
            Tone::Excited,
            "en",
        );
        check(
            &[
                ("Hey John, I'm running late.", "hey john, i'm running late"),
                ("check the API docs", "check the API docs"),
                ("is it done", "is it done?"),
                ("I'm here. See you soon.", "i'm here. see you soon"),
            ],
            Tone::VeryCasual,
            "en",
        );
    }

    #[test]
    fn non_english_is_language_neutral() {
        check(
            &[
                ("hola hola cómo estás", "Hola cómo estás."),
                ("ich bin um drei Uhr da", "Ich bin um drei Uhr da."),
                ("um so like I mean", "Um so like I mean."),
            ],
            Tone::Formal,
            "es",
        );
        check(
            &[
                ("ich bin um drei Uhr da", "Ich bin um drei Uhr da."),
                ("eh pues no sé qué decir", "Eh pues no sé qué decir."),
                ("你好世界", "你好世界。"),
                ("um send the report", "Send the report."),
            ],
            Tone::Formal,
            "auto",
        );
    }

    #[test]
    fn rules_output_survives_later_passes() {
        let cleaned = clean(&req("camel case user id", Tone::Formal, "en"));
        assert_eq!(crate::devmode::apply(&cleaned), "userId.");
        let cleaned = clean(&req("um at file utils dot ts", Tone::Formal, "en"));
        assert_eq!(crate::devmode::apply(&cleaned), "@utils.ts.");
        let s = vec![crate::snippets::Snippet {
            id: 1,
            trigger: "my calendar link".into(),
            expansion: "https://cal.com/x".into(),
        }];
        let cleaned = clean(&req("um my calendar link", Tone::Formal, "en"));
        assert_eq!(crate::snippets::expand(&cleaned, &s), "https://cal.com/x");
    }

    #[test]
    fn question_detection() {
        assert!(looks_like_question("what's the capital of france"));
        assert!(looks_like_question("um can you help me"));
        assert!(looks_like_question("Done?"));
        assert!(!looks_like_question("when I get home I'll call"));
        assert!(!looks_like_question("send the file"));
    }
}
