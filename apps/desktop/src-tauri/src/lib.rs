//! FreeCuts desktop shell: a thin Tauri v2 layer over freecuts-core.
//!
//! All editing logic lives in freecuts-core (shared with the CLI and web);
//! this crate only exposes IPC commands and the window.

use freecuts_core::audio::VoiceEffect;
use freecuts_core::color::ColorFilter;
use freecuts_core::text::{
    export_ass, export_srt, export_vtt, import_srt_or_vtt, CaptionCue, RichText, TextAnimation,
    TextStylePreset,
};
use freecuts_core::time::{Fps, Frame};
use freecuts_core::Project;
use tauri::Manager;

/// Loads a `.fctsproj` and returns it as JSON for the frontend.
#[tauri::command]
fn open_project(path: String) -> Result<String, String> {
    let project = Project::load(std::path::Path::new(&path)).map_err(|e| e.to_string())?;
    serde_json::to_string(&project).map_err(|e| e.to_string())
}

/// Saves a project JSON back to a `.fctsproj` (atomic write).
#[tauri::command]
fn save_project(path: String, project_json: String) -> Result<(), String> {
    let project: Project = serde_json::from_str(&project_json).map_err(|e| e.to_string())?;
    project.save_atomic(std::path::Path::new(&path)).map_err(|e| e.to_string())
}

/// Copies a picked project into app storage (unique name) so it shows in
/// the Projects list, and returns its new path. A file already inside the
/// projects dir is returned unchanged.
#[tauri::command]
fn import_project(app: tauri::AppHandle, path: String) -> Result<String, String> {
    let src = std::path::Path::new(&path);
    if !src.is_file() {
        return Err(format!("not a file: {path}"));
    }
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("projects");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if src.parent() == Some(dir.as_path()) {
        return Ok(path);
    }
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or("Imported".into());
    let mut candidate = dir.join(format!("{stem}.fctsproj"));
    let mut n = 2;
    while candidate.exists() {
        candidate = dir.join(format!("{stem} {n}.fctsproj"));
        n += 1;
    }
    std::fs::copy(src, &candidate).map_err(|e| e.to_string())?;
    Ok(candidate.display().to_string())
}

/// Sanitizes an imported file name into a safe storage name.
fn safe_media_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    if safe.is_empty() { "import.bin".into() } else { safe }
}

/// Starts a chunked media import: creates the destination file and returns
/// its path. Large videos are streamed in chunks so the whole file never
/// sits in memory (three copies of it would OOM on a phone).
#[tauri::command]
fn import_media_begin(app: tauri::AppHandle, name: String) -> Result<String, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("media");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(safe_media_name(&name));
    std::fs::File::create(&path).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// Appends one base64 chunk to an in-progress import.
#[tauri::command]
fn import_media_chunk(path: String, data_base64: String) -> Result<(), String> {
    use base64::Engine;
    use std::io::Write;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data_base64)
        .map_err(|e| format!("bad media data: {e}"))?;
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    file.write_all(&bytes).map_err(|e| e.to_string())
}

/// Writes imported media bytes into the app data dir and returns the path.
///
/// The frontend sends the picked file as base64; nothing leaves the device.
#[tauri::command]
fn import_media(
    app: tauri::AppHandle,
    name: String,
    data_base64: String,
) -> Result<String, String> {
    import_media_begin(app, name.clone()).and_then(|path| {
        import_media_chunk(path.clone(), data_base64)?;
        Ok(path)
    })
}

/// Writes an exported file (project, captions, job spec) into app storage
/// and returns its path. Blob downloads are unreliable inside the webview,
/// so every export goes through here.
#[tauri::command]
fn export_file(app: tauri::AppHandle, name: String, data_base64: String) -> Result<String, String> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data_base64)
        .map_err(|e| format!("bad export data: {e}"))?;
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("exports");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') { c } else { '_' })
        .collect();
    let path = dir.join(if safe.is_empty() { "export.txt".into() } else { safe });
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// Lists media imported into app storage.
#[tauri::command]
fn list_media(app: tauri::AppHandle) -> Result<String, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("media");
    let mut rows = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                rows.push(serde_json::json!({
                    "path": path.display().to_string(),
                    "name": path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                    "size": entry.metadata().map(|m| m.len()).unwrap_or(0),
                }));
            }
        }
    }
    rows.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    Ok(serde_json::json!(rows).to_string())
}

/// Lists saved projects in app storage, newest first.
#[tauri::command]
fn list_projects(app: tauri::AppHandle) -> Result<String, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("projects");
    let mut rows = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "fctsproj") {
                let modified = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                rows.push(serde_json::json!({
                    "path": path.display().to_string(),
                    "name": path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                    "modified": modified,
                }));
            }
        }
    }
    rows.sort_by(|a, b| b["modified"].as_u64().cmp(&a["modified"].as_u64()));
    Ok(serde_json::json!(rows).to_string())
}

/// Default on-device location for a project that has not been saved yet.
#[tauri::command]
fn default_project_path(app: tauri::AppHandle, name: String) -> Result<String, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("projects");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') { c } else { '_' })
        .collect();
    Ok(dir.join(format!("{safe}.fctsproj")).display().to_string())
}

/// Sanitizes a user-entered project name into a file-safe stem.
fn safe_project_name(name: &str) -> String {
    let safe: String = name
        .trim()
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') { c } else { '_' })
        .collect();
    safe.trim().to_string()
}

/// Renames a saved project in place. Returns the new path.
#[tauri::command]
fn rename_project(path: String, new_name: String) -> Result<String, String> {
    let old = std::path::Path::new(&path);
    let dir = old.parent().ok_or("project path has no parent directory")?;
    let safe = safe_project_name(&new_name);
    if safe.is_empty() {
        return Err("project name is empty".into());
    }
    let target = dir.join(format!("{safe}.fctsproj"));
    if target == old {
        return Ok(path);
    }
    if target.exists() {
        return Err(format!("a project named \"{safe}\" already exists"));
    }
    std::fs::rename(old, &target).map_err(|e| e.to_string())?;
    Ok(target.display().to_string())
}

/// Deletes a saved project file.
#[tauri::command]
fn delete_project(path: String) -> Result<(), String> {
    std::fs::remove_file(&path).map_err(|e| e.to_string())
}

/// Copies a project next to the original as "<name> copy". Returns the copy's path.
#[tauri::command]
fn duplicate_project(path: String) -> Result<String, String> {
    let old = std::path::Path::new(&path);
    let dir = old.parent().ok_or("project path has no parent directory")?;
    let stem = old.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or("project".into());
    let mut candidate = dir.join(format!("{stem} copy.fctsproj"));
    let mut n = 2;
    while candidate.exists() {
        candidate = dir.join(format!("{stem} copy {n}.fctsproj"));
        n += 1;
    }
    std::fs::copy(old, &candidate).map_err(|e| e.to_string())?;
    Ok(candidate.display().to_string())
}

fn fps_of(num: i64, den: i64) -> Fps {
    Fps::new(num.max(1), den.max(1))
}

/// Parses SRT/VTT text into caption cues JSON at the given frame rate.
#[tauri::command]
fn caption_import(text: String, fps_num: i64, fps_den: i64) -> Result<String, String> {
    let cues = import_srt_or_vtt(&text, fps_of(fps_num, fps_den)).map_err(|e| e.to_string())?;
    serde_json::to_string(&cues).map_err(|e| e.to_string())
}

/// Renders caption cues JSON back to srt, vtt or ass.
#[tauri::command]
fn caption_export(
    cues_json: String,
    format: String,
    fps_num: i64,
    fps_den: i64,
) -> Result<String, String> {
    let cues: Vec<CaptionCue> = serde_json::from_str(&cues_json).map_err(|e| e.to_string())?;
    let fps = fps_of(fps_num, fps_den);
    match format.as_str() {
        "srt" => Ok(export_srt(&cues, fps)),
        "vtt" => Ok(export_vtt(&cues, fps)),
        "ass" => Ok(export_ass(&cues, fps)),
        other => Err(format!("unknown caption format '{other}'")),
    }
}

/// Filler-word cut ranges for word-timed caption cues JSON.
#[tauri::command]
fn find_filler_cuts(cues_json: String) -> Result<String, String> {
    let cues: Vec<CaptionCue> = serde_json::from_str(&cues_json).map_err(|e| e.to_string())?;
    let cuts = freecuts_ai::ops::find_filler_cuts(&cues);
    Ok(serde_json::json!(cuts
        .iter()
        .map(|c| serde_json::json!({"start": c.start.0, "end": c.end.0}))
        .collect::<Vec<_>>())
    .to_string())
}

/// Names of every built-in AI catalog entry, grouped by category.
#[tauri::command]
fn ai_catalog() -> String {
    serde_json::json!({
        "color_filters": ColorFilter::ALL.iter().map(|f| f.name()).collect::<Vec<_>>(),
        "text_animations": TextAnimation::ALL.iter().map(|a| a.name()).collect::<Vec<_>>(),
        "text_styles": TextStylePreset::ALL.iter().map(|s| s.name()).collect::<Vec<_>>(),
        "voice_effects": VoiceEffect::ALL.iter().map(|e| e.name()).collect::<Vec<_>>(),
        "transitions": freecuts_core::template::TransitionKind::ALL.iter().map(|t| t.name()).collect::<Vec<_>>(),
    })
    .to_string()
}

/// Applies a named text style preset to a RichText JSON document.
#[tauri::command]
fn apply_text_style(rich_text_json: String, style: String) -> Result<String, String> {
    let mut text: RichText = serde_json::from_str(&rich_text_json).map_err(|e| e.to_string())?;
    let preset = TextStylePreset::ALL
        .into_iter()
        .find(|p| p.name() == style)
        .ok_or_else(|| format!("unknown text style '{style}'"))?;
    preset.apply(&mut text);
    serde_json::to_string(&text).map_err(|e| e.to_string())
}

/// Sets a text animation preset on a RichText JSON document.
#[tauri::command]
fn set_text_animation(rich_text_json: String, animation: String) -> Result<String, String> {
    let mut text: RichText = serde_json::from_str(&rich_text_json).map_err(|e| e.to_string())?;
    let preset = TextAnimation::ALL
        .into_iter()
        .find(|a| a.name() == animation)
        .ok_or_else(|| format!("unknown animation '{animation}'"))?;
    text.animation = Some(preset);
    serde_json::to_string(&text).map_err(|e| e.to_string())
}

/// Samples a text animation at one local frame.
#[tauri::command]
fn sample_text_animation(
    name: String,
    frame: i64,
    duration: i64,
    char_count: usize,
) -> Result<String, String> {
    let anim = TextAnimation::ALL
        .into_iter()
        .find(|a| a.name() == name)
        .ok_or_else(|| format!("unknown animation '{name}'"))?;
    let state = anim.sample(Frame(frame), Frame(duration), char_count);
    Ok(serde_json::json!({
        "opacity": state.opacity,
        "scale": state.scale,
        "offset": state.offset,
        "visible_chars": state.visible_chars,
        "rotation_deg": state.rotation_deg,
    })
    .to_string())
}

/// Loads runtime preset packs (LUTs + color looks) from a directory.
#[tauri::command]
fn load_preset_packs(dir: String) -> Result<String, String> {
    let packs = freecuts_core::PresetPack::load_dir(std::path::Path::new(&dir))
        .map_err(|e| e.to_string())?;
    Ok(serde_json::json!(
        packs
            .iter()
            .map(|p| serde_json::json!({
                "name": p.name,
                "version": p.version,
                "filters": p.filters.iter().map(|f| f.name.clone()).collect::<Vec<_>>(),
                "luts": p.luts.iter().map(|(n, l)| serde_json::json!({"name": n, "size": l.size})).collect::<Vec<_>>(),
            }))
            .collect::<Vec<_>>()
    )
    .to_string())
}

/// Thumbnail for a media file: images are returned as-is, videos get a PNG
/// frame cached in app storage. Returns "" when no thumbnail can be made.
#[tauri::command]
fn media_thumbnail(app: tauri::AppHandle, path: String) -> Result<String, String> {
    let source = std::path::Path::new(&path);
    let ext = source.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ["png", "jpg", "jpeg", "webp", "gif", "bmp"].contains(&ext.as_str()) {
        return Ok(path);
    }
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("thumbnails");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe: String =
        path.chars().map(|c| if c.is_alphanumeric() || c == '.' { c } else { '_' }).collect();
    let out = dir.join(format!("{safe}.png"));
    freecuts_render::extract_thumbnail(source, &out, 160).map_err(|e| e.to_string())?;
    Ok(out.display().to_string())
}

/// Rendered first frame of a project, cached by path + modification time.
/// Returns "" when the project cannot be rendered.
#[tauri::command]
fn project_thumbnail(app: tauri::AppHandle, path: String) -> Result<String, String> {
    let source = std::path::Path::new(&path);
    let modified = std::fs::metadata(source)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dir =
        app.path().app_data_dir().map_err(|e| e.to_string())?.join("thumbnails").join("projects");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe: String = path.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    let out = dir.join(format!("{safe}-{modified}.png"));
    if out.exists() {
        return Ok(out.display().to_string());
    }
    let project = Project::load(source).map_err(|e| e.to_string())?;
    let mp4 = dir.join(format!("{safe}-{modified}.mp4"));
    let settings =
        freecuts_render::RenderSettings { width: 320, height: 180, ..Default::default() };
    freecuts_render::render_timeline_range(
        &project.timeline,
        freecuts_render::FrameRange::new(Frame(0), Frame(1)),
        &mp4,
        &settings,
    )
    .map_err(|e| e.to_string())?;
    let result = freecuts_render::extract_thumbnail(&mp4, &out, 160).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&mp4);
    result?;
    Ok(out.display().to_string())
}

/// Renders the timeline to an MP4 inside app storage and returns its path.
///
/// Encoding quality: libx264 (CRF) when the FFmpeg build has it, else the
/// best encoder that build reports (MediaCodec on Android) - the selection
/// lives in freecuts-render.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn render_project(
    app: tauri::AppHandle,
    project_json: String,
    width: u32,
    height: u32,
    codec: String,
    container: Option<String>,
    fps: Option<f64>,
    crf: Option<u8>,
) -> Result<String, String> {
    let project: Project = serde_json::from_str(&project_json).map_err(|e| e.to_string())?;
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("exports");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let safe: String = project
        .name
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    let name = if safe.is_empty() { "render".to_string() } else { safe };
    // The extension decides the muxer: mp4 (default) or mkv for anything
    // the mp4 container cannot carry.
    let ext = match container.as_deref() {
        Some("mkv") => "mkv",
        Some("mov") => "mov",
        Some("webm") => "webm",
        _ => "mp4",
    };
    let out = dir.join(format!("{name}.{ext}"));
    let codec = match codec.as_str() {
        "Hevc" => freecuts_render::VideoCodec::Hevc,
        "Av1Svt" => freecuts_render::VideoCodec::Av1,
        "Vp9" => freecuts_render::VideoCodec::Vp9,
        "ProRes" => freecuts_render::VideoCodec::ProRes,
        "DnxHr" => freecuts_render::VideoCodec::DnxHr,
        _ => freecuts_render::VideoCodec::H264,
    };
    let settings = freecuts_render::RenderSettings {
        width: width.max(2),
        height: height.max(2),
        codec,
        output_fps: fps.filter(|r| r.is_finite() && *r > 0.0),
        crf: crf.unwrap_or(freecuts_render::RenderSettings::default().crf),
        ..freecuts_render::RenderSettings::default()
    };
    point_renderer_at_bundled_ffmpeg(&app);
    let out_display = out.display().to_string();
    // Rendering is CPU-heavy: keep it off the async runtime's threads.
    tauri::async_runtime::spawn_blocking(move || {
        freecuts_render::render_timeline(&project.timeline, &out, &settings)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    Ok(out_display)
}

/// Points the renderer at the ffmpeg that ships with this app when the
/// environment has not already chosen one: the APK's native library dir on
/// Android, the bundled resources on desktop.
fn point_renderer_at_bundled_ffmpeg(app: &tauri::AppHandle) {
    if std::env::var_os("FREECUTS_FFMPEG").is_some() {
        return;
    }
    #[cfg(target_os = "android")]
    {
        let _ = app;
        // Outside a real Android app process (e.g. a Tauri dev build on a
        // Termux host) the NDK context is never initialized - do nothing there.
        let in_app = std::env::current_exe()
            .map(|p| {
                p.file_name().map(|n| n.to_string_lossy().contains("app_process")).unwrap_or(false)
            })
            .unwrap_or(false);
        if !in_app {
            return;
        }
        let Ok(dir) = native_library_dir() else { return };
        let ffmpeg = dir.join("libffmpeg.so");
        if !ffmpeg.exists() {
            return;
        }
        std::env::set_var("FREECUTS_FFMPEG", &ffmpeg);
        let ffprobe = dir.join("libffprobe.so");
        if ffprobe.exists() {
            std::env::set_var("FREECUTS_FFPROBE", ffprobe);
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        // The installer ships ffmpeg under the resource dir (bin/ffmpeg.exe).
        let Ok(dir) = app.path().resource_dir() else { return };
        let bin = dir.join("bin");
        let ffmpeg = bin.join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
        if !ffmpeg.exists() {
            return;
        }
        std::env::set_var("FREECUTS_FFMPEG", &ffmpeg);
        let ffprobe = bin.join(if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" });
        if ffprobe.exists() {
            std::env::set_var("FREECUTS_FFPROBE", ffprobe);
        }
    }
}

/// Native library directory of this APK, via the JVM context tao set up.
#[cfg(target_os = "android")]
fn native_library_dir() -> Result<std::path::PathBuf, String> {
    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let context = unsafe { jni::objects::JObject::from_raw(ctx.context().cast()) };
    let info = env
        .call_method(&context, "getApplicationInfo", "()Landroid/content/pm/ApplicationInfo;", &[])
        .map_err(|e| e.to_string())?
        .l()
        .map_err(|e| e.to_string())?;
    let jdir = env
        .get_field(&info, "nativeLibraryDir", "Ljava/lang/String;")
        .map_err(|e| e.to_string())?
        .l()
        .map_err(|e| e.to_string())?;
    let dir: String = env.get_string(&jdir.into()).map_err(|e| e.to_string())?.into();
    Ok(std::path::PathBuf::from(dir))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            open_project,
            save_project,
            import_project,
            caption_import,
            caption_export,
            ai_catalog,
            sample_text_animation,
            load_preset_packs,
            import_media,
            import_media_begin,
            import_media_chunk,
            default_project_path,
            export_file,
            list_projects,
            rename_project,
            delete_project,
            duplicate_project,
            find_filler_cuts,
            list_media,
            apply_text_style,
            set_text_animation,
            media_thumbnail,
            project_thumbnail,
            render_project
        ])
        .run(tauri::generate_context!())
        .expect("error while running FreeCuts");
}
