//! Integer time domain: exact rational frame rates, integer frame positions.
//!
//! Law: all positions/durations are integer frame counts at project fps;
//! fps is an exact rational (e.g. 30000/1001). Floats exist only for display.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::ops::{Add, Sub};

/// Exact rational number, always stored in lowest terms with positive denominator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rational {
    num: i64,
    den: i64,
}

impl Rational {
    /// Creates a reduced rational. Panics on zero denominator.
    pub fn new(num: i64, den: i64) -> Self {
        assert!(den != 0, "rational denominator cannot be zero");
        let sign = if den < 0 { -1 } else { 1 };
        let g = gcd(num.abs(), den.abs()).max(1);
        Rational { num: sign * num / g, den: sign * den / g }
    }

    pub fn num(self) -> i64 {
        self.num
    }

    pub fn den(self) -> i64 {
        self.den
    }

    /// Display-only float value. Never use for clip identity.
    pub fn to_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}

fn gcd(a: i64, b: i64) -> i64 {
    let (mut a, mut b) = (a, b);
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

/// Frame rate as an exact rational (e.g. 30000/1001 for 29.97).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Fps(pub Rational);

impl Fps {
    pub const FPS_24: Fps = Fps(Rational { num: 24, den: 1 });
    pub const FPS_25: Fps = Fps(Rational { num: 25, den: 1 });
    pub const FPS_30: Fps = Fps(Rational { num: 30, den: 1 });
    pub const FPS_60: Fps = Fps(Rational { num: 60, den: 1 });
    pub const FPS_23_976: Fps = Fps(Rational { num: 24000, den: 1001 });
    pub const FPS_29_97: Fps = Fps(Rational { num: 30000, den: 1001 });
    pub const FPS_59_94: Fps = Fps(Rational { num: 60000, den: 1001 });

    pub fn new(num: i64, den: i64) -> Self {
        Fps(Rational::new(num, den))
    }

    pub fn rational(self) -> Rational {
        self.0
    }
}

impl fmt::Display for Fps {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} fps", self.0)
    }
}

/// Integer frame count from project start (0-based).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Frame(pub i64);

impl Frame {
    pub const ZERO: Frame = Frame(0);

    pub fn saturating_add(self, other: Frame) -> Frame {
        Frame(self.0.saturating_add(other.0))
    }

    pub fn saturating_sub(self, other: Frame) -> Frame {
        // Clamp at zero: negative frame positions are invalid by law.
        Frame((self.0 - other.0).max(0))
    }

    pub fn as_i64(self) -> i64 {
        self.0
    }
}

impl Add for Frame {
    type Output = Frame;
    fn add(self, rhs: Frame) -> Frame {
        Frame(self.0 + rhs.0)
    }
}

impl Sub for Frame {
    type Output = Frame;
    fn sub(self, rhs: Frame) -> Frame {
        Frame(self.0 - rhs.0)
    }
}

impl fmt::Display for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}f", self.0)
    }
}

/// Seconds, for display and interchange formats only.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timestamp(pub f64);

impl Timestamp {
    /// Exact-ish conversion: frame * den / num.
    pub fn from_frame(frame: Frame, fps: Fps) -> Self {
        Timestamp(frame.0 as f64 * fps.0.den as f64 / fps.0.num as f64)
    }

    /// Nearest integer frame at the given rate (round half away from zero).
    pub fn to_frame(self, fps: Fps) -> Frame {
        let frames = self.0 * fps.0.num as f64 / fps.0.den as f64;
        Frame(frames.round() as i64)
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.3}s", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rational_reduces_to_lowest_terms() {
        let r = Rational::new(60000, 2002);
        assert_eq!(r, Rational::new(30000, 1001));
    }

    #[test]
    fn rational_normalizes_negative_denominator() {
        let r = Rational::new(30, -10);
        assert_eq!(r.num(), -3);
        assert_eq!(r.den(), 1);
    }

    #[test]
    fn ntsc_rate_is_exact() {
        let fps = Fps::FPS_29_97;
        assert_eq!(fps.rational().num(), 30000);
        assert_eq!(fps.rational().den(), 1001);
    }

    #[test]
    fn frame_to_timestamp_uses_rational() {
        let ts = Timestamp::from_frame(Frame(1), Fps::FPS_29_97);
        assert!((ts.0 - 1001.0 / 30000.0).abs() < 1e-12);
    }

    #[test]
    fn timestamp_roundtrips_to_nearest_frame() {
        for frame in [0, 1, 29, 30, 1000, 17999] {
            let ts = Timestamp::from_frame(Frame(frame), Fps::FPS_29_97);
            assert_eq!(ts.to_frame(Fps::FPS_29_97), Frame(frame), "frame {frame}");
        }
    }

    #[test]
    fn timestamp_rounds_half_up() {
        let ts = Timestamp(1.0 / 60.0 + 0.001); // just past half a frame at 30fps
        assert_eq!(ts.to_frame(Fps::FPS_30), Frame(1));
    }

    #[test]
    fn frame_arithmetic_is_integer() {
        let a = Frame(10);
        let b = Frame(25);
        assert_eq!(a + b, Frame(35));
        assert_eq!(b - a, Frame(15));
        assert_eq!(a.saturating_sub(Frame(100)), Frame(0));
    }
}
