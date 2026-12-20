# Changelog

All notable changes are documented here. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
versioning: [Semantic Versioning](https://semver.org/). Releases are cut by release-please
from Conventional Commits.

## [0.2.0](https://github.com/officialprincekr/Freecuts/compare/v0.1.0...v0.2.0) (2026-12-20)


### Features

* **core:** add batch 1 timeline editing commands and cut navigation ([d3115d9](https://github.com/officialprincekr/Freecuts/commit/d3115d97172aaf247a1229f99c3199462e579002))
* **core:** crash-safe autosave journal and atomic project writes ([e3fc6fb](https://github.com/officialprincekr/Freecuts/commit/e3fc6fb9ed3128ff4ab22f620fd6c0427a771420))
* **core:** insert edit with split and exact undo ([137a3c7](https://github.com/officialprincekr/Freecuts/commit/137a3c7efa5113171107ef57700e90286fab8f53))
* **core:** nested sequences with cycle-safe validation ([ccc4d48](https://github.com/officialprincekr/Freecuts/commit/ccc4d4861e92112441a04466627254d2160b735c))
* **core:** ripple trim, marker navigation and loop range ([554e71a](https://github.com/officialprincekr/Freecuts/commit/554e71a6101cb056496358862ad566c119b9cc72))
* **core:** undoable keyframe commands + journal coverage ([7531a0e](https://github.com/officialprincekr/Freecuts/commit/7531a0e51fac35bd4ba9fe6e0fdc8c07600ab0aa))


### Bug Fixes

* **core:** reuse allocated IDs on redo and guard frame overflow in editing ([62f4196](https://github.com/officialprincekr/Freecuts/commit/62f4196fbd4fbcd4a4944922c4d83236b7d16127))

## [0.1.0] - unreleased

### Added

- Repository scaffolding: governance, parity matrix, parity gaps, ADRs, CONTRIBUTING,
  SECURITY, CODE_OF_CONDUCT, THIRD_PARTY, Apache-2.0 license.
- `freecuts-core`: integer time domain (exact rational fps, integer frames),
  timeline model (tracks, clips, markers), command pipeline with undo/redo history,
  insert/remove/trim/move/split/ripple-delete commands, domain validation, and
  `.fctsproj` project serialization with schema migrations.
- `freecuts-cli`: `info` and `demo` subcommands over the shared core.
