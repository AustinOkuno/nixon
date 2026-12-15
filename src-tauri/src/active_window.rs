//! Snapshot of the focused window for context awareness (Windows + X11; empty on failure,
//! which is the normal case on Wayland).

use std::path::Path;

use nixon_core::context::AppContext;

pub fn capture() -> AppContext {
    match active_win_pos_rs::get_active_window() {
        Ok(w) => AppContext {
            process: process_name(&w.process_path, &w.app_name),
            window_title: w.title,
            nearby_text: None,
        },
        Err(()) => AppContext::default(),
    }
}

/// Executable file name ("slack.exe", "code"), falling back to the app name.
pub fn process_name(path: &Path, app_name: &str) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| app_name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_name_from_path() {
        assert_eq!(process_name(Path::new("/usr/bin/kitty"), "kitty"), "kitty");
        assert_eq!(process_name(Path::new(""), "Slack"), "Slack");
        #[cfg(windows)]
        assert_eq!(
            process_name(Path::new(r"C:\Program Files\Slack\slack.exe"), "Slack"),
            "slack.exe"
        );
    }
}
