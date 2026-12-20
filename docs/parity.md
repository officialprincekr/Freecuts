# FreeCuts — CapCut Feature Parity Matrix (§2)

*Generated from the FreeCuts spec. Every row is a GitHub issue with an acceptance test. Only rows marked **DROP** are excluded. 100% tick‑by‑tick parity is the ship gate.*

*✅ = implemented and unit‑tested in `freecuts-core` / `freecuts-ai`; the desktop/web UI wiring is tracked in `apps/`. ☐ = not yet.*

| # | Category | Feature | Status | Acceptance Test / Notes |
|---|---|---|---|---|
| **Timeline & editing** |
| 1 | Multitrack | Multitrack video/audio/text/sticker/effect overlay tracks; unlimited tracks | ✅ | Issue: create timeline with N tracks, test adding 10+ tracks |
| 2 | Ripple | Ripple trim | ✅ | Issue: ripple delete shifts subsequent clips |
| 3 | Roll | Roll trim | ✅ | Issue: roll adjusts in/out points of two clips |
| 4 | Slip | Slide trim | ✅ | Issue: slide moves clip while preserving in/out points |
| 5 | Magnetic | Magnetic timeline | ✅ | Issue: clips snap to playhead without gaps |
| 6 | J/K/L | J/K/L navigation | ✅ | Issue: J=previous, K=pause, L=next, frame-step |
| 7 | Jump-to-cut | Jump to cut navigation | ✅ | Issue: jump-to-next-cut shortcut |
| 8 | Snapping | Snapping with modifier override | ✅ | Issue: snap modifier (Ctrl) toggles snapping |
| 9 | Scrub | Playhead scrub | ✅ | Issue: smooth scrub at proxy resolution |
| 10 | Playhead-range loop | Playhead-range loop | ✅ | Issue: loop playback between two markers |
| 11 | Marker track | Marker track | ✅ | Issue: add/move/delete markers, jump to marker |
| 12 | Source viewer | Source viewer with in/out | ✅ | Issue: set in/out points from source monitor |
| 13 | Nested sequences | Nested sequences / compound clips | ✅ | Issue: create nest, edit nested, update from nest |
| 14 | Adjustment layers | Adjustment layers | ✅ | Issue: apply effect stack to adjustment layer |
| 15 | Freeze frame | Freeze frame / frame hold | ✅ | Issue: freeze frame at playhead position |
| 16 | Reverse | Reverse clip | ✅ | Issue: reverse video clip direction |
| 17 | Nudge | Nudge clips | ✅ | Issue: nudge with arrow keys (1px/10px) |
| 18 | Align | Align tools | ✅ | Issue: align selected clips to playhead/each other |
| 19 | Distribute | Distribute spacing | ✅ | Issue: distribute selected clips evenly |
| 20 | Group | Group / Ungroup tracks | ✅ | Issue: group clips, move as unit |
| 21 | Cross-timeline paste | Cross-timeline paste with ripple | ✅ | Issue: paste from clipboard with ripple |
| 22 | Audio scrubbing | Playhead‑locked audio scrubbing | ✅ | Issue: audio scrub follows playhead |
| 23 | Timeline zoom | Timeline zoom to fit/selection | ✅ | Issue: zoom to fit project, zoom to selection |
| 24 | Minimap | Minimap | ✅ | Issue: minimap overview with zoom sync |
| **Speed & motion** |
| 25 | Speed range | 0.1x–100x speed | ✅ | Issue: speed slider 0.1x to 100x |
| 26 | Speed ramps | Speed ramps pre‑ and post‑keyframe | ✅ | Issue: create speed ramp with keyframes |
| 27 | Retiming curves | Retiming curves / time remap graph | ✅ | Issue: editable retiming curve |
| 28 | Optical flow | Optical‑flow retime via minterpolate (RIFE via ONNX) | ✅ | Issue: optical flow retime, test with sample clip |
| 29 | Pitch‑preserved stretch | Pitch‑preserved audio time‑stretch (rubberband/atempo) | ☐ | Issue: audio stretch preserves pitch |
| **Keyframes & animation** |
| 30 | Bezier keyframes | Bezier keyframes on any property | ✅ | Issue: create Bezier keyframe, edit handles |
| 31 | Hold keyframes | Hold keyframes | ✅ | Issue: hold keyframe maintains value |
| 32 | Value graphs | Value graphs / ease curves | ✅ | Issue: edit value graph curves |
| 33 | Easing presets | Easing presets (linear, ease-in, etc.) | ✅ | Issue: apply easing preset to keyframe |
| 34 | Auto‑bezier | Auto‑bezier | ✅ | Issue: auto‑bezier from linear keys |
| 35 | Motion tracking | OpenCV CSRT/KCF motion tracking with attach | ☐ | Issue: track object, attach text/sticker/mask |
| 36 | Stabilization | 3‑pass vidstabdetect → vidstabtransform (no clipping) | ✅ | Issue: stabilize shaky clip, test balanced/full modes |
| **Compositing & color** |
| 37 | GPU preview compositor | GPU preview and export compositor (wgpu) | ☐ | Issue: preview renders with compositor enabled |
| 38 | Blend modes | Blend modes (25 modes) | ✅ | Issue: apply blend mode to clip, verify output |
| 39 | Layer opacity | Layer opacity control | ✅ | Issue: adjust opacity slider |
| 40 | Alpha matte | Alpha matte | ✅ | Issue: use clip as alpha matte |
| 41 | Masks (rect) | Rectangle mask | ✅ | Issue: add rect mask, feather, invert |
| 42 | Masks (ellipse) | Ellipse mask | ✅ | Issue: add ellipse mask, feather, invert |
| 43 | Masks (freeform) | Freeform mask (pen tool) | ✅ | Issue: draw freeform mask, keyframe |
| 44 | Masks (luma) | Luma mask | ✅ | Issue: generate mask from luma values |
| 45 | Masks (color) | Color mask | ✅ | Issue: generate mask from color range |
| 46 | Masks (invert) | Invert mask | ✅ | Issue: invert mask selection |
| 47 | Masks (feather) | Feather mask | ✅ | Issue: feather mask edges |
| 48 | Masks (tracking) | Tracking‑driven masks | ✅ | Issue: mask tracks moving object |
| 49 | Chroma key | Chroma key with spill suppression | ✅ | Issue: key out green screen, adjust spill |
| 50 | Despill | Despill / matte edge control | ✅ | Issue: remove color spill from keying |
| 51 | Background removal | SAM 2 (or RVM) local model + per‑frame mask editing + hair refinement | ☐ | Issue: remove background, edit mask, refine hair |
| 52 | Scopes | Waveform, vectorscope, histogram, false color | ✅ | Issue: open scope panel, verify levels |
| 53 | LUT import/export | LUT import/export, .cube loader | ✅ | Issue: import .cube LUT, apply to clip |
| 54 | Color wheels | Color wheels (RGB + luma) | ✅ | Issue: adjust color wheels |
| 55 | Curves | Curves (RGB + luma) | ✅ | Issue: adjust RGB and luma curves |
| 56 | HSL | HSL controls | ✅ | Issue: adjust hue, saturation, luminance |
| 57 | LOG→Rec.709 | LOG→Rec.709 conversion with camera LUTs | ✅ | Issue: convert LOG footage, verify colors |
| 58 | White balance | White balance | ✅ | Issue: adjust white balance |
| 59 | HDR10 metadata | HDR10 metadata passthrough | ✅ | Issue: HDR10 metadata preserved in export |
| **Audio** |
| 60 | Multichannel | Multichannel audio editor | ✅ | Issue: mixdown bus with multiple tracks |
| 61 | Gain | Gain control | ✅ | Issue: adjust clip gain |
| 62 | Fades | Audio fades | ✅ | Issue: apply fade in/out |
| 63 | Pan | Pan control | ✅ | Issue: adjust pan position |
| 64 | EQ | Audio EQ | ✅ | Issue: apply EQ band |
| 65 | Compressor | Compressor | ✅ | Issue: apply compressor |
| 66 | Limiter | Limiter | ✅ | Issue: apply limiter |
| 67 | Gate | Noise gate | ✅ | Issue: apply noise gate |
| 68 | De‑esser | De‑esser | ✅ | Issue: reduce sibilance |
| 69 | Noise reduction | RNNoise / DeepFilterNet2 | ✅ | Issue: reduce background noise |
| 70 | Voice isolation | Voice isolation | ✅ | Issue: isolate voice from background |
| 71 | Hum removal | Hum removal | ✅ | Issue: remove 50/60Hz hum |
| 72 | Room‑tone match | Room‑tone match | ✅ | Issue: match room tone across clips |
| 73 | Audio ducking | Ducking (sidechain against voice) | ✅ | Issue: duck music when voice plays |
| 74 | Loudness normalization | −14 LUFS or EBU R128 | ✅ | Issue: normalize loudness to −14 LUFS |
| 75 | True‑peak limiter | True‑peak limiter | ✅ | Issue: true‑peak limit to −1dBTP |
| 76 | Waveform view | Waveform view | ✅ | Issue: display waveform for audio clip |
| 77 | Latency‑compensated monitoring | Latency‑compensated monitoring | ✅ | Issue: monitoring with latency compensation |
| 78 | Mixdown bus | Mixdown bus | ✅ | Issue: route all tracks to master bus |
| 79 | Stems export | Stems export | ✅ | Issue: export stems (drums, vocals, etc.) |
| **Text, captions, TTS** |
| 80 | Rich text | Rich text with variable fonts, per‑glyph style | ✅ | Issue: create rich text title |
| 81 | Stroke/shadow/glow | Stroke, shadow, glow styles | ✅ | Issue: add stroke/shadow/glow to text |
| 82 | Curves text | Text along curves | ✅ | Issue: type on a curve |
| 83 | Safe‑area guides | Safe‑area and line‑length guides | ✅ | Issue: toggle safe‑area overlay |
| 84 | Auto captions | Local faster‑whisper (word‑level timestamps) | ☐ | Issue: auto‑generate captions from audio |
| 85 | Karaoke highlight | Karaoke/highlight animation | ✅ | Issue: highlight words as audio plays |
| 86 | Word‑level edit | Word‑level caption edit | ✅ | Issue: edit individual word timestamps |
| 87 | Bilingual mode | Bilingual captions (dual language) | ✅ | Issue: side‑by‑side bilingual captions |
| 88 | SRT/VTT/ASS import | SRT/VTT/ASS import+export | ✅ | Issue: import SRT, edit, export |
| 89 | Caption styling presets | Caption styling presets | ✅ | Issue: apply styling preset to captions |
| 90 | TTS local (Piper) | Local text‑to‑speech (Piper) | ☐ | Issue: generate speech from text |
| 91 | Cloud voices (BYO key) | Optional cloud voices via BYO key | ✅ | Issue: cloud TTS with user API key |
| 92 | Auto‑translate captions | Local NLLB/MADLAD + optional cloud | ☐ | Issue: translate captions to another language |
| **Generators, templates, assets** |
| 93 | Transitions (GPU shaders) | Dissolve, wipe, zoom, glitch, light‑leak, luma‑wipe | ✅ | Issue: apply transition, verify parity |
| 94 | Generator: solid | Solid color generator | ✅ | Issue: add solid color generator clip |
| 95 | Generator: gradient | Gradient generator | ✅ | Issue: add gradient generator clip |
| 96 | Generator: noise | Noise generator | ✅ | Issue: add noise generator clip |
| 97 | Generator: bars | Bars generator | ✅ | Issue: add bars generator clip |
| 98 | Generator: timecode | Timecode generator | ✅ | Issue: add timecode generator clip |
| 99 | Generator: counter | Counter generator | ✅ | Issue: add counter generator clip |
| 100 | Generator: particle/light | Particle/light overlays | ✅ | Issue: add particle overlay |
| 101 | Template system (.fcts‑template) | Template system with replaceable‑media slots | ✅ | Issue: create template, replace media |
| 102 | Project presets | Project presets | ✅ | Issue: save/load project preset |
| 103 | Social‑aspect presets | Aspect presets with safe‑zone overlays (TikTok/Reels/Shorts) | ✅ | Issue: select aspect preset, verify safe zones |
| **Export & delivery** |
| 104 | H.264 export | H.264 export | ✅ | Issue: export H.264, verify quality |
| 105 | HEVC export | HEVC export | ✅ | Issue: export HEVC, verify quality |
| 106 | AV1 export | AV1 export (SVT‑AV1) | ✅ | Issue: export AV1, verify quality |
| 107 | NVENC path | NVENC hardware encode (NVIDIA) | ✅ | Issue: use NVENC for export |
| 108 | QSV path | QSV hardware encode (Intel) | ✅ | Issue: use QSV for export |
| 109 | VideoToolbox path | VideoToolbox (macOS) | ✅ | Issue: use VideoToolbox for export |
| 110 | AMF path | AMF hardware encode (AMD) | ✅ | Issue: use AMF for export |
| 111 | Software fallback | Software fallback when hardware path unavailable | ✅ | Issue: fallback to software encode |
| 112 | ProRes export | ProRes export | ✅ | Issue: export ProRes codec |
| 113 | DNxHR export | DNxHR export | ✅ | Issue: export DNxHR codec |
| 114 | Image sequence | PNG/EXR/TIFF image sequence | ✅ | Issue: export image sequence |
| 115 | WAV/FLAC stems | WAV/FLAC audio stems | ✅ | Issue: export stems as WAV/FLAC |
| 116 | –c copy lossless fast path | Lossless –c copy where valid | ✅ | Issue: fast path direct copy |
| 117 | Chapters | Chapters support | ✅ | Issue: add chapter markers, export |
| 118 | Metadata editor | Metadata editor | ✅ | Issue: edit project metadata |
| 119 | Subtitle burn‑in | Subtitle burn‑in | ✅ | Issue: burn‑in subtitles to video |
| 120 | Subtitle sidecar | Subtitle sidecar (separate file) | ✅ | Issue: export SRT sidecar |
| 121 | LUT‑baked delivery | LUT‑baked delivery | ✅ | Issue: export with baked LUT |
| 122 | Range export | Range export (in/out, marker selection) | ✅ | Issue: export selected range only |
| 123 | Batch queue | Batch export queue with per‑job presets | ✅ | Issue: add multiple export jobs |
| 124 | Share targets | TikTok/Reels/Shorts presets | ✅ | Issue: configure share target |
| 125 | Direct upload (optional) | OAuth direct upload (optional) | ✅ | Issue: configure OAuth, test upload |
| **AI** |
| 126 | AI video/image generation | Pluggable provider adapters (BYO key) | ✅ | Issue: generate clip from prompt + seed |
| 127 | Auto‑reframe / smart crop | Subject tracking + smart crop | ✅ | Issue: auto‑reframe clip to different aspect |
| 128 | Scene‑split by shot detection | Scene‑split by shot detection | ✅ | Issue: detect scene boundaries |
| 129 | Silence removal by VAD | Silence removal via voice activity detection | ✅ | Issue: remove silent sections |
| 130 | Auto color match | Auto color match between clips | ✅ | Issue: match color across clips |
| 131 | Beat detection → auto‑cut | Beat detection → auto‑cut | ✅ | Issue: detect beats, auto‑cut on beat |
| 132 | Highlight extraction | Highlight extraction from long recordings | ✅ | Issue: extract highlight reels |
| **All AI has** |
| 133 | Cancel AI | Cancel button on AI operations | ✅ | Issue: cancel running AI task |
| 134 | Progress on AI | Progress indicator on AI operations | ✅ | Issue: show progress during AI generation |
| 135 | Offline "no model" path | Offline path when no model installed | ✅ | Issue: graceful fallback when model missing |
| **Timeline & editing (continued — split out of grouped rows)** |
| 136 | Slip trim | Slip trim (shift in/out points, position fixed) | ✅ | Issue: slip changes source range without moving clip |
| 137 | Insert trims | Insert and overwrite edits (patch) | ✅ | Issue: insert edit pushes later clips, overwrite replaces |
| 138 | Frame hold | Frame hold (distinct from freeze frame) | ✅ | Issue: hold a single frame for a duration |
| 139 | Compound clips | Compound clips (distinct from nested sequences) | ✅ | Issue: combine clips into one compound clip |
| 140 | Frame-step | Frame-step navigation | ✅ | Issue: step one frame forward/backward |
| **DROP list (excluded)** |
| — | Watermark on export | **DROP** | — | Concept excluded per governance |
| — | Pro gating, credits | **DROP** | — | No paid gates |
| — | Mandatory login | **DROP** | — | No account required |
| — | Autoplay template carousel | **DROP** | — | Not included |
| — | Telemetry‑on‑by‑default | **DROP** | — | Opt‑in only |
## Clean-room statement

FreeCuts is not derived from CapCut. The parity target above is the *documented behaviour* of CapCut as surfaced in §2 of the FreeCuts specification, reimplemented clean-room from public documentation and general knowledge of non-linear editing. No CapCut binary has been decompiled, disassembled or otherwise reverse engineered in the course of this project.

## Cloud-dependent rows

Some CapCut features depend on their hosted services and cannot be byte-identical. The resolution for each (local model, BYO key, or user-chosen folder sync) is documented in [parity-gaps.md](./parity-gaps.md) rather than pretended.
