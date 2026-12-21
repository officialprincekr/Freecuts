//! Local model manifest reader and offline "no model installed" path (#135).

use crate::error::AiError;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelEntry {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub url: Option<String>,
    pub sha256: Option<String>,
    pub license: String,
    pub size_mb: u64,
    #[serde(default)]
    pub used_by: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelManifest {
    pub schema_version: u32,
    #[serde(default)]
    pub note: String,
    pub models: Vec<ModelEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelStatus {
    Installed { path: String },
    Missing { model_id: String, hint: String },
}

fn has_non_empty_content(path: &Path) -> bool {
    if !path.exists() {
        return false;
    }
    if path.is_file() {
        return std::fs::metadata(path).map(|m| m.len() > 0).unwrap_or(false);
    }
    if path.is_dir() {
        let mut stack = vec![path.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    if std::fs::metadata(&p).map(|m| m.len() > 0).unwrap_or(false) {
                        return true;
                    }
                } else if p.is_dir() {
                    stack.push(p);
                }
            }
        }
    }
    false
}

impl ModelManifest {
    /// Parses a manifest from JSON text.
    pub fn from_json(json: &str) -> Result<Self, AiError> {
        serde_json::from_str(json).map_err(|e| AiError::Manifest { msg: e.to_string() })
    }

    /// Loads a manifest from disk.
    pub fn load(path: &Path) -> Result<Self, AiError> {
        let text =
            std::fs::read_to_string(path).map_err(|e| AiError::Manifest { msg: e.to_string() })?;
        Self::from_json(&text)
    }

    pub fn find(&self, id: &str) -> Option<&ModelEntry> {
        self.models.iter().find(|m| m.id == id)
    }

    /// Checks whether a non-empty model is present under `models_dir/<id>`.
    /// Never downloads anything automatically.
    pub fn check_installed(&self, models_dir: &Path, id: &str) -> ModelStatus {
        let Some(entry) = self.find(id) else {
            return ModelStatus::Missing {
                model_id: id.into(),
                hint: "model id not found in manifest".into(),
            };
        };
        let path = models_dir.join(&entry.id);
        if has_non_empty_content(&path) {
            ModelStatus::Installed { path: path.display().to_string() }
        } else {
            ModelStatus::Missing {
                model_id: entry.id.clone(),
                hint: format!(
                    "offline mode: install '{}' ({} MB, {}) manually into {}",
                    entry.name,
                    entry.size_mb,
                    entry.license,
                    path.display()
                ),
            }
        }
    }

    /// Checks whether a model directory/file exists and is non-empty directly at
    /// `models_dir/<id>`, even if `id` is not yet listed in the manifest JSON.
    pub fn check_installed_or_dir(&self, models_dir: &Path, id: &str) -> ModelStatus {
        if self.find(id).is_some() {
            return self.check_installed(models_dir, id);
        }
        let path = models_dir.join(id);
        if has_non_empty_content(&path) {
            ModelStatus::Installed { path: path.display().to_string() }
        } else {
            ModelStatus::Missing {
                model_id: id.into(),
                hint: format!("offline mode: install '{id}' manually into {}", path.display()),
            }
        }
    }

    /// Returns `Ok(path)` if installed, or typed `AiError::ModelNotInstalled`.
    pub fn require_installed(&self, models_dir: &Path, id: &str) -> Result<String, AiError> {
        match self.check_installed(models_dir, id) {
            ModelStatus::Installed { path } => Ok(path),
            ModelStatus::Missing { model_id, hint } => {
                Err(AiError::ModelNotInstalled { model_id, hint })
            }
        }
    }
}

/// Resolves a model install path to an actual `.onnx` file.
///
/// Model manifests point at a model directory (`models/<id>`), so when `path`
/// is a directory the first `*.onnx` file inside (sorted, deterministic) is
/// used. A direct file path is returned unchanged.
pub fn resolve_onnx_model(path: &Path) -> Result<std::path::PathBuf, AiError> {
    if path.is_file() {
        return Ok(path.to_path_buf());
    }
    if path.is_dir() {
        let mut candidates: Vec<std::path::PathBuf> = std::fs::read_dir(path)
            .map_err(|e| AiError::InvalidInput {
                msg: format!("cannot read model directory {}: {e}", path.display()),
            })?
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|p| p.extension().is_some_and(|ext| ext == "onnx"))
            .collect();
        candidates.sort();
        if let Some(first) = candidates.into_iter().next() {
            return Ok(first);
        }
    }
    Err(AiError::ModelNotInstalled {
        model_id: path.display().to_string(),
        hint: "place the model's .onnx file in the model directory".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_repo_manifest_and_reports_missing_offline() {
        let manifest_path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/manifest.json");
        let manifest = ModelManifest::load(&manifest_path).unwrap();
        for id in [
            "faster-whisper-small",
            "sam2-tiny",
            "rvm-mobilenetv3",
            "rnnoise",
            "deepfilternet2",
            "piper-en-amy",
            "nllb-200-distilled-600m",
        ] {
            assert!(manifest.find(id).is_some(), "missing {id}");
        }

        let missing_dir = std::env::temp_dir().join("freecuts_ai_nonexistent_models_dir");
        let err = manifest.require_installed(&missing_dir, "faster-whisper-small").unwrap_err();
        assert!(matches!(err, AiError::ModelNotInstalled { .. }));
        assert!(err.to_string().contains("offline mode"));

        assert!(matches!(
            manifest.require_installed(&missing_dir, "unknown-model-id"),
            Err(AiError::ModelNotInstalled { .. })
        ));
    }

    #[test]
    fn reports_installed_when_non_empty_and_rejects_empty_dir_or_zero_byte_file() {
        let json = r#"{
            "schema_version": 1,
            "models": [{
                "id": "rnnoise",
                "kind": "denoise",
                "name": "RNNoise",
                "url": null,
                "sha256": null,
                "license": "BSD-3-Clause",
                "size_mb": 5
            }]
        }"#;
        let manifest = ModelManifest::from_json(json).unwrap();
        let dir = std::env::temp_dir().join(format!("freecuts_ai_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let model_path = dir.join("rnnoise");
        std::fs::create_dir_all(&model_path).unwrap();

        // Empty directory must report Missing.
        assert!(matches!(manifest.check_installed(&dir, "rnnoise"), ModelStatus::Missing { .. }));

        // 0-byte file inside directory must report Missing.
        let weights = model_path.join("weights.bin");
        std::fs::write(&weights, b"").unwrap();
        assert!(matches!(manifest.check_installed(&dir, "rnnoise"), ModelStatus::Missing { .. }));

        // Non-empty file reports Installed.
        std::fs::write(&weights, b"stub-weights").unwrap();
        let got = manifest.require_installed(&dir, "rnnoise");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(got.is_ok());
    }

    #[test]
    fn invalid_json_and_missing_file_return_manifest_error() {
        assert!(matches!(ModelManifest::from_json("{bad json"), Err(AiError::Manifest { .. })));
        let missing = std::env::temp_dir().join("freecuts_missing_manifest_12345.json");
        assert!(matches!(ModelManifest::load(&missing), Err(AiError::Manifest { .. })));
    }
}
