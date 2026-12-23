//! Timeline model: tracks, clips, markers. Pure data, no UI, no FFmpeg.

use crate::attachments::{
    AudioStretchConfig, MotionTrackAttachment, OpticalFlowConfig, StabilizationConfig,
};
use crate::audio::AudioChannelStrip;
use crate::color::ColorGrade;
use crate::compositing::CompositeState;
use crate::error::DomainError;
use crate::generator::Generator;
use crate::keyframe::Animations;
use crate::text::RichText;
use crate::time::{Fps, Frame};
use crate::viewport::{AdjustmentLayer, SpeedRamp};
use serde::{Deserialize, Serialize};

/// Stable identity for a clip. Never reused within a project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ClipId(pub u64);

/// Stable identity for a track.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TrackId(pub u64);

/// Stable identity for a nested sequence (compound clip source).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SequenceId(pub u64);

/// What a clip shows: imported media, or another sequence rendered as one clip.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipSource {
    #[default]
    Media,
    Sequence(SequenceId),
}

/// A sequence nested inside a project. Its timeline renders like one clip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NestedSequence {
    pub id: SequenceId,
    pub name: String,
    pub timeline: Box<Timeline>,
}

/// What a track carries. Mirrors the parity matrix's track kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackKind {
    Video,
    Audio,
    Text,
    Sticker,
    Effect,
}

pub const DEFAULT_SPEED_MILLI: u32 = 1000;
pub const MIN_SPEED_MILLI: u32 = 100; // 0.1x
pub const MAX_SPEED_MILLI: u32 = 100_000; // 100x

fn default_speed_milli() -> u32 {
    DEFAULT_SPEED_MILLI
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
    /// Reverse playback direction.
    #[serde(default)]
    pub reversed: bool,
    /// Playback speed in milli-multiples (1000 = 1.0x, range 100..=100_000).
    #[serde(default = "default_speed_milli")]
    pub speed_milli: u32,
    /// If set, holds playback on this source frame (freeze frame / frame hold).
    #[serde(default)]
    pub freeze_frame: Option<Frame>,
    /// Optional group identifier so grouped clips can be manipulated together.
    #[serde(default)]
    pub group_id: Option<u64>,
    /// What this clip shows: imported media or a nested sequence.
    #[serde(default)]
    pub source: ClipSource,
    /// Optional synthetic generator content (solid, gradient, noise, bars).
    #[serde(default)]
    pub generator: Option<Generator>,
    /// Optional path to imported media asset.
    #[serde(default)]
    pub media_path: Option<String>,
    /// Layer blend mode, opacity, alpha matte, masks, and chroma key (#38–#50).
    #[serde(default)]
    pub composite: CompositeState,
    /// Per-clip color grade (#52–#59).
    #[serde(default)]
    pub color_grade: ColorGrade,
    /// Per-clip audio channel strip (#60–#79).
    #[serde(default)]
    pub audio_strip: AudioChannelStrip,
    /// Optional rich text content (#80–#83).
    #[serde(default)]
    pub rich_text: Option<RichText>,
    /// Optional piecewise speed ramp (#25–#27).
    #[serde(default)]
    pub speed_ramp: Option<SpeedRamp>,
    /// Optional optical flow retiming config (#28).
    #[serde(default)]
    pub optical_flow: Option<OpticalFlowConfig>,
    /// Optional pitch-preserved audio time-stretch config (#29).
    #[serde(default)]
    pub audio_stretch: Option<AudioStretchConfig>,
    /// Optional video stabilization config (#36).
    #[serde(default)]
    pub stabilization: Option<StabilizationConfig>,
    /// Optional motion tracking attachment (#35).
    #[serde(default)]
    pub motion_track: Option<MotionTrackAttachment>,
    /// Optional adjustment layer effect stack (#14).
    #[serde(default)]
    pub adjustment_layer: Option<AdjustmentLayer>,
    /// Optional transition from the previous clip into this one (#93).
    #[serde(default)]
    pub transition_in: Option<crate::template::Transition>,
    /// Silences this clip's own audio in playback/export (e.g. after the
    /// sound was detached onto an audio track).
    #[serde(default)]
    pub audio_muted: bool,
}

impl Clip {
    pub fn new(
        id: ClipId,
        name: impl Into<String>,
        start: Frame,
        duration: Frame,
        source_in: Frame,
    ) -> Self {
        Clip {
            id,
            name: name.into(),
            start,
            duration,
            source_in,
            animations: Animations::default(),
            reversed: false,
            speed_milli: DEFAULT_SPEED_MILLI,
            freeze_frame: None,
            group_id: None,
            source: ClipSource::Media,
            generator: None,
            media_path: None,
            composite: CompositeState::default(),
            color_grade: ColorGrade::default(),
            audio_strip: AudioChannelStrip::default(),
            rich_text: None,
            speed_ramp: None,
            optical_flow: None,
            audio_stretch: None,
            stabilization: None,
            motion_track: None,
            adjustment_layer: None,
            transition_in: None,
            audio_muted: false,
        }
    }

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
    #[serde(default)]
    pub audio_strip: AudioChannelStrip,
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
            audio_strip: AudioChannelStrip::default(),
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
    /// Nested sequences addressable by clips via [`ClipSource::Sequence`].
    #[serde(default)]
    pub sequences: Vec<NestedSequence>,
    next_id: u64,
}

impl Timeline {
    pub fn new(fps: Fps) -> Self {
        Timeline { fps, tracks: Vec::new(), markers: Vec::new(), sequences: Vec::new(), next_id: 1 }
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

    /// Creates an empty nested sequence at the project fps and returns its id.
    pub fn create_sequence(&mut self, name: impl Into<String>) -> SequenceId {
        let id = SequenceId(self.alloc_id());
        self.sequences.push(NestedSequence {
            id,
            name: name.into(),
            timeline: Box::new(Timeline::new(self.fps)),
        });
        id
    }

    pub fn sequence(&self, id: SequenceId) -> Option<&NestedSequence> {
        self.sequences.iter().find(|s| s.id == id)
    }

    pub fn sequence_mut(&mut self, id: SequenceId) -> Option<&mut NestedSequence> {
        self.sequences.iter_mut().find(|s| s.id == id)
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

    /// Sorted, deduplicated cut points (clip start/end frames) across all tracks.
    pub fn cut_points(&self) -> Vec<Frame> {
        let mut pts: Vec<Frame> = self
            .tracks
            .iter()
            .flat_map(|t| t.clips.iter())
            .flat_map(|c| [c.start, c.end()])
            .collect();
        pts.sort();
        pts.dedup();
        pts
    }

    /// Next cut point strictly after `after` (jump-to-cut navigation).
    /// Next marker strictly after `after`.
    pub fn next_marker(&self, after: Frame) -> Option<Frame> {
        self.markers.iter().map(|m| m.frame).find(|&f| f > after)
    }

    /// Previous marker strictly before `before`.
    pub fn prev_marker(&self, before: Frame) -> Option<Frame> {
        self.markers.iter().rev().map(|m| m.frame).find(|&f| f < before)
    }

    /// Playback loop range bracketing `at`: the markers immediately before and
    /// after it. `None` unless both exist.
    pub fn loop_range(&self, at: Frame) -> Option<(Frame, Frame)> {
        let start = self.prev_marker(at)?;
        let end = self.next_marker(at)?;
        Some((start, end))
    }

    pub fn next_cut(&self, after: Frame) -> Option<Frame> {
        self.cut_points().into_iter().find(|&p| p > after)
    }

    /// Previous cut point strictly before `before` (jump-to-cut navigation).
    pub fn prev_cut(&self, before: Frame) -> Option<Frame> {
        self.cut_points().into_iter().rev().find(|&p| p < before)
    }

    /// Steps the playhead by `delta` integer frames, clamped to `[0, duration]`.
    pub fn frame_step(&self, current: Frame, delta: i64) -> Frame {
        let max = self.duration().as_i64();
        let next = current.as_i64().saturating_add(delta).clamp(0, max);
        Frame(next)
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
    /// no overlaps within a track, sorted tracks, markers, attachments, and sequences.
    pub fn validate(&self) -> Result<(), DomainError> {
        self.validate_tracks()?;
        self.validate_markers()?;
        let mut seen = std::collections::BTreeSet::new();
        let mut path = Vec::new();
        self.validate_sequences(&self.sequences, &mut seen, &mut path)
    }

    fn validate_markers(&self) -> Result<(), DomainError> {
        let mut prev: Option<Frame> = None;
        for m in &self.markers {
            if m.frame.as_i64() < 0 {
                return Err(DomainError::OutOfBounds {
                    msg: "marker frame must be non-negative".into(),
                });
            }
            if let Some(p) = prev
                && m.frame <= p
            {
                return Err(DomainError::InvalidTime {
                    msg: "markers must be strictly sorted ascending".into(),
                });
            }
            prev = Some(m.frame);
        }
        Ok(())
    }

    /// Validates nested sequences recursively: unique ids, no cycles, and every
    /// clip source resolving inside its own timeline or ancestor/root sequences.
    fn validate_sequences(
        &self,
        root_sequences: &[NestedSequence],
        seen: &mut std::collections::BTreeSet<SequenceId>,
        path: &mut Vec<SequenceId>,
    ) -> Result<(), DomainError> {
        for track in &self.tracks {
            for clip in &track.clips {
                if let ClipSource::Sequence(sid) = clip.source
                    && self.sequence(sid).is_none()
                    && !root_sequences.iter().any(|s| s.id == sid)
                {
                    return Err(DomainError::InvalidTime {
                        msg: format!("clip {} references missing sequence {}", clip.id.0, sid.0),
                    });
                }
            }
        }
        for seq in &self.sequences {
            if path.contains(&seq.id) {
                return Err(DomainError::InvalidTime {
                    msg: format!("nested sequence cycle at {}", seq.id.0),
                });
            }
            if !seen.insert(seq.id) {
                return Err(DomainError::InvalidTime {
                    msg: format!("duplicate nested sequence id {}", seq.id.0),
                });
            }
            seq.timeline.validate_tracks()?;
            seq.timeline.validate_markers()?;
            path.push(seq.id);
            seq.timeline.validate_sequences(root_sequences, seen, path)?;
            path.pop();
        }
        Ok(())
    }

    fn validate_tracks(&self) -> Result<(), DomainError> {
        let mut seen_tracks = std::collections::BTreeSet::new();
        let mut seen_clips = std::collections::BTreeSet::new();
        for track in &self.tracks {
            if !seen_tracks.insert(track.id) {
                return Err(DomainError::InvalidTime {
                    msg: format!("duplicate track id {}", track.id.0),
                });
            }
            track.audio_strip.validate()?;
            let mut prev_end = Frame::ZERO;
            let mut sorted = track.clips.clone();
            sorted.sort_by_key(|c| (c.start, c.id));
            if sorted != track.clips {
                return Err(DomainError::InvalidTime {
                    msg: format!("track {} clips are not sorted", track.id.0),
                });
            }
            for clip in &track.clips {
                if !seen_clips.insert(clip.id) {
                    return Err(DomainError::InvalidTime {
                        msg: format!("duplicate clip id {}", clip.id.0),
                    });
                }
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
                if clip.source_in.as_i64() < 0 {
                    return Err(DomainError::OutOfBounds {
                        msg: format!("clip {} has negative source_in", clip.id.0),
                    });
                }
                if !(MIN_SPEED_MILLI..=MAX_SPEED_MILLI).contains(&clip.speed_milli) {
                    return Err(DomainError::OutOfBounds {
                        msg: format!("clip {} speed_milli out of bounds", clip.id.0),
                    });
                }
                if let Some(ff) = clip.freeze_frame
                    && ff.as_i64() < 0
                {
                    return Err(DomainError::OutOfBounds {
                        msg: format!("clip {} freeze_frame must be non-negative", clip.id.0),
                    });
                }
                if let Some(path) = &clip.media_path
                    && path.trim().is_empty()
                {
                    return Err(DomainError::OutOfBounds {
                        msg: format!("clip {} media_path cannot be empty", clip.id.0),
                    });
                }
                clip.composite.validate()?;
                if let Some(matte_id) = clip.composite.alpha_matte_clip {
                    if matte_id == clip.id.0 {
                        return Err(DomainError::InvalidTime {
                            msg: format!("clip {} cannot alpha-matte itself", clip.id.0),
                        });
                    }
                    if self.find_clip(ClipId(matte_id)).is_none() {
                        return Err(DomainError::ClipNotFound { clip: ClipId(matte_id) });
                    }
                }
                clip.color_grade.validate()?;
                clip.audio_strip.validate()?;
                if let Some(rt) = &clip.rich_text {
                    rt.validate()?;
                }
                if let Some(sr) = &clip.speed_ramp {
                    sr.validate()?;
                }
                if let Some(of) = &clip.optical_flow {
                    of.validate()?;
                }
                if let Some(aus) = &clip.audio_stretch {
                    aus.validate()?;
                }
                if let Some(st) = &clip.stabilization {
                    st.validate()?;
                }
                if let Some(mt) = &clip.motion_track {
                    mt.validate()?;
                }
                if let Some(al) = &clip.adjustment_layer {
                    al.validate()?;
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
        let clip = Clip::new(ClipId(1), "a", Frame(10), Frame(20), Frame::ZERO);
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
        track.clips.push(Clip::new(ClipId(2), "late", Frame(100), Frame(10), Frame::ZERO));
        track.clips.push(Clip::new(ClipId(3), "early", Frame(0), Frame(10), Frame::ZERO));
        assert!(tl.validate().is_err());
    }

    #[test]
    fn validate_rejects_overlap() {
        let mut tl = timeline();
        let t = tl.add_track(TrackKind::Video, "V1");
        let track = tl.track_mut(t).unwrap();
        track.clips.push(Clip::new(ClipId(1), "a", Frame(0), Frame(10), Frame::ZERO));
        track.clips.push(Clip::new(ClipId(2), "b", Frame(5), Frame(10), Frame::ZERO));
        assert!(matches!(tl.validate(), Err(DomainError::Overlap { .. })));
    }

    #[test]
    fn cut_navigation_and_frame_step() {
        let mut tl = timeline();
        let t = tl.add_track(TrackKind::Video, "V1");
        let track = tl.track_mut(t).unwrap();
        track.clips.push(Clip::new(ClipId(1), "a", Frame(0), Frame(30), Frame::ZERO));
        track.clips.push(Clip::new(ClipId(2), "b", Frame(30), Frame(20), Frame::ZERO));
        assert_eq!(tl.cut_points(), vec![Frame(0), Frame(30), Frame(50)]);
        assert_eq!(tl.next_cut(Frame(0)), Some(Frame(30)));
        assert_eq!(tl.next_cut(Frame(50)), None);
        assert_eq!(tl.prev_cut(Frame(50)), Some(Frame(30)));
        assert_eq!(tl.prev_cut(Frame(0)), None);
        assert_eq!(tl.frame_step(Frame(0), -1), Frame(0));
        assert_eq!(tl.frame_step(Frame(10), 1), Frame(11));
        assert_eq!(tl.frame_step(Frame(49), 5), Frame(50));
    }
    #[test]
    fn nested_sequence_holds_its_own_timeline() {
        let mut tl = timeline();
        let seq = tl.create_sequence("intro");
        let inner = tl.sequence_mut(seq).unwrap();
        let t = inner.timeline.add_track(TrackKind::Video, "inner");
        inner.timeline.track_mut(t).unwrap().clips.push(Clip::new(
            ClipId(999),
            "in",
            Frame(0),
            Frame(10),
            Frame::ZERO,
        ));
        tl.validate().unwrap();
        assert_eq!(tl.sequence(seq).unwrap().timeline.tracks.len(), 1);
    }

    #[test]
    fn duplicate_sequence_id_is_rejected() {
        let mut tl = timeline();
        let seq = tl.create_sequence("a");
        let dup = tl.sequence(seq).unwrap().clone();
        tl.sequences.push(dup);
        assert!(tl.validate().is_err());
    }

    #[test]
    fn sequence_cycle_is_rejected() {
        let mut tl = timeline();
        let seq = tl.create_sequence("a");
        let inner = tl.sequence_mut(seq).unwrap();
        inner.timeline.sequences.push(NestedSequence {
            id: seq,
            name: "loop".into(),
            timeline: Box::new(Timeline::new(Fps::FPS_30)),
        });
        assert!(tl.validate().is_err());
    }

    #[test]
    fn clip_referencing_missing_sequence_is_rejected() {
        let mut tl = timeline();
        let t = tl.add_track(TrackKind::Video, "V1");
        let mut clip = Clip::new(ClipId(1), "orphan", Frame(0), Frame(10), Frame::ZERO);
        clip.source = ClipSource::Sequence(SequenceId(404));
        tl.track_mut(t).unwrap().clips.push(clip);
        assert!(tl.validate().is_err());
    }

    #[test]
    fn clip_source_roundtrips_through_json() {
        let mut tl = timeline();
        let seq = tl.create_sequence("intro");
        let t = tl.add_track(TrackKind::Video, "V1");
        let mut clip = Clip::new(ClipId(1), "nested", Frame(0), Frame(10), Frame::ZERO);
        clip.source = ClipSource::Sequence(seq);
        tl.track_mut(t).unwrap().clips.push(clip);
        let json = serde_json::to_string(&tl).unwrap();
        let back: Timeline = serde_json::from_str(&json).unwrap();
        assert_eq!(back, tl);
        assert_eq!(back.track(t).unwrap().clips[0].source, ClipSource::Sequence(seq));
    }
    #[test]
    fn marker_navigation_and_loop_range() {
        let mut tl = timeline();
        tl.markers.push(Marker { frame: Frame(10), label: "a".into(), color: None });
        tl.markers.push(Marker { frame: Frame(40), label: "b".into(), color: None });
        tl.markers.push(Marker { frame: Frame(70), label: "c".into(), color: None });

        assert_eq!(tl.next_marker(Frame(0)), Some(Frame(10)));
        assert_eq!(tl.next_marker(Frame(10)), Some(Frame(40)));
        assert_eq!(tl.next_marker(Frame(70)), None);
        assert_eq!(tl.prev_marker(Frame(70)), Some(Frame(40)));
        assert_eq!(tl.prev_marker(Frame(0)), None);

        assert_eq!(tl.loop_range(Frame(50)), Some((Frame(40), Frame(70))));
        assert_eq!(tl.loop_range(Frame(5)), None); // nothing before
        assert_eq!(tl.loop_range(Frame(90)), None); // nothing after
    }

    #[test]
    fn multitrack_all_kinds_and_over_ten_tracks() {
        let mut tl = timeline();
        let kinds = [
            TrackKind::Video,
            TrackKind::Audio,
            TrackKind::Text,
            TrackKind::Sticker,
            TrackKind::Effect,
        ];
        for i in 0..12 {
            let kind = kinds[i % kinds.len()];
            tl.add_track(kind, format!("T{}", i + 1));
        }
        assert_eq!(tl.tracks.len(), 12);
        for kind in kinds {
            assert!(tl.tracks.iter().any(|t| t.kind == kind));
        }
        assert_eq!(tl.validate(), Ok(()));
    }

    /// The desktop frontend edits clips with partial objects (it spreads
    /// `{}` and sets one field). Those JSON shapes must deserialize with
    /// Rust-side defaults, or Save/Load/Export fail on edited projects.
    #[test]
    fn partial_frontend_objects_deserialize_with_defaults() {
        let composite: crate::compositing::CompositeState =
            serde_json::from_str(r#"{"opacity":0.5}"#).unwrap();
        assert_eq!(composite.opacity, 0.5);

        let grade: crate::color::ColorGrade =
            serde_json::from_str(r#"{"filter":"Noir","filter_strength":0.7}"#).unwrap();
        assert_eq!(grade.filter, Some(crate::color::ColorFilter::Noir));
        assert_eq!(grade.filter_strength, 0.7);

        let text: crate::text::RichText = serde_json::from_str(r#"{"content":"Hello"}"#).unwrap();
        assert_eq!(text.content, "Hello");
        assert_eq!(text.font_size_px, 48);

        let strip: crate::audio::AudioChannelStrip =
            serde_json::from_str(r#"{"gain_db":-3.0,"fades":{"fade_in":10}}"#).unwrap();
        assert_eq!(strip.gain_db, -3.0);
        assert_eq!(strip.fades.fade_in, Frame(10));
        assert_eq!(strip.fades.fade_out, Frame(0));
    }
}
