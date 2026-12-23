//! The 2D views' height look: floors filled by how high they lie, solids without one gray and the void black.
//!
//! Each pixel walks down from the viewer through surfaces facing away (ceilings) and toward it (floors)
//! until a floor has headroom. A roofed map starts under its roof, an open one at the top; where a
//! roofed map has no such floor, ground no higher than its entities stand on under the open sky shows.

use std::cell::Cell;

use mapcraft_geom::{DVec2, DVec3};

use crate::camera::FLAT_DEPTH;
use crate::scene::{MeshVertex, PlanVertex};
use crate::{COLOR_FORMAT, Camera, DEPTH_FORMAT, Globals, LineVertex, Renderer, SAMPLES, Target, View, vertex_layout};

/// The least headroom, in meters, over a floor someone could crouch on.
const HEADROOM: f64 = 0.8;
/// The least step, in meters, that gets an outline.
const STEP: f64 = 0.15;
/// How far, in meters, over open ground an entity still tells that the ground belongs to the map.
const REACH: f64 = 4.0;
/// The radius of an entity's dot, in meters while that is neither tiny nor huge on screen.
const DOT: f64 = 0.4;
/// How many floors without headroom a pixel looks past, such as a wall's top under a roof.
const LAYERS: usize = 4;
/// The same under the thickest roofs, such as a vault built of many slices.
const MOST_LAYERS: usize = 32;
/// Pixels across the picture of the whole map that finds its lowest and highest floors.
const SURVEY: u32 = 256;
/// The fewest meters the colors span, so a flat map's small steps do not span them all.
const LEAST_SPAN: f64 = 3.25;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Plan {
    toward: [f32; 4],
    range: [f32; 4],
    screen: [f32; 4],
}

pub(crate) struct Heights {
    layout: wgpu::BindGroupLayout,
    /// The (ceiling, floor) pipelines for plan vertices, then for model vertices.
    walk: [(wgpu::RenderPipeline, wgpu::RenderPipeline); 2],
    keep: wgpu::RenderPipeline,
    fill: wgpu::RenderPipeline,
    dots: wgpu::RenderPipeline,
}

/// A view's own textures for the height look.
pub(crate) struct PlanTarget {
    plan: wgpu::Buffer,
    ceilings: wgpu::TextureView,
    floors: wgpu::TextureView,
    kept: wgpu::Texture,
    kept_view: wgpu::TextureView,
    /// What each pass reads: the floors, the ceilings, both, and the topmost with the kept floors.
    reads: [wgpu::BindGroup; 4],
}

/// What the whole map shows from one side: whether a roof covers it, the highest ground under the open sky
/// of a roofed one, and its lowest and highest floors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Survey {
    pub(crate) scene: u64,
    rest: u64,
    roofed: bool,
    open: f64,
    low: f64,
    high: f64,
    /// Units between the point entities if they were spread evenly.
    spacing: f64,
    /// How many floors down the deepest one with headroom lies.
    layers: usize,
}

pub(crate) type Surveys = Cell<[Option<Survey>; 3]>;

impl Heights {
    /// `None`, with a warning, when the device refuses a pipeline.
    pub(crate) fn new(device: &wgpu::Device, globals: &wgpu::BindGroupLayout) -> Option<Self> {
        // wgpu panics on uncaptured errors.
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let made = Self::make(device, globals);
        let internal = pollster::block_on(internal.pop());
        match internal.or(pollster::block_on(validation.pop())) {
            None => Some(made),
            Some(e) => {
                log::warn!("2D views stay wireframe, the height shader was rejected: {e}");
                None
            }
        }
    }

    fn make(device: &wgpu::Device, globals: &wgpu::BindGroupLayout) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("height shaders"),
            source: wgpu::ShaderSource::Wgsl(include_str!("heights.wgsl").into()),
        });
        let read = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("heights"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                read(1),
                read(2),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("heights"),
            bind_group_layouts: &[Some(globals), Some(&layout)],
            immediate_size: 0,
        });
        // `depth` is the comparison a pass writes depth by; without one it draws color into the view.
        let pipeline = |vs: &str, fs: &str, buffers: &[Option<wgpu::VertexBufferLayout>], topology, depth: Option<wgpu::CompareFunction>| {
            let color =
                [Some(wgpu::ColorTargetState { format: COLOR_FORMAT, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &shader, entry_point: Some(vs), compilation_options: Default::default(), buffers },
                primitive: wgpu::PrimitiveState { topology, cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(depth.is_some()),
                    depth_compare: Some(depth.unwrap_or(wgpu::CompareFunction::Always)),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: if depth.is_some() { 1 } else { SAMPLES }, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: if depth.is_some() { &[] } else { &color },
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
        let triangles = wgpu::PrimitiveTopology::TriangleList;
        let walk = [std::mem::size_of::<PlanVertex>(), std::mem::size_of::<MeshVertex>()].map(|stride| {
            let buffers = [Some(vertex_layout(stride, &attrs))];
            let pass = |fs| pipeline("vs_surface", fs, &buffers, triangles, Some(wgpu::CompareFunction::Greater));
            (pass("fs_ceiling"), pass("fs_floor"))
        });
        let dot_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4];
        let dot = wgpu::VertexBufferLayout { step_mode: wgpu::VertexStepMode::Instance, ..vertex_layout(std::mem::size_of::<LineVertex>(), &dot_attrs) };
        Self {
            walk,
            keep: pipeline("vs_screen", "fs_keep", &[], triangles, Some(wgpu::CompareFunction::Greater)),
            fill: pipeline("vs_screen", "fs_fill", &[], triangles, None),
            dots: pipeline("vs_dot", "fs_dot", &[Some(dot)], wgpu::PrimitiveTopology::TriangleStrip, None),
            layout,
        }
    }

    pub(crate) fn target(&self, device: &wgpu::Device, size: [u32; 2]) -> PlanTarget {
        let texture = |label| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        };
        let kept = texture("kept floors");
        let [ceilings, floors, kept_view] = [&texture("ceilings"), &texture("floors"), &kept].map(|t| t.create_view(&Default::default()));
        let plan = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("plan"),
            size: std::mem::size_of::<Plan>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let reads = [(&floors, &floors), (&ceilings, &ceilings), (&ceilings, &floors), (&floors, &kept_view)].map(|(a, b)| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("heights"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: plan.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(a) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(b) },
                ],
            })
        });
        PlanTarget { plan, ceilings, floors, kept, kept_view, reads }
    }
}

/// A pass that only writes `depth`, from `clear` or over what it holds.
fn depth_pass<'e>(encoder: &'e mut wgpu::CommandEncoder, depth: &wgpu::TextureView, clear: Option<f32>) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("heights"),
        color_attachments: &[],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: depth,
            depth_ops: Some(wgpu::Operations { load: clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear), store: wgpu::StoreOp::Store }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}

/// Starts every pixel at the top with no floor kept.
fn begin_walk(encoder: &mut wgpu::CommandEncoder, t: &PlanTarget, roofed: bool) {
    depth_pass(encoder, &t.kept_view, Some(0.0));
    depth_pass(encoder, if roofed { &t.floors } else { &t.ceilings }, Some(1.0));
}

/// How high above the origin, toward the viewer, a 2D view's depth lies.
fn height(depth: f32) -> f64 {
    (f64::from(depth) - 0.5) / FLAT_DEPTH
}

impl Renderer {
    fn draw_surfaces(&self, pass: &mut wgpu::RenderPass<'_>, heights: &Heights, floor: bool, models: bool) {
        let [plan, model] = heights.walk.each_ref().map(|(ceilings, floors)| if floor { floors } else { ceilings });
        pass.set_pipeline(plan);
        for (b, n) in self.parts.iter().filter_map(|p| p.plan.as_ref()) {
            pass.set_vertex_buffer(0, b.slice(..));
            pass.draw(0..*n, 0..1);
        }
        pass.set_pipeline(model);
        for b in self.batches().filter(|b| models && !b.brush && !b.key.material.is_empty()) {
            pass.set_vertex_buffer(0, b.buffer.slice(..));
            pass.draw(0..b.count, 0..1);
        }
    }

    /// Steps each pixel down to its next floor, leaving the topmost one with headroom in `t.kept`, 0 where there is none.
    fn step_down(&self, encoder: &mut wgpu::CommandEncoder, heights: &Heights, globals: &wgpu::BindGroup, t: &PlanTarget, roofed: bool, models: bool) {
        if roofed {
            let mut pass = depth_pass(encoder, &t.ceilings, Some(0.0));
            pass.set_bind_group(0, globals, &[]);
            pass.set_bind_group(1, &t.reads[0], &[]);
            self.draw_surfaces(&mut pass, heights, false, models);
        }
        self.find_floors(encoder, heights, globals, t, models);
        let mut pass = depth_pass(encoder, &t.kept_view, None);
        pass.set_bind_group(0, globals, &[]);
        pass.set_bind_group(1, &t.reads[2], &[]);
        pass.set_pipeline(&heights.keep);
        pass.draw(0..3, 0..1);
    }

    /// Leaves the highest floor under each pixel's ceiling in `t.floors`.
    fn find_floors(&self, encoder: &mut wgpu::CommandEncoder, heights: &Heights, globals: &wgpu::BindGroup, t: &PlanTarget, models: bool) {
        let mut pass = depth_pass(encoder, &t.floors, Some(0.0));
        pass.set_bind_group(0, globals, &[]);
        pass.set_bind_group(1, &t.reads[1], &[]);
        self.draw_surfaces(&mut pass, heights, true, models);
    }

    fn write_plan(&self, t: &PlanTarget, camera: &Camera, size: [u32; 2], survey: &Survey) {
        let (_, _, toward) = camera.view.axes();
        let depth = |h: f64| (h * FLAT_DEPTH + 0.5) as f32;
        let meters = |m: f64| (m * self.units_per_meter * FLAT_DEPTH) as f32;
        // Dots shrink where they would cover the floors.
        let least = (camera.zoom * survey.spacing * 0.15).clamp(0.5, 1.5);
        let dot = (camera.zoom * DOT * self.units_per_meter).clamp(least, 6.0) as f32;
        let plan = Plan {
            toward: toward.as_vec3().extend(depth(survey.open).max(0.0)).to_array(),
            range: [depth(survey.low), depth(survey.high), meters(HEADROOM), (FLAT_DEPTH / camera.zoom.max(1e-9)) as f32],
            screen: [size[0] as f32, size[1] as f32, dot, meters(STEP)],
        };
        self.queue.write_buffer(&t.plan, 0, bytemuck::bytes_of(&plan));
    }

    /// Finds the floors `view` shows; `false` leaves the view a wireframe.
    pub(crate) fn plan_view(&self, encoder: &mut wgpu::CommandEncoder, target: &Target, camera: &Camera, survey: &Survey) -> bool {
        let Some(heights) = &self.heights_look else { return false };
        let t = target.plan.get_or_init(|| heights.target(&self.device, target.size));
        self.write_plan(t, camera, target.size, survey);
        begin_walk(encoder, t, survey.roofed);
        for _ in 0..if survey.roofed { survey.layers } else { 1 } {
            self.step_down(encoder, heights, &target.globals_bind, t, survey.roofed, true);
        }
        if survey.roofed {
            depth_pass(encoder, &t.ceilings, Some(1.0));
            self.find_floors(encoder, heights, &target.globals_bind, t, true);
        }
        true
    }

    pub(crate) fn draw_plan(&self, pass: &mut wgpu::RenderPass<'_>, target: &Target) {
        let (Some(heights), Some(t)) = (&self.heights_look, target.plan.get()) else { return };
        pass.set_bind_group(1, &t.reads[3], &[]);
        pass.set_pipeline(&heights.fill);
        pass.draw(0..3, 0..1);
    }

    /// Point entities as dots, and outlines of the brushes the fill leaves out, such as triggers.
    pub(crate) fn draw_plan_marks(&self, pass: &mut wgpu::RenderPass<'_>, target: &Target) {
        let (Some(heights), Some(t)) = (&self.heights_look, target.plan.get()) else { return };
        pass.set_pipeline(&self.overlay_pipeline);
        for (b, n) in self.parts.iter().filter_map(|p| p.marks.as_ref()) {
            pass.set_vertex_buffer(0, b.slice(..));
            pass.draw(0..*n, 0..1);
        }
        pass.set_bind_group(1, &t.reads[3], &[]);
        pass.set_pipeline(&heights.dots);
        for (b, n) in self.parts.iter().filter_map(|p| p.dots.as_ref()) {
            pass.set_vertex_buffer(0, b.slice(..));
            pass.draw(0..4, 0..*n);
        }
    }

    /// The whole map from `view`'s side, looked at again only after the scene changed and [`Self::settled`].
    pub(crate) fn survey(&self, heights: &Heights, view: View) -> Survey {
        let slot = match view {
            View::Perspective | View::Top => 0,
            View::Front => 1,
            View::Side => 2,
        };
        if let Some(s) = self.surveys.get()[slot].filter(|s| s.scene == self.scene_serial || (!self.settled && s.rest == self.rest_serial)) {
            return s;
        }
        // Only a look from above tells a roof from a hill or a building in front.
        let roofed = (slot != 0).then(|| self.survey(heights, View::Top).roofed);
        let span = LEAST_SPAN * self.units_per_meter;
        let blank = Survey {
            scene: self.scene_serial,
            rest: self.rest_serial,
            roofed: roofed.unwrap_or(false),
            open: f64::NEG_INFINITY,
            low: 0.0,
            high: span,
            spacing: span,
            layers: LAYERS,
        };
        let mut survey = self.look_over(heights, view, roofed, blank).unwrap_or(blank);
        let spare = ((span - (survey.high - survey.low)) / 2.0).max(0.0);
        (survey.low, survey.high) = (survey.low - spare, survey.high + spare);
        let mut all = self.surveys.get();
        all[slot] = Some(survey);
        self.surveys.set(all);
        survey
    }

    /// Fills `blank` in from pictures of the whole map; `roofed` says whether it has a roof when that is known.
    fn look_over(&self, heights: &Heights, view: View, roofed: Option<bool>, blank: Survey) -> Option<Survey> {
        let bounds = self.parts.iter().filter_map(|p| p.bounds).reduce(|a, b| a.union(&b))?;
        let (right, up, toward) = view.axes();
        let flat = |p: DVec3| DVec2::new(p.dot(right), p.dot(up));
        let (a, b) = (flat(bounds.min), flat(bounds.max));
        let mut camera = Camera::new(view);
        camera.center = (a + b) / 2.0;
        camera.zoom = f64::from(SURVEY) / (b - a).abs().max_element().max(1.0);
        let size = DVec2::splat(f64::from(SURVEY));
        let target = self.target([SURVEY, SURVEY]);
        self.queue.write_buffer(&target.globals, 0, bytemuck::bytes_of(&Globals::unlit(&camera, size, 0.0)));
        let t = target.plan.get_or_init(|| heights.target(&self.device, target.size));
        self.write_plan(t, &camera, target.size, &blank);
        let depths = |texture: &wgpu::Texture| -> Option<Vec<f32>> {
            Some(self.read_texels(texture, target.size)?.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect())
        };
        // The floors, and how many layers down the last of them turned up.
        let look = |roofed: bool| -> Option<(Vec<f32>, usize)> {
            let (mut kept, mut layers, mut found) = (Vec::new(), LAYERS, 0);
            for walked in (LAYERS..=MOST_LAYERS).step_by(LAYERS) {
                let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("survey") });
                if walked == LAYERS {
                    begin_walk(&mut encoder, t, roofed);
                }
                for _ in 0..if roofed { LAYERS } else { 1 } {
                    // A player's own model would roof the player over.
                    self.step_down(&mut encoder, heights, &target.globals_bind, t, roofed, false);
                }
                self.queue.submit([encoder.finish()]);
                kept = depths(&t.kept)?;
                let now = kept.iter().filter(|d| **d > 0.0).count();
                if now > found {
                    (found, layers) = (now, walked);
                }
                if !roofed || !depths(t.floors.texture())?.iter().zip(&kept).any(|(floor, kept)| *floor > 0.0 && *kept <= 0.0) {
                    break;
                }
            }
            Some((kept, layers))
        };
        let entities: u32 = self.parts.iter().filter_map(|p| p.dots.as_ref()).map(|(_, n)| n).sum();
        let extent = (b - a).abs();
        let mut survey = Survey { spacing: (extent.x * extent.y / f64::from(entities.max(1))).sqrt(), ..blank };
        let (mut floors, layers) = look(roofed.unwrap_or(false))?;
        survey.layers = layers;
        if roofed.is_none() {
            // Each entity over a surface, with whether that surface lies above it and how high.
            let over = |p: &DVec3| {
                let at = camera.project(*p, size)?;
                let inside = at.cmpge(DVec2::ZERO).all() && at.cmplt(size).all();
                let top = height(*floors.get(at.y as usize * SURVEY as usize + at.x as usize).filter(|d| inside && **d > 0.0)?);
                Some((p.dot(toward) - top, top))
            };
            let over: Vec<(f64, f64)> = self.parts.iter().flat_map(|p| &p.samples).filter_map(over).collect();
            let roofed = |above: f64| above < -HEADROOM / 2.0 * self.units_per_meter;
            survey.roofed = over.iter().filter(|(above, _)| roofed(*above)).count() * 2 > over.len();
            if survey.roofed {
                let mut open: Vec<f64> =
                    over.iter().filter(|(above, _)| !roofed(*above) && *above < REACH * self.units_per_meter).map(|(_, top)| *top).collect();
                open.sort_by(f64::total_cmp);
                // A stray entity on a roof says nothing.
                if open.len() * 50 > over.len().max(50) {
                    survey.open = open.get(open.len() * 9 / 10).map_or(survey.open, |top| top + 2.0 * HEADROOM * self.units_per_meter);
                }
                let limit = survey.open;
                let (kept, layers) = look(true)?;
                survey.layers = layers;
                floors = kept.into_iter().zip(floors).map(|(kept, top)| if kept > 0.0 || height(top) > limit { kept } else { top }).collect();
            }
        }
        let mut found: Vec<f32> = floors.into_iter().filter(|d| *d > 0.0).collect();
        found.sort_by(f32::total_cmp);
        // A hundredth at either end is left to the end colors, so one tower or pit does not flatten the rest.
        let share = found.len() / 100;
        (survey.low, survey.high) = (height(*found.get(share)?), height(*found.get(found.len().checked_sub(share + 1)?)?));
        Some(survey)
    }
}
