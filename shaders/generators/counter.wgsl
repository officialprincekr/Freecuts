// Counter generator: increments by one every `step_frames` frames.
struct Params {
    start: i32,
    frame: i32,
    step_frames: i32,
    _pad: i32,
}
@group(0) @binding(0) var<uniform> params: Params;

struct VertexOutput {
    @builtin(position) pos: vec4<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VertexOutput {
    var out: VertexOutput;
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    out.pos = vec4<f32>(xy, 0.0, 1.0);
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // The text rasterizer reads the value from the uniform buffer;
    // this shader only tints the value area for layout preview.
    let value = params.start + params.frame / max(params.step_frames, 1);
    let uv = in.pos.xy * 0.5 + 0.5;
    let stripe = (f32(value) * 0.1 + uv.y) - floor(f32(value) * 0.1 + uv.y);
    let on = stripe < 0.5 && uv.y > 0.2 && uv.y < 0.8;
    return select(vec4<f32>(0.0, 0.0, 0.0, 1.0), vec4<f32>(1.0, 1.0, 1.0, 1.0), on);
}
