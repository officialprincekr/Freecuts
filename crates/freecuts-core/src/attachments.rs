//! Pure-Rust clip/track attachment descriptors and undoable attachment
//! commands (#1, #14, #25–#29, #35, #36, #38–#50, #52–#80).
//!
//! Zero UI, zero FFmpeg, zero OpenCV/ONNX. Every command validates before
//! mutating, requires an unlocked track, captures `prev` on `apply`, and
//! restores `prev` on `undo`.

use crate::audio::AudioChannelStrip;
use crate::color::ColorGrade;
use crate::command::Command;
use crate::compositing::{
    BackgroundRemovalState, BlendMode, ChromaKey, CompositeState, Mask, MaskStroke,
    PerFrameMaskEdit,
};
use crate::editing::require_unlocked;
use crate::error::DomainError;
use crate::model::{ClipId, Timeline, TrackId};
use crate::text::RichText;
use crate::time::Frame;
use crate::viewport::{AdjustmentLayer, SpeedRamp};
use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

fn default_optical_flow_quality() -> u8 {
    75
}

fn default_stab_smoothing() -> u16 {
    15
}

fn default_stab_shakiness() -> u8 {
    5
}

fn default_stab_accuracy() -> u8 {
    15
}

fn default_stab_max_zoom_pct() -> f32 {
    15.0
}

// === Optical Flow (#28) ===

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OpticalFlowMode {
    #[default]
    Disabled,
    Blend,
    Minterpolate,
    RifeOnnx,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpticalFlowConfig {
    pub mode: OpticalFlowMode,
    /// Quality preset in `1..=100`.
    #[serde(default = "default_optical_flow_quality")]
    pub quality: u8,
    /// Optional ONNX model identifier when `mode == RifeOnnx`.
    #[serde(default)]
    pub model_id: Option<String>,
    /// Explicit degradation policy when RIFE/ONNX is unavailable.
    #[serde(default = "default_true")]
    pub fallback_to_blend: bool,
}

impl Default for OpticalFlowConfig {
    fn default() -> Self {
        OpticalFlowConfig {
            mode: OpticalFlowMode::Disabled,
            quality: default_optical_flow_quality(),
            model_id: None,
            fallback_to_blend: true,
        }
    }
}

impl OpticalFlowConfig {
    pub fn validate(&self) -> Result<(), DomainError> {
        if !(1..=100).contains(&self.quality) {
            return Err(DomainError::OutOfBounds {
                msg: "optical flow quality must be in 1..=100".into(),
            });
        }
        if let Some(m) = &self.model_id
            && m.trim().is_empty()
        {
            return Err(DomainError::OutOfBounds {
                msg: "optical flow model_id cannot be empty".into(),
            });
        }
        Ok(())
    }
}

// === Audio Time-Stretch (#29) ===

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudioStretchBackend {
    /// Prefer Rubberband if compiled/available in FFmpeg, degrade to Atempo.
    #[default]
    Auto,
    Rubberband,
    Atempo,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioStretchConfig {
    #[serde(default = "default_true")]
    pub preserve_pitch: bool,
    #[serde(default)]
    pub backend: AudioStretchBackend,
    /// Additional pitch shift in semitones in `[-24.0, 24.0]`.
    #[serde(default)]
    pub pitch_semitones: f32,
    #[serde(default = "default_true")]
    pub preserve_formants: bool,
}

impl Default for AudioStretchConfig {
    fn default() -> Self {
        AudioStretchConfig {
            preserve_pitch: true,
            backend: AudioStretchBackend::Auto,
            pitch_semitones: 0.0,
            preserve_formants: true,
        }
    }
}

impl AudioStretchConfig {
    pub fn validate(&self) -> Result<(), DomainError> {
        if !self.pitch_semitones.is_finite() || !(-24.0..=24.0).contains(&self.pitch_semitones) {
            return Err(DomainError::OutOfBounds {
                msg: "audio stretch pitch_semitones must be finite in -24.0..=24.0".into(),
            });
        }
        Ok(())
    }
}

// === Stabilization (#36) ===

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StabilizationMode {
    #[default]
    Disabled,
    Balanced,
    Full,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StabilizationCrop {
    /// Auto-zoom/keep so black borders are never clipped/shown.
    #[default]
    NoClipping,
    BlackBorders,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StabilizationConfig {
    pub mode: StabilizationMode,
    /// Smoothing window in frames (`1..=120`).
    #[serde(default = "default_stab_smoothing")]
    pub smoothing: u16,
    /// Detect shakiness `1..=10` (`vidstabdetect`).
    #[serde(default = "default_stab_shakiness")]
    pub shakiness: u8,
    /// Detect accuracy `1..=15` (`vidstabdetect`).
    #[serde(default = "default_stab_accuracy")]
    pub accuracy: u8,
    #[serde(default)]
    pub crop: StabilizationCrop,
    /// Max auto-zoom percentage when `crop == NoClipping` (`0.0..=50.0`).
    #[serde(default = "default_stab_max_zoom_pct")]
    pub max_zoom_pct: f32,
    /// Optional cached `.trf` vector file from pass 1 (`vidstabdetect`).
    #[serde(default)]
    pub transforms_path: Option<String>,
}

impl Default for StabilizationConfig {
    fn default() -> Self {
        StabilizationConfig {
            mode: StabilizationMode::Disabled,
            smoothing: default_stab_smoothing(),
            shakiness: default_stab_shakiness(),
            accuracy: default_stab_accuracy(),
            crop: StabilizationCrop::NoClipping,
            max_zoom_pct: default_stab_max_zoom_pct(),
            transforms_path: None,
        }
    }
}

impl StabilizationConfig {
    pub fn balanced() -> Self {
        StabilizationConfig {
            mode: StabilizationMode::Balanced,
            smoothing: 15,
            shakiness: 5,
            accuracy: 15,
            crop: StabilizationCrop::NoClipping,
            max_zoom_pct: 15.0,
            transforms_path: None,
        }
    }

    pub fn full() -> Self {
        StabilizationConfig {
            mode: StabilizationMode::Full,
            smoothing: 35,
            shakiness: 8,
            accuracy: 15,
            crop: StabilizationCrop::NoClipping,
            max_zoom_pct: 25.0,
            transforms_path: None,
        }
    }

    pub fn validate(&self) -> Result<(), DomainError> {
        if !(1..=120).contains(&self.smoothing) {
            return Err(DomainError::OutOfBounds {
                msg: "stabilization smoothing must be in 1..=120".into(),
            });
        }
        if !(1..=10).contains(&self.shakiness) {
            return Err(DomainError::OutOfBounds {
                msg: "stabilization shakiness must be in 1..=10".into(),
            });
        }
        if !(1..=15).contains(&self.accuracy) {
            return Err(DomainError::OutOfBounds {
                msg: "stabilization accuracy must be in 1..=15".into(),
            });
        }
        if !self.max_zoom_pct.is_finite() || !(0.0..=50.0).contains(&self.max_zoom_pct) {
            return Err(DomainError::OutOfBounds {
                msg: "stabilization max_zoom_pct must be finite in 0.0..=50.0".into(),
            });
        }
        if let Some(p) = &self.transforms_path
            && p.trim().is_empty()
        {
            return Err(DomainError::OutOfBounds {
                msg: "stabilization transforms_path cannot be empty".into(),
            });
        }
        Ok(())
    }
}

// === Motion Tracking Attachment (#35) ===

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MotionTrackerKind {
    #[default]
    Csrt,
    Kcf,
    NccFallback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MotionTrackTarget {
    /// Drives clip transform / overlay attachment (text, sticker, clip).
    Clip,
    /// Drives `Mask { tracked_target_id: Some(target_id), .. }` (#48).
    Mask { target_id: u64 },
}

/// Tracked normalized `[0.0, 1.0]` bounding box at an integer `Frame`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackedBbox {
    pub frame: Frame,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub confidence: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotionTrackAttachment {
    pub target_id: u64,
    #[serde(default)]
    pub tracker: MotionTrackerKind,
    pub target: MotionTrackTarget,
    /// Sorted strictly ascending by `frame`.
    pub keyframes: Vec<TrackedBbox>,
    #[serde(default = "default_true")]
    pub attach_position: bool,
    #[serde(default)]
    pub attach_scale: bool,
    #[serde(default)]
    pub attach_rotation: bool,
}

impl MotionTrackAttachment {
    /// Interpolated tracked bbox at `frame`: linear between keyframes,
    /// clamped before the first and after the last. `None` with no keyframes.
    ///
    /// This is what drives a tracking-driven mask or a tracked-attach
    /// position/scale: the mask rect at a frame is just this bbox.
    pub fn bbox_at(&self, frame: Frame) -> Option<TrackedBbox> {
        let first = self.keyframes.first()?;
        if frame <= first.frame {
            return Some(*first);
        }
        let last = self.keyframes.last()?;
        if frame >= last.frame {
            return Some(*last);
        }
        let i = self.keyframes.partition_point(|k| k.frame <= frame) - 1;
        let a = &self.keyframes[i];
        let b = &self.keyframes[i + 1];
        let span = (b.frame - a.frame).as_i64() as f32;
        let t = ((frame - a.frame).as_i64() as f32 / span).clamp(0.0, 1.0);
        let lerp = |x: f32, y: f32| x + (y - x) * t;
        Some(TrackedBbox {
            frame,
            x: lerp(a.x, b.x),
            y: lerp(a.y, b.y),
            width: lerp(a.width, b.width),
            height: lerp(a.height, b.height),
            confidence: lerp(a.confidence, b.confidence),
        })
    }

    pub fn validate(&self) -> Result<(), DomainError> {
        if self.keyframes.is_empty() {
            return Err(DomainError::OutOfBounds {
                msg: "motion track attachment requires at least one keyframe".into(),
            });
        }
        let mut prev: Option<Frame> = None;
        for kf in &self.keyframes {
            if kf.frame.as_i64() < 0 {
                return Err(DomainError::OutOfBounds {
                    msg: "motion track keyframe frame must be non-negative".into(),
                });
            }
            if let Some(p) = prev
                && kf.frame <= p
            {
                return Err(DomainError::InvalidTime {
                    msg: "motion track keyframes must be strictly ordered by frame".into(),
                });
            }
            prev = Some(kf.frame);
            if !kf.x.is_finite()
                || !kf.y.is_finite()
                || !kf.width.is_finite()
                || !kf.height.is_finite()
                || kf.width <= 0.0
                || kf.height <= 0.0
            {
                return Err(DomainError::OutOfBounds {
                    msg: "motion track bbox requires finite coords and positive size".into(),
                });
            }
            if !kf.confidence.is_finite() || !(0.0..=1.0).contains(&kf.confidence) {
                return Err(DomainError::OutOfBounds {
                    msg: "motion track confidence must be finite in 0.0..=1.0".into(),
                });
            }
        }
        Ok(())
    }
}

// === Undoable Attachment & Track Commands ===

#[derive(Debug)]
pub struct SetClipMediaPathCmd {
    track: TrackId,
    clip: ClipId,
    media_path: Option<String>,
    prev: Option<Option<String>>,
}

impl SetClipMediaPathCmd {
    pub fn new(track: TrackId, clip: ClipId, media_path: Option<String>) -> Self {
        SetClipMediaPathCmd { track, clip, media_path, prev: None }
    }
}

impl Command for SetClipMediaPathCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if let Some(p) = &self.media_path
            && p.trim().is_empty()
        {
            return Err(DomainError::OutOfBounds { msg: "media_path cannot be empty".into() });
        }
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.media_path.clone());
        clip.media_path = self.media_path.clone();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "media_path undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.media_path = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip media path"
    }
}

fn validate_alpha_matte_ref(
    tl: &Timeline,
    clip: ClipId,
    alpha_matte_clip: Option<u64>,
) -> Result<(), DomainError> {
    if let Some(matte_id) = alpha_matte_clip {
        if matte_id == clip.0 {
            return Err(DomainError::InvalidTime {
                msg: "clip cannot reference itself as alpha matte".into(),
            });
        }
        if tl.find_clip(ClipId(matte_id)).is_none() {
            return Err(DomainError::ClipNotFound { clip: ClipId(matte_id) });
        }
    }
    Ok(())
}

#[derive(Debug)]
pub struct SetClipCompositeCmd {
    track: TrackId,
    clip: ClipId,
    composite: CompositeState,
    prev: Option<CompositeState>,
}

impl SetClipCompositeCmd {
    pub fn new(track: TrackId, clip: ClipId, composite: CompositeState) -> Self {
        SetClipCompositeCmd { track, clip, composite, prev: None }
    }
}

impl Command for SetClipCompositeCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        self.composite.validate()?;
        validate_alpha_matte_ref(tl, self.clip, self.composite.alpha_matte_clip)?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.composite.clone());
        clip.composite = self.composite.clone();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "composite undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.composite = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip composite"
    }
}

#[derive(Debug)]
pub struct SetClipBlendModeCmd {
    track: TrackId,
    clip: ClipId,
    blend_mode: BlendMode,
    prev: Option<BlendMode>,
}

impl SetClipBlendModeCmd {
    pub fn new(track: TrackId, clip: ClipId, blend_mode: BlendMode) -> Self {
        SetClipBlendModeCmd { track, clip, blend_mode, prev: None }
    }
}

impl Command for SetClipBlendModeCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.composite.blend_mode);
        clip.composite.blend_mode = self.blend_mode;
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "blend_mode undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.composite.blend_mode = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip blend mode"
    }
}

#[derive(Debug)]
pub struct SetClipOpacityCmd {
    track: TrackId,
    clip: ClipId,
    opacity: f32,
    prev: Option<f32>,
}

impl SetClipOpacityCmd {
    pub fn new(track: TrackId, clip: ClipId, opacity: f32) -> Self {
        SetClipOpacityCmd { track, clip, opacity, prev: None }
    }
}

impl Command for SetClipOpacityCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if !self.opacity.is_finite() || !(0.0..=1.0).contains(&self.opacity) {
            return Err(DomainError::OutOfBounds { msg: "opacity must be in 0.0..=1.0".into() });
        }
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.composite.opacity);
        clip.composite.opacity = self.opacity;
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "opacity undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.composite.opacity = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip opacity"
    }
}

#[derive(Debug)]
pub struct SetClipAlphaMatteCmd {
    track: TrackId,
    clip: ClipId,
    alpha_matte_clip: Option<u64>,
    prev: Option<Option<u64>>,
}

impl SetClipAlphaMatteCmd {
    pub fn new(track: TrackId, clip: ClipId, alpha_matte_clip: Option<u64>) -> Self {
        SetClipAlphaMatteCmd { track, clip, alpha_matte_clip, prev: None }
    }
}

impl Command for SetClipAlphaMatteCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        validate_alpha_matte_ref(tl, self.clip, self.alpha_matte_clip)?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.composite.alpha_matte_clip);
        clip.composite.alpha_matte_clip = self.alpha_matte_clip;
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "alpha_matte undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.composite.alpha_matte_clip = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip alpha matte"
    }
}

#[derive(Debug)]
pub struct SetClipMasksCmd {
    track: TrackId,
    clip: ClipId,
    masks: Vec<Mask>,
    prev: Option<Vec<Mask>>,
}

impl SetClipMasksCmd {
    pub fn new(track: TrackId, clip: ClipId, masks: Vec<Mask>) -> Self {
        SetClipMasksCmd { track, clip, masks, prev: None }
    }
}

impl Command for SetClipMasksCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        for m in &self.masks {
            m.validate()?;
        }
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.composite.masks.clone());
        clip.composite.masks = self.masks.clone();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "masks undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.composite.masks = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip masks"
    }
}

#[derive(Debug)]
pub struct SetClipChromaKeyCmd {
    track: TrackId,
    clip: ClipId,
    chroma_key: ChromaKey,
    prev: Option<ChromaKey>,
}

impl SetClipChromaKeyCmd {
    pub fn new(track: TrackId, clip: ClipId, chroma_key: ChromaKey) -> Self {
        SetClipChromaKeyCmd { track, clip, chroma_key, prev: None }
    }
}

impl Command for SetClipChromaKeyCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        self.chroma_key.validate()?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.composite.chroma_key);
        clip.composite.chroma_key = self.chroma_key;
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "chroma_key undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.composite.chroma_key = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip chroma key"
    }
}

#[derive(Debug)]
pub struct SetClipBackgroundRemovalCmd {
    track: TrackId,
    clip: ClipId,
    background_removal: Option<BackgroundRemovalState>,
    prev: Option<Option<BackgroundRemovalState>>,
}

impl SetClipBackgroundRemovalCmd {
    pub fn new(
        track: TrackId,
        clip: ClipId,
        background_removal: Option<BackgroundRemovalState>,
    ) -> Self {
        SetClipBackgroundRemovalCmd { track, clip, background_removal, prev: None }
    }
}

impl Command for SetClipBackgroundRemovalCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if let Some(bg) = &self.background_removal {
            bg.validate()?;
        }
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.composite.background_removal.clone());
        clip.composite.background_removal = self.background_removal.clone();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self.prev.take().ok_or(DomainError::InvalidTime {
            msg: "background_removal undo without apply".into(),
        })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.composite.background_removal = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip background removal"
    }
}

#[derive(Debug)]
pub struct EditClipFrameMaskCmd {
    track: TrackId,
    clip: ClipId,
    frame: Frame,
    strokes: Vec<MaskStroke>,
    prev: Option<Option<BackgroundRemovalState>>,
}

impl EditClipFrameMaskCmd {
    pub fn new(track: TrackId, clip: ClipId, frame: Frame, strokes: Vec<MaskStroke>) -> Self {
        EditClipFrameMaskCmd { track, clip, frame, strokes, prev: None }
    }
}

impl Command for EditClipFrameMaskCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if self.frame.as_i64() < 0 {
            return Err(DomainError::OutOfBounds {
                msg: "frame mask edit frame must be non-negative".into(),
            });
        }
        for s in &self.strokes {
            s.validate()?;
        }
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        let prev_bg = clip.composite.background_removal.clone();
        let mut next_bg = prev_bg.clone().unwrap_or_else(|| BackgroundRemovalState {
            enabled: true,
            ..BackgroundRemovalState::default()
        });
        match next_bg.frame_edits.binary_search_by_key(&self.frame, |e| e.frame) {
            Ok(idx) => {
                if self.strokes.is_empty() {
                    next_bg.frame_edits.remove(idx);
                } else {
                    next_bg.frame_edits[idx].strokes = self.strokes.clone();
                }
            }
            Err(idx) => {
                if !self.strokes.is_empty() {
                    next_bg.frame_edits.insert(
                        idx,
                        PerFrameMaskEdit { frame: self.frame, strokes: self.strokes.clone() },
                    );
                }
            }
        }
        next_bg.validate()?;
        self.prev = Some(prev_bg);
        clip.composite.background_removal = Some(next_bg);
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "frame_mask_edit undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.composite.background_removal = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Edit clip frame mask"
    }
}

#[derive(Debug)]
pub struct SetClipColorGradeCmd {
    track: TrackId,
    clip: ClipId,
    color_grade: ColorGrade,
    prev: Option<ColorGrade>,
}

impl SetClipColorGradeCmd {
    pub fn new(track: TrackId, clip: ClipId, color_grade: ColorGrade) -> Self {
        SetClipColorGradeCmd { track, clip, color_grade, prev: None }
    }
}

impl Command for SetClipColorGradeCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        self.color_grade.validate()?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.color_grade.clone());
        clip.color_grade = self.color_grade.clone();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "color_grade undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.color_grade = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip color grade"
    }
}

#[derive(Debug)]
pub struct SetClipAudioStripCmd {
    track: TrackId,
    clip: ClipId,
    audio_strip: AudioChannelStrip,
    prev: Option<AudioChannelStrip>,
}

impl SetClipAudioStripCmd {
    pub fn new(track: TrackId, clip: ClipId, audio_strip: AudioChannelStrip) -> Self {
        SetClipAudioStripCmd { track, clip, audio_strip, prev: None }
    }
}

impl Command for SetClipAudioStripCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        self.audio_strip.validate()?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.audio_strip.clone());
        clip.audio_strip = self.audio_strip.clone();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "audio_strip undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.audio_strip = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip audio strip"
    }
}

#[derive(Debug)]
pub struct SetTrackAudioStripCmd {
    track: TrackId,
    audio_strip: AudioChannelStrip,
    prev: Option<AudioChannelStrip>,
}

impl SetTrackAudioStripCmd {
    pub fn new(track: TrackId, audio_strip: AudioChannelStrip) -> Self {
        SetTrackAudioStripCmd { track, audio_strip, prev: None }
    }
}

impl Command for SetTrackAudioStripCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        self.audio_strip.validate()?;
        require_unlocked(tl, self.track)?;
        let track = tl.require_track_mut(self.track)?;
        self.prev = Some(track.audio_strip.clone());
        track.audio_strip = self.audio_strip.clone();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self.prev.take().ok_or(DomainError::InvalidTime {
            msg: "track audio_strip undo without apply".into(),
        })?;
        require_unlocked(tl, self.track)?;
        let track = tl.require_track_mut(self.track)?;
        track.audio_strip = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set track audio strip"
    }
}

#[derive(Debug)]
pub struct SetClipRichTextCmd {
    track: TrackId,
    clip: ClipId,
    rich_text: Option<RichText>,
    prev: Option<Option<RichText>>,
}

impl SetClipRichTextCmd {
    pub fn new(track: TrackId, clip: ClipId, rich_text: Option<RichText>) -> Self {
        SetClipRichTextCmd { track, clip, rich_text, prev: None }
    }
}

impl Command for SetClipRichTextCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if let Some(rt) = &self.rich_text {
            rt.validate()?;
        }
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.rich_text.clone());
        clip.rich_text = self.rich_text.clone();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "rich_text undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.rich_text = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip rich text"
    }
}

#[derive(Debug)]
pub struct SetClipSpeedRampCmd {
    track: TrackId,
    clip: ClipId,
    speed_ramp: Option<SpeedRamp>,
    prev: Option<Option<SpeedRamp>>,
}

impl SetClipSpeedRampCmd {
    pub fn new(track: TrackId, clip: ClipId, speed_ramp: Option<SpeedRamp>) -> Self {
        SetClipSpeedRampCmd { track, clip, speed_ramp, prev: None }
    }
}

impl Command for SetClipSpeedRampCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if let Some(sr) = &self.speed_ramp {
            sr.validate()?;
        }
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.speed_ramp.clone());
        clip.speed_ramp = self.speed_ramp.clone();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "speed_ramp undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.speed_ramp = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip speed ramp"
    }
}

#[derive(Debug)]
pub struct SetClipOpticalFlowCmd {
    track: TrackId,
    clip: ClipId,
    optical_flow: Option<OpticalFlowConfig>,
    prev: Option<Option<OpticalFlowConfig>>,
}

impl SetClipOpticalFlowCmd {
    pub fn new(track: TrackId, clip: ClipId, optical_flow: Option<OpticalFlowConfig>) -> Self {
        SetClipOpticalFlowCmd { track, clip, optical_flow, prev: None }
    }
}

impl Command for SetClipOpticalFlowCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if let Some(of) = &self.optical_flow {
            of.validate()?;
        }
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.optical_flow.clone());
        clip.optical_flow = self.optical_flow.clone();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "optical_flow undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.optical_flow = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip optical flow"
    }
}

#[derive(Debug)]
pub struct SetClipAudioStretchCmd {
    track: TrackId,
    clip: ClipId,
    audio_stretch: Option<AudioStretchConfig>,
    prev: Option<Option<AudioStretchConfig>>,
}

impl SetClipAudioStretchCmd {
    pub fn new(track: TrackId, clip: ClipId, audio_stretch: Option<AudioStretchConfig>) -> Self {
        SetClipAudioStretchCmd { track, clip, audio_stretch, prev: None }
    }
}

impl Command for SetClipAudioStretchCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if let Some(cfg) = &self.audio_stretch {
            cfg.validate()?;
        }
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.audio_stretch);
        clip.audio_stretch = self.audio_stretch;
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "audio_stretch undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.audio_stretch = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip audio stretch"
    }
}

#[derive(Debug)]
pub struct SetClipStabilizationCmd {
    track: TrackId,
    clip: ClipId,
    stabilization: Option<StabilizationConfig>,
    prev: Option<Option<StabilizationConfig>>,
}

impl SetClipStabilizationCmd {
    pub fn new(track: TrackId, clip: ClipId, stabilization: Option<StabilizationConfig>) -> Self {
        SetClipStabilizationCmd { track, clip, stabilization, prev: None }
    }
}

impl Command for SetClipStabilizationCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if let Some(cfg) = &self.stabilization {
            cfg.validate()?;
        }
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.stabilization.clone());
        clip.stabilization = self.stabilization.clone();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "stabilization undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.stabilization = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip stabilization"
    }
}

#[derive(Debug)]
pub struct SetClipMotionTrackCmd {
    track: TrackId,
    clip: ClipId,
    motion_track: Option<MotionTrackAttachment>,
    prev: Option<Option<MotionTrackAttachment>>,
}

impl SetClipMotionTrackCmd {
    pub fn new(track: TrackId, clip: ClipId, motion_track: Option<MotionTrackAttachment>) -> Self {
        SetClipMotionTrackCmd { track, clip, motion_track, prev: None }
    }
}

impl Command for SetClipMotionTrackCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if let Some(mt) = &self.motion_track {
            mt.validate()?;
        }
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.motion_track.clone());
        clip.motion_track = self.motion_track.clone();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "motion_track undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.motion_track = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip motion track"
    }
}

#[derive(Debug)]
pub struct SetClipAdjustmentLayerCmd {
    track: TrackId,
    clip: ClipId,
    adjustment_layer: Option<AdjustmentLayer>,
    prev: Option<Option<AdjustmentLayer>>,
}

impl SetClipAdjustmentLayerCmd {
    pub fn new(track: TrackId, clip: ClipId, adjustment_layer: Option<AdjustmentLayer>) -> Self {
        SetClipAdjustmentLayerCmd { track, clip, adjustment_layer, prev: None }
    }
}

impl Command for SetClipAdjustmentLayerCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if let Some(al) = &self.adjustment_layer {
            al.validate()?;
        }
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.adjustment_layer.clone());
        clip.adjustment_layer = self.adjustment_layer.clone();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self.prev.take().ok_or(DomainError::InvalidTime {
            msg: "adjustment_layer undo without apply".into(),
        })?;
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.adjustment_layer = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set clip adjustment layer"
    }
}

#[derive(Debug)]
pub struct SetTrackMuteCmd {
    track: TrackId,
    muted: bool,
    prev: Option<bool>,
}

impl SetTrackMuteCmd {
    pub fn new(track: TrackId, muted: bool) -> Self {
        SetTrackMuteCmd { track, muted, prev: None }
    }
}

impl Command for SetTrackMuteCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        let t = tl.require_track_mut(self.track)?;
        self.prev = Some(t.muted);
        t.muted = self.muted;
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "track mute undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let t = tl.require_track_mut(self.track)?;
        t.muted = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set track mute"
    }
}

#[derive(Debug)]
pub struct SetTrackHiddenCmd {
    track: TrackId,
    hidden: bool,
    prev: Option<bool>,
}

impl SetTrackHiddenCmd {
    pub fn new(track: TrackId, hidden: bool) -> Self {
        SetTrackHiddenCmd { track, hidden, prev: None }
    }
}

impl Command for SetTrackHiddenCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        let t = tl.require_track_mut(self.track)?;
        self.prev = Some(t.hidden);
        t.hidden = self.hidden;
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "track hidden undo without apply".into() })?;
        require_unlocked(tl, self.track)?;
        let t = tl.require_track_mut(self.track)?;
        t.hidden = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set track hidden"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::History;
    use crate::commands::InsertClipCmd;
    use crate::compositing::MaskShape;
    use crate::model::TrackKind;
    use crate::project::Project;
    use crate::time::Fps;
    use crate::viewport::{SpeedRampCurve, SpeedRampPoint};

    fn setup_clip() -> (Timeline, TrackId, ClipId, History) {
        let mut tl = Timeline::new(Fps::FPS_30);
        let track = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(60))), &mut tl).unwrap();
        let clip = tl.track(track).unwrap().clips[0].id;
        (tl, track, clip, h)
    }

    #[test]
    fn attachment_types_validate_boundaries() {
        assert_eq!(OpticalFlowConfig::default().validate(), Ok(()));
        assert!(
            OpticalFlowConfig {
                mode: OpticalFlowMode::RifeOnnx,
                quality: 0,
                model_id: None,
                fallback_to_blend: true,
            }
            .validate()
            .is_err()
        );

        assert_eq!(AudioStretchConfig::default().validate(), Ok(()));
        assert!(
            AudioStretchConfig {
                preserve_pitch: true,
                backend: AudioStretchBackend::Rubberband,
                pitch_semitones: 25.0,
                preserve_formants: true,
            }
            .validate()
            .is_err()
        );

        assert_eq!(StabilizationConfig::balanced().validate(), Ok(()));
        assert_eq!(StabilizationConfig::full().validate(), Ok(()));
        let mut bad_stab = StabilizationConfig::balanced();
        bad_stab.max_zoom_pct = 55.0;
        assert!(bad_stab.validate().is_err());

        let mt = MotionTrackAttachment {
            target_id: 1,
            tracker: MotionTrackerKind::NccFallback,
            target: MotionTrackTarget::Clip,
            keyframes: vec![TrackedBbox {
                frame: Frame(0),
                x: 0.1,
                y: 0.2,
                width: 0.3,
                height: 0.4,
                confidence: 0.95,
            }],
            attach_position: true,
            attach_scale: false,
            attach_rotation: false,
        };
        assert_eq!(mt.validate(), Ok(()));
        let mut bad_mt = mt.clone();
        bad_mt.keyframes.clear();
        assert!(bad_mt.validate().is_err());
    }

    #[test]
    fn all_attachment_commands_apply_undo_redo_and_reject_invalid_or_locked() {
        let (mut tl, track, clip, mut h) = setup_clip();
        h.execute(Box::new(InsertClipCmd::new(track, "matte", Frame(60), Frame(30))), &mut tl)
            .unwrap();
        let matte_id = tl.track(track).unwrap().clips[1].id;

        h.execute(
            Box::new(SetClipMediaPathCmd::new(track, clip, Some("media/a.mp4".into()))),
            &mut tl,
        )
        .unwrap();
        assert_eq!(
            tl.track(track).unwrap().clip(clip).unwrap().media_path.as_deref(),
            Some("media/a.mp4")
        );

        h.execute(Box::new(SetClipBlendModeCmd::new(track, clip, BlendMode::Multiply)), &mut tl)
            .unwrap();
        h.execute(Box::new(SetClipOpacityCmd::new(track, clip, 0.75)), &mut tl).unwrap();
        h.execute(Box::new(SetClipAlphaMatteCmd::new(track, clip, Some(matte_id.0))), &mut tl)
            .unwrap();
        let mask = Mask {
            shape: MaskShape::Ellipse { cx: 0.5, cy: 0.5, rx: 0.2, ry: 0.3 },
            invert: false,
            feather_px: 2.0,
            tracked_target_id: Some(9),
        };
        h.execute(Box::new(SetClipMasksCmd::new(track, clip, vec![mask])), &mut tl).unwrap();
        let ck = ChromaKey { enabled: true, ..Default::default() };
        h.execute(Box::new(SetClipChromaKeyCmd::new(track, clip, ck)), &mut tl).unwrap();

        let cg = ColorGrade { log_to_rec709: true, ..Default::default() };
        h.execute(Box::new(SetClipColorGradeCmd::new(track, clip, cg)), &mut tl).unwrap();

        let strip = AudioChannelStrip { gain_db: -3.0, ..Default::default() };
        h.execute(Box::new(SetClipAudioStripCmd::new(track, clip, strip.clone())), &mut tl)
            .unwrap();
        h.execute(Box::new(SetTrackAudioStripCmd::new(track, strip)), &mut tl).unwrap();

        h.execute(
            Box::new(SetClipRichTextCmd::new(track, clip, Some(RichText::plain("Title")))),
            &mut tl,
        )
        .unwrap();
        h.execute(
            Box::new(SetClipSpeedRampCmd::new(
                track,
                clip,
                Some(SpeedRamp::new(
                    vec![
                        SpeedRampPoint { frame: Frame(0), speed_milli: 1000 },
                        SpeedRampPoint { frame: Frame(30), speed_milli: 2000 },
                    ],
                    SpeedRampCurve::Smooth,
                )),
            )),
            &mut tl,
        )
        .unwrap();
        h.execute(
            Box::new(SetClipOpticalFlowCmd::new(
                track,
                clip,
                Some(OpticalFlowConfig {
                    mode: OpticalFlowMode::Minterpolate,
                    quality: 80,
                    model_id: None,
                    fallback_to_blend: true,
                }),
            )),
            &mut tl,
        )
        .unwrap();
        h.execute(
            Box::new(SetClipAudioStretchCmd::new(
                track,
                clip,
                Some(AudioStretchConfig {
                    preserve_pitch: true,
                    backend: AudioStretchBackend::Rubberband,
                    pitch_semitones: 2.0,
                    preserve_formants: true,
                }),
            )),
            &mut tl,
        )
        .unwrap();
        h.execute(
            Box::new(SetClipStabilizationCmd::new(track, clip, Some(StabilizationConfig::full()))),
            &mut tl,
        )
        .unwrap();
        h.execute(
            Box::new(SetClipMotionTrackCmd::new(
                track,
                clip,
                Some(MotionTrackAttachment {
                    target_id: 9,
                    tracker: MotionTrackerKind::Csrt,
                    target: MotionTrackTarget::Mask { target_id: 9 },
                    keyframes: vec![TrackedBbox {
                        frame: Frame(0),
                        x: 0.2,
                        y: 0.2,
                        width: 0.1,
                        height: 0.1,
                        confidence: 1.0,
                    }],
                    attach_position: true,
                    attach_scale: false,
                    attach_rotation: false,
                }),
            )),
            &mut tl,
        )
        .unwrap();
        h.execute(
            Box::new(SetClipAdjustmentLayerCmd::new(
                track,
                clip,
                Some(AdjustmentLayer {
                    name: "Film".into(),
                    effects: vec!["grain".into()],
                    enabled: true,
                }),
            )),
            &mut tl,
        )
        .unwrap();
        h.execute(Box::new(SetTrackMuteCmd::new(track, true)), &mut tl).unwrap();
        h.execute(Box::new(SetTrackHiddenCmd::new(track, true)), &mut tl).unwrap();

        assert_eq!(tl.validate(), Ok(()));

        // Full ZIP roundtrip with all attachments populated.
        let dir = std::env::temp_dir();
        let path = dir.join(format!("freecuts-attachments-{}.fctsproj", std::process::id()));
        let proj = Project::new("full", tl.clone());
        proj.save(&path).unwrap();
        let loaded = Project::load(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded, proj);

        // Undo & redo last command + check validation errors.
        h.undo(&mut tl).unwrap().unwrap();
        assert!(!tl.track(track).unwrap().hidden);
        h.redo(&mut tl).unwrap().unwrap();
        assert!(tl.track(track).unwrap().hidden);

        assert!(
            h.execute(Box::new(SetClipMediaPathCmd::new(track, clip, Some(" ".into()))), &mut tl)
                .is_err()
        );
        assert!(
            h.execute(Box::new(SetClipAlphaMatteCmd::new(track, clip, Some(clip.0))), &mut tl)
                .is_err()
        );
        assert!(h.execute(Box::new(SetClipOpacityCmd::new(track, clip, 2.0)), &mut tl).is_err());

        tl.track_mut(track).unwrap().locked = true;
        assert!(matches!(
            h.execute(Box::new(SetTrackMuteCmd::new(track, false)), &mut tl),
            Err(DomainError::TrackLocked { .. })
        ));
    }
    #[test]
    fn bbox_at_interpolates_and_clamps() {
        let att = MotionTrackAttachment {
            target_id: 1,
            tracker: MotionTrackerKind::NccFallback,
            target: MotionTrackTarget::Clip,
            keyframes: vec![
                TrackedBbox {
                    frame: Frame(0),
                    x: 0.0,
                    y: 0.0,
                    width: 0.2,
                    height: 0.2,
                    confidence: 1.0,
                },
                TrackedBbox {
                    frame: Frame(10),
                    x: 0.8,
                    y: 0.4,
                    width: 0.2,
                    height: 0.2,
                    confidence: 0.5,
                },
            ],
            attach_position: true,
            attach_scale: false,
            attach_rotation: false,
        };
        // Clamped at both ends.
        assert_eq!(att.bbox_at(Frame(0)).unwrap().x, 0.0);
        assert_eq!(att.bbox_at(Frame(-5)).unwrap().x, 0.0);
        assert_eq!(att.bbox_at(Frame(10)).unwrap().x, 0.8);
        assert_eq!(att.bbox_at(Frame(99)).unwrap().x, 0.8);
        // Linear in between.
        let mid = att.bbox_at(Frame(5)).unwrap();
        assert!((mid.x - 0.4).abs() < 1e-6);
        assert!((mid.y - 0.2).abs() < 1e-6);
        assert!((mid.confidence - 0.75).abs() < 1e-6);
        assert_eq!(mid.frame, Frame(5));
    }

    #[test]
    fn bbox_at_without_keyframes_is_none() {
        let att = MotionTrackAttachment {
            target_id: 1,
            tracker: MotionTrackerKind::NccFallback,
            target: MotionTrackTarget::Clip,
            keyframes: vec![],
            attach_position: true,
            attach_scale: false,
            attach_rotation: false,
        };
        assert!(att.bbox_at(Frame(0)).is_none());
    }

    #[test]
    fn background_removal_and_per_frame_mask_commands_undo_redo_and_sort() {
        use crate::compositing::{HairRefinementConfig, MaskStrokeMode};
        let (mut tl, track, clip, mut h) = setup_clip();

        let add_stroke = MaskStroke {
            mode: MaskStrokeMode::Add,
            points: vec![(0.25, 0.25), (0.5, 0.5)],
            radius_norm: 0.08,
            softness: 0.5,
            opacity: 1.0,
        };
        let erase_stroke = MaskStroke {
            mode: MaskStrokeMode::Erase,
            points: vec![(0.75, 0.75)],
            radius_norm: 0.05,
            softness: 0.2,
            opacity: 0.8,
        };

        // Editing frame 5 then frame 2 keeps frame_edits sorted strictly ascending.
        h.execute(
            Box::new(EditClipFrameMaskCmd::new(track, clip, Frame(5), vec![erase_stroke.clone()])),
            &mut tl,
        )
        .unwrap();
        h.execute(
            Box::new(EditClipFrameMaskCmd::new(track, clip, Frame(2), vec![add_stroke.clone()])),
            &mut tl,
        )
        .unwrap();

        let bg = tl
            .track(track)
            .unwrap()
            .clip(clip)
            .unwrap()
            .composite
            .background_removal
            .as_ref()
            .unwrap();
        assert!(bg.enabled);
        assert_eq!(bg.frame_edits.len(), 2);
        assert_eq!(bg.frame_edits[0].frame, Frame(2));
        assert_eq!(bg.frame_edits[1].frame, Frame(5));

        // Replace frame 2 with empty strokes clears frame 2, keeping frame 5.
        h.execute(Box::new(EditClipFrameMaskCmd::new(track, clip, Frame(2), vec![])), &mut tl)
            .unwrap();
        let bg = tl
            .track(track)
            .unwrap()
            .clip(clip)
            .unwrap()
            .composite
            .background_removal
            .as_ref()
            .unwrap();
        assert_eq!(bg.frame_edits.len(), 1);
        assert_eq!(bg.frame_edits[0].frame, Frame(5));

        // Undo restores frame 2.
        h.undo(&mut tl).unwrap().unwrap();
        let bg = tl
            .track(track)
            .unwrap()
            .clip(clip)
            .unwrap()
            .composite
            .background_removal
            .as_ref()
            .unwrap();
        assert_eq!(bg.frame_edits.len(), 2);

        // Undo remaining 2 edits restores None.
        h.undo(&mut tl).unwrap().unwrap();
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(track).unwrap().clip(clip).unwrap().composite.background_removal, None);

        // Redo brings them back.
        h.redo(&mut tl).unwrap().unwrap();
        assert!(
            tl.track(track).unwrap().clip(clip).unwrap().composite.background_removal.is_some()
        );

        // SetClipBackgroundRemovalCmd applies & undoes cleanly.
        let custom_bg = BackgroundRemovalState {
            enabled: true,
            model_id: "sam2-tiny".into(),
            hair_refinement: HairRefinementConfig { radius_px: 6, ..Default::default() },
            frame_edits: vec![PerFrameMaskEdit { frame: Frame(1), strokes: vec![add_stroke] }],
        };
        h.execute(
            Box::new(SetClipBackgroundRemovalCmd::new(track, clip, Some(custom_bg.clone()))),
            &mut tl,
        )
        .unwrap();
        assert_eq!(
            tl.track(track).unwrap().clip(clip).unwrap().composite.background_removal.as_ref(),
            Some(&custom_bg)
        );
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(
            tl.track(track)
                .unwrap()
                .clip(clip)
                .unwrap()
                .composite
                .background_removal
                .as_ref()
                .unwrap()
                .model_id,
            "rvm-mobilenetv3"
        );

        // Validation and locked track rejection.
        assert!(
            h.execute(
                Box::new(EditClipFrameMaskCmd::new(track, clip, Frame(-1), vec![erase_stroke])),
                &mut tl
            )
            .is_err()
        );
        tl.track_mut(track).unwrap().locked = true;
        assert!(matches!(
            h.execute(Box::new(SetClipBackgroundRemovalCmd::new(track, clip, None)), &mut tl),
            Err(DomainError::TrackLocked { .. })
        ));
    }
}
