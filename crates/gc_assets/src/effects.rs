//! The battle effects' picture sheets (`GC_REAL`): animated fire, smoke,
//! dust, bursts, liquids and glass, each 64 pictures on one square map,
//! [`ACROSS`] across and as many down, the first at the top left. The sheets
//! and what their channels hold are described with their sources
//! (`revamp/effects/README.md` in the project's shared folder).
//!
//! The pack holds three tables: [`BOXES_PATH`], the part of every picture
//! that shows, so nothing is drawn (or paid for) round it; and the maps, BC7
//! with their mips down to a block a picture, [`SMALL_PATH`] of [`SMALL`]
//! texels a side and [`LARGE_PATH`] of [`LARGE`].

use alloc::vec::Vec;

use crate::model::Block;
use crate::{Pack, TableError, read_table, table_bytes};

pub const EFFECTS_SCHEMA: u32 = 1;
pub const BOXES_PATH: &str = "effects/boxes";
pub const SMALL_PATH: &str = "effects/small";
pub const LARGE_PATH: &str = "effects/large";

/// Pictures across a sheet, and down.
pub const ACROSS: usize = 8;
/// Pictures in a sheet.
pub const FRAMES: usize = ACROSS * ACROSS;
/// The sides of the two sizes of map.
pub const SMALL: u32 = 1024;
pub const LARGE: u32 = 2048;

/// How a sheet's maps are read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// One map: how bright the flame is, how solid its soot, depth, cover.
    Fire = 0,
    /// Two maps: the light that gets through from six sides, cover, depth.
    Smoke = 1,
    /// The same with the flame's brightness in place of the depth.
    Burst = 2,
    /// One map: which way the surface faces, how thick it is, cover.
    Liquid = 3,
    /// The same with light to add in place of the thickness.
    Glass = 4,
}

/// One sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheet {
    pub name: &'static str,
    pub kind: Kind,
    pub large: bool,
    /// Whether the last picture leads into the first.
    pub loops: bool,
    /// Pictures a second, as it was made.
    pub fps: f32,
    /// Where the ground is, from the picture's lower edge (0) to its upper
    /// one (1); a half for what hangs in the air.
    pub foot: f32,
}

const fn sheet(name: &'static str, kind: Kind, loops: bool, fps: f32, foot: f32) -> Sheet {
    Sheet {
        name,
        kind,
        large: false,
        loops,
        fps,
        foot,
    }
}
const fn large(s: Sheet) -> Sheet {
    Sheet { large: true, ..s }
}

/// Every sheet, in the order the game's `Shape`s name them.
pub const SHEETS: [Sheet; 15] = [
    sheet("fire-small", Kind::Fire, true, 30.0, 0.06),
    large(sheet("fire-building", Kind::Fire, true, 30.0, 0.06)),
    sheet("embers", Kind::Fire, true, 20.0, 0.03),
    large(sheet("smoke-column", Kind::Smoke, true, 24.0, 0.05)),
    sheet("smoke-puff", Kind::Smoke, false, 30.0, 0.5),
    sheet("dust-march", Kind::Smoke, false, 30.0, 0.03),
    sheet("dust-charge", Kind::Smoke, false, 30.0, 0.03),
    sheet("dust-collapse", Kind::Smoke, false, 20.0, 0.15),
    sheet("burst-rocket", Kind::Burst, false, 30.0, 0.5),
    sheet("burst-firepot", Kind::Burst, false, 30.0, 0.15),
    sheet("splash-water", Kind::Liquid, false, 48.0, 0.08),
    sheet("spray-water", Kind::Liquid, false, 48.0, 0.08),
    sheet("splash-acid", Kind::Liquid, false, 36.0, 0.08),
    sheet("blood-hit", Kind::Liquid, false, 60.0, 0.5),
    sheet("glass-break", Kind::Glass, false, 60.0, 0.5),
];

impl Sheet {
    /// The ends of its maps' file names, in layer order.
    pub fn maps(&self) -> &'static [&'static str] {
        match self.kind {
            Kind::Fire => &["fire"],
            Kind::Smoke | Kind::Burst => &["light1", "light2"],
            Kind::Liquid | Kind::Glass => &["normal"],
        }
    }

    pub fn side(&self) -> u32 {
        if self.large { LARGE } else { SMALL }
    }
}

/// The first layer of sheet `i` among the maps of its size.
pub fn first_layer(i: usize) -> usize {
    SHEETS[..i]
        .iter()
        .filter(|s| s.large == SHEETS[i].large)
        .map(|s| s.maps().len())
        .sum()
}

/// How many maps there are of a size.
pub fn layers(large: bool) -> usize {
    SHEETS
        .iter()
        .filter(|s| s.large == large)
        .map(|s| s.maps().len())
        .sum()
}

/// Mips of a map `side` texels square, down to one block a picture.
pub const fn mips_of(side: u32) -> u32 {
    (side / ACROSS as u32).ilog2() - 1
}

/// Blocks in such a map with its mips.
pub fn blocks_of(side: u32) -> usize {
    (0..mips_of(side))
        .map(|m| ((side >> m) / 4).pow(2) as usize)
        .sum()
}

/// The part of a picture that shows: left, top, right and bottom from its
/// top left corner, 255 to its side.
pub type Shown = [u8; 4];

/// The pack, read in place.
#[derive(Clone, Copy)]
pub struct Effects<'a> {
    /// [`FRAMES`] for each sheet.
    pub boxes: &'a [Shown],
    pub small: &'a [Block],
    pub large: &'a [Block],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectsError {
    Missing,
    Table(TableError),
    /// A table is not as long as [`SHEETS`] makes it.
    Length,
}

impl core::fmt::Display for EffectsError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            EffectsError::Missing => write!(f, "the pack lacks an effects table"),
            EffectsError::Table(e) => write!(f, "effects table: {e}"),
            EffectsError::Length => write!(f, "the effects pack does not hold the game's sheets"),
        }
    }
}

impl core::error::Error for EffectsError {}

impl<'a> Effects<'a> {
    pub fn from_pack(pack: &Pack<'a>) -> Result<Effects<'a>, EffectsError> {
        fn table<'a, T: bytemuck::Pod>(
            pack: &Pack<'a>,
            path: &str,
            len: usize,
        ) -> Result<&'a [T], EffectsError> {
            let entry = pack.get_path(path).ok_or(EffectsError::Missing)?;
            let rows = read_table(EFFECTS_SCHEMA, entry.bytes).map_err(EffectsError::Table)?;
            (rows.len() == len)
                .then_some(rows)
                .ok_or(EffectsError::Length)
        }
        Ok(Effects {
            boxes: table(pack, BOXES_PATH, SHEETS.len() * FRAMES)?,
            small: table(pack, SMALL_PATH, layers(false) * blocks_of(SMALL))?,
            large: table(pack, LARGE_PATH, layers(true) * blocks_of(LARGE))?,
        })
    }

    /// The sheets in the whole pack `bytes`, 16-byte aligned.
    pub fn parse(bytes: &'a [u8]) -> Result<Effects<'a>, alloc::string::String> {
        let pack = Pack::parse(bytes).map_err(|e| alloc::format!("effects pack: {e}"))?;
        Effects::from_pack(&pack).map_err(|e| alloc::format!("{e}"))
    }

    /// The pack's bytes.
    pub fn write(&self) -> Vec<u8> {
        let mut pack = crate::PackWriter::new();
        let table = crate::Kind::Table;
        pack.add(BOXES_PATH, table, &table_bytes(EFFECTS_SCHEMA, self.boxes));
        pack.add(SMALL_PATH, table, &table_bytes(EFFECTS_SCHEMA, self.small));
        pack.add(LARGE_PATH, table, &table_bytes(EFFECTS_SCHEMA, self.large));
        pack.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_maps_are_counted_by_size() {
        assert_eq!((layers(false), layers(true)), (19, 3));
        assert_eq!((first_layer(1), first_layer(3)), (0, 1));
        assert_eq!((first_layer(4), first_layer(5)), (2, 4));
        // The smallest mip holds one block a picture.
        for side in [SMALL, LARGE] {
            assert_eq!(side >> (mips_of(side) - 1), 4 * ACROSS as u32);
        }
    }
}
