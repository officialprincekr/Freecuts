//! Cross-timeline paste with ripple (parity issue #21).
//!
//! [`PasteClipsCmd`] copies a frame range of clips from one timeline into a
//! track of another, remaps clip ids to fresh ids in the target timeline and
//! ripples later target clips right to make room. Undo restores the target
//! track exactly.

use crate::command::Command;
use crate::error::DomainError;
use crate::model::{Clip, ClipId, Timeline, TrackId};
use crate::time::Frame;
use std::ops::Range;

fn require_unlocked(tl: &mut Timeline, track: TrackId) -> Result<(), DomainError> {
    let t = tl.require_track_mut(track)?;
    if t.locked {
        return Err(DomainError::TrackLocked { track });
    }
    Ok(())
}

fn checked_add_frame(a: Frame, b: i64, ctx: &str) -> Result<Frame, DomainError> {
    a.as_i64()
        .checked_add(b)
        .map(Frame)
        .ok_or_else(|| DomainError::OutOfBounds { msg: format!("{ctx} frame overflow") })
}

/// Pastes the clips overlapping `range` from `source_track` in `source` onto
/// `target_track` at `at`, rippling target clips that start at or after `at`
/// right by the range length.
///
/// The range is half-open (`start..end`). Source clips are clipped to it: a
/// clip starting before the range is trimmed at the head (its `source_in`
/// advances), one ending after the range is trimmed at the tail. Relative
/// offsets inside the range are preserved, so a source clip `n` frames after
/// the range start lands `n` frames after `at`.
///
/// Pasted clips get fresh ids from the target timeline's allocator. Ids are
/// allocated on the first `apply` and reused by every redo, so redo is stable.
/// A range containing no clips is a no-op. A target clip straddling `at` is
/// rejected rather than split or overwritten.
#[derive(Debug)]
pub struct PasteClipsCmd {
    source: Timeline,
    source_track: TrackId,
    range: Range<Frame>,
    target_track: TrackId,
    at: Frame,
    /// Fresh target ids, allocated on first apply and reused on redo.
    ids: Vec<ClipId>,
    /// Target track clips before the paste, for exact undo.
    snapshot: Option<Vec<Clip>>,
}

impl PasteClipsCmd {
    /// `range` is half-open (`start..end`); `at` is the target frame that the
    /// range start is pasted at.
    pub fn new(
        source: Timeline,
        source_track: TrackId,
        range: Range<Frame>,
        target_track: TrackId,
        at: Frame,
    ) -> Self {
        PasteClipsCmd {
            source,
            source_track,
            range,
            target_track,
            at,
            ids: Vec::new(),
            snapshot: None,
        }
    }

    /// Ids assigned to the pasted clips by the last `apply`, in paste order.
    /// Empty before the first `apply` or after a no-op paste.
    pub fn pasted_ids(&self) -> &[ClipId] {
        &self.ids
    }
}

impl Command for PasteClipsCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.target_track)?;
        if self.at.as_i64() < 0 || self.range.start.as_i64() < 0 {
            return Err(DomainError::OutOfBounds {
                msg: "paste requires a non-negative target frame and range start".into(),
            });
        }
        let span = self
            .range
            .end
            .as_i64()
            .checked_sub(self.range.start.as_i64())
            .ok_or_else(|| DomainError::OutOfBounds { msg: "paste range overflow".into() })?;
        if span < 0 {
            return Err(DomainError::OutOfBounds {
                msg: "paste range end precedes its start".into(),
            });
        }

        // Collect the source clips overlapping the range, clipped to it. The
        // source is an owned snapshot, so this selection cannot change later.
        let source_track = self
            .source
            .track(self.source_track)
            .ok_or(DomainError::TrackNotFound { track: self.source_track })?;
        let mut templates: Vec<Clip> = Vec::new();
        for clip in &source_track.clips {
            let effective_start = clip.start.max(self.range.start);
            let effective_end = clip.end().min(self.range.end);
            if effective_end <= effective_start {
                continue;
            }
            let offset = effective_start.as_i64() - self.range.start.as_i64();
            let duration = effective_end.as_i64() - effective_start.as_i64();
            let source_advance = effective_start.as_i64() - clip.start.as_i64();
            let mut pasted = clip.clone();
            pasted.start = checked_add_frame(self.at, offset, "paste clips")?;
            pasted.duration = Frame(duration);
            pasted.source_in = checked_add_frame(clip.source_in, source_advance, "paste clips")?;
            if pasted.source_in.as_i64() < 0 {
                return Err(DomainError::OutOfBounds {
                    msg: "paste would make source_in negative".into(),
                });
            }
            templates.push(pasted);
        }
        templates.sort_by_key(|c| (c.start, c.id));

        if templates.is_empty() {
            // No-op, but still record the track so undo is symmetric.
            let track = tl.require_track_mut(self.target_track)?;
            self.snapshot = Some(track.clips.clone());
            return Ok(());
        }

        // Allocate ids once; redo reuses them so pasted clip identity is stable.
        while self.ids.len() < templates.len() {
            self.ids.push(ClipId(tl.alloc_id()));
        }

        let track = tl.require_track_mut(self.target_track)?;
        let paste_end = checked_add_frame(self.at, span, "paste clips")?;
        for clip in &track.clips {
            if clip.start < self.at && clip.end() > self.at {
                return Err(DomainError::Overlap {
                    clip: clip.name.clone(),
                    start: self.at,
                    end: paste_end,
                });
            }
        }

        self.snapshot = Some(track.clips.clone());
        let mut next: Vec<Clip> = Vec::with_capacity(track.clips.len() + templates.len());
        for clip in &track.clips {
            let mut shifted = clip.clone();
            if shifted.start >= self.at {
                shifted.start = checked_add_frame(shifted.start, span, "paste clips")?;
            }
            next.push(shifted);
        }
        for (mut pasted, id) in templates.into_iter().zip(self.ids.iter().copied()) {
            pasted.id = id;
            next.push(pasted);
        }
        next.sort_by_key(|c| (c.start, c.id));
        for pair in next.windows(2) {
            if pair[0].end() > pair[1].start {
                return Err(DomainError::Overlap {
                    clip: pair[1].name.clone(),
                    start: pair[1].start,
                    end: pair[1].end(),
                });
            }
        }
        track.clips = next;
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let snapshot = self
            .snapshot
            .take()
            .ok_or(DomainError::InvalidTime { msg: "paste undo without apply".into() })?;
        let track = tl.require_track_mut(self.target_track)?;
        track.clips = snapshot;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Paste clips"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::History;
    use crate::model::TrackKind;
    use crate::time::Fps;

    fn clip(id: u64, name: &str, start: i64, duration: i64, source_in: i64) -> Clip {
        Clip::new(ClipId(id), name, Frame(start), Frame(duration), Frame(source_in))
    }

    fn timeline_with(clips: Vec<Clip>) -> (Timeline, TrackId) {
        let mut tl = Timeline::new(Fps::FPS_30);
        let track = tl.add_track(TrackKind::Video, "V1");
        let t = tl.track_mut(track).unwrap();
        t.clips = clips;
        t.sort();
        (tl, track)
    }

    #[test]
    fn paste_copies_clips_with_relative_offsets() {
        let (src, src_track) =
            timeline_with(vec![clip(1001, "a", 10, 10, 5), clip(1002, "b", 30, 20, 0)]);
        let (mut tl, target) = timeline_with(vec![]);
        let mut h = History::new();
        h.execute(
            Box::new(PasteClipsCmd::new(
                src.clone(),
                src_track,
                Frame(10)..Frame(50),
                target,
                Frame(100),
            )),
            &mut tl,
        )
        .unwrap();

        let t = tl.track(target).unwrap();
        assert_eq!(t.clips.len(), 2);
        assert_eq!(
            (t.clips[0].name.as_str(), t.clips[0].start, t.clips[0].duration, t.clips[0].source_in),
            ("a", Frame(100), Frame(10), Frame(5))
        );
        assert_eq!(
            (t.clips[1].name.as_str(), t.clips[1].start, t.clips[1].duration),
            ("b", Frame(120), Frame(20))
        );
        // Fresh ids from the target timeline, not the source ids.
        assert_ne!(t.clips[0].id, ClipId(1001));
        assert_ne!(t.clips[1].id, ClipId(1002));
        assert_eq!(tl.validate(), Ok(()));
    }

    #[test]
    fn paste_trims_source_clips_to_range() {
        let (src, src_track) = timeline_with(vec![clip(1, "long", 10, 40, 5)]);
        let (mut tl, target) = timeline_with(vec![]);
        let mut h = History::new();
        h.execute(
            Box::new(PasteClipsCmd::new(
                src.clone(),
                src_track,
                Frame(20)..Frame(40),
                target,
                Frame(0),
            )),
            &mut tl,
        )
        .unwrap();

        let t = tl.track(target).unwrap();
        assert_eq!(t.clips.len(), 1);
        assert_eq!(
            (t.clips[0].start, t.clips[0].duration, t.clips[0].source_in),
            (Frame(0), Frame(20), Frame(15))
        );
    }

    #[test]
    fn paste_ripples_later_target_clips() {
        let (src, src_track) = timeline_with(vec![clip(1, "a", 0, 10, 0)]);
        let (mut tl, target) = timeline_with(vec![
            clip(10, "before", 0, 10, 0),
            clip(11, "after", 30, 10, 0),
            clip(12, "later", 60, 10, 0),
        ]);
        let mut h = History::new();
        h.execute(
            Box::new(PasteClipsCmd::new(
                src.clone(),
                src_track,
                Frame(0)..Frame(20),
                target,
                Frame(20),
            )),
            &mut tl,
        )
        .unwrap();

        let t = tl.track(target).unwrap();
        let starts: Vec<Frame> = t.clips.iter().map(|c| c.start).collect();
        // "before" is untouched; everything at/after the paste point moves by 20.
        assert_eq!(starts, vec![Frame(0), Frame(20), Frame(50), Frame(80)]);
        assert_eq!(t.clips[1].name, "a");
        assert_eq!(tl.validate(), Ok(()));
    }

    #[test]
    fn paste_undo_restores_target_track() {
        let (src, src_track) = timeline_with(vec![clip(1, "a", 0, 10, 0)]);
        let (mut tl, target) =
            timeline_with(vec![clip(10, "keep", 0, 10, 0), clip(11, "shift", 30, 10, 0)]);
        let before = tl.track(target).unwrap().clips.clone();
        let mut h = History::new();
        h.execute(
            Box::new(PasteClipsCmd::new(
                src.clone(),
                src_track,
                Frame(0)..Frame(10),
                target,
                Frame(20),
            )),
            &mut tl,
        )
        .unwrap();
        assert_eq!(tl.track(target).unwrap().clips.len(), 3);

        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(target).unwrap().clips, before);
    }

    #[test]
    fn paste_rejects_locked_target_track() {
        let (src, src_track) = timeline_with(vec![clip(1, "a", 0, 10, 0)]);
        let (mut tl, target) = timeline_with(vec![]);
        tl.track_mut(target).unwrap().locked = true;
        let mut h = History::new();
        assert_eq!(
            h.execute(
                Box::new(PasteClipsCmd::new(
                    src.clone(),
                    src_track,
                    Frame(0)..Frame(10),
                    target,
                    Frame(0),
                )),
                &mut tl,
            ),
            Err(DomainError::TrackLocked { track: target })
        );
        assert!(tl.track(target).unwrap().clips.is_empty());
    }

    #[test]
    fn paste_redo_reuses_same_ids() {
        let (src, src_track) =
            timeline_with(vec![clip(1001, "a", 0, 10, 0), clip(1002, "b", 20, 10, 0)]);
        let (mut tl, target) = timeline_with(vec![clip(10, "existing", 0, 5, 0)]);
        let mut h = History::new();
        h.execute(
            Box::new(PasteClipsCmd::new(
                src.clone(),
                src_track,
                Frame(0)..Frame(40),
                target,
                Frame(10),
            )),
            &mut tl,
        )
        .unwrap();

        let pasted = |tl: &Timeline| -> Vec<ClipId> {
            tl.track(target)
                .unwrap()
                .clips
                .iter()
                .filter(|c| c.name == "a" || c.name == "b")
                .map(|c| c.id)
                .collect()
        };
        let first = pasted(&tl);
        assert_eq!(first.len(), 2);

        h.undo(&mut tl).unwrap().unwrap();
        h.redo(&mut tl).unwrap().unwrap();
        assert_eq!(pasted(&tl), first);
        assert_eq!(tl.validate(), Ok(()));
    }

    #[test]
    fn paste_empty_source_range_is_noop() {
        let (src, src_track) = timeline_with(vec![clip(1, "a", 0, 10, 0)]);
        let (mut tl, target) = timeline_with(vec![clip(10, "keep", 0, 10, 0)]);
        let before = tl.track(target).unwrap().clips.clone();
        let mut h = History::new();
        h.execute(
            Box::new(PasteClipsCmd::new(
                src.clone(),
                src_track,
                Frame(20)..Frame(30),
                target,
                Frame(0),
            )),
            &mut tl,
        )
        .unwrap();
        assert_eq!(tl.track(target).unwrap().clips, before);

        // The no-op command still undoes cleanly.
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(target).unwrap().clips, before);
    }
}
