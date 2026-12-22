# Bundled command-line tools

`tauri.conf.json` ships `bin/*` as app resources. CI drops a static
`ffmpeg.exe` / `ffprobe.exe` here for the Windows installer; the renderer uses
them when no ffmpeg is on PATH (see `point_renderer_at_bundled_ffmpeg` in
`src/lib.rs`). The Android APK does not use this folder - its ffmpeg is
packaged as jniLibs instead.

Keep this file so the resource glob always matches something.
