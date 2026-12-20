# Architecture

## Layering (acyclic dependencies)

```
freecuts-core  ←  freecuts-playback  ←  freecuts-render  ←  apps (desktop, cli, web)
    (no UI,           (decode,             (FFmpeg,
     no FFmpeg)        wgpu surface)        shaders)
```

Rules:

- `freecuts-core` has zero UI and zero FFmpeg dependencies. It is the single shared
  source of truth for the timeline model, commands and the time domain.
- `render` never imports UI code.
- Apps depend downward only; no crate ever depends on an app.

## Core invariants

| Invariant | Where enforced |
|---|---|
| Integer time only, fps as exact rationals | `crates/freecuts-core/src/time.rs` |
| Every mutation is a Command with apply/undo | `crates/freecuts-core/src/command.rs` |
| Edits validated before state changes | `crates/freecuts-core/src/commands.rs` |
| No frame on the GC heap | render/playback crates (pool buffers) |
| Platform feature flags with degradation messages | apps + `docs/parity-gaps.md` |

## Project format

`.fctsproj` is a zipped, versioned JSON document (`project.json`) with schema
migrations handled in `crates/freecuts-core/src/project.rs`. Writes are atomic
(temp file + rename) from the app layer; the core only serializes.

## Decision records

- [ADR-0001: Stack](adr/ADR-0001-stack.md)
- [ADR-0002: Integer time model](adr/ADR-0002-integer-time.md)
