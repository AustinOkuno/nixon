//! SQLite storage: history, dictionary, snippets, settings. OWNER: storage agent.
//!
//! Schema changes go through [`MIGRATIONS`], applied in order and tracked with
//! `PRAGMA user_version`. Never edit a shipped migration; append a new one.

use std::path::Path;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};
use serde::{Deserialize, Serialize};

use crate::dictionary::DictEntry;
use crate::settings::Settings;
use crate::snippets::Snippet;
use crate::{Error, Result};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct HistoryEntry {
    pub id: i64,
    /// Unix millis.
    pub created_at: i64,
    pub raw: String,
    pub cleaned: String,
    pub app: String,
    pub category: String,
    pub duration_ms: u64,
    pub words: u32,
    /// "dictation" | "command"
    pub kind: String,
    /// Path of the stored WAV when audio retention is on.
    pub audio_path: Option<String>,
    /// Latency breakdown (key release → text), so slow steps are visible in History.
    #[serde(default)]
    pub stt_ms: u64,
    #[serde(default)]
    pub llm_ms: u64,
    #[serde(default)]
    pub total_ms: u64,
    /// False when the rules cleanup was inserted (LLM off, slow or rejected).
    #[serde(default)]
    pub used_llm: bool,
}

const DAY_MS: i64 = 86_400_000;

type Migration = fn(&Transaction) -> Result<()>;

/// Index i upgrades the schema from user_version i to i + 1.
const MIGRATIONS: &[Migration] = &[
    migrate_v1_tables,
    migrate_v2_history_fts,
    migrate_v3_timings,
];

fn migrate_v3_timings(tx: &Transaction) -> Result<()> {
    tx.execute_batch(
        "ALTER TABLE history ADD COLUMN stt_ms INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE history ADD COLUMN llm_ms INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE history ADD COLUMN total_ms INTEGER NOT NULL DEFAULT 0;
         ALTER TABLE history ADD COLUMN used_llm INTEGER NOT NULL DEFAULT 0;",
    )?;
    Ok(())
}

fn migrate_v1_tables(tx: &Transaction) -> Result<()> {
    tx.execute_batch(
        "CREATE TABLE settings (
             id   INTEGER PRIMARY KEY CHECK (id = 1),
             json TEXT NOT NULL
         );
         CREATE TABLE history (
             id          INTEGER PRIMARY KEY AUTOINCREMENT,
             created_at  INTEGER NOT NULL,
             raw         TEXT NOT NULL,
             cleaned     TEXT NOT NULL,
             app         TEXT NOT NULL,
             category    TEXT NOT NULL,
             duration_ms INTEGER NOT NULL,
             words       INTEGER NOT NULL,
             kind        TEXT NOT NULL,
             audio_path  TEXT
         );
         CREATE INDEX history_created_at ON history (created_at);
         -- `key` is the Unicode-lowercased word/trigger (computed in Rust: NOCASE is ASCII-only).
         CREATE TABLE dictionary (
             id           INTEGER PRIMARY KEY AUTOINCREMENT,
             word         TEXT NOT NULL,
             key          TEXT NOT NULL UNIQUE,
             sounds_like  TEXT NOT NULL DEFAULT '[]',
             auto_learned INTEGER NOT NULL DEFAULT 0
         );
         CREATE TABLE snippets (
             id        INTEGER PRIMARY KEY AUTOINCREMENT,
             trigger   TEXT NOT NULL,
             key       TEXT NOT NULL UNIQUE,
             expansion TEXT NOT NULL
         );",
    )?;
    Ok(())
}

/// Full-text index over history, kept in sync by triggers. Skipped (LIKE fallback) when the
/// linked SQLite lacks FTS5; the bundled build has it.
fn migrate_v2_history_fts(tx: &Transaction) -> Result<()> {
    if !fts5_available(tx)? {
        log::warn!("SQLite built without FTS5; history search falls back to LIKE");
        return Ok(());
    }
    tx.execute_batch(
        "CREATE VIRTUAL TABLE history_fts USING fts5(
             raw, cleaned,
             content='history', content_rowid='id',
             tokenize='unicode61 remove_diacritics 2'
         );
         CREATE TRIGGER history_fts_ai AFTER INSERT ON history BEGIN
             INSERT INTO history_fts (rowid, raw, cleaned) VALUES (new.id, new.raw, new.cleaned);
         END;
         CREATE TRIGGER history_fts_ad AFTER DELETE ON history BEGIN
             INSERT INTO history_fts (history_fts, rowid, raw, cleaned)
             VALUES ('delete', old.id, old.raw, old.cleaned);
         END;
         CREATE TRIGGER history_fts_au AFTER UPDATE OF raw, cleaned ON history BEGIN
             INSERT INTO history_fts (history_fts, rowid, raw, cleaned)
             VALUES ('delete', old.id, old.raw, old.cleaned);
             INSERT INTO history_fts (rowid, raw, cleaned) VALUES (new.id, new.raw, new.cleaned);
         END;
         INSERT INTO history_fts (history_fts) VALUES ('rebuild');",
    )?;
    Ok(())
}

fn fts5_available(conn: &Connection) -> Result<bool> {
    Ok(
        conn.query_row("SELECT sqlite_compileoption_used('ENABLE_FTS5')", [], |r| {
            r.get::<_, bool>(0)
        })?,
    )
}

/// Lowercase key used for case-insensitive uniqueness of dictionary words and snippet triggers.
fn key_of(s: &str) -> String {
    s.trim().to_lowercase()
}

/// Trimmed, non-empty, case-insensitively unique variants, first spelling wins.
fn merge_variants<'a>(word: &str, variants: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let word_key = key_of(word);
    let mut seen = Vec::<String>::new();
    let mut out = Vec::new();
    for v in variants {
        let v = v.trim();
        let k = key_of(v);
        if v.is_empty() || k == word_key || seen.contains(&k) {
            continue;
        }
        seen.push(k);
        out.push(v.to_string());
    }
    out
}

/// Turn user input into an FTS5 MATCH expression: every word becomes a quoted prefix term
/// (`"meet"*`), terms are ANDed. Quoting neutralises FTS syntax (AND, NEAR, `:`, `-`, `^`...).
/// Returns `None` when nothing searchable is left.
fn fts_query(input: &str) -> Option<String> {
    let terms: Vec<String> = input
        .split_whitespace()
        .filter(|t| t.chars().any(char::is_alphanumeric))
        .map(|t| format!("\"{}\"*", t.replace('"', "\"\"")))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

/// `%input%` with LIKE wildcards escaped (use with `ESCAPE '\'`).
fn like_pattern(input: &str) -> String {
    let mut p = String::from("%");
    for c in input.chars() {
        if matches!(c, '%' | '_' | '\\') {
            p.push('\\');
        }
        p.push(c);
    }
    p.push('%');
    p
}

const HISTORY_COLS: &str =
    "h.id, h.created_at, h.raw, h.cleaned, h.app, h.category, h.duration_ms, h.words, h.kind, h.audio_path, h.stt_ms, h.llm_ms, h.total_ms, h.used_llm";

fn history_from_row(r: &Row) -> rusqlite::Result<HistoryEntry> {
    Ok(HistoryEntry {
        id: r.get(0)?,
        created_at: r.get(1)?,
        raw: r.get(2)?,
        cleaned: r.get(3)?,
        app: r.get(4)?,
        category: r.get(5)?,
        duration_ms: r.get::<_, i64>(6)?.max(0) as u64,
        words: r.get::<_, i64>(7)?.clamp(0, u32::MAX as i64) as u32,
        kind: r.get(8)?,
        audio_path: r.get(9)?,
        stt_ms: r.get::<_, i64>(10)?.max(0) as u64,
        llm_ms: r.get::<_, i64>(11)?.max(0) as u64,
        total_ms: r.get::<_, i64>(12)?.max(0) as u64,
        used_llm: r.get(13)?,
    })
}

/// Best-effort removal of retained audio for deleted history rows.
fn remove_audio(paths: Vec<String>) {
    for p in paths {
        if let Err(e) = std::fs::remove_file(&p) {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!("could not delete audio {p}: {e}");
            }
        }
    }
}

pub struct Store {
    conn: Connection,
    /// Whether `history_fts` exists (FTS5 search) or search uses LIKE.
    fts: bool,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let latest = MIGRATIONS.len() as i64;
        if version > latest {
            return Err(Error::Other(format!(
                "database schema v{version} is newer than this build (v{latest})"
            )));
        }
        for (i, migrate) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            let tx = conn.transaction()?;
            migrate(&tx)?;
            tx.pragma_update(None, "user_version", i as i64 + 1)?;
            tx.commit()?;
        }
        let fts = conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'history_fts'",
                [],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        Ok(Self { conn, fts })
    }

    /// Never fails on a bad blob: missing or unparsable settings fall back to defaults.
    pub fn load_settings(&self) -> Result<Settings> {
        let json: Option<String> = self
            .conn
            .query_row("SELECT json FROM settings WHERE id = 1", [], |r| r.get(0))
            .optional()?;
        let Some(json) = json else {
            return Ok(Settings::default());
        };
        Ok(serde_json::from_str(&json).unwrap_or_else(|e| {
            log::warn!("settings JSON is invalid ({e}); using defaults");
            Settings::default()
        }))
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (id, json) VALUES (1, ?1)
             ON CONFLICT (id) DO UPDATE SET json = excluded.json",
            [serde_json::to_string(s)?],
        )?;
        Ok(())
    }

    /// Inserts a new row (ignores `e.id`) and returns its id.
    pub fn add_history(&self, e: &HistoryEntry) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO history
                 (created_at, raw, cleaned, app, category, duration_ms, words, kind, audio_path,
                  stt_ms, llm_ms, total_ms, used_llm)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                e.created_at,
                e.raw,
                e.cleaned,
                e.app,
                e.category,
                e.duration_ms as i64,
                e.words,
                e.kind,
                e.audio_path,
                e.stt_ms as i64,
                e.llm_ms as i64,
                e.total_ms as i64,
                e.used_llm
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Newest first. `query` filters raw and cleaned text case-insensitively: with FTS5 every
    /// word must prefix-match a word of the entry ("meet" finds "meeting"); otherwise substring.
    pub fn list_history(
        &self,
        query: Option<&str>,
        limit: u32,
        offset: u32,
    ) -> Result<Vec<HistoryEntry>> {
        let query = query.map(str::trim).filter(|q| !q.is_empty());
        let order = "ORDER BY h.created_at DESC, h.id DESC LIMIT ?2 OFFSET ?3";
        let (sql, arg) = match query {
            None => (
                format!("SELECT {HISTORY_COLS} FROM history h WHERE ?1 IS NULL {order}"),
                None,
            ),
            Some(q) => match fts_query(q).filter(|_| self.fts) {
                Some(m) => (
                    format!(
                        "SELECT {HISTORY_COLS} FROM history h
                         JOIN history_fts f ON f.rowid = h.id
                         WHERE history_fts MATCH ?1 {order}"
                    ),
                    Some(m),
                ),
                None => (
                    format!(
                        "SELECT {HISTORY_COLS} FROM history h
                         WHERE h.raw LIKE ?1 ESCAPE '\\' OR h.cleaned LIKE ?1 ESCAPE '\\' {order}"
                    ),
                    Some(like_pattern(q)),
                ),
            },
        };
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params![arg, limit, offset], history_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_history(&self, id: i64) -> Result<Option<HistoryEntry>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {HISTORY_COLS} FROM history h WHERE h.id = ?1"),
                [id],
                history_from_row,
            )
            .optional()?)
    }

    /// Replace the cleaned text after the user edits it in the History view.
    /// Returns false when the entry does not exist.
    pub fn update_history_cleaned(&self, id: i64, cleaned: &str) -> Result<bool> {
        let n = self.conn.execute(
            "UPDATE history SET cleaned = ?2 WHERE id = ?1",
            params![id, cleaned],
        )?;
        Ok(n > 0)
    }

    /// Entries with `created_at >= since_ms`, oldest first (input for `stats::compute`).
    pub fn history_since(&self, since_ms: i64) -> Result<Vec<HistoryEntry>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {HISTORY_COLS} FROM history h WHERE h.created_at >= ?1
             ORDER BY h.created_at, h.id"
        ))?;
        let rows = stmt.query_map([since_ms], history_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Deletes the entry and its retained audio file, if any.
    pub fn delete_history(&self, id: i64) -> Result<()> {
        self.delete_history_where("id = ?1", id)?;
        Ok(())
    }

    /// Deletes every entry and all retained audio files.
    pub fn clear_history(&self) -> Result<()> {
        self.delete_history_where("?1 IS NOT NULL", 0)?;
        Ok(())
    }

    /// Delete entries older than `keep_days` days (and their audio). Returns rows removed.
    pub fn prune_history(&self, keep_days: u32) -> Result<usize> {
        let cutoff = chrono::Utc::now().timestamp_millis() - i64::from(keep_days) * DAY_MS;
        self.prune_history_before(cutoff)
    }

    /// Delete entries created before `cutoff_ms` (and their audio). Returns rows removed.
    pub fn prune_history_before(&self, cutoff_ms: i64) -> Result<usize> {
        self.delete_history_where("created_at < ?1", cutoff_ms)
    }

    fn delete_history_where(&self, cond: &str, arg: i64) -> Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let audio: Vec<String> = {
            let mut stmt = tx.prepare(&format!(
                "SELECT audio_path FROM history WHERE ({cond}) AND audio_path IS NOT NULL"
            ))?;
            let rows = stmt.query_map([arg], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let n = tx.execute(&format!("DELETE FROM history WHERE {cond}"), [arg])?;
        tx.commit()?;
        remove_audio(audio);
        Ok(n)
    }

    pub fn list_dictionary(&self) -> Result<Vec<DictEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, word, sounds_like, auto_learned FROM dictionary ORDER BY key, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, bool>(3)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, word, sounds_like, auto_learned) = row?;
            let sounds_like = serde_json::from_str(&sounds_like).unwrap_or_else(|e| {
                log::warn!("dictionary {id}: bad sounds_like JSON ({e}); ignoring");
                Vec::new()
            });
            out.push(DictEntry {
                id,
                word,
                sounds_like,
                auto_learned,
            });
        }
        Ok(out)
    }

    fn find_dictionary(&self, word: &str) -> Result<Option<DictEntry>> {
        let key = key_of(word);
        Ok(self
            .list_dictionary()?
            .into_iter()
            .find(|d| key_of(&d.word) == key))
    }

    /// Insert when id == 0, else update. Returns the id.
    ///
    /// Inserting a word that already exists (case-insensitively) merges its `sounds_like`
    /// into the existing entry, keeps the existing spelling and returns the existing id; the
    /// merged entry stays `auto_learned` only if both were. Updating to a word owned by
    /// another entry fails with a constraint error.
    pub fn upsert_dictionary(&self, e: &DictEntry) -> Result<i64> {
        let word = e.word.trim();
        if word.is_empty() {
            return Err(Error::Other("dictionary word is empty".into()));
        }
        if e.id == 0 {
            if let Some(existing) = self.find_dictionary(word)? {
                let merged = merge_variants(
                    &existing.word,
                    existing.sounds_like.iter().chain(&e.sounds_like),
                );
                self.conn.execute(
                    "UPDATE dictionary SET sounds_like = ?2, auto_learned = ?3 WHERE id = ?1",
                    params![
                        existing.id,
                        serde_json::to_string(&merged)?,
                        existing.auto_learned && e.auto_learned
                    ],
                )?;
                return Ok(existing.id);
            }
            self.conn.execute(
                "INSERT INTO dictionary (word, key, sounds_like, auto_learned)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    word,
                    key_of(word),
                    serde_json::to_string(&merge_variants(word, &e.sounds_like))?,
                    e.auto_learned
                ],
            )?;
            return Ok(self.conn.last_insert_rowid());
        }
        let n = self.conn.execute(
            "UPDATE dictionary SET word = ?2, key = ?3, sounds_like = ?4, auto_learned = ?5
             WHERE id = ?1",
            params![
                e.id,
                word,
                key_of(word),
                serde_json::to_string(&merge_variants(word, &e.sounds_like))?,
                e.auto_learned
            ],
        )?;
        if n == 0 {
            return Err(Error::Other(format!("dictionary entry {} not found", e.id)));
        }
        Ok(e.id)
    }

    /// Record a correction: `heard` should become `word`. Creates an auto-learned entry or adds
    /// `heard` to an existing entry's `sounds_like` (no duplicates). Returns the entry id.
    pub fn add_learned_word(&self, word: &str, heard: &str) -> Result<i64> {
        self.upsert_dictionary(&DictEntry {
            id: 0,
            word: word.to_string(),
            sounds_like: vec![heard.to_string()],
            auto_learned: true,
        })
    }

    pub fn delete_dictionary(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM dictionary WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn list_snippets(&self) -> Result<Vec<Snippet>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, trigger, expansion FROM snippets ORDER BY key, id")?;
        let rows = stmt.query_map([], |r| {
            Ok(Snippet {
                id: r.get(0)?,
                trigger: r.get(1)?,
                expansion: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Insert when id == 0, else update. Returns the id. Inserting a trigger that already
    /// exists (case-insensitively) replaces that snippet's expansion and returns its id.
    pub fn upsert_snippet(&self, s: &Snippet) -> Result<i64> {
        let trigger = s.trigger.trim();
        if trigger.is_empty() {
            return Err(Error::Other("snippet trigger is empty".into()));
        }
        if s.id == 0 {
            return Ok(self.conn.query_row(
                "INSERT INTO snippets (trigger, key, expansion) VALUES (?1, ?2, ?3)
                 ON CONFLICT (key) DO UPDATE SET expansion = excluded.expansion
                 RETURNING id",
                params![trigger, key_of(trigger), s.expansion],
                |r| r.get(0),
            )?);
        }
        let n = self.conn.execute(
            "UPDATE snippets SET trigger = ?2, key = ?3, expansion = ?4 WHERE id = ?1",
            params![s.id, trigger, key_of(trigger), s.expansion],
        )?;
        if n == 0 {
            return Err(Error::Other(format!("snippet {} not found", s.id)));
        }
        Ok(s.id)
    }

    pub fn delete_snippet(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM snippets WHERE id = ?1", [id])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        Store::open_in_memory().unwrap()
    }

    fn entry(created_at: i64, raw: &str, cleaned: &str) -> HistoryEntry {
        HistoryEntry {
            created_at,
            raw: raw.into(),
            cleaned: cleaned.into(),
            app: "code".into(),
            category: "work".into(),
            duration_ms: 3000,
            words: 5,
            kind: "dictation".into(),
            ..Default::default()
        }
    }

    #[test]
    fn timings_roundtrip() {
        let s = store();
        let mut e = entry(1, "a", "A.");
        e.stt_ms = 310;
        e.llm_ms = 900;
        e.total_ms = 1250;
        e.used_llm = true;
        let id = s.add_history(&e).unwrap();
        let back = s.get_history(id).unwrap().unwrap();
        assert_eq!(
            (back.stt_ms, back.llm_ms, back.total_ms, back.used_llm),
            (310, 900, 1250, true)
        );
    }

    fn texts(v: &[HistoryEntry]) -> Vec<&str> {
        v.iter().map(|e| e.cleaned.as_str()).collect()
    }

    #[test]
    fn store_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<Store>();
    }

    #[test]
    fn migrations_set_user_version_and_bundled_sqlite_has_fts5() {
        let s = store();
        let v: i64 = s
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(v, MIGRATIONS.len() as i64);
        assert!(s.fts, "bundled SQLite should be built with FTS5");
    }

    #[test]
    fn reopen_on_disk_keeps_data_and_uses_wal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nixon.db");
        {
            let s = Store::open(&path).unwrap();
            s.add_history(&entry(1, "a", "hello world")).unwrap();
            let mode: String = s
                .conn
                .pragma_query_value(None, "journal_mode", |r| r.get(0))
                .unwrap();
            assert_eq!(mode.to_lowercase(), "wal");
        }
        let s = Store::open(&path).unwrap();
        assert_eq!(
            texts(&s.list_history(Some("hel"), 10, 0).unwrap()),
            ["hello world"]
        );
    }

    #[test]
    fn newer_schema_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nixon.db");
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", 99)
            .unwrap();
        assert!(Store::open(&path).is_err());
    }

    #[test]
    fn settings_default_when_missing_roundtrip_and_fallback_on_bad_json() {
        let s = store();
        assert_eq!(s.load_settings().unwrap(), Settings::default());

        let mut custom = Settings {
            hotkey: "Ctrl+Space".into(),
            ..Settings::default()
        };
        s.save_settings(&custom).unwrap();
        custom.onboarded = true;
        s.save_settings(&custom).unwrap();
        assert_eq!(s.load_settings().unwrap(), custom);

        s.conn
            .execute("UPDATE settings SET json = '{not json' WHERE id = 1", [])
            .unwrap();
        assert_eq!(s.load_settings().unwrap(), Settings::default());
    }

    #[test]
    fn history_roundtrip_all_fields() {
        let s = store();
        let mut e = entry(42, "um hello", "Hello.");
        e.audio_path = Some("/tmp/x.wav".into());
        e.kind = "command".into();
        e.duration_ms = 1234;
        e.words = 7;
        let id = s.add_history(&e).unwrap();
        e.id = id;
        assert_eq!(s.get_history(id).unwrap(), Some(e));
        assert_eq!(s.get_history(id + 1).unwrap(), None);
    }

    #[test]
    fn list_history_newest_first_with_limit_offset() {
        let s = store();
        for i in 1..=5 {
            s.add_history(&entry(i * 1000, "r", &format!("e{i}")))
                .unwrap();
        }
        assert_eq!(texts(&s.list_history(None, 2, 0).unwrap()), ["e5", "e4"]);
        assert_eq!(texts(&s.list_history(None, 2, 2).unwrap()), ["e3", "e2"]);
        assert_eq!(texts(&s.list_history(Some("   "), 10, 4).unwrap()), ["e1"]);
    }

    #[test]
    fn search_is_case_insensitive_prefix_over_raw_and_cleaned() {
        let s = store();
        s.add_history(&entry(1, "set up the MEETING", "Set up the meeting."))
            .unwrap();
        s.add_history(&entry(2, "call okuno", "Call Okuno."))
            .unwrap();
        s.add_history(&entry(3, "unrelated", "Nothing here."))
            .unwrap();
        assert_eq!(
            texts(&s.list_history(Some("meet"), 10, 0).unwrap()),
            ["Set up the meeting."]
        );
        assert_eq!(
            texts(&s.list_history(Some("OKUNO"), 10, 0).unwrap()),
            ["Call Okuno."]
        );
        // raw-only word
        assert_eq!(
            texts(&s.list_history(Some("unrel"), 10, 0).unwrap()),
            ["Nothing here."]
        );
        // all words must match
        assert!(s
            .list_history(Some("call meeting"), 10, 0)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn search_escapes_fts_and_like_syntax() {
        let s = store();
        s.add_history(&entry(1, "a", "say \"hi\" AND bye")).unwrap();
        s.add_history(&entry(2, "a", "100% sure_thing")).unwrap();
        for q in [
            "\"", "\"hi", "hi\"", "AND", "NEAR(", "*", "-bye", "raw:hi", "^hi", "(", "'", "%", "_",
        ] {
            assert!(s.list_history(Some(q), 10, 0).is_ok(), "query {q:?} failed");
        }
        assert_eq!(
            texts(&s.list_history(Some("\"hi"), 10, 0).unwrap()),
            ["say \"hi\" AND bye"]
        );
        assert_eq!(
            texts(&s.list_history(Some("%"), 10, 0).unwrap()),
            ["100% sure_thing"]
        );
        assert_eq!(
            texts(&s.list_history(Some("_"), 10, 0).unwrap()),
            ["100% sure_thing"]
        );
    }

    #[test]
    fn like_fallback_escapes_wildcards() {
        let mut s = store();
        s.fts = false;
        s.add_history(&entry(1, "a", "100% sure")).unwrap();
        s.add_history(&entry(2, "a", "100 percent Meeting"))
            .unwrap();
        assert_eq!(
            texts(&s.list_history(Some("0%"), 10, 0).unwrap()),
            ["100% sure"]
        );
        assert_eq!(
            texts(&s.list_history(Some("meet"), 10, 0).unwrap()),
            ["100 percent Meeting"]
        );
    }

    #[test]
    fn fts_tracks_update_and_delete() {
        let s = store();
        let id = s.add_history(&entry(1, "teh cat", "Teh cat.")).unwrap();
        assert!(s.update_history_cleaned(id, "The dog.").unwrap());
        assert!(!s.update_history_cleaned(id + 100, "x").unwrap());
        assert!(s.list_history(Some("cat."), 10, 0).unwrap().len() == 1); // raw still has cat
        assert_eq!(
            texts(&s.list_history(Some("dog"), 10, 0).unwrap()),
            ["The dog."]
        );
        s.delete_history(id).unwrap();
        assert!(s.list_history(Some("dog"), 10, 0).unwrap().is_empty());
        assert!(s.get_history(id).unwrap().is_none());
    }

    #[test]
    fn history_since_and_prune() {
        let s = store();
        let now = chrono::Utc::now().timestamp_millis();
        s.add_history(&entry(now - 10 * DAY_MS, "a", "old"))
            .unwrap();
        s.add_history(&entry(now - DAY_MS, "a", "recent")).unwrap();
        s.add_history(&entry(now, "a", "new")).unwrap();
        assert_eq!(
            texts(&s.history_since(now - 2 * DAY_MS).unwrap()),
            ["recent", "new"]
        );
        assert_eq!(s.prune_history(7).unwrap(), 1);
        assert_eq!(texts(&s.history_since(0).unwrap()), ["recent", "new"]);
        assert!(s.list_history(Some("old"), 10, 0).unwrap().is_empty());
    }

    #[test]
    fn deleting_history_removes_retained_audio() {
        let dir = tempfile::tempdir().unwrap();
        let wav = |n: &str| {
            let p = dir.path().join(n);
            std::fs::write(&p, b"RIFF").unwrap();
            p
        };
        let (a, b, c) = (wav("a.wav"), wav("b.wav"), wav("c.wav"));
        let s = store();
        let with_audio = |t: i64, p: &Path| {
            let mut e = entry(t, "a", "x");
            e.audio_path = Some(p.to_string_lossy().into_owned());
            s.add_history(&e).unwrap()
        };
        let ida = with_audio(1, &a);
        with_audio(2, &b);
        with_audio(i64::MAX / 2, &c);
        s.add_history(&entry(3, "a", "no audio")).unwrap();

        s.delete_history(ida).unwrap();
        assert!(!a.exists() && b.exists());
        assert_eq!(s.prune_history_before(100).unwrap(), 2);
        assert!(!b.exists() && c.exists());
        s.clear_history().unwrap();
        assert!(!c.exists());
        assert!(s.list_history(None, 10, 0).unwrap().is_empty());
    }

    #[test]
    fn dictionary_insert_update_delete() {
        let s = store();
        let id = s
            .upsert_dictionary(&DictEntry {
                word: "Okuno".into(),
                sounds_like: vec!["oh kuno".into(), " ".into(), "OH KUNO".into()],
                ..Default::default()
            })
            .unwrap();
        assert!(id > 0);
        let list = s.list_dictionary().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].sounds_like, ["oh kuno"]);

        s.upsert_dictionary(&DictEntry {
            id,
            word: "Okuno-san".into(),
            sounds_like: vec!["okono".into()],
            auto_learned: false,
        })
        .unwrap();
        let list = s.list_dictionary().unwrap();
        assert_eq!(
            (list[0].word.as_str(), list[0].sounds_like.clone()),
            ("Okuno-san", vec!["okono".to_string()])
        );

        let other = s
            .upsert_dictionary(&DictEntry {
                word: "Tauri".into(),
                ..Default::default()
            })
            .unwrap();
        // renaming onto another entry's word (case-insensitively) is rejected
        assert!(s
            .upsert_dictionary(&DictEntry {
                id: other,
                word: "OKUNO-SAN".into(),
                ..Default::default()
            })
            .is_err());
        assert!(s
            .upsert_dictionary(&DictEntry {
                id: 999,
                word: "x".into(),
                ..Default::default()
            })
            .is_err());
        assert!(s
            .upsert_dictionary(&DictEntry {
                word: "  ".into(),
                ..Default::default()
            })
            .is_err());

        s.delete_dictionary(id).unwrap();
        assert_eq!(s.list_dictionary().unwrap().len(), 1);
    }

    #[test]
    fn dictionary_insert_existing_word_merges_case_insensitively() {
        let s = store();
        let id = s
            .upsert_dictionary(&DictEntry {
                word: "Ñandú".into(),
                sounds_like: vec!["nandu".into()],
                ..Default::default()
            })
            .unwrap();
        let again = s
            .upsert_dictionary(&DictEntry {
                word: "ñANDÚ".into(),
                sounds_like: vec!["NANDU".into(), "yandu".into()],
                ..Default::default()
            })
            .unwrap();
        assert_eq!(again, id);
        let list = s.list_dictionary().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].word, "Ñandú");
        assert_eq!(list[0].sounds_like, ["nandu", "yandu"]);
    }

    #[test]
    fn add_learned_word_creates_then_merges_without_duplicates() {
        let s = store();
        let id = s.add_learned_word("kubectl", "cube cuddle").unwrap();
        assert_eq!(s.add_learned_word("Kubectl", "cube cuddle").unwrap(), id);
        assert_eq!(s.add_learned_word("kubectl", "cube control").unwrap(), id);
        let e = &s.list_dictionary().unwrap()[0];
        assert!(e.auto_learned);
        assert_eq!(e.sounds_like, ["cube cuddle", "cube control"]);

        // learning into a hand-typed word keeps it marked as user-entered
        let manual = s
            .upsert_dictionary(&DictEntry {
                word: "Tauri".into(),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(s.add_learned_word("tauri", "towery").unwrap(), manual);
        let t = s
            .list_dictionary()
            .unwrap()
            .into_iter()
            .find(|d| d.id == manual)
            .unwrap();
        assert!(!t.auto_learned);
        assert_eq!(t.sounds_like, ["towery"]);
    }

    #[test]
    fn snippets_crud_and_case_insensitive_trigger() {
        let s = store();
        let id = s
            .upsert_snippet(&Snippet {
                id: 0,
                trigger: "My Link".into(),
                expansion: "a".into(),
            })
            .unwrap();
        let same = s
            .upsert_snippet(&Snippet {
                id: 0,
                trigger: "my link".into(),
                expansion: "b".into(),
            })
            .unwrap();
        assert_eq!(same, id);
        assert_eq!(
            s.list_snippets().unwrap(),
            [Snippet {
                id,
                trigger: "My Link".into(),
                expansion: "b".into()
            }]
        );
        let other = s
            .upsert_snippet(&Snippet {
                id: 0,
                trigger: "sig".into(),
                expansion: "x".into(),
            })
            .unwrap();
        assert!(s
            .upsert_snippet(&Snippet {
                id: other,
                trigger: "MY LINK".into(),
                expansion: "x".into()
            })
            .is_err());
        s.upsert_snippet(&Snippet {
            id,
            trigger: "link".into(),
            expansion: "c".into(),
        })
        .unwrap();
        s.delete_snippet(other).unwrap();
        assert_eq!(
            s.list_snippets().unwrap(),
            [Snippet {
                id,
                trigger: "link".into(),
                expansion: "c".into()
            }]
        );
    }
}
