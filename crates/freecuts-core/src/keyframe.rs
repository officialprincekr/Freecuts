//! Keyframes: bezier, linear and hold interpolation on any property.
//!
//! Values are `f64` (animated properties are display/render values), but their
//! *timing* is integer [`Frame`]s, so evaluation is deterministic.
//! Randomness is never involved: bezier solving is deterministic Newton with a
//! bisection fallback.

use crate::error::DomainError;
use crate::time::Frame;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Interpolation from this keyframe to the next one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Interpolation {
    /// Jump to the next value at the next key.
    Hold,
    /// Straight line.
    Linear,
    /// Cubic bezier with normalized control points (CSS `cubic-bezier` style).
    Bezier { x1: f64, y1: f64, x2: f64, y2: f64 },
}

impl Interpolation {
    /// CSS ease presets.
    pub const EASE: Interpolation = Interpolation::Bezier { x1: 0.25, y1: 0.1, x2: 0.25, y2: 1.0 };
    pub const EASE_IN: Interpolation =
        Interpolation::Bezier { x1: 0.42, y1: 0.0, x2: 1.0, y2: 1.0 };
    pub const EASE_OUT: Interpolation =
        Interpolation::Bezier { x1: 0.0, y1: 0.0, x2: 0.58, y2: 1.0 };
    pub const EASE_IN_OUT: Interpolation =
        Interpolation::Bezier { x1: 0.42, y1: 0.0, x2: 0.58, y2: 1.0 };

    pub fn validate(self) -> Result<(), DomainError> {
        if let Interpolation::Bezier { x1, y1, x2, y2 } = self {
            if !x1.is_finite() || !y1.is_finite() || !x2.is_finite() || !y2.is_finite() {
                return Err(DomainError::OutOfBounds {
                    msg: "bezier control points must be finite".into(),
                });
            }
            if !(0.0..=1.0).contains(&x1) || !(0.0..=1.0).contains(&x2) {
                return Err(DomainError::OutOfBounds {
                    msg: "bezier x1 and x2 must be in 0.0..=1.0".into(),
                });
            }
        }
        Ok(())
    }

    fn ease(self, t: f64) -> f64 {
        match self {
            Interpolation::Hold => 0.0,
            Interpolation::Linear => t,
            Interpolation::Bezier { x1, y1, x2, y2 } => bezier_ease(t, x1, y1, x2, y2),
        }
    }
}

/// One keyframe: a frame, a value, and the shape of the segment that follows.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Keyframe {
    pub frame: Frame,
    pub value: f64,
    pub interp: Interpolation,
}

impl Keyframe {
    pub fn new(frame: Frame, value: f64, interp: Interpolation) -> Self {
        Keyframe { frame, value, interp }
    }

    pub fn validate(&self) -> Result<(), DomainError> {
        if !self.value.is_finite() {
            return Err(DomainError::OutOfBounds { msg: "keyframe value must be finite".into() });
        }
        self.interp.validate()
    }
}

/// A property's animation curve. Keys are always sorted by frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    keys: Vec<Keyframe>,
}

impl Curve {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn keys(&self) -> &[Keyframe] {
        &self.keys
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Inserts a key, replacing any existing key at the same frame.
    pub fn insert(&mut self, key: Keyframe) {
        match self.keys.binary_search_by_key(&key.frame, |k| k.frame) {
            Ok(i) => self.keys[i] = key,
            Err(i) => self.keys.insert(i, key),
        }
    }

    /// Returns the key at exactly `frame`.
    pub fn key_at(&self, frame: Frame) -> Option<Keyframe> {
        self.keys.binary_search_by_key(&frame, |k| k.frame).ok().map(|i| self.keys[i])
    }

    /// Removes the key at `frame`, returning it if present.
    pub fn remove(&mut self, frame: Frame) -> Option<Keyframe> {
        let i = self.keys.binary_search_by_key(&frame, |k| k.frame).ok()?;
        Some(self.keys.remove(i))
    }

    /// Value at `frame`: clamped before the first key and after the last.
    pub fn value_at(&self, frame: Frame) -> Option<f64> {
        let first = self.keys.first()?;
        if frame <= first.frame {
            return Some(first.value);
        }
        let last = self.keys.last()?;
        if frame >= last.frame {
            return Some(last.value);
        }
        let i = self.keys.partition_point(|k| k.frame <= frame) - 1;
        let a = &self.keys[i];
        let b = &self.keys[i + 1];
        let span = (b.frame - a.frame).as_i64() as f64;
        let t = ((frame - a.frame).as_i64() as f64 / span).clamp(0.0, 1.0);
        let eased = a.interp.ease(t);
        Some(a.value + (b.value - a.value) * eased)
    }

    /// Converts segments between keyframes to smooth Catmull-Rom auto-bezier curves (#34).
    pub fn apply_auto_bezier(&mut self) -> Result<(), DomainError> {
        if self.keys.iter().any(|k| !k.value.is_finite()) {
            return Err(DomainError::OutOfBounds {
                msg: "cannot compute auto-bezier on non-finite keyframe values".into(),
            });
        }
        if self.keys.len() < 2 {
            return Ok(());
        }
        let values: Vec<f32> = self.keys.iter().map(|k| k.value as f32).collect();
        let tangents = crate::viewport::auto_bezier_tangents(&values);
        for i in 0..self.keys.len() - 1 {
            let dv = self.keys[i + 1].value - self.keys[i].value;
            if dv.abs() <= 1e-9 {
                self.keys[i].interp = Interpolation::Linear;
            } else {
                let m0 = tangents[i] as f64;
                let m1 = tangents[i + 1] as f64;
                let y1 = (m0 / (3.0 * dv)).clamp(-2.0, 3.0);
                let y2 = (1.0 - m1 / (3.0 * dv)).clamp(-2.0, 3.0);
                self.keys[i].interp =
                    Interpolation::Bezier { x1: 1.0 / 3.0, y1, x2: 2.0 / 3.0, y2 };
            }
        }
        Ok(())
    }
}

/// Animated properties of a clip, keyed by property name (e.g. "opacity").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Animations {
    #[serde(flatten)]
    props: BTreeMap<String, Curve>,
}

impl Animations {
    pub fn curve(&self, property: &str) -> Option<&Curve> {
        self.props.get(property)
    }

    pub fn curve_mut(&mut self, property: &str) -> &mut Curve {
        self.props.entry(property.to_string()).or_default()
    }

    pub fn value_at(&self, property: &str, frame: Frame) -> Option<f64> {
        self.props.get(property)?.value_at(frame)
    }

    pub fn is_empty(&self) -> bool {
        self.props.values().all(|c| c.is_empty())
    }
}

/// Solves y for x on a cubic bezier with endpoints (0,0) and (1,1).
/// Deterministic: Newton with bisection fallback.
fn bezier_ease(x: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let bx = |t: f64| {
        let mt = 1.0 - t;
        3.0 * mt * mt * t * x1 + 3.0 * mt * t * t * x2 + t * t * t
    };
    let by = |t: f64| {
        let mt = 1.0 - t;
        3.0 * mt * mt * t * y1 + 3.0 * mt * t * t * y2 + t * t * t
    };
    // Newton iterations from t = x, then bisection to guarantee bounds.
    let mut t = x.clamp(0.0, 1.0);
    for _ in 0..8 {
        let err = bx(t) - x;
        if err.abs() < 1e-9 {
            return by(t);
        }
        let d = 3.0 * (1.0 - t) * (1.0 - t) * x1
            + 6.0 * (1.0 - t) * t * (x2 - x1)
            + 3.0 * t * t * (1.0 - x2);
        if d.abs() < 1e-9 {
            break;
        }
        t = (t - err / d).clamp(0.0, 1.0);
    }
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for _ in 0..24 {
        t = 0.5 * (lo + hi);
        if bx(t) < x {
            lo = t;
        } else {
            hi = t;
        }
    }
    by(0.5 * (lo + hi))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_curve_has_no_value() {
        assert_eq!(Curve::new().value_at(Frame(0)), None);
    }

    #[test]
    fn single_key_is_constant() {
        let mut c = Curve::new();
        c.insert(Keyframe::new(Frame(10), 5.0, Interpolation::Linear));
        assert_eq!(c.value_at(Frame(0)), Some(5.0));
        assert_eq!(c.value_at(Frame(10)), Some(5.0));
        assert_eq!(c.value_at(Frame(999)), Some(5.0));
    }

    #[test]
    fn linear_interpolates() {
        let mut c = Curve::new();
        c.insert(Keyframe::new(Frame(0), 0.0, Interpolation::Linear));
        c.insert(Keyframe::new(Frame(10), 10.0, Interpolation::Linear));
        assert!((c.value_at(Frame(5)).unwrap() - 5.0).abs() < 1e-9);
        assert!((c.value_at(Frame(2)).unwrap() - 2.0).abs() < 1e-9);
    }

    #[test]
    fn hold_keeps_previous_value_until_next_key() {
        let mut c = Curve::new();
        c.insert(Keyframe::new(Frame(0), 1.0, Interpolation::Hold));
        c.insert(Keyframe::new(Frame(10), 2.0, Interpolation::Hold));
        assert_eq!(c.value_at(Frame(9)), Some(1.0));
        assert_eq!(c.value_at(Frame(10)), Some(2.0));
    }

    #[test]
    fn bezier_ease_in_out_is_symmetric() {
        let mut c = Curve::new();
        c.insert(Keyframe::new(Frame(0), 0.0, Interpolation::EASE_IN_OUT));
        c.insert(Keyframe::new(Frame(100), 1.0, Interpolation::Linear));
        let mid = c.value_at(Frame(50)).unwrap();
        assert!((mid - 0.5).abs() < 1e-6, "mid = {mid}");
        let q = c.value_at(Frame(25)).unwrap();
        let r = c.value_at(Frame(75)).unwrap();
        assert!((q + r - 1.0).abs() < 1e-6, "symmetry: {q} + {r}");
    }

    #[test]
    fn bezier_is_bounded_for_extreme_handles() {
        let mut c = Curve::new();
        c.insert(Keyframe::new(
            Frame(0),
            0.0,
            Interpolation::Bezier { x1: 0.99, y1: 0.0, x2: 0.01, y2: 1.0 },
        ));
        c.insert(Keyframe::new(Frame(10), 1.0, Interpolation::Linear));
        for f in 0..=10 {
            let v = c.value_at(Frame(f)).unwrap();
            assert!((0.0..=1.0).contains(&v), "frame {f}: {v}");
        }
    }

    #[test]
    fn insert_keeps_sorted_and_replaces_duplicate_frame() {
        let mut c = Curve::new();
        c.insert(Keyframe::new(Frame(20), 2.0, Interpolation::Linear));
        c.insert(Keyframe::new(Frame(10), 1.0, Interpolation::Linear));
        c.insert(Keyframe::new(Frame(10), 9.0, Interpolation::Hold));
        let frames: Vec<i64> = c.keys().iter().map(|k| k.frame.0).collect();
        assert_eq!(frames, vec![10, 20]);
        assert_eq!(c.keys()[0].value, 9.0);
    }

    #[test]
    fn key_at_reads_exact_frame() {
        let mut c = Curve::new();
        c.insert(Keyframe::new(Frame(10), 1.5, Interpolation::Hold));
        assert_eq!(c.key_at(Frame(10)), Some(Keyframe::new(Frame(10), 1.5, Interpolation::Hold)));
        assert_eq!(c.key_at(Frame(11)), None);
    }

    #[test]
    fn remove_deletes_exact_key() {
        let mut c = Curve::new();
        c.insert(Keyframe::new(Frame(10), 1.0, Interpolation::Linear));
        assert!(c.remove(Frame(10)).is_some());
        assert!(c.remove(Frame(10)).is_none());
        assert!(c.is_empty());
    }

    #[test]
    fn animations_read_percent_at_frame() {
        let mut a = Animations::default();
        let curve = a.curve_mut("opacity");
        curve.insert(Keyframe::new(Frame(0), 0.0, Interpolation::Linear));
        curve.insert(Keyframe::new(Frame(10), 1.0, Interpolation::Linear));
        assert_eq!(a.value_at("opacity", Frame(5)), Some(0.5));
        assert_eq!(a.value_at("scale", Frame(5)), None);
    }

    #[test]
    fn ease_preset_validation_and_auto_bezier() {
        let mut c = Curve::new();
        c.insert(Keyframe::new(Frame(0), 0.0, Interpolation::EASE));
        c.insert(Keyframe::new(Frame(10), 1.0, Interpolation::Linear));
        assert!(c.keys()[0].validate().is_ok());
        let mid = c.value_at(Frame(5)).unwrap();
        assert!(mid > 0.5 && mid < 1.0);

        assert!(Keyframe::new(Frame(0), f64::NAN, Interpolation::Linear).validate().is_err());
        assert!(
            Keyframe::new(
                Frame(0),
                1.0,
                Interpolation::Bezier { x1: -0.1, y1: 0.0, x2: 0.5, y2: 1.0 },
            )
            .validate()
            .is_err()
        );
        assert!(
            Keyframe::new(
                Frame(0),
                1.0,
                Interpolation::Bezier { x1: 0.2, y1: 0.0, x2: 1.2, y2: 1.0 },
            )
            .validate()
            .is_err()
        );

        let mut auto = Curve::new();
        auto.insert(Keyframe::new(Frame(0), 0.0, Interpolation::Linear));
        auto.insert(Keyframe::new(Frame(10), 5.0, Interpolation::Linear));
        auto.insert(Keyframe::new(Frame(20), 10.0, Interpolation::Linear));
        auto.apply_auto_bezier().unwrap();
        assert!(matches!(auto.keys()[0].interp, Interpolation::Bezier { .. }));
        assert!((auto.value_at(Frame(5)).unwrap() - 2.5).abs() < 0.2);
    }
}
