//! What stands still (the settled dead, buildings and walls): each shape is
//! posed once, kept, and drawn instanced from there.
//!
//! A kept mesh is a model at a level of detail in one pose, in the model's
//! own space: where it stands, how it faces, tips and sinks come from the
//! figure's instance in the vertex shader (`vs_still` in world.wgsl), which
//! is the same `SoldierInstance` the skinned path reads. The meshes are made
//! by the soldiers' posing pass and `cs_skin_still`, a few a frame; a figure
//! whose mesh is not made, or does not fit, is skinned as usual.

use std::collections::HashMap;

use crate::soldiers::{FEET_AS_POSED, INSTANCE_BYTES, Level, Parts, SoldierInstance, skin_group};

/// The most bytes of posed meshes kept: 24 a vertex, so two million
/// vertices, about a thousand soldier meshes at the two coarse levels.
pub const STILL_CACHE_BYTES: u64 = 48 << 20;
/// The same on the Battery preset.
pub const STILL_CACHE_BYTES_BATTERY: u64 = 16 << 20;
/// Vertices drawn from kept meshes in a frame, all figures together. Past it
/// the figures give way as `budget::fit` orders them: coarser first, then
/// left out. It is apart from the skinning budget, so what stands still
/// takes no room from what moves.
pub const STILL_DRAWN_VERTICES: usize = 4 << 20;
/// Meshes made in a frame, at most.
pub(crate) const MAKES_A_FRAME: usize = 8;
/// Bytes of a kept vertex: 12 of position, 12 of normal and tangent, in two
/// buffers, as the skinning pass writes them.
pub(crate) const KEPT_VERTEX_BYTES: u64 = 24;
/// Frames the figures that stand still must stay as they are before they are
/// drawn into the kept shadow map: while one is added or taken away every
/// few frames, they are drawn with what moves instead, and the kept map of
/// land and scenery is left alone.
pub(crate) const QUIET_FRAMES: u32 = 30;

/// Bytes of one job (`Job` in world.wgsl).
const JOB_BYTES: u64 = 32;
/// Bytes of the bone palette of one mesh being made: a matrix of three rows
/// of four floats a bone, for more bones than any model has.
const PALETTE_BYTES: u64 = 64 * 48;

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
    group: wgpu::BindGroup,
    /// This frame's figures and jobs.
    figures: Vec<SoldierInstance>,
    planned: Vec<[u32; 8]>,
    threads: u32,
}

impl StillGpu {
    /// Nothing kept yet, and at most `bytes` of it, for the models of `m`.
    pub fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        m: &Parts<'_>,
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
        let (positions, shading) = kept_buffers(device, 0);
        let group = skin_group(
            device,
            layout,
            m,
            [&instances, &jobs, &positions, &shading, &palette],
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
            group,
            figures: Vec::with_capacity(MAKES_A_FRAME),
            planned: Vec::with_capacity(MAKES_A_FRAME),
            threads: 0,
        }
    }

    pub fn gpu_bytes(&self) -> u64 {
        self.positions.size()
            + self.shading.size()
            + self.instances.size()
            + self.jobs.size()
            + self.palette.size()
    }

    /// A new frame: nothing made or drawn yet.
    pub fn begin(&mut self) {
        self.cache.begin();
        self.figures.clear();
        self.planned.clear();
        self.threads = 0;
    }

    /// Meshes this frame makes, and the vertices they have.
    pub fn made(&self) -> usize {
        self.planned.len()
    }

    pub fn threads(&self) -> u32 {
        self.threads
    }

    /// Keep the mesh `key`, a figure at `level` of a model with `bones` and
    /// the fit at `fit`, made this frame: false when there is no room.
    pub fn make(&mut self, key: Key, level: Level, bones: u32, fit: u32) -> bool {
        if self.planned.len() >= MAKES_A_FRAME || u64::from(bones) * 48 > PALETTE_BYTES {
            return false;
        }
        let Some(at) = self.cache.insert(key, level.len) else {
            return false;
        };
        let k = self.planned.len() as u32;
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
            self.threads,
            (u64::from(k) * PALETTE_BYTES / 48) as u32,
            bones,
            fit,
            k,
        ]);
        self.threads += level.len;
        true
    }

    /// Once the frame's meshes are chosen: room for all that is kept, and
    /// this frame's jobs uploaded (`split` as `Jobs::count.z`). True when the
    /// buffers were replaced, so that [`StillGpu::rebind`] is due.
    pub fn finish(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, split: u32) -> bool {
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
            let header = [
                self.planned.len() as u32,
                self.threads,
                split,
                self.planned.len() as u32,
            ];
            queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&self.figures));
            queue.write_buffer(&self.jobs, 0, bytemuck::bytes_of(&header));
            queue.write_buffer(&self.jobs, 16, bytemuck::cast_slice(&self.planned));
        }
        grown
    }

    /// The group that makes meshes, over the buffers there are now.
    pub fn rebind(
        &self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        m: &Parts<'_>,
    ) -> wgpu::BindGroup {
        skin_group(
            device,
            layout,
            m,
            [
                &self.instances,
                &self.jobs,
                &self.positions,
                &self.shading,
                &self.palette,
            ],
        )
    }

    pub fn set_group(&mut self, group: wgpu::BindGroup) {
        self.group = group;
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

    pub fn group(&self) -> &wgpu::BindGroup {
        &self.group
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

/// Which kept mesh a figure draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Key {
    pub model: u16,
    pub lod: u8,
    /// The pose: two frame rows and the blend between them, as the instance
    /// holds it.
    pub frames: [u16; 2],
    pub blend: u8,
}

impl Key {
    /// The mesh `s`, a `model` at level `lod`, would draw, or none when its
    /// pose depends on more than the key says: a layer on top, a turned
    /// head, or feet that bend to the ground (`fitted`: the model has a
    /// skeleton).
    pub fn of(model: u16, lod: usize, fitted: bool, s: &SoldierInstance) -> Option<Key> {
        let still = s.look_weight == 0
            && s.layers.iter().all(|l| l.weight == 0)
            && (!fitted || s.feet == FEET_AS_POSED);
        still.then(|| Key {
            model,
            lod: lod as u8,
            frames: s.frames,
            // Between a frame and itself there is one pose.
            blend: if s.frames[0] == s.frames[1] {
                0
            } else {
                s.flags[0]
            },
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    start: u32,
    len: u32,
    /// The last frame it was drawn in.
    used: u64,
}

/// Which meshes are kept and where, in vertices: the bookkeeping, no GPU.
/// The least recently drawn give way first, never one this frame draws.
#[derive(Debug, Default)]
pub(crate) struct Cache {
    /// Vertices the buffers hold now, and the most they may.
    capacity: u32,
    max: u32,
    /// Free runs as (start, length), by start, none touching the next.
    free: Vec<(u32, u32)>,
    entries: HashMap<Key, Entry>,
    frame: u64,
}

/// Vertices the buffers start with, once anything is kept.
const START_VERTICES: u32 = 64 << 10;

impl Cache {
    /// An empty cache of at most `bytes`.
    pub fn new(bytes: u64) -> Cache {
        Cache {
            max: (bytes / KEPT_VERTEX_BYTES).min(u64::from(u32::MAX / 2)) as u32,
            ..Default::default()
        }
    }

    /// The vertices the buffers must hold for what is kept.
    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Vertices kept now.
    pub fn used(&self) -> u32 {
        self.entries.values().map(|e| e.len).sum()
    }

    /// A new frame begins: nothing is drawn by it yet.
    pub fn begin(&mut self) {
        self.frame += 1;
    }

    /// Where `key`'s vertices start, if it is kept; this frame draws it.
    pub fn get(&mut self, key: Key) -> Option<u32> {
        let frame = self.frame;
        self.entries.get_mut(&key).map(|e| {
            e.used = frame;
            e.start
        })
    }

    /// Make room for `key`, a mesh of `len` vertices that is not kept, and
    /// say where it goes; this frame draws it. None when it does not fit
    /// beside what this frame already draws.
    pub fn insert(&mut self, key: Key, len: u32) -> Option<u32> {
        if len == 0 || len > self.max {
            return None;
        }
        let start = loop {
            if let Some(start) = self.take(len) {
                break start;
            }
            if self.capacity < self.max {
                let to = (self.capacity.max(START_VERTICES / 2))
                    .saturating_mul(2)
                    .max(self.capacity.saturating_add(len))
                    .min(self.max);
                self.give(self.capacity, to - self.capacity);
                self.capacity = to;
                continue;
            }
            let frame = self.frame;
            let oldest = (self.entries.iter())
                .filter(|(_, e)| e.used < frame)
                .min_by_key(|(_, e)| (e.used, e.start))
                .map(|(&k, _)| k)?;
            let e = self.entries.remove(&oldest)?;
            self.give(e.start, e.len);
        };
        let used = self.frame;
        self.entries.insert(key, Entry { start, len, used });
        Some(start)
    }

    /// Forget everything kept.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.free.clear();
        if self.capacity > 0 {
            self.free.push((0, self.capacity));
        }
    }

    /// The first free run of at least `len`, taken from its front.
    fn take(&mut self, len: u32) -> Option<u32> {
        let k = self.free.iter().position(|&(_, n)| n >= len)?;
        let (start, n) = self.free[k];
        if n == len {
            self.free.remove(k);
        } else {
            self.free[k] = (start + len, n - len);
        }
        Some(start)
    }

    /// Give a run back, joined to its free neighbours.
    fn give(&mut self, start: u32, len: u32) {
        let k = self.free.partition_point(|&(s, _)| s < start);
        self.free.insert(k, (start, len));
        if k + 1 < self.free.len() && start + len == self.free[k + 1].0 {
            self.free[k].1 += self.free.remove(k + 1).1;
        }
        if k > 0 && self.free[k - 1].0 + self.free[k - 1].1 == self.free[k].0 {
            self.free[k - 1].1 += self.free.remove(k).1;
        }
    }
}

/// What [`sort_run`] works in, reused from run to run.
#[derive(Default)]
pub(crate) struct Sorted {
    /// Each mesh of the run as (key, where its vertices start, figures), in
    /// the order its figures now lie.
    pub groups: Vec<(Key, u32, u32)>,
    marks: Vec<(Key, u32, u32)>,
    back: Vec<SoldierInstance>,
}

/// Order `run`, figures of `model` at level `lod` that stand still, for
/// drawing: those with a kept mesh in front, figures of one mesh together
/// (`into.groups` says which), and the rest, to be skinned, behind in the
/// order they came. Returns how many figures are in front.
pub(crate) fn sort_run(
    run: &mut [SoldierInstance],
    model: u16,
    lod: usize,
    fitted: bool,
    cache: &mut Cache,
    into: &mut Sorted,
) -> usize {
    let Sorted {
        groups,
        marks,
        back,
    } = into;
    groups.clear();
    marks.clear();
    back.clear();
    back.extend_from_slice(run);
    for (i, s) in back.iter().enumerate() {
        if let Some(key) = Key::of(model, lod, fitted, s)
            && let Some(start) = cache.get(key)
        {
            marks.push((key, start, i as u32));
        }
    }
    marks.sort_unstable_by_key(|&(key, _, i)| (key, i));
    let hits = marks.len();
    for (at, &(key, start, i)) in marks.iter().enumerate() {
        run[at] = back[i as usize];
        match groups.last_mut() {
            Some(g) if g.0 == key => g.2 += 1,
            _ => groups.push((key, start, 1)),
        }
    }
    // The others close up behind, as they came.
    marks.sort_unstable_by_key(|&(_, _, i)| i);
    let mut skip = marks.iter().map(|m| m.2 as usize).peekable();
    let mut at = hits;
    for (i, s) in back.iter().enumerate() {
        if skip.peek() == Some(&i) {
            skip.next();
        } else {
            run[at] = *s;
            at += 1;
        }
    }
    hits
}

/// A number for a caster that stands still: its mesh and everything of its
/// instance that moves its shadow.
pub(crate) fn caster(key: Key, s: &SoldierInstance) -> u64 {
    let mix = |h: u64, v: u32| {
        (h ^ u64::from(v))
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .rotate_left(29)
    };
    let mut h = mix(1, u32::from(key.model) | u32::from(key.lod) << 16);
    h = mix(h, u32::from(key.frames[0]) | u32::from(key.frames[1]) << 16);
    // (The blend, the tip and the way it falls; not the highlight.)
    h = mix(
        h,
        u32::from_le_bytes([key.blend, 0, s.flags[2], s.flags[3]]),
    );
    for v in [
        s.pos[0],
        s.pos[1],
        s.facing[0],
        s.facing[1],
        s.lift,
        s.scale,
    ] {
        h = mix(h, v.to_bits());
    }
    h
}

/// The version of the set of casters that stand still, for the kept shadow
/// map's key.
#[derive(Debug, Default)]
pub(crate) struct Casters {
    seen: (u64, usize),
    version: u64,
    quiet: u32,
}

impl Casters {
    /// This frame draws `count` still casters whose [`caster`] numbers add up
    /// to `sum`. Returns their version when they belong in the kept map (they
    /// have held for [`QUIET_FRAMES`]), else 0: there are none, or they are
    /// drawn with what moves.
    pub fn note(&mut self, sum: u64, count: usize) -> u64 {
        if self.seen == (sum, count) {
            self.quiet = self.quiet.saturating_add(1);
        } else {
            self.seen = (sum, count);
            self.version += 1;
            self.quiet = 0;
        }
        if count > 0 && self.quiet >= QUIET_FRAMES {
            self.version
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soldiers::PoseLayer;

    fn key(model: u16) -> Key {
        Key {
            model,
            ..Default::default()
        }
    }

    /// A cache of exactly `vertices`, grown to it at once.
    fn cache_of(vertices: u32) -> Cache {
        Cache::new(u64::from(vertices) * KEPT_VERTEX_BYTES)
    }

    #[test]
    fn it_keeps_to_its_budget_and_drops_the_least_recently_drawn() {
        let mut c = cache_of(300);
        c.begin();
        let a = c.insert(key(1), 100).unwrap();
        let b = c.insert(key(2), 100).unwrap();
        let d = c.insert(key(3), 100).unwrap();
        assert_eq!((c.capacity(), c.used()), (300, 300));
        assert_eq!([a, b, d], [0, 100, 200]);
        // This frame draws all three, so nothing gives way for a fourth.
        assert_eq!(c.insert(key(4), 100), None);
        // A frame that draws 1 and 3: 2 is the oldest and goes.
        c.begin();
        assert_eq!((c.get(key(1)), c.get(key(3))), (Some(0), Some(200)));
        assert_eq!(c.insert(key(4), 100), Some(100));
        assert_eq!(c.get(key(2)), None);
        assert_eq!((c.len(), c.used()), (3, 300));
        // A bigger mesh takes several neighbours' room.
        c.begin();
        c.get(key(1));
        assert_eq!(c.insert(key(5), 200), Some(100));
        assert_eq!(c.len(), 2);
        // One larger than the whole budget is refused, and drops nothing.
        c.begin();
        assert_eq!(c.insert(key(6), 301), None);
        assert_eq!(c.len(), 2);
        c.clear();
        assert_eq!((c.len(), c.used(), c.get(key(1))), (0, 0, None));
        assert_eq!(c.insert(key(6), 300), Some(0));
    }

    #[test]
    fn the_buffers_grow_as_meshes_are_kept() {
        let mut c = Cache::new(STILL_CACHE_BYTES);
        assert_eq!(c.capacity(), 0);
        c.begin();
        c.insert(key(1), 1000);
        assert_eq!(c.capacity(), START_VERTICES);
        c.insert(key(2), START_VERTICES);
        assert_eq!(c.capacity(), 2 * START_VERTICES);
        // Nothing moved when it grew.
        assert_eq!(c.get(key(1)), Some(0));
    }

    fn figure(x: f32, row: u16) -> SoldierInstance {
        SoldierInstance {
            pos: [x, 0.0],
            frames: [row, row],
            feet: FEET_AS_POSED,
            ..Default::default()
        }
    }

    #[test]
    fn only_a_pose_the_key_says_all_of_is_kept() {
        let s = figure(0.0, 3);
        assert!(Key::of(0, 1, true, &s).is_some());
        let looking = SoldierInstance {
            look_weight: 1,
            ..s
        };
        let planting = SoldierInstance { feet: 0, ..s };
        let mut layered = s;
        layered.layers[1] = PoseLayer {
            weight: 1,
            ..Default::default()
        };
        assert_eq!(Key::of(0, 1, true, &looking), None);
        assert_eq!(Key::of(0, 1, true, &layered), None);
        assert_eq!(Key::of(0, 1, true, &planting), None);
        // A model with no skeleton has no feet to plant.
        assert!(Key::of(0, 1, false, &planting).is_some());
        // Level and blend tell meshes apart; a blend between one frame and
        // itself does not.
        let mut half = s;
        half.flags[0] = 128;
        assert_eq!(Key::of(0, 1, true, &half), Key::of(0, 1, true, &s));
        half.frames = [3, 4];
        assert_eq!(Key::of(0, 1, true, &half).unwrap().blend, 128);
        assert_ne!(Key::of(0, 1, true, &s), Key::of(0, 2, true, &s));
    }

    #[test]
    fn a_figure_without_a_kept_mesh_falls_back_and_each_is_in_one_place() {
        let mut c = cache_of(1000);
        c.begin();
        let of = |row| Key::of(7, 2, true, &figure(0.0, row)).unwrap();
        c.insert(of(10), 100);
        c.insert(of(20), 100);
        let mut run: Vec<_> = [(0.0, 20), (1.0, 30), (2.0, 10), (3.0, 20), (4.0, 30)]
            .map(|(x, row)| figure(x, row))
            .into();
        let mut sorted = Sorted::default();
        let hits = sort_run(&mut run, 7, 2, true, &mut c, &mut sorted);
        assert_eq!(hits, 3);
        let xs: Vec<f32> = run.iter().map(|s| s.pos[0]).collect();
        assert_eq!(xs, [2.0, 0.0, 3.0, 1.0, 4.0]);
        assert_eq!(sorted.groups, [(of(10), 0, 1), (of(20), 100, 2)]);
    }

    #[test]
    fn casters_go_in_the_kept_map_once_they_hold() {
        let mut casters = Casters::default();
        for _ in 0..QUIET_FRAMES {
            assert_eq!(casters.note(5, 2), 0);
        }
        let version = casters.note(5, 2);
        assert!(version > 0);
        assert_eq!(casters.note(5, 2), version);
        // One added, one removed and one changed each make another version,
        // drawn with what moves until it holds.
        let mut last = version;
        for (sum, count) in [(9, 3), (5, 2), (6, 2)] {
            assert_eq!(casters.note(sum, count), 0);
            for _ in 1..QUIET_FRAMES {
                casters.note(sum, count);
            }
            let next = casters.note(sum, count);
            assert!(next > last);
            last = next;
        }
        // With none left there is nothing to hold.
        for _ in 0..=QUIET_FRAMES {
            assert_eq!(casters.note(0, 0), 0);
        }
    }

    #[test]
    fn a_casters_number_follows_what_moves_its_shadow() {
        let s = figure(1.0, 3);
        let k = Key::of(0, 1, true, &s).unwrap();
        let base = caster(k, &s);
        let selected = SoldierInstance {
            flags: [0, 40, 0, 0],
            ..s
        };
        assert_eq!(caster(k, &selected), base);
        for moved in [
            SoldierInstance { lift: -0.1, ..s },
            SoldierInstance {
                pos: [1.0, 0.5],
                ..s
            },
            SoldierInstance {
                flags: [0, 0, 255, 0],
                ..s
            },
        ] {
            assert_ne!(caster(k, &moved), base);
        }
        assert_ne!(caster(Key { lod: 2, ..k }, &s), base);
    }
}
