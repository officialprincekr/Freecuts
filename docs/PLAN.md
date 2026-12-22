# FreeCuts refinement plan

Working plan for the open-ended "make it feel like a professional product"
goal. Each item is small enough to verify on its own; every change keeps
`tsc`, `vite build` and `node scripts/e2e.mjs` green (plus
`cargo test --workspace` / clippy when Rust is touched).

Status: `[ ]` todo · `[x]` done · `[~]` partially done

## A. Shell and navigation
- [x] Phone-first column at every width (shell, editor, nav, FAB)
- [x] Back layers: sheet -> editor -> Home tab, history entries re-armed
- [x] Focus flow: welcome -> primary action, editor -> timeline, sheet trap,
      focus restore on close
- [x] Swipe sheets down to dismiss, Escape closes
- [x] Keyboard shortcuts in the editor (space, delete, undo/redo)
- [x] Bottom nav with real home/library/sparkles/gear icons
- [x] Ambient page background without radial accent washes
- [x] Safe-area insets on every fixed bar and sheet footer (notch/gesture)
- [x] Deep link `?screen=editor` only in dev; production always starts home

## B. Timeline editor (the heart)
- [x] Virtualized pills, memoized ClipPill, stable callbacks
- [x] Imperative playback clock (no per-frame re-renders)
- [x] Trim handles, cross-track drag, magnetic snapping, ruler scrub,
      edge auto-scroll, pinch zoom
- [x] Long-press clip menu (copy, paste, split, duplicate, delete)
- [x] Track sheet: rename, reorder, mute/lock, delete (undoable)
- [x] Media frames on clips, kind-colored rail dots, textured pills
- [x] Empty-timeline state with quick add (video/audio/text)
- [x] Add-track button pinned in the rail
- [ ] Track rail rows aligned pixel-exact with strip rows at all heights
- [x] Ripple delete / close gap (clip menu, model ops)
- [ ] Clip "split at playhead" affordance in the toolbar (exists) + keyboard

## C. Preview and playback
- [x] Imperative clock, preview video follows playhead
- [x] Aspect-correct preview frame from the project canvas
- [ ] Fullscreen preview keeps controls reachable
- [x] Playhead follow: play scrolls the timeline, pause keeps position

## D. Sheets (every one wired, consistent, professional)
- [x] Shared sheet anatomy (grabber, swipe, focus, sticky footer)
- [x] Export: settings + in-app render + sticky footer
- [x] Text: content, styles, animations, size/color, stroke/shadow/glow
- [x] Mask: add shapes, invert, feather, geometry sliders
- [x] Speed: constant presets + curve presets
- [x] Audio: gain/pan/cleanup toggles
- [x] Transition: kind + duration
- [x] Filters: catalog filters + intensity
- [x] Media: list, thumbnails, multi-select, add
- [x] Project: name, canvas, background, cover, info
- [x] Every sheet has one primary action and closes with it
- [x] Sheet titles use the same anatomy everywhere (title row, sections)

## E. Panels
- [x] Welcome gate redesign
- [x] Home: hero, quick tools, project cards, path disclosure
- [x] Catalog: counts, grid, empty search state
- [x] AI: tool cards
- [x] Settings: About section (name, local-first note), palette previews
- [ ] Home: honest "no projects" state (done) + recent draft first

## F. Wiring audit (every control does its job)
- [x] Scripted scan of every `<button>` for a handler (all wired)
- [x] Every slider updates its model field (and re-renders)
- [ ] No dead dev-only controls outside DEV
- [ ] Disabled states explain themselves (title/aria)

## G. Professional polish
- [x] Unslop pass: quiet chrome, one accent, no gradients/glows on chrome
- [x] 11px text floor, sentence-case labels, mono timecode signature
- [x] Semantic track colors, one icon set
- [ ] 4px grid sweep of inline styles
- [x] Contrast check of every text role on every theme (light/dark/amoled)
- [ ] One motion curve and durations; no layout-property animations
- [x] Focus-visible ring everywhere
- [x] aria labels on every icon-only control

## H. Verification loop
- [x] E2E suite (75 checks) covering every screen and core gesture
- [ ] One E2E check per plan item as it lands
- [ ] Obscura screenshots for each screen after each phase
- [ ] CI green for the native side (APK + Windows)

## I. Product features (beyond polish)
- [x] In-app render command + export UI
- [x] APK ships ffmpeg (jniLibs), desktop ships ffmpeg (resources)
- [ ] APK install + on-device render smoke test (needs the user)
- [ ] Project thumbnails rendered on Home (renderer frame + cache)
- [ ] Waveform on audio clips (generator peak data)
- [ ] Captions sheet: import SRT from file, not only paste
