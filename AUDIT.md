# Project audit — claude-test-skill (project-audit) bounded pass

Run date: 2026-12-25. Scope: whole repo (Rust core, Desktop Tauri/React,
Android Kotlin/Compose, Web). Load assumed: single user on their own device.

## Phases executed

| Phase | What ran | Result |
|---|---|---|
| 0 Pre-flight | Toolchain check (node 24, cargo via CI, gradle via CI) | OK |
| 1 Discovery | Repo map: core/, apps/desktop, apps/android, apps/web, resources/ | OK |
| 2 Execute | Desktop `tsc --noEmit` + `vite build` (local), model unit tests (local, 14 pass), CI: cargo fmt/clippy/test, web test/typecheck/build | Green |
| 2a Runtime | Preview server health: `curl localhost:5180` → 200 (separate from user's :5173) | OK |
| 5 Security | Hardcoded-secret grep over src trees: clean. `.env` gitignored. No auth/network surface in editor apps | Clean |
| 6 Dependencies | Desktop deps enumerated (React, Tauri API, Vite/TS); no unused dependency found | OK |
| 7 Quality | `noUnusedLocals` typecheck clean; TODO/FIXME grep: none in app src | Clean |
| 10 Fix | Findings below fixed in-tree (see commits on main) | Done |
| 12 Verify | Re-ran typecheck, build, model tests; GitHub Actions CI + Android NLE APK on main | Green |
| 13 Docs | FEATURES.md roadmap + this file synced to code state | Done |

Skipped with reason: Phase S (BTRFS snapshot — no BTRFS setup here),
Phase D (Docker — repo has no Dockerfile), Phase V/VM (heavy VM isolation —
not available in this environment), Phase P (installed production app —
Tauri desktop binary not installed in this sandbox), Phase A sandbox app
test (covered by preview server + CI builds instead).

## Findings and status

1. **Android exporter ignored `sourceIn`** — trimmed clips exported from
   file start. Fixed: extractor seek + pts-based frame math in
   `Exporter.kt` (video + audio).
2. **Android export rendered only the Main track** — Text/PiP/Adjust tracks
   missing from exported MP4. Fixed: GL overlay compositing in exporter
   (text bitmaps, step-wise PiP decoder, Adjust-track grading override).
3. **Desktop preview ignored clip adjustments** — brightness/contrast/
   saturation lived only in the model. Fixed: preview CSS filter from the
   active clip (incl. vibrance/temperature approximation + stabilize).
4. **No unit tests for the editor model** — Fixed: `model.test.ts`
   (14 tests: split/speed/ramp/clamps/trim/gaps/keyframes/templates/history)
   run by the new `desktop model tests` CI job with Node's built-in runner.
5. **`EditorScreen.tsx` was 3,743 lines** — Fixed (split): 10 sheets
   extracted to `apps/desktop/src/editor/sheets/` (Aspect, Filters, Speed,
   Animate, Stickers, Transition, Audio, Adjust, Mask incl. Chroma,
   shared SheetHeader/templates storage). File now ~2,826 lines; remaining
   core (timeline, toolbar, preview, media library, text editor) stays by
   design and can be split further incrementally.
6. **Preview effects lost on surface recreation (Android)** — Fixed:
   GlPreviewView stores last effects and reapplies on surfaceCreated.
7. **Untracked `resources/package.json`** — Fixed: committed with lockfile.

## Not checked

- Runtime behaviour on a physical Android device (PiP/texture compositing
  is compile-verified by CI; on-device smoke test still recommended).
- Rust render core internals beyond CI fmt/clippy/test.
- Tauri native commands beyond typecheck.
