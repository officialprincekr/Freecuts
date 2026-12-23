//! Pure-Rust rich text, captions, word-level timing, and SRT/VTT/ASS
//! parser + serializer (#80–#89). All timing uses integer `Frame` counts.

use crate::error::DomainError;
use crate::time::{Fps, Frame};
use serde::{Deserialize, Serialize};

/// Safe-area / line-length guides (#83).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafeAreaGuide {
    pub enabled: bool,
    pub margin_percent: u8,
    pub max_chars_per_line: usize,
}

impl Default for SafeAreaGuide {
    fn default() -> Self {
        SafeAreaGuide { enabled: true, margin_percent: 10, max_chars_per_line: 42 }
    }
}

/// Optional text decoration layers (#81).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextEffects {
    pub stroke_px: u16,
    pub stroke_color: Option<String>,
    pub shadow_px: u16,
    pub shadow_color: Option<String>,
    pub glow_radius: u16,
    pub glow_color: Option<String>,
}

/// Per-glyph style span `[char_start, char_end)` (#80).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GlyphSpan {
    pub char_start: usize,
    pub char_end: usize,
    pub font_family: Option<String>,
    pub weight: u16,
    pub italic: bool,
    pub color: Option<String>,
}

fn default_font_fallbacks() -> Vec<String> {
    vec!["Roboto".into()]
}

/// Rich text element with optional curve path (#80–#82).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RichText {
    pub content: String,
    pub font_family: String,
    #[serde(default = "default_font_fallbacks")]
    pub font_fallbacks: Vec<String>,
    pub font_size_px: u16,
    #[serde(default)]
    pub color: Option<String>,
    pub spans: Vec<GlyphSpan>,
    pub effects: TextEffects,
    /// Optional SVG-like curve path for text-on-curve (#82).
    pub curve_path: Option<String>,
    pub guide: SafeAreaGuide,
    /// Optional in/loop animation preset.
    #[serde(default)]
    pub animation: Option<TextAnimation>,
}

impl Default for RichText {
    fn default() -> Self {
        RichText::plain("")
    }
}

impl RichText {
    pub fn plain(content: impl Into<String>) -> Self {
        RichText {
            content: content.into(),
            font_family: "Inter".into(),
            font_fallbacks: default_font_fallbacks(),
            font_size_px: 48,
            color: None,
            spans: Vec::new(),
            effects: TextEffects::default(),
            curve_path: None,
            guide: SafeAreaGuide::default(),
            animation: None,
        }
    }

    /// Ordered font resolution chain: primary `font_family` followed by unique non-empty fallbacks.
    pub fn font_chain(&self) -> Vec<&str> {
        let mut chain = Vec::with_capacity(1 + self.font_fallbacks.len());
        let primary = self.font_family.trim();
        if !primary.is_empty() {
            chain.push(primary);
        }
        for fb in &self.font_fallbacks {
            let trimmed = fb.trim();
            if !trimmed.is_empty() && !chain.contains(&trimmed) {
                chain.push(trimmed);
            }
        }
        chain
    }

    pub fn validate(&self) -> Result<(), DomainError> {
        if self.font_family.trim().is_empty() {
            return Err(DomainError::OutOfBounds {
                msg: "rich text font_family cannot be empty".into(),
            });
        }
        if self.font_size_px == 0 {
            return Err(DomainError::OutOfBounds {
                msg: "rich text font_size_px must be > 0".into(),
            });
        }
        if self.guide.margin_percent > 45 {
            return Err(DomainError::OutOfBounds {
                msg: "safe-area margin_percent must be <= 45".into(),
            });
        }
        let char_len = self.content.chars().count();
        for span in &self.spans {
            if span.char_start >= span.char_end || span.char_end > char_len {
                return Err(DomainError::OutOfBounds {
                    msg: format!(
                        "glyph span [{}..{}) out of bounds for {char_len} chars",
                        span.char_start, span.char_end
                    ),
                });
            }
            if span.weight == 0 {
                return Err(DomainError::OutOfBounds {
                    msg: "glyph span weight must be > 0".into(),
                });
            }
            if let Some(ff) = &span.font_family
                && ff.trim().is_empty()
            {
                return Err(DomainError::OutOfBounds {
                    msg: "glyph span font_family cannot be empty".into(),
                });
            }
        }
        Ok(())
    }

    /// Returns true if every line fits within `guide.max_chars_per_line`.
    pub fn within_line_limit(&self) -> bool {
        self.content.lines().all(|l| l.chars().count() <= self.guide.max_chars_per_line)
    }
}

/// Named one-tap text styles for [`RichText`].
///
/// Original preset set: each one only sets look-and-feel fields, so content,
/// glyph spans and the curve path are preserved when applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextStylePreset {
    Clean,
    BoldOutline,
    SoftShadow,
    NeonGlow,
    BoxedCaption,
    TitleCard,
    ComicPop,
    LowerThird,
    Minimal,
    StickerPop,
}

impl TextStylePreset {
    /// Preset catalog, in menu order.
    pub const ALL: [TextStylePreset; 10] = [
        TextStylePreset::Clean,
        TextStylePreset::BoldOutline,
        TextStylePreset::SoftShadow,
        TextStylePreset::NeonGlow,
        TextStylePreset::BoxedCaption,
        TextStylePreset::TitleCard,
        TextStylePreset::ComicPop,
        TextStylePreset::LowerThird,
        TextStylePreset::Minimal,
        TextStylePreset::StickerPop,
    ];

    pub fn name(self) -> &'static str {
        match self {
            TextStylePreset::Clean => "Clean",
            TextStylePreset::BoldOutline => "Bold Outline",
            TextStylePreset::SoftShadow => "Soft Shadow",
            TextStylePreset::NeonGlow => "Neon Glow",
            TextStylePreset::BoxedCaption => "Boxed Caption",
            TextStylePreset::TitleCard => "Title Card",
            TextStylePreset::ComicPop => "Comic Pop",
            TextStylePreset::LowerThird => "Lower Third",
            TextStylePreset::Minimal => "Minimal",
            TextStylePreset::StickerPop => "Sticker Pop",
        }
    }

    /// Applies the style to `text`, keeping its content, spans and curve.
    pub fn apply(self, text: &mut RichText) {
        let (size, effects, color) = match self {
            TextStylePreset::Clean => (48, TextEffects::default(), None),
            TextStylePreset::BoldOutline => (
                56,
                TextEffects {
                    stroke_px: 4,
                    stroke_color: Some("#000000".into()),
                    ..Default::default()
                },
                Some("#FFFFFF".into()),
            ),
            TextStylePreset::SoftShadow => (
                48,
                TextEffects {
                    shadow_px: 6,
                    shadow_color: Some("#00000088".into()),
                    ..Default::default()
                },
                None,
            ),
            TextStylePreset::NeonGlow => (
                52,
                TextEffects {
                    glow_radius: 12,
                    glow_color: Some("#00E5FF".into()),
                    ..Default::default()
                },
                Some("#E0FFFF".into()),
            ),
            TextStylePreset::BoxedCaption => (
                40,
                TextEffects {
                    stroke_px: 2,
                    stroke_color: Some("#111111".into()),
                    ..Default::default()
                },
                Some("#FFFFFF".into()),
            ),
            TextStylePreset::TitleCard => (
                88,
                TextEffects {
                    shadow_px: 4,
                    shadow_color: Some("#00000066".into()),
                    ..Default::default()
                },
                Some("#F5F5F5".into()),
            ),
            TextStylePreset::ComicPop => (
                64,
                TextEffects {
                    stroke_px: 6,
                    stroke_color: Some("#1A1A1A".into()),
                    shadow_px: 8,
                    shadow_color: Some("#FF3B7F".into()),
                    ..Default::default()
                },
                Some("#FFE066".into()),
            ),
            TextStylePreset::LowerThird => (
                36,
                TextEffects {
                    shadow_px: 2,
                    shadow_color: Some("#000000AA".into()),
                    ..Default::default()
                },
                Some("#FFFFFF".into()),
            ),
            TextStylePreset::Minimal => (32, TextEffects::default(), Some("#CCCCCC".into())),
            TextStylePreset::StickerPop => (
                60,
                TextEffects {
                    stroke_px: 5,
                    stroke_color: Some("#FFFFFF".into()),
                    glow_radius: 6,
                    glow_color: Some("#FF9F1C".into()),
                    ..Default::default()
                },
                Some("#FF5C8A".into()),
            ),
        };
        text.font_size_px = size;
        text.effects = effects;
        text.color = color;
    }
}

/// Enter/loop animation for a text or caption element.
///
/// Original preset set in the spirit of short-form editors: every animation
/// is a pure function of the local frame, so preview and export agree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAnimation {
    #[default]
    None,
    FadeIn,
    SlideUp,
    SlideLeft,
    Pop,
    Typewriter,
    Bounce,
    ZoomIn,
    RotateIn,
    Shake,
    Pulse,
    Wave,
    Glitch,
    SlideDown,
    SlideRight,
    FadeOut,
    ZoomOut,
    Spin,
    DropIn,
    Heartbeat,
    Wiggle,
    Float,
    Swing,
    Jitter,
    BounceOut,
}

/// What an animation does at one local frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextAnimationState {
    /// 0..=1 reveal factor.
    pub opacity: f32,
    /// Uniform scale around the element anchor.
    pub scale: f32,
    /// Pixel offset (dx, dy) from the resting position.
    pub offset: [f32; 2],
    /// Characters visible from the left (typewriter); `None` means all.
    pub visible_chars: Option<usize>,
    /// Rotation in degrees around the element anchor.
    pub rotation_deg: f32,
}

impl TextAnimationState {
    const REST: TextAnimationState = TextAnimationState {
        opacity: 1.0,
        scale: 1.0,
        offset: [0.0, 0.0],
        visible_chars: None,
        rotation_deg: 0.0,
    };
}

impl TextAnimation {
    /// Preset catalog, in menu order.
    pub const ALL: [TextAnimation; 25] = [
        TextAnimation::None,
        TextAnimation::FadeIn,
        TextAnimation::SlideUp,
        TextAnimation::SlideLeft,
        TextAnimation::Pop,
        TextAnimation::Typewriter,
        TextAnimation::Bounce,
        TextAnimation::ZoomIn,
        TextAnimation::RotateIn,
        TextAnimation::Shake,
        TextAnimation::Pulse,
        TextAnimation::Wave,
        TextAnimation::Glitch,
        TextAnimation::SlideDown,
        TextAnimation::SlideRight,
        TextAnimation::FadeOut,
        TextAnimation::ZoomOut,
        TextAnimation::Spin,
        TextAnimation::DropIn,
        TextAnimation::Heartbeat,
        TextAnimation::Wiggle,
        TextAnimation::Float,
        TextAnimation::Swing,
        TextAnimation::Jitter,
        TextAnimation::BounceOut,
    ];

    pub fn name(self) -> &'static str {
        match self {
            TextAnimation::None => "None",
            TextAnimation::FadeIn => "Fade In",
            TextAnimation::SlideUp => "Slide Up",
            TextAnimation::SlideLeft => "Slide Left",
            TextAnimation::Pop => "Pop",
            TextAnimation::Typewriter => "Typewriter",
            TextAnimation::Bounce => "Bounce",
            TextAnimation::ZoomIn => "Zoom In",
            TextAnimation::RotateIn => "Rotate In",
            TextAnimation::Shake => "Shake",
            TextAnimation::Pulse => "Pulse",
            TextAnimation::Wave => "Wave",
            TextAnimation::Glitch => "Glitch",
            TextAnimation::SlideDown => "Slide Down",
            TextAnimation::SlideRight => "Slide Right",
            TextAnimation::FadeOut => "Fade Out",
            TextAnimation::ZoomOut => "Zoom Out",
            TextAnimation::Spin => "Spin",
            TextAnimation::DropIn => "Drop In",
            TextAnimation::Heartbeat => "Heartbeat",
            TextAnimation::Wiggle => "Wiggle",
            TextAnimation::Float => "Float",
            TextAnimation::Swing => "Swing",
            TextAnimation::Jitter => "Jitter",
            TextAnimation::BounceOut => "Bounce Out",
        }
    }

    /// Samples the animation at `local_frame` of a `duration`-frame element
    /// holding `char_count` characters. Deterministic; holds its final value
    /// after the element ends.
    pub fn sample(
        self,
        local_frame: Frame,
        duration: Frame,
        char_count: usize,
    ) -> TextAnimationState {
        let t = if duration.0 <= 0 {
            1.0
        } else {
            (local_frame.0.max(0) as f64 / duration.0 as f64).clamp(0.0, 1.0) as f32
        };
        let eased = t * t * (3.0 - 2.0 * t);
        match self {
            TextAnimation::None => TextAnimationState::REST,
            TextAnimation::FadeIn => {
                TextAnimationState { opacity: eased, ..TextAnimationState::REST }
            }
            TextAnimation::SlideUp => TextAnimationState {
                offset: [0.0, (1.0 - eased) * 40.0],
                opacity: eased,
                ..TextAnimationState::REST
            },
            TextAnimation::SlideLeft => TextAnimationState {
                offset: [(1.0 - eased) * 40.0, 0.0],
                opacity: eased,
                ..TextAnimationState::REST
            },
            TextAnimation::Pop => TextAnimationState {
                // Overshoot: 0.6 -> ~1.05 -> 1.0.
                scale: 0.6 + 0.45 * (eased * std::f32::consts::PI).sin() + 0.4 * eased,
                opacity: (t * 4.0).min(1.0),
                ..TextAnimationState::REST
            },
            TextAnimation::Typewriter => TextAnimationState {
                visible_chars: Some(((t * char_count as f32) as usize).min(char_count)),
                ..TextAnimationState::REST
            },
            TextAnimation::Bounce => TextAnimationState {
                offset: [0.0, -((1.0 - t) * (t * std::f32::consts::PI * 3.0).sin().abs() * 24.0)],
                opacity: (t * 3.0).min(1.0),
                ..TextAnimationState::REST
            },
            TextAnimation::ZoomIn => TextAnimationState {
                scale: 0.2 + 0.8 * eased,
                opacity: eased,
                ..TextAnimationState::REST
            },
            TextAnimation::RotateIn => TextAnimationState {
                rotation_deg: (1.0 - eased) * -90.0,
                scale: 0.6 + 0.4 * eased,
                opacity: eased,
                ..TextAnimationState::REST
            },
            // Decaying deterministic jitter - no randomness needed.
            TextAnimation::Shake => {
                let decay = 1.0 - t;
                TextAnimationState {
                    offset: [
                        (local_frame.0 as f32 * 2.1).sin() * 6.0 * decay,
                        (local_frame.0 as f32 * 3.7).cos() * 4.0 * decay,
                    ],
                    ..TextAnimationState::REST
                }
            }
            // Loop animations keep breathing for the whole element duration.
            TextAnimation::Pulse => TextAnimationState {
                scale: 1.0 + 0.08 * (t * std::f32::consts::PI * 6.0).sin(),
                ..TextAnimationState::REST
            },
            TextAnimation::Wave => TextAnimationState {
                offset: [0.0, (t * std::f32::consts::PI * 4.0).sin() * 6.0],
                ..TextAnimationState::REST
            },
            TextAnimation::Glitch => {
                let step = local_frame.0.max(0) as u64;
                let jitter = ((step.wrapping_mul(7919) % 13) as f32 - 6.0) * (1.0 - t);
                TextAnimationState {
                    offset: [jitter, 0.0],
                    opacity: 1.0 - 0.25 * ((step.wrapping_mul(31) % 3) as f32) * (1.0 - t),
                    ..TextAnimationState::REST
                }
            }
            TextAnimation::SlideDown => TextAnimationState {
                offset: [0.0, -(1.0 - eased) * 40.0],
                opacity: eased,
                ..TextAnimationState::REST
            },
            TextAnimation::SlideRight => TextAnimationState {
                offset: [-(1.0 - eased) * 40.0, 0.0],
                opacity: eased,
                ..TextAnimationState::REST
            },
            // Out animations play over the last 30% of the element.
            TextAnimation::FadeOut => TextAnimationState {
                opacity: 1.0 - ((t - 0.7) / 0.3).clamp(0.0, 1.0),
                ..TextAnimationState::REST
            },
            TextAnimation::ZoomOut => {
                let u = ((t - 0.7) / 0.3).clamp(0.0, 1.0);
                let u = u * u * (3.0 - 2.0 * u);
                TextAnimationState {
                    scale: 1.0 + 0.5 * u,
                    opacity: 1.0 - u,
                    ..TextAnimationState::REST
                }
            }
            TextAnimation::Spin => TextAnimationState {
                rotation_deg: eased * 360.0,
                scale: 0.4 + 0.6 * eased,
                opacity: eased,
                ..TextAnimationState::REST
            },
            // Drops from above and settles.
            TextAnimation::DropIn => TextAnimationState {
                offset: [0.0, -(1.0 - eased) * 50.0],
                scale: 1.0 + 0.15 * (1.0 - eased),
                ..TextAnimationState::REST
            },
            // Loops: pulse twice per element duration.
            TextAnimation::Heartbeat => TextAnimationState {
                scale: 1.0 + 0.12 * (t * std::f32::consts::PI * 4.0).sin().abs(),
                ..TextAnimationState::REST
            },
            TextAnimation::Wiggle => TextAnimationState {
                rotation_deg: (t * std::f32::consts::PI * 8.0).sin() * 6.0,
                ..TextAnimationState::REST
            },
            TextAnimation::Float => TextAnimationState {
                offset: [0.0, (t * std::f32::consts::PI * 2.0).sin() * 8.0],
                ..TextAnimationState::REST
            },
            TextAnimation::Swing => TextAnimationState {
                rotation_deg: (t * std::f32::consts::PI * 4.0).sin() * 10.0 * (1.0 - t),
                ..TextAnimationState::REST
            },
            TextAnimation::Jitter => {
                let step = local_frame.0.max(0) as u64;
                TextAnimationState {
                    offset: [
                        ((step.wrapping_mul(2654435761) % 7) as f32 - 3.0),
                        ((step.wrapping_mul(40503) % 5) as f32 - 2.0),
                    ],
                    ..TextAnimationState::REST
                }
            }
            TextAnimation::BounceOut => {
                let u = ((t - 0.7) / 0.3).clamp(0.0, 1.0);
                TextAnimationState {
                    offset: [0.0, (u * std::f32::consts::PI).sin().abs() * 24.0 * u],
                    opacity: 1.0 - u,
                    ..TextAnimationState::REST
                }
            }
        }
    }
}

/// Single word timestamp for karaoke & word-level edits (#84–#86).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptionWord {
    pub text: String,
    pub start: Frame,
    pub end: Frame,
}

/// Caption styling preset (#89).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptionPreset {
    pub name: String,
    pub font_family: String,
    pub font_size_px: u16,
    pub highlight_color: String,
    pub karaoke: bool,
}

impl CaptionPreset {
    pub fn clean_subtitles() -> Self {
        CaptionPreset {
            name: "Clean Subtitles".into(),
            font_family: "Inter".into(),
            font_size_px: 36,
            highlight_color: "#FFE066".into(),
            karaoke: false,
        }
    }

    pub fn karaoke_pop() -> Self {
        CaptionPreset {
            name: "Karaoke Pop".into(),
            font_family: "Inter".into(),
            font_size_px: 44,
            highlight_color: "#00E5FF".into(),
            karaoke: true,
        }
    }
}

/// One caption cue, optionally bilingual with word-level timing (#85–#88).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptionCue {
    pub start: Frame,
    pub end: Frame,
    pub text: String,
    pub secondary_text: Option<String>,
    pub words: Vec<CaptionWord>,
}

impl CaptionCue {
    /// Returns the active word index at `frame` for karaoke highlighting (#85).
    pub fn active_word_at(&self, frame: Frame) -> Option<usize> {
        self.words.iter().position(|w| frame >= w.start && frame < w.end)
    }

    /// Edits one word's text and/or timing with bounds validation (#86).
    pub fn edit_word(
        &mut self,
        index: usize,
        text: String,
        start: Frame,
        end: Frame,
    ) -> Result<(), DomainError> {
        if end <= start {
            return Err(DomainError::InvalidTime { msg: "word end must be after start".into() });
        }
        let w = self
            .words
            .get_mut(index)
            .ok_or(DomainError::OutOfBounds { msg: format!("word index {index} out of bounds") })?;
        w.text = text;
        w.start = start;
        w.end = end;
        Ok(())
    }
}

fn frame_to_ms(frame: Frame, fps: Fps) -> i64 {
    let r = fps.rational();
    (frame.as_i64() as i128 * 1000 * r.den() as i128 / r.num() as i128) as i64
}

fn ms_to_frame(ms: i64, fps: Fps) -> Frame {
    let r = fps.rational();
    Frame(
        ((ms as i128 * r.num() as i128 + 500 * r.den() as i128) / (1000 * r.den() as i128)) as i64,
    )
}

fn format_ts(ms: i64, sep: char) -> String {
    let ms = ms.max(0);
    let h = ms / 3_600_000;
    let m = (ms % 3_600_000) / 60_000;
    let s = (ms % 60_000) / 1_000;
    let rem = ms % 1_000;
    format!("{h:02}:{m:02}:{s:02}{sep}{rem:03}")
}

fn parse_ts(s: &str) -> Result<i64, DomainError> {
    let s = s.trim().replace(',', ".");
    let mut parts = s.split(':');
    let h: i64 = parts
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| DomainError::InvalidTime { msg: format!("bad timestamp '{s}'") })?;
    let m: i64 = parts
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| DomainError::InvalidTime { msg: format!("bad timestamp '{s}'") })?;
    let sec_part = parts
        .next()
        .ok_or_else(|| DomainError::InvalidTime { msg: format!("bad timestamp '{s}'") })?;
    if parts.next().is_some() || h < 0 || !(0..60).contains(&m) {
        return Err(DomainError::InvalidTime { msg: format!("bad timestamp '{s}'") });
    }
    let (sec, ms) = match sec_part.split_once('.') {
        Some((a, b)) => {
            if !b.chars().all(|c| c.is_ascii_digit()) {
                return Err(DomainError::InvalidTime { msg: format!("bad timestamp '{s}'") });
            }
            let ms_digits: String = b.chars().chain(std::iter::repeat('0')).take(3).collect();
            (
                a.parse::<i64>().map_err(|_| DomainError::InvalidTime {
                    msg: format!("bad timestamp '{s}'"),
                })?,
                ms_digits.parse::<i64>().map_err(|_| DomainError::InvalidTime {
                    msg: format!("bad timestamp '{s}'"),
                })?,
            )
        }
        None => (
            sec_part
                .parse::<i64>()
                .map_err(|_| DomainError::InvalidTime { msg: format!("bad timestamp '{s}'") })?,
            0,
        ),
    };
    if !(0..60).contains(&sec) {
        return Err(DomainError::InvalidTime { msg: format!("bad timestamp '{s}'") });
    }
    Ok(h * 3_600_000 + m * 60_000 + sec * 1_000 + ms)
}

/// Exports caption cues to SRT format (#88).
pub fn export_srt(cues: &[CaptionCue], fps: Fps) -> String {
    let mut out = String::new();
    for (i, cue) in cues.iter().enumerate() {
        let s = format_ts(frame_to_ms(cue.start, fps), ',');
        let e = format_ts(frame_to_ms(cue.end, fps), ',');
        out.push_str(&format!("{}\n{s} --> {e}\n{}", i + 1, cue.text));
        if let Some(sec) = &cue.secondary_text {
            out.push('\n');
            out.push_str(sec);
        }
        out.push_str("\n\n");
    }
    out
}

/// Exports caption cues to WebVTT format (#88).
pub fn export_vtt(cues: &[CaptionCue], fps: Fps) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for cue in cues {
        let s = format_ts(frame_to_ms(cue.start, fps), '.');
        let e = format_ts(frame_to_ms(cue.end, fps), '.');
        out.push_str(&format!("{s} --> {e}\n{}", cue.text));
        if let Some(sec) = &cue.secondary_text {
            out.push('\n');
            out.push_str(sec);
        }
        out.push_str("\n\n");
    }
    out
}

/// Exports caption cues to a minimal ASS dialogue script (#88).
pub fn export_ass(cues: &[CaptionCue], fps: Fps) -> String {
    let mut out = String::from(
        "[Script Info]\nScriptType: v4.00+\n\n[Events]\nFormat: Layer, Start, End, Style, Text\n",
    );
    for cue in cues {
        let s_ms = frame_to_ms(cue.start, fps).max(0);
        let e_ms = frame_to_ms(cue.end, fps).max(0);
        let ass_ts = |ms: i64| {
            format!(
                "{}:{:02}:{:02}.{:02}",
                ms / 3_600_000,
                (ms % 3_600_000) / 60_000,
                (ms % 60_000) / 1_000,
                (ms % 1_000) / 10
            )
        };
        let text = match &cue.secondary_text {
            Some(sec) => format!("{}\\N{sec}", cue.text.replace('\n', "\\N")),
            None => cue.text.replace('\n', "\\N"),
        };
        out.push_str(&format!("Dialogue: 0,{},{},Default,{text}\n", ass_ts(s_ms), ass_ts(e_ms)));
    }
    out
}

/// Imports SRT or WebVTT cues into integer-frame `CaptionCue` values (#88).
pub fn import_srt_or_vtt(input: &str, fps: Fps) -> Result<Vec<CaptionCue>, DomainError> {
    let mut cues = Vec::new();
    let normalized = input.replace("\r\n", "\n");
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if lines.is_empty()
            || lines[0].starts_with("WEBVTT")
            || lines[0].starts_with("NOTE")
            || lines[0].starts_with("STYLE")
        {
            continue;
        }
        let ts_idx = lines.iter().position(|l| l.contains("-->")).ok_or_else(|| {
            DomainError::InvalidTime { msg: "missing '-->' in caption cue".into() }
        })?;
        let (a, b) = lines[ts_idx]
            .split_once("-->")
            .ok_or_else(|| DomainError::InvalidTime { msg: "invalid cue timing line".into() })?;
        let start_tok = a
            .split_whitespace()
            .next()
            .ok_or_else(|| DomainError::InvalidTime { msg: "missing start timestamp".into() })?;
        let end_tok = b
            .split_whitespace()
            .next()
            .ok_or_else(|| DomainError::InvalidTime { msg: "missing end timestamp".into() })?;
        let start = ms_to_frame(parse_ts(start_tok)?, fps);
        let end = ms_to_frame(parse_ts(end_tok)?, fps);
        if end <= start {
            return Err(DomainError::InvalidTime { msg: "cue end must be after start".into() });
        }
        let text_lines = &lines[ts_idx + 1..];
        let text = text_lines.first().copied().unwrap_or_default().to_string();
        let secondary_text =
            if text_lines.len() > 1 { Some(text_lines[1..].join("\n")) } else { None };
        cues.push(CaptionCue { start, end, text, secondary_text, words: Vec::new() });
    }
    Ok(cues)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srt_vtt_ass_roundtrip_and_bilingual() {
        let fps = Fps::FPS_30;
        let cues = vec![CaptionCue {
            start: Frame(0),
            end: Frame(60),
            text: "Hello world".into(),
            secondary_text: Some("Namaste duniya".into()),
            words: vec![
                CaptionWord { text: "Hello".into(), start: Frame(0), end: Frame(30) },
                CaptionWord { text: "world".into(), start: Frame(30), end: Frame(60) },
            ],
        }];
        let srt = export_srt(&cues, fps);
        let back = import_srt_or_vtt(&srt, fps).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].start, Frame(0));
        assert_eq!(back[0].end, Frame(60));
        assert_eq!(back[0].text, "Hello world");
        assert_eq!(back[0].secondary_text.as_deref(), Some("Namaste duniya"));

        let vtt = export_vtt(&cues, fps);
        assert!(vtt.starts_with("WEBVTT"));
        assert_eq!(import_srt_or_vtt(&vtt, fps).unwrap().len(), 1);

        let ass = export_ass(&cues, fps);
        assert!(
            ass.contains("Dialogue: 0,0:00:00.00,0:00:02.00,Default,Hello world\\NNamaste duniya")
        );
    }

    #[test]
    fn rich_text_karaoke_word_edit_and_presets() {
        let rt = RichText::plain("Short line");
        assert!(rt.within_line_limit());
        let preset = CaptionPreset::karaoke_pop();
        assert!(preset.karaoke);

        let mut cue = CaptionCue {
            start: Frame(0),
            end: Frame(60),
            text: "one two".into(),
            secondary_text: None,
            words: vec![
                CaptionWord { text: "one".into(), start: Frame(0), end: Frame(20) },
                CaptionWord { text: "two".into(), start: Frame(20), end: Frame(60) },
            ],
        };
        assert_eq!(cue.active_word_at(Frame(10)), Some(0));
        assert_eq!(cue.active_word_at(Frame(25)), Some(1));
        assert_eq!(cue.active_word_at(Frame(60)), None);
        cue.edit_word(1, "TWO".into(), Frame(25), Frame(55)).unwrap();
        assert_eq!(cue.words[1].text, "TWO");
        assert!(cue.edit_word(1, "bad".into(), Frame(50), Frame(50)).is_err());
    }

    #[test]
    fn rich_text_fallbacks_validation_and_vtt_settings() {
        let mut rt = RichText::plain("Hello");
        assert_eq!(rt.font_fallbacks, vec!["Roboto".to_string()]);
        assert_eq!(rt.font_chain(), vec!["Inter", "Roboto"]);
        assert_eq!(rt.validate(), Ok(()));

        // Legacy JSON without font_fallbacks deserializes with ["Roboto"].
        let legacy = r#"{"content":"Hi","font_family":"Inter","font_size_px":32,"spans":[],"effects":{"stroke_px":0,"stroke_color":null,"shadow_px":0,"shadow_color":null,"glow_radius":0,"glow_color":null},"curve_path":null,"guide":{"enabled":true,"margin_percent":10,"max_chars_per_line":42}}"#;
        let decoded: RichText = serde_json::from_str(legacy).unwrap();
        assert_eq!(decoded.font_fallbacks, vec!["Roboto".to_string()]);

        rt.font_size_px = 0;
        assert!(rt.validate().is_err());
        rt.font_size_px = 24;
        rt.spans.push(GlyphSpan {
            char_start: 0,
            char_end: 99,
            font_family: None,
            weight: 700,
            italic: false,
            color: None,
        });
        assert!(rt.validate().is_err());

        // Non-ASCII timestamp must return Err, never panic.
        let bad_vtt = "WEBVTT\n\n00:00:01.é --> 00:00:02.000\nHi\n";
        assert!(import_srt_or_vtt(bad_vtt, Fps::FPS_30).is_err());

        // WebVTT trailing cue settings after end timestamp must parse cleanly.
        let vtt_settings =
            "WEBVTT - Demo\n\n00:00:01.000 --> 00:00:03.000 align:start position:20%\nLine one\n";
        let cues = import_srt_or_vtt(vtt_settings, Fps::FPS_30).unwrap();
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].start, Frame(30));
        assert_eq!(cues[0].end, Frame(90));
        assert_eq!(cues[0].text, "Line one");
    }

    #[test]
    fn text_style_presets_keep_content_and_stay_valid() {
        let mut text = RichText::plain("Hello world");
        text.spans.push(GlyphSpan {
            char_start: 0,
            char_end: 5,
            font_family: None,
            weight: 700,
            italic: false,
            color: None,
        });
        text.curve_path = Some("M 0 0 Q 50 50 100 0".into());
        let content = text.content.clone();
        let spans = text.spans.clone();
        let curve = text.curve_path.clone();

        let mut looks = std::collections::BTreeSet::new();
        for preset in TextStylePreset::ALL {
            preset.apply(&mut text);
            text.validate().unwrap_or_else(|e| panic!("{preset:?} must produce valid text: {e}"));
            assert_eq!(text.content, content);
            assert_eq!(text.spans, spans);
            assert_eq!(text.curve_path, curve);
            looks.insert((preset.name(), text.font_size_px, format!("{:?}", text.effects)));
        }
        assert_eq!(looks.len(), TextStylePreset::ALL.len(), "presets must be distinct");
    }

    #[test]
    fn text_animations_start_hidden_end_at_rest_and_hold() {
        let start = Frame(0);
        let mid = Frame(15);
        let end = Frame(30);
        let after = Frame(90);

        // FadeIn reveals monotonically and rests fully visible.
        let a0 = TextAnimation::FadeIn.sample(start, end, 10);
        let a1 = TextAnimation::FadeIn.sample(mid, end, 10);
        let a2 = TextAnimation::FadeIn.sample(end, end, 10);
        assert_eq!(a0.opacity, 0.0);
        assert!(a0.opacity < a1.opacity && a1.opacity < a2.opacity);
        assert_eq!(a2.opacity, 1.0);
        assert_eq!(TextAnimation::FadeIn.sample(after, end, 10).opacity, 1.0);

        // SlideUp moves up into place.
        assert_eq!(TextAnimation::SlideUp.sample(start, end, 10).offset, [0.0, 40.0]);
        assert_eq!(TextAnimation::SlideUp.sample(end, end, 10).offset, [0.0, 0.0]);

        // Typewriter reveals characters progressively, never beyond the text.
        let chars = TextAnimation::Typewriter.sample(mid, end, 10).visible_chars.unwrap();
        assert!((4..=5).contains(&chars), "half-way through 10 chars: {chars}");
        assert_eq!(TextAnimation::Typewriter.sample(end, end, 10).visible_chars, Some(10));

        // Every preset is deterministic and finite.
        for anim in TextAnimation::ALL {
            let s = anim.sample(mid, end, 8);
            assert_eq!(s, anim.sample(mid, end, 8));
            assert!(s.opacity.is_finite() && s.scale.is_finite());
            assert!(s.offset[0].is_finite() && s.offset[1].is_finite());
            assert!(s.rotation_deg.is_finite());
        }
        // Zero-length elements are treated as finished.
        assert_eq!(TextAnimation::FadeIn.sample(start, Frame(0), 5).opacity, 1.0);
    }

    #[test]
    fn text_animations_are_pairwise_distinct() {
        let mut states = Vec::new();
        for anim in TextAnimation::ALL {
            let mut fingerprint = Vec::new();
            for frame in [0i64, 5, 15, 29, 30, 60] {
                for chars in [0usize, 8] {
                    let s = anim.sample(Frame(frame), Frame(30), chars);
                    fingerprint.extend_from_slice(&[
                        s.opacity,
                        s.scale,
                        s.offset[0],
                        s.offset[1],
                        s.rotation_deg,
                        s.visible_chars.map_or(-1.0, |c| c as f32),
                    ]);
                }
            }
            states.push((anim, fingerprint));
        }
        for (i, (a, fa)) in states.iter().enumerate() {
            for (b, fb) in &states[i + 1..] {
                assert_ne!(fa, fb, "{a:?} and {b:?} behave identically - duplicate animation");
            }
        }
    }
}
