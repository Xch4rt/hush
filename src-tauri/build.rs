fn main() {
    // Declaring the app's commands makes them subject to capabilities: the
    // widget can only call the panel commands, see capabilities/*.json.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "widget_action",
            "widget_settled",
            "widget_drag_end",
            "get_settings",
            "update_settings",
            "reset_position",
            "finish_onboarding",
            "status",
            "request_permission",
            "list_inputs",
            "mic_test_start",
            "mic_test_stop",
            "models",
            "download_model",
            "cancel_download",
            "import_model",
            "delete_model",
            "open_privacy",
            "start_dictation",
        ]),
    ))
    .expect("failed to run tauri-build");
}
