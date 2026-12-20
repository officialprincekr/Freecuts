# FreeCuts Security Policy

## Supported Versions

Use this table to determine which versions of FreeCuts are currently being 
supported with security updates.

| Version | Supported |
|---------|-----------|
| 0.1.x   | :white_check_mark: |
| 0.0.x   | :x: |

## Reporting a Vulnerability

Please report security issues at [opensource@freecuts.org](mailto:opensource@freecuts.org).

We appreciate your responsible disclosure and will:

1. Acknowledge your report within 48 hours.
2. Investigate the issue and determine the severity.
3. Provide a timeline for a fix.
4. Credit the reporter in the release notes (unless you prefer to remain anonymous).

## Secure Development Practices

* All user‑provided data is validated and sanitized before processing.
* Dependencies are regularly audited (`cargo audit` for Rust, `npm audit` for web).
* No secrets or API keys are checked into the repository.
* Cloud‑optional features use BYO‑key model; no credentials are stored server‑side.
* See `GOVERNANCE.md` §8 for FFmpeg/LGPL exception handling.

## Dependencies

* FFmpeg LGPL → aggregate binary; GPL‑only components available in "GPL build" variant.
* libfdk‑AAC → non‑free build variant offered.
* All ML models (ONNX, faster‑whisper, SAM 2, Piper) are user‑installed or BYO‑key.