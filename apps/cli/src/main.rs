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
