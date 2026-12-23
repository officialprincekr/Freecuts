# Native NLE: module tree, tradeoffs, phases

The long-term target is a native Android NLE (Kotlin/Compose, C++17 NDK, GLES 3.0,
MediaCodec). This document pins the structure; `apps/android` carries the code.

## Module tree (target)

```
apps/android/
  settings.gradle.kts         :app :core-model :core-data :engine-native :feature-editor :feature-export
  app/                        Compose activity, navigation, theme (Phase 1 keeps a
                              single :app module; packages map 1:1 to the
                              future modules below)
  core-model/                 EDL: Track -> Clip -> Ranges -> FX -> Keyframes; project.nle.json DTO
  core-data/                  Room drafts DB, file store, autosave, undo stack (50)
  engine-native/              C++17 NDK: decoder -> SurfaceTexture -> GLES renderer -> encoder
    cpp/                      EGL core, GL program cache, MediaCodec pump, Oboe audio clock
    jni/                      JNI bridge
  feature-editor/             Preview, transport, timeline, bottom toolbars
  feature-export/             Settings sheet, MediaMuxer export, share
```

## Tradeoffs (decided)

| Decision | Choice | Why |
|---|---|---|
| Preview vs export fidelity | One GLES render pipeline, two sinks (SurfaceView / Encoder surface) | WYSIWYG by construction; no second filter stack to drift |
| Clock | Audio clock (Oboe) drives the timeline; video drops/dups frames to it | A/V sync is what users notice; audio cannot resample per frame |
| Proxy media | 720p H.264 proxies above a size threshold, original kept | 6 GB devices; decode cost dominates scrubbing |
| Project format | `project.nle.json` on disk, Room holds the draft index | Files survive app reinstall/backup; Room only indexes |
| Undo | Snapshot stack (50) of the JSON document, structural sharing not needed | Simple, bounded, serialisable; diffing EDL is error-prone |
| FFmpeg role | Waveforms, reverse, mux, LUT parsing only | MediaCodec handles playback/encode; FFmpeg is not in the hot path |
| Blend modes | GLES shader library, not canvas blendMode | Canvas blend modes are software on some GPUs |
| Text | Canvas into an FBO texture once per frame, cached by content hash | Cheap enough, avoids a third shader language |
| Timeline UI | Compose Canvas (not a WebView, not a Bitmap per clip) | Spec bans UI-thread bitmaps; Canvas is GPU-backed |

## Phases (from the objective)

1. Scaffold (Gradle/NDK/CMake/GH Actions), theme, Hub/Picker/Editor + Room.  <- current
2. MediaCodec+GLES preview, audio clock, thumbs, scrub, Split/Trim/Ripple, Undo/Redo, MP4.
3. PIP, blends, ratios/background, GLSL transitions.
4. Bezier speed, keyframes/easing, canvas gestures.
5. Grading/HSL/LUTs, masks, chroma, text, waveforms, beats, voiceover.
6. Proxies, 6 GB RAM fixes, export estimate, haptics.

## Phase 1 status

- Compose app shell with the exact design tokens (dark #09090B canvas etc.).
- Hub: drafts list (Room), New project, rename/duplicate/backup/delete rows.
- Picker: albums header, All|Vid|Photo tabs, numbered 3-col grid, tray.
- Editor: 5-zone layout (top bar, preview, transport, timeline, bottom toolbar)
  wired to a real EDL model with autosave to `project.nle.json`.
- `project.nle.json` model + Room database + repository.
- GitHub Actions workflow `android-nle.yml` builds the debug APK.
