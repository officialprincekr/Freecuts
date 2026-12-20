# FreeCuts Desktop

Tauri v2 shell: a thin Rust layer over `freecuts-core` plus a minimal React frontend.

```
src-tauri/          Rust shell (open_project / save_project IPC commands)
src/                Frontend (open a .fctsproj, list tracks, save it back)
```

## What works

- `open_project` loads a `.fctsproj` through `freecuts_core::Project::load`
- `save_project` writes it back with `Project::save_atomic` (crash-safe)
- The frontend calls both over Tauri IPC

## Build

The Tauri toolchain is platform-heavy (WebKitGTK on Linux, WebView2 on Windows,
WKWebView on macOS), so this app is excluded from the root Cargo workspace and
from the default CI.

```sh
npm install
npm run tauri dev      # dev
npm run tauri build    # signed installers
```

On Termux/Android the shell cannot be built; the shared core, CLI, render and
GPU crates are where the verifiable work happens there.
