//! The ground in chunks: which are drawn, and how finely.

use glam::{Vec3, Vec4};

use crate::cull::aabb_visible;
use crate::{
    CHUNK_QUADS, CHUNK_TILES, RELIEF_MAX, Renderer, TERRAIN_LEVELS, Terrain, WorldViews, beyond,
    calm,
};

/// How far from the eye (in tiles, to the nearest point of the chunk's box)
/// a chunk stays at level 0, 1 and 2; beyond the last it is level 3.
/// Level 0 reaches four chunks out. At the play camera's default zoom (110
/// tiles from the ground it looks at) the ground from the bottom of the
/// screen to a little past the middle stays at today's detail and only the
/// far strip along the top steps down; zoomed in closer than about 90
/// tiles, everything on screen is level 0. The steps are further apart
/// than a chunk's diagonal (45 tiles), so neighbouring chunks differ by at
/// most one level and the snapped edge strip stays narrow. Past a hundred
/// tiles a level 1 quad (one tile) is only a few pixels across, and the
/// per-pixel normals in `fs_terrain` keep the lighting the same at every
/// level.
const LOD_DISTANCES: [f32; TERRAIN_LEVELS - 1] = [128.0, 256.0, 384.0];

pub(super) struct TerrainGpu {
    pub(super) bind_group: wgpu::BindGroup,
    /// What the bind groups are made of, to make them again when the
    /// ground arrays change (see [`Renderer::set_quality`]).
    pub(super) views: WorldViews,
    /// The same with the sun's view, for drawing the shadow map.
    pub(super) shadow_bind_group: wgpu::BindGroup,
    /// The same with the near map's sun, for drawing it.
    pub(super) near_bind_group: wgpu::BindGroup,
    /// The heightmap's samples, to stand the near map's square on the ground.
    pub(super) heights: Vec<u16>,
    /// What `WorldViews::ecology` shows, which says where ditches are.
    pub(super) ecology_map: wgpu::Texture,
    pub(super) ecology: Vec<[u8; 4]>,
    pub(super) heights_side: u32,
    /// The lowest and highest ground about each height sample ([`reaches`]).
    pub(super) reaches: Vec<[u16; 2]>,
    /// The lowest ground of each chunk, in tiles ([`chunk_floors`]).
    pub(super) chunk_floors: Vec<f32>,
    pub(super) tiles: u32,
    pub(super) chunks_per_side: u32,
    pub(super) max_height: f32,
    pub(super) samples_per_tile: u32,
    pub(super) water_level: f32,
    /// The map's own water line, which `water_level` is raised from by a
    /// flood (the difference is the silt's cue, `Globals.ext.x`).
    pub(super) map_water_level: f32,
    /// Two bytes per tile: how much of the ground is in view (see
    /// [`Renderer::set_fog`]), and what is calm there ([`calm`]).
    pub(super) fog_map: wgpu::Texture,
    /// What the fog map holds.
    pub(super) calm: calm::Calm,
    /// Whether the fog map holds anything but all-clear.
    pub(super) fogged: bool,
    /// One RGBA texel per tile: where a faction's land has spread over the
    /// ground (see [`Renderer::set_land`]).
    pub(super) land_map: wgpu::Texture,
    /// Whether the land map holds anything but bare ground.
    pub(super) landed: bool,
    /// One RGBA texel per tile: how the ground has been marked (see
    /// [`Renderer::set_scars`]).
    pub(super) scar_map: wgpu::Texture,
    /// Whether the scar map holds any mark.
    pub(super) scarred: bool,
    /// Two half floats a tile: how far the water there stands over the
    /// water line, in tiles, with how far the rivers raise it (see
    /// [`Renderer::set_river_water`]), and its own level (`water_base`)
    /// alone.
    pub(super) river_map: wgpu::Texture,
    /// Each tile's own level over the map's water line, in tiles; empty
    /// when every tile's water is at the line.
    pub(super) water_base: Vec<f32>,
    /// Whether the river map holds any rise.
    pub(super) rivered: bool,
    /// The greatest of `water_base`, tiles (zero when it is empty).
    pub(super) water_base_top: f32,
}

impl TerrainGpu {
    /// The fog map as `calm` has it.
    pub(super) fn write_fog(&self, queue: &wgpu::Queue) {
        let texels = bytemuck::cast_slice(&self.calm.texels);
        Renderer::write_tile_map(queue, &self.fog_map, self.tiles, 2, texels);
    }

    /// The ground's height at `xz` tiles, from the nearest height sample.
    pub(super) fn ground_height(&self, xz: glam::Vec2) -> f32 {
        let h = self.heights.get(self.sample(xz)).copied().unwrap_or(0);
        f32::from(h) * (self.max_height / 65535.0)
    }

    /// Between which heights the drawn ground at `xz` tiles is: its relief
    /// raises it, and reads the map up to half a tile to the side.
    pub(super) fn ground_range(&self, xz: glam::Vec2) -> [f32; 2] {
        let reach = self.reaches.get(self.sample(xz)).copied();
        let [low, high] = reach.unwrap_or([0, u16::MAX]);
        let tiles = |h: u16| f32::from(h) * (self.max_height / 65535.0);
        [tiles(low), tiles(high) + RELIEF_MAX]
    }

    /// The nearest height sample to `xz` tiles.
    fn sample(&self, xz: glam::Vec2) -> usize {
        let side = i64::from(self.heights_side.max(1));
        let at = |v: f32| {
            // (Past the map's edge the land is the map's, in a mirror.)
            let v = beyond::fold(v, self.tiles as f32) * self.samples_per_tile as f32;
            (v.round() as i64).clamp(0, side - 1)
        };
        (at(xz.y) * side + at(xz.x)) as usize
    }
}

/// Triangle-list indices for a `quads × quads` grid of `(quads+1)²` vertices.
pub(super) fn chunk_grid_indices(quads: u32) -> Vec<u16> {
    let side = quads + 1;
    assert!(side * side <= u32::from(u16::MAX) + 1);
    let mut out = Vec::with_capacity((quads * quads * 6) as usize);
    for y in 0..quads {
        for x in 0..quads {
            let i = (y * side + x) as u16;
            let right = i + 1;
            let down = i + side as u16;
            let diag = down + 1;
            out.extend_from_slice(&[i, down, right, right, down, diag]);
        }
    }
    out
}

/// Where level `level`'s triangles sit in the shared index buffer: the
/// levels are stored finest first, one after the other.
pub(super) fn level_indices(level: usize) -> std::ops::Range<u32> {
    let len = |l: usize| {
        let quads = CHUNK_QUADS >> l;
        quads * quads * 6
    };
    let start: u32 = (0..level).map(len).sum();
    start..start + len(level)
}

/// The level of detail for a chunk with these coordinates, seen from `eye`:
/// by the distance to the nearest point of the chunk's box, so a big chunk
/// is as fine as its nearest corner needs.
pub(super) fn chunk_level(eye: Vec3, chunk: [i32; 2], max_height: f32) -> usize {
    let size = CHUNK_TILES as f32;
    let min = Vec3::new(chunk[0] as f32 * size, 0.0, chunk[1] as f32 * size);
    let max = Vec3::new(min.x + size, max_height, min.z + size);
    let distance = eye.clamp(min, max).distance(eye);
    LOD_DISTANCES
        .iter()
        .position(|&limit| distance < limit)
        .unwrap_or(LOD_DISTANCES.len())
}

/// What the terrain shader needs to know about one chunk: its coordinates,
/// then its level (bits 0-1) and its west, east, north and south
/// neighbours' levels (bits 2-3, 4-5, 6-7, 8-9) packed into one word. A
/// side on the map's edge has no neighbour and counts as the chunk's own
/// level, so its edge is left alone.
pub(super) fn chunk_instance(levels: &[u8], chunks_per_side: u32, chunk: [u32; 2]) -> [u32; 3] {
    let n = chunks_per_side;
    let at = |x: u32, z: u32| u32::from(levels[(z * n + x) as usize]);
    let [x, z] = chunk;
    let own = at(x, z);
    let west = if x > 0 { at(x - 1, z) } else { own };
    let east = if x + 1 < n { at(x + 1, z) } else { own };
    let north = if z > 0 { at(x, z - 1) } else { own };
    let south = if z + 1 < n { at(x, z + 1) } else { own };
    [x, z, own | west << 2 | east << 4 | north << 6 | south << 8]
}

/// Which view the terrain is drawn from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TerrainPass {
    Camera,
    Sun,
    Near,
}

/// The chunks one pass draws, grouped by level of detail so that each
/// level is one instanced draw; last, those with a ditch in them.
#[derive(Clone, Default, PartialEq)]
pub(super) struct ChunkList {
    pub(super) levels: [Vec<[u32; 3]>; TERRAIN_LEVELS + 1],
}

impl ChunkList {
    pub(super) fn with_capacity(chunks: usize) -> ChunkList {
        ChunkList {
            levels: std::array::from_fn(|_| Vec::with_capacity(chunks)),
        }
    }

    pub(super) fn clear(&mut self) {
        self.levels.iter_mut().for_each(Vec::clear);
    }

    pub(super) fn len(&self) -> usize {
        self.levels.iter().map(Vec::len).sum()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.levels.iter().all(Vec::is_empty)
    }
}

/// The lowest and highest of the `side` by `side` `heights` that the drawn
/// ground nearest each may be read from: half a tile round, and the sample
/// past that.
pub(super) fn reaches(heights: &[u16], side: usize, per_tile: usize) -> Vec<[u16; 2]> {
    let radius = per_tile.div_ceil(2) + 1;
    let about = |i: usize| i.saturating_sub(radius)..(i + radius + 1).min(side);
    let span = |all: &mut dyn Iterator<Item = [u16; 2]>| {
        all.fold([u16::MAX, 0], |[l, h], [low, high]| {
            [l.min(low), h.max(high)]
        })
    };
    // Along the rows, then across them.
    let rows: Vec<[u16; 2]> = (0..heights.len())
        .map(|i| {
            let (row, x) = (i / side * side, i % side);
            span(&mut heights[row..][about(x)].iter().map(|&h| [h, h]))
        })
        .collect();
    (0..heights.len())
        .map(|i| span(&mut about(i / side).map(|z| rows[z * side + i % side])))
        .collect()
}

/// The lowest ground of each chunk of `t`, row by row, `chunks` a side.
pub(super) fn chunk_floors(t: &Terrain<'_>, chunks: u32) -> Vec<f32> {
    let span = (CHUNK_TILES * t.samples_per_tile) as usize;
    let side = t.size as usize;
    let scale = t.max_height / 65535.0;
    (0..chunks * chunks)
        .map(|i| {
            let (x, z) = ((i % chunks) as usize, (i / chunks) as usize);
            // The samples along the far edges belong to both neighbours.
            let rows = (z * span).min(side - 1)..=((z + 1) * span).min(side - 1);
            let low = rows
                .flat_map(|row| {
                    let from = (x * span).min(side - 1);
                    let to = ((x + 1) * span).min(side - 1);
                    &t.heights[row * side + from..=row * side + to]
                })
                .min();
            f32::from(low.copied().unwrap_or(0)) * scale
        })
        .collect()
}

impl TerrainGpu {
    /// The lowest ground among the chunks `planes` hold, 0 if they hold
    /// none.
    pub(super) fn floor_in_view(&self, planes: &[Vec4; 6]) -> f32 {
        let size = CHUNK_TILES as f32;
        let n = self.chunks_per_side;
        let low = (self.chunk_floors.iter().enumerate())
            .filter(|&(i, _)| {
                let (x, z) = ((i as u32 % n) as f32, (i as u32 / n) as f32);
                let min = Vec3::new(x * size, 0.0, z * size);
                let max = min + Vec3::new(size, self.max_height + RELIEF_MAX, size);
                aabb_visible(planes, min, max)
            })
            .map(|(_, &low)| low)
            .fold(f32::INFINITY, f32::min);
        if low.is_finite() { low } else { 0.0 }
    }
}
