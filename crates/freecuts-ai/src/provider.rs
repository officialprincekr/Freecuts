//! Pluggable BYO-key AI generation provider trait (#126).
//! Never performs network calls unless the user supplies their own key/adapter.

use crate::error::AiError;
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

pub trait ProviderAdapter {
    fn name(&self) -> &str;
    fn is_configured(&self) -> bool;
    fn generate(&self, req: &GenerateRequest) -> Result<GenerateResult, AiError>;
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
    }
}
