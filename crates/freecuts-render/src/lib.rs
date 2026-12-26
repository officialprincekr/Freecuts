//! freecuts-render: renders a [`Timeline`] to an MP4 through the FFmpeg CLI.
//!
//! Every video-track clip becomes one segment: imported media files are
//! decoded, trimmed to their source-in window at playback speed and fitted
//! to the export frame; generator clips render their lavfi source; anything
//! else falls back to a deterministic solid color (from the clip name), and
//! gaps render black. Overlapping clips composite painter-style: the first
//! track wins, matching the editor preview. Segments are spliced with an
//! exact-frame `concat`, so the output frame count always equals the
//! timeline duration in frames. Audio comes from audio tracks and from
//! video clips' own soundtracks.
//!
//! The wgpu compositor replaces the solid segments later; the CLI contract
//! (timeline in, file out) stays the same.

#[cfg(feature = "gpu")]
pub mod gpu_bridge;
pub mod sequence;
pub mod stabilize;

use freecuts_core::color::ColorFilter;
use freecuts_core::compositing::MaskShape;
use freecuts_core::time::{Fps, Frame};
use freecuts_core::{BlendMode, ClipTransform, Generator, Mask, Timeline};
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Bundled OFL/Apache font: drawtext needs a real font file, and CI has none.
const FONT_TTF: &[u8] = include_bytes!("../../../assets/catalog/fonts/Roboto-Regular.ttf");

fn write_font() -> Result<std::path::PathBuf, RenderError> {
    let path = std::env::temp_dir().join(format!("freecuts-font-{}.ttf", std::process::id()));
    if !path.exists() {
        std::fs::write(&path, FONT_TTF)?;
    }
    Ok(path)
}

/// Resolves an executable name against an optional override.
fn bin_from(override_value: Option<std::ffi::OsString>, fallback: &str) -> std::ffi::OsString {
    override_value.unwrap_or_else(|| fallback.into())
}

/// The ffmpeg executable to run: `FREECUTS_FFMPEG` when set (the Android app
/// points it at the binary bundled in the APK), else `ffmpeg` from PATH.
pub fn ffmpeg_bin() -> std::ffi::OsString {
    bin_from(std::env::var_os("FREECUTS_FFMPEG"), "ffmpeg")
}

/// Same for ffprobe: `FREECUTS_FFPROBE`, else `ffprobe` from PATH.
pub fn ffprobe_bin() -> std::ffi::OsString {
    bin_from(std::env::var_os("FREECUTS_FFPROBE"), "ffprobe")
}

/// Non-drop HH:MM:SS:FF at an integer rate.
fn timecode_at(frame: Frame, fps: i64) -> String {
    let f = frame.as_i64();
    let ff = f % fps;
    let secs = f / fps;
    format!("{:02}:{:02}:{:02}:{:02}", (secs / 3600) % 24, (secs / 60) % 60, secs % 60, ff)
}

/// Hardware encoder request. Availability is negotiated; a missing path
/// falls back to software with a reported warning, never silently.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HardwareAccel {
    #[default]
    None,
    Nvenc,
    Qsv,
    VideoToolbox,
    Amf,
}

/// What a render actually used, plus anything that degraded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderReport {
    pub encoder: String,
    pub warnings: Vec<String>,
}

/// Output video codec.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoCodec {
    H264,
    Hevc,
    Av1,
    Vp9,
    ProRes,
    DnxHr,
}

/// Render target geometry and encoder settings.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderSettings {
    pub width: u32,
    pub height: u32,
    /// Quality knob (CRF); lower is better quality.
    pub crf: u8,
    pub codec: VideoCodec,
    pub hw: HardwareAccel,
    /// Output frame rate; None keeps the timeline's.
    pub output_fps: Option<f64>,
}

impl Default for RenderSettings {
    fn default() -> Self {
        RenderSettings {
            width: 1280,
            height: 720,
            crf: 18,
            codec: VideoCodec::H264,
            hw: HardwareAccel::None,
            output_fps: None,
        }
    }
}

fn software_encoder(codec: VideoCodec) -> &'static str {
    match codec {
        VideoCodec::H264 => "libx264",
        VideoCodec::Hevc => "libx265",
        VideoCodec::Av1 => "libsvtav1",
        VideoCodec::Vp9 => "libvpx-vp9",
        VideoCodec::ProRes => "prores_ks",
        VideoCodec::DnxHr => "dnxhd",
    }
}

fn ffmpeg_encoders() -> &'static Vec<String> {
    static ENCODERS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    ENCODERS.get_or_init(|| {
        Command::new(ffmpeg_bin())
            .args(["-hide_banner", "-encoders"])
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .filter_map(|l| l.split_whitespace().nth(1).map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// Next encoder to try when the chosen one fails at runtime.
fn fallback_encoder(codec: VideoCodec, failed: &str, available: &[String]) -> Option<String> {
    let candidates: &[&str] = match codec {
        VideoCodec::H264 => &["libx264", "h264_mediacodec", "h264", "mpeg4"],
        VideoCodec::Hevc => &["libx265", "hevc_mediacodec", "hevc"],
        VideoCodec::Av1 => &["libsvtav1", "libaom-av1"],
        VideoCodec::Vp9 => &["libvpx-vp9", "libvpx"],
        VideoCodec::ProRes => &["prores_ks"],
        VideoCodec::DnxHr => &["dnxhd"],
    };
    candidates
        .iter()
        .find(|c| **c != failed && available.iter().any(|a| a == *c))
        .map(|c| c.to_string())
}

/// Picks the encoder for these settings. Returns the encoder name and any
/// degradation warnings (e.g. requested hardware path missing).
pub fn select_encoder(settings: &RenderSettings) -> (String, Vec<String>) {
    choose_encoder(settings, ffmpeg_encoders())
}

/// Pure encoder choice over a known availability list, best quality first.
/// Minimal FFmpeg builds (notably the Android one) lack libx264/libx265, so
/// fall back to MediaCodec and then ffmpeg's native encoders rather than
/// handing ffmpeg an encoder it does not have.
fn choose_encoder(settings: &RenderSettings, available: &[String]) -> (String, Vec<String>) {
    let has = |name: &str| available.iter().any(|e| e == name);
    let candidates: &[&str] = match settings.codec {
        VideoCodec::H264 => &["libx264", "h264_mediacodec", "h264"],
        VideoCodec::Hevc => &["libx265", "hevc_mediacodec", "hevc"],
        VideoCodec::Av1 => &["libsvtav1", "libaom-av1"],
        VideoCodec::Vp9 => &["libvpx-vp9", "libvpx"],
        VideoCodec::ProRes => &["prores_ks"],
        VideoCodec::DnxHr => &["dnxhd"],
    };
    // Best available, else the preferred name so ffmpeg reports the real error.
    let software = *candidates.iter().find(|c| has(c)).unwrap_or(&candidates[0]);
    let mut warnings = Vec::new();
    if software != candidates[0] {
        warnings.push(format!(
            "{} is not available in this FFmpeg build; using {software}",
            candidates[0]
        ));
    }
    let hw = match settings.hw {
        HardwareAccel::None => return (software.to_string(), warnings),
        HardwareAccel::Nvenc => "h264_nvenc",
        HardwareAccel::Qsv => "h264_qsv",
        HardwareAccel::VideoToolbox => "h264_videotoolbox",
        HardwareAccel::Amf => "h264_amf",
    };
    if settings.codec != VideoCodec::H264 {
        warnings.push(format!(
            "hardware acceleration is only wired for H.264; using software {software}"
        ));
        return (software.to_string(), warnings);
    }
    if has(hw) {
        (hw.to_string(), warnings)
    } else {
        warnings.push(format!(
            "{hw} is not available in this FFmpeg build; falling back to software {software}"
        ));
        (software.to_string(), warnings)
    }
}

/// Social aspect presets: short-form vertical, YouTube, square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocialPreset {
    TiktokReelsShorts,
    Youtube1080p,
    Square,
}

impl RenderSettings {
    pub fn social_preset(preset: SocialPreset) -> Self {
        let (width, height) = match preset {
            SocialPreset::TiktokReelsShorts => (1080, 1920),
            SocialPreset::Youtube1080p => (1920, 1080),
            SocialPreset::Square => (1080, 1080),
        };
        RenderSettings { width, height, ..RenderSettings::default() }
    }

    /// Codec-specific encoder arguments. Every codec here is a software path;
    /// hardware paths negotiate separately and fall back with a message.
    fn encoder_args(&self) -> Vec<String> {
        let crf = self.crf.to_string();
        match self.codec {
            VideoCodec::H264 => vec![
                "-c:v".into(),
                "libx264".into(),
                "-preset".into(),
                "veryfast".into(),
                "-crf".into(),
                crf,
                "-pix_fmt".into(),
                "yuv420p".into(),
            ],
            VideoCodec::Hevc => vec![
                "-c:v".into(),
                "libx265".into(),
                "-preset".into(),
                "veryfast".into(),
                "-crf".into(),
                crf,
                "-pix_fmt".into(),
                "yuv420p".into(),
                "-x265-params".into(),
                "log-level=error".into(),
            ],
            VideoCodec::Av1 => vec![
                "-c:v".into(),
                "libsvtav1".into(),
                "-preset".into(),
                "8".into(),
                "-crf".into(),
                self.crf.min(63).to_string(),
                "-pix_fmt".into(),
                "yuv420p".into(),
            ],
            VideoCodec::Vp9 => vec![
                "-c:v".into(),
                "libvpx-vp9".into(),
                "-crf".into(),
                crf,
                "-b:v".into(),
                "0".into(),
                "-pix_fmt".into(),
                "yuv420p".into(),
            ],
            VideoCodec::ProRes => vec![
                "-c:v".into(),
                "prores_ks".into(),
                "-profile:v".into(),
                "3".into(),
                "-pix_fmt".into(),
                "yuv422p10le".into(),
            ],
            VideoCodec::DnxHr => vec![
                "-c:v".into(),
                "dnxhd".into(),
                "-profile:v".into(),
                "dnxhr_sq".into(),
                "-pix_fmt".into(),
                "yuv422p".into(),
            ],
        }
    }
}

#[derive(Debug)]
pub enum RenderError {
    EmptyTimeline,
    EmptyRange,
    FfmpegMissing,
    FfmpegFailed { code: Option<i32>, stderr: String },
    Io(std::io::Error),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderError::EmptyTimeline => write!(f, "timeline has no video content to render"),
            RenderError::EmptyRange => write!(f, "frame range selects no content"),
            RenderError::FfmpegMissing => write!(f, "ffmpeg not found on PATH"),
            RenderError::FfmpegFailed { code, stderr } => {
                write!(f, "ffmpeg failed ({code:?}): {stderr}")
            }
            RenderError::Io(e) => write!(f, "io: {e}"),
        }
    }
}

impl std::error::Error for RenderError {}

impl From<std::io::Error> for RenderError {
    fn from(e: std::io::Error) -> Self {
        RenderError::Io(e)
    }
}

/// One contiguous span of the flattened video timeline.
/// A clip span collected before gap-filling.
#[derive(Clone, Debug, PartialEq)]
struct Span {
    start: Frame,
    end: Frame,
    color: (u8, u8, u8),
    generator: Option<Generator>,
    speed_milli: u32,
    /// Owning clip (merging only ever joins spans of one clip, or two gaps).
    clip_id: Option<u64>,
    /// Imported media file for a media clip (video or image).
    media_path: Option<String>,
    /// First source frame of the clip (its trim-in point).
    source_in: i64,
    reversed: bool,
    freeze_frame: Option<i64>,
    opacity: f32,
    masks: Vec<Mask>,
    transform: ClipTransform,
    /// Incoming transition (kind, frames) at the clip head.
    transition_in: Option<(freecuts_core::template::TransitionKind, i64)>,
    /// Keyframed opacity as (clip frame, value), sorted; None = static.
    opacity_keys: Option<Vec<(i64, f32)>>,
    /// Visible source rectangle (fractions); None = whole frame.
    crop: Option<freecuts_core::compositing::Crop>,
    /// One-tap visual effects.
    effects: Vec<freecuts_core::compositing::ClipEffect>,
    /// Fade curve shape: 0=linear, 1=equal-power, 2=smooth.
    fade_curve: i32,
}

struct Segment {
    start: Frame,
    frames: i64,
    color: (u8, u8, u8),
    generator: Option<Generator>,
    /// Playback speed in milli-multiples (1000 = 1x).
    speed_milli: u32,
    clip_id: Option<u64>,
    media_path: Option<String>,
    source_in: i64,
    /// Timeline frames already elapsed inside the owning clip at `start`
    /// (range exports advance this when they slice a segment).
    clip_offset: i64,
    reversed: bool,
    freeze_frame: Option<i64>,
    opacity: f32,
    masks: Vec<Mask>,
    transform: ClipTransform,
    /// Incoming transition at this segment's head, if it starts a clip.
    transition_in: Option<(freecuts_core::template::TransitionKind, i64)>,
    /// Keyframed opacity as (clip frame, value), sorted; None = static.
    opacity_keys: Option<Vec<(i64, f32)>>,
    /// Visible source rectangle (fractions); None = whole frame.
    crop: Option<freecuts_core::compositing::Crop>,
    /// One-tap visual effects.
    effects: Vec<freecuts_core::compositing::ClipEffect>,
    /// Fade curve shape: 0=linear, 1=equal-power, 2=smooth.
    fade_curve: i32,
}

/// What an imported file is, decided by extension for input wiring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MediaKind {
    Video,
    Image,
    Audio,
}

/// Pass-2 media inputs in wiring order: (path, kind).
type MediaInputs = Vec<(String, MediaKind)>;

fn media_kind(path: &str) -> MediaKind {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "avif" => MediaKind::Image,
        "mp3" | "wav" | "aac" | "ogg" | "flac" | "m4a" | "opus" => MediaKind::Audio,
        _ => MediaKind::Video,
    }
}

/// Deterministic palette pick: hash the clip name, index a fixed palette.
pub(crate) fn clip_color(name: &str) -> (u8, u8, u8) {
    const PALETTE: [(u8, u8, u8); 8] = [
        (230, 57, 70),
        (241, 250, 238),
        (69, 123, 157),
        (168, 218, 220),
        (244, 162, 97),
        (42, 157, 143),
        (131, 56, 236),
        (255, 209, 102),
    ];
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    PALETTE[(h % PALETTE.len() as u64) as usize]
}

/// Flattens video tracks into non-overlapping segments covering [0, duration).
///
/// Overlaps composite with a painter's algorithm: the first track in the
/// timeline (the top row in the editor, and what the preview shows) wins.
/// True when compositing needs the overlay pass: more than one video
/// track carries clips, or a sticker track carries any.
fn has_overlay_layers(timeline: &Timeline) -> bool {
    let mut video_tracks_with_clips = 0;
    for track in &timeline.tracks {
        if track.hidden || track.clips.is_empty() {
            continue;
        }
        match track.kind {
            freecuts_core::TrackKind::Video => video_tracks_with_clips += 1,
            freecuts_core::TrackKind::Sticker => return true,
            _ => {}
        }
    }
    video_tracks_with_clips > 1
}

fn segments(timeline: &Timeline, base_only: bool) -> Result<Vec<Segment>, RenderError> {
    let duration = timeline.duration();
    if duration.as_i64() == 0 {
        return Err(RenderError::EmptyTimeline);
    }
    // With base_only, pass 1 renders just the first video track and the
    // overlay pass composites the layers above it (opacity/blend/masks).
    let first_video =
        timeline.tracks.iter().position(|t| matches!(t.kind, freecuts_core::TrackKind::Video));
    // Spans with their layer: 0 is topmost.
    let mut spans: Vec<(usize, Span)> = Vec::new();
    for (layer, track) in timeline.tracks.iter().enumerate() {
        if !matches!(track.kind, freecuts_core::TrackKind::Video) || track.hidden {
            continue;
        }
        if base_only && Some(layer) != first_video {
            continue;
        }
        for clip in &track.clips {
            spans.push((
                layer,
                Span {
                    start: clip.start,
                    end: clip.end(),
                    color: clip_color(&clip.name),
                    generator: clip.generator,
                    speed_milli: clip.speed_milli,
                    clip_id: Some(clip.id.0),
                    media_path: clip.media_path.clone(),
                    fade_curve: clip.audio_strip.fades.fade_curve,
                    source_in: clip.source_in.as_i64(),
                    reversed: clip.reversed,
                    freeze_frame: clip.freeze_frame.map(|f| f.as_i64()),
                    opacity: clip.composite.opacity,
                    masks: clip.composite.masks.clone(),
                    transform: clip.composite.transform,
                    transition_in: clip
                        .transition_in
                        .as_ref()
                        .map(|t| (t.kind, t.duration.as_i64())),
                    opacity_keys: clip.animations.curve("opacity").filter(|c| !c.is_empty()).map(
                        |c| c.keys().iter().map(|k| (k.frame.as_i64(), k.value as f32)).collect(),
                    ),
                    crop: clip.composite.crop,
                    effects: clip.composite.effects.clone(),
                },
            ));
        }
    }
    // Sweep every boundary: inside an elementary interval the topmost covering
    // span wins, and equal neighbours merge back into one segment.
    let mut cuts: Vec<Frame> = spans.iter().flat_map(|(_, s)| [s.start, s.end]).collect();
    cuts.extend([Frame::ZERO, duration]);
    cuts.sort();
    cuts.dedup();
    let mut out: Vec<Segment> = Vec::new();
    for pair in cuts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if b <= a {
            continue;
        }
        let winner = spans
            .iter()
            .filter(|(_, s)| s.start <= a && s.end >= b)
            .min_by_key(|(layer, s)| (*layer, std::cmp::Reverse(s.start)))
            .map(|(_, s)| s);
        let seg = match winner {
            Some(s) => Segment {
                start: a,
                frames: (b - a).as_i64(),
                color: s.color,
                generator: s.generator,
                speed_milli: s.speed_milli,
                clip_id: s.clip_id,
                media_path: s.media_path.clone(),
                source_in: s.source_in,
                clip_offset: (a.as_i64() - s.start.as_i64()).max(0),
                reversed: s.reversed,
                freeze_frame: s.freeze_frame,
                opacity: s.opacity,
                masks: s.masks.clone(),
                transform: s.transform,
                // Only the elementary interval at the clip head carries it.
                transition_in: if a.as_i64() == s.start.as_i64() { s.transition_in } else { None },
                opacity_keys: s.opacity_keys.clone(),
                crop: s.crop,
                effects: s.effects.clone(),
                fade_curve: s.fade_curve,
            },
            None => Segment {
                start: a,
                frames: (b - a).as_i64(),
                color: (0, 0, 0),
                generator: None,
                speed_milli: 1000,
                clip_id: None,
                media_path: None,
                source_in: 0,
                clip_offset: 0,
                reversed: false,
                freeze_frame: None,
                opacity: 1.0,
                masks: Vec::new(),
                transform: ClipTransform::default(),
                transition_in: None,
                opacity_keys: None,
                crop: None,
                effects: Vec::new(),
                fade_curve: 0,
            },
        };
        // Merge neighbours only within one clip, or gap-to-gap: merging two
        // different media clips would strand the second one's source offset.
        let mergeable = match (out.last(), &seg) {
            (Some(last), seg) => {
                last.start.as_i64() + last.frames == a.as_i64()
                    && match (last.clip_id, seg.clip_id) {
                        (Some(x), Some(y)) => x == y,
                        (None, None) => {
                            last.color == seg.color
                                && last.generator == seg.generator
                                && last.speed_milli == seg.speed_milli
                        }
                        _ => false,
                    }
            }
            _ => false,
        };
        if mergeable {
            out.last_mut().expect("checked above").frames += seg.frames;
            continue;
        }
        out.push(seg);
    }
    Ok(out)
}

/// One audio layer in a span: a sine generator, a span of an imported
/// media file, or silence from a clip with no usable audio.
#[derive(Clone, Debug, PartialEq)]
enum AudioSrc {
    Silent,
    Sine(u32),
    /// `start_sec` is the source time at this span's first frame.
    Media {
        path: String,
        start_sec: f64,
    },
}

#[derive(Clone, Debug, PartialEq)]
struct AudioLayer {
    src: AudioSrc,
    speed_milli: u32,
    gain_db: f32,
    /// Clip fade lengths in timeline frames (0 = no fade).
    fade_in: i64,
    fade_out: i64,
    /// Fade curve shape: 0=linear, 1=equal-power, 2=smooth.
    fade_curve: i32,
    /// Timeline span of the owning clip (fade positions are relative to it).
    clip_start: i64,
    clip_end: i64,
    /// Parametric EQ bands.
    eq: Vec<freecuts_core::audio::EqBand>,
}

/// One contiguous span of the audio timeline.
#[derive(Clone, Debug, PartialEq)]
struct AudioSeg {
    /// Timeline frame where this span starts.
    start: i64,
    frames: i64,
    /// Layers active in this span. Empty means silence. Overlapping clips
    /// stack here instead of being dropped.
    layers: Vec<AudioLayer>,
}

/// Covers [0, duration) with audio-track content and silence, split at every
/// clip boundary so overlaps become stacked layers of the same interval.
/// Returns empty when the timeline has no audio content at all.
fn audio_segments(timeline: &Timeline) -> Vec<AudioSeg> {
    let duration = timeline.duration();
    if duration.as_i64() == 0 {
        return Vec::new();
    }
    let fps_v = {
        let r = timeline.fps.rational();
        if r.den() == 0 { 30.0 } else { r.num() as f64 / r.den() as f64 }
    };
    // Span: (start, end, layer template, clip start, source-in, speed).
    // The media start time is resolved per elementary interval below.
    #[derive(Clone)]
    struct ASpan {
        start: Frame,
        end: Frame,
        src: AudioSrc,
        speed_milli: u32,
        clip_start: i64,
        source_in: i64,
        gain_db: f32,
        fade_in: i64,
        fade_out: i64,
        fade_curve: i32,
        eq: Vec<freecuts_core::audio::EqBand>,
    }
    let mut spans: Vec<ASpan> = Vec::new();
    let mut any = false;
    for track in &timeline.tracks {
        if track.muted || track.hidden {
            continue;
        }
        let is_audio_track = matches!(track.kind, freecuts_core::TrackKind::Audio);
        let is_video_track = matches!(track.kind, freecuts_core::TrackKind::Video);
        if !is_audio_track && !is_video_track {
            continue;
        }
        for clip in &track.clips {
            if clip.audio_muted {
                continue;
            }
            let src = match clip.generator {
                Some(Generator::Sine { freq_hz }) => AudioSrc::Sine(freq_hz),
                _ => match &clip.media_path {
                    // Audio tracks carry any file; video tracks only contribute
                    // sound when the file is actually a video. Reversed and
                    // frozen clips stay silent rather than playing wrong audio.
                    Some(path)
                        if (is_audio_track || media_kind(path) == MediaKind::Video)
                            && !clip.reversed
                            && clip.freeze_frame.is_none() =>
                    {
                        AudioSrc::Media { path: path.clone(), start_sec: 0.0 }
                    }
                    _ => AudioSrc::Silent,
                },
            };
            any |= !matches!(src, AudioSrc::Silent);
            spans.push(ASpan {
                start: clip.start,
                end: clip.end(),
                src,
                speed_milli: clip.speed_milli,
                clip_start: clip.start.as_i64(),
                source_in: clip.source_in.as_i64(),
                gain_db: clip.audio_strip.gain_db,
                fade_in: clip.audio_strip.fades.fade_in.as_i64(),
                fade_out: clip.audio_strip.fades.fade_out.as_i64(),
                fade_curve: clip.audio_strip.fades.fade_curve,
                eq: clip.audio_strip.eq.clone(),
            });
        }
    }
    if !any {
        return Vec::new();
    }
    let mut cuts: Vec<Frame> = spans.iter().flat_map(|s| [s.start, s.end]).collect();
    cuts.extend([Frame::ZERO, duration]);
    cuts.sort();
    cuts.dedup();
    let mut out: Vec<AudioSeg> = Vec::new();
    for pair in cuts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if b <= a {
            continue;
        }
        let mut layers: Vec<AudioLayer> = spans
            .iter()
            .filter(|s| s.start <= a && s.end >= b)
            .map(|s| {
                let src = match &s.src {
                    AudioSrc::Media { path, .. } => {
                        let elapsed = (a.as_i64() - s.clip_start).max(0) as f64;
                        let src_frame =
                            s.source_in as f64 + elapsed * (s.speed_milli as f64 / 1000.0);
                        AudioSrc::Media { path: path.clone(), start_sec: src_frame / fps_v }
                    }
                    other => other.clone(),
                };
                AudioLayer {
                    src,
                    speed_milli: s.speed_milli,
                    gain_db: s.gain_db,
                    fade_in: s.fade_in,
                    fade_out: s.fade_out,
                    fade_curve: s.fade_curve,
                    clip_start: s.clip_start,
                    clip_end: s.end.as_i64(),
                    eq: s.eq.clone(),
                }
            })
            .collect();
        layers.sort_by_key(|l| l.speed_milli);
        let seg = AudioSeg { start: a.as_i64(), frames: (b - a).as_i64(), layers };
        if let Some(last) = out.last_mut()
            && last.layers == seg.layers
        {
            last.frames += seg.frames;
            continue;
        }
        out.push(seg);
    }
    out
}

/// Keeps only the [start, end) frame range of the audio segments, advancing
/// media layers' source times by the frames cut from the left.
fn slice_audio(segs: &[AudioSeg], start: Frame, end: Frame, fps_v: f64) -> Vec<AudioSeg> {
    let (r0, r1) = (start.as_i64(), end.as_i64());
    let mut out = Vec::new();
    let mut cursor = 0i64;
    for seg in segs {
        let s0 = cursor;
        let s1 = cursor + seg.frames;
        cursor = s1;
        let a = r0.max(s0);
        let b = r1.min(s1);
        if b <= a {
            continue;
        }
        let cut = (a - s0) as f64;
        let layers = seg
            .layers
            .iter()
            .map(|l| {
                let src = match &l.src {
                    AudioSrc::Media { path, start_sec } => AudioSrc::Media {
                        path: path.clone(),
                        start_sec: start_sec
                            + cut * (l.speed_milli as f64 / 1000.0) / fps_v.max(1.0),
                    },
                    other => other.clone(),
                };
                AudioLayer { src, ..l.clone() }
            })
            .collect();
        out.push(AudioSeg { start: a, frames: b - a, layers });
    }
    out
}

fn fps_value(fps: &str) -> f64 {
    let (n, d) = fps.split_once('/').unwrap_or((fps, "1"));
    let n: f64 = n.parse().unwrap_or(30.0);
    let d: f64 = d.parse().unwrap_or(1.0);
    if d == 0.0 { 30.0 } else { n / d }
}

/// Audio half of the graph: sine/silence/media sources per layer, pitch-
/// preserving atempo for speed changes, exact trim, amix of stacked layers,
/// then concat into [aout]. `media_index` maps a file path to its ffmpeg
/// input number; layers whose file has no audio stream read as silence.
fn audio_graph(
    segs: &[AudioSeg],
    fps: &str,
    media_index: &std::collections::HashMap<String, usize>,
    media_has_audio: &std::collections::HashMap<String, bool>,
) -> String {
    let fps_v = fps_value(fps);
    let mut parts = Vec::with_capacity(segs.len() * 2 + 1);
    for (i, seg) in segs.iter().enumerate() {
        let end_sample = (seg.frames as f64 * 48_000.0 / fps_v).round() as i64;
        if seg.layers.is_empty() {
            parts.push(format!(
                "anullsrc=r=48000:cl=mono,atrim=end_sample={end_sample},asetpts=PTS-STARTPTS[a{i}]"
            ));
            continue;
        }
        let mut layer_labels = String::new();
        for (k, layer) in seg.layers.iter().enumerate() {
            let speed = (layer.speed_milli as f64 / 1000.0).clamp(0.5, 100.0);
            let tempo = if (speed - 1.0).abs() < f64::EPSILON {
                String::new()
            } else {
                // atempo changes tempo without changing pitch: the point of #29.
                format!(",atempo={speed}")
            };
            let source = match &layer.src {
                AudioSrc::Sine(f) => format!(
                    "sine=frequency={f}:sample_rate=48000:duration={}",
                    seg.frames as f64 * speed / fps_v + 1.0
                ),
                AudioSrc::Media { path, start_sec } => {
                    match (media_index.get(path), media_has_audio.get(path)) {
                        (Some(idx), Some(true)) => {
                            let end_sec = start_sec + seg.frames as f64 * speed / fps_v + 0.1;
                            format!(
                                "[{idx}:a]atrim=start={start_sec:.3}:end={end_sec:.3},asetpts=PTS-STARTPTS,aresample=48000"
                            )
                        }
                        _ => "anullsrc=r=48000:cl=mono".to_string(),
                    }
                }
                AudioSrc::Silent => "anullsrc=r=48000:cl=mono".to_string(),
            };
            // Channel strip: static gain plus clip fades as afade windows
            // positioned on the segment's local timeline.
            let mut strip = String::new();
            if layer.gain_db.abs() > 1e-3 {
                strip.push_str(&format!(",volume={}dB", layer.gain_db));
            }
            let fps_f = fps_v.max(1.0);
            let len = seg.frames as f64;
            // ffmpeg afade: `d=` is the fade DURATION; the curve shape is the
            // separate `curve=` option. Map the clip's fade_curve onto it so
            // Linear/Equal-power/Smooth match the Android exporter:
            // linear=tri (ffmpeg default, omitted), equal=qsin (sin curve,
            // mirrors Android's sin(t*pi/2)), smooth=desi (S-sigmoid).
            let curve_opt = match layer.fade_curve {
                1 => ":curve=qsin",
                2 => ":curve=desi",
                _ => "",
            };
            if layer.fade_in > 0 {
                let lo = (layer.clip_start - seg.start).max(0) as f64;
                let hi = ((layer.clip_start + layer.fade_in - seg.start) as f64).min(len);
                if hi > lo {
                    strip.push_str(&format!(
                        ",afade=t=in:st={:.4}:d={:.4}{}",
                        lo / fps_f,
                        (hi - lo) / fps_f,
                        curve_opt
                    ));
                }
            }
            if layer.fade_out > 0 {
                let lo = ((layer.clip_end - layer.fade_out - seg.start) as f64).max(0.0);
                let hi = ((layer.clip_end - seg.start) as f64).min(len);
                if hi > lo {
                    strip.push_str(&format!(
                        ",afade=t=out:st={:.4}:d={:.4}{}",
                        lo / fps_f,
                        (hi - lo) / fps_f,
                        curve_opt
                    ));
                }
            }
            for band in &layer.eq {
                if band.gain_db.abs() > 0.05 {
                    strip.push_str(&format!(
                        ",equalizer=f={:.1}:t=q:w={:.3}:g={:.1}",
                        band.freq_hz.clamp(20.0, 20000.0),
                        band.q.max(0.05),
                        band.gain_db.clamp(-40.0, 40.0)
                    ));
                }
            }
            let label = if seg.layers.len() == 1 { format!("a{i}") } else { format!("l{i}_{k}") };
            parts.push(format!(
                "{source}{tempo},atrim=end_sample={end_sample},asetpts=PTS-STARTPTS{strip}[{label}]"
            ));
            layer_labels.push_str(&format!("[{label}]"));
        }
        if seg.layers.len() > 1 {
            parts.push(format!(
                "{layer_labels}amix=inputs={}:duration=longest:normalize=0[a{i}]",
                seg.layers.len()
            ));
        }
    }
    let labels: String = (0..segs.len()).map(|i| format!("[a{i}]")).collect();
    parts.push(format!("{labels}concat=n={}:v=0:a=1[aout]", segs.len()));
    parts.join(";")
}

/// Builds the `-filter_complex` graph: one frame-exact color source per segment,
/// spliced with concat.
fn source_expr(
    seg: &Segment,
    fps: &str,
    width: u32,
    height: u32,
    font: Option<&std::path::Path>,
) -> String {
    let d = seg.frames + 1; // one extra frame, trimmed exactly below
    match seg.generator {
        Some(Generator::Solid { r, g, b }) => {
            format!("color=c=0x{r:02x}{g:02x}{b:02x}:s={width}x{height}:r={fps}:d={d}")
        }
        Some(Generator::Bars) => format!("smptebars=s={width}x{height}:r={fps}:d={d}"),
        Some(Generator::Gradient { from, to, angle_deg }) => {
            let (r0, g0, b0) = from;
            let (r1, g1, b1) = to;
            // gradients rotates over time by default; speed=0 freezes it.
            // angle is applied by rotating the plane later; for now the
            // orientation is exposed through the source's own gradient axis.
            let _ = angle_deg;
            format!(
                // Fixed seed: a random gradient would make exports differ run to run.
                "gradients=s={width}x{height}:r={fps}:d={d}:c0=0x{r0:02x}{g0:02x}{b0:02x}:c1=0x{r1:02x}{g1:02x}{b1:02x}:speed=0:seed=1"
            )
        }
        Some(Generator::Noise { seed, strength }) => format!(
            "nullsrc=s={width}x{height}:r={fps}:d={d},format=gray,geq=lum='128+(mod(X*7919+Y*104729+N*15485863+{seed}*2654435761,256)-128)*{strength}/100',format=yuv420p"
        ),
        Some(Generator::Timecode) => {
            let fps_int = fps
                .split('/')
                .next()
                .and_then(|n| n.parse::<i64>().ok())
                .zip(fps.split('/').nth(1).and_then(|n| n.parse::<i64>().ok()))
                .map(|(n, dd)| (n as f64 / dd as f64).round().max(1.0) as i64)
                .unwrap_or(30);
            let tc = timecode_at(seg.start, fps_int).replace(':', "\\:");
            let font = font.map(|f| f.display().to_string()).unwrap_or_default();
            let size = (height / 8).max(12);
            format!(
                "color=c=black:s={width}x{height}:r={fps}:d={d},drawtext=fontfile={font}:fontsize={size}:fontcolor=white:x=(w-text_w)/2:y=(h-text_h)/2:timecode='{tc}':rate={fps_int}"
            )
        }
        Some(Generator::Counter { start, step }) => {
            let step = step.max(1);
            let font = font.map(|f| f.display().to_string()).unwrap_or_default();
            let size = (height / 8).max(12);
            format!(
                "color=c=black:s={width}x{height}:r={fps}:d={d},drawtext=fontfile={font}:fontsize={size}:fontcolor=white:x=(w-text_w)/2:y=(h-text_h)/2:text='%{{eif\\:trunc(n/{step})+{start}\\:d}}'"
            )
        }
        Some(Generator::Sine { .. }) => {
            // Audio-only generator: the video plane is black.
            format!("color=c=black:s={width}x{height}:r={fps}:d={d}")
        }
        None => {
            let (r, g, b) = seg.color;
            format!("color=c=0x{r:02x}{g:02x}{b:02x}:s={width}x{height}:r={fps}:d={d}")
        }
    }
}

/// Alpha expression (0..255) for a clip's masks, intersected. Rect and
/// ellipse are analytic; freeform uses a feathered half-plane test per
/// edge (exact for convex polygons); luma/color key on pixel values.
/// None = no expressible mask.
fn mask_alpha_expr(masks: &[Mask], width: u32, height: u32) -> Option<String> {
    let (w, h) = (width as f64, height as f64);
    let mut parts: Vec<String> = Vec::new();
    for m in masks {
        let feather = (m.feather_px as f64).max(0.5);
        let mut a = match &m.shape {
            MaskShape::Rect { x, y, w: mw, h: mh } => {
                let (x0, x1, y0, y1) = (
                    (*x as f64) * w,
                    ((*x + *mw) as f64) * w,
                    ((*y as f64) * h),
                    ((*y + *mh) as f64) * h,
                );
                format!(
                    "clip(0.5-(max(max({x0:.1}-X\\,X-{x1:.1})\\,max({y0:.1}-Y\\,Y-{y1:.1})))/{feather:.1}\\,0\\,1)*255"
                )
            }
            MaskShape::Ellipse { cx, cy, rx, ry } => {
                let (ex, ey) = (((*rx as f64) * w).max(1.0), ((*ry as f64) * h).max(1.0));
                let soft = ex.min(ey);
                format!(
                    "clip(0.5-((sqrt(pow((X-{:.1})/{ex:.1}\\,2)+pow((Y-{:.1})/{ey:.1}\\,2))-1.0)*{soft:.1})/{feather:.1}\\,0\\,1)*255",
                    (*cx as f64) * w,
                    (*cy as f64) * h
                )
            }
            MaskShape::Freeform { points } => {
                // Half-plane intersection: alpha is the min over edges of a
                // feathered inside test (exact for convex polygons, the
                // common hand-drawn case; orientation from signed area).
                if points.len() < 3 {
                    continue;
                }
                let px: Vec<(f64, f64)> =
                    points.iter().map(|(x, y)| ((*x as f64) * w, (*y as f64) * h)).collect();
                let mut area2 = 0.0;
                for i in 0..px.len() {
                    let (x1, y1) = px[i];
                    let (x2, y2) = px[(i + 1) % px.len()];
                    area2 += x1 * y2 - x2 * y1;
                }
                let orient = if area2 >= 0.0 { 1.0 } else { -1.0 };
                let mut exprs: Vec<String> = Vec::new();
                for i in 0..px.len() {
                    let (x1, y1) = px[i];
                    let (x2, y2) = px[(i + 1) % px.len()];
                    let len = ((x2 - x1) * (x2 - x1) + (y2 - y1) * (y2 - y1)).sqrt();
                    if len < 0.001 {
                        continue;
                    }
                    exprs.push(format!(
                        "clip(0.5+{orient:.0}*(({x2:.1}-{x1:.1})*(Y-{y1:.1})-({y2:.1}-{y1:.1})*(X-{x1:.1}))/({len:.1}*{feather:.1})\\,0\\,1)"
                    ));
                }
                if exprs.is_empty() {
                    continue;
                }
                let mut a = exprs.into_iter();
                let mut combined = a.next().unwrap();
                for e in a {
                    combined = format!("min({combined}\\,{e})");
                }
                format!("({combined})*255")
            }
            MaskShape::Luma { min, max } => {
                let (lo, hi) = (
                    (*min as f64 * 255.0).min(*max as f64 * 255.0),
                    (*max as f64 * 255.0).max(*min as f64 * 255.0),
                );
                let soft = (m.feather_px as f64).max(1.0);
                // geq has no lum() in RGB formats; compute luma from r/g/b.
                let lum = "(r(X\\,Y)*0.299+g(X\\,Y)*0.587+b(X\\,Y)*0.114)";
                format!(
                    "clip(({lum}-{lo:.1})/{soft:.1}\\,0\\,1)*clip(({hi:.1}-{lum})/{soft:.1}\\,0\\,1)*255"
                )
            }
            MaskShape::Color { key_rgb, tolerance } => {
                let soft = (((m.feather_px as f64) / 255.0).max((*tolerance as f64) * 0.5 + 0.01))
                    .max(0.02);
                let (kr, kg, kb) = (key_rgb[0] as f64, key_rgb[1] as f64, key_rgb[2] as f64);
                format!(
                    "clip(1-(sqrt(pow(r(X\\,Y)/255-{kr:.3}\\,2)+pow(g(X\\,Y)/255-{kg:.3}\\,2)+pow(b(X\\,Y)/255-{kb:.3}\\,2))-{tol:.3})/{soft:.3}\\,0\\,1)*255",
                    tol = *tolerance as f64
                )
            }
        };
        if m.invert {
            a = format!("255-({a})");
        }
        parts.push(a);
    }
    match parts.len() {
        0 => None,
        1 => Some(parts.into_iter().next().unwrap()),
        _ => {
            let mut acc = parts.into_iter();
            let mut expr = acc.next().unwrap();
            for p in acc {
                expr = format!("min({expr}\\,{p})");
            }
            Some(expr)
        }
    }
}

/// ffmpeg filters for a clip's one-tap effects. Applied on a full frame of
/// `width`x`height`; Shake jitters a slightly-smaller crop window in time.
fn effect_filters(
    effects: &[freecuts_core::compositing::ClipEffect],
    width: u32,
    height: u32,
) -> String {
    use freecuts_core::compositing::ClipEffect::*;
    let mut out = String::new();
    for e in effects {
        match e {
            Shake => {
                let (w, h) = (width.saturating_sub(24).max(2), height.saturating_sub(24).max(2));
                out.push_str(&format!(
                    ",crop={w}:{h}:12+10*sin(t*45):12+10*cos(t*33),scale={width}:{height}"
                ));
            }
            Glitch => out.push_str(",rgbashift=rh=8:bh=-8"),
            Vignette => out.push_str(",vignette=PI/5"),
            Blur => out.push_str(",gblur=sigma=10"),
        }
    }
    out
}

/// Fit chain for a base segment: rotation, then scale/position into the
/// export frame (pad to an oversized canvas, crop back — offsets stay
/// non-negative even when the clip center sits at a frame edge).
fn fit_expr(seg: &Segment, fps: &str, width: u32, height: u32) -> String {
    let t = seg.transform;
    let crop = match seg.crop {
        Some(c) => format!("crop=iw*{:.4}:ih*{:.4}:iw*{:.4}:ih*{:.4},", c.w, c.h, c.x, c.y),
        None => String::new(),
    };
    let flip =
        format!("{}{}", if t.flip_h { "hflip," } else { "" }, if t.flip_v { "vflip," } else { "" });
    let rot = if t.rotation_deg.abs() > 0.001 {
        format!("rotate={:.4}:ow=iw:oh=ih,{flip}", t.rotation_deg.to_radians())
    } else {
        flip
    };
    let rot = format!("{crop}{rot}");
    if (t.scale - 1.0).abs() < f32::EPSILON
        && (t.position[0] - 0.5).abs() < f32::EPSILON
        && (t.position[1] - 0.5).abs() < f32::EPSILON
        && (t.size[0] - 1.0).abs() < f32::EPSILON
        && (t.size[1] - 1.0).abs() < f32::EPSILON
    {
        return format!(
            "{rot}scale={width}:{height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,setsar=1{effects},fps={fps}",
            effects = effect_filters(&seg.effects, width, height)
        );
    }
    let sw = ((width as f64 * t.size[0] as f64 * t.scale as f64).round() as i64).clamp(2, 16384);
    let sh = ((height as f64 * t.size[1] as f64 * t.scale as f64).round() as i64).clamp(2, 16384);
    let px = (t.position[0] as f64 * width as f64).clamp(0.0, width as f64);
    let py = (t.position[1] as f64 * height as f64).clamp(0.0, height as f64);
    format!(
        "{rot}scale={sw}:{sh}:force_original_aspect_ratio=decrease,setsar=1,pad={}:{}:({px:.0}-(iw/2)+({sw}/2)):({py:.0}-(ih/2)+({sh}/2)),crop={width}:{height}:{}:{}{effects},fps={fps}",
        width as i64 + sw,
        height as i64 + sh,
        sw / 2,
        sh / 2,
        effects = effect_filters(&seg.effects, width, height)
    )
}

/// Base-segment opacity/mask premultiply (the base composites over black).
/// Piecewise-linear expression for a keyframed property at clip frame
/// (clip_offset + `var`); holds the first/last key outside its span.
fn key_expr(keys: &[(i64, f32)], clip_offset: i64, var: &str) -> String {
    let f = format!("({clip_offset}+{var})");
    let last = keys.last().copied().unwrap_or((0, 1.0));
    let mut expr = format!("{:.4}", last.1 as f64);
    for pair in keys.windows(2).rev() {
        let (f0, v0) = (pair[0].0 as f64, pair[0].1 as f64);
        let (f1, v1) = (pair[1].0 as f64, pair[1].1 as f64);
        let slope = if (f1 - f0).abs() < 1.0 { 0.0 } else { (v1 - v0) / (f1 - f0) };
        expr = format!("if(lt({f}\\,{f1:.0})\\,{v0:.4}+({f}-{f0:.0})*{slope:.6}\\,{expr})");
    }
    let first = keys.first().copied().unwrap_or((0, 1.0));
    format!("if(lt({f}\\,{:.0})\\,{:.4}\\,{expr})", first.0, first.1 as f64)
}

fn opacity_mask_expr(seg: &Segment, width: u32, height: u32) -> String {
    let mut parts: Vec<String> = Vec::new();
    if seg.opacity < 0.999 {
        let op = seg.opacity.clamp(0.0, 1.0);
        parts.push(format!(
            "format=rgb24,geq=r='r(X\\,Y)*{op:.3}':g='g(X\\,Y)*{op:.3}':b='b(X\\,Y)*{op:.3}',format=yuv420p"
        ));
    }
    if let Some(a) = mask_alpha_expr(&seg.masks, width, height) {
        parts.push(format!(
            "format=rgba,geq=r='r(X\\,Y)*({a})/255':g='g(X\\,Y)*({a})/255':b='b(X\\,Y)*({a})/255':a='255',format=yuv420p"
        ));
    }
    if let Some(keys) = &seg.opacity_keys {
        let anim = key_expr(keys, seg.clip_offset, "N");
        // Base track has nothing to composite against: dim the RGB instead
        // (the final yuv conversion would drop a set alpha).
        parts.push(format!(
            "format=rgb24,geq=r='r(X\\,Y)*({anim})':g='g(X\\,Y)*({anim})':b='b(X\\,Y)*({anim})',format=yuv420p"
        ));
    }
    if parts.is_empty() { String::new() } else { format!(",{}", parts.join(",")) }
}

/// ffmpeg `blend` mode for a core blend mode (None = plain alpha overlay).
fn blend_mode_name(m: BlendMode) -> Option<&'static str> {
    use BlendMode::*;
    Some(match m {
        Multiply => "multiply",
        Screen => "screen",
        Overlay => "overlay",
        Darken => "darken",
        Lighten => "lighten",
        Difference => "difference",
        Exclusion => "exclusion",
        Subtract => "subtract",
        ColorBurn | LinearBurn => "burn",
        ColorDodge => "dodge",
        LinearDodge => "addition",
        SoftLight => "softlight",
        HardLight => "hardlight",
        Divide => "divide",
        VividLight => "vividlight",
        LinearLight => "linearlight",
        PinLight => "pinlight",
        HardMix => "hardmix",
        // Per-channel approximations of the luminance-pick modes.
        DarkerColor => "darken",
        LighterColor => "lighten",
        // Dissolve/Hue/Saturation have no ffmpeg blend equivalent; they
        // composite as Normal (documented fallback).
        _ => return None,
    })
}

fn filter_graph(
    segments: &[Segment],
    fps: &str,
    width: u32,
    height: u32,
    font: Option<&std::path::Path>,
    media_index: &std::collections::HashMap<String, usize>,
) -> String {
    let fps_v = fps_value(fps);
    let mut parts = Vec::with_capacity(segments.len() + 1);
    for (i, seg) in segments.iter().enumerate() {
        let speed = seg.speed_milli as f64 / 1000.0;
        // Speed: advance source time by the speed factor, then resample back
        // to project fps. Slowing down interpolates frames optically
        // (minterpolate); speeding up drops frames.
        let retime = if (speed - 1.0).abs() < f64::EPSILON {
            String::new()
        } else if speed < 1.0 {
            format!(
                ",setpts=PTS/{speed},minterpolate=fps={fps}:mi_mode=mci:mc_mode=aobmc:me_mode=bidir:vsbmc=1"
            )
        } else {
            format!(",setpts=PTS/{speed},fps={fps}")
        };
        let fit = fit_expr(seg, fps, width, height);
        let chain = match (
            &seg.media_path,
            media_index.get(seg.media_path.as_deref().unwrap_or("")),
        ) {
            (Some(path), Some(idx)) => {
                let idx = *idx;
                if let Some(frozen) =
                    seg.freeze_frame.filter(|_| media_kind(path) == MediaKind::Video)
                {
                    // Hold one source frame for the whole segment.
                    format!(
                        "[{idx}:v]trim=start_frame={frozen}:end_frame={},setpts=PTS-STARTPTS,{fit},loop=loop=-1:size=1:start=0",
                        frozen + 1
                    )
                } else if media_kind(path) == MediaKind::Image {
                    // Looped image input: one still, held for the segment.
                    format!("[{idx}:v]setpts=PTS-STARTPTS,{fit}")
                } else {
                    // Video: trim the window this segment plays (source-in plus
                    // frames already elapsed in the clip, at playback speed),
                    // optionally reverse it, then fit the export frame.
                    let src_start =
                        (seg.source_in as f64 + seg.clip_offset as f64 * speed).round() as i64;
                    let src_frames = ((seg.frames as f64 * speed).round() as i64).max(1);
                    let reverse = if seg.reversed { ",reverse" } else { "" };
                    let pad_secs = seg.frames as f64 / fps_v.max(1.0) + 1.0;
                    format!(
                        "[{idx}:v]trim=start_frame={src_start}:end_frame={}{reverse},setpts=PTS-STARTPTS,tpad=stop_mode=clone:stop_duration={pad_secs:.3},{fit}",
                        src_start + src_frames
                    )
                }
            }
            _ => format!("{},{fit}", source_expr(seg, fps, width, height, font)),
        };
        // Retime applies to generator and video-media segments; a frozen
        // frame and a still image have no frame rate to remap.
        let is_still = seg.freeze_frame.is_some()
            || matches!(&seg.media_path, Some(p) if media_kind(p) == MediaKind::Image);
        let retime = if is_still { String::new() } else { retime };
        let om = opacity_mask_expr(seg, width, height);
        parts.push(format!(
            "{chain}{retime}{om},trim=end_frame={},setpts=PTS-STARTPTS[v{i}]",
            seg.frames
        ));
    }
    // Splice the segments: a plain concat, except at clip heads that carry a
    // transition. There the accumulated stream holds its last frame for the
    // transition window while the incoming clip crossfades in over it (xfade
    // needs overlapping inputs; the hold keeps the timeline length exact).
    let mut acc = "v0".to_string();
    let mut acc_frames = segments[0].frames;
    for (i, seg) in segments.iter().enumerate().skip(1) {
        match seg.transition_in {
            Some((kind, d)) if d > 0 && d < acc_frames && d < seg.frames => {
                let dur = d as f64 / fps_v.max(1.0);
                let offset = acc_frames as f64 / fps_v.max(1.0);
                parts.push(format!("[{acc}]tpad=stop_mode=clone:stop_duration={dur:.4}[accp{i}]"));
                parts.push(format!(
                    "[accp{i}][v{i}]xfade=transition={}:duration={dur:.4}:offset={offset:.4}[x{i}]",
                    xfade_kind(kind)
                ));
                acc = format!("x{i}");
            }
            _ => {
                parts.push(format!("[{acc}][v{i}]concat=n=2:v=1:a=0[c{i}]"));
                acc = format!("c{i}");
            }
        }
        acc_frames += seg.frames;
    }
    parts.push(format!("[{acc}]null[out]"));
    parts.join(";")
}

/// ffmpeg xfade transition for a template transition kind.
fn xfade_kind(kind: freecuts_core::template::TransitionKind) -> &'static str {
    use freecuts_core::template::TransitionKind::*;
    match kind {
        Dissolve => "fade",
        Wipe => "wipeleft",
        Zoom => "zoomin",
        Glitch => "pixelize",
        LightLeak => "fadegrays",
        LumaWipe => "horzopen",
        ClockWipe => "radial",
        Flash => "fadewhite",
        PushUp => "slideup",
        Diamond => "circleopen",
        Checker => "pixelize",
        Burn => "hblur",
    }
}

/// (contrast, brightness, saturation, gamma, hue degrees, shadow RGB tint)
/// for one named look at full strength; strength lerps toward neutral.
fn look_params(f: ColorFilter) -> (f64, f64, f64, f64, f64, (f64, f64, f64)) {
    use ColorFilter::*;
    match f {
        Vintage => (1.05, 0.02, 0.75, 1.0, -5.0, (0.08, 0.02, -0.06)),
        Noir => (1.18, -0.03, 0.0, 1.0, 0.0, (0.0, 0.0, 0.0)),
        Warm => (1.03, 0.01, 1.05, 1.0, 0.0, (0.12, 0.04, -0.08)),
        Cool => (1.03, 0.0, 1.02, 1.0, 0.0, (-0.08, -0.02, 0.12)),
        Fade => (0.88, 0.08, 0.9, 1.05, 0.0, (0.02, 0.02, 0.02)),
        Punch => (1.2, 0.0, 1.35, 1.0, 0.0, (0.0, 0.0, 0.0)),
        Cinematic => (1.12, -0.01, 0.95, 1.0, -4.0, (0.03, -0.02, -0.02)),
        Dreamy => (0.95, 0.05, 1.05, 1.1, 0.0, (0.02, 0.0, 0.03)),
        Retro => (1.05, 0.02, 0.8, 1.05, 8.0, (0.06, 0.02, -0.04)),
        Neon => (1.15, 0.0, 1.5, 1.0, -10.0, (0.04, -0.06, 0.08)),
        Mono => (1.08, 0.0, 0.0, 1.0, 0.0, (0.0, 0.0, 0.0)),
        Summer => (1.06, 0.04, 1.25, 1.0, 0.0, (0.06, 0.03, -0.04)),
        Cyberpunk => (1.1, 0.0, 1.4, 1.0, 15.0, (0.05, -0.08, 0.1)),
        Portrait => (1.02, 0.03, 1.05, 1.02, 0.0, (0.04, 0.01, -0.02)),
        Film => (1.08, 0.01, 0.9, 1.0, 0.0, (0.04, 0.0, -0.03)),
        Moody => (1.18, -0.05, 0.9, 1.0, 0.0, (0.0, 0.0, 0.02)),
        Sunset => (1.08, 0.02, 1.1, 1.0, -3.0, (0.12, 0.03, -0.08)),
        Arctic => (1.05, 0.02, 1.05, 1.0, 0.0, (-0.06, 0.0, 0.1)),
        Emerald => (1.08, 0.0, 1.15, 1.0, 10.0, (-0.05, 0.1, -0.03)),
        Rose => (1.04, 0.02, 1.1, 1.0, 0.0, (0.1, -0.02, -0.05)),
        Coffee => (1.05, 0.02, 0.9, 1.0, 0.0, (0.08, 0.01, -0.06)),
        Chrome => (1.25, 0.02, 0.15, 1.0, 0.0, (0.0, 0.0, 0.02)),
        Dreamcore => (0.95, 0.06, 1.2, 1.08, 6.0, (0.03, 0.0, 0.05)),
        Lomo => (1.15, -0.02, 1.2, 1.05, 0.0, (0.06, 0.02, -0.04)),
        Matrix => (1.1, -0.02, 1.2, 1.0, -18.0, (-0.06, 0.12, -0.04)),
        Amber => (1.06, 0.02, 1.08, 1.0, 0.0, (0.14, 0.05, -0.1)),
        Glacier => (1.04, 0.02, 1.05, 1.0, 0.0, (-0.04, 0.02, 0.14)),
        Cocoa => (1.05, 0.01, 0.95, 1.0, 0.0, (0.07, 0.01, -0.05)),
        Lavender => (1.03, 0.02, 1.05, 1.0, 4.0, (0.05, -0.02, 0.08)),
        Citrus => (1.08, 0.03, 1.3, 1.0, -6.0, (0.06, 0.04, -0.03)),
        Steel => (1.15, 0.0, 0.55, 1.0, 0.0, (-0.02, -0.01, 0.03)),
        Sangria => (1.08, 0.0, 1.15, 1.0, -8.0, (0.1, -0.04, -0.02)),
        Jade => (1.06, 0.01, 1.15, 1.0, 12.0, (-0.04, 0.08, 0.0)),
        Sakura => (1.02, 0.04, 1.12, 1.05, 3.0, (0.08, 0.0, -0.03)),
        Cobalt => (1.08, 0.0, 1.12, 1.0, -6.0, (-0.05, -0.02, 0.12)),
        Rust => (1.1, 0.0, 1.05, 1.0, -4.0, (0.11, 0.02, -0.07)),
        Moss => (1.05, -0.01, 1.05, 1.0, 8.0, (-0.03, 0.08, -0.04)),
        Denim => (1.08, -0.01, 1.05, 1.0, -2.0, (-0.04, -0.01, 0.07)),
        Peach => (1.03, 0.04, 1.12, 1.05, 2.0, (0.09, 0.03, -0.05)),
        Plum => (1.06, 0.0, 1.12, 1.0, 6.0, (0.07, -0.03, 0.06)),
        Sand => (1.04, 0.03, 0.92, 1.0, 0.0, (0.08, 0.04, -0.05)),
        Forest => (1.08, -0.02, 1.12, 1.0, 10.0, (-0.04, 0.09, -0.02)),
        Ice => (1.05, 0.03, 1.02, 1.0, 0.0, (-0.05, 0.01, 0.13)),
        Lava => (1.12, 0.01, 1.25, 1.0, -10.0, (0.13, -0.02, -0.08)),
        Storm => (1.14, -0.02, 0.85, 1.0, 0.0, (-0.03, -0.02, 0.04)),
        Tangerine => (1.06, 0.03, 1.28, 1.0, -4.0, (0.1, 0.04, -0.06)),
        Opal => (1.02, 0.04, 1.08, 1.06, 5.0, (0.03, 0.02, 0.05)),
        Onyx => (1.2, -0.04, 0.35, 1.0, 0.0, (0.0, 0.0, 0.0)),
        Sage => (1.04, 0.02, 1.0, 1.0, 6.0, (-0.02, 0.06, -0.01)),
        Rubine => (1.08, 0.01, 1.2, 1.0, -12.0, (0.11, -0.03, -0.01)),
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// One filter-chain step per ffmpeg filter, neutral steps omitted.
fn look_filters(f: ColorFilter, strength: f32) -> Vec<String> {
    let t = (strength as f64).clamp(0.0, 1.0);
    let (c, b, s, g, h, (rs, gs, bs)) = look_params(f);
    let mut out = vec![format!(
        "eq=contrast={:.3}:brightness={:.3}:saturation={:.3}:gamma={:.3}",
        lerp(1.0, c, t),
        lerp(0.0, b, t),
        lerp(1.0, s, t),
        lerp(1.0, g, t)
    )];
    let hue = lerp(0.0, h, t);
    if hue.abs() > 0.01 {
        out.push(format!("hue=h={hue:.2}"));
    }
    let (rs, gs, bs) = (lerp(0.0, rs, t), lerp(0.0, gs, t), lerp(0.0, bs, t));
    if rs.abs() > 0.005 || gs.abs() > 0.005 || bs.abs() > 0.005 {
        out.push(format!("colorbalance=rs={rs:.3}:gs={gs:.3}:bs={bs:.3}"));
    }
    out
}

fn drawtext_color(raw: &Option<String>) -> String {
    match raw.as_deref() {
        Some(v) if v.starts_with('#') && v.len() == 7 => {
            format!("0x{}", v[1..].to_ascii_uppercase())
        }
        Some(v) if v.chars().all(|c| c.is_ascii_alphabetic()) && !v.is_empty() => {
            v.to_ascii_lowercase()
        }
        _ => "white".to_string(),
    }
}

/// geq expressions for HSL Hue/Saturation blending on an hstacked frame
/// (left half = base, right half = top at X+W/2). Hue mode takes the top
/// pixel's hue with the base pixel's saturation/lightness; Saturation mode
/// the reverse. `eff` (0..1, opacity × mask) mixes result over base, which
/// also makes a disabled `enable` window pass the base half through.
/// Generates ffmpeg geq expressions for HSL blend modes. Returns (r, g, b)
/// expressions that mix base and top pixels based on opacity and mask.
/// Generates ffmpeg geq expressions for HSL blend modes on an hstacked frame
/// (left half = base, right half = top at X+W/2). Hue mode takes the top
/// pixel's hue with the base pixel's saturation/lightness; Saturation mode
/// the reverse. `eff` (0..1, opacity × mask) mixes result over base.
fn hsl_blend_exprs(hue_mode: bool, eff: &str) -> (String, String, String) {
    fn mx(a: &str, b: &str, c: &str) -> String {
        format!("max({a}\\,max({b}\\,{c}))")
    }
    fn mn(a: &str, b: &str, c: &str) -> String {
        format!("min({a}\\,min({b}\\,{c}))")
    }
    fn hue(r: &str, g: &str, b: &str) -> String {
        let (mx, mn) = (mx(r, g, b), mn(r, g, b));
        let d = format!("({mx}-{mn})");
        format!(
            "mod(if(eq({d}\\,0)\\,0\\,if(eq({mx}\\,{r})\\,60*mod(({g}-{b})/{d}\\,6)\\,if(eq({mx}\\,{g})\\,60*(({b}-{r})/{d}+2)\\,60*(({r}-{g})/{d}+4))))+360\\,360)"
        )
    }
    fn sat(r: &str, g: &str, b: &str) -> String {
        let (mx, mn) = (mx(r, g, b), mn(r, g, b));
        let d = format!("({mx}-{mn})");
        let sum = format!("({mx}+{mn})");
        format!("if(eq({d}\\,0)\\,0\\,if(lte({sum}\\,255)\\,{d}/{sum}\\,{d}/(510-{sum})))")
    }
    let (br, bg, bb) = ("r(X\\,Y)", "g(X\\,Y)", "b(X\\,Y)");
    let (tr, tg, tb) = ("r(X+W/2\\,Y)", "g(X+W/2\\,Y)", "b(X+W/2\\,Y)");
    let h = if hue_mode { hue(tr, tg, tb) } else { hue(br, bg, bb) };
    let s = if hue_mode { sat(br, bg, bb) } else { sat(tr, tg, tb) };
    let l = format!("(({}+{})/2)", mx(br, bg, bb), mn(br, bg, bb));
    let chroma = format!("(1-abs(2*({l})/255-1))*({s})*255");
    let xc = format!("({chroma})*(1-abs(mod(({h})/60\\,2)-1))");
    let m = format!("(({l})-({chroma})/2)");
    let sector = |vals: [&str; 6]| -> String {
        format!(
            "if(lt({h}\\,60)\\,{}+({m})\\,if(lt({h}\\,120)\\,{}+({m})\\,if(lt({h}\\,180)\\,{}+({m})\\,if(lt({h}\\,240)\\,{}+({m})\\,if(lt({h}\\,300)\\,{}+({m})\\,{}+({m}))))))",
            vals[0], vals[1], vals[2], vals[3], vals[4], vals[5]
        )
    };
    let c = chroma.as_str();
    let x = xc.as_str();
    let chan = |vals: [&str; 6], base: &str| -> String {
        format!("({})*({eff})+({base})*(1-({eff}))", sector(vals))
    };
    (
        chan([c, x, "0", "0", x, c], br),
        chan([x, c, c, x, "0", "0"], bg),
        chan(["0", "0", x, c, c, x], bb),
    )
}

/// Builds one overlay clip's chain (source -> fit -> retime -> opacity/
/// mask -> timeline offset), without its output label. Media files are
/// registered in `media_inputs` in first-use order so the caller can wire
/// them as inputs 1.. of the pass-2 command.
#[allow(clippy::too_many_arguments)]
fn overlay_clip_chain(
    clip: &freecuts_core::Clip,
    win_start: i64,
    win_frames: i64,
    start_sec: f64,
    fps: &str,
    width: u32,
    height: u32,
    font: Option<&std::path::Path>,
    media_inputs: &mut MediaInputs,
) -> String {
    let fps_v = fps_value(fps);
    let speed = clip.speed_milli as f64 / 1000.0;
    let elapsed = (win_start - clip.start.as_i64()).max(0);
    let kind = clip.media_path.as_deref().map(media_kind);
    let mut chain = match (&clip.media_path, kind) {
        (Some(path), Some(MediaKind::Video)) => {
            let pos = match media_inputs.iter().position(|(p, _)| p == path) {
                Some(i) => i,
                None => {
                    media_inputs.push((path.clone(), MediaKind::Video));
                    media_inputs.len() - 1
                }
            };
            let idx = pos + 1;
            if let Some(frozen) = clip.freeze_frame {
                let f = frozen.as_i64();
                format!(
                    "[{idx}:v]trim=start_frame={f}:end_frame={},setpts=PTS-STARTPTS,loop=loop=-1:size=1:start=0",
                    f + 1
                )
            } else {
                let src_start =
                    (clip.source_in.as_i64() as f64 + elapsed as f64 * speed).round() as i64;
                let src_frames = ((win_frames as f64 * speed).round() as i64).max(1);
                let reverse = if clip.reversed { ",reverse" } else { "" };
                let pad_secs = win_frames as f64 / fps_v.max(1.0) + 1.0;
                format!(
                    "[{idx}:v]trim=start_frame={src_start}:end_frame={}{reverse},setpts=PTS-STARTPTS,tpad=stop_mode=clone:stop_duration={pad_secs:.3}",
                    src_start + src_frames
                )
            }
        }
        (Some(path), Some(MediaKind::Image)) => {
            let pos = match media_inputs.iter().position(|(p, _)| p == path) {
                Some(i) => i,
                None => {
                    media_inputs.push((path.clone(), MediaKind::Image));
                    media_inputs.len() - 1
                }
            };
            format!("[{}:v]setpts=PTS-STARTPTS", pos + 1)
        }
        (Some(path), Some(MediaKind::Audio)) => {
            // An audio file on a visual track has no picture; show black.
            let _ = path;
            format!("color=c=black:s={width}x{height}:r={fps}:d={}", win_frames + 1)
        }
        _ => {
            // Generator clip: lavfi source for the clip's full span, then the
            // same window trim a media clip gets.
            let tmp = Segment {
                start: clip.start,
                frames: clip.duration.as_i64(),
                color: clip_color(&clip.name),
                generator: clip.generator,
                speed_milli: clip.speed_milli,
                clip_id: Some(clip.id.0),
                media_path: None,
                source_in: 0,
                clip_offset: 0,
                reversed: false,
                freeze_frame: None,
                opacity: 1.0,
                masks: Vec::new(),
                transform: ClipTransform::default(),
                transition_in: None,
                opacity_keys: None,
                crop: None,
                effects: Vec::new(),
                fade_curve: clip.audio_strip.fades.fade_curve,
            };
            let src = source_expr(&tmp, fps, width, height, font);
            format!(
                "{src},trim=start_frame={elapsed}:end_frame={},setpts=PTS-STARTPTS",
                elapsed + win_frames
            )
        }
    };
    // Fit: rotation, then scale into the transform box (no pad — overlay
    // positions the result; blend modes need a full-frame plate instead).
    let t = clip.composite.transform;
    if let Some(c) = clip.composite.crop {
        chain.push_str(&format!(",crop=iw*{:.4}:ih*{:.4}:iw*{:.4}:ih*{:.4}", c.w, c.h, c.x, c.y));
    }
    if t.rotation_deg.abs() > 0.001 {
        chain.push_str(&format!(",rotate={:.4}:ow=iw:oh=ih", t.rotation_deg.to_radians()));
    }
    if t.flip_h {
        chain.push_str(",hflip");
    }
    if t.flip_v {
        chain.push_str(",vflip");
    }
    let sw = ((width as f64 * t.size[0] as f64 * t.scale as f64).round() as i64).clamp(2, 16384);
    let sh = ((height as f64 * t.size[1] as f64 * t.scale as f64).round() as i64).clamp(2, 16384);
    match clip.animations.curve("scale").filter(|c| !c.is_empty()) {
        // Keyframed scale: the scale filter re-evaluates per frame (n).
        Some(curve) => {
            let keys: Vec<(i64, f32)> =
                curve.keys().iter().map(|k| (k.frame.as_i64(), k.value as f32)).collect();
            let e = key_expr(&keys, elapsed, "n");
            chain.push_str(&format!(",scale=w='{sw}*({e})':h='{sh}*({e})':eval=frame,setsar=1"));
        }
        None => chain
            .push_str(&format!(",scale={sw}:{sh}:force_original_aspect_ratio=decrease,setsar=1")),
    }
    let is_hsl_blend = matches!(clip.composite.blend_mode, BlendMode::Hue | BlendMode::Saturation);
    if blend_mode_name(clip.composite.blend_mode).is_some() || is_hsl_blend {
        chain.push_str(&format!(",pad={width}:{height}:(ow-iw)/2:(oh-ih)/2"));
    }
    chain.push_str(&effect_filters(&clip.composite.effects, width, height));
    // Chroma key: punch the key colour out (alpha) before opacity/mask compose.
    let ck = &clip.composite.chroma_key;
    if ck.enabled {
        let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let (kr, kg, kb) = (ch(ck.key_rgb[0]), ch(ck.key_rgb[1]), ch(ck.key_rgb[2]));
        chain.push_str(&format!(
            ",chromakey=color=0x{kr:02x}{kg:02x}{kb:02x}:similarity={:.3}:blend={:.3}",
            ck.similarity.clamp(0.0, 1.0),
            ck.smoothness.clamp(0.0, 1.0),
        ));
        if ck.despill > 0.01 {
            // Suppress spill on the dominant key channel.
            let kind = if kg >= kr && kg >= kb { "green" } else { "blue" };
            chain.push_str(&format!(",despill=type={kind}:mix={:.3}", ck.despill.clamp(0.0, 1.0)));
        }
    }
    // Retime (still images and frozen frames have nothing to remap).
    let is_still = kind == Some(MediaKind::Image) || clip.freeze_frame.is_some();
    if !is_still && (speed - 1.0).abs() >= f64::EPSILON {
        if speed < 1.0 {
            chain.push_str(&format!(
                ",setpts=PTS/{speed},minterpolate=fps={fps}:mi_mode=mci:mc_mode=aobmc:me_mode=bidir:vsbmc=1"
            ));
        } else {
            chain.push_str(&format!(",setpts=PTS/{speed},fps={fps}"));
        }
    }
    if is_hsl_blend {
        // Hue/Saturation composite runs on an hstacked rgb24 frame; the
        // geq expressions mix base and top using luminance and hue/saturation
        // from the top pixel, with opacity/mask as the blend factor.
        chain.push_str(",format=rgb24");
    } else if blend_mode_name(clip.composite.blend_mode).is_some() {
        // Blend filters mangle subsampled chroma; gbrp is exact.
        chain.push_str(",format=gbrp");
    } else if matches!(clip.composite.blend_mode, BlendMode::Dissolve) {
        // Dithered dissolve: each pixel shows the top clip with probability = opacity
        // (times mask), creating a classic dissolve effect.
        chain.push_str(",format=rgba");
        let op = clip.composite.opacity.clamp(0.0, 1.0);
        let diss = format!("if(lt(mod(X*73+Y*149\\,251)/251\\,{op:.3})\\,alpha(X\\,Y)\\,0)");
        let a_expr = match mask_alpha_expr(&clip.composite.masks, width, height) {
            Some(a) => format!("({diss})*({a})/255"),
            None => diss,
        };
        chain.push_str(&format!(",geq=r='r(X\\,Y)':g='g(X\\,Y)':b='b(X\\,Y)':a='({a_expr})'"));
    } else {
        chain.push_str(",format=rgba");
        let op = clip.composite.opacity.clamp(0.0, 1.0);
        if op < 0.999 {
            chain.push_str(&format!(",colorchannelmixer=aa={op:.3}"));
        }
        if let Some(a) = mask_alpha_expr(&clip.composite.masks, width, height) {
            // Multiply with the existing alpha so masks compose with chroma key.
            chain.push_str(&format!(
                ",geq=r='r(X\\,Y)':g='g(X\\,Y)':b='b(X\\,Y)':a='({a})*alpha(X\\,Y)/255'"
            ));
        }
        if let Some(curve) = clip.animations.curve("opacity").filter(|c| !c.is_empty()) {
            let keys: Vec<(i64, f32)> =
                curve.keys().iter().map(|k| (k.frame.as_i64(), k.value as f32)).collect();
            let anim = key_expr(&keys, elapsed, "N");
            chain.push_str(&format!(
                ",geq=r='r(X\\,Y)':g='g(X\\,Y)':b='b(X\\,Y)':a='({anim})*alpha(X\\,Y)'"
            ));
        }
    }
    chain.push_str(&format!(",setpts=PTS+{start_sec:.3}/TB"));
    chain
}

/// Builds the overlay pass graph: compositing of every video track above
/// the base layer (plus sticker tracks) with per-clip opacity/blend/mask/
/// transform, then per-clip color looks and text. Returns the `-vf` graph,
/// temp text files, and media inputs (in pass-2 input order, after the
/// pass-1 file at index 0). None when there is nothing to overlay.
fn overlay_chain(
    timeline: &Timeline,
    width: u32,
    height: u32,
    fps: &str,
    range: Option<(i64, i64)>,
) -> Result<Option<(String, Vec<PathBuf>, MediaInputs)>, RenderError> {
    let fps_v = {
        let r = timeline.fps.rational();
        if r.den() == 0 { 30.0 } else { r.num() as f64 / r.den() as f64 }
    };
    let (r0, r1) = range.unwrap_or((0, timeline.duration().as_i64()));
    let window = |start: i64, end: i64| -> Option<(i64, i64, f64, f64)> {
        let a = start.max(r0);
        let b = end.min(r1);
        (b > a).then(|| (a, b - a, (a - r0) as f64 / fps_v, (b - r0) as f64 / fps_v))
    };
    let enable = |s: f64, e: f64| format!(":enable='between(t,{s:.3},{e:.3})'");
    let mut steps: Vec<String> = Vec::new();
    let mut text_files: Vec<PathBuf> = Vec::new();
    let mut media_inputs: MediaInputs = Vec::new();

    // --- Composite overlay layers (video tracks above the base, stickers).
    let first_video =
        timeline.tracks.iter().position(|t| matches!(t.kind, freecuts_core::TrackKind::Video));
    let needs_font = timeline.tracks.iter().any(|t| {
        t.clips
            .iter()
            .any(|c| matches!(c.generator, Some(Generator::Timecode | Generator::Counter { .. })))
    });
    let font_holder = if needs_font { Some(write_font()?) } else { None };
    let mut graph: Vec<String> = Vec::new();
    let mut cur = "[0:v]".to_string();
    let mut layer_no = 0usize;
    for (ti, track) in timeline.tracks.iter().enumerate() {
        let is_sticker = matches!(track.kind, freecuts_core::TrackKind::Sticker);
        let is_overlay_video =
            matches!(track.kind, freecuts_core::TrackKind::Video) && Some(ti) != first_video;
        if track.hidden || (!is_sticker && !is_overlay_video) {
            continue;
        }
        let mut clips: Vec<&freecuts_core::Clip> = track.clips.iter().collect();
        clips.sort_by_key(|c| c.start.as_i64());
        for clip in clips {
            let Some((win_start, win_frames, s, e)) =
                window(clip.start.as_i64(), clip.end().as_i64())
            else {
                continue;
            };
            let chain = overlay_clip_chain(
                clip,
                win_start,
                win_frames,
                s,
                fps,
                width,
                height,
                font_holder.as_deref(),
                &mut media_inputs,
            );
            let label = format!("ov{layer_no}");
            graph.push(format!("{chain}[{label}]"));
            let is_hsl_blend =
                matches!(clip.composite.blend_mode, BlendMode::Hue | BlendMode::Saturation);
            if is_hsl_blend {
                // Hue/Saturation: stack base | top, run the HSL geq over the
                // pair (right half = top), then keep the left half. Opacity
                // and mask become the per-pixel mix factor.
                let op = clip.composite.opacity.clamp(0.0, 1.0);
                let eff = match mask_alpha_expr(&clip.composite.masks, width, height) {
                    Some(a) => format!("({op:.3})*({a})/255"),
                    None => format!("({op:.3})"),
                };
                let hue_mode = matches!(clip.composite.blend_mode, BlendMode::Hue);
                let (r_expr, g_expr, b_expr) = hsl_blend_exprs(hue_mode, &eff);
                graph.push(format!("{cur}format=rgb24[base{layer_no}]"));
                graph.push(format!("[{label}]format=rgb24[top{layer_no}]"));
                graph.push(format!("[base{layer_no}][top{layer_no}]hstack[hs{layer_no}]"));
                graph.push(format!(
                    "[hs{layer_no}]geq=r='{r_expr}':g='{g_expr}':b='{b_expr}'{}[bl{layer_no}]",
                    enable(s, e)
                ));
                graph.push(format!("[bl{layer_no}]crop=iw/2:ih:0:0[vout{layer_no}]"));
            } else {
                match blend_mode_name(clip.composite.blend_mode) {
                    Some(mode) => {
                        let op = clip.composite.opacity.clamp(0.0, 1.0);
                        graph.push(format!("{cur}format=gbrp[bfmt{layer_no}]"));
                        graph.push(format!(
                            "[bfmt{layer_no}][{label}]blend=all_mode={mode}:all_opacity={op:.3}{}[vout{layer_no}]",
                            enable(s, e)
                        ));
                    }
                    None => {
                        let pos = clip.composite.transform.position;
                        let t = clip.composite.transform;
                        let sw = (width as f64 * t.size[0] as f64 * t.scale as f64).round();
                        let sh = (height as f64 * t.size[1] as f64 * t.scale as f64).round();
                        let elapsed = (win_start - clip.start.as_i64()).max(0);
                        // Per-frame keyframed scale / position, when present.
                        let key_curve = |prop: &str| -> Option<String> {
                            clip.animations.curve(prop).filter(|c| !c.is_empty()).map(|c| {
                                let keys: Vec<(i64, f32)> = c
                                    .keys()
                                    .iter()
                                    .map(|k| (k.frame.as_i64(), k.value as f32))
                                    .collect();
                                key_expr(&keys, elapsed, "n")
                            })
                        };
                        let scale_anim = key_curve("scale");
                        let x_anim = key_curve("position_x");
                        let y_anim = key_curve("position_y");
                        // overlay_w/h are fixed at init, so an animated scale
                        // must feed the centring math itself.
                        let w_expr = match &scale_anim {
                            Some(e) => format!("({sw}*({e}))"),
                            None => "overlay_w".to_string(),
                        };
                        let h_expr = match &scale_anim {
                            Some(e) => format!("({sh}*({e}))"),
                            None => "overlay_h".to_string(),
                        };
                        let x = match &x_anim {
                            Some(e) => format!("(({e})*{width}-{w_expr}/2)"),
                            None => format!("({:.1}-{w_expr}/2)", pos[0] as f64 * width as f64),
                        };
                        let y = match &y_anim {
                            Some(e) => format!("(({e})*{height}-{h_expr}/2)"),
                            None => format!("({:.1}-{h_expr}/2)", pos[1] as f64 * height as f64),
                        };
                        graph.push(format!(
                            "{cur}[{label}]overlay=x='{x}':y='{y}':eof_action=pass{}[vout{layer_no}]",
                            enable(s, e)
                        ));
                    }
                }
            }
            cur = format!("[vout{layer_no}]");
            layer_no += 1;
        }
    }

    // --- Per-clip color looks (applied to the composited result).
    for track in &timeline.tracks {
        if track.hidden || !matches!(track.kind, freecuts_core::TrackKind::Video) {
            continue;
        }
        for clip in &track.clips {
            let (Some(filter), strength) =
                (clip.color_grade.filter, clip.color_grade.filter_strength)
            else {
                continue;
            };
            if strength <= 0.01 {
                continue;
            }
            let Some((_, _, s, e)) = window(clip.start.as_i64(), clip.end().as_i64()) else {
                continue;
            };
            for f in look_filters(filter, strength) {
                steps.push(format!("{f}{}", enable(s, e)));
            }
        }
    }

    // --- Text clips (titles and captions).
    let has_text = timeline
        .tracks
        .iter()
        .any(|t| matches!(t.kind, freecuts_core::TrackKind::Text) && !t.hidden);
    if has_text {
        let font = write_font()?;
        let font_arg = font.display().to_string().replace('\\', "/").replace(':', "\\:");
        for track in &timeline.tracks {
            if track.hidden || !matches!(track.kind, freecuts_core::TrackKind::Text) {
                continue;
            }
            for clip in &track.clips {
                let rich = clip.rich_text.as_ref();
                let content = rich
                    .map(|r| r.content.trim().to_string())
                    .filter(|c| !c.is_empty())
                    .unwrap_or_else(|| clip.name.trim().to_string());
                if content.trim().is_empty() {
                    continue;
                }
                let Some((_, _, s, e)) = window(clip.start.as_i64(), clip.end().as_i64()) else {
                    continue;
                };
                let file = std::env::temp_dir().join(format!(
                    "freecuts-text-{}-{}.txt",
                    std::process::id(),
                    text_files.len()
                ));
                std::fs::write(&file, &content)?;
                let file_arg = file.display().to_string().replace('\\', "/").replace(':', "\\:");
                text_files.push(file);
                let fontsize = rich
                    .map(|r| r.font_size_px as f64 * height as f64 / 720.0)
                    .filter(|v| *v >= 10.0)
                    .map(|v| v.round() as i64)
                    .unwrap_or((height as i64 / 14).max(12))
                    .clamp(10, 240);
                let mut expr = format!(
                    "drawtext=fontfile='{font_arg}':textfile='{file_arg}':fontsize={fontsize}:fontcolor={}:x=(w-text_w)/2:y=(h-text_h)/2",
                    rich.map(|r| drawtext_color(&r.color)).unwrap_or_else(|| "white".into())
                );
                if let Some(rich) = rich {
                    if rich.effects.stroke_px > 0 {
                        expr.push_str(&format!(
                            ":borderw={}:bordercolor={}",
                            rich.effects.stroke_px,
                            drawtext_color(&rich.effects.stroke_color)
                        ));
                    }
                    if rich.effects.shadow_px > 0 {
                        expr.push_str(&format!(
                            ":shadowcolor={}:shadowx={}:shadowy={}",
                            drawtext_color(&rich.effects.shadow_color),
                            rich.effects.shadow_px,
                            rich.effects.shadow_px
                        ));
                    }
                }
                expr.push_str(&enable(s, e));
                steps.push(expr);
            }
        }
    }

    if graph.is_empty() && steps.is_empty() {
        for f in text_files {
            let _ = std::fs::remove_file(f);
        }
        return Ok(None);
    }
    let vf = if graph.is_empty() {
        steps.join(",")
    } else {
        let inline = if steps.is_empty() { "null".to_string() } else { steps.join(",") };
        format!("{};{cur}{inline}[out]", graph.join(";"))
    };
    Ok(Some((vf, text_files, media_inputs)))
}

/// Second encode pass applying the overlay graph; audio and chapters copy.
/// `media_inputs` become inputs 1.. (index 0 is the pass-1 file).
fn apply_overlay_pass(
    input: &Path,
    out_path: &Path,
    chain: &str,
    media_inputs: &MediaInputs,
    settings: &RenderSettings,
    warnings: &mut Vec<String>,
) -> Result<(), RenderError> {
    let (encoder, selection_warnings) = select_encoder(settings);
    warnings.extend(selection_warnings);
    let mut cmd = Command::new(ffmpeg_bin());
    cmd.args(["-y", "-hide_banner", "-loglevel", "error", "-i"]).arg(input);
    for (path, kind) in media_inputs {
        if *kind == MediaKind::Image {
            cmd.args(["-loop", "1", "-framerate", "30"]);
        }
        cmd.arg("-i").arg(path);
    }
    // Labeled multi-input graphs (overlay compositing) need
    // -filter_complex; plain inline chains (filter/text only) use -vf.
    if chain.contains("[0:v]") {
        cmd.args([
            "-filter_complex",
            chain,
            "-map",
            "[out]",
            "-map",
            "0:a?",
            "-map_chapters",
            "0",
            "-c:a",
            "copy",
        ]);
    } else {
        cmd.args(["-vf", chain, "-map_chapters", "0", "-c:a", "copy"]);
    }
    if encoder == software_encoder(settings.codec) {
        cmd.args(settings.encoder_args());
    } else {
        cmd.args(["-c:v", &encoder, "-b:v", "6M", "-pix_fmt", "yuv420p"]);
    }
    if let Some(r) = settings.output_fps.filter(|r| r.is_finite() && *r > 0.0) {
        cmd.args(["-r", &format!("{r}")]);
    }
    cmd.args(["-threads", "1", "-fflags", "+bitexact", "-flags:v", "+bitexact"]);
    cmd.arg(out_path);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            RenderError::FfmpegMissing
        } else {
            RenderError::Io(e)
        }
    })?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Ok(())
}

/// Renders pass 1, then (when the timeline carries looks or text) pass 2
/// with overlays. A failed overlay pass falls back to the pass-1 file.
#[allow(clippy::too_many_arguments)]
fn render_with_overlays(
    timeline: &Timeline,
    segments: &[Segment],
    audio: &[AudioSeg],
    fps: &str,
    chapters: Option<&Path>,
    range: Option<(i64, i64)>,
    out_path: &Path,
    settings: &RenderSettings,
    warnings: &mut Vec<String>,
) -> Result<(), RenderError> {
    let overlay = match overlay_chain(timeline, settings.width, settings.height, fps, range) {
        Ok(v) => v,
        Err(e) => {
            warnings.push(format!("overlay setup failed ({e}); exporting without text/filters"));
            None
        }
    };
    let Some((chain, text_files, media_inputs)) = overlay else {
        return render_segments(segments, audio, fps, chapters, out_path, settings, warnings);
    };
    let temp = std::env::temp_dir().join(format!(
        "freecuts-overlay-{}-{}.mp4",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0)
    ));
    let result = (|| -> Result<(), RenderError> {
        render_segments(segments, audio, fps, chapters, &temp, settings, warnings)?;
        match apply_overlay_pass(&temp, out_path, &chain, &media_inputs, settings, warnings) {
            Ok(()) => Ok(()),
            Err(e) => {
                warnings.push(format!("text/filter pass failed ({e}); exporting without overlays"));
                std::fs::copy(&temp, out_path)?;
                Ok(())
            }
        }
    })();
    let _ = std::fs::remove_file(&temp);
    for f in text_files {
        let _ = std::fs::remove_file(f);
    }
    result
}

/// Half-open frame range for range export: [start, end).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameRange {
    pub start: Frame,
    pub end: Frame,
}

impl FrameRange {
    pub fn new(start: Frame, end: Frame) -> Self {
        FrameRange { start, end }
    }
}

fn render_segments(
    segments: &[Segment],
    audio: &[AudioSeg],
    fps: &str,
    chapters: Option<&Path>,
    out_path: &Path,
    settings: &RenderSettings,
    warnings: &mut Vec<String>,
) -> Result<(), RenderError> {
    let (encoder, selection_warnings) = select_encoder(settings);
    warnings.extend(selection_warnings);
    match run_ffmpeg(segments, audio, fps, chapters, out_path, settings, &encoder) {
        Ok(()) => Ok(()),
        Err(first) => {
            // Runtime failure (e.g. MediaCodec not usable in this process):
            // re-encode with the next available encoder instead of losing
            // the whole render. The original error wins if that also fails.
            let Some(fallback) = fallback_encoder(settings.codec, &encoder, ffmpeg_encoders())
            else {
                return Err(first);
            };
            warnings.push(format!("encoding with {encoder} failed; re-rendered with {fallback}"));
            run_ffmpeg(segments, audio, fps, chapters, out_path, settings, &fallback)
                .map_err(|_| first)
        }
    }
}

fn run_ffmpeg(
    segments: &[Segment],
    audio: &[AudioSeg],
    fps: &str,
    chapters: Option<&Path>,
    out_path: &Path,
    settings: &RenderSettings,
    encoder: &str,
) -> Result<(), RenderError> {
    let needs_text = segments
        .iter()
        .any(|s| matches!(s.generator, Some(Generator::Timecode | Generator::Counter { .. })));
    let font = if needs_text { Some(write_font()?) } else { None };
    // Media inputs, deduplicated by path in first-use order. The chapter
    // file (when present) is input 0, so media indices start after it.
    let mut media_paths: Vec<String> = Vec::new();
    let note_path = |p: &String, media_paths: &mut Vec<String>| {
        if !media_paths.contains(p) {
            media_paths.push(p.clone());
        }
    };
    for seg in segments {
        if let Some(p) = &seg.media_path {
            note_path(p, &mut media_paths);
        }
    }
    for seg in audio {
        for layer in &seg.layers {
            if let AudioSrc::Media { path, .. } = &layer.src {
                note_path(path, &mut media_paths);
            }
        }
    }
    let input_base = if chapters.is_some() { 1 } else { 0 };
    let media_index: std::collections::HashMap<String, usize> =
        media_paths.iter().enumerate().map(|(i, p)| (p.clone(), input_base + i)).collect();
    // A video file without an audio stream must not reach an [idx:a] branch.
    let mut media_has_audio: std::collections::HashMap<String, bool> =
        std::collections::HashMap::new();
    for p in &media_paths {
        let has = match media_kind(p) {
            MediaKind::Image => false,
            _ => probe_audio_codec(Path::new(p)).map(|c| c.is_some()).unwrap_or(false),
        };
        media_has_audio.insert(p.clone(), has);
    }
    let mut graph =
        filter_graph(segments, fps, settings.width, settings.height, font.as_deref(), &media_index);
    if !audio.is_empty() {
        graph.push(';');
        graph.push_str(&audio_graph(audio, fps, &media_index, &media_has_audio));
    }
    let mut cmd = Command::new(ffmpeg_bin());
    cmd.args(["-y", "-hide_banner", "-loglevel", "error"]);
    if let Some(chapters) = chapters {
        cmd.arg("-i").arg(chapters);
    }
    for p in &media_paths {
        if media_kind(p) == MediaKind::Image {
            cmd.args(["-loop", "1", "-framerate", fps]);
        }
        cmd.arg("-i").arg(p);
    }
    cmd.args(["-filter_complex", &graph, "-map", "[out]"]);
    if !audio.is_empty() {
        cmd.args(["-map", "[aout]", "-c:a", "aac", "-b:a", "192k"]);
    }
    if chapters.is_some() {
        cmd.args(["-map_chapters", "0"]);
    }
    match settings.output_fps {
        Some(r) if r.is_finite() && r > 0.0 => cmd.args(["-r", &format!("{r}")]),
        _ => cmd.args(["-r", fps]),
    };
    if encoder == software_encoder(settings.codec) {
        cmd.args(settings.encoder_args());
    } else {
        // Hardware encoder: bitrate-based, still yuv420p.
        cmd.args(["-c:v", encoder, "-b:v", "6M", "-pix_fmt", "yuv420p"]);
    }
    cmd.args(["-threads", "1", "-fflags", "+bitexact", "-flags:v", "+bitexact"]);
    cmd.arg(out_path);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            RenderError::FfmpegMissing
        } else {
            RenderError::Io(e)
        }
    })?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Ok(())
}

fn frame_to_millis(frame: Frame, fps: &freecuts_core::Rational) -> i64 {
    // ms = frame * 1000 * den / num, integer math only.
    frame.as_i64() * 1000 * fps.den() / fps.num()
}

/// Writes an ffmetadata chapter file from markers. Chapters span marker to
/// next marker (or timeline end). Returns None when there are no markers.
fn write_chapters(timeline: &Timeline, path: &Path) -> Result<bool, RenderError> {
    let mut markers = timeline.markers.clone();
    markers.sort_by_key(|m| m.frame);
    if markers.is_empty() {
        return Ok(false);
    }
    let fps = timeline.fps.rational();
    let duration = timeline.duration();
    let mut text = String::from(";FFMETADATA1\n");
    for (i, marker) in markers.iter().enumerate() {
        let end = markers.get(i + 1).map(|m| m.frame).unwrap_or(duration);
        if end <= marker.frame {
            continue;
        }
        text.push_str("[CHAPTER]\nTIMEBASE=1/1000\n");
        text.push_str(&format!("START={}\n", frame_to_millis(marker.frame, &fps)));
        text.push_str(&format!("END={}\n", frame_to_millis(end, &fps)));
        text.push_str(&format!("title={}\n", marker.label));
    }
    let mut file = std::fs::File::create(path)?;
    file.write_all(text.as_bytes())?;
    Ok(true)
}

/// Renders the timeline to `out_path` (MP4, H.264, yuv420p).
///
/// Deterministic: single-threaded encode, no timestamps in the bitstream, and
/// segment colors are a pure function of clip names. Markers become chapters.
pub fn render_timeline(
    timeline: &Timeline,
    out_path: &Path,
    settings: &RenderSettings,
) -> Result<RenderReport, RenderError> {
    let segments = segments(timeline, has_overlay_layers(timeline))?;
    let fps = format!("{}/{}", timeline.fps.rational().num(), timeline.fps.rational().den());
    let chapter_path = std::env::temp_dir().join(format!(
        "freecuts-chapters-{}-{}.txt",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0)
    ));
    let has_chapters = write_chapters(timeline, &chapter_path)?;
    let mut warnings = Vec::new();
    let audio = audio_segments(timeline);
    let result = render_with_overlays(
        timeline,
        &segments,
        &audio,
        &fps,
        if has_chapters { Some(&chapter_path) } else { None },
        None,
        out_path,
        settings,
        &mut warnings,
    );
    if has_chapters {
        let _ = std::fs::remove_file(&chapter_path);
    }
    result?;
    let (encoder, _) = select_encoder(settings);
    Ok(RenderReport { encoder, warnings })
}

/// Renders only `range` of the timeline.
pub fn render_timeline_range(
    timeline: &Timeline,
    range: FrameRange,
    out_path: &Path,
    settings: &RenderSettings,
) -> Result<RenderReport, RenderError> {
    if range.end <= range.start || range.start.as_i64() < 0 {
        return Err(RenderError::EmptyRange);
    }
    let segments = segments(timeline, has_overlay_layers(timeline))?;
    let clipped: Vec<Segment> = segments
        .iter()
        .filter_map(|s| {
            let s0 = s.start.as_i64();
            let s1 = s0 + s.frames;
            let r0 = range.start.as_i64().max(s0);
            let r1 = range.end.as_i64().min(s1);
            (r1 > r0).then_some(Segment {
                start: Frame(r0),
                frames: r1 - r0,
                color: s.color,
                generator: s.generator,
                speed_milli: s.speed_milli,
                clip_id: s.clip_id,
                media_path: s.media_path.clone(),
                source_in: s.source_in,
                clip_offset: s.clip_offset + (r0 - s0),
                reversed: s.reversed,
                freeze_frame: s.freeze_frame,
                opacity: s.opacity,
                masks: s.masks.clone(),
                transform: s.transform,
                // A windowed export starts mid-stream: no head transition.
                transition_in: None,
                opacity_keys: s.opacity_keys.clone(),
                crop: s.crop,
                effects: s.effects.clone(),
                fade_curve: s.fade_curve,
            })
        })
        .collect();
    if clipped.is_empty() {
        return Err(RenderError::EmptyRange);
    }
    let fps = format!("{}/{}", timeline.fps.rational().num(), timeline.fps.rational().den());
    let fps_v = fps_value(&fps);
    let mut warnings = Vec::new();
    let audio = slice_audio(&audio_segments(timeline), range.start, range.end, fps_v);
    render_with_overlays(
        timeline,
        &clipped,
        &audio,
        &fps,
        None,
        Some((range.start.as_i64(), range.end.as_i64())),
        out_path,
        settings,
        &mut warnings,
    )?;
    let (encoder, _) = select_encoder(settings);
    Ok(RenderReport { encoder, warnings })
}

/// Writes a PNG thumbnail of `source`'s first frame at `width` pixels wide.
/// Images and videos both work; it is a cache helper for the media browser.
pub fn extract_thumbnail(source: &Path, out: &Path, width: u32) -> Result<(), RenderError> {
    let out = Command::new(ffmpeg_bin())
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(source)
        .args(["-frames:v", "1", "-vf", &format!("scale={}:-2", width.max(2))])
        .arg(out)
        .output()?;
    if !out.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: out.status.code(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        });
    }
    Ok(())
}

/// Frames per second of the first video stream, as an exact rational.
pub fn probe_fps(path: &Path) -> Result<Fps, RenderError> {
    let out = Command::new(ffprobe_bin())
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=r_frame_rate"])
        .args(["-of", "default=nokey=1:noprint_wrappers=1"])
        .arg(path)
        .output()?;
    if !out.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: out.status.code(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        });
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let text = text.trim();
    let (num, den) = text.split_once('/').unwrap_or((text, "1"));
    match (num.parse::<i64>(), den.parse::<i64>()) {
        (Ok(num), Ok(den)) if num > 0 && den > 0 => Ok(Fps::new(num, den)),
        _ => Ok(Fps::FPS_30),
    }
}

/// Container duration in seconds, via ffprobe.
pub fn probe_duration_secs(path: &Path) -> Result<f64, RenderError> {
    let out = Command::new(ffprobe_bin())
        .args(["-v", "error", "-show_entries", "format=duration"])
        .args(["-of", "default=nokey=1:noprint_wrappers=1"])
        .arg(path)
        .output()?;
    if !out.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: out.status.code(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        });
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.trim().parse::<f64>().map_err(|_| RenderError::FfmpegFailed {
        code: None,
        stderr: format!("cannot parse duration from '{}'", text.trim()),
    })
}

/// An editing proxy generated next to its source.
#[derive(Clone, Debug, PartialEq)]
pub struct ProxyInfo {
    pub proxy_path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

/// Builds a low-resolution H.264 proxy for smooth scrubbing of heavy media.
///
/// `scale` is the fraction of the source size (0.05..=1.0). The proxy keeps
/// the source frame rate and audio so cuts land on the same frames.
pub fn generate_proxy(source: &Path, out_dir: &Path, scale: f32) -> Result<ProxyInfo, RenderError> {
    if !scale.is_finite() || !(0.05..=1.0).contains(&scale) {
        return Err(RenderError::FfmpegFailed {
            code: None,
            stderr: format!("proxy scale must be in 0.05..=1.0, got {scale}"),
        });
    }
    // Fails cleanly for audio-only or unreadable input.
    probe_dimensions(source)?;
    std::fs::create_dir_all(out_dir)?;
    let proxy_path = out_dir.join("proxy.mp4");
    let out = Command::new(ffmpeg_bin())
        .args(["-y", "-v", "error", "-i"])
        .arg(source)
        .arg("-vf")
        .arg(format!("scale=trunc(iw*{scale}/2)*2:trunc(ih*{scale}/2)*2"))
        .args(["-c:v", "libx264", "-preset", "ultrafast", "-crf", "30"])
        .args(["-c:a", "aac", "-b:a", "96k"])
        .arg(&proxy_path)
        .output()?;
    if !out.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: out.status.code(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        });
    }
    let (width, height) = probe_dimensions(&proxy_path)?;
    Ok(ProxyInfo { proxy_path, width, height, scale })
}

/// Chapter titles of a rendered file, via ffprobe.
pub fn probe_chapters(path: &Path) -> Result<Vec<String>, RenderError> {
    let out = Command::new(ffprobe_bin())
        .args(["-v", "error", "-show_chapters", "-of", "compact"])
        .arg(path)
        .output()?;
    if !out.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: out.status.code(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        });
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text
        .lines()
        .filter(|l| l.starts_with("chapter|"))
        .filter_map(|l| {
            l.split('|').find_map(|kv| {
                kv.strip_prefix("tag:title=")
                    .or_else(|| kv.strip_prefix("title="))
                    .map(str::to_string)
            })
        })
        .collect())
}

/// Probes the first audio stream's codec name, if any.
pub fn probe_audio_codec(path: &Path) -> Result<Option<String>, RenderError> {
    let out = Command::new(ffprobe_bin())
        .args(["-v", "error", "-select_streams", "a:0", "-show_entries", "stream=codec_name"])
        .args(["-of", "default=nokey=1:noprint_wrappers=1"])
        .arg(path)
        .output()?;
    if !out.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: out.status.code(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        });
    }
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok((!name.is_empty()).then_some(name))
}

/// Probes the first video stream's dimensions.
pub fn probe_dimensions(path: &Path) -> Result<(u32, u32), RenderError> {
    let out = Command::new(ffprobe_bin())
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height"])
        .args(["-of", "csv=p=0:s=x"])
        .arg(path)
        .output()?;
    if !out.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: out.status.code(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        });
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let text = text.trim();
    let (w, h) = text.split_once('x').ok_or_else(|| RenderError::FfmpegFailed {
        code: None,
        stderr: format!("bad ffprobe output: {text}"),
    })?;
    Ok((
        w.parse().map_err(|_| RenderError::FfmpegFailed { code: None, stderr: text.into() })?,
        h.parse().map_err(|_| RenderError::FfmpegFailed { code: None, stderr: text.into() })?,
    ))
}

/// Probes the first video stream's codec name.
pub fn probe_codec(path: &Path) -> Result<String, RenderError> {
    let out = Command::new(ffprobe_bin())
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=codec_name"])
        .args(["-of", "default=nokey=1:noprint_wrappers=1"])
        .arg(path)
        .output()?;
    if !out.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: out.status.code(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Probes the video frame count of a rendered file with ffprobe.
pub fn probe_frames(path: &Path) -> Result<i64, RenderError> {
    let out = Command::new(ffprobe_bin())
        .args(["-v", "error", "-count_frames", "-select_streams", "v:0"])
        .args(["-show_entries", "stream=nb_read_frames"])
        .args(["-of", "default=nokey=1:noprint_wrappers=1"])
        .arg(path)
        .output()?;
    if !out.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: out.status.code(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        });
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.trim().parse().map_err(|_| RenderError::FfmpegFailed {
        code: None,
        stderr: format!("bad ffprobe output: {text}"),
    })
}

/// Hashes decoded raw frames of a file (for determinism tests).
pub fn decoded_frames_hash(path: &Path) -> Result<u64, RenderError> {
    let out = Command::new(ffmpeg_bin())
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-f", "rawvideo", "-"])
        .output()?;
    if !out.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: out.status.code(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        });
    }
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in out.stdout {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    Ok(h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use freecuts_core::command::History;
    use freecuts_core::commands::InsertClipCmd;
    use freecuts_core::model::TrackKind;
    use freecuts_core::time::Fps;

    fn ffmpeg_available() -> bool {
        Command::new(ffmpeg_bin())
            .arg("-version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    #[test]
    fn bin_resolver_prefers_override() {
        assert_eq!(bin_from(Some("x".into()), "ffmpeg"), std::ffi::OsString::from("x"));
        assert_eq!(bin_from(None, "ffmpeg"), std::ffi::OsString::from("ffmpeg"));
    }

    #[test]
    fn encoder_falls_back_to_what_the_build_has() {
        let s = RenderSettings::default();
        let avail = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(choose_encoder(&s, &avail(&["libx264", "h264_mediacodec"])).0, "libx264");
        assert_eq!(choose_encoder(&s, &avail(&["h264_mediacodec"])).0, "h264_mediacodec");
        assert_eq!(choose_encoder(&s, &avail(&["h264"])).0, "h264");
        // Nothing reported: keep the preferred name so ffmpeg fails loudly.
        assert_eq!(choose_encoder(&s, &[]).0, "libx264");
        // Hardware request without the encoder degrades with a warning.
        let hw = RenderSettings { hw: HardwareAccel::Nvenc, ..s };
        let (enc, warnings) = choose_encoder(&hw, &avail(&["libx264"]));
        assert_eq!(enc, "libx264");
        assert!(!warnings.is_empty());
        // Runtime fallback skips the encoder that just failed.
        let three = avail(&["libx264", "h264_mediacodec", "mpeg4"]);
        assert_eq!(
            fallback_encoder(VideoCodec::H264, "h264_mediacodec", &three),
            Some("libx264".into())
        );
        assert_eq!(
            fallback_encoder(VideoCodec::H264, "libx264", &three),
            Some("h264_mediacodec".into())
        );
        let two = avail(&["h264_mediacodec", "mpeg4"]);
        assert_eq!(
            fallback_encoder(VideoCodec::H264, "h264_mediacodec", &two),
            Some("mpeg4".into())
        );
        assert_eq!(
            fallback_encoder(VideoCodec::H264, "mpeg4", &two),
            Some("h264_mediacodec".into())
        );
        assert_eq!(fallback_encoder(VideoCodec::H264, "mpeg4", &[]), None);
    }

    fn sample_timeline() -> Timeline {
        let mut tl = Timeline::new(Fps::FPS_30);
        let track = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "intro", Frame(0), Frame(30))), &mut tl)
            .unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "main", Frame(45), Frame(45))), &mut tl)
            .unwrap();
        tl
    }

    fn tmp_out(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("{name}-{}.mp4", std::process::id()))
    }

    fn test_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("freecuts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A 4s 320x240 testsrc clip with a 440Hz tone, as a stand-in for a
    /// phone video import.
    fn make_test_video(dir: &Path) -> std::path::PathBuf {
        let src = dir.join("src.mp4");
        let status = Command::new(ffmpeg_bin())
            .args(["-y", "-v", "error"])
            .args(["-f", "lavfi", "-i", "testsrc=size=320x240:rate=30:duration=4"])
            .args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=4"])
            .args(["-shortest", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"])
            .arg(&src)
            .status()
            .unwrap();
        assert!(status.success());
        src
    }

    /// Average color of the first frame, as (r, g, b).
    fn first_pixel(path: &Path) -> (u8, u8, u8) {
        let out = Command::new(ffmpeg_bin())
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(["-frames:v", "1", "-vf", "scale=1:1,format=rgb24", "-f", "rawvideo", "-"])
            .output()
            .unwrap();
        assert!(out.status.success(), "pixel probe failed");
        assert!(out.stdout.len() >= 3);
        (out.stdout[0], out.stdout[1], out.stdout[2])
    }

    /// RGB averaged over a small region at fractional frame coordinates
    /// (320x240 renders; ffmpeg rejects 1x1 crops, hence region + scale).
    fn pixel_at(path: &Path, fx: f64, fy: f64) -> (u8, u8, u8) {
        let x = ((fx * 320.0).round() as i64 - 12).clamp(0, 320 - 24);
        let y = ((fy * 240.0).round() as i64 - 12).clamp(0, 240 - 24);
        let out = Command::new(ffmpeg_bin())
            .args(["-v", "error", "-i"])
            .arg(path)
            .args([
                "-vf",
                &format!("crop=24:24:{x}:{y},scale=1:1,format=rgb24"),
                "-frames:v",
                "1",
                "-f",
                "rawvideo",
                "-",
            ])
            .output()
            .unwrap();
        assert!(out.status.success() && out.stdout.len() >= 3, "pixel probe failed");
        (out.stdout[0], out.stdout[1], out.stdout[2])
    }

    /// Like `pixel_at`, but for a specific frame number.
    fn pixel_at_frame(path: &Path, frame: i64, fx: f64, fy: f64) -> (u8, u8, u8) {
        let x = ((fx * 320.0).round() as i64 - 12).clamp(0, 320 - 24);
        let y = ((fy * 240.0).round() as i64 - 12).clamp(0, 240 - 24);
        let out = Command::new(ffmpeg_bin())
            .args(["-v", "error", "-i"])
            .arg(path)
            .args([
                "-vf",
                &format!("select='eq(n\\,{frame})',crop=24:24:{x}:{y},scale=1:1,format=rgb24"),
                "-frames:v",
                "1",
                "-f",
                "rawvideo",
                "-",
            ])
            .output()
            .unwrap();
        assert!(out.status.success() && out.stdout.len() >= 3, "frame pixel probe failed");
        (out.stdout[0], out.stdout[1], out.stdout[2])
    }

    fn solid_timeline(rgb: (u8, u8, u8), frames: i64) -> Timeline {
        let mut tl = Timeline::new(Fps::FPS_30);
        let track = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "base", Frame(0), Frame(frames))), &mut tl)
            .unwrap();
        tl.track_mut(track).unwrap().clips[0].generator =
            Some(Generator::Solid { r: rgb.0, g: rgb.1, b: rgb.2 });
        tl
    }

    fn settings_320() -> RenderSettings {
        RenderSettings { width: 320, height: 240, ..Default::default() }
    }

    #[test]
    fn proxy_generation_halves_dimensions() {
        if !ffmpeg_available() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("freecuts_proxy_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("src.mp4");
        let status = Command::new(ffmpeg_bin())
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=320x240:rate=30:duration=2",
            ])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .arg(&src)
            .status()
            .unwrap();
        assert!(status.success());
        let info = generate_proxy(&src, &dir.join("proxies"), 0.5).unwrap();
        assert!(info.proxy_path.is_file());
        assert_eq!((info.width, info.height), (160, 120));
        assert_eq!(info.scale, 0.5);
        assert!(probe_duration_secs(&src).unwrap() > 1.5);
        assert_eq!(probe_fps(&src).unwrap(), Fps::FPS_30);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn segments_cover_timeline_with_gaps() {
        let tl = sample_timeline();
        let segs = segments(&tl, false).unwrap();
        // [0,30) intro, [30,45) gap, [45,90) main
        assert_eq!(segs.len(), 3);
        assert_eq!(segs[0].frames, 30);
        assert_eq!(segs[1].color, (0, 0, 0));
        assert_eq!(segs[1].frames, 15);
        assert_eq!(segs[2].frames, 45);
        assert_eq!(segs.iter().map(|s| s.frames).sum::<i64>(), 90);
    }

    #[test]
    fn overlapping_audio_clips_mix_instead_of_dropping() {
        let mut tl = Timeline::new(Fps::FPS_30);
        let a = tl.add_track(TrackKind::Audio, "A1");
        let b = tl.add_track(TrackKind::Audio, "A2");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(a, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(b, "b", Frame(10), Frame(20))), &mut tl).unwrap();
        tl.track_mut(a).unwrap().clips[0].generator = Some(Generator::Sine { freq_hz: 440 });
        tl.track_mut(b).unwrap().clips[0].generator = Some(Generator::Sine { freq_hz: 880 });
        let segs = audio_segments(&tl);
        // [0,10) only A1, [10,30) both stacked as layers.
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].layers.len(), 1);
        assert_eq!(segs[1].layers.len(), 2);
        assert_eq!(segs.iter().map(|s| s.frames).sum::<i64>(), 30);
    }

    #[test]
    fn overlapping_audio_renders_the_mix() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let mut tl = audio_timeline(440, 90, 1000);
        let b = tl.add_track(TrackKind::Audio, "A2");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(b, "tone2", Frame(10), Frame(40))), &mut tl).unwrap();
        tl.track_mut(b).unwrap().clips[0].generator = Some(Generator::Sine { freq_hz: 880 });
        let out = tmp_out("freecuts-render-audio-mix");
        render_timeline(&tl, &out, &RenderSettings::default()).unwrap();
        assert_eq!(probe_frames(&out).unwrap(), 90);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn audio_gain_and_fades_shape_the_export() {
        if !ffmpeg_available() {
            return;
        }
        // Mean volume in dB over an optional [ss, t] window.
        let mean_volume = |path: &Path, window: Option<(f64, f64)>| -> f64 {
            let mut cmd = Command::new(ffmpeg_bin());
            cmd.args(["-v", "info"]);
            if let Some((ss, t)) = window {
                cmd.args(["-ss", &format!("{ss}"), "-t", &format!("{t}")]);
            }
            let out = cmd
                .arg("-i")
                .arg(path)
                .args(["-af", "volumedetect", "-f", "null", "-"])
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&out.stderr).into_owned();
            let line = text.lines().find(|l| l.contains("mean_volume")).expect("mean_volume");
            line.split("mean_volume:")
                .nth(1)
                .unwrap()
                .trim()
                .trim_end_matches(" dB")
                .trim()
                .parse()
                .unwrap()
        };

        // Gain: -12 dB on the strip drops the rendered mix by ~12 dB.
        let mut tl = audio_timeline(440, 60, 1000);
        let out0 = tmp_out("freecuts-render-gain0");
        render_timeline(&tl, &out0, &RenderSettings::default()).unwrap();
        let v0 = mean_volume(&out0, None);
        let track = tl.tracks[0].id;
        tl.track_mut(track).unwrap().clips[0].audio_strip.gain_db = -12.0;
        let out12 = tmp_out("freecuts-render-gain12");
        render_timeline(&tl, &out12, &RenderSettings::default()).unwrap();
        let v12 = mean_volume(&out12, None);
        assert!(
            (v0 - v12 - 12.0).abs() < 2.0,
            "gain should drop the mix ~12 dB, got {v0} dB -> {v12} dB"
        );

        // EQ: a deep cut at the tone frequency drops the level.
        let mut tl = audio_timeline(440, 60, 1000);
        let track = tl.tracks[0].id;
        tl.track_mut(track).unwrap().clips[0].audio_strip.eq =
            vec![freecuts_core::audio::EqBand { freq_hz: 440.0, gain_db: -30.0, q: 1.0 }];
        let oute = tmp_out("freecuts-render-eq");
        render_timeline(&tl, &oute, &RenderSettings::default()).unwrap();
        let ve = mean_volume(&oute, None);
        assert!(v0 - ve > 12.0, "EQ cut should drop the tone, got {v0} dB -> {ve} dB");
        let _ = std::fs::remove_file(&oute);

        // Fade in over the first second: the start is quieter than the middle.
        let mut tl = audio_timeline(440, 90, 1000);
        let track = tl.tracks[0].id;
        tl.track_mut(track).unwrap().clips[0].audio_strip.fades.fade_in = Frame(30);
        let outf = tmp_out("freecuts-render-fadein");
        render_timeline(&tl, &outf, &RenderSettings::default()).unwrap();
        let start = mean_volume(&outf, Some((0.0, 0.25)));
        let middle = mean_volume(&outf, Some((1.5, 1.0)));
        assert!(
            start < middle - 6.0,
            "the fade-in start should be much quieter, got {start} dB vs {middle} dB"
        );
        for f in [out0, out12, outf] {
            let _ = std::fs::remove_file(f);
        }
    }

    #[test]
    fn output_fps_setting_resamples_the_export() {
        if !ffmpeg_available() {
            return;
        }
        let mut settings = settings_320();
        settings.output_fps = Some(15.0);
        let out = tmp_out("freecuts-render-fps15");
        render_timeline(&sample_timeline(), &out, &settings).unwrap();
        let fps = probe_fps(&out).unwrap();
        assert_eq!(fps, Fps::new(15, 1), "export should be 15 fps");
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn extracts_a_thumbnail_from_a_rendered_video() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let video = tmp_out("freecuts-render-thumb-src");
        render_timeline(&sample_timeline(), &video, &RenderSettings::default()).unwrap();
        let png = std::env::temp_dir().join(format!("freecuts-thumb-{}.png", std::process::id()));
        extract_thumbnail(&video, &png, 96).unwrap();
        let bytes = std::fs::read(&png).unwrap();
        assert!(!bytes.is_empty(), "thumbnail should not be empty");
        assert_eq!(&bytes[..4], &[0x89, b'P', b'N', b'G']);
        let _ = std::fs::remove_file(&video);
        let _ = std::fs::remove_file(&png);
    }

    #[test]
    fn empty_timeline_is_an_error() {
        let tl = Timeline::new(Fps::FPS_30);
        assert!(matches!(segments(&tl, false), Err(RenderError::EmptyTimeline)));
    }

    #[test]
    fn overlapping_video_clips_composite_with_the_top_track_winning() {
        let mut tl = Timeline::new(Fps::FPS_30);
        let a = tl.add_track(TrackKind::Video, "V1");
        let b = tl.add_track(TrackKind::Video, "V2");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(a, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(b, "b", Frame(10), Frame(30))), &mut tl).unwrap();
        let segs = segments(&tl, false).unwrap();
        // V1 (the first track) covers [0,30); V2 shows only where V1 is absent.
        assert_eq!(segs.iter().map(|s| s.frames).collect::<Vec<_>>(), vec![30, 10]);
        assert_eq!(segs[0].color, clip_color("a"));
        assert_eq!(segs[1].color, clip_color("b"));
        assert_eq!(segs.iter().map(|s| s.frames).sum::<i64>(), 40);
    }

    #[test]
    fn clip_color_is_deterministic_and_distinct() {
        assert_eq!(clip_color("intro"), clip_color("intro"));
        assert_ne!(clip_color("intro"), clip_color("main"));
    }

    #[test]
    fn renders_exact_frame_count() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let out = tmp_out("freecuts-render-count");
        render_timeline(&sample_timeline(), &out, &RenderSettings::default()).unwrap();
        assert_eq!(probe_frames(&out).unwrap(), 90);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn renders_photo_clip_held_for_its_duration() {
        if !ffmpeg_available() {
            return;
        }
        let dir = test_dir("photo");
        let png = dir.join("photo.png");
        let status = Command::new(ffmpeg_bin())
            .args(["-y", "-v", "error", "-f", "lavfi", "-i", "color=c=red:s=320x240"])
            .args(["-frames:v", "1"])
            .arg(&png)
            .status()
            .unwrap();
        assert!(status.success());
        let mut tl = Timeline::new(Fps::FPS_30);
        let track = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "photo", Frame(0), Frame(60))), &mut tl)
            .unwrap();
        tl.track_mut(track).unwrap().clips[0].media_path = Some(png.display().to_string());
        let out = tmp_out("freecuts-render-photo");
        let settings = RenderSettings { width: 320, height: 240, ..Default::default() };
        render_timeline(&tl, &out, &settings).unwrap();
        assert_eq!(probe_frames(&out).unwrap(), 60);
        let (r, g, b) = first_pixel(&out);
        assert!(r > 180 && g < 80 && b < 80, "photo should render red, got ({r}, {g}, {b})");
        let _ = std::fs::remove_file(&out);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn renders_video_clip_with_trim_audio_and_speed() {
        if !ffmpeg_available() {
            return;
        }
        let dir = test_dir("video");
        let src = make_test_video(&dir);
        let settings = RenderSettings { width: 320, height: 240, ..Default::default() };

        // Trimmed: play source frames [30, 90) for 60 timeline frames.
        let mut tl = Timeline::new(Fps::FPS_30);
        let track = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "clip", Frame(0), Frame(60))), &mut tl)
            .unwrap();
        {
            let clip = &mut tl.track_mut(track).unwrap().clips[0];
            clip.media_path = Some(src.display().to_string());
            clip.source_in = Frame(30);
        }
        let out = tmp_out("freecuts-render-video");
        render_timeline(&tl, &out, &settings).unwrap();
        assert_eq!(probe_frames(&out).unwrap(), 60);
        assert!(
            probe_audio_codec(&out).unwrap().is_some(),
            "video clip audio must reach the export"
        );
        let _ = std::fs::remove_file(&out);

        // 2x speed: the same 60 timeline frames consume 120 source frames.
        tl.track_mut(track).unwrap().clips[0].speed_milli = 2000;
        let out2 = tmp_out("freecuts-render-video2x");
        render_timeline(&tl, &out2, &settings).unwrap();
        assert_eq!(probe_frames(&out2).unwrap(), 60);
        let _ = std::fs::remove_file(&out2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn renders_text_overlay_in_its_window_only() {
        if !ffmpeg_available() {
            return;
        }
        let mut tl = Timeline::new(Fps::FPS_30);
        let video = tl.add_track(TrackKind::Video, "V1");
        let text = tl.add_track(TrackKind::Text, "T1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(video, "bg", Frame(0), Frame(60))), &mut tl).unwrap();
        tl.track_mut(video).unwrap().clips[0].generator =
            Some(Generator::Solid { r: 30, g: 30, b: 30 });
        h.execute(Box::new(InsertClipCmd::new(text, "Title", Frame(0), Frame(30))), &mut tl)
            .unwrap();
        let mut rich = freecuts_core::RichText::plain("HELLO");
        rich.font_size_px = 160;
        tl.track_mut(text).unwrap().clips[0].rich_text = Some(rich);
        let out = tmp_out("freecuts-render-text");
        let settings = RenderSettings { width: 320, height: 240, ..Default::default() };
        render_timeline(&tl, &out, &settings).unwrap();
        assert_eq!(probe_frames(&out).unwrap(), 60);
        // Frame 15 (inside the text window) has bright text pixels; frame 45
        // (after it) is back to the plain dark background.
        let bright = |frame: i64| -> usize {
            let probe = Command::new(ffmpeg_bin())
                .args(["-v", "error", "-i"])
                .arg(&out)
                .args([
                    "-vf",
                    &format!("select='eq(n\\,{frame})',scale=128:96,format=gray"),
                    "-frames:v",
                    "1",
                    "-f",
                    "rawvideo",
                    "-",
                ])
                .output()
                .unwrap();
            assert!(probe.status.success() && !probe.stdout.is_empty());
            probe.stdout.iter().filter(|b| **b > 150).count()
        };
        let inside = bright(15);
        let after = bright(45);
        assert!(inside > 20, "text window should have bright pixels, got {inside}");
        assert_eq!(after, 0, "text must be gone after its window");
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn renders_mono_filter_to_grayscale() {
        if !ffmpeg_available() {
            return;
        }
        let mut tl = Timeline::new(Fps::FPS_30);
        let track = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "red", Frame(0), Frame(30))), &mut tl)
            .unwrap();
        {
            let clip = &mut tl.track_mut(track).unwrap().clips[0];
            clip.generator = Some(Generator::Solid { r: 255, g: 0, b: 0 });
            clip.color_grade.filter = Some(ColorFilter::Mono);
            clip.color_grade.filter_strength = 1.0;
        }
        let out = tmp_out("freecuts-render-mono");
        let settings = RenderSettings { width: 320, height: 240, ..Default::default() };
        render_timeline(&tl, &out, &settings).unwrap();
        let (r, g, b) = first_pixel(&out);
        assert!(
            (r as i32 - g as i32).abs() < 10 && (g as i32 - b as i32).abs() < 10 && r > 40,
            "mono filter should gray the red frame, got ({r}, {g}, {b})"
        );
        let _ = std::fs::remove_file(&out);
    }

    fn add_solid_clip(
        tl: &mut Timeline,
        kind: TrackKind,
        name: &str,
        rgb: (u8, u8, u8),
        start: i64,
        frames: i64,
    ) -> freecuts_core::TrackId {
        let track = tl.add_track(kind, name);
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, name, Frame(start), Frame(frames))), tl)
            .unwrap();
        tl.track_mut(track).unwrap().clips[0].generator =
            Some(Generator::Solid { r: rgb.0, g: rgb.1, b: rgb.2 });
        track
    }

    #[test]
    fn hue_saturation_and_dissolve_render() {
        if !ffmpeg_available() {
            return;
        }
        // Hue: top is pure green, base is red. Result keeps the green hue
        // on the base's saturation/lightness -> green-dominant.
        let mut tl = solid_timeline((220, 40, 40), 30);
        let top = add_solid_clip(&mut tl, TrackKind::Video, "top", (0, 255, 0), 0, 30);
        tl.track_mut(top).unwrap().clips[0].composite.blend_mode = BlendMode::Hue;
        let out = tmp_out("freecuts-render-hue");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (r, g, b) = pixel_at(&out, 0.5, 0.5);
        assert!(g > r && g > b, "hue of green over red should stay greenish, got ({r}, {g}, {b})");
        let _ = std::fs::remove_file(&out);

        // Saturation: top is saturated red, base is gray -> saturated result.
        let mut tl = solid_timeline((128, 128, 128), 30);
        let top = add_solid_clip(&mut tl, TrackKind::Video, "top", (255, 0, 0), 0, 30);
        tl.track_mut(top).unwrap().clips[0].composite.blend_mode = BlendMode::Saturation;
        let out = tmp_out("freecuts-render-sat");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (r, g, b) = pixel_at(&out, 0.5, 0.5);
        assert!(
            r as i32 - g as i32 > 40 && r as i32 - b as i32 > 40,
            "saturation of red over gray should be reddish, got ({r}, {g}, {b})"
        );
        let _ = std::fs::remove_file(&out);

        // Dissolve at half opacity: the dither leaves some pixels base and
        // some top. Probe single pixels (the box probe would average them).
        let mut tl = solid_timeline((0, 0, 0), 30);
        let top = add_solid_clip(&mut tl, TrackKind::Video, "top", (255, 255, 255), 0, 30);
        tl.track_mut(top).unwrap().clips[0].composite.blend_mode = BlendMode::Dissolve;
        tl.track_mut(top).unwrap().clips[0].composite.opacity = 0.5;
        let out = tmp_out("freecuts-render-dissolve");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let probe = |x: i64, y: i64| -> u8 {
            let raw = Command::new(ffmpeg_bin())
                .args(["-v", "error", "-i"])
                .arg(&out)
                .args([
                    "-vf",
                    &format!("format=rgb24,crop=1:1:{x}:{y}"),
                    "-frames:v",
                    "1",
                    "-f",
                    "rawvideo",
                    "-",
                ])
                .output()
                .unwrap();
            assert!(raw.status.success() && raw.stdout.len() >= 3, "dissolve probe failed");
            raw.stdout[0]
        };
        let samples: Vec<(i64, i64, u8)> =
            (0..10).map(|i| (37 + i * 23, 41 + i * 17, probe(37 + i * 23, 41 + i * 17))).collect();
        let expect_on = |x: i64, y: i64| ((x * 73 + y * 149) % 251) < 125;
        let mut saw_on = false;
        let mut saw_off = false;
        for (x, y, got) in &samples {
            if expect_on(*x, *y) {
                assert!(*got > 200, "pixel ({x}, {y}) should be top (on), got {got}");
                saw_on = true;
            } else {
                assert!(*got < 60, "pixel ({x}, {y}) should be base (off), got {got}");
                saw_off = true;
            }
        }
        assert!(saw_on && saw_off, "the sample set should hit both dither states");
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn keyframed_opacity_animates() {
        if !ffmpeg_available() {
            return;
        }
        use freecuts_core::keyframe::{Interpolation, Keyframe};
        let mut tl = solid_timeline((255, 255, 255), 30);
        let track = tl.tracks[0].id;
        {
            let curve = tl.track_mut(track).unwrap().clips[0].animations.curve_mut("opacity");
            curve.insert(Keyframe::new(Frame(0), 0.0, Interpolation::Linear));
            curve.insert(Keyframe::new(Frame(15), 1.0, Interpolation::Linear));
        }
        let out = tmp_out("freecuts-render-animopacity");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (r0, _, _) = pixel_at_frame(&out, 0, 0.5, 0.5);
        let (r8, _, _) = pixel_at_frame(&out, 8, 0.5, 0.5);
        let (r20, _, _) = pixel_at_frame(&out, 20, 0.5, 0.5);
        assert!(r0 < 40, "frame 0 should be transparent (black), got {r0}");
        assert!(r8 > 80 && r8 < 220, "frame 8 should be mid fade, got {r8}");
        assert!(r20 > 200, "frame 20 should be fully opaque, got {r20}");
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn position_keyframes_slide_the_overlay() {
        if !ffmpeg_available() {
            return;
        }
        use freecuts_core::keyframe::{Interpolation, Keyframe};
        let mut tl = solid_timeline((255, 0, 0), 30);
        let top = add_solid_clip(&mut tl, TrackKind::Video, "top", (255, 255, 255), 0, 30);
        {
            let curve = tl.track_mut(top).unwrap().clips[0].animations.curve_mut("position_x");
            curve.insert(Keyframe::new(Frame(0), 0.25, Interpolation::Linear));
            curve.insert(Keyframe::new(Frame(29), 0.75, Interpolation::Linear));
        }
        let out = tmp_out("freecuts-render-posanim");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        // The green channel tells the white overlay from the red base.
        // Frame 0: centred at 0.25 -> covers the left, not the right.
        let (_, l0, _) = pixel_at_frame(&out, 0, 0.1, 0.5);
        let (_, r0, _) = pixel_at_frame(&out, 0, 0.9, 0.5);
        assert!(l0 > 200 && r0 < 90, "frame 0 should sit left, got g ({l0}, {r0})");
        // Frame 29: centred at 0.75 -> covers the right, not the left.
        let (_, l1, _) = pixel_at_frame(&out, 29, 0.1, 0.5);
        let (_, r1, _) = pixel_at_frame(&out, 29, 0.9, 0.5);
        assert!(r1 > 200 && l1 < 90, "frame 29 should sit right, got g ({l1}, {r1})");
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn scale_animation_resizes_the_overlay() {
        if !ffmpeg_available() {
            return;
        }
        use freecuts_core::keyframe::{Interpolation, Keyframe};
        let mut tl = solid_timeline((255, 0, 0), 30);
        let top = add_solid_clip(&mut tl, TrackKind::Video, "top", (255, 255, 255), 0, 30);
        {
            let curve = tl.track_mut(top).unwrap().clips[0].animations.curve_mut("scale");
            curve.insert(Keyframe::new(Frame(0), 0.5, Interpolation::Linear));
            curve.insert(Keyframe::new(Frame(29), 1.0, Interpolation::Linear));
        }
        let out = tmp_out("freecuts-render-scaleanim");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (r0, g0, _) = pixel_at_frame(&out, 0, 0.05, 0.5);
        let (r1, g1, _) = pixel_at_frame(&out, 25, 0.05, 0.5);
        assert!(
            r0 > 150 && g0 < 90,
            "small overlay should leave red at the edge, got ({r0}, {g0})"
        );
        assert!(
            r1 > 150 && g1 > 150,
            "grown overlay should cover the edge with white, got ({r1}, {g1})"
        );
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn effect_presets_render() {
        if !ffmpeg_available() {
            return;
        }
        use freecuts_core::compositing::ClipEffect;
        // Vignette darkens the corners of a white frame.
        let mut tl = solid_timeline((255, 255, 255), 30);
        let track = tl.tracks[0].id;
        tl.track_mut(track).unwrap().clips[0].composite.effects = vec![ClipEffect::Vignette];
        let out = tmp_out("freecuts-render-vignette");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (c, _, _) = pixel_at(&out, 0.5, 0.5);
        let (k, _, _) = pixel_at(&out, 0.03, 0.03);
        assert!(c > 200 && k + 50 < c, "vignette: centre {c} should beat corner {k}");
        let _ = std::fs::remove_file(&out);

        // Shake moves a gradient between frames (a static clip would not).
        let mut tl = solid_timeline((0, 0, 0), 30);
        let track = tl.tracks[0].id;
        tl.track_mut(track).unwrap().clips[0].generator =
            Some(Generator::Gradient { from: (0, 0, 0), to: (255, 255, 255), angle_deg: 0 });
        tl.track_mut(track).unwrap().clips[0].composite.effects = vec![ClipEffect::Shake];
        let out = tmp_out("freecuts-render-shake");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        // Sum over three probes: the shift is small per pixel but consistent.
        let drift: i32 = [(0.3, 0.5), (0.5, 0.5), (0.7, 0.5)]
            .iter()
            .map(|(fx, fy)| {
                let (a, _, _) = pixel_at_frame(&out, 0, *fx, *fy);
                let (b, _, _) = pixel_at_frame(&out, 10, *fx, *fy);
                (a as i32 - b as i32).abs()
            })
            .sum();
        assert!(drift > 8, "shake should move content between frames, got total drift {drift}");
        let _ = std::fs::remove_file(&out);

        // Glitch and Blur at least render without error.
        let mut tl = solid_timeline((200, 40, 40), 30);
        let track = tl.tracks[0].id;
        tl.track_mut(track).unwrap().clips[0].composite.effects =
            vec![ClipEffect::Glitch, ClipEffect::Blur];
        let out = tmp_out("freecuts-render-glitchblur");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        assert_eq!(probe_frames(&out).unwrap(), 30);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn flip_and_crop_change_the_frame() {
        if !ffmpeg_available() {
            return;
        }
        let g = Generator::Gradient { from: (0, 0, 0), to: (255, 255, 255), angle_deg: 0 };
        let mut tl = generator_timeline(g, 12);
        let track = tl.tracks[0].id;
        // Symmetric probe set: mirroring x maps index i to 4-i.
        let xs = [0.1, 0.3, 0.5, 0.7, 0.9];
        let probe_row =
            |out: &Path| -> Vec<u8> { xs.iter().map(|fx| pixel_at(out, *fx, 0.5).0).collect() };
        let out = tmp_out("freecuts-render-grad");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let before = probe_row(&out);
        // Reference for the crop check: what sits at 3/4 of the frame now.
        let at_three_quarters = pixel_at(&out, 0.75, 0.5).0;
        let (lo, hi) = (before.iter().min().unwrap(), before.iter().max().unwrap());
        assert!(hi - lo > 40, "gradient should vary horizontally, got {before:?}");
        let _ = std::fs::remove_file(&out);

        // Mirror horizontally: every probe takes its mirror partner's value.
        tl.track_mut(track).unwrap().clips[0].composite.transform.flip_h = true;
        let out = tmp_out("freecuts-render-flip");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let after = probe_row(&out);
        for (i, got) in after.iter().enumerate() {
            let expected = before[4 - i];
            assert!(
                (*got as i32 - expected as i32).abs() < 50,
                "flip: probe {i} should be {expected}, got {got} (before {before:?})"
            );
        }
        let _ = std::fs::remove_file(&out);

        // Crop the right half: it is centred, so the frame's 0.26 probe shows
        // what used to be at 0.5 and 0.74 shows what was near the right edge.
        tl.track_mut(track).unwrap().clips[0].composite.transform.flip_h = false;
        tl.track_mut(track).unwrap().clips[0].composite.crop =
            Some(freecuts_core::compositing::Crop { x: 0.5, y: 0.0, w: 0.5, h: 1.0 });
        let out = tmp_out("freecuts-render-crop");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        // Content spans the middle half; the frame centre now shows what
        // was at 3/4 before the crop.
        let (c2, _, _) = pixel_at(&out, 0.5, 0.5);
        assert!(
            (c2 as i32 - at_three_quarters as i32).abs() < 55,
            "crop: centre should match the old 3/4 point {at_three_quarters}, got {c2}"
        );
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn transition_crossfades_between_clips() {
        if !ffmpeg_available() {
            return;
        }
        let mut tl = Timeline::new(Fps::FPS_30);
        let track = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "b", Frame(30), Frame(30))), &mut tl).unwrap();
        {
            let clips = &mut tl.track_mut(track).unwrap().clips;
            clips[0].generator = Some(Generator::Solid { r: 255, g: 0, b: 0 });
            clips[1].generator = Some(Generator::Solid { r: 0, g: 0, b: 255 });
            clips[1].transition_in = Some(
                freecuts_core::template::Transition::new(
                    freecuts_core::template::TransitionKind::Dissolve,
                    Frame(15),
                )
                .unwrap(),
            );
        }
        let out = tmp_out("freecuts-render-transition");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        // Length stays exact: the hold offsets the xfade overlap.
        assert_eq!(probe_frames(&out).unwrap(), 60);
        // Mid-transition the frame is a red/blue blend.
        let (r, g, b) = pixel_at_frame(&out, 37, 0.5, 0.5);
        assert!(
            r > 60 && b > 60 && g < 80,
            "mid-transition should blend red and blue, got ({r}, {g}, {b})"
        );
        // Well before/after the window the clips are pure.
        let (r, _, b) = pixel_at_frame(&out, 5, 0.5, 0.5);
        assert!(r > 200 && b < 60, "before the transition should be red, got ({r}, _, {b})");
        let (r, _, b) = pixel_at_frame(&out, 55, 0.5, 0.5);
        assert!(b > 200 && r < 60, "after the transition should be blue, got ({r}, _, {b})");
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn chroma_key_punches_out_the_key_color() {
        if !ffmpeg_available() {
            return;
        }
        // Green screen on top of a red base: keyed out -> red shows through.
        let mut tl = solid_timeline((255, 0, 0), 30);
        let top = add_solid_clip(&mut tl, TrackKind::Video, "top", (0, 255, 0), 0, 30);
        tl.track_mut(top).unwrap().clips[0].composite.chroma_key.enabled = true;
        let out = tmp_out("freecuts-render-chroma");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (r, g, b) = pixel_at(&out, 0.5, 0.5);
        assert!(
            r > 150 && g < 90 && b < 90,
            "keyed green should reveal the red base, got ({r}, {g}, {b})"
        );
        let _ = std::fs::remove_file(&out);

        // Disabled: the green plate covers the base.
        let mut tl = solid_timeline((255, 0, 0), 30);
        let top = add_solid_clip(&mut tl, TrackKind::Video, "top", (0, 255, 0), 0, 30);
        tl.track_mut(top).unwrap().clips[0].composite.chroma_key.enabled = false;
        let out = tmp_out("freecuts-render-nokey");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (r, g, b) = pixel_at(&out, 0.5, 0.5);
        assert!(
            g > 150 && r < 90 && b < 90,
            "without the key the green plate should cover, got ({r}, {g}, {b})"
        );
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn overlay_opacity_blends_over_base() {
        if !ffmpeg_available() {
            return;
        }
        let mut tl = solid_timeline((0, 0, 255), 30);
        let top = add_solid_clip(&mut tl, TrackKind::Video, "top", (255, 0, 0), 0, 30);
        tl.track_mut(top).unwrap().clips[0].composite.opacity = 0.5;
        let out = tmp_out("freecuts-render-ovopacity");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (r, g, b) = pixel_at(&out, 0.5, 0.5);
        assert!(
            (90..170).contains(&r) && (90..170).contains(&b) && g < 70,
            "50% red over blue should be purple-ish, got ({r}, {g}, {b})"
        );
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn multiply_blend_multiplies_layers() {
        if !ffmpeg_available() {
            return;
        }
        let mut tl = solid_timeline((255, 0, 0), 30);
        let top = add_solid_clip(&mut tl, TrackKind::Video, "top", (128, 128, 128), 0, 30);
        tl.track_mut(top).unwrap().clips[0].composite.blend_mode = BlendMode::Multiply;
        let out = tmp_out("freecuts-render-multiply");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (r, g, b) = pixel_at(&out, 0.5, 0.5);
        assert!(
            (90..170).contains(&r) && g < 50 && b < 50,
            "gray multiply over red should be dark red, got ({r}, {g}, {b})"
        );
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn ellipse_mask_reveals_only_the_inside_on_base() {
        if !ffmpeg_available() {
            return;
        }
        let mut tl = solid_timeline((255, 255, 255), 30);
        let track = tl.tracks[0].id;
        tl.track_mut(track).unwrap().clips[0].composite.masks.push(Mask {
            shape: MaskShape::Ellipse { cx: 0.5, cy: 0.5, rx: 0.25, ry: 0.25 },
            invert: false,
            feather_px: 2.0,
            tracked_target_id: None,
        });
        let out = tmp_out("freecuts-render-mask");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (cr, cg, cb) = pixel_at(&out, 0.5, 0.5);
        let (kr, kg, kb) = pixel_at(&out, 0.05, 0.05);
        assert!(
            cr > 200 && cg > 200 && cb > 200,
            "mask center should be white, got ({cr}, {cg}, {cb})"
        );
        assert!(
            kr < 50 && kg < 50 && kb < 50,
            "mask corner should be black, got ({kr}, {kg}, {kb})"
        );
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn overlay_transform_scales_and_positions() {
        if !ffmpeg_available() {
            return;
        }
        let mut tl = solid_timeline((0, 0, 255), 30);
        let top = add_solid_clip(&mut tl, TrackKind::Video, "top", (255, 0, 0), 0, 30);
        tl.track_mut(top).unwrap().clips[0].composite.transform = ClipTransform {
            position: [0.25, 0.5],
            scale: 0.5,
            rotation_deg: 0.0,
            ..Default::default()
        };
        let out = tmp_out("freecuts-render-transform");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (r, g, b) = pixel_at(&out, 0.25, 0.5);
        assert!(
            r > 150 && g < 80 && b < 80,
            "transformed clip center should be red, got ({r}, {g}, {b})"
        );
        let (r2, g2, b2) = pixel_at(&out, 0.8, 0.5);
        assert!(
            b2 > 150 && r2 < 80,
            "outside the transformed clip should stay blue, got ({r2}, {g2}, {b2})"
        );
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn sticker_png_composites_with_alpha() {
        if !ffmpeg_available() {
            return;
        }
        let dir = test_dir("sticker");
        let png = dir.join("sticker.png");
        // Diamond-shaped opaque blue sticker on transparency, via rawvideo.
        let mut rgba = vec![0u8; 320 * 240 * 4];
        for y in 0..240i32 {
            for x in 0..320i32 {
                if (x - 160).abs() + (y - 120).abs() < 90 {
                    let i = ((y * 320 + x) * 4) as usize;
                    rgba[i] = 30;
                    rgba[i + 1] = 80;
                    rgba[i + 2] = 255;
                    rgba[i + 3] = 255;
                }
            }
        }
        let mut child = Command::new(ffmpeg_bin())
            .args([
                "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", "320x240", "-i",
                "-",
            ])
            .args(["-frames:v", "1"])
            .arg(&png)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.as_mut().unwrap().write_all(&rgba).unwrap();
        assert!(child.wait().unwrap().success());

        let mut tl = solid_timeline((0, 200, 0), 30);
        let sticker = tl.add_track(TrackKind::Sticker, "S1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(sticker, "sticker", Frame(0), Frame(30))), &mut tl)
            .unwrap();
        tl.track_mut(sticker).unwrap().clips[0].media_path = Some(png.display().to_string());
        let out = tmp_out("freecuts-render-sticker");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (r, g, b) = pixel_at(&out, 0.5, 0.5);
        assert!(b > 150 && r < 90, "sticker center should be blue, got ({r}, {g}, {b})");
        let (r2, g2, b2) = pixel_at(&out, 0.05, 0.05);
        assert!(
            g2 > 140 && b2 < 80,
            "sticker corner should stay green base, got ({r2}, {g2}, {b2})"
        );
        let _ = std::fs::remove_file(&out);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn freeform_luma_and_color_masks() {
        if !ffmpeg_available() {
            return;
        }
        // Freeform triangle on a white base.
        let mut tl = solid_timeline((255, 255, 255), 30);
        let track = tl.tracks[0].id;
        tl.track_mut(track).unwrap().clips[0].composite.masks.push(Mask {
            shape: MaskShape::Freeform { points: vec![(0.5, 0.1), (0.9, 0.9), (0.1, 0.9)] },
            invert: false,
            feather_px: 2.0,
            tracked_target_id: None,
        });
        let out = tmp_out("freecuts-render-freeform");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (r, g, b) = pixel_at(&out, 0.5, 0.6);
        assert!(r > 200 && g > 200, "triangle interior should be white, got ({r}, {g}, {b})");
        let (r, g, b) = pixel_at(&out, 0.05, 0.05);
        assert!(
            r < 50 && g < 50 && b < 50,
            "outside triangle should be black, got ({r}, {g}, {b})"
        );
        let _ = std::fs::remove_file(&out);

        // Luma window + color key across four sequential segments.
        let mut tl = Timeline::new(Fps::FPS_30);
        let track = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        for (name, gray, start) in [("a", 128u8, 0i64), ("b", 128, 30)] {
            h.execute(Box::new(InsertClipCmd::new(track, name, Frame(start), Frame(30))), &mut tl)
                .unwrap();
            let clip = tl.track_mut(track).unwrap().clips.last_mut().unwrap();
            clip.generator = Some(Generator::Solid { r: gray, g: gray, b: gray });
            let (min, max) = if start == 0 { (0.3, 0.7) } else { (0.8, 1.0) };
            clip.composite.masks.push(Mask {
                shape: MaskShape::Luma { min, max },
                invert: false,
                feather_px: 8.0,
                tracked_target_id: None,
            });
        }
        for (name, start, key) in
            [("c", 60i64, [1.0f32, 0.0, 0.0]), ("d", 90i64, [0.0f32, 0.0, 1.0])]
        {
            h.execute(Box::new(InsertClipCmd::new(track, name, Frame(start), Frame(30))), &mut tl)
                .unwrap();
            let clip = tl.track_mut(track).unwrap().clips.last_mut().unwrap();
            clip.generator = Some(Generator::Solid { r: 255, g: 0, b: 0 });
            clip.composite.masks.push(Mask {
                shape: MaskShape::Color { key_rgb: key, tolerance: 0.15 },
                invert: false,
                feather_px: 8.0,
                tracked_target_id: None,
            });
        }
        let out = tmp_out("freecuts-render-lumacolor");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (r, _, _) = pixel_at_frame(&out, 15, 0.5, 0.5);
        assert!((100..160).contains(&r), "gray inside luma window should show, got r={r}");
        let (r, _, _) = pixel_at_frame(&out, 45, 0.5, 0.5);
        assert!(r < 50, "gray outside luma window should be black, got r={r}");
        let (r, g, b) = pixel_at_frame(&out, 75, 0.5, 0.5);
        assert!(r > 150 && g < 80, "red inside color key should show, got ({r}, {g}, {b})");
        let (r, g, _) = pixel_at_frame(&out, 105, 0.5, 0.5);
        assert!(r < 50 && g < 50, "red outside blue key should be black, got ({r}, {g})");
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn collage_quadrants_and_screen_blend() {
        if !ffmpeg_available() {
            return;
        }
        // Four solid photos as four tracks, each transformed into a quadrant.
        let mut tl = Timeline::new(Fps::FPS_30);
        let colors = [(0u8, 0u8, 255u8), (255, 0, 0), (0, 200, 0), (255, 220, 0)];
        let quads = [(0.25f32, 0.25f32), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
        for (i, (rgb, pos)) in colors.iter().zip(quads.iter()).enumerate() {
            let track = add_solid_clip(&mut tl, TrackKind::Video, &format!("tile{i}"), *rgb, 0, 30);
            tl.track_mut(track).unwrap().clips[0].composite.transform = ClipTransform {
                position: [pos.0, pos.1],
                scale: 1.0,
                rotation_deg: 0.0,
                size: [0.5, 0.5],
                ..Default::default()
            };
        }
        let out = tmp_out("freecuts-render-collage");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let checks = [
            ((0.25, 0.25), (0, 0, 255)),
            ((0.75, 0.25), (255, 0, 0)),
            ((0.25, 0.75), (0, 200, 0)),
            ((0.75, 0.75), (255, 220, 0)),
        ];
        for ((fx, fy), (er, eg, eb)) in checks {
            let (r, g, b) = pixel_at(&out, fx, fy);
            assert!(
                (r as i32 - er).abs() < 60
                    && (g as i32 - eg).abs() < 60
                    && (b as i32 - eb).abs() < 60,
                "quadrant ({fx}, {fy}) should be ({er}, {eg}, {eb}), got ({r}, {g}, {b})"
            );
        }
        let _ = std::fs::remove_file(&out);

        // Screen blend over black returns the top color.
        let mut tl = solid_timeline((0, 0, 0), 30);
        let top = add_solid_clip(&mut tl, TrackKind::Video, "top", (128, 128, 128), 0, 30);
        tl.track_mut(top).unwrap().clips[0].composite.blend_mode = BlendMode::Screen;
        let out = tmp_out("freecuts-render-screen");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (r, g, b) = pixel_at(&out, 0.5, 0.5);
        assert!(
            (100..160).contains(&r) && (100..160).contains(&g) && (100..160).contains(&b),
            "screen over black should be the top gray, got ({r}, {g}, {b})"
        );
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn base_opacity_dims_over_black() {
        if !ffmpeg_available() {
            return;
        }
        let mut tl = solid_timeline((255, 0, 0), 30);
        let track = tl.tracks[0].id;
        tl.track_mut(track).unwrap().clips[0].composite.opacity = 0.5;
        let out = tmp_out("freecuts-render-baseopacity");
        render_timeline(&tl, &out, &settings_320()).unwrap();
        let (r, g, b) = pixel_at(&out, 0.5, 0.5);
        assert!(
            (90..170).contains(&r) && g < 50,
            "50% red over black should be dark red, got ({r}, {g}, {b})"
        );
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn overlapping_tracks_render_the_full_duration() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let mut tl = Timeline::new(Fps::FPS_30);
        let a = tl.add_track(TrackKind::Video, "V1");
        let b = tl.add_track(TrackKind::Video, "V2");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(a, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(b, "b", Frame(10), Frame(30))), &mut tl).unwrap();
        let out = tmp_out("freecuts-render-overlap");
        render_timeline(&tl, &out, &RenderSettings::default()).unwrap();
        assert_eq!(probe_frames(&out).unwrap(), 40);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn render_is_deterministic() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let a = tmp_out("freecuts-render-det-a");
        let b = tmp_out("freecuts-render-det-b");
        let tl = sample_timeline();
        let settings = RenderSettings::default();
        render_timeline(&tl, &a, &settings).unwrap();
        render_timeline(&tl, &b, &settings).unwrap();
        assert_eq!(decoded_frames_hash(&a).unwrap(), decoded_frames_hash(&b).unwrap());
        let _ = std::fs::remove_file(&a);
        let _ = std::fs::remove_file(&b);
    }
    #[test]
    fn range_export_renders_only_the_range() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let out = tmp_out("freecuts-render-range");
        render_timeline_range(
            &sample_timeline(),
            FrameRange::new(Frame(15), Frame(75)),
            &out,
            &RenderSettings::default(),
        )
        .unwrap();
        assert_eq!(probe_frames(&out).unwrap(), 60);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn range_export_keeps_audio_in_the_range() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        // 3 s timeline with a tone; exporting [30,60) must yield a 1 s file.
        let mut tl = sample_timeline();
        let audio = tl.add_track(TrackKind::Audio, "A1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(audio, "tone", Frame(0), Frame(90))), &mut tl)
            .unwrap();
        tl.track_mut(audio).unwrap().clips[0].generator = Some(Generator::Sine { freq_hz: 440 });
        let out = tmp_out("freecuts-render-range-audio");
        render_timeline_range(
            &tl,
            FrameRange::new(Frame(30), Frame(60)),
            &out,
            &RenderSettings::default(),
        )
        .unwrap();
        assert_eq!(probe_frames(&out).unwrap(), 30);
        let secs = probe_duration_secs(&out).unwrap();
        assert!((secs - 1.0).abs() < 0.2, "range export should be 1 s, got {secs}s");
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn empty_range_is_an_error() {
        let tl = sample_timeline();
        let out = tmp_out("freecuts-render-empty-range");
        assert!(matches!(
            render_timeline_range(
                &tl,
                FrameRange::new(Frame(10), Frame(10)),
                &out,
                &RenderSettings::default()
            ),
            Err(RenderError::EmptyRange)
        ));
    }

    #[test]
    fn markers_become_chapters() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let mut tl = sample_timeline();
        tl.markers.push(freecuts_core::Marker {
            frame: Frame(0),
            label: "Intro".into(),
            color: None,
        });
        tl.markers.push(freecuts_core::Marker {
            frame: Frame(45),
            label: "Main".into(),
            color: None,
        });
        let out = tmp_out("freecuts-render-chapters");
        render_timeline(&tl, &out, &RenderSettings::default()).unwrap();
        let chapters = probe_chapters(&out).unwrap();
        assert_eq!(chapters, vec!["Intro".to_string(), "Main".to_string()]);
        let _ = std::fs::remove_file(&out);
    }
    fn generator_timeline(generator: Generator, frames: i64) -> Timeline {
        let mut tl = Timeline::new(Fps::FPS_30);
        let track = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "gen", Frame(0), Frame(frames))), &mut tl)
            .unwrap();
        tl.track_mut(track).unwrap().clips[0].generator = Some(generator);
        tl
    }

    #[test]
    fn generator_bars_differs_from_solid() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let bars = tmp_out("freecuts-gen-bars");
        let solid = tmp_out("freecuts-gen-solid");
        let settings = RenderSettings::default();
        render_timeline(&generator_timeline(Generator::Bars, 15), &bars, &settings).unwrap();
        render_timeline(&generator_timeline(Generator::solid(255, 0, 0), 15), &solid, &settings)
            .unwrap();
        assert_ne!(decoded_frames_hash(&bars).unwrap(), decoded_frames_hash(&solid).unwrap());
        assert_eq!(probe_frames(&bars).unwrap(), 15);
        let _ = std::fs::remove_file(&bars);
        let _ = std::fs::remove_file(&solid);
    }

    #[test]
    fn generator_noise_is_seeded() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let a = tmp_out("freecuts-gen-noise-a");
        let b = tmp_out("freecuts-gen-noise-b");
        let c = tmp_out("freecuts-gen-noise-c");
        let settings = RenderSettings::default();
        let g = Generator::Noise { seed: 7, strength: 80 };
        render_timeline(&generator_timeline(g, 10), &a, &settings).unwrap();
        render_timeline(&generator_timeline(g, 10), &b, &settings).unwrap();
        render_timeline(
            &generator_timeline(Generator::Noise { seed: 8, strength: 80 }, 10),
            &c,
            &settings,
        )
        .unwrap();
        assert_eq!(decoded_frames_hash(&a).unwrap(), decoded_frames_hash(&b).unwrap());
        assert_ne!(decoded_frames_hash(&a).unwrap(), decoded_frames_hash(&c).unwrap());
        let _ = std::fs::remove_file(&a);
        let _ = std::fs::remove_file(&b);
        let _ = std::fs::remove_file(&c);
    }

    #[test]
    fn generator_gradient_renders_exact_frames() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let out = tmp_out("freecuts-gen-gradient");
        let g = Generator::Gradient { from: (0, 0, 0), to: (255, 255, 255), angle_deg: 0 };
        render_timeline(&generator_timeline(g, 12), &out, &RenderSettings::default()).unwrap();
        assert_eq!(probe_frames(&out).unwrap(), 12);
        let _ = std::fs::remove_file(&out);
    }
    #[test]
    fn timecode_generator_renders_and_is_deterministic() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let a = tmp_out("freecuts-gen-tc-a");
        let b = tmp_out("freecuts-gen-tc-b");
        let settings = RenderSettings::default();
        render_timeline(&generator_timeline(Generator::Timecode, 15), &a, &settings).unwrap();
        render_timeline(&generator_timeline(Generator::Timecode, 15), &b, &settings).unwrap();
        assert_eq!(probe_frames(&a).unwrap(), 15);
        assert_eq!(decoded_frames_hash(&a).unwrap(), decoded_frames_hash(&b).unwrap());
        let _ = std::fs::remove_file(&a);
        let _ = std::fs::remove_file(&b);
    }

    #[test]
    fn timecode_at_formats_frames() {
        assert_eq!(timecode_at(Frame(0), 30), "00:00:00:00");
        assert_eq!(timecode_at(Frame(29), 30), "00:00:00:29");
        assert_eq!(timecode_at(Frame(30), 30), "00:00:01:00");
        assert_eq!(timecode_at(Frame(30 * 3661 + 5), 30), "01:01:01:05");
    }

    #[test]
    fn counter_generator_differs_by_step() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let a = tmp_out("freecuts-gen-count-a");
        let b = tmp_out("freecuts-gen-count-b");
        let settings = RenderSettings::default();
        render_timeline(
            &generator_timeline(Generator::Counter { start: 0, step: 1 }, 10),
            &a,
            &settings,
        )
        .unwrap();
        render_timeline(
            &generator_timeline(Generator::Counter { start: 0, step: 10 }, 10),
            &b,
            &settings,
        )
        .unwrap();
        assert_ne!(decoded_frames_hash(&a).unwrap(), decoded_frames_hash(&b).unwrap());
        let _ = std::fs::remove_file(&a);
        let _ = std::fs::remove_file(&b);
    }
    #[test]
    fn codec_matrix_renders_expected_codecs() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let tl = generator_timeline(Generator::Bars, 5);
        let cases = [
            (VideoCodec::H264, "mp4", "h264"),
            (VideoCodec::Hevc, "mp4", "hevc"),
            (VideoCodec::Av1, "mp4", "av1"),
            (VideoCodec::Vp9, "webm", "vp9"),
            (VideoCodec::ProRes, "mov", "prores"),
            (VideoCodec::DnxHr, "mov", "dnxhd"),
        ];
        for (codec, ext, expected) in cases {
            let out = std::env::temp_dir()
                .join(format!("freecuts-codec-{codec:?}-{}.{ext}", std::process::id()));
            let settings = RenderSettings { codec, ..RenderSettings::default() };
            render_timeline(&tl, &out, &settings).unwrap_or_else(|e| panic!("{codec:?}: {e}"));
            let name = probe_codec(&out).unwrap();
            assert_eq!(name, expected, "{codec:?}");
            assert_eq!(probe_frames(&out).unwrap(), 5, "{codec:?}");
            let _ = std::fs::remove_file(&out);
        }
    }
    #[test]
    fn hardware_on_unsupported_codec_warns_and_uses_software() {
        // Deterministic on every platform: hardware paths only exist for H.264.
        let settings = RenderSettings {
            codec: VideoCodec::Hevc,
            hw: HardwareAccel::Nvenc,
            ..RenderSettings::default()
        };
        let (encoder, warnings) = select_encoder(&settings);
        assert_eq!(encoder, "libx265");
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("only wired for H.264"));
    }

    #[test]
    fn hardware_render_never_degrades_silently() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let out = tmp_out("freecuts-hw-fallback");
        let settings = RenderSettings { hw: HardwareAccel::Nvenc, ..RenderSettings::default() };
        // Either selection warns (encoder missing) or the encode fails and
        // retries with software: either way the report must carry a warning.
        let report =
            render_timeline(&generator_timeline(Generator::Bars, 5), &out, &settings).unwrap();
        assert!(!report.warnings.is_empty(), "hardware degradation must be reported");
        assert_eq!(probe_frames(&out).unwrap(), 5);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn social_presets_have_expected_aspects() {
        assert_eq!(
            RenderSettings::social_preset(SocialPreset::TiktokReelsShorts),
            RenderSettings { width: 1080, height: 1920, ..RenderSettings::default() }
        );
        assert_eq!(
            RenderSettings::social_preset(SocialPreset::Youtube1080p),
            RenderSettings { width: 1920, height: 1080, ..RenderSettings::default() }
        );
        assert_eq!(
            RenderSettings::social_preset(SocialPreset::Square),
            RenderSettings { width: 1080, height: 1080, ..RenderSettings::default() }
        );
    }

    #[test]
    fn social_preset_renders_vertical() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let out = tmp_out("freecuts-social-vertical");
        let settings = RenderSettings::social_preset(SocialPreset::TiktokReelsShorts);
        render_timeline(&generator_timeline(Generator::Bars, 2), &out, &settings).unwrap();
        assert_eq!(probe_dimensions(&out).unwrap(), (1080, 1920));
        let _ = std::fs::remove_file(&out);
    }
    fn generator_timeline_speed(generator: Generator, frames: i64, speed_milli: u32) -> Timeline {
        let mut tl = generator_timeline(generator, frames);
        tl.tracks[0].clips[0].speed_milli = speed_milli;
        tl
    }

    #[test]
    fn speed_changes_rendered_content_and_keeps_frame_count() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let settings = RenderSettings::default();
        let normal = tmp_out("freecuts-speed-1x");
        let fast = tmp_out("freecuts-speed-2x");
        let slow = tmp_out("freecuts-speed-half");
        let g = Generator::Noise { seed: 3, strength: 60 };
        render_timeline(&generator_timeline_speed(g, 12, 1000), &normal, &settings).unwrap();
        render_timeline(&generator_timeline_speed(g, 12, 2000), &fast, &settings).unwrap();
        render_timeline(&generator_timeline_speed(g, 12, 500), &slow, &settings).unwrap();
        assert_eq!(probe_frames(&fast).unwrap(), 12);
        assert_eq!(probe_frames(&slow).unwrap(), 12);
        let h_normal = decoded_frames_hash(&normal).unwrap();
        assert_ne!(h_normal, decoded_frames_hash(&fast).unwrap());
        assert_ne!(h_normal, decoded_frames_hash(&slow).unwrap());
        for f in [&normal, &fast, &slow] {
            let _ = std::fs::remove_file(f);
        }
    }
    fn audio_timeline(freq_hz: u32, frames: i64, speed_milli: u32) -> Timeline {
        let mut tl = Timeline::new(Fps::FPS_30);
        let track = tl.add_track(TrackKind::Audio, "A1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "tone", Frame(0), Frame(frames))), &mut tl)
            .unwrap();
        let clip = &mut tl.track_mut(track).unwrap().clips[0];
        clip.generator = Some(Generator::Sine { freq_hz });
        clip.speed_milli = speed_milli;
        tl
    }

    /// Frequency estimate from zero crossings of the decoded mono audio.
    fn estimate_frequency(path: &Path) -> f64 {
        let out = Command::new(ffmpeg_bin())
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(["-f", "s16le", "-ac", "1", "-ar", "48000", "-"])
            .output()
            .unwrap();
        let samples: Vec<i16> =
            out.stdout.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect();
        if samples.len() < 2 {
            return 0.0;
        }
        let mut crossings = 0u32;
        let mut prev = samples[0];
        for &s in &samples[1..] {
            if (prev < 0) != (s < 0) {
                crossings += 1;
            }
            prev = s;
        }
        let seconds = samples.len() as f64 / 48_000.0;
        crossings as f64 / 2.0 / seconds
    }

    #[test]
    fn sine_audio_renders_audio_stream() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let out = tmp_out("freecuts-audio-sine");
        render_timeline(&audio_timeline(440, 30, 1000), &out, &RenderSettings::default()).unwrap();
        assert_eq!(probe_audio_codec(&out).unwrap().as_deref(), Some("aac"));
        assert_eq!(probe_frames(&out).unwrap(), 30);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn pitch_is_preserved_across_speed() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let normal = tmp_out("freecuts-pitch-1x");
        let fast = tmp_out("freecuts-pitch-2x");
        let slow = tmp_out("freecuts-pitch-half");
        let settings = RenderSettings::default();
        render_timeline(&audio_timeline(440, 60, 1000), &normal, &settings).unwrap();
        render_timeline(&audio_timeline(440, 60, 2000), &fast, &settings).unwrap();
        render_timeline(&audio_timeline(440, 60, 500), &slow, &settings).unwrap();
        for (label, f) in [("1x", &normal), ("2x", &fast), ("0.5x", &slow)] {
            let est = estimate_frequency(f);
            assert!(
                (est - 440.0).abs() < 44.0,
                "{label}: estimated {est} Hz, expected ~440 Hz (pitch must be preserved)"
            );
        }
        for f in [&normal, &fast, &slow] {
            let _ = std::fs::remove_file(f);
        }
    }
}
