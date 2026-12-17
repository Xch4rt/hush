//! Versioned preferences, stored as JSON in the app config directory.
//! Writes are atomic (temp file + rename). Nothing sensitive is stored:
//! no transcripts, no audio, no window titles.

use crate::core::placement::Anchor;
use crate::core::text::{default_glossary, GlossaryEntry};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Shortcuts {
    pub start: String,
    pub finish: String,
    pub finish_send: String,
    pub pause: String,
    pub cancel: String,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            start: "Alt+Space".into(),
            finish: "Alt+Enter".into(),
            finish_send: "Alt+Shift+Enter".into(),
            pause: "Alt+KeyP".into(),
            cancel: "Escape".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PositionMode {
    #[default]
    Bottom,
    Top,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub version: u32,
    /// `auto`, `es` or `en`.
    pub ui_language: String,
    /// `auto`, `es` or `en`.
    pub dictation_language: String,
    pub input_device: Option<String>,
    /// Installed model file name.
    pub model: Option<String>,
    pub use_gpu: bool,
    /// Keep the model in memory between sessions.
    pub keep_warm: bool,
    pub shortcuts: Shortcuts,
    pub position: PositionMode,
    /// Per-screen custom anchors (key: screen name and size).
    pub custom_positions: BTreeMap<String, Anchor>,
    pub show_preview: bool,
    pub glossary: Vec<GlossaryEntry>,
    pub launch_at_login: bool,
    /// Bundle ids authorised for "finish and send". Empty by default.
    pub send_allowed: Vec<String>,
    pub onboarding_done: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            ui_language: "auto".into(),
            dictation_language: "es".into(),
            input_device: None,
            model: None,
            use_gpu: true,
            keep_warm: true,
            shortcuts: Shortcuts::default(),
            position: PositionMode::Bottom,
            custom_positions: BTreeMap::new(),
            show_preview: true,
            glossary: default_glossary(),
            launch_at_login: false,
            send_allowed: Vec::new(),
            onboarding_done: false,
        }
    }
}

impl Settings {
    pub fn anchor_for(&self, screen: &str) -> Anchor {
        match self.position {
            PositionMode::Bottom => Anchor::Bottom,
            PositionMode::Top => Anchor::Top,
            PositionMode::Custom => self.custom_positions.get(screen).copied().unwrap_or(Anchor::Bottom),
        }
    }

    pub fn dictation_language(&self) -> Option<String> {
        match self.dictation_language.as_str() {
            "es" | "en" => Some(self.dictation_language.clone()),
            _ => None,
        }
    }

    /// Clamp values a hand-edited file might have broken.
    fn sanitize(mut self) -> Self {
        if !matches!(self.ui_language.as_str(), "auto" | "es" | "en") {
            self.ui_language = "auto".into();
        }
        if !matches!(self.dictation_language.as_str(), "auto" | "es" | "en") {
            self.dictation_language = "es".into();
        }
        self.glossary.retain(|g| !g.term.trim().is_empty());
        self.glossary.truncate(500);
        self.version = VERSION;
        self
    }
}

pub fn path(dir: &Path) -> PathBuf {
    dir.join("settings.json")
}

/// Load settings; an unreadable file is kept aside and defaults are used.
pub fn load(dir: &Path) -> Settings {
    let p = path(dir);
    let Ok(raw) = std::fs::read_to_string(&p) else {
        return Settings::default();
    };
    match serde_json::from_str::<serde_json::Value>(&raw) {
        Ok(v) => {
            let version = v.get("version").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            let v = migrate(v, version);
            serde_json::from_value::<Settings>(v).map(Settings::sanitize).unwrap_or_else(|e| {
                log::warn!("settings invalid ({e}); using defaults");
                let _ = std::fs::rename(&p, dir.join("settings.invalid.json"));
                Settings::default()
            })
        }
        Err(e) => {
            log::warn!("settings unreadable ({e}); using defaults");
            let _ = std::fs::rename(&p, dir.join("settings.invalid.json"));
            Settings::default()
        }
    }
}

/// Upgrade older documents in place. Version 0 is the unversioned draft.
fn migrate(mut v: serde_json::Value, from: u32) -> serde_json::Value {
    if from < 1 {
        if let Some(obj) = v.as_object_mut() {
            obj.insert("version".into(), 1.into());
        }
    }
    v
}

pub fn save(dir: &Path, s: &Settings) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join("settings.json.tmp");
    let data = serde_json::to_vec_pretty(s).map_err(std::io::Error::other)?;
    std::fs::write(&tmp, data)?;
    std::fs::rename(tmp, path(dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hush-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn round_trip() {
        let d = tmpdir("rt");
        let mut s = Settings::default();
        s.send_allowed.push("com.example.Chat".into());
        save(&d, &s).unwrap();
        assert_eq!(load(&d), s);
    }

    #[test]
    fn defaults_are_private_and_safe() {
        let s = Settings::default();
        assert!(s.send_allowed.is_empty());
        assert!(s.show_preview);
        assert_eq!(s.shortcuts.start, "Alt+Space");
    }

    #[test]
    fn partial_and_old_documents_migrate() {
        let d = tmpdir("mig");
        std::fs::write(path(&d), r#"{"dictationLanguage":"en","showPreview":false}"#).unwrap();
        let s = load(&d);
        assert_eq!(s.version, VERSION);
        assert_eq!(s.dictation_language, "en");
        assert!(!s.show_preview);
        assert_eq!(s.shortcuts, Shortcuts::default());
    }

    #[test]
    fn corrupt_file_is_set_aside() {
        let d = tmpdir("bad");
        std::fs::write(path(&d), "{not json").unwrap();
        assert_eq!(load(&d), Settings::default());
        assert!(d.join("settings.invalid.json").exists());
    }

    #[test]
    fn invalid_values_are_clamped() {
        let d = tmpdir("clamp");
        std::fs::write(path(&d), r#"{"version":1,"dictationLanguage":"xx","uiLanguage":"fr"}"#).unwrap();
        let s = load(&d);
        assert_eq!(s.dictation_language, "es");
        assert_eq!(s.ui_language, "auto");
    }
}
