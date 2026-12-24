//! The ground cut away under dug channels and moats, so that their models,
//! whose bed lies half a tile down, stand in a ditch and not under the grass.
//!
//! The ground's vertices are half a tile apart, too coarse for a ditch a tile
//! wide, so a chunk with a cut in it is drawn from a list of indices of its
//! own while it is at the finest level: the quads the ditch touches in
//! sixteen pieces each, the ones round them fanned to meet those, the rest as
//! ever. The terrain has no vertex buffer (`vs_terrain` works a vertex out
//! from its index), so an index carries how far its vertex is lowered in its
//! upper bits. No shader discards, and ground without a cut costs nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::ecology::DITCH;
use crate::{CHUNK_QUADS, CHUNK_TILES};

/// Pieces a side of a cut quad, as a shift: what `vs_terrain` is told in bits
/// 10 and 11 of the chunk's word.
pub(crate) const FINE: u32 = 2;
const PIECES: u32 = 1 << FINE;
/// Fine vertices along a chunk's side, and along a tile.
const SIDE: u32 = CHUNK_QUADS * PIECES + 1;
const PER_TILE: u32 = CHUNK_QUADS * PIECES / CHUNK_TILES;
/// Where an index's drop starts, and its steps, which reach 0.65 tiles:
/// CUT_SHIFT and CUT_STEP in world.wgsl. (All 24 bits: more is not promised.)
const SHIFT: u32 = 17;
const STEPS: f32 = 127.0;
const _: () = assert!(SIDE * SIDE <= 1 << SHIFT);
/// How far from the middle line the cut is at its deepest, and where it ends:
/// under the models' sides, which climb from 0.24 to a lip that ends at 0.60.
const FLAT: f32 = 0.42;
const ENDS: f32 = 0.56;
/// How far an open side reaches: half way to the line dug beside it, and over.
const OPEN: f32 = 0.55;

/// A straight stretch of a ditch, by its middle line, in tiles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundCut {
    pub from: [f32; 2],
    pub to: [f32; 2],
    /// Whether another line is dug close beside it to the left and to the
    /// right, looking from `from` to `to` with x east and z south, so that
    /// its bed runs on flat to that side.
    pub open: [bool; 2],
}

impl GroundCut {
    /// How far (x, z) is from the ditch's middle.
    fn distance(&self, x: f32, z: f32) -> f32 {
        let from = glam::Vec2::from(self.from);
        let way = glam::Vec2::from(self.to) - from;
        let length = way.length();
        let way = if length > 0.0 {
            way / length
        } else {
            glam::Vec2::X
        };
        let to = glam::Vec2::new(x, z) - from;
        let along = to.dot(way);
        let past = (-along).max(along - length).max(0.0);
        let right = way.perp_dot(to);
        let open = self.open[usize::from(right > 0.0)] && right.abs() <= OPEN;
        past.hypot(if open { 0.0 } else { right })
    }
}

/// How far the ground is lowered this far from a ditch's middle, in steps.
fn drop_at(distance: f32) -> u32 {
    let t = ((ENDS - distance) / (ENDS - FLAT)).clamp(0.0, 1.0);
    (t * t * (3.0 - 2.0 * t) * STEPS).round() as u32
}

/// Each chunk's indices, one after the other, and where each chunk's lie.
fn mesh(cuts: &[GroundCut], chunks_per_side: u32) -> (Vec<u32>, BTreeMap<[u32; 2], Range<u32>>) {
    // The lowered vertices, by their place on the whole map's fine grid.
    let mut drops: BTreeMap<[u32; 2], u32> = BTreeMap::new();
    let last = chunks_per_side * CHUNK_QUADS * PIECES;
    for cut in cuts {
        let span = |axis: usize| {
            let (a, b) = (cut.from[axis], cut.to[axis]);
            let place = |v: f32| (v * PER_TILE as f32).max(0.0) as u32;
            place(a.min(b) - ENDS)..=(place(a.max(b) + ENDS) + 1).min(last)
        };
        for z in span(1) {
            for x in span(0) {
                let at = |v: u32| v as f32 / PER_TILE as f32;
                let drop = drop_at(cut.distance(at(x), at(z)));
                if drop > 0 {
                    let was = drops.entry([x, z]).or_default();
                    *was = drop.max(*was);
                }
            }
        }
    }
    // The quads they are corners, edges or middles of, and those round them.
    let quads_per_side = chunks_per_side * CHUNK_QUADS;
    let of = |v: u32| {
        let q = v / PIECES;
        let first = if v.is_multiple_of(PIECES) {
            q.saturating_sub(1)
        } else {
            q
        };
        first..=q.min(quads_per_side - 1)
    };
    let mut fine: BTreeSet<[u32; 2]> = BTreeSet::new();
    for &[x, z] in drops.keys() {
        fine.extend(of(z).flat_map(|z| of(x).map(move |x| [x, z])));
    }
    let mut chunks: BTreeSet<[u32; 2]> = BTreeSet::new();
    for &[x, z] in &fine {
        let near = [
            [x, z],
            [x.saturating_sub(1), z],
            [(x + 1).min(quads_per_side - 1), z],
            [x, z.saturating_sub(1)],
            [x, (z + 1).min(quads_per_side - 1)],
        ];
        chunks.extend(near.map(|q| q.map(|v| v / CHUNK_QUADS)));
    }

    let mut indices = Vec::new();
    let mut ranges = BTreeMap::new();
    for chunk in chunks {
        let start = indices.len() as u32;
        let corner = chunk.map(|c| c * CHUNK_QUADS);
        let index = |[x, z]: [u32; 2]| {
            let whole = [corner[0] * PIECES + x, corner[1] * PIECES + z];
            let drop = drops.get(&whole).copied().unwrap_or(0);
            (drop << SHIFT) | (z * SIDE + x)
        };
        let mut quad = |x: u32, z: u32, step: u32| {
            let (r, d) = (x + step, z + step);
            let [i, down, right, diag] = [[x, z], [x, d], [r, z], [r, d]].map(index);
            indices.extend([i, down, right, right, down, diag]);
        };
        let mut fans = Vec::new();
        for z in 0..CHUNK_QUADS {
            for x in 0..CHUNK_QUADS {
                let whole = [corner[0] + x, corner[1] + z];
                let (fx, fz) = (x * PIECES, z * PIECES);
                if fine.contains(&whole) {
                    for k in 0..PIECES * PIECES {
                        quad(fx + k % PIECES, fz + k / PIECES, 1);
                    }
                    continue;
                }
                // The sides that meet a fine quad: west, south, east, north,
                // the way round that the triangles face up.
                let [wx, wz] = whole;
                let sides = [
                    wx.checked_sub(1).map(|x| [x, wz]),
                    Some([wx, wz + 1]),
                    Some([wx + 1, wz]),
                    wz.checked_sub(1).map(|z| [wx, z]),
                ]
                .map(|q| q.is_some_and(|q| fine.contains(&q)));
                if sides == [false; 4] {
                    quad(fx, fz, PIECES);
                } else {
                    fans.push(([fx, fz], sides));
                }
            }
        }
        for ([x, z], sides) in fans {
            let middle = index([x + PIECES / 2, z + PIECES / 2]);
            let corners = [[0, 0], [0, 1], [1, 1], [1, 0]];
            for (k, cut) in sides.into_iter().enumerate() {
                let (a, b) = (corners[k], corners[(k + 1) % 4]);
                let steps = if cut { PIECES } else { 1 };
                let on = |s: u32| {
                    let mix = |a: u32, b: u32| (a * (steps - s) + b * s) * PIECES / steps;
                    index([x + mix(a[0], b[0]), z + mix(a[1], b[1])])
                };
                for s in 0..steps {
                    indices.extend([middle, on(s), on(s + 1)]);
                }
            }
        }
        ranges.insert(chunk, start..indices.len() as u32);
    }
    (indices, ranges)
}

/// The cuts in this map's ground.
#[derive(Default)]
pub(crate) struct Cuts {
    now: Vec<GroundCut>,
    indices: Option<wgpu::Buffer>,
    ranges: BTreeMap<[u32; 2], Range<u32>>,
}

impl Cuts {
    /// Cut the ground of a map `chunks_per_side` chunks a side here and
    /// nowhere else; whether that changed anything.
    pub fn set(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        cuts: &[GroundCut],
        chunks_per_side: u32,
    ) -> bool {
        if self.now == cuts {
            return false;
        }
        self.now = cuts.to_vec();
        let (indices, ranges) = mesh(cuts, chunks_per_side);
        self.ranges = ranges;
        self.indices = (!indices.is_empty()).then(|| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cut ground"),
                size: (indices.len() * 4) as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&indices));
            buffer
        });
        true
    }

    /// Mark the tiles the ditches run through in the ecology map.
    pub fn clear_grass(&self, ecology: &mut [[u8; 4]], tiles: u32) {
        ecology.iter_mut().for_each(|t| t[2] &= !DITCH);
        for cut in &self.now {
            let span = |axis: usize| {
                let (a, b) = (cut.from[axis], cut.to[axis]);
                (a.min(b) - ENDS).max(0.0) as u32..((a.max(b) + ENDS) as u32 + 1).min(tiles)
            };
            for z in span(1) {
                for x in span(0) {
                    if cut.distance(x as f32 + 0.5, z as f32 + 0.5) < ENDS {
                        ecology[(z * tiles + x) as usize][2] |= DITCH;
                    }
                }
            }
        }
    }

    /// Whether this chunk has indices of its own.
    pub fn has(&self, chunk: [u32; 2]) -> bool {
        self.ranges.contains_key(&chunk)
    }

    /// Draw `chunks`, whose instances start at `first`, with the terrain's
    /// pipeline and instances set; the draw calls it took.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, chunks: &[[u32; 3]], first: u32) -> u32 {
        let Some(indices) = self.indices.as_ref().filter(|_| !chunks.is_empty()) else {
            return 0;
        };
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
        for (at, &[x, z, _]) in (first..).zip(chunks) {
            if let Some(range) = self.ranges.get(&[x, z]) {
                pass.draw_indexed(range.clone(), 0, at..at + 1);
            }
        }
        chunks.len() as u32
    }

    pub fn bytes(&self) -> u64 {
        self.indices.as_ref().map_or(0, wgpu::Buffer::size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(index: u32) -> [i64; 2] {
        let vertex = index & ((1 << SHIFT) - 1);
        [i64::from(vertex % SIDE), i64::from(vertex / SIDE)]
    }

    #[test]
    fn cut_chunks_are_whole_and_face_up() {
        // A slanted line over a corner of four chunks, and one on the map's
        // very edge.
        let line = |from, to| GroundCut {
            from,
            to,
            open: [false; 2],
        };
        let cuts = [
            line([28.5, 28.5], [36.5, 36.5]),
            line([0.5, 0.5], [0.5, 9.5]),
        ];
        let (indices, ranges) = mesh(&cuts, 2);
        assert_eq!(ranges.len(), 4);
        for range in ranges.values() {
            let mut twice = 0;
            let mut edges: BTreeMap<_, i32> = BTreeMap::new();
            for t in indices[range.start as usize..range.end as usize].chunks(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(place);
                let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
                assert!(area < 0, "faces down: {a:?} {b:?} {c:?}");
                twice -= area;
                for (from, to) in [(a, b), (b, c), (c, a)] {
                    *edges.entry((from, to)).or_default() += 1;
                }
            }
            let side = i64::from(SIDE - 1);
            assert_eq!(twice, 2 * side * side, "covers the chunk once");
            // Every edge inside is shared, whole, by the triangle beyond it.
            for (&(from, to), &n) in &edges {
                assert_eq!(n, 1);
                let rim = (0..2).any(|k| from[k] == to[k] && (from[k] == 0 || from[k] == side));
                assert!(rim || edges.contains_key(&(to, from)), "{from:?} {to:?}");
            }
        }
    }

    #[test]
    fn a_ditch_is_deep_in_the_middle_and_flat_to_an_open_side() {
        let cut = GroundCut {
            from: [4.5, 4.5],
            to: [9.5, 4.5],
            open: [false, true],
        };
        let drop = |x, z| drop_at(cut.distance(x, z));
        assert_eq!(drop(6.0, 4.5), STEPS as u32);
        assert_eq!(drop(6.0, 4.1), STEPS as u32);
        assert_eq!(drop(6.0, 3.9), 0, "the left is a bank");
        assert_eq!(drop(6.0, 5.0), STEPS as u32, "the right runs on");
        assert_eq!(drop(10.2, 4.5), 0, "and it ends");
    }

    #[test]
    fn a_mesh_for_a_long_moat_is_small() {
        // Round a town of 60 tiles, a piece a tile.
        let cuts: Vec<GroundCut> = (0..240)
            .map(|k| {
                let at = |k: usize| {
                    let along = (k % 60) as f32;
                    let [x, z] = match k / 60 % 4 {
                        0 => [along, 0.0],
                        1 => [60.0, along],
                        2 => [60.0 - along, 60.0],
                        _ => [0.0, 60.0 - along],
                    };
                    [x + 34.5, z + 34.5]
                };
                GroundCut {
                    from: at(k),
                    to: at(k + 1),
                    open: [false; 2],
                }
            })
            .collect();
        let (indices, ranges) = mesh(&cuts, 8);
        // About 60,000 triangles more, for all of it.
        let plain = ranges.len() * (CHUNK_QUADS * CHUNK_QUADS * 6) as usize;
        assert!(indices.len() < plain * 3, "{} {plain}", indices.len());
    }

    #[test]
    fn the_shader_reads_the_same_drop() {
        let world = include_str!("shaders/world.wgsl");
        assert!(world.contains(&format!("const CUT_SHIFT: u32 = {SHIFT}u;")));
        assert!(world.contains(&format!("const CUT_STEP: f32 = 0.65 / {STEPS:?};")));
    }
}
