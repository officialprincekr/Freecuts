//! Compound clips: replace a selection with one clip that plays a nested
//! sequence. Built on [`crate::model::NestedSequence`].
//!
//! Ids (sequence + replacement clip) are allocated once and reused on redo,
//! matching the rest of the command pipeline.

use crate::command::Command;
use crate::editing::require_unlocked;
use crate::error::DomainError;
use crate::model::{Clip, ClipId, ClipSource, NestedSequence, SequenceId, Timeline, TrackId};
use crate::time::Frame;

/// Moves selected clips into a new nested sequence and replaces them with a
/// single clip referencing it.
#[derive(Debug)]
pub struct CompoundClipsCmd {
    track: TrackId,
    ids: Vec<ClipId>,
    name: String,
    seq_id: Option<SequenceId>,
    new_clip_id: Option<ClipId>,
    snapshot: Option<Vec<Clip>>,
}

impl CompoundClipsCmd {
    pub fn new(track: TrackId, ids: Vec<ClipId>, name: impl Into<String>) -> Self {
        CompoundClipsCmd {
            track,
            ids,
            name: name.into(),
            seq_id: None,
            new_clip_id: None,
            snapshot: None,
        }
    }
}

impl Command for CompoundClipsCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        if self.ids.is_empty() {
            return Err(DomainError::InvalidTime { msg: "compound needs at least 1 clip".into() });
        }
        let mut seen_ids = std::collections::BTreeSet::new();
        for id in &self.ids {
            if !seen_ids.insert(*id) {
                return Err(DomainError::InvalidTime {
                    msg: format!("compound cannot contain duplicate clip {}", id.0),
                });
            }
        }
        let (selected, start, end, kind) = {
            let track_ref =
                tl.track(self.track).ok_or(DomainError::TrackNotFound { track: self.track })?;
            let mut selected = Vec::with_capacity(self.ids.len());
            for id in &self.ids {
                let clip = track_ref.clip(*id).ok_or(DomainError::ClipNotFound { clip: *id })?;
                selected.push(clip.clone());
            }
            selected.sort_by_key(|c| (c.start, c.id));
            let start = selected[0].start;
            let end = selected.iter().map(|c| c.end()).max().unwrap();
            (selected, start, end, track_ref.kind)
        };
        let span = end - start;

        // Allocate/reuse ids only after validation succeeds.
        let seq_id = *self.seq_id.get_or_insert_with(|| SequenceId(tl.alloc_id()));
        let new_clip_id = *self.new_clip_id.get_or_insert_with(|| ClipId(tl.alloc_id()));

        // (Re)create the nested sequence with the same id on redo.
        tl.sequences.retain(|s| s.id != seq_id);
        let mut inner = Timeline::new(tl.fps);
        inner.add_track(kind, format!("{} (inner)", self.name));
        let inner_track = inner.tracks[0].id;
        for mut clip in selected.iter().cloned() {
            clip.start = clip.start - start;
            inner.track_mut(inner_track).unwrap().clips.push(clip);
        }
        inner.track_mut(inner_track).unwrap().sort();
        tl.sequences.push(NestedSequence {
            id: seq_id,
            name: self.name.clone(),
            timeline: Box::new(inner),
        });

        let track = tl.require_track_mut(self.track)?;
        self.snapshot = Some(track.clips.clone());
        track.clips.retain(|c| !self.ids.contains(&c.id));
        let mut replacement = Clip::new(new_clip_id, self.name.clone(), start, span, Frame::ZERO);
        replacement.source = ClipSource::Sequence(seq_id);
        track.clips.push(replacement);
        track.sort();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let snapshot = self
            .snapshot
            .take()
            .ok_or(DomainError::InvalidTime { msg: "compound undo without apply".into() })?;
        if let Some(seq_id) = self.seq_id {
            tl.sequences.retain(|s| s.id != seq_id);
        }
        let track = tl.require_track_mut(self.track)?;
        track.clips = snapshot;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Compound clips"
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
        (tl, track, History::new())
    }

    #[test]
    fn compound_replaces_selection_with_one_clip() {
        let (mut tl, track, mut h) = setup();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(10), Frame(20))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(30), Frame(20))), &mut tl).unwrap();
        let ids: Vec<ClipId> = tl.track(track).unwrap().clips.iter().map(|c| c.id).collect();
        h.execute(Box::new(CompoundClipsCmd::new(track, ids, "comp")), &mut tl).unwrap();

        let clips = &tl.track(track).unwrap().clips;
        assert_eq!(clips.len(), 1);
        assert_eq!(clips[0].start, Frame(10));
        assert_eq!(clips[0].duration, Frame(40)); // [10, 50)
        let ClipSource::Sequence(seq_id) = clips[0].source else {
            panic!("replacement must reference a sequence")
        };
        let seq = tl.sequence(seq_id).expect("sequence exists");
        let inner = &seq.timeline.tracks[0].clips;
        assert_eq!(inner.len(), 2);
        assert_eq!(inner[0].start, Frame(0)); // offset by -10
        assert_eq!(inner[1].start, Frame(20));
        tl.validate().unwrap();
    }

    #[test]
    fn undo_restores_clips_and_removes_sequence() {
        let (mut tl, track, mut h) = setup();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(10))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(10), Frame(10))), &mut tl).unwrap();
        let ids: Vec<ClipId> = tl.track(track).unwrap().clips.iter().map(|c| c.id).collect();
        h.execute(Box::new(CompoundClipsCmd::new(track, ids, "comp")), &mut tl).unwrap();
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(track).unwrap().clips.len(), 2);
        assert!(tl.sequences.is_empty());
    }

    #[test]
    fn redo_reuses_ids() {
        let (mut tl, track, mut h) = setup();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(10))), &mut tl).unwrap();
        let ids: Vec<ClipId> = tl.track(track).unwrap().clips.iter().map(|c| c.id).collect();
        h.execute(Box::new(CompoundClipsCmd::new(track, ids, "comp")), &mut tl).unwrap();
        let first = tl.track(track).unwrap().clips[0].clone();
        h.undo(&mut tl).unwrap().unwrap();
        h.redo(&mut tl).unwrap().unwrap();
        let second = tl.track(track).unwrap().clips[0].clone();
        assert_eq!(first.id, second.id);
        assert_eq!(first.source, second.source);
    }

    #[test]
    fn compound_of_single_clip() {
        let (mut tl, track, mut h) = setup();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(5), Frame(10))), &mut tl).unwrap();
        let ids: Vec<ClipId> = tl.track(track).unwrap().clips.iter().map(|c| c.id).collect();
        h.execute(Box::new(CompoundClipsCmd::new(track, ids, "comp")), &mut tl).unwrap();
        let clips = &tl.track(track).unwrap().clips;
        assert_eq!(clips.len(), 1);
        assert_eq!(clips[0].duration, Frame(10));
    }

    #[test]
    fn locked_track_rejected() {
        let (mut tl, track, mut h) = setup();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(10))), &mut tl).unwrap();
        let ids: Vec<ClipId> = tl.track(track).unwrap().clips.iter().map(|c| c.id).collect();
        tl.track_mut(track).unwrap().locked = true;
        let err =
            h.execute(Box::new(CompoundClipsCmd::new(track, ids, "comp")), &mut tl).unwrap_err();
        assert!(matches!(err, DomainError::TrackLocked { .. }));
    }

    #[test]
    fn rejects_duplicate_ids_and_supports_nested_sequence_clip() {
        let (mut tl, track, mut h) = setup();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(10))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(10), Frame(10))), &mut tl).unwrap();
        let a = tl.track(track).unwrap().clips[0].id;
        assert!(
            h.execute(Box::new(CompoundClipsCmd::new(track, vec![a, a], "dup")), &mut tl).is_err()
        );

        // Compound a clip that already references a nested sequence.
        h.execute(Box::new(CompoundClipsCmd::new(track, vec![a], "inner_seq")), &mut tl).unwrap();
        let nested_a = tl.track(track).unwrap().clips[0].id;
        let b = tl.track(track).unwrap().clips[1].id;
        h.execute(Box::new(CompoundClipsCmd::new(track, vec![nested_a, b], "outer")), &mut tl)
            .unwrap();
        assert_eq!(tl.validate(), Ok(()));
    }
}
