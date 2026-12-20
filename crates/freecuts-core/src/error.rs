//! Typed errors for every timeline operation. State is never touched on error.

use crate::model::{ClipId, TrackId};
use crate::time::Frame;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DomainError {
    Overlap { clip: String, start: Frame, end: Frame },
    TrackLocked { track: TrackId },
    TrackNotFound { track: TrackId },
    ClipNotFound { clip: ClipId },
    FormatMismatch { clip: String },
    InvalidTime { msg: String },
    OutOfBounds { msg: String },
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DomainError::Overlap { clip, start, end } => {
                write!(f, "overlap with clip '{clip}' at [{start}, {end})")
            }
            DomainError::TrackLocked { track } => write!(f, "track {} is locked", track.0),
            DomainError::TrackNotFound { track } => write!(f, "track {} not found", track.0),
            DomainError::ClipNotFound { clip } => write!(f, "clip {} not found", clip.0),
            DomainError::FormatMismatch { clip } => write!(f, "format mismatch on '{clip}'"),
            DomainError::InvalidTime { msg } => write!(f, "invalid time: {msg}"),
            DomainError::OutOfBounds { msg } => write!(f, "out of bounds: {msg}"),
        }
    }
}

impl std::error::Error for DomainError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_display_with_context() {
        let e = DomainError::Overlap { clip: "intro".into(), start: Frame(10), end: Frame(20) };
        let s = e.to_string();
        assert!(s.contains("intro"));
        assert!(s.contains("10"));
    }
}
