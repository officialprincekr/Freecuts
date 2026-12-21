//! Deterministic, pure-Rust local AI analysis ops (#127–#132).
//! All timeline output positions use integer `Frame` counts.

use crate::error::AiError;
use crate::job::{CancelToken, Progress, ProgressFn};
use freecuts_core::CaptionCue;
use freecuts_core::Frame;
use serde::{Deserialize, Serialize};

/// Scored highlight interval extracted from a long recording (#132).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Highlight {
    pub start: Frame,
    pub end: Frame,
    pub score: i64,
}

/// Picks up to `top_k` non-overlapping windows of `window_frames` with highest
/// summed energy. Deterministic ordering by score desc, then start asc.
pub fn extract_highlights(
    frame_energy: &[u32],
    window_frames: usize,
    top_k: usize,
    cancel: &CancelToken,
    mut on_progress: Option<ProgressFn<'_>>,
) -> Result<Vec<Highlight>, AiError> {
    cancel.check("extract_highlights")?;
    if window_frames == 0 {
        return Err(AiError::InvalidInput { msg: "window_frames must be > 0".into() });
    }
    if top_k == 0 || frame_energy.len() < window_frames {
        return Ok(Vec::new());
    }
    let count = frame_energy.len() - window_frames + 1;
    let mut sum: i64 = frame_energy[..window_frames].iter().map(|&v| v as i64).sum();
    let mut candidates = Vec::with_capacity(count);
    for i in 0..count {
        cancel.check("extract_highlights")?;
        if i > 0 {
            sum = sum - frame_energy[i - 1] as i64 + frame_energy[i + window_frames - 1] as i64;
        }
        candidates.push(Highlight {
            start: Frame(i as i64),
            end: Frame((i + window_frames) as i64),
            score: sum,
        });
        if let Some(cb) = on_progress.as_deref_mut()
            && (i + 1 == count || i % 64 == 0)
        {
            cb(&Progress::new("extract_highlights", i + 1, count));
        }
    }
    candidates.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.start.cmp(&b.start)));
    let mut chosen: Vec<Highlight> = Vec::with_capacity(top_k);
    for h in candidates {
        if chosen.len() >= top_k {
            break;
        }
        if chosen.iter().all(|c| c.end <= h.start || h.end <= c.start) {
            chosen.push(h);
        }
    }
    chosen.sort_by_key(|h| h.start);
    Ok(chosen)
}

/// Detects beat frames using positive energy onset spikes above `threshold`
/// with a minimum spacing of `min_gap_frames` (#131).
pub fn detect_beats(
    frame_energy: &[u32],
    threshold: u32,
    min_gap_frames: usize,
    cancel: &CancelToken,
    mut on_progress: Option<ProgressFn<'_>>,
) -> Result<Vec<Frame>, AiError> {
    cancel.check("detect_beats")?;
    let mut beats = Vec::new();
    let mut last_beat: Option<usize> = None;
    let total = frame_energy.len();
    for i in 1..total {
        cancel.check("detect_beats")?;
        let delta = frame_energy[i].saturating_sub(frame_energy[i - 1]);
        let spaced = last_beat.is_none_or(|prev| i - prev >= min_gap_frames);
        if delta >= threshold && spaced {
            beats.push(Frame(i as i64));
            last_beat = Some(i);
        }
        if let Some(cb) = on_progress.as_deref_mut()
            && (i + 1 == total || i % 64 == 0)
        {
            cb(&Progress::new("detect_beats", i + 1, total));
        }
    }
    Ok(beats)
}

/// Per-channel RGB summary statistics for auto color matching (#130).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorStats {
    pub mean: [f32; 3],
    pub std_dev: [f32; 3],
}

/// Affine per-channel match transform: `out = (in - src_mean) * gain + offset`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorMatchParams {
    pub gain: [f32; 3],
    pub offset: [f32; 3],
}

/// Computes deterministic per-channel gain/offset to match `source` to `reference`.
pub fn compute_color_match(
    source: ColorStats,
    reference: ColorStats,
) -> Result<ColorMatchParams, AiError> {
    let mut gain = [1.0f32; 3];
    let mut offset = [0.0f32; 3];
    for c in 0..3 {
        if !source.mean[c].is_finite()
            || !reference.mean[c].is_finite()
            || !source.std_dev[c].is_finite()
            || !reference.std_dev[c].is_finite()
            || source.std_dev[c] < 0.0
            || reference.std_dev[c] < 0.0
        {
            return Err(AiError::InvalidInput {
                msg: "color stats must be finite with non-negative std_dev".into(),
            });
        }
        let g = if source.std_dev[c] > 1e-6 {
            (reference.std_dev[c] / source.std_dev[c]).clamp(0.1, 10.0)
        } else {
            1.0
        };
        gain[c] = g;
        offset[c] = reference.mean[c] - source.mean[c] * g;
    }
    Ok(ColorMatchParams { gain, offset })
}

/// Detects silent frame intervals `[start, end)` where energy < `threshold`
/// for at least `min_silence_frames` consecutive frames (#129).
pub fn detect_silence(
    frame_energy: &[u32],
    threshold: u32,
    min_silence_frames: usize,
    cancel: &CancelToken,
    mut on_progress: Option<ProgressFn<'_>>,
) -> Result<Vec<(Frame, Frame)>, AiError> {
    cancel.check("detect_silence")?;
    if min_silence_frames == 0 {
        return Err(AiError::InvalidInput { msg: "min_silence_frames must be > 0".into() });
    }
    let mut ranges = Vec::new();
    let mut run_start: Option<usize> = None;
    let total = frame_energy.len();
    for (i, &energy) in frame_energy.iter().enumerate() {
        cancel.check("detect_silence")?;
        if energy < threshold {
            run_start.get_or_insert(i);
        } else if let Some(s) = run_start.take()
            && i - s >= min_silence_frames
        {
            ranges.push((Frame(s as i64), Frame(i as i64)));
        }
        if let Some(cb) = on_progress.as_deref_mut()
            && (i + 1 == total || i % 64 == 0)
        {
            cb(&Progress::new("detect_silence", i + 1, total));
        }
    }
    if let Some(s) = run_start
        && total - s >= min_silence_frames
    {
        ranges.push((Frame(s as i64), Frame(total as i64)));
    }
    Ok(ranges)
}

/// Detects shot boundaries where frame-to-frame difference >= `threshold` (#128).
pub fn detect_scene_cuts(
    frame_diffs: &[u32],
    threshold: u32,
    min_shot_frames: usize,
    cancel: &CancelToken,
    mut on_progress: Option<ProgressFn<'_>>,
) -> Result<Vec<Frame>, AiError> {
    cancel.check("detect_scene_cuts")?;
    let mut cuts = Vec::new();
    let mut last_cut = 0usize;
    let total = frame_diffs.len();
    for (i, &diff) in frame_diffs.iter().enumerate() {
        cancel.check("detect_scene_cuts")?;
        if i > 0 && diff >= threshold && i - last_cut >= min_shot_frames {
            cuts.push(Frame(i as i64));
            last_cut = i;
        }
        if let Some(cb) = on_progress.as_deref_mut()
            && (i + 1 == total || i % 64 == 0)
        {
            cb(&Progress::new("detect_scene_cuts", i + 1, total));
        }
    }
    Ok(cuts)
}

/// Integer pixel crop rectangle for smart crop / auto-reframe (#127).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Tracks a sequence of subject centers `(cx, cy)` and emits clamped crop rects
/// of size `(crop_w, crop_h)` within `(src_w, src_h)`.
pub fn track_subject_crop(
    src_w: u32,
    src_h: u32,
    crop_w: u32,
    crop_h: u32,
    centers: &[(u32, u32)],
    cancel: &CancelToken,
) -> Result<Vec<CropRect>, AiError> {
    cancel.check("track_subject_crop")?;
    if crop_w == 0 || crop_h == 0 || crop_w > src_w || crop_h > src_h {
        return Err(AiError::InvalidInput {
            msg: "crop dimensions must be positive and fit inside source frame".into(),
        });
    }
    let max_x = src_w - crop_w;
    let max_y = src_h - crop_h;
    let mut out = Vec::with_capacity(centers.len());
    for &(cx, cy) in centers {
        cancel.check("track_subject_crop")?;
        let x = cx.saturating_sub(crop_w / 2).min(max_x);
        let y = cy.saturating_sub(crop_h / 2).min(max_y);
        out.push(CropRect { x, y, width: crop_w, height: crop_h });
    }
    Ok(out)
}

/// Filler words worth cutting from word-timed captions. Conservative on
/// purpose: only hesitation sounds, never real words like "like" or "so".
pub const FILLER_WORDS: &[&str] = &["um", "uh", "erm", "uhm", "hmm", "mm", "ah", "eh"];

/// A range of the timeline that only contains filler speech.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FillerCut {
    pub start: Frame,
    pub end: Frame,
}

/// Finds the filler-word ranges in word-timed caption cues (#84 follow-up).
///
/// Words are matched case-insensitively with surrounding punctuation removed.
/// Adjacent filler words merge into one cut, and cuts never cross a cue
/// boundary. Cues without word timing contribute nothing.
pub fn find_filler_cuts(cues: &[CaptionCue]) -> Vec<FillerCut> {
    fn normalized(word: &str) -> String {
        word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
    }
    let mut cuts: Vec<FillerCut> = Vec::new();
    for cue in cues {
        for word in &cue.words {
            if !FILLER_WORDS.contains(&normalized(&word.text).as_str()) {
                continue;
            }
            match cuts.last_mut() {
                Some(last) if last.end == word.start => last.end = word.end,
                _ => cuts.push(FillerCut { start: word.start, end: word.end }),
            }
        }
    }
    cuts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_beats_silence_cuts_crop_and_cancel() {
        let cancel = CancelToken::new();
        let mut updates = 0usize;
        let energy = [1, 1, 1, 10, 12, 11, 2, 1, 1, 1, 20, 22, 19, 1];
        let mut cb = |p: &Progress| {
            assert!(p.percent() <= 100);
            updates += 1;
        };

        let hl = extract_highlights(&energy, 3, 2, &cancel, Some(&mut cb)).unwrap();
        assert_eq!(hl.len(), 2);
        assert_eq!(hl[0].start, Frame(3));
        assert_eq!(hl[1].start, Frame(10));
        assert!(updates > 0);

        let beats = detect_beats(&energy, 8, 3, &cancel, None).unwrap();
        assert_eq!(beats, vec![Frame(3), Frame(10)]);

        let silence = detect_silence(&energy, 3, 3, &cancel, None).unwrap();
        assert_eq!(silence, vec![(Frame(0), Frame(3)), (Frame(6), Frame(10))]);

        let diffs = [0, 5, 60, 2, 3, 80, 1];
        let cuts = detect_scene_cuts(&diffs, 50, 2, &cancel, None).unwrap();
        assert_eq!(cuts, vec![Frame(2), Frame(5)]);

        let crops =
            track_subject_crop(1920, 1080, 608, 1080, &[(0, 540), (1920, 540)], &cancel).unwrap();
        assert_eq!(crops[0].x, 0);
        assert_eq!(crops[1].x, 1920 - 608);

        let cancelled = CancelToken::new();
        cancelled.cancel();
        assert!(matches!(
            extract_highlights(&energy, 3, 1, &cancelled, None),
            Err(AiError::Cancelled { .. })
        ));
    }

    #[test]
    fn color_match_matches_mean_and_rejects_bad_stats() {
        let src = ColorStats { mean: [0.2, 0.3, 0.4], std_dev: [0.1, 0.2, 0.2] };
        let dst = ColorStats { mean: [0.5, 0.5, 0.5], std_dev: [0.2, 0.2, 0.4] };
        let p = compute_color_match(src, dst).unwrap();
        for c in 0..3 {
            let mapped = src.mean[c] * p.gain[c] + p.offset[c];
            assert!((mapped - dst.mean[c]).abs() < 1e-5);
        }
        let bad = ColorStats { mean: [f32::NAN, 0.0, 0.0], std_dev: [0.1, 0.1, 0.1] };
        assert!(matches!(compute_color_match(bad, dst), Err(AiError::InvalidInput { .. })));
    }

    #[test]
    fn ops_edge_cases_empty_cancel_bounds_and_tiebreaks() {
        let ok = CancelToken::new();
        let cancelled = CancelToken::new();
        cancelled.cancel();

        // Empty-slice / top_k == 0 pre-cancellation checks.
        assert!(matches!(
            extract_highlights(&[1, 2], 2, 0, &cancelled, None),
            Err(AiError::Cancelled { .. })
        ));
        assert!(matches!(
            detect_beats(&[], 1, 1, &cancelled, None),
            Err(AiError::Cancelled { .. })
        ));
        assert!(matches!(
            detect_silence(&[], 1, 1, &cancelled, None),
            Err(AiError::Cancelled { .. })
        ));
        assert!(matches!(
            detect_scene_cuts(&[], 1, 1, &cancelled, None),
            Err(AiError::Cancelled { .. })
        ));
        assert!(matches!(
            track_subject_crop(100, 100, 50, 50, &[], &cancelled),
            Err(AiError::Cancelled { .. })
        ));

        // extract_highlights edge cases + tie-break determinism.
        assert!(extract_highlights(&[1, 2], 0, 1, &ok, None).is_err());
        assert_eq!(extract_highlights(&[1, 2], 2, 0, &ok, None).unwrap(), vec![]);
        assert_eq!(extract_highlights(&[1], 2, 1, &ok, None).unwrap(), vec![]);
        let tied = extract_highlights(&[5, 5, 5, 5], 2, 1, &ok, None).unwrap();
        assert_eq!(tied[0].start, Frame(0));

        // detect_silence trailing silence and invalid min_silence_frames.
        assert!(detect_silence(&[0, 0], 1, 0, &ok, None).is_err());
        assert_eq!(
            detect_silence(&[0, 0, 0], 5, 2, &ok, None).unwrap(),
            vec![(Frame(0), Frame(3))]
        );

        // detect_scene_cuts ignores index 0 and enforces min_shot_frames.
        assert_eq!(
            detect_scene_cuts(&[99, 10, 50, 60, 70], 50, 2, &ok, None).unwrap(),
            vec![Frame(2), Frame(4)]
        );

        // detect_beats refractory window and threshold 0.
        assert_eq!(detect_beats(&[1, 1, 1, 1], 0, 2, &ok, None).unwrap(), vec![Frame(1), Frame(3)]);

        // compute_color_match zero std_dev, negative std_dev, Inf, and gain clamping.
        let flat = ColorStats { mean: [0.5, 0.5, 0.5], std_dev: [0.0, 0.0, 0.0] };
        let extreme = ColorStats { mean: [0.5, 0.5, 0.5], std_dev: [100.0, 0.0001, 1.0] };
        let tiny = ColorStats { mean: [0.5, 0.5, 0.5], std_dev: [0.1, 0.1, 0.1] };
        assert_eq!(compute_color_match(flat, tiny).unwrap().gain, [1.0, 1.0, 1.0]);
        let clamped = compute_color_match(tiny, extreme).unwrap();
        assert_eq!(clamped.gain[0], 10.0);
        assert_eq!(clamped.gain[1], 0.1);
        let neg_std = ColorStats { mean: [0.0; 3], std_dev: [-0.1, 0.1, 0.1] };
        assert!(compute_color_match(neg_std, tiny).is_err());
        let inf_mean = ColorStats { mean: [f32::INFINITY, 0.0, 0.0], std_dev: [0.1; 3] };
        assert!(compute_color_match(inf_mean, tiny).is_err());

        // track_subject_crop invalid dimensions & exact-fit crop.
        assert!(track_subject_crop(100, 100, 0, 50, &[], &ok).is_err());
        assert!(track_subject_crop(100, 100, 101, 50, &[], &ok).is_err());
        assert!(track_subject_crop(100, 100, 50, 101, &[], &ok).is_err());
        let exact = track_subject_crop(100, 100, 100, 100, &[(50, 50)], &ok).unwrap();
        assert_eq!(exact, vec![CropRect { x: 0, y: 0, width: 100, height: 100 }]);
    }

    #[test]
    fn filler_cuts_find_hesitations_merge_adjacent_and_keep_real_words() {
        use freecuts_core::CaptionWord;
        let cue = |words: &[(&str, i64, i64)]| CaptionCue {
            start: Frame(0),
            end: Frame(100),
            text: "x".into(),
            secondary_text: None,
            words: words
                .iter()
                .map(|&(w, s, e)| CaptionWord { text: w.into(), start: Frame(s), end: Frame(e) })
                .collect(),
        };
        let cues = vec![
            cue(&[
                ("Um,", 0, 10),
                ("uh", 10, 18),
                ("this", 18, 40),
                ("is", 40, 50),
                ("great", 50, 70),
            ]),
            // "like" and "so" are real words here: never cut.
            cue(&[("I", 70, 75), ("like", 75, 82), ("so", 82, 90), ("hmm.", 90, 100)]),
        ];
        let cuts = find_filler_cuts(&cues);
        assert_eq!(
            cuts,
            vec![
                FillerCut { start: Frame(0), end: Frame(18) },
                FillerCut { start: Frame(90), end: Frame(100) },
            ]
        );
        // Cues without word timing contribute nothing.
        let bare = CaptionCue {
            start: Frame(0),
            end: Frame(10),
            text: "um".into(),
            secondary_text: None,
            words: vec![],
        };
        assert!(find_filler_cuts(&[bare]).is_empty());
    }
}
