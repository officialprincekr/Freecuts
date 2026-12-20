# Changelog

All notable changes are documented here. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
versioning: [Semantic Versioning](https://semver.org/). Releases are cut by release-please
from Conventional Commits.

## [0.1.0] - unreleased

### Added

- Repository scaffolding: governance, parity matrix, parity gaps, ADRs, CONTRIBUTING,
  SECURITY, CODE_OF_CONDUCT, THIRD_PARTY, Apache-2.0 license.
- `freecuts-core`: integer time domain (exact rational fps, integer frames),
  timeline model (tracks, clips, markers), command pipeline with undo/redo history,
  insert/remove/trim/move/split/ripple-delete commands, domain validation, and
  `.fctsproj` project serialization with schema migrations.
- `freecuts-cli`: `info` and `demo` subcommands over the shared core.
