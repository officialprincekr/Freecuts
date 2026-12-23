//! Demo render: trimmed video -> held photo (Vintage filter) -> title text.
//! Writes sources and `final.mp4` under the system temp dir and prints paths.
//!
//! Run: cargo run -p freecuts-render --example demo_render

use freecuts_core::color::ColorFilter;
use freecuts_core::command::History;
use freecuts_core::commands::InsertClipCmd;
use freecuts_core::compositing::ClipTransform;
use freecuts_core::model::TrackKind;
use freecuts_core::time::{Fps, Frame};
use freecuts_core::{RichText, Timeline};
use std::path::PathBuf;
use std::process::Command;

fn run_ffmpeg(args: &[std::ffi::OsString]) {
    let status = Command::new(freecuts_render::ffmpeg_bin()).args(args).status().unwrap();
    assert!(status.success(), "ffmpeg failed");
}

fn main() {
    let dir: PathBuf = std::env::temp_dir().join("freecuts-demo-project");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let video = dir.join("clip.mp4");
    run_ffmpeg(&[
        "-y".into(),
        "-v".into(),
        "error".into(),
        "-f".into(),
        "lavfi".into(),
        "-i".into(),
        "testsrc=size=640x360:rate=30:duration=4".into(),
        "-f".into(),
        "lavfi".into(),
        "-i".into(),
        "sine=frequency=440:sample_rate=48000:duration=4".into(),
        "-shortest".into(),
        "-c:v".into(),
        "libx264".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-c:a".into(),
        "aac".into(),
        video.clone().into_os_string(),
    ]);
    let photo = dir.join("photo.png");
    run_ffmpeg(&[
        "-y".into(),
        "-v".into(),
        "error".into(),
        "-f".into(),
        "lavfi".into(),
        "-i".into(),
        "color=c=orange:s=640x360".into(),
        "-frames:v".into(),
        "1".into(),
        photo.clone().into_os_string(),
    ]);

    let mut tl = Timeline::new(Fps::FPS_30);
    let v1 = tl.add_track(TrackKind::Video, "V1");
    let t1 = tl.add_track(TrackKind::Text, "T1");
    let mut h = History::new();
    h.execute(Box::new(InsertClipCmd::new(v1, "video", Frame(0), Frame(60))), &mut tl).unwrap();
    h.execute(Box::new(InsertClipCmd::new(v1, "photo", Frame(60), Frame(60))), &mut tl).unwrap();
    h.execute(Box::new(InsertClipCmd::new(t1, "Title", Frame(30), Frame(90))), &mut tl).unwrap();
    {
        let clips = &mut tl.track_mut(v1).unwrap().clips;
        clips[0].media_path = Some(video.display().to_string());
        clips[0].source_in = Frame(30);
        clips[1].media_path = Some(photo.display().to_string());
        clips[1].color_grade.filter = Some(ColorFilter::Vintage);
        clips[1].color_grade.filter_strength = 1.0;
    }
    let mut rich = RichText::plain("HELLO ALPHA");
    rich.font_size_px = 120;
    tl.track_mut(t1).unwrap().clips[0].rich_text = Some(rich);

    // Diamond sticker (transparent corners) via rawvideo stdin.
    let sticker = dir.join("sticker.png");
    let mut rgba = vec![0u8; 640 * 360 * 4];
    for y in 0..360i32 {
        for x in 0..640i32 {
            if (x - 320).abs() + (y - 180).abs() < 150 {
                let i = ((y * 640 + x) * 4) as usize;
                rgba[i] = 30;
                rgba[i + 1] = 80;
                rgba[i + 2] = 255;
                rgba[i + 3] = 255;
            }
        }
    }
    {
        use std::io::Write;
        let mut child = Command::new(freecuts_render::ffmpeg_bin())
            .args([
                "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", "640x360", "-i",
                "-",
            ])
            .args(["-frames:v", "1"])
            .arg(&sticker)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.as_mut().unwrap().write_all(&rgba).unwrap();
        assert!(child.wait().unwrap().success());
    }
    let s1 = tl.add_track(TrackKind::Sticker, "S1");
    h.execute(Box::new(InsertClipCmd::new(s1, "sticker", Frame(60), Frame(60))), &mut tl).unwrap();
    {
        let clip = &mut tl.track_mut(s1).unwrap().clips[0];
        clip.media_path = Some(sticker.display().to_string());
        clip.composite.transform = ClipTransform {
            position: [0.5, 0.5],
            scale: 0.5,
            rotation_deg: 0.0,
            ..Default::default()
        };
    }

    // Collage segment (frames 120..210): four tiles on four video tracks.
    let tile_colors = ["red", "green", "blue", "yellow"];
    let quads = [(0.25f32, 0.25f32), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
    for (i, (color, pos)) in tile_colors.iter().zip(quads.iter()).enumerate() {
        let tile = dir.join(format!("tile{i}.png"));
        run_ffmpeg(&[
            "-y".into(),
            "-v".into(),
            "error".into(),
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            format!("color=c={color}:s=640x360").into(),
            "-frames:v".into(),
            "1".into(),
            tile.clone().into_os_string(),
        ]);
        let track = if i == 0 { v1 } else { tl.add_track(TrackKind::Video, format!("V{}", i + 1)) };
        h.execute(
            Box::new(InsertClipCmd::new(track, format!("tile{i}"), Frame(120), Frame(90))),
            &mut tl,
        )
        .unwrap();
        let clip = tl.track_mut(track).unwrap().clips.last_mut().unwrap();
        clip.media_path = Some(tile.display().to_string());
        clip.composite.transform = ClipTransform {
            position: [pos.0, pos.1],
            scale: 1.0,
            rotation_deg: 0.0,
            size: [0.5, 0.5],
            ..Default::default()
        };
    }

    let out = dir.join("final.mp4");
    let settings =
        freecuts_render::RenderSettings { width: 640, height: 360, ..Default::default() };
    let report = freecuts_render::render_timeline(&tl, &out, &settings).unwrap();
    println!(
        "rendered {} (encoder {}, warnings: {:?})",
        out.display(),
        report.encoder,
        report.warnings
    );
    println!("frames: {}", freecuts_render::probe_frames(&out).unwrap());
    println!("duration_sec: {:.2}", freecuts_render::probe_duration_secs(&out).unwrap());
    println!("audio_codec: {:?}", freecuts_render::probe_audio_codec(&out).unwrap());
}
