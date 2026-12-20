# FreeCuts Opaque-Box 4-Tier E2E Test Suite

Requirement-driven, opaque-box E2E tests covering `105` cases across Areas A–G and Tiers 1–4.

## Quick Start

```bash
# Show all options
./tests/e2e/run_e2e.sh --help

# Run all CLI/Render tiers (skipping Area G / T4-04 Web UI cases cleanly)
./tests/e2e/run_e2e.sh --tier all --cli-only

# Run full suite including Web UI (auto-starts freecuts serve + apps/web if present)
./tests/e2e/run_e2e.sh --tier all

# Run only Tier 1 or write a JSON report
./tests/e2e/run_e2e.sh --tier 1 --json-report "$TMPDIR/e2e_report.json"

# Target an already-running apps/web URL for Web UI checks
./tests/e2e/run_e2e.sh --web-only --web-url http://127.0.0.1:5173
```

## Structure

- `run_e2e.sh` — Unified CLI entrypoint (`--tier`, `--cli-only`, `--web-only`, `--web-url`, `--json-report`, `--help`).
- `lib/common.sh` — `$TMPDIR` workspace management + `trap EXIT` cleanup, `freecuts` binary resolution, synthetic `ffmpeg` media generators, `ffprobe`/`jq`/rawvideo-SHA256/pixel/FFT audio helpers, structured result logging.
- `lib/fctsproj_builder.py` — Opaque-box `.fctsproj` ZIP/JSON (`schema_version: 1`), `.cube` LUT, `.srt`, and torn `.jsonl` fixture generator.
- `lib/web_e2e.py` — Headless Chromium 1248 Playwright runner invoked via `scrapling-python` (offline route enforcement, `Inter` + monospace `tabular-nums` font checks, J/K/L shortcuts, `GOV §1–4` UI checks, responsive layout checks).
- `tier1_features.sh` — 51 isolated happy-path feature tests (`T1-A01..G07`).
- `tier2_boundaries.sh` — 40 boundary, negative, and explicit degradation tests (`T2-A01..G05`).
- `tier3_combinations.sh` — 8 pairwise cross-feature combination tests (`T3-01..08`).
- `tier4_workflows.sh` — 6 real-world multi-step production workflows (`T4-01..06`).

## Diagnostic Prefixes

- `UNIMPLEMENTED_CLI_CONTRACT` — Planned subcommand/flag missing from `freecuts` CLI (exit 2 usage).
- `UNIMPLEMENTED_RUNTIME_FEATURE` — `.fctsproj` feature or runtime validation/compositor path not yet implemented in `freecuts-render` / `freecuts-core`.
- `UNIMPLEMENTED_WEB_TARGET` — `apps/web/package.json` absent or `--web-url` unreachable.
- `MISSING_BROWSER_RUNTIME` — `scrapling-python` or Chromium 1248 binary unavailable.
- `BUG_CLI_VALIDATION` — Existing CLI accepted invalid input (e.g., `render-range ... abc 5`).
