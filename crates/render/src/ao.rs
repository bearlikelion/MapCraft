//! Flat mode's ambient occlusion: darkens corners and creases from the depth of the solid faces drawn so far.

use mapcraft_geom::DVec2;

use crate::camera::FAR;
use crate::{COLOR_FORMAT, Camera, SAMPLES, Target, depth_texture};

/// How far, in meters, a surface shades what lies around it.
const RADIUS: f64 = 1.5;
/// The most of the view's height the radius spans, which keeps faces right at the camera cheap.
const WIDEST: f64 = 0.15;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    lens: [f32; 4],
    reach: [f32; 4],
}

pub(crate) struct Ao {
    occlude: wgpu::RenderPipeline,
    darken: wgpu::RenderPipeline,
}

/// A view's own texture for the occlusion.
pub(crate) struct AoTarget {
    params: wgpu::Buffer,
    occluded: wgpu::TextureView,
    occlude: wgpu::BindGroup,
    darken: wgpu::BindGroup,
}

impl Ao {
    /// `None`, with a warning, when the device refuses a pipeline or reading a view's depth.
    pub(crate) fn new(device: &wgpu::Device) -> Option<Self> {
        // wgpu panics on uncaptured errors.
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let made = Self::make(device);
        made.target(device, &depth_texture(device, [4, 4], true), [4, 4]);
        let internal = pollster::block_on(internal.pop());
        match internal.or(pollster::block_on(validation.pop())) {
            None => Some(made),
            Some(e) => {
                log::warn!("Flat mode has no ambient occlusion, its shader was rejected: {e}");
                None
            }
        }
    }

    fn make(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ambient occlusion shaders"),
            source: wgpu::ShaderSource::Wgsl(include_str!("ao.wgsl").into()),
        });
        let pipeline = |fs: &str, format, blend, count| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: None,
                vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_screen"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState { count, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::COLOR })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let multiply = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Dst, dst_factor: wgpu::BlendFactor::Zero, operation: wgpu::BlendOperation::Add };
        Self {
            occlude: pipeline("fs_occlude", FORMAT, None, 1),
            darken: pipeline("fs_darken", COLOR_FORMAT, Some(wgpu::BlendState { color: multiply, alpha: multiply }), SAMPLES),
        }
    }

    fn target(&self, device: &wgpu::Device, depth: &wgpu::TextureView, size: [u32; 2]) -> AoTarget {
        let occluded = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("ambient occlusion"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ambient occlusion"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let entries = [
            wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&occluded) },
        ];
        let bind = |pipeline: &wgpu::RenderPipeline, entries: &[wgpu::BindGroupEntry]| {
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("ambient occlusion"), layout: &pipeline.get_bind_group_layout(0), entries })
        };
        let (occlude, darken) = (bind(&self.occlude, &entries[..2]), bind(&self.darken, &entries));
        AoTarget { params, occluded, occlude, darken }
    }

    /// Darkens the colors `target` holds by the depth it holds, both kept by the pass before.
    pub(crate) fn darken(&self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, target: &Target, camera: &Camera, scale: f64) {
        let t = target.ao.get_or_init(|| self.target(device, &target.depth, target.size));
        let size = DVec2::new(f64::from(target.size[0]), f64::from(target.size[1]));
        let tall = (camera.fov_y.to_radians() / 2.0).tan();
        let radius = RADIUS * scale;
        let params = Params {
            lens: [tall * size.x / size.y, tall, (FAR - 1.0) / FAR, 1.0 / FAR].map(|v| v as f32),
            reach: [radius, radius * size.y / (2.0 * tall), WIDEST * size.y, 0.0].map(|v| v as f32),
        };
        queue.write_buffer(&t.params, 0, bytemuck::bytes_of(&params));
        for (view, load, pipeline, bind) in
            [(&t.occluded, wgpu::LoadOp::Clear(wgpu::Color::WHITE), &self.occlude, &t.occlude), (&target.msaa, wgpu::LoadOp::Load, &self.darken, &t.darken)]
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ambient occlusion"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
