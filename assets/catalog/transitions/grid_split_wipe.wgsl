struct Params { progress: f32, param: f32 };
@group(0) @binding(0) var tex_a: texture_2d<f32>;
@group(0) @binding(1) var tex_b: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> p: Params;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let e = max(p.param, 0.02);
    let cell = fract(uv.x * 4.0);
    return mix(textureSample(tex_b, samp, uv), textureSample(tex_a, samp, uv), smoothstep(p.progress - e, p.progress + e, cell));
}
