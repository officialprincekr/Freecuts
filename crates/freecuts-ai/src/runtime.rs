//! Read-only host runtime capability probing for optional ML/CV backends.
//!
//! Never spawns subprocesses or downloads packages. Production callers use
//! [`ProbeEnv::from_system`]; tests inject deterministic directories and env vars.

use crate::models::ModelStatus;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuntimeKind {
    OpenCvCsrtKcf,
    OnnxRuntime,
    FasterWhisper,
    PiperTts,
    RnnoiseOrDeepFilter,
    CloudByoKey,
    PureRustFallback,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeCapability {
    pub adapter_id: String,
    pub runtime: RuntimeKind,
    pub available: bool,
    pub model_status: Option<ModelStatus>,
    pub fallback_available: bool,
    pub reason: String,
    pub install_hint: Option<String>,
}

/// Read-only host environment snapshot for deterministic runtime probing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProbeEnv {
    pub bin_dirs: Vec<PathBuf>,
    pub lib_dirs: Vec<PathBuf>,
    pub env_overrides: BTreeMap<String, String>,
    /// Whether the statically bundled `ort` ONNX Runtime backend is enabled.
    /// `false` in [`ProbeEnv::empty`]/`Default` (for deterministic offline unit
    /// tests) and `true` in [`ProbeEnv::from_system`].
    pub bundled_onnx_runtime: bool,
}

const ONNXRUNTIME_LIBS: &[&str] = &["libonnxruntime.so", "libonnxruntime.dylib", "onnxruntime.dll"];

const PROBE_ENV_KEYS: &[&str] = &[
    "FREECUTS_OPENCV_BIN",
    "FREECUTS_OPENCV_LIB",
    "FREECUTS_ONNXRUNTIME_LIB",
    "FREECUTS_WHISPER_BIN",
    "FREECUTS_CTRANSLATE2_LIB",
    "FREECUTS_PIPER_BIN",
    "FREECUTS_RNNOISE_LIB",
];

impl ProbeEnv {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn from_system() -> Self {
        let bin_dirs = std::env::var_os("PATH")
            .map(|v| std::env::split_paths(&v).collect())
            .unwrap_or_default();
        let mut lib_dirs: Vec<PathBuf> = std::env::var_os("LD_LIBRARY_PATH")
            .map(|v| std::env::split_paths(&v).collect())
            .unwrap_or_default();
        if let Some(prefix) = std::env::var_os("PREFIX") {
            lib_dirs.push(PathBuf::from(prefix).join("lib"));
        }
        lib_dirs.push(PathBuf::from("/usr/lib"));
        lib_dirs.push(PathBuf::from("/usr/local/lib"));

        let mut env_overrides = BTreeMap::new();
        for &k in PROBE_ENV_KEYS {
            if let Ok(val) = std::env::var(k)
                && !val.trim().is_empty()
            {
                env_overrides.insert(k.to_string(), val);
            }
        }
        ProbeEnv { bin_dirs, lib_dirs, env_overrides, bundled_onnx_runtime: true }
    }

    pub fn has_onnx_runtime(&self) -> bool {
        self.bundled_onnx_runtime
            || self.has_library("FREECUTS_ONNXRUNTIME_LIB", ONNXRUNTIME_LIBS).is_some()
    }

    pub fn has_executable(&self, env_key: &str, names: &[&str]) -> Option<PathBuf> {
        if let Some(path_str) = self.env_overrides.get(env_key) {
            let p = PathBuf::from(path_str);
            if is_non_empty_file(&p) {
                return Some(p);
            }
        }
        for dir in &self.bin_dirs {
            for &name in names {
                let candidate = dir.join(name);
                if is_non_empty_file(&candidate) {
                    return Some(candidate);
                }
                if cfg!(windows) {
                    let exe = dir.join(format!("{name}.exe"));
                    if is_non_empty_file(&exe) {
                        return Some(exe);
                    }
                }
            }
        }
        None
    }

    pub fn has_library(&self, env_key: &str, filenames: &[&str]) -> Option<PathBuf> {
        if let Some(path_str) = self.env_overrides.get(env_key) {
            let p = PathBuf::from(path_str);
            if is_non_empty_file(&p) {
                return Some(p);
            }
        }
        for dir in &self.lib_dirs {
            for &name in filenames {
                let candidate = dir.join(name);
                if is_non_empty_file(&candidate) {
                    return Some(candidate);
                }
            }
        }
        None
    }
}

fn is_non_empty_file(path: &Path) -> bool {
    path.is_file() && std::fs::metadata(path).map(|m| m.len() > 0).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_env_reconciles_bundled_onnx_with_empty_test_env() {
        assert!(!ProbeEnv::empty().has_onnx_runtime());
        assert!(!ProbeEnv::default().has_onnx_runtime());
        assert!(ProbeEnv::from_system().has_onnx_runtime());
    }
}
