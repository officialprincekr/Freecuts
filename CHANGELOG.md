# Changelog

All notable changes are documented here. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
versioning: [Semantic Versioning](https://semver.org/). Releases are cut by release-please
from Conventional Commits.

## [0.5.0](https://github.com/officialprincekr/Freecuts/compare/v0.4.0...v0.5.0) (2026-12-21)


### Features

* **desktop:** cohesive UI pass over every element ([9b29e67](https://github.com/officialprincekr/Freecuts/commit/9b29e673aa285de6aebb2f878047ae6727640122))
* **desktop:** theme system with light, dark and AMOLED modes ([2174020](https://github.com/officialprincekr/Freecuts/commit/2174020df2c921301b3598f992439ccfd727b4be))
* **desktop:** wire the AI catalog and caption tools into the app ([0da128d](https://github.com/officialprincekr/Freecuts/commit/0da128d1eb291546202731e10cce5c1faf54cc57))
* **playback:** real ffmpeg decode pool ([4e672a6](https://github.com/officialprincekr/Freecuts/commit/4e672a644276fb1a70af7a79693dbd3e87994dda))


### Performance Improvements

* **ai:** cap RVM matting at 512px and stop cloning states per frame ([e3d9894](https://github.com/officialprincekr/Freecuts/commit/e3d9894efa1864fc44b0271ebd9d7c2f89889d04))

## [0.4.0](https://github.com/officialprincekr/Freecuts/compare/v0.3.0...v0.4.0) (2026-12-21)


### Features

* **catalog:** add 9 OFL-1.1 fonts and 12 CC0 SFX (174 assets, v1.1 manifest) ([88154c7](https://github.com/officialprincekr/Freecuts/commit/88154c792b7aa9301f826ac3a8fc35cf3d37b4c1))
* **core:** runtime preset packs for LUTs and color looks ([23cdfdc](https://github.com/officialprincekr/Freecuts/commit/23cdfdcac4ced3e3ff384438f9f1e5c427ddd7a9))
* on-demand asset packs from a remote catalog ([3efff9e](https://github.com/officialprincekr/Freecuts/commit/3efff9e0a3f8fbe36750a8b25c86de035983258e))

## [0.3.0](https://github.com/officialprincekr/Freecuts/compare/v0.2.0...v0.3.0) (2026-12-21)


### Features

* **ai:** add freecuts-ai crate covering [#126](https://github.com/officialprincekr/Freecuts/issues/126)-[#135](https://github.com/officialprincekr/Freecuts/issues/135) and audit [#1](https://github.com/officialprincekr/Freecuts/issues/1)/[#10](https://github.com/officialprincekr/Freecuts/issues/10) ([f8eec01](https://github.com/officialprincekr/Freecuts/commit/f8eec015c923c801e2b72b8824f4ddb9071c5342))
* **ai:** BYO-key cloud TTS and translation over an injectable transport ([628b957](https://github.com/officialprincekr/Freecuts/commit/628b957c388c6c67768e08710abf73bb5ab675ed))
* **ai:** optional onnx feature, wire matting module, scaffold playback ([4694daf](https://github.com/officialprincekr/Freecuts/commit/4694daffefd244ac48151358c29b825aa165ba38))
* **ai:** real local inference for RVM matting, Whisper, Piper and NLLB ([37e770d](https://github.com/officialprincekr/Freecuts/commit/37e770d966808065982d1abd26e6f66a904af868))
* **ai:** real ONNX Runtime inference backend ([a31dff3](https://github.com/officialprincekr/Freecuts/commit/a31dff385743a42278df95b179b495d2d237227f))
* **catalog,web:** consolidate single asset catalog, lazy LUT previews, and web CatalogPanel ([4df6f03](https://github.com/officialprincekr/Freecuts/commit/4df6f03387459d8aea788abb798800e322c89a66))
* **cli:** MCP stdio server exposing project and caption tools ([c516365](https://github.com/officialprincekr/Freecuts/commit/c5163656958ee09fee8f65cc3601dab8b8dc3df5))
* **core,cli,render:** export specs, rich text/captions, presets/models CLI, render crate ([08f15d8](https://github.com/officialprincekr/Freecuts/commit/08f15d8f5ac692f004f8034ccdd485ea68143074))
* **core:** add compositing, masks, chroma key, viewport, shuttle, speed ramps ([#5](https://github.com/officialprincekr/Freecuts/issues/5)-[#50](https://github.com/officialprincekr/Freecuts/issues/50)) ([1fc3153](https://github.com/officialprincekr/Freecuts/commit/1fc3153aa5e2145103fa9e9e588992f50ee75c84))
* **core:** add templates, generators, color LUT/scopes, and audio DSP ([#52](https://github.com/officialprincekr/Freecuts/issues/52)-[#79](https://github.com/officialprincekr/Freecuts/issues/79), [#93](https://github.com/officialprincekr/Freecuts/issues/93)-[#103](https://github.com/officialprincekr/Freecuts/issues/103)) ([8034334](https://github.com/officialprincekr/Freecuts/commit/80343348ee1c86d1f1a344ad548a56ebcc759c92))
* **core:** align and distribute commands ([2d587b7](https://github.com/officialprincekr/Freecuts/commit/2d587b7d5ed486028a0ba11239e8b4bbbfb22dd4))
* **core:** compound clips ([6b6c0e6](https://github.com/officialprincekr/Freecuts/commit/6b6c0e6f5bdc3865db6aae93a8fc0b9970d950b7))
* **core:** cross-timeline paste with ripple ([5ebebff](https://github.com/officialprincekr/Freecuts/commit/5ebebff60f9f68ddf6efdb40972eaefcaec53791))
* **core:** expand the original preset catalog ([b473cba](https://github.com/officialprincekr/Freecuts/commit/b473cba373647d8350ccce2105a6d232056c561a))
* **core:** LUT pack, more text animations and voice effects ([6647b54](https://github.com/officialprincekr/Freecuts/commit/6647b548401186c154b3be60c4e585e4985f0e09))
* **core:** six more voice effects ([cd41329](https://github.com/officialprincekr/Freecuts/commit/cd413291de73d15714777f77bdef6810f7f0f054))
* **core:** text style presets for rich text ([a7ca0a1](https://github.com/officialprincekr/Freecuts/commit/a7ca0a1cdb249825eb7ae856bb75d5aa89e9f0ea))
* **desktop:** Tauri v2 shell over freecuts-core ([a4207f4](https://github.com/officialprincekr/Freecuts/commit/a4207f4c70f6d597536d4e6f275276c9f34791df))
* expand effects and filters, real transition sampling ([3218aa3](https://github.com/officialprincekr/Freecuts/commit/3218aa3074c15758922f1f3b0b6ba948bd6c35df))
* **gpu:** 12 blend modes verified against their formulas ([6412c36](https://github.com/officialprincekr/Freecuts/commit/6412c368c0738bb66c845cd41fcc06b52da61da0))
* **gpu:** bloom and halation glow effects ([5091f43](https://github.com/officialprincekr/Freecuts/commit/5091f43203bc6ab30d6b66c2cee6bf6da156a173))
* **gpu:** color scopes from compositor readback ([1243c98](https://github.com/officialprincekr/Freecuts/commit/1243c984f52d52f2a3629ce28255bcd41411391b))
* **gpu:** complete the blend-mode set (26 modes) ([db95fa7](https://github.com/officialprincekr/Freecuts/commit/db95fa7e4591e2d2d582f52e8bcf9d76bcf8e87d))
* **gpu:** complete the blend-mode set to 22 of 25 ([370b710](https://github.com/officialprincekr/Freecuts/commit/370b7107b2ca80720a01aa4757e4c97984313d87))
* **gpu:** effect shader library over a top-layer texture ([5e40173](https://github.com/officialprincekr/Freecuts/commit/5e4017389fde31ee33f185a641675f51c78a4dd3))
* **gpu:** freeform polygon masks ([50d85b8](https://github.com/officialprincekr/Freecuts/commit/50d85b8736d3e5a197e2e6dba945c0cd40d953f8))
* **gpu:** glitch, VHS and ripple effect shaders ([85b9ac8](https://github.com/officialprincekr/Freecuts/commit/85b9ac8281c9d13daadfed097179c09b08189554))
* **gpu:** headless wgpu compositor with GPU blend modes ([208cf06](https://github.com/officialprincekr/Freecuts/commit/208cf064b3fde8a233191c3227210168ceef7ee1))
* **gpu:** layer opacity and alpha matte ([df28899](https://github.com/officialprincekr/Freecuts/commit/df2889940afbd45cff196a14138ab7a34982502a))
* **gpu:** luma and color masks + WGSL validation test ([c5cbd99](https://github.com/officialprincekr/Freecuts/commit/c5cbd99916bb4baaa494f68e6d7d8c0cfb7fcd33))
* **gpu:** mask compositing (rect, ellipse, feather, invert) ([aa368f1](https://github.com/officialprincekr/Freecuts/commit/aa368f17df87954887c200ae2b8cba2f905d55e9))
* **render:** audio track rendering with pitch-preserved stretch ([46a5148](https://github.com/officialprincekr/Freecuts/commit/46a5148728f2b30e05ed11a00e8b63c71eb3cc0e))
* **render:** codec matrix - HEVC, AV1, VP9, ProRes, DNxHR ([432849c](https://github.com/officialprincekr/Freecuts/commit/432849cee035d7eebccb6e9fa0e166771a06cc45))
* **render:** generator clips (solid, gradient, noise, bars) ([b658160](https://github.com/officialprincekr/Freecuts/commit/b658160f1041899b2bca80c7ebbed51b8b7c2888))
* **render:** GPU compositor wired into export (gpu feature) ([2652bf8](https://github.com/officialprincekr/Freecuts/commit/2652bf813e04101ddb2187b2f1e7438839c0f4cc))
* **render:** hardware negotiation with reported fallback + social presets ([990e70f](https://github.com/officialprincekr/Freecuts/commit/990e70f128c535d21257776b98c6758f24a1ed1e))
* **render:** headless GPU preview frame to PNG ([5977765](https://github.com/officialprincekr/Freecuts/commit/59777657c69f5e488c72397503398d3c5cd37a43))
* **render:** range export, chapters and image sequence ([3b8cc3a](https://github.com/officialprincekr/Freecuts/commit/3b8cc3ae71b9ce931b51989b69abfd47af897ee9))
* **render:** speed retiming with optical-flow interpolation ([05f9275](https://github.com/officialprincekr/Freecuts/commit/05f927509625e306f81726bc2dea4b0884725ed2))
* **render:** stabilization pipeline (vidstab detect -&gt; transform) ([e0a9cb9](https://github.com/officialprincekr/Freecuts/commit/e0a9cb9346050384bec7e157c468ef5362637165))
* **render:** timecode and counter text generators ([09874c4](https://github.com/officialprincekr/Freecuts/commit/09874c4a2418a919525412b1e7c8168e4c8293bb))
* **render:** working FFmpeg render pipeline + CLI render ([df7215c](https://github.com/officialprincekr/Freecuts/commit/df7215ccd88688c859c866a9d275427e0a6f9a50))
* scale the data-driven catalogs to 50 ([dc1b7c7](https://github.com/officialprincekr/Freecuts/commit/dc1b7c717de6ee8584839b04af729149e651f600))
* six more transitions with sampling and six more LUT looks ([3732afa](https://github.com/officialprincekr/Freecuts/commit/3732afaef2dbae02cf4d732371eb5683d208841b))
* text animation presets, color filter looks and four new GPU effects ([8c1af56](https://github.com/officialprincekr/Freecuts/commit/8c1af56e979e75630fa345e5caa621c58d094597))
* tracking-driven masks ([1754659](https://github.com/officialprincekr/Freecuts/commit/1754659c16da78968bbe91ff32e7173ff4de5048))
* **web,desktop:** add ExportDialog with presets, codecs, HW encoders, bitrate, and range ([8e02f2e](https://github.com/officialprincekr/Freecuts/commit/8e02f2e6e38fa448dde8c61732b21a383d65c469))
* **web,desktop:** sync CatalogPanel and SHA-256 on-demand download/cache ([0fd64d6](https://github.com/officialprincekr/Freecuts/commit/0fd64d673533328ed9a3159336b5cb2101af8377))
* **web:** React editor shell - timeline, transport, inspector ([4c89b25](https://github.com/officialprincekr/Freecuts/commit/4c89b25211ae07afd8f2ab66fab9d9d2d628b2ca))
* **web:** save back to .fctsproj + CI web job ([aed5387](https://github.com/officialprincekr/Freecuts/commit/aed5387b0649850facec863c1db99802c6dc1d0a))
* worker pool, editing proxies and media import pipeline ([6340314](https://github.com/officialprincekr/Freecuts/commit/63403146b8e14ebea7841e4a95d6743c91a8f25a))


### Bug Fixes

* **desktop:** store the app icon as RGBA PNG (required by tauri context generation) ([fa71c98](https://github.com/officialprincekr/Freecuts/commit/fa71c987507f99aa862a93ee6d80876d03c8cd14))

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
