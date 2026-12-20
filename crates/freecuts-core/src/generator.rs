//! Generator clips: synthetic sources that render real content.
//!
//! This is pure data - the FFmpeg/lavfi mapping lives in `freecuts-render`,
//! keeping `freecuts-core` free of any media-engine dependency.

use serde::{Deserialize, Serialize};

/// A synthetic source attached to a clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Generator {
    /// Flat color.
    Solid { r: u8, g: u8, b: u8 },
    /// Two-color gradient.
    Gradient { from: (u8, u8, u8), to: (u8, u8, u8), angle_deg: u16 },
    /// Seeded noise: same seed renders the same frames, always.
    Noise { seed: u32, strength: u8 },
    /// SMPTE color bars.
    Bars,
    /// Running timecode HH:MM:SS:FF at the project rate (non-drop).
    Timecode,
    /// Incrementing number: value = start + frame / step.
    Counter { start: i64, step: u32 },
    /// Sine tone, for audio tracks.
    Sine { freq_hz: u32 },
}

impl Generator {
    pub fn solid(r: u8, g: u8, b: u8) -> Self {
        Generator::Solid { r, g, b }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generators_roundtrip_through_json() {
        for g in [
            Generator::Solid { r: 1, g: 2, b: 3 },
            Generator::Gradient { from: (0, 0, 0), to: (255, 255, 255), angle_deg: 90 },
            Generator::Noise { seed: 42, strength: 60 },
            Generator::Bars,
            Generator::Timecode,
            Generator::Counter { start: 3, step: 5 },
            Generator::Sine { freq_hz: 440 },
        ] {
            let json = serde_json::to_string(&g).unwrap();
            let back: Generator = serde_json::from_str(&json).unwrap();
            assert_eq!(g, back);
        }
    }
}
