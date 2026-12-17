//! Stubs for platforms without an adapter yet. Every operation reports
//! failure explicitly; nothing pretends to work.
#![allow(dead_code)]

use crate::core::delivery::TargetInfo;
use crate::core::placement::Rect;
use crate::core::session::{DeliveryOutcome, ErrorKind};
use crate::core::text::GlossaryEntry;
use std::sync::Arc;

pub type MainRunner = Arc<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>;

#[derive(Clone)]
pub struct Target {
    pub info: TargetInfo,
    pub caret: Option<Rect>,
    pub window_frame: Option<Rect>,
}

pub struct Request<'a> {
    pub text: &'a str,
    pub send: bool,
    pub confirmed: bool,
    pub send_allowed: &'a [String],
    pub glossary: &'a [GlossaryEntry],
    pub run_main: MainRunner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Permission {
    Granted,
    Denied,
    NotDetermined,
    Restricted,
}

pub fn capture_target(_read_context: bool) -> Option<Target> {
    None
}
pub fn frontmost() -> Option<(i32, String, String)> {
    None
}
pub fn ax_trusted() -> bool {
    false
}
pub fn prompt_ax() -> bool {
    false
}
pub fn deliver(_i: Option<&Target>, _c: Option<&Target>, _r: &Request) -> Result<DeliveryOutcome, ErrorKind> {
    Err(ErrorKind::DeliveryFailed)
}
pub fn copy_text(_t: &str, _r: &MainRunner) -> bool {
    false
}
pub fn microphone_status() -> Permission {
    Permission::Granted
}
pub fn request_microphone(done: impl Fn(bool) + Send + 'static) {
    done(true)
}
pub fn open_privacy_pane(_w: &str) {}
pub fn observe_interruptions(_cb: impl Fn(&'static str) + Send + Sync + 'static) {}
pub fn set_launch_at_login(_e: bool) -> Result<(), String> {
    Err("unsupported".into())
}
pub fn launch_at_login_enabled() -> bool {
    false
}
pub fn reduce_transparency() -> bool {
    false
}

pub mod panel {
    use crate::core::placement::{Anchor, Grow, Rect};
    use tauri::{Runtime, WebviewWindow};
    pub const MARGIN: f64 = 40.0;
    pub const PANEL_MAX_H: f64 = 154.0;
    #[derive(Debug, Clone)]
    pub struct Layout {
        pub grow: Grow,
        pub width: f64,
        pub screen_key: String,
    }
    pub fn init<R: Runtime>(_w: &WebviewWindow<R>) -> tauri::Result<()> {
        Ok(())
    }
    pub fn show<R: Runtime>(app: &tauri::AppHandle<R>) {
        use tauri::Manager;
        if let Some(w) = app.get_webview_window("widget") {
            let _ = w.show();
        }
    }
    pub fn hide<R: Runtime>(app: &tauri::AppHandle<R>) {
        use tauri::Manager;
        if let Some(w) = app.get_webview_window("widget") {
            let _ = w.hide();
        }
    }
    pub fn position<R: Runtime>(
        _w: &WebviewWindow<R>,
        _t: Option<Rect>,
        _c: Option<Rect>,
        _a: impl Fn(&str) -> Anchor,
    ) -> Option<Layout> {
        None
    }
    pub fn current_frame<R: Runtime>(_w: &WebviewWindow<R>) -> Option<(String, Rect, Rect)> {
        None
    }
}
