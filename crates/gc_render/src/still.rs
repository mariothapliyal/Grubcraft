//! What stands still (the settled dead, buildings and walls): each shape is
//! posed once, kept, and drawn instanced from there.
//!
//! A kept mesh is a model at a level of detail in one pose, in the model's
//! own space: where it stands, how it faces, tips and sinks come from the
//! figure's instance in the vertex shader (`vs_still` in world.wgsl), which
//! is the same `SoldierInstance` the skinned path reads, and the height of
//! the ground under it, worked out once a figure (`cs_still_ground`). The
//! meshes are made by the soldiers' posing pass and `cs_skin_still`, a few a
//! frame; a figure whose mesh is not made, or does not fit, is skinned as
//! usual. Who draws what is planned in `still_plan.rs`.

use crate::soldiers::{
    FEET_AS_POSED, INSTANCE_BYTES, Level, MAX_SOLDIER_INSTANCES, Parts, SoldierInstance, skin_group,
};
use crate::still_plan::{Cache, Key};

/// The most bytes of posed meshes kept: 24 a vertex, so two million
/// vertices, about a thousand soldier meshes at the two coarse levels.
pub const STILL_CACHE_BYTES: u64 = 48 << 20;
/// The same on the Battery preset.
pub const STILL_CACHE_BYTES_BATTERY: u64 = 16 << 20;
/// Meshes made in a frame, at most.
pub(crate) const MAKES_A_FRAME: usize = 8;
/// Bytes of a kept vertex: 12 of position, 12 of normal and tangent, in two
/// buffers, as the skinning pass writes them.
pub(crate) const KEPT_VERTEX_BYTES: u64 = 24;
/// Bytes of a figure's ground height.
pub(crate) const GROUND_BYTES: u64 = 4;
/// Bytes of one job (`Job` in world.wgsl).
const JOB_BYTES: u64 = 32;
/// Bytes of the bone palette of one mesh being made: a matrix of three rows
/// of four floats a bone, for more bones than any model has.
const PALETTE_BYTES: u64 = 64 * 48;

/// A family, and the threads of the skinning pass that pose figures of it: the
/// first, and one past the last.
pub(crate) type Turn = (u32, [u32; 2]);

/// Add `threads`, the next ones of the pass, which are `family`'s.
pub(crate) fn add_turn(turns: &mut Vec<Turn>, family: u32, threads: [u32; 2]) {
    match turns.last_mut() {
        Some((last, [_, to])) if *last == family => *to = threads[1],
        _ => turns.push((family, threads)),
    }
}

/// The kept meshes on the GPU, and what makes them: the posing pass over one
/// figure a mesh, then `cs_skin_still`.
pub(crate) struct StillGpu {
    pub cache: Cache,
    /// The kept positions, and normals and tangents, `held` vertices of each.
    positions: wgpu::Buffer,
    shading: wgpu::Buffer,
    held: u32,
    /// Buffers these have just outgrown, to copy from, and their vertices.
    outgrown: Option<(wgpu::Buffer, wgpu::Buffer, u32)>,
    /// The figures posed to make meshes, their jobs and their bones.
    instances: wgpu::Buffer,
    jobs: wgpu::Buffer,
    palette: wgpu::Buffer,
    /// The frame's instances, and the height of the ground under each.
    figures_drawn: wgpu::Buffer,
    grounds: wgpu::Buffer,
    /// What makes meshes, and what works out the grounds.
    groups: [wgpu::BindGroup; 2],
    /// This frame's figures and jobs.
    figures: Vec<SoldierInstance>,
    planned: Vec<[u32; 8]>,
    turns: Vec<Turn>,
}

impl StillGpu {
    /// Nothing kept yet, and at most `bytes` of it, for the models of `m`
    /// drawn as `drawn`, the frame's instances, says.
    pub fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        m: &Parts<'_>,
        drawn: &wgpu::Buffer,
        bytes: u64,
    ) -> StillGpu {
        let make = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let storage = wgpu::BufferUsages::STORAGE;
        let instances = make(
            "meshes to keep: figures",
            MAKES_A_FRAME as u64 * INSTANCE_BYTES,
            storage,
        );
        let jobs = make(
            "meshes to keep: jobs",
            16 + MAKES_A_FRAME as u64 * JOB_BYTES,
            storage,
        );
        let palette = make(
            "meshes to keep: bones",
            MAKES_A_FRAME as u64 * PALETTE_BYTES,
            storage,
        );
        let grounds = make(
            "ground under what stands still",
            MAX_SOLDIER_INSTANCES as u64 * GROUND_BYTES,
            storage | wgpu::BufferUsages::VERTEX,
        );
        let (positions, shading) = kept_buffers(device, 0);
        let groups = still_groups(
            device,
            layout,
            m,
            [(&instances, &positions), (drawn, &grounds)],
            [&jobs, &shading, &palette],
        );
        StillGpu {
            cache: Cache::new(bytes),
            positions,
            shading,
            held: 0,
            outgrown: None,
            instances,
            jobs,
            palette,
            figures_drawn: drawn.clone(),
            grounds,
            groups,
            figures: Vec::with_capacity(MAKES_A_FRAME),
            planned: Vec::with_capacity(MAKES_A_FRAME),
            turns: Vec::with_capacity(MAKES_A_FRAME),
        }
    }

    pub fn gpu_bytes(&self) -> u64 {
        self.positions.size()
            + self.shading.size()
            + self.instances.size()
            + self.jobs.size()
            + self.palette.size()
            + self.grounds.size()
    }

    /// A new frame: nothing made or drawn yet.
    pub fn begin(&mut self) {
        self.cache.begin();
        self.figures.clear();
        self.planned.clear();
        self.turns.clear();
    }

    /// Meshes this frame makes.
    pub fn made(&self) -> usize {
        self.planned.len()
    }

    /// The vertices they have.
    pub fn threads(&self) -> u32 {
        self.turns.last().map_or(0, |(_, [_, to])| *to)
    }

    /// Which of those are of which family.
    pub fn turns(&self) -> &[Turn] {
        &self.turns
    }

    /// Keep the mesh `key`, a figure at `level` of a model of `family` with
    /// `bones` and the fit at `fit`, made this frame: false when there is no room.
    pub fn make(&mut self, key: Key, (family, level): (u32, Level), bones: u32, fit: u32) -> bool {
        if self.planned.len() >= MAKES_A_FRAME || u64::from(bones) * 48 > PALETTE_BYTES {
            return false;
        }
        let Some(at) = self.cache.insert(key, level.len) else {
            return false;
        };
        let (k, from) = (self.planned.len() as u32, self.threads());
        self.figures.push(SoldierInstance {
            // The pose does not read the place: it carries where the mesh
            // goes.
            pos: [f32::from_bits(at), 0.0],
            facing: [0.0, 1.0],
            frames: key.frames,
            flags: [key.blend, 0, 0, 0],
            scale: 1.0,
            feet: FEET_AS_POSED,
            ..Default::default()
        });
        self.planned.push([
            k,
            level.first,
            level.len,
            from,
            (u64::from(k) * PALETTE_BYTES / 48) as u32,
            bones,
            fit,
            k,
        ]);
        add_turn(&mut self.turns, family, [from, from + level.len]);
        true
    }

    /// Once the frame's meshes are chosen: room for all that is kept, and
    /// this frame's jobs uploaded. True when the buffers were replaced, so that [`StillGpu::rebind`] is due.
    pub fn finish(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
        let need = self.cache.capacity();
        let grown = need > self.held;
        if grown {
            let (positions, shading) = kept_buffers(device, need);
            let old = (
                std::mem::replace(&mut self.positions, positions),
                std::mem::replace(&mut self.shading, shading),
                self.held,
            );
            self.outgrown = (self.held > 0).then_some(old);
            self.held = need;
        }
        if !self.planned.is_empty() {
            let made = self.planned.len() as u32;
            let header = [made, made, 0, 0];
            queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&self.figures));
            queue.write_buffer(&self.jobs, 0, bytemuck::bytes_of(&header));
            queue.write_buffer(&self.jobs, 16, bytemuck::cast_slice(&self.planned));
        }
        grown
    }

    /// The groups over the buffers there are now.
    pub fn rebind(
        &self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        m: &Parts<'_>,
    ) -> [wgpu::BindGroup; 2] {
        still_groups(
            device,
            layout,
            m,
            [
                (&self.instances, &self.positions),
                (&self.figures_drawn, &self.grounds),
            ],
            [&self.jobs, &self.shading, &self.palette],
        )
    }

    pub fn set_groups(&mut self, groups: [wgpu::BindGroup; 2]) {
        self.groups = groups;
    }

    /// Copy what was kept into the buffers that replaced it, before anything
    /// more is made.
    pub fn move_over(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let Some((positions, shading, held)) = self.outgrown.take() else {
            return;
        };
        let bytes = u64::from(held) * KEPT_VERTEX_BYTES / 2;
        encoder.copy_buffer_to_buffer(&positions, 0, &self.positions, 0, bytes);
        encoder.copy_buffer_to_buffer(&shading, 0, &self.shading, 0, bytes);
    }

    /// The group that makes meshes.
    pub fn group(&self) -> &wgpu::BindGroup {
        &self.groups[0]
    }

    /// The group that works out the ground under the frame's figures.
    pub fn ground_group(&self) -> &wgpu::BindGroup {
        &self.groups[1]
    }

    /// The height of the ground under each of the frame's instances.
    pub fn grounds(&self) -> wgpu::BufferSlice<'_> {
        self.grounds.slice(..)
    }

    /// The kept positions, and shading, of the mesh of `len` vertices at
    /// `at`.
    pub fn positions(&self, at: u32, len: u32) -> wgpu::BufferSlice<'_> {
        self.positions.slice(vertex_range(at, len))
    }

    pub fn shading(&self, at: u32, len: u32) -> wgpu::BufferSlice<'_> {
        self.shading.slice(vertex_range(at, len))
    }
}

/// What makes meshes and what works out grounds, in the layout of the
/// soldiers' skinning: each reads its own instances and writes its own
/// output (`ends`), over the same jobs, shading and bones.
fn still_groups(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    m: &Parts<'_>,
    ends: [(&wgpu::Buffer, &wgpu::Buffer); 2],
    [jobs, shading, palette]: [&wgpu::Buffer; 3],
) -> [wgpu::BindGroup; 2] {
    ends.map(|(figures, out)| skin_group(device, layout, m, [figures, jobs, out, shading, palette]))
}

/// The bytes of one of the kept buffers that the vertices at `at` take.
fn vertex_range(at: u32, len: u32) -> std::ops::Range<u64> {
    let each = KEPT_VERTEX_BYTES / 2;
    u64::from(at) * each..u64::from(at + len) * each
}

/// The two buffers kept meshes live in, for `vertices` of them (a few at
/// least: a binding may not be empty).
fn kept_buffers(device: &wgpu::Device, vertices: u32) -> (wgpu::Buffer, wgpu::Buffer) {
    let make = |label| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: u64::from(vertices.max(4)) * KEPT_VERTEX_BYTES / 2,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::VERTEX
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    };
    (make("kept positions"), make("kept normals"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_family_takes_one_turn_for_all_that_is_posed_of_it_together() {
        let mut turns = Vec::new();
        for (family, to) in [(3, 10), (3, 14), (5, 20), (3, 21)] {
            let from = turns.last().map_or(0, |&(_, [_, to]): &Turn| to);
            add_turn(&mut turns, family, [from, to]);
        }
        assert_eq!(turns, [(3, [0, 14]), (5, [14, 20]), (3, [20, 21])]);
    }
}
