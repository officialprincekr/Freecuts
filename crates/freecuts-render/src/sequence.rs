//! Image-sequence export: render a [`Timeline`] to a temporary MP4, then let
//! FFmpeg split it into numbered PNG frames.

use crate::{RenderError, RenderSettings, probe_frames, render_timeline};
use freecuts_core::Timeline;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A unique scratch path for the intermediate MP4.
fn temp_video_path() -> std::path::PathBuf {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("freecuts-sequence-{}-{n}.mp4", std::process::id()))
}

/// Extracts every frame of `video` as `out_dir/frame-%04d.png`.
fn extract_frames(video: &Path, out_dir: &Path) -> Result<(), RenderError> {
    let pattern = out_dir.join("frame-%04d.png");
    let output = Command::new("ffmpeg")
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(video)
        .args(["-f", "image2", "-start_number", "1"])
        .arg(&pattern)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                RenderError::FfmpegMissing
            } else {
                RenderError::Io(e)
            }
        })?;
    if !output.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Ok(())
}

/// Renders `timeline` to `out_dir/frame-%04d.png`, returning the frame count.
///
/// The timeline is first rendered to a temporary MP4 (the same pipeline as
/// [`render_timeline`]) which is deleted afterwards, whether or not the frame
/// extraction succeeded.
pub fn render_image_sequence(
    timeline: &Timeline,
    out_dir: &Path,
    settings: &RenderSettings,
) -> Result<u32, RenderError> {
    std::fs::create_dir_all(out_dir)?;
    let temp = temp_video_path();
    let result = (|| {
        render_timeline(timeline, &temp, settings)?;
        let frames = probe_frames(&temp)?;
        let count = u32::try_from(frames).map_err(|_| RenderError::FfmpegFailed {
            code: None,
            stderr: format!("unexpected frame count: {frames}"),
        })?;
        extract_frames(&temp, out_dir)?;
        Ok(count)
    })();
    let _ = std::fs::remove_file(&temp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use freecuts_core::command::History;
    use freecuts_core::commands::InsertClipCmd;
    use freecuts_core::model::TrackKind;
    use freecuts_core::time::{Fps, Frame};

    fn ffmpeg_available() -> bool {
        Command::new("ffmpeg").arg("-version").output().map(|o| o.status.success()).unwrap_or(false)
    }

    fn ninety_frame_timeline() -> Timeline {
        let mut tl = Timeline::new(Fps::FPS_30);
        let track = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(track, "intro", Frame(0), Frame(30))), &mut tl)
            .unwrap();
        h.execute(Box::new(InsertClipCmd::new(track, "main", Frame(45), Frame(45))), &mut tl)
            .unwrap();
        tl
    }

    fn fresh_out_dir(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("freecuts-sequence-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn exports_one_png_per_frame() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let dir = fresh_out_dir("frames");
        let count =
            render_image_sequence(&ninety_frame_timeline(), &dir, &RenderSettings::default())
                .unwrap();
        assert_eq!(count, 90);
        for i in 1..=90 {
            let path = dir.join(format!("frame-{i:04}.png"));
            let len = std::fs::metadata(&path)
                .unwrap_or_else(|e| panic!("missing {}: {e}", path.display()))
                .len();
            assert!(len > 0, "{} is empty", path.display());
        }
        let pngs = std::fs::read_dir(&dir)
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .map(|e| e.file_name().to_string_lossy().ends_with(".png"))
                    .unwrap_or(false)
            })
            .count();
        assert_eq!(pngs, 90);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_timeline_is_an_error() {
        let dir = fresh_out_dir("empty");
        let tl = Timeline::new(Fps::FPS_30);
        let result = render_image_sequence(&tl, &dir, &RenderSettings::default());
        assert!(matches!(result, Err(RenderError::EmptyTimeline)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
