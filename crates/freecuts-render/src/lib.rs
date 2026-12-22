//! freecuts-render: renders a [`Timeline`] to an MP4 through the FFmpeg CLI.
//!
//! First working pipeline (W1): every video-track clip becomes a deterministic
//! solid-color segment (color derived from the clip name), gaps render black.
//! Overlapping clips composite painter-style: the first track wins, matching
//! the editor preview. Segments are spliced with an exact-frame `concat`, so
//! the output frame count always equals the timeline duration in frames.
//!
//! The wgpu compositor replaces the solid segments later; the CLI contract
//! (timeline in, file out) stays the same.

#[cfg(feature = "gpu")]
pub mod gpu_bridge;
pub mod sequence;
pub mod stabilize;

use freecuts_core::time::{Fps, Frame};
use freecuts_core::{Generator, Timeline};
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderSettings {
    pub width: u32,
    pub height: u32,
    /// Quality knob (CRF); lower is better quality.
    pub crf: u8,
    pub codec: VideoCodec,
    pub hw: HardwareAccel,
}

impl Default for RenderSettings {
    fn default() -> Self {
        RenderSettings {
            width: 1280,
            height: 720,
            crf: 18,
            codec: VideoCodec::H264,
            hw: HardwareAccel::None,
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
#[derive(Clone, Debug, PartialEq, Eq)]
/// A clip span collected before gap-filling.
struct Span {
    start: Frame,
    end: Frame,
    color: (u8, u8, u8),
    generator: Option<Generator>,
    speed_milli: u32,
}

struct Segment {
    start: Frame,
    frames: i64,
    color: (u8, u8, u8),
    generator: Option<Generator>,
    /// Playback speed in milli-multiples (1000 = 1x).
    speed_milli: u32,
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
fn segments(timeline: &Timeline) -> Result<Vec<Segment>, RenderError> {
    let duration = timeline.duration();
    if duration.as_i64() == 0 {
        return Err(RenderError::EmptyTimeline);
    }
    // Spans with their layer: 0 is topmost.
    let mut spans: Vec<(usize, Span)> = Vec::new();
    for (layer, track) in timeline.tracks.iter().enumerate() {
        if !matches!(track.kind, freecuts_core::TrackKind::Video) || track.hidden {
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
            },
            None => Segment {
                start: a,
                frames: (b - a).as_i64(),
                color: (0, 0, 0),
                generator: None,
                speed_milli: 1000,
            },
        };
        if let Some(last) = out.last_mut()
            && last.start.as_i64() + last.frames == a.as_i64()
            && last.color == seg.color
            && last.generator == seg.generator
            && last.speed_milli == seg.speed_milli
        {
            last.frames += seg.frames;
            continue;
        }
        out.push(seg);
    }
    Ok(out)
}

/// One contiguous span of the audio timeline.
#[derive(Clone, Debug, PartialEq)]
struct AudioSeg {
    frames: i64,
    /// Layers active in this span: sine frequency (None = silent clip) and
    /// playback speed. Empty means silence. Overlapping clips stack here
    /// instead of being dropped.
    layers: Vec<(Option<u32>, u32)>,
}

/// Covers [0, duration) with audio-track content and silence, split at every
/// clip boundary so overlaps become stacked layers of the same interval.
/// Returns empty when the timeline has no audio content at all.
fn audio_segments(timeline: &Timeline) -> Vec<AudioSeg> {
    let duration = timeline.duration();
    if duration.as_i64() == 0 {
        return Vec::new();
    }
    let mut spans: Vec<(Frame, Frame, Option<u32>, u32)> = Vec::new();
    let mut any = false;
    for track in &timeline.tracks {
        if !matches!(track.kind, freecuts_core::TrackKind::Audio) || track.muted {
            continue;
        }
        for clip in &track.clips {
            let freq = match clip.generator {
                Some(Generator::Sine { freq_hz }) => Some(freq_hz),
                _ => None,
            };
            any |= freq.is_some();
            spans.push((clip.start, clip.end(), freq, clip.speed_milli));
        }
    }
    if !any {
        return Vec::new();
    }
    let mut cuts: Vec<Frame> = spans.iter().flat_map(|(s, e, _, _)| [*s, *e]).collect();
    cuts.extend([Frame::ZERO, duration]);
    cuts.sort();
    cuts.dedup();
    let mut out: Vec<AudioSeg> = Vec::new();
    for pair in cuts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if b <= a {
            continue;
        }
        let mut layers: Vec<(Option<u32>, u32)> = spans
            .iter()
            .filter(|(s, e, _, _)| *s <= a && *e >= b)
            .map(|(_, _, f, sp)| (*f, *sp))
            .collect();
        layers.sort();
        let seg = AudioSeg { frames: (b - a).as_i64(), layers };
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

/// Keeps only the [start, end) frame range of the audio segments.
fn slice_audio(segs: &[AudioSeg], start: Frame, end: Frame) -> Vec<AudioSeg> {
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
        out.push(AudioSeg { frames: b - a, layers: seg.layers.clone() });
    }
    out
}

fn fps_value(fps: &str) -> f64 {
    let (n, d) = fps.split_once('/').unwrap_or((fps, "1"));
    let n: f64 = n.parse().unwrap_or(30.0);
    let d: f64 = d.parse().unwrap_or(1.0);
    if d == 0.0 { 30.0 } else { n / d }
}

/// Audio half of the graph: sine/silence sources per layer, pitch-preserving
/// atempo for speed changes, exact trim, amix of stacked layers, then concat
/// into [aout].
fn audio_graph(segs: &[AudioSeg], fps: &str) -> String {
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
        for (k, (freq, speed_milli)) in seg.layers.iter().enumerate() {
            let speed = (*speed_milli as f64 / 1000.0).clamp(0.5, 100.0);
            let tempo = if (speed - 1.0).abs() < f64::EPSILON {
                String::new()
            } else {
                // atempo changes tempo without changing pitch: the point of #29.
                format!(",atempo={speed}")
            };
            let source = match freq {
                Some(f) => format!(
                    "sine=frequency={f}:sample_rate=48000:duration={}",
                    seg.frames as f64 * speed / fps_v + 1.0
                ),
                None => "anullsrc=r=48000:cl=mono".to_string(),
            };
            let label = if seg.layers.len() == 1 { format!("a{i}") } else { format!("l{i}_{k}") };
            parts.push(format!(
                "{source}{tempo},atrim=end_sample={end_sample},asetpts=PTS-STARTPTS[{label}]"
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
                "gradients=s={width}x{height}:r={fps}:d={d}:c0=0x{r0:02x}{g0:02x}{b0:02x}:c1=0x{r1:02x}{g1:02x}{b1:02x}:speed=0"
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

fn filter_graph(
    segments: &[Segment],
    fps: &str,
    width: u32,
    height: u32,
    font: Option<&std::path::Path>,
) -> String {
    let mut parts = Vec::with_capacity(segments.len() + 1);
    for (i, seg) in segments.iter().enumerate() {
        let source = source_expr(seg, fps, width, height, font);
        // Speed: advance source time by the speed factor, then resample back
        // to project fps. Slowing down interpolates frames optically
        // (minterpolate); speeding up drops frames.
        let speed = seg.speed_milli as f64 / 1000.0;
        let retime = if (speed - 1.0).abs() < f64::EPSILON {
            String::new()
        } else if speed < 1.0 {
            format!(
                ",setpts=PTS/{speed},minterpolate=fps={fps}:mi_mode=mci:mc_mode=aobmc:me_mode=bidir:vsbmc=1"
            )
        } else {
            format!(",setpts=PTS/{speed},fps={fps}")
        };
        parts.push(format!(
            "{source}{retime},trim=end_frame={},setpts=PTS-STARTPTS[v{i}]",
            seg.frames
        ));
    }
    let labels: String = (0..segments.len()).map(|i| format!("[v{i}]")).collect();
    parts.push(format!("{}concat=n={}:v=1:a=0[out]", labels, segments.len()));
    parts.join(";")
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
    let mut graph = filter_graph(segments, fps, settings.width, settings.height, font.as_deref());
    if !audio.is_empty() {
        graph.push(';');
        graph.push_str(&audio_graph(audio, fps));
    }
    let mut cmd = Command::new(ffmpeg_bin());
    cmd.args(["-y", "-hide_banner", "-loglevel", "error"]);
    if let Some(chapters) = chapters {
        cmd.arg("-i").arg(chapters);
    }
    cmd.args(["-filter_complex", &graph, "-map", "[out]"]);
    if !audio.is_empty() {
        cmd.args(["-map", "[aout]", "-c:a", "aac", "-b:a", "192k"]);
    }
    if chapters.is_some() {
        cmd.args(["-map_chapters", "0"]);
    }
    cmd.args(["-r", fps]);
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
    let segments = segments(timeline)?;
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
    let result = render_segments(
        &segments,
        &audio,
        &fps,
        if has_chapters { Some(&chapter_path) } else { None },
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
    let segments = segments(timeline)?;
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
            })
        })
        .collect();
    if clipped.is_empty() {
        return Err(RenderError::EmptyRange);
    }
    let fps = format!("{}/{}", timeline.fps.rational().num(), timeline.fps.rational().den());
    let mut warnings = Vec::new();
    let audio = slice_audio(&audio_segments(timeline), range.start, range.end);
    render_segments(&clipped, &audio, &fps, None, out_path, settings, &mut warnings)?;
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
        let segs = segments(&tl).unwrap();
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
        assert!(matches!(segments(&tl), Err(RenderError::EmptyTimeline)));
    }

    #[test]
    fn overlapping_video_clips_composite_with_the_top_track_winning() {
        let mut tl = Timeline::new(Fps::FPS_30);
        let a = tl.add_track(TrackKind::Video, "V1");
        let b = tl.add_track(TrackKind::Video, "V2");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(a, "a", Frame(0), Frame(30))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(b, "b", Frame(10), Frame(30))), &mut tl).unwrap();
        let segs = segments(&tl).unwrap();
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
