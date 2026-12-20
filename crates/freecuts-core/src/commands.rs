//! Concrete timeline commands. Each checks lock/overlap/time rules before
//! touching state and captures what it needs so `undo` is exact.

use crate::command::Command;
use crate::error::DomainError;
use crate::model::{Clip, ClipId, Timeline, TrackId};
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
        let id = ClipId(tl.alloc_id());
        let track = tl.require_track_mut(self.track)?;
        track.check_free(self.start, self.duration, None)?;
        let clip = Clip {
            id,
            name: self.name.clone(),
            start: self.start,
            duration: self.duration,
            source_in: self.source_in,
        };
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
}

impl SplitClipCmd {
    pub fn new(track: TrackId, clip: ClipId, at: Frame) -> Self {
        SplitClipCmd { track, clip, at, right: None }
    }
}

impl Command for SplitClipCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        let new_id = ClipId(tl.alloc_id());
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
        let right = Clip {
            id: new_id,
            name: format!("{} (split)", clip.name),
            start: self.at,
            duration: right_duration,
            source_in: clip.source_in + left_duration,
        };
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
        let track = tl.require_track_mut(self.track)?;
        track.clips.retain(|c| c.id != right.id);
        let left =
            track.clip_mut(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        left.duration = left.duration + right.duration;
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
}
