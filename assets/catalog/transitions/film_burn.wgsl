struct Params { progress: f32, param: f32 };
@group(0) @binding(0) var tex_a: texture_2d<f32>;
@group(0) @binding(1) var tex_b: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> p: Params;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let t = clamp(p.progress, 0.0, 1.0);
    let base = mix(textureSample(tex_a, samp, uv), textureSample(tex_b, samp, uv), t);
    let burn = sin(t * 3.14159265) * (0.5 + 0.5 * sin(uv.x * 7.0 + uv.y * 5.0));
    return vec4<f32>(clamp(base.rgb + vec3<f32>(1.0, 0.35, 0.08) * burn * 0.75, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
