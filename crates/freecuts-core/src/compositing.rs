//! Pure-Rust compositing specs: 25 blend modes, layer opacity, alpha matte,
//! masks (rect, ellipse, freeform, luma, color, invert, feather, tracking),
//! chroma key, and despill (#38–#50).

use crate::error::DomainError;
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

/// Full clip compositing state (#38–#50).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompositeState {
    pub blend_mode: BlendMode,
    /// Layer opacity in `[0.0, 1.0]` (#39).
    pub opacity: f32,
    /// Optional clip ID used as alpha matte (#40).
    pub alpha_matte_clip: Option<u64>,
    pub masks: Vec<Mask>,
    pub chroma_key: ChromaKey,
}

impl Default for CompositeState {
    fn default() -> Self {
        CompositeState {
            blend_mode: BlendMode::Normal,
            opacity: 1.0,
            alpha_matte_clip: None,
            masks: Vec::new(),
            chroma_key: ChromaKey::default(),
        }
    }
}

impl CompositeState {
    pub fn validate(&self) -> Result<(), DomainError> {
        if !self.opacity.is_finite() || !(0.0..=1.0).contains(&self.opacity) {
            return Err(DomainError::OutOfBounds { msg: "opacity must be in 0.0..=1.0".into() });
        }
        for m in &self.masks {
            m.validate()?;
        }
        self.chroma_key.validate()?;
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
}
