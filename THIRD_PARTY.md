# Third-Party Licenses

FreeCuts is Apache-2.0. This file tracks every third-party component, its license,
and how it is linked. Update it in the same PR that adds a dependency.

## Currently in the tree

| Component | License | How it ships |
|---|---|---|
| serde | MIT OR Apache-2.0 | Rust dependency |
| serde_json | MIT OR Apache-2.0 | Rust dependency |
| zip | MIT | Rust dependency |

## Planned, gated behind future crates/apps (not yet in the build)

| Component | License | How it ships |
|---|---|---|
| FFmpeg | LGPL-2.1+ (default build) | Aggregate binary: invoked as an external process / dynamically linked. No GPL-only components by default. A "GPL build" variant with x264 is offered separately. |
| libfdk-aac | Non-free | Not in default builds. Offered as an explicit "non-free build" variant only. |
| Tauri | MIT OR Apache-2.0 | Desktop shell |
| React, React DOM | MIT | Web/desktop UI |
| Tailwind CSS | MIT | UI styling |
| Radix UI | MIT | UI primitives |
| Zustand | MIT | State |
| dnd-kit | MIT | Drag and drop |
| wgpu | MIT OR Apache-2.0 | GPU compositor |
| ONNX Runtime | MIT | AI inference |
| CTranslate2 / faster-whisper | MIT / Apache-2.0 | Speech recognition |
| SAM 2 | Apache-2.0 | Background removal |
| RVM (Robust Video Matting) | MIT | Background removal |
| RNNoise | BSD-3-Clause | Noise reduction |
| DeepFilterNet2 | MIT | Noise reduction |
| Piper | MPL-2.0 | Text to speech |

## Shader sources

WGSL in `shaders/` and `assets/catalog/transitions/` is original FreeCuts work under the project license, except where
a file header says otherwise.

## Bundled catalog fonts (`assets/catalog/fonts/`)

| Component | License | Source |
|---|---|---|
| Inter | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/inter |
| Montserrat | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/montserrat |
| Poppins | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/poppins |
| Anton | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/anton |
| Archivo Black | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/archivoblack |
| Open Sans | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/opensans |
| Work Sans | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/worksans |
| JetBrains Mono | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/jetbrainsmono |
| Playfair Display | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/playfairdisplay |
| Bebas Neue | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/bebasneue |
| Oswald | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/oswald |
| Pacifico | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/pacifico |
| Caveat | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/caveat |
| Dancing Script | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/dancingscript |
| Roboto | Apache-2.0 / OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/roboto |
| Plus Jakarta Sans | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/plusjakartasans |
| DM Sans | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/dmsans |
| Space Grotesk | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/spacegrotesk |
| Sora | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/sora |
| Rubik | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/rubik |
| Manrope | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/manrope |
| Outfit | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/outfit |
| Barlow Condensed | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/barlowcondensed |
| Bangers | OFL-1.1 | https://github.com/google/fonts/tree/main/ofl/bangers |

## Original synthesized audio (`assets/catalog/audio-sfx/`)

All 30 `.wav` sound effects in `assets/catalog/audio-sfx/` are originally synthesized in pure Python for FreeCuts and released under CC0-1.0. No third-party audio samples are bundled.

## Model weights

Model licenses are tracked per model in `models/manifest.json` (e.g. NLLB is
CC-BY-NC-4.0). Models are user-installed and never bundled by default.
