//! Pure-Rust transitions, generators, `.fcts-template` system, project presets,
//! and social-aspect presets with safe-zone overlays (#93–#103).

use crate::error::DomainError;
use crate::time::{Fps, Frame};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Built-in GPU shader transitions (#93). Always available, never gated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitionKind {
    Dissolve,
    Wipe,
    Zoom,
    Glitch,
    LightLeak,
    LumaWipe,
    ClockWipe,
    Flash,
    PushUp,
    Diamond,
    Checker,
    Burn,
}

impl TransitionKind {
    /// Full catalog, in menu order.
    pub const ALL: [TransitionKind; 12] = [
        TransitionKind::Dissolve,
        TransitionKind::Wipe,
        TransitionKind::Zoom,
        TransitionKind::Glitch,
        TransitionKind::LightLeak,
        TransitionKind::LumaWipe,
        TransitionKind::ClockWipe,
        TransitionKind::Flash,
        TransitionKind::PushUp,
        TransitionKind::Diamond,
        TransitionKind::Checker,
        TransitionKind::Burn,
    ];

    /// Human-readable name for catalogs and menus.
    pub fn name(self) -> &'static str {
        match self {
            TransitionKind::Dissolve => "Dissolve",
            TransitionKind::Wipe => "Wipe",
            TransitionKind::Zoom => "Zoom",
            TransitionKind::Glitch => "Glitch",
            TransitionKind::LightLeak => "Light Leak",
            TransitionKind::LumaWipe => "Luma Wipe",
            TransitionKind::ClockWipe => "Clock Wipe",
            TransitionKind::Flash => "Flash",
            TransitionKind::PushUp => "Push Up",
            TransitionKind::Diamond => "Diamond",
            TransitionKind::Checker => "Checker",
            TransitionKind::Burn => "Burn",
        }
    }

    /// Per-pixel CPU reference of the transition at `progress` in `0..=1`.
    ///
    /// `uv` is the normalized pixel position, `from` the outgoing and `to`
    /// the incoming color. The GPU shaders mirror this math; keeping it here
    /// makes the transition set testable without a GPU.
    pub fn sample(self, progress: f32, uv: [f32; 2], from: [u8; 3], to: [u8; 3]) -> [u8; 3] {
        let p = progress.clamp(0.0, 1.0);
        let mix = |a: [u8; 3], b: [u8; 3], t: f32| -> [u8; 3] {
            let t = t.clamp(0.0, 1.0);
            [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
        };
        let luma = |c: [u8; 3]| -> f32 {
            (0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32) / 255.0
        };
        match self {
            TransitionKind::Dissolve => mix(from, to, p),
            TransitionKind::Wipe => {
                // Left-to-right wipe with a soft edge.
                let edge = p * 1.1 - 0.05;
                mix(from, to, ((edge - uv[0]) / 0.05 + 0.5).clamp(0.0, 1.0))
            }
            TransitionKind::Zoom => {
                // Radial reveal from the center.
                let radius = ((uv[0] - 0.5).powi(2) + (uv[1] - 0.5).powi(2)).sqrt()
                    / std::f32::consts::FRAC_1_SQRT_2;
                mix(from, to, ((p * 1.1 - radius) / 0.1).clamp(0.0, 1.0))
            }
            TransitionKind::Glitch => {
                // Per-row deterministic flicker between the two clips.
                let row = (uv[1] * 24.0).floor();
                let hash = ((row * 12.9898 + p * 78.233).sin() * 43758.545).fract().abs();
                mix(from, to, if hash < p { 1.0 } else { 0.0 })
            }
            TransitionKind::LightLeak => {
                // Warm flash that peaks mid-transition, strongest at the right edge.
                let base = mix(from, to, p);
                let flash = (1.0 - (2.0 * p - 1.0).abs()) * (0.3 + 0.7 * uv[0]);
                let warm = [1.0f32, 0.62, 0.3];
                [0, 1, 2].map(|i| {
                    (base[i] as f32 + warm[i] * flash * 255.0 * 0.55).clamp(0.0, 255.0).round()
                        as u8
                })
            }
            TransitionKind::LumaWipe => {
                // Reveal in luminance order: dark areas of the outgoing clip first.
                mix(from, to, ((p * 1.1 - luma(from)) / 0.1 + 0.5).clamp(0.0, 1.0))
            }
            TransitionKind::ClockWipe => {
                // Sweep clockwise from the top.
                let angle = (uv[0] - 0.5).atan2(uv[1] - 0.5) / std::f32::consts::TAU + 0.5;
                mix(from, to, ((p * 1.1 - angle) / 0.1 + 0.5).clamp(0.0, 1.0))
            }
            TransitionKind::Flash => {
                // White flash peaking mid-transition.
                let base = mix(from, to, p);
                let flash = (std::f32::consts::PI * p).sin();
                [0, 1, 2].map(|i| (base[i] as f32 + (255.0 - base[i] as f32) * flash).round() as u8)
            }
            TransitionKind::PushUp => {
                // Vertical wipe: the incoming clip rises from the bottom.
                let edge = p * 1.1 - 0.05;
                mix(from, to, ((uv[1] - (1.0 - edge)) / 0.05 + 0.5).clamp(0.0, 1.0))
            }
            TransitionKind::Diamond => {
                // Growing diamond: manhattan distance from the center.
                let d = (uv[0] - 0.5).abs() + (uv[1] - 0.5).abs();
                mix(from, to, ((p * 1.1 - d) / 0.1).clamp(0.0, 1.0))
            }
            TransitionKind::Checker => {
                // Checkerboard dissolve, cell order fixed by position.
                let cell = ((uv[0] * 8.0).floor() + (uv[1] * 8.0).floor()) % 2.0;
                let order = (cell * 0.5 + (uv[0] + uv[1]) * 0.25).fract();
                mix(from, to, ((p * 1.2 - order) / 0.15).clamp(0.0, 1.0))
            }
            TransitionKind::Burn => {
                // Wipe with a hot ember band at the boundary.
                let edge = p * 1.1 - 0.05;
                let t = ((edge - uv[0]) / 0.05 + 0.5).clamp(0.0, 1.0);
                let base = mix(from, to, t);
                let band = (1.0 - (uv[0] - edge).abs() / 0.08).clamp(0.0, 1.0);
                let ember = band * (std::f32::consts::PI * p).sin();
                [0, 1, 2].map(|i| {
                    let hot = [255.0f32, 120.0, 20.0][i];
                    (base[i] as f32 + hot * ember * 0.7).clamp(0.0, 255.0).round() as u8
                })
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transition {
    pub kind: TransitionKind,
    pub duration: Frame,
}

impl Transition {
    pub fn new(kind: TransitionKind, duration: Frame) -> Result<Self, DomainError> {
        if duration.as_i64() <= 0 {
            return Err(DomainError::OutOfBounds {
                msg: "transition duration must be positive".into(),
            });
        }
        Ok(Transition { kind, duration })
    }
}

/// Built-in clip generators (#94–#100).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GeneratorKind {
    Solid,
    Gradient,
    Noise,
    Bars,
    Timecode,
    Counter,
    ParticleOverlay,
}

impl GeneratorKind {
    /// Returns the matching repository WGSL shader path, if present.
    pub fn shader_path(self) -> Option<&'static str> {
        match self {
            GeneratorKind::Solid => Some("shaders/generators/solid.wgsl"),
            GeneratorKind::Gradient => Some("shaders/generators/gradient.wgsl"),
            GeneratorKind::Noise => Some("shaders/generators/noise.wgsl"),
            GeneratorKind::Bars => Some("shaders/generators/bars.wgsl"),
            GeneratorKind::Timecode => Some("shaders/generators/timecode.wgsl"),
            GeneratorKind::Counter => Some("shaders/generators/counter.wgsl"),
            GeneratorKind::ParticleOverlay => None,
        }
    }
}

/// Safe-zone margins (percent from each edge) for social-aspect overlays (#103).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafeZone {
    pub top_pct: u8,
    pub bottom_pct: u8,
    pub left_pct: u8,
    pub right_pct: u8,
}

/// Reusable project preset (#102, #103).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectPreset {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub fps: Fps,
    pub safe_zone: SafeZone,
}

impl ProjectPreset {
    pub fn uhd_4k60() -> Self {
        ProjectPreset {
            name: "4K 16:9 60fps".into(),
            width: 3840,
            height: 2160,
            fps: Fps::FPS_60,
            safe_zone: SafeZone { top_pct: 5, bottom_pct: 5, left_pct: 5, right_pct: 5 },
        }
    }

    pub fn hd_1080p30() -> Self {
        ProjectPreset {
            name: "1080p 16:9 30fps".into(),
            width: 1920,
            height: 1080,
            fps: Fps::FPS_30,
            safe_zone: SafeZone { top_pct: 5, bottom_pct: 5, left_pct: 5, right_pct: 5 },
        }
    }

    pub fn social_vertical(name: impl Into<String>, fps: Fps) -> Self {
        ProjectPreset {
            name: name.into(),
            width: 1080,
            height: 1920,
            fps,
            // Extra bottom/right clearance for platform captions and action buttons.
            safe_zone: SafeZone { top_pct: 10, bottom_pct: 20, left_pct: 6, right_pct: 14 },
        }
    }

    pub fn square_1_1() -> Self {
        ProjectPreset {
            name: "Square 1:1".into(),
            width: 1080,
            height: 1080,
            fps: Fps::FPS_30,
            safe_zone: SafeZone { top_pct: 8, bottom_pct: 8, left_pct: 8, right_pct: 8 },
        }
    }
}

/// Replaceable media slot inside a `.fcts-template` (#101).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaSlot {
    pub id: String,
    pub label: String,
    pub duration: Frame,
    pub media_path: Option<String>,
}

/// Shareable project template (`.fcts-template`) with replaceable-media slots (#101).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Template {
    pub schema_version: u32,
    pub name: String,
    pub preset: ProjectPreset,
    pub slots: Vec<MediaSlot>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
}

impl Template {
    pub const CURRENT_SCHEMA: u32 = 1;

    pub fn new(name: impl Into<String>, preset: ProjectPreset) -> Self {
        Template {
            schema_version: Self::CURRENT_SCHEMA,
            name: name.into(),
            preset,
            slots: Vec::new(),
            metadata: BTreeMap::new(),
        }
    }

    /// Replaces a slot's media path; rejects unknown slot ids or empty paths.
    pub fn replace_slot(
        &mut self,
        slot_id: &str,
        media_path: impl Into<String>,
    ) -> Result<(), DomainError> {
        let path = media_path.into();
        if path.trim().is_empty() {
            return Err(DomainError::OutOfBounds { msg: "slot media_path cannot be empty".into() });
        }
        let slot = self.slots.iter_mut().find(|s| s.id == slot_id).ok_or_else(|| {
            DomainError::OutOfBounds { msg: format!("template slot '{slot_id}' not found") }
        })?;
        slot.media_path = Some(path);
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, DomainError> {
        serde_json::to_string_pretty(self)
            .map_err(|e| DomainError::InvalidTime { msg: e.to_string() })
    }

    pub fn from_json(json: &str) -> Result<Self, DomainError> {
        serde_json::from_str(json).map_err(|e| DomainError::InvalidTime { msg: e.to_string() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transitions_and_generators() {
        assert!(Transition::new(TransitionKind::Dissolve, Frame(0)).is_err());
        let tr = Transition::new(TransitionKind::LumaWipe, Frame(15)).unwrap();
        assert_eq!(tr.duration, Frame(15));
        assert_eq!(GeneratorKind::Solid.shader_path(), Some("shaders/generators/solid.wgsl"));
        assert_eq!(GeneratorKind::Timecode.shader_path(), Some("shaders/generators/timecode.wgsl"));
        assert_eq!(GeneratorKind::ParticleOverlay.shader_path(), None);
    }

    #[test]
    fn template_roundtrip_and_slot_replacement() {
        let preset = ProjectPreset::social_vertical("TikTok", Fps::FPS_30);
        assert_eq!(preset.width, 1080);
        assert_eq!(preset.height, 1920);
        assert!(preset.safe_zone.bottom_pct >= 15);

        let mut tpl = Template::new("Quick Reel", preset);
        tpl.slots.push(MediaSlot {
            id: "hero".into(),
            label: "Hero Clip".into(),
            duration: Frame(90),
            media_path: None,
        });
        assert!(tpl.replace_slot("missing", "a.mp4").is_err());
        assert!(tpl.replace_slot("hero", "  ").is_err());
        tpl.replace_slot("hero", "clips/hero.mp4").unwrap();

        let json = tpl.to_json().unwrap();
        let back = Template::from_json(&json).unwrap();
        assert_eq!(back, tpl);
        assert_eq!(back.slots[0].media_path.as_deref(), Some("clips/hero.mp4"));
    }

    #[test]
    fn transitions_start_at_from_end_at_to_and_are_deterministic() {
        let from = [200u8, 60, 30];
        let to = [20u8, 40, 220];
        let samples = [[0.0f32, 0.0f32], [0.25, 0.75], [0.9, 0.1], [0.5, 0.5]];
        for kind in TransitionKind::ALL {
            for uv in samples {
                // Start state: still the outgoing clip (glitch rows may
                // already flip at p=0 only if the hash is negative - it is
                // abs()ed, so hash < 0 is impossible).
                let start = kind.sample(0.0, uv, from, to);
                let end = kind.sample(1.0, uv, from, to);
                // Ends fully on the incoming clip for every kind.
                assert_eq!(end, to, "{kind:?} at uv {uv:?} must end at 'to'");
                if kind != TransitionKind::LightLeak && kind != TransitionKind::Flash {
                    assert_eq!(start, from, "{kind:?} at uv {uv:?} must start at 'from'");
                }
                // Deterministic.
                assert_eq!(kind.sample(0.5, uv, from, to), kind.sample(0.5, uv, from, to));
            }
        }
        // Dissolve halfway is the average.
        let mid = TransitionKind::Dissolve.sample(0.5, [0.5, 0.5], from, to);
        assert_eq!(mid, [110, 50, 125]);
        // Progress is clamped.
        assert_eq!(TransitionKind::Dissolve.sample(2.0, [0.5, 0.5], from, to), to);
        assert_eq!(TransitionKind::Dissolve.sample(-1.0, [0.5, 0.5], from, to), from);
    }

    #[test]
    fn transition_kinds_are_pairwise_distinct() {
        let pairs = [([200u8, 60, 30], [20u8, 40, 220]), ([10, 200, 10], [240, 240, 10])];
        let uvs = [
            [0.0f32, 0.0f32],
            [0.2, 0.8],
            [0.5, 0.5],
            [0.8, 0.2],
            [1.0, 1.0],
            [0.2, 0.5],
            [0.9, 0.3],
            [0.1, 0.25],
        ];
        let progresses = [0.1f32, 0.35, 0.5, 0.65, 0.9];
        let mut fingerprints = Vec::new();
        for kind in TransitionKind::ALL {
            let mut fp = Vec::new();
            for p in progresses {
                for uv in uvs {
                    for (from, to) in pairs {
                        fp.extend_from_slice(&kind.sample(p, uv, from, to));
                    }
                }
            }
            fingerprints.push((kind, fp));
        }
        for (i, (a, fa)) in fingerprints.iter().enumerate() {
            for (b, fb) in &fingerprints[i + 1..] {
                assert_ne!(fa, fb, "{a:?} and {b:?} behave identically - duplicate transition");
            }
        }
    }
}
