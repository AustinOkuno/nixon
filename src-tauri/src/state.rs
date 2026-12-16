//! Shared app state (managed by Tauri) and on-disk locations.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use nixon_core::pipeline::Engine;
use nixon_core::settings::Settings;
use nixon_core::store::Store;

use crate::controller::Controller;
use crate::engine;
use crate::field_text::{EditTracker, FieldReader, SystemReader};
use crate::hotkeys::Hotkeys;

#[derive(Debug, Clone)]
pub struct Paths {
    pub data: PathBuf,
    pub db: PathBuf,
    pub models: PathBuf,
    pub audio: PathBuf,
}

impl Paths {
    /// `<data dir>/Nixon` (e.g. %APPDATA%\Nixon, ~/.local/share/Nixon).
    pub fn new(base: &Path) -> Self {
        let data = base.join("Nixon");
        Self {
            db: data.join("nixon.db"),
            models: data.join("models"),
            audio: data.join("audio"),
            data,
        }
    }

    pub fn default_location() -> Self {
        let base = dirs::data_dir().unwrap_or_else(std::env::temp_dir);
        Self::new(&base)
    }

    pub fn create_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.models)?;
        std::fs::create_dir_all(&self.audio)
    }
}

pub struct AppState {
    pub store: Mutex<Store>,
    pub settings: RwLock<Settings>,
    /// Rebuilt whenever settings, dictionary or snippets change. Sessions keep the
    /// `Arc` they started with, so a rebuild never disturbs a recording in flight.
    pub engine: RwLock<Arc<Engine>>,
    /// Notes from the last engine/hotkey build, for the system check.
    pub notes: Mutex<Vec<String>>,
    pub hotkeys: Arc<Hotkeys>,
    pub controller: Controller,
    pub paths: Paths,
    /// Serializes text insertion (two dictations finishing together must not interleave).
    pub insert_lock: Mutex<()>,
    /// Reads the focused text field (nearby text, learning from edits).
    pub field_reader: Arc<dyn FieldReader>,
    /// The last insertion, until we have checked whether the user corrected it.
    pub edits: EditTracker,
}

impl AppState {
    pub fn new(store: Store, settings: Settings, paths: Paths, controller: Controller) -> Self {
        let (hotkeys, hk_notes) = Hotkeys::new(&settings);
        let (engine, mut notes) = engine::build(&settings, &store, &paths.models);
        notes.extend(hk_notes);
        Self {
            store: Mutex::new(store),
            settings: RwLock::new(settings),
            engine: RwLock::new(Arc::new(engine)),
            notes: Mutex::new(notes),
            hotkeys,
            controller,
            paths,
            insert_lock: Mutex::new(()),
            field_reader: Arc::new(SystemReader::default()),
            edits: EditTracker::default(),
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap().clone()
    }

    pub fn engine(&self) -> Arc<Engine> {
        self.engine.read().unwrap().clone()
    }

    /// Start reading focus changes if a feature needs the focused field's text.
    pub fn warm_up_field_reader(&self) {
        let s = self.settings();
        if s.read_nearby_text || s.learn_from_edits {
            self.field_reader.warm_up();
        }
    }

    /// Rebuild the engine from current settings + dictionary + snippets.
    pub fn rebuild_engine(&self) {
        let settings = self.settings();
        let (engine, mut notes) = {
            let store = self.store.lock().unwrap();
            engine::build(&settings, &store, &self.paths.models)
        };
        notes.extend(self.hotkeys.reconfigure(&settings));
        *self.engine.write().unwrap() = Arc::new(engine);
        *self.notes.lock().unwrap() = notes;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_layout() {
        let p = Paths::new(Path::new("/base"));
        assert_eq!(p.db, Path::new("/base/Nixon/nixon.db"));
        assert_eq!(p.models, Path::new("/base/Nixon/models"));
        assert_eq!(p.audio, Path::new("/base/Nixon/audio"));
    }

    #[test]
    fn rebuild_picks_up_settings() {
        let dir = tempfile::tempdir().unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let st = AppState::new(
            Store::open_in_memory().unwrap(),
            Settings::default(),
            Paths::new(dir.path()),
            Controller::from_sender(tx),
        );
        st.settings.write().unwrap().whisper_mode = true;
        st.rebuild_engine();
        assert!(st.engine().settings.whisper_mode);
    }
}
