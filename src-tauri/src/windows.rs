//! The two windows: `main` (settings app) and `pill` (recording indicator).

use nixon_core::settings::PillPosition;
use tauri::{
    AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

pub const MAIN: &str = "main";
pub const PILL: &str = "pill";
const PILL_W: f64 = 220.0;
const PILL_H: f64 = 56.0;
/// Gap between the pill and the work-area edge (i.e. above the taskbar), logical px.
const PILL_MARGIN: f64 = 24.0;

pub fn create(app: &AppHandle, show_main: bool) -> tauri::Result<()> {
    let main = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("index.html".into()))
        .title("Nixon")
        .inner_size(980.0, 680.0)
        .min_inner_size(720.0, 520.0)
        .center()
        .visible(show_main)
        .build()?;
    let handle = main.clone();
    main.on_window_event(move |e| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = e {
            // Closing the settings window keeps Nixon running in the tray.
            api.prevent_close();
            let _ = handle.hide();
        }
    });

    WebviewWindowBuilder::new(app, PILL, WebviewUrl::App("pill.html".into()))
        .title("Nixon")
        .inner_size(PILL_W, PILL_H)
        .resizable(false)
        .transparent(true)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .shadow(false)
        .visible(false)
        .build()?;
    Ok(())
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn hide_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.hide();
    }
}

fn pill(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(PILL)
}

/// Show the pill without taking focus, on the monitor under the mouse.
pub fn show_pill(app: &AppHandle, pos: PillPosition) {
    let Some(w) = pill(app) else { return };
    place_pill(app, &w, pos);
    set_pill_visible(&w, true);
}

pub fn hide_pill(app: &AppHandle) {
    if let Some(w) = pill(app) {
        set_pill_visible(&w, false);
    }
}

/// Windows: tao's `show()` is `ShowWindow(SW_SHOW)`, which activates the pill and steals
/// focus from the app being dictated into (`focused(false)` only applies at creation).
/// Show and hide through Win32 directly instead; tao then never touches visibility, so the
/// two never disagree.
#[cfg(windows)]
fn set_pill_visible(w: &WebviewWindow, visible: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SW_HIDE, SW_SHOWNOACTIVATE};
    match w.hwnd() {
        Ok(hwnd) => unsafe {
            let _ = ShowWindowAsync(hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
        },
        Err(e) => log::error!("pill window handle: {e}"),
    }
}

#[cfg(not(windows))]
fn set_pill_visible(w: &WebviewWindow, visible: bool) {
    let _ = if visible { w.show() } else { w.hide() };
}

/// Reposition after a settings change (only matters while visible).
pub fn reposition_pill(app: &AppHandle, pos: PillPosition) {
    if let Some(w) = pill(app) {
        place_pill(app, &w, pos);
    }
}

fn place_pill(app: &AppHandle, w: &WebviewWindow, pos: PillPosition) {
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|c| app.monitor_from_point(c.x, c.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(m) = monitor else { return };
    let scale = m.scale_factor();
    let wa = m.work_area();
    let (x, y) = pill_origin(
        Rect {
            x: wa.position.x,
            y: wa.position.y,
            w: wa.size.width as i32,
            h: wa.size.height as i32,
        },
        ((PILL_W * scale) as i32, (PILL_H * scale) as i32),
        (PILL_MARGIN * scale) as i32,
        pos,
    );
    let _ = w.set_position(PhysicalPosition::new(x, y));
}

#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Top-left corner of the pill inside the monitor's work area (physical px).
pub fn pill_origin(work: Rect, size: (i32, i32), margin: i32, pos: PillPosition) -> (i32, i32) {
    let (w, h) = size;
    let center_x = work.x + (work.w - w) / 2;
    let bottom_y = work.y + work.h - h - margin;
    match pos {
        PillPosition::BottomCenter => (center_x, bottom_y),
        PillPosition::TopCenter => (center_x, work.y + margin),
        PillPosition::BottomLeft => (work.x + margin, bottom_y),
        PillPosition::BottomRight => (work.x + work.w - w - margin, bottom_y),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = Rect {
        x: 0,
        y: 0,
        w: 1920,
        h: 1040, // 40 px taskbar below
    };

    #[test]
    fn bottom_center_sits_above_taskbar() {
        assert_eq!(
            pill_origin(WORK, (220, 56), 24, PillPosition::BottomCenter),
            (850, 960)
        );
    }

    #[test]
    fn corners_and_top() {
        assert_eq!(
            pill_origin(WORK, (220, 56), 24, PillPosition::TopCenter),
            (850, 24)
        );
        assert_eq!(
            pill_origin(WORK, (220, 56), 24, PillPosition::BottomLeft),
            (24, 960)
        );
        assert_eq!(
            pill_origin(WORK, (220, 56), 24, PillPosition::BottomRight),
            (1676, 960)
        );
    }

    #[test]
    fn second_monitor_offset() {
        let work = Rect {
            x: 1920,
            y: -200,
            w: 2560,
            h: 1400,
        };
        assert_eq!(
            pill_origin(work, (440, 112), 48, PillPosition::BottomCenter),
            (1920 + 1060, -200 + 1400 - 112 - 48)
        );
    }
}
