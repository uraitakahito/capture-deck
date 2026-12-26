//! 光の粒を、egui の枠の中に GPU で描く（ブラウザの時だけ）。
//!
//! eframe の描き手（wgpu。ブラウザに WebGPU が在ればそれ、無ければ WebGL2）に、粒の pipeline を 1 つ置く。
//! 粒の並びは、描くたびに送り直す（空間は、回るので毎回替わる）。
//! 1 枚の絵の中で、粒の枠は 1 つだけ使う（並びと枠の大きさを、1 つの buffer に書くため）。2 つ置くと、誤りにはならず、
//! 後に置いた枠の並びが両方の枠に描かれる。今は、卓か空間のどちらかだけが粒を置く。
use eframe::egui_wgpu::{self, wgpu};

use super::{SHADER, Spark};

/// eframe の描き手に、粒の描き手を置く（起こす時に 1 度）。
pub fn install(state: &egui_wgpu::RenderState) {
    let held = Held::new(&state.device, state.target_format);
    state.renderer.write().callback_resources.insert(held);
}

/// GPU に置いた物。
struct Held {
    pipeline: wgpu::RenderPipeline,
    /// 枠の大きさ（shader の `Frame`）。
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    /// 粒の並びと、置ける数。
    rows: Option<(wgpu::Buffer, usize)>,
    /// 今の絵で描く粒の数。
    count: u32,
}

impl Held {
    fn new(device: &wgpu::Device, target: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("光の粒"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("光の粒の枠"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("光の粒の枠"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("光の粒の枠"),
            layout: &frame,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("光の粒"),
            bind_group_layouts: &[Some(&frame)],
            immediate_size: 0,
        });
        // 写す先に足して重ねる。写す先の alpha は変えない。
        let add = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let attributes = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("光の粒"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("spark_vs"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Spark>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("spark_fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target,
                    blend: Some(add),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            uniform,
            bind,
            rows: None,
            count: 0,
        }
    }

    /// 粒の並びと枠の大きさを、GPU に送る。
    fn place(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &Frame) {
        let size = [frame.size[0].max(1.0), frame.size[1].max(1.0), 0.0, 0.0];
        queue.write_buffer(&self.uniform, 0, bytemuck::cast_slice(&size));
        let needed = frame.sparks.len();
        if !self.rows.as_ref().is_some_and(|(_, room)| *room >= needed) {
            // 足りなければ、余りを持たせて作り直す。
            let room = needed.next_power_of_two().max(256);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("光の粒の並び"),
                size: (room * size_of::<Spark>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.rows = Some((buffer, room));
        }
        if let Some((buffer, _)) = &self.rows {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(&frame.sparks));
        }
        self.count = u32::try_from(needed).unwrap_or(u32::MAX);
    }
}

/// 粒の枠 1 つ。
pub struct Frame {
    /// 枠の大きさ（画面の点の数）。
    pub size: [f32; 2],
    pub sparks: Vec<Spark>,
}

impl egui_wgpu::CallbackTrait for Frame {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(held) = resources.get_mut::<Held>() {
            held.place(device, queue, self);
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        let Some(held) = resources.get::<Held>() else {
            return;
        };
        let Some((buffer, _)) = &held.rows else {
            return;
        };
        if held.count == 0 {
            return;
        }
        pass.set_pipeline(&held.pipeline);
        pass.set_bind_group(0, &held.bind, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(0..4, 0..held.count);
    }
}
