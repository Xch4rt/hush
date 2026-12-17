//! The dictation widget as a non-activating NSPanel: it floats above every
//! Space and full-screen app, never becomes key and never activates Hush, so
//! the destination keeps keyboard focus even when its buttons are clicked.

use crate::core::placement::{place, Anchor, Grow, Rect};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSEvent, NSScreen, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use tauri::{Runtime, WebviewWindow};
use tauri_nspanel::WebviewWindowExt;

mod class {
    use tauri_nspanel::tauri_panel;
    tauri_panel! {
        panel!(DictadoPanel {
            config: {
                can_become_key_window: false,
                can_become_main_window: false,
                is_floating_panel: true
            }
        })
    }
}
use class::DictadoPanel;

/// Transparent margin around the panel that holds its soft shadow.
pub const MARGIN: f64 = 40.0;
/// Height of the panel with three lines of transcript.
pub const PANEL_MAX_H: f64 = 154.0;
const STATUS_WINDOW_LEVEL: i64 = 25;

pub fn init<R: Runtime>(window: &WebviewWindow<R>) -> tauri::Result<()> {
    let panel = window.to_panel::<DictadoPanel<R>>()?;
    panel.set_level(STATUS_WINDOW_LEVEL);
    if let Err(e) = panel.add_style_mask(NSWindowStyleMask::NonactivatingPanel) {
        log::error!("non-activating style rejected: {e:?}");
    }
    panel.set_collection_behavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    panel.set_hides_on_deactivate(false);
    panel.set_has_shadow(false);
    panel.set_opaque(false);
    panel.set_released_when_closed(false);
    Ok(())
}

pub fn show<R: Runtime>(app: &tauri::AppHandle<R>) {
    use tauri_nspanel::ManagerExt;
    if let Ok(p) = app.get_webview_panel("widget") {
        p.show();
    }
}

pub fn hide<R: Runtime>(app: &tauri::AppHandle<R>) {
    use tauri_nspanel::ManagerExt;
    if let Ok(p) = app.get_webview_panel("widget") {
        p.hide();
    }
}

#[derive(Debug, Clone)]
pub struct Layout {
    pub grow: Grow,
    pub width: f64,
    pub screen_key: String,
}

fn ns_window<R: Runtime>(w: &WebviewWindow<R>) -> Option<&'static NSWindow> {
    let ptr = w.ns_window().ok()? as *const NSWindow;
    // SAFETY: Tauri keeps the window alive while the app runs; only used on
    // the main thread.
    unsafe { ptr.as_ref() }
}

fn screen_key(s: &NSScreen) -> String {
    let f = s.frame();
    format!("{}@{}x{}", s.localizedName(), f.size.width as i64, f.size.height as i64)
}

/// Place the panel on the screen of the destination window (or the mouse),
/// avoiding the caret. Must run on the main thread.
pub fn position<R: Runtime>(
    w: &WebviewWindow<R>,
    target_window: Option<Rect>,
    caret: Option<Rect>,
    anchor_for: impl Fn(&str) -> Anchor,
) -> Option<Layout> {
    let mtm = MainThreadMarker::new()?;
    let screens = NSScreen::screens(mtm);
    let primary = screens.firstObject()?.frame();
    let primary_h = primary.size.height;
    let to_tl = |r: NSRect| Rect::new(r.origin.x, primary_h - (r.origin.y + r.size.height), r.size.width, r.size.height);

    let probe = match target_window {
        Some(f) => NSPoint::new(f.x + f.w / 2.0, primary_h - (f.y + f.h / 2.0)),
        None => NSEvent::mouseLocation(),
    };
    let contains = |s: &NSScreen| {
        let f = s.frame();
        probe.x >= f.origin.x
            && probe.x < f.origin.x + f.size.width
            && probe.y >= f.origin.y
            && probe.y < f.origin.y + f.size.height
    };
    let screen = screens.iter().find(|s| contains(s)).or_else(|| screens.firstObject())?;
    let key = screen_key(&screen);
    let visible = to_tl(screen.visibleFrame());
    let placed = place(visible, PANEL_MAX_H, anchor_for(&key), caret);
    let f = placed.frame;
    let win = Rect::new(f.x - MARGIN, f.y - MARGIN, f.w + 2.0 * MARGIN, f.h + 2.0 * MARGIN);
    let cocoa = NSRect::new(NSPoint::new(win.x, primary_h - (win.y + win.h)), NSSize::new(win.w, win.h));
    ns_window(w)?.setFrame_display(cocoa, true);
    Some(Layout { grow: placed.grow, width: f.w, screen_key: key })
}

/// Current panel frame (without margins) and its screen, for saving a
/// user-dragged custom position.
pub fn current_frame<R: Runtime>(w: &WebviewWindow<R>) -> Option<(String, Rect, Rect)> {
    let mtm = MainThreadMarker::new()?;
    let screens = NSScreen::screens(mtm);
    let primary_h = screens.firstObject()?.frame().size.height;
    let wf = ns_window(w)?.frame();
    let to_tl = |r: NSRect| Rect::new(r.origin.x, primary_h - (r.origin.y + r.size.height), r.size.width, r.size.height);
    let win = to_tl(wf);
    let panel = Rect::new(win.x + MARGIN, win.y + MARGIN, win.w - 2.0 * MARGIN, win.h - 2.0 * MARGIN);
    let center = NSPoint::new(wf.origin.x + wf.size.width / 2.0, wf.origin.y + wf.size.height / 2.0);
    let screen = screens
        .iter()
        .find(|s| {
            let f = s.frame();
            center.x >= f.origin.x
                && center.x < f.origin.x + f.size.width
                && center.y >= f.origin.y
                && center.y < f.origin.y + f.size.height
        })
        .or_else(|| screens.firstObject())?;
    Some((screen_key(&screen), to_tl(screen.visibleFrame()), panel))
}
