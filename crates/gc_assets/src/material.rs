//! The materials of a model pack: how big each one's maps are, and what else
//! it carries beside the usual three layers ([`MaterialLayer`](crate::model::MaterialLayer)).
//!
//! `models/materials` holds one [`MaterialRecord`] per material. A pack
//! without the table (every pack baked before it) has only plain materials:
//! three layers of [`TEXTURE_SIZE`] each, back to back.

use alloc::vec::Vec;

use bytemuck::{Pod, Zeroable};

use crate::detail::blocks_per_layer;
use crate::model::{LAYERS_PER_MATERIAL, MAX_MATERIALS, TEXTURE_SIZE};

pub const MATERIALS_PATH: &str = "models/materials";

/// The most texels a side a material's maps may have.
pub const LARGEST_SIDE: u32 = 4096;

/// The material's leaves are cut out of its albedo: that layer's alpha is
/// how much of a texel is leaf rather than the team mask, a texel under
/// [`CUTOFF`] is a hole, and faces show from both sides (without turning
/// their normals for the back). Every mip keeps the same share of leaf.
pub const CUTOUT: u16 = 1;
/// Its vertices' colours are not paint: red, green and blue are the light
/// that reaches the vertex past the model itself (linear, 255 is open sky),
/// and alpha is how far the wind sways it (0 at the root, 255 at the tips).
pub const SHADED: u16 = 2;
/// It has a glass layer, its last ([`MaterialRecord::glass`]). Linear: red
/// is how clear it is, green how thick, blue how bright it is within.
pub const GLASS: u16 = 4;
const FLAGS: u16 = CUTOUT | SHADED | GLASS;

/// The alpha under which a [`CUTOUT`] material is a hole.
pub const CUTOFF: f32 = 0.4;

/// A look a plant's leaves take beside their summer one: another albedo
/// layer for the same mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Season {
    Spring = 0,
    Autumn = 1,
    Winter = 2,
    Snow = 3,
    Charred = 4,
}

impl Season {
    pub const ALL: [Season; 5] = [
        Season::Spring,
        Season::Autumn,
        Season::Winter,
        Season::Snow,
        Season::Charred,
    ];

    pub fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// One material. 12 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Pod, Zeroable)]
pub struct MaterialRecord {
    /// Its first block in the texture table.
    pub first_block: u32,
    /// Texels on a side of each layer: a power of two.
    pub side: u32,
    /// The [`Season`]s it has an albedo layer for ([`Season::bit`]), which
    /// follow the usual three in the seasons' order.
    pub seasons: u16,
    /// [`CUTOUT`], [`SHADED`] and [`GLASS`].
    pub flags: u16,
}

impl MaterialRecord {
    /// The `n`th material of a pack of nothing but plain ones.
    fn plain(n: usize) -> MaterialRecord {
        let mut m = MaterialRecord {
            first_block: 0,
            side: TEXTURE_SIZE,
            seasons: 0,
            flags: 0,
        };
        m.first_block = (n * m.blocks()) as u32;
        m
    }

    /// Whether it is three layers of [`TEXTURE_SIZE`] and nothing more, as
    /// every material was before `models/materials`.
    pub fn is_plain(&self) -> bool {
        self.side == TEXTURE_SIZE && self.seasons == 0 && self.flags == 0
    }

    pub fn layers(&self) -> usize {
        let glass = usize::from(self.flags & GLASS != 0);
        LAYERS_PER_MATERIAL + self.seasons.count_ones() as usize + glass
    }

    /// Blocks in all its layers with their mips.
    pub fn blocks(&self) -> usize {
        self.layers() * blocks_per_layer(self.side)
    }

    /// Which of its layers holds `season`'s albedo, if it has one.
    pub fn season(&self, season: Season) -> Option<usize> {
        let before = (self.seasons & (season.bit() - 1)).count_ones() as usize;
        (self.seasons & season.bit() != 0).then_some(LAYERS_PER_MATERIAL + before)
    }

    /// Which of its layers is its glass, if it has any.
    pub fn glass(&self) -> Option<usize> {
        (self.flags & GLASS != 0).then(|| self.layers() - 1)
    }

    /// Where layer `n` lies in the texture table, mips and all.
    pub fn layer(&self, n: usize) -> core::ops::Range<usize> {
        let len = blocks_per_layer(self.side);
        let first = self.first_block as usize + n * len;
        first..first + len
    }
}

/// How many materials `blocks` blocks of texture hold, if `records` (none in
/// a pack of plain materials) fill them exactly, back to back.
pub(crate) fn count(records: &[MaterialRecord], blocks: usize) -> Option<usize> {
    let n = if records.is_empty() {
        let each = MaterialRecord::plain(0).blocks();
        blocks.is_multiple_of(each).then_some(blocks / each)?
    } else {
        let mut at = 0;
        for r in records {
            let known = r.seasons >> Season::ALL.len() == 0 && r.flags & !FLAGS == 0;
            let sized = r.side.is_power_of_two() && (TEXTURE_SIZE..=LARGEST_SIDE).contains(&r.side);
            if !known || !sized || r.first_block as usize != at {
                return None;
            }
            at += r.blocks();
        }
        (at == blocks).then_some(records.len())?
    };
    (n <= MAX_MATERIALS).then_some(n)
}

/// Material `n` of a pack with these `records`.
pub(crate) fn nth(records: &[MaterialRecord], n: usize) -> MaterialRecord {
    (records.get(n).copied()).unwrap_or_else(|| MaterialRecord::plain(n))
}

/// `records` with every material written out, `have` of them being there.
pub(crate) fn spelled(records: &[MaterialRecord], have: usize) -> Vec<MaterialRecord> {
    (0..have).map(|n| nth(records, n)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn material(side: u32, seasons: u16, first_block: u32) -> MaterialRecord {
        MaterialRecord {
            first_block,
            side,
            seasons,
            flags: 0,
        }
    }

    #[test]
    fn a_pack_without_records_is_of_plain_materials() {
        let each = MaterialRecord::plain(0).blocks();
        assert_eq!(each, crate::model::BLOCKS_PER_MATERIAL);
        assert_eq!(count(&[], 2 * each), Some(2));
        assert_eq!(count(&[], 2 * each + 1), None);
        assert_eq!(count(&[], (MAX_MATERIALS + 1) * each), None);
        let second = nth(&[], 1);
        assert!(second.is_plain());
        assert_eq!(second.layer(2), each + 2 * (each / 3)..2 * each);
    }

    #[test]
    fn records_must_fill_the_texture_table() {
        let first = material(1024, 0, 0);
        let second = material(512, 0, first.blocks() as u32);
        let all = first.blocks() + second.blocks();
        assert_eq!(count(&[first, second], all), Some(2));
        assert_eq!(count(&[first, second], all + 1), None);
        assert_eq!(count(&[second, first], all), None);
        for side in [0, 256, 1000, 8192] {
            let odd = material(side, 0, 0);
            assert_eq!(count(&[odd], 0), None, "{side}");
        }
        let unknown = material(512, 1 << 5, 0);
        assert_eq!(count(&[unknown], unknown.blocks()), None);
    }

    #[test]
    fn seasons_follow_the_usual_layers_in_order() {
        let m = material(1024, Season::Autumn.bit() | Season::Charred.bit(), 0);
        assert_eq!(m.layers(), 5);
        assert_eq!(m.season(Season::Spring), None);
        assert_eq!(m.season(Season::Autumn), Some(3));
        assert_eq!(m.season(Season::Charred), Some(4));
        assert_eq!((m.layer(4).end, m.glass()), (m.blocks(), None));
        let glazed = MaterialRecord { flags: GLASS, ..m };
        assert_eq!((glazed.layers(), glazed.glass()), (6, Some(5)));
        assert_eq!(glazed.season(Season::Charred), Some(4));
    }
}
