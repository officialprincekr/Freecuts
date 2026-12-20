//! Pure-Rust timeline viewport & interaction state: magnetic snapping,
//! J/K/L shuttle, snapping w/ modifier override, scrub/zoom/minimap,
//! source viewer in/out, adjustment layer stack, speed ramps, auto-bezier
//! (#5, #6, #8, #9, #12, #14, #22–#24, #26, #27, #32, #34).

use crate::error::DomainError;
use crate::model::{MAX_SPEED_MILLI, MIN_SPEED_MILLI, Timeline};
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

    /// Steps the playhead by `delta` frames, clamped to `[0, tl.duration()]`.
    pub fn step_frame(&mut self, tl: &Timeline, delta: i64) -> Frame {
        self.playhead = tl.frame_step(self.playhead, delta);
        self.playhead
    }

    /// Advances the playhead by one tick at the current shuttle `rate`,
    /// clamped to `[0, tl.duration()]`.
    pub fn advance_tick(&mut self, tl: &Timeline) -> Frame {
        self.step_frame(tl, self.rate as i64)
    }

    /// Seeks the playhead to `frame`, clamped to `[0, tl.duration()]`.
    pub fn seek(&mut self, tl: &Timeline, frame: Frame) -> Frame {
        let max = tl.duration().as_i64();
        self.playhead = Frame(frame.as_i64().clamp(0, max));
        self.playhead
    }

    pub fn speed_numerator(&self) -> i32 {
        self.rate as i32
    }

    pub fn speed_denominator(&self) -> u32 {
        1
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
    let max_dist = threshold as u64;
    let mut best = target;
    let mut best_dist: Option<u64> = None;
    let candidates = tl
        .cut_points()
        .into_iter()
        .chain(tl.markers.iter().map(|m| m.frame))
        .chain(std::iter::once(playhead));
    for c in candidates {
        let d = c.as_i64().abs_diff(target.as_i64());
        if d <= max_dist && best_dist.is_none_or(|b| d < b) {
            best_dist = Some(d);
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
        if let Some(i) = self.mark_in
            && i.as_i64() < 0
        {
            return Err(DomainError::OutOfBounds {
                msg: "source viewer mark_in must be non-negative".into(),
            });
        }
        if let Some(o) = self.mark_out
            && o.as_i64() < 0
        {
            return Err(DomainError::OutOfBounds {
                msg: "source viewer mark_out must be non-negative".into(),
            });
        }
        if let (Some(i), Some(o)) = (self.mark_in, self.mark_out)
            && o <= i
        {
            return Err(DomainError::InvalidTime {
                msg: "source viewer mark_out must be after mark_in".into(),
            });
        }
        Ok(())
    }

    pub fn duration(&self) -> Option<Frame> {
        match (self.mark_in, self.mark_out) {
            (Some(i), Some(o)) if o > i => Some(o - i),
            _ => None,
        }
    }
}

/// Timeline viewport zoom & minimap window (#9, #23, #24).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineViewport {
    pub start: Frame,
    pub visible_frames: i64,
}

impl TimelineViewport {
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.start.as_i64() < 0 {
            return Err(DomainError::OutOfBounds {
                msg: "viewport start must be non-negative".into(),
            });
        }
        if self.visible_frames <= 0 {
            return Err(DomainError::OutOfBounds {
                msg: "viewport visible_frames must be positive".into(),
            });
        }
        Ok(())
    }

    pub fn zoom_to_fit(tl: &Timeline, min_frames: i64) -> Self {
        TimelineViewport {
            start: Frame::ZERO,
            visible_frames: tl.duration().as_i64().max(min_frames.max(1)),
        }
    }

    pub fn zoom_to_selection(sel_start: Frame, sel_end: Frame) -> Result<Self, DomainError> {
        if sel_start.as_i64() < 0 {
            return Err(DomainError::OutOfBounds {
                msg: "selection start must be non-negative".into(),
            });
        }
        if sel_end <= sel_start {
            return Err(DomainError::InvalidTime {
                msg: "selection end must be after start".into(),
            });
        }
        let span = sel_end
            .as_i64()
            .checked_sub(sel_start.as_i64())
            .ok_or_else(|| DomainError::OutOfBounds { msg: "selection span overflow".into() })?;
        Ok(TimelineViewport { start: sel_start, visible_frames: span })
    }

    /// Pans the viewport by `delta` frames, clamped within `[0, max(0, max_end - visible_frames)]`.
    pub fn pan(&mut self, delta: i64, max_end: Frame) {
        let max_start = max_end.as_i64().saturating_sub(self.visible_frames.max(1)).max(0);
        self.start = Frame(self.start.as_i64().saturating_add(delta).clamp(0, max_start));
    }

    /// Scales `visible_frames` by `num / den`, clamped to `[min_frames.max(1), max_frames.max(1)]`.
    pub fn zoom_by(
        &mut self,
        num: u32,
        den: u32,
        min_frames: i64,
        max_frames: i64,
    ) -> Result<(), DomainError> {
        if num == 0 || den == 0 {
            return Err(DomainError::OutOfBounds {
                msg: "zoom ratio numerator and denominator must be > 0".into(),
            });
        }
        let lo = min_frames.max(1);
        let hi = max_frames.max(lo);
        let scaled = (self.visible_frames.max(1) as i128 * num as i128 / den as i128)
            .clamp(lo as i128, hi as i128) as i64;
        self.visible_frames = scaled;
        Ok(())
    }

    /// Normalized `(start_ratio, width_ratio)` for minimap thumb rendering (#24).
    pub fn minimap_thumb(&self, total_frames: i64) -> (f32, f32) {
        if total_frames <= 0 || self.visible_frames <= 0 {
            return (0.0, 1.0);
        }
        let start_clamped = self.start.as_i64().max(0);
        let s = (start_clamped as f32 / total_frames as f32).clamp(0.0, 1.0);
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

impl AdjustmentLayer {
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.name.trim().is_empty() {
            return Err(DomainError::OutOfBounds {
                msg: "adjustment layer name cannot be empty".into(),
            });
        }
        if self.effects.iter().any(|e| e.trim().is_empty()) {
            return Err(DomainError::OutOfBounds {
                msg: "adjustment layer effect ids cannot be empty".into(),
            });
        }
        Ok(())
    }
}

/// Speed ramp control point (`frame`, `speed_milli` in 100..=100_000) (#26, #27).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeedRampPoint {
    pub frame: Frame,
    pub speed_milli: u32,
}

/// Interpolation shape between speed ramp control points (#25–#27).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpeedRampCurve {
    #[default]
    Linear,
    Smooth,
}

/// Clip speed ramp attachment (#25–#27).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeedRamp {
    pub points: Vec<SpeedRampPoint>,
    #[serde(default)]
    pub curve: SpeedRampCurve,
}

impl SpeedRamp {
    pub fn new(points: Vec<SpeedRampPoint>, curve: SpeedRampCurve) -> Self {
        SpeedRamp { points, curve }
    }

    pub fn validate(&self) -> Result<(), DomainError> {
        validate_speed_ramp_points(&self.points)
    }

    pub fn speed_at(&self, frame: Frame) -> Result<u32, DomainError> {
        validate_speed_ramp_points(&self.points)?;
        if frame <= self.points[0].frame {
            return Ok(self.points[0].speed_milli);
        }
        for w in self.points.windows(2) {
            if frame <= w[1].frame {
                let span = (w[1].frame - w[0].frame).as_i64() as i128;
                let t = (frame - w[0].frame).as_i64() as i128;
                let v0 = w[0].speed_milli as i128;
                let v1 = w[1].speed_milli as i128;
                return match self.curve {
                    SpeedRampCurve::Linear => Ok((v0 + (v1 - v0) * t / span) as u32),
                    SpeedRampCurve::Smooth => {
                        let u = t as f64 / span as f64;
                        let s = u * u * (3.0 - 2.0 * u);
                        Ok((v0 as f64 + (v1 - v0) as f64 * s).round() as u32)
                    }
                };
            }
        }
        Ok(self.points.last().unwrap().speed_milli)
    }
}

fn validate_speed_ramp_points(points: &[SpeedRampPoint]) -> Result<(), DomainError> {
    if points.is_empty() {
        return Err(DomainError::OutOfBounds { msg: "speed ramp has no points".into() });
    }
    for p in points {
        if p.frame.as_i64() < 0 {
            return Err(DomainError::OutOfBounds {
                msg: "speed ramp point frame must be non-negative".into(),
            });
        }
        if !(MIN_SPEED_MILLI..=MAX_SPEED_MILLI).contains(&p.speed_milli) {
            return Err(DomainError::OutOfBounds {
                msg: format!(
                    "speed ramp speed_milli must be in {MIN_SPEED_MILLI}..={MAX_SPEED_MILLI}"
                ),
            });
        }
    }
    for w in points.windows(2) {
        if w[1].frame <= w[0].frame {
            return Err(DomainError::InvalidTime {
                msg: "speed ramp points must be strictly ordered".into(),
            });
        }
    }
    Ok(())
}

/// Evaluates piecewise-linear speed ramp at `frame` (#26, #27).
pub fn eval_speed_ramp(points: &[SpeedRampPoint], frame: Frame) -> Result<u32, DomainError> {
    validate_speed_ramp_points(points)?;
    if frame <= points[0].frame {
        return Ok(points[0].speed_milli);
    }
    for w in points.windows(2) {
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
    if n == 1 || values.iter().any(|v| !v.is_finite()) {
        return vec![0.0; n];
    }
    (0..n)
        .map(|i| {
            let slope = if i == 0 {
                values[1] - values[0]
            } else if i + 1 == n {
                values[n - 1] - values[n - 2]
            } else {
                0.5 * (values[i + 1] - values[i - 1])
            };
            if slope.is_finite() { slope } else { 0.0 }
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
        assert_eq!(s.speed_numerator(), 2);
        assert_eq!(s.speed_denominator(), 1);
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
        assert_eq!(snap_frame(Frame(28), &tl, Frame(100), 5, false, false), Frame(28));
        assert_eq!(snap_frame(Frame(28), &tl, Frame(100), 0, true, false), Frame(28));
        assert_eq!(snap_frame(Frame(28), &tl, Frame(100), i64::MAX, true, false), Frame(30));

        // Shuttle step/advance/seek clamped to [0, duration].
        assert_eq!(s.seek(&tl, Frame(15)), Frame(15));
        assert_eq!(s.advance_tick(&tl), Frame(14));
        assert_eq!(s.step_frame(&tl, 100), Frame(30));
        assert_eq!(s.step_frame(&tl, -100), Frame(0));

        let src = SourceViewerRange { mark_in: Some(Frame(20)), mark_out: Some(Frame(10)) };
        assert!(src.validate().is_err());
        assert!(SourceViewerRange { mark_in: Some(Frame(-1)), mark_out: None }.validate().is_err());
        assert!(SourceViewerRange { mark_in: None, mark_out: Some(Frame(-1)) }.validate().is_err());
        let good_src = SourceViewerRange { mark_in: Some(Frame(5)), mark_out: Some(Frame(25)) };
        assert_eq!(good_src.validate(), Ok(()));
        assert_eq!(good_src.duration(), Some(Frame(20)));

        let mut vp = TimelineViewport::zoom_to_fit(&tl, 10);
        assert_eq!(vp.validate(), Ok(()));
        assert_eq!(vp.minimap_thumb(30), (0.0, 1.0));
        assert!(TimelineViewport::zoom_to_selection(Frame(20), Frame(10)).is_err());
        assert!(TimelineViewport::zoom_to_selection(Frame(-5), Frame(10)).is_err());
        vp.pan(10, Frame(60));
        vp.zoom_by(1, 2, 5, 100).unwrap();
        assert_eq!(vp.visible_frames, 15);
        assert!(TimelineViewport { start: Frame(-1), visible_frames: 10 }.validate().is_err());
        assert_eq!(
            TimelineViewport { start: Frame(-5), visible_frames: 0 }.minimap_thumb(30),
            (0.0, 1.0)
        );

        let ramp = [
            SpeedRampPoint { frame: Frame(0), speed_milli: 1000 },
            SpeedRampPoint { frame: Frame(10), speed_milli: 3000 },
        ];
        assert_eq!(eval_speed_ramp(&ramp, Frame(5)).unwrap(), 2000);

        // Unordered ramp rejected even when querying <= points[0].frame.
        let bad_order = [
            SpeedRampPoint { frame: Frame(10), speed_milli: 1000 },
            SpeedRampPoint { frame: Frame(5), speed_milli: 2000 },
        ];
        assert!(eval_speed_ramp(&bad_order, Frame(0)).is_err());
        // Out-of-range speed rejected.
        let bad_speed = [SpeedRampPoint { frame: Frame(0), speed_milli: 50 }];
        assert!(eval_speed_ramp(&bad_speed, Frame(0)).is_err());

        let smooth_ramp = SpeedRamp::new(ramp.to_vec(), SpeedRampCurve::Smooth);
        assert_eq!(smooth_ramp.speed_at(Frame(5)).unwrap(), 2000);

        let tangents = auto_bezier_tangents(&[0.0, 2.0, 6.0]);
        assert_eq!(tangents, vec![2.0, 3.0, 4.0]);
        assert!(auto_bezier_tangents(&[]).is_empty());
        assert_eq!(auto_bezier_tangents(&[4.0]), vec![0.0]);
        assert_eq!(auto_bezier_tangents(&[0.0, f32::NAN, 1.0]), vec![0.0, 0.0, 0.0]);
    }

    #[test]
    fn shuttle_clamping_and_reversal() {
        let mut s = ShuttleState::default();
        for _ in 0..12 {
            s.press_l();
        }
        assert_eq!(s.rate, 8);
        s.press_j();
        assert_eq!(s.rate, -1);
        for _ in 0..12 {
            s.press_j();
        }
        assert_eq!(s.rate, -8);
        s.press_l();
        assert_eq!(s.rate, 1);
    }

    #[test]
    fn adjustment_layer_validation() {
        let ok = AdjustmentLayer {
            name: "LUT Grade".into(),
            effects: vec!["lut".into()],
            enabled: true,
        };
        assert_eq!(ok.validate(), Ok(()));
        assert!(AdjustmentLayer::default().validate().is_err());
        let bad_fx =
            AdjustmentLayer { name: "Grade".into(), effects: vec![" ".into()], enabled: true };
        assert!(bad_fx.validate().is_err());
    }
}
