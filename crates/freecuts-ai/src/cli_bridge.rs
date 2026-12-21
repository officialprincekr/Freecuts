//! Local CLI bridges for model runtimes that ship as command-line tools
//! (faster-whisper / whisper, Piper TTS).
//!
//! Everything here is plain std: small WAV (PCM16 / f32) reader-writer, a
//! linear resampler, a unique temp dir, and a guarded process runner. The
//! adapters decide *whether* a tool is installed (read-only probing in
//! [`crate::runtime`]); this module only executes once that decision is made.

use crate::error::AiError;
use crate::job::CancelToken;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

/// Creates a unique scratch directory under the system temp dir.
pub(crate) fn unique_temp_dir(prefix: &str) -> Result<PathBuf, AiError> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("{prefix}_{}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| AiError::InvalidInput {
        msg: format!("cannot create temp dir {}: {e}", dir.display()),
    })?;
    Ok(dir)
}

/// Runs `bin args...`, optionally feeding `stdin` and polling `cancel`, and returns the output.
///
/// Stdout and stderr pipes are drained concurrently so large outputs never deadlock
/// while waiting or cancelling.
pub(crate) fn run_command(
    bin: &Path,
    args: &[String],
    stdin_bytes: Option<&[u8]>,
    cancel: Option<&CancelToken>,
) -> Result<Output, AiError> {
    use std::io::{Read, Write};
    if let Some(tok) = cancel {
        tok.check("cli_bridge")?;
    }
    let mut cmd = Command::new(bin);
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(if stdin_bytes.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    let mut child = cmd.spawn().map_err(|e| AiError::RuntimeUnavailable {
        runtime: bin.display().to_string(),
        feature: "local CLI bridge".into(),
        reason: format!("failed to spawn: {e}"),
        fallback: None,
        install_hint: "Check that the tool is executable".into(),
    })?;

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let stdout_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut pipe) = stdout_pipe {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });
    let stderr_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut pipe) = stderr_pipe {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });

    if let Some(bytes) = stdin_bytes
        && let Some(mut stdin) = child.stdin.take()
    {
        if let Err(e) = stdin.write_all(bytes) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stdout_handle.join();
            let _ = stderr_handle.join();
            return Err(AiError::RuntimeUnavailable {
                runtime: bin.display().to_string(),
                feature: "local CLI bridge".into(),
                reason: format!("failed to write stdin: {e}"),
                fallback: None,
                install_hint: String::new(),
            });
        }
        drop(stdin);
    }

    let status = loop {
        if let Some(tok) = cancel
            && tok.is_cancelled()
        {
            let _ = child.kill();
            let _ = child.wait();
            // shortcut: a grandchild (shell wrapper) may hold the pipes open;
            // the reader threads finish on their own when it exits.
            drop(stdout_handle);
            drop(stderr_handle);
            return Err(AiError::Cancelled { stage: "cli_bridge".into() });
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_handle.join();
                let _ = stderr_handle.join();
                return Err(AiError::RuntimeUnavailable {
                    runtime: bin.display().to_string(),
                    feature: "local CLI bridge".into(),
                    reason: format!("failed to wait for process: {e}"),
                    fallback: None,
                    install_hint: String::new(),
                });
            }
        }
    };

    let stdout = stdout_handle.join().unwrap_or_default();
    let stderr = stderr_handle.join().unwrap_or_default();
    Ok(Output { status, stdout, stderr })
}

/// Turns a non-success process output into a `RuntimeUnavailable` error that
/// carries the tail of stderr.
pub(crate) fn command_failed(bin: &Path, feature: &str, output: &Output) -> AiError {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let tail: String = stderr
        .lines()
        .rev()
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join(" | ");
    AiError::RuntimeUnavailable {
        runtime: bin.display().to_string(),
        feature: feature.into(),
        reason: format!("exited with {}: {tail}", output.status),
        fallback: None,
        install_hint: "Check the tool's installation and arguments".into(),
    }
}

/// Writes mono 16-bit PCM WAV.
pub(crate) fn write_wav_pcm16(
    path: &Path,
    samples: &[f32],
    sample_rate: u32,
) -> Result<(), AiError> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, out)
        .map_err(|e| AiError::InvalidInput { msg: format!("cannot write {}: {e}", path.display()) })
}

/// Reads a WAV file, downmixing to mono f32. Supports 16-bit PCM and
/// 32-bit float data chunks; returns `(samples, sample_rate_hz)`.
pub(crate) fn read_wav_mono(path: &Path) -> Result<(Vec<f32>, u32), AiError> {
    let bytes = std::fs::read(path).map_err(|e| AiError::InvalidInput {
        msg: format!("cannot read {}: {e}", path.display()),
    })?;
    let bad =
        |msg: &str| AiError::InvalidInput { msg: format!("bad WAV {}: {msg}", path.display()) };
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad("missing RIFF/WAVE header"));
    }
    let mut pos = 12;
    let mut channels = 1u16;
    let mut sample_rate = 0u32;
    let mut bits = 0u16;
    let mut format = 0u16;
    let mut data: Option<&[u8]> = None;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body = &bytes[pos + 8..(pos + 8 + size).min(bytes.len())];
        match id {
            b"fmt " => {
                if body.len() < 16 {
                    return Err(bad("short fmt chunk"));
                }
                format = u16::from_le_bytes(body[0..2].try_into().unwrap());
                channels = u16::from_le_bytes(body[2..4].try_into().unwrap()).max(1);
                sample_rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
                bits = u16::from_le_bytes(body[14..16].try_into().unwrap());
            }
            b"data" => data = Some(body),
            _ => {}
        }
        pos += 8 + size + (size & 1);
    }
    let data = data.ok_or_else(|| bad("no data chunk"))?;
    if sample_rate == 0 {
        return Err(bad("no fmt chunk"));
    }
    let mut mono = Vec::new();
    match (format, bits) {
        (1, 16) => {
            for frame in data.chunks_exact(2 * channels as usize) {
                let mut sum = 0.0f32;
                for c in 0..channels as usize {
                    let v = i16::from_le_bytes([frame[2 * c], frame[2 * c + 1]]);
                    sum += v as f32 / 32768.0;
                }
                mono.push(sum / channels as f32);
            }
        }
        (3, 32) => {
            for frame in data.chunks_exact(4 * channels as usize) {
                let mut sum = 0.0f32;
                for c in 0..channels as usize {
                    let v = f32::from_le_bytes(frame[4 * c..4 * c + 4].try_into().unwrap());
                    sum += v;
                }
                mono.push(sum / channels as f32);
            }
        }
        _ => return Err(bad(&format!("unsupported format {format} / {bits} bits"))),
    }
    Ok((mono, sample_rate))
}

/// Linear-interpolation resampler. Returns the input unchanged when the rates
/// match or either rate is zero.
pub(crate) fn resample_linear(samples: &[f32], from_hz: u32, to_hz: u32) -> Vec<f32> {
    if samples.is_empty() || from_hz == 0 || to_hz == 0 || from_hz == to_hz {
        return samples.to_vec();
    }
    let out_len = ((samples.len() as u128 * to_hz as u128) / from_hz as u128) as usize;
    let step = from_hz as f64 / to_hz as f64;
    (0..out_len)
        .map(|i| {
            let pos = i as f64 * step;
            let i0 = pos as usize;
            let frac = (pos - i0 as f64) as f32;
            let a = samples[i0.min(samples.len() - 1)];
            let b = samples[(i0 + 1).min(samples.len() - 1)];
            a + (b - a) * frac
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_roundtrip_and_resample() {
        let dir = unique_temp_dir("freecuts_bridge_test").unwrap();
        let path = dir.join("tone.wav");
        let samples: Vec<f32> = (0..100).map(|i| (i as f32 / 100.0) * 2.0 - 1.0).collect();
        write_wav_pcm16(&path, &samples, 22_050).unwrap();
        let (read, rate) = read_wav_mono(&path).unwrap();
        assert_eq!(rate, 22_050);
        assert_eq!(read.len(), 100);
        for (a, b) in samples.iter().zip(&read) {
            assert!((a - b).abs() < 1e-3, "{a} vs {b}");
        }
        let resampled = resample_linear(&read, 22_050, 16_000);
        assert_eq!(resampled.len(), 72); // 100 * 16000 / 22050
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unique_temp_dir_uses_system_temp_dir() {
        let a = unique_temp_dir("freecuts_tmp_check").unwrap();
        let b = unique_temp_dir("freecuts_tmp_check").unwrap();
        assert_ne!(a, b);
        assert!(a.starts_with(std::env::temp_dir()));
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[cfg(unix)]
    #[test]
    fn run_command_cancels_preflight_and_midflight() {
        use std::os::unix::fs::PermissionsExt;
        let dir = unique_temp_dir("freecuts_cancel_cmd").unwrap();
        let script = dir.join("slow.sh");
        std::fs::write(&script, "#!/bin/sh\nsleep 5\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let pre = CancelToken::new();
        pre.cancel();
        let err = run_command(&script, &[], None, Some(&pre)).unwrap_err();
        assert!(matches!(err, AiError::Cancelled { .. }));

        let mid = CancelToken::new();
        let mid_clone = mid.clone();
        let killer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            mid_clone.cancel();
        });
        let start = std::time::Instant::now();
        let err = run_command(&script, &[], None, Some(&mid)).unwrap_err();
        killer.join().unwrap();
        assert!(matches!(err, AiError::Cancelled { .. }));
        assert!(start.elapsed() < Duration::from_secs(2), "must abort before sleep finishes");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
