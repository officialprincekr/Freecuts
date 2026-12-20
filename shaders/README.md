# Shaders

WGSL sources for the FreeCuts GPU compositor.

- `generators/` — synthetic sources (solid, gradient, noise, bars, timecode, counter)
- `effects/`    — effect shader library (glitch, VHS, bloom, halation, sharpen, grain,
                  vignette, chromatic aberration, ripple distort)

Conventions:

- Every effect entry point is `fn fs_main(in: VertexOutput) -> @location(0) vec4<f32>`.
- Uniforms are packed in a single `struct Params` with 16-byte alignment.
- Time is passed as an integer frame index plus the project fps rational, never a float clock.
- Randomness is seeded (`seed: u32`) so renders are deterministic.
- Each shader is golden-tested at SSIM >= 0.995 against a 12-frame reference clip.

glsl sources (when MLT parity requires them) live next to their WGSL port and are
converted by the glsl->wgsl pipeline in `crates/freecuts-render`.
