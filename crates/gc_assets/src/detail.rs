//! Shared detail textures: a small set of repeating surface textures (stone,
//! wood, cloth, chitin...) the game layers over the baked atlas of every
//! building and soldier, so close-up surfaces keep fine grain the atlas
//! itself is too coarse to hold (see `docs/31-surface-detail.md`).
//!
//! A detail pack holds one table, `detail/textures`: for each of the
//! [`CLASSES`] classes, [`LAYERS_PER_CLASS`] layers, each [`DETAIL_SIZE`]
//! square and BC7-compressed with its mips down to one block. Both layers
//! are linear:
//!
//! - [`DetailLayer::Albedo`]: rgb modulates the baked colour (0.5 leaves it
//!   as it is, the shader multiplies by twice the value); alpha is cavity
//!   (1 is open, lower darkens).
//! - [`DetailLayer::Relief`]: red and green are a tangent-space normal's x
//!   and y (0.5 is flat), blue is a roughness change (0.5 leaves it), alpha
//!   is height.
//!
//! A model's vertices say which class they wear and how finely it repeats
//! (see [`DetailTag`]), so a model costs no extra texture of its own.
//!
//! The Ultra pack (`assets/detail-ultra.pak`, schema 2) holds the same
//! classes at 512 px, and says so in a table of its own ([`Shape`]) rather
//! than leaving the side and the layers a class has to constants: it also
//! carries a few numbers for each class ([`ClassParams`]) and, per soldier
//! material, a map of which class each texel of the atlas wears
//! ([`Detail::unit_classes`]), which gives units the detail their vertices
//! do not name. The Standard pack stays schema 1.

use alloc::vec::Vec;

pub use crate::model::BLOCK_SIDE;
use crate::model::Block;
use crate::{Pack, TableError, read_table};

/// Bumped whenever the layout or meaning of the table changes.
pub const DETAIL_SCHEMA: u32 = 1;
/// The Ultra pack's: the side and layers per class come from [`SHAPE_PATH`].
pub const ULTRA_SCHEMA: u32 = 2;
pub const TEXTURES_PATH: &str = "detail/textures";
/// Schema 2: one [`Shape`].
pub const SHAPE_PATH: &str = "detail/shape";
/// Schema 2: a [`ClassParams`] for each class, in class order.
pub const PARAMS_PATH: &str = "detail/params";
/// Schema 2: `unit_maps` maps of `unit_side` squared bytes, one a material of
/// the soldier pack.
pub const UNITS_PATH: &str = "detail/units";

/// Side of a detail layer, in texels.
pub const DETAIL_SIZE: u32 = 256;
/// Mip levels per layer, down to a single block.
pub const DETAIL_MIPS: u32 = mips_of(DETAIL_SIZE);
/// Blocks in one layer with all its mips.
pub const BLOCKS_PER_LAYER: usize = blocks_per_layer(DETAIL_SIZE);
/// Side of a layer of the Ultra pack, in texels.
pub const ULTRA_SIZE: u32 = 512;
/// Side of a soldier material's class map, in texels.
pub const UNIT_SIZE: u32 = 256;

/// Mip levels of a layer `side` texels square, down to a single block.
pub const fn mips_of(side: u32) -> u32 {
    side.ilog2() - BLOCK_SIDE.ilog2() + 1
}

/// Blocks in one layer `side` texels square with all its mips (a geometric
/// series, the side being a power of two).
pub const fn blocks_per_layer(side: u32) -> usize {
    (4 * ((side / BLOCK_SIDE) as usize).pow(2) - 1) / 3
}
pub const LAYERS_PER_CLASS: usize = 2;
/// Classes in a pack: [`DetailClass`] 1 to 15 (0 is no detail).
pub const CLASSES: usize = 15;
/// Texture array layers a detail pack uploads.
pub const LAYERS: usize = CLASSES * LAYERS_PER_CLASS;

/// What a class's two layers hold, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailLayer {
    Albedo = 0,
    Relief = 1,
}

/// The surfaces a face can wear. The numbers are what a vertex stores (four
/// bits each); `tools/gc_artbake` and the surface table of the building
/// baker (`design/buildings/source/surfaces.py`) use the same ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum DetailClass {
    Stone = 1,
    Brick = 2,
    Wood = 3,
    Planks = 4,
    Plaster = 5,
    Tile = 6,
    Cloth = 7,
    Leather = 8,
    Iron = 9,
    Bronze = 10,
    Bone = 11,
    Chitin = 12,
    Organic = 13,
    Crystal = 14,
    Earth = 15,
}

/// The classes' names, in number order.
const NAMES: [&str; CLASSES] = [
    "stone", "brick", "wood", "planks", "plaster", "tile", "cloth", "leather", "iron", "bronze",
    "bone", "chitin", "organic", "crystal", "earth",
];

impl DetailClass {
    pub const ALL: [DetailClass; CLASSES] = [
        DetailClass::Stone,
        DetailClass::Brick,
        DetailClass::Wood,
        DetailClass::Planks,
        DetailClass::Plaster,
        DetailClass::Tile,
        DetailClass::Cloth,
        DetailClass::Leather,
        DetailClass::Iron,
        DetailClass::Bronze,
        DetailClass::Bone,
        DetailClass::Chitin,
        DetailClass::Organic,
        DetailClass::Crystal,
        DetailClass::Earth,
    ];

    /// The name the class's source images and the baker's config use.
    pub fn name(self) -> &'static str {
        NAMES[self as usize - 1]
    }

    pub fn from_name(name: &str) -> Option<DetailClass> {
        DetailClass::ALL.into_iter().find(|c| c.name() == name)
    }

    /// The class a vertex's four bits name (0 is none).
    pub fn from_bits(bits: u8) -> Option<DetailClass> {
        DetailClass::ALL
            .get((bits as usize).checked_sub(1)?)
            .copied()
    }

    /// First texture array layer of this class.
    pub fn first_layer(self) -> usize {
        (self as usize - 1) * LAYERS_PER_CLASS
    }
}

/// Repeats across the whole texture atlas for each repeat code, 1 to 15: 2,
/// then half again more at each step (rounded to a tenth).
const TILES: [f32; 15] = [
    2.0, 3.0, 4.5, 6.8, 10.1, 15.2, 22.8, 34.2, 51.3, 76.9, 115.4, 173.1, 259.7, 389.6, 584.4,
];

/// How finely a face's detail repeats: the number of repeats across the
/// whole texture atlas, from a four-bit code. 0 means no detail; codes 1 to
/// 15 run from 2 repeats up by half again each step, to about 584.
pub fn tiles_of(code: u8) -> f32 {
    match code {
        0 => 0.0,
        c => TILES[usize::from(c.min(15)) - 1],
    }
}

/// The code whose repeats are closest (in ratio) to `tiles`; 0 for a
/// non-positive or non-finite number.
pub fn tiles_code(tiles: f32) -> u8 {
    if !tiles.is_finite() || tiles <= 0.0 {
        return 0;
    }
    let off = |t: f32| if t > tiles { t / tiles } else { tiles / t };
    (1..=15u8)
        .min_by(|&a, &b| off(tiles_of(a)).total_cmp(&off(tiles_of(b))))
        .unwrap_or(1)
}

/// What a vertex says about its surface: up to two classes, the share of the
/// second, and how finely the detail repeats. Stored in the two padding
/// bytes of a [`crate::model::ModelVertex`], so models baked before detail
/// existed (which hold 0 and 255) have none: see [`DetailTag::of`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct DetailTag {
    pub class_a: u8,
    pub class_b: u8,
    /// Share of `class_b`, 0 to 15 (0 is all `class_a`).
    pub mix: u8,
    /// See [`tiles_of`].
    pub tiles: u8,
}

impl DetailTag {
    /// The padding byte of the normal: the two classes, four bits each.
    pub fn classes_byte(self) -> u8 {
        self.class_a & 15 | (self.class_b & 15) << 4
    }

    /// The padding byte of the colour: the mix and the repeats.
    pub fn params_byte(self) -> u8 {
        self.mix & 15 | (self.tiles & 15) << 4
    }

    pub fn from_bytes(classes: u8, params: u8) -> DetailTag {
        DetailTag {
            class_a: classes & 15,
            class_b: classes >> 4,
            mix: params & 15,
            tiles: params >> 4,
        }
    }

    /// Whether the surface wears any detail.
    pub fn is_none(self) -> bool {
        self.class_a == 0 || self.tiles == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailError {
    Missing,
    Table(TableError),
    /// The texture table is not [`CLASSES`] whole classes.
    BadTextures,
    /// A schema 2 pack whose shape, parameters or class maps disagree with
    /// each other or with what the game can use.
    BadShape,
}

impl core::fmt::Display for DetailError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            DetailError::Missing => write!(f, "detail pack has no {TEXTURES_PATH}"),
            DetailError::Table(e) => write!(f, "{TEXTURES_PATH}: {e}"),
            DetailError::BadTextures => write!(f, "detail pack is not {CLASSES} whole classes"),
            DetailError::BadShape => write!(f, "detail pack's shape, parameters and maps disagree"),
        }
    }
}

impl core::error::Error for DetailError {}

/// What a schema 2 pack says about its own layout.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Shape {
    /// Side of a layer, in texels (a power of two, at least a block).
    pub side: u32,
    /// Layers a class has (the shader reads two: albedo and relief).
    pub layers_per_class: u32,
    pub classes: u32,
    /// Class maps, one a soldier material from the first.
    pub unit_maps: u32,
    /// Side of a class map, in texels.
    pub unit_side: u32,
    pub reserved: [u32; 3],
}

/// What the Ultra shader needs to know of a class beyond its texels. All of
/// it is chosen when the pack is baked, and the shader takes it from here
/// rather than from a table of its own.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ClassParams {
    /// How deep the relief goes, in repeats (the parallax's reach).
    pub depth: f32,
    /// Courses in a repeat along v (bricks): each is moved along u by a whole
    /// number of `jitter`s of its own, so a wall does not repeat; 0 for none.
    pub rows: f32,
    /// Where in v the first course begins, 0 to 1 of a repeat (at a joint).
    pub phase: f32,
    /// The length of a brick in repeats, the quantum of a course's move (the
    /// bond is kept); 0 for none.
    pub jitter: f32,
    /// How much the colour varies over several repeats, 0 to 1.
    pub vary: f32,
    /// How much of the relief's tilt a face takes.
    pub normal: f32,
    /// Repeats across a soldier's atlas for a unit wearing the class by its
    /// class map (0 when units never wear it).
    pub unit_tiles: f32,
    pub reserved: f32,
}

/// The detail textures of a pack, borrowed in place.
#[derive(Clone, Copy, Debug)]
pub struct Detail<'a> {
    /// Each layer's blocks with all its mips, mip by mip, layer after layer
    /// (`classes * layers_per_class` of them, each [`blocks_per_layer`] of
    /// `side`).
    pub textures: &'a [Block],
    /// Side of a layer, in texels.
    pub side: u32,
    pub layers_per_class: usize,
    /// A [`ClassParams`] for each class; empty in a schema 1 pack.
    pub params: &'a [ClassParams],
    /// The class of each texel of each soldier material's atlas, in the low
    /// four bits (0 is none) and in the high four how strongly it applies
    /// (15 is fully); empty in a schema 1 pack.
    pub unit_classes: &'a [u8],
    pub unit_side: u32,
}

impl<'a> Detail<'a> {
    pub fn from_pack(pack: &Pack<'a>) -> Result<Detail<'a>, DetailError> {
        let entry = pack.get_path(TEXTURES_PATH).ok_or(DetailError::Missing)?;
        let Some(shape) = pack.get_path(SHAPE_PATH) else {
            let textures: &[Block] =
                read_table(DETAIL_SCHEMA, entry.bytes).map_err(DetailError::Table)?;
            if textures.len() != LAYERS * BLOCKS_PER_LAYER {
                return Err(DetailError::BadTextures);
            }
            return Ok(Detail {
                textures,
                side: DETAIL_SIZE,
                layers_per_class: LAYERS_PER_CLASS,
                params: &[],
                unit_classes: &[],
                unit_side: 0,
            });
        };
        let shape: &[Shape] = read_table(ULTRA_SCHEMA, shape.bytes).map_err(DetailError::Table)?;
        let &[shape] = shape else {
            return Err(DetailError::BadShape);
        };
        let textures: &[Block] =
            read_table(ULTRA_SCHEMA, entry.bytes).map_err(DetailError::Table)?;
        let params_entry = pack.get_path(PARAMS_PATH).ok_or(DetailError::Missing)?;
        let params: &[ClassParams] =
            read_table(ULTRA_SCHEMA, params_entry.bytes).map_err(DetailError::Table)?;
        let units_entry = pack.get_path(UNITS_PATH).ok_or(DetailError::Missing)?;
        let unit_classes: &[u8] =
            read_table(ULTRA_SCHEMA, units_entry.bytes).map_err(DetailError::Table)?;
        let side_ok = shape.side.is_power_of_two() && shape.side >= BLOCK_SIDE;
        let unit_ok = shape.unit_maps == 0
            || (shape.unit_side.is_power_of_two()
                && unit_classes.len()
                    == shape.unit_maps as usize * (shape.unit_side as usize).pow(2));
        if !side_ok
            || !unit_ok
            || shape.classes as usize != CLASSES
            || shape.layers_per_class < LAYERS_PER_CLASS as u32
            || params.len() != CLASSES
        {
            return Err(DetailError::BadShape);
        }
        let layers = CLASSES * shape.layers_per_class as usize;
        if textures.len() != layers * blocks_per_layer(shape.side) {
            return Err(DetailError::BadTextures);
        }
        Ok(Detail {
            textures,
            side: shape.side,
            layers_per_class: shape.layers_per_class as usize,
            params,
            unit_classes: if shape.unit_maps == 0 {
                &[]
            } else {
                unit_classes
            },
            unit_side: shape.unit_side,
        })
    }

    /// Mip levels of each layer.
    pub fn mips(&self) -> u32 {
        mips_of(self.side)
    }

    /// Texture array layers the pack uploads.
    pub fn layers(&self) -> usize {
        CLASSES * self.layers_per_class
    }

    /// Soldier materials that have a class map.
    pub fn unit_maps(&self) -> usize {
        if self.unit_side == 0 {
            0
        } else {
            self.unit_classes.len() / (self.unit_side as usize).pow(2)
        }
    }
}

/// What a schema 2 pack holds besides its textures.
#[derive(Default)]
pub struct UltraTables {
    pub side: u32,
    pub layers_per_class: u32,
    pub params: Vec<ClassParams>,
    pub unit_side: u32,
    pub unit_classes: Vec<u8>,
}

/// The blocks of a detail pack, for writing one.
#[derive(Default)]
pub struct DetailTables {
    pub textures: Vec<Block>,
    /// Present for the Ultra pack (schema 2).
    pub ultra: Option<UltraTables>,
}

impl DetailTables {
    pub fn write(&self, pack: &mut crate::PackWriter) {
        let Some(u) = &self.ultra else {
            pack.add(
                TEXTURES_PATH,
                crate::Kind::Table,
                &crate::table_bytes(DETAIL_SCHEMA, &self.textures),
            );
            return;
        };
        let unit_maps = if u.unit_side == 0 {
            0
        } else {
            u.unit_classes.len() / (u.unit_side as usize).pow(2)
        };
        let shape = Shape {
            side: u.side,
            layers_per_class: u.layers_per_class,
            classes: CLASSES as u32,
            unit_maps: unit_maps as u32,
            unit_side: u.unit_side,
            reserved: [0; 3],
        };
        pack.add(
            TEXTURES_PATH,
            crate::Kind::Table,
            &crate::table_bytes(ULTRA_SCHEMA, &self.textures),
        );
        pack.add(
            SHAPE_PATH,
            crate::Kind::Table,
            &crate::table_bytes(ULTRA_SCHEMA, &[shape]),
        );
        pack.add(
            PARAMS_PATH,
            crate::Kind::Table,
            &crate::table_bytes(ULTRA_SCHEMA, &u.params),
        );
        pack.add(
            UNITS_PATH,
            crate::Kind::Table,
            &crate::table_bytes(ULTRA_SCHEMA, &u.unit_classes),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PackWriter, aligned_copy};

    #[test]
    fn a_layer_holds_every_mip() {
        let sum: usize = (0..DETAIL_MIPS)
            .map(|i| ((DETAIL_SIZE >> i) / BLOCK_SIDE).pow(2) as usize)
            .sum();
        assert_eq!(BLOCKS_PER_LAYER, sum);
        assert_eq!(DETAIL_SIZE >> (DETAIL_MIPS - 1), BLOCK_SIDE);
    }

    #[test]
    fn classes_are_numbered_from_one_in_order() {
        for (k, c) in DetailClass::ALL.into_iter().enumerate() {
            assert_eq!(c as usize, k + 1);
            assert_eq!(DetailClass::from_bits(c as u8), Some(c));
            assert_eq!(DetailClass::from_name(c.name()), Some(c));
            assert_eq!(c.first_layer(), k * LAYERS_PER_CLASS);
        }
        assert_eq!(DetailClass::from_bits(0), None);
        assert_eq!(DetailClass::from_bits(16), None);
    }

    #[test]
    fn repeat_codes_round_trip() {
        assert_eq!(tiles_of(0), 0.0);
        assert_eq!(tiles_of(1), 2.0);
        assert!(tiles_of(15) > 500.0 && tiles_of(15) < 650.0);
        for code in 1..=15 {
            assert_eq!(tiles_code(tiles_of(code)), code);
        }
        assert_eq!(tiles_code(0.0), 0);
        assert_eq!(tiles_code(f32::NAN), 0);
        assert_eq!(tiles_code(1.0e6), 15);
        assert_eq!(tiles_code(0.1), 1);
    }

    #[test]
    fn a_tag_survives_its_two_bytes() {
        let tag = DetailTag {
            class_a: 3,
            class_b: 12,
            mix: 7,
            tiles: 9,
        };
        assert_eq!(
            DetailTag::from_bytes(tag.classes_byte(), tag.params_byte()),
            tag
        );
        // Models baked before detail existed: zero and 255.
        assert!(DetailTag::from_bytes(0, 255).is_none());
        assert!(!tag.is_none());
    }

    fn read(tables: &DetailTables) -> Result<usize, DetailError> {
        let mut w = PackWriter::new();
        tables.write(&mut w);
        let bytes = w.finish();
        let store = aligned_copy(&bytes);
        let view = &bytemuck::cast_slice::<u128, u8>(&store)[..bytes.len()];
        Detail::from_pack(&Pack::parse(view).unwrap()).map(|d| d.textures.len())
    }

    #[test]
    fn a_detail_pack_reads_back_and_is_checked() {
        let whole = DetailTables {
            textures: alloc::vec![[3; 16]; LAYERS * BLOCKS_PER_LAYER],
            ..Default::default()
        };
        assert_eq!(read(&whole), Ok(LAYERS * BLOCKS_PER_LAYER));
        let short = DetailTables {
            textures: alloc::vec![[3; 16]; BLOCKS_PER_LAYER],
            ..Default::default()
        };
        assert_eq!(read(&short), Err(DetailError::BadTextures));
    }

    fn ultra(side: u32, lpc: u32, maps: usize, unit_side: u32) -> DetailTables {
        DetailTables {
            textures: alloc::vec![[5; 16]; CLASSES * lpc as usize * blocks_per_layer(side)],
            ultra: Some(UltraTables {
                side,
                layers_per_class: lpc,
                params: alloc::vec![ClassParams::default(); CLASSES],
                unit_side,
                unit_classes: alloc::vec![0x2f; maps * (unit_side as usize).pow(2)],
            }),
        }
    }

    fn read_whole(tables: &DetailTables) -> Result<(u32, usize, usize), DetailError> {
        let mut w = PackWriter::new();
        tables.write(&mut w);
        let bytes = w.finish();
        let store = aligned_copy(&bytes);
        let view = &bytemuck::cast_slice::<u128, u8>(&store)[..bytes.len()];
        Detail::from_pack(&Pack::parse(view).unwrap()).map(|d| (d.side, d.layers(), d.unit_maps()))
    }

    #[test]
    fn a_schema_2_pack_says_its_own_side_and_layers() {
        assert_eq!(read_whole(&ultra(512, 2, 3, 16)), Ok((512, 30, 3)));
        assert_eq!(read_whole(&ultra(64, 3, 0, 0)), Ok((64, 45, 0)));
        // The Standard pack reads as before.
        let standard = DetailTables {
            textures: alloc::vec![[3; 16]; LAYERS * BLOCKS_PER_LAYER],
            ..Default::default()
        };
        assert_eq!(read_whole(&standard), Ok((DETAIL_SIZE, LAYERS, 0)));
    }

    #[test]
    fn a_schema_2_pack_that_disagrees_with_itself_is_refused() {
        // Too few blocks for the side it claims.
        let mut t = ultra(512, 2, 1, 16);
        t.textures.truncate(t.textures.len() - 1);
        assert_eq!(read_whole(&t), Err(DetailError::BadTextures));
        // A side that is not a power of two.
        let mut t = ultra(512, 2, 0, 0);
        t.ultra.as_mut().unwrap().side = 500;
        assert_eq!(read_whole(&t), Err(DetailError::BadShape));
        // Class maps that are not whole maps.
        let mut t = ultra(64, 2, 2, 16);
        t.ultra.as_mut().unwrap().unit_classes.pop();
        assert_eq!(read_whole(&t), Err(DetailError::BadShape));
        // Fewer layers than a class's albedo and relief.
        let mut t = ultra(64, 2, 0, 0);
        t.ultra.as_mut().unwrap().layers_per_class = 1;
        t.textures.truncate(CLASSES * blocks_per_layer(64));
        assert_eq!(read_whole(&t), Err(DetailError::BadShape));
    }
}
