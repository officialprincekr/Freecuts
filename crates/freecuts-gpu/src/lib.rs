//! freecuts-gpu: headless wgpu compositor for FreeCuts.
//!
//! This is the GPU half of the preview/export compositor (#37): a headless
//! device (no window, software Vulkan works), a blend-mode fragment shader, and
//! an offscreen RGBA8 target that is read back for golden tests.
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
}

impl BlendMode {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => BlendMode::Multiply,
            2 => BlendMode::Screen,
            3 => BlendMode::Overlay,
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

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Params {
    bottom: [f32; 4],
    top: [f32; 4],
    mode: u32,
    _pad: [u32; 3],
}

const SHADER: &str = r#"
struct Params {
    bottom: vec4<f32>,
    top: vec4<f32>,
    mode: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
};
@group(0) @binding(0) var<uniform> p: Params;

struct VertexOutput {
    @builtin(position) pos: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> VertexOutput {
    // Fullscreen triangle.
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    var out: VertexOutput;
    out.pos = vec4<f32>(positions[i], 0.0, 1.0);
    return out;
}

@fragment
fn fs_main() -> @location(0) vec4<f32> {
    let b = p.bottom.rgb;
    let t = p.top.rgb;
    var out: vec3<f32>;
    switch p.mode {
        case 1u: { out = b * t; }
        case 2u: { out = 1.0 - (1.0 - b) * (1.0 - t); }
        case 3u: {
            out = select(2.0 * b * t, 1.0 - 2.0 * (1.0 - b) * (1.0 - t), b > vec3<f32>(0.5));
        }
        default: { out = t; }
    }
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

    /// Composites two solid layers with `mode` into a width x 1 RGBA8 target and
    /// reads the first pixel back as 8-bit RGBA.
    pub fn composite_pixel(&self, bottom: Rgba, top: Rgba, mode: BlendMode) -> [u8; 4] {
        let width = 64u32; // 64 * 4 bytes = 256 = aligned row pitch
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("composite target"),
            size: wgpu::Extent3d { width, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());

        let params = Params {
            bottom: [bottom.r, bottom.g, bottom.b, bottom.a],
            top: [top.r, top.g, top.b, top.a],
            mode: mode as u32,
            _pad: [0; 3],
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
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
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

        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: 256,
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
                    bytes_per_row: Some(256),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d { width, height: 1, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("device poll");
        let data = slice.get_mapped_range().expect("mapped range");
        let pixel = [data[0], data[1], data[2], data[3]];
        drop(data);
        readback.unmap();
        pixel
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

    fn assert_pixel(actual: [u8; 4], expected: [f32; 4]) {
        for i in 0..4 {
            let want = (expected[i].clamp(0.0, 1.0) * 255.0).round() as i32;
            let got = actual[i] as i32;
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
        // bottom 0.25 (< 0.5): 2*b*t ; bottom 0.75 (> 0.5): 1 - 2*(1-b)*(1-t)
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
}
