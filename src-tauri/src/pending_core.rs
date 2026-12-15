//! Every use of a nixon-core API that other agents are still writing lives here, behind a
//! stub that compiles today. At merge, replace each body with the `// WIRE:` call and
//! delete the stub logic. Nothing outside this file may call those APIs directly.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nixon_core::dictionary::DictEntry;
use nixon_core::store::{HistoryEntry, Store};
use nixon_core::stt::Transcriber;
use nixon_core::{Error, Result};

/// In-process whisper.cpp transcriber for a local model file.
pub fn local_transcriber(model_path: &Path) -> Result<Arc<dyn Transcriber>> {
    // WIRE (feature `local-whisper`):
    // #[cfg(feature = "local-whisper")]
    // return Ok(Arc::new(nixon_core::stt::whisper::WhisperTranscriber::new(model_path)?));
    Err(Error::Stt(format!(
        "local whisper is not wired into this build yet (model {})",
        model_path.display()
    )))
}

/// Download a named whisper model into `dest_dir`, reporting (downloaded, total) bytes.
pub fn download_model(
    name: &str,
    dest_dir: &Path,
    progress: impl FnMut(u64, Option<u64>),
) -> Result<PathBuf> {
    // WIRE: return nixon_core::stt::models::download(name, dest_dir, progress);
    let _ = progress;
    Err(Error::Other(format!(
        "model download is not wired into this build yet ({name} -> {})",
        dest_dir.display()
    )))
}

/// Add a word the user taught Nixon by correcting it. Returns the dictionary id.
pub fn add_learned_word(store: &Store, word: &str, heard: &str) -> Result<i64> {
    // WIRE: return store.add_learned_word(word, heard);
    // Interim: a plain upsert (no merge with an existing entry for the same word).
    store.upsert_dictionary(&DictEntry {
        id: 0,
        word: word.to_string(),
        sounds_like: vec![heard.to_string()],
        auto_learned: true,
    })
}

/// One history row by id.
pub fn get_history(store: &Store, id: i64) -> Result<Option<HistoryEntry>> {
    // WIRE: return store.get_history(id);  (adjust if it returns Result<HistoryEntry>)
    Ok(store
        .list_history(None, u32::MAX, 0)?
        .into_iter()
        .find(|e| e.id == id))
}

/// Replace the cleaned text of one history row (the user edited it in the History view).
pub fn update_history_cleaned(store: &Store, id: i64, cleaned: &str) -> Result<()> {
    // WIRE: return store.update_history_cleaned(id, cleaned);
    let _ = (store, cleaned);
    Err(Error::Other(format!(
        "editing history entry {id} is not wired into this build yet"
    )))
}
