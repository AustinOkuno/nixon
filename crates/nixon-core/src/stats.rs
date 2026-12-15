//! Usage stats derived from history. OWNER: storage agent. TODO.

use serde::{Deserialize, Serialize};

use crate::store::HistoryEntry;

/// Typing speed used as the baseline for "time saved".
pub const TYPING_WPM: f64 = 40.0;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Stats {
    pub total_words: u64,
    pub total_dictations: u64,
    /// Words per minute of speaking time across all dictations.
    pub avg_wpm: f64,
    pub time_saved_minutes: f64,
    /// Consecutive days (ending today or yesterday) with at least one dictation.
    pub current_streak_days: u32,
    pub longest_streak_days: u32,
    pub words_today: u64,
}

/// `today` is a local date as days since the Unix epoch; `utc_offset_minutes` converts
/// `created_at` millis to local days.
pub fn compute(history: &[HistoryEntry], today: i64, utc_offset_minutes: i32) -> Stats {
    let _ = (history, today, utc_offset_minutes);
    Stats::default()
}
