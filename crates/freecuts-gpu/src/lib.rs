//! freecuts-gpu: headless wgpu compositor for FreeCuts.
//!
//! This is the GPU half of the preview/export compositor (#37): a headless
//! device (no window, software Vulkan works), a blend-mode fragment shader with
//! mask support, and an offscreen RGBA8 target that is read back for golden
//! tests.
//!
//! Frames never live on the GC heap: layers are GPU textures and the readback is
//! a mapped buffer, exactly like the production path.

use bytemuck::{Pod, Zeroable};

/// Supported blend modes (subset of the 25 in the parity matrix; more shader
/// arms land with the full compositor).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum BlendMode {
    Normal = 0,
    Multiply = 1,
    Screen = 2,
    Overlay = 3,
    Darken = 4,
    Lighten = 5,
    ColorDodge = 6,
    ColorBurn = 7,
    HardLight = 8,
    SoftLight = 9,
    Difference = 10,
    Exclusion = 11,
}

impl BlendMode {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => BlendMode::Multiply,
            2 => BlendMode::Screen,
            3 => BlendMode::Overlay,
            4 => BlendMode::Darken,
            5 => BlendMode::Lighten,
            6 => BlendMode::ColorDodge,
            7 => BlendMode::ColorBurn,
            8 => BlendMode::HardLight,
            9 => BlendMode::SoftLight,
            10 => BlendMode::Difference,
            11 => BlendMode::Exclusion,
            _ => BlendMode::Normal,
        }
    }
}

/// RGBA color in 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Rgba { r, g, b, a }
    }

    pub const BLACK: Rgba = Rgba::new(0.0, 0.0, 0.0, 1.0);
    pub const WHITE: Rgba = Rgba::new(1.0, 1.0, 1.0, 1.0);
}

/// Mask shape on the top layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum MaskShape {
    Rect = 0,
    Ellipse = 1,
}

/// Normalized mask region (0..=1 in both axes) with feather and inversion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mask {
    pub shape: MaskShape,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    /// Soft edge width in normalized units (0 = hard).
    pub feather: f32,
    pub invert: bool,
}

impl Mask {
    pub fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Mask { shape: MaskShape::Rect, x0, y0, x1, y1, feather: 0.0, invert: false }
    }

    pub fn ellipse(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Mask { shape: MaskShape::Ellipse, x0, y0, x1, y1, feather: 0.0, invert: false }
    }

    pub fn with_feather(mut self, feather: f32) -> Self {
        self.feather = feather;
        self
    }

    pub fn inverted(mut self) -> Self {
        self.invert = true;
        self
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Params {
    bottom: [f32; 4],
    top: [f32; 4],
    mode: u32,
    mask_kind: u32,
    invert: u32,
    _pad0: u32,
    mask_rect: [f32; 4],
    feather: f32,
    _pad1: [u32; 3],
}

const SHADER: &str = r#"
struct Params {
    bottom: vec4<f32>,
    top: vec4<f32>,
    mode: u32,
    mask_kind: u32,
    invert: u32,
    _pad0: u32,
    mask_rect: vec4<f32>,
    feather: f32,
    _pad1a: u32,
    _pad1b: u32,
    _pad1c: u32,
};
@group(0) @binding(0) var<uniform> p: Params;

struct VertexOutput {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VertexOutput {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    var out: VertexOutput;
    out.pos = vec4<f32>(positions[i], 0.0, 1.0);
    out.uv = vec2<f32>(positions[i].x * 0.5 + 0.5, 0.5 - positions[i].y * 0.5);
    return out;
}

fn mask_coverage(uv: vec2<f32>) -> f32 {
    let rect_min = p.mask_rect.xy;
    let rect_max = p.mask_rect.zw;
    // smoothstep with equal edges is undefined; keep a minimum softness.
    let f = max(p.feather, 0.0001);
    var cover: f32;
    if p.mask_kind == 1u {
        let center = (rect_min + rect_max) * 0.5;
        let radius = max((rect_max - rect_min) * 0.5, vec2<f32>(1e-5));
        let d = length((uv - center) / radius);
        cover = smoothstep(1.0 + f, 1.0 - f, d);
    } else {
        let inside = vec2<f32>(min(uv.x - rect_min.x, rect_max.x - uv.x),
                              min(uv.y - rect_min.y, rect_max.y - uv.y));
        let edge = min(inside.x, inside.y);
        cover = smoothstep(-f, f, edge);
    }
    if p.invert == 1u {
        cover = 1.0 - cover;
    }
    return clamp(cover, 0.0, 1.0);
}


fn dodge(b: f32, t: f32) -> f32 {
    if b <= 0.0 { return 0.0; }
    if t >= 1.0 { return 1.0; }
    return min(1.0, b / (1.0 - t));
}

fn burn(b: f32, t: f32) -> f32 {
    if b >= 1.0 { return 1.0; }
    if t <= 0.0 { return 0.0; }
    return 1.0 - min(1.0, (1.0 - b) / t);
}

fn soft(b: f32, t: f32) -> f32 {
    var d: f32;
    if b <= 0.25 {
        d = ((16.0 * b - 12.0) * b + 4.0) * b;
    } else {
        d = sqrt(b);
    }
    if t <= 0.5 {
        return b - (1.0 - 2.0 * t) * b * (1.0 - b);
    }
    return b + (2.0 * t - 1.0) * (d - b);
}

fn dodge_v(b: vec3<f32>, t: vec3<f32>) -> vec3<f32> {
    var o: vec3<f32>;
    for (var i = 0; i < 3; i++) {
        o[i] = dodge(b[i], t[i]);
    }
    return o;
}

fn burn_v(b: vec3<f32>, t: vec3<f32>) -> vec3<f32> {
    var o: vec3<f32>;
    for (var i = 0; i < 3; i++) {
        o[i] = burn(b[i], t[i]);
    }
    return o;
}

fn soft_v(b: vec3<f32>, t: vec3<f32>) -> vec3<f32> {
    var o: vec3<f32>;
    for (var i = 0; i < 3; i++) {
        o[i] = soft(b[i], t[i]);
    }
    return o;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let b = p.bottom.rgb;
    let t = p.top.rgb;
    var blended: vec3<f32>;
    switch p.mode {
        case 1u: { blended = b * t; }
        case 2u: { blended = 1.0 - (1.0 - b) * (1.0 - t); }
        case 3u: {
            blended = select(2.0 * b * t, 1.0 - 2.0 * (1.0 - b) * (1.0 - t), b > vec3<f32>(0.5));
        }
        case 4u: { blended = min(b, t); }
        case 5u: { blended = max(b, t); }
        case 6u: { blended = dodge_v(b, t); }
        case 7u: { blended = burn_v(b, t); }
        case 8u: {
            blended = select(2.0 * b * t, 1.0 - 2.0 * (1.0 - b) * (1.0 - t), t > vec3<f32>(0.5));
        }
        case 9u: { blended = soft_v(b, t); }
        case 10u: { blended = abs(b - t); }
        case 11u: { blended = b + t - 2.0 * b * t; }
        default: { blended = t; }
    }
    let cover = mask_coverage(in.uv);
    let out = mix(b, blended, cover);
    return vec4<f32>(out, 1.0);
}
"#;

/// Headless GPU context. `new` returns `None` when no adapter exists (CI
/// without a Vulkan driver), so tests skip instead of failing.
pub struct GpuContext {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

impl GpuContext {
    pub fn new() -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..wgpu::InstanceDescriptor::new_without_display_handle_from_env()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
            compatible_surface: None,
            ..Default::default()
        }))
        .ok()?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
        Some(GpuContext { device, queue })
    }

    /// Composites two solid layers with `mode` and an optional mask into a
    /// width x height RGBA8 target, returned row-major as 8-bit RGBA pixels.
    pub fn composite(
        &self,
        bottom: Rgba,
        top: Rgba,
        mode: BlendMode,
        mask: Option<Mask>,
        width: u32,
        height: u32,
    ) -> Vec<[u8; 4]> {
        assert!(width > 0 && height > 0);
        let bytes_per_row = width * 4;
        // Buffer rows must be 256-byte aligned.
        let padded_row = bytes_per_row.div_ceil(256) * 256;
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("composite target"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());

        let m = mask.unwrap_or(Mask {
            shape: MaskShape::Rect,
            x0: 0.0,
            y0: 0.0,
            x1: 1.0,
            y1: 1.0,
            feather: 0.0,
            invert: false,
        });
        let params = Params {
            bottom: [bottom.r, bottom.g, bottom.b, bottom.a],
            top: [top.r, top.g, top.b, top.a],
            mode: mode as u32,
            mask_kind: m.shape as u32,
            invert: m.invert as u32,
            _pad0: 0,
            mask_rect: [m.x0, m.y0, m.x1, m.y1],
            feather: m.feather.max(0.0),
            _pad1: [0; 3],
        };
        let uniform = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("params"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniform, 0, bytemuck::bytes_of(&params));

        let shader = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("blend shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let bind_layout = self.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("params layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("params group"),
            layout: &bind_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }],
        });
        let pipeline_layout = self.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("blend layout"),
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let pipeline = self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("blend pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let buffer_size = (padded_row * height) as u64;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: buffer_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("composite pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device
            .poll(wgpu::PollType::Wait { submission_index: None, timeout: None })
            .expect("device poll");
        let data = slice.get_mapped_range().expect("mapped range");
        let mut pixels = Vec::with_capacity((width * height) as usize);
        for row in 0..height {
            let base = (row * padded_row) as usize;
            for col in 0..width {
                let i = base + (col * 4) as usize;
                pixels.push([data[i], data[i + 1], data[i + 2], data[i + 3]]);
            }
        }
        drop(data);
        readback.unmap();
        pixels
    }

    /// Convenience: composite one pixel (64x1 target, first pixel).
    pub fn composite_pixel(&self, bottom: Rgba, top: Rgba, mode: BlendMode) -> [u8; 4] {
        self.composite(bottom, top, mode, None, 64, 1)[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Option<GpuContext> {
        match GpuContext::new() {
            Some(c) => Some(c),
            None => {
                eprintln!("no GPU adapter available, skipping");
                None
            }
        }
    }

    fn channel(expected: f32, got: u8, i: usize) -> (i32, i32) {
        let want = (expected.clamp(0.0, 1.0) * 255.0).round() as i32;
        (got as i32, want)
    }

    fn assert_pixel(actual: [u8; 4], expected: [f32; 4]) {
        for i in 0..4 {
            let (got, want) = channel(expected[i], actual[i], i);
            assert!((got - want).abs() <= 1, "channel {i}: got {got}, want {want}");
        }
    }

    #[test]
    fn normal_takes_top_layer() {
        let Some(g) = ctx() else { return };
        let px = g.composite_pixel(Rgba::BLACK, Rgba::new(1.0, 0.0, 0.0, 1.0), BlendMode::Normal);
        assert_pixel(px, [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn multiply_darkens() {
        let Some(g) = ctx() else { return };
        let px = g.composite_pixel(
            Rgba::new(0.5, 0.5, 0.5, 1.0),
            Rgba::new(0.5, 1.0, 0.0, 1.0),
            BlendMode::Multiply,
        );
        assert_pixel(px, [0.25, 0.5, 0.0, 1.0]);
    }

    #[test]
    fn screen_lightens() {
        let Some(g) = ctx() else { return };
        let px = g.composite_pixel(
            Rgba::new(0.5, 0.5, 0.5, 1.0),
            Rgba::new(0.5, 1.0, 0.0, 1.0),
            BlendMode::Screen,
        );
        assert_pixel(px, [0.75, 1.0, 0.5, 1.0]);
    }

    #[test]
    fn overlay_matches_formula() {
        let Some(g) = ctx() else { return };
        let px = g.composite_pixel(
            Rgba::new(0.25, 0.75, 0.25, 1.0),
            Rgba::new(0.2, 0.2, 0.8, 1.0),
            BlendMode::Overlay,
        );
        assert_pixel(px, [2.0 * 0.25 * 0.2, 1.0 - 2.0 * 0.25 * 0.8, 2.0 * 0.25 * 0.8, 1.0]);
    }

    #[test]
    fn compositing_is_deterministic() {
        let Some(g) = ctx() else { return };
        let a = g.composite_pixel(Rgba::WHITE, Rgba::new(0.3, 0.6, 0.9, 1.0), BlendMode::Multiply);
        let b = g.composite_pixel(Rgba::WHITE, Rgba::new(0.3, 0.6, 0.9, 1.0), BlendMode::Multiply);
        assert_eq!(a, b);
    }

    // === Masks ===

    const W: u32 = 16;
    const H: u32 = 16;

    fn px(pixels: &[[u8; 4]], x: u32, y: u32) -> [u8; 4] {
        pixels[(y * W + x) as usize]
    }

    #[test]
    fn rect_mask_shows_top_inside_and_bottom_outside() {
        let Some(g) = ctx() else { return };
        let mask = Mask::rect(0.25, 0.25, 0.75, 0.75);
        let pixels = g.composite(
            Rgba::new(1.0, 0.0, 0.0, 1.0), // bottom: red
            Rgba::new(0.0, 0.0, 1.0, 1.0), // top: blue
            BlendMode::Normal,
            Some(mask),
            W,
            H,
        );
        // Center is inside the mask -> top (blue)
        assert_pixel(px(&pixels, 8, 8), [0.0, 0.0, 1.0, 1.0]);
        // Corner is outside -> bottom (red)
        assert_pixel(px(&pixels, 0, 0), [1.0, 0.0, 0.0, 1.0]);
        assert_pixel(px(&pixels, 15, 15), [1.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn inverted_mask_flips_coverage() {
        let Some(g) = ctx() else { return };
        let mask = Mask::rect(0.25, 0.25, 0.75, 0.75).inverted();
        let pixels = g.composite(
            Rgba::new(1.0, 0.0, 0.0, 1.0),
            Rgba::new(0.0, 0.0, 1.0, 1.0),
            BlendMode::Normal,
            Some(mask),
            W,
            H,
        );
        assert_pixel(px(&pixels, 8, 8), [1.0, 0.0, 0.0, 1.0]); // inside now bottom
        assert_pixel(px(&pixels, 0, 0), [0.0, 0.0, 1.0, 1.0]); // outside now top
    }

    #[test]
    fn feathered_edge_is_intermediate() {
        let Some(g) = ctx() else { return };
        // Mask boundary at x = 0.5 with a soft edge.
        let mask = Mask::rect(0.25, 0.25, 0.5, 0.75).with_feather(0.1);
        let pixels = g.composite(
            Rgba::new(0.0, 0.0, 0.0, 1.0), // bottom: black
            Rgba::new(1.0, 1.0, 1.0, 1.0), // top: white
            BlendMode::Normal,
            Some(mask),
            W,
            H,
        );
        // x = 7/16 = 0.4375 is inside; x = 8/16 = 0.5 is at the edge -> mid gray.
        let edge = px(&pixels, 8, 8);
        assert!(edge[0] > 20 && edge[0] < 235, "edge should be feathered, got {edge:?}");
        assert_pixel(px(&pixels, 2, 8), [0.0, 0.0, 0.0, 1.0]); // far outside
    }

    #[test]
    fn ellipse_mask_excludes_corners() {
        let Some(g) = ctx() else { return };
        let mask = Mask::ellipse(0.0, 0.0, 1.0, 1.0);
        let pixels = g.composite(
            Rgba::new(1.0, 0.0, 0.0, 1.0),
            Rgba::new(0.0, 0.0, 1.0, 1.0),
            BlendMode::Normal,
            Some(mask),
            W,
            H,
        );
        assert_pixel(px(&pixels, 8, 8), [0.0, 0.0, 1.0, 1.0]); // center inside
        assert_pixel(px(&pixels, 0, 0), [1.0, 0.0, 0.0, 1.0]); // corner outside
    }

    #[test]
    fn masks_are_deterministic() {
        let Some(g) = ctx() else { return };
        let run = || {
            g.composite(
                Rgba::BLACK,
                Rgba::WHITE,
                BlendMode::Normal,
                Some(Mask::ellipse(0.1, 0.1, 0.9, 0.9).with_feather(0.05)),
                W,
                H,
            )
        };
        assert_eq!(run(), run());
    }
    #[test]
    fn darken_and_lighten_pick_extremes() {
        let Some(g) = ctx() else { return };
        let bottom = Rgba::new(0.2, 0.6, 0.9, 1.0);
        let top = Rgba::new(0.8, 0.3, 0.5, 1.0);
        assert_pixel(g.composite_pixel(bottom, top, BlendMode::Darken), [0.2, 0.3, 0.5, 1.0]);
        assert_pixel(g.composite_pixel(bottom, top, BlendMode::Lighten), [0.8, 0.6, 0.9, 1.0]);
    }

    #[test]
    fn color_dodge_and_burn_match_formulas() {
        let Some(g) = ctx() else { return };
        let bottom = Rgba::new(0.4, 1.0, 0.0, 1.0);
        let top = Rgba::new(0.5, 0.5, 0.5, 1.0);
        let dodge = g.composite_pixel(bottom, top, BlendMode::ColorDodge);
        assert_pixel(
            dodge,
            [
                (0.4f32 / (1.0 - 0.5)).min(1.0),
                1.0,
                0.0, // b == 0 => 0
                1.0,
            ],
        );
        let burn = g.composite_pixel(bottom, top, BlendMode::ColorBurn);
        assert_pixel(
            burn,
            [
                1.0 - ((1.0f32 - 0.4) / 0.5).min(1.0),
                1.0, // b == 1 => 1
                0.0, // t > 0, b == 0 => 1 - min(1, 1/0.5) = 0
                1.0,
            ],
        );
    }

    #[test]
    fn hard_light_is_overlay_with_swapped_layers() {
        let Some(g) = ctx() else { return };
        let bottom = Rgba::new(0.3, 0.7, 0.5, 1.0);
        let top = Rgba::new(0.2, 0.8, 0.5, 1.0);
        let hl = g.composite_pixel(bottom, top, BlendMode::HardLight);
        let ov = g.composite_pixel(top, bottom, BlendMode::Overlay);
        assert_eq!(hl, ov);
    }

    #[test]
    fn soft_light_matches_w3c() {
        let Some(g) = ctx() else { return };
        let bottom = Rgba::new(0.2, 0.8, 0.5, 1.0);
        let top = Rgba::new(0.9, 0.1, 0.5, 1.0);
        let px = g.composite_pixel(bottom, top, BlendMode::SoftLight);
        // reference implementation of the same W3C formula
        fn soft(b: f32, t: f32) -> f32 {
            let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
            if t <= 0.5 {
                b - (1.0 - 2.0 * t) * b * (1.0 - b)
            } else {
                b + (2.0 * t - 1.0) * (d - b)
            }
        }
        assert_pixel(px, [soft(0.2, 0.9), soft(0.8, 0.1), soft(0.5, 0.5), 1.0]);
    }

    #[test]
    fn difference_and_exclusion_match_formulas() {
        let Some(g) = ctx() else { return };
        let bottom = Rgba::new(0.8, 0.3, 0.5, 1.0);
        let top = Rgba::new(0.3, 0.3, 0.9, 1.0);
        assert_pixel(g.composite_pixel(bottom, top, BlendMode::Difference), [0.5, 0.0, 0.4, 1.0]);
        assert_pixel(
            g.composite_pixel(bottom, top, BlendMode::Exclusion),
            [
                0.8 + 0.3 - 2.0 * 0.8 * 0.3,
                0.3 + 0.3 - 2.0 * 0.3 * 0.3,
                0.5 + 0.9 - 2.0 * 0.5 * 0.9,
                1.0,
            ],
        );
    }

    #[test]
    fn blend_mode_roundtrips_from_u32() {
        for (v, m) in [
            (4, BlendMode::Darken),
            (5, BlendMode::Lighten),
            (6, BlendMode::ColorDodge),
            (7, BlendMode::ColorBurn),
            (8, BlendMode::HardLight),
            (9, BlendMode::SoftLight),
            (10, BlendMode::Difference),
            (11, BlendMode::Exclusion),
        ] {
            assert_eq!(BlendMode::from_u32(v), m);
        }
    }
}
