struct Params { progress: f32, softness: f32 };
@group(0) @binding(0) var tex_a: texture_2d<f32>;
@group(0) @binding(1) var tex_b: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> p: Params;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let a = textureSample(tex_a, samp, uv);
    let b = textureSample(tex_b, samp, uv);
    let y = dot(a.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let edge = max(p.softness, 0.01);
    let m = smoothstep(p.progress - edge, p.progress + edge, y);
    return mix(b, a, m);
}
