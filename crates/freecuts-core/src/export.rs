//! Pure-Rust export specs, presets, chapters, metadata, batch queue,
//! hardware-encoder fallback, and lossless stream-copy eligibility (#106–#125).
//!
//! Enforces product laws: no watermarks, no 4K cap, no Pro gating, no telemetry.

use crate::error::DomainError;
use crate::model::Timeline;
use crate::time::{Fps, Frame};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Supported video, image-sequence, and audio-stem codecs (#106, #112–#115).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportCodec {
    H264,
    Hevc,
    /// AV1 via SVT-AV1 (#106).
    Av1Svt,
    Vp9,
    /// Apple ProRes (#112).
    ProRes,
    /// Avid DNxHR (#113).
    DnxHr,
    /// Lossless image sequences (#114).
    ImagePng,
    ImageExr,
    ImageTiff,
    /// Audio stems (#115).
    WavStems,
    FlacStems,
}

/// Hardware acceleration paths with mandatory software fallback (#107–#111).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HwEncoder {
    Software,
    Nvenc,
    Qsv,
    VideoToolbox,
    Amf,
}

/// Resolves the requested encoder against available backends, always falling
/// back to `HwEncoder::Software` instead of failing (#111).
pub fn resolve_encoder(requested: HwEncoder, available: &[HwEncoder]) -> HwEncoder {
    if requested != HwEncoder::Software && available.contains(&requested) {
        requested
    } else {
        HwEncoder::Software
    }
}

/// Subtitle output mode (#119, #120).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SubtitleMode {
    None,
    /// Burn subtitles directly into video frames (#119).
    BurnIn {
        track_name: String,
    },
    /// Write sidecar subtitle file (SRT/VTT/ASS) alongside output (#120).
    Sidecar {
        format: String,
    },
}

/// Export frame range (#122).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportRange {
    Full,
    Frames {
        start: Frame,
        end: Frame,
    },
    /// Export span between two marker indices (inclusive start, exclusive end).
    BetweenMarkers {
        start_marker: usize,
        end_marker: usize,
    },
}

/// Chapter marker included in container metadata (#117).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chapter {
    pub frame: Frame,
    pub title: String,
}

/// Social/delivery preset with safe-zone metadata (#124).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportPreset {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub fps: Fps,
    pub codec: ExportCodec,
    pub bitrate_kbps: u32,
}

impl ExportPreset {
    pub fn tiktok() -> Self {
        ExportPreset {
            name: "TikTok 9:16".into(),
            width: 1080,
            height: 1920,
            fps: Fps::FPS_30,
            codec: ExportCodec::H264,
            bitrate_kbps: 12_000,
        }
    }

    pub fn reels() -> Self {
        ExportPreset {
            name: "Reels 9:16".into(),
            width: 1080,
            height: 1920,
            fps: Fps::FPS_30,
            codec: ExportCodec::H264,
            bitrate_kbps: 12_000,
        }
    }

    pub fn shorts() -> Self {
        ExportPreset {
            name: "Shorts 9:16".into(),
            width: 1080,
            height: 1920,
            fps: Fps::FPS_60,
            codec: ExportCodec::H264,
            bitrate_kbps: 16_000,
        }
    }

    pub fn uhd_4k60_hevc() -> Self {
        ExportPreset {
            name: "4K60 HEVC".into(),
            width: 3840,
            height: 2160,
            fps: Fps::FPS_60,
            codec: ExportCodec::Hevc,
            bitrate_kbps: 45_000,
        }
    }
}

/// Opt-in OAuth share target configuration (#125). Never active by default.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadTarget {
    pub service: String,
    pub enabled: bool,
    pub has_user_token: bool,
}

/// One queued export job (#123).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportJob {
    pub id: u64,
    pub output_path: String,
    pub preset: ExportPreset,
    pub encoder: HwEncoder,
    pub range: ExportRange,
    pub subtitle_mode: SubtitleMode,
    /// Optional `.cube` LUT baked into delivery (#121).
    pub lut_path: Option<String>,
    /// Container metadata tags (#118).
    pub metadata: BTreeMap<String, String>,
    /// Container chapter markers (#117).
    pub chapters: Vec<Chapter>,
    /// Prefer lossless `-c copy` when valid (#116).
    pub prefer_stream_copy: bool,
    /// Optional opt-in upload target (#125).
    pub upload: Option<UploadTarget>,
    pub status: JobStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobStatus {
    Pending,
    Running,
    Done,
    Failed,
    Cancelled,
}

impl ExportJob {
    pub fn new(id: u64, output_path: impl Into<String>, preset: ExportPreset) -> Self {
        ExportJob {
            id,
            output_path: output_path.into(),
            preset,
            encoder: HwEncoder::Software,
            range: ExportRange::Full,
            subtitle_mode: SubtitleMode::None,
            lut_path: None,
            metadata: BTreeMap::new(),
            chapters: Vec::new(),
            prefer_stream_copy: false,
            upload: None,
            status: JobStatus::Pending,
        }
    }

    /// Resolves `self.range` against a timeline into an explicit `[start, end)`.
    pub fn resolve_range(&self, tl: &Timeline) -> Result<(Frame, Frame), DomainError> {
        match self.range {
            ExportRange::Full => Ok((Frame::ZERO, tl.duration())),
            ExportRange::Frames { start, end } => {
                if start.as_i64() < 0 || end <= start {
                    return Err(DomainError::InvalidTime {
                        msg: "export range requires 0 <= start < end".into(),
                    });
                }
                Ok((start, end))
            }
            ExportRange::BetweenMarkers { start_marker, end_marker } => {
                let s = tl.markers.get(start_marker).ok_or(DomainError::OutOfBounds {
                    msg: format!("start marker index {start_marker} out of bounds"),
                })?;
                let e = tl.markers.get(end_marker).ok_or(DomainError::OutOfBounds {
                    msg: format!("end marker index {end_marker} out of bounds"),
                })?;
                if e.frame <= s.frame {
                    return Err(DomainError::InvalidTime {
                        msg: "end marker must be after start marker".into(),
                    });
                }
                Ok((s.frame, e.frame))
            }
        }
    }

    /// Returns true when lossless `-c copy` is valid: no LUT bake, no subtitle
    /// burn-in, no non-1x speed/reverse/freeze, no animations, and no image/stem codec (#116).
    pub fn can_stream_copy(&self, tl: &Timeline) -> bool {
        if !self.prefer_stream_copy || self.lut_path.is_some() {
            return false;
        }
        if matches!(self.subtitle_mode, SubtitleMode::BurnIn { .. }) {
            return false;
        }
        if matches!(
            self.preset.codec,
            ExportCodec::ImagePng
                | ExportCodec::ImageExr
                | ExportCodec::ImageTiff
                | ExportCodec::WavStems
                | ExportCodec::FlacStems
        ) {
            return false;
        }
        tl.tracks.iter().all(|t| {
            t.audio_strip == crate::audio::AudioChannelStrip::default()
                && t.clips.iter().all(|c| {
                    !c.reversed
                        && c.speed_milli == crate::model::DEFAULT_SPEED_MILLI
                        && c.freeze_frame.is_none()
                        && c.animations.is_empty()
                        && c.composite == crate::compositing::CompositeState::default()
                        && c.color_grade == crate::color::ColorGrade::default()
                        && c.audio_strip == crate::audio::AudioChannelStrip::default()
                        && c.rich_text.is_none()
                        && c.speed_ramp.is_none()
                        && c.optical_flow.is_none()
                        && c.audio_stretch.is_none()
                        && c.stabilization.is_none()
                        && c.motion_track.is_none()
                        && c.adjustment_layer.is_none()
                })
        })
    }

    /// Validates dimensions, chapters ordering, range, and opt-in upload config.
    pub fn validate(&self, tl: &Timeline) -> Result<(), DomainError> {
        if self.output_path.trim().is_empty() {
            return Err(DomainError::OutOfBounds { msg: "output_path cannot be empty".into() });
        }
        if self.preset.width == 0 || self.preset.height == 0 || self.preset.bitrate_kbps == 0 {
            return Err(DomainError::OutOfBounds {
                msg: "preset width, height, and bitrate must be > 0".into(),
            });
        }
        let _ = self.resolve_range(tl)?;
        let mut prev: Option<Frame> = None;
        for ch in &self.chapters {
            if ch.frame.as_i64() < 0 {
                return Err(DomainError::OutOfBounds {
                    msg: "chapter frame must be non-negative".into(),
                });
            }
            if let Some(p) = prev
                && ch.frame <= p
            {
                return Err(DomainError::InvalidTime {
                    msg: "chapters must be strictly ordered by frame".into(),
                });
            }
            prev = Some(ch.frame);
        }
        if let Some(u) = &self.upload
            && u.enabled
            && !u.has_user_token
        {
            return Err(DomainError::OutOfBounds {
                msg: format!("upload target '{}' enabled without user OAuth token", u.service),
            });
        }
        Ok(())
    }
}

/// Ordered batch export queue with per-job presets (#123).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportQueue {
    jobs: Vec<ExportJob>,
    next_id: u64,
}

impl ExportQueue {
    pub fn new() -> Self {
        ExportQueue { jobs: Vec::new(), next_id: 1 }
    }

    pub fn jobs(&self) -> &[ExportJob] {
        &self.jobs
    }

    pub fn enqueue(&mut self, output_path: impl Into<String>, preset: ExportPreset) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.jobs.push(ExportJob::new(id, output_path, preset));
        id
    }

    pub fn job_mut(&mut self, id: u64) -> Option<&mut ExportJob> {
        self.jobs.iter_mut().find(|j| j.id == id)
    }

    pub fn remove(&mut self, id: u64) -> Option<ExportJob> {
        let idx = self.jobs.iter().position(|j| j.id == id)?;
        Some(self.jobs.remove(idx))
    }

    pub fn set_status(&mut self, id: u64, status: JobStatus) -> Result<(), DomainError> {
        let job = self
            .job_mut(id)
            .ok_or(DomainError::OutOfBounds { msg: format!("export job {id} not found") })?;
        job.status = status;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Marker, TrackKind};

    fn sample_tl() -> Timeline {
        let mut tl = Timeline::new(Fps::FPS_30);
        let v1 = tl.add_track(TrackKind::Video, "V1");
        tl.track_mut(v1).unwrap().clips.push(crate::model::Clip::new(
            crate::model::ClipId(1),
            "a",
            Frame(0),
            Frame(120),
            Frame::ZERO,
        ));
        tl.markers.push(Marker { frame: Frame(10), label: "in".into(), color: None });
        tl.markers.push(Marker { frame: Frame(90), label: "out".into(), color: None });
        tl
    }

    #[test]
    fn encoder_fallback_always_picks_software_when_missing() {
        assert_eq!(resolve_encoder(HwEncoder::Nvenc, &[HwEncoder::Nvenc]), HwEncoder::Nvenc);
        assert_eq!(resolve_encoder(HwEncoder::Nvenc, &[HwEncoder::Qsv]), HwEncoder::Software);
        assert_eq!(resolve_encoder(HwEncoder::VideoToolbox, &[]), HwEncoder::Software);
        assert_eq!(resolve_encoder(HwEncoder::Amf, &[]), HwEncoder::Software);
    }

    #[test]
    fn presets_ranges_chapters_metadata_and_stream_copy() {
        let tl = sample_tl();
        let mut job = ExportJob::new(1, "out.mp4", ExportPreset::tiktok());
        assert_eq!(job.preset.width, 1080);
        assert_eq!(job.preset.height, 1920);
        job.prefer_stream_copy = true;
        assert!(job.can_stream_copy(&tl));

        job.lut_path = Some("film.cube".into());
        assert!(!job.can_stream_copy(&tl));
        job.lut_path = None;

        job.subtitle_mode = SubtitleMode::BurnIn { track_name: "CC".into() };
        assert!(!job.can_stream_copy(&tl));
        job.subtitle_mode = SubtitleMode::Sidecar { format: "srt".into() };
        assert!(job.can_stream_copy(&tl));

        job.range = ExportRange::BetweenMarkers { start_marker: 0, end_marker: 1 };
        assert_eq!(job.resolve_range(&tl).unwrap(), (Frame(10), Frame(90)));
        job.metadata.insert("title".into(), "Demo".into());
        job.chapters.push(Chapter { frame: Frame(0), title: "Intro".into() });
        job.chapters.push(Chapter { frame: Frame(60), title: "Main".into() });
        assert_eq!(job.validate(&tl), Ok(()));

        // OAuth upload enabled without token is rejected
        job.upload =
            Some(UploadTarget { service: "youtube".into(), enabled: true, has_user_token: false });
        assert!(job.validate(&tl).is_err());

        // Batch queue
        let mut q = ExportQueue::new();
        let j1 = q.enqueue("a.mp4", ExportPreset::reels());
        let j2 = q.enqueue("b.mp4", ExportPreset::shorts());
        assert_eq!(q.jobs().len(), 2);
        q.set_status(j1, JobStatus::Done).unwrap();
        assert_eq!(q.remove(j2).unwrap().preset.name, "Shorts 9:16");
        assert_eq!(q.jobs().len(), 1);
    }

    #[test]
    fn validates_all_codecs_and_rejects_bad_chapters() {
        let tl = sample_tl();
        let mut job = ExportJob::new(1, "frames/out.exr", ExportPreset::uhd_4k60_hevc());
        job.preset.codec = ExportCodec::Av1Svt;
        assert_eq!(job.validate(&tl), Ok(()));
        job.preset.codec = ExportCodec::ProRes;
        assert_eq!(job.validate(&tl), Ok(()));
        job.preset.codec = ExportCodec::DnxHr;
        assert_eq!(job.validate(&tl), Ok(()));
        job.preset.codec = ExportCodec::ImagePng;
        job.prefer_stream_copy = true;
        assert!(!job.can_stream_copy(&tl));
        job.preset.codec = ExportCodec::WavStems;
        assert!(!job.can_stream_copy(&tl));
        job.chapters.push(Chapter { frame: Frame(30), title: "A".into() });
        job.chapters.push(Chapter { frame: Frame(30), title: "Dup".into() });
        assert!(job.validate(&tl).is_err());
    }

    #[test]
    fn stream_copy_rejects_non_default_clip_or_track_attachments() {
        let mut tl = sample_tl();
        let mut job = ExportJob::new(1, "out.mp4", ExportPreset::tiktok());
        job.prefer_stream_copy = true;
        assert!(job.can_stream_copy(&tl));

        tl.tracks[0].clips[0].composite.opacity = 0.5;
        assert!(!job.can_stream_copy(&tl));

        tl.tracks[0].clips[0].composite.opacity = 1.0;
        tl.tracks[0].audio_strip.gain_db = -6.0;
        assert!(!job.can_stream_copy(&tl));

        tl.tracks[0].audio_strip.gain_db = 0.0;
        tl.tracks[0].clips[0].stabilization =
            Some(crate::attachments::StabilizationConfig::balanced());
        assert!(!job.can_stream_copy(&tl));
    }
}
