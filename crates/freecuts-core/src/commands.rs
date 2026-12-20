//! Concrete timeline commands. Each checks lock/overlap/time rules before
//! touching state and captures what it needs so `undo` is exact.

use crate::command::Command;
use crate::error::DomainError;
use crate::model::{Clip, ClipId, Timeline, TrackId, TrackKind};
use crate::time::Frame;

fn require_unlocked(tl: &mut Timeline, track: TrackId) -> Result<(), DomainError> {
    let t = tl.require_track_mut(track)?;
    if t.locked {
        return Err(DomainError::TrackLocked { track });
    }
    Ok(())
}

fn check_duration(duration: Frame) -> Result<(), DomainError> {
    if duration.as_i64() <= 0 {
        return Err(DomainError::OutOfBounds { msg: "clip duration must be positive".into() });
    }
    Ok(())
}

fn check_start(start: Frame) -> Result<(), DomainError> {
    if start.as_i64() < 0 {
        return Err(DomainError::OutOfBounds { msg: "clip start must be non-negative".into() });
    }
    Ok(())
}

fn check_source_in(source_in: Frame) -> Result<(), DomainError> {
    if source_in.as_i64() < 0 {
        return Err(DomainError::OutOfBounds { msg: "clip source_in must be non-negative".into() });
    }
    Ok(())
}

// === Insert ===

/// Inserts a new clip on a track. The id is allocated during `apply`.
#[derive(Debug)]
pub struct InsertClipCmd {
    track: TrackId,
    name: String,
    start: Frame,
    duration: Frame,
    source_in: Frame,
    inserted: Option<Clip>,
    /// Allocated once and reused on redo so later commands' ids stay valid.
    allocated_id: Option<ClipId>,
}

impl InsertClipCmd {
    pub fn new(track: TrackId, name: impl Into<String>, start: Frame, duration: Frame) -> Self {
        InsertClipCmd {
            track,
            name: name.into(),
            start,
            duration,
            source_in: Frame::ZERO,
            inserted: None,
            allocated_id: None,
        }
    }

    pub fn with_source_in(mut self, source_in: Frame) -> Self {
        self.source_in = source_in;
        self
    }
}

impl Command for InsertClipCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        check_start(self.start)?;
        check_duration(self.duration)?;
        check_source_in(self.source_in)?;
        let id = match self.allocated_id {
            Some(id) => id,
            None => {
                let id = ClipId(tl.alloc_id());
                self.allocated_id = Some(id);
                id
            }
        };
        let track = tl.require_track_mut(self.track)?;
        track.check_free(self.start, self.duration, None)?;
        let clip = Clip::new(id, self.name.clone(), self.start, self.duration, self.source_in);
        track.clips.push(clip.clone());
        track.sort();
        self.inserted = Some(clip);
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let clip = self
            .inserted
            .take()
            .ok_or(DomainError::InvalidTime { msg: "insert undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        track.clips.retain(|c| c.id != clip.id);
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Insert clip"
    }
}

// === Remove ===

/// Removes a clip from a track.
#[derive(Debug)]
pub struct RemoveClipCmd {
    track: TrackId,
    clip: ClipId,
    removed: Option<(usize, Clip)>,
}

impl RemoveClipCmd {
    pub fn new(track: TrackId, clip: ClipId) -> Self {
        RemoveClipCmd { track, clip, removed: None }
    }
}

impl Command for RemoveClipCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        let track = tl.require_track_mut(self.track)?;
        let idx = track
            .clips
            .iter()
            .position(|c| c.id == self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        let clip = track.clips.remove(idx);
        self.removed = Some((idx, clip));
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let (idx, clip) = self
            .removed
            .take()
            .ok_or(DomainError::InvalidTime { msg: "remove undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        let idx = idx.min(track.clips.len());
        track.clips.insert(idx, clip);
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Remove clip"
    }
}

// === Trim ===

/// Changes a clip's timeline start and duration (ripple-free trim).
#[derive(Debug)]
pub struct TrimClipCmd {
    track: TrackId,
    clip: ClipId,
    new_start: Frame,
    new_duration: Frame,
    old: Option<(Frame, Frame, Frame)>, // start, duration, source_in
}

impl TrimClipCmd {
    pub fn new(track: TrackId, clip: ClipId, new_start: Frame, new_duration: Frame) -> Self {
        TrimClipCmd { track, clip, new_start, new_duration, old: None }
    }
}

impl Command for TrimClipCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        check_start(self.new_start)?;
        check_duration(self.new_duration)?;
        let track = tl.require_track_mut(self.track)?;
        track.check_free(self.new_start, self.new_duration, Some(self.clip))?;
        let clip =
            track.clip_mut(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        let old = (clip.start, clip.duration, clip.source_in);
        let delta = (self.new_start - clip.start).as_i64();
        let new_source_in = clip.source_in.as_i64() + delta;
        if new_source_in < 0 {
            return Err(DomainError::OutOfBounds {
                msg: "trim would move source in-point before zero".into(),
            });
        }
        clip.start = self.new_start;
        clip.duration = self.new_duration;
        clip.source_in = Frame(new_source_in);
        self.old = Some(old);
        track.sort();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let (start, duration, source_in) = self
            .old
            .take()
            .ok_or(DomainError::InvalidTime { msg: "trim undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        let clip =
            track.clip_mut(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.start = start;
        clip.duration = duration;
        clip.source_in = source_in;
        track.sort();
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Trim clip"
    }
}

// === Move ===

/// Moves a clip to a new start frame on the same track.
#[derive(Debug)]
pub struct MoveClipCmd {
    track: TrackId,
    clip: ClipId,
    new_start: Frame,
    old_start: Option<Frame>,
}

impl MoveClipCmd {
    pub fn new(track: TrackId, clip: ClipId, new_start: Frame) -> Self {
        MoveClipCmd { track, clip, new_start, old_start: None }
    }
}

impl Command for MoveClipCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        check_start(self.new_start)?;
        let track = tl.require_track_mut(self.track)?;
        let duration =
            track.clip(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?.duration;
        track.check_free(self.new_start, duration, Some(self.clip))?;
        let clip =
            track.clip_mut(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.old_start = Some(clip.start);
        clip.start = self.new_start;
        track.sort();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let old = self
            .old_start
            .take()
            .ok_or(DomainError::InvalidTime { msg: "move undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        let clip =
            track.clip_mut(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.start = old;
        track.sort();
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Move clip"
    }
}

// === Split ===

/// Splits a clip at a frame strictly inside it.
#[derive(Debug)]
pub struct SplitClipCmd {
    track: TrackId,
    clip: ClipId,
    at: Frame,
    right: Option<Clip>,
    prev_left_source_in: Option<Frame>,
    /// Allocated once and reused on redo so later commands' ids stay valid.
    allocated_right_id: Option<ClipId>,
}

impl SplitClipCmd {
    pub fn new(track: TrackId, clip: ClipId, at: Frame) -> Self {
        SplitClipCmd {
            track,
            clip,
            at,
            right: None,
            prev_left_source_in: None,
            allocated_right_id: None,
        }
    }
}

impl Command for SplitClipCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        let new_id = match self.allocated_right_id {
            Some(id) => id,
            None => {
                let id = ClipId(tl.alloc_id());
                self.allocated_right_id = Some(id);
                id
            }
        };
        let track = tl.require_track_mut(self.track)?;
        let clip =
            track.clip_mut(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        if self.at <= clip.start || self.at >= clip.end() {
            return Err(DomainError::OutOfBounds {
                msg: "split point must be strictly inside the clip".into(),
            });
        }
        let left_duration = self.at - clip.start;
        let right_duration = clip.end() - self.at;
        let speed = clip.speed_milli as i128;
        self.prev_left_source_in = Some(clip.source_in);

        let mut right = clip.clone();
        right.id = new_id;
        right.name = format!("{} (split)", clip.name);
        right.start = self.at;
        right.duration = right_duration;

        if clip.reversed {
            let right_source_span = (right_duration.as_i64() as i128 * speed / 1000) as i64;
            right.source_in = clip.source_in;
            clip.source_in = clip.source_in + Frame(right_source_span);
        } else {
            let left_source_span = (left_duration.as_i64() as i128 * speed / 1000) as i64;
            right.source_in = clip.source_in + Frame(left_source_span);
        }
        clip.duration = left_duration;
        track.clips.push(right.clone());
        track.sort();
        self.right = Some(right);
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let right = self
            .right
            .take()
            .ok_or(DomainError::InvalidTime { msg: "split undo without apply".into() })?;
        let prev_source_in = self
            .prev_left_source_in
            .take()
            .ok_or(DomainError::InvalidTime { msg: "split undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        track.clips.retain(|c| c.id != right.id);
        let left =
            track.clip_mut(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        left.duration = left.duration + right.duration;
        left.source_in = prev_source_in;
        track.sort();
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Split clip"
    }
}

// === Ripple delete ===

/// Removes a clip and closes the gap by shifting later clips left.
#[derive(Debug)]
pub struct RippleDeleteCmd {
    track: TrackId,
    clip: ClipId,
    removed: Option<(usize, Clip)>,
}

impl RippleDeleteCmd {
    pub fn new(track: TrackId, clip: ClipId) -> Self {
        RippleDeleteCmd { track, clip, removed: None }
    }
}

impl Command for RippleDeleteCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        let track = tl.require_track_mut(self.track)?;
        let idx = track
            .clips
            .iter()
            .position(|c| c.id == self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        let clip = track.clips.remove(idx);
        let gap = clip.duration.as_i64();
        let cut = clip.start.as_i64();
        for c in track.clips.iter_mut() {
            if c.start.as_i64() >= cut + gap {
                c.start = Frame(c.start.as_i64() - gap);
            }
        }
        self.removed = Some((idx, clip));
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let (idx, clip) = self
            .removed
            .take()
            .ok_or(DomainError::InvalidTime { msg: "ripple delete undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        let gap = clip.duration.as_i64();
        let cut = clip.start.as_i64();
        for c in track.clips.iter_mut() {
            if c.start.as_i64() >= cut {
                c.start = Frame(c.start.as_i64() + gap);
            }
        }
        let idx = idx.min(track.clips.len());
        track.clips.insert(idx, clip);
        track.sort();
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Ripple delete"
    }
}

// === Markers ===

/// Adds a marker at a frame. Rejects a duplicate frame.
#[derive(Debug)]
pub struct AddMarkerCmd {
    frame: Frame,
    label: String,
    added: bool,
}

impl AddMarkerCmd {
    pub fn new(frame: Frame, label: impl Into<String>) -> Self {
        AddMarkerCmd { frame, label: label.into(), added: false }
    }
}

impl Command for AddMarkerCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        check_start(self.frame)?;
        if tl.markers.iter().any(|m| m.frame == self.frame) {
            return Err(DomainError::InvalidTime {
                msg: "a marker already exists at this frame".into(),
            });
        }
        tl.markers.push(crate::model::Marker {
            frame: self.frame,
            label: self.label.clone(),
            color: None,
        });
        tl.markers.sort_by_key(|m| m.frame);
        self.added = true;
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if self.added {
            tl.markers.retain(|m| m.frame != self.frame);
            self.added = false;
        }
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Add marker"
    }
}

/// Removes the marker at a frame.
#[derive(Debug)]
pub struct RemoveMarkerCmd {
    frame: Frame,
    removed: Option<(usize, crate::model::Marker)>,
}

impl RemoveMarkerCmd {
    pub fn new(frame: Frame) -> Self {
        RemoveMarkerCmd { frame, removed: None }
    }
}

impl Command for RemoveMarkerCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let idx = tl
            .markers
            .iter()
            .position(|m| m.frame == self.frame)
            .ok_or(DomainError::InvalidTime { msg: "no marker at this frame".into() })?;
        self.removed = Some((idx, tl.markers.remove(idx)));
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let (idx, marker) = self
            .removed
            .take()
            .ok_or(DomainError::InvalidTime { msg: "marker undo without apply".into() })?;
        let idx = idx.min(tl.markers.len());
        tl.markers.insert(idx, marker);
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Remove marker"
    }
}

// === Tracks ===

/// Adds a track. Removes it again on undo.
#[derive(Debug)]
pub struct AddTrackCmd {
    kind: TrackKind,
    name: String,
    added: Option<TrackId>,
    allocated_id: Option<TrackId>,
}

impl AddTrackCmd {
    pub fn new(kind: TrackKind, name: impl Into<String>) -> Self {
        AddTrackCmd { kind, name: name.into(), added: None, allocated_id: None }
    }
}

impl Command for AddTrackCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let id = match self.allocated_id {
            Some(id) => id,
            None => {
                let id = TrackId(tl.alloc_id());
                self.allocated_id = Some(id);
                id
            }
        };
        tl.tracks.push(crate::model::Track::new(id, self.kind, self.name.clone()));
        self.added = Some(id);
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if let Some(id) = self.added.take() {
            tl.tracks.retain(|t| t.id != id);
        }
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Add track"
    }
}

/// Removes a track (with all its clips). Undo restores it exactly.
#[derive(Debug)]
pub struct RemoveTrackCmd {
    track: TrackId,
    removed: Option<(usize, crate::model::Track)>,
}

impl RemoveTrackCmd {
    pub fn new(track: TrackId) -> Self {
        RemoveTrackCmd { track, removed: None }
    }
}

impl Command for RemoveTrackCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let idx = tl
            .tracks
            .iter()
            .position(|t| t.id == self.track)
            .ok_or(DomainError::TrackNotFound { track: self.track })?;
        if tl.tracks[idx].locked {
            return Err(DomainError::TrackLocked { track: self.track });
        }
        self.removed = Some((idx, tl.tracks.remove(idx)));
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let (idx, track) = self
            .removed
            .take()
            .ok_or(DomainError::InvalidTime { msg: "track undo without apply".into() })?;
        let idx = idx.min(tl.tracks.len());
        tl.tracks.insert(idx, track);
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Remove track"
    }
}

/// Locks or unlocks a track.
#[derive(Debug)]
pub struct SetTrackLockCmd {
    track: TrackId,
    locked: bool,
    old: Option<bool>,
}

impl SetTrackLockCmd {
    pub fn new(track: TrackId, locked: bool) -> Self {
        SetTrackLockCmd { track, locked, old: None }
    }
}

impl Command for SetTrackLockCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let t = tl.require_track_mut(self.track)?;
        self.old = Some(t.locked);
        t.locked = self.locked;
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let old = self
            .old
            .take()
            .ok_or(DomainError::InvalidTime { msg: "lock undo without apply".into() })?;
        let t = tl.require_track_mut(self.track)?;
        t.locked = old;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set track lock"
    }
}

// === Keyframes ===

/// Sets (or replaces) a keyframe on a clip property. Undo restores the prior key.
#[derive(Debug)]
pub struct SetKeyframeCmd {
    track: TrackId,
    clip: ClipId,
    property: String,
    key: crate::keyframe::Keyframe,
    old: Option<Option<crate::keyframe::Keyframe>>,
}

impl SetKeyframeCmd {
    pub fn new(
        track: TrackId,
        clip: ClipId,
        property: impl Into<String>,
        key: crate::keyframe::Keyframe,
    ) -> Self {
        SetKeyframeCmd { track, clip, property: property.into(), key, old: None }
    }
}

impl Command for SetKeyframeCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        self.key.validate()?;
        require_unlocked(tl, self.track)?;
        let track = tl.require_track_mut(self.track)?;
        let clip =
            track.clip_mut(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        let curve = clip.animations.curve_mut(&self.property);
        self.old = Some(curve.key_at(self.key.frame));
        curve.insert(self.key);
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let old = self
            .old
            .take()
            .ok_or(DomainError::InvalidTime { msg: "keyframe undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        let clip =
            track.clip_mut(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        let curve = clip.animations.curve_mut(&self.property);
        match old {
            Some(prev) => {
                curve.insert(prev);
            }
            None => {
                curve.remove(self.key.frame);
            }
        }
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Set keyframe"
    }
}

/// Removes a keyframe from a clip property. Undo re-inserts it.
#[derive(Debug)]
pub struct RemoveKeyframeCmd {
    track: TrackId,
    clip: ClipId,
    property: String,
    frame: Frame,
    removed: Option<crate::keyframe::Keyframe>,
}

impl RemoveKeyframeCmd {
    pub fn new(track: TrackId, clip: ClipId, property: impl Into<String>, frame: Frame) -> Self {
        RemoveKeyframeCmd { track, clip, property: property.into(), frame, removed: None }
    }
}

impl Command for RemoveKeyframeCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        let track = tl.require_track_mut(self.track)?;
        let clip =
            track.clip_mut(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        let curve = clip.animations.curve_mut(&self.property);
        self.removed = Some(
            curve
                .remove(self.frame)
                .ok_or(DomainError::InvalidTime { msg: "no keyframe at this frame".into() })?,
        );
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let key = self
            .removed
            .take()
            .ok_or(DomainError::InvalidTime { msg: "keyframe undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        let clip =
            track.clip_mut(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.animations.curve_mut(&self.property).insert(key);
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Remove keyframe"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::History;
    use crate::model::TrackKind;
    use crate::time::Fps;

    fn setup() -> (Timeline, TrackId) {
        let mut tl = Timeline::new(Fps::FPS_29_97);
        let track = tl.add_track(TrackKind::Video, "V1");
        (tl, track)
    }

    fn clip_ids(tl: &Timeline, track: TrackId) -> Vec<u64> {
        tl.track(track).unwrap().clips.iter().map(|c| c.id.0).collect()
    }

    #[test]
    fn marker_add_and_undo() {
        let (mut tl, _track) = setup();
        let mut h = History::new();
        h.execute(Box::new(AddMarkerCmd::new(Frame(30), "beat")), &mut tl).unwrap();
        assert_eq!(tl.markers.len(), 1);
        let err = h.execute(Box::new(AddMarkerCmd::new(Frame(30), "dup")), &mut tl).unwrap_err();
        assert!(matches!(err, DomainError::InvalidTime { .. }));
        h.undo(&mut tl).unwrap().unwrap();
        assert!(tl.markers.is_empty());
    }

    #[test]
    fn marker_remove_and_undo() {
        let (mut tl, _track) = setup();
        let mut h = History::new();
        h.execute(Box::new(AddMarkerCmd::new(Frame(30), "beat")), &mut tl).unwrap();
        h.execute(Box::new(RemoveMarkerCmd::new(Frame(30))), &mut tl).unwrap();
        assert!(tl.markers.is_empty());
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.markers.len(), 1);
        assert_eq!(tl.markers[0].label, "beat");
    }

    #[test]
    fn track_add_remove_lock_are_undoable() {
        let mut tl = Timeline::new(Fps::FPS_30);
        let mut h = History::new();
        h.execute(Box::new(AddTrackCmd::new(TrackKind::Audio, "A1")), &mut tl).unwrap();
        assert_eq!(tl.tracks.len(), 1);
        let id = tl.tracks[0].id;
        h.execute(Box::new(SetTrackLockCmd::new(id, true)), &mut tl).unwrap();
        assert!(tl.tracks[0].locked);
        // locked track refuses removal
        let err = h.execute(Box::new(RemoveTrackCmd::new(id)), &mut tl).unwrap_err();
        assert!(matches!(err, DomainError::TrackLocked { .. }));
        h.undo(&mut tl).unwrap().unwrap(); // unlock
        assert!(!tl.tracks[0].locked);
        h.execute(Box::new(RemoveTrackCmd::new(id)), &mut tl).unwrap();
        assert!(tl.tracks.is_empty());
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.tracks.len(), 1);
        assert_eq!(tl.tracks[0].id, id);
        h.undo(&mut tl).unwrap().unwrap(); // undo add
        assert!(tl.tracks.is_empty());
    }

    #[test]
    fn clip_animations_survive_project_roundtrip() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        let id = tl.track(track).unwrap().clips[0].id;
        let clip = tl.track_mut(track).unwrap().clip_mut(id).unwrap();
        clip.animations.curve_mut("opacity").insert(crate::keyframe::Keyframe::new(
            Frame(0),
            0.0,
            crate::keyframe::Interpolation::Linear,
        ));
        clip.animations.curve_mut("opacity").insert(crate::keyframe::Keyframe::new(
            Frame(30),
            1.0,
            crate::keyframe::Interpolation::Linear,
        ));
        let json = serde_json::to_string(&tl).unwrap();
        let back: Timeline = serde_json::from_str(&json).unwrap();
        let v =
            back.track(track).unwrap().clip(id).unwrap().animations.value_at("opacity", Frame(15));
        assert_eq!(v, Some(0.5));
    }

    #[test]
    fn insert_then_undo_restores_empty() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        assert_eq!(tl.track(track).unwrap().clips.len(), 1);
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(track).unwrap().clips.len(), 0);
        h.redo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(track).unwrap().clips.len(), 1);
    }

    #[test]
    fn insert_rejects_overlap() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        let err = h
            .execute(Box::new(InsertClipCmd::new(track, "b", Frame(15), Frame(30))), &mut tl)
            .unwrap_err();
        assert!(matches!(err, DomainError::Overlap { .. }));
        assert_eq!(tl.track(track).unwrap().clips.len(), 1);
    }

    #[test]
    fn insert_allows_butt_joined_clips() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(30), Frame(30))), &mut tl).unwrap();
        assert_eq!(tl.track(track).unwrap().clips.len(), 2);
        tl.validate().unwrap();
    }

    #[test]
    fn remove_then_undo_reinserts_at_index() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(30), Frame(30))), &mut tl).unwrap();
        let ids = clip_ids(&tl, track);
        h.execute(Box::new(RemoveClipCmd::new(track, ClipId(ids[1]))), &mut tl).unwrap();
        assert_eq!(clip_ids(&tl, track), vec![ids[0]]);
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(clip_ids(&tl, track), ids);
    }

    #[test]
    fn trim_updates_source_in_and_undoes() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(100), Frame(50))), &mut tl)
            .unwrap();
        let id = ClipId(clip_ids(&tl, track)[0]);
        h.execute(Box::new(TrimClipCmd::new(track, id, Frame(110), Frame(40))), &mut tl).unwrap();
        let c = tl.track(track).unwrap().clip(id).unwrap().clone();
        assert_eq!(c.start, Frame(110));
        assert_eq!(c.duration, Frame(40));
        assert_eq!(c.source_in, Frame(10));
        h.undo(&mut tl).unwrap().unwrap();
        let c = tl.track(track).unwrap().clip(id).unwrap().clone();
        assert_eq!(c.start, Frame(100));
        assert_eq!(c.duration, Frame(50));
        assert_eq!(c.source_in, Frame::ZERO);
    }

    #[test]
    fn trim_rejects_overlap() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(30), Frame(30))), &mut tl).unwrap();
        let ids = clip_ids(&tl, track);
        let err = h
            .execute(
                Box::new(TrimClipCmd::new(track, ClipId(ids[0]), Frame(0), Frame(40))),
                &mut tl,
            )
            .unwrap_err();
        assert!(matches!(err, DomainError::Overlap { .. }));
    }

    #[test]
    fn move_then_undo() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        let id = ClipId(clip_ids(&tl, track)[0]);
        h.execute(Box::new(MoveClipCmd::new(track, id, Frame(60))), &mut tl).unwrap();
        assert_eq!(tl.track(track).unwrap().clip(id).unwrap().start, Frame(60));
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(track).unwrap().clip(id).unwrap().start, Frame(0));
    }

    #[test]
    fn split_creates_two_contiguous_clips_and_undo_merges() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(60))), &mut tl).unwrap();
        let id = ClipId(clip_ids(&tl, track)[0]);
        h.execute(Box::new(SplitClipCmd::new(track, id, Frame(20))), &mut tl).unwrap();
        let track_ref = tl.track(track).unwrap();
        assert_eq!(track_ref.clips.len(), 2);
        assert_eq!(track_ref.clips[0].start, Frame(0));
        assert_eq!(track_ref.clips[0].duration, Frame(20));
        assert_eq!(track_ref.clips[1].start, Frame(20));
        assert_eq!(track_ref.clips[1].duration, Frame(40));
        assert_eq!(track_ref.clips[1].source_in, Frame(20));
        tl.validate().unwrap();
        h.undo(&mut tl).unwrap().unwrap();
        let track_ref = tl.track(track).unwrap();
        assert_eq!(track_ref.clips.len(), 1);
        assert_eq!(track_ref.clips[0].duration, Frame(60));
    }

    #[test]
    fn split_rejects_outside_clip() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(10), Frame(20))), &mut tl).unwrap();
        let id = ClipId(clip_ids(&tl, track)[0]);
        for bad in [Frame(10), Frame(30), Frame(0)] {
            let err = h.execute(Box::new(SplitClipCmd::new(track, id, bad)), &mut tl).unwrap_err();
            assert!(matches!(err, DomainError::OutOfBounds { .. }));
        }
    }

    #[test]
    fn ripple_delete_closes_gap_and_undo_reopens() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(30), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "c", Frame(60), Frame(30))), &mut tl).unwrap();
        let ids = clip_ids(&tl, track);
        h.execute(Box::new(RippleDeleteCmd::new(track, ClipId(ids[1]))), &mut tl).unwrap();
        let starts: Vec<i64> =
            tl.track(track).unwrap().clips.iter().map(|c| c.start.as_i64()).collect();
        assert_eq!(starts, vec![0, 30]);
        h.undo(&mut tl).unwrap().unwrap();
        let starts: Vec<i64> =
            tl.track(track).unwrap().clips.iter().map(|c| c.start.as_i64()).collect();
        assert_eq!(starts, vec![0, 30, 60]);
    }

    #[test]
    fn locked_track_rejects_every_mutation() {
        let (mut tl, track) = setup();
        tl.track_mut(track).unwrap().locked = true;
        let mut h = History::new();
        let err = h
            .execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl)
            .unwrap_err();
        assert!(matches!(err, DomainError::TrackLocked { .. }));
    }

    #[test]
    fn execute_clears_redo_stack() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        h.undo(&mut tl).unwrap().unwrap();
        assert!(h.can_redo());
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(30), Frame(30))), &mut tl).unwrap();
        assert!(!h.can_redo());
    }

    #[test]
    fn full_undo_chain_restores_initial_state() {
        let (mut tl, track) = setup();
        let initial = tl.clone();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(30), Frame(30))), &mut tl).unwrap();
        let id = ClipId(clip_ids(&tl, track)[0]);
        h.execute(Box::new(MoveClipCmd::new(track, id, Frame(120))), &mut tl).unwrap();
        while h.can_undo() {
            h.undo(&mut tl).unwrap().unwrap();
        }
        // next_id is intentionally not rewound (ids are never reused), so compare
        // the semantic state: tracks and markers.
        assert_eq!(tl.tracks, initial.tracks);
        assert_eq!(tl.markers, initial.markers);
    }
    #[test]
    fn keyframe_set_and_undo_restores_previous() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        let id = tl.track(track).unwrap().clips[0].id;
        let k1 =
            crate::keyframe::Keyframe::new(Frame(10), 0.5, crate::keyframe::Interpolation::Linear);
        h.execute(Box::new(SetKeyframeCmd::new(track, id, "opacity", k1)), &mut tl).unwrap();
        assert_eq!(
            tl.track(track).unwrap().clip(id).unwrap().animations.value_at("opacity", Frame(10)),
            Some(0.5)
        );

        let k2 =
            crate::keyframe::Keyframe::new(Frame(10), 0.9, crate::keyframe::Interpolation::Hold);
        h.execute(Box::new(SetKeyframeCmd::new(track, id, "opacity", k2)), &mut tl).unwrap();
        assert_eq!(
            tl.track(track).unwrap().clip(id).unwrap().animations.value_at("opacity", Frame(10)),
            Some(0.9)
        );

        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(
            tl.track(track).unwrap().clip(id).unwrap().animations.value_at("opacity", Frame(10)),
            Some(0.5)
        );
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(
            tl.track(track).unwrap().clip(id).unwrap().animations.value_at("opacity", Frame(10)),
            None
        );
    }

    #[test]
    fn keyframe_remove_and_undo() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        let id = tl.track(track).unwrap().clips[0].id;
        let k = crate::keyframe::Keyframe::new(Frame(5), 1.0, crate::keyframe::Interpolation::Hold);
        h.execute(Box::new(SetKeyframeCmd::new(track, id, "scale", k)), &mut tl).unwrap();
        h.execute(Box::new(RemoveKeyframeCmd::new(track, id, "scale", Frame(5))), &mut tl).unwrap();
        assert_eq!(
            tl.track(track).unwrap().clip(id).unwrap().animations.value_at("scale", Frame(5)),
            None
        );
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(
            tl.track(track).unwrap().clip(id).unwrap().animations.value_at("scale", Frame(5)),
            Some(1.0)
        );
    }

    #[test]
    fn keyframe_remove_missing_is_an_error() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        let id = tl.track(track).unwrap().clips[0].id;
        let err = h
            .execute(Box::new(RemoveKeyframeCmd::new(track, id, "opacity", Frame(1))), &mut tl)
            .unwrap_err();
        assert!(matches!(err, DomainError::InvalidTime { .. }));
    }

    #[test]
    fn split_preserves_attachments_generator_and_speed_reverse_source_in() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        h.execute(
            Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(60)).with_source_in(Frame(10))),
            &mut tl,
        )
        .unwrap();
        let id = tl.track(track).unwrap().clips[0].id;
        {
            let c = tl.track_mut(track).unwrap().clip_mut(id).unwrap();
            c.media_path = Some("clip.mp4".into());
            c.generator = Some(crate::generator::Generator::Solid { r: 17, g: 34, b: 51 });
            c.composite.opacity = 0.6;
            c.color_grade.log_to_rec709 = true;
            c.speed_milli = 2000;
            c.animations.curve_mut("opacity").insert(crate::keyframe::Keyframe::new(
                Frame(0),
                0.0,
                crate::keyframe::Interpolation::Linear,
            ));
        }

        h.execute(Box::new(SplitClipCmd::new(track, id, Frame(20))), &mut tl).unwrap();
        let clips = &tl.track(track).unwrap().clips;
        assert_eq!(clips[1].media_path.as_deref(), Some("clip.mp4"));
        assert_eq!(
            clips[1].generator,
            Some(crate::generator::Generator::Solid { r: 17, g: 34, b: 51 })
        );
        assert_eq!(clips[1].composite.opacity, 0.6);
        assert!(clips[1].color_grade.log_to_rec709);
        assert!(!clips[1].animations.is_empty());
        // At 2x speed, 20 timeline frames = 40 source frames -> 10 + 40 = 50.
        assert_eq!(clips[1].source_in, Frame(50));

        // Reversed split keeps source_in >= 0 and restores on undo.
        h.undo(&mut tl).unwrap().unwrap();
        tl.track_mut(track).unwrap().clip_mut(id).unwrap().reversed = true;
        h.execute(Box::new(SplitClipCmd::new(track, id, Frame(20))), &mut tl).unwrap();
        let clips = &tl.track(track).unwrap().clips;
        assert_eq!(clips[0].source_in, Frame(90)); // 10 + 40*2
        assert_eq!(clips[1].source_in, Frame(10));
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(track).unwrap().clip(id).unwrap().source_in, Frame(10));
    }

    #[test]
    fn insert_rejects_negative_source_in_and_keyframe_rejects_nan_and_bad_bezier() {
        let (mut tl, track) = setup();
        let mut h = History::new();
        assert!(
            h.execute(
                Box::new(
                    InsertClipCmd::new(track, "neg", Frame(0), Frame(10)).with_source_in(Frame(-1)),
                ),
                &mut tl,
            )
            .is_err()
        );
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        let id = tl.track(track).unwrap().clips[0].id;
        let bad_val = crate::keyframe::Keyframe::new(
            Frame(0),
            f64::NAN,
            crate::keyframe::Interpolation::Linear,
        );
        assert!(
            h.execute(Box::new(SetKeyframeCmd::new(track, id, "opacity", bad_val)), &mut tl)
                .is_err()
        );
        let bad_bez = crate::keyframe::Keyframe::new(
            Frame(0),
            1.0,
            crate::keyframe::Interpolation::Bezier { x1: 1.5, y1: 0.0, x2: 0.5, y2: 1.0 },
        );
        assert!(
            h.execute(Box::new(SetKeyframeCmd::new(track, id, "opacity", bad_bez)), &mut tl)
                .is_err()
        );
    }
}
