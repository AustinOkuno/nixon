//! SQLite storage: history, dictionary, snippets, settings. OWNER: storage agent.
//! Contract fixed; implementation TODO.

use std::path::Path;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::dictionary::DictEntry;
use crate::settings::Settings;
use crate::snippets::Snippet;
use crate::Result;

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
}

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        Ok(Self { conn })
    }

    pub fn load_settings(&self) -> Result<Settings> {
        let _ = &self.conn;
        Ok(Settings::default())
    }
    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        let _ = s;
        Ok(())
    }

    pub fn add_history(&self, e: &HistoryEntry) -> Result<i64> {
        let _ = e;
        Ok(0)
    }
    /// Newest first. `query` filters raw and cleaned text (case-insensitive substring/FTS).
    pub fn list_history(
        &self,
        query: Option<&str>,
        limit: u32,
        offset: u32,
    ) -> Result<Vec<HistoryEntry>> {
        let _ = (query, limit, offset);
        Ok(Vec::new())
    }
    pub fn delete_history(&self, id: i64) -> Result<()> {
        let _ = id;
        Ok(())
    }
    pub fn clear_history(&self) -> Result<()> {
        Ok(())
    }

    pub fn list_dictionary(&self) -> Result<Vec<DictEntry>> {
        Ok(Vec::new())
    }
    /// Insert when id == 0, else update. Returns the id.
    pub fn upsert_dictionary(&self, e: &DictEntry) -> Result<i64> {
        let _ = e;
        Ok(0)
    }
    pub fn delete_dictionary(&self, id: i64) -> Result<()> {
        let _ = id;
        Ok(())
    }

    pub fn list_snippets(&self) -> Result<Vec<Snippet>> {
        Ok(Vec::new())
    }
    pub fn upsert_snippet(&self, s: &Snippet) -> Result<i64> {
        let _ = s;
        Ok(0)
    }
    pub fn delete_snippet(&self, id: i64) -> Result<()> {
        let _ = id;
        Ok(())
    }
}
