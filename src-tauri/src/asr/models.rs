//! Model catalogue, verified download, import and removal.
//!
//! The manifest is compiled into the app: URLs are pinned to a fixed
//! revision of the upstream repository and every file is checked against its
//! SHA-256 before it is moved (atomically) into place. Downloads only start
//! on an explicit user action.

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const REVISION: &str = "5359861c739e955e79d9a303bcbc70fb988958b1";
pub const SOURCE: &str = "https://huggingface.co/ggerganov/whisper.cpp";

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSpec {
    pub id: &'static str,
    pub file: &'static str,
    pub label: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    pub license: &'static str,
    pub recommended: bool,
    /// Rough guidance shown in the UI.
    pub note_es: &'static str,
    pub note_en: &'static str,
}

/// Multilingual models only: English-only variants are never offered.
pub const MANIFEST: &[ModelSpec] = &[
    ModelSpec {
        id: "base",
        file: "ggml-base.bin",
        label: "Whisper Base",
        size: 147_951_465,
        sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
        license: "MIT",
        recommended: false,
        note_es: "Rápido y liviano. Menos preciso con términos técnicos.",
        note_en: "Fast and light. Less accurate with technical terms.",
    },
    ModelSpec {
        id: "small",
        file: "ggml-small.bin",
        label: "Whisper Small",
        size: 487_601_967,
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
        license: "MIT",
        recommended: true,
        note_es: "Equilibrio recomendado para español con términos en inglés.",
        note_en: "Recommended balance for Spanish mixed with English terms.",
    },
    ModelSpec {
        id: "small-q5_1",
        file: "ggml-small-q5_1.bin",
        label: "Whisper Small (q5_1)",
        size: 190_085_487,
        sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
        license: "MIT",
        recommended: false,
        note_es: "Small cuantizado: menos disco y memoria, precisión similar.",
        note_en: "Quantised Small: less disk and memory, similar accuracy.",
    },
    ModelSpec {
        id: "large-v3-turbo-q5_0",
        file: "ggml-large-v3-turbo-q5_0.bin",
        label: "Whisper Large v3 Turbo (q5_0)",
        size: 574_041_195,
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        license: "MIT",
        recommended: false,
        note_es: "La mayor precisión; requiere más memoria y GPU.",
        note_en: "Highest accuracy; needs more memory and GPU.",
    },
];

pub fn url(spec: &ModelSpec) -> String {
    format!("{SOURCE}/resolve/{REVISION}/{}", spec.file)
}

pub fn spec_for_file(file: &str) -> Option<&'static ModelSpec> {
    MANIFEST.iter().find(|m| m.file == file)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub file: String,
    pub size: u64,
    /// `Some(id)` for catalogue models, `None` for imported files.
    pub catalogue_id: Option<String>,
    /// Size matches the manifest (full hash is checked on install).
    pub intact: bool,
}

pub fn list_installed(dir: &Path) -> Vec<Installed> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<Installed> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.ends_with(".bin") {
                return None;
            }
            let size = e.metadata().ok()?.len();
            let spec = spec_for_file(&name);
            Some(Installed {
                intact: spec.is_none_or(|s| s.size == size),
                catalogue_id: spec.map(|s| s.id.to_string()),
                file: name,
                size,
            })
        })
        .collect();
    out.sort_by(|a, b| a.file.cmp(&b.file));
    out
}

/// Preferred installed model: catalogue order of preference, then any
/// intact imported file.
pub fn pick_default(installed: &[Installed]) -> Option<String> {
    const PREFERENCE: &[&str] = &["small", "small-q5_1", "large-v3-turbo-q5_0", "base"];
    let intact: Vec<&Installed> = installed.iter().filter(|i| i.intact).collect();
    PREFERENCE
        .iter()
        .find_map(|id| intact.iter().find(|i| i.catalogue_id.as_deref() == Some(*id)))
        .or_else(|| intact.first())
        .map(|i| i.file.clone())
}

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error("network: {0}")]
    Network(String),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("checksum mismatch")]
    Checksum,
    #[error("cancelled")]
    Cancelled,
    #[error("not a whisper model file")]
    InvalidFile,
    #[error("unknown model")]
    Unknown,
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// whisper.cpp files start with the ggml magic 0x67676d6c ("lmgg" on disk).
pub fn looks_like_ggml(path: &Path) -> bool {
    let mut magic = [0u8; 4];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && u32::from_le_bytes(magic) == 0x6767_6d6c
}

/// Download a catalogue model. `progress(received, total)` is called
/// periodically. The partial file never replaces an installed model unless
/// its checksum matches.
pub async fn download(
    spec: &ModelSpec,
    dir: &Path,
    cancel: Arc<AtomicBool>,
    progress: impl Fn(u64, u64),
) -> Result<PathBuf, ModelError> {
    use futures_util::StreamExt;
    std::fs::create_dir_all(dir)?;
    let part = dir.join(format!("{}.part", spec.file));
    let dest = dir.join(spec.file);
    let client = reqwest::Client::builder()
        .user_agent("Hush (model download)")
        .build()
        .map_err(|e| ModelError::Network(e.to_string()))?;
    let resp = client.get(url(spec)).send().await.map_err(|e| ModelError::Network(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(ModelError::Network(format!("HTTP {}", resp.status())));
    }
    let total = resp.content_length().unwrap_or(spec.size);
    let mut file = std::fs::File::create(&part)?;
    let mut hasher = Sha256::new();
    let mut received = 0u64;
    let mut last_report = 0u64;
    let mut stream = resp.bytes_stream();
    let result: Result<(), ModelError> = async {
        while let Some(chunk) = stream.next().await {
            if cancel.load(Ordering::Relaxed) {
                return Err(ModelError::Cancelled);
            }
            let chunk = chunk.map_err(|e| ModelError::Network(e.to_string()))?;
            file.write_all(&chunk)?;
            hasher.update(&chunk);
            received += chunk.len() as u64;
            if received - last_report > 1 << 20 || received == total {
                last_report = received;
                progress(received, total);
            }
        }
        Ok(())
    }
    .await;
    if let Err(e) = result {
        drop(file);
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    file.sync_all()?;
    drop(file);
    if hex(&hasher.finalize()) != spec.sha256 {
        let _ = std::fs::remove_file(&part);
        return Err(ModelError::Checksum);
    }
    std::fs::rename(&part, &dest)?;
    Ok(dest)
}

/// Import a local file. Catalogue files are recognised by hash; other ggml
/// files are accepted as custom models (multilinguality is checked on load).
pub fn import(src: &Path, dir: &Path) -> Result<Installed, ModelError> {
    if !looks_like_ggml(src) {
        return Err(ModelError::InvalidFile);
    }
    std::fs::create_dir_all(dir)?;
    let hash = sha256_file(src)?;
    let name = match MANIFEST.iter().find(|m| m.sha256 == hash) {
        Some(m) => m.file.to_string(),
        None => format!("imported-{}.bin", &hash[..12]),
    };
    let tmp = dir.join(format!("{name}.part"));
    std::fs::copy(src, &tmp)?;
    if sha256_file(&tmp)? != hash {
        let _ = std::fs::remove_file(&tmp);
        return Err(ModelError::Checksum);
    }
    let dest = dir.join(&name);
    std::fs::rename(&tmp, &dest)?;
    let size = std::fs::metadata(&dest)?.len();
    Ok(Installed { catalogue_id: spec_for_file(&name).map(|s| s.id.into()), intact: true, file: name, size })
}

pub fn remove(dir: &Path, file: &str) -> Result<(), ModelError> {
    // Only plain file names inside the models directory.
    if file.contains('/') || file.contains("..") || !file.ends_with(".bin") {
        return Err(ModelError::Unknown);
    }
    std::fs::remove_file(dir.join(file))?;
    Ok(())
}

/// Remove leftovers of interrupted downloads.
pub fn clean_partials(dir: &Path) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().ends_with(".part") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_multilingual_and_pinned() {
        for m in MANIFEST {
            assert!(!m.file.contains(".en"), "{} is English-only", m.file);
            assert_eq!(m.sha256.len(), 64);
            assert!(url(m).contains(REVISION));
        }
        assert_eq!(MANIFEST.iter().filter(|m| m.recommended).count(), 1);
    }

    #[test]
    fn default_prefers_small_and_skips_broken_files() {
        let mk = |file: &str, id: Option<&str>, intact: bool| Installed {
            file: file.into(),
            size: 1,
            catalogue_id: id.map(str::to_string),
            intact,
        };
        let list = vec![mk("ggml-base.bin", Some("base"), true), mk("ggml-small.bin", Some("small"), true)];
        assert_eq!(pick_default(&list).as_deref(), Some("ggml-small.bin"));
        let list = vec![mk("ggml-base.bin", Some("base"), true), mk("ggml-small.bin", Some("small"), false)];
        assert_eq!(pick_default(&list).as_deref(), Some("ggml-base.bin"));
        assert_eq!(pick_default(&[]), None);
    }

    #[test]
    fn import_rejects_non_models_and_remove_rejects_paths() {
        let d = std::env::temp_dir().join(format!("hush-models-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("fake.bin");
        std::fs::write(&f, b"not a model").unwrap();
        assert!(matches!(import(&f, &d.join("m")), Err(ModelError::InvalidFile)));
        assert!(matches!(remove(&d, "../settings.json"), Err(ModelError::Unknown)));
    }

    #[test]
    fn import_accepts_ggml_and_names_by_hash() {
        let d = std::env::temp_dir().join(format!("hush-models-ok-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("custom.bin");
        let mut bytes = 0x6767_6d6cu32.to_le_bytes().to_vec();
        bytes.extend_from_slice(&[1, 2, 3]);
        std::fs::write(&f, &bytes).unwrap();
        let inst = import(&f, &d.join("m")).unwrap();
        assert!(inst.file.starts_with("imported-"));
        assert_eq!(list_installed(&d.join("m")).len(), 1);
    }
}
