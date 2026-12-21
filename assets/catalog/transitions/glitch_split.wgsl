struct Params { progress: f32, param: f32 };
@group(0) @binding(0) var tex_a: texture_2d<f32>;
@group(0) @binding(1) var tex_b: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> p: Params;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let t = clamp(p.progress, 0.0, 1.0);
    let pulse = sin(t * 3.14159265) * max(p.param, 0.5);
    let shift = (sin(floor(uv.y * 28.0) * 12.9898 + t * 43.0) * 0.5) * 0.08 * pulse;
    let u = vec2<f32>(clamp(uv.x + shift, 0.0, 1.0), uv.y);
    let base = mix(textureSample(tex_a, samp, u), textureSample(tex_b, samp, u), t);
    let r = mix(textureSample(tex_a, samp, vec2<f32>(clamp(u.x + 0.015 * pulse, 0.0, 1.0), u.y)).r, textureSample(tex_b, samp, vec2<f32>(clamp(u.x + 0.015 * pulse, 0.0, 1.0), u.y)).r, t);
    return vec4<f32>(r, base.g, base.b, base.a);
}
