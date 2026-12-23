//! Pure-Rust color grading specs, `.cube` 3D LUT loader/writer, scopes
//! (histogram/luma), wheels, curves, HSL, white balance, and HDR10 metadata (#52–#59).

use crate::error::DomainError;
use serde::{Deserialize, Serialize};

fn default_filter_strength() -> f32 {
    1.0
}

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

    /// Trilinear sample of the LUT at an RGB point, components in `[0, 1]`.
    ///
    /// Out-of-range components are clamped; `[0, 0, 0]` maps exactly to the
    /// first entry and `[1, 1, 1]` to the last.
    pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3] {
        let n = self.size;
        let last = n - 1;
        let pos = rgb.map(|c| c.clamp(0.0, 1.0) * last as f32);
        let lo = pos.map(|p| (p.floor() as usize).min(last));
        let hi = pos.map(|p| (p.ceil() as usize).min(last));
        let frac = [pos[0] - lo[0] as f32, pos[1] - lo[1] as f32, pos[2] - lo[2] as f32];
        let at = |r: usize, g: usize, b: usize| self.entries[b * n * n + g * n + r];
        let mix = |a: [f32; 3], b: [f32; 3], t: f32| {
            [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
        };
        let c00 = mix(at(lo[0], lo[1], lo[2]), at(hi[0], lo[1], lo[2]), frac[0]);
        let c10 = mix(at(lo[0], hi[1], lo[2]), at(hi[0], hi[1], lo[2]), frac[0]);
        let c01 = mix(at(lo[0], lo[1], hi[2]), at(hi[0], lo[1], hi[2]), frac[0]);
        let c11 = mix(at(lo[0], hi[1], hi[2]), at(hi[0], hi[1], hi[2]), frac[0]);
        let c0 = mix(c00, c10, frac[1]);
        let c1 = mix(c01, c11, frac[1]);
        mix(c0, c1, frac[2])
    }

    /// Applies the LUT to one 8-bit RGB pixel.
    pub fn apply_u8(&self, rgb: [u8; 3]) -> [u8; 3] {
        let out = self.apply(rgb.map(|c| c as f32 / 255.0));
        out.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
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

/// One-tap creative looks, applied per pixel.
///
/// Original preset set; every look is a deterministic pure function so
/// preview, thumbnail and export all agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorFilter {
    Vintage,
    Noir,
    Warm,
    Cool,
    Fade,
    Punch,
    Cinematic,
    Dreamy,
    Retro,
    Neon,
    Mono,
    Summer,
    Cyberpunk,
    Portrait,
    Film,
    Moody,
    Sunset,
    Arctic,
    Emerald,
    Rose,
    Coffee,
    Chrome,
    Dreamcore,
    Lomo,
    Matrix,
    Amber,
    Glacier,
    Cocoa,
    Lavender,
    Citrus,
    Steel,
    Sangria,
    Jade,
    Sakura,
    Cobalt,
    Rust,
    Moss,
    Denim,
    Peach,
    Plum,
    Sand,
    Forest,
    Ice,
    Lava,
    Storm,
    Tangerine,
    Opal,
    Onyx,
    Sage,
    Rubine,
}

impl ColorFilter {
    /// Preset catalog, in menu order.
    pub const ALL: [ColorFilter; 50] = [
        ColorFilter::Vintage,
        ColorFilter::Noir,
        ColorFilter::Warm,
        ColorFilter::Cool,
        ColorFilter::Fade,
        ColorFilter::Punch,
        ColorFilter::Cinematic,
        ColorFilter::Dreamy,
        ColorFilter::Retro,
        ColorFilter::Neon,
        ColorFilter::Mono,
        ColorFilter::Summer,
        ColorFilter::Cyberpunk,
        ColorFilter::Portrait,
        ColorFilter::Film,
        ColorFilter::Moody,
        ColorFilter::Sunset,
        ColorFilter::Arctic,
        ColorFilter::Emerald,
        ColorFilter::Rose,
        ColorFilter::Coffee,
        ColorFilter::Chrome,
        ColorFilter::Dreamcore,
        ColorFilter::Lomo,
        ColorFilter::Matrix,
        ColorFilter::Amber,
        ColorFilter::Glacier,
        ColorFilter::Cocoa,
        ColorFilter::Lavender,
        ColorFilter::Citrus,
        ColorFilter::Steel,
        ColorFilter::Sangria,
        ColorFilter::Jade,
        ColorFilter::Sakura,
        ColorFilter::Cobalt,
        ColorFilter::Rust,
        ColorFilter::Moss,
        ColorFilter::Denim,
        ColorFilter::Peach,
        ColorFilter::Plum,
        ColorFilter::Sand,
        ColorFilter::Forest,
        ColorFilter::Ice,
        ColorFilter::Lava,
        ColorFilter::Storm,
        ColorFilter::Tangerine,
        ColorFilter::Opal,
        ColorFilter::Onyx,
        ColorFilter::Sage,
        ColorFilter::Rubine,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ColorFilter::Vintage => "Vintage",
            ColorFilter::Noir => "Noir",
            ColorFilter::Warm => "Warm",
            ColorFilter::Cool => "Cool",
            ColorFilter::Fade => "Fade",
            ColorFilter::Punch => "Punch",
            ColorFilter::Cinematic => "Cinematic",
            ColorFilter::Dreamy => "Dreamy",
            ColorFilter::Retro => "Retro",
            ColorFilter::Neon => "Neon",
            ColorFilter::Mono => "Mono",
            ColorFilter::Summer => "Summer",
            ColorFilter::Cyberpunk => "Cyberpunk",
            ColorFilter::Portrait => "Portrait",
            ColorFilter::Film => "Film",
            ColorFilter::Moody => "Moody",
            ColorFilter::Sunset => "Sunset",
            ColorFilter::Arctic => "Arctic",
            ColorFilter::Emerald => "Emerald",
            ColorFilter::Rose => "Rose",
            ColorFilter::Coffee => "Coffee",
            ColorFilter::Chrome => "Chrome",
            ColorFilter::Dreamcore => "Dreamcore",
            ColorFilter::Lomo => "Lomo",
            ColorFilter::Matrix => "Matrix",
            ColorFilter::Amber => "Amber",
            ColorFilter::Glacier => "Glacier",
            ColorFilter::Cocoa => "Cocoa",
            ColorFilter::Lavender => "Lavender",
            ColorFilter::Citrus => "Citrus",
            ColorFilter::Steel => "Steel",
            ColorFilter::Sangria => "Sangria",
            ColorFilter::Jade => "Jade",
            ColorFilter::Sakura => "Sakura",
            ColorFilter::Cobalt => "Cobalt",
            ColorFilter::Rust => "Rust",
            ColorFilter::Moss => "Moss",
            ColorFilter::Denim => "Denim",
            ColorFilter::Peach => "Peach",
            ColorFilter::Plum => "Plum",
            ColorFilter::Sand => "Sand",
            ColorFilter::Forest => "Forest",
            ColorFilter::Ice => "Ice",
            ColorFilter::Lava => "Lava",
            ColorFilter::Storm => "Storm",
            ColorFilter::Tangerine => "Tangerine",
            ColorFilter::Opal => "Opal",
            ColorFilter::Onyx => "Onyx",
            ColorFilter::Sage => "Sage",
            ColorFilter::Rubine => "Rubine",
        }
    }

    /// Applies the look at `strength` in `0..=1`: 0 keeps the original pixel,
    /// 1 is the full look, in between is a smooth blend (UI intensity slider).
    pub fn apply_at(self, rgb: [u8; 3], strength: f32) -> [u8; 3] {
        let t = strength.clamp(0.0, 1.0);
        let full = self.apply(rgb);
        [0, 1, 2].map(|i| (rgb[i] as f32 + (full[i] as f32 - rgb[i] as f32) * t).round() as u8)
    }

    /// Applies the look to one RGB pixel.
    pub fn apply(self, rgb: [u8; 3]) -> [u8; 3] {
        let [r, g, b] = rgb.map(|c| c as f32 / 255.0);
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        let (r, g, b) = match self {
            // Muted warm shadows, lifted blacks, a touch of sepia.
            ColorFilter::Vintage => {
                let sepia = (
                    0.393 * r + 0.769 * g + 0.189 * b,
                    0.349 * r + 0.686 * g + 0.168 * b,
                    0.272 * r + 0.534 * g + 0.131 * b,
                );
                (sepia.0 * 0.85 + 0.08, sepia.1 * 0.85 + 0.06, sepia.2 * 0.85 + 0.05)
            }
            // Monochrome with a mild S-curve.
            ColorFilter::Noir => {
                let v = (luma - 0.5) * 1.15 + 0.5;
                (v, v, v)
            }
            // Golden hour: more red, slightly less blue.
            ColorFilter::Warm => (r * 1.10 + 0.03, g * 1.02, b * 0.88),
            // Daylight shade: more blue, less red.
            ColorFilter::Cool => (r * 0.88, g, b * 1.10 + 0.03),
            // Washed film: pull everything toward mid-gray.
            ColorFilter::Fade => (
                0.5 + (r - 0.5) * 0.72 + 0.10,
                0.5 + (g - 0.5) * 0.72 + 0.10,
                0.5 + (b - 0.5) * 0.72 + 0.10,
            ),
            // Saturated, contrasty: push away from luma.
            ColorFilter::Punch => {
                let c =
                    (luma + (r - luma) * 1.45, luma + (g - luma) * 1.45, luma + (b - luma) * 1.45);
                ((c.0 - 0.5) * 1.08 + 0.5, (c.1 - 0.5) * 1.08 + 0.5, (c.2 - 0.5) * 1.08 + 0.5)
            }
            // Teal shadows, orange highlights.
            ColorFilter::Cinematic => {
                let shadow = 1.0 - luma;
                (r + 0.10 * shadow + 0.05 * luma, g + 0.02 * luma, b + 0.12 * shadow - 0.05 * luma)
            }
            // Soft haze: lifted blacks and a slight desaturation.
            ColorFilter::Dreamy => {
                let soft =
                    (luma + (r - luma) * 0.85, luma + (g - luma) * 0.85, luma + (b - luma) * 0.85);
                (soft.0 * 0.88 + 0.12, soft.1 * 0.88 + 0.12, soft.2 * 0.90 + 0.14)
            }
            // Faded warm film with a green cast.
            ColorFilter::Retro => (
                0.5 + (r - 0.5) * 0.8 + 0.08,
                0.5 + (g - 0.5) * 0.82 + 0.10,
                0.5 + (b - 0.5) * 0.7 + 0.02,
            ),
            // Electric saturation with a magenta kick.
            ColorFilter::Neon => {
                let c = (
                    luma + (r - luma) * 1.6 + 0.04,
                    luma + (g - luma) * 1.2,
                    luma + (b - luma) * 1.7 + 0.06,
                );
                (c.0, c.1, c.2)
            }
            // Hard monochrome.
            ColorFilter::Mono => {
                let v = (luma - 0.5) * 1.5 + 0.5;
                (v, v, v)
            }
            // Bright, sunny warmth.
            ColorFilter::Summer => (r * 1.12 + 0.05, g * 1.06 + 0.03, b * 0.9),
            // Magenta shadows, cyan highlights.
            ColorFilter::Cyberpunk => {
                let shadow = 1.0 - luma;
                let c = (
                    r + 0.18 * shadow - 0.06 * luma,
                    g - 0.04 * shadow,
                    b + 0.18 * luma + 0.10 * shadow,
                );
                (luma + (c.0 - luma) * 1.3, luma + (c.1 - luma) * 1.3, luma + (c.2 - luma) * 1.3)
            }
            // Gentle warm skin tones with soft contrast.
            ColorFilter::Portrait => (
                0.5 + (r - 0.5) * 1.05 + 0.03,
                0.5 + (g - 0.5) * 0.98 + 0.01,
                0.5 + (b - 0.5) * 0.92,
            ),
            // Soft film S-curve with slightly warm mids.
            ColorFilter::Film => {
                let s = |v: f32| v * v * (3.0 - 2.0 * v);
                (s(r) * 0.95 + 0.03, s(g) * 0.95 + 0.02, s(b) * 0.92 + 0.03)
            }
            // Dark, desaturated and cool.
            ColorFilter::Moody => {
                (0.4 + (r - 0.5) * 0.8, 0.4 + (g - 0.5) * 0.82, 0.45 + (b - 0.5) * 0.9)
            }
            // Orange-pink dusk.
            ColorFilter::Sunset => (r * 1.1 + 0.06, g * 0.92 + 0.02, b * 0.85 + 0.05),
            // Icy bright blue.
            ColorFilter::Arctic => (r * 0.9 + 0.03, g * 1.0 + 0.03, b * 1.12 + 0.06),
            // Green push.
            ColorFilter::Emerald => (r * 0.88, g * 1.12 + 0.02, b * 0.95),
            // Rose lift.
            ColorFilter::Rose => (r * 1.1 + 0.04, g * 0.95, b * 1.02),
            // Warm brown.
            ColorFilter::Coffee => (r * 0.92 + 0.04, g * 0.82 + 0.02, b * 0.7 + 0.01),
            // High-contrast cool metallic.
            ColorFilter::Chrome => {
                let c = (0.5 + (r - 0.5) * 1.3, 0.5 + (g - 0.5) * 1.3, 0.5 + (b - 0.5) * 1.35);
                (c.0 * 0.95, c.1 * 0.98, c.2 * 1.0)
            }
            // Pastel haze.
            ColorFilter::Dreamcore => (
                0.5 + (r - 0.5) * 0.7 + 0.14,
                0.5 + (g - 0.5) * 0.7 + 0.12,
                0.5 + (b - 0.5) * 0.75 + 0.16,
            ),
            // Punchy warm - the lomo look.
            ColorFilter::Lomo => {
                let c = (luma + (r - luma) * 1.5, luma + (g - luma) * 1.5, luma + (b - luma) * 1.5);
                ((c.0 - 0.5) * 1.2 + 0.5 + 0.02, (c.1 - 0.5) * 1.2 + 0.5, (c.2 - 0.5) * 1.2 + 0.5)
            }
            // Green monochrome terminal.
            ColorFilter::Matrix => {
                let v = luma * 1.1;
                (v * 0.3, v, v * 0.35)
            }
            // Amber monochrome.
            ColorFilter::Amber => {
                let v = luma * 1.05;
                (v, v * 0.7, v * 0.3)
            }
            ColorFilter::Glacier => (r * 0.92, g + 0.02, b * 1.1 + 0.05),
            ColorFilter::Cocoa => (r * 0.95 + 0.05, g * 0.85, b * 0.75),
            ColorFilter::Lavender => (r * 1.02 + 0.05, g * 0.96, b * 1.05 + 0.06),
            ColorFilter::Citrus => (r * 1.08 + 0.03, g * 1.08 + 0.03, b * 0.85),
            ColorFilter::Steel => {
                (0.5 + (r - 0.5) * 0.8, 0.5 + (g - 0.5) * 0.85, 0.5 + (b - 0.5) * 0.95)
            }
            ColorFilter::Sangria => (r * 1.12, g * 0.85, b * 0.9),
            ColorFilter::Jade => (r * 0.85, g * 1.1 + 0.02, b * 0.95),
            ColorFilter::Sakura => (r * 1.08 + 0.06, g * 0.98 + 0.04, b * 1.02 + 0.05),
            ColorFilter::Cobalt => (r * 0.85, g * 0.95, b * 1.15 + 0.03),
            ColorFilter::Rust => (r * 1.05 + 0.05, g * 0.85, b * 0.7),
            ColorFilter::Moss => (r * 0.92, g * 1.02, b * 0.85),
            ColorFilter::Denim => (r * 0.9, g * 0.98, b * 1.08),
            ColorFilter::Peach => (r * 1.1 + 0.05, g + 0.02, b * 0.92),
            ColorFilter::Plum => (r * 1.05, g * 0.88, b * 1.1),
            ColorFilter::Sand => (r * 1.05 + 0.04, g + 0.02, b * 0.88),
            ColorFilter::Forest => (r * 0.88, g * 1.08, b * 0.9),
            ColorFilter::Ice => (
                0.5 + (r - 0.5) * 0.9,
                0.5 + (g - 0.5) * 0.95 + 0.03,
                0.5 + (b - 0.5) * 1.05 + 0.05,
            ),
            ColorFilter::Lava => {
                (luma + (r - luma) * 1.5, luma + (g - luma) * 1.1, luma + (b - luma) * 0.9)
            }
            ColorFilter::Storm => (r * 0.85, g * 0.9, b * 1.02),
            ColorFilter::Tangerine => (r * 1.12 + 0.05, g * 0.95 + 0.02, b * 0.8),
            ColorFilter::Opal => (r * 1.02 + 0.08, g * 1.02 + 0.06, b * 1.06 + 0.08),
            ColorFilter::Onyx => {
                let v = (luma - 0.5) * 1.8 + 0.45;
                (v, v, v)
            }
            ColorFilter::Sage => (r * 0.95, g * 1.04, b * 0.94),
            ColorFilter::Rubine => (r * 1.15, g * 0.9, b * 0.95),
        };
        let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [to_u8(r), to_u8(g), to_u8(b)]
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
#[serde(default)]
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
#[serde(default)]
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
#[serde(default)]
pub struct HslAdjust {
    pub hue_deg: f32,
    pub saturation: f32,
    pub luminance: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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
#[serde(default)]
pub struct ColorGrade {
    pub wheels: ColorWheels,
    pub curves: ColorCurves,
    pub hsl: HslAdjust,
    pub white_balance: WhiteBalance,
    pub log_to_rec709: bool,
    pub camera_lut: Option<String>,
    pub hdr10: Option<Hdr10Metadata>,
    /// Optional one-tap look applied at render time.
    #[serde(default)]
    pub filter: Option<ColorFilter>,
    /// Look intensity in `0..=1`.
    #[serde(default = "default_filter_strength")]
    pub filter_strength: f32,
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

    #[test]
    fn color_filters_are_bounded_deterministic_and_distinct() {
        let samples = [[0u8, 0, 0], [128, 128, 128], [255, 255, 255], [200, 40, 90], [15, 200, 60]];
        for filter in ColorFilter::ALL {
            for px in samples {
                assert_eq!(filter.apply(px), filter.apply(px), "{filter:?} must be deterministic");
            }
        }
        // Noir is monochrome; Warm is warmer than Cool on a neutral gray.
        let noir = ColorFilter::Noir.apply([200, 40, 90]);
        assert!(noir[0] == noir[1] && noir[1] == noir[2]);
        let warm = ColorFilter::Warm.apply([128, 128, 128]);
        let cool = ColorFilter::Cool.apply([128, 128, 128]);
        assert!(warm[0] > cool[0] && warm[2] < cool[2]);
        // Fade lifts pure black.
        assert!(ColorFilter::Fade.apply([0, 0, 0])[0] > 40);
        // Catalog names are unique.
        let names: std::collections::BTreeSet<_> =
            ColorFilter::ALL.iter().map(|f| f.name()).collect();
        assert_eq!(names.len(), ColorFilter::ALL.len());
    }

    #[test]
    fn shipped_lut_pack_loads_roundtrips_and_applies() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/catalog/luts");
        let mut count = 0;
        let mut fingerprints = std::collections::BTreeSet::new();
        let mut entries: Vec<_> = std::fs::read_dir(&dir)
            .expect("assets/catalog/luts must exist")
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "cube"))
            .collect();
        entries.sort();
        assert!(entries.len() >= 50, "expected at least 50 LUTs, got {}", entries.len());
        for path in &entries {
            let text = std::fs::read_to_string(path).unwrap();
            let lut = Lut3d::from_cube(&text)
                .unwrap_or_else(|e| panic!("{} must parse: {e}", path.display()));
            assert_eq!(lut.size, 17, "{}", path.display());
            assert!(lut.title.is_some());

            // Endpoints map exactly to the stored corner entries.
            assert_eq!(lut.apply([0.0, 0.0, 0.0]), lut.entries[0]);
            assert_eq!(lut.apply([1.0, 1.0, 1.0]), lut.entries[lut.entries.len() - 1]);
            // Out-of-range components clamp instead of panicking.
            assert_eq!(lut.apply([-1.0, 2.0, 0.5]), lut.apply([0.0, 1.0, 0.5]));

            // Deterministic, bounded 8-bit output.
            for px in [[0u8, 0, 0], [128, 64, 200], [255, 255, 255], [10, 250, 30]] {
                let out = lut.apply_u8(px);
                assert_eq!(out, lut.apply_u8(px));
            }

            // The text form round-trips through the parser.
            let again = Lut3d::from_cube(&lut.to_cube()).unwrap();
            assert_eq!(again.size, lut.size);

            // No two shipped LUTs may have identical content.
            let fingerprint: u64 =
                lut.entries.iter().flat_map(|e| e.iter()).fold(0xcbf29ce484222325u64, |h, v| {
                    (h ^ v.to_bits() as u64).wrapping_mul(0x100000001b3)
                });
            assert!(fingerprints.insert(fingerprint), "{} duplicates another LUT", path.display());
            count += 1;
        }
        assert_eq!(count, entries.len());
    }

    #[test]
    fn filters_are_pairwise_distinct_and_smooth() {
        let samples = [
            [0u8, 0, 0],
            [32, 64, 96],
            [128, 128, 128],
            [200, 40, 90],
            [15, 200, 60],
            [255, 255, 255],
        ];
        // No two filters may produce the same output on every sample.
        for (i, a) in ColorFilter::ALL.iter().enumerate() {
            for b in &ColorFilter::ALL[i + 1..] {
                let identical = samples.iter().all(|&px| a.apply(px) == b.apply(px));
                assert!(!identical, "{a:?} and {b:?} behave identically - duplicate look");
            }
        }
        // Intensity is a smooth slider: 0 = original, 1 = full look, monotone.
        for filter in ColorFilter::ALL {
            for px in samples {
                assert_eq!(filter.apply_at(px, 0.0), px, "{filter:?} at 0 must be a no-op");
                assert_eq!(filter.apply_at(px, 1.0), filter.apply(px));
                let mid = filter.apply_at(px, 0.5);
                let (lo, hi) = (px[0].min(filter.apply(px)[0]), px[0].max(filter.apply(px)[0]));
                assert!(
                    (lo..=hi).contains(&mid[0]),
                    "{filter:?}: half strength must sit between original and full"
                );
                assert_eq!(filter.apply_at(px, -1.0), px);
                assert_eq!(filter.apply_at(px, 2.0), filter.apply(px));
            }
        }
    }
}
