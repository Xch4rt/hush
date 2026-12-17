//! Hush — local voice dictation from the menu bar.

pub mod asr;
pub mod audio;
pub mod commands;
pub mod controller;
pub mod core;
pub mod ipc;
pub mod platform;
pub mod settings;
mod tray;

use controller::Shared;
use std::sync::Arc;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// Whether the interface should be Spanish for a `ui_language` setting.
pub fn ui_is_spanish(setting: &str) -> bool {
    match setting {
        "es" => true,
        "en" => false,
        _ => system_language().starts_with("es"),
    }
}

#[cfg(target_os = "macos")]
fn system_language() -> String {
    objc2_foundation::NSLocale::preferredLanguages()
        .firstObject()
        .map(|s| s.to_string())
        .unwrap_or_else(|| "en".into())
}

#[cfg(target_os = "windows")]
fn system_language() -> String {
    use windows::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buf = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(&mut buf) };
    if n > 1 {
        String::from_utf16_lossy(&buf[..n as usize - 1])
    } else {
        "en".into()
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn system_language() -> String {
    std::env::var("LANG").unwrap_or_default()
}

pub fn open_settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    let es = app
        .try_state::<Arc<Shared>>()
        .map(|s| ui_is_spanish(&s.settings.read().ui_language))
        .unwrap_or(true);
    match WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("settings.html".into()))
        .title(if es { "Ajustes de Hush" } else { "Hush Settings" })
        .inner_size(760.0, 600.0)
        .min_inner_size(640.0, 480.0)
        .resizable(true)
        .visible(true)
        .focused(true)
        .build()
    {
        Ok(w) => {
            let _ = w.set_focus();
        }
        Err(e) => log::error!("settings window: {e}"),
    }
}

fn create_widget(app: &AppHandle) -> tauri::Result<()> {
    let m = platform::panel::MARGIN;
    let w = WebviewWindowBuilder::new(app, "widget", WebviewUrl::App("index.html".into()))
        .title("Hush")
        .inner_size(384.0 + 2.0 * m, platform::panel::PANEL_MAX_H + 2.0 * m)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .focused(false)
        .focusable(false)
        .accept_first_mouse(true)
        .visible_on_all_workspaces(true)
        .build()?;
    platform::panel::init(&w)?;
    Ok(())
}

#[cfg(debug_assertions)]
fn maybe_open_dev_gallery(app: &AppHandle) {
    if std::env::var("HUSH_DEV_GALLERY").is_ok() {
        let _ = WebviewWindowBuilder::new(app, "dev", WebviewUrl::App("dev.html".into()))
            .title("Hush · Dictado states")
            .inner_size(1100.0, 820.0)
            .build();
    }
}

pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("hush_lib=info,warn")).init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        controller::on_shortcut(app, shortcut);
                    }
                })
                .build(),
        )
        .plugin(tauri_nspanel_plugin())
        .invoke_handler(tauri::generate_handler![
            commands::widget_action,
            commands::widget_settled,
            commands::widget_drag_end,
            commands::get_settings,
            commands::update_settings,
            commands::reset_position,
            commands::finish_onboarding,
            commands::status,
            commands::request_permission,
            commands::list_inputs,
            commands::mic_test_start,
            commands::mic_test_stop,
            commands::models,
            commands::download_model,
            commands::cancel_download,
            commands::import_model,
            commands::delete_model,
            commands::open_privacy,
            commands::start_dictation,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let config_dir = app.path().app_config_dir()?;
            let models_dir = app.path().app_data_dir()?.join("models");
            std::fs::create_dir_all(&config_dir)?;
            std::fs::create_dir_all(&models_dir)?;
            asr::models::clean_partials(&models_dir);
            let s = settings::load(&config_dir);
            let onboarding_done = s.onboarding_done;
            let start = s.shortcuts.start.clone();
            let keep_warm = s.keep_warm;

            let (shared, rx) = controller::create(&handle, config_dir, models_dir, s);
            app.manage(shared.clone());
            create_widget(&handle)?;
            tray::create(&handle)?;

            #[cfg(target_os = "macos")]
            app.set_activation_policy(if onboarding_done {
                tauri::ActivationPolicy::Accessory
            } else {
                tauri::ActivationPolicy::Regular
            });

            if let Err(e) = handle.global_shortcut().register(start.as_str()) {
                log::warn!("start shortcut unavailable: {e}");
                shared.start_conflict.store(true, std::sync::atomic::Ordering::Release);
            }

            let tx_shared = shared.clone();
            platform::observe_interruptions(move |why| {
                log::info!("interruption: {why}");
                tx_shared.send(controller::Cmd::Input(core::session::Input::Interrupt));
            });

            if keep_warm {
                shared.load_model();
            }
            controller::run(handle.clone(), shared.clone(), rx);

            if !onboarding_done || shared.start_conflict.load(std::sync::atomic::Ordering::Acquire) {
                open_settings(&handle);
            }
            #[cfg(debug_assertions)]
            maybe_open_dev_gallery(&handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "settings" {
                if let tauri::WindowEvent::Destroyed = event {
                    if let Some(shared) = window.app_handle().try_state::<Arc<Shared>>() {
                        if let Some(c) = shared.mic_test.lock().take() {
                            c.stop();
                        }
                    }
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building Hush")
        .run(|_app, event| {
            // Menu bar app: closing windows never quits.
            if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}

#[cfg(target_os = "macos")]
fn tauri_nspanel_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_nspanel::init()
}

#[cfg(not(target_os = "macos"))]
fn tauri_nspanel_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("nspanel-noop").build()
}
