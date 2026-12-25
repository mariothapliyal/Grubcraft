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

use std::collections::BTreeMap;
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
    /// Whether it ends square there, at `from` and at `to`, with the ground
    /// beyond left whole: against a causeway. (Else its end is round.)
    pub square: [bool; 2],
}

impl GroundCut {
    /// How far (x, z) is from the ditch's middle.
    pub fn distance(&self, x: f32, z: f32) -> f32 {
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
        if self.square[0] && along < 0.0 || self.square[1] && along > length {
            return f32::INFINITY;
        }
        let past = (-along).max(along - length).max(0.0);
        let right = way.perp_dot(to);
        let open = self.open[usize::from(right > 0.0)] && right.abs() <= OPEN;
        past.hypot(if open { 0.0 } else { right })
    }
}

/// How far the ground is lowered this far from a ditch's middle, in steps.
fn drop_at(distance: f32) -> u8 {
    let t = ((ENDS - distance) / (ENDS - FLAT)).clamp(0.0, 1.0);
    (t * t * (3.0 - 2.0 * t) * STEPS).round() as u8
}

/// Quads a side of what [`mesh`] looks at: the chunk's, and one more all
/// round.
const AROUND: u32 = CHUNK_QUADS + 2;

/// The indices of `chunk`, or none if nothing here cuts it. The outermost
/// quads of its neighbours count, for its edge has to meet theirs.
fn mesh(cuts: &[GroundCut], chunk: [u32; 2], chunks_per_side: u32) -> Vec<u32> {
    // The vertices, by how far each is lowered, and the quads they are
    // corners, edges or middles of. (Places go from the quad before the
    // chunk's first.)
    let side = AROUND * PIECES + 1;
    let mut drops = vec![0u8; (side * side) as usize];
    let mut fine = [false; (AROUND * AROUND) as usize];
    let mut any = false;
    let last = i64::from(chunks_per_side * CHUNK_QUADS * PIECES);
    let start = chunk.map(|c| (i64::from(c * CHUNK_QUADS) - 1) * i64::from(PIECES));
    let quads = i64::from(chunks_per_side * CHUNK_QUADS);
    let on_map = |x: u32, z: u32| {
        let whole = |c: u32, v: u32| i64::from(c * CHUNK_QUADS + v) - 1;
        [whole(chunk[0], x), whole(chunk[1], z)]
            .iter()
            .all(|q| (0..quads).contains(q))
    };
    let of = |v: u32| {
        let q = v / PIECES;
        let first = if v.is_multiple_of(PIECES) {
            q.saturating_sub(1)
        } else {
            q
        };
        first..=q.min(AROUND - 1)
    };
    for cut in cuts {
        let span = |axis: usize| {
            let (a, b) = (cut.from[axis], cut.to[axis]);
            let place = |v: f32| (v * PER_TILE as f32).floor() as i64;
            let from = place(a.min(b) - ENDS).max(start[axis]).max(0);
            let to = place(a.max(b) + ENDS) + 1;
            from..=to.min(start[axis] + i64::from(side) - 1).min(last)
        };
        for z in span(1) {
            for x in span(0) {
                let at = |v: i64| v as f32 / PER_TILE as f32;
                let drop = drop_at(cut.distance(at(x), at(z)));
                // (On the map's edge the ground stays, to meet the land drawn
                // past it, which has no cuts.)
                if drop == 0 || [x, z].iter().any(|v| [0, last].contains(v)) {
                    continue;
                }
                let (x, z) = ((x - start[0]) as u32, (z - start[1]) as u32);
                let was = &mut drops[(z * side + x) as usize];
                *was = drop.max(*was);
                for z in of(z) {
                    for x in of(x) {
                        let now = on_map(x, z);
                        fine[(z * AROUND + x) as usize] |= now;
                        any |= now;
                    }
                }
            }
        }
    }
    let mut indices = Vec::new();
    if !any {
        return indices;
    }
    let is_fine = |x: u32, z: u32| fine[(z * AROUND + x) as usize];
    let index = |[x, z]: [u32; 2]| {
        let drop = drops[((z + PIECES) * side + x + PIECES) as usize];
        (u32::from(drop) << SHIFT) | (z * SIDE + x)
    };
    let quad = |x: u32, z: u32, step: u32| {
        let (r, d) = (x + step, z + step);
        let [i, down, right, diag] = [[x, z], [x, d], [r, z], [r, d]].map(index);
        [i, down, right, right, down, diag]
    };
    let mut cut_here = false;
    for z in 0..CHUNK_QUADS {
        for x in 0..CHUNK_QUADS {
            let (fx, fz) = (x * PIECES, z * PIECES);
            let (qx, qz) = (x + 1, z + 1);
            if is_fine(qx, qz) {
                cut_here = true;
                for k in 0..PIECES * PIECES {
                    indices.extend(quad(fx + k % PIECES, fz + k / PIECES, 1));
                }
                continue;
            }
            // The sides that meet a fine quad: west, south, east, north, the
            // way round that the triangles face up.
            let sides = [
                is_fine(qx - 1, qz),
                is_fine(qx, qz + 1),
                is_fine(qx + 1, qz),
                is_fine(qx, qz - 1),
            ];
            if sides == [false; 4] {
                indices.extend(quad(fx, fz, PIECES));
                continue;
            }
            cut_here = true;
            let middle = index([fx + PIECES / 2, fz + PIECES / 2]);
            let corners = [[0, 0], [0, 1], [1, 1], [1, 0]];
            for (k, cut) in sides.into_iter().enumerate() {
                let (a, b) = (corners[k], corners[(k + 1) % 4]);
                let steps = if cut { PIECES } else { 1 };
                let on = |s: u32| {
                    let mix = |a: u32, b: u32| (a * (steps - s) + b * s) * PIECES / steps;
                    index([fx + mix(a[0], b[0]), fz + mix(a[1], b[1])])
                };
                for s in 0..steps {
                    indices.extend([middle, on(s), on(s + 1)]);
                }
            }
        }
    }
    // (Only the corner of a neighbour may be cut, which it needn't meet.)
    if !cut_here {
        indices.clear();
    }
    indices
}

/// The cuts that reach each chunk or the quads round it.
fn by_chunk(cuts: &[GroundCut], chunks_per_side: u32) -> BTreeMap<[u32; 2], Vec<GroundCut>> {
    let mut chunks: BTreeMap<_, Vec<_>> = BTreeMap::new();
    let reach = ENDS + CHUNK_TILES as f32 / CHUNK_QUADS as f32 + 1.0 / PER_TILE as f32;
    for cut in cuts {
        let span = |axis: usize| {
            let (a, b) = (cut.from[axis], cut.to[axis]);
            let of = |v: f32| (v / CHUNK_TILES as f32).max(0.0) as u32;
            of(a.min(b) - reach)..=of(a.max(b) + reach).min(chunks_per_side - 1)
        };
        for z in span(1) {
            for x in span(0) {
                chunks.entry([x, z]).or_default().push(*cut);
            }
        }
    }
    chunks
}

/// A chunk with a cut near it: the cuts, its indices (none if they all miss
/// it), and where in the buffer those lie.
struct CutChunk {
    cuts: Vec<GroundCut>,
    indices: Vec<u32>,
    range: Range<u32>,
}

/// Bring `chunks` up to date with `cuts`: only a chunk whose own cuts have
/// changed is meshed again, for a moat is dug a tile at a time.
fn settle(chunks: &mut BTreeMap<[u32; 2], CutChunk>, cuts: &[GroundCut], chunks_per_side: u32) {
    let mut old = std::mem::take(chunks);
    let mut end = 0;
    for (chunk, cuts) in by_chunk(cuts, chunks_per_side) {
        let indices = match old.remove(&chunk) {
            Some(was) if was.cuts == cuts => was.indices,
            _ => mesh(&cuts, chunk, chunks_per_side),
        };
        let range = end..end + indices.len() as u32;
        end = range.end;
        let now = CutChunk {
            cuts,
            indices,
            range,
        };
        chunks.insert(chunk, now);
    }
}

/// The cuts in this map's ground.
#[derive(Default)]
pub(crate) struct Cuts {
    now: Vec<GroundCut>,
    indices: Option<wgpu::Buffer>,
    chunks: BTreeMap<[u32; 2], CutChunk>,
    /// How many chunks a side the map has that they are of.
    across: u32,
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
        if self.now == cuts && self.across == chunks_per_side {
            return false;
        }
        if self.across != chunks_per_side {
            self.chunks.clear();
            self.across = chunks_per_side;
        }
        self.now = cuts.to_vec();
        settle(&mut self.chunks, cuts, chunks_per_side);
        let size: u64 = (self.chunks.values())
            .map(|c| size_of_val(&c.indices[..]) as u64)
            .sum();
        self.indices = (size > 0).then(|| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("cut ground"),
                size,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            for c in self.chunks.values().filter(|c| !c.indices.is_empty()) {
                let at = u64::from(c.range.start) * 4;
                queue.write_buffer(&buffer, at, bytemuck::cast_slice(&c.indices));
            }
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
        (self.chunks.get(&chunk)).is_some_and(|c| !c.indices.is_empty())
    }

    /// Draw `chunks`, whose instances start at `first`, with the terrain's
    /// pipeline and instances set; the draw calls it took.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, chunks: &[[u32; 3]], first: u32) -> u32 {
        let Some(indices) = self.indices.as_ref().filter(|_| !chunks.is_empty()) else {
            return 0;
        };
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
        for (at, &[x, z, _]) in (first..).zip(chunks) {
            if let Some(c) = self.chunks.get(&[x, z]) {
                pass.draw_indexed(c.range.clone(), 0, at..at + 1);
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
    use std::collections::BTreeSet;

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
            square: [false; 2],
        };
        let cuts = [
            line([28.5, 28.5], [36.5, 36.5]),
            line([0.5, 0.5], [0.5, 9.5]),
        ];
        let mut chunks = BTreeMap::new();
        settle(&mut chunks, &cuts, 2);
        assert_eq!(chunks.len(), 4);
        let side = i64::from(SIDE - 1);
        let mut seams = BTreeSet::new();
        for (chunk, CutChunk { indices, .. }) in &chunks {
            let mut twice = 0;
            let mut edges: BTreeMap<_, i32> = BTreeMap::new();
            for t in indices.chunks(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(place);
                let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
                assert!(area < 0, "faces down: {a:?} {b:?} {c:?}");
                twice -= area;
                for (from, to) in [(a, b), (b, c), (c, a)] {
                    *edges.entry((from, to)).or_default() += 1;
                }
            }
            assert_eq!(twice, 2 * side * side, "covers the chunk once");
            // Every edge inside is shared, whole, by the triangle beyond it.
            for (&(from, to), &n) in &edges {
                assert_eq!(n, 1);
                let rim = (0..2).any(|k| from[k] == to[k] && (from[k] == 0 || from[k] == side));
                assert!(rim || edges.contains_key(&(to, from)), "{from:?} {to:?}");
                if !edges.contains_key(&(to, from)) {
                    let whole = |p: [i64; 2]| [0, 1].map(|k| i64::from(chunk[k]) * side + p[k]);
                    seams.insert((whole(from), whole(to)));
                }
            }
        }
        // And every edge between two chunks is the same from both.
        for &(from, to) in &seams {
            let end = (0..2).any(|k| from[k] == to[k] && (from[k] == 0 || from[k] == 2 * side));
            assert!(end || seams.contains(&(to, from)), "{from:?} {to:?}");
        }
    }

    #[test]
    fn a_ditch_is_deep_in_the_middle_and_flat_to_an_open_side() {
        let cut = GroundCut {
            from: [4.5, 4.5],
            to: [9.5, 4.5],
            open: [false, true],
            square: [true, false],
        };
        let drop = |x, z| drop_at(cut.distance(x, z));
        assert_eq!(drop(6.0, 4.5), STEPS as u8);
        assert_eq!(drop(6.0, 4.1), STEPS as u8);
        assert_eq!(drop(6.0, 3.9), 0, "the left is a bank");
        assert_eq!(drop(6.0, 5.0), STEPS as u8, "the right runs on");
        assert_eq!(drop(10.2, 4.5), 0, "and it ends");
        assert_eq!(drop(9.8, 4.5), STEPS as u8, "round");
        assert_eq!((drop(4.5, 4.5), drop(4.4, 4.5)), (STEPS as u8, 0), "square");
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
                    square: [false; 2],
                }
            })
            .collect();
        let mut chunks = BTreeMap::new();
        settle(&mut chunks, &cuts, 8);
        let end = chunks.values().last().unwrap().range.end as usize;
        // About 60,000 triangles more, for all of it.
        let cut = chunks.values().filter(|c| !c.indices.is_empty()).count();
        let plain = cut * (CHUNK_QUADS * CHUNK_QUADS * 6) as usize;
        assert!(end < plain * 3, "{end} {plain}");

        // Another tile dug leaves the chunks away from it as they were.
        let mut more = cuts.clone();
        more.push(GroundCut {
            from: [40.0, 40.0],
            to: [41.0, 40.0],
            open: [false; 2],
            square: [false; 2],
        });
        let before: BTreeMap<_, _> = (chunks.iter())
            .map(|(&at, c)| (at, c.indices.as_ptr()))
            .collect();
        settle(&mut chunks, &more, 8);
        let made: Vec<_> = (chunks.iter())
            .filter(|(at, c)| before.get(*at) != Some(&c.indices.as_ptr()))
            .map(|(&at, _)| at)
            .collect();
        assert_eq!(made, [[1, 1]]);
        // And it is what cutting them all at once gives.
        let mut afresh = BTreeMap::new();
        settle(&mut afresh, &more, 8);
        assert!((chunks.values().zip(afresh.values())).all(|(a, b)| a.indices == b.indices));
    }

    #[test]
    fn the_shader_reads_the_same_drop() {
        let world = include_str!("shaders/world.wgsl");
        assert!(world.contains(&format!("const CUT_SHIFT: u32 = {SHIFT}u;")));
        assert!(world.contains(&format!("const CUT_STEP: f32 = 0.65 / {STEPS:?};")));
    }
}
