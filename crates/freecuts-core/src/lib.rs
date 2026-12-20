//! freecuts-core — timeline model, commands, integer time domain, validation
//!
//! Zero UI, zero FFmpeg. Reused by desktop, CLI and web.

use std::fmt;

/// Exact rational for FPS (e.g., 30000/1001 for 30fps CFR).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rational {
    pub num: i64,
    pub den: i64,
}

impl Rational {
    pub fn new(num: i64, den: i64) -> Self {
        assert!(den != 0, "FPS denominator cannot be zero");
        let g = _gcd(num.abs(), den.abs());
        Rational { num: num / g, den: den / g }
    }

    pub fn to_f64(self) -> f64 {
        self.num as f64 / self.den as f64
    }
}

fn _gcd(a: i64, b: i64) -> i64 {
    let mut a = a;
    let mut b = b;
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

/// Project FPS, stored as exact rational.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fps(pub Rational);

/// Integer frame count from project start (0-based).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Frame(pub i64);

/// Timestamp in seconds (float for display/EDL only).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timestamp(pub f64);

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}

impl fmt::Display for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}f", self.0)
    }
}

/// Convert integer frames to timestamp.
pub fn frames_to_timestamp(frames: Frame, fps: Fps) -> Timestamp {
    // frame / fps = frame * den / num. Float only here, for display.
    let num = frames.0 as f64 * fps.0.den as f64;
    let den = fps.0.num as f64;
    Timestamp(num / den)
}

/// Convert timestamp to nearest integer frame count.
pub fn timestamp_to_frames(ts: Timestamp, fps: Fps) -> Frame {
    // frames = ts * fps = ts * num / den, rounded to nearest integer frame.
    let frames = ts.0 * fps.0.num as f64 / fps.0.den as f64;
    Frame(frames.round() as i64)
}

/// Project time domain with integer frame positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeDomain {
    pub fps: Fps,
    pub clips: Vec<Clip>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clip {
    pub name: String,
    pub start: Frame,
    pub duration: Frame,
    pub fps: Fps,
}

impl Clip {
    pub fn start_timestamp(self, fps: Fps) -> Timestamp {
        frames_to_timestamp(self.start, fps)
    }

    pub fn duration_frames(self) -> i64 {
        self.duration.0
    }
}

// === Domain errors ===

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DomainError {
    Overlap { clip: String, start: Frame, end: Frame },
    TrackLocked { track: usize },
    FormatMismatch { clip: String },
    InvalidTime { msg: String },
    OutOfBounds { msg: String },
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DomainError::Overlap { clip, start, end } => {
                write!(f, "Overlap on '{}' [{}, {}]", clip, start, end)
            }
            DomainError::TrackLocked { track } => write!(f, "Track {} locked", track),
            DomainError::FormatMismatch { clip } => write!(f, "Format mismatch on '{}'", clip),
            DomainError::InvalidTime { msg } => write!(f, "Invalid time: {}", msg),
            DomainError::OutOfBounds { msg } => write!(f, "Out of bounds: {}", msg),
        }
    }
}

// === Command trait ===

pub trait Command: Send + Sync + fmt::Debug {
    fn apply(self, domain: &mut TimeDomain) -> Result<(), DomainError>;
    fn name(&self) -> &str;
}

/// InsertClip command.
#[derive(Clone, Debug)]
pub struct InsertClipCmd {
    pub name: String,
    pub start: Frame,
    pub duration: Frame,
    pub fps: Fps,
}

impl Command for InsertClipCmd {
    fn apply(self, domain: &mut TimeDomain) -> Result<(), DomainError> {
        let end = Frame(self.start.0 + self.duration.0);
        for clip in &domain.clips {
            let clip_end = Frame(clip.start.0 + clip.duration.0);
            if self.start.0 < clip_end.0 && end.0 > clip.start.0 {
                return Err(DomainError::Overlap {
                    clip: clip.name.clone(),
                    start: self.start,
                    end,
                });
            }
        }
        domain.clips.push(Clip {
            name: self.name.clone(),
            start: self.start,
            duration: self.duration,
            fps: self.fps,
        });
        Ok(())
    }

    fn name(&self) -> &str {
        &self.name
    }
}

/// RemoveClip command.
#[derive(Clone, Debug)]
pub struct RemoveClipCmd {
    pub name: String,
}

impl Command for RemoveClipCmd {
    fn apply(self, domain: &mut TimeDomain) -> Result<(), DomainError> {
        let idx = domain.clips.iter().position(|c| c.name == self.name);
        match idx {
            Some(i) => {
                domain.clips.remove(i);
                Ok(())
            }
            None => Err(DomainError::InvalidTime {
                msg: format!("Clip {} not found in domain", self.name),
            }),
        }
    }

    fn name(&self) -> &str {
        &self.name
    }
}

// === Standalone invert functions ===

pub fn invert_insert(cmd: InsertClipCmd) -> RemoveClipCmd {
    RemoveClipCmd { name: cmd.name }
}

pub fn invert_remove(cmd: RemoveClipCmd) -> InsertClipCmd {
    InsertClipCmd {
        name: cmd.name,
        start: Frame(0),
        duration: Frame(0),
        fps: Fps(Rational::new(30000, 1001)),
    }
}

// === Domain validation ===

pub fn validate_domain(domain: &TimeDomain) -> Result<(), DomainError> {
    for (i, clip) in domain.clips.iter().enumerate() {
        if clip.start.0 < 0 {
            return Err(DomainError::OutOfBounds {
                msg: format!("Clip {} has negative start frame", clip.name),
            });
        }
        if clip.duration.0 <= 0 {
            return Err(DomainError::OutOfBounds {
                msg: format!("Clip {} has non-positive duration", clip.name),
            });
        }
        let end = Frame(clip.start.0 + clip.duration.0);
        for other in domain.clips.iter().skip(i + 1) {
            let other_end = Frame(other.start.0 + other.duration.0);
            if clip.start.0 < other_end.0 && end.0 > other.start.0 {
                return Err(DomainError::Overlap {
                    clip: other.name.clone(),
                    start: end,
                    end: other_end,
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rational_new_and_to_f64() {
        let r = Rational::new(30000, 1001);
        assert_eq!(r.num, 30000);
        assert_eq!(r.den, 1001);
        assert!((r.to_f64() - 30000.0/1001.0).abs() < 1e-6);
    }

    #[test]
    fn test_frames_to_timestamp() {
        let fps = Fps(Rational::new(30000, 1001));
        let frame = Frame(1);
        let ts = frames_to_timestamp(frame, fps);
        let expected = 1.0 / (30000.0/1001.0);
        assert!((ts.0 - expected).abs() < 1e-7);
    }

    #[test]
    fn test_insert_clip_into_empty_domain() {
        let mut domain = TimeDomain {
            fps: Fps(Rational::new(30000, 1001)),
            clips: vec![],
        };
        let cmd = InsertClipCmd {
            name: "bg".into(),
            start: Frame(0),
            duration: Frame(180),
            fps: Fps(Rational::new(30000, 1001)),
        };
        cmd.apply(&mut domain).unwrap();
        assert_eq!(domain.clips.len(), 1);
        assert_eq!(domain.clips[0].name, "bg");
        assert_eq!(domain.clips[0].start, Frame(0));
        assert_eq!(domain.clips[0].duration, Frame(180));
        assert!(validate_domain(&domain).is_ok());
    }

    #[test]
    fn test_insert_overlap_rejected() {
        let mut domain = TimeDomain {
            fps: Fps(Rational::new(30000, 1001)),
            clips: vec![Clip {
                name: "existing".into(),
                start: Frame(60),
                duration: Frame(120),
                fps: Fps(Rational::new(30000, 1001)),
            }],
        };
        let cmd = InsertClipCmd {
            name: "new".into(),
            start: Frame(30),
            duration: Frame(120),
            fps: Fps(Rational::new(30000, 1001)),
        };
        let result = cmd.apply(&mut domain);
        assert!(matches!(result, Err(DomainError::Overlap { .. })));
    }

    #[test]
    fn test_insert_remove_undo_redo_cycle() {
        let mut domain = TimeDomain {
            fps: Fps(Rational::new(30000, 1001)),
            clips: vec![],
        };
        let cmd_in = InsertClipCmd {
            name: "test".into(),
            start: Frame(0),
            duration: Frame(60),
            fps: Fps(Rational::new(30000, 1001)),
        };
        cmd_in.apply(&mut domain).unwrap();
        assert_eq!(domain.clips.len(), 1);

        let cmd_remove = RemoveClipCmd {
            name: "test".into(),
        };
        let _ = cmd_remove.clone().apply(&mut domain);
        assert_eq!(domain.clips.len(), 0);

        let inv = invert_remove(cmd_remove);
        let cmd_redo = inv;
        cmd_redo.apply(&mut domain).unwrap();
        assert_eq!(domain.clips.len(), 1);
        assert_eq!(domain.clips[0].name, "test");
    }
}
