//! How the men move from frame to frame, so that the frames gathered into one
//! picture (temporal.rs) follow them. The skinning pass writes two buffers of
//! positions by turns; after the world is drawn, the men on the screen are
//! drawn again over their own depth, each vertex saying how far it is from
//! where the last frame's buffer has it (`shaders/motion.wgsl`).
//!
//! The game sends its men afresh each frame, in any order, with nothing to
//! tell one from another: a man is taken for the nearest one of the last
//! frame of the same mesh and colours, within a step's reach.

use crate::soldiers::{MAX_SOLDIER_INSTANCES, SoldierInstance};

/// A man moves less than this in a frame (tiles).
const REACH: f32 = 0.3;
/// The side of the cells they are looked up by.
const CELL: f32 = 2.0 * REACH;
const HEADS: usize = 1 << 13;
const NONE: u32 = u32::MAX;

pub(crate) const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;

/// A man of a frame: what he is recognised by and where his vertices start.
#[derive(Clone, Copy, Debug)]
struct Man {
    pos: [f32; 2],
    color: [u8; 4],
    /// The first index of his mesh, which is no other level's.
    mesh: u32,
    origin: u32,
    /// The next in the same bucket.
    next: u32,
}

/// The men of a frame, by place.
#[derive(Default)]
struct Crowd {
    heads: Vec<u32>,
    men: Vec<Man>,
}

fn cell(v: f32) -> i32 {
    (v / CELL).floor() as i32
}

fn bucket(mesh: u32, x: i32, z: i32) -> usize {
    let h = mesh.wrapping_mul(0x9e37_79b1)
        ^ (x as u32).wrapping_mul(0x85eb_ca77)
        ^ (z as u32).wrapping_mul(0xc2b2_ae3d);
    (h ^ (h >> 15)) as usize % HEADS
}

impl Crowd {
    fn clear(&mut self) {
        self.heads.clear();
        self.heads.resize(HEADS, NONE);
        self.men.clear();
    }

    fn add(&mut self, s: &SoldierInstance, mesh: u32, origin: u32) {
        let head = &mut self.heads[bucket(mesh, cell(s.pos[0]), cell(s.pos[1]))];
        let next = std::mem::replace(head, self.men.len() as u32);
        self.men.push(Man {
            pos: s.pos,
            color: s.color,
            mesh,
            origin,
            next,
        });
    }

    /// Where the vertices start of the man `s` was.
    fn find(&self, s: &SoldierInstance, mesh: u32) -> Option<u32> {
        if self.men.is_empty() {
            return None;
        }
        // His own cell, and the ones past the edges he is near.
        let span = |v: f32| cell(v - REACH)..=cell(v + REACH);
        let mut best = (REACH * REACH, None);
        for x in span(s.pos[0]) {
            for z in span(s.pos[1]) {
                let mut at = self.heads[bucket(mesh, x, z)];
                while let Some(m) = self.men.get(at as usize) {
                    let (dx, dz) = (m.pos[0] - s.pos[0], m.pos[1] - s.pos[1]);
                    let far = dx * dx + dz * dz;
                    if m.mesh == mesh && m.color == s.color && far < best.0 {
                        best = (far, Some(m.origin));
                    }
                    at = m.next;
                }
            }
        }
        best.1
    }
}

pub(crate) struct Motion {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    origins: wgpu::Buffer,
    now: Crowd,
    was: Crowd,
    /// For each instance, where his vertices started.
    found: Vec<u32>,
    group: Option<wgpu::BindGroup>,
}

impl Motion {
    /// For a world whose depth is kept as `depth`.
    pub fn new(device: &wgpu::Device, depth: wgpu::TextureFormat) -> Self {
        let shader = crate::shader::module(
            device,
            wgpu::ShaderModuleDescriptor {
                label: Some("motion.wgsl"),
                source: wgpu::ShaderSource::Wgsl(
                    crate::real::text("motion.wgsl", include_str!("shaders/motion.wgsl")).into(),
                ),
            },
        );
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let storage = wgpu::BufferBindingType::Storage { read_only: true };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("motion"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, storage),
                entry(2, storage),
                entry(3, storage),
                entry(4, storage),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("motion"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("motion"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_motion"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                // A little toward the eye: what is drawn is his own depth.
                bias: wgpu::DepthBiasState {
                    constant: -4,
                    slope_scale: -1.0,
                    clamp: 0.0,
                },
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_motion"),
                compilation_options: Default::default(),
                targets: &[Some(FORMAT.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Motion {
            pipeline,
            layout,
            origins: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("last frame's skin origins"),
                size: (MAX_SOLDIER_INSTANCES * 4) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            now: Crowd::default(),
            was: Crowd::default(),
            found: Vec::new(),
            group: None,
        }
    }

    /// Start a frame of `count` instances; `known` when the last frame's
    /// positions are still there.
    pub fn begin(&mut self, count: usize, known: bool) {
        std::mem::swap(&mut self.now, &mut self.was);
        self.now.clear();
        if !known {
            self.was.clear();
        }
        self.found.clear();
        self.found.resize(count, NONE);
    }

    /// Instance `at` is `s`, drawn with the mesh that starts at index `mesh`,
    /// his own vertices from `origin`.
    pub fn note(&mut self, at: usize, s: &SoldierInstance, mesh: u32, origin: u32) {
        self.found[at] = self.was.find(s, mesh).unwrap_or(NONE);
        self.now.add(s, mesh, origin);
    }

    /// Upload what was found; the positions are in `now` and `was`, the
    /// frame's origins in `origins`, the views in `views`.
    pub fn finish(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        views: &wgpu::Buffer,
        [now, was, origins]: [&wgpu::Buffer; 3],
    ) {
        queue.write_buffer(&self.origins, 0, bytemuck::cast_slice(&self.found));
        let entries: Vec<_> = (0u32..)
            .zip([views, now, was, origins, &self.origins])
            .map(|(binding, b)| wgpu::BindGroupEntry {
                binding,
                resource: b.as_entire_binding(),
            })
            .collect();
        self.group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("motion"),
            layout: &self.layout,
            entries: &entries,
        }));
    }

    /// Get `pass` ready to draw the men; false with nothing to go by.
    pub fn bind(&self, pass: &mut wgpu::RenderPass<'_>) -> bool {
        let Some(group) = &self.group else {
            return false;
        };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn man(x: f32, z: f32) -> SoldierInstance {
        SoldierInstance {
            pos: [x, z],
            ..Default::default()
        }
    }

    #[test]
    fn a_man_is_found_where_he_was_a_step_ago() {
        let mut crowd = Crowd::default();
        crowd.clear();
        for i in 0..400 {
            crowd.add(&man((i % 20) as f32, (i / 20) as f32), 7, i);
        }
        for i in 0..400u32 {
            let s = man((i % 20) as f32 + 0.1, (i / 20) as f32 - 0.12);
            assert_eq!(crowd.find(&s, 7), Some(i));
            // One of another mesh is no other man's.
            assert_eq!(crowd.find(&s, 8), None);
        }
        assert_eq!(crowd.find(&man(0.5, 0.5), 7), None);
        let other = SoldierInstance {
            color: [1; 4],
            ..man(3.0, 3.0)
        };
        assert_eq!(crowd.find(&other, 7), None);
    }
}
