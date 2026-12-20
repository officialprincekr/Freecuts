//! GPU → encoder bridge: composite frames with the wgpu compositor and pipe
//! them into FFmpeg as raw RGBA. This is the export half of #37.
//!
//! Enabled with the `gpu` feature. Requires a Vulkan/Metal/DX12 adapter; the
//! caller decides what to do when `GpuContext::new()` returns `None`.

use crate::{RenderError, RenderSettings, clip_color};
use freecuts_core::{Frame, Timeline, TrackKind};
use freecuts_gpu::{BlendMode, GpuContext, Rgba};
use std::io::Write;
use std::process::{Command, Stdio};

fn to_rgba(rgb: (u8, u8, u8)) -> Rgba {
    Rgba::new(rgb.0 as f32 / 255.0, rgb.1 as f32 / 255.0, rgb.2 as f32 / 255.0, 1.0)
}

/// Composites every video layer active at `frame` on the GPU (bottom track
/// first, each higher track over it with normal blending). Returns RGBA pixels.
pub fn composite_frame(
    gpu: &GpuContext,
    timeline: &Timeline,
    frame: Frame,
    width: u32,
    height: u32,
) -> Vec<[u8; 4]> {
    let mut active: Vec<(u64, Rgba)> = Vec::new();
    for (i, track) in timeline.tracks.iter().enumerate() {
        if !matches!(track.kind, TrackKind::Video) || track.hidden {
            continue;
        }
        for clip in &track.clips {
            if clip.start <= frame && frame < clip.end() {
                active.push((i as u64, to_rgba(clip_color(&clip.name))));
            }
        }
    }
    active.sort_by_key(|(i, _)| *i);
    let Some((_, base)) = active.first().copied() else {
        return gpu.composite(Rgba::BLACK, Rgba::BLACK, BlendMode::Normal, None, width, height);
    };
    let mut bottom = base;
    for (_, top) in active.iter().skip(1) {
        let px = gpu.composite(bottom, *top, BlendMode::Normal, None, width, height);
        bottom = Rgba::new(
            px[0][0] as f32 / 255.0,
            px[0][1] as f32 / 255.0,
            px[0][2] as f32 / 255.0,
            1.0,
        );
    }
    // Always pass the result through the GPU once, even for a single layer.
    gpu.composite(Rgba::BLACK, bottom, BlendMode::Normal, None, width, height)
}

/// Renders one composited frame to a PNG: the headless form of the preview
/// monitor. The interactive surface is app-level (apps/desktop), but the frame
/// itself comes from exactly the same GPU path as export.
pub fn render_preview_png(
    gpu: &GpuContext,
    timeline: &Timeline,
    frame: Frame,
    width: u32,
    height: u32,
    out_path: &std::path::Path,
) -> Result<(), RenderError> {
    let pixels = composite_frame(gpu, timeline, frame, width, height);
    // PPM is trivial to write; FFmpeg converts it to PNG.
    let ppm_path = out_path.with_extension("ppm");
    let mut ppm = Vec::with_capacity(15 + (width * height * 3) as usize);
    ppm.extend_from_slice(format!("P6\n{width} {height}\n255\n").as_bytes());
    for px in &pixels {
        ppm.extend_from_slice(&px[..3]);
    }
    std::fs::write(&ppm_path, ppm)?;
    let output = Command::new("ffmpeg")
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(&ppm_path)
        .args(["-frames:v", "1"])
        .arg(out_path)
        .output()?;
    let _ = std::fs::remove_file(&ppm_path);
    if !output.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Ok(())
}

/// Renders a timeline by compositing each frame on the GPU and encoding the raw
/// RGBA stream with FFmpeg. Frame count is exact.
pub fn render_timeline_gpu(
    gpu: &GpuContext,
    timeline: &Timeline,
    out_path: &std::path::Path,
    settings: &RenderSettings,
) -> Result<(), RenderError> {
    let duration = timeline.duration().as_i64();
    if duration <= 0 {
        return Err(RenderError::EmptyTimeline);
    }
    let fps = format!("{}/{}", timeline.fps.rational().num(), timeline.fps.rational().den());
    let mut child = Command::new("ffmpeg")
        .args(["-y", "-hide_banner", "-loglevel", "error"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-s", &format!("{}x{}", settings.width, settings.height)])
        .args(["-r", &fps, "-i", "-"])
        .args(["-r", &fps])
        .args(["-c:v", "libx264", "-preset", "veryfast", "-crf", &settings.crf.to_string()])
        .args(["-pix_fmt", "yuv420p", "-threads", "1", "-fflags", "+bitexact"])
        .args(["-flags:v", "+bitexact"])
        .arg(out_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                RenderError::FfmpegMissing
            } else {
                RenderError::Io(e)
            }
        })?;
    {
        let stdin = child.stdin.as_mut().expect("stdin piped");
        for f in 0..duration {
            let pixels = composite_frame(gpu, timeline, Frame(f), settings.width, settings.height);
            let bytes: Vec<u8> = pixels.iter().flatten().copied().collect();
            stdin
                .write_all(&bytes)
                .map_err(|e| RenderError::Io(std::io::Error::other(format!("pipe write: {e}"))))?;
        }
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe_frames;
    use freecuts_core::command::History;
    use freecuts_core::commands::InsertClipCmd;
    use freecuts_core::time::Fps;

    fn gpu() -> Option<GpuContext> {
        match GpuContext::new() {
            Some(g) => Some(g),
            None => {
                eprintln!("no GPU adapter, skipping");
                None
            }
        }
    }

    fn ffmpeg_available() -> bool {
        Command::new("ffmpeg").arg("-version").output().map(|o| o.status.success()).unwrap_or(false)
    }

    fn out(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("{name}-{}.mp4", std::process::id()))
    }

    #[test]
    fn composite_frame_stacks_tracks() {
        let Some(g) = gpu() else { return };
        let mut tl = Timeline::new(Fps::FPS_30);
        let v1 = tl.add_track(TrackKind::Video, "V1");
        let v2 = tl.add_track(TrackKind::Video, "V2");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(v1, "lower", Frame(0), Frame(10))), &mut tl).unwrap();
        h.execute(Box::new(InsertClipCmd::new(v2, "upper", Frame(0), Frame(10))), &mut tl).unwrap();
        let pixels = composite_frame(&g, &tl, Frame(0), 8, 8);
        // The upper track wins: exact color of the top clip.
        let expected = clip_color("upper");
        assert_eq!(pixels[0][0], expected.0);
        assert_eq!(pixels[0][1], expected.1);
        assert_eq!(pixels[0][2], expected.2);
    }

    #[test]
    fn composite_frame_is_deterministic() {
        let Some(g) = gpu() else { return };
        let mut tl = Timeline::new(Fps::FPS_30);
        let v1 = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(v1, "a", Frame(0), Frame(10))), &mut tl).unwrap();
        assert_eq!(
            composite_frame(&g, &tl, Frame(3), 8, 8),
            composite_frame(&g, &tl, Frame(3), 8, 8)
        );
    }

    #[test]
    fn gpu_export_writes_exact_frames() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let Some(g) = gpu() else { return };
        let mut tl = Timeline::new(Fps::FPS_30);
        let v1 = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(v1, "a", Frame(0), Frame(12))), &mut tl).unwrap();
        let path = out("freecuts-gpu-export");
        let settings = RenderSettings { width: 64, height: 64, ..RenderSettings::default() };
        render_timeline_gpu(&g, &tl, &path, &settings).unwrap();
        assert_eq!(probe_frames(&path).unwrap(), 12);
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn tracked_bbox_drives_the_mask_per_frame() {
        use freecuts_core::attachments::{
            MotionTrackAttachment, MotionTrackTarget, MotionTrackerKind, TrackedBbox,
        };

        let Some(g) = gpu() else { return };
        let att = MotionTrackAttachment {
            target_id: 1,
            tracker: MotionTrackerKind::NccFallback,
            target: MotionTrackTarget::Clip,
            keyframes: vec![
                TrackedBbox {
                    frame: Frame(0),
                    x: 0.0,
                    y: 0.0,
                    width: 0.5,
                    height: 1.0,
                    confidence: 1.0,
                },
                TrackedBbox {
                    frame: Frame(10),
                    x: 0.5,
                    y: 0.0,
                    width: 0.5,
                    height: 1.0,
                    confidence: 1.0,
                },
            ],
            attach_position: true,
            attach_scale: false,
            attach_rotation: false,
        };
        let white = vec![[255u8, 255, 255, 255]; 16 * 16];
        let composite_at = |frame: Frame| {
            let bb = att.bbox_at(frame).unwrap();
            let mask = freecuts_gpu::Mask::rect(bb.x, bb.y, bb.x + bb.width, bb.y + bb.height);
            g.composite_layer(
                Rgba::new(1.0, 0.0, 0.0, 1.0),
                &white,
                freecuts_gpu::LayerOptions { mask: Some(mask), ..Default::default() },
                16,
                16,
            )
        };
        // Frame 0: mask on the left half.
        let f0 = composite_at(Frame(0));
        assert_eq!(f0[8 * 16 + 2][0], 255);
        assert_eq!(f0[8 * 16 + 13], [255, 0, 0, 255]);
        // Frame 10: mask on the right half.
        let f10 = composite_at(Frame(10));
        assert_eq!(f10[8 * 16 + 2], [255, 0, 0, 255]);
        assert_eq!(f10[8 * 16 + 13][0], 255);
        // Frame 5: halfway, the mask edge sits near the middle.
        let f5 = composite_at(Frame(5));
        assert!(f5[8 * 16 + 7][0] > 0, "mid-frame mask should cover x=7");
    }
    #[test]
    fn preview_png_is_written_from_the_gpu_path() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let Some(g) = gpu() else { return };
        let mut tl = Timeline::new(Fps::FPS_30);
        let v1 = tl.add_track(TrackKind::Video, "V1");
        let mut h = History::new();
        h.execute(Box::new(InsertClipCmd::new(v1, "shot", Frame(0), Frame(5))), &mut tl).unwrap();
        let path =
            std::env::temp_dir().join(format!("freecuts-preview-{}.png", std::process::id()));
        render_preview_png(&g, &tl, Frame(0), 64, 64, &path).unwrap();
        let meta = std::fs::metadata(&path).unwrap();
        assert!(meta.len() > 100, "png should have content, got {} bytes", meta.len());
        let _ = std::fs::remove_file(&path);
    }
}
