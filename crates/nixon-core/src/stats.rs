//! Usage stats derived from history. OWNER: storage agent.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::store::HistoryEntry;

/// Typing speed used as the baseline for "time saved".
pub const TYPING_WPM: f64 = 40.0;

const DAY_MS: i64 = 86_400_000;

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

/// Local calendar day (days since the Unix epoch) of a Unix-millis timestamp.
pub fn local_day(ms: i64, utc_offset_minutes: i32) -> i64 {
    (ms + i64::from(utc_offset_minutes) * 60_000).div_euclid(DAY_MS)
}

/// Today's local day, for `compute`'s `today` argument.
pub fn today_local_days(now_ms: i64, utc_offset_minutes: i32) -> i64 {
    local_day(now_ms, utc_offset_minutes)
}

/// `today` is a local date as days since the Unix epoch; `utc_offset_minutes` converts
/// `created_at` millis to local days.
///
/// WPM and time saved only use entries with a recorded duration, so a missing duration never
/// inflates the speed. Time saved is never negative.
pub fn compute(history: &[HistoryEntry], today: i64, utc_offset_minutes: i32) -> Stats {
    let mut stats = Stats {
        total_dictations: history.len() as u64,
        ..Stats::default()
    };
    let mut timed_words = 0u64;
    let mut speaking_ms = 0u64;
    let mut days = BTreeSet::new();
    for e in history {
        let words = u64::from(e.words);
        stats.total_words += words;
        if e.duration_ms > 0 {
            timed_words += words;
            speaking_ms += e.duration_ms;
        }
        let day = local_day(e.created_at, utc_offset_minutes);
        if day == today {
            stats.words_today += words;
        }
        days.insert(day);
    }

    let speaking_min = speaking_ms as f64 / 60_000.0;
    if speaking_min > 0.0 {
        stats.avg_wpm = timed_words as f64 / speaking_min;
        stats.time_saved_minutes = (timed_words as f64 / TYPING_WPM - speaking_min).max(0.0);
    }

    let mut run = 0u32;
    let mut prev: Option<i64> = None;
    for &d in &days {
        run = if prev == Some(d - 1) { run + 1 } else { 1 };
        stats.longest_streak_days = stats.longest_streak_days.max(run);
        prev = Some(d);
    }

    let start = if days.contains(&today) {
        Some(today)
    } else if days.contains(&(today - 1)) {
        Some(today - 1)
    } else {
        None
    };
    if let Some(mut d) = start {
        while days.contains(&d) {
            stats.current_streak_days += 1;
            d -= 1;
        }
    }
    stats
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR_MS: i64 = 3_600_000;

    fn at(ms: i64, words: u32, duration_ms: u64) -> HistoryEntry {
        HistoryEntry {
            created_at: ms,
            words,
            duration_ms,
            kind: "dictation".into(),
            ..Default::default()
        }
    }

    /// Noon UTC on epoch day `d`.
    fn day(d: i64) -> i64 {
        d * DAY_MS + 12 * HOUR_MS
    }

    #[test]
    fn empty_history_is_all_zero() {
        assert_eq!(compute(&[], 100, 0), Stats::default());
    }

    #[test]
    fn local_day_handles_offsets_and_negative_times() {
        assert_eq!(local_day(0, 0), 0);
        assert_eq!(local_day(-1, 0), -1);
        assert_eq!(local_day(DAY_MS - 1, 60), 1);
        assert_eq!(local_day(0, -60), -1);
        assert_eq!(today_local_days(day(5), 0), 5);
    }

    #[test]
    fn totals_wpm_and_time_saved() {
        // 120 words in 1 min + 60 words in 1 min = 90 WPM. Typing 180 words at 40 WPM = 4.5 min.
        let h = [
            at(day(1), 120, 60_000),
            at(day(1), 60, 60_000),
            at(day(1), 10, 0),
        ];
        let s = compute(&h, 1, 0);
        assert_eq!(s.total_words, 190);
        assert_eq!(s.total_dictations, 3);
        assert!((s.avg_wpm - 90.0).abs() < 1e-9);
        assert!((s.time_saved_minutes - 2.5).abs() < 1e-9);
        assert_eq!(s.words_today, 190);
    }

    #[test]
    fn slow_speech_never_saves_negative_time() {
        let s = compute(&[at(day(1), 10, 600_000)], 1, 0);
        assert_eq!(s.time_saved_minutes, 0.0);
        assert!((s.avg_wpm - 1.0).abs() < 1e-9);
    }

    #[test]
    fn timezone_boundary_counts_local_day() {
        // 23:30 local on day 10 in UTC-5 is 04:30 UTC on day 11.
        let ms = 11 * DAY_MS + 4 * HOUR_MS + 30 * 60_000;
        let offset = -300;
        assert_eq!(local_day(ms, offset), 10);
        let local = compute(&[at(ms, 7, 1000)], 10, offset);
        assert_eq!((local.words_today, local.current_streak_days), (7, 1));
        // Same instant read in UTC belongs to day 11, so it is not "today" on day 10.
        let utc = compute(&[at(ms, 7, 1000)], 10, 0);
        assert_eq!(utc.words_today, 0);
    }

    #[test]
    fn gaps_break_streaks() {
        let h = [
            at(day(1), 1, 0),
            at(day(2), 1, 0),
            at(day(3), 1, 0),
            at(day(3), 1, 0),
            // gap on day 4
            at(day(5), 1, 0),
            at(day(6), 1, 0),
        ];
        let s = compute(&h, 6, 0);
        assert_eq!(s.longest_streak_days, 3);
        assert_eq!(s.current_streak_days, 2);
        // two days without dictating: streak is over
        assert_eq!(compute(&h, 8, 0).current_streak_days, 0);
    }

    #[test]
    fn streak_ending_yesterday_is_still_current() {
        let h = [at(day(8), 1, 0), at(day(9), 1, 0)];
        let s = compute(&h, 10, 0);
        assert_eq!(s.current_streak_days, 2);
        assert_eq!(s.longest_streak_days, 2);
        assert_eq!(s.words_today, 0);
    }
}
