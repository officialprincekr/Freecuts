// Linear gradient generator: color_a -> color_b along `angle` radians.
struct Params {
    color_a: vec4<f32>,
    color_b: vec4<f32>,
    angle: f32,
    _pad: vec3<f32>,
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
    let dir = vec2<f32>(cos(params.angle), sin(params.angle));
    // Map clip-space [-1, 1] to [0, 1] before projecting.
    let t = clamp(dot(in.pos.xy * 0.5 + 0.5, dir) + 0.5, 0.0, 1.0);
    return mix(params.color_a, params.color_b, t);
}
