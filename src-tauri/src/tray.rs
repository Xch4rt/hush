//! Menu bar item: a monochrome "H" built from audio bars (template image),
//! with a distinct variant while a session is active.

use crate::controller::{Cmd, Shared};
use crate::core::session::Input;
use std::sync::Arc;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager};

const ICON_IDLE: &[u8] = include_bytes!("../icons/tray-idle.png");
const ICON_REC: &[u8] = include_bytes!("../icons/tray-recording.png");

fn labels(app: &AppHandle) -> [&'static str; 4] {
    let lang = app
        .try_state::<Arc<Shared>>()
        .map(|s| s.settings.read().ui_language.clone())
        .unwrap_or_else(|| "auto".into());
    if crate::ui_is_spanish(&lang) {
        ["Iniciar dictado", "Cancelar dictado", "Ajustes…", "Salir de Hush"]
    } else {
        ["Start dictation", "Cancel dictation", "Settings…", "Quit Hush"]
    }
}

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let [start, cancel, settings, quit] = labels(app);
    let shortcut = app
        .try_state::<Arc<Shared>>()
        .map(|s| s.settings.read().shortcuts.start.clone())
        .unwrap_or_default();
    Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "start", start, true, Some(shortcut.as_str()))?,
            &MenuItem::with_id(app, "cancel", cancel, true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "settings", settings, true, Some("Cmd+,"))?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", quit, true, Some("Cmd+Q"))?,
        ],
    )
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let menu = build_menu(app)?;
    TrayIconBuilder::with_id("main")
        .icon_templated(Image::from_bytes(ICON_IDLE)?)
        .tooltip("Hush")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| {
            let Some(shared) = app.try_state::<Arc<Shared>>() else { return };
            match event.id().as_ref() {
                "start" => shared.send(Cmd::Input(Input::Start)),
                "cancel" => shared.send(Cmd::Input(Input::Cancel)),
                "settings" => crate::open_settings(app),
                "quit" => {
                    shared.send(Cmd::Input(Input::Cancel));
                    app.exit(0);
                }
                _ => {}
            }
        })
        .build(app)?;
    Ok(())
}

/// Rebuild labels after a language or shortcut change.
pub fn refresh(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("main"), build_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
}

pub fn set_recording(app: &AppHandle, recording: bool) {
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(tray) = app2.tray_by_id("main") {
            let bytes = if recording { ICON_REC } else { ICON_IDLE };
            if let Ok(img) = Image::from_bytes(bytes) {
                let _ = tray.set_icon_templated(Some(img));
            }
        }
    });
}
