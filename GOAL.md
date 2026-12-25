# Goal: Android + Desktop feature parity (FreeCuts 6.0 beta)

Bring Android (`apps/android`) and Desktop (`apps/desktop`) to feature parity
with the same clip data model. No version bump (stays 6.0 beta). No
model-backed/AI-generative features (no Generative Fill, Image-to-Video,
AI SFX, captions/TTS/background-removal/translation APIs).

## To implement on both platforms

- [ ] Media library: persisted imports, gallery grid with real thumbnails, delete/rename, add-to-timeline
- [ ] Templates: save/apply project + clip setup as JSON
- [ ] Speed curves / time remapping: frame-wise speed map per clip
- [ ] Chroma key: color-key background removal (pure code, no model)
- [ ] LUTs / color wheels / curves: grading presets beyond brightness/contrast/saturation
- [ ] Aspect ratio auto-adjust: smart crop/reframe for 16:9 / 9:16 / 1:1
- [ ] Audio ducking: auto-lower music under voice track
- [ ] Video stabilization: frame-based (equivalent of FFmpeg/OpenCV stabilize)

## Shared clip model (both platforms, survive save/load)

`volume, fade_in_frames, fade_out_frames, brightness, contrast, saturation,
rotation, text` — text autosaves per keystroke, undo/redo 50 states,
debounced project autosave. Desktop bottom toolbar stays permanent; all
toolbar options always visible.

## Verify before done

- Desktop: `tsc --noEmit` + vite build green; import → thumbnail → timeline → text → adjust → audio → export works.
- Android: GitHub Actions `Android NLE APK` + `CI` green on `main`.
- `better-ai-gallery` untouched; version stays 6.0 beta.
