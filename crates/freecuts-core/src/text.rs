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
pub struct TextEffects {
    pub stroke_px: u16,
    pub stroke_color: Option<String>,
    pub shadow_px: u16,
    pub shadow_color: Option<String>,
    pub glow_radius: u16,
    pub glow_color: Option<String>,
}

/// Per-glyph style span `[char_start, char_end)` (#80).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlyphSpan {
    pub char_start: usize,
    pub char_end: usize,
    pub font_family: Option<String>,
    pub weight: u16,
    pub italic: bool,
    pub color: Option<String>,
}

/// Rich text element with optional curve path (#80–#82).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichText {
    pub content: String,
    pub font_family: String,
    pub font_size_px: u16,
    pub spans: Vec<GlyphSpan>,
    pub effects: TextEffects,
    /// Optional SVG-like curve path for text-on-curve (#82).
    pub curve_path: Option<String>,
    pub guide: SafeAreaGuide,
}

impl RichText {
    pub fn plain(content: impl Into<String>) -> Self {
        RichText {
            content: content.into(),
            font_family: "Inter".into(),
            font_size_px: 48,
            spans: Vec::new(),
            effects: TextEffects::default(),
            curve_path: None,
            guide: SafeAreaGuide::default(),
        }
    }

    /// Returns true if every line fits within `guide.max_chars_per_line`.
    pub fn within_line_limit(&self) -> bool {
        self.content.lines().all(|l| l.chars().count() <= self.guide.max_chars_per_line)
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
    let (sec, ms) = match sec_part.split_once('.') {
        Some((a, b)) => {
            let ms_str = format!("{b:0<3}");
            (
                a.parse::<i64>().map_err(|_| DomainError::InvalidTime {
                    msg: format!("bad timestamp '{s}'"),
                })?,
                ms_str[..3].parse::<i64>().map_err(|_| DomainError::InvalidTime {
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
        if lines.is_empty() || lines[0] == "WEBVTT" {
            continue;
        }
        let ts_idx = lines.iter().position(|l| l.contains("-->")).ok_or_else(|| {
            DomainError::InvalidTime { msg: "missing '-->' in caption cue".into() }
        })?;
        let (a, b) = lines[ts_idx]
            .split_once("-->")
            .ok_or_else(|| DomainError::InvalidTime { msg: "invalid cue timing line".into() })?;
        let start = ms_to_frame(parse_ts(a)?, fps);
        let end = ms_to_frame(parse_ts(b)?, fps);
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
}
