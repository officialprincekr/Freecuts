struct Params { progress: f32, param: f32 };
@group(0) @binding(0) var tex_a: texture_2d<f32>;
@group(0) @binding(1) var tex_b: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> p: Params;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let t = clamp(p.progress, 0.0, 1.0);
    let amt = sin(t * 3.14159265) * 0.025;
    let a = (textureSample(tex_a, samp, vec2<f32>(clamp(uv.x - amt, 0.0, 1.0), uv.y)) + textureSample(tex_a, samp, vec2<f32>(clamp(uv.x + amt, 0.0, 1.0), uv.y))) * 0.5;
    let b = (textureSample(tex_b, samp, vec2<f32>(clamp(uv.x - amt, 0.0, 1.0), uv.y)) + textureSample(tex_b, samp, vec2<f32>(clamp(uv.x + amt, 0.0, 1.0), uv.y))) * 0.5;
    return mix(a, b, t);
}
