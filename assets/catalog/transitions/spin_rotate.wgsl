struct Params { progress: f32, param: f32 };
@group(0) @binding(0) var tex_a: texture_2d<f32>;
@group(0) @binding(1) var tex_b: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> p: Params;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let c = vec2<f32>(0.5);
    let t = clamp(p.progress, 0.0, 1.0);
    let ang = t * 1.5707963;
    let d = uv - c;
    let rot = vec2<f32>(d.x * cos(ang) - d.y * sin(ang), d.x * sin(ang) + d.y * cos(ang)) + c;
    return mix(textureSample(tex_a, samp, clamp(rot, vec2<f32>(0.0), vec2<f32>(1.0))), textureSample(tex_b, samp, uv), t);
}
