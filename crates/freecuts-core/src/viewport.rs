//! Pure-Rust timeline viewport & interaction state: magnetic snapping,
//! J/K/L shuttle, snapping w/ modifier override, scrub/zoom/minimap,
//! source viewer in/out, adjustment layer stack, speed ramps, auto-bezier
//! (#5, #6, #8, #9, #12, #14, #22–#24, #26, #27, #32, #34).

use crate::error::DomainError;
use crate::model::Timeline;
use crate::time::Frame;
use serde::{Deserialize, Serialize};

/// J/K/L shuttle transport state (#6, #22).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShuttleState {
    /// Negative = reverse, 0 = paused, positive = forward (in integer multiples).
    pub rate: i8,
    pub playhead: Frame,
    pub audio_scrub_enabled: bool,
}

impl Default for ShuttleState {
    fn default() -> Self {
        ShuttleState { rate: 0, playhead: Frame::ZERO, audio_scrub_enabled: true }
    }
}

impl ShuttleState {
    pub fn press_j(&mut self) {
        self.rate = if self.rate > 0 { -1 } else { (self.rate - 1).max(-8) };
    }
    pub fn press_k(&mut self) {
        self.rate = 0;
    }
    pub fn press_l(&mut self) {
        self.rate = if self.rate < 0 { 1 } else { (self.rate + 1).min(8) };
    }
}

/// Snaps `target` to the nearest cut/marker/playhead within `threshold` frames
/// unless `override_modifier` (e.g. Ctrl) is held (#5, #8).
pub fn snap_frame(
    target: Frame,
    tl: &Timeline,
    playhead: Frame,
    threshold: i64,
    snap_enabled: bool,
    override_modifier: bool,
) -> Frame {
    if !snap_enabled || override_modifier || threshold <= 0 {
        return target;
    }
    let mut best = target;
    let mut best_dist = threshold + 1;
    let candidates = tl
        .cut_points()
        .into_iter()
        .chain(tl.markers.iter().map(|m| m.frame))
        .chain(std::iter::once(playhead));
    for c in candidates {
        let d = (c.as_i64() - target.as_i64()).abs();
        if d < best_dist {
            best_dist = d;
            best = c;
        }
    }
    best
}

/// Source viewer mark-in / mark-out state (#12).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceViewerRange {
    pub mark_in: Option<Frame>,
    pub mark_out: Option<Frame>,
}

impl SourceViewerRange {
    pub fn validate(&self) -> Result<(), DomainError> {
        if let (Some(i), Some(o)) = (self.mark_in, self.mark_out)
            && o <= i
        {
            return Err(DomainError::InvalidTime {
                msg: "source viewer mark_out must be after mark_in".into(),
            });
        }
        Ok(())
    }
}

/// Timeline viewport zoom & minimap window (#9, #23, #24).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineViewport {
    pub start: Frame,
    pub visible_frames: i64,
}

impl TimelineViewport {
    pub fn zoom_to_fit(tl: &Timeline, min_frames: i64) -> Self {
        TimelineViewport {
            start: Frame::ZERO,
            visible_frames: tl.duration().as_i64().max(min_frames.max(1)),
        }
    }

    pub fn zoom_to_selection(sel_start: Frame, sel_end: Frame) -> Result<Self, DomainError> {
        if sel_end <= sel_start {
            return Err(DomainError::InvalidTime {
                msg: "selection end must be after start".into(),
            });
        }
        Ok(TimelineViewport {
            start: sel_start,
            visible_frames: sel_end.as_i64() - sel_start.as_i64(),
        })
    }

    /// Normalized `(start_ratio, width_ratio)` for minimap thumb rendering (#24).
    pub fn minimap_thumb(&self, total_frames: i64) -> (f32, f32) {
        if total_frames <= 0 {
            return (0.0, 1.0);
        }
        let s = (self.start.as_i64() as f32 / total_frames as f32).clamp(0.0, 1.0);
        let w = (self.visible_frames as f32 / total_frames as f32).clamp(0.0, 1.0 - s);
        (s, w)
    }
}

/// Adjustment layer effect stack descriptor (#14).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdjustmentLayer {
    pub name: String,
    pub effects: Vec<String>,
    pub enabled: bool,
}

/// Speed ramp control point (`frame`, `speed_milli` in 100..=100_000) (#26, #27).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeedRampPoint {
    pub frame: Frame,
    pub speed_milli: u32,
}

/// Evaluates piecewise-linear speed ramp at `frame` (#26, #27).
pub fn eval_speed_ramp(points: &[SpeedRampPoint], frame: Frame) -> Result<u32, DomainError> {
    if points.is_empty() {
        return Err(DomainError::OutOfBounds { msg: "speed ramp has no points".into() });
    }
    if frame <= points[0].frame {
        return Ok(points[0].speed_milli);
    }
    for w in points.windows(2) {
        if w[1].frame <= w[0].frame {
            return Err(DomainError::InvalidTime {
                msg: "speed ramp points must be strictly ordered".into(),
            });
        }
        if frame <= w[1].frame {
            let span = (w[1].frame - w[0].frame).as_i64() as i128;
            let t = (frame - w[0].frame).as_i64() as i128;
            let v0 = w[0].speed_milli as i128;
            let v1 = w[1].speed_milli as i128;
            return Ok((v0 + (v1 - v0) * t / span) as u32);
        }
    }
    Ok(points.last().unwrap().speed_milli)
}

/// Computes auto-bezier tangent slopes (Catmull-Rom) for linear keyframes (#32, #34).
pub fn auto_bezier_tangents(values: &[f32]) -> Vec<f32> {
    let n = values.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![0.0];
    }
    (0..n)
        .map(|i| {
            if i == 0 {
                values[1] - values[0]
            } else if i + 1 == n {
                values[n - 1] - values[n - 2]
            } else {
                0.5 * (values[i + 1] - values[i - 1])
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Clip, ClipId, TrackKind};
    use crate::time::Fps;

    #[test]
    fn shuttle_snap_viewport_source_ramp_and_tangents() {
        let mut s = ShuttleState::default();
        s.press_l();
        s.press_l();
        assert_eq!(s.rate, 2);
        s.press_k();
        assert_eq!(s.rate, 0);
        s.press_j();
        assert_eq!(s.rate, -1);

        let mut tl = Timeline::new(Fps::FPS_30);
        let v1 = tl.add_track(TrackKind::Video, "V1");
        tl.track_mut(v1).unwrap().clips.push(Clip::new(
            ClipId(1),
            "a",
            Frame(0),
            Frame(30),
            Frame::ZERO,
        ));
        assert_eq!(snap_frame(Frame(28), &tl, Frame(100), 5, true, false), Frame(30));
        assert_eq!(snap_frame(Frame(28), &tl, Frame(100), 5, true, true), Frame(28));

        let src = SourceViewerRange { mark_in: Some(Frame(20)), mark_out: Some(Frame(10)) };
        assert!(src.validate().is_err());

        let vp = TimelineViewport::zoom_to_fit(&tl, 10);
        assert_eq!(vp.minimap_thumb(30), (0.0, 1.0));
        assert!(TimelineViewport::zoom_to_selection(Frame(20), Frame(10)).is_err());

        let ramp = [
            SpeedRampPoint { frame: Frame(0), speed_milli: 1000 },
            SpeedRampPoint { frame: Frame(10), speed_milli: 3000 },
        ];
        assert_eq!(eval_speed_ramp(&ramp, Frame(5)).unwrap(), 2000);

        let tangents = auto_bezier_tangents(&[0.0, 2.0, 6.0]);
        assert_eq!(tangents, vec![2.0, 3.0, 4.0]);
    }
}
