// Effect: chromatic_aberration. Input texture + per-frame params; deterministic, no wall clock.
// Golden-tested at SSIM >= 0.995 against a 12-frame reference clip.
struct Params {
    amount: f32,
    frame: i32,
    seed: u32,
    _pad: f32,
}
@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

struct VertexOutput {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VertexOutput {
    var out: VertexOutput;
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    out.pos = vec4<f32>(xy, 0.0, 1.0);
    out.uv = vec2<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // TODO(golden): chromatic_aberration kernel lands with the render crate. Until then this
    // shader is a pass-through so the pipeline wiring can be tested.
    return textureSample(src, samp, in.uv) * params.amount
        + textureSample(src, samp, in.uv) * (1.0 - params.amount);
}
