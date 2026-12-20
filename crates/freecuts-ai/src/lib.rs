//! freecuts-ai — offline-first model manager, cancel/progress runner,
//! deterministic local analysis ops, and BYO-key provider adapters.
//!
//! Zero network calls by default, zero GPU/CUDA/ONNX runtime required to build.

pub mod error;
pub mod job;
pub mod models;
pub mod ops;
pub mod provider;

pub use error::AiError;
pub use job::{CancelToken, Progress, ProgressFn};
pub use models::{ModelEntry, ModelManifest, ModelStatus};
pub use ops::{
    ColorMatchParams, ColorStats, CropRect, Highlight, compute_color_match, detect_beats,
    detect_scene_cuts, detect_silence, extract_highlights, track_subject_crop,
};
pub use provider::{GenerateRequest, GenerateResult, OfflineProvider, ProviderAdapter};
