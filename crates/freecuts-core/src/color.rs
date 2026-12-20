//! Pure-Rust color grading specs, `.cube` 3D LUT loader/writer, scopes
//! (histogram/luma), wheels, curves, HSL, white balance, and HDR10 metadata (#52–#59).

use crate::error::DomainError;
use serde::{Deserialize, Serialize};

/// 3D `.cube` LUT (#53).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lut3d {
    pub title: Option<String>,
    pub size: usize,
    /// Row-major `size * size * size` RGB entries in `[0.0, 1.0]`.
    pub entries: Vec<[f32; 3]>,
}

impl Lut3d {
    pub fn identity(size: usize) -> Result<Self, DomainError> {
        if !(2..=65).contains(&size) {
            return Err(DomainError::OutOfBounds { msg: "LUT size must be in 2..=65".into() });
        }
        let mut entries = Vec::with_capacity(size * size * size);
        let denom = (size - 1) as f32;
        for b in 0..size {
            for g in 0..size {
                for r in 0..size {
                    entries.push([r as f32 / denom, g as f32 / denom, b as f32 / denom]);
                }
            }
        }
        Ok(Lut3d { title: Some("Identity".into()), size, entries })
    }

    /// Parses a `.cube` 3D LUT file (#53).
    pub fn from_cube(input: &str) -> Result<Self, DomainError> {
        let mut title = None;
        let mut size: Option<usize> = None;
        let mut entries = Vec::new();
        for raw in input.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("TITLE") {
                title = Some(rest.trim().trim_matches('"').to_string());
                continue;
            }
            if let Some(rest) = line.strip_prefix("LUT_3D_SIZE") {
                let n: usize = rest
                    .trim()
                    .parse()
                    .map_err(|_| DomainError::InvalidTime { msg: "invalid LUT_3D_SIZE".into() })?;
                if !(2..=65).contains(&n) {
                    return Err(DomainError::OutOfBounds {
                        msg: "LUT_3D_SIZE must be in 2..=65".into(),
                    });
                }
                size = Some(n);
                continue;
            }
            if line.starts_with("DOMAIN_MIN") || line.starts_with("DOMAIN_MAX") {
                continue;
            }
            let vals: Vec<f32> = line
                .split_whitespace()
                .map(|t| {
                    t.parse::<f32>().map_err(|_| DomainError::InvalidTime {
                        msg: format!("invalid LUT entry '{t}'"),
                    })
                })
                .collect::<Result<_, _>>()?;
            if vals.len() != 3 || vals.iter().any(|v| !v.is_finite()) {
                return Err(DomainError::InvalidTime {
                    msg: "each LUT row must have 3 finite floats".into(),
                });
            }
            entries.push([vals[0], vals[1], vals[2]]);
        }
        let size = size
            .ok_or_else(|| DomainError::InvalidTime { msg: "missing LUT_3D_SIZE header".into() })?;
        let expected = size * size * size;
        if entries.len() != expected {
            return Err(DomainError::OutOfBounds {
                msg: format!("expected {expected} LUT rows, got {}", entries.len()),
            });
        }
        Ok(Lut3d { title, size, entries })
    }

    /// Serializes to `.cube` text (#53).
    pub fn to_cube(&self) -> String {
        let mut out = String::new();
        if let Some(t) = &self.title {
            out.push_str(&format!("TITLE \"{t}\"\n"));
        }
        out.push_str(&format!("LUT_3D_SIZE {}\n", self.size));
        for [r, g, b] in &self.entries {
            out.push_str(&format!("{r:.6} {g:.6} {b:.6}\n"));
        }
        out
    }
}

/// Computes a 256-bin RGB + Rec.709 luma histogram (#52).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Histogram256 {
    pub r: [u32; 256],
    pub g: [u32; 256],
    pub b: [u32; 256],
    pub luma: [u32; 256],
}

pub fn compute_histogram(rgb_pixels: &[[u8; 3]]) -> Histogram256 {
    let mut h = Histogram256 { r: [0; 256], g: [0; 256], b: [0; 256], luma: [0; 256] };
    for &[r, g, b] in rgb_pixels {
        h.r[r as usize] += 1;
        h.g[g as usize] += 1;
        h.b[b as usize] += 1;
        let y = ((2126 * r as u32 + 7152 * g as u32 + 722 * b as u32) / 10_000).min(255) as usize;
        h.luma[y] += 1;
    }
    h
}

/// Lift/gamma/gain color wheels (#54).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorWheels {
    pub lift: [f32; 4],  // RGB + luma
    pub gamma: [f32; 4], // RGB + luma
    pub gain: [f32; 4],  // RGB + luma
}

impl Default for ColorWheels {
    fn default() -> Self {
        ColorWheels { lift: [0.0; 4], gamma: [1.0; 4], gain: [1.0; 4] }
    }
}

/// RGB + luma curve control points in `[0.0, 1.0]` (#55).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorCurves {
    pub luma: Vec<(f32, f32)>,
    pub r: Vec<(f32, f32)>,
    pub g: Vec<(f32, f32)>,
    pub b: Vec<(f32, f32)>,
}

impl Default for ColorCurves {
    fn default() -> Self {
        let id = || vec![(0.0, 0.0), (1.0, 1.0)];
        ColorCurves { luma: id(), r: id(), g: id(), b: id() }
    }
}

/// HSL + white balance + LOG->Rec.709 conversion settings (#56–#58).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HslAdjust {
    pub hue_deg: f32,
    pub saturation: f32,
    pub luminance: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WhiteBalance {
    pub temperature_k: u32,
    pub tint: f32,
}

impl Default for WhiteBalance {
    fn default() -> Self {
        WhiteBalance { temperature_k: 6500, tint: 0.0 }
    }
}

/// HDR10 static mastering metadata passthrough (#59).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hdr10Metadata {
    pub max_cll_nits: u16,
    pub max_fall_nits: u16,
    pub mastering_min_nits_ten_thousandths: u32,
    pub mastering_max_nits: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ColorGrade {
    pub wheels: ColorWheels,
    pub curves: ColorCurves,
    pub hsl: HslAdjust,
    pub white_balance: WhiteBalance,
    pub log_to_rec709: bool,
    pub camera_lut: Option<String>,
    pub hdr10: Option<Hdr10Metadata>,
}

impl ColorGrade {
    pub fn validate(&self) -> Result<(), DomainError> {
        for v in
            self.wheels.lift.iter().chain(self.wheels.gamma.iter()).chain(self.wheels.gain.iter())
        {
            if !v.is_finite() {
                return Err(DomainError::OutOfBounds {
                    msg: "color wheel parameters must be finite".into(),
                });
            }
        }
        for (name, curve) in [
            ("luma", &self.curves.luma),
            ("r", &self.curves.r),
            ("g", &self.curves.g),
            ("b", &self.curves.b),
        ] {
            if curve.is_empty() {
                return Err(DomainError::OutOfBounds {
                    msg: format!("color curve '{name}' cannot be empty"),
                });
            }
            let mut prev_x = -1.0f32;
            for &(x, y) in curve {
                if !x.is_finite()
                    || !y.is_finite()
                    || !(0.0..=1.0).contains(&x)
                    || !(0.0..=1.0).contains(&y)
                {
                    return Err(DomainError::OutOfBounds {
                        msg: format!("color curve '{name}' points must be finite in 0.0..=1.0"),
                    });
                }
                if x < prev_x {
                    return Err(DomainError::InvalidTime {
                        msg: format!("color curve '{name}' x coordinates must be non-decreasing"),
                    });
                }
                prev_x = x;
            }
        }
        if !self.hsl.hue_deg.is_finite()
            || !self.hsl.saturation.is_finite()
            || !self.hsl.luminance.is_finite()
        {
            return Err(DomainError::OutOfBounds { msg: "HSL adjustments must be finite".into() });
        }
        if self.white_balance.temperature_k == 0 || !self.white_balance.tint.is_finite() {
            return Err(DomainError::OutOfBounds {
                msg: "white balance requires positive temperature_k and finite tint".into(),
            });
        }
        if let Some(lut) = &self.camera_lut
            && lut.trim().is_empty()
        {
            return Err(DomainError::OutOfBounds { msg: "camera_lut path cannot be empty".into() });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_lut_roundtrip_and_validation() {
        let lut = Lut3d::identity(2).unwrap();
        let text = lut.to_cube();
        let back = Lut3d::from_cube(&text).unwrap();
        assert_eq!(back.size, 2);
        assert_eq!(back.entries.len(), 8);
        assert!(Lut3d::from_cube("LUT_3D_SIZE 2\n0 0 0\n").is_err());
        assert!(Lut3d::identity(1).is_err());
    }

    #[test]
    fn histogram_and_grade_defaults() {
        let h = compute_histogram(&[[0, 0, 0], [255, 255, 255]]);
        assert_eq!(h.luma[0], 1);
        assert_eq!(h.luma[255], 1);
        let grade = ColorGrade::default();
        assert_eq!(grade.white_balance.temperature_k, 6500);
        assert!(!grade.log_to_rec709);
        assert_eq!(grade.validate(), Ok(()));
    }

    #[test]
    fn color_grade_validation_rejects_invalid_values() {
        let mut g = ColorGrade::default();
        g.wheels.gamma[0] = f32::NAN;
        assert!(g.validate().is_err());

        let mut g = ColorGrade::default();
        g.curves.luma = vec![(0.8, 0.5), (0.2, 0.5)];
        assert!(g.validate().is_err());

        let mut g = ColorGrade::default();
        g.white_balance.temperature_k = 0;
        assert!(g.validate().is_err());

        let mut g = ColorGrade::default();
        g.hsl.saturation = f32::INFINITY;
        assert!(g.validate().is_err());

        let g = ColorGrade { camera_lut: Some("   ".into()), ..Default::default() };
        assert!(g.validate().is_err());
    }
}
