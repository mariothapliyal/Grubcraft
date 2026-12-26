//! The families of a model pack: the models that wear the same maps, such as
//! a building with its stages, its broken pieces and its rubble. A family is
//! read, drawn and let go as one, so that a match need hold only the families
//! it shows.

use alloc::vec::Vec;
use core::ops::Range;

use crate::material::MaterialRecord;
use crate::model::{Block, ModelRecord, ModelTables, ModelVertex, Models};

/// A family, and where in its pack what it is made of lies.
#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    /// Its models, by number in the pack, and their records there.
    pub models: Vec<(usize, ModelRecord)>,
    /// The material they wear, if they are not painted in vertex colours (a
    /// model wears no more than one: [`Models::from_pack`]).
    pub material: Option<MaterialRecord>,
}

/// Where the tables of a pack that a family is read from start among its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Places {
    vertices: usize,
    indices: usize,
    textures: usize,
}

impl Places {
    /// Those of `m`, read in place from `bytes`.
    pub fn of(m: &Models<'_>, bytes: &[u8]) -> Places {
        let at = |table: *const u8| table.addr() - bytes.as_ptr().addr();
        Places {
            vertices: at(m.vertices.as_ptr().cast()),
            indices: at(m.indices.as_ptr().cast()),
            textures: at(m.textures.as_ptr().cast()),
        }
    }
}

/// `m`'s models by family, every model in one.
pub fn families(m: &Models<'_>) -> Vec<Family> {
    let mut out: Vec<Family> = Vec::new();
    let mut wearers: Vec<Option<usize>> = alloc::vec![None; m.materials()];
    for (n, r) in m.models.iter().enumerate() {
        let own = &m.vertices[r.first_vertex as usize..][..r.vertex_count as usize];
        let worn = own.iter().find(|v| v.material > 0);
        let worn = worn.map(|v| r.painted_with(v) - 1);
        let family = worn.and_then(|material| wearers[material]);
        let family = family.unwrap_or_else(|| {
            out.push(Family {
                models: Vec::new(),
                material: worn.map(|n| m.material(n)),
            });
            out.len() - 1
        });
        if let Some(material) = worn {
            wearers[material] = Some(family);
        }
        out[family].models.push((n, *r));
    }
    out
}

fn span<T>(from: usize, first: usize, count: usize) -> Range<usize> {
    let at = from + first * size_of::<T>();
    at..at + count * size_of::<T>()
}

impl Family {
    /// The bytes of its pack it is made of.
    pub fn ranges(&self, places: &Places) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        for (_, r) in &self.models {
            let (first, count) = (r.first_vertex as usize, r.vertex_count as usize);
            out.push(span::<ModelVertex>(places.vertices, first, count));
            for [first, count] in r.lods {
                let (first, count) = (first as usize, count as usize);
                out.push(span::<u16>(places.indices, first, count));
            }
        }
        out.extend(self.maps(places));
        out
    }

    /// The bytes its material's maps are.
    fn maps(&self, places: &Places) -> Option<Range<usize>> {
        let m = self.material?;
        let first = m.first_block as usize;
        Some(span::<Block>(places.textures, first, m.blocks()))
    }

    /// The family alone, as tables of its own: its models in their order,
    /// without their moves, and their one material. `bytes` is its pack, of
    /// which only its [`Family::ranges`] need be there. None when the pack is
    /// not the one it was found in.
    pub fn read(&self, places: &Places, bytes: &[u8]) -> Option<ModelTables> {
        fn table<T: bytemuck::AnyBitPattern>(bytes: &[u8], at: Range<usize>) -> Option<&[T]> {
            bytemuck::try_cast_slice(bytes.get(at)?).ok()
        }
        let mut out = ModelTables::default();
        let count = |f: fn(&ModelRecord) -> usize| self.models.iter().map(|(_, r)| f(r)).sum();
        out.vertices
            .reserve_exact(count(|r| r.vertex_count as usize));
        (out.indices).reserve_exact(count(|r| r.lods.iter().map(|l| l[1] as usize).sum()));
        if let (Some(record), Some(at)) = (self.material, self.maps(places)) {
            out.add_material(record, table(bytes, at)?).ok()?;
        }
        for (_, r) in &self.models {
            let mut new = *r;
            new.first_vertex = out.vertices.len() as u32;
            (new.first_material, new.first_clip, new.clip_count) = (0, 0, 0);
            let (first, count) = (r.first_vertex as usize, r.vertex_count as usize);
            let own =
                table::<ModelVertex>(bytes, span::<ModelVertex>(places.vertices, first, count))?;
            out.vertices.extend(own.iter().map(|v| ModelVertex {
                material: v.material.min(1),
                ..*v
            }));
            for lod in &mut new.lods {
                let [first, count] = lod.map(|n| n as usize);
                let own = table::<u16>(bytes, span::<u16>(places.indices, first, count))?;
                if own.iter().any(|&i| u32::from(i) >= r.vertex_count) {
                    return None;
                }
                lod[0] = out.indices.len() as u32;
                out.indices.extend_from_slice(own);
            }
            out.models.push(new);
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::MaterialRecord;
    use crate::model::{BLOCKS_PER_MATERIAL, LODS, NAME_BYTES};
    use bytemuck::Zeroable;

    /// Models of a triangle each, wearing the materials listed (0 none).
    fn tables(worn: &[u8], materials: usize) -> ModelTables {
        let mut t = ModelTables::default();
        for (n, &material) in worn.iter().enumerate() {
            let mut name = [0; NAME_BYTES];
            name[0] = b'a' + n as u8;
            t.models.push(ModelRecord {
                name,
                first_vertex: t.vertices.len() as u32,
                vertex_count: 3,
                lods: [[t.indices.len() as u32, 3]; LODS],
                ..ModelRecord::zeroed()
            });
            t.vertices.extend([0, 1, 2].map(|k| ModelVertex {
                material,
                pos: [n as i16, 0, k],
                ..ModelVertex::zeroed()
            }));
            t.indices.extend([2, 1, 0]);
        }
        for n in 0..materials * BLOCKS_PER_MATERIAL {
            let mut block = Block::zeroed();
            bytemuck::bytes_of_mut(&mut block)[..4].copy_from_slice(&(n as u32).to_le_bytes());
            t.textures.push(block);
        }
        t
    }

    #[test]
    fn models_that_wear_the_same_maps_are_one_family() {
        let t = tables(&[1, 3, 0, 1, 4, 0, 3], 5);
        let all = families(&t.as_models().unwrap());
        let models: Vec<Vec<usize>> = (all.iter())
            .map(|f| f.models.iter().map(|m| m.0).collect())
            .collect();
        assert_eq!(models, [&[0, 3][..], &[1, 6], &[2], &[4], &[5]]);
        let worn = |f: &Family| f.material.map(|m: MaterialRecord| m.first_block as usize);
        let worn: Vec<_> = all.iter().map(worn).collect();
        let at = |n: usize| Some(n * BLOCKS_PER_MATERIAL);
        assert_eq!(worn, [at(0), at(2), None, at(3), None]);
    }

    /// A family read from a pack of which only its own bytes are there is what
    /// it is in the whole pack.
    #[test]
    fn a_family_reads_from_its_own_bytes_alone() {
        let t = tables(&[2, 0, 4, 2], 4);
        let m = t.as_models().unwrap();
        // The tables one after another, as in a pack.
        let mut bytes = alloc::vec![7u8; 16];
        let mut add = |table: &[u8]| {
            let at = bytes.len();
            bytes.extend_from_slice(table);
            bytes.resize(bytes.len().next_multiple_of(16), 7);
            at
        };
        let places = Places {
            vertices: add(bytemuck::cast_slice(m.vertices)),
            indices: add(bytemuck::cast_slice(m.indices)),
            textures: add(bytemuck::cast_slice(m.textures)),
        };
        for family in families(&m) {
            let mut part = alloc::vec![0u128; bytes.len() / 16];
            let part: &mut [u8] = bytemuck::cast_slice_mut(&mut part);
            for r in family.ranges(&places) {
                part[r.clone()].copy_from_slice(&bytes[r]);
            }
            let own = family.read(&places, part).unwrap();
            assert_eq!(own.models.len(), family.models.len());
            for (new, (n, old)) in own.models.iter().zip(&family.models) {
                assert_eq!(new.name, m.models[*n].name);
                let corners = |m: &Models<'_>, r: &ModelRecord| {
                    let vertices = &m.vertices[r.first_vertex as usize..];
                    let corner = |&i: &u16| vertices[usize::from(i)].pos;
                    let own = &m.indices[r.lods[3][0] as usize..][..3];
                    own.iter().map(corner).collect::<Vec<_>>()
                };
                assert_eq!(corners(&own.as_models().unwrap(), new), corners(&m, old));
            }
            let maps = family
                .material
                .map(|r| &m.textures[r.first_block as usize..]);
            let maps = maps.map_or(&[][..], |maps| &maps[..BLOCKS_PER_MATERIAL]);
            let same = own.textures == maps;
            assert!(same, "too many to print");
            // Cut short, it is no family of this pack.
            assert!(family.read(&places, &part[..places.vertices]).is_none());
        }
    }
}
