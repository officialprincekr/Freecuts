# Feature gap: VN Editor / CapCut vs FreeCuts

What a mobile video editor is expected to do, and where this app stands.
Status: ✅ works end-to-end · 🟡 partial · ❌ missing

## Core editing loop

| Feature | VN | CapCut | FreeCuts |
|---|---|---|---|
| Import video / photo / audio | ✅ | ✅ | ✅ (media picker → timeline) |
| Multi-track timeline | ✅ | ✅ | ✅ (video / audio / text / sticker) |
| Split, trim, move, duplicate, delete | ✅ | ✅ | ✅ |
| Ripple delete / close gap | ✅ | ✅ | ✅ |
| Speed change / reverse / freeze | ✅ | ✅ | ✅ |
| Undo / redo | ✅ | ✅ | ✅ (toolbar ops) |
| Transitions (12 kinds) | ✅ | ✅ | ✅ (xfade, pixel-tested) |
| Keyframed opacity animation | ✅ | ✅ | ✅ (pixel-tested) |
| Keyframed scale / position | ✅ | ✅ | ✅ (opacity, scale, position; X/Y/scale key buttons) |
| Speed ramp (curve) | ✅ | ✅ | 🟡 UI only, not rendered |

## Composite & effects

| Feature | VN | CapCut | FreeCuts |
|---|---|---|---|
| Opacity, 25 blend modes | ✅ | ✅ | ✅ |
| Masks: rect / ellipse / luma / freeform / color | ✅ | ✅ | ✅ (pixel-tested) |
| Chroma key (green screen) | ✅ | ✅ | ✅ (pixel-tested) |
| Color looks (50 presets) | ✅ | ✅ | ✅ |
| One-tap video effects (shake, glitch, …) | ✅ | ✅ | ✅ (Shake/Glitch/Vignette/Blur) |
| Flip H/V, crop | ✅ | ✅ | ✅ (pixel-tested) |
| Rotation / scale / position | ✅ | ✅ | ✅ |
| Collage / templates | ✅ | ✅ | 🟡 (2/3/4 tiles; no templates) |
| Stickers | ✅ | ✅ | ✅ |

## Audio

| Feature | VN | CapCut | FreeCuts |
|---|---|---|---|
| Add music to timeline | ✅ | ✅ | ✅ |
| Clip volume (dB) + fades | ✅ | ✅ | ✅ (volumedetect-tested) |
| Pan / EQ / compressor | ✅ | ✅ | 🟡 (EQ renders; pan needs stereo; no compressor) |
| Detach audio from video | ✅ | ✅ | ✅ |
| Voiceover recording | ✅ | ✅ | ❌ (needs mic permission flow) |

## Text

| Feature | VN | CapCut | FreeCuts |
|---|---|---|---|
| Text styles, stroke, shadow | ✅ | ✅ | ✅ |
| Text animations | ✅ | ✅ | ✅ (presets; opacity ones render) |
| Caption import (SRT/VTT) | ✅ | ✅ | ✅ |
| Filler-word scan | ❌ | ✅ | ✅ |
| Auto captions from audio | ✅ | ✅ | ❌ (needs speech model) |
| Text to speech | ✅ | ✅ | ❌ (needs voice model) |

## Project / export / platform

| Feature | VN | CapCut | FreeCuts |
|---|---|---|---|
| Project list: rename, duplicate, delete | ✅ | ✅ | ✅ |
| Swipe/long-press gestures, multi-select | ✅ | ✅ | ✅ |
| Export MP4 | ✅ | ✅ | ✅ (H.264 + AAC) |
| Export MKV / other containers | 🟡 | 🟡 | ✅ |
| Resolution / frame rate / quality choice | ✅ | ✅ | ✅ (all reach the render) |
| Offline, no account, local-first | ❌ | ❌ | ✅ |

## Priorities for "a real editor"

1. Video effect presets (shake, glitch, vignette, blur, zoom pulse).
2. Scale/position keyframes (Pop In, Slow Zoom render).
3. Detach audio from video.
4. Speed ramp rendering.
5. Audio pan / EQ / compressor in the render.
6. Voiceover recording (mic permission).
7. On-device speech models (auto captions, TTS) if the APK ships them.
