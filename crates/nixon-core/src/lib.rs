//! nixon-core: everything in Nixon that does not touch the OS.
//!
//! The Tauri shell (`src-tauri`) owns hardware and OS integration (hotkeys, mic,
//! clipboard, key injection, active window). Everything else lives here so it can
//! be unit tested on any machine, including CI runners with no display or mic.

pub mod audio;
pub mod cleanup;
pub mod context;
pub mod devmode;
pub mod dictionary;
pub mod error;
pub mod hotkey;
pub mod learn;
pub mod llm;
pub mod pipeline;
pub mod settings;
pub mod snippets;
pub mod stats;
pub mod store;
pub mod stt;
pub mod styles;

pub use error::{Error, Result};
