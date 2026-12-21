//! freecuts-ai — offline-first model manager, cancel/progress runner,
//! deterministic local analysis ops, runtime adapters, pure-Rust tracker fallback,
//! and BYO-key provider adapters.
//!
//! Zero network calls by default, zero GPU/CUDA/ONNX runtime required to build.

pub mod adapters;
mod cli_bridge;
pub mod error;
pub mod job;
pub mod matting;
pub mod models;
#[cfg(feature = "onnx")]
pub mod nllb;
#[cfg(feature = "onnx")]
pub mod onnx;
pub mod ops;
pub mod provider;
pub mod runtime;
pub mod tracker;

pub use adapters::{
    AdapterContext, AsrAdapter, AsrRequest, AudioDenoiseAdapter, CloudTranslateAdapter,
    CloudTtsAdapter, DeepFilterNet2Adapter, FasterWhisperAdapter, MattingAdapter, MattingRequest,
    NllbOnnxTranslateAdapter, OnnxMattingAdapter, PiperTtsAdapter, RetimeBackend, RifeOnnxAdapter,
    RnnoiseAdapter, TranslateAdapter, TranslateRequest, TtsAdapter, TtsAudio, TtsRequest,
};
pub use error::AiError;
pub use job::{CancelToken, Progress, ProgressFn};
pub use models::{ModelEntry, ModelManifest, ModelStatus};
pub use ops::{
    ColorMatchParams, ColorStats, CropRect, Highlight, compute_color_match, detect_beats,
    detect_scene_cuts, detect_silence, extract_highlights, track_subject_crop,
};
pub use provider::{
    ByoKeyConfig, GenerateRequest, GenerateResult, OfflineProvider, ProviderAdapter,
};
pub use runtime::{ProbeEnv, RuntimeCapability, RuntimeKind};
pub use tracker::{
    LumaFrame, MatchMetric, OpenCvAlgorithm, OpenCvTrackerAdapter, PureRustTemplateTracker,
    TrackBbox, TrackConfig, TrackPoint, TrackResult, TrackerAdapter, TrackerAlgorithm,
    track_with_fallback,
};
