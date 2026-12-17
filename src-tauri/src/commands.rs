//! Tauri commands. The widget can only send actions; the settings window
//! manages preferences, models and permissions. The backend validates
//! everything and owns all side effects.

use crate::asr::models::{self, Installed, ModelSpec, MANIFEST};
use crate::asr::worker::ModelState;
use crate::audio::capture::{self, Capture, InputDevice};
use crate::controller::{Cmd, MicTestSink, Shared};
use crate::ipc::{SettingsEvent, WidgetAction, SETTINGS_EVENT};
use crate::platform;
use crate::settings::Settings;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_global_shortcut::GlobalShortcutExt;

type S<'a> = State<'a, Arc<Shared>>;

// ---- widget ---------------------------------------------------------------

#[tauri::command]
pub fn widget_action(action: WidgetAction, shared: S) {
    shared.send(Cmd::Action(action));
}

#[tauri::command]
pub fn widget_settled(session_id: u64, shared: S) {
    shared.send(Cmd::Settled(session_id));
}

#[tauri::command]
pub fn widget_drag_end(shared: S) {
    shared.send(Cmd::PanelDragged);
}

// ---- settings -------------------------------------------------------------

#[tauri::command]
pub fn get_settings(shared: S) -> Settings {
    shared.settings.read().clone()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutError {
    pub field: String,
    pub message: String,
}

/// Replace the settings. Shortcut changes are validated and the start
/// shortcut is re-registered; on conflict the previous one is restored.
#[tauri::command]
pub fn update_settings(app: AppHandle, next: Settings, shared: S) -> Result<Settings, ShortcutError> {
    let prev = shared.settings.read().clone();
    let sc = &next.shortcuts;
    for (field, value) in [
        ("start", &sc.start),
        ("finish", &sc.finish),
        ("finishSend", &sc.finish_send),
        ("pause", &sc.pause),
        ("cancel", &sc.cancel),
    ] {
        if value.parse::<tauri_plugin_global_shortcut::Shortcut>().is_err() {
            return Err(ShortcutError { field: field.into(), message: "invalid".into() });
        }
    }
    let all = [&sc.start, &sc.finish, &sc.finish_send, &sc.pause, &sc.cancel];
    for (i, a) in all.iter().enumerate() {
        if all[i + 1..].iter().any(|b| b.eq_ignore_ascii_case(a)) {
            return Err(ShortcutError { field: "duplicate".into(), message: (*a).clone() });
        }
    }
    if sc.start != prev.shortcuts.start {
        let gs = app.global_shortcut();
        let _ = gs.unregister(prev.shortcuts.start.as_str());
        if let Err(e) = gs.register(sc.start.as_str()) {
            // Revert to the previous working shortcut.
            let _ = gs.register(prev.shortcuts.start.as_str());
            return Err(ShortcutError { field: "start".into(), message: e.to_string() });
        }
        shared.start_conflict.store(false, Ordering::Release);
    }
    if next.launch_at_login != prev.launch_at_login {
        if let Err(e) = platform::set_launch_at_login(next.launch_at_login) {
            log::warn!("launch at login: {e}");
        }
    }
    let reload = next.model != prev.model || next.use_gpu != prev.use_gpu;
    *shared.settings.write() = next;
    shared.save_settings();
    if reload {
        if shared.model_path().is_some() {
            shared.load_model();
        } else {
            shared.asr.unload();
        }
    }
    shared.send(Cmd::SettingsChanged);
    crate::tray::refresh(&app);
    Ok(shared.settings.read().clone())
}

#[tauri::command]
pub fn reset_position(shared: S) -> Settings {
    {
        let mut s = shared.settings.write();
        s.position = crate::settings::PositionMode::Bottom;
        s.custom_positions.clear();
    }
    shared.save_settings();
    shared.settings.read().clone()
}

#[tauri::command]
pub fn finish_onboarding(app: AppHandle, shared: S) {
    shared.settings.write().onboarding_done = true;
    shared.save_settings();
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    let _ = app;
}

// ---- status ---------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub microphone: platform::Permission,
    pub accessibility: bool,
    pub model_state: ModelState,
    pub backend: Option<String>,
    pub start_conflict: bool,
    pub launch_at_login: bool,
    pub version: String,
}

#[tauri::command]
pub fn status(app: AppHandle, shared: S) -> Status {
    let (model_state, backend) = *shared.model_state.lock();
    Status {
        microphone: platform::microphone_status(),
        accessibility: platform::ax_trusted(),
        model_state,
        backend: backend.map(str::to_string),
        start_conflict: shared.start_conflict.load(Ordering::Acquire),
        launch_at_login: platform::launch_at_login_enabled(),
        version: app.package_info().version.to_string(),
    }
}

pub fn emit_permissions(app: &AppHandle) {
    let mic = serde_json::to_value(platform::microphone_status())
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    let _ = app.emit_to(
        "settings",
        SETTINGS_EVENT,
        SettingsEvent::Permissions { microphone: mic, accessibility: platform::ax_trusted() },
    );
}

#[tauri::command]
pub fn request_permission(app: AppHandle, kind: String) {
    match kind.as_str() {
        "microphone" => match platform::microphone_status() {
            platform::Permission::NotDetermined => {
                let app2 = app.clone();
                platform::request_microphone(move |_| emit_permissions(&app2));
            }
            platform::Permission::Granted => emit_permissions(&app),
            _ => platform::open_privacy_pane("microphone"),
        },
        "accessibility" => {
            if !platform::prompt_ax() {
                platform::open_privacy_pane("accessibility");
            }
            emit_permissions(&app);
        }
        _ => {}
    }
}

// ---- audio ----------------------------------------------------------------

#[tauri::command]
pub fn list_inputs() -> Vec<InputDevice> {
    capture::list_inputs()
}

/// Level meter for onboarding/preferences. Capture starts only on request
/// and stops with `mic_test_stop` or when the window hides.
#[tauri::command]
pub fn mic_test_start(app: AppHandle, shared: S) -> Result<(), String> {
    if platform::microphone_status() != platform::Permission::Granted {
        return Err("microphone".into());
    }
    let device = shared.settings.read().input_device.clone();
    let mut slot = shared.mic_test.lock();
    if let Some(c) = slot.take() {
        c.stop();
    }
    let c = Capture::start(device.as_deref(), MicTestSink(app)).map_err(|e| format!("{e:?}"))?;
    *slot = Some(c);
    Ok(())
}

#[tauri::command]
pub fn mic_test_stop(shared: S) {
    if let Some(c) = shared.mic_test.lock().take() {
        c.stop();
    }
}

// ---- models ---------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsView {
    pub catalogue: Vec<ModelSpec>,
    pub installed: Vec<Installed>,
    pub active: Option<String>,
    pub downloading: Vec<String>,
    pub source: String,
    pub revision: String,
    pub directory: String,
}

#[tauri::command]
pub fn models(shared: S) -> ModelsView {
    ModelsView {
        catalogue: MANIFEST.to_vec(),
        installed: models::list_installed(&shared.models_dir),
        active: shared.settings.read().model.clone(),
        downloading: shared.downloads.lock().keys().cloned().collect(),
        source: models::SOURCE.into(),
        revision: models::REVISION.into(),
        directory: shared.models_dir.display().to_string(),
    }
}

#[tauri::command]
pub async fn download_model(app: AppHandle, id: String, shared: S<'_>) -> Result<(), String> {
    let spec = *MANIFEST.iter().find(|m| m.id == id).ok_or("unknown model")?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut d = shared.downloads.lock();
        if d.contains_key(&id) {
            return Err("already downloading".into());
        }
        d.insert(id.clone(), cancel.clone());
    }
    let dir = shared.models_dir.clone();
    let app2 = app.clone();
    let id2 = id.clone();
    let result = models::download(&spec, &dir, cancel, move |received, total| {
        let _ = app2.emit_to(
            "settings",
            SETTINGS_EVENT,
            SettingsEvent::DownloadProgress { id: id2.clone(), received, total },
        );
    })
    .await;
    shared.downloads.lock().remove(&id);
    let (ok, error) = match &result {
        Ok(_) => (true, None),
        Err(e) => (false, Some(e.to_string())),
    };
    if ok {
        let select = shared.settings.read().model.is_none() || shared.model_path().is_none();
        if select {
            shared.settings.write().model = Some(spec.file.to_string());
            shared.save_settings();
            shared.load_model();
        }
    }
    let _ = app.emit_to("settings", SETTINGS_EVENT, SettingsEvent::DownloadDone { id, ok, error: error.clone() });
    result.map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_download(id: String, shared: S) {
    if let Some(flag) = shared.downloads.lock().get(&id) {
        flag.store(true, Ordering::Relaxed);
    }
}

#[tauri::command]
pub async fn import_model(app: AppHandle, shared: S<'_>) -> Result<Option<Installed>, String> {
    use tauri_plugin_dialog::DialogExt;
    let picked = app.dialog().file().add_filter("Whisper (ggml)", &["bin"]).blocking_pick_file();
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    let dir = shared.models_dir.clone();
    let inst = tauri::async_runtime::spawn_blocking(move || models::import(&path, &dir))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    Ok(Some(inst))
}

#[tauri::command]
pub fn delete_model(file: String, shared: S) -> Result<(), String> {
    let active = shared.settings.read().model.clone();
    if active.as_deref() == Some(file.as_str()) {
        shared.asr.unload();
        shared.settings.write().model = None;
        shared.save_settings();
    }
    models::remove(&shared.models_dir, &file).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_privacy(kind: String) {
    platform::open_privacy_pane(&kind);
}

#[tauri::command]
pub fn start_dictation(shared: S) {
    shared.send(Cmd::Input(crate::core::session::Input::Start));
}
