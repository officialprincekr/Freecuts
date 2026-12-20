# ADR-0002: Integer Time Model

## Status: Proposed

## Context
All timeline positions, durations, and frame identities must be integer frame counts at project FPS. FPS is stored as exact rationals (e.g., 30000/1001). No float clip identity. This is a non‑negotiable architecture constraint from `GOVERNANCE.md` §5 (deterministic renders) and §6 (crash‑safety).

## Decision
Adopt an **integer‑frame time domain** for the entire timeline model:

* **Positions** = integer frame count from project start (0‑based).
* **Durations** = integer frame count.
* **FPS** = stored as exact rational `num/den` (e.g., 30000/1001 for 30fps CFR, 24000/1001 for 24fps CFR).
* **Time conversion** = `frame / fps` = `frame * den / num` (exact rational arithmetic; float only for display).
* **Frame identity** = `frame_count only` — no float rounding, no sub‑frame precision in the model.

## Rationale
* **Deterministic renders:** Same project + same version + same machine = byte‑identical output (where codec allows) because there is no floating‑point variation in clip identity.
* **Crash‑safety:** Undo log is a serializable command log with integer positions; replay is deterministic.
* **Command pipeline:** Every mutation is a serializable `Command` with `apply/invert`; all positions are integers, so invert is exact.
* **Unit‑testability:** Time domain can be tested purely with integer arithmetic, no float tolerances.

## Implementation notes
* `freecuts-core` exports a `Time` type: `struct Time { frames: i64, fps: Rational }` where `Rational = { num: i64, den: i64 }`.
* All timeline ops (`trim`, `move`, `split`, `ripple`, etc.) take/return `Time` and validate that results are non‑negative integers.
* FPS changes produce a `Time` remap: `new_frames = old_frames * new_fps.den * old_fps.num / (old_fps.den * new_fps.num)` — integer‑safe if exact division holds (enforced by validation).
* Display/EDL/exchange formats may use float timestamps, but the internal model stays integer.

## Consequences
* **Positive:** Deterministic renders, exact undo/redo, simple unit tests, no fp‑drift across platforms.
* **Negative:** Sub‑frame precision not supported in the core model (EDL/exchange can float‑ify if needed, but the canonical model is integer).
* **Mitigation:** If a filter or transition requires sub‑frame timing, it is implemented as an integer‑frame convolution with a clearly documented rational phase offset.

## Coordination
* All three apps (desktop, web, CLI) depend on `freecuts-core` time model — ADR‑0001 §"shared core" guarantees this is the single source of truth.
* Unit tests for the time domain are the first PR (see `scripts/issue-gen.sh` stub and `W0` delivery plan).

---
*Decision recorded for FreeCuts v0.1.0. See `GOVERNANCE.md` §5‑§6 for non‑negotiable constraints.*