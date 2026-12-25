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

## Backlog (build next, in this order)

- ⬜ Timeline markers/bookmarks (add at playhead, label, click-to-seek, snap) — model + UI both
- ⬜ Color wheels (Lift/Gamma/Gain tint) — shader uniforms Android; Desktop fields + preview approx
- ⬜ Tone curves (RGB curve) — shader LUT texture Android; Desktop canvas preview
- ⬜ JKL shuttle + frame-step keys — Desktop keyboard; Android transport step buttons exist, add speed cycle
- ⬜ Silence/filler removal — Desktop WebAudio RMS scan (devPreview `find_filler_cuts` stub today); Android PCM scan utility from exporter code
- ⬜ Scene cut detection — Desktop canvas frame-diff; Android extractor thumbnails diff
- ⬜ Export platform presets (YouTube 1080p, Shorts 9:16, Square posts) — both export dialogs
- ⬜ Audio fade curve shapes (linear / equal-power / smooth) — both exporters
- ⬜ Text style library (font size/color/position presets saved like templates) — both
- ⬜ Autosave indicator + project duplicate/rename on Desktop hub
- ⬜ Nested/compound clips (clip containing a sub-timeline) — big, last

## Explicitly skipped (need models/APIs)

Auto captions, background removal, text-to-video, generative extend/fill,
AI voice enhance, translation, AI SFX.
