//! Learn dictionary words from the user's corrections of inserted text.
//! OWNER: text agent. Implementation TODO.

/// A word Nixon got wrong and the spelling the user changed it to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Correction {
    pub heard: String,
    pub corrected: String,
}

/// Compare what Nixon inserted with what the field contains after the user edited it,
/// and return likely vocabulary corrections (names, jargon), not ordinary rewrites.
pub fn corrections(inserted: &str, edited: &str) -> Vec<Correction> {
    let _ = (inserted, edited);
    Vec::new()
}
