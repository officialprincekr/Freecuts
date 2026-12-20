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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModelStatus {
    Installed { path: String },
    Missing { model_id: String, hint: String },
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

    /// Checks whether a model is present under `models_dir/<id>`.
    /// Never downloads anything automatically.
    pub fn check_installed(&self, models_dir: &Path, id: &str) -> ModelStatus {
        let Some(entry) = self.find(id) else {
            return ModelStatus::Missing {
                model_id: id.into(),
                hint: "model id not found in manifest".into(),
            };
        };
        let path = models_dir.join(&entry.id);
        if path.exists() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_repo_manifest_and_reports_missing_offline() {
        let manifest_path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/manifest.json");
        let manifest = ModelManifest::load(&manifest_path).unwrap();
        assert!(manifest.find("faster-whisper-small").is_some());

        let missing_dir = std::env::temp_dir().join("freecuts_ai_nonexistent_models_dir");
        let err = manifest.require_installed(&missing_dir, "faster-whisper-small").unwrap_err();
        assert!(matches!(err, AiError::ModelNotInstalled { .. }));
        assert!(err.to_string().contains("offline mode"));
    }

    #[test]
    fn reports_installed_when_model_exists() {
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
        let model_path = dir.join("rnnoise");
        std::fs::create_dir_all(&model_path).unwrap();
        let got = manifest.require_installed(&dir, "rnnoise");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(got.is_ok());
    }
}
