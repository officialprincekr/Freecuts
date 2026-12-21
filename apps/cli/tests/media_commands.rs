//! End-to-end probe / proxy / import against the real binary (needs ffmpeg).

use std::path::Path;
use std::process::Command;

fn ffmpeg_available() -> bool {
    Command::new("ffmpeg").arg("-version").output().map(|o| o.status.success()).unwrap_or(false)
}

fn freecuts(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_freecuts")).args(args).output().unwrap()
}

#[test]
fn probe_proxy_and_import_roundtrip() {
    if !ffmpeg_available() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("freecuts_cli_media_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let clip = dir.join("clip.mp4");
    let status = Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=30:duration=1"])
        .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=1"])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"])
        .arg(&clip)
        .status()
        .unwrap();
    assert!(status.success());

    // probe
    let out = freecuts(&["probe", clip.to_str().unwrap()]);
    assert!(out.status.success());
    let json = String::from_utf8_lossy(&out.stdout);
    assert!(json.contains("\"width\":320"), "{json}");
    assert!(json.contains("\"kind\":\"video\""), "{json}");

    // proxy
    let proxies = dir.join("proxies");
    let out = freecuts(&["proxy", clip.to_str().unwrap(), proxies.to_str().unwrap()]);
    assert!(out.status.success());
    assert!(proxies.join("proxy.mp4").is_file());

    // import into a fresh demo project: video track goes from 2 to 3 clips
    let project = dir.join("p.fctsproj");
    assert!(freecuts(&["demo", project.to_str().unwrap()]).status.success());
    let out = freecuts(&["import", project.to_str().unwrap(), clip.to_str().unwrap()]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let out = freecuts(&["info", project.to_str().unwrap()]);
    let info = String::from_utf8_lossy(&out.stdout);
    assert!(info.contains("Video      3 clip(s)"), "{info}");

    let _ = std::fs::remove_dir_all(&dir);
    assert!(!Path::new(&dir).exists());
}
