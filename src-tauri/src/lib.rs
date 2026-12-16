//! Nixon's OS shell: hotkeys, mic, clipboard/key injection, windows and tray around
//! `nixon_core`. Logic that can run without a display or mic belongs in core.

mod active_window;
mod audio_capture;
mod commands;
mod controller;
mod engine;
mod events;
mod field_text;
mod hotkeys;
mod insert;
mod state;
mod tray;
mod windows;

use nixon_core::store::Store;
use tauri::Manager;
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

use crate::controller::{Controller, Msg};
use crate::state::{AppState, Paths};

/// Command-line flag (also sent to the running instance) that toggles hands-free dictation.
/// Bind a desktop shortcut to `nixon --toggle` where global key capture is impossible (Wayland).
pub const TOGGLE_ARG: &str = "--toggle";

pub fn run() {
    // rdev's XRecord thread, enigo and GTK all talk Xlib from different threads.
    #[cfg(target_os = "linux")]
    unsafe {
        x11::xlib::XInitThreads();
    }
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let paths = Paths::default_location();
    if let Err(e) = paths.create_dirs() {
        log::error!("creating {}: {e}", paths.data.display());
    }
    let store = Store::open(&paths.db).unwrap_or_else(|e| {
        log::error!(
            "opening {}: {e}; history will not be saved",
            paths.db.display()
        );
        Store::open_in_memory().expect("in-memory store")
    });
    let settings = store.load_settings().unwrap_or_else(|e| {
        log::error!("loading settings: {e}; using defaults");
        Default::default()
    });

    let (tx, rx) = std::sync::mpsc::channel::<Msg>();
    let controller = Controller::from_sender(tx);
    let show_main = !settings.onboarded;
    let state = AppState::new(store, settings, paths, controller.clone());

    let app = tauri::Builder::default()
        // Must be the first plugin: a second launch hands its args to this instance and exits.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if argv.iter().any(|a| a == TOGGLE_ARG) {
                app.state::<AppState>().controller.send(Msg::Toggle);
            } else {
                windows::show_main(app);
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .manage(state)
        .setup(move |app| {
            let handle = app.handle().clone();
            insert::keep_clipboard_alive();
            windows::create(&handle, show_main)?;
            tray::create(&handle)?;
            controller::spawn(handle.clone(), rx);

            let st = handle.state::<AppState>();
            let c = st.controller.clone();
            st.hotkeys.spawn_listener(move |a| c.send(Msg::Hotkey(a)));

            sync_autostart(&handle, st.settings().launch_at_login);
            st.warm_up_field_reader();
            if std::env::args().any(|a| a == TOGGLE_ARG) {
                st.controller.send(Msg::Toggle);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::list_history,
            commands::delete_history,
            commands::clear_history,
            commands::update_history,
            commands::set_hotkey_capture,
            commands::copy_text,
            commands::reinsert,
            commands::list_dictionary,
            commands::upsert_dictionary,
            commands::delete_dictionary,
            commands::list_snippets,
            commands::upsert_snippet,
            commands::delete_snippet,
            commands::get_stats,
            commands::list_microphones,
            commands::system_check,
            commands::download_model,
            commands::test_llm,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Nixon");

    app.run(|_app, event| {
        // Windows only hide; keep running in the tray unless Quit was chosen (exit code set).
        if let tauri::RunEvent::ExitRequested {
            api, code: None, ..
        } = event
        {
            api.prevent_exit();
        }
    });
}

/// Make the OS login item match the setting (it can drift if the user removed it by hand).
fn sync_autostart(app: &tauri::AppHandle, want: bool) {
    let al = app.autolaunch();
    if al.is_enabled().unwrap_or(!want) != want {
        let r = if want { al.enable() } else { al.disable() };
        if let Err(e) = r {
            log::error!("autostart: {e}");
        }
    }
}
