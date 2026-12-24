# FreeCuts

The open-source, offline-first video editor: a functional superset of CapCut Pro minus everything that makes CapCut Pro annoying.

![FreeCuts](docs/assets/screenshot-placeholder.svg)

```sh
cargo install --git https://github.com/officialprincekr/freecuts freecuts-cli
```

Every export is watermark-free, 4K/60 capable, fully local by default. No paid gates, no credit meters, no "Pro" badges, no login wall.

## Features

| Area | What you get |
|---|---|
| Timeline | Multitrack video/audio/text/sticker/effect tracks, ripple/roll/slip/slide trims, markers, nested sequences |
| Speed & motion | 0.1x–100x, speed ramps, retiming curves, optical-flow retime, pitch-preserved audio stretch |
| Keyframes | Bezier and hold keyframes on any property, value graphs, easing presets, motion tracking |
| Compositing & color | GPU compositor, blend modes, masks, chroma key, scopes, LUTs, color wheels/curves/HSL |
| Audio | EQ, compressor, limiter, gate, de-esser, noise reduction, ducking, loudness normalization, stems |
| Text & captions | Rich text, auto captions (local Whisper), karaoke, SRT/VTT/ASS, TTS (local Piper), translation |
| Generators | Transitions, solids, gradients, noise, bars, timecode, counters, particles, templates |
| Export | H.264/HEVC/AV1/VP9, hardware encoders with software fallback, ProRes, DNxHR, image sequences |
| AI (opt-in) | BYO-key generation, auto-reframe, scene split, silence removal, color match, beat detection |

The full, itemized matrix lives in [docs/parity.md](docs/parity.md).

## What we deliberately dropped

- Watermarks on any export, ever
- Pro gating, credits, trial countdowns
- Mandatory login and cloud project lock-in
- Autoplay template carousels and "Trending" feeds
- Duplicate near-identical filters with Pro-only twins
- Telemetry on by default (opt-in only)

## Development

```sh
cargo test --workspace     # core unit tests
cargo clippy --workspace -- -D warnings
./target/debug/freecuts demo "$TMPDIR/demo.fctsproj" && ./target/debug/freecuts info "$TMPDIR/demo.fctsproj"
```

### Android App

The FreeCuts Android client lives in [`apps/android/`](apps/android/). It provides template browsing, video import, multi-track timeline editing, and FFmpeg-based export.

**Structure:**
```
apps/android/
  app/
    src/main/java/com/freecuts/app/
      editor/              VideoEditor, FreecutsRenderer, TemplateApplier
      model/               VideoClip, Timeline, TimelineTrack, Template
      network/             FreecutsTemplateLoader, ResourceClient, ResourceManager
      service/             RenderService (foreground export/render)
      ui/                  MainActivity, TemplateSelector, PreviewBridge, tool items
    src/main/res/          layouts, drawables, values
  docs/                    integration notes
```

**Build:**
```sh
cd apps/android
./gradlew assembleDebug
```

See [apps/android/README.md](apps/android/README.md) for detailed Android-specific documentation.

Clean-room assets (LUTs, transitions, fonts, VFX, SFX, templates) live in [assets/catalog/README.md](assets/catalog/README.md) with a lazy-preview manifest (`scripts/build-asset-manifest.py`).

See [docs/development.md](docs/development.md) and [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[Apache-2.0](LICENSE). Third-party notices in [THIRD_PARTY.md](THIRD_PARTY.md).
