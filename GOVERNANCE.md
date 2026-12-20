# FreeCuts Governance

*Non-negotiable product laws — treated as architecture constraints, not slogans.*

## 1. No watermark, ever
Not on exports, not on assets, not on preview. Any export that carries a watermark is a bug, not a feature.

## 2. No paywall, no credits, no subscription, no account required
Cloud features are opt-in and BYO-key (user's own API key) or self-hosted. No "Pro" badge, no trial countdown, no mandatory login.

## 3. Local-first
Edits never leave the device unless the user explicitly invokes a cloud thing. The app works fully offline by default.

## 4. No "Pro" badge on any asset
Asset licensing is tracked in the manifest, not gated. Every export is watermark-free regardless of license.

## 5. Deterministic renders
Same project + same version + same machine = byte-identical output (where the codec allows), guaranteed by integer time and seeded randomness.

## 6. Undo covers everything
Including asset swaps and AI results. Projects are crash-safe (autosave journal, atomic writes).

## 7. No forced aspect-ratio change
No auto-reframe surprises, no auto-rerender storms. The user explicitly chooses any transform.

## 8. Telemetry opt-in only
Nothing is sent by default. If telemetry is collected, it is explicitly opt-in and anonymous.

## 9. Feature flags per platform
Graceful degradation messages when a feature cannot run on the target platform.