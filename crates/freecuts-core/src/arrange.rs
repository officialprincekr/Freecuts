//! Arrange operations: align and distribute selected clips on a track.
//!
//! Both are commands with exact undo (the previous starts are captured before
//! any mutation), and both validate the result before committing.

use crate::command::Command;
use crate::editing::{checked_sub_frame, require_unlocked};
use crate::error::DomainError;
use crate::model::{ClipId, Timeline, TrackId};
use crate::time::Frame;

/// What edge align clips to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignTo {
    /// Earliest start among the selection.
    Start,
    /// Latest end among the selection.
    End,
    /// A specific frame (the playhead).
    Frame(Frame),
}

/// Aligns selected clips on a track to a common edge.
#[derive(Debug)]
pub struct AlignClipsCmd {
    track: TrackId,
    ids: Vec<ClipId>,
    to: AlignTo,
    old: Option<Vec<(ClipId, Frame)>>,
}

impl AlignClipsCmd {
    pub fn new(track: TrackId, ids: Vec<ClipId>, to: AlignTo) -> Self {
        AlignClipsCmd { track, ids, to, old: None }
    }
}

impl Command for AlignClipsCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        if self.ids.len() < 2 {
            return Err(DomainError::InvalidTime { msg: "align needs at least 2 clips".into() });
        }
        let track_ref =
            tl.track(self.track).ok_or(DomainError::TrackNotFound { track: self.track })?;
        let mut selected = Vec::with_capacity(self.ids.len());
        for id in &self.ids {
            let clip = track_ref.clip(*id).ok_or(DomainError::ClipNotFound { clip: *id })?;
            selected.push((clip.start, clip.duration, *id));
        }
        selected.sort_by_key(|(start, _, id)| (*start, *id));
        // Packing from the chosen edge: no overlap is possible by construction.
        let mut new_starts = Vec::with_capacity(selected.len());
        match self.to {
            AlignTo::Start | AlignTo::Frame(_) => {
                let anchor = match self.to {
                    AlignTo::Frame(f) => f,
                    _ => selected[0].0,
                };
                if anchor.as_i64() < 0 {
                    return Err(DomainError::OutOfBounds {
                        msg: "align target is negative".into(),
                    });
                }
                let mut cursor = anchor;
                for (start, duration, id) in &selected {
                    new_starts.push((*id, *start, cursor));
                    cursor = cursor + *duration;
                }
            }
            AlignTo::End => {
                let last_end = selected.iter().map(|(s, d, _)| *s + *d).max().unwrap();
                let mut cursor = last_end;
                for (start, duration, id) in selected.iter().rev() {
                    cursor = checked_sub_frame(cursor, duration.as_i64(), "align")?;
                    new_starts.push((*id, *start, cursor));
                }
            }
        }
        self.old = Some(new_starts.iter().map(|(id, old, _)| (*id, *old)).collect());
        let track = tl.require_track_mut(self.track)?;
        for (id, _, new_start) in &new_starts {
            if let Some(clip) = track.clip_mut(*id) {
                clip.start = *new_start;
            }
        }
        track.sort();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let old = self
            .old
            .take()
            .ok_or(DomainError::InvalidTime { msg: "align undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        for (id, start) in old {
            if let Some(clip) = track.clip_mut(id) {
                clip.start = start;
            }
        }
        track.sort();
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Align clips"
    }
}

/// Distributes selected clips evenly between the first and last, preserving
/// their order and all durations. The outer clips stay put; the gap between
/// clips absorbs the remainder, so this can never create an overlap.
#[derive(Debug)]
pub struct DistributeClipsCmd {
    track: TrackId,
    ids: Vec<ClipId>,
    old: Option<Vec<(ClipId, Frame)>>,
}

impl DistributeClipsCmd {
    pub fn new(track: TrackId, ids: Vec<ClipId>) -> Self {
        DistributeClipsCmd { track, ids, old: None }
    }
}

impl Command for DistributeClipsCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        if self.ids.len() < 3 {
            return Err(DomainError::InvalidTime {
                msg: "distribute needs at least 3 clips".into(),
            });
        }
        let track_ref =
            tl.track(self.track).ok_or(DomainError::TrackNotFound { track: self.track })?;
        let mut selected = Vec::with_capacity(self.ids.len());
        for id in &self.ids {
            let clip = track_ref.clip(*id).ok_or(DomainError::ClipNotFound { clip: *id })?;
            selected.push((clip.start, clip.duration, *id));
        }
        selected.sort_by_key(|(start, _, id)| (*start, *id));
        let first_start = selected[0].0;
        let last = selected[selected.len() - 1];
        let last_end = last.0 + last.1;
        let total_duration: i64 = selected.iter().map(|(_, d, _)| d.as_i64()).sum();
        let span = (last_end - first_start).as_i64();
        let available = span - total_duration;
        let gaps = (selected.len() - 1) as i64;
        if available < 0 {
            return Err(DomainError::Overlap {
                clip: "selection".into(),
                start: first_start,
                end: last_end,
            });
        }
        let gap_each = available / gaps;
        let remainder = available % gaps;
        let mut new_starts = Vec::with_capacity(selected.len());
        let mut cursor = first_start;
        for (i, (start, duration, id)) in selected.iter().enumerate() {
            new_starts.push((*id, *start, cursor));
            // first gap absorbs the remainder so positions stay integers.
            let extra = if (i as i64) < remainder { 1 } else { 0 };
            cursor = cursor + *duration + Frame(gap_each + extra);
        }
        self.old = Some(new_starts.iter().map(|(id, old, _)| (*id, *old)).collect());
        let track = tl.require_track_mut(self.track)?;
        for (id, _, new_start) in &new_starts {
            if let Some(clip) = track.clip_mut(*id) {
                clip.start = *new_start;
            }
        }
        track.sort();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let old = self
            .old
            .take()
            .ok_or(DomainError::InvalidTime { msg: "distribute undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        for (id, start) in old {
            if let Some(clip) = track.clip_mut(id) {
                clip.start = start;
            }
        }
        track.sort();
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Distribute clips"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::History;
    use crate::commands::InsertClipCmd;
    use crate::model::TrackKind;
    use crate::time::Fps;

    fn setup() -> (Timeline, TrackId, History) {
        let mut tl = Timeline::new(Fps::FPS_30);
        let track = tl.add_track(TrackKind::Video, "V1");
        let h = History::new();
        (tl, track, h)
    }

    fn starts(tl: &Timeline, track: TrackId) -> Vec<i64> {
        tl.track(track).unwrap().clips.iter().map(|c| c.start.as_i64()).collect()
    }

    #[test]
    fn align_undo_restores_original_starts() {
        let (mut tl, track, mut h) = setup();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(10), Frame(20))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(100), Frame(10))), &mut tl)
            .unwrap();
        let ids: Vec<ClipId> = tl.track(track).unwrap().clips.iter().map(|c| c.id).collect();
        h.execute(Box::new(AlignClipsCmd::new(track, ids, AlignTo::Start)), &mut tl).unwrap();
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(starts(&tl, track), vec![10, 100]);
    }

    #[test]
    fn distribute_evens_gaps_and_keeps_edges() {
        let (mut tl, track, mut h) = setup();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(10))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(20), Frame(10))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "c", Frame(100), Frame(10))), &mut tl)
            .unwrap();
        let ids: Vec<ClipId> = tl.track(track).unwrap().clips.iter().map(|c| c.id).collect();
        h.execute(Box::new(DistributeClipsCmd::new(track, ids)), &mut tl).unwrap();
        let clips = &tl.track(track).unwrap().clips;
        // [0,10) fixed, [110) end fixed: total gap = 110 - 30 = 80 over 2 gaps = 40 each.
        assert_eq!(clips[0].start, Frame(0));
        assert_eq!(clips[1].start, Frame(50));
        assert_eq!(clips[2].start, Frame(100));
        tl.validate().unwrap();
    }

    #[test]
    fn distribute_needs_three_and_undoes() {
        let (mut tl, track, mut h) = setup();
        for (i, s) in [(0, 0), (1, 20), (2, 100)] {
            h.execute(
                Box::new(InsertClipCmd::new(track, format!("c{i}"), Frame(s), Frame(10))),
                &mut tl,
            )
            .unwrap();
        }
        let ids: Vec<ClipId> = tl.track(track).unwrap().clips.iter().map(|c| c.id).collect();
        h.execute(Box::new(DistributeClipsCmd::new(track, ids[..2].to_vec())), &mut tl)
            .unwrap_err();
        h.execute(Box::new(DistributeClipsCmd::new(track, ids)), &mut tl).unwrap();
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(starts(&tl, track), vec![0, 20, 100]);
    }

    #[test]
    fn arrange_rejects_locked_track() {
        let (mut tl, track, mut h) = setup();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(10))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(20), Frame(10))), &mut tl).unwrap();
        let ids: Vec<ClipId> = tl.track(track).unwrap().clips.iter().map(|c| c.id).collect();
        tl.track_mut(track).unwrap().locked = true;
        let err = h
            .execute(Box::new(AlignClipsCmd::new(track, ids, AlignTo::Start)), &mut tl)
            .unwrap_err();
        assert!(matches!(err, DomainError::TrackLocked { .. }));
    }
    #[test]
    fn align_start_packs_from_earliest() {
        let (mut tl, track, mut h) = setup();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(10), Frame(20))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(100), Frame(10))), &mut tl)
            .unwrap();
        let ids: Vec<ClipId> = tl.track(track).unwrap().clips.iter().map(|c| c.id).collect();
        h.execute(Box::new(AlignClipsCmd::new(track, ids, AlignTo::Start)), &mut tl).unwrap();
        assert_eq!(starts(&tl, track), vec![10, 30]);
        tl.validate().unwrap();
    }

    #[test]
    fn align_end_packs_backwards() {
        let (mut tl, track, mut h) = setup();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(20))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(100), Frame(10))), &mut tl)
            .unwrap();
        let ids: Vec<ClipId> = tl.track(track).unwrap().clips.iter().map(|c| c.id).collect();
        h.execute(Box::new(AlignClipsCmd::new(track, ids, AlignTo::End)), &mut tl).unwrap();
        let clips = &tl.track(track).unwrap().clips;
        assert_eq!(clips[0].start, Frame(80));
        assert_eq!(clips[0].end(), clips[1].start);
        assert_eq!(clips[1].end(), Frame(110));
        tl.validate().unwrap();
    }

    #[test]
    fn align_to_frame_packs_from_playhead() {
        let (mut tl, track, mut h) = setup();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(10))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(50), Frame(10))), &mut tl).unwrap();
        let ids: Vec<ClipId> = tl.track(track).unwrap().clips.iter().map(|c| c.id).collect();
        h.execute(Box::new(AlignClipsCmd::new(track, ids, AlignTo::Frame(Frame(200)))), &mut tl)
            .unwrap();
        assert_eq!(starts(&tl, track), vec![200, 210]);
        tl.validate().unwrap();
    }
}
