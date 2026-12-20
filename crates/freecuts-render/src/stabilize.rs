//! Stabilization: vidstabdetect (pass 1) -> vidstabtransform (pass 2),
//! driven by [`freecuts_core::StabilizationConfig`].
//!
//! No clipping: the default `NoClipping` crop mode enables vidstabtransform's
//! auto-zoom (`optzoom`) bounded by `max_zoom_pct`, so black borders never show.

use crate::RenderError;
use freecuts_core::attachments::{StabilizationConfig, StabilizationCrop};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn unique(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let path = Path::new(name);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    let filename = if ext.is_empty() {
        format!("freecuts-{stem}-{}-{nanos}", std::process::id())
    } else {
        format!("freecuts-{stem}-{}-{nanos}.{ext}", std::process::id())
    };
    std::env::temp_dir().join(filename)
}

fn run_ffmpeg(args: &[String]) -> Result<(), RenderError> {
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error"])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                RenderError::FfmpegMissing
            } else {
                RenderError::Io(e)
            }
        })?;
    if !out.status.success() {
        return Err(RenderError::FfmpegFailed {
            code: out.status.code(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        });
    }
    Ok(())
}

/// Runs pass 1 (`vidstabdetect`) on `input` and returns the transforms file.
pub fn detect_transforms(
    input: &Path,
    config: &StabilizationConfig,
) -> Result<PathBuf, RenderError> {
    let trf = unique("stab.trf");
    run_ffmpeg(&[
        "-y".into(),
        "-i".into(),
        input.display().to_string(),
        "-vf".into(),
        format!(
            "vidstabdetect=shakiness={}:accuracy={}:result={}",
            config.shakiness,
            config.accuracy,
            trf.display()
        ),
        "-f".into(),
        "null".into(),
        "-".into(),
    ])?;
    Ok(trf)
}

/// Stabilizes `input` into `output`. Frame count is preserved exactly.
pub fn stabilize_video(
    input: &Path,
    output: &Path,
    config: &StabilizationConfig,
) -> Result<(), RenderError> {
    let trf = match &config.transforms_path {
        Some(cached) => PathBuf::from(cached),
        None => detect_transforms(input, config)?,
    };
    let crop = match config.crop {
        // NoClipping: dynamic auto-zoom, bounded zoom speed from max_zoom_pct,
        // so black borders are never exposed.
        StabilizationCrop::NoClipping => format!(
            ":optzoom=2:zoomspeed={:.2}",
            (config.max_zoom_pct as f64 / 10.0).clamp(0.01, 5.0)
        ),
        StabilizationCrop::BlackBorders => ":optzoom=0:crop=black".to_string(),
    };
    let result = run_ffmpeg(&[
        "-y".into(),
        "-i".into(),
        input.display().to_string(),
        "-vf".into(),
        format!("vidstabtransform=input={}:smoothing={}{crop}", trf.display(), config.smoothing),
        "-c:v".into(),
        "libx264".into(),
        "-preset".into(),
        "veryfast".into(),
        "-crf".into(),
        "18".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-threads".into(),
        "1".into(),
        output.display().to_string(),
    ]);
    if config.transforms_path.is_none() {
        let _ = std::fs::remove_file(&trf);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probe_frames;
    use freecuts_core::attachments::StabilizationConfig;

    fn ffmpeg_available() -> bool {
        Command::new("ffmpeg").arg("-version").output().map(|o| o.status.success()).unwrap_or(false)
    }

    /// Deterministic shaky clip: a moving crop window over a test pattern.
    fn shaky_clip(path: &Path) {
        run_ffmpeg(&[
            "-y".into(),
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            "testsrc2=s=320x240:r=30:d=2".into(),
            "-vf".into(),
            "crop=200:160:x='60+25*sin(n/1.5)':y='40+18*cos(n/2.1)'".into(),
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "veryfast".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-threads".into(),
            "1".into(),
            path.display().to_string(),
        ])
        .unwrap();
    }

    /// Mean frame-to-frame difference (YAVG after tblend=difference).
    /// Shaky footage scores higher than stabilized footage.
    fn motion_energy(path: &Path) -> f64 {
        let out = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-i"])
            .arg(path)
            .args([
                "-vf",
                "tblend=all_mode=difference,signalstats,metadata=print:key=lavfi.signalstats.YAVG:file=-",
                "-f",
                "null",
                "-",
            ])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        let values: Vec<f64> =
            text.lines().filter_map(|l| l.split('=').nth(1)?.trim().parse().ok()).collect();
        if values.is_empty() {
            return 0.0;
        }
        values.iter().sum::<f64>() / values.len() as f64
    }

    #[test]
    fn stabilization_reduces_motion_and_keeps_frames() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let input = unique("shaky.mp4");
        let output = unique("stable.mp4");
        shaky_clip(&input);

        let config = StabilizationConfig::balanced();
        stabilize_video(&input, &output, &config).unwrap();

        assert_eq!(probe_frames(&input).unwrap(), probe_frames(&output).unwrap());

        let before = motion_energy(&input);
        let after = motion_energy(&output);
        assert!(before > 0.0, "the synthetic clip must be shaky");
        assert!(
            after < before * 0.8,
            "stabilized motion energy {after} should be under original {before}"
        );
        for f in [&input, &output] {
            let _ = std::fs::remove_file(f);
        }
    }

    #[test]
    fn stabilization_is_deterministic() {
        if !ffmpeg_available() {
            eprintln!("ffmpeg not available, skipping");
            return;
        }
        let input = unique("shaky-det.mp4");
        let a = unique("stable-a.mp4");
        let b = unique("stable-b.mp4");
        shaky_clip(&input);
        let config = StabilizationConfig::balanced();
        stabilize_video(&input, &a, &config).unwrap();
        stabilize_video(&input, &b, &config).unwrap();
        assert_eq!(
            crate::decoded_frames_hash(&a).unwrap(),
            crate::decoded_frames_hash(&b).unwrap()
        );
        for f in [&input, &a, &b] {
            let _ = std::fs::remove_file(f);
        }
    }
}
