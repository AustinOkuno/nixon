//! Deterministic cleanup. TODO(text agent): fillers, false starts, self-corrections,
//! spoken lists, punctuation commands ("new paragraph", "comma"), capitalization, tone.

use super::CleanupRequest;

pub fn clean(req: &CleanupRequest) -> String {
    req.raw.trim().to_string()
}
