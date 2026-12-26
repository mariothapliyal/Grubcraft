//! Baked soldier models: skinned meshes (each vertex follows up to four
//! bones), and bone animation rows (see
//! `docs/10-architecture.md#units-instancing-and-vertex-animation-textures`).
//!
//! A model pack holds six tables:
//!
//! - `models/index`: one [`ModelRecord`] per model.
//! - `models/vertices`: every model's [`ModelVertex`]es, back to back.
//! - `models/indices`: `u16` triangle indices, relative to the model's first
//!   vertex; each model has [`LODS`] levels of detail, from full to fewest
//!   triangles.
//! - `models/clips`: one [`ClipRecord`] per animation clip.
//! - `models/bones`: the bone animation texture, [`BONE_TEXELS_PER_ROW`]
//!   texels per row, one row per frame of every clip. Each texel is four
//!   half floats; a bone takes three texels (the rows of a 3 × 4 matrix that
//!   moves a vertex from where it is stored to that frame's pose).
//! - `models/textures`: [`LAYERS_PER_MATERIAL`] texture layers per material,
//!   each [`TEXTURE_SIZE`] square, BC7-compressed (16 bytes per 4 × 4 block
//!   of RGBA texels) with its mips down to one block (see [`MaterialLayer`]).
//!   Models painted in vertex colours have none. Materials of another size
//!   or with more layers are told of in `models/materials`
//!   ([`crate::material`]).
//!
//! A pack may also hold shared skeletons and their moves ([`crate::anim`]);
//! the clips of a model posed from a skeleton name rows of the joint pose
//! table there rather than of `models/bones`.

use alloc::vec::Vec;
use core::fmt;

use bytemuck::{Pod, Zeroable};

use crate::material::{self, MATERIALS_PATH, MaterialRecord};
use crate::{Pack, TableError, read_table};

/// Bumped whenever a record's layout or meaning changes. 2: vertices follow
/// up to four weighted bones and carry a texture coordinate and tangent.
/// 3: textured materials. 4: four levels of detail, BC7 textures.
pub const MODEL_SCHEMA: u32 = 4;
pub const INDEX_PATH: &str = "models/index";
pub const VERTICES_PATH: &str = "models/vertices";
pub const INDICES_PATH: &str = "models/indices";
pub const CLIPS_PATH: &str = "models/clips";
pub const TEXTURES_PATH: &str = "models/textures";
pub const BONES_PATH: &str = "models/bones";

/// Most bones a model may have (one more is added for parts that never move).
/// Room for a full humanoid rig with fingers (the Quaternius rigs have 62);
/// every bone costs every animation frame three texels, used or not.
pub const MAX_BONES: u32 = 63;
/// Bones a vertex may follow.
pub const BONES_PER_VERTEX: usize = 4;
/// Texels in a bone texture row: three per bone, for `MAX_BONES + 1` bones.
pub const BONE_TEXELS_PER_ROW: u32 = 3 * (MAX_BONES + 1);
/// Most bone rows, and most pose rows, a pack (all packs joined) may hold:
/// a soldier instance names its frames in 16 bits.
pub const MAX_ROWS: usize = 1 << 16;
/// Vertex positions are stored in 1/`POSITION_SCALE` tiles.
pub const POSITION_SCALE: f32 = 4096.0;
pub const NAME_BYTES: usize = 24;

/// The detail classes byte of a far mesh's vertex (no surface wears two
/// classes numbered 15): it has no material and is painted in vertex
/// colours. Its colour is the albedo outside the team parts (sRGB), its
/// colour alpha the team parts' grey, `team` their share, `uv` roughness and
/// metal in the first and the emitted light (5, 6 and 5 bits) in the second,
/// and the tangent's last byte the occlusion. Only the older models have
/// any: nothing makes them now.
pub const COARSE_MARK: u8 = 255;

/// Levels of detail per model: full, then fewer triangles at each step.
pub const LODS: usize = 4;

/// Side of a plain material's texture layers, in texels (others say their
/// own, [`MaterialRecord::side`]).
pub const TEXTURE_SIZE: u32 = 512;
/// Texels on a side of a compressed block.
pub const BLOCK_SIDE: u32 = 4;
/// One BC7 block: 4 × 4 RGBA texels in 16 bytes.
pub type Block = [u8; 16];
/// Mip levels per layer, down to a single block (4 × 4).
pub const TEXTURE_MIPS: u32 = TEXTURE_SIZE.ilog2() - BLOCK_SIDE.ilog2() + 1;
/// Blocks in one layer with all its mips (a geometric series, the side
/// being a power of two).
pub const BLOCKS_PER_LAYER: usize = (4 * ((TEXTURE_SIZE / BLOCK_SIDE) as usize).pow(2) - 1) / 3;
pub const LAYERS_PER_MATERIAL: usize = 3;
pub const BLOCKS_PER_MATERIAL: usize = BLOCKS_PER_LAYER * LAYERS_PER_MATERIAL;
/// Most materials a pack may hold. One pack is baked with no more than 255,
/// as a vertex names its material in a byte; packs joined go on past that
/// ([`ModelRecord::first_material`]). At three layers each, 682 fill the
/// 2,048 layers of one texture array on every desktop GPU we target, so more
/// than those need an array for each size of map.
pub const MAX_MATERIALS: usize = 1024;

/// The layers of one material, in order. Normals use the OpenGL convention
/// (green points along +v's bitangent), as glTF does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialLayer {
    /// sRGB base colour; alpha is how much the team colour replaces it.
    AlbedoTeam = 0,
    /// Linear: tangent-space normal x and y (0 to 1 for -1 to 1), ambient
    /// occlusion, roughness.
    NormalAoRough = 1,
    /// sRGB emitted light; alpha (linear) is metalness.
    EmissiveMetal = 2,
}

/// What a clip shows. The game picks clips by kind, never by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ClipKind {
    Idle = 0,
    Walk = 1,
    Run = 2,
    Attack = 3,
    Attack2 = 4,
    Hit = 5,
    Die = 6,
    Cheer = 7,
    Shoot = 8,
    /// Guarding against a blow (a shield raised, or a duck).
    Block = 9,
}

impl ClipKind {
    pub const ALL: [ClipKind; 10] = [
        ClipKind::Idle,
        ClipKind::Walk,
        ClipKind::Run,
        ClipKind::Attack,
        ClipKind::Attack2,
        ClipKind::Hit,
        ClipKind::Die,
        ClipKind::Cheer,
        ClipKind::Shoot,
        ClipKind::Block,
    ];

    pub fn from_u8(v: u8) -> Option<ClipKind> {
        ClipKind::ALL.get(v as usize).copied()
    }

    /// Whether the clip repeats (walking) or plays once and holds (dying).
    pub fn loops(self) -> bool {
        !matches!(self, ClipKind::Die)
    }

    /// What the clip is for, to the move picker.
    pub fn act(self) -> crate::anim::Act {
        use crate::anim::Act;
        match self {
            ClipKind::Idle => Act::Idle,
            ClipKind::Walk => Act::Walk,
            ClipKind::Run => Act::Run,
            ClipKind::Attack | ClipKind::Attack2 => Act::Attack,
            ClipKind::Hit => Act::Hit,
            ClipKind::Die => Act::Death,
            ClipKind::Cheer => Act::Cheer,
            ClipKind::Shoot => Act::Shoot,
            ClipKind::Block => Act::Block,
        }
    }
}

/// One model. 80 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct ModelRecord {
    /// Zero-padded UTF-8.
    pub name: [u8; NAME_BYTES],
    pub first_vertex: u32,
    pub vertex_count: u32,
    /// First index and index count of each level of detail (0 is full).
    pub lods: [[u32; 2]; LODS],
    pub first_clip: u32,
    pub clip_count: u16,
    /// Added to its painted vertices' own `material`, whose byte cannot count
    /// past 255: 0 in every baked pack, and in a joined one for the models
    /// whose number still fits the byte.
    pub first_material: u16,
    /// Height of the rest pose, in tiles.
    pub height: f32,
    pub bones: u32,
}

impl ModelRecord {
    /// A model with one bone and no animation: a building, not a soldier.
    pub fn is_still(&self) -> bool {
        self.bones == 1
    }

    /// The material its painted vertex `v` wears (one whose own `material` is
    /// not 0), plus one
    /// ([`Models::material`] of one less).
    pub fn painted_with(&self, v: &ModelVertex) -> usize {
        usize::from(self.first_material) + usize::from(v.material)
    }

    pub fn name(&self) -> &str {
        name_str(&self.name)
    }

    /// Whether another model took its name ([`ModelTables::append_over`]):
    /// nothing draws it.
    pub fn replaced(&self) -> bool {
        self.name[0] == REPLACED
    }

    /// Whether it is called `name`, without reading its name as text: packs
    /// hold thousands of models, looked through for each of thousands of
    /// names.
    fn is_called(&self, name: &str) -> bool {
        let n = name.len();
        n <= NAME_BYTES
            && self.name[..n] == *name.as_bytes()
            && self.name.get(n).is_none_or(|&b| b == 0)
    }
}

/// What the name of a model another replaced begins with.
const REPLACED: u8 = b'~';

/// A zero-padded UTF-8 name as text (`?` if it is not UTF-8).
pub fn name_str(name: &[u8; NAME_BYTES]) -> &str {
    let len = name.iter().position(|&b| b == 0).unwrap_or(NAME_BYTES);
    core::str::from_utf8(&name[..len]).unwrap_or("?")
}

/// One vertex, following up to four bones. 32 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Pod, Zeroable)]
pub struct ModelVertex {
    /// Rest-pose position in 1/[`POSITION_SCALE`] tiles; x across, y up,
    /// z forward (the way the soldier faces).
    pub pos: [i16; 3],
    /// How much of the team colour replaces the vertex colour (0 to 255).
    pub team: u8,
    /// The material this vertex is painted with, plus one, counted from its
    /// model's [`ModelRecord::first_material`]; 0 means its colour is all in
    /// `color`.
    pub material: u8,
    /// The bones this vertex follows, heaviest first.
    pub bones: [u8; BONES_PER_VERTEX],
    /// Each bone's share of the vertex, summing to 255. Unused slots are 0.
    pub weights: [u8; BONES_PER_VERTEX],
    /// Unit normal scaled to ±127; the fourth byte holds the two detail
    /// classes the surface wears, four bits each (see
    /// [`DetailTag`](crate::detail::DetailTag)). Zero means none.
    pub normal: [i8; 4],
    /// Unit tangent (along the texture's u) scaled to ±127; the fourth byte
    /// is ±127, the handedness of the bitangent. Copied from the source
    /// model; all zero when it has none (generating them comes with normal
    /// maps).
    pub tangent: [i8; 4],
    /// sRGB colour; alpha holds the detail mix (low four bits) and how
    /// finely it repeats (high four), see [`DetailTag`](crate::detail::DetailTag).
    /// Packs baked before detail existed hold 255, which has no classes.
    pub color: [u8; 4],
    /// Texture coordinate, 0 to 65,535 across the texture (coordinates
    /// outside it, for a repeating texture, are clamped for now).
    pub uv: [u16; 2],
}

impl ModelVertex {
    /// A vertex of a far mesh ([`COARSE_MARK`]).
    pub fn is_coarse(&self) -> bool {
        self.material == 0 && self.normal[3] as u8 == COARSE_MARK
    }
}

/// One animation clip. 16 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct ClipRecord {
    pub kind: u8,
    pub _pad: [u8; 3],
    /// Row of the first frame: in the bone texture, or for a model fitted to
    /// a skeleton ([`crate::anim`]) in its skeleton's block of poses.
    pub first_row: u32,
    pub frames: u32,
    /// Frames per second the clip was sampled at.
    pub fps: f32,
}

impl ClipRecord {
    pub fn kind(&self) -> Option<ClipKind> {
        ClipKind::from_u8(self.kind)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelError {
    Missing(&'static str),
    Table(&'static str, TableError),
    /// A model's vertices, indices, clips, bone rows or materials point
    /// outside their tables.
    OutOfRange(usize),
    /// The texture table is not a whole number of materials, or too many.
    BadTextures,
    /// More bone or pose rows than a soldier instance can name.
    TooManyRows,
    Anim(crate::anim::AnimError),
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModelError::Missing(p) => write!(f, "model pack has no {p}"),
            ModelError::Table(p, e) => write!(f, "{p}: {e}"),
            ModelError::OutOfRange(m) => write!(f, "model {m} points outside the pack's tables"),
            ModelError::BadTextures => write!(f, "model pack textures are not whole materials"),
            ModelError::TooManyRows => write!(
                f,
                "model pack has more than {MAX_ROWS} bone or pose rows (an instance names rows in 16 bits)"
            ),
            ModelError::Anim(e) => write!(f, "{e}"),
        }
    }
}

impl core::error::Error for ModelError {}

/// The models in a pack, borrowed in place.
#[derive(Clone, Copy, Debug)]
pub struct Models<'a> {
    pub models: &'a [ModelRecord],
    pub vertices: &'a [ModelVertex],
    pub indices: &'a [u16],
    pub clips: &'a [ClipRecord],
    /// Bone texture texels, four half floats each, row by row.
    pub bones: &'a [[u16; 4]],
    /// Material texture blocks: [`BLOCKS_PER_LAYER`] per layer, mip by mip,
    /// each mip row by row, for plain materials.
    pub textures: &'a [Block],
    /// What each material's textures are; empty when all are plain. Read
    /// them with [`Models::material`]. `textures` may be empty with these
    /// there, when the maps are elsewhere ([`ModelTables::without_maps`]).
    pub materials: &'a [MaterialRecord],
    /// Shared skeletons and moves; empty in packs without them.
    pub anim: crate::anim::Anim<'a>,
}

impl<'a> Models<'a> {
    /// Read and check every table. After this, no record points out of range.
    pub fn from_pack(pack: &Pack<'a>) -> Result<Models<'a>, ModelError> {
        fn table<'a, T: Pod>(pack: &Pack<'a>, path: &'static str) -> Result<&'a [T], ModelError> {
            let entry = pack.get_path(path).ok_or(ModelError::Missing(path))?;
            read_table(MODEL_SCHEMA, entry.bytes).map_err(|e| ModelError::Table(path, e))
        }
        let mut m = Models {
            models: table(pack, INDEX_PATH)?,
            vertices: table(pack, VERTICES_PATH)?,
            indices: table(pack, INDICES_PATH)?,
            clips: table(pack, CLIPS_PATH)?,
            bones: table(pack, BONES_PATH)?,
            textures: table(pack, TEXTURES_PATH)?,
            materials: match pack.get_path(MATERIALS_PATH) {
                Some(_) => table(pack, MATERIALS_PATH)?,
                None => &[],
            },
            anim: Default::default(),
        };
        m.anim = crate::anim::Anim::from_pack(pack, &m).map_err(ModelError::Anim)?;
        let rows = m.bones.len() / BONE_TEXELS_PER_ROW as usize;
        if rows > MAX_ROWS {
            return Err(ModelError::TooManyRows);
        }
        let materials = material::count(m.materials, m.textures.len());
        let materials = materials.ok_or(ModelError::BadTextures)?;
        for (k, r) in m.models.iter().enumerate() {
            let bad = ModelError::OutOfRange(k);
            let verts_end = r.first_vertex as usize + r.vertex_count as usize;
            if verts_end > m.vertices.len()
                || r.vertex_count > u32::from(u16::MAX) + 1
                || r.bones > MAX_BONES + 1
            {
                return Err(bad);
            }
            // Every level has triangles, no more than the level before.
            if r.lods.iter().any(|l| l[1] == 0) || r.lods.windows(2).any(|w| w[1][1] > w[0][1]) {
                return Err(bad);
            }
            for &[first, count] in &r.lods {
                let (first, count) = (first as usize, count as usize);
                let Some(tris) = m.indices.get(first..first + count) else {
                    return Err(bad);
                };
                if count % 3 != 0 || tris.iter().any(|&i| u32::from(i) >= r.vertex_count) {
                    return Err(bad);
                }
            }
            let verts = &m.vertices[r.first_vertex as usize..verts_end];
            // The shader reads the first bone always and stops at the first
            // empty slot, so weights must run heaviest first and sum to 255.
            // A model is drawn with one material, its far meshes with none.
            if verts.iter().any(|v| {
                v.bones.iter().any(|&b| u32::from(b) >= r.bones)
                    || v.weights.iter().map(|&w| u32::from(w)).sum::<u32>() != 255
                    || v.weights.windows(2).any(|w| w[1] > w[0])
                    || v.material > 0 && r.painted_with(v) > materials
                    || (v.material != verts[0].material && !v.is_coarse())
            }) {
                return Err(bad);
            }
            // Each level is drawn by one pipeline: a far mesh, or none of it.
            let mixed = |&[first, count]: &[u32; 2]| {
                let tris = &m.indices[first as usize..(first + count) as usize];
                let far = |i: u16| verts[usize::from(i)].is_coarse();
                tris.iter().any(|&i| far(i) != far(tris[0]))
            };
            if r.lods.iter().any(mixed) {
                return Err(bad);
            }
            let clips_end = r.first_clip as usize + usize::from(r.clip_count);
            let Some(clips) = m.clips.get(r.first_clip as usize..clips_end) else {
                return Err(bad);
            };
            // A model's clips all come from one place: its skeleton's
            // poses if it has one, else its own bone rows.
            let rows = match m.anim.fit(k) {
                Some(fit) => m.anim.skeletons[fit.skeleton as usize].rows as usize,
                None => rows,
            };
            for c in clips {
                if c.kind().is_none()
                    || c.frames == 0
                    || c.fps.is_nan()
                    || c.fps <= 0.0
                    || c.first_row as usize + c.frames as usize > rows
                {
                    return Err(bad);
                }
            }
        }
        Ok(m)
    }

    /// Materials in the texture table.
    pub fn materials(&self) -> usize {
        material::counted(self.materials, self.textures.len())
    }

    /// Material `n` (a vertex's `material` less one).
    pub fn material(&self, n: usize) -> MaterialRecord {
        material::nth(self.materials, n)
    }

    /// Rows in the bone texture.
    pub fn bone_rows(&self) -> u32 {
        self.bones.len() as u32 / BONE_TEXELS_PER_ROW
    }

    pub fn by_name(&self, name: &str) -> Option<usize> {
        self.models.iter().position(|m| m.is_called(name))
    }

    /// A model's vertices but for those of its far meshes, whose poles are
    /// wider than they are: what to measure a model by.
    pub fn close_vertices(&self, model: usize) -> impl Iterator<Item = &'a ModelVertex> {
        let r = &self.models[model];
        let first = r.first_vertex as usize;
        (self.vertices[first..first + r.vertex_count as usize].iter()).filter(|v| !v.is_coarse())
    }

    /// A model's clips.
    pub fn clips_of(&self, model: usize) -> &'a [ClipRecord] {
        let r = &self.models[model];
        &self.clips[r.first_clip as usize..][..usize::from(r.clip_count)]
    }

    /// A model's clip of the given kind, if it has one.
    pub fn clip(&self, model: usize, kind: ClipKind) -> Option<&'a ClipRecord> {
        self.clips_of(model).iter().find(|c| c.kind == kind as u8)
    }

    /// How far ahead of where the pack draws him (tiles, along his facing) a
    /// soldier is drawn, so that he stands on his position. The baker centres
    /// a model on its rest pose's bounds, weapon and all, so a man holding a
    /// spear forward is baked up to three quarters of a tile behind his
    /// position. A fighting model fitted to a skeleton stands on the
    /// skeleton's origin, his feet, and is moved so they are drawn at his
    /// position. That holds only where his feet are what he stands on: the
    /// origin lies within [`FEET_NEAR`] of the middle of where the rest pose
    /// touches the ground. Not for beasts and carts whose skeletons sit far
    /// from their legs. Not for a model with parts on the still bone either,
    /// since those do not follow the skeleton. 0 for the rest. Sideways
    /// offsets stay as baked.
    pub fn feet_shift(&self, model: usize) -> f32 {
        let (Some(r), Some(fit)) = (self.models.get(model), self.anim.fit(model)) else {
            return 0.0;
        };
        let Some(pre) = self.anim.fixes.get(fit.first_fix as usize) else {
            return 0.0;
        };
        if self.clip(model, ClipKind::Attack).is_none() {
            return 0.0;
        }
        let Some(vs) = self
            .vertices
            .get(r.first_vertex as usize..)
            .and_then(|v| v.get(..r.vertex_count as usize))
        else {
            return 0.0;
        };
        let still = r.bones.saturating_sub(1);
        let on_still = |v: &ModelVertex| {
            v.bones
                .iter()
                .zip(v.weights)
                .any(|(&b, w)| w > 0 && u32::from(b) == still)
        };
        if vs.iter().any(on_still) {
            return 0.0;
        }
        let low = r.height * POSITION_SCALE * GROUND_SHARE;
        let (sum, n) = vs
            .iter()
            .filter(|v| !v.is_coarse() && f32::from(v.pos[1]) < low)
            .fold((0.0, 0u32), |(sum, n), v| {
                (sum + f32::from(v.pos[2]), n + 1)
            });
        if n == 0 {
            return 0.0;
        }
        let ground = sum / n as f32 / POSITION_SCALE;
        let feet = pre[11];
        if (ground - feet).abs() > FEET_NEAR {
            return 0.0;
        }
        -feet
    }
}

/// The share of a model's height its rest pose's lowest vertices lie
/// within: where it touches the ground ([`Models::feet_shift`]).
const GROUND_SHARE: f32 = 0.04;
/// How near the middle of where a model touches the ground its skeleton's
/// origin must lie (tiles) for the model to stand on it.
pub const FEET_NEAR: f32 = 0.2;

/// Everything a model pack holds, for writing one.
#[derive(Default)]
pub struct ModelTables {
    pub models: Vec<ModelRecord>,
    pub vertices: Vec<ModelVertex>,
    pub indices: Vec<u16>,
    pub clips: Vec<ClipRecord>,
    pub bones: Vec<[u16; 4]>,
    pub textures: Vec<Block>,
    /// As [`Models::materials`]: empty while every material is plain.
    pub materials: Vec<MaterialRecord>,
    pub anim: crate::anim::AnimTables,
    /// Leave `textures` empty and only write out in `materials` what would
    /// be in them, for a joining whose maps go to the GPU a pack at a time.
    /// Such tables are not a pack's: [`ModelTables::write`] is not for them.
    pub without_maps: bool,
}

impl ModelTables {
    /// Add every model of `m` after the ones already here, with its clips,
    /// bone rows, materials, skeletons and moves (used to join the soldier
    /// pack and the building packs into the one the game embeds).
    pub fn append(&mut self, m: &Models<'_>) -> Result<(), ModelError> {
        if self.materials() + m.materials() > MAX_MATERIALS {
            return Err(ModelError::BadTextures);
        }
        let (vertices, indices, clips) = (
            self.vertices.len() as u32,
            self.indices.len() as u32,
            self.clips.len() as u32,
        );
        let (rows, materials, first_model) = (
            (self.bones.len() / BONE_TEXELS_PER_ROW as usize) as u32,
            self.materials(),
            self.models.len() as u32,
        );
        // Bone rows move along; a fitted model's rows count from its
        // skeleton's block, which moves as a whole.
        let mut offset = alloc::vec![rows; m.clips.len()];
        for fit in m.anim.fits {
            let r = &m.models[fit.model as usize];
            offset[r.first_clip as usize..][..usize::from(r.clip_count)].fill(0);
        }
        self.models.extend(m.models.iter().map(|r| {
            let mut r = *r;
            r.first_vertex += vertices;
            r.first_clip += clips;
            for lod in &mut r.lods {
                lod[0] += indices;
            }
            r
        }));
        // Its materials come after those here: counted on in the vertices'
        // bytes while they fit, in the model's record when they do not.
        self.vertices.extend_from_slice(m.vertices);
        for r in &mut self.models[first_model as usize..] {
            let verts = &mut self.vertices[r.first_vertex as usize..][..r.vertex_count as usize];
            let most = verts.iter().map(|v| usize::from(v.material)).max();
            let most = most.unwrap_or(0);
            if most == 0 {
                continue;
            }
            if r.first_material == 0 && most + materials <= usize::from(u8::MAX) {
                for v in verts.iter_mut().filter(|v| v.material > 0) {
                    v.material += materials as u8;
                }
            } else {
                r.first_material += materials as u16;
            }
        }
        self.indices.extend_from_slice(m.indices);
        self.clips
            .extend(m.clips.iter().zip(offset).map(|(c, o)| ClipRecord {
                first_row: c.first_row + o,
                ..*c
            }));
        self.bones.extend_from_slice(m.bones);
        if self.without_maps || !(self.materials.is_empty() && m.materials.is_empty()) {
            let blocks = match self.materials.last() {
                Some(r) => r.first_block + r.blocks() as u32,
                None => self.textures.len() as u32,
            };
            self.materials = material::spelled(&self.materials, materials);
            let theirs = material::spelled(m.materials, m.materials());
            (self.materials).extend(theirs.into_iter().map(|r| MaterialRecord {
                first_block: r.first_block + blocks,
                ..r
            }));
        }
        if !self.without_maps {
            self.textures.extend_from_slice(m.textures);
        }
        self.anim
            .append(&m.anim, first_model)
            .map_err(ModelError::Anim)?;
        Ok(())
    }

    /// Add the model `r` of `m` alone, with the materials it wears and none
    /// of its clips: what a drawing that only stands needs of it. Its
    /// vertices name their materials in their own bytes, so the tables hold
    /// at most 255.
    pub fn append_still(&mut self, m: &Models<'_>, r: &ModelRecord) -> Result<(), ModelError> {
        let first = self.vertices.len();
        let own = &m.vertices[r.first_vertex as usize..][..r.vertex_count as usize];
        let mut here = alloc::collections::BTreeMap::new();
        for v in own {
            let mut v = *v;
            if v.material > 0 {
                let n = r.painted_with(&v) - 1;
                if let alloc::collections::btree_map::Entry::Vacant(e) = here.entry(n) {
                    let record = m.material(n);
                    let blocks = &m.textures[record.first_block as usize..][..record.blocks()];
                    let at = self.add_material(record, blocks)?;
                    e.insert(u8::try_from(at + 1).map_err(|_| ModelError::BadTextures)?);
                }
                v.material = here[&n];
            }
            self.vertices.push(v);
        }
        let mut new = *r;
        new.first_vertex = first as u32;
        (new.first_material, new.first_clip, new.clip_count) = (0, 0, 0);
        for lod in &mut new.lods {
            let [at, n] = lod.map(|k| k as usize);
            lod[0] = self.indices.len() as u32;
            self.indices.extend_from_slice(&m.indices[at..at + n]);
        }
        self.models.push(new);
        Ok(())
    }

    /// Add every model of `m`, as [`ModelTables::append`] does, in place of
    /// those here with the same names: the old ones stay in the tables, for
    /// what other models share with them, under names nothing looks for.
    pub fn append_over(&mut self, m: &Models<'_>) -> Result<(), ModelError> {
        let old = self.models.len();
        self.append(m)?;
        for r in &mut self.models[..old] {
            if m.models.iter().any(|new| new.name == r.name) {
                r.name[0] = REPLACED;
            }
        }
        Ok(())
    }

    /// The tables as a pack of them would be read. What was appended was
    /// checked when it was read, so only what joining can break is here.
    pub fn as_models(&self) -> Result<Models<'_>, ModelError> {
        if self.bones.len() / BONE_TEXELS_PER_ROW as usize > MAX_ROWS {
            return Err(ModelError::TooManyRows);
        }
        Ok(Models {
            models: &self.models,
            vertices: &self.vertices,
            indices: &self.indices,
            clips: &self.clips,
            bones: &self.bones,
            textures: &self.textures,
            materials: &self.materials,
            anim: self.anim.as_anim(),
        })
    }

    /// Materials in the texture table.
    pub fn materials(&self) -> usize {
        material::counted(&self.materials, self.textures.len())
    }

    /// Add a material whose layers' blocks are `blocks`, and say which it is.
    /// Its `first_block` is filled in.
    pub fn add_material(
        &mut self,
        mut record: MaterialRecord,
        blocks: &[Block],
    ) -> Result<usize, ModelError> {
        let n = self.materials();
        if record.blocks() != blocks.len() || n >= MAX_MATERIALS {
            return Err(ModelError::BadTextures);
        }
        if !(self.materials.is_empty() && record.is_plain()) {
            record.first_block = self.textures.len() as u32;
            self.materials = material::spelled(&self.materials, n);
            self.materials.push(record);
        }
        self.textures.extend_from_slice(blocks);
        Ok(n)
    }

    pub fn write(&self, pack: &mut crate::PackWriter) {
        use crate::{Kind, table_bytes};
        pack.add(
            INDEX_PATH,
            Kind::Table,
            &table_bytes(MODEL_SCHEMA, &self.models),
        );
        pack.add(
            VERTICES_PATH,
            Kind::Table,
            &table_bytes(MODEL_SCHEMA, &self.vertices),
        );
        pack.add(
            INDICES_PATH,
            Kind::Table,
            &table_bytes(MODEL_SCHEMA, &self.indices),
        );
        pack.add(
            CLIPS_PATH,
            Kind::Table,
            &table_bytes(MODEL_SCHEMA, &self.clips),
        );
        pack.add(
            BONES_PATH,
            Kind::Table,
            &table_bytes(MODEL_SCHEMA, &self.bones),
        );
        pack.add(
            TEXTURES_PATH,
            Kind::Table,
            &table_bytes(MODEL_SCHEMA, &self.textures),
        );
        // Left out when it would say nothing, so that packs of plain
        // materials are what they always were.
        if !self.materials.is_empty() {
            pack.add(
                MATERIALS_PATH,
                Kind::Table,
                &table_bytes(MODEL_SCHEMA, &self.materials),
            );
        }
        self.anim.write(pack);
    }
}

/// Half-float bits for an `f32` (round to nearest; overflow becomes
/// infinity, tiny values become zero).
pub fn f16_bits(v: f32) -> u16 {
    let x = v.to_bits();
    let sign = ((x >> 16) & 0x8000) as u16;
    let exp = ((x >> 23) & 0xff) as i32;
    let mant = x & 0x7f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if mant != 0 { 0x200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 0x1f {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        // Subnormal half.
        let m = (mant | 0x80_0000) >> (1 - e);
        let rounded = (m + 0x1000) >> 13;
        return sign | rounded as u16;
    }
    let rounded = (((e as u32) << 10) | (mant >> 13)) + ((mant >> 12) & 1);
    sign | rounded as u16
}

/// The `f32` value of half-float bits.
pub fn f16_value(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((h >> 10) & 0x1f);
    let mant = f32::from(h & 0x3ff);
    match exp {
        0 => sign * mant * (1.0 / (1u32 << 24) as f32),
        0x1f => {
            if mant == 0.0 {
                sign * f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => {
            let scale = if exp >= 15 {
                (1u32 << (exp - 15)) as f32
            } else {
                1.0 / (1u32 << (15 - exp)) as f32
            };
            sign * (1.0 + mant / 1024.0) * scale
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PackWriter;

    #[test]
    fn halves_round_trip() {
        for v in [0.0f32, 1.0, -1.0, 0.5, 2.75, -0.333, 1e-3, 1000.0, 65504.0] {
            let back = f16_value(f16_bits(v));
            assert!((back - v).abs() <= v.abs() * 1e-3 + 1e-6, "{v} -> {back}");
        }
        assert_eq!(f16_bits(1.0), 0x3c00);
        assert_eq!(f16_bits(-2.0), 0xc000);
        assert!(f16_value(f16_bits(1e9)).is_infinite());
    }

    #[test]
    fn a_layer_holds_every_mip() {
        let sum: usize = (0..TEXTURE_MIPS)
            .map(|i| ((TEXTURE_SIZE >> i) / BLOCK_SIDE).pow(2) as usize)
            .sum();
        assert_eq!(BLOCKS_PER_LAYER, sum);
        assert_eq!(TEXTURE_SIZE >> (TEXTURE_MIPS - 1), BLOCK_SIDE);
    }

    #[test]
    fn record_sizes_are_stable() {
        assert_eq!(size_of::<ModelRecord>(), 80);
        assert_eq!(size_of::<ModelVertex>(), 32);
        assert_eq!(size_of::<ClipRecord>(), 16);
    }

    fn one_model() -> ModelTables {
        let mut name = [0; NAME_BYTES];
        name[..4].copy_from_slice(b"test");
        let v = ModelVertex {
            normal: [0, 127, 0, 0],
            color: [255; 4],
            weights: [255, 0, 0, 0],
            ..Zeroable::zeroed()
        };
        ModelTables {
            models: alloc::vec![ModelRecord {
                name,
                first_vertex: 0,
                vertex_count: 3,
                lods: [[0, 3]; LODS],
                first_clip: 0,
                clip_count: 1,
                first_material: 0,
                height: 1.0,
                bones: 1,
            }],
            vertices: alloc::vec![v; 3],
            indices: alloc::vec![0, 1, 2],
            clips: alloc::vec![ClipRecord {
                kind: ClipKind::Walk as u8,
                _pad: [0; 3],
                first_row: 0,
                frames: 2,
                fps: 10.0,
            }],
            bones: alloc::vec![[0; 4]; 2 * BONE_TEXELS_PER_ROW as usize],
            textures: Vec::new(),
            materials: Vec::new(),
            anim: Default::default(),
            without_maps: false,
        }
    }

    #[test]
    fn a_joining_without_maps_has_the_same_records() {
        let mut plain = one_model();
        plain.textures = alloc::vec![[7; 16]; BLOCKS_PER_MATERIAL];
        let mut big = one_model();
        let record = MaterialRecord {
            side: 1024,
            flags: material::HALF_GLOW,
            ..Zeroable::zeroed()
        };
        big.add_material(record, &alloc::vec![[9; 16]; record.blocks()])
            .unwrap();
        for part in [&mut plain, &mut big] {
            part.vertices.iter_mut().for_each(|v| v.material = 1);
        }
        let mut whole = ModelTables::default();
        let mut bare = ModelTables {
            without_maps: true,
            ..Default::default()
        };
        for part in [&plain, &plain, &one_model(), &big, &plain] {
            for to in [&mut whole, &mut bare] {
                parsed(part, |m| to.append(&m.unwrap()).unwrap());
            }
        }
        assert!(bare.textures.is_empty());
        let (whole, bare) = (whole.as_models().unwrap(), bare.as_models().unwrap());
        assert_eq!((whole.materials(), bare.materials()), (4, 4));
        for n in 0..4 {
            assert_eq!(whole.material(n), bare.material(n));
        }
        assert_eq!(whole.models, bare.models);
        assert_eq!(
            bytemuck::cast_slice::<_, u8>(whole.vertices),
            bytemuck::cast_slice::<_, u8>(bare.vertices)
        );
    }

    #[test]
    fn a_model_taken_alone_keeps_its_own_materials() {
        let mut two = one_model();
        two.models.push(ModelRecord {
            first_vertex: two.vertices.len() as u32,
            ..two.models[0]
        });
        two.models[1].name[0] = b'b';
        let all = two.vertices.clone();
        two.vertices.extend(all);
        two.textures = alloc::vec![[3; 16]; BLOCKS_PER_MATERIAL];
        two.textures
            .extend(alloc::vec![[5; 16]; BLOCKS_PER_MATERIAL]);
        let half = two.vertices.len() / 2;
        for (n, v) in two.vertices.iter_mut().enumerate() {
            v.material = if n < half { 1 } else { 2 };
        }
        let mut alone = ModelTables::default();
        parsed(&two, |m| {
            let m = m.unwrap();
            alone.append_still(&m, &m.models[1]).unwrap();
        });
        let m = alone.as_models().unwrap();
        assert_eq!((m.models.len(), m.materials()), (1, 1));
        assert_eq!(m.models[0].name(), "best");
        assert!(m.vertices.iter().all(|v| v.material == 1));
        assert!(m.textures.iter().all(|b| b[0] == 5));
        assert_eq!(m.indices.len(), one_model().indices.len() * LODS);
    }

    #[test]
    fn a_model_appended_over_another_takes_its_name() {
        let mut other = one_model();
        other.models[0].name[0] = b'b';
        let mut joined = ModelTables::default();
        for part in [&one_model(), &other] {
            parsed(part, |m| joined.append(&m.unwrap()).unwrap());
        }
        parsed(&one_model(), |m| joined.append_over(&m.unwrap()).unwrap());
        let m = joined.as_models().unwrap();
        let names: Vec<&str> = m.models.iter().map(ModelRecord::name).collect();
        assert_eq!(names, ["~est", "best", "test"]);
        assert_eq!(m.by_name("test"), Some(2));
    }

    #[test]
    fn packs_join_with_their_tables_moved_up() {
        let mut textured = one_model();
        for v in &mut textured.vertices {
            v.material = 1;
        }
        textured.textures = alloc::vec![[7; 16]; BLOCKS_PER_MATERIAL];
        let mut joined = ModelTables::default();
        for part in [&textured, &one_model(), &textured] {
            parsed(part, |m| joined.append(&m.unwrap()).unwrap());
        }
        parsed(&joined, |m| {
            let m = m.unwrap();
            assert_eq!((m.models.len(), m.materials(), m.bone_rows()), (3, 2, 6));
            let last = m.models[2];
            assert_eq!((last.first_vertex, last.first_clip), (6, 2));
            assert_eq!(last.lods[0], [6, 3]);
            assert_eq!(m.clips[2].first_row, 4);
            let material = |k: usize| m.vertices[m.models[k].first_vertex as usize].material;
            assert_eq!([material(0), material(1), material(2)], [1, 0, 2]);
        });
    }

    #[test]
    fn a_joined_pack_holds_more_materials_than_a_vertex_can_name() {
        let mut painted = one_model();
        painted.vertices.iter_mut().for_each(|v| v.material = 1);
        painted.textures = alloc::vec![[7; 16]; BLOCKS_PER_MATERIAL];
        let mut many = ModelTables::default();
        for _ in 0..254 {
            parsed(&painted, |m| many.append(&m.unwrap()).unwrap());
        }
        // Joined on, and the join joined on again.
        for (part, next) in [(&painted, 255), (&painted, 256), (&painted, 257)] {
            parsed(part, |m| many.append(&m.unwrap()).unwrap());
            let r = many.models.last().unwrap();
            assert_eq!(r.painted_with(many.vertices.last().unwrap()), next);
            assert_eq!(r.first_material == 0, next == 255);
        }
        let mut twice = ModelTables::default();
        parsed(&painted, |m| twice.append(&m.unwrap()).unwrap());
        parsed(&many, |m| twice.append(&m.unwrap()).unwrap());
        parsed(&twice, |m| {
            let m = m.unwrap();
            assert_eq!(m.materials(), 258);
            for (k, r) in m.models.iter().enumerate() {
                assert_eq!(r.painted_with(&m.vertices[k * 3]), k + 1);
            }
        });
        twice.models[257].first_material += 1;
        parsed(&twice, |m| {
            assert_eq!(m.err(), Some(ModelError::OutOfRange(257)));
        });
    }

    #[test]
    fn packs_of_plain_and_sized_materials_join() {
        let painted = |side: u32, flags: u16| {
            let record = MaterialRecord {
                first_block: 0,
                side,
                seasons: 0,
                flags,
            };
            let mut t = one_model();
            let fill = [side as u8 | 7; 16];
            t.add_material(record, &alloc::vec![fill; record.blocks()])
                .unwrap();
            t.vertices.iter_mut().for_each(|v| v.material = 1);
            t
        };
        let plain = painted(TEXTURE_SIZE, 0);
        assert!(plain.materials.is_empty());
        let (big, cut) = (painted(1024, 0), painted(TEXTURE_SIZE, material::CUTOUT));
        for order in [[&plain, &big, &cut], [&cut, &plain, &big]] {
            let mut joined = ModelTables::default();
            for part in order {
                parsed(part, |m| joined.append(&m.unwrap()).unwrap());
            }
            parsed(&joined, |m| {
                let m = m.unwrap();
                assert_eq!(m.materials(), 3);
                for (k, part) in order.iter().enumerate() {
                    assert_eq!(usize::from(m.vertices[k * 3].material), k + 1);
                    let (now, own) = (m.material(k), material::nth(&part.materials, 0));
                    assert_eq!((now.side, now.flags), (own.side, own.flags));
                    let whole = now.layer(0).start..now.layer(2).end;
                    assert_eq!(m.textures[whole], part.textures[..]);
                }
            });
        }
        let mut short = big;
        short.textures.pop();
        parsed(&short, |m| {
            assert_eq!(m.err(), Some(ModelError::BadTextures));
        });
    }

    fn parsed<R>(tables: &ModelTables, f: impl FnOnce(Result<Models<'_>, ModelError>) -> R) -> R {
        let mut w = PackWriter::new();
        tables.write(&mut w);
        let bytes = w.finish();
        let mut store = alloc::vec![0u128; bytes.len().div_ceil(16)];
        bytemuck::cast_slice_mut::<u128, u8>(&mut store)[..bytes.len()].copy_from_slice(&bytes);
        let view = &bytemuck::cast_slice::<u128, u8>(&store)[..bytes.len()];
        f(Models::from_pack(&Pack::parse(view).unwrap()))
    }

    #[test]
    fn a_model_pack_reads_back_and_is_checked() {
        let t = one_model();
        parsed(&t, |m| {
            let m = m.unwrap();
            assert_eq!(m.by_name("test"), Some(0));
            assert_eq!(m.bone_rows(), 2);
            assert_eq!(m.clip(0, ClipKind::Walk).unwrap().frames, 2);
            assert!(m.clip(0, ClipKind::Die).is_none());
        });
        let mut bad = one_model();
        bad.indices[2] = 3;
        parsed(&bad, |m| {
            assert_eq!(m.err(), Some(ModelError::OutOfRange(0)));
        });
        let mut bad = one_model();
        bad.models[0].lods[3] = [0, 0];
        parsed(&bad, |m| {
            assert_eq!(m.err(), Some(ModelError::OutOfRange(0)));
        });
        let mut bad = one_model();
        bad.indices.extend_from_slice(&[0, 2, 1]);
        bad.models[0].lods[2] = [0, 6];
        parsed(&bad, |m| {
            assert_eq!(m.err(), Some(ModelError::OutOfRange(0)));
        });
        let mut bad = one_model();
        bad.clips[0].frames = 3;
        parsed(&bad, |m| {
            assert_eq!(m.err(), Some(ModelError::OutOfRange(0)));
        });
        let mut bad = one_model();
        bad.vertices[1].bones = [0, 1, 0, 0];
        bad.vertices[1].weights = [200, 55, 0, 0];
        parsed(&bad, |m| {
            assert_eq!(m.err(), Some(ModelError::OutOfRange(0)));
        });
        let mut bad = one_model();
        bad.vertices[1].bones = [0, 9, 0, 0];
        parsed(&bad, |m| {
            assert_eq!(m.err(), Some(ModelError::OutOfRange(0)));
        });
        let mut bad = one_model();
        bad.vertices[1].material = 1;
        parsed(&bad, |m| {
            assert_eq!(m.err(), Some(ModelError::OutOfRange(0)));
        });
        let mut mixed = one_model();
        mixed.vertices[1].material = 1;
        mixed.textures = alloc::vec![[0; 16]; BLOCKS_PER_MATERIAL];
        parsed(&mixed, |m| {
            assert_eq!(m.err(), Some(ModelError::OutOfRange(0)));
        });
        let mut fine = mixed;
        for v in &mut fine.vertices {
            v.material = 1;
        }
        parsed(&fine, |m| assert_eq!(m.unwrap().materials(), 1));
        // Its last level may be a far mesh, but not in part.
        for (whole, last) in [(true, 5), (false, 0)] {
            let mut far = one_model();
            far.textures = alloc::vec![[0; 16]; BLOCKS_PER_MATERIAL];
            let mut v = far.vertices[0];
            v.normal[3] = COARSE_MARK as i8;
            far.vertices.iter_mut().for_each(|v| v.material = 1);
            far.vertices.extend([v; 3]);
            far.models[0].vertex_count = 6;
            far.models[0].lods[3] = [3, 3];
            far.indices.extend([3, 4, last]);
            parsed(&far, |m| assert_eq!(m.is_ok(), whole));
        }
        let mut bad = one_model();
        bad.textures = alloc::vec![[0; 16]; BLOCKS_PER_LAYER];
        parsed(&bad, |m| assert_eq!(m.err(), Some(ModelError::BadTextures)));
        for weights in [[0, 0, 0, 0], [200, 0, 55, 0], [55, 200, 0, 0]] {
            let mut bad = one_model();
            bad.vertices[1].weights = weights;
            parsed(&bad, |m| {
                assert_eq!(m.err(), Some(ModelError::OutOfRange(0)));
            });
        }
    }
}
