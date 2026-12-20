//! Arrange operations: align and distribute selected clips on a track.
//!
//! Both are commands with exact undo (the previous starts are captured before
//! any mutation), and both validate the result before committing.

use crate::command::Command;
use crate::editing::{checked_add_frame, checked_sub_frame, require_unlocked};
use crate::error::DomainError;
use crate::model::{ClipId, Timeline, Track, TrackId};
use crate::time::Frame;
use std::collections::BTreeSet;

fn check_unique_ids(ids: &[ClipId], ctx: &str) -> Result<BTreeSet<ClipId>, DomainError> {
    let mut seen = BTreeSet::new();
    for id in ids {
        if !seen.insert(*id) {
            return Err(DomainError::InvalidTime {
                msg: format!("{ctx} cannot contain duplicate clip {}", id.0),
            });
        }
    }
    Ok(seen)
}

fn check_unselected_overlap(
    track: &Track,
    selected_set: &BTreeSet<ClipId>,
    new_starts: &[(ClipId, Frame, Frame)],
    durations: &[(ClipId, Frame)],
) -> Result<(), DomainError> {
    for &(id, _, new_start) in new_starts {
        let dur = durations.iter().find(|(cid, _)| *cid == id).unwrap().1;
        for clip in &track.clips {
            if selected_set.contains(&clip.id) {
                continue;
            }
            if clip.overlaps(new_start, dur) {
                return Err(DomainError::Overlap {
                    clip: clip.name.clone(),
                    start: new_start,
                    end: checked_add_frame(new_start, dur.as_i64(), "arrange")?,
                });
            }
        }
    }
    Ok(())
}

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
        let selected_set = check_unique_ids(&self.ids, "align")?;
        let track_ref =
            tl.track(self.track).ok_or(DomainError::TrackNotFound { track: self.track })?;
        let mut selected = Vec::with_capacity(self.ids.len());
        for id in &self.ids {
            let clip = track_ref.clip(*id).ok_or(DomainError::ClipNotFound { clip: *id })?;
            selected.push((clip.start, clip.duration, *id));
        }
        selected.sort_by_key(|(start, _, id)| (*start, *id));
        // Packing from the chosen edge: no overlap among selected clips by construction.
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
                    let next_cursor = checked_add_frame(cursor, duration.as_i64(), "align")?;
                    new_starts.push((*id, *start, cursor));
                    cursor = next_cursor;
                }
            }
            AlignTo::End => {
                let mut last_end = Frame::ZERO;
                for &(s, d, _) in &selected {
                    let e = checked_add_frame(s, d.as_i64(), "align")?;
                    if e > last_end {
                        last_end = e;
                    }
                }
                let mut cursor = last_end;
                for (start, duration, id) in selected.iter().rev() {
                    cursor = checked_sub_frame(cursor, duration.as_i64(), "align")?;
                    if cursor.as_i64() < 0 {
                        return Err(DomainError::OutOfBounds {
                            msg: "align end would move clip before frame 0".into(),
                        });
                    }
                    new_starts.push((*id, *start, cursor));
                }
            }
        }
        let durations: Vec<(ClipId, Frame)> = selected.iter().map(|(_, d, id)| (*id, *d)).collect();
        check_unselected_overlap(track_ref, &selected_set, &new_starts, &durations)?;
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
        let selected_set = check_unique_ids(&self.ids, "distribute")?;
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
        let last_end = checked_add_frame(last.0, last.1.as_i64(), "distribute")?;
        let mut total_duration: i64 = 0;
        for &(_, d, _) in &selected {
            total_duration = total_duration.checked_add(d.as_i64()).ok_or_else(|| {
                DomainError::OutOfBounds { msg: "distribute duration overflow".into() }
            })?;
        }
        let span = last_end
            .as_i64()
            .checked_sub(first_start.as_i64())
            .ok_or_else(|| DomainError::OutOfBounds { msg: "distribute span overflow".into() })?;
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
            let step = duration.as_i64().checked_add(gap_each + extra).ok_or_else(|| {
                DomainError::OutOfBounds { msg: "distribute step overflow".into() }
            })?;
            cursor = checked_add_frame(cursor, step, "distribute")?;
        }
        let durations: Vec<(ClipId, Frame)> = selected.iter().map(|(_, d, id)| (*id, *d)).collect();
        check_unselected_overlap(track_ref, &selected_set, &new_starts, &durations)?;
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

    #[test]
    fn align_and_distribute_reject_duplicates_and_unselected_overlap() {
        let (mut tl, track, mut h) = setup();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(10))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "mid", Frame(20), Frame(20))), &mut tl)
            .unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(50), Frame(10))), &mut tl).unwrap();
        let clips = &tl.track(track).unwrap().clips;
        let (a, b) = (clips[0].id, clips[2].id);

        // Duplicate ClipId rejected.
        assert!(
            h.execute(Box::new(AlignClipsCmd::new(track, vec![a, a], AlignTo::Start)), &mut tl)
                .is_err()
        );
        assert!(
            h.execute(Box::new(DistributeClipsCmd::new(track, vec![a, a, b])), &mut tl).is_err()
        );

        // Aligning [a, b] to Frame(25) would overlap unselected `mid` [20, 40).
        let err = h
            .execute(
                Box::new(AlignClipsCmd::new(track, vec![a, b], AlignTo::Frame(Frame(25)))),
                &mut tl,
            )
            .unwrap_err();
        assert!(matches!(err, DomainError::Overlap { .. }));
    }

    #[test]
    fn distribute_rejects_overlap_with_unselected_clip() {
        let (mut tl, track, mut h) = setup();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(10))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(20), Frame(10))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "blocker", Frame(45), Frame(15))), &mut tl)
            .unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "c", Frame(100), Frame(10))), &mut tl)
            .unwrap();
        let clips = &tl.track(track).unwrap().clips;
        let (a, b, c) = (clips[0].id, clips[1].id, clips[3].id);
        let err = h
            .execute(Box::new(DistributeClipsCmd::new(track, vec![a, b, c])), &mut tl)
            .unwrap_err();
        assert!(matches!(err, DomainError::Overlap { .. }));
    }
}
