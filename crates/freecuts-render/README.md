# freecuts-render

FFmpeg pipeline (via `ffmpeg-next`), wgpu compositor and shader dispatch.

Status: gated. Requires FFmpeg dev libraries, which are not part of the default build.
Golden-render tests activate automatically when this crate is added to the workspace
(see `.github/workflows/golden-render.yml`).
