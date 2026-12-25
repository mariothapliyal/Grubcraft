//! The land past the map's edge. The renderer draws ground, woods and water
//! on past it, the map's own seen in a mirror: the join shows no seam and a
//! river runs on. Nothing is stored for it. The shaders read the map's
//! textures mirrored there (`fold_tile` and the like in world.wgsl), and this
//! says which images of the map's pieces stand out there. It fades into the
//! air before it ends (`far_land` in world.wgsl). Nobody can go there, and
//! only the drawing knows of it.

use crate::CHUNK_TILES;

/// Terrain chunks drawn past each edge.
pub(crate) const CHUNKS: u32 = 7;
/// How far the land goes on past each edge, tiles.
pub const LAND_BEYOND: u32 = CHUNKS * CHUNK_TILES;

/// How far it goes past the edge of a map `tiles` a side: a map smaller than
/// `LAND_BEYOND` is seen in the mirror once, no more.
pub fn reach(tiles: u32) -> u32 {
    LAND_BEYOND.min(tiles)
}

/// Terrain chunks drawn past each edge of a map this many chunks a side.
pub(crate) fn chunks(chunks_per_side: u32) -> u32 {
    CHUNKS.min(chunks_per_side)
}

/// Where the square piece of the map at `at` (east, south), `size` a side, is
/// seen on a map `tiles` a side: itself first, then its images past the edges.
pub fn images(at: [f32; 2], size: f32, tiles: f32) -> impl Iterator<Item = ([Image; 2], [f32; 2])> {
    let [east, south] = at.map(|at| along(at, size, tiles));
    south.flat_map(move |(s, z)| east.clone().map(move |(e, x)| ([e, s], [x, z])))
}

/// [`images`] along one axis: the piece itself, then its image in the low and
/// in the high edge, if they start within the land's reach.
fn along(at: f32, size: f32, tiles: f32) -> impl Iterator<Item = (Image, f32)> + Clone {
    let far = reach(tiles as u32) as f32;
    [
        (Image::Own, at),
        (Image::Low, -at - size),
        (Image::High, 2.0 * tiles - at - size),
    ]
    .into_iter()
    .filter(move |&(image, from)| match image {
        Image::Own => true,
        Image::Low => from + size > -far,
        Image::High => from < tiles + far,
    })
}

/// Where on a map `tiles` long the land at `v`, on it or past an edge, is
/// taken from.
pub(crate) fn fold(v: f32, tiles: f32) -> f32 {
    if v < 0.0 {
        -v
    } else if v > tiles {
        2.0 * tiles - v
    } else {
        v
    }
}

/// Which image of the map a piece is seen in, along one axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Image {
    Own,
    Low,
    High,
}

impl Image {
    /// Where the map's `v` lies in this image of a map `tiles` long.
    pub fn place(self, v: f32, tiles: f32) -> f32 {
        match self {
            Image::Own => v,
            Image::Low => -v,
            Image::High => 2.0 * tiles - v,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_by_an_edge_is_seen_on_both_sides_of_it() {
        let seen: Vec<_> = along(0.0, 16.0, 512.0).collect();
        assert_eq!(seen, [(Image::Own, 0.0), (Image::Low, -16.0)]);
        let seen: Vec<_> = along(496.0, 16.0, 512.0).collect();
        assert_eq!(seen, [(Image::Own, 496.0), (Image::High, 512.0)]);
        // One in the middle of a big map is too far from either.
        assert_eq!(along(248.0, 16.0, 512.0).count(), 1);
        // A corner piece has three images.
        assert_eq!(images([0.0, 496.0], 16.0, 512.0).count(), 4);
        // A small map is seen once in each edge, whole.
        assert_eq!(reach(128), 128);
        assert_eq!(along(112.0, 16.0, 128.0).count(), 3);
        // A point keeps its distance from the edge.
        assert_eq!(Image::Low.place(3.0, 512.0), -3.0);
        assert_eq!(Image::High.place(509.0, 512.0), 515.0);
        // And what is seen there is that point's.
        for image in [Image::Own, Image::Low, Image::High] {
            assert_eq!(fold(image.place(3.0, 512.0), 512.0), 3.0);
            assert_eq!(fold(image.place(509.0, 512.0), 512.0), 509.0);
        }
    }
}
