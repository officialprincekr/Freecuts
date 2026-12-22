//! freecuts CLI: project inspection and headless helpers.
//!
//! Rendering (`freecuts render`) requires the freecuts-render crate and an
//! FFmpeg build; it is gated until that lands. This binary always builds with
//! just the shared core.

mod mcp;

use freecuts_ai::ModelManifest;
use freecuts_core::command::History;
use freecuts_core::commands::InsertClipCmd;
use freecuts_core::export::ExportPreset;
use freecuts_core::model::{Timeline, TrackKind};
use freecuts_core::project::Project;
use freecuts_core::time::{Fps, Frame};
use std::path::Path;

const USAGE: &str = "\
freecuts <command>

commands:
  info <project.fctsproj>    print a project summary
  demo <out.fctsproj>        build a small demo project and save it
  presets                    list built-in export presets
  models <manifest.json>     inspect local AI model manifest (offline)
  mcp                        run the MCP server (stdio, for AI agents)
  probe <media>              inspect a media file (ffprobe)
  proxy <media> <out_dir>     build a half-resolution editing proxy
  import <proj.fctsproj> <media>  append a media file as a clip
  looks <preset_dir>         list runtime preset packs (LUTs + color looks)
  render-job <job.json>      render an exported export-job spec
  packs <catalog.json> <dir> fetch/update asset packs listed in a catalog
  version                    print the version
";

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, path] if cmd == "info" => match info(Path::new(path)) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e}");
                std::process::ExitCode::FAILURE
            }
        },
        [cmd, project, out] if cmd == "render" => {
            match render(Path::new(project), Path::new(out)) {
                Ok(()) => std::process::ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::ExitCode::FAILURE
                }
            }
        }
        [cmd, project, out, start, end] if cmd == "render-range" => {
            match render_range(
                Path::new(project),
                Path::new(out),
                start.parse().unwrap_or(0),
                end.parse().unwrap_or(0),
            ) {
                Ok(()) => std::process::ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::ExitCode::FAILURE
                }
            }
        }
        [cmd, project, dir] if cmd == "render-frames" => {
            match render_frames(Path::new(project), Path::new(dir)) {
                Ok(()) => std::process::ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::ExitCode::FAILURE
                }
            }
        }
        [cmd, path] if cmd == "demo" => match demo(Path::new(path)) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e}");
                std::process::ExitCode::FAILURE
            }
        },
        [cmd] if cmd == "presets" => {
            for p in [
                ExportPreset::tiktok(),
                ExportPreset::reels(),
                ExportPreset::shorts(),
                ExportPreset::uhd_4k60_hevc(),
            ] {
                println!(
                    "{:<14} {}x{} @ {} {:?} {} kbps",
                    p.name, p.width, p.height, p.fps, p.codec, p.bitrate_kbps
                );
            }
            std::process::ExitCode::SUCCESS
        }
        [cmd, manifest] if cmd == "models" => match ModelManifest::load(Path::new(manifest)) {
            Ok(m) => {
                for entry in &m.models {
                    println!(
                        "{:<24} {:<14} {:>5} MB  {}",
                        entry.id, entry.kind, entry.size_mb, entry.license
                    );
                }
                std::process::ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {e}");
                std::process::ExitCode::FAILURE
            }
        },
        [cmd] if cmd == "mcp" => mcp::serve_stdio(),
        [cmd, media] if cmd == "probe" => match probe(Path::new(media)) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e}");
                std::process::ExitCode::FAILURE
            }
        },
        [cmd, media, out_dir] if cmd == "proxy" => {
            match proxy(Path::new(media), Path::new(out_dir)) {
                Ok(()) => std::process::ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::ExitCode::FAILURE
                }
            }
        }
        [cmd, catalog, dir] if cmd == "packs" => match packs(Path::new(catalog), Path::new(dir)) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e}");
                std::process::ExitCode::FAILURE
            }
        },
        [cmd, job] if cmd == "render-job" => match render_job(Path::new(job)) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e}");
                std::process::ExitCode::FAILURE
            }
        },
        [cmd, dir] if cmd == "looks" => match looks(Path::new(dir)) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e}");
                std::process::ExitCode::FAILURE
            }
        },
        [cmd, project, media] if cmd == "import" => {
            match import(Path::new(project), Path::new(media)) {
                Ok(()) => std::process::ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::ExitCode::FAILURE
                }
            }
        }
        [cmd] if cmd == "version" || cmd == "--version" => {
            println!("freecuts {}", env!("CARGO_PKG_VERSION"));
            std::process::ExitCode::SUCCESS
        }
        _ => {
            print!("{USAGE}");
            std::process::ExitCode::from(2)
        }
    }
}

fn info(path: &Path) -> Result<(), freecuts_core::DomainError> {
    let project = Project::load(path)?;
    println!("project:        {}", project.name);
    println!("schema:         v{}", project.schema_version);
    println!("fps:            {}", project.timeline.fps);
    println!("duration:       {}", project.timeline.duration());
    for track in &project.timeline.tracks {
        println!(
            "track {:<3} {:<8} {:>3} clip(s){}",
            track.id.0,
            format!("{:?}", track.kind),
            track.clips.len(),
            if track.locked { " [locked]" } else { "" }
        );
    }
    Ok(())
}

fn render(project: &Path, out: &Path) -> Result<(), String> {
    let project = Project::load(project).map_err(|e| e.to_string())?;
    freecuts_render::render_timeline(
        &project.timeline,
        out,
        &freecuts_render::RenderSettings::default(),
    )
    .map_err(|e| e.to_string())?;
    println!("rendered {}", out.display());
    Ok(())
}

fn render_range(project: &Path, out: &Path, start: i64, end: i64) -> Result<(), String> {
    let project = Project::load(project).map_err(|e| e.to_string())?;
    freecuts_render::render_timeline_range(
        &project.timeline,
        freecuts_render::FrameRange::new(Frame(start), Frame(end)),
        out,
        &freecuts_render::RenderSettings::default(),
    )
    .map_err(|e| e.to_string())?;
    println!("rendered {} ({}..{})", out.display(), start, end);
    Ok(())
}

fn render_frames(project: &Path, dir: &Path) -> Result<(), String> {
    let project = Project::load(project).map_err(|e| e.to_string())?;
    let count = freecuts_render::sequence::render_image_sequence(
        &project.timeline,
        dir,
        &freecuts_render::RenderSettings::default(),
    )
    .map_err(|e| e.to_string())?;
    println!("wrote {} PNG frames to {}", count, dir.display());
    Ok(())
}

fn packs(catalog_path: &Path, dir: &Path) -> Result<(), String> {
    let json = std::fs::read_to_string(catalog_path).map_err(|e| e.to_string())?;
    let catalog = freecuts_core::RemoteCatalog::from_json(&json).map_err(|e| e.to_string())?;
    let installed = catalog
        .sync(dir, |url| {
            let out = std::process::Command::new("curl")
                .args(["-fsSL", url])
                .output()
                .map_err(|e| format!("cannot run curl: {e}"))?;
            if !out.status.success() {
                return Err(format!("curl exited with {}", out.status));
            }
            Ok(out.stdout)
        })
        .map_err(|e| e.to_string())?;
    if installed.is_empty() {
        println!("everything in {} is up to date", dir.display());
    } else {
        println!("installed/updated: {}", installed.join(", "));
    }
    Ok(())
}

fn render_job(job_path: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(job_path).map_err(|e| e.to_string())?;
    let job: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let project_path = job
        .get("project_path")
        .and_then(|v| v.as_str())
        .ok_or("job has no project_path - export it again from the app")?;
    let project = Project::load(Path::new(project_path)).map_err(|e| e.to_string())?;
    let preset = job.get("preset").cloned().unwrap_or(serde_json::Value::Null);
    let width = preset.get("width").and_then(|v| v.as_u64()).unwrap_or(1280) as u32;
    let height = preset.get("height").and_then(|v| v.as_u64()).unwrap_or(720) as u32;
    let codec = match preset.get("codec").and_then(|v| v.as_str()).unwrap_or("H264") {
        "Hevc" => freecuts_render::VideoCodec::Hevc,
        "Av1Svt" => freecuts_render::VideoCodec::Av1,
        "Vp9" => freecuts_render::VideoCodec::Vp9,
        "ProRes" => freecuts_render::VideoCodec::ProRes,
        "DnxHr" => freecuts_render::VideoCodec::DnxHr,
        _ => freecuts_render::VideoCodec::H264,
    };
    let output = job.get("output_path").and_then(|v| v.as_str()).unwrap_or("out.mp4");
    let settings = freecuts_render::RenderSettings {
        width,
        height,
        codec,
        ..freecuts_render::RenderSettings::default()
    };
    freecuts_render::render_timeline(&project.timeline, Path::new(output), &settings)
        .map_err(|e| e.to_string())?;
    println!("rendered {} ({}x{})", output, width, height);
    Ok(())
}

fn looks(dir: &Path) -> Result<(), String> {
    let packs = freecuts_core::PresetPack::load_dir(dir).map_err(|e| e.to_string())?;
    if packs.is_empty() {
        println!("no preset packs in {}", dir.display());
        return Ok(());
    }
    for pack in &packs {
        println!("{} v{}", pack.name, pack.version);
        for look in &pack.filters {
            println!("  look  {}", look.name);
        }
        for (name, lut) in &pack.luts {
            println!("  lut   {name} ({}^3)", lut.size);
        }
    }
    Ok(())
}

fn probe(media: &Path) -> Result<(), String> {
    let dimensions = freecuts_render::probe_dimensions(media).ok();
    let fps = freecuts_render::probe_fps(media).map_err(|e| e.to_string())?;
    let duration_secs = freecuts_render::probe_duration_secs(media).map_err(|e| e.to_string())?;
    let audio = freecuts_render::probe_audio_codec(media).map_err(|e| e.to_string())?;
    let codec =
        if dimensions.is_some() { freecuts_render::probe_codec(media).ok() } else { audio.clone() };
    let summary = serde_json::json!({
        "path": media.display().to_string(),
        "kind": if dimensions.is_some() { "video" } else { "audio" },
        "width": dimensions.map(|d| d.0),
        "height": dimensions.map(|d| d.1),
        "fps": format!("{fps}"),
        "duration_secs": duration_secs,
        "codec": codec,
        "audio_codec": audio,
    });
    println!("{summary}");
    Ok(())
}

fn proxy(media: &Path, out_dir: &Path) -> Result<(), String> {
    let info = freecuts_render::generate_proxy(media, out_dir, 0.5).map_err(|e| e.to_string())?;
    println!(
        "wrote {} ({}x{}, scale {})",
        info.proxy_path.display(),
        info.width,
        info.height,
        info.scale
    );
    Ok(())
}

fn import(project_path: &Path, media: &Path) -> Result<(), String> {
    let mut project = Project::load(project_path).map_err(|e| e.to_string())?;
    let duration_secs = freecuts_render::probe_duration_secs(media).map_err(|e| e.to_string())?;
    let fps = project.timeline.fps;
    let rational = fps.rational();
    let frames =
        ((duration_secs * rational.num() as f64 / rational.den() as f64).round() as i64).max(1);
    let kind = if freecuts_render::probe_dimensions(media).is_ok() {
        TrackKind::Video
    } else {
        TrackKind::Audio
    };
    let existing = project.timeline.tracks.iter().find(|t| t.kind == kind).map(|t| t.id);
    let track = existing.unwrap_or_else(|| {
        project.timeline.add_track(kind, if kind == TrackKind::Video { "V1" } else { "A1" })
    });
    let start = project.timeline.duration();
    let mut history = History::new();
    history
        .execute(
            Box::new(InsertClipCmd::new(track, media.display().to_string(), start, Frame(frames))),
            &mut project.timeline,
        )
        .map_err(|e| e.to_string())?;
    project.save(project_path).map_err(|e| e.to_string())?;
    println!(
        "imported {} into {} ({} frames at {}, starting at {})",
        media.display(),
        project_path.display(),
        frames,
        fps,
        start
    );
    Ok(())
}

fn demo(path: &Path) -> Result<(), freecuts_core::DomainError> {
    let mut timeline = Timeline::new(Fps::FPS_29_97);
    let video = timeline.add_track(TrackKind::Video, "V1");
    let audio = timeline.add_track(TrackKind::Audio, "A1");
    let mut history = History::new();
    history.execute(
        Box::new(InsertClipCmd::new(video, "intro", Frame(0), Frame(90))),
        &mut timeline,
    )?;
    history.execute(
        Box::new(InsertClipCmd::new(video, "main", Frame(90), Frame(300))),
        &mut timeline,
    )?;
    history.execute(
        Box::new(InsertClipCmd::new(audio, "music", Frame(0), Frame(390))),
        &mut timeline,
    )?;
    let project = Project::new("demo", timeline);
    project.save(path)?;
    println!("wrote {} ({})", path.display(), project.timeline.duration());
    Ok(())
}
