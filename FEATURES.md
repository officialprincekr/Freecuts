# Feature roadmap (researched from Premiere/CapCut/DaVinci 2026 feature sets)

Only features that pure code can build (no AI models/APIs) are listed.
Status: ✅ done · 🔨 in progress · ⬜ backlog.

## Done

- ✅ Media library (persisted, thumbnails, delete/rename, add-to-timeline) — both
- ✅ Templates (clip style save/apply) — both
- ✅ Speed curves / time remapping (presets + exporter mapping Android) — both
- ✅ Chroma key (green/blue, tolerance, despill) — both (Desktop export core; Android GL shader preview+export)
- ✅ LUT looks (Warm/Cool/Vintage/Mono/Vivid) — both
- ✅ Aspect presets 16:9 / 9:16 / 1:1 — both
- ✅ Audio ducking — both (Android exporter runtime; Desktop clip fields + Audio sheet)
- ✅ Stabilization (crop-smoothing pass) — both
- ✅ Vibrance + temperature sliders — both (Android shader; Desktop model + preview)
- ✅ Normalize loudness (peak) — Android exporter two-pass; Desktop Audio sheet toggle
- ✅ Export compositing: Text + PiP + Adjust tracks in Android exporter

## Backlog (remaining)

- ✅ Timeline markers/bookmarks (add at playhead/button/key M, click-to-seek, right-click/long-press delete) — both
- ✅ Color wheels Lift/Gamma/Gain (luminance scalars) — Android shader; Desktop fields + preview approx
- ✅ Tone curve (power curve -1..1) — Android shader; Desktop field (preview approx via lift/gain)
- ✅ JKL shuttle + frame-step (←/→, Shift=10) — Desktop keyboard; Android playhead speed cycle 0.5x/1x/2x/4x
- ✅ Silence removal — Desktop WebAudio RMS scan + split/ripple apply; Android `SilenceScan` PCM scan + `removeRanges` apply (Audio dialog button)
- ✅ Scene cut detection — Desktop canvas frame-diff (clip menu); Android MediaMetadataRetriever sampling (Scenes button), splits applied
- ✅ Export platform presets (YouTube 1080p, Shorts/Reels, Square, Web 720p) — both export dialogs
- ✅ Audio fade curve shapes (linear / equal-power / smooth) — Android exporter shaping; Desktop clip field + Audio sheet
- ✅ Text size + colour per text clip (Android exporter bitmap + preview; Desktop rich text already rich)
- ✅ Autosave indicator (Saved HH:mm:ss) — both. Desktop hub rename/duplicate already existed
- ✅ Nested/compound clips — both (Nest/Flatten in clip menu/toolbar, sub-timelines in project JSON; Android exporter expands recursively, Desktop preview resolves inner media)

## Explicitly skipped (need models/APIs)

Auto captions, background removal, text-to-video, generative extend/fill,
AI voice enhance, translation, AI SFX.
