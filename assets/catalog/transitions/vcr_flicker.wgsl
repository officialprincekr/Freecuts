struct Params { progress: f32, param: f32 };
@group(0) @binding(0) var tex_a: texture_2d<f32>;
@group(0) @binding(1) var tex_b: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> p: Params;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let t = clamp(p.progress, 0.0, 1.0);
    let scan = sin(uv.y * 240.0) * 0.06 * sin(t * 3.14159265);
    let base = mix(textureSample(tex_a, samp, uv), textureSample(tex_b, samp, uv), step(0.5, t));
    return vec4<f32>(clamp(base.rgb + vec3<f32>(scan), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
