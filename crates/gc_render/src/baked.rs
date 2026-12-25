//! What the renderer works out from a map's ground before it can draw it:
//! the slopes, the occlusion, the water's falls and shores, what grows
//! where. On a big map that is most of a second's work and none of it needs
//! the GPU, so a loading screen's worker does it ([`BakedTerrain::new`]) and
//! [`Renderer::set_terrain`](crate::Renderer::set_terrain) only uploads.

use crate::{CHUNK_TILES, Terrain, chunk_floors, ecology, ground_slopes, look, rock, water_base};
use crate::{real, river_texels, water, water_data};

/// A map's ground, ready to upload.
pub struct BakedTerrain {
    pub(crate) size: u32,
    pub(crate) samples_per_tile: u32,
    /// Tiles a side.
    pub(crate) tiles: u32,
    pub(crate) max_height: f32,
    pub(crate) water_level: f32,
    pub(crate) heights: Vec<u16>,
    /// The ground's slope at each height sample (`ground_slopes`).
    pub(crate) slopes: Vec<[u16; 2]>,
    /// The ground tint; a single clear texel when there is none, which the
    /// shader reads as "plain palette".
    pub(crate) tint: Square<[u8; 4]>,
    /// The cliff mask: a texel per half-tile cell, or one clear texel.
    pub(crate) cliff: Square<u8>,
    /// Ground occlusion, a texel per tile.
    pub(crate) occlusion: Square<u8>,
    /// Each tile's water at its own level (`water_base`), and the river
    /// map's texels for it; both empty when every tile's is the map's.
    pub(crate) water_base: Vec<f32>,
    pub(crate) river: Vec<u8>,
    /// What the water's own surface needs (water.rs), where it is drawn.
    pub(crate) water: Option<water::WaterGround>,
    /// The falls, the current and the distance to the shore.
    pub(crate) water_data: Vec<[u8; 4]>,
    /// What the ground's colour follows: water, hollows, sun, trees.
    pub(crate) ecology: Vec<[u8; 4]>,
    /// The ground's look by tile; a single neutral texel when there is none,
    /// which the shader reads as nothing to look up.
    pub(crate) look: Square<[u8; 4]>,
    /// The lowest ground of each chunk, in tiles.
    pub(crate) chunk_floors: Vec<f32>,
}

/// A square picture, row by row.
pub(crate) struct Square<T> {
    pub(crate) side: u32,
    pub(crate) texels: Vec<T>,
}

impl BakedTerrain {
    /// Work `t` out. `canopy` is how thickly trees stand over each tile, row
    /// by row (a count scaled to the crowns, 8 or more for a full stand),
    /// for the ground's colour: darker, mossier ground under them (High and
    /// Ultra). Empty for a map with no trees.
    pub fn new(t: &Terrain<'_>, canopy: &[u8]) -> BakedTerrain {
        assert_eq!(t.heights.len(), (t.size * t.size) as usize);
        let tiles = (t.size - 1) / t.samples_per_tile;
        // The slow ones side by side.
        std::thread::scope(|s| {
            let ecology = s.spawn(|| {
                let mut texels = ecology::bake(t, tiles);
                ecology::set_canopy(&mut texels, canopy, tiles as usize);
                texels
            });
            let occlusion = s.spawn(|| {
                look::ground_occlusion(t.heights, t.size, t.samples_per_tile, t.max_height)
            });
            let slopes = ground_slopes(t.heights, t.size, t.max_height);
            let water_data = water_data::bake(t, tiles);
            let water_base = water_base(t.water_levels, t.water_level, tiles);
            let join = "a ground bake panicked";
            let (side, texels) = occlusion.join().expect(join);
            BakedTerrain {
                size: t.size,
                samples_per_tile: t.samples_per_tile,
                tiles,
                max_height: t.max_height,
                water_level: t.water_level,
                heights: t.heights.to_vec(),
                slopes,
                tint: square(t.tint, t.tint_side, [0; 4]),
                cliff: cliff_mask(t, tiles),
                occlusion: Square { side, texels },
                river: river_texels(water_base.len(), &water_base, &water::WaterSaid::default()),
                water: real::on().then(|| water::WaterGround::new(t, tiles, &water_base)),
                water_base,
                water_data,
                ecology: ecology.join().expect(join),
                look: square(t.look, tiles, [128, 128, 128, 0]),
                chunk_floors: chunk_floors(t, tiles.div_ceil(CHUNK_TILES)),
            }
        })
    }
}

/// `texels` as a square of `side`, or one `blank` texel when there are none.
fn square(texels: &[[u8; 4]], side: u32, blank: [u8; 4]) -> Square<[u8; 4]> {
    if texels.is_empty() {
        return Square {
            side: 1,
            texels: vec![blank],
        };
    }
    assert_eq!(texels.len(), (side * side) as usize);
    Square {
        side,
        texels: texels.to_vec(),
    }
}

fn cliff_mask(t: &Terrain<'_>, tiles: u32) -> Square<u8> {
    let cells = tiles * 2;
    if t.cliff.is_empty() {
        return Square {
            side: 1,
            texels: vec![0],
        };
    }
    assert_eq!(t.cliff.len(), (cells * cells) as usize);
    Square {
        side: cells,
        texels: rock::cliff_mask(t.cliff, cells as usize),
    }
}
