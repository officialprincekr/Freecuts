//! Timeline model: tracks, clips, markers. Pure data, no UI, no FFmpeg.

use crate::error::DomainError;
use crate::keyframe::Animations;
use crate::time::{Fps, Frame};
use serde::{Deserialize, Serialize};

/// Stable identity for a clip. Never reused within a project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ClipId(pub u64);

/// Stable identity for a track.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TrackId(pub u64);

/// What a track carries. Mirrors the parity matrix's track kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackKind {
    Video,
    Audio,
    Text,
    Sticker,
    Effect,
}

/// A clip on a track: integer start/duration at project fps, plus source range.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: ClipId,
    pub name: String,
    /// Timeline position, integer frames from project start.
    pub start: Frame,
    /// Timeline duration, integer frames.
    pub duration: Frame,
    /// First source frame used (for trim/slip), integer frames.
    pub source_in: Frame,
    /// Animated properties (opacity, scale, ...), keyed by property name.
    #[serde(default)]
    pub animations: Animations,
}

impl Clip {
    pub fn end(&self) -> Frame {
        self.start + self.duration
    }

    /// Half-open overlap test [start, end).
    pub fn overlaps(&self, other_start: Frame, other_duration: Frame) -> bool {
        let other_end = other_start + other_duration;
        self.start < other_end && self.end() > other_start
    }
}

/// A track: ordered clips plus lock/mute/visibility state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: TrackId,
    pub kind: TrackKind,
    pub name: String,
    pub locked: bool,
    pub muted: bool,
    pub hidden: bool,
    pub clips: Vec<Clip>,
}

impl Track {
    pub fn new(id: TrackId, kind: TrackKind, name: impl Into<String>) -> Self {
        Track {
            id,
            kind,
            name: name.into(),
            locked: false,
            muted: false,
            hidden: false,
            clips: Vec::new(),
        }
    }

    pub fn clip(&self, id: ClipId) -> Option<&Clip> {
        self.clips.iter().find(|c| c.id == id)
    }

    pub fn clip_mut(&mut self, id: ClipId) -> Option<&mut Clip> {
        self.clips.iter_mut().find(|c| c.id == id)
    }

    /// Sorted by start frame: deterministic ordering everywhere.
    pub fn sort(&mut self) {
        self.clips.sort_by_key(|c| (c.start, c.id));
    }

    /// Overlap check against every clip except `except`.
    pub fn check_free(
        &self,
        start: Frame,
        duration: Frame,
        except: Option<ClipId>,
    ) -> Result<(), DomainError> {
        for clip in &self.clips {
            if Some(clip.id) == except {
                continue;
            }
            if clip.overlaps(start, duration) {
                return Err(DomainError::Overlap {
                    clip: clip.name.clone(),
                    start,
                    end: start + duration,
                });
            }
        }
        Ok(())
    }
}

/// Timeline marker.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    pub frame: Frame,
    pub label: String,
    pub color: Option<String>,
}

/// The project timeline: project fps + tracks + markers + id allocator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    pub fps: Fps,
    pub tracks: Vec<Track>,
    pub markers: Vec<Marker>,
    next_id: u64,
}

impl Timeline {
    pub fn new(fps: Fps) -> Self {
        Timeline { fps, tracks: Vec::new(), markers: Vec::new(), next_id: 1 }
    }

    /// Allocates an id unique within this timeline. Call before borrowing tracks
    /// mutably to avoid double borrows.
    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn add_track(&mut self, kind: TrackKind, name: impl Into<String>) -> TrackId {
        let id = TrackId(self.alloc_id());
        self.tracks.push(Track::new(id, kind, name));
        id
    }

    pub fn track(&self, id: TrackId) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub fn track_mut(&mut self, id: TrackId) -> Option<&mut Track> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }

    pub fn require_track_mut(&mut self, id: TrackId) -> Result<&mut Track, DomainError> {
        self.track_mut(id).ok_or(DomainError::TrackNotFound { track: id })
    }

    /// Finds (track id, clip) for a clip id.
    pub fn find_clip(&self, id: ClipId) -> Option<(TrackId, &Clip)> {
        for track in &self.tracks {
            if let Some(clip) = track.clip(id) {
                return Some((track.id, clip));
            }
        }
        None
    }

    /// Highest end frame across all clips, or zero on an empty timeline.
    pub fn duration(&self) -> Frame {
        self.tracks
            .iter()
            .flat_map(|t| t.clips.iter())
            .map(|c| c.end())
            .max()
            .unwrap_or(Frame::ZERO)
    }

    /// Validates the whole timeline: non-negative starts, positive durations,
    /// no overlaps within a track, sorted tracks.
    pub fn validate(&self) -> Result<(), DomainError> {
        for track in &self.tracks {
            let mut prev_end = Frame::ZERO;
            let mut sorted = track.clips.clone();
            sorted.sort_by_key(|c| (c.start, c.id));
            if sorted != track.clips {
                return Err(DomainError::InvalidTime {
                    msg: format!("track {} clips are not sorted", track.id.0),
                });
            }
            for clip in &track.clips {
                if clip.start.as_i64() < 0 {
                    return Err(DomainError::OutOfBounds {
                        msg: format!("clip {} has negative start", clip.id.0),
                    });
                }
                if clip.duration.as_i64() <= 0 {
                    return Err(DomainError::OutOfBounds {
                        msg: format!("clip {} has non-positive duration", clip.id.0),
                    });
                }
                if clip.start < prev_end {
                    return Err(DomainError::Overlap {
                        clip: clip.name.clone(),
                        start: clip.start,
                        end: clip.end(),
                    });
                }
                prev_end = clip.end();
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::Fps;

    fn timeline() -> Timeline {
        Timeline::new(Fps::FPS_29_97)
    }

    #[test]
    fn ids_are_unique_and_monotonic() {
        let mut tl = timeline();
        let a = tl.add_track(TrackKind::Video, "V1");
        let b = tl.add_track(TrackKind::Audio, "A1");
        assert_ne!(a, b);
        let c = tl.alloc_id();
        assert!(c > b.0);
    }

    #[test]
    fn empty_timeline_duration_is_zero() {
        assert_eq!(timeline().duration(), Frame::ZERO);
    }

    #[test]
    fn overlap_is_half_open() {
        let clip = Clip {
            id: ClipId(1),
            name: "a".into(),
            start: Frame(10),
            duration: Frame(20),
            source_in: Frame::ZERO,
            animations: crate::keyframe::Animations::default(),
        };
        // [10, 30): touching at 30 is fine, at 29 overlaps
        assert!(!clip.overlaps(Frame(30), Frame(10)));
        assert!(clip.overlaps(Frame(29), Frame(10)));
        assert!(clip.overlaps(Frame(29), Frame(1)));
        assert!(!clip.overlaps(Frame(0), Frame(10)));
    }

    #[test]
    fn validate_rejects_unsorted_track() {
        let mut tl = timeline();
        let t = tl.add_track(TrackKind::Video, "V1");
        let track = tl.track_mut(t).unwrap();
        track.clips.push(Clip {
            id: ClipId(2),
            name: "late".into(),
            start: Frame(100),
            duration: Frame(10),
            source_in: Frame::ZERO,
            animations: crate::keyframe::Animations::default(),
        });
        track.clips.push(Clip {
            id: ClipId(3),
            name: "early".into(),
            start: Frame(0),
            duration: Frame(10),
            source_in: Frame::ZERO,
            animations: crate::keyframe::Animations::default(),
        });
        assert!(tl.validate().is_err());
    }

    #[test]
    fn validate_rejects_overlap() {
        let mut tl = timeline();
        let t = tl.add_track(TrackKind::Video, "V1");
        let track = tl.track_mut(t).unwrap();
        track.clips.push(Clip {
            id: ClipId(1),
            name: "a".into(),
            start: Frame(0),
            duration: Frame(10),
            source_in: Frame::ZERO,
            animations: crate::keyframe::Animations::default(),
        });
        track.clips.push(Clip {
            id: ClipId(2),
            name: "b".into(),
            start: Frame(5),
            duration: Frame(10),
            source_in: Frame::ZERO,
            animations: crate::keyframe::Animations::default(),
        });
        assert!(matches!(tl.validate(), Err(DomainError::Overlap { .. })));
    }
}
