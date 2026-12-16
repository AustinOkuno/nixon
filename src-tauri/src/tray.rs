//! Tray icon: Open Nixon, Start/stop dictation, Pause hotkeys, Quit.

use std::sync::Mutex;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::controller::Msg;
use crate::state::AppState;
use crate::windows;

const OPEN: &str = "open";
const TOGGLE: &str = "toggle";
const PAUSE: &str = "pause";
const QUIT: &str = "quit";

/// The "Start/Stop dictation" item, relabelled as recording starts and stops.
pub struct TrayItems {
    toggle: MenuItem<Wry>,
    recording: Mutex<bool>,
}

pub fn toggle_label(recording: bool) -> &'static str {
    if recording {
        "Stop dictation"
    } else {
        "Start dictation"
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, OPEN, "Open Nixon", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, TOGGLE, toggle_label(false), true, None::<&str>)?;
    let pause = CheckMenuItem::with_id(app, PAUSE, "Pause hotkeys", true, false, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT, "Quit", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &toggle, &pause, &sep, &quit])?;

    let mut builder = TrayIconBuilder::with_id("nixon")
        .tooltip("Nixon")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, e| match e.id().as_ref() {
            OPEN => windows::show_main(app),
            TOGGLE => app.state::<AppState>().controller.send(Msg::Toggle),
            PAUSE => {
                let st = app.state::<AppState>();
                let paused = !st.hotkeys.is_paused();
                st.hotkeys.set_paused(paused);
                let _ = pause.set_checked(paused);
            }
            QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                windows::show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    app.manage(TrayItems {
        toggle,
        recording: Mutex::new(false),
    });
    Ok(())
}

pub fn set_recording(app: &AppHandle, recording: bool) {
    let Some(items) = app.try_state::<TrayItems>() else {
        return;
    };
    let mut cur = items.recording.lock().unwrap();
    if *cur != recording {
        *cur = recording;
        let _ = items.toggle.set_text(toggle_label(recording));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn labels() {
        assert_eq!(super::toggle_label(true), "Stop dictation");
        assert_eq!(super::toggle_label(false), "Start dictation");
    }
}
