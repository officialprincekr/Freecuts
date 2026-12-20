//! Typed errors for AI model loading, cancellation, runtime probing, and BYO-key providers.

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AiError {
    /// Operation requested a local model that is not installed (offline path).
    ModelNotInstalled { model_id: String, hint: String },
    /// External runtime/library (OpenCV, ONNX Runtime, Whisper, Piper, RNNoise) is missing on this host.
    RuntimeUnavailable {
        runtime: String,
        feature: String,
        reason: String,
        fallback: Option<String>,
        install_hint: String,
    },
    /// Operation stopped cooperatively via a `CancelToken`.
    Cancelled { stage: String },
    /// Input parameters or sample arrays were invalid.
    InvalidInput { msg: String },
    /// Manifest JSON could not be read or parsed.
    Manifest { msg: String },
    /// Cloud provider invoked without a user-supplied API key (BYO-key policy).
    ProviderUnconfigured { provider: String },
}

impl fmt::Display for AiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AiError::ModelNotInstalled { model_id, hint } => {
                write!(f, "model '{model_id}' is not installed ({hint})")
            }
            AiError::RuntimeUnavailable { runtime, feature, reason, fallback, install_hint } => {
                write!(
                    f,
                    "{feature} unavailable: {runtime} missing ({reason}); install: {install_hint}"
                )?;
                if let Some(fb) = fallback {
                    write!(f, "; fallback: {fb}")?;
                }
                Ok(())
            }
            AiError::Cancelled { stage } => write!(f, "AI operation cancelled at stage '{stage}'"),
            AiError::InvalidInput { msg } => write!(f, "invalid AI input: {msg}"),
            AiError::Manifest { msg } => write!(f, "manifest error: {msg}"),
            AiError::ProviderUnconfigured { provider } => {
                write!(f, "provider '{provider}' requires a user API key (BYO key)")
            }
        }
    }
}

impl std::error::Error for AiError {}
