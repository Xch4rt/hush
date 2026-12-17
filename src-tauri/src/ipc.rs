//! Typed contract between the Rust backend and the views. Mirrored in
//! `src/lib/ipc.ts`; `tests::contract_fixtures` writes canonical JSON that the
//! frontend test-suite validates against its types.

use crate::asr::worker::ModelState;
use crate::core::placement::Grow;
use crate::core::session::{DeliveryOutcome, ErrorKind, Phase, SessionId};
use serde::{Deserialize, Serialize};

pub const WIDGET_EVENT: &str = "hush://widget";
pub const SETTINGS_EVENT: &str = "hush://settings";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorAction {
    Copy,
    Retry,
    Dismiss,
    OpenSettings,
    OpenAccessibility,
    OpenMicrophone,
}

pub fn actions_for(kind: ErrorKind, has_result: bool) -> Vec<ErrorAction> {
    use ErrorAction::*;
    use ErrorKind as K;
    let mut v = match kind {
        K::AccessibilityMissing => vec![Copy, OpenAccessibility],
        K::TargetChanged | K::TargetUnknown | K::DeliveryFailed | K::Interrupted | K::MicLost | K::Overflow => {
            vec![Copy, Retry]
        }
        K::DeliveryAmbiguous | K::SecureField => vec![Copy],
        K::ModelMissing | K::ModelFailed | K::MicUnavailable | K::ShortcutConflict => vec![OpenSettings],
        K::MicPermission => vec![OpenMicrophone],
        K::NoSpeech => vec![],
    };
    if !has_result {
        v.retain(|a| !matches!(a, Copy | Retry));
    }
    v.push(Dismiss);
    v
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorInfo {
    pub kind: ErrorKind,
    pub actions: Vec<ErrorAction>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetState {
    pub session_id: SessionId,
    pub phase: Phase,
    pub elapsed_ms: u64,
    /// The clock is advancing (the view extrapolates from `elapsed_ms`).
    pub running: bool,
    pub committed: String,
    pub tentative: String,
    pub error: Option<ErrorInfo>,
    pub outcome: Option<DeliveryOutcome>,
    /// "Finish and send" was requested but not allowed here.
    pub send_refused: bool,
    /// App that would receive a retry (frontmost now).
    pub retry_target: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "type")]
pub enum WidgetEvent {
    State(WidgetState),
    Level { session_id: SessionId, level: f32 },
    Transcript { session_id: SessionId, committed: String, tentative: String },
    Layout { grow: Grow, width: f64, show_preview: bool, reduce_transparency: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WidgetAction {
    TogglePause,
    Finish,
    Cancel,
    Copy,
    Retry,
    Dismiss,
    OpenSettings,
    OpenAccessibility,
    OpenMicrophone,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "type")]
pub enum SettingsEvent {
    ModelState { state: ModelState, backend: Option<String> },
    DownloadProgress { id: String, received: u64, total: u64 },
    DownloadDone { id: String, ok: bool, error: Option<String> },
    MicLevel { level: f32 },
    Rehearsal { text: String },
    Permissions { microphone: String, accessibility: bool },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_state() -> WidgetState {
        WidgetState {
            session_id: 3,
            phase: Phase::Error,
            elapsed_ms: 12_000,
            running: false,
            committed: "Revisá el middleware".into(),
            tentative: "de auth".into(),
            error: Some(ErrorInfo {
                kind: ErrorKind::TargetChanged,
                actions: actions_for(ErrorKind::TargetChanged, true),
            }),
            outcome: None,
            send_refused: false,
            retry_target: Some("Terminal".into()),
        }
    }

    /// Canonical payloads consumed by `src/lib/ipc.contract.test.ts`.
    #[test]
    fn contract_fixtures() {
        let fixtures = serde_json::json!({
            "state": WidgetEvent::State(sample_state()),
            "level": WidgetEvent::Level { session_id: 3, level: 0.5 },
            "transcript": WidgetEvent::Transcript { session_id: 3, committed: "a".into(), tentative: "b".into() },
            "layout": WidgetEvent::Layout { grow: Grow::Up, width: 384.0, show_preview: true, reduce_transparency: false },
            "actions": [WidgetAction::TogglePause, WidgetAction::Finish, WidgetAction::OpenAccessibility],
            "settingsEvent": SettingsEvent::DownloadProgress { id: "small".into(), received: 1, total: 2 },
        });
        let text = serde_json::to_string_pretty(&fixtures).unwrap() + "\n";
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/__fixtures__/ipc.json");
        let existing = std::fs::read_to_string(&path).unwrap_or_default();
        if existing != text {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &text).unwrap();
        }
        assert!(text.contains("\"type\": \"state\""));
        assert!(text.contains("\"phase\": \"error\""));
        assert!(text.contains("\"sessionId\": 3"));
    }

    #[test]
    fn every_error_has_a_way_out() {
        use ErrorKind::*;
        for k in [
            ModelMissing, ModelFailed, MicPermission, MicUnavailable, MicLost, Overflow, AccessibilityMissing,
            TargetChanged, TargetUnknown, SecureField, DeliveryFailed, DeliveryAmbiguous, Interrupted, NoSpeech,
            ShortcutConflict,
        ] {
            let a = actions_for(k, true);
            assert_eq!(a.last(), Some(&ErrorAction::Dismiss), "{k:?}");
        }
        assert!(!actions_for(DeliveryAmbiguous, true).contains(&ErrorAction::Retry));
        assert!(!actions_for(TargetChanged, false).contains(&ErrorAction::Copy));
    }

    #[test]
    fn actions_deserialize_from_camel_case() {
        let a: WidgetAction = serde_json::from_str("\"togglePause\"").unwrap();
        assert_eq!(a, WidgetAction::TogglePause);
        assert!(serde_json::from_str::<WidgetAction>("\"rm -rf\"").is_err());
    }
}
