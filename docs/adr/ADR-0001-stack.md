# ADR-0001: Technology Stack

## Status: Proposed

## Context
FreeCuts needs to ship as a real product (desktop, web, CLI) with offline-first guarantees, deterministic renders, and a 12‑week delivery plan. The stack must balance performance, portability, and the feature parity matrix in §2.

## Decision
Adopt the **Tauri 2 + React 19 + TypeScript‑strict + Zustand + Tailwind 4 + dnd‑kit** stack as the primary delivery vehicle, with the following sub‑stacks:

| Layer | Technology | Rationale |
|---|---|---|
| App shell | **Tauri 2** (Rust backend, ~9 MB binary) | Offline‑first, native binary, small footprint, WebGPU via wgpu, easy installer signing |
| UI framework | **React 19** (strict TypeScript) | Modern React, concurrent features, strict type checking aligns with "no float clip identity" rule |
| State | **Zustand** ( + **Zundo** for undo/redo) | Zero‑boilerplate state, command‑pipeline friendly, persists undo log |
| Styling | **Tailwind 4** + **Radix UI** + shadcn‑style components | Utility‑first, accessible components, consistent theming, small bundle |
| Drag‑and‑drop | **dnd‑kit** | Reliable, accessible DnD for timeline reorder, group drag |
| Media engine | **Rust workspace** calling **FFmpeg CLI/filters** via `ffmpeg-next` bindings; **MLT** considered only for generators needing shader parity | Full FFmpeg feature access, LGPL exception handled (offer GPL build variant with x264) |
| Preview compositor | **wgpu** (DX12/Vulkan/Metal/WebGPU backend) + **GLSL→WGSL** shader pipeline | Zero‑copy GPU upload, 1/4‑res proxy during scrub, full‑res on idle |
| AI runtime | **ONNX Runtime** + **CTranslate2** (faster‑whisper); **SAM 2**, **RVM**, **RNNoise/DeepFilterNet2**, **Piper** | All ML runs through ONNX; offline "no model installed" path |
| DB | **SQLite (WAL)** for project cache, media index, asset manifests | Embedded, ACID, WAL for crash‑safety |
| Project file | **.fctsproj** = zipped, versioned JSON with schema migrations | Human‑readable, diffable, versioned |
| CLI | **freecuts render** (headless) | Batch rendering, CI integration |

## Consequences
* **Positive:** Single binary distribution for desktop; WebAssembly build for web; shared core (`freecuts-core`) across all platforms.
* **Negative:** Tauri + wgpu requires native build tools (rustc, cargo, node); WebGPU support limited to recent browsers/OS.
* **Mitigation:** Graceful degradation messages per platform (ADR‑0001 §9). GPL build variant for x264/fdk‑aac (see Governance §8).

## Coordination
* **ADR‑0002** (time model) must be resolved before any UI code lands.
* `freecuts-core` (timeline, commands, time domain) is the shared dependency for all three apps.

---
*Decision recorded for FreeCuts v0.1.0. See `GOVERNANCE.md` for non‑negotiable constraints.*