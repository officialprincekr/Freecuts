// SMPTE-style color bars generator.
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
    let bars = array<vec3<f32>, 7>(
        vec3<f32>(0.75, 0.75, 0.75),
        vec3<f32>(0.75, 0.75, 0.0),
        vec3<f32>(0.0, 0.75, 0.75),
        vec3<f32>(0.0, 0.75, 0.0),
        vec3<f32>(0.75, 0.0, 0.75),
        vec3<f32>(0.75, 0.0, 0.0),
        vec3<f32>(0.0, 0.0, 0.75),
    );
    let t = clamp(in.pos.x * 0.5 + 0.5, 0.0, 0.9999);
    let idx = u32(t * 7.0);
    return vec4<f32>(bars[idx], 1.0);
}
