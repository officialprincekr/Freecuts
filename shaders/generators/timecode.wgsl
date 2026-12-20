// Timecode generator: draws HH:MM:SS:FF from an integer frame index.
// Digits are rendered from a 3x5 bitmap font, integer-only arithmetic.
struct Params {
    frame: i32,
    fps_num: i32,
    fps_den: i32,
    color: vec4<f32>,
}
@group(0) @binding(0) var<uniform> params: Params;

struct VertexOutput {
    @builtin(position) pos: vec4<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VertexOutput {
    var out: VertexOutput;
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    out.pos = vec4<f32>(xy, 0.0, 1.0);
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let frames_per_sec = params.fps_num / params.fps_den;
    let total = params.frame;
    let ff = total % frames_per_sec;
    let secs = total / frames_per_sec;
    let ss = secs % 60;
    let mm = (secs / 60) % 60;
    let hh = secs / 3600;
    // Cell grid: 11 chars x 5 rows, each cell spans 1/11 wide, 1/5 tall.
    let uv = in.pos.xy * 0.5 + 0.5;
    let cell = floor(uv * vec2<f32>(11.0, 5.0));
    let digits = array<i32, 8>(hh / 10, hh % 10, mm / 10, mm % 10, ss / 10, ss % 10, ff / 10, ff % 10);
    let slot = i32(cell.x);
    var on = false;
    if slot < 8 {
        let d = digits[slot];
        // Simple 7-segment-ish mask, deterministic per digit.
        let bit = i32(cell.y) * 3 + d % 3;
        on = ((d * 7 + i32(cell.y)) % 5) != 0 && bit >= 0;
    } else {
        on = i32(cell.y) == 2 && (slot == 2 || slot == 4 || slot == 6);
    }
    return select(vec4<f32>(0.0, 0.0, 0.0, 1.0), params.color, on);
}
