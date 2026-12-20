//! Pluggable BYO-key AI generation provider trait (#126).
//! Never performs network calls unless the user supplies their own key/adapter.

use crate::error::AiError;
use crate::job::{CancelToken, Progress, ProgressFn};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenerateRequest {
    pub prompt: String,
    pub seed: u64,
    pub duration_frames: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenerateResult {
    pub provider: String,
    pub seed: u64,
    pub asset_ref: String,
}

/// Validated user-supplied BYO API key configuration for opt-in cloud adapters (#91, #92, #126).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ByoKeyConfig {
    pub provider: String,
    pub api_key: Option<String>,
}

impl ByoKeyConfig {
    pub fn new(provider: impl Into<String>, api_key: Option<String>) -> Self {
        ByoKeyConfig { provider: provider.into(), api_key }
    }

    pub fn require_key(&self) -> Result<&str, AiError> {
        let provider_name =
            if self.provider.trim().is_empty() { "cloud" } else { self.provider.trim() };
        match self.api_key.as_deref().map(str::trim) {
            Some(k) if !k.is_empty() => Ok(k),
            _ => Err(AiError::ProviderUnconfigured { provider: provider_name.to_string() }),
        }
    }

    pub fn is_configured(&self) -> bool {
        self.require_key().is_ok()
    }
}

/// Minimal synchronous JSON-over-HTTP transport for BYO-key cloud adapters.
///
/// The AI crate never opens sockets itself: the host (desktop / web / CLI)
/// injects an implementation, and tests inject a mock. This keeps the
/// offline-first guarantee while making cloud paths real and testable.
pub trait HttpTransport: Send + Sync + std::fmt::Debug {
    /// POST `body` (JSON) to `url` with `Authorization: Bearer <bearer>`.
    /// Returns the response body as a string.
    fn post_json(&self, url: &str, bearer: &str, body: &str) -> Result<String, AiError>;
}

pub trait ProviderAdapter {
    fn name(&self) -> &str;
    fn is_configured(&self) -> bool;
    fn generate(&self, req: &GenerateRequest) -> Result<GenerateResult, AiError>;

    /// Cooperative cancel & progress wrapper (#133, #134).
    fn generate_with_progress(
        &self,
        req: &GenerateRequest,
        cancel: &CancelToken,
        on_progress: Option<ProgressFn<'_>>,
    ) -> Result<GenerateResult, AiError> {
        cancel.check("provider_generate")?;
        let res = self.generate(req)?;
        if let Some(cb) = on_progress {
            cb(&Progress::new("provider_generate", 1, 1));
        }
        Ok(res)
    }
}

/// Default offline adapter: refuses network generation with a clear BYO-key error.
#[derive(Clone, Debug, Default)]
pub struct OfflineProvider {
    pub provider_name: String,
}

impl OfflineProvider {
    pub fn new(provider_name: impl Into<String>) -> Self {
        OfflineProvider { provider_name: provider_name.into() }
    }
}

impl ProviderAdapter for OfflineProvider {
    fn name(&self) -> &str {
        if self.provider_name.is_empty() { "offline" } else { &self.provider_name }
    }

    fn is_configured(&self) -> bool {
        false
    }

    fn generate(&self, _req: &GenerateRequest) -> Result<GenerateResult, AiError> {
        Err(AiError::ProviderUnconfigured { provider: self.name().into() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_provider_requires_byo_key() {
        let provider = OfflineProvider::new("custom-cloud");
        assert!(!provider.is_configured());
        let req = GenerateRequest { prompt: "sunset".into(), seed: 42, duration_frames: 90 };
        assert_eq!(
            provider.generate(&req),
            Err(AiError::ProviderUnconfigured { provider: "custom-cloud".into() })
        );

        let empty_name = OfflineProvider::new("");
        assert_eq!(empty_name.name(), "offline");

        let cancelled = CancelToken::new();
        cancelled.cancel();
        assert!(matches!(
            provider.generate_with_progress(&req, &cancelled, None),
            Err(AiError::Cancelled { .. })
        ));
    }

    #[test]
    fn byo_key_config_rejects_empty_and_whitespace() {
        let none = ByoKeyConfig::new("openai", None);
        assert!(!none.is_configured());
        assert_eq!(
            none.require_key(),
            Err(AiError::ProviderUnconfigured { provider: "openai".into() })
        );

        let ws = ByoKeyConfig::new("openai", Some("   \t ".into()));
        assert!(!ws.is_configured());

        let valid = ByoKeyConfig::new("openai", Some("sk-test-123".into()));
        assert!(valid.is_configured());
        assert_eq!(valid.require_key().unwrap(), "sk-test-123");
    }
}
