struct Params { progress: f32, param: f32 };
@group(0) @binding(0) var tex_a: texture_2d<f32>;
@group(0) @binding(1) var tex_b: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> p: Params;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let c = vec2<f32>(0.5);
    let t = clamp(p.progress, 0.0, 1.0);
    let s = max(p.param, 0.25);
    let a = textureSample(tex_a, samp, (uv - c) / (1.0 + t * s) + c);
    let b = textureSample(tex_b, samp, (uv - c) / (1.0 + (1.0 - t) * s) + c);
    return mix(a, b, smoothstep(0.25, 0.75, t));
}
