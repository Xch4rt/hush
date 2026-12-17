//! The dictation widget as a non-activating, topmost tool window: it never
//! takes focus (WS_EX_NOACTIVATE), stays out of Alt+Tab and the taskbar
//! (WS_EX_TOOLWINDOW), and is shown/moved with SWP_NOACTIVATE so the
//! destination keeps keyboard focus.
//!
//! Geometry: Win32 and Tauri monitors work in physical pixels; the shared
//! placement code works in logical points. Each placement converts with the
//! scale factor of the monitor that will hold the panel.

use crate::core::placement::{place, Anchor, Grow, Rect};
use tauri::{Monitor, Runtime, WebviewWindow};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
};

/// Transparent margin around the panel that holds its soft shadow.
pub const MARGIN: f64 = 40.0;
/// Height of the panel with three lines of transcript.
pub const PANEL_MAX_H: f64 = 154.0;

#[derive(Debug, Clone)]
pub struct Layout {
    pub grow: Grow,
    pub width: f64,
    pub screen_key: String,
}

fn hwnd<R: Runtime>(w: &WebviewWindow<R>) -> Option<HWND> {
    w.hwnd().ok().map(|h| HWND(h.0))
}

pub fn init<R: Runtime>(w: &WebviewWindow<R>) -> tauri::Result<()> {
    if let Some(h) = hwnd(w) {
        unsafe {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            let add = (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST).0 as isize;
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex | add);
        }
    }
    Ok(())
}

pub fn show<R: Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Manager;
    let Some(h) = app.get_webview_window("widget").as_ref().and_then(hwnd) else {
        return;
    };
    // SW_SHOW would activate the window; SetWindowPos can show it without.
    unsafe {
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    }
}

pub fn hide<R: Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Manager;
    if let Some(h) = app.get_webview_window("widget").as_ref().and_then(hwnd) {
        unsafe {
            let _ = ShowWindow(h, SW_HIDE);
        }
    }
}

fn screen_key(m: &Monitor) -> String {
    let s = m.size();
    format!("{}@{}x{}", m.name().map(String::as_str).unwrap_or("display"), s.width, s.height)
}

fn contains(m: &Monitor, x: f64, y: f64) -> bool {
    let p = m.position();
    let s = m.size();
    x >= p.x as f64 && x < p.x as f64 + s.width as f64 && y >= p.y as f64 && y < p.y as f64 + s.height as f64
}

/// Work area of `m` in logical points (origin kept in the monitor's own
/// scale so a single factor converts back).
fn logical_work_area(m: &Monitor) -> (Rect, f64) {
    let s = m.scale_factor();
    let wa = m.work_area();
    (
        Rect::new(
            wa.position.x as f64 / s,
            wa.position.y as f64 / s,
            wa.size.width as f64 / s,
            wa.size.height as f64 / s,
        ),
        s,
    )
}

fn scale_rect(r: Rect, f: f64) -> Rect {
    Rect::new(r.x * f, r.y * f, r.w * f, r.h * f)
}

/// Place the panel on the monitor of the destination window (or the
/// cursor), avoiding the caret. `target_window` and `caret` are physical.
pub fn position<R: Runtime>(
    w: &WebviewWindow<R>,
    target_window: Option<Rect>,
    caret: Option<Rect>,
    anchor_for: impl Fn(&str) -> Anchor,
) -> Option<Layout> {
    let monitors = w.available_monitors().ok()?;
    let (px, py) = match target_window {
        Some(f) => (f.x + f.w / 2.0, f.y + f.h / 2.0),
        None => {
            let c = w.cursor_position().ok()?;
            (c.x, c.y)
        }
    };
    let monitor = monitors
        .iter()
        .find(|m| contains(m, px, py))
        .or_else(|| monitors.first())?;
    let key = screen_key(monitor);
    let (visible, s) = logical_work_area(monitor);
    let placed = place(visible, PANEL_MAX_H, anchor_for(&key), caret.map(|c| scale_rect(c, 1.0 / s)));
    let f = placed.frame;
    let win = scale_rect(Rect::new(f.x - MARGIN, f.y - MARGIN, f.w + 2.0 * MARGIN, f.h + 2.0 * MARGIN), s);
    let h = hwnd(w)?;
    unsafe {
        SetWindowPos(
            h,
            Some(HWND_TOPMOST),
            win.x.round() as i32,
            win.y.round() as i32,
            win.w.round() as i32,
            win.h.round() as i32,
            SWP_NOACTIVATE,
        )
        .ok()?;
    }
    Some(Layout { grow: placed.grow, width: f.w, screen_key: key })
}

/// Current panel frame (without margins) and its monitor's work area, both
/// in logical points, for saving a user-dragged custom position.
pub fn current_frame<R: Runtime>(w: &WebviewWindow<R>) -> Option<(String, Rect, Rect)> {
    let pos = w.outer_position().ok()?;
    let size = w.outer_size().ok()?;
    let (cx, cy) = (pos.x as f64 + size.width as f64 / 2.0, pos.y as f64 + size.height as f64 / 2.0);
    let monitors = w.available_monitors().ok()?;
    let monitor = monitors.iter().find(|m| contains(m, cx, cy)).or_else(|| monitors.first())?;
    let (visible, s) = logical_work_area(monitor);
    let win = scale_rect(Rect::new(pos.x as f64, pos.y as f64, size.width as f64, size.height as f64), 1.0 / s);
    let panel = Rect::new(win.x + MARGIN, win.y + MARGIN, win.w - 2.0 * MARGIN, win.h - 2.0 * MARGIN);
    Some((screen_key(monitor), visible, panel))
}
