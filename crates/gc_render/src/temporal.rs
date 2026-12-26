//! Smooth edges and full resolution from many frames, for the realistic look:
//! the world is drawn with one sample a pixel, smaller than the screen
//! (`Spend::size`) and moved by a part of a pixel each frame, and
//! `shaders/temporal.wgsl` gathers the frames into one picture of the screen's
//! size. It takes the place of the multisampling, at under half of what a
//! frame costs with it.
//!
//! `GC_TEMPORAL=0` turns it off, to compare.

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, Mat4, Vec2, Vec3};

/// The smallest the world is drawn, as a share of the screen each way: the
/// gathered frames fill in more than one frame scaled up could.
pub(crate) const LEAST_SHARE: f32 = 0.4;
/// How much the gathered picture is sharpened (`Cinema::sharpen`).
pub(crate) const SHARPEN: f32 = 0.5;
/// How many places the picture is moved through before they come round again:
/// about eight for each pixel of the screen's.
const PLACES: u32 = 18;
/// A camera that goes further than this in a frame (tiles), or turns past this
/// cosine, has cut to another view: the past is no help.
const CUT_TILES: f32 = 8.0;
const CUT_TURN: f32 = 0.85;

pub(crate) fn wanted() -> bool {
    crate::real::on() && std::env::var("GC_TEMPORAL").map_or(true, |v| v != "0")
}

/// `Temporal` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniform {
    back: [[f32; 4]; 4],
    jitter: [f32; 4],
    size: [f32; 4],
    now: [[f32; 4]; 4],
    was: [[f32; 4]; 4],
}

/// The `i`th of a sequence spread evenly over 0 to 1 in base `b` (Halton).
fn spread(mut i: u32, b: u32) -> f32 {
    let (mut f, mut r) = (1.0, 0.0);
    while i > 0 {
        f /= b as f32;
        r += f * (i % b) as f32;
        i /= b;
    }
    r
}

/// How far frame `i`'s picture is moved, in its own pixels, -0.5 to 0.5.
fn place(i: u32) -> Vec2 {
    let i = i % PLACES + 1;
    Vec2::new(spread(i, 2), spread(i, 3)) - 0.5
}

/// What was seen last frame.
#[derive(Clone, Copy)]
struct Seen {
    view_proj: Mat4,
    eye: Vec3,
    map: u64,
}

/// The way `view_proj` looks.
fn forward(view_proj: Mat4) -> Vec3 {
    view_proj.row(3).truncate().normalize_or_zero()
}

pub(crate) struct Temporal {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform: wgpu::Buffer,
    /// How far the men moved, at the drawn world's size (motion.rs), and in
    /// the frame before, turn about.
    moved: Option<[wgpu::TextureView; 2]>,
    /// The last frame's is not there: they were just made.
    fresh: bool,
    /// The finished picture and the one before, turn about.
    images: [wgpu::TextureView; 2],
    /// Reads image `1 - i`, to draw image `i`.
    groups: Option<[wgpu::BindGroup; 2]>,
    size: (u32, u32),
    /// Which image holds the last frame.
    at: usize,
    frame: u32,
    seen: Option<Seen>,
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

fn images(device: &wgpu::Device, (width, height): (u32, u32)) -> [wgpu::TextureView; 2] {
    [0, 1].map(|_| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("gathered frames"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default())
    })
}

impl Temporal {
    pub fn new(device: &wgpu::Device, size: (u32, u32)) -> Self {
        let shader = crate::shader::module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("temporal.wgsl"),
                source: wgpu::ShaderSource::Wgsl(
                    crate::real::text("temporal.wgsl", include_str!("shaders/temporal.wgsl"))
                        .into(),
                ),
            },
        );
        let texture = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let color = wgpu::TextureSampleType::Float { filterable: true };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("temporal"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                texture(1, color),
                texture(2, wgpu::TextureSampleType::Depth),
                texture(3, color),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture(5, color),
                texture(6, color),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("temporal"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("temporal"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_temporal"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_temporal"),
                compilation_options: Default::default(),
                targets: &[Some(FORMAT.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Temporal {
            pipeline,
            layout,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("temporal"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            uniform: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("temporal"),
                size: size_of::<Uniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            moved: None,
            fresh: true,
            images: images(device, size),
            groups: None,
            size,
            at: 0,
            frame: 0,
            seen: None,
        }
    }

    /// Read the world from `drawn` and `depth` from now on, and finish it at
    /// `size`. The past outlives a change of the world's own size.
    pub fn read(
        &mut self,
        device: &wgpu::Device,
        drawn: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        size: (u32, u32),
    ) {
        let moved = [0, 1].map(|_| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("motion"),
                    size: drawn.texture().size(),
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: crate::motion::FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        });
        self.fresh = true;
        if size != self.size {
            self.size = size;
            self.images = images(device, size);
            self.seen = None;
        }
        let view = wgpu::BindingResource::TextureView;
        self.groups = Some([1, 0].map(|past| {
            let resources = [
                self.uniform.as_entire_binding(),
                view(drawn),
                view(depth),
                view(&self.images[past]),
                wgpu::BindingResource::Sampler(&self.sampler),
                view(&moved[1 - past]),
                view(&moved[past]),
            ];
            let entries: Vec<_> = (0u32..)
                .zip(resources)
                .map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("temporal"),
                layout: &self.layout,
                entries: &entries,
            })
        }));
        self.moved = Some(moved);
    }

    /// The uniform, which holds the frame's views.
    pub fn views(&self) -> &wgpu::Buffer {
        &self.uniform
    }

    /// A pass that draws how far things moved, over the world's `depth`.
    pub fn motion_pass<'e>(
        &self,
        encoder: &'e mut wgpu::CommandEncoder,
        depth: &wgpu::TextureView,
        timer: Option<&mut crate::timing::GpuTimer>,
    ) -> Option<wgpu::RenderPass<'e>> {
        let still = wgpu::Color {
            r: 9.0,
            g: 9.0,
            b: 0.0,
            a: 0.0,
        };
        Some(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("motion"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.moved.as_ref()?[self.at],
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(still),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: None,
                stencil_ops: None,
            }),
            timestamp_writes: timer.and_then(|t| t.render_pass("motion")),
            occlusion_query_set: None,
            multiview_mask: None,
        }))
    }

    /// The finished pictures; [`Temporal::now`] says which is the latest.
    pub fn images(&self) -> &[wgpu::TextureView; 2] {
        &self.images
    }

    pub fn now(&self) -> usize {
        self.at
    }

    pub fn bytes(&self) -> u64 {
        u64::from(self.size.0) * u64::from(self.size.1) * 16
    }

    /// Start a frame seen through `view_proj` from `eye`, the world drawn at
    /// `drawn`'s size; `map` changes with the map. Returns the matrix to draw
    /// it with, and a number from 0 to 1 for noise that changes every frame.
    pub fn begin(
        &mut self,
        queue: &wgpu::Queue,
        view_proj: Mat4,
        eye: Vec3,
        map: u64,
        drawn: (u32, u32),
    ) -> (Mat4, f32) {
        self.frame = self.frame.wrapping_add(1);
        self.at = 1 - self.at;
        let size = Vec2::new(drawn.0 as f32, drawn.1 as f32);
        let moved = place(self.frame) / size;
        let past = self.seen.filter(|s| {
            s.map == map
                && s.eye.distance(eye) < CUT_TILES
                && forward(s.view_proj).dot(forward(view_proj)) > CUT_TURN
        });
        let back = past.map_or(Mat4::IDENTITY, |s| {
            (s.view_proj.as_dmat4() * DMat4::inverse(&view_proj.as_dmat4())).as_mat4()
        });
        let uniform = Uniform {
            back: back.to_cols_array_2d(),
            jitter: [
                moved.x,
                moved.y,
                match (past, std::mem::take(&mut self.fresh)) {
                    (None, _) => 1.0,
                    (_, true) => -1.0,
                    _ => 0.0,
                },
                size.y / self.size.1 as f32,
            ],
            size: [size.x, size.y, self.size.0 as f32, self.size.1 as f32],
            now: shifted(view_proj, moved).to_cols_array_2d(),
            was: shifted(past.map_or(view_proj, |s| s.view_proj), moved).to_cols_array_2d(),
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        self.seen = Some(Seen {
            view_proj,
            eye,
            map,
        });
        (
            shifted(view_proj, moved),
            (self.frame % 1024) as f32 * 0.618_034 % 1.0,
        )
    }

    /// Gather the drawn frame into the finished picture.
    pub fn gather(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        timer: Option<&mut crate::timing::GpuTimer>,
    ) {
        let Some(groups) = &self.groups else { return };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("temporal"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.images[self.at],
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: timer.and_then(|t| t.render_pass("temporal")),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &groups[self.at], &[]);
        pass.draw(0..3, 0..1);
    }
}

/// `view_proj` with its picture moved by `by` (a share of it, right and down).
fn shifted(view_proj: Mat4, by: Vec2) -> Mat4 {
    Mat4::from_translation(Vec3::new(by.x * 2.0, by.y * -2.0, 0.0)) * view_proj
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};

    #[test]
    fn the_places_fill_the_pixel_evenly() {
        let all: Vec<Vec2> = (0..PLACES).map(place).collect();
        assert!(all.iter().all(|p| p.abs().max_element() <= 0.5));
        let mean = all.iter().sum::<Vec2>() / PLACES as f32;
        assert!(mean.length() < 0.06, "{mean}");
        for (i, a) in all.iter().enumerate() {
            assert!(all[..i].iter().all(|b| a.distance(*b) > 0.05));
        }
    }

    #[test]
    fn a_shifted_view_moves_everything_alike() {
        let view = perspective(0.8, 1.6, 0.5, 300.0)
            * look_at_mat4(Vec3::new(3.0, 9.0, 4.0), Vec3::ZERO, Vec3::Y);
        let by = Vec2::new(0.01, 0.02);
        let moved = shifted(view, by);
        for p in [Vec3::ZERO, Vec3::new(2.0, 1.0, -7.0)] {
            let (a, b) = (view.project_point3(p), moved.project_point3(p));
            assert!((b.x - a.x - 0.02).abs() < 1e-5 && (b.y - a.y + 0.04).abs() < 1e-5);
            assert!((b.z - a.z).abs() < 1e-5);
        }
    }

    #[test]
    fn the_way_a_view_looks_is_read_from_its_matrix() {
        let (eye, at) = (Vec3::new(3.0, 9.0, 4.0), Vec3::new(5.0, 0.0, -2.0));
        let view = perspective(0.8, 1.6, 0.5, 300.0) * look_at_mat4(eye, at, Vec3::Y);
        assert!(forward(view).distance((at - eye).normalize()) < 1e-5);
    }
}
