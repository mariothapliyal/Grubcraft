//! The Ultra ground textures (`assets/terrain-ultra.pak`): the biome roster
//! the terrain shader paints with when the Graphics preset is Ultra, one
//! 1,024 px kit per material, BC7, with a table of what the shader needs to
//! know about each (see `docs/31-surface-detail.md`, "Ultra textures,
//! stage 1"). The game embeds the pack and the renderer uploads it to the GPU
//! only on Ultra.
//!
//! `assets/scenery-ultra.pak` is the same format with [`EXTRA_LAYERS`] more
//! materials (four rock kits and three bark kits, stage 3): the renderer
//! appends them to the same two arrays, as layers [`LAYERS`] and up, so the
//! shader reaches them by layer number and no binding changes.
//!
//! A pack holds two tables:
//!
//! - `ground/textures`: for each of the [`LAYERS`] materials, two layers
//!   ([`GroundArray`]), each [`SIDE`] square with its mips down to one block.
//!   Layers of one array sit next to each other: array A of layer 0, then
//!   layer 1, and so on, then array B the same, so each is one texture array.
//! - `ground/materials`: one [`GroundMaterial`] per material.

use alloc::vec::Vec;

use bytemuck::{Pod, Zeroable};

use crate::model::{BLOCK_SIDE, Block};
use crate::{Pack, TableError, read_table};

/// Bumped whenever the layout or meaning of either table changes.
pub const GROUND_SCHEMA: u32 = 1;
pub const TEXTURES_PATH: &str = "ground/textures";
pub const MATERIALS_PATH: &str = "ground/materials";

/// Side of a layer, in texels.
pub const SIDE: u32 = 1024;
/// Mip levels per layer, down to a single block.
pub const MIPS: u32 = SIDE.ilog2() - BLOCK_SIDE.ilog2() + 1;
/// Blocks in one layer with all its mips.
pub const BLOCKS_PER_LAYER: usize = (4 * ((SIDE / BLOCK_SIDE) as usize).pow(2) - 1) / 3;
/// Materials in a pack: the ground's twelve and Rock035.
pub const LAYERS: usize = 13;
/// Layer of Rock035, the last.
pub const ROCK: usize = LAYERS - 1;
/// Materials in the scenery pack: four rock kits, then three bark kits, which
/// the renderer appends to the ground's arrays (layers 13 to 19).
pub const EXTRA_LAYERS: usize = 7;
/// Rock kits at the head of the scenery pack.
pub const EXTRA_ROCKS: usize = 4;
/// Materials in the faction ground pack (`faction-ground.pak`): three for each
/// faction, in the order Clans, Brood, Concord, Choir, which the renderer
/// appends after the scenery pack's (layers 20 to 31).
pub const FACTION_LAYERS: usize = 12;
pub const NAME_BYTES: usize = 16;

/// The two texture arrays a pack holds, each with a layer per material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroundArray {
    /// sRGB colour, and the height in alpha (linear, 0 to 1 over the
    /// material's 1st to 99th percentile). BC7, `Bc7RgbaUnormSrgb`.
    Albedo = 0,
    /// Linear: the normal's x and y (OpenGL, green up), roughness and
    /// ambient occlusion. BC7, `Bc7RgbaUnorm`.
    Normal = 1,
}

/// What the shader needs to know about one material. 48 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GroundMaterial {
    /// Zero-padded UTF-8.
    pub name: [u8; NAME_BYTES],
    /// Linear mean colour of the albedo as stored: dividing a texel by it
    /// gives the texel's light and dark and its own hue, relative to the
    /// material.
    pub mean: [f32; 3],
    /// How much of the texture's own hue a land-led material keeps (0 is
    /// light and dark only).
    pub chroma: f32,
    /// How much of the material's own colour it has, against the palette's
    /// colour times its ratio (0 palette-led, 1 its own).
    pub own: f32,
    /// Tiles a repeat of the texture covers.
    pub tile: f32,
    /// How strongly the normal map tilts the surface.
    pub normal: f32,
    /// How much its height weighs against the palette's share in a blend.
    pub height_k: f32,
}

impl GroundMaterial {
    pub fn name_str(&self) -> &str {
        let end = self.name.iter().position(|&b| b == 0).unwrap_or(NAME_BYTES);
        core::str::from_utf8(&self.name[..end]).unwrap_or("")
    }

    pub fn name_bytes(name: &str) -> [u8; NAME_BYTES] {
        assert!(name.len() <= NAME_BYTES, "{name} is too long for a name");
        let mut out = [0; NAME_BYTES];
        out[..name.len()].copy_from_slice(name.as_bytes());
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroundError {
    Missing(&'static str),
    Table(&'static str, TableError),
    /// The texture table is not the pack's layers of both arrays, or the
    /// material table not one record a layer.
    BadLength,
}

impl core::fmt::Display for GroundError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            GroundError::Missing(path) => write!(f, "ground pack has no {path}"),
            GroundError::Table(path, e) => write!(f, "{path}: {e}"),
            GroundError::BadLength => {
                write!(f, "ground pack is not whole materials of the size expected")
            }
        }
    }
}

impl core::error::Error for GroundError {}

/// The Ultra ground textures of a pack, borrowed in place.
#[derive(Clone, Copy, Debug)]
pub struct Ground<'a> {
    /// [`BLOCKS_PER_LAYER`] blocks per layer, mip by mip: the albedo array's
    /// layers (one per material), then the normal array's.
    pub textures: &'a [Block],
    pub materials: &'a [GroundMaterial],
}

impl<'a> Ground<'a> {
    /// The ground pack: [`LAYERS`] materials.
    pub fn from_pack(pack: &Pack<'a>) -> Result<Ground<'a>, GroundError> {
        Self::from_pack_of(pack, LAYERS)
    }

    /// The scenery pack: [`EXTRA_LAYERS`] materials.
    pub fn extra_from_pack(pack: &Pack<'a>) -> Result<Ground<'a>, GroundError> {
        Self::from_pack_of(pack, EXTRA_LAYERS)
    }

    /// The faction ground pack: [`FACTION_LAYERS`] materials.
    pub fn factions_from_pack(pack: &Pack<'a>) -> Result<Ground<'a>, GroundError> {
        Self::from_pack_of(pack, FACTION_LAYERS)
    }

    /// A pack of exactly `layers` materials.
    pub fn from_pack_of(pack: &Pack<'a>, layers: usize) -> Result<Ground<'a>, GroundError> {
        let textures_entry = pack
            .get_path(TEXTURES_PATH)
            .ok_or(GroundError::Missing(TEXTURES_PATH))?;
        let textures: &[Block] = read_table(GROUND_SCHEMA, textures_entry.bytes)
            .map_err(|e| GroundError::Table(TEXTURES_PATH, e))?;
        let materials_entry = pack
            .get_path(MATERIALS_PATH)
            .ok_or(GroundError::Missing(MATERIALS_PATH))?;
        let materials: &[GroundMaterial] = read_table(GROUND_SCHEMA, materials_entry.bytes)
            .map_err(|e| GroundError::Table(MATERIALS_PATH, e))?;
        if textures.len() != 2 * layers * BLOCKS_PER_LAYER || materials.len() != layers {
            return Err(GroundError::BadLength);
        }
        Ok(Ground {
            textures,
            materials,
        })
    }

    /// The blocks of one array: a layer per material, mip by mip.
    pub fn array(&self, which: GroundArray) -> &'a [Block] {
        let n = self.materials.len() * BLOCKS_PER_LAYER;
        &self.textures[which as usize * n..][..n]
    }
}

/// The blocks and materials of a ground pack, for writing one.
#[derive(Default)]
pub struct GroundTables {
    pub textures: Vec<Block>,
    pub materials: Vec<GroundMaterial>,
}

impl GroundTables {
    pub fn write(&self, pack: &mut crate::PackWriter) {
        pack.add(
            TEXTURES_PATH,
            crate::Kind::Table,
            &crate::table_bytes(GROUND_SCHEMA, &self.textures),
        );
        pack.add(
            MATERIALS_PATH,
            crate::Kind::Table,
            &crate::table_bytes(GROUND_SCHEMA, &self.materials),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PackWriter, aligned_copy};

    #[test]
    fn a_layer_holds_every_mip() {
        let sum: usize = (0..MIPS)
            .map(|i| ((SIDE >> i) / BLOCK_SIDE).pow(2) as usize)
            .sum();
        assert_eq!(BLOCKS_PER_LAYER, sum);
        assert_eq!(SIDE >> (MIPS - 1), BLOCK_SIDE);
    }

    #[test]
    fn a_material_record_is_48_bytes_and_keeps_its_name() {
        assert_eq!(size_of::<GroundMaterial>(), 48);
        let m = GroundMaterial {
            name: GroundMaterial::name_bytes("meadow"),
            ..Zeroable::zeroed()
        };
        assert_eq!(m.name_str(), "meadow");
    }

    fn read(tables: &GroundTables) -> Result<usize, GroundError> {
        let mut w = PackWriter::new();
        tables.write(&mut w);
        let bytes = w.finish();
        let store = aligned_copy(&bytes);
        let view = &bytemuck::cast_slice::<u128, u8>(&store)[..bytes.len()];
        Ground::from_pack(&Pack::parse(view).unwrap()).map(|g| g.array(GroundArray::Normal).len())
    }

    #[test]
    fn the_scenery_pack_is_the_same_format_with_its_own_count() {
        let mut w = PackWriter::new();
        GroundTables {
            textures: alloc::vec![[3; 16]; 2 * EXTRA_LAYERS * BLOCKS_PER_LAYER],
            materials: alloc::vec![GroundMaterial::zeroed(); EXTRA_LAYERS],
        }
        .write(&mut w);
        let bytes = w.finish();
        let store = aligned_copy(&bytes);
        let view = &bytemuck::cast_slice::<u128, u8>(&store)[..bytes.len()];
        let pack = Pack::parse(view).unwrap();
        let extra = Ground::extra_from_pack(&pack).unwrap();
        assert_eq!(
            extra.array(GroundArray::Albedo).len(),
            EXTRA_LAYERS * BLOCKS_PER_LAYER
        );
        // A scenery pack is not a ground pack, and the other way round.
        assert_eq!(Ground::from_pack(&pack).err(), Some(GroundError::BadLength));
    }

    #[test]
    fn a_ground_pack_reads_back_and_is_checked() {
        let whole = GroundTables {
            textures: alloc::vec![[3; 16]; 2 * LAYERS * BLOCKS_PER_LAYER],
            materials: alloc::vec![GroundMaterial::zeroed(); LAYERS],
        };
        assert_eq!(read(&whole), Ok(LAYERS * BLOCKS_PER_LAYER));
        let short = GroundTables {
            textures: alloc::vec![[3; 16]; BLOCKS_PER_LAYER],
            materials: alloc::vec![GroundMaterial::zeroed(); LAYERS],
        };
        assert_eq!(read(&short), Err(GroundError::BadLength));
        let few = GroundTables {
            textures: whole.textures.clone(),
            materials: alloc::vec![GroundMaterial::zeroed(); 2],
        };
        assert_eq!(read(&few), Err(GroundError::BadLength));
    }
}
