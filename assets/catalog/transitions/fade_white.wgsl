struct Params { progress: f32, param: f32 };
@group(0) @binding(0) var tex_a: texture_2d<f32>;
@group(0) @binding(1) var tex_b: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> p: Params;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let t = clamp(p.progress, 0.0, 1.0);
    let base = select(textureSample(tex_a, samp, uv), textureSample(tex_b, samp, uv), t >= 0.5);
    let flash = 1.0 - abs(t * 2.0 - 1.0);
    return vec4<f32>(mix(base.rgb, vec3<f32>(1.0), flash), 1.0);
}
