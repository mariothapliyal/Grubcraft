//! Blades of grass near the camera, drawn on every preset but
//! Battery (`shaders/grass.wgsl`). The CPU only says which patches of ground are
//! near and in view; the vertex shader makes the blades.

use glam::{Mat4, Vec3};

use crate::{Hdr, Target, make_pipeline};
use wgpu::util::DeviceExt;

/// A patch's side, tiles.
const PATCH: f32 = 4.0;
/// Blades in a patch where all of them stand.
const BLADES: u32 = 2000;
/// The eye's distance all of them stand to, and none past (tiles).
const FULL: f32 = 24.0;
const REACH: f32 = 100.0;
/// Past this distance a blade is one triangle.
const PLAIN: f32 = 20.0;
/// Vertices of a blade nearer than that, and the triangles they make. The
/// GPU works each vertex out once, where three lone triangles took nine.
const NEAR_VERTICES: u32 = 5;
const NEAR_BLADE: [u16; 9] = [0, 1, 2, 2, 1, 3, 2, 3, 4];
/// The tallest a blade stands over the ground, for culling.
const TALL: f32 = 0.8;
/// The most patches drawn.
const MOST: usize = 2048;

/// A patch as the shader reads it: its corner, the vertices a blade has and
/// the share of its blades this preset draws.
type Patch = [f32; 4];

pub(crate) struct Grass {
    pipeline: wgpu::RenderPipeline,
    patches: wgpu::Buffer,
    /// The corners of a patch's near blades, in triangles.
    corners: wgpu::Buffer,
    /// Each patch's blades to draw, and whether they are near.
    counts: Vec<(u32, bool)>,
}

/// The share of the blades that may stand at `eye` tiles (the shader's).
fn share(eye: f32) -> f32 {
    (FULL / eye.max(1.0)).powf(1.6).min(1.0)
}

/// What goes behind the Ultra world shader.
pub(crate) fn source() -> String {
    format!(
        "\nconst PATCH_SIDE: f32 = {PATCH:?};\nconst BLADES_NEAR: f32 = {BLADES}.0;\nconst BLADE_FULL: f32 = {FULL:?};\nconst BLADE_REACH: f32 = {REACH:?};\n{}",
        crate::real::text("grass.wgsl", include_str!("shaders/grass.wgsl"))
    )
}

impl Grass {
    pub fn new(
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        shader: &wgpu::ShaderModule,
        hdr: Hdr,
    ) -> Grass {
        let corners: Vec<u16> = (0..BLADES as u16)
            .flat_map(|blade| NEAR_BLADE.map(|c| blade * NEAR_VERTICES as u16 + c))
            .collect();
        Grass {
            pipeline: make_pipeline(
                device,
                layout,
                shader,
                "grass",
                "vs_blade",
                Target::Color(hdr, "fs_blade"),
                wgpu::VertexBufferLayout {
                    array_stride: size_of::<Patch>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4],
                },
            ),
            patches: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("grass patches"),
                size: (MOST * size_of::<Patch>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            corners: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("grass blades"),
                contents: bytemuck::cast_slice(&corners),
                usage: wgpu::BufferUsages::INDEX,
            }),
            counts: Vec::new(),
        }
    }

    /// Pick this frame's patches: those within reach of `eye` that
    /// `view_proj` sees, on a map `tiles` a side and the land past its edge,
    /// with ground between the heights `low` and `high`, with `kept` percent
    /// of their blades.
    pub fn look(
        &mut self,
        queue: &wgpu::Queue,
        view_proj: Mat4,
        eye: Vec3,
        tiles: f32,
        (low, high): (f32, f32),
        kept: u8,
    ) {
        self.counts.clear();
        if kept == 0 {
            return;
        }
        // How far off the ground can be and still be within reach.
        let over = (eye.y - high).max(0.0);
        if over >= REACH {
            return;
        }
        let flat = (REACH * REACH - over * over).sqrt();
        let planes = crate::frustum_planes(view_proj);
        let cells = |c: f32| {
            let beyond = crate::beyond::reach(tiles as u32) as f32;
            let from = ((c - flat).max(-beyond) / PATCH).floor() as i32;
            let to = ((c + flat).min(tiles + beyond) / PATCH).ceil() as i32;
            from..to
        };
        let mut found: Vec<(f32, [f32; 2])> = Vec::new();
        for z in cells(eye.z) {
            for x in cells(eye.x) {
                let min = Vec3::new(x as f32 * PATCH, low, z as f32 * PATCH);
                let max = Vec3::new(min.x + PATCH, high + TALL, min.z + PATCH);
                let near = eye.distance(eye.clamp(min, max));
                if near < REACH && crate::aabb_visible(&planes, min, max) {
                    found.push((near, [min.x, min.z]));
                }
            }
        }
        // The nearest first: they hide what is behind, and stay if too many.
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.truncate(MOST);
        let kept = f32::from(kept) / 100.0;
        let patches: Vec<Patch> = found
            .iter()
            .map(|&(near, [x, z])| {
                let verts = if near < PLAIN { NEAR_VERTICES } else { 3 };
                let blades = (BLADES as f32 * share(near) * kept).ceil() as u32;
                self.counts.push((blades.min(BLADES), near < PLAIN));
                [x, z, verts as f32, kept]
            })
            .collect();
        if !patches.is_empty() {
            queue.write_buffer(&self.patches, 0, bytemuck::cast_slice(&patches));
        }
    }

    /// Draw them into the world pass, returning the draw calls and the
    /// triangles.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> (u32, u64) {
        if self.counts.is_empty() {
            return (0, 0);
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, self.patches.slice(..));
        pass.set_index_buffer(self.corners.slice(..), wgpu::IndexFormat::Uint16);
        let mut triangles = 0;
        for (i, &(blades, near)) in self.counts.iter().enumerate() {
            let patch = i as u32..i as u32 + 1;
            if near {
                pass.draw_indexed(0..blades * NEAR_BLADE.len() as u32, 0, patch);
            } else {
                pass.draw(0..blades * 3, patch);
            }
            triangles += u64::from(blades) * if near { NEAR_BLADE.len() as u64 / 3 } else { 1 };
        }
        (self.counts.len() as u32, triangles)
    }
}
