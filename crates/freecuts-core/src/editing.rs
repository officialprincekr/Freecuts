//! Extended editing commands: roll/slip/slide trims, overwrite, nudge,
//! reverse, speed (0.1x-100x integer milli-multiples), freeze frame, grouping.
//! Every command validates before mutating and captures exact state for undo.

use crate::command::Command;
use crate::error::DomainError;
use crate::model::{Clip, ClipId, MAX_SPEED_MILLI, MIN_SPEED_MILLI, Timeline, TrackId};
use crate::time::Frame;

pub(crate) fn require_unlocked(tl: &mut Timeline, track: TrackId) -> Result<(), DomainError> {
    let t = tl.require_track_mut(track)?;
    if t.locked {
        return Err(DomainError::TrackLocked { track });
    }
    Ok(())
}

pub(crate) fn checked_add_frame(a: Frame, b: i64, ctx: &str) -> Result<Frame, DomainError> {
    a.as_i64()
        .checked_add(b)
        .map(Frame)
        .ok_or_else(|| DomainError::OutOfBounds { msg: format!("{ctx} frame overflow") })
}

pub(crate) fn checked_sub_frame(a: Frame, b: i64, ctx: &str) -> Result<Frame, DomainError> {
    a.as_i64()
        .checked_sub(b)
        .map(Frame)
        .ok_or_else(|| DomainError::OutOfBounds { msg: format!("{ctx} frame overflow") })
}

// === Roll trim (Issue #3) ===

/// Shifts the shared cut between two adjacent clips `left` and `right` by
/// `delta` frames. Preserves total span `left.start..right.end`.
#[derive(Debug)]
pub struct RollTrimCmd {
    track: TrackId,
    left: ClipId,
    right: ClipId,
    delta: i64,
    prev: Option<(Frame, Frame, Frame)>, // (left_dur, right_start, right_source_in)
    prev_right_dur: Option<Frame>,
}

impl RollTrimCmd {
    pub fn new(track: TrackId, left: ClipId, right: ClipId, delta: i64) -> Self {
        RollTrimCmd { track, left, right, delta, prev: None, prev_right_dur: None }
    }
}

impl Command for RollTrimCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        let track = tl.require_track_mut(self.track)?;
        let l = track.clip(self.left).ok_or(DomainError::ClipNotFound { clip: self.left })?.clone();
        let r =
            track.clip(self.right).ok_or(DomainError::ClipNotFound { clip: self.right })?.clone();
        if l.end() != r.start {
            return Err(DomainError::InvalidTime {
                msg: "roll trim requires adjacent clips touching at the cut".into(),
            });
        }
        let new_l_dur = checked_add_frame(l.duration, self.delta, "roll trim")?;
        let new_r_start = checked_add_frame(r.start, self.delta, "roll trim")?;
        let new_r_dur = checked_sub_frame(r.duration, self.delta, "roll trim")?;
        let new_r_src = checked_add_frame(r.source_in, self.delta, "roll trim")?;
        if new_l_dur.as_i64() <= 0 || new_r_dur.as_i64() <= 0 {
            return Err(DomainError::OutOfBounds {
                msg: "roll trim would make clip duration non-positive".into(),
            });
        }
        if new_r_src.as_i64() < 0 {
            return Err(DomainError::OutOfBounds {
                msg: "roll trim would make source_in negative".into(),
            });
        }
        self.prev = Some((l.duration, r.start, r.source_in));
        self.prev_right_dur = Some(r.duration);
        if let Some(clip) = track.clip_mut(self.left) {
            clip.duration = new_l_dur;
        }
        if let Some(clip) = track.clip_mut(self.right) {
            clip.start = new_r_start;
            clip.duration = new_r_dur;
            clip.source_in = new_r_src;
        }
        track.sort();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let (l_dur, r_start, r_src) = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "roll undo without apply".into() })?;
        let r_dur = self
            .prev_right_dur
            .take()
            .ok_or(DomainError::InvalidTime { msg: "roll undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        if let Some(clip) = track.clip_mut(self.left) {
            clip.duration = l_dur;
        }
        if let Some(clip) = track.clip_mut(self.right) {
            clip.start = r_start;
            clip.duration = r_dur;
            clip.source_in = r_src;
        }
        track.sort();
        Ok(())
    }

    fn name(&self) -> &'static str {
        "roll trim"
    }
}

// === Ripple trim (Issue #2) ===

/// Which edge of a clip a [`RippleTrimCmd`] operates on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RippleEdge {
    /// Head of the clip: adjusts `source_in` and `duration`; timeline start is the edit point.
    Start,
    /// Tail of the clip: adjusts `duration`; `start` and `source_in` stay fixed.
    End,
}

/// Trims one edge of `clip` by `delta` frames and ripples every later clip on
/// the same track by the same amount. Positive `delta` extends the clip,
/// negative trims it. Exact undo via a track clip snapshot.
///
/// The trimmed edge's timeline position is the edit point and stays fixed:
/// - [`RippleEdge::End`]: `duration += delta`.
/// - [`RippleEdge::Start`]: `duration += delta` and `source_in -= delta`
///   (extending the head consumes earlier source frames).
///
/// Clips that start at or after the original end of `clip` shift by `delta`,
/// so adjacency and gaps after the edit point are preserved.
#[derive(Debug)]
pub struct RippleTrimCmd {
    track: TrackId,
    clip: ClipId,
    edge: RippleEdge,
    delta: i64,
    snapshot: Option<Vec<Clip>>,
}

impl RippleTrimCmd {
    pub fn new(track: TrackId, clip: ClipId, edge: RippleEdge, delta: i64) -> Self {
        RippleTrimCmd { track, clip, edge, delta, snapshot: None }
    }
}

impl Command for RippleTrimCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        let track = tl.require_track_mut(self.track)?;
        let idx = track
            .clips
            .iter()
            .position(|c| c.id == self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        let cur = &track.clips[idx];
        let new_dur = checked_add_frame(cur.duration, self.delta, "ripple trim")?;
        if new_dur.as_i64() <= 0 {
            return Err(DomainError::OutOfBounds {
                msg: "ripple trim would make clip duration non-positive".into(),
            });
        }
        let new_src = match self.edge {
            RippleEdge::End => cur.source_in,
            RippleEdge::Start => {
                let src = checked_sub_frame(cur.source_in, self.delta, "ripple trim")?;
                if src.as_i64() < 0 {
                    return Err(DomainError::OutOfBounds {
                        msg: "ripple trim would make source_in negative".into(),
                    });
                }
                src
            }
        };
        let cut = checked_add_frame(cur.start, cur.duration.as_i64(), "ripple trim")?;
        let starts: Vec<Frame> = track.clips.iter().map(|c| c.start).collect();
        let mut next = track.clips.clone();
        next[idx].duration = new_dur;
        next[idx].source_in = new_src;
        for (i, c) in next.iter_mut().enumerate() {
            if i == idx || starts[i] < cut {
                continue;
            }
            c.start = checked_add_frame(c.start, self.delta, "ripple trim")?;
            if c.start.as_i64() < 0 {
                return Err(DomainError::OutOfBounds {
                    msg: "ripple trim would move clip before frame 0".into(),
                });
            }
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
        self.snapshot = Some(track.clips.clone());
        track.clips = next;
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let snap = self
            .snapshot
            .take()
            .ok_or(DomainError::InvalidTime { msg: "ripple trim undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        track.clips = snap;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "ripple trim"
    }
}

// === Slip trim (Issue #136) ===

/// Shifts `source_in` by `delta` frames without changing timeline position or
/// duration.
#[derive(Debug)]
pub struct SlipTrimCmd {
    track: TrackId,
    clip: ClipId,
    delta: i64,
    prev_source_in: Option<Frame>,
}

impl SlipTrimCmd {
    pub fn new(track: TrackId, clip: ClipId, delta: i64) -> Self {
        SlipTrimCmd { track, clip, delta, prev_source_in: None }
    }
}

impl Command for SlipTrimCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        let track = tl.require_track_mut(self.track)?;
        let clip =
            track.clip_mut(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        let new_src = checked_add_frame(clip.source_in, self.delta, "slip trim")?;
        if new_src.as_i64() < 0 {
            return Err(DomainError::OutOfBounds {
                msg: "slip trim would make source_in negative".into(),
            });
        }
        self.prev_source_in = Some(clip.source_in);
        clip.source_in = new_src;
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev_source_in
            .take()
            .ok_or(DomainError::InvalidTime { msg: "slip undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        let clip =
            track.clip_mut(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.source_in = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "slip trim"
    }
}

// === Slide trim (Issue #4) ===

/// Moves `clip` by `delta` while preserving its own `duration` and `source_in`,
/// adjusting adjacent touching clips (`prev`/`next`) so outer boundaries stay fixed.
#[derive(Debug)]
pub struct SlideTrimCmd {
    track: TrackId,
    clip: ClipId,
    delta: i64,
    snapshot: Option<Vec<Clip>>,
}

impl SlideTrimCmd {
    pub fn new(track: TrackId, clip: ClipId, delta: i64) -> Self {
        SlideTrimCmd { track, clip, delta, snapshot: None }
    }
}

impl Command for SlideTrimCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        let track = tl.require_track_mut(self.track)?;
        let idx = track
            .clips
            .iter()
            .position(|c| c.id == self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        let cur = &track.clips[idx];
        let new_start = checked_add_frame(cur.start, self.delta, "slide trim")?;
        if new_start.as_i64() < 0 {
            return Err(DomainError::OutOfBounds {
                msg: "slide trim would move clip before frame 0".into(),
            });
        }
        let new_end = checked_add_frame(new_start, cur.duration.as_i64(), "slide trim")?;
        let has_prev = idx > 0 && track.clips[idx - 1].end() == cur.start;
        let has_next = idx + 1 < track.clips.len() && track.clips[idx + 1].start == cur.end();
        let new_prev_dur = if has_prev {
            let d = checked_add_frame(track.clips[idx - 1].duration, self.delta, "slide trim")?;
            if d.as_i64() <= 0 {
                return Err(DomainError::OutOfBounds {
                    msg: "slide trim would make previous clip non-positive".into(),
                });
            }
            Some(d)
        } else {
            if idx > 0 && new_start < track.clips[idx - 1].end() {
                return Err(DomainError::Overlap {
                    clip: track.clips[idx - 1].name.clone(),
                    start: new_start,
                    end: new_end,
                });
            }
            None
        };
        let next_vals = if has_next {
            let next_clip = &track.clips[idx + 1];
            let new_next_start = checked_add_frame(next_clip.start, self.delta, "slide trim")?;
            let new_next_dur = checked_sub_frame(next_clip.duration, self.delta, "slide trim")?;
            let new_next_src = checked_add_frame(next_clip.source_in, self.delta, "slide trim")?;
            if new_next_dur.as_i64() <= 0 || new_next_src.as_i64() < 0 {
                return Err(DomainError::OutOfBounds {
                    msg: "slide trim exceeds adjacent next clip bounds".into(),
                });
            }
            Some((new_next_start, new_next_dur, new_next_src))
        } else {
            if idx + 1 < track.clips.len() && new_end > track.clips[idx + 1].start {
                return Err(DomainError::Overlap {
                    clip: track.clips[idx + 1].name.clone(),
                    start: new_start,
                    end: new_end,
                });
            }
            None
        };
        self.snapshot = Some(track.clips.clone());
        if let Some(d) = new_prev_dur {
            track.clips[idx - 1].duration = d;
        }
        track.clips[idx].start = new_start;
        if let Some((ns, nd, nsrc)) = next_vals {
            track.clips[idx + 1].start = ns;
            track.clips[idx + 1].duration = nd;
            track.clips[idx + 1].source_in = nsrc;
        }
        track.sort();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let snap = self
            .snapshot
            .take()
            .ok_or(DomainError::InvalidTime { msg: "slide undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        track.clips = snap;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "slide trim"
    }
}

// === Nudge clip (Issue #17) ===

/// Nudges a clip horizontally by `delta` frames, rejecting lock/bounds/overlap.
#[derive(Debug)]
pub struct NudgeClipCmd {
    track: TrackId,
    clip: ClipId,
    delta: i64,
    prev_start: Option<Frame>,
}

impl NudgeClipCmd {
    pub fn new(track: TrackId, clip: ClipId, delta: i64) -> Self {
        NudgeClipCmd { track, clip, delta, prev_start: None }
    }
}

impl Command for NudgeClipCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        let track = tl.require_track_mut(self.track)?;
        let cur = track.clip(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        let new_start = checked_add_frame(cur.start, self.delta, "nudge clip")?;
        if new_start.as_i64() < 0 {
            return Err(DomainError::OutOfBounds { msg: "nudge before frame 0".into() });
        }
        let dur = cur.duration;
        let _new_end = checked_add_frame(new_start, dur.as_i64(), "nudge clip")?;
        let cur_start = cur.start;
        track.check_free(new_start, dur, Some(self.clip))?;
        self.prev_start = Some(cur_start);
        track.clip_mut(self.clip).unwrap().start = new_start;
        track.sort();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev_start
            .take()
            .ok_or(DomainError::InvalidTime { msg: "nudge undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        track.clip_mut(self.clip).ok_or(DomainError::ClipNotFound { clip: self.clip })?.start =
            prev;
        track.sort();
        Ok(())
    }

    fn name(&self) -> &'static str {
        "nudge clip"
    }
}

// === Overwrite edit (Issue #137) ===

/// Places a clip onto `[start, start + duration)`, trimming/splitting/removing
/// any overlapping clips on the track. Exact undo via track clip snapshot.
#[derive(Debug)]
pub struct OverwriteClipCmd {
    track: TrackId,
    name: String,
    start: Frame,
    duration: Frame,
    source_in: Frame,
    new_id: Option<ClipId>,
    right_ids: Vec<ClipId>,
    snapshot: Option<Vec<Clip>>,
}

impl OverwriteClipCmd {
    pub fn new(track: TrackId, name: impl Into<String>, start: Frame, duration: Frame) -> Self {
        OverwriteClipCmd {
            track,
            name: name.into(),
            start,
            duration,
            source_in: Frame::ZERO,
            new_id: None,
            right_ids: Vec::new(),
            snapshot: None,
        }
    }

    pub fn with_source_in(mut self, source_in: Frame) -> Self {
        self.source_in = source_in;
        self
    }
}

impl Command for OverwriteClipCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        if self.start.as_i64() < 0 || self.duration.as_i64() <= 0 || self.source_in.as_i64() < 0 {
            return Err(DomainError::OutOfBounds {
                msg: "overwrite requires non-negative start/source_in and positive duration".into(),
            });
        }
        let end = checked_add_frame(self.start, self.duration.as_i64(), "overwrite clip")?;
        let mut split_count = 0usize;
        for clip in
            &tl.track(self.track).ok_or(DomainError::TrackNotFound { track: self.track })?.clips
        {
            if clip.overlaps(self.start, self.duration) && clip.end() > end {
                let offset = checked_sub_frame(end, clip.start.as_i64(), "overwrite clip")?;
                checked_add_frame(clip.source_in, offset.as_i64(), "overwrite clip")?;
                if clip.start < self.start {
                    split_count += 1;
                }
            }
        }
        let new_id = *self.new_id.get_or_insert_with(|| ClipId(tl.alloc_id()));
        while self.right_ids.len() < split_count {
            self.right_ids.push(ClipId(tl.alloc_id()));
        }
        let track = tl.require_track_mut(self.track)?;
        self.snapshot = Some(track.clips.clone());

        let mut next_clips = Vec::with_capacity(track.clips.len() + 2);
        let mut rid_idx = 0usize;
        for clip in track.clips.drain(..) {
            if !clip.overlaps(self.start, self.duration) {
                next_clips.push(clip);
                continue;
            }
            // Keep left tail if any
            if clip.start < self.start {
                let mut left = clip.clone();
                left.duration = self.start - clip.start;
                next_clips.push(left);
            }
            // Keep right tail if any
            if clip.end() > end {
                let offset = end - clip.start;
                let mut right = clip.clone();
                if clip.start < self.start {
                    right.id = self.right_ids[rid_idx];
                    rid_idx += 1;
                } else {
                    right.id = clip.id;
                }
                right.start = end;
                right.duration = clip.end() - end;
                right.source_in = clip.source_in + offset;
                next_clips.push(right);
            }
        }
        next_clips.push(Clip::new(
            new_id,
            self.name.clone(),
            self.start,
            self.duration,
            self.source_in,
        ));
        track.clips = next_clips;
        track.sort();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let snap = self
            .snapshot
            .take()
            .ok_or(DomainError::InvalidTime { msg: "overwrite undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        track.clips = snap;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "overwrite clip"
    }
}

// === Clip properties: reverse (#16), speed (#25), freeze frame (#15/#138) ===

#[derive(Debug)]
pub struct SetClipReverseCmd {
    track: TrackId,
    clip: ClipId,
    reversed: bool,
    prev: Option<bool>,
}

impl SetClipReverseCmd {
    pub fn new(track: TrackId, clip: ClipId, reversed: bool) -> Self {
        SetClipReverseCmd { track, clip, reversed, prev: None }
    }
}

impl Command for SetClipReverseCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.reversed);
        clip.reversed = self.reversed;
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "reverse undo without apply".into() })?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.reversed = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "set clip reverse"
    }
}

#[derive(Debug)]
pub struct SetClipSpeedCmd {
    track: TrackId,
    clip: ClipId,
    speed_milli: u32,
    prev: Option<u32>,
}

impl SetClipSpeedCmd {
    /// `speed_milli`: 1000 = 1.0x, valid range `100..=100_000` (0.1x..=100x).
    pub fn new(track: TrackId, clip: ClipId, speed_milli: u32) -> Self {
        SetClipSpeedCmd { track, clip, speed_milli, prev: None }
    }
}

impl Command for SetClipSpeedCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if !(MIN_SPEED_MILLI..=MAX_SPEED_MILLI).contains(&self.speed_milli) {
            return Err(DomainError::OutOfBounds {
                msg: format!(
                    "speed must be in {MIN_SPEED_MILLI}..={MAX_SPEED_MILLI} (0.1x..=100x)"
                ),
            });
        }
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.speed_milli);
        clip.speed_milli = self.speed_milli;
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "speed undo without apply".into() })?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.speed_milli = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "set clip speed"
    }
}

#[derive(Debug)]
pub struct SetFreezeFrameCmd {
    track: TrackId,
    clip: ClipId,
    freeze_frame: Option<Frame>,
    prev: Option<Option<Frame>>,
}

impl SetFreezeFrameCmd {
    pub fn new(track: TrackId, clip: ClipId, freeze_frame: Option<Frame>) -> Self {
        SetFreezeFrameCmd { track, clip, freeze_frame, prev: None }
    }
}

impl Command for SetFreezeFrameCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if let Some(f) = self.freeze_frame
            && f.as_i64() < 0
        {
            return Err(DomainError::OutOfBounds {
                msg: "freeze frame must be non-negative".into(),
            });
        }
        require_unlocked(tl, self.track)?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        self.prev = Some(clip.freeze_frame);
        clip.freeze_frame = self.freeze_frame;
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "freeze undo without apply".into() })?;
        let clip = tl
            .require_track_mut(self.track)?
            .clip_mut(self.clip)
            .ok_or(DomainError::ClipNotFound { clip: self.clip })?;
        clip.freeze_frame = prev;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "set freeze frame"
    }
}

// === Group / Ungroup clips (Issue #20) ===

#[derive(Debug)]
pub struct GroupClipsCmd {
    clips: Vec<(TrackId, ClipId)>,
    group_id: Option<u64>,
    prev: Option<Vec<(TrackId, ClipId, Option<u64>)>>,
}

impl GroupClipsCmd {
    pub fn new(clips: Vec<(TrackId, ClipId)>) -> Self {
        GroupClipsCmd { clips, group_id: None, prev: None }
    }
}

impl Command for GroupClipsCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        if self.clips.len() < 2 {
            return Err(DomainError::OutOfBounds { msg: "group requires at least 2 clips".into() });
        }
        let mut prev = Vec::with_capacity(self.clips.len());
        for &(tid, cid) in &self.clips {
            if prev.iter().any(|&(t, c, _)| t == tid && c == cid) {
                return Err(DomainError::OutOfBounds {
                    msg: "group cannot contain duplicate clips".into(),
                });
            }
            let t = tl.track(tid).ok_or(DomainError::TrackNotFound { track: tid })?;
            if t.locked {
                return Err(DomainError::TrackLocked { track: tid });
            }
            let c = t.clip(cid).ok_or(DomainError::ClipNotFound { clip: cid })?;
            prev.push((tid, cid, c.group_id));
        }
        let gid = *self.group_id.get_or_insert_with(|| tl.alloc_id());
        for &(tid, cid) in &self.clips {
            tl.require_track_mut(tid)?.clip_mut(cid).unwrap().group_id = Some(gid);
        }
        self.prev = Some(prev);
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let prev = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "group undo without apply".into() })?;
        for (tid, cid, gid) in prev {
            tl.require_track_mut(tid)?
                .clip_mut(cid)
                .ok_or(DomainError::ClipNotFound { clip: cid })?
                .group_id = gid;
        }
        Ok(())
    }

    fn name(&self) -> &'static str {
        "group clips"
    }
}

#[derive(Debug)]
pub struct UngroupClipsCmd {
    group_id: u64,
    prev: Option<Vec<(TrackId, ClipId)>>,
}

impl UngroupClipsCmd {
    pub fn new(group_id: u64) -> Self {
        UngroupClipsCmd { group_id, prev: None }
    }
}

impl Command for UngroupClipsCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let mut members = Vec::new();
        for track in &tl.tracks {
            for clip in &track.clips {
                if clip.group_id == Some(self.group_id) {
                    if track.locked {
                        return Err(DomainError::TrackLocked { track: track.id });
                    }
                    members.push((track.id, clip.id));
                }
            }
        }
        for &(tid, cid) in &members {
            tl.require_track_mut(tid)?.clip_mut(cid).unwrap().group_id = None;
        }
        self.prev = Some(members);
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let members = self
            .prev
            .take()
            .ok_or(DomainError::InvalidTime { msg: "ungroup undo without apply".into() })?;
        for (tid, cid) in members {
            tl.require_track_mut(tid)?
                .clip_mut(cid)
                .ok_or(DomainError::ClipNotFound { clip: cid })?
                .group_id = Some(self.group_id);
        }
        Ok(())
    }

    fn name(&self) -> &'static str {
        "ungroup clips"
    }
}

/// Insert edit: inserts a clip at `start` and pushes everything at or after
/// that point right by `duration`. A clip straddling the point is split.
#[derive(Debug)]
pub struct InsertEditCmd {
    track: TrackId,
    name: String,
    start: Frame,
    duration: Frame,
    source_in: Frame,
    new_id: Option<ClipId>,
    split_right_id: Option<ClipId>,
    snapshot: Option<Vec<Clip>>,
}

impl InsertEditCmd {
    pub fn new(track: TrackId, name: impl Into<String>, start: Frame, duration: Frame) -> Self {
        InsertEditCmd {
            track,
            name: name.into(),
            start,
            duration,
            source_in: Frame::ZERO,
            new_id: None,
            split_right_id: None,
            snapshot: None,
        }
    }

    pub fn with_source_in(mut self, source_in: Frame) -> Self {
        self.source_in = source_in;
        self
    }
}

impl Command for InsertEditCmd {
    fn apply(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        require_unlocked(tl, self.track)?;
        if self.start.as_i64() < 0 || self.duration.as_i64() <= 0 || self.source_in.as_i64() < 0 {
            return Err(DomainError::OutOfBounds {
                msg: "insert edit requires non-negative start/source_in and positive duration"
                    .into(),
            });
        }
        checked_add_frame(self.start, self.duration.as_i64(), "insert edit")?;
        let new_id = *self.new_id.get_or_insert_with(|| ClipId(tl.alloc_id()));
        let straddling = tl
            .track(self.track)
            .ok_or(DomainError::TrackNotFound { track: self.track })?
            .clips
            .iter()
            .any(|c| c.start < self.start && c.end() > self.start);
        let right_id = if straddling {
            Some(*self.split_right_id.get_or_insert_with(|| ClipId(tl.alloc_id())))
        } else {
            None
        };
        let track = tl.require_track_mut(self.track)?;
        self.snapshot = Some(track.clips.clone());
        if let Some(rid) = right_id {
            let mut next = Vec::with_capacity(track.clips.len() + 1);
            for clip in track.clips.drain(..) {
                if clip.start < self.start && clip.end() > self.start {
                    let mut left = clip.clone();
                    left.duration =
                        checked_sub_frame(self.start, clip.start.as_i64(), "insert edit")?;
                    let mut right = clip.clone();
                    right.id = rid;
                    right.start = self.start;
                    right.duration =
                        checked_sub_frame(clip.end(), self.start.as_i64(), "insert edit")?;
                    right.source_in =
                        checked_add_frame(clip.source_in, left.duration.as_i64(), "insert edit")?;
                    next.push(left);
                    next.push(right);
                } else {
                    next.push(clip);
                }
            }
            track.clips = next;
        }
        for clip in track.clips.iter_mut() {
            if clip.start >= self.start {
                clip.start = checked_add_frame(clip.start, self.duration.as_i64(), "insert edit")?;
            }
        }
        track.clips.push(Clip::new(
            new_id,
            self.name.clone(),
            self.start,
            self.duration,
            self.source_in,
        ));
        track.sort();
        Ok(())
    }

    fn undo(&mut self, tl: &mut Timeline) -> Result<(), DomainError> {
        let snapshot = self
            .snapshot
            .take()
            .ok_or(DomainError::InvalidTime { msg: "insert edit undo without apply".into() })?;
        let track = tl.require_track_mut(self.track)?;
        track.clips = snapshot;
        Ok(())
    }

    fn name(&self) -> &'static str {
        "Insert edit"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::History;
    use crate::commands::InsertClipCmd;
    use crate::model::TrackKind;
    use crate::time::Fps;

    fn setup_two_adjacent() -> (Timeline, History, TrackId, ClipId, ClipId) {
        let mut tl = Timeline::new(Fps::FPS_30);
        let v1 = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(v1, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(
            Box::new(InsertClipCmd::new(v1, "b", Frame(30), Frame(30)).with_source_in(Frame(10))),
            &mut tl,
        )
        .unwrap();
        let a = tl.track(v1).unwrap().clips[0].id;
        let b = tl.track(v1).unwrap().clips[1].id;
        (tl, h, v1, a, b)
    }

    fn setup_three_adjacent() -> (Timeline, History, TrackId, ClipId, ClipId, ClipId) {
        let mut tl = Timeline::new(Fps::FPS_30);
        let v1 = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(v1, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(
            Box::new(InsertClipCmd::new(v1, "b", Frame(30), Frame(30)).with_source_in(Frame(10))),
            &mut tl,
        )
        .unwrap();
        h.execute(Box::new(InsertClipCmd::new(v1, "c", Frame(60), Frame(30))), &mut tl).unwrap();
        let ids: Vec<ClipId> = tl.track(v1).unwrap().clips.iter().map(|c| c.id).collect();
        (tl, h, v1, ids[0], ids[1], ids[2])
    }

    #[test]
    fn roll_trim_preserves_span_and_undoes() {
        let (mut tl, mut h, v1, a, b) = setup_two_adjacent();
        h.execute(Box::new(RollTrimCmd::new(v1, a, b, 10)), &mut tl).unwrap();
        let t = tl.track(v1).unwrap();
        assert_eq!(t.clip(a).unwrap().duration, Frame(40));
        assert_eq!(t.clip(b).unwrap().start, Frame(40));
        assert_eq!(t.clip(b).unwrap().duration, Frame(20));
        assert_eq!(t.clip(b).unwrap().source_in, Frame(20));
        assert_eq!(tl.validate(), Ok(()));

        h.undo(&mut tl).unwrap().unwrap();
        let t = tl.track(v1).unwrap();
        assert_eq!(t.clip(a).unwrap().duration, Frame(30));
        assert_eq!(t.clip(b).unwrap().start, Frame(30));
        assert_eq!(t.clip(b).unwrap().source_in, Frame(10));
    }

    #[test]
    fn roll_trim_rejects_negative_source_in() {
        let (mut tl, mut h, v1, a, b) = setup_two_adjacent();
        assert!(h.execute(Box::new(RollTrimCmd::new(v1, a, b, -15)), &mut tl).is_err());
    }

    #[test]
    fn ripple_trim_end_ripples_later_clips_and_undoes() {
        let (mut tl, mut h, v1, _a, b, c) = setup_three_adjacent();

        // Shorten b by 10: b keeps its start and c closes the gap.
        h.execute(Box::new(RippleTrimCmd::new(v1, b, RippleEdge::End, -10)), &mut tl).unwrap();
        let t = tl.track(v1).unwrap();
        assert_eq!((t.clip(b).unwrap().start, t.clip(b).unwrap().duration), (Frame(30), Frame(20)));
        assert_eq!(t.clip(c).unwrap().start, Frame(50));
        assert_eq!(tl.validate(), Ok(()));

        // Exact undo restores every shifted start.
        h.undo(&mut tl).unwrap().unwrap();
        let t = tl.track(v1).unwrap();
        assert_eq!(t.clip(b).unwrap().duration, Frame(30));
        assert_eq!(t.clip(c).unwrap().start, Frame(60));

        // Extend b by 5: c is pushed right by 5.
        h.execute(Box::new(RippleTrimCmd::new(v1, b, RippleEdge::End, 5)), &mut tl).unwrap();
        let t = tl.track(v1).unwrap();
        assert_eq!(t.clip(b).unwrap().duration, Frame(35));
        assert_eq!(t.clip(c).unwrap().start, Frame(65));
        assert_eq!(tl.validate(), Ok(()));
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(c).unwrap().start, Frame(60));
    }

    #[test]
    fn ripple_trim_start_ripples_later_clips_and_undoes() {
        let (mut tl, mut h, v1, _a, b, c) = setup_three_adjacent();

        // Trim 10 frames off b's head: in point advances, c follows left.
        h.execute(Box::new(RippleTrimCmd::new(v1, b, RippleEdge::Start, -10)), &mut tl).unwrap();
        let t = tl.track(v1).unwrap();
        assert_eq!((t.clip(b).unwrap().start, t.clip(b).unwrap().duration), (Frame(30), Frame(20)));
        assert_eq!(t.clip(b).unwrap().source_in, Frame(20));
        assert_eq!(t.clip(c).unwrap().start, Frame(50));
        assert_eq!(tl.validate(), Ok(()));

        // Exact undo restores duration, source_in and every shifted start.
        h.undo(&mut tl).unwrap().unwrap();
        let t = tl.track(v1).unwrap();
        assert_eq!(t.clip(b).unwrap().duration, Frame(30));
        assert_eq!(t.clip(b).unwrap().source_in, Frame(10));
        assert_eq!(t.clip(c).unwrap().start, Frame(60));

        // Extending the head consumes earlier source frames and pulls c right.
        h.execute(Box::new(RippleTrimCmd::new(v1, b, RippleEdge::Start, 10)), &mut tl).unwrap();
        let t = tl.track(v1).unwrap();
        assert_eq!(t.clip(b).unwrap().duration, Frame(40));
        assert_eq!(t.clip(b).unwrap().source_in, Frame(0));
        assert_eq!(t.clip(c).unwrap().start, Frame(70));
        assert_eq!(tl.validate(), Ok(()));
    }

    #[test]
    fn ripple_trim_rejects_locked_track() {
        let (mut tl, mut h, v1, _a, b, _c) = setup_three_adjacent();
        tl.track_mut(v1).unwrap().locked = true;
        assert_eq!(
            h.execute(Box::new(RippleTrimCmd::new(v1, b, RippleEdge::End, -5)), &mut tl),
            Err(DomainError::TrackLocked { track: v1 })
        );
        assert_eq!(
            h.execute(Box::new(RippleTrimCmd::new(v1, b, RippleEdge::Start, -5)), &mut tl),
            Err(DomainError::TrackLocked { track: v1 })
        );
    }

    #[test]
    fn ripple_trim_rejects_invalid_bounds() {
        let (mut tl, mut h, v1, _a, b, _c) = setup_three_adjacent();

        // Duration must stay positive.
        assert!(matches!(
            h.execute(Box::new(RippleTrimCmd::new(v1, b, RippleEdge::End, -30)), &mut tl),
            Err(DomainError::OutOfBounds { .. })
        ));
        // Extending the head past the available source rejects.
        assert!(matches!(
            h.execute(Box::new(RippleTrimCmd::new(v1, b, RippleEdge::Start, 11)), &mut tl),
            Err(DomainError::OutOfBounds { .. })
        ));
        // Unknown clip.
        assert!(matches!(
            h.execute(Box::new(RippleTrimCmd::new(v1, ClipId(9999), RippleEdge::End, 5)), &mut tl),
            Err(DomainError::ClipNotFound { .. })
        ));
    }

    #[test]
    fn ripple_trim_rejects_overlapping_track() {
        let mut tl = Timeline::new(Fps::FPS_30);
        let v1 = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(v1, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(v1, "b", Frame(30), Frame(30))), &mut tl).unwrap();
        let b = tl.track(v1).unwrap().clips[1].id;

        // Corrupt the track with a clip that overlaps `a`; the command must
        // refuse to leave an overlapping layout behind.
        let intruder_id = ClipId(tl.alloc_id());
        let track = tl.track_mut(v1).unwrap();
        let mut intruder = track.clips[0].clone();
        intruder.id = intruder_id;
        intruder.name = "intruder".into();
        intruder.start = Frame(20);
        intruder.duration = Frame(5);
        track.clips.push(intruder);
        track.sort();

        assert!(matches!(
            h.execute(Box::new(RippleTrimCmd::new(v1, b, RippleEdge::End, 5)), &mut tl),
            Err(DomainError::Overlap { .. })
        ));
    }

    #[test]
    fn slip_trim_keeps_position_and_undoes() {
        let (mut tl, mut h, v1, _a, b) = setup_two_adjacent();
        h.execute(Box::new(SlipTrimCmd::new(v1, b, 5)), &mut tl).unwrap();
        let clip = tl.track(v1).unwrap().clip(b).unwrap();
        assert_eq!(clip.start, Frame(30));
        assert_eq!(clip.duration, Frame(30));
        assert_eq!(clip.source_in, Frame(15));
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(b).unwrap().source_in, Frame(10));
        assert!(h.execute(Box::new(SlipTrimCmd::new(v1, b, -20)), &mut tl).is_err());
    }

    #[test]
    fn slide_trim_adjusts_neighbors_and_undoes() {
        let (mut tl, mut h, v1, a, b) = setup_two_adjacent();
        h.execute(Box::new(InsertClipCmd::new(v1, "c", Frame(60), Frame(30))), &mut tl).unwrap();
        let c = tl.track(v1).unwrap().clips[2].id;
        h.execute(Box::new(SlideTrimCmd::new(v1, b, 5)), &mut tl).unwrap();
        let t = tl.track(v1).unwrap();
        assert_eq!(t.clip(a).unwrap().duration, Frame(35));
        assert_eq!(t.clip(b).unwrap().start, Frame(35));
        assert_eq!(t.clip(b).unwrap().duration, Frame(30));
        assert_eq!(t.clip(c).unwrap().start, Frame(65));
        assert_eq!(t.clip(c).unwrap().duration, Frame(25));
        assert_eq!(tl.validate(), Ok(()));
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(b).unwrap().start, Frame(30));
    }

    #[test]
    fn overwrite_splits_middle_and_undoes() {
        let mut tl = Timeline::new(Fps::FPS_30);
        let v1 = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(v1, "base", Frame(0), Frame(100))), &mut tl).unwrap();
        h.execute(Box::new(OverwriteClipCmd::new(v1, "cut", Frame(20), Frame(30))), &mut tl)
            .unwrap();
        let t = tl.track(v1).unwrap();
        assert_eq!(t.clips.len(), 3);
        assert_eq!(t.clips[0].end(), Frame(20));
        assert_eq!(t.clips[1].name, "cut");
        assert_eq!(t.clips[2].start, Frame(50));
        assert_eq!(t.clips[2].source_in, Frame(50));
        assert_eq!(tl.validate(), Ok(()));
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clips.len(), 1);
    }

    #[test]
    fn nudge_speed_reverse_freeze_and_group() {
        let (mut tl, mut h, v1, a, b) = setup_two_adjacent();
        h.execute(Box::new(NudgeClipCmd::new(v1, b, 5)), &mut tl).unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(b).unwrap().start, Frame(35));

        assert!(h.execute(Box::new(SetClipSpeedCmd::new(v1, a, 50)), &mut tl).is_err());
        assert!(h.execute(Box::new(SetClipSpeedCmd::new(v1, a, 200_000)), &mut tl).is_err());
        h.execute(Box::new(SetClipSpeedCmd::new(v1, a, 2000)), &mut tl).unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(a).unwrap().speed_milli, 2000);

        h.execute(Box::new(SetClipReverseCmd::new(v1, a, true)), &mut tl).unwrap();
        assert!(tl.track(v1).unwrap().clip(a).unwrap().reversed);

        h.execute(Box::new(SetFreezeFrameCmd::new(v1, a, Some(Frame(12)))), &mut tl).unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(a).unwrap().freeze_frame, Some(Frame(12)));

        h.execute(Box::new(GroupClipsCmd::new(vec![(v1, a), (v1, b)])), &mut tl).unwrap();
        let gid = tl.track(v1).unwrap().clip(a).unwrap().group_id.unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(b).unwrap().group_id, Some(gid));

        h.execute(Box::new(UngroupClipsCmd::new(gid)), &mut tl).unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(a).unwrap().group_id, None);
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(a).unwrap().group_id, Some(gid));
        h.redo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(a).unwrap().group_id, None);
    }

    #[test]
    fn roll_trim_redo_and_validation_errors() {
        let (mut tl, mut h, v1, a, b) = setup_two_adjacent();
        h.execute(Box::new(RollTrimCmd::new(v1, a, b, -5)), &mut tl).unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(a).unwrap().duration, Frame(25));
        assert_eq!(tl.track(v1).unwrap().clip(b).unwrap().source_in, Frame(5));
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(a).unwrap().duration, Frame(30));
        h.redo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(a).unwrap().duration, Frame(25));

        assert!(matches!(
            h.execute(Box::new(RollTrimCmd::new(v1, a, b, 35)), &mut tl),
            Err(DomainError::OutOfBounds { .. })
        ));

        // Non-adjacent clips rejected.
        h.execute(Box::new(InsertClipCmd::new(v1, "c", Frame(70), Frame(20))), &mut tl).unwrap();
        let c = tl.track(v1).unwrap().clips[2].id;
        assert!(matches!(
            h.execute(Box::new(RollTrimCmd::new(v1, b, c, 2)), &mut tl),
            Err(DomainError::InvalidTime { .. })
        ));

        tl.track_mut(v1).unwrap().locked = true;
        assert_eq!(
            h.execute(Box::new(RollTrimCmd::new(v1, a, b, 2)), &mut tl),
            Err(DomainError::TrackLocked { track: v1 })
        );
    }

    #[test]
    fn slip_and_slide_redo_and_validation_errors() {
        let (mut tl, mut h, v1, _a, b) = setup_two_adjacent();
        h.execute(Box::new(SlipTrimCmd::new(v1, b, 5)), &mut tl).unwrap();
        h.undo(&mut tl).unwrap().unwrap();
        h.redo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(b).unwrap().source_in, Frame(15));

        // Slide with gap: overlap and frame-0 bounds checks.
        h.execute(Box::new(InsertClipCmd::new(v1, "c", Frame(70), Frame(20))), &mut tl).unwrap();
        let c = tl.track(v1).unwrap().clips[2].id;
        assert!(matches!(
            h.execute(Box::new(SlideTrimCmd::new(v1, c, -15)), &mut tl),
            Err(DomainError::Overlap { .. })
        ));
        assert!(matches!(
            h.execute(Box::new(SlideTrimCmd::new(v1, b, -35)), &mut tl),
            Err(DomainError::OutOfBounds { .. })
        ));
        // Valid slide across gap + undo + redo.
        h.execute(Box::new(SlideTrimCmd::new(v1, c, 5)), &mut tl).unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(c).unwrap().start, Frame(75));
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(c).unwrap().start, Frame(70));
        h.redo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(c).unwrap().start, Frame(75));

        tl.track_mut(v1).unwrap().locked = true;
        assert_eq!(
            h.execute(Box::new(SlipTrimCmd::new(v1, b, 1)), &mut tl),
            Err(DomainError::TrackLocked { track: v1 })
        );
        assert_eq!(
            h.execute(Box::new(SlideTrimCmd::new(v1, c, 1)), &mut tl),
            Err(DomainError::TrackLocked { track: v1 })
        );
    }

    #[test]
    fn nudge_overwrite_and_properties_undo_redo_and_errors() {
        let (mut tl, mut h, v1, a, b) = setup_two_adjacent();

        // Nudge: overlap, negative start, undo/redo, locked.
        assert!(matches!(
            h.execute(Box::new(NudgeClipCmd::new(v1, b, -5)), &mut tl),
            Err(DomainError::Overlap { .. })
        ));
        assert!(matches!(
            h.execute(Box::new(NudgeClipCmd::new(v1, a, -1)), &mut tl),
            Err(DomainError::OutOfBounds { .. })
        ));
        h.execute(Box::new(NudgeClipCmd::new(v1, b, 10)), &mut tl).unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(b).unwrap().start, Frame(40));
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(b).unwrap().start, Frame(30));
        h.redo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(b).unwrap().start, Frame(40));

        // Reverse, speed (including boundary values), freeze frame (including negative & clear).
        h.execute(Box::new(SetClipReverseCmd::new(v1, a, true)), &mut tl).unwrap();
        h.undo(&mut tl).unwrap().unwrap();
        assert!(!tl.track(v1).unwrap().clip(a).unwrap().reversed);
        h.redo(&mut tl).unwrap().unwrap();
        assert!(tl.track(v1).unwrap().clip(a).unwrap().reversed);

        h.execute(Box::new(SetClipSpeedCmd::new(v1, a, MIN_SPEED_MILLI)), &mut tl).unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(a).unwrap().speed_milli, MIN_SPEED_MILLI);
        h.execute(Box::new(SetClipSpeedCmd::new(v1, a, MAX_SPEED_MILLI)), &mut tl).unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(a).unwrap().speed_milli, MAX_SPEED_MILLI);
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(a).unwrap().speed_milli, MIN_SPEED_MILLI);
        h.redo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(a).unwrap().speed_milli, MAX_SPEED_MILLI);

        assert!(matches!(
            h.execute(Box::new(SetFreezeFrameCmd::new(v1, a, Some(Frame(-1)))), &mut tl),
            Err(DomainError::OutOfBounds { .. })
        ));
        h.execute(Box::new(SetFreezeFrameCmd::new(v1, a, Some(Frame(7)))), &mut tl).unwrap();
        h.execute(Box::new(SetFreezeFrameCmd::new(v1, a, None)), &mut tl).unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(a).unwrap().freeze_frame, None);
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(a).unwrap().freeze_frame, Some(Frame(7)));
        h.redo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(a).unwrap().freeze_frame, None);

        tl.track_mut(v1).unwrap().locked = true;
        assert_eq!(
            h.execute(Box::new(NudgeClipCmd::new(v1, b, 1)), &mut tl),
            Err(DomainError::TrackLocked { track: v1 })
        );
        assert_eq!(
            h.execute(Box::new(SetClipReverseCmd::new(v1, a, false)), &mut tl),
            Err(DomainError::TrackLocked { track: v1 })
        );
        assert_eq!(
            h.execute(Box::new(SetClipSpeedCmd::new(v1, a, 1000)), &mut tl),
            Err(DomainError::TrackLocked { track: v1 })
        );
        assert_eq!(
            h.execute(Box::new(SetFreezeFrameCmd::new(v1, a, Some(Frame(1)))), &mut tl),
            Err(DomainError::TrackLocked { track: v1 })
        );
    }

    #[test]
    fn overwrite_multi_clip_undo_redo_and_errors() {
        let mut tl = Timeline::new(Fps::FPS_30);
        let v1 = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(v1, "c1", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(v1, "c2", Frame(30), Frame(20))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(v1, "c3", Frame(50), Frame(40))), &mut tl).unwrap();

        assert!(matches!(
            h.execute(Box::new(OverwriteClipCmd::new(v1, "bad", Frame(-1), Frame(10))), &mut tl),
            Err(DomainError::OutOfBounds { .. })
        ));
        assert!(matches!(
            h.execute(Box::new(OverwriteClipCmd::new(v1, "bad", Frame(0), Frame(0))), &mut tl),
            Err(DomainError::OutOfBounds { .. })
        ));

        // Overwrite [20, 60) trims c1 -> [0, 20), deletes c2, trims c3 -> [60, 90).
        h.execute(Box::new(OverwriteClipCmd::new(v1, "over", Frame(20), Frame(40))), &mut tl)
            .unwrap();
        let t = tl.track(v1).unwrap();
        assert_eq!(t.clips.len(), 3);
        assert_eq!((t.clips[0].name.as_str(), t.clips[0].duration), ("c1", Frame(20)));
        assert_eq!(
            (t.clips[1].name.as_str(), t.clips[1].start, t.clips[1].duration),
            ("over", Frame(20), Frame(40))
        );
        assert_eq!(
            (t.clips[2].name.as_str(), t.clips[2].start, t.clips[2].duration),
            ("c3", Frame(60), Frame(30))
        );
        assert_eq!(tl.validate(), Ok(()));

        h.undo(&mut tl).unwrap().unwrap();
        let t = tl.track(v1).unwrap();
        assert_eq!(t.clips.len(), 3);
        assert_eq!(
            (t.clips[0].name.as_str(), t.clips[1].name.as_str(), t.clips[2].name.as_str()),
            ("c1", "c2", "c3")
        );
        h.redo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clips[1].name, "over");

        tl.track_mut(v1).unwrap().locked = true;
        assert_eq!(
            h.execute(Box::new(OverwriteClipCmd::new(v1, "x", Frame(0), Frame(10))), &mut tl),
            Err(DomainError::TrackLocked { track: v1 })
        );
    }

    #[test]
    fn group_and_ungroup_validation_and_atomic_cross_track() {
        let mut tl = Timeline::new(Fps::FPS_30);
        let v1 = tl.add_track(TrackKind::Video, "V1");
        let a1 = tl.add_track(TrackKind::Audio, "A1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(v1, "v", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(a1, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        let v = tl.track(v1).unwrap().clips[0].id;
        let a = tl.track(a1).unwrap().clips[0].id;

        // Under-2 and duplicate clip rejections.
        assert!(matches!(
            h.execute(Box::new(GroupClipsCmd::new(vec![(v1, v)])), &mut tl),
            Err(DomainError::OutOfBounds { .. })
        ));
        assert!(matches!(
            h.execute(Box::new(GroupClipsCmd::new(vec![(v1, v), (v1, v)])), &mut tl),
            Err(DomainError::OutOfBounds { .. })
        ));

        // Cross-track locked group fails atomically.
        tl.track_mut(a1).unwrap().locked = true;
        assert_eq!(
            h.execute(Box::new(GroupClipsCmd::new(vec![(v1, v), (a1, a)])), &mut tl),
            Err(DomainError::TrackLocked { track: a1 })
        );
        assert_eq!(tl.track(v1).unwrap().clip(v).unwrap().group_id, None);
        tl.track_mut(a1).unwrap().locked = false;

        // Cross-track group + undo + redo.
        h.execute(Box::new(GroupClipsCmd::new(vec![(v1, v), (a1, a)])), &mut tl).unwrap();
        let gid = tl.track(v1).unwrap().clip(v).unwrap().group_id.unwrap();
        assert_eq!(tl.track(a1).unwrap().clip(a).unwrap().group_id, Some(gid));
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.track(v1).unwrap().clip(v).unwrap().group_id, None);
        assert_eq!(tl.track(a1).unwrap().clip(a).unwrap().group_id, None);
        h.redo(&mut tl).unwrap().unwrap();
        let gid2 = tl.track(v1).unwrap().clip(v).unwrap().group_id.unwrap();
        assert_eq!(gid2, gid);
        assert_eq!(tl.track(a1).unwrap().clip(a).unwrap().group_id, Some(gid2));

        // Cross-track locked ungroup fails atomically without clearing unlocked track.
        tl.track_mut(a1).unwrap().locked = true;
        assert_eq!(
            h.execute(Box::new(UngroupClipsCmd::new(gid2)), &mut tl),
            Err(DomainError::TrackLocked { track: a1 })
        );
        assert_eq!(tl.track(v1).unwrap().clip(v).unwrap().group_id, Some(gid2));
        assert_eq!(tl.track(a1).unwrap().clip(a).unwrap().group_id, Some(gid2));
    }

    #[test]
    fn overwrite_redo_reuses_ids_for_downstream_commands() {
        let mut tl = Timeline::new(Fps::FPS_30);
        let v1 = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(v1, "base", Frame(0), Frame(100))), &mut tl).unwrap();
        let pre_overwrite = tl.clone();

        h.execute(Box::new(OverwriteClipCmd::new(v1, "over", Frame(20), Frame(30))), &mut tl)
            .unwrap();
        let t = tl.track(v1).unwrap();
        assert_eq!(t.clips.len(), 3);
        let over_id = t.clips[1].id;
        let right_id = t.clips[2].id;

        h.execute(Box::new(SetClipSpeedCmd::new(v1, over_id, 2000)), &mut tl).unwrap();
        let post_apply = tl.clone();

        h.undo(&mut tl).unwrap().unwrap();
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.tracks, pre_overwrite.tracks);

        h.redo(&mut tl).unwrap().unwrap();
        h.redo(&mut tl).unwrap().unwrap();
        assert_eq!(tl, post_apply);
        assert_eq!(tl.track(v1).unwrap().clips[1].id, over_id);
        assert_eq!(tl.track(v1).unwrap().clips[2].id, right_id);
        assert_eq!(tl.track(v1).unwrap().clip(over_id).unwrap().speed_milli, 2000);
        assert_eq!(tl.validate(), Ok(()));
    }

    #[test]
    fn group_ungroup_redo_reuses_group_id() {
        let mut tl = Timeline::new(Fps::FPS_30);
        let v1 = tl.add_track(TrackKind::Video, "V1");
        let a1 = tl.add_track(TrackKind::Audio, "A1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(v1, "v", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(a1, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        let v = tl.track(v1).unwrap().clips[0].id;
        let a = tl.track(a1).unwrap().clips[0].id;
        let pre_group = tl.clone();

        h.execute(Box::new(GroupClipsCmd::new(vec![(v1, v), (a1, a)])), &mut tl).unwrap();
        let gid = tl.track(v1).unwrap().clip(v).unwrap().group_id.unwrap();
        let post_group = tl.clone();

        h.execute(Box::new(UngroupClipsCmd::new(gid)), &mut tl).unwrap();
        let post_ungroup = tl.clone();
        assert_eq!(tl.track(v1).unwrap().clip(v).unwrap().group_id, None);

        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl, post_group);
        h.undo(&mut tl).unwrap().unwrap();
        assert_eq!(tl.tracks, pre_group.tracks);

        h.redo(&mut tl).unwrap().unwrap();
        assert_eq!(tl, post_group);
        assert_eq!(tl.track(v1).unwrap().clip(v).unwrap().group_id, Some(gid));
        assert_eq!(tl.track(a1).unwrap().clip(a).unwrap().group_id, Some(gid));

        h.redo(&mut tl).unwrap().unwrap();
        assert_eq!(tl, post_ungroup);
        assert_eq!(tl.track(v1).unwrap().clip(v).unwrap().group_id, None);
        assert_eq!(tl.track(a1).unwrap().clip(a).unwrap().group_id, None);
    }

    #[test]
    fn extreme_frame_deltas_return_out_of_bounds_without_panic() {
        let (mut tl, mut h, v1, a, b) = setup_two_adjacent();
        h.execute(Box::new(InsertClipCmd::new(v1, "c", Frame(70), Frame(20))), &mut tl).unwrap();
        let c = tl.track(v1).unwrap().clips[2].id;
        let snapshot = tl.clone();

        for delta in [i64::MAX, i64::MIN] {
            assert!(matches!(
                h.execute(Box::new(RollTrimCmd::new(v1, a, b, delta)), &mut tl),
                Err(DomainError::OutOfBounds { .. })
            ));
            assert!(matches!(
                h.execute(Box::new(SlipTrimCmd::new(v1, b, delta)), &mut tl),
                Err(DomainError::OutOfBounds { .. })
            ));
            assert!(matches!(
                h.execute(Box::new(SlideTrimCmd::new(v1, a, delta)), &mut tl),
                Err(DomainError::OutOfBounds { .. })
            ));
            assert!(matches!(
                h.execute(Box::new(SlideTrimCmd::new(v1, b, delta)), &mut tl),
                Err(DomainError::OutOfBounds { .. })
            ));
            assert!(matches!(
                h.execute(Box::new(SlideTrimCmd::new(v1, c, delta)), &mut tl),
                Err(DomainError::OutOfBounds { .. })
            ));
            assert!(matches!(
                h.execute(Box::new(NudgeClipCmd::new(v1, a, delta)), &mut tl),
                Err(DomainError::OutOfBounds { .. })
            ));
            assert!(matches!(
                h.execute(Box::new(NudgeClipCmd::new(v1, b, delta)), &mut tl),
                Err(DomainError::OutOfBounds { .. })
            ));
            assert!(matches!(
                h.execute(Box::new(RippleTrimCmd::new(v1, b, RippleEdge::End, delta)), &mut tl),
                Err(DomainError::OutOfBounds { .. })
            ));
            assert!(matches!(
                h.execute(Box::new(RippleTrimCmd::new(v1, b, RippleEdge::Start, delta)), &mut tl),
                Err(DomainError::OutOfBounds { .. })
            ));
        }

        assert!(matches!(
            h.execute(
                Box::new(OverwriteClipCmd::new(v1, "ov", Frame(i64::MAX - 5), Frame(10))),
                &mut tl
            ),
            Err(DomainError::OutOfBounds { .. })
        ));
        assert!(matches!(
            h.execute(
                Box::new(OverwriteClipCmd::new(v1, "ov", Frame(1), Frame(i64::MAX))),
                &mut tl
            ),
            Err(DomainError::OutOfBounds { .. })
        ));
        assert_eq!(tl, snapshot);
    }
    #[test]
    fn insert_edit_shifts_later_clips_and_undoes() {
        let mut tl = Timeline::new(Fps::FPS_30);
        let track = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(30), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertEditCmd::new(track, "new", Frame(10), Frame(20))), &mut tl)
            .unwrap();
        let starts: Vec<i64> =
            tl.track(track).unwrap().clips.iter().map(|c| c.start.as_i64()).collect();
        // a splits at 10: left [0,10), tail [10,30) shifted to [30,50); b shifted 30->50;
        // the new clip sits at [10,30).
        assert_eq!(starts, vec![0, 10, 30, 50]);
        h.undo(&mut tl).unwrap().unwrap();
        let starts: Vec<i64> =
            tl.track(track).unwrap().clips.iter().map(|c| c.start.as_i64()).collect();
        assert_eq!(starts, vec![0, 30]);
    }

    #[test]
    fn insert_edit_rejects_locked_track() {
        let mut tl = Timeline::new(Fps::FPS_30);
        let track = tl.add_track(TrackKind::Video, "V1");
        tl.track_mut(track).unwrap().locked = true;
        let mut h = History::new();
        let err = h
            .execute(Box::new(InsertEditCmd::new(track, "x", Frame(0), Frame(10))), &mut tl)
            .unwrap_err();
        assert!(matches!(err, DomainError::TrackLocked { .. }));
    }
}
