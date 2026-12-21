//! freecuts-gpu: headless wgpu compositor for FreeCuts.
//!
//! The GPU half of the preview/export compositor (#37): a headless device (no
//! window needed; software Vulkan works), a layer compositor with blend modes,
//! masks and effect shaders, and an offscreen RGBA8 target read back for golden
//! tests.
//!
//! Frames never live on the GC heap: layers are GPU textures and the readback is
//! a mapped buffer, exactly like the production path.

use bytemuck::{Pod, Zeroable};

/// Blend modes implemented so far (12 of the 25 in the parity matrix).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum BlendMode {
    Normal = 0,
    Multiply = 1,
    Screen = 2,
    Overlay = 3,
    Darken = 4,
    Lighten = 5,
    ColorDodge = 6,
    ColorBurn = 7,
    HardLight = 8,
    SoftLight = 9,
    Difference = 10,
    Exclusion = 11,
    Hue = 12,
    Saturation = 13,
    Color = 14,
    Luminosity = 15,
    LinearBurn = 16,
    LinearDodge = 17,
    VividLight = 18,
    LinearLight = 19,
    PinLight = 20,
    HardMix = 21,
    Subtract = 22,
    Divide = 23,
    DarkerColor = 24,
    LighterColor = 25,
}

impl BlendMode {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => BlendMode::Multiply,
            2 => BlendMode::Screen,
            3 => BlendMode::Overlay,
            4 => BlendMode::Darken,
            5 => BlendMode::Lighten,
            6 => BlendMode::ColorDodge,
            7 => BlendMode::ColorBurn,
            8 => BlendMode::HardLight,
            9 => BlendMode::SoftLight,
            10 => BlendMode::Difference,
            11 => BlendMode::Exclusion,
            12 => BlendMode::Hue,
            13 => BlendMode::Saturation,
            14 => BlendMode::Color,
            15 => BlendMode::Luminosity,
            16 => BlendMode::LinearBurn,
            17 => BlendMode::LinearDodge,
            18 => BlendMode::VividLight,
            19 => BlendMode::LinearLight,
            20 => BlendMode::PinLight,
            21 => BlendMode::HardMix,
            22 => BlendMode::Subtract,
            23 => BlendMode::Divide,
            24 => BlendMode::DarkerColor,
            25 => BlendMode::LighterColor,
            _ => BlendMode::Normal,
        }
    }
}

/// RGBA color in 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Rgba { r, g, b, a }
    }

    pub const BLACK: Rgba = Rgba::new(0.0, 0.0, 0.0, 1.0);
    pub const WHITE: Rgba = Rgba::new(1.0, 1.0, 1.0, 1.0);
}

/// Mask shape on the top layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum MaskShape {
    Rect = 0,
    Ellipse = 1,
    /// Mask by the top layer's luminance. `x0` is the threshold.
    Luma = 2,
    /// Mask by distance from a target color. `x0..x1` is the target RGB,
    /// `y1` the tolerance.
    Color = 3,
    /// Use the top layer's own alpha channel as the matte.
    Alpha = 4,
    /// Arbitrary polygon (up to 16 points) with feathered edges.
    Freeform = 5,
}

/// Normalized mask region (0..=1 in both axes) with feather and inversion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mask {
    pub shape: MaskShape,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    /// Soft edge width in normalized units (0 = hard).
    pub feather: f32,
    pub invert: bool,
    /// Polygon points for `Freeform`, normalized 0..=1.
    pub poly: [[f32; 2]; 16],
    pub poly_count: u32,
}

impl Mask {
    pub fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Mask {
            shape: MaskShape::Rect,
            x0,
            y0,
            x1,
            y1,
            feather: 0.0,
            invert: false,
            poly: [[0.0; 2]; 16],
            poly_count: 0,
        }
    }

    pub fn ellipse(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Mask {
            shape: MaskShape::Ellipse,
            x0,
            y0,
            x1,
            y1,
            feather: 0.0,
            invert: false,
            poly: [[0.0; 2]; 16],
            poly_count: 0,
        }
    }

    pub fn luma(threshold: f32) -> Self {
        Mask {
            shape: MaskShape::Luma,
            x0: threshold,
            y0: 0.0,
            x1: 1.0,
            y1: 1.0,
            feather: 0.0,
            invert: false,
            poly: [[0.0; 2]; 16],
            poly_count: 0,
        }
    }

    pub fn color(target: [f32; 3], tolerance: f32) -> Self {
        Mask {
            shape: MaskShape::Color,
            x0: target[0],
            y0: target[1],
            x1: target[2],
            y1: tolerance,
            feather: 0.0,
            invert: false,
            poly: [[0.0; 2]; 16],
            poly_count: 0,
        }
    }

    pub fn freeform(points: &[[f32; 2]]) -> Self {
        assert!(!points.is_empty() && points.len() <= 16, "freeform mask needs 1..=16 points");
        let mut poly = [[0.0f32; 2]; 16];
        for (i, p) in points.iter().enumerate() {
            poly[i] = *p;
        }
        Mask {
            shape: MaskShape::Freeform,
            x0: 0.0,
            y0: 0.0,
            x1: 1.0,
            y1: 1.0,
            feather: 0.0,
            invert: false,
            poly,
            poly_count: points.len() as u32,
        }
    }

    pub fn with_feather(mut self, feather: f32) -> Self {
        self.feather = feather;
        self
    }

    pub fn inverted(mut self) -> Self {
        self.invert = true;
        self
    }
}

/// Everything about one top layer: blending, mask, effect and opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerOptions {
    pub mode: BlendMode,
    pub mask: Option<Mask>,
    pub effect: Effect,
    /// 0..=1, multiplies mask coverage.
    pub opacity: f32,
}

impl Default for LayerOptions {
    fn default() -> Self {
        LayerOptions { mode: BlendMode::Normal, mask: None, effect: Effect::None, opacity: 1.0 }
    }
}

/// Effect shader applied to the top layer before blending.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    None,
    Vignette { strength: f32 },
    Grain { seed: u32, amount: f32 },
    Sharpen { amount: f32 },
    ChromaAberration { amount: f32 },
    Glitch { amount: f32 },
    Vhs { amount: f32 },
    Ripple { amount: f32 },
    Bloom { amount: f32 },
    Halation { amount: f32 },
    Pixelate { amount: f32 },
    Posterize { amount: f32 },
    Scanlines { amount: f32 },
    Duotone { amount: f32 },
    Mirror { amount: f32 },
    Kaleidoscope { amount: f32 },
    Twirl { amount: f32 },
    Bulge { amount: f32 },
    Edge { amount: f32 },
    Emboss { amount: f32 },
    Blur { amount: f32 },
    Threshold { amount: f32 },
    NightVision { amount: f32 },
    SepiaTone { amount: f32 },
}

impl Effect {
    /// Every effect, for catalogs and tests.
    pub const ALL: [Effect; 24] = [
        Effect::None,
        Effect::Vignette { strength: 0.5 },
        Effect::Grain { seed: 1, amount: 0.5 },
        Effect::Sharpen { amount: 0.5 },
        Effect::ChromaAberration { amount: 0.5 },
        Effect::Glitch { amount: 0.5 },
        Effect::Vhs { amount: 0.5 },
        Effect::Ripple { amount: 0.5 },
        Effect::Bloom { amount: 0.5 },
        Effect::Halation { amount: 0.5 },
        Effect::Pixelate { amount: 0.5 },
        Effect::Posterize { amount: 0.5 },
        Effect::Scanlines { amount: 0.5 },
        Effect::Duotone { amount: 0.5 },
        Effect::Mirror { amount: 0.5 },
        Effect::Kaleidoscope { amount: 0.5 },
        Effect::Twirl { amount: 0.5 },
        Effect::Bulge { amount: 0.5 },
        Effect::Edge { amount: 0.5 },
        Effect::Emboss { amount: 0.5 },
        Effect::Blur { amount: 0.5 },
        Effect::Threshold { amount: 0.5 },
        Effect::NightVision { amount: 0.5 },
        Effect::SepiaTone { amount: 0.5 },
    ];

    fn kind(self) -> u32 {
        match self {
            Effect::None => 0,
            Effect::Vignette { .. } => 1,
            Effect::Grain { .. } => 2,
            Effect::Sharpen { .. } => 3,
            Effect::ChromaAberration { .. } => 4,
            Effect::Glitch { .. } => 5,
            Effect::Vhs { .. } => 6,
            Effect::Ripple { .. } => 7,
            Effect::Bloom { .. } => 8,
            Effect::Halation { .. } => 9,
            Effect::Pixelate { .. } => 10,
            Effect::Posterize { .. } => 11,
            Effect::Scanlines { .. } => 12,
            Effect::Duotone { .. } => 13,
            Effect::Mirror { .. } => 14,
            Effect::Kaleidoscope { .. } => 15,
            Effect::Twirl { .. } => 16,
            Effect::Bulge { .. } => 17,
            Effect::Edge { .. } => 18,
            Effect::Emboss { .. } => 19,
            Effect::Blur { .. } => 20,
            Effect::Threshold { .. } => 21,
            Effect::NightVision { .. } => 22,
            Effect::SepiaTone { .. } => 23,
        }
    }

    fn amount(self) -> f32 {
        match self {
            Effect::None => 0.0,
            Effect::Vignette { strength } => strength,
            Effect::Grain { amount, .. } => amount,
            Effect::Sharpen { amount } => amount,
            Effect::ChromaAberration { amount } => amount,
            Effect::Glitch { amount } => amount,
            Effect::Vhs { amount } => amount,
            Effect::Ripple { amount } => amount,
            Effect::Bloom { amount } => amount,
            Effect::Halation { amount } => amount,
            Effect::Pixelate { amount } => amount,
            Effect::Posterize { amount } => amount,
            Effect::Scanlines { amount } => amount,
            Effect::Duotone { amount } => amount,
            Effect::Mirror { amount } => amount,
            Effect::Kaleidoscope { amount } => amount,
            Effect::Twirl { amount } => amount,
            Effect::Bulge { amount } => amount,
            Effect::Edge { amount } => amount,
            Effect::Emboss { amount } => amount,
            Effect::Blur { amount } => amount,
            Effect::Threshold { amount } => amount,
            Effect::NightVision { amount } => amount,
            Effect::SepiaTone { amount } => amount,
        }
    }

    fn seed(self) -> u32 {
        match self {
            Effect::Grain { seed, .. } => seed,
            _ => 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Params {
    bottom: [f32; 4],
    mask_rect: [f32; 4],
    mode: u32,
    mask_kind: u32,
    invert: u32,
    effect_kind: u32,
    feather: f32,
    amount: f32,
    seed: u32,
    opacity: f32,
    texel: [f32; 2],
    _pad1: [u32; 2],
    poly: [[f32; 4]; 16],
    poly_count: u32,
    _pad_poly: [u32; 3],
}

const SHADER: &str = r#"
struct Params {
    bottom: vec4<f32>,
    mask_rect: vec4<f32>,
    mode: u32,
    mask_kind: u32,
    invert: u32,
    effect_kind: u32,
    feather: f32,
    amount: f32,
    seed: u32,
    opacity: f32,
    texel: vec2<f32>,
    _pad1: vec2<u32>,
    poly: array<vec4<f32>, 16>,
    poly_count: u32,
    _pad_polya: u32,
    _pad_polyb: u32,
    _pad_polyc: u32,
};
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var top_tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

struct VertexOutput {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VertexOutput {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    var out: VertexOutput;
    out.pos = vec4<f32>(positions[i], 0.0, 1.0);
    out.uv = vec2<f32>(positions[i].x * 0.5 + 0.5, 0.5 - positions[i].y * 0.5);
    return out;
}

fn sample_top(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(top_tex, samp, uv, 0.0).rgb;
}

fn sample_top_rgba(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(top_tex, samp, uv, 0.0);
}

fn hash21(p: vec2<f32>, seed: u32) -> f32 {
    var q = vec2<u32>(vec2<i32>(floor(p)));
    var h = q.x * 374761393u + q.y * 668265263u + seed * 2246822519u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    h = h ^ (h >> 16u);
    return f32(h & 0xffffu) / 65535.0;
}

fn glow(uv: vec2<f32>) -> vec3<f32> {
    var acc = vec3<f32>(0.0);
    for (var i = 1; i <= 4; i++) {
        let o = f32(i) * 4.0 * p.texel.x;
        let oy = f32(i) * 4.0 * p.texel.y;
        acc += max(sample_top(uv + vec2<f32>(o, 0.0)) - vec3<f32>(0.6), vec3<f32>(0.0));
        acc += max(sample_top(uv - vec2<f32>(o, 0.0)) - vec3<f32>(0.6), vec3<f32>(0.0));
        acc += max(sample_top(uv + vec2<f32>(0.0, oy)) - vec3<f32>(0.6), vec3<f32>(0.0));
        acc += max(sample_top(uv - vec2<f32>(0.0, oy)) - vec3<f32>(0.6), vec3<f32>(0.0));
    }
    return acc * 0.25;
}

fn apply_effect(uv: vec2<f32>) -> vec3<f32> {
    var c = sample_top(uv);
    switch p.effect_kind {
        case 1u: {
            let d = distance(uv, vec2<f32>(0.5)) * 1.4142;
            c = c * (1.0 - p.amount * smoothstep(0.3, 1.0, d));
        }
        case 2u: {
            let n = hash21(uv * 1024.0, p.seed) - 0.5;
            c = c + vec3<f32>(n * p.amount);
        }
        case 3u: {
            let dx = vec2<f32>(p.texel.x, 0.0);
            let dy = vec2<f32>(0.0, p.texel.y);
            let n = sample_top(uv + dx) + sample_top(uv - dx)
                  + sample_top(uv + dy) + sample_top(uv - dy);
            c = c * (1.0 + 4.0 * p.amount) - n * p.amount;
        }
        case 4u: {
            // Red samples toward the left, blue toward the right.
            let off = vec2<f32>(p.amount * p.texel.x * 8.0, 0.0);
            c = vec3<f32>(sample_top(uv - off).r, c.g, sample_top(uv + off).b);
        }
        case 5u: {
            // Glitch: per-row horizontal displacement + RGB split.
            let row = floor(uv.y * 24.0);
            let shift = (hash21(vec2<f32>(row, 0.0), 1u) - 0.5) * 0.2 * p.amount;
            let uv2 = vec2<f32>(clamp(uv.x + shift, 0.0, 1.0), uv.y);
            let off = vec2<f32>(p.texel.x * 3.0 * p.amount, 0.0);
            c = vec3<f32>(sample_top(uv2 + off).r, sample_top(uv2).g, sample_top(uv2 - off).b);
        }
        case 6u: {
            // VHS: per-scanline jitter, chroma smear and scanlines.
            let line = floor(uv.y * 240.0);
            let jitter = (hash21(vec2<f32>(line, 1.0), 1u) - 0.5) * p.amount * 0.01;
            let uv2 = vec2<f32>(clamp(uv.x + jitter, 0.0, 1.0), uv.y);
            let chroma = vec2<f32>(p.texel.x * 4.0 * p.amount, 0.0);
            let scan = 0.9 + 0.1 * sin(uv.y * 800.0);
            c = vec3<f32>(sample_top(uv2 + chroma).r, sample_top(uv2).g, sample_top(uv2 - chroma).b) * scan;
        }
        case 8u: {
            // Bloom: ring-sampled glow from bright areas.
            let acc = glow(uv);
            c = c + acc * p.amount;
        }
        case 9u: {
            // Halation: warm-tinted glow, like light bleeding through film.
            let acc = glow(uv);
            c = c + acc * p.amount * vec3<f32>(1.0, 0.55, 0.25);
        }
        case 14u: {
            // Mirror: fold the left half onto the right.
            let uv2 = vec2<f32>(select(1.0 - uv.x, uv.x, uv.x < 0.5), uv.y);
            c = mix(c, sample_top(uv2), clamp(p.amount, 0.0, 1.0));
        }
        case 15u: {
            // Kaleidoscope: polar fold into six wedges.
            let d = uv - vec2<f32>(0.5);
            let radius = length(d);
            let angle = atan2(d.y, d.x);
            let wedge = 6.2831853 / 6.0;
            let folded = abs(angle % wedge - wedge * 0.5);
            let uv2 = vec2<f32>(0.5) + vec2<f32>(cos(folded), sin(folded)) * radius;
            c = mix(c, sample_top(clamp(uv2, vec2<f32>(0.0), vec2<f32>(1.0))), p.amount);
        }
        case 16u: {
            // Twirl: rotate more toward the center.
            let d = uv - vec2<f32>(0.5);
            let radius = length(d);
            let angle = p.amount * 4.0 * (1.0 - smoothstep(0.0, 0.5, radius));
            let cs = cos(angle);
            let sn = sin(angle);
            let uv2 = vec2<f32>(0.5) + vec2<f32>(d.x * cs - d.y * sn, d.x * sn + d.y * cs);
            c = sample_top(clamp(uv2, vec2<f32>(0.0), vec2<f32>(1.0)));
        }
        case 17u: {
            // Bulge: magnify the center, pinch the rim.
            let d = (uv - vec2<f32>(0.5)) * 2.0;
            let r2 = dot(d, d);
            let uv2 = vec2<f32>(0.5) + d * (1.0 + p.amount * (1.0 - r2) * 0.5) * 0.5;
            c = sample_top(clamp(uv2, vec2<f32>(0.0), vec2<f32>(1.0)));
        }
        case 18u: {
            // Edge: central-difference gradient magnitude.
            let lw = vec3<f32>(0.299, 0.587, 0.114);
            let dx = vec2<f32>(p.texel.x, 0.0);
            let dy = vec2<f32>(0.0, p.texel.y);
            let gx = dot(sample_top(uv + dx) - sample_top(uv - dx), lw);
            let gy = dot(sample_top(uv + dy) - sample_top(uv - dy), lw);
            let edge = clamp(length(vec2<f32>(gx, gy)) * 4.0, 0.0, 1.0);
            c = mix(c, vec3<f32>(edge), clamp(p.amount, 0.0, 1.0));
        }
        case 19u: {
            // Emboss: diagonal difference added back as relief.
            let lw = vec3<f32>(0.299, 0.587, 0.114);
            let step = (p.texel.x + p.texel.y) * 0.5;
            let diff = dot(
                sample_top(uv + vec2<f32>(step, step)) - sample_top(uv - vec2<f32>(step, step)),
                lw
            );
            c = clamp(c + vec3<f32>(diff * p.amount * 2.0), vec3<f32>(0.0), vec3<f32>(1.0));
        }
        case 20u: {
            // Blur: four-tap box.
            let d = p.texel * clamp(p.amount, 0.0, 1.0) * 6.0;
            let acc = sample_top(uv + vec2<f32>(d.x, 0.0)) + sample_top(uv - vec2<f32>(d.x, 0.0))
                    + sample_top(uv + vec2<f32>(0.0, d.y)) + sample_top(uv - vec2<f32>(0.0, d.y));
            c = mix(c, acc * 0.25, clamp(p.amount, 0.0, 1.0));
        }
        case 21u: {
            // Threshold: hard luma cut.
            let y = dot(c, vec3<f32>(0.299, 0.587, 0.114));
            let edge = mix(0.2, 0.8, clamp(p.amount, 0.0, 1.0));
            c = vec3<f32>(select(0.0, 1.0, y > edge));
        }
        case 22u: {
            // Night vision: green gain, noise and a soft scope vignette.
            let y = dot(c, vec3<f32>(0.299, 0.587, 0.114));
            let n = (hash21(uv * 512.0, p.seed) - 0.5) * 0.2;
            let scope = 1.0 - smoothstep(0.4, 0.9, distance(uv, vec2<f32>(0.5)));
            c = vec3<f32>(0.05, 0.9, 0.15) * clamp(y * 1.4 + n, 0.0, 1.0)
                * mix(1.0, scope, clamp(p.amount, 0.0, 1.0));
        }
        case 23u: {
            // Sepia tone: classic warm monochrome mix.
            let s = vec3<f32>(
                dot(c, vec3<f32>(0.393, 0.769, 0.189)),
                dot(c, vec3<f32>(0.349, 0.686, 0.168)),
                dot(c, vec3<f32>(0.272, 0.534, 0.131))
            );
            c = mix(c, s, clamp(p.amount, 0.0, 1.0));
        }
        case 10u: {
            // Pixelate: snap the sample to a block grid.
            let blocks = mix(256.0, 12.0, clamp(p.amount, 0.0, 1.0));
            let grid = floor(uv * blocks) / blocks + 0.5 / blocks;
            c = sample_top(grid);
        }
        case 11u: {
            // Posterize: fewer color levels.
            let levels = mix(16.0, 3.0, clamp(p.amount, 0.0, 1.0));
            c = floor(c * levels + 0.5) / levels;
        }
        case 12u: {
            // Scanlines: darken alternate CRT lines.
            let line = 0.5 + 0.5 * sin(uv.y * 900.0);
            c = c * (1.0 - p.amount * 0.5 * line);
        }
        case 13u: {
            // Duotone: map luma onto a shadow-to-highlight two-color ramp.
            let y = dot(c, vec3<f32>(0.299, 0.587, 0.114));
            let shadow = vec3<f32>(0.10, 0.06, 0.25);
            let light = vec3<f32>(1.0, 0.72, 0.35);
            c = mix(c, mix(shadow, light, y), p.amount);
        }
        case 7u: {
            // Ripple: radial sinusoidal warp.
            let d = uv - vec2<f32>(0.5);
            let r = length(d);
            let wave = sin(r * 60.0) * p.amount * 0.05;
            let uv2 = clamp(uv + normalize(d + vec2<f32>(1e-6)) * wave, vec2<f32>(0.0), vec2<f32>(1.0));
            c = sample_top(uv2);
        }
        default: {}
    }
    return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn dodge(b: f32, t: f32) -> f32 {
    if b <= 0.0 { return 0.0; }
    if t >= 1.0 { return 1.0; }
    return min(1.0, b / (1.0 - t));
}

fn burn(b: f32, t: f32) -> f32 {
    if b >= 1.0 { return 1.0; }
    if t <= 0.0 { return 0.0; }
    return 1.0 - min(1.0, (1.0 - b) / t);
}

fn soft(b: f32, t: f32) -> f32 {
    var d: f32;
    if b <= 0.25 {
        d = ((16.0 * b - 12.0) * b + 4.0) * b;
    } else {
        d = sqrt(b);
    }
    if t <= 0.5 {
        return b - (1.0 - 2.0 * t) * b * (1.0 - b);
    }
    return b + (2.0 * t - 1.0) * (d - b);
}

fn dodge_v(b: vec3<f32>, t: vec3<f32>) -> vec3<f32> {
    var o: vec3<f32>;
    for (var i = 0; i < 3; i++) { o[i] = dodge(b[i], t[i]); }
    return o;
}

fn burn_v(b: vec3<f32>, t: vec3<f32>) -> vec3<f32> {
    var o: vec3<f32>;
    for (var i = 0; i < 3; i++) { o[i] = burn(b[i], t[i]); }
    return o;
}

fn soft_v(b: vec3<f32>, t: vec3<f32>) -> vec3<f32> {
    var o: vec3<f32>;
    for (var i = 0; i < 3; i++) { o[i] = soft(b[i], t[i]); }
    return o;
}

fn lum(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.3, 0.59, 0.11));
}

fn clip_color(c_in: vec3<f32>) -> vec3<f32> {
    var c = c_in;
    let l = lum(c);
    let n = min(min(c.r, c.g), c.b);
    let x = max(max(c.r, c.g), c.b);
    if n < 0.0 {
        c = l + (c - l) * l / (l - n);
    }
    if x > 1.0 {
        c = l + (c - l) * (1.0 - l) / (x - l);
    }
    return c;
}

fn set_lum(c: vec3<f32>, l: f32) -> vec3<f32> {
    return clip_color(c + (l - lum(c)));
}

fn sat(c: vec3<f32>) -> f32 {
    return max(max(c.r, c.g), c.b) - min(min(c.r, c.g), c.b);
}

fn set_sat(c: vec3<f32>, s: f32) -> vec3<f32> {
    let mn = min(min(c.r, c.g), c.b);
    let mx = max(max(c.r, c.g), c.b);
    let md = c.r + c.g + c.b - mn - mx;
    if mx <= mn {
        return vec3<f32>(0.0);
    }
    let mid2 = (md - mn) * s / (mx - mn);
    var o = c;
    for (var i = 0; i < 3; i++) {
        if c[i] >= mx {
            o[i] = s;
        } else if c[i] <= mn {
            o[i] = 0.0;
        } else {
            o[i] = mid2;
        }
    }
    return o;
}

fn seg_dist(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let ab = b - a;
    let len2 = max(dot(ab, ab), 1e-9);
    let t = clamp(dot(p - a, ab) / len2, 0.0, 1.0);
    return distance(p, a + ab * t);
}

fn polygon_coverage(uv: vec2<f32>, f: f32) -> f32 {
    let n = p.poly_count;
    if n < 3u {
        return 0.0;
    }
    var inside = false;
    var min_d = 1e9;
    for (var i = 0u; i < n; i++) {
        let a = p.poly[i].xy;
        let b = p.poly[(i + 1u) % n].xy;
        if ((a.y > uv.y) != (b.y > uv.y))
            && (uv.x < (b.x - a.x) * (uv.y - a.y) / (b.y - a.y) + a.x) {
            inside = !inside;
        }
        min_d = min(min_d, seg_dist(uv, a, b));
    }
    let signed = select(-min_d, min_d, inside);
    return smoothstep(-f, f, signed);
}

fn mask_coverage(uv: vec2<f32>, t4: vec4<f32>) -> f32 {
    let rect_min = p.mask_rect.xy;
    let rect_max = p.mask_rect.zw;
    // smoothstep with equal edges is undefined; keep a minimum softness.
    let f = max(p.feather, 0.0001);
    var cover: f32;
    if p.mask_kind == 1u {
        let center = (rect_min + rect_max) * 0.5;
        let radius = max((rect_max - rect_min) * 0.5, vec2<f32>(1e-5));
        let d = length((uv - center) / radius);
        cover = smoothstep(1.0 + f, 1.0 - f, d);
    } else if p.mask_kind == 2u {
        let l = lum(t4.rgb);
        cover = smoothstep(p.mask_rect.x - f, p.mask_rect.x + f, l);
    } else if p.mask_kind == 3u {
        let target_rgb = p.mask_rect.xyz;
        let tol = max(p.mask_rect.w, 0.0001);
        let d = distance(t4.rgb, target_rgb);
        cover = 1.0 - smoothstep(tol - f, tol + f, d);
    } else if p.mask_kind == 4u {
        cover = t4.a;
    } else if p.mask_kind == 5u {
        cover = polygon_coverage(uv, f);
    } else {
        let inside = vec2<f32>(min(uv.x - rect_min.x, rect_max.x - uv.x),
                              min(uv.y - rect_min.y, rect_max.y - uv.y));
        let edge = min(inside.x, inside.y);
        cover = smoothstep(-f, f, edge);
    }
    if p.invert == 1u {
        cover = 1.0 - cover;
    }
    return clamp(cover, 0.0, 1.0);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let b = p.bottom.rgb;
    let t = apply_effect(in.uv);
    let t4 = vec4<f32>(t, sample_top_rgba(in.uv).a);
    var blended: vec3<f32>;
    switch p.mode {
        case 1u: { blended = b * t; }
        case 2u: { blended = 1.0 - (1.0 - b) * (1.0 - t); }
        case 3u: {
            blended = select(2.0 * b * t, 1.0 - 2.0 * (1.0 - b) * (1.0 - t), b > vec3<f32>(0.5));
        }
        case 4u: { blended = min(b, t); }
        case 5u: { blended = max(b, t); }
        case 6u: { blended = dodge_v(b, t); }
        case 7u: { blended = burn_v(b, t); }
        case 8u: {
            blended = select(2.0 * b * t, 1.0 - 2.0 * (1.0 - b) * (1.0 - t), t > vec3<f32>(0.5));
        }
        case 9u: { blended = soft_v(b, t); }
        case 10u: { blended = abs(b - t); }
        case 11u: { blended = b + t - 2.0 * b * t; }
        case 12u: { blended = set_lum(set_sat(t, sat(b)), lum(b)); }
        case 13u: { blended = set_lum(set_sat(b, sat(t)), lum(b)); }
        case 14u: { blended = set_lum(t, lum(b)); }
        case 15u: { blended = set_lum(b, lum(t)); }
        case 16u: { blended = b + t - 1.0; }
        case 17u: { blended = b + t; }
        case 18u: {
            var o: vec3<f32>;
            for (var i = 0; i < 3; i++) {
                if t[i] <= 0.5 {
                    o[i] = burn(b[i], 2.0 * t[i]);
                } else {
                    o[i] = dodge(b[i], 2.0 * t[i] - 1.0);
                }
            }
            blended = o;
        }
        case 19u: { blended = b + 2.0 * t - 1.0; }
        case 20u: {
            var o: vec3<f32>;
            for (var i = 0; i < 3; i++) {
                if t[i] <= 0.5 {
                    o[i] = min(b[i], 2.0 * t[i]);
                } else {
                    o[i] = max(b[i], 2.0 * t[i] - 1.0);
                }
            }
            blended = o;
        }
        case 21u: { blended = select(vec3<f32>(0.0), vec3<f32>(1.0), b + t >= vec3<f32>(1.0)); }
        case 22u: { blended = b - t; }
        case 23u: { blended = b / max(t, vec3<f32>(0.0001)); }
        case 24u: { blended = select(t, b, lum(b) <= lum(t)); }
        case 25u: { blended = select(t, b, lum(b) >= lum(t)); }
        default: { blended = t; }
    }
    let cover = mask_coverage(in.uv, t4) * p.opacity;
    let out = mix(b, blended, cover);
    return vec4<f32>(out, 1.0);
}
"#;

/// Headless GPU context. `new` returns `None` when no adapter exists (CI
/// without a Vulkan driver), so tests skip instead of failing.
pub struct GpuContext {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

impl GpuContext {
    pub fn new() -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..wgpu::InstanceDescriptor::new_without_display_handle_from_env()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
            compatible_surface: None,
            ..Default::default()
        }))
        .ok()?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
        Some(GpuContext { device, queue })
    }

    // The parameters mirror one GPU draw: layer, blend, mask, effect, geometry.
    #[allow(clippy::too_many_arguments)]
    fn render(
        &self,
        bottom: Rgba,
        top_image: &[[u8; 4]],
        opts: LayerOptions,
        width: u32,
        height: u32,
    ) -> Vec<[u8; 4]> {
        let LayerOptions { mode, mask, effect, opacity } = opts;
        assert!(width > 0 && height > 0);
        assert_eq!(top_image.len(), (width * height) as usize);
        let bytes_per_row = width * 4;
        let padded_row = bytes_per_row.div_ceil(256) * 256;
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("composite target"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());

        let top_texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("top layer"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let top_bytes: Vec<u8> = top_image.iter().flatten().copied().collect();
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &top_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &top_bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        let top_view = top_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            // Nearest: deterministic, exact texel picks for golden tests.
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let m = mask.unwrap_or(Mask {
            shape: MaskShape::Rect,
            x0: 0.0,
            y0: 0.0,
            x1: 1.0,
            y1: 1.0,
            feather: 0.0,
            invert: false,
            poly: [[0.0; 2]; 16],
            poly_count: 0,
        });
        let params = Params {
            bottom: [bottom.r, bottom.g, bottom.b, bottom.a],
            mask_rect: [m.x0, m.y0, m.x1, m.y1],
            mode: mode as u32,
            mask_kind: m.shape as u32,
            invert: m.invert as u32,
            effect_kind: effect.kind(),
            feather: m.feather.max(0.0),
            amount: effect.amount(),
            seed: effect.seed(),
            opacity: opacity.clamp(0.0, 1.0),
            texel: [1.0 / width as f32, 1.0 / height as f32],
            _pad1: [0; 2],
            poly: {
                let mut poly = [[0.0f32; 4]; 16];
                for (i, point) in m.poly.iter().enumerate() {
                    poly[i][0] = point[0];
                    poly[i][1] = point[1];
                }
                poly
            },
            poly_count: m.poly_count,
            _pad_poly: [0; 3],
        };
        let uniform = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("params"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniform, 0, bytemuck::bytes_of(&params));

        let shader = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("composite shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let bind_layout = self.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("composite layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                    count: None,
                },
            ],
        });
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("composite group"),
            layout: &bind_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&top_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let pipeline_layout = self.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("composite pipeline layout"),
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let pipeline = self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("composite pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let buffer_size = (padded_row * height) as u64;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: buffer_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("composite pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device
            .poll(wgpu::PollType::Wait { submission_index: None, timeout: None })
            .expect("device poll");
        let data = slice.get_mapped_range().expect("mapped range");
        let mut pixels = Vec::with_capacity((width * height) as usize);
        for row in 0..height {
            let base = (row * padded_row) as usize;
            for col in 0..width {
                let i = base + (col * 4) as usize;
                pixels.push([data[i], data[i + 1], data[i + 2], data[i + 3]]);
            }
        }
        drop(data);
        readback.unmap();
        pixels
    }

    /// Composites two solid layers with `mode` and an optional mask.
    pub fn composite(
        &self,
        bottom: Rgba,
        top: Rgba,
        mode: BlendMode,
        mask: Option<Mask>,
        width: u32,
        height: u32,
    ) -> Vec<[u8; 4]> {
        let top_px = [
            (top.r * 255.0).round() as u8,
            (top.g * 255.0).round() as u8,
            (top.b * 255.0).round() as u8,
            (top.a * 255.0).round() as u8,
        ];
        let image = vec![top_px; (width * height) as usize];
        self.composite_layer(
            bottom,
            &image,
            LayerOptions { mode, mask, ..Default::default() },
            width,
            height,
        )
    }

    /// Composites a solid bottom layer with an image top layer, an optional
    /// mask, and an effect shader.
    /// Composites one configured layer over a solid bottom color.
    pub fn composite_layer(
        &self,
        bottom: Rgba,
        top_image: &[[u8; 4]],
        opts: LayerOptions,
        width: u32,
        height: u32,
    ) -> Vec<[u8; 4]> {
        self.render(bottom, top_image, opts, width, height)
    }

    /// Convenience: layer with a blend mode, mask and effect at opacity 1.
    #[allow(clippy::too_many_arguments)]
    pub fn composite_image(
        &self,
        bottom: Rgba,
        top_image: &[[u8; 4]],
        mode: BlendMode,
        mask: Option<Mask>,
        effect: Effect,
        width: u32,
        height: u32,
    ) -> Vec<[u8; 4]> {
        self.composite_layer(
            bottom,
            top_image,
            LayerOptions { mode, mask, effect, opacity: 1.0 },
            width,
            height,
        )
    }

    /// Convenience: composite one pixel (64x1 target, first pixel).
    pub fn composite_pixel(&self, bottom: Rgba, top: Rgba, mode: BlendMode) -> [u8; 4] {
        self.composite(bottom, top, mode, None, 64, 1)[0]
    }
}

// === Scopes ===
//
// Pure analysis over compositor readback (RGBA8) - the same data the GPU
// produced, so scopes can never disagree with the picture.

/// Per-channel 8-bit histogram, indexed [r,g,b,a][value].
pub fn histogram(pixels: &[[u8; 4]]) -> [[u32; 256]; 4] {
    let mut h = [[0u32; 256]; 4];
    for p in pixels {
        for (c, &v) in p.iter().enumerate() {
            h[c][v as usize] += 1;
        }
    }
    h
}

/// Rec.601 luma (0..=255) of an RGBA8 pixel.
pub fn luma(p: [u8; 4]) -> u8 {
    let y = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
    y.round().clamp(0.0, 255.0) as u8
}

/// Waveform: for each column, the luma histogram (256 bins).
pub fn waveform(pixels: &[[u8; 4]], width: u32) -> Vec<[u32; 256]> {
    assert!(width > 0);
    let mut out = vec![[0u32; 256]; width as usize];
    for (i, p) in pixels.iter().enumerate() {
        let col = i % width as usize;
        out[col][luma(*p) as usize] += 1;
    }
    out
}

/// Vectorscope: per-pixel chroma position in (U, V), both in 0..=1,
/// offset so neutral gray sits at (0.5, 0.5).
pub fn vectorscope(pixels: &[[u8; 4]]) -> Vec<(f32, f32)> {
    pixels
        .iter()
        .map(|p| {
            let r = p[0] as f32 / 255.0;
            let g = p[1] as f32 / 255.0;
            let b = p[2] as f32 / 255.0;
            let u = -0.147 * r - 0.289 * g + 0.436 * b + 0.5;
            let v = 0.615 * r - 0.515 * g - 0.100 * b + 0.5;
            (u, v)
        })
        .collect()
}

/// False-color exposure map: luma bands become a palette.
pub fn false_color(pixels: &[[u8; 4]]) -> Vec<[u8; 4]> {
    const PALETTE: [[u8; 4]; 8] = [
        [0, 0, 0, 255],       // 0-31 black
        [48, 0, 128, 255],    // 32-63 purple
        [0, 96, 255, 255],    // 64-95 blue
        [0, 200, 0, 255],     // 96-127 green
        [200, 200, 0, 255],   // 128-159 yellow
        [255, 128, 0, 255],   // 160-191 orange
        [255, 0, 0, 255],     // 192-223 red
        [255, 255, 255, 255], // 224-255 white
    ];
    pixels
        .iter()
        .map(|p| {
            let band = (luma(*p) as usize / 32).min(7);
            PALETTE[band]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Option<GpuContext> {
        match GpuContext::new() {
            Some(c) => Some(c),
            None => {
                eprintln!("no GPU adapter available, skipping");
                None
            }
        }
    }

    fn assert_pixel(actual: [u8; 4], expected: [f32; 4]) {
        for i in 0..4 {
            let want = (expected[i].clamp(0.0, 1.0) * 255.0).round() as i32;
            let got = actual[i] as i32;
            assert!((got - want).abs() <= 1, "channel {i}: got {got}, want {want}");
        }
    }

    #[test]
    fn normal_takes_top_layer() {
        let Some(g) = ctx() else { return };
        let px = g.composite_pixel(Rgba::BLACK, Rgba::new(1.0, 0.0, 0.0, 1.0), BlendMode::Normal);
        assert_pixel(px, [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn multiply_darkens() {
        let Some(g) = ctx() else { return };
        let px = g.composite_pixel(
            Rgba::new(0.5, 0.5, 0.5, 1.0),
            Rgba::new(0.5, 1.0, 0.0, 1.0),
            BlendMode::Multiply,
        );
        assert_pixel(px, [0.25, 0.5, 0.0, 1.0]);
    }

    #[test]
    fn screen_lightens() {
        let Some(g) = ctx() else { return };
        let px = g.composite_pixel(
            Rgba::new(0.5, 0.5, 0.5, 1.0),
            Rgba::new(0.5, 1.0, 0.0, 1.0),
            BlendMode::Screen,
        );
        assert_pixel(px, [0.75, 1.0, 0.5, 1.0]);
    }

    #[test]
    fn overlay_matches_formula() {
        let Some(g) = ctx() else { return };
        let px = g.composite_pixel(
            Rgba::new(0.25, 0.75, 0.25, 1.0),
            Rgba::new(0.2, 0.2, 0.8, 1.0),
            BlendMode::Overlay,
        );
        assert_pixel(px, [2.0 * 0.25 * 0.2, 1.0 - 2.0 * 0.25 * 0.8, 2.0 * 0.25 * 0.8, 1.0]);
    }

    #[test]
    fn compositing_is_deterministic() {
        let Some(g) = ctx() else { return };
        let a = g.composite_pixel(Rgba::WHITE, Rgba::new(0.3, 0.6, 0.9, 1.0), BlendMode::Multiply);
        let b = g.composite_pixel(Rgba::WHITE, Rgba::new(0.3, 0.6, 0.9, 1.0), BlendMode::Multiply);
        assert_eq!(a, b);
    }

    // === Masks ===

    const W: u32 = 16;
    const H: u32 = 16;

    fn px(pixels: &[[u8; 4]], x: u32, y: u32) -> [u8; 4] {
        pixels[(y * W + x) as usize]
    }

    #[test]
    fn rect_mask_shows_top_inside_and_bottom_outside() {
        let Some(g) = ctx() else { return };
        let mask = Mask::rect(0.25, 0.25, 0.75, 0.75);
        let pixels = g.composite(
            Rgba::new(1.0, 0.0, 0.0, 1.0),
            Rgba::new(0.0, 0.0, 1.0, 1.0),
            BlendMode::Normal,
            Some(mask),
            W,
            H,
        );
        assert_pixel(px(&pixels, 8, 8), [0.0, 0.0, 1.0, 1.0]);
        assert_pixel(px(&pixels, 0, 0), [1.0, 0.0, 0.0, 1.0]);
        assert_pixel(px(&pixels, 15, 15), [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn inverted_mask_flips_coverage() {
        let Some(g) = ctx() else { return };
        let mask = Mask::rect(0.25, 0.25, 0.75, 0.75).inverted();
        let pixels = g.composite(
            Rgba::new(1.0, 0.0, 0.0, 1.0),
            Rgba::new(0.0, 0.0, 1.0, 1.0),
            BlendMode::Normal,
            Some(mask),
            W,
            H,
        );
        assert_pixel(px(&pixels, 8, 8), [1.0, 0.0, 0.0, 1.0]);
        assert_pixel(px(&pixels, 0, 0), [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn feathered_edge_is_intermediate() {
        let Some(g) = ctx() else { return };
        let mask = Mask::rect(0.25, 0.25, 0.5, 0.75).with_feather(0.1);
        let pixels = g.composite(
            Rgba::new(0.0, 0.0, 0.0, 1.0),
            Rgba::new(1.0, 1.0, 1.0, 1.0),
            BlendMode::Normal,
            Some(mask),
            W,
            H,
        );
        let edge = px(&pixels, 8, 8);
        assert!(edge[0] > 20 && edge[0] < 235, "edge should be feathered, got {edge:?}");
        assert_pixel(px(&pixels, 2, 8), [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn ellipse_mask_excludes_corners() {
        let Some(g) = ctx() else { return };
        let mask = Mask::ellipse(0.0, 0.0, 1.0, 1.0);
        let pixels = g.composite(
            Rgba::new(1.0, 0.0, 0.0, 1.0),
            Rgba::new(0.0, 0.0, 1.0, 1.0),
            BlendMode::Normal,
            Some(mask),
            W,
            H,
        );
        assert_pixel(px(&pixels, 8, 8), [0.0, 0.0, 1.0, 1.0]);
        assert_pixel(px(&pixels, 0, 0), [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn masks_are_deterministic() {
        let Some(g) = ctx() else { return };
        let run = || {
            g.composite(
                Rgba::BLACK,
                Rgba::WHITE,
                BlendMode::Normal,
                Some(Mask::ellipse(0.1, 0.1, 0.9, 0.9).with_feather(0.05)),
                W,
                H,
            )
        };
        assert_eq!(run(), run());
    }

    // === More blend modes ===

    #[test]
    fn darken_and_lighten_pick_extremes() {
        let Some(g) = ctx() else { return };
        let bottom = Rgba::new(0.2, 0.6, 0.9, 1.0);
        let top = Rgba::new(0.8, 0.3, 0.5, 1.0);
        assert_pixel(g.composite_pixel(bottom, top, BlendMode::Darken), [0.2, 0.3, 0.5, 1.0]);
        assert_pixel(g.composite_pixel(bottom, top, BlendMode::Lighten), [0.8, 0.6, 0.9, 1.0]);
    }

    #[test]
    fn color_dodge_and_burn_match_formulas() {
        let Some(g) = ctx() else { return };
        let bottom = Rgba::new(0.4, 1.0, 0.0, 1.0);
        let top = Rgba::new(0.5, 0.5, 0.5, 1.0);
        assert_pixel(g.composite_pixel(bottom, top, BlendMode::ColorDodge), [0.8, 1.0, 0.0, 1.0]);
        assert_pixel(g.composite_pixel(bottom, top, BlendMode::ColorBurn), [0.0, 1.0, 0.0, 1.0]);
    }

    #[test]
    fn hard_light_is_overlay_with_swapped_layers() {
        let Some(g) = ctx() else { return };
        let bottom = Rgba::new(0.3, 0.7, 0.5, 1.0);
        let top = Rgba::new(0.2, 0.8, 0.5, 1.0);
        let hl = g.composite_pixel(bottom, top, BlendMode::HardLight);
        let ov = g.composite_pixel(top, bottom, BlendMode::Overlay);
        // Identical up to 8-bit quantization of the solid layer.
        for i in 0..4 {
            assert!((hl[i] as i32 - ov[i] as i32).abs() <= 1, "channel {i}: {hl:?} vs {ov:?}");
        }
    }

    #[test]
    fn soft_light_matches_w3c() {
        let Some(g) = ctx() else { return };
        fn soft(b: f32, t: f32) -> f32 {
            let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
            if t <= 0.5 {
                b - (1.0 - 2.0 * t) * b * (1.0 - b)
            } else {
                b + (2.0 * t - 1.0) * (d - b)
            }
        }
        let px = g.composite_pixel(
            Rgba::new(0.2, 0.8, 0.5, 1.0),
            Rgba::new(0.9, 0.1, 0.5, 1.0),
            BlendMode::SoftLight,
        );
        assert_pixel(px, [soft(0.2, 0.9), soft(0.8, 0.1), soft(0.5, 0.5), 1.0]);
    }

    #[test]
    fn difference_and_exclusion_match_formulas() {
        let Some(g) = ctx() else { return };
        let bottom = Rgba::new(0.8, 0.3, 0.5, 1.0);
        let top = Rgba::new(0.3, 0.3, 0.9, 1.0);
        assert_pixel(g.composite_pixel(bottom, top, BlendMode::Difference), [0.5, 0.0, 0.4, 1.0]);
        assert_pixel(
            g.composite_pixel(bottom, top, BlendMode::Exclusion),
            [
                0.8 + 0.3 - 2.0 * 0.8 * 0.3,
                0.3 + 0.3 - 2.0 * 0.3 * 0.3,
                0.5 + 0.9 - 2.0 * 0.5 * 0.9,
                1.0,
            ],
        );
    }

    #[test]
    fn blend_mode_roundtrips_from_u32() {
        for (v, m) in [
            (4, BlendMode::Darken),
            (5, BlendMode::Lighten),
            (6, BlendMode::ColorDodge),
            (7, BlendMode::ColorBurn),
            (8, BlendMode::HardLight),
            (9, BlendMode::SoftLight),
            (10, BlendMode::Difference),
            (11, BlendMode::Exclusion),
        ] {
            assert_eq!(BlendMode::from_u32(v), m);
        }
    }

    // === Effect shaders ===

    fn step_image(width: u32, height: u32) -> Vec<[u8; 4]> {
        let mut img = Vec::with_capacity((width * height) as usize);
        for _y in 0..height {
            for x in 0..width {
                let v = if x < width / 2 { 64 } else { 192 };
                img.push([v, v, v, 255]);
            }
        }
        img
    }

    #[test]
    fn sharpen_increases_edge_contrast_and_keeps_flat_areas() {
        let Some(g) = ctx() else { return };
        let img = step_image(W, H);
        let plain =
            g.composite_image(Rgba::BLACK, &img, BlendMode::Normal, None, Effect::None, W, H);
        let sharp = g.composite_image(
            Rgba::BLACK,
            &img,
            BlendMode::Normal,
            None,
            Effect::Sharpen { amount: 0.5 },
            W,
            H,
        );
        // Edge pixel (x = W/2) overshoots brighter...
        assert!(sharp[(8 * W + 8) as usize][0] > plain[(8 * W + 8) as usize][0]);
        // ...while a flat interior pixel is unchanged.
        assert_eq!(sharp[(8 * W + 2) as usize], plain[(8 * W + 2) as usize]);
    }

    #[test]
    fn chroma_aberration_fringes_at_edges() {
        let Some(g) = ctx() else { return };
        let mut img = Vec::with_capacity((W * H) as usize);
        for _y in 0..H {
            for x in 0..W {
                img.push(if x < W / 2 { [255, 0, 0, 255] } else { [0, 0, 255, 255] });
            }
        }
        let plain =
            g.composite_image(Rgba::BLACK, &img, BlendMode::Normal, None, Effect::None, W, H);
        let fringe = g.composite_image(
            Rgba::BLACK,
            &img,
            BlendMode::Normal,
            None,
            Effect::ChromaAberration { amount: 0.5 },
            W,
            H,
        );
        // Just right of the boundary: plain is pure blue, fringed picks up red.
        let i = (8 * W + 8) as usize;
        assert_eq!(plain[i][0], 0);
        assert!(fringe[i][0] > 100, "expected red fringe, got {:?}", fringe[i]);
    }

    #[test]
    fn vignette_darkens_corners_not_center() {
        let Some(g) = ctx() else { return };
        let img = vec![[255u8, 255, 255, 255]; (W * H) as usize];
        let out = g.composite_image(
            Rgba::BLACK,
            &img,
            BlendMode::Normal,
            None,
            Effect::Vignette { strength: 1.0 },
            W,
            H,
        );
        assert_eq!(px(&out, 8, 8), [255, 255, 255, 255]);
        assert!(px(&out, 0, 0)[0] < 200, "corner should be darkened, got {:?}", px(&out, 0, 0));
    }

    #[test]
    fn grain_is_seeded_and_deterministic() {
        let Some(g) = ctx() else { return };
        let img = vec![[128u8, 128, 128, 255]; (W * H) as usize];
        let run = |seed| {
            g.composite_image(
                Rgba::BLACK,
                &img,
                BlendMode::Normal,
                None,
                Effect::Grain { seed, amount: 0.5 },
                W,
                H,
            )
        };
        let a = run(7);
        assert_eq!(a, run(7));
        assert_ne!(a, run(8));
        let values: Vec<u8> = a.iter().map(|p| p[0]).collect();
        let min = *values.iter().min().unwrap();
        let max = *values.iter().max().unwrap();
        assert!(max > min, "grain should vary across pixels");
    }
    // Reference implementations of the W3C compositing formulas.
    fn lum(c: [f32; 3]) -> f32 {
        0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
    }

    fn clip_color(mut c: [f32; 3]) -> [f32; 3] {
        let l = lum(c);
        let n = c.iter().cloned().fold(f32::INFINITY, f32::min);
        let x = c.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        if n < 0.0 {
            c = c.map(|v| l + (v - l) * l / (l - n));
        }
        if x > 1.0 {
            c = c.map(|v| l + (v - l) * (1.0 - l) / (x - l));
        }
        c
    }

    fn set_lum(c: [f32; 3], l: f32) -> [f32; 3] {
        let d = l - lum(c);
        clip_color(c.map(|v| v + d))
    }

    fn sat(c: [f32; 3]) -> f32 {
        c.iter().cloned().fold(f32::NEG_INFINITY, f32::max)
            - c.iter().cloned().fold(f32::INFINITY, f32::min)
    }

    fn set_sat(c: [f32; 3], s: f32) -> [f32; 3] {
        let mn = c.iter().cloned().fold(f32::INFINITY, f32::min);
        let mx = c.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        let md = c[0] + c[1] + c[2] - mn - mx;
        if mx <= mn {
            return [0.0; 3];
        }
        let mid2 = (md - mn) * s / (mx - mn);
        c.map(|v| {
            if v >= mx {
                s
            } else if v <= mn {
                0.0
            } else {
                mid2
            }
        })
    }

    #[test]
    fn hsl_blend_modes_match_w3c() {
        let Some(g) = ctx() else { return };
        let b = Rgba::new(0.2, 0.6, 0.9, 1.0);
        let t = Rgba::new(0.8, 0.3, 0.5, 1.0);
        let bc = [0.2, 0.6, 0.9];
        let tc = [0.8, 0.3, 0.5];
        let cases: [(BlendMode, [f32; 3]); 4] = [
            (BlendMode::Hue, set_lum(set_sat(tc, sat(bc)), lum(bc))),
            (BlendMode::Saturation, set_lum(set_sat(bc, sat(tc)), lum(bc))),
            (BlendMode::Color, set_lum(tc, lum(bc))),
            (BlendMode::Luminosity, set_lum(bc, lum(tc))),
        ];
        for (mode, expected) in cases {
            let px = g.composite_pixel(b, t, mode);
            assert_pixel(px, [expected[0], expected[1], expected[2], 1.0]);
        }
    }

    #[test]
    fn remaining_separable_modes_match_formulas() {
        let Some(g) = ctx() else { return };
        let b = Rgba::new(0.6, 0.3, 0.8, 1.0);
        let t = Rgba::new(0.7, 0.4, 0.2, 1.0);
        // linear burn: b + t - 1
        assert_pixel(g.composite_pixel(b, t, BlendMode::LinearBurn), [0.3, 0.0, 0.0, 1.0]);
        // linear dodge (add): b + t
        assert_pixel(g.composite_pixel(b, t, BlendMode::LinearDodge), [1.0, 0.7, 1.0, 1.0]);
        // linear light: b + 2t - 1
        assert_pixel(
            g.composite_pixel(b, t, BlendMode::LinearLight),
            [0.6 + 1.4 - 1.0, 0.3 + 0.8 - 1.0, 0.8 + 0.4 - 1.0, 1.0],
        );
        // hard mix: 1 when b + t >= 1 else 0
        assert_pixel(g.composite_pixel(b, t, BlendMode::HardMix), [1.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn vivid_and_pin_light_match_reference() {
        let Some(g) = ctx() else { return };
        let b = Rgba::new(0.4, 0.7, 0.2, 1.0);
        let t = Rgba::new(0.25, 0.75, 0.5, 1.0);
        fn dodge(b: f32, t: f32) -> f32 {
            if b <= 0.0 {
                0.0
            } else if t >= 1.0 {
                1.0
            } else {
                (b / (1.0 - t)).min(1.0)
            }
        }
        fn burn(b: f32, t: f32) -> f32 {
            if b >= 1.0 {
                1.0
            } else if t <= 0.0 {
                0.0
            } else {
                1.0 - ((1.0 - b) / t).min(1.0)
            }
        }
        let vivid = |b: f32, t: f32| {
            if t <= 0.5 { burn(b, 2.0 * t) } else { dodge(b, 2.0 * t - 1.0) }
        };
        let pin = |b: f32, t: f32| {
            if t <= 0.5 { b.min(2.0 * t) } else { b.max(2.0 * t - 1.0) }
        };
        assert_pixel(
            g.composite_pixel(b, t, BlendMode::VividLight),
            [vivid(0.4, 0.25), vivid(0.7, 0.75), vivid(0.2, 0.5), 1.0],
        );
        assert_pixel(
            g.composite_pixel(b, t, BlendMode::PinLight),
            [pin(0.4, 0.25), pin(0.7, 0.75), pin(0.2, 0.5), 1.0],
        );
    }

    #[test]
    fn new_blend_modes_roundtrip_from_u32() {
        for (v, m) in [
            (12, BlendMode::Hue),
            (13, BlendMode::Saturation),
            (14, BlendMode::Color),
            (15, BlendMode::Luminosity),
            (16, BlendMode::LinearBurn),
            (17, BlendMode::LinearDodge),
            (18, BlendMode::VividLight),
            (19, BlendMode::LinearLight),
            (20, BlendMode::PinLight),
            (21, BlendMode::HardMix),
        ] {
            assert_eq!(BlendMode::from_u32(v), m);
        }
    }
    #[test]
    fn luma_mask_selects_bright_regions() {
        let Some(g) = ctx() else { return };
        let mut img = Vec::with_capacity((W * H) as usize);
        for _y in 0..H {
            for x in 0..W {
                let v: u8 = if x < W / 2 { 25 } else { 230 };
                img.push([v, v, v, 255]);
            }
        }
        let out = g.composite_image(
            Rgba::new(1.0, 0.0, 0.0, 1.0), // bottom: red
            &img,
            BlendMode::Normal,
            Some(Mask::luma(0.5)),
            Effect::None,
            W,
            H,
        );
        // Dark half: mask off -> bottom red. Bright half: mask on -> top gray.
        assert_pixel(px(&out, 2, 8), [1.0, 0.0, 0.0, 1.0]);
        assert!(px(&out, 13, 8)[0] > 200 && px(&out, 13, 8)[1] > 200);
    }

    #[test]
    fn color_mask_selects_matching_color() {
        let Some(g) = ctx() else { return };
        let mut img = Vec::with_capacity((W * H) as usize);
        for _y in 0..H {
            for x in 0..W {
                img.push(if x < W / 2 { [220, 20, 20, 255] } else { [20, 20, 220, 255] });
            }
        }
        let out = g.composite_image(
            Rgba::BLACK,
            &img,
            BlendMode::Normal,
            Some(Mask::color([0.86, 0.08, 0.08], 0.2)),
            Effect::None,
            W,
            H,
        );
        // Matching red half keeps the top layer; the blue half is masked out.
        assert!(px(&out, 2, 8)[0] > 200);
        assert_eq!(px(&out, 13, 8), [0, 0, 0, 255]);
    }

    #[test]
    fn luma_mask_invert_swaps_sides() {
        let Some(g) = ctx() else { return };
        let mut img = Vec::with_capacity((W * H) as usize);
        for _y in 0..H {
            for x in 0..W {
                let v: u8 = if x < W / 2 { 25 } else { 230 };
                img.push([v, v, v, 255]);
            }
        }
        let out = g.composite_image(
            Rgba::new(1.0, 0.0, 0.0, 1.0),
            &img,
            BlendMode::Normal,
            Some(Mask::luma(0.5).inverted()),
            Effect::None,
            W,
            H,
        );
        assert!(px(&out, 2, 8)[0] > 20 && px(&out, 2, 8)[1] > 20); // dark half now shows top
        assert_pixel(px(&out, 13, 8), [1.0, 0.0, 0.0, 1.0]); // bright half now bottom
    }
    #[test]
    fn glitch_vhs_ripple_are_deterministic_and_change_the_image() {
        let Some(g) = ctx() else { return };
        // Vertical stripes give the distortions something to move around.
        let mut img = Vec::with_capacity((W * H) as usize);
        for _y in 0..H {
            for x in 0..W {
                let v: u8 = if x % 2 == 0 { 40 } else { 220 };
                img.push([v, v, v, 255]);
            }
        }
        let plain =
            g.composite_image(Rgba::BLACK, &img, BlendMode::Normal, None, Effect::None, W, H);
        for effect in [
            Effect::Glitch { amount: 1.0 },
            Effect::Vhs { amount: 1.0 },
            Effect::Ripple { amount: 1.0 },
        ] {
            let a = g.composite_image(Rgba::BLACK, &img, BlendMode::Normal, None, effect, W, H);
            let b = g.composite_image(Rgba::BLACK, &img, BlendMode::Normal, None, effect, W, H);
            assert_eq!(a, b, "{effect:?} must be deterministic");
            assert_ne!(a, plain, "{effect:?} must change the image");
        }
    }

    #[test]
    fn zero_amount_effects_are_identity() {
        let Some(g) = ctx() else { return };
        let mut img = Vec::with_capacity((W * H) as usize);
        for _y in 0..H {
            for x in 0..W {
                let v: u8 = if x % 2 == 0 { 40 } else { 220 };
                img.push([v, v, v, 255]);
            }
        }
        let plain =
            g.composite_image(Rgba::BLACK, &img, BlendMode::Normal, None, Effect::None, W, H);
        for effect in [
            Effect::Glitch { amount: 0.0 },
            Effect::Ripple { amount: 0.0 },
            Effect::Sharpen { amount: 0.0 },
        ] {
            let out = g.composite_image(Rgba::BLACK, &img, BlendMode::Normal, None, effect, W, H);
            assert_eq!(out, plain, "{effect:?} with amount 0 must be identity");
        }
    }
    #[test]
    fn histogram_counts_each_channel() {
        let h = histogram(&[[255, 0, 0, 255], [0, 255, 0, 128], [255, 0, 0, 255]]);
        assert_eq!(h[0][255], 2);
        assert_eq!(h[1][255], 1);
        assert_eq!(h[2][0], 3);
        assert_eq!(h[3][255], 2);
        assert_eq!(h[3][128], 1);
    }

    #[test]
    fn waveform_bins_per_column() {
        let pixels = [[0, 0, 0, 255], [255, 255, 255, 255], [0, 0, 0, 255], [255, 255, 255, 255]];
        let w = waveform(&pixels, 2);
        assert_eq!(w.len(), 2);
        assert_eq!(w[0][0], 2); // both dark pixels in column 0
        assert_eq!(w[1][255], 2); // both bright pixels in column 1
        assert_eq!(w[0][255], 0);
    }

    #[test]
    fn vectorscope_places_colors() {
        let v = vectorscope(&[[128, 128, 128, 255], [255, 0, 0, 255], [0, 0, 255, 255]]);
        // Neutral gray sits at the origin of the scope.
        assert!((v[0].0 - 0.5).abs() < 0.01 && (v[0].1 - 0.5).abs() < 0.01);
        // Red pushes V up, U down; blue pushes U up.
        assert!(v[1].0 < 0.45 && v[1].1 > 0.6, "red: {:?}", v[1]);
        assert!(v[2].0 > 0.55, "blue: {:?}", v[2]);
    }

    #[test]
    fn false_color_maps_luma_bands() {
        let out = false_color(&[[0, 0, 0, 255], [255, 255, 255, 255], [128, 128, 128, 255]]);
        assert_eq!(out[0], [0, 0, 0, 255]);
        assert_eq!(out[1], [255, 255, 255, 255]);
        // 128 luma lands in the yellow band.
        assert_eq!(out[2], [200, 200, 0, 255]);
        assert_ne!(out[2], out[0]);
    }

    #[test]
    fn luma_matches_rec601() {
        assert_eq!(luma([255, 255, 255, 255]), 255);
        assert_eq!(luma([0, 0, 0, 255]), 0);
        // Pure green is the brightest primary in Rec.601.
        assert!(luma([0, 255, 0, 255]) > luma([255, 0, 0, 255]));
    }
    #[test]
    fn bloom_spreads_brightness_into_dark_neighbours() {
        let Some(g) = ctx() else { return };
        let img = step_image(W, H); // dark 64 | bright 192
        let plain =
            g.composite_image(Rgba::BLACK, &img, BlendMode::Normal, None, Effect::None, W, H);
        let bloom = g.composite_image(
            Rgba::BLACK,
            &img,
            BlendMode::Normal,
            None,
            Effect::Bloom { amount: 1.0 },
            W,
            H,
        );
        // Dark pixel just left of the bright half gains light...
        let i = (8 * W + 6) as usize;
        assert!(bloom[i][0] > plain[i][0], "bloom should bleed: {:?} vs {:?}", bloom[i], plain[i]);
        // ...and the glow falls off with distance from the bright region.
        let near = (8 * W + 6) as usize;
        let far = (8 * W) as usize;
        let near_gain = bloom[near][0] as i32 - plain[near][0] as i32;
        let far_gain = bloom[far][0] as i32 - plain[far][0] as i32;
        assert!(near_gain > far_gain, "near {near_gain} should exceed far {far_gain}");
    }

    #[test]
    fn halation_is_warm_and_deterministic() {
        let Some(g) = ctx() else { return };
        let img = step_image(W, H);
        let run = || {
            g.composite_image(
                Rgba::BLACK,
                &img,
                BlendMode::Normal,
                None,
                Effect::Halation { amount: 1.0 },
                W,
                H,
            )
        };
        let a = run();
        assert_eq!(a, run());
        let i = (8 * W + 6) as usize;
        // Warm tint: red bleeds more than blue.
        assert!(a[i][0] > a[i][2], "halation should be warm: {:?}", a[i]);
    }

    #[test]
    fn bloom_zero_amount_is_identity() {
        let Some(g) = ctx() else { return };
        let img = step_image(W, H);
        let plain =
            g.composite_image(Rgba::BLACK, &img, BlendMode::Normal, None, Effect::None, W, H);
        let out = g.composite_image(
            Rgba::BLACK,
            &img,
            BlendMode::Normal,
            None,
            Effect::Bloom { amount: 0.0 },
            W,
            H,
        );
        assert_eq!(out, plain);
    }

    #[test]
    fn opacity_blends_toward_bottom() {
        let Some(g) = ctx() else { return };
        let img = vec![[255u8, 255, 255, 255]; (W * H) as usize];
        let out = g.composite_layer(
            Rgba::BLACK,
            &img,
            LayerOptions { opacity: 0.5, ..Default::default() },
            W,
            H,
        );
        // White at 50% over black is mid gray.
        assert!((out[0][0] as i32 - 128).abs() <= 1, "got {:?}", out[0]);
    }

    #[test]
    fn zero_opacity_shows_bottom() {
        let Some(g) = ctx() else { return };
        let img = vec![[255u8, 255, 255, 255]; (W * H) as usize];
        let out = g.composite_layer(
            Rgba::new(1.0, 0.0, 0.0, 1.0),
            &img,
            LayerOptions { opacity: 0.0, ..Default::default() },
            W,
            H,
        );
        assert_pixel(out[0], [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn alpha_matte_uses_top_alpha() {
        let Some(g) = ctx() else { return };
        let mut img = Vec::with_capacity((W * H) as usize);
        for _y in 0..H {
            for x in 0..W {
                // Opaque white on the left, transparent on the right.
                let a: u8 = if x < W / 2 { 255 } else { 0 };
                img.push([255, 255, 255, a]);
            }
        }
        let out = g.composite_layer(
            Rgba::new(1.0, 0.0, 0.0, 1.0), // bottom: red
            &img,
            LayerOptions {
                mask: Some(Mask {
                    shape: MaskShape::Alpha,
                    x0: 0.0,
                    y0: 0.0,
                    x1: 1.0,
                    y1: 1.0,
                    feather: 0.0,
                    invert: false,
                    poly: [[0.0; 2]; 16],
                    poly_count: 0,
                }),
                ..Default::default()
            },
            W,
            H,
        );
        assert_pixel(px(&out, 2, 8), [1.0, 1.0, 1.0, 1.0]); // opaque: white top
        assert_pixel(px(&out, 13, 8), [1.0, 0.0, 0.0, 1.0]); // transparent: red bottom
    }

    #[test]
    fn subtract_and_divide_match_formulas() {
        let Some(g) = ctx() else { return };
        let b = Rgba::new(0.8, 0.5, 0.3, 1.0);
        let t = Rgba::new(0.3, 0.5, 0.6, 1.0);
        assert_pixel(g.composite_pixel(b, t, BlendMode::Subtract), [0.5, 0.0, 0.0, 1.0]);
        assert_pixel(
            g.composite_pixel(b, t, BlendMode::Divide),
            [(0.8f32 / 0.3).min(1.0), 1.0, 0.5, 1.0],
        );
    }

    #[test]
    fn darker_and_lighter_color_pick_whole_color_by_luma() {
        let Some(g) = ctx() else { return };
        // bottom is brighter overall, top is darker overall
        let bottom = Rgba::new(0.9, 0.9, 0.9, 1.0);
        let top = Rgba::new(0.2, 0.1, 0.1, 1.0);
        assert_pixel(g.composite_pixel(bottom, top, BlendMode::DarkerColor), [0.2, 0.1, 0.1, 1.0]);
        assert_pixel(g.composite_pixel(bottom, top, BlendMode::LighterColor), [0.9, 0.9, 0.9, 1.0]);
    }

    #[test]
    fn final_blend_modes_roundtrip_from_u32() {
        for (v, m) in [
            (22, BlendMode::Subtract),
            (23, BlendMode::Divide),
            (24, BlendMode::DarkerColor),
            (25, BlendMode::LighterColor),
        ] {
            assert_eq!(BlendMode::from_u32(v), m);
        }
    }

    #[test]
    fn freeform_polygon_mask_covers_inside() {
        let Some(g) = ctx() else { return };
        // Square from 0.25 to 0.75
        let mask = Mask::freeform(&[[0.25, 0.25], [0.75, 0.25], [0.75, 0.75], [0.25, 0.75]]);
        let img = vec![[255u8, 255, 255, 255]; (W * H) as usize];
        let out = g.composite_layer(
            Rgba::new(1.0, 0.0, 0.0, 1.0),
            &img,
            LayerOptions { mask: Some(mask), ..Default::default() },
            W,
            H,
        );
        assert_pixel(px(&out, 8, 8), [1.0, 1.0, 1.0, 1.0]); // center: white top
        assert_pixel(px(&out, 0, 0), [1.0, 0.0, 0.0, 1.0]); // corner: red bottom
    }

    #[test]
    fn freeform_concave_notch_is_outside() {
        let Some(g) = ctx() else { return };
        // U shape: notch at the top middle.
        let mask = Mask::freeform(&[
            [0.1, 0.1],
            [0.4, 0.1],
            [0.4, 0.5],
            [0.6, 0.5],
            [0.6, 0.1],
            [0.9, 0.1],
            [0.9, 0.9],
            [0.1, 0.9],
        ]);
        let img = vec![[255u8, 255, 255, 255]; (W * H) as usize];
        let out = g.composite_layer(
            Rgba::new(1.0, 0.0, 0.0, 1.0),
            &img,
            LayerOptions { mask: Some(mask), ..Default::default() },
            W,
            H,
        );
        assert_pixel(px(&out, 8, 12), [1.0, 1.0, 1.0, 1.0]); // inside the U's base
        assert_pixel(px(&out, 8, 4), [1.0, 0.0, 0.0, 1.0]); // inside the notch: outside
    }

    #[test]
    fn inverted_freeform_flips() {
        let Some(g) = ctx() else { return };
        let mask =
            Mask::freeform(&[[0.25, 0.25], [0.75, 0.25], [0.75, 0.75], [0.25, 0.75]]).inverted();
        let img = vec![[255u8, 255, 255, 255]; (W * H) as usize];
        let out = g.composite_layer(
            Rgba::new(1.0, 0.0, 0.0, 1.0),
            &img,
            LayerOptions { mask: Some(mask), ..Default::default() },
            W,
            H,
        );
        assert_pixel(px(&out, 8, 8), [1.0, 0.0, 0.0, 1.0]);
        assert_pixel(px(&out, 0, 0), [1.0, 1.0, 1.0, 1.0]);
    }
}

#[cfg(test)]
mod shader_validation {
    use super::*;

    #[test]
    fn shader_is_valid_wgsl() {
        let module = match naga::front::wgsl::parse_str(SHADER) {
            Ok(m) => m,
            Err(e) => {
                let msg = e.emit_to_string(SHADER);
                panic!("WGSL parse error:\n{msg}");
            }
        };
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        if let Err(e) = validator.validate(&module) {
            panic!("WGSL validation error:\n{e}");
        }
    }

    #[test]
    fn effect_kinds_are_unique_and_cover_the_shader_switch() {
        let mut kinds: Vec<u32> = Effect::ALL.iter().map(|e| e.kind()).collect();
        kinds.sort_unstable();
        kinds.dedup();
        assert_eq!(
            kinds.len(),
            Effect::ALL.len(),
            "each effect needs its own shader kind - duplicate kind number"
        );
        // Kinds are dense from 0 so the WGSL switch covers every case.
        assert_eq!(kinds.first(), Some(&0));
        assert_eq!(kinds.last(), Some(&(Effect::ALL.len() as u32 - 1)));
        assert!(Effect::ALL.iter().all(|e| e.amount().is_finite()));
    }
}
