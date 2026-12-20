# Development

## Prerequisites

| Tool | Version | Needed for |
|---|---|---|
| Rust | stable (see `rust-toolchain.toml`) | everything |
| Node.js | 22+ | desktop/web UI |
| pnpm | 9+ | desktop/web UI |
| FFmpeg dev libs | 7.x | render crate only |

On Android/Termux, use `pkg install rust nodejs-lts` and set the cargo/rustc
paths from the Termux prefix; no `sudo` is required.

## Commands

```sh
# Core (works everywhere, no FFmpeg needed)
cargo test -p freecuts-core
cargo clippy -p freecuts-core -- -D warnings

# CLI
cargo run -p freecuts-cli -- demo /tmp/demo.fctsproj
cargo run -p freecuts-cli -- info /tmp/demo.fctsproj

# Whole workspace
cargo test --workspace
```

## Testing rules

- Every parity row gets an automated acceptance test (see `docs/parity.md`).
- Every filter/transition gets a 12-frame golden clip, SSIM ≥ 0.995 across GPU backends.
- Performance budgets are CI gates: scrub ≥ 24 fps at 1080p proxy, cold start < 2.5 s,
  memory < 900 MB on a 4K project, preview-to-edit latency < 80 ms.
- Crash recovery must replay to the last committed command.

## Platform notes

- No `sudo`, no `/tmp`: use `$TMPDIR` on Termux.
- FFmpeg is optional for the core and CLI; the render crate gates on it.
- GPU backends are feature-flagged per platform with graceful degradation messages.
- `freecuts-ai` builds ONNX Runtime through the `ort` crate. On Android/Termux set
  `ORT_CACHE_DIR` (e.g. `export ORT_CACHE_DIR=$HOME/.cache/ort`) or the `ort-sys`
  build cannot pick a cache directory. On Linux/macOS/Windows no variable is needed.
- `freecuts-gpu` tests need a Vulkan adapter. On Termux install the software driver
  (`apt-get install mesa-vulkan-icd-swrast`); on CI install `mesa-vulkan-drivers`.
  Tests skip themselves when no adapter exists.
