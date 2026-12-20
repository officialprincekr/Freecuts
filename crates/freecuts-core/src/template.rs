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
}
