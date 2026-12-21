struct Params { progress: f32, warmth: f32 };
@group(0) @binding(0) var tex_a: texture_2d<f32>;
@group(0) @binding(1) var tex_b: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> p: Params;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let t = clamp(p.progress, 0.0, 1.0);
    let base = mix(textureSample(tex_a, samp, uv), textureSample(tex_b, samp, uv), t);
    let glow = exp(-pow(uv.x - t, 2.0) * 6.0) * sin(t * 3.14159265);
    let leak = vec3<f32>(1.0, 0.55 + 0.2 * p.warmth, 0.18) * glow * 0.85;
    return vec4<f32>(clamp(base.rgb + leak, vec3<f32>(0.0), vec3<f32>(1.0)), base.a);
}
