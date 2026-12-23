//! Pure-Rust compositing specs: 25 blend modes, layer opacity, alpha matte,
//! masks (rect, ellipse, freeform, luma, color, invert, feather, tracking),
//! chroma key, despill, hair refinement, and per-frame mask edits (#38–#51).

use crate::error::DomainError;
use crate::time::Frame;
use serde::{Deserialize, Serialize};

/// 25 canonical compositing blend modes (#38).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlendMode {
    #[default]
    Normal,
    Dissolve,
    Darken,
    Multiply,
    ColorBurn,
    LinearBurn,
    DarkerColor,
    Lighten,
    Screen,
    ColorDodge,
    LinearDodge,
    LighterColor,
    Overlay,
    SoftLight,
    HardLight,
    VividLight,
    LinearLight,
    PinLight,
    HardMix,
    Difference,
    Exclusion,
    Subtract,
    Divide,
    Hue,
    Saturation,
}

impl BlendMode {
    pub const ALL: [BlendMode; 25] = [
        BlendMode::Normal,
        BlendMode::Dissolve,
        BlendMode::Darken,
        BlendMode::Multiply,
        BlendMode::ColorBurn,
        BlendMode::LinearBurn,
        BlendMode::DarkerColor,
        BlendMode::Lighten,
        BlendMode::Screen,
        BlendMode::ColorDodge,
        BlendMode::LinearDodge,
        BlendMode::LighterColor,
        BlendMode::Overlay,
        BlendMode::SoftLight,
        BlendMode::HardLight,
        BlendMode::VividLight,
        BlendMode::LinearLight,
        BlendMode::PinLight,
        BlendMode::HardMix,
        BlendMode::Difference,
        BlendMode::Exclusion,
        BlendMode::Subtract,
        BlendMode::Divide,
        BlendMode::Hue,
        BlendMode::Saturation,
    ];
}

/// Mask shape definitions (#41–#45, #48).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MaskShape {
    Rect { x: f32, y: f32, w: f32, h: f32 },
    Ellipse { cx: f32, cy: f32, rx: f32, ry: f32 },
    Freeform { points: Vec<(f32, f32)> },
    Luma { min: f32, max: f32 },
    Color { key_rgb: [f32; 3], tolerance: f32 },
}

/// Layer mask with invert, feather, and optional motion-track attach (#46–#48).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mask {
    pub shape: MaskShape,
    pub invert: bool,
    pub feather_px: f32,
    pub tracked_target_id: Option<u64>,
}

impl Mask {
    pub fn validate(&self) -> Result<(), DomainError> {
        if !self.feather_px.is_finite() || self.feather_px < 0.0 {
            return Err(DomainError::OutOfBounds {
                msg: "mask feather_px must be finite and non-negative".into(),
            });
        }
        match &self.shape {
            MaskShape::Rect { x, y, w, h } => {
                if !x.is_finite() || !y.is_finite() || !w.is_finite() || !h.is_finite() {
                    return Err(DomainError::OutOfBounds {
                        msg: "rect mask coordinates and dimensions must be finite".into(),
                    });
                }
                if *w < 0.0 || *h < 0.0 {
                    return Err(DomainError::OutOfBounds {
                        msg: "rect mask width and height must be non-negative".into(),
                    });
                }
            }
            MaskShape::Ellipse { cx, cy, rx, ry } => {
                if !cx.is_finite() || !cy.is_finite() || !rx.is_finite() || !ry.is_finite() {
                    return Err(DomainError::OutOfBounds {
                        msg: "ellipse mask center and radii must be finite".into(),
                    });
                }
                if *rx < 0.0 || *ry < 0.0 {
                    return Err(DomainError::OutOfBounds {
                        msg: "ellipse mask radii must be non-negative".into(),
                    });
                }
            }
            MaskShape::Freeform { points } => {
                if points.len() < 3 {
                    return Err(DomainError::OutOfBounds {
                        msg: "freeform mask requires at least 3 points".into(),
                    });
                }
                if points.iter().any(|(px, py)| !px.is_finite() || !py.is_finite()) {
                    return Err(DomainError::OutOfBounds {
                        msg: "freeform mask points must be finite".into(),
                    });
                }
            }
            MaskShape::Luma { min, max } => {
                if !min.is_finite() || !max.is_finite() || *min < 0.0 || *max > 1.0 || *min > *max {
                    return Err(DomainError::OutOfBounds {
                        msg: "luma mask requires 0.0 <= min <= max <= 1.0".into(),
                    });
                }
            }
            MaskShape::Color { key_rgb, tolerance } => {
                if key_rgb.iter().any(|c| !c.is_finite() || !(0.0..=1.0).contains(c)) {
                    return Err(DomainError::OutOfBounds {
                        msg: "color mask key_rgb channels must be finite in 0.0..=1.0".into(),
                    });
                }
                if !tolerance.is_finite() || *tolerance < 0.0 {
                    return Err(DomainError::OutOfBounds {
                        msg: "color mask tolerance must be finite and non-negative".into(),
                    });
                }
            }
        }
        Ok(())
    }
}

/// Chroma key and despill matte edge parameters (#49, #50).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChromaKey {
    pub enabled: bool,
    pub key_rgb: [f32; 3],
    pub similarity: f32,
    pub smoothness: f32,
    /// Spill suppression strength in `[0.0, 1.0]` (#49, #50).
    pub despill: f32,
    /// Matte edge contract/expand in pixels (#50).
    pub edge_px: f32,
}

impl Default for ChromaKey {
    fn default() -> Self {
        ChromaKey {
            enabled: false,
            key_rgb: [0.0, 1.0, 0.0],
            similarity: 0.35,
            smoothness: 0.1,
            despill: 0.5,
            edge_px: 0.0,
        }
    }
}

impl ChromaKey {
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.key_rgb.iter().any(|c| !c.is_finite() || !(0.0..=1.0).contains(c)) {
            return Err(DomainError::OutOfBounds {
                msg: "chroma key_rgb channels must be finite in 0.0..=1.0".into(),
            });
        }
        if !self.similarity.is_finite() || !(0.0..=1.0).contains(&self.similarity) {
            return Err(DomainError::OutOfBounds {
                msg: "chroma similarity must be finite in 0.0..=1.0".into(),
            });
        }
        if !self.smoothness.is_finite() || !(0.0..=1.0).contains(&self.smoothness) {
            return Err(DomainError::OutOfBounds {
                msg: "chroma smoothness must be finite in 0.0..=1.0".into(),
            });
        }
        if !self.despill.is_finite() || !(0.0..=1.0).contains(&self.despill) {
            return Err(DomainError::OutOfBounds {
                msg: "despill must be finite in 0.0..=1.0".into(),
            });
        }
        if !self.edge_px.is_finite() {
            return Err(DomainError::OutOfBounds { msg: "chroma edge_px must be finite".into() });
        }
        Ok(())
    }
}

/// Edge / hair refinement configuration for AI background removal (#51).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HairRefinementConfig {
    pub enabled: bool,
    /// Guided filter window radius in pixels (`1..=16`).
    pub radius_px: u8,
    /// Soft edge feathering radius in pixels (`0.0..=32.0`).
    pub edge_feather_px: f32,
    /// Matte edge contract (`< 0.0`) or expand (`> 0.0`) in pixels (`-16.0..=16.0`).
    pub edge_choke_px: f32,
    /// Foreground edge color decontamination strength in `[0.0, 1.0]`.
    pub decontaminate: f32,
    /// Guided filter edge-preservation regularization (`> 0.0`).
    pub detail_eps: f32,
}

impl Default for HairRefinementConfig {
    fn default() -> Self {
        HairRefinementConfig {
            enabled: true,
            radius_px: 4,
            edge_feather_px: 0.5,
            edge_choke_px: 0.0,
            decontaminate: 0.5,
            detail_eps: 0.01,
        }
    }
}

impl HairRefinementConfig {
    pub fn validate(&self) -> Result<(), DomainError> {
        if !(1..=16).contains(&self.radius_px) {
            return Err(DomainError::OutOfBounds {
                msg: "hair refinement radius_px must be in 1..=16".into(),
            });
        }
        if !self.edge_feather_px.is_finite() || !(0.0..=32.0).contains(&self.edge_feather_px) {
            return Err(DomainError::OutOfBounds {
                msg: "hair refinement edge_feather_px must be finite in 0.0..=32.0".into(),
            });
        }
        if !self.edge_choke_px.is_finite() || !(-16.0..=16.0).contains(&self.edge_choke_px) {
            return Err(DomainError::OutOfBounds {
                msg: "hair refinement edge_choke_px must be finite in -16.0..=16.0".into(),
            });
        }
        if !self.decontaminate.is_finite() || !(0.0..=1.0).contains(&self.decontaminate) {
            return Err(DomainError::OutOfBounds {
                msg: "hair refinement decontaminate must be finite in 0.0..=1.0".into(),
            });
        }
        if !self.detail_eps.is_finite() || self.detail_eps <= 0.0 {
            return Err(DomainError::OutOfBounds {
                msg: "hair refinement detail_eps must be finite and > 0.0".into(),
            });
        }
        Ok(())
    }
}

/// Brush mode for per-frame background removal mask editing (#51).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaskStrokeMode {
    Add,
    Erase,
}

/// Resolution-independent brush stroke for per-frame mask editing (#51).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaskStroke {
    pub mode: MaskStrokeMode,
    /// Polyline vertices in normalized `[0.0, 1.0]` frame coordinates.
    pub points: Vec<(f32, f32)>,
    /// Brush radius normalized to `min(width, height)` in `(0.0, 1.0]`.
    pub radius_norm: f32,
    /// Edge softness in `[0.0, 1.0]`.
    pub softness: f32,
    /// Stroke opacity in `[0.0, 1.0]`.
    pub opacity: f32,
}

impl MaskStroke {
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.points.is_empty() {
            return Err(DomainError::OutOfBounds {
                msg: "mask stroke requires at least one point".into(),
            });
        }
        if self.points.iter().any(|(x, y)| {
            !x.is_finite() || !y.is_finite() || !(0.0..=1.0).contains(x) || !(0.0..=1.0).contains(y)
        }) {
            return Err(DomainError::OutOfBounds {
                msg: "mask stroke points must be finite in 0.0..=1.0".into(),
            });
        }
        if !self.radius_norm.is_finite() || self.radius_norm <= 0.0 || self.radius_norm > 1.0 {
            return Err(DomainError::OutOfBounds {
                msg: "mask stroke radius_norm must be finite in (0.0, 1.0]".into(),
            });
        }
        if !self.softness.is_finite() || !(0.0..=1.0).contains(&self.softness) {
            return Err(DomainError::OutOfBounds {
                msg: "mask stroke softness must be finite in 0.0..=1.0".into(),
            });
        }
        if !self.opacity.is_finite() || !(0.0..=1.0).contains(&self.opacity) {
            return Err(DomainError::OutOfBounds {
                msg: "mask stroke opacity must be finite in 0.0..=1.0".into(),
            });
        }
        Ok(())
    }
}

/// Manual brush corrections applied to one specific frame's matte (#51).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerFrameMaskEdit {
    pub frame: Frame,
    pub strokes: Vec<MaskStroke>,
}

impl PerFrameMaskEdit {
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.frame.as_i64() < 0 {
            return Err(DomainError::OutOfBounds {
                msg: "per-frame mask edit frame must be non-negative".into(),
            });
        }
        if self.strokes.is_empty() {
            return Err(DomainError::OutOfBounds {
                msg: "per-frame mask edit requires at least one stroke".into(),
            });
        }
        for stroke in &self.strokes {
            stroke.validate()?;
        }
        Ok(())
    }
}

/// AI background removal, hair refinement, and per-frame mask editing state (#51).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackgroundRemovalState {
    pub enabled: bool,
    pub model_id: String,
    #[serde(default)]
    pub hair_refinement: HairRefinementConfig,
    /// Sorted strictly ascending by `frame`.
    #[serde(default)]
    pub frame_edits: Vec<PerFrameMaskEdit>,
}

impl Default for BackgroundRemovalState {
    fn default() -> Self {
        BackgroundRemovalState {
            enabled: false,
            model_id: "rvm-mobilenetv3".into(),
            hair_refinement: HairRefinementConfig::default(),
            frame_edits: Vec::new(),
        }
    }
}

impl BackgroundRemovalState {
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.model_id.trim().is_empty() {
            return Err(DomainError::OutOfBounds {
                msg: "background removal model_id cannot be empty".into(),
            });
        }
        self.hair_refinement.validate()?;
        let mut prev: Option<Frame> = None;
        for edit in &self.frame_edits {
            edit.validate()?;
            if let Some(p) = prev
                && edit.frame <= p
            {
                return Err(DomainError::InvalidTime {
                    msg: "background removal frame_edits must be strictly ordered by frame".into(),
                });
            }
            prev = Some(edit.frame);
        }
        Ok(())
    }

    pub fn strokes_at(&self, frame: Frame) -> Option<&[MaskStroke]> {
        self.frame_edits
            .binary_search_by_key(&frame, |e| e.frame)
            .ok()
            .map(|idx| self.frame_edits[idx].strokes.as_slice())
    }
}

/// Per-clip placement inside the export frame: center position as a
/// fraction of frame width/height, box size as a fraction of frame
/// width/height (collage tiles), uniform scale relative to that box, and
/// clockwise rotation in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipTransform {
    pub position: [f32; 2],
    pub scale: f32,
    pub rotation_deg: f32,
    /// Box size as fractions of frame width/height, before `scale`.
    pub size: [f32; 2],
    /// Mirror the clip horizontally.
    #[serde(default)]
    pub flip_h: bool,
    /// Mirror the clip vertically.
    #[serde(default)]
    pub flip_v: bool,
}

impl Default for ClipTransform {
    fn default() -> Self {
        ClipTransform {
            position: [0.5, 0.5],
            scale: 1.0,
            rotation_deg: 0.0,
            size: [1.0, 1.0],
            flip_h: false,
            flip_v: false,
        }
    }
}

impl ClipTransform {
    pub fn validate(&self) -> Result<(), DomainError> {
        if !self.position.iter().all(|v| v.is_finite())
            || !self.size.iter().all(|v| v.is_finite() && *v > 0.0 && *v <= 4.0)
            || !self.scale.is_finite()
            || !(0.01..=10.0).contains(&self.scale)
            || !self.rotation_deg.is_finite()
        {
            return Err(DomainError::OutOfBounds {
                msg: "clip transform must be finite with scale in [0.01, 10] and size in (0, 4]"
                    .into(),
            });
        }
        Ok(())
    }
}

/// Full clip compositing state (#38–#51).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompositeState {
    pub blend_mode: BlendMode,
    /// Layer opacity in `[0.0, 1.0]` (#39).
    pub opacity: f32,
    /// Optional clip ID used as alpha matte (#40).
    pub alpha_matte_clip: Option<u64>,
    pub masks: Vec<Mask>,
    pub chroma_key: ChromaKey,
    /// Optional AI background removal, hair refinement, and per-frame edits (#51).
    #[serde(default)]
    pub background_removal: Option<BackgroundRemovalState>,
    /// Placement/scale/rotation inside the frame.
    #[serde(default)]
    pub transform: ClipTransform,
    /// Visible part of the source frame (fractions); None shows all of it.
    #[serde(default)]
    pub crop: Option<Crop>,
    /// One-tap visual effects applied at render time.
    #[serde(default)]
    pub effects: Vec<ClipEffect>,
}

/// One-tap visual effects applied to a clip at render time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipEffect {
    /// Camera shake (jittering crop window).
    Shake,
    /// RGB split / glitch.
    Glitch,
    /// Darkened corners.
    Vignette,
    /// Soft blur.
    Blur,
}

/// Source rectangle kept by a crop, as fractions of the frame (0..1).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Crop {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Default for Crop {
    fn default() -> Self {
        Crop { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }
    }
}

impl Crop {
    pub fn validate(&self) -> Result<(), DomainError> {
        let vals = [self.x, self.y, self.w, self.h];
        if vals.iter().any(|v| !v.is_finite()) || self.w <= 0.0 || self.h <= 0.0 {
            return Err(DomainError::OutOfBounds {
                msg: "crop must be finite with positive width and height".into(),
            });
        }
        if self.x < 0.0 || self.y < 0.0 || self.x + self.w > 1.001 || self.y + self.h > 1.001 {
            return Err(DomainError::OutOfBounds {
                msg: "crop must stay inside the frame (0..1)".into(),
            });
        }
        Ok(())
    }
}

impl Default for CompositeState {
    fn default() -> Self {
        CompositeState {
            blend_mode: BlendMode::Normal,
            opacity: 1.0,
            alpha_matte_clip: None,
            masks: Vec::new(),
            chroma_key: ChromaKey::default(),
            background_removal: None,
            transform: ClipTransform::default(),
            crop: None,
            effects: Vec::new(),
        }
    }
}

impl CompositeState {
    pub fn validate(&self) -> Result<(), DomainError> {
        if !self.opacity.is_finite() || !(0.0..=1.0).contains(&self.opacity) {
            return Err(DomainError::OutOfBounds { msg: "opacity must be in 0.0..=1.0".into() });
        }
        self.transform.validate()?;
        if let Some(crop) = &self.crop {
            crop.validate()?;
        }
        for m in &self.masks {
            m.validate()?;
        }
        self.chroma_key.validate()?;
        if let Some(bg) = &self.background_removal {
            bg.validate()?;
        }
        Ok(())
    }
}

/// Pure-Rust single-pixel green-screen despill helper (#50).
pub fn despill_pixel(rgb: [f32; 3], amount: f32) -> [f32; 3] {
    if !rgb[0].is_finite() || !rgb[1].is_finite() || !rgb[2].is_finite() {
        return rgb;
    }
    let a = if amount.is_nan() { 0.0 } else { amount.clamp(0.0, 1.0) };
    let max_rb = rgb[0].max(rgb[2]);
    let g = if rgb[1] > max_rb { rgb[1] - (rgb[1] - max_rb) * a } else { rgb[1] };
    [rgb[0], g, rgb[2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_modes_masks_opacity_and_despill() {
        assert_eq!(BlendMode::ALL.len(), 25);
        for mode in BlendMode::ALL {
            let json = serde_json::to_string(&mode).unwrap();
            let back: BlendMode = serde_json::from_str(&json).unwrap();
            assert_eq!(back, mode);
        }
        let mut st = CompositeState::default();
        assert_eq!(st.validate(), Ok(()));
        st.opacity = 1.5;
        assert!(st.validate().is_err());
        st.opacity = f32::NAN;
        assert!(st.validate().is_err());
        st.opacity = 0.8;
        st.masks.push(Mask {
            shape: MaskShape::Freeform { points: vec![(0.0, 0.0), (1.0, 0.0)] },
            invert: true,
            feather_px: 4.0,
            tracked_target_id: Some(7),
        });
        assert!(st.validate().is_err());
        st.masks[0].shape = MaskShape::Rect { x: 0.0, y: 0.0, w: 0.5, h: 0.5 };
        assert_eq!(st.validate(), Ok(()));

        let clean = despill_pixel([0.2, 0.9, 0.3], 1.0);
        assert!((clean[1] - 0.3).abs() < 1e-6);
        assert_eq!(despill_pixel([0.2, 0.9, 0.3], 0.0), [0.2, 0.9, 0.3]);
        assert_eq!(despill_pixel([0.5, 0.4, 0.3], 1.0), [0.5, 0.4, 0.3]);
        let nan_safe = despill_pixel([0.2, 0.9, 0.3], f32::NAN);
        assert!(nan_safe.iter().all(|c| c.is_finite()));
        assert_eq!(nan_safe, [0.2, 0.9, 0.3]);
    }

    #[test]
    fn mask_and_chroma_key_reject_invalid_ranges_and_non_finite() {
        let invalid_masks = [
            MaskShape::Rect { x: 0.0, y: 0.0, w: -1.0, h: 1.0 },
            MaskShape::Rect { x: f32::NAN, y: 0.0, w: 1.0, h: 1.0 },
            MaskShape::Ellipse { cx: 0.5, cy: 0.5, rx: -0.1, ry: 0.2 },
            MaskShape::Ellipse { cx: 0.5, cy: f32::INFINITY, rx: 0.1, ry: 0.2 },
            MaskShape::Freeform { points: vec![(0.0, 0.0), (1.0, 0.0), (f32::NAN, 1.0)] },
            MaskShape::Luma { min: 0.8, max: 0.2 },
            MaskShape::Luma { min: -0.1, max: 0.5 },
            MaskShape::Luma { min: 0.0, max: 1.1 },
            MaskShape::Color { key_rgb: [0.0, 1.2, 0.0], tolerance: 0.1 },
            MaskShape::Color { key_rgb: [0.0, 1.0, 0.0], tolerance: -0.01 },
        ];
        for shape in invalid_masks {
            let m = Mask { shape, invert: false, feather_px: 0.0, tracked_target_id: None };
            assert!(m.validate().is_err());
        }

        let valid_masks = [
            MaskShape::Rect { x: 0.1, y: 0.2, w: 0.5, h: 0.5 },
            MaskShape::Ellipse { cx: 0.5, cy: 0.5, rx: 0.3, ry: 0.2 },
            MaskShape::Freeform { points: vec![(0.0, 0.0), (1.0, 0.0), (0.5, 1.0)] },
            MaskShape::Luma { min: 0.1, max: 0.9 },
            MaskShape::Color { key_rgb: [0.0, 1.0, 0.0], tolerance: 0.2 },
        ];
        for shape in valid_masks {
            let m = Mask { shape, invert: false, feather_px: 2.0, tracked_target_id: None };
            assert_eq!(m.validate(), Ok(()));
        }

        let mut st = CompositeState::default();
        st.chroma_key.similarity = 1.5;
        assert!(st.validate().is_err());
        st.chroma_key = ChromaKey::default();
        st.chroma_key.smoothness = f32::NAN;
        assert!(st.validate().is_err());
        st.chroma_key = ChromaKey::default();
        st.chroma_key.key_rgb = [-0.1, 1.0, 0.0];
        assert!(st.validate().is_err());
        st.chroma_key = ChromaKey::default();
        st.chroma_key.edge_px = f32::INFINITY;
        assert!(st.validate().is_err());
    }

    #[test]
    fn background_removal_hair_refinement_and_mask_edits_validate_and_serde() {
        let mut bg = BackgroundRemovalState {
            enabled: true,
            model_id: "sam2-tiny".into(),
            hair_refinement: HairRefinementConfig::default(),
            frame_edits: vec![
                PerFrameMaskEdit {
                    frame: Frame(2),
                    strokes: vec![MaskStroke {
                        mode: MaskStrokeMode::Add,
                        points: vec![(0.2, 0.3), (0.4, 0.5)],
                        radius_norm: 0.05,
                        softness: 0.4,
                        opacity: 0.9,
                    }],
                },
                PerFrameMaskEdit {
                    frame: Frame(10),
                    strokes: vec![MaskStroke {
                        mode: MaskStrokeMode::Erase,
                        points: vec![(0.8, 0.8)],
                        radius_norm: 0.1,
                        softness: 0.0,
                        opacity: 1.0,
                    }],
                },
            ],
        };
        assert_eq!(bg.validate(), Ok(()));
        assert!(bg.strokes_at(Frame(2)).is_some());
        assert!(bg.strokes_at(Frame(5)).is_none());

        let state = CompositeState { background_removal: Some(bg.clone()), ..Default::default() };
        assert_eq!(state.validate(), Ok(()));
        let json = serde_json::to_string(&state).unwrap();
        let decoded: CompositeState = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, state);

        // Legacy JSON without background_removal deserializes with None.
        let legacy = r#"{"blend_mode":"Normal","opacity":1.0,"alpha_matte_clip":null,"masks":[],"chroma_key":{"enabled":false,"key_rgb":[0.0,1.0,0.0],"similarity":0.35,"smoothness":0.1,"despill":0.5,"edge_px":0.0}}"#;
        let legacy_state: CompositeState = serde_json::from_str(legacy).unwrap();
        assert_eq!(legacy_state.background_removal, None);

        // Boundary rejections:
        bg.hair_refinement.radius_px = 0;
        assert!(bg.validate().is_err());
        bg.hair_refinement = HairRefinementConfig::default();
        bg.hair_refinement.detail_eps = 0.0;
        assert!(bg.validate().is_err());
        bg.hair_refinement = HairRefinementConfig::default();
        bg.hair_refinement.edge_choke_px = 20.0;
        assert!(bg.validate().is_err());
        bg.hair_refinement = HairRefinementConfig::default();

        // Out-of-order frame_edits rejected.
        bg.frame_edits.swap(0, 1);
        assert!(bg.validate().is_err());
        bg.frame_edits.swap(0, 1);

        // Negative frame rejected.
        bg.frame_edits[0].frame = Frame(-1);
        assert!(bg.validate().is_err());
        bg.frame_edits[0].frame = Frame(2);

        // Invalid stroke bounds rejected.
        bg.frame_edits[0].strokes[0].radius_norm = 0.0;
        assert!(bg.validate().is_err());
        bg.frame_edits[0].strokes[0].radius_norm = 0.05;
        bg.frame_edits[0].strokes[0].points = vec![(1.2, 0.5)];
        assert!(bg.validate().is_err());
    }
}
