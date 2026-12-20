// Deterministic value noise generator. Seeded, never time-random.
struct Params {
    seed: u32,
    scale: f32,
    _pad: vec2<f32>,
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

fn hash(p: vec2<u32>, seed: u32) -> f32 {
    var h = p.x * 374761393u + p.y * 668265263u + seed * 2246822519u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    h = h ^ (h >> 16u);
    return f32(h & 0xffffu) / 65535.0;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = vec2<u32>(vec2<i32>(floor(in.pos.xy * params.scale)));
    let n = hash(p, params.seed);
    return vec4<f32>(n, n, n, 1.0);
}
