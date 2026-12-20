//! Optional ML/CV runtime adapters and explicit degradation paths
//! (#28, #51, #69, #84, #90–#92).
//!
//! Zero mandatory C/FFI/network dependencies: every adapter probes local model
//! weights via [`ModelManifest`] and host runtime availability via [`ProbeEnv`],
//! degrading gracefully with typed [`AiError::ModelNotInstalled`] or
//! [`AiError::RuntimeUnavailable`] / [`AiError::ProviderUnconfigured`].

use crate::error::AiError;
use crate::job::{CancelToken, ProgressFn};
use crate::models::{ModelManifest, ModelStatus};
use crate::provider::{ByoKeyConfig, HttpTransport};
use crate::runtime::{ProbeEnv, RuntimeCapability, RuntimeKind};
use crate::tracker::LumaFrame;
use freecuts_core::{CaptionCue, Fps};
use serde::{Deserialize, Serialize};
use std::path::Path;

const ONNXRUNTIME_LIBS: &[&str] = &["libonnxruntime.so", "libonnxruntime.dylib", "onnxruntime.dll"];

/// Shared host probe & model directory context passed to runtime adapters.
#[derive(Clone, Copy, Debug)]
pub struct AdapterContext<'a> {
    pub env: &'a ProbeEnv,
    pub manifest: &'a ModelManifest,
    pub models_dir: &'a Path,
}

impl<'a> AdapterContext<'a> {
    pub fn new(env: &'a ProbeEnv, manifest: &'a ModelManifest, models_dir: &'a Path) -> Self {
        AdapterContext { env, manifest, models_dir }
    }
}

struct RuntimeSpec<'a> {
    adapter_id: &'a str,
    runtime_kind: RuntimeKind,
    runtime_name: &'a str,
    feature: &'a str,
    model_id: &'a str,
    fallback_msg: &'a str,
    install_hint: &'a str,
}

fn check_model_and_runtime(
    spec: RuntimeSpec<'_>,
    ctx: &AdapterContext<'_>,
    probe_fn: impl FnOnce(&ProbeEnv) -> bool,
) -> (RuntimeCapability, Result<String, AiError>) {
    let model_status = ctx.manifest.check_installed_or_dir(ctx.models_dir, spec.model_id);
    let runtime_ok = probe_fn(ctx.env);
    let model_path = match &model_status {
        ModelStatus::Installed { path } => Some(path.clone()),
        ModelStatus::Missing { .. } => None,
    };
    let available = model_path.is_some() && runtime_ok;
    let reason = match (&model_status, runtime_ok) {
        (ModelStatus::Missing { hint, .. }, _) => hint.clone(),
        (ModelStatus::Installed { .. }, false) => {
            format!("{} not detected on host", spec.runtime_name)
        }
        (ModelStatus::Installed { .. }, true) => {
            format!("{} and '{}' ready", spec.runtime_name, spec.model_id)
        }
    };
    let cap = RuntimeCapability {
        adapter_id: spec.adapter_id.to_string(),
        runtime: spec.runtime_kind,
        available,
        model_status: Some(model_status.clone()),
        fallback_available: true,
        reason: reason.clone(),
        install_hint: Some(spec.install_hint.to_string()),
    };
    let res = match model_status {
        ModelStatus::Missing { model_id, hint } => {
            Err(AiError::ModelNotInstalled { model_id, hint })
        }
        ModelStatus::Installed { path } => {
            if runtime_ok {
                Ok(path)
            } else {
                Err(AiError::RuntimeUnavailable {
                    runtime: spec.runtime_name.to_string(),
                    feature: spec.feature.to_string(),
                    reason,
                    fallback: Some(spec.fallback_msg.to_string()),
                    install_hint: spec.install_hint.to_string(),
                })
            }
        }
    };
    (cap, res)
}

// === #28: RIFE ONNX Optical Flow Adapter ===

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RetimeBackend {
    RifeOnnx { model_path: String },
    FfmpegMinterpolateFallback { reason: String },
}

#[derive(Clone, Debug)]
pub struct RifeOnnxAdapter {
    pub model_id: String,
}

impl Default for RifeOnnxAdapter {
    fn default() -> Self {
        RifeOnnxAdapter { model_id: "rife-v4.6".into() }
    }
}

impl RifeOnnxAdapter {
    pub fn new(model_id: impl Into<String>) -> Self {
        RifeOnnxAdapter { model_id: model_id.into() }
    }

    pub fn probe(
        &self,
        env: &ProbeEnv,
        manifest: &ModelManifest,
        models_dir: &Path,
    ) -> RuntimeCapability {
        self.evaluate(&AdapterContext::new(env, manifest, models_dir)).0
    }

    pub fn resolve_backend(
        &self,
        env: &ProbeEnv,
        manifest: &ModelManifest,
        models_dir: &Path,
        cancel: &CancelToken,
    ) -> Result<RetimeBackend, AiError> {
        cancel.check("rife_resolve_backend")?;
        let (_, res) = self.evaluate(&AdapterContext::new(env, manifest, models_dir));
        match res {
            Ok(model_path) => Ok(RetimeBackend::RifeOnnx { model_path }),
            Err(err) => Ok(RetimeBackend::FfmpegMinterpolateFallback {
                reason: format!(
                    "RIFE ONNX runtime/model unavailable ({err}); falling back to FFmpeg minterpolate"
                ),
            }),
        }
    }

    pub fn require_rife(
        &self,
        env: &ProbeEnv,
        manifest: &ModelManifest,
        models_dir: &Path,
        cancel: &CancelToken,
    ) -> Result<String, AiError> {
        cancel.check("require_rife")?;
        self.evaluate(&AdapterContext::new(env, manifest, models_dir)).1
    }

    fn evaluate(&self, ctx: &AdapterContext<'_>) -> (RuntimeCapability, Result<String, AiError>) {
        check_model_and_runtime(
            RuntimeSpec {
                adapter_id: "rife-onnx",
                runtime_kind: RuntimeKind::OnnxRuntime,
                runtime_name: "ONNX Runtime",
                feature: "optical-flow (#28)",
                model_id: &self.model_id,
                fallback_msg: "FFmpeg minterpolate optical flow",
                install_hint: "Install ONNX Runtime (libonnxruntime) and place RIFE ONNX weights in models/rife-v4.6",
            },
            ctx,
            |e| e.has_library("FREECUTS_ONNXRUNTIME_LIB", ONNXRUNTIME_LIBS).is_some(),
        )
    }
}

// === #69: Audio Denoise Adapters (RNNoise / DeepFilterNet2) ===

pub trait AudioDenoiseAdapter {
    fn id(&self) -> &str;
    fn probe(&self, ctx: &AdapterContext<'_>) -> RuntimeCapability;
    fn denoise(
        &self,
        samples: &[f32],
        sample_rate_hz: u32,
        ctx: &AdapterContext<'_>,
        cancel: &CancelToken,
        on_progress: Option<ProgressFn<'_>>,
    ) -> Result<Vec<f32>, AiError>;
}

#[derive(Clone, Debug, Default)]
pub struct RnnoiseAdapter;

impl RnnoiseAdapter {
    fn evaluate(&self, ctx: &AdapterContext<'_>) -> (RuntimeCapability, Result<String, AiError>) {
        check_model_and_runtime(
            RuntimeSpec {
                adapter_id: "rnnoise",
                runtime_kind: RuntimeKind::RnnoiseOrDeepFilter,
                runtime_name: "RNNoise",
                feature: "audio-denoise (#69)",
                model_id: "rnnoise",
                fallback_msg: "Use AudioChannelStrip EQ/NoiseGate/HumRemoval DSP",
                install_hint: "Install librnnoise and RNNoise model into models/rnnoise",
            },
            ctx,
            |e| {
                e.has_library(
                    "FREECUTS_RNNOISE_LIB",
                    &["librnnoise.so", "librnnoise.dylib", "rnnoise.dll"],
                )
                .is_some()
            },
        )
    }
}

impl AudioDenoiseAdapter for RnnoiseAdapter {
    fn id(&self) -> &str {
        "rnnoise"
    }

    fn probe(&self, ctx: &AdapterContext<'_>) -> RuntimeCapability {
        self.evaluate(ctx).0
    }

    fn denoise(
        &self,
        samples: &[f32],
        sample_rate_hz: u32,
        ctx: &AdapterContext<'_>,
        cancel: &CancelToken,
        _on_progress: Option<ProgressFn<'_>>,
    ) -> Result<Vec<f32>, AiError> {
        cancel.check("rnnoise_denoise")?;
        if sample_rate_hz == 0 || samples.iter().any(|s| !s.is_finite()) {
            return Err(AiError::InvalidInput {
                msg: "audio samples must be finite with sample_rate_hz > 0".into(),
            });
        }
        let (_, res) = self.evaluate(ctx);
        let _model = res?;
        Err(AiError::RuntimeUnavailable {
            runtime: "RNNoise".into(),
            feature: "audio-denoise (#69)".into(),
            reason: "RNNoise native C-ABI bridge is disabled in pure-Rust build".into(),
            fallback: Some("Use AudioChannelStrip EQ/NoiseGate/HumRemoval DSP".into()),
            install_hint: "Install librnnoise and RNNoise model into models/rnnoise".into(),
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct DeepFilterNet2Adapter;

impl DeepFilterNet2Adapter {
    fn evaluate(&self, ctx: &AdapterContext<'_>) -> (RuntimeCapability, Result<String, AiError>) {
        check_model_and_runtime(
            RuntimeSpec {
                adapter_id: "deepfilternet2",
                runtime_kind: RuntimeKind::OnnxRuntime,
                runtime_name: "ONNX Runtime (DeepFilterNet2)",
                feature: "audio-denoise (#69)",
                model_id: "deepfilternet2",
                fallback_msg: "Use AudioChannelStrip EQ/NoiseGate/HumRemoval DSP",
                install_hint: "Install ONNX Runtime and DeepFilterNet2 weights into models/deepfilternet2",
            },
            ctx,
            |e| e.has_library("FREECUTS_ONNXRUNTIME_LIB", ONNXRUNTIME_LIBS).is_some(),
        )
    }
}

impl AudioDenoiseAdapter for DeepFilterNet2Adapter {
    fn id(&self) -> &str {
        "deepfilternet2"
    }

    fn probe(&self, ctx: &AdapterContext<'_>) -> RuntimeCapability {
        self.evaluate(ctx).0
    }

    fn denoise(
        &self,
        samples: &[f32],
        sample_rate_hz: u32,
        ctx: &AdapterContext<'_>,
        cancel: &CancelToken,
        _on_progress: Option<ProgressFn<'_>>,
    ) -> Result<Vec<f32>, AiError> {
        cancel.check("deepfilternet2_denoise")?;
        if sample_rate_hz == 0 || samples.iter().any(|s| !s.is_finite()) {
            return Err(AiError::InvalidInput {
                msg: "audio samples must be finite with sample_rate_hz > 0".into(),
            });
        }
        let (_, res) = self.evaluate(ctx);
        let _model = res?;
        Err(AiError::RuntimeUnavailable {
            runtime: "ONNX Runtime (DeepFilterNet2)".into(),
            feature: "audio-denoise (#69)".into(),
            reason: "ONNX native bridge is disabled in pure-Rust build".into(),
            fallback: Some("Use AudioChannelStrip EQ/NoiseGate/HumRemoval DSP".into()),
            install_hint: "Install ONNX Runtime and DeepFilterNet2 weights".into(),
        })
    }
}

// === #84: ASR / Auto-Captions (faster-whisper) ===

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsrRequest {
    pub sample_rate_hz: u32,
    pub fps: Fps,
    pub language: Option<String>,
}

pub trait AsrAdapter {
    fn id(&self) -> &str;
    fn probe(&self, ctx: &AdapterContext<'_>) -> RuntimeCapability;
    fn transcribe(
        &self,
        samples: &[f32],
        req: &AsrRequest,
        ctx: &AdapterContext<'_>,
        cancel: &CancelToken,
        on_progress: Option<ProgressFn<'_>>,
    ) -> Result<Vec<CaptionCue>, AiError>;
}

#[derive(Clone, Debug)]
pub struct FasterWhisperAdapter {
    pub model_id: String,
}

impl Default for FasterWhisperAdapter {
    fn default() -> Self {
        FasterWhisperAdapter { model_id: "faster-whisper-small".into() }
    }
}

impl FasterWhisperAdapter {
    fn evaluate(&self, ctx: &AdapterContext<'_>) -> (RuntimeCapability, Result<String, AiError>) {
        check_model_and_runtime(
            RuntimeSpec {
                adapter_id: "faster-whisper",
                runtime_kind: RuntimeKind::FasterWhisper,
                runtime_name: "faster-whisper / CTranslate2",
                feature: "auto-captions (#84)",
                model_id: &self.model_id,
                fallback_msg: "Import SRT/VTT/ASS captions manually",
                install_hint: "Install faster-whisper / libctranslate2 and faster-whisper-small weights",
            },
            ctx,
            |e| {
                e.has_executable("FREECUTS_WHISPER_BIN", &["faster-whisper", "whisper"]).is_some()
                    || e.has_library(
                        "FREECUTS_CTRANSLATE2_LIB",
                        &["libctranslate2.so", "libctranslate2.dylib", "ctranslate2.dll"],
                    )
                    .is_some()
            },
        )
    }
}

impl AsrAdapter for FasterWhisperAdapter {
    fn id(&self) -> &str {
        "faster-whisper"
    }

    fn probe(&self, ctx: &AdapterContext<'_>) -> RuntimeCapability {
        self.evaluate(ctx).0
    }

    fn transcribe(
        &self,
        samples: &[f32],
        req: &AsrRequest,
        ctx: &AdapterContext<'_>,
        cancel: &CancelToken,
        _on_progress: Option<ProgressFn<'_>>,
    ) -> Result<Vec<CaptionCue>, AiError> {
        cancel.check("asr_transcribe")?;
        if req.sample_rate_hz == 0 || samples.iter().any(|s| !s.is_finite()) {
            return Err(AiError::InvalidInput {
                msg: "ASR requires finite samples and sample_rate_hz > 0".into(),
            });
        }
        let (_, res) = self.evaluate(ctx);
        let _model = res?;
        Err(AiError::RuntimeUnavailable {
            runtime: "faster-whisper / CTranslate2".into(),
            feature: "auto-captions (#84)".into(),
            reason: "CTranslate2/Whisper native bridge is disabled in pure-Rust build".into(),
            fallback: Some("Import SRT/VTT/ASS captions manually".into()),
            install_hint:
                "Install faster-whisper / libctranslate2 and faster-whisper-small weights".into(),
        })
    }
}

// === #51: ONNX Matting / Segmentation (SAM2 / RVM) ===

#[derive(Clone, Debug)]
pub struct MattingRequest<'a> {
    pub frames: &'a [LumaFrame],
}

pub trait MattingAdapter {
    fn id(&self) -> &str;
    fn probe(&self, ctx: &AdapterContext<'_>) -> RuntimeCapability;
    fn segment(
        &self,
        req: &MattingRequest<'_>,
        ctx: &AdapterContext<'_>,
        cancel: &CancelToken,
        on_progress: Option<ProgressFn<'_>>,
    ) -> Result<Vec<LumaFrame>, AiError>;
}

#[derive(Clone, Debug)]
pub struct OnnxMattingAdapter {
    pub model_id: String,
}

impl OnnxMattingAdapter {
    pub fn sam2_tiny() -> Self {
        OnnxMattingAdapter { model_id: "sam2-tiny".into() }
    }

    pub fn rvm_mobilenetv3() -> Self {
        OnnxMattingAdapter { model_id: "rvm-mobilenetv3".into() }
    }

    fn evaluate(&self, ctx: &AdapterContext<'_>) -> (RuntimeCapability, Result<String, AiError>) {
        check_model_and_runtime(
            RuntimeSpec {
                adapter_id: &self.model_id,
                runtime_kind: RuntimeKind::OnnxRuntime,
                runtime_name: "ONNX Runtime",
                feature: "background-removal (#51)",
                model_id: &self.model_id,
                fallback_msg: "Use ChromaKey / LumaMask / Rect/Ellipse/Freeform masks",
                install_hint: "Install ONNX Runtime (libonnxruntime) and segmentation/matting model weights",
            },
            ctx,
            |e| e.has_library("FREECUTS_ONNXRUNTIME_LIB", ONNXRUNTIME_LIBS).is_some(),
        )
    }
}

impl MattingAdapter for OnnxMattingAdapter {
    fn id(&self) -> &str {
        &self.model_id
    }

    fn probe(&self, ctx: &AdapterContext<'_>) -> RuntimeCapability {
        self.evaluate(ctx).0
    }

    fn segment(
        &self,
        req: &MattingRequest<'_>,
        ctx: &AdapterContext<'_>,
        cancel: &CancelToken,
        _on_progress: Option<ProgressFn<'_>>,
    ) -> Result<Vec<LumaFrame>, AiError> {
        cancel.check("onnx_matting")?;
        if req.frames.is_empty() {
            return Err(AiError::InvalidInput { msg: "matting requires at least 1 frame".into() });
        }
        let (_, res) = self.evaluate(ctx);
        let _model = res?;
        Err(AiError::RuntimeUnavailable {
            runtime: "ONNX Runtime".into(),
            feature: "background-removal (#51)".into(),
            reason: "ONNX native bridge is disabled in pure-Rust build".into(),
            fallback: Some("Use ChromaKey / LumaMask / Rect/Ellipse/Freeform masks".into()),
            install_hint: "Install ONNX Runtime (libonnxruntime)".into(),
        })
    }
}

// === #90 / #91: Text-to-Speech (Piper offline / Cloud BYO-key) ===

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TtsRequest {
    pub text: String,
    pub voice: String,
    pub sample_rate_hz: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TtsAudio {
    pub sample_rate_hz: u32,
    pub samples: Vec<f32>,
}

pub trait TtsAdapter {
    fn id(&self) -> &str;
    fn probe(&self, ctx: &AdapterContext<'_>) -> RuntimeCapability;
    fn synthesize(
        &self,
        req: &TtsRequest,
        ctx: &AdapterContext<'_>,
        cancel: &CancelToken,
        on_progress: Option<ProgressFn<'_>>,
    ) -> Result<TtsAudio, AiError>;
}

#[derive(Clone, Debug)]
pub struct PiperTtsAdapter {
    pub model_id: String,
}

impl Default for PiperTtsAdapter {
    fn default() -> Self {
        PiperTtsAdapter { model_id: "piper-en-amy".into() }
    }
}

impl PiperTtsAdapter {
    fn evaluate(&self, ctx: &AdapterContext<'_>) -> (RuntimeCapability, Result<String, AiError>) {
        check_model_and_runtime(
            RuntimeSpec {
                adapter_id: "piper-tts",
                runtime_kind: RuntimeKind::PiperTts,
                runtime_name: "Piper TTS",
                feature: "text-to-speech (#90)",
                model_id: &self.model_id,
                fallback_msg: "Record or import external voiceover audio",
                install_hint: "Install Piper TTS + piper-en-amy or use opt-in CloudTtsAdapter (BYO key)",
            },
            ctx,
            |e| e.has_executable("FREECUTS_PIPER_BIN", &["piper"]).is_some(),
        )
    }
}

impl TtsAdapter for PiperTtsAdapter {
    fn id(&self) -> &str {
        "piper-tts"
    }

    fn probe(&self, ctx: &AdapterContext<'_>) -> RuntimeCapability {
        self.evaluate(ctx).0
    }

    fn synthesize(
        &self,
        req: &TtsRequest,
        ctx: &AdapterContext<'_>,
        cancel: &CancelToken,
        _on_progress: Option<ProgressFn<'_>>,
    ) -> Result<TtsAudio, AiError> {
        cancel.check("piper_tts")?;
        if req.text.trim().is_empty() || req.sample_rate_hz == 0 {
            return Err(AiError::InvalidInput {
                msg: "TTS requires non-empty text and sample_rate_hz > 0".into(),
            });
        }
        let (_, res) = self.evaluate(ctx);
        let _model = res?;
        Err(AiError::RuntimeUnavailable {
            runtime: "Piper TTS".into(),
            feature: "text-to-speech (#90)".into(),
            reason: "Piper CLI execution is disabled in pure-Rust adapter".into(),
            fallback: Some("Record or import external voiceover audio".into()),
            install_hint:
                "Install Piper TTS + piper-en-amy or use opt-in CloudTtsAdapter (BYO key)".into(),
        })
    }
}

#[derive(Clone, Debug)]
pub struct CloudTtsAdapter {
    pub config: ByoKeyConfig,
    /// OpenAI-compatible speech endpoint.
    pub endpoint: String,
    pub model: String,
    pub voice: String,
    /// Host-supplied transport. Without one the adapter reports the offline path.
    pub transport: Option<std::sync::Arc<dyn HttpTransport>>,
}

impl CloudTtsAdapter {
    pub fn new(provider: impl Into<String>, api_key: Option<String>) -> Self {
        CloudTtsAdapter {
            config: ByoKeyConfig::new(provider, api_key),
            endpoint: "https://api.openai.com/v1/audio/speech".into(),
            model: "tts-1".into(),
            voice: "alloy".into(),
            transport: None,
        }
    }

    pub fn with_transport(mut self, transport: std::sync::Arc<dyn HttpTransport>) -> Self {
        self.transport = Some(transport);
        self
    }

    pub fn with_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = endpoint.into();
        self
    }
}

impl TtsAdapter for CloudTtsAdapter {
    fn id(&self) -> &str {
        "cloud-tts-byo"
    }

    fn probe(&self, _ctx: &AdapterContext<'_>) -> RuntimeCapability {
        let configured = self.config.is_configured();
        RuntimeCapability {
            adapter_id: self.id().into(),
            runtime: RuntimeKind::CloudByoKey,
            available: false,
            model_status: None,
            fallback_available: true,
            reason: if configured {
                "BYO key configured; network transport disabled in offline-first crate".into()
            } else {
                format!("provider '{}' requires a user-supplied BYO API key", self.config.provider)
            },
            install_hint: Some("Supply your own API key in settings (opt-in only)".into()),
        }
    }

    fn synthesize(
        &self,
        req: &TtsRequest,
        _ctx: &AdapterContext<'_>,
        cancel: &CancelToken,
        _on_progress: Option<ProgressFn<'_>>,
    ) -> Result<TtsAudio, AiError> {
        cancel.check("cloud_tts")?;
        if req.text.trim().is_empty() || req.sample_rate_hz == 0 {
            return Err(AiError::InvalidInput {
                msg: "TTS requires non-empty text and sample_rate_hz > 0".into(),
            });
        }
        let key = self.config.require_key()?;
        let transport = self.transport.as_ref().ok_or_else(|| AiError::RuntimeUnavailable {
            runtime: "HTTP transport".into(),
            feature: "cloud-tts (#91)".into(),
            reason: "no host HTTP transport attached".into(),
            fallback: Some("Use local PiperTtsAdapter".into()),
            install_hint: "Attach a host HTTP client adapter to invoke BYO cloud TTS".into(),
        })?;
        let body = serde_json::json!({
            "model": self.model,
            "input": req.text,
            "voice": self.voice,
            "response_format": "pcm",
        })
        .to_string();
        let response = transport.post_json(&self.endpoint, key, &body)?;
        decode_pcm_response(&response, req.sample_rate_hz)
    }
}

/// Decodes `{"audio": "<base64 pcm16le>"}` into float samples.
fn decode_pcm_response(response: &str, sample_rate_hz: u32) -> Result<TtsAudio, AiError> {
    use base64::Engine;
    let value: serde_json::Value = serde_json::from_str(response)
        .map_err(|e| AiError::InvalidInput { msg: format!("bad TTS response: {e}") })?;
    let b64 = value
        .get("audio")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AiError::InvalidInput { msg: "TTS response has no audio field".into() })?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| AiError::InvalidInput { msg: format!("bad base64 audio: {e}") })?;
    let (words, _) = bytes.as_chunks::<2>();
    let samples = words.iter().map(|c| i16::from_le_bytes(*c) as f32 / 32768.0).collect();
    Ok(TtsAudio { sample_rate_hz, samples })
}

// === #92: Caption Translation (NLLB ONNX / Cloud BYO-key) ===

#[derive(Clone, Debug)]
pub struct TranslateRequest<'a> {
    pub cues: &'a [CaptionCue],
    pub source_lang: String,
    pub target_lang: String,
}

pub trait TranslateAdapter {
    fn id(&self) -> &str;
    fn probe(&self, ctx: &AdapterContext<'_>) -> RuntimeCapability;
    fn translate_cues(
        &self,
        req: &TranslateRequest<'_>,
        ctx: &AdapterContext<'_>,
        cancel: &CancelToken,
        on_progress: Option<ProgressFn<'_>>,
    ) -> Result<Vec<CaptionCue>, AiError>;
}

#[derive(Clone, Debug)]
pub struct NllbOnnxTranslateAdapter {
    pub model_id: String,
}

impl Default for NllbOnnxTranslateAdapter {
    fn default() -> Self {
        NllbOnnxTranslateAdapter { model_id: "nllb-200-distilled-600m".into() }
    }
}

impl NllbOnnxTranslateAdapter {
    fn evaluate(&self, ctx: &AdapterContext<'_>) -> (RuntimeCapability, Result<String, AiError>) {
        check_model_and_runtime(
            RuntimeSpec {
                adapter_id: "nllb-onnx",
                runtime_kind: RuntimeKind::OnnxRuntime,
                runtime_name: "ONNX Runtime",
                feature: "caption-translation (#92)",
                model_id: &self.model_id,
                fallback_msg: "Edit bilingual secondary_text directly or import dual-language captions",
                install_hint: "Install ONNX Runtime and nllb-200-distilled-600m weights",
            },
            ctx,
            |e| e.has_library("FREECUTS_ONNXRUNTIME_LIB", ONNXRUNTIME_LIBS).is_some(),
        )
    }
}

impl TranslateAdapter for NllbOnnxTranslateAdapter {
    fn id(&self) -> &str {
        "nllb-onnx"
    }

    fn probe(&self, ctx: &AdapterContext<'_>) -> RuntimeCapability {
        self.evaluate(ctx).0
    }

    fn translate_cues(
        &self,
        req: &TranslateRequest<'_>,
        ctx: &AdapterContext<'_>,
        cancel: &CancelToken,
        _on_progress: Option<ProgressFn<'_>>,
    ) -> Result<Vec<CaptionCue>, AiError> {
        cancel.check("nllb_translate")?;
        if req.source_lang.trim().is_empty() || req.target_lang.trim().is_empty() {
            return Err(AiError::InvalidInput {
                msg: "source_lang and target_lang must be non-empty".into(),
            });
        }
        let (_, res) = self.evaluate(ctx);
        let _model = res?;
        Err(AiError::RuntimeUnavailable {
            runtime: "ONNX Runtime".into(),
            feature: "caption-translation (#92)".into(),
            reason: "ONNX native bridge is disabled in pure-Rust build".into(),
            fallback: Some(
                "Edit bilingual secondary_text directly or import dual-language captions".into(),
            ),
            install_hint: "Install ONNX Runtime and nllb-200-distilled-600m weights".into(),
        })
    }
}

#[derive(Clone, Debug)]
pub struct CloudTranslateAdapter {
    pub config: ByoKeyConfig,
    /// OpenAI-compatible chat completions endpoint.
    pub endpoint: String,
    pub model: String,
    pub transport: Option<std::sync::Arc<dyn HttpTransport>>,
}

impl CloudTranslateAdapter {
    pub fn new(provider: impl Into<String>, api_key: Option<String>) -> Self {
        CloudTranslateAdapter {
            config: ByoKeyConfig::new(provider, api_key),
            endpoint: "https://api.openai.com/v1/chat/completions".into(),
            model: "gpt-4o-mini".into(),
            transport: None,
        }
    }

    pub fn with_transport(mut self, transport: std::sync::Arc<dyn HttpTransport>) -> Self {
        self.transport = Some(transport);
        self
    }
}

impl TranslateAdapter for CloudTranslateAdapter {
    fn id(&self) -> &str {
        "cloud-translate-byo"
    }

    fn probe(&self, _ctx: &AdapterContext<'_>) -> RuntimeCapability {
        let configured = self.config.is_configured();
        RuntimeCapability {
            adapter_id: self.id().into(),
            runtime: RuntimeKind::CloudByoKey,
            available: false,
            model_status: None,
            fallback_available: true,
            reason: if configured {
                "BYO key configured; network transport disabled in offline-first crate".into()
            } else {
                format!("provider '{}' requires a user-supplied BYO API key", self.config.provider)
            },
            install_hint: Some("Supply your own API key in settings (opt-in only)".into()),
        }
    }

    fn translate_cues(
        &self,
        req: &TranslateRequest<'_>,
        _ctx: &AdapterContext<'_>,
        cancel: &CancelToken,
        _on_progress: Option<ProgressFn<'_>>,
    ) -> Result<Vec<CaptionCue>, AiError> {
        cancel.check("cloud_translate")?;
        if req.source_lang.trim().is_empty() || req.target_lang.trim().is_empty() {
            return Err(AiError::InvalidInput {
                msg: "source_lang and target_lang must be non-empty".into(),
            });
        }
        let key = self.config.require_key()?;
        let transport = self.transport.as_ref().ok_or_else(|| AiError::RuntimeUnavailable {
            runtime: "HTTP transport".into(),
            feature: "caption-translation (#92)".into(),
            reason: "no host HTTP transport attached".into(),
            fallback: Some(
                "Edit bilingual secondary_text directly or import dual-language captions".into(),
            ),
            install_hint: "Attach a host HTTP client adapter to invoke BYO cloud translation"
                .into(),
        })?;
        if req.cues.is_empty() {
            return Ok(Vec::new());
        }
        let numbered: String = req
            .cues
            .iter()
            .enumerate()
            .map(|(i, c)| format!("{}. {}", i + 1, c.text))
            .collect::<Vec<_>>()
            .join("\n");
        let body = serde_json::json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": format!(
                    "Translate subtitle lines from {} to {}. Reply with exactly one line per input line, no numbering.",
                    req.source_lang, req.target_lang
                )},
                {"role": "user", "content": numbered},
            ],
        })
        .to_string();
        let response = transport.post_json(&self.endpoint, key, &body)?;
        let content = parse_chat_content(&response)?;
        let lines: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();
        // Every cue keeps its exact timing; untranslated ones keep their text
        // rather than being dropped.
        Ok(req
            .cues
            .iter()
            .enumerate()
            .map(|(i, cue)| {
                let mut out = cue.clone();
                if let Some(line) = lines.get(i) {
                    let line = line.trim();
                    if line != cue.text {
                        out.secondary_text = Some(cue.text.clone());
                    }
                    out.text = line.to_string();
                }
                out
            })
            .collect())
    }
}

/// Extracts `choices[0].message.content` from a chat completions response.
fn parse_chat_content(response: &str) -> Result<String, AiError> {
    let value: serde_json::Value = serde_json::from_str(response)
        .map_err(|e| AiError::InvalidInput { msg: format!("bad chat response: {e}") })?;
    value
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .map(str::to_string)
        .ok_or_else(|| AiError::InvalidInput {
            msg: "chat response has no choices[0].message.content".into(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use freecuts_core::Frame;

    fn repo_manifest() -> ModelManifest {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/manifest.json");
        ModelManifest::load(&path).unwrap()
    }

    fn write_dummy_model(models_dir: &Path, id: &str) {
        let d = models_dir.join(id);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("model.bin"), b"dummy-weights").unwrap();
    }

    #[test]
    fn rife_adapter_resolves_fallback_and_detects_installed_runtime() {
        let manifest = repo_manifest();
        let empty_env = ProbeEnv::default();
        let root = std::env::temp_dir().join(format!("freecuts_rife_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let models_dir = root.join("models");
        let lib_dir = root.join("lib");
        std::fs::create_dir_all(&models_dir).unwrap();
        std::fs::create_dir_all(&lib_dir).unwrap();

        let rife = RifeOnnxAdapter::default();
        let cancel = CancelToken::new();

        // Missing model -> fallback + require_rife returns ModelNotInstalled.
        let backend = rife.resolve_backend(&empty_env, &manifest, &models_dir, &cancel).unwrap();
        assert!(matches!(backend, RetimeBackend::FfmpegMinterpolateFallback { .. }));
        assert!(matches!(
            rife.require_rife(&empty_env, &manifest, &models_dir, &cancel),
            Err(AiError::ModelNotInstalled { .. })
        ));

        // Installed model + missing ONNX Runtime -> RuntimeUnavailable.
        write_dummy_model(&models_dir, "rife-v4.6");
        assert!(matches!(
            rife.require_rife(&empty_env, &manifest, &models_dir, &cancel),
            Err(AiError::RuntimeUnavailable { .. })
        ));

        // Installed model + fake libonnxruntime.so -> RetimeBackend::RifeOnnx.
        std::fs::write(lib_dir.join("libonnxruntime.so"), b"fake-onnx").unwrap();
        let env = ProbeEnv { lib_dirs: vec![lib_dir], ..Default::default() };
        let backend = rife.resolve_backend(&env, &manifest, &models_dir, &cancel).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        assert!(matches!(backend, RetimeBackend::RifeOnnx { .. }));
    }

    #[test]
    fn all_ml_adapters_report_missing_model_then_runtime_unavailable() {
        let manifest = repo_manifest();
        let env = ProbeEnv::default();
        let root = std::env::temp_dir().join(format!("freecuts_adapters_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let ctx = AdapterContext::new(&env, &manifest, &root);
        let cancel = CancelToken::new();

        let rnnoise = RnnoiseAdapter;
        assert!(matches!(
            rnnoise.denoise(&[0.0, 0.1], 48_000, &ctx, &cancel, None),
            Err(AiError::ModelNotInstalled { .. })
        ));
        write_dummy_model(&root, "rnnoise");
        let err = rnnoise.denoise(&[0.0, 0.1], 48_000, &ctx, &cancel, None).unwrap_err();
        assert!(matches!(err, AiError::RuntimeUnavailable { fallback: Some(_), .. }));

        let df2 = DeepFilterNet2Adapter;
        assert!(matches!(
            df2.denoise(&[0.0], 48_000, &ctx, &cancel, None),
            Err(AiError::ModelNotInstalled { .. })
        ));
        write_dummy_model(&root, "deepfilternet2");
        assert!(matches!(
            df2.denoise(&[0.0], 48_000, &ctx, &cancel, None),
            Err(AiError::RuntimeUnavailable { .. })
        ));

        let whisper = FasterWhisperAdapter::default();
        let asr_req = AsrRequest { sample_rate_hz: 16_000, fps: Fps::FPS_30, language: None };
        assert!(matches!(
            whisper.transcribe(&[0.0], &asr_req, &ctx, &cancel, None),
            Err(AiError::ModelNotInstalled { .. })
        ));
        write_dummy_model(&root, "faster-whisper-small");
        assert!(matches!(
            whisper.transcribe(&[0.0], &asr_req, &ctx, &cancel, None),
            Err(AiError::RuntimeUnavailable { .. })
        ));

        let matting = OnnxMattingAdapter::sam2_tiny();
        let frame = LumaFrame::new(8, 8, vec![0; 64]).unwrap();
        let mat_req = MattingRequest { frames: &[frame] };
        assert!(matches!(
            matting.segment(&mat_req, &ctx, &cancel, None),
            Err(AiError::ModelNotInstalled { .. })
        ));
        write_dummy_model(&root, "sam2-tiny");
        assert!(matches!(
            matting.segment(&mat_req, &ctx, &cancel, None),
            Err(AiError::RuntimeUnavailable { .. })
        ));

        let piper = PiperTtsAdapter::default();
        let tts_req =
            TtsRequest { text: "Hello".into(), voice: "amy".into(), sample_rate_hz: 22050 };
        assert!(matches!(
            piper.synthesize(&tts_req, &ctx, &cancel, None),
            Err(AiError::ModelNotInstalled { .. })
        ));
        write_dummy_model(&root, "piper-en-amy");
        assert!(matches!(
            piper.synthesize(&tts_req, &ctx, &cancel, None),
            Err(AiError::RuntimeUnavailable { .. })
        ));

        let nllb = NllbOnnxTranslateAdapter::default();
        let cues = vec![CaptionCue {
            start: Frame(0),
            end: Frame(30),
            text: "Hello".into(),
            secondary_text: None,
            words: vec![],
        }];
        let tr_req = TranslateRequest {
            cues: &cues,
            source_lang: "eng_Latn".into(),
            target_lang: "hin_Deva".into(),
        };
        assert!(matches!(
            nllb.translate_cues(&tr_req, &ctx, &cancel, None),
            Err(AiError::ModelNotInstalled { .. })
        ));
        write_dummy_model(&root, "nllb-200-distilled-600m");
        assert!(matches!(
            nllb.translate_cues(&tr_req, &ctx, &cancel, None),
            Err(AiError::RuntimeUnavailable { .. })
        ));

        // Cloud BYO-key adapters reject missing/whitespace keys with ProviderUnconfigured.
        let cloud_tts = CloudTtsAdapter::new("elevenlabs", Some("   ".into()));
        assert!(matches!(
            cloud_tts.synthesize(&tts_req, &ctx, &cancel, None),
            Err(AiError::ProviderUnconfigured { .. })
        ));
        let cloud_tr = CloudTranslateAdapter::new("deepl", None);
        assert!(matches!(
            cloud_tr.translate_cues(&tr_req, &ctx, &cancel, None),
            Err(AiError::ProviderUnconfigured { .. })
        ));

        let _ = std::fs::remove_dir_all(&root);
    }
    // === BYO-key cloud paths (#91, #92) with an injected mock transport ===

    #[derive(Debug)]
    struct MockTransport {
        responses: std::sync::Mutex<std::collections::VecDeque<String>>,
        calls: std::sync::Mutex<Vec<(String, String, String)>>,
    }

    impl MockTransport {
        fn new(responses: Vec<String>) -> std::sync::Arc<Self> {
            std::sync::Arc::new(MockTransport {
                responses: std::sync::Mutex::new(responses.into()),
                calls: std::sync::Mutex::new(Vec::new()),
            })
        }

        fn calls(&self) -> Vec<(String, String, String)> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl HttpTransport for MockTransport {
        fn post_json(&self, url: &str, bearer: &str, body: &str) -> Result<String, AiError> {
            self.calls.lock().unwrap().push((url.into(), bearer.into(), body.into()));
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .ok_or(AiError::InvalidInput { msg: "mock: no response queued".into() })
        }
    }

    fn cloud_ctx<'a>(
        env: &'a ProbeEnv,
        manifest: &'a ModelManifest,
        root: &'a Path,
    ) -> AdapterContext<'a> {
        AdapterContext::new(env, manifest, root)
    }

    fn tts_req() -> TtsRequest {
        TtsRequest { text: "hello world".into(), voice: "alloy".into(), sample_rate_hz: 16_000 }
    }

    #[test]
    fn cloud_tts_requires_key() {
        let manifest = repo_manifest();
        let env = ProbeEnv::default();
        let root = std::env::temp_dir();
        let ctx = cloud_ctx(&env, &manifest, &root);
        let adapter = CloudTtsAdapter::new("openai", None);
        let err = adapter.synthesize(&tts_req(), &ctx, &CancelToken::new(), None).unwrap_err();
        assert!(matches!(err, AiError::ProviderUnconfigured { .. }));
    }

    #[test]
    fn cloud_tts_requires_transport() {
        let manifest = repo_manifest();
        let env = ProbeEnv::default();
        let root = std::env::temp_dir();
        let ctx = cloud_ctx(&env, &manifest, &root);
        let adapter = CloudTtsAdapter::new("openai", Some("sk-test".into()));
        let err = adapter.synthesize(&tts_req(), &ctx, &CancelToken::new(), None).unwrap_err();
        assert!(matches!(err, AiError::RuntimeUnavailable { .. }));
    }

    #[test]
    fn cloud_tts_posts_and_decodes_pcm() {
        use base64::Engine;
        let manifest = repo_manifest();
        let env = ProbeEnv::default();
        let root = std::env::temp_dir();
        let ctx = cloud_ctx(&env, &manifest, &root);

        let pcm: Vec<u8> = [0i16, 16384, -16384].iter().flat_map(|v| v.to_le_bytes()).collect();
        let b64 = base64::engine::general_purpose::STANDARD.encode(pcm);
        let transport = MockTransport::new(vec![format!("{{\"audio\": \"{b64}\"}}")]);
        let adapter = CloudTtsAdapter::new("openai", Some("sk-test".into()))
            .with_endpoint("http://localhost:9999/v1/audio/speech")
            .with_transport(transport.clone());
        let audio = adapter.synthesize(&tts_req(), &ctx, &CancelToken::new(), None).unwrap();
        assert_eq!(audio.sample_rate_hz, 16_000);
        assert_eq!(audio.samples.len(), 3);
        assert!((audio.samples[0] - 0.0).abs() < 1e-6);
        assert!((audio.samples[1] - 0.5).abs() < 1e-6);
        assert!((audio.samples[2] + 0.5).abs() < 1e-6);

        let calls = transport.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "http://localhost:9999/v1/audio/speech");
        assert_eq!(calls[0].1, "sk-test");
        assert!(calls[0].2.contains("hello world"));
        assert!(calls[0].2.contains("alloy"));
    }

    #[test]
    fn cloud_tts_respects_cancel() {
        let manifest = repo_manifest();
        let env = ProbeEnv::default();
        let root = std::env::temp_dir();
        let ctx = cloud_ctx(&env, &manifest, &root);
        let cancel = CancelToken::new();
        cancel.cancel();
        let adapter = CloudTtsAdapter::new("openai", Some("sk-test".into()))
            .with_transport(MockTransport::new(vec![]));
        let err = adapter.synthesize(&tts_req(), &ctx, &cancel, None).unwrap_err();
        assert!(matches!(err, AiError::Cancelled { .. }));
    }

    fn cue(start: i64, end: i64, text: &str) -> CaptionCue {
        CaptionCue {
            start: Frame(start),
            end: Frame(end),
            text: text.into(),
            secondary_text: None,
            words: vec![],
        }
    }

    fn translate_req(cues: &[CaptionCue]) -> TranslateRequest<'_> {
        TranslateRequest { cues, source_lang: "en".into(), target_lang: "de".into() }
    }

    #[test]
    fn cloud_translate_requires_key() {
        let manifest = repo_manifest();
        let env = ProbeEnv::default();
        let root = std::env::temp_dir();
        let ctx = cloud_ctx(&env, &manifest, &root);
        let cues = [cue(0, 10, "Hello")];
        let adapter = CloudTranslateAdapter::new("openai", None);
        let err = adapter
            .translate_cues(&translate_req(&cues), &ctx, &CancelToken::new(), None)
            .unwrap_err();
        assert!(matches!(err, AiError::ProviderUnconfigured { .. }));
    }

    #[test]
    fn cloud_translate_preserves_timing_and_bilingual_text() {
        let manifest = repo_manifest();
        let env = ProbeEnv::default();
        let root = std::env::temp_dir();
        let ctx = cloud_ctx(&env, &manifest, &root);
        let cues = [cue(0, 10, "Hello"), cue(10, 25, "World")];
        let response = serde_json::json!({
            "choices": [{"message": {"content": "Hallo\nWelt"}}]
        })
        .to_string();
        let transport = MockTransport::new(vec![response]);
        let adapter = CloudTranslateAdapter::new("openai", Some("sk-test".into()))
            .with_transport(transport.clone());
        let out =
            adapter.translate_cues(&translate_req(&cues), &ctx, &CancelToken::new(), None).unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].text, "Hallo");
        assert_eq!(out[1].text, "Welt");
        assert_eq!(out[0].start, Frame(0));
        assert_eq!(out[0].end, Frame(10));
        assert_eq!(out[1].start, Frame(10));
        assert_eq!(out[1].end, Frame(25));
        assert_eq!(out[0].secondary_text.as_deref(), Some("Hello"));
        assert_eq!(out[1].secondary_text.as_deref(), Some("World"));
        assert_eq!(transport.calls().len(), 1);
    }
}
