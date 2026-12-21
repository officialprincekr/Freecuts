struct Params { progress: f32, strength: f32 };
@group(0) @binding(0) var tex_a: texture_2d<f32>;
@group(0) @binding(1) var tex_b: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> p: Params;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let c = vec2<f32>(0.5, 0.5);
    let t = clamp(p.progress, 0.0, 1.0);
    let scale_a = 1.0 + t * p.strength;
    let scale_b = 1.0 + (1.0 - t) * p.strength;
    let a = textureSample(tex_a, samp, (uv - c) / scale_a + c);
    let b = textureSample(tex_b, samp, (uv - c) / scale_b + c);
    return mix(a, b, smoothstep(0.25, 0.75, t));
}
