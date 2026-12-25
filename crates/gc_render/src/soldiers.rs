//! Soldier models on the GPU: every model's vertices and indices in one
//! buffer each, the bone animation texture, the material texture array, and
//! one instanced draw per model and level of detail.
//!
//! Soldiers are skinned once a frame. A compute pass poses every vertex of
//! every soldier the frame draws (`cs_skin` in `shaders/world.wgsl`) and
//! keeps its world position, normal and tangent; the shadow map and the
//! world pass then read those instead of each skinning the model again.
//!
//! What stands still (a batch marked `settled`) is posed once instead, in the
//! model's own space, and drawn instanced from that kept mesh (`still.rs`).

use std::mem::offset_of;

use crate::budget::{self, Figure, Load};
use crate::detail::{DetailGpu, upload_bc7_layers_from};
use crate::still::{self, StillGpu};
use crate::still_plan::{Casters, Order};
use crate::upload::Uploader;
use bytemuck::{Pod, Zeroable};
use gc_assets::anim::{JointRecord, Role};
use gc_assets::detail::{blocks_per_layer, mips_of};
use gc_assets::material::{CUTOUT, GLASS, HALF_GLOW, MaterialRecord, SHADED};
use gc_assets::model::{
    BONE_TEXELS_PER_ROW, Block, LODS, MAX_MATERIALS, ModelRecord, ModelVertex, Models, TEXTURE_SIZE,
};

/// The finest level of detail the shadow pass draws, and the finest a figure
/// seen only by its shadow is posed at.
pub const SHADOW_MIN_LOD: usize = 2;

/// Fixed capacity of the soldier instance buffer; never reallocated.
pub const MAX_SOLDIER_INSTANCES: usize = 65_536;

/// Vertices the skinning pass can pose in a frame, all soldiers together:
/// 24 bytes each (position, normal and tangent), 96 MB in all, though the
/// buffers only grow as far as frames need. A frame that needs more draws
/// the surplus at coarser levels of detail, then leaves it out
/// (`budget::fit` says who gives way; counted in `RenderStats::dropped`).
pub const SKIN_VERTICES: usize = 4 << 20;
/// Vertices the skinned buffers start with; they grow to the next power of
/// two when a frame needs more (never shrinking), up to `SKIN_VERTICES`.
const SKIN_START: usize = 256 << 10;
/// Threads in a workgroup of `cs_skin` (`cs_pose` has one per bone).
const SKIN_GROUP: u32 = 128;
/// Runs of soldiers one skinning pass can be told of (`Jobs` in world.wgsl).
/// The game makes up to twenty-four a model (four levels of detail, on and
/// off screen; living, dead and settled), buildings included, so this holds
/// every one of some 3,400 models at once, in a table of 2.5 MB. Past it runs
/// are left out, the last first.
pub const MAX_JOBS: usize = 81_919;
/// Storage buffers the posing and skinning passes bind: the model vertices
/// (in two parts, or more where [`vertex_bindings`] says), the jobs, the skinned positions and shading, the instances,
/// the palette and the anim tables.
pub(crate) const POSE_STORAGE_BUFFERS: u32 = 8;
/// Bytes of one job (`Job` in world.wgsl): the run, then where its pose goes.
const JOB_BYTES: usize = 32;
// One dispatch must cover every vertex, whatever the GPU.
const _: () = assert!(SKIN_VERTICES.div_ceil(SKIN_GROUP as usize) <= 65_535);
/// Bone matrices the pose pass can build in a frame, all soldiers together:
/// 48 bytes each, 48 MB in all, though the palette only grows as far as
/// frames need. Soldiers past it are left out like those past
/// `SKIN_VERTICES`.
pub const PALETTE_BONES: usize = 1 << 20;
/// Bone matrices the palette starts with.
const PALETTE_START: usize = 64 << 10;
/// Bytes of one bone matrix in the palette (three rows of four floats).
const PALETTE_BONE_BYTES: usize = 48;
/// Soldiers posed along the pose dispatch's first dimension (`POSE_ROW` in
/// world.wgsl); a workgroup poses one soldier.
const POSE_ROW: u32 = 256;
const _: () = assert!((MAX_SOLDIER_INSTANCES as u32).div_ceil(POSE_ROW) <= 65_535);
// A workgroup has a thread per bone (`POSE_GROUP` in world.wgsl).
const _: () = assert!(gc_assets::model::MAX_BONES < 64);

/// The model attributes the world pass still reads, skinning having done
/// the rest: the team weight and material, the last two bytes of the
/// tangent (the second is the bitangent's handedness), colour and texture
/// coordinate.
pub(crate) const MODEL_ATTRIBUTES: [wgpu::VertexAttribute; 5] = [
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Uint8x2,
        offset: offset_of!(ModelVertex, team) as u64,
        shader_location: 0,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Snorm8x2,
        offset: offset_of!(ModelVertex, tangent) as u64 + 2,
        shader_location: 1,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Unorm8x4,
        offset: offset_of!(ModelVertex, color) as u64,
        shader_location: 2,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Unorm16x2,
        offset: offset_of!(ModelVertex, uv) as u64,
        shader_location: 3,
    },
    // The normal's last two bytes: its z, then the surface detail classes.
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Uint8x2,
        offset: offset_of!(ModelVertex, normal) as u64 + 2,
        shader_location: 6,
    },
];

/// The instance attributes the world pass reads: the flags (the highlight
/// is the second byte), the team colour and, for the High and Ultra hem, the
/// lift (the Standard text declares only what it uses).
pub(crate) const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 3] = [
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Unorm8x4,
        offset: offset_of!(SoldierInstance, flags) as u64,
        shader_location: 4,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Unorm8x4,
        offset: offset_of!(SoldierInstance, color) as u64,
        shader_location: 5,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32,
        offset: offset_of!(SoldierInstance, lift) as u64,
        shader_location: 7,
    },
];

/// The coarsest level of detail at which anything gets a contact shadow, and
/// the coarsest at which what is not a living man does. The patch fades out
/// before the men go a level coarser (`Renderer::set_contact_reach`).
const CONTACT_MAX_LOD: usize = 2;
const CONTACT_MAX_LOD_OTHERS: usize = 1;

/// What the contact shadow reads of an instance: where it stands, how high
/// it is lifted and how big it is.
const CONTACT_ATTRIBUTES: [wgpu::VertexAttribute; 3] = [
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: offset_of!(SoldierInstance, pos) as u64,
        shader_location: 0,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32,
        offset: offset_of!(SoldierInstance, lift) as u64,
        shader_location: 1,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32,
        offset: offset_of!(SoldierInstance, scale) as u64,
        shader_location: 2,
    },
];

/// The tone byte (the last of [`SoldierInstance::color`]) that leaves a
/// soldier as painted.
pub const TONE_NEUTRAL: u8 = 128;
/// The tone byte of a siege engine, which no man has: its timber stays timber
/// and its lacquer takes its side's colour (`ENGINE_TONE` of `world.wgsl`).
pub const TONE_ENGINE: u8 = 127;

/// The highlight byte (the second of [`SoldierInstance::flags`]) that draws
/// a model as a ghost: see-through, in its team colour alone (a building
/// about to be placed, the colour saying whether it fits).
pub const GHOST_HIGHLIGHT: u8 = 255;

/// The highlight byte that draws a textured model as a beacon: its team
/// parts give off the team colour as light, the last byte of
/// [`SoldierInstance::color`] saying how brightly (0 not at all), in place of
/// a tone (the Titan's Heart's veins).
pub const BEACON_HIGHLIGHT: u8 = 254;

/// One layer of a soldier's pose on top of its base move: a move's two frame
/// rows to blend between and how far, how much of the layer shows (0 is
/// none), the [`Mask`](gc_assets::anim::Mask) of joints it moves, and
/// [`LAYER_ADDITIVE`] for a move stored as changes (a flinch). Models posed
/// from bone rows only play whole-body, plain layers. 8 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct PoseLayer {
    pub frames: [u16; 2],
    pub blend: u8,
    pub weight: u8,
    pub mask: u8,
    pub flags: u8,
}

/// [`PoseLayer::flags`]: the layer adds its change to the pose below.
pub const LAYER_ADDITIVE: u8 = 1;
/// Layers a soldier may play on top of its base move.
pub const POSE_LAYERS: usize = 3;

/// One soldier to draw. 64 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct SoldierInstance {
    /// Feet on the map, in tiles.
    pub pos: [f32; 2],
    /// Unit vector the soldier faces.
    pub facing: [f32; 2],
    /// Rows of the two frames of the base move to blend between: bone
    /// texture rows, or joint pose rows for a model fitted to a skeleton
    /// (as its clips name them).
    pub frames: [u16; 2],
    /// Blend toward the second frame and selection highlight, as 0 to 255;
    /// then how far the model is tipped over about its base, 0 (upright) to
    /// 255 (lying down, as a soldier without a death clip lies on his back),
    /// and the way it falls in its own space, as a turn from its front in
    /// 256ths (0 onto its back, 64 to its left; as scenery's `fall` reads
    /// it). A building toppling as it falls takes both.
    pub flags: [u8; 4],
    /// Team colour (rgb), and a per-soldier tone in the last byte: 128 leaves
    /// the model as painted, lower is darker and cooler, higher is lighter and
    /// warmer. It varies the cloth, skin and leather by about 8% and the team
    /// colour by a third of that.
    pub color: [u8; 4],
    /// Height above the ground, in tiles (negative sinks the fallen).
    pub lift: f32,
    /// Size relative to the model's baked height.
    pub scale: f32,
    /// Moves played on top of the base one, in order.
    pub layers: [PoseLayer; POSE_LAYERS],
    /// Where the soldier looks, turning chest, neck and head: yaw (127 is a
    /// quarter turn towards his left, the model's +x) and pitch (127 is an
    /// eighth of a turn down), for models fitted to a skeleton.
    pub look: [i8; 2],
    /// How much of `look` shows, 0 (none) to 255.
    pub look_weight: u8,
    /// How much the feet stay where the move puts them, 0 to
    /// [`FEET_AS_POSED`]: at 0 a fitted model's legs bend to stand on
    /// uneven ground; the game fades it up as a soldier falls.
    pub feet: u8,
}

/// The tip and way bytes of [`SoldierInstance::flags`] (its third and
/// fourth) for a model pitched `radians` about its base, forward end up when
/// positive: a cart on a slope. It is the tip the instance already has (a
/// fallen man or a toppling building, `tipped` in world.wgsl) taken toward
/// the model's back for a climb and its front for a descent, so lighting,
/// shadows and foot IK (off for a tipped model) already follow it. The angle
/// is kept under the quarter turn that means lying down.
pub fn pitch_bytes(radians: f32) -> [u8; 2] {
    let tip = (radians.abs() / std::f32::consts::FRAC_PI_2 * 255.0)
        .round()
        .min(254.0) as u8;
    [tip, if radians > 0.0 { 128 } else { 0 }]
}

/// [`SoldierInstance::feet`]: no foot IK at all (the fallen and the dead).
pub const FEET_AS_POSED: u8 = 255;

const _: () = assert!(size_of::<SoldierInstance>() == 64);
/// Bytes in one soldier instance.
pub(crate) const INSTANCE_BYTES: u64 = size_of::<SoldierInstance>() as u64;

/// A run of instances drawn with one model at one level of detail.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoldierBatch {
    pub model: u16,
    /// Level of detail: 0 is full, up to `LODS - 1` for the fewest
    /// triangles.
    pub lod: u8,
    pub first: u32,
    pub count: u32,
    /// Casts no shadow and leaves no dark patch on the ground (a ghost).
    pub shadowless: bool,
    /// The camera sees these. When not, only their shadows are seen: they
    /// are drawn into the sun's map and nowhere else.
    pub on_screen: bool,
    /// What they are, for who gives way when the frame is too full.
    pub figure: Figure,
    /// How far from the eye they are, about (tiles), for the same.
    pub far: f32,
    /// They stand still: each keeps its pose from frame to frame, so it is
    /// drawn from a kept mesh where one is made (`still.rs`), and into the
    /// kept shadow map. A figure whose pose turns a head, plants its feet or
    /// plays a move on top is skinned all the same.
    pub settled: bool,
}

/// One model at one level of detail, as the GPU holds it: the vertices both
/// of its meshes need, and the two meshes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Level {
    /// First of the level's vertices in the shared vertex buffer, and how
    /// many. Every soldier drawn at this level has this many skinned.
    pub first: u32,
    pub len: u32,
    /// First index and index count of the mesh the world pass draws, and of
    /// the one the shadow map does (no finer than `SHADOW_MIN_LOD`, but
    /// level 1's where that level is a far mesh and this one is not).
    /// Indices count from the level's own first vertex.
    pub mesh: [u32; 2],
    pub shadow_mesh: [u32; 2],
    /// The level's mesh is painted with a material, not in vertex colours.
    pub textured: bool,
}

impl Level {
    /// First index and index count of the mesh a pass draws: the sun's
    /// shadow map its own, any other the world's.
    fn drawn(&self, shadow: bool) -> [u32; 2] {
        if shadow { self.shadow_mesh } else { self.mesh }
    }
}

/// Every model's levels laid out for the GPU.
struct Levels {
    vertices: Vec<ModelVertex>,
    indices: Vec<u32>,
    /// Per model, per level of detail.
    models: Vec<[Level; LODS]>,
}

/// `v` of model `r` as the GPU holds it. A vertex names its material in a
/// byte, too small for a joined pack's hundreds, so the 255s go in what the
/// tangent's fourth byte falls short of full (`textured` in world.wgsl), which
/// otherwise holds only the bitangent's sign.
fn numbered(r: &ModelRecord, mut v: ModelVertex) -> ModelVertex {
    if v.material == 0 || r.first_material == 0 {
        return v;
    }
    let n = r.painted_with(&v) - 1;
    v.material = (n % 255) as u8 + 1;
    let full = i8::MAX - (n / 255) as i8;
    v.tangent[3] = if v.tangent[3] < 0 { -full } else { full };
    v
}

/// The levels of a model that use a vertex (bit `n`, level `n`), in the order
/// its vertices lie in the buffer, so that nearly every level's own lie
/// together. The levels nest: the coarser one's mesh is the finer one's
/// shadow, except that a far mesh (alone in 4 or 8) has vertices of its own.
const LAID_OUT: [u8; 15] = [1, 5, 9, 13, 3, 11, 7, 15, 14, 6, 12, 4, 2, 10, 8];

/// A vertex's place in the buffer among those of its model: the levels it is
/// laid out for (see [`LAID_OUT`]), and which vertex it is.
type Laid = (u8, u16);

/// Lay out a model's vertices for the levels `shared` (a bit each) at once and
/// for the others on their own, given the levels that `use_` each vertex.
/// Returns the vertices in order and each level's first and count, all of
/// which that level uses, or `None` where a shared level's do not lie
/// together.
fn share(use_: &[u8], shared: u8) -> Option<(Vec<Laid>, [[u32; 2]; LODS])> {
    let mut by_use: [Vec<u16>; 1 << LODS] = Default::default();
    for (i, levels) in use_.iter().enumerate() {
        by_use[usize::from(*levels)].push(i as u16);
    }
    let mut order: Vec<Laid> = Vec::new();
    let mut add = |of: u8| {
        let from = order.len();
        for levels in LAID_OUT {
            for (_, own) in (0..).zip(&by_use).filter(|(u, _)| u & of == levels) {
                order.extend(own.iter().map(|&i| (levels, i)));
            }
        }
        from
    };
    add(shared);
    let mut levels = [[0; 2]; LODS];
    for (lod, level) in levels
        .iter_mut()
        .enumerate()
        .filter(|(l, _)| shared & 1 << l == 0)
    {
        *level = [add(1 << lod) as u32, 0];
    }
    for (lod, [first, len]) in levels.iter_mut().enumerate() {
        let theirs = |(levels, _): &Laid| levels & 1 << lod != 0;
        let from = *first as usize;
        let start = order[from..].iter().position(theirs).unwrap_or(0) + from;
        let count = order[start..].iter().take_while(|v| theirs(v)).count();
        *first = start as u32;
        *len = count as u32;
        let all = use_.iter().filter(|u| **u & 1 << lod != 0).count();
        if count != all {
            return None;
        }
    }
    Some((order, levels))
}

/// Lay out each level of each model so that the vertices its two meshes use,
/// and no others, lie together: a soldier drawn far away is posed in few. The
/// levels of a model share vertices in the pack, and here too wherever they
/// can: a level is copied out only where it would not lie together.
fn level_vertices(m: &Models<'_>) -> Levels {
    let mut out = Levels {
        vertices: Vec::with_capacity(m.vertices.len()),
        indices: Vec::with_capacity(m.indices.len()),
        models: Vec::with_capacity(m.models.len()),
    };
    for r in m.models {
        if r.replaced() {
            out.models.push(Default::default());
            continue;
        }
        let mesh = |lod: usize| {
            let [first, count] = r.lods[lod];
            &m.indices[first as usize..(first + count) as usize]
        };
        // A level is all of one kind, so its first vertex tells.
        let kind = |lod: usize| {
            let i = mesh(lod).first().copied().unwrap_or(0);
            &m.vertices[(r.first_vertex + u32::from(i)) as usize]
        };
        let shadow_lods: [usize; LODS] = std::array::from_fn(|lod| {
            let shadow = lod.clamp(SHADOW_MIN_LOD, LODS - 1);
            // A close figure's shadow is not that of a far mesh in vertex
            // colours: it casts level 1's, whose vertices are level 0's too.
            if kind(shadow).is_coarse() && !kind(lod).is_coarse() {
                1
            } else {
                shadow
            }
        });
        let mut used = vec![0u8; r.vertex_count as usize];
        for (lod, &shadow) in shadow_lods.iter().enumerate() {
            for &i in mesh(lod).iter().chain(mesh(shadow)) {
                used[i as usize] |= 1 << lod;
            }
        }
        // Without the last level, the smallest, the others nearly always
        // share; a level on its own always lies together. Each of these
        // copies more than the one before.
        let mut shares = [0b1111, 0b0111, 0b0011, 0].into_iter();
        let laid = shares.find_map(|shared| share(&used, shared));
        let (order, ranges) = laid.unwrap_or_default();
        let base = out.vertices.len() as u32;
        (out.vertices).extend(
            order
                .iter()
                .map(|&(_, i)| numbered(r, m.vertices[r.first_vertex as usize + usize::from(i)])),
        );
        let mut at = vec![0; used.len()];
        out.models.push(std::array::from_fn(|lod| {
            let [first, len] = ranges[lod];
            // Where each of the level's vertices went among its own.
            for (k, (_, i)) in order[first as usize..(first + len) as usize]
                .iter()
                .enumerate()
            {
                at[usize::from(*i)] = k as u32;
            }
            let mut add = |lod: usize| {
                let start = out.indices.len() as u32;
                (out.indices).extend(mesh(lod).iter().map(|&i| at[usize::from(i)]));
                [start, mesh(lod).len() as u32]
            };
            let main = add(lod);
            let shadow = match shadow_lods[lod] {
                shadow if shadow == lod => main,
                shadow => add(shadow),
            };
            Level {
                textured: kind(lod).material > 0,
                first: base + first,
                len,
                mesh: main,
                shadow_mesh: shadow,
            }
        }));
    }
    out
}

/// A run of soldiers to draw: instances `first..end` of one model at the
/// level of detail the skinning budget left them.
#[derive(Clone, Copy)]
struct Draw {
    first: u32,
    end: u32,
    /// The level of detail asked for (the contact shadows follow it).
    asked: usize,
    level: Level,
    textured: bool,
    shadowless: bool,
    on_screen: bool,
    figure: Figure,
}

/// A run of figures drawn from one kept mesh: instances `first..end`.
#[derive(Clone, Copy)]
struct KeptDraw {
    first: u32,
    end: u32,
    asked: usize,
    /// The level's mesh and its first vertex in the model vertices.
    level: Level,
    /// Where the kept vertices start.
    at: u32,
    textured: bool,
    on_screen: bool,
    figure: Figure,
}

/// Which figures a pass draws: all, those skinned this frame, or those drawn
/// from kept meshes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Which {
    All,
    Skinned,
    Kept,
}

/// The passes `d` goes in: the sun's map takes what casts, the frame what
/// the camera sees.
fn drawn_in(d: &Draw, shadow: bool) -> bool {
    if shadow { !d.shadowless } else { d.on_screen }
}

/// A batch as [`SoldiersGpu::prepare`] plans it, beside its [`Load`].
#[derive(Clone, Copy)]
pub(crate) struct Run {
    model: u16,
    first: u32,
    /// Instances uploaded for it, before any thinning.
    full: usize,
    levels: [Level; LODS],
    textured: bool,
    bones: u32,
    fit: u32,
    shadowless: bool,
    on_screen: bool,
    figure: Figure,
    /// Drawn from kept meshes, where they are made ([`SoldierBatch::settled`]).
    settled: bool,
}

/// What the budget knows of `n` figures of batch `b`, whose model has
/// `levels` and `bones`.
fn load_of(b: &SoldierBatch, n: usize, levels: &[Level; LODS], bones: u32) -> Load {
    let asked = (b.lod as usize).min(LODS - 1);
    Load {
        figure: b.figure,
        on_screen: b.on_screen,
        far: b.far,
        asked,
        lod: asked,
        n,
        len: levels.map(|l| l.len as usize),
        bones: bones as usize,
    }
}

/// A number that is a figure's own from frame to frame, for choosing who is
/// left out of a thinned run: a man's by his build, which he keeps for life
/// (men of one build are told apart by where they stand), a building's by
/// where it stands.
fn steady_key(s: &SoldierInstance) -> (u32, u32) {
    let mix = |v: u32| {
        v.wrapping_mul(0x9E37_79B9)
            .rotate_left(15)
            .wrapping_mul(0x85EB_CA6B)
    };
    let [x, z] = s.pos.map(f32::to_bits);
    (mix(s.scale.to_bits()), mix(x ^ mix(z)))
}

pub(crate) struct ModelGpu {
    /// Each level's vertices, as stored in the pack; read by the skinning
    /// pass, and by the world pass for colour and texture coordinates.
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    /// Per instance, where its skinned vertices start (see `prepare`).
    pub origins: wgpu::Buffer,
    /// What the skinning pass poses (`Jobs` in world.wgsl).
    pub jobs: wgpu::Buffer,
    /// Where the skinning pass writes: 12 bytes of position, then 12 of
    /// normal and tangent, per vertex, `skin_capacity` vertices.
    skin_pos: wgpu::Buffer,
    skin_shade: wgpu::Buffer,
    skin_capacity: usize,
    /// Every drawn soldier's bone matrices, written by the pose pass and
    /// read by the skinning pass; `palette_capacity` bones.
    palette: wgpu::Buffer,
    palette_capacity: usize,
    /// What the bind groups hold besides buffers.
    bones: wgpu::TextureView,
    materials: Materials,
    sampler: wgpu::Sampler,
    detail: DetailGpu,
    /// For the shadow and world passes.
    pub bind_group: wgpu::BindGroup,
    /// The world pass's own for the Ultra textured pipeline (the same
    /// bindings, the Ultra detail and the class maps), while that is made.
    pub ultra_group: Option<wgpu::BindGroup>,
    /// The other buffer of positions and the groups that use it, where two
    /// are written by turns (motion.rs).
    spare: Option<Positions>,
    /// For the skinning pass.
    pub skin_group: wgpu::BindGroup,
    /// Per model, what the planner needs of it.
    pub levels: Vec<ModelInfo>,
    /// Skeletons, joint poses and fixes (see [`anim_gpu`]).
    anim: wgpu::Buffer,
    /// The kept meshes of what stands still.
    pub still: StillGpu,
    /// Everything but the skinned buffers.
    fixed_bytes: u64,
    /// Vertices in each of the skinning pass's vertex bindings (see
    /// [`vertex_split`]).
    split: u32,
}

/// What a frame's soldiers would cost to pose ([`measure_budget`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Budgeted {
    /// Figures and vertices asked for, before the budget.
    pub figures: usize,
    pub asked: usize,
    /// Vertices posed once the budget has had its say, and figures left out.
    pub posed: usize,
    pub left_out: usize,
}

/// What [`SoldiersGpu::prepare`] would make of `batches` of the pack
/// `models`, worked out without a GPU, for benchmarks.
pub fn measure_budget(models: &Models<'_>, batches: &[SoldierBatch]) -> Budgeted {
    let levels = level_vertices(models).models;
    let mut out = Budgeted::default();
    let mut loads: Vec<Load> = batches
        .iter()
        .filter_map(|b| {
            let record = models.models.get(b.model as usize)?;
            let levels = &levels[b.model as usize];
            Some(load_of(b, b.count as usize, levels, record.bones))
        })
        .collect();
    let vertices = |loads: &[Load]| loads.iter().map(|l| l.len[l.lod] * l.n).sum();
    out.figures = loads.iter().map(|l| l.n).sum();
    out.asked = vertices(&loads);
    out.left_out = budget::fit(&mut loads, &mut Vec::new(), SKIN_VERTICES, PALETTE_BONES);
    out.posed = vertices(&loads);
    out
}

/// A buffer of skinned positions and the groups that use it.
struct Positions {
    pos: wgpu::Buffer,
    draw: wgpu::BindGroup,
    skin: wgpu::BindGroup,
    ultra: Option<wgpu::BindGroup>,
}

/// What the planner needs of a model.
#[derive(Clone, Copy, Debug)]
pub struct ModelInfo {
    pub levels: [Level; LODS],
    /// Drawn with the textured pipeline.
    pub textured: bool,
    pub bones: u32,
    /// Where its fit starts in the anim buffer, 0 for a model posed from
    /// bone rows.
    pub fit: u32,
}

impl ModelGpu {
    /// Upload the maps of one of the packs the models were joined from
    /// without them ([`Materials::put`]).
    pub fn set_maps(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        first: usize,
        pack: &Models<'_>,
    ) -> Result<(), String> {
        (self.materials).put(&mut Uploader::new(device, queue), first, pack)
    }

    /// The shared vertices from the level's first on, which its indices
    /// count from.
    fn level_vertices(&self, level: Level) -> wgpu::BufferSlice<'_> {
        self.vertices.slice(u64::from(level.first) * VERTEX_BYTES..)
    }

    pub fn gpu_bytes(&self) -> u64 {
        self.fixed_bytes
            + self.detail.gpu_bytes()
            + self.skin_pos.size()
            + self.spare.as_ref().map_or(0, |s| s.pos.size())
            + self.skin_shade.size()
            + self.palette.size()
            + self.still.gpu_bytes()
    }

    /// Kept meshes, and the bytes they take.
    pub fn kept(&self) -> (usize, u64) {
        (
            self.still.cache.len(),
            u64::from(self.still.cache.used()) * still::KEPT_VERTEX_BYTES,
        )
    }

    /// Forget every kept mesh.
    pub fn forget_still(&mut self) {
        self.still.cache.clear();
    }

    /// Keep at most `bytes` of meshes from now on (what is kept is dropped
    /// when that changes).
    pub fn set_still_budget(
        &mut self,
        device: &wgpu::Device,
        skin_layout: &wgpu::BindGroupLayout,
        instances: &wgpu::Buffer,
        bytes: u64,
    ) {
        self.still = StillGpu::new(device, skin_layout, &self.parts(), instances, bytes);
    }

    pub(crate) fn parts(&self) -> Parts<'_> {
        Parts {
            vertices: &self.vertices,
            split: self.split,
            origins: &self.origins,
            jobs: &self.jobs,
            skin_pos: &self.skin_pos,
            skin_shade: &self.skin_shade,
            palette: &self.palette,
            anim: &self.anim,
            bones: &self.bones,
            materials: &self.materials,
            sampler: &self.sampler,
            detail: &self.detail.view,
            detail_sampler: &self.detail.sampler,
        }
    }

    /// Hold at least `vertices` skinned vertices and `bones` palette bones,
    /// each rounded up to a power of two (`SKIN_VERTICES` and
    /// `PALETTE_BONES` at most). The buffers are written afresh every frame,
    /// so nothing is copied.
    fn grow(
        &mut self,
        device: &wgpu::Device,
        soldiers: &SoldiersGpu,
        vertices: usize,
        bones: usize,
    ) {
        let skin = vertices > self.skin_capacity;
        let palette = bones > self.palette_capacity;
        if skin {
            self.skin_capacity = vertices.next_power_of_two().min(SKIN_VERTICES);
            (self.skin_pos, self.skin_shade) = skin_buffers(device, self.skin_capacity);
        }
        if palette {
            self.palette_capacity = bones.next_power_of_two().min(PALETTE_BONES);
            self.palette = palette_buffer(device, self.palette_capacity);
        }
        if skin || palette {
            self.spare = None;
            (self.bind_group, self.skin_group) = bind_groups(device, soldiers, &self.parts());
            if let Some(u) = &soldiers.ultra {
                self.ultra_group = Some(u.bind_group(device, &self.parts()));
            }
        }
    }
}

impl ModelGpu {
    /// Write the other buffer of positions from now on. Whether the one put
    /// by holds the last frame's.
    fn turn_about(&mut self, device: &wgpu::Device, soldiers: &SoldiersGpu) -> bool {
        let known =
            (self.spare.as_ref()).is_some_and(|s| s.ultra.is_some() == self.ultra_group.is_some());
        if !known {
            let pos = skin_buffer(device, "skinned positions", self.skin_capacity);
            let parts = Parts {
                skin_pos: &pos,
                ..self.parts()
            };
            let (draw, skin) = bind_groups(device, soldiers, &parts);
            let ultra = (soldiers.ultra.as_ref())
                .filter(|_| self.ultra_group.is_some())
                .map(|u| u.bind_group(device, &parts));
            self.spare = Some(Positions {
                pos,
                draw,
                skin,
                ultra,
            });
        }
        let s = self.spare.as_mut().expect("just made");
        std::mem::swap(&mut self.skin_pos, &mut s.pos);
        std::mem::swap(&mut self.bind_group, &mut s.draw);
        std::mem::swap(&mut self.skin_group, &mut s.skin);
        std::mem::swap(&mut self.ultra_group, &mut s.ultra);
        known
    }
}

/// The pose pass's output, for `capacity` bone matrices.
fn palette_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("bone palette"),
        size: (capacity * PALETTE_BONE_BYTES) as u64,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    })
}

/// The two buffers the skinning pass writes, for `capacity` vertices.
fn skin_buffers(device: &wgpu::Device, capacity: usize) -> (wgpu::Buffer, wgpu::Buffer) {
    let make = |label| skin_buffer(device, label, capacity);
    (make("skinned positions"), make("skinned normals"))
}

fn skin_buffer(device: &wgpu::Device, label: &str, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (capacity * 12) as u64,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    })
}

/// How many model vertices each of the skinning pass's vertex bindings holds:
/// all of them in the first when the GPU's storage binding limit allows (most
/// do), else as many as fit, the rest going to the next ones. The split is a
/// multiple of the offset alignment.
pub(crate) fn vertex_split(limits: &wgpu::Limits, vertices: u64) -> u64 {
    let step = (u64::from(limits.min_storage_buffer_offset_alignment) / VERTEX_BYTES).max(1);
    let most = limits.max_storage_buffer_binding_size / VERTEX_BYTES / step * step;
    vertices.min(most)
}

/// The bindings the model vertices may be split over: two, and four more on
/// the few GPUs that bind little at once (128 MB: lavapipe, some Vulkan
/// drivers), under the size of four factions' models. Other GPUs keep the
/// eight storage buffers every one of them has, and the shader as it is.
fn vertex_bindings(limits: &wgpu::Limits) -> &'static [u32] {
    let spare = limits.max_storage_buffers_per_shader_stage >= POSE_STORAGE_BUFFERS + 4;
    if spare && limits.max_storage_buffer_binding_size < 1 << 30 {
        &[9, 14, 24, 25, 26, 27]
    } else {
        &[9, 14]
    }
}

/// `set_vertex` of world.wgsl, which reads the bindings 9 and 14.
const SET_VERTEX: &str = "fn set_vertex(i: u32) -> SetVertex {
    if i < jobs.count.z {
        return set_vertices[i];
    }
    return set_vertices_hi[i - jobs.count.z];
}
";

/// The world shader's text `world` with `set_vertex` reading all of
/// `bindings` ([`vertex_bindings`]).
pub(crate) fn split_wide(world: &str, bindings: &[u32]) -> String {
    let more = &bindings[2..];
    let declared: String = (more.iter())
        .map(|b| {
            format!(
                "@group(1) @binding({b}) var<storage, read> set_vertices_{b}: array<SetVertex>;\n"
            )
        })
        .collect();
    let cases: String = (more.iter().enumerate())
        .map(|(k, b)| {
            format!(
                "        case {}u: {{ return set_vertices_{b}[at]; }}\n",
                k + 2
            )
        })
        .collect();
    let wide = format!(
        "{declared}fn set_vertex(i: u32) -> SetVertex {{
    let at = i % jobs.count.z;
    switch i / jobs.count.z {{
        case 1u: {{ return set_vertices_hi[at]; }}
{cases}        default: {{ return set_vertices[at]; }}
    }}
}}
"
    );
    // Only a shader read from GC_SHADERS can lack it.
    assert!(
        world.contains(SET_VERTEX),
        "world.wgsl's `set_vertex` differs"
    );
    world.replacen(SET_VERTEX, &wide, 1)
}

/// Bytes in one stored model vertex (`SetVertex` in world.wgsl).
pub(crate) const VERTEX_BYTES: u64 = size_of::<ModelVertex>() as u64;
// A split at a multiple of the offset alignment's worth of vertices is
// aligned only while the vertex size divides that (power of two) alignment.
const _: () = assert!(VERTEX_BYTES.is_power_of_two());

/// The vertex bindings of the skinning pass, `split` vertices in each (see
/// [`vertex_split`]) but the last.
fn vertex_entries<'a>(
    vertices: &'a wgpu::Buffer,
    split: u32,
    bindings: &'a [u32],
) -> impl Iterator<Item = wgpu::BindGroupEntry<'a>> {
    let all = vertices.size() / VERTEX_BYTES;
    let split = u64::from(split);
    (0..).zip(bindings).map(move |(part, &binding)| {
        // One past the last, never read, repeats the first.
        let from = Some(part * split).filter(|from| *from < all).unwrap_or(0);
        let len = split.min(all - from);
        wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: vertices,
                offset: from * VERTEX_BYTES,
                size: wgpu::BufferSize::new(len * VERTEX_BYTES),
            }),
        }
    })
}

/// A buffer, whole, as the resource of a binding.
fn entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: buffer.as_entire_binding(),
    }
}

/// What the bind groups bind.
pub(crate) struct Parts<'a> {
    vertices: &'a wgpu::Buffer,
    split: u32,
    origins: &'a wgpu::Buffer,
    jobs: &'a wgpu::Buffer,
    skin_pos: &'a wgpu::Buffer,
    skin_shade: &'a wgpu::Buffer,
    palette: &'a wgpu::Buffer,
    anim: &'a wgpu::Buffer,
    bones: &'a wgpu::TextureView,
    materials: &'a Materials,
    sampler: &'a wgpu::Sampler,
    detail: &'a wgpu::TextureView,
    detail_sampler: &'a wgpu::Sampler,
}

/// The world pass's group: the Standard one (`detail` the 256 px pack), or the
/// Ultra one (its pack, its sampler, and the unit class maps as binding 17).
pub(crate) fn draw_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    m: &Parts<'_>,
    detail: &wgpu::TextureView,
    detail_sampler: &wgpu::Sampler,
    units: Option<&wgpu::TextureView>,
) -> wgpu::BindGroup {
    let mut entries = vec![
        entry(0, m.skin_pos),
        wgpu::BindGroupEntry {
            binding: 3,
            resource: wgpu::BindingResource::Sampler(m.sampler),
        },
        entry(4, m.skin_shade),
        entry(5, m.origins),
        wgpu::BindGroupEntry {
            binding: 6,
            resource: wgpu::BindingResource::TextureView(detail),
        },
        wgpu::BindGroupEntry {
            binding: 7,
            resource: wgpu::BindingResource::Sampler(detail_sampler),
        },
    ];
    entries.push(entry(MATERIAL_TABLE, &m.materials.table));
    for (bank, at) in m.materials.banks.iter().zip(BANK_BINDINGS) {
        for (k, view) in [&bank.srgb, &bank.linear].into_iter().enumerate() {
            entries.push(wgpu::BindGroupEntry {
                binding: at + k as u32,
                resource: wgpu::BindingResource::TextureView(view),
            });
        }
    }
    if let Some(units) = units {
        entries.push(wgpu::BindGroupEntry {
            binding: 17,
            resource: wgpu::BindingResource::TextureView(units),
        });
    }
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(if units.is_some() {
            "soldier models, Ultra"
        } else {
            "soldier models"
        }),
        layout,
        entries: &entries,
    })
}

/// The bind groups of the passes that draw and of the skinning pass.
fn bind_groups(
    device: &wgpu::Device,
    soldiers: &SoldiersGpu,
    m: &Parts<'_>,
) -> (wgpu::BindGroup, wgpu::BindGroup) {
    let draw = draw_group(
        device,
        &soldiers.models_layout,
        m,
        m.detail,
        m.detail_sampler,
        None,
    );
    let skin = skin_group(
        device,
        &soldiers.skin_layout,
        m,
        [
            &soldiers.instances,
            m.jobs,
            m.skin_pos,
            m.skin_shade,
            m.palette,
        ],
    );
    (draw, skin)
}

/// A group for the posing and skinning passes over `buffers`: the instances,
/// the jobs, the skinned positions and shading, and the palette.
pub(crate) fn skin_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    m: &Parts<'_>,
    buffers: [&wgpu::Buffer; 5],
) -> wgpu::BindGroup {
    let [instances, jobs, pos, shade, palette] = buffers;
    let mut entries = vec![
        wgpu::BindGroupEntry {
            binding: 8,
            resource: wgpu::BindingResource::TextureView(m.bones),
        },
        entry(10, instances),
        entry(11, jobs),
        entry(12, pos),
        entry(13, shade),
        entry(15, palette),
        entry(16, m.anim),
    ];
    let bindings = vertex_bindings(&device.limits());
    entries.extend(vertex_entries(m.vertices, m.split, bindings));
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("soldier skinning"),
        layout,
        entries: &entries,
    })
}

pub(crate) struct SoldiersGpu {
    /// The pipelines' layout, for the ones made from the other shader text
    /// (`other_pipelines`).
    layout: wgpu::PipelineLayout,
    /// For models painted in vertex colours.
    pub pipeline: wgpu::RenderPipeline,
    pub textured_pipeline: wgpu::RenderPipeline,
    /// Draws the shadowless batches see-through (`fs_ghost`).
    pub ghost_pipeline: wgpu::RenderPipeline,
    /// Depth only, for the sun's shadow map; any model.
    pub shadow_pipeline: wgpu::RenderPipeline,
    /// The same three, drawing from kept meshes.
    kept_pipeline: wgpu::RenderPipeline,
    kept_textured_pipeline: wgpu::RenderPipeline,
    kept_shadow_pipeline: wgpu::RenderPipeline,
    /// Poses a mesh to keep, in the model's own space.
    skin_still_pipeline: wgpu::ComputePipeline,
    /// Works out the ground under each figure drawn from a kept mesh.
    still_ground_pipeline: wgpu::ComputePipeline,
    /// A soft dark patch on the ground under every soldier.
    contact_pipeline: wgpu::RenderPipeline,
    /// Builds every soldier's bone matrices, then poses its vertices with
    /// them, before the passes that draw them.
    pose_pipeline: wgpu::ComputePipeline,
    skin_pipeline: wgpu::ComputePipeline,
    pub models_layout: wgpu::BindGroupLayout,
    pub skin_layout: wgpu::BindGroupLayout,
    /// The Ultra detail's textures, layout and textured pipeline, made on
    /// Ultra and kept on High (see `soldiers_ultra.rs`).
    pub ultra: Option<crate::soldiers_ultra::UltraSoldiers>,
    /// Whether the tier is Ultra now: `ultra` stays made while the governor
    /// holds the tier at High, but is drawn with only on Ultra.
    pub ultra_on: bool,
    pub instances: wgpu::Buffer,
    pub models: Option<ModelGpu>,
    /// How the men moved since the last frame, where frames are gathered,
    /// and the buffer of the views it is seen through (temporal.rs).
    pub motion: Option<(crate::motion::Motion, wgpu::Buffer)>,
    /// This frame's runs of soldiers, from `prepare`.
    draws: Vec<Draw>,
    /// This frame's runs drawn from kept meshes.
    kept: Vec<KeptDraw>,
    /// Bytes `prepare` uploaded for the frame's figures.
    uploaded: u64,
    /// The most bytes of meshes kept, 0 to keep none.
    pub still_bytes: u64,
    /// Which version of the casters that stand still belongs in the kept
    /// shadow map now (0: none).
    pub still_casters: u64,
    casters: Casters,
    /// Scratch for planning what stands still, reused: its figures' order,
    /// and the frame's instances with them in it.
    still_order: Order,
    staged: Vec<SoldierInstance>,
    /// Scratch for what `prepare` uploads.
    jobs: Vec<[u32; 8]>,
    origins: Vec<u32>,
    /// The frame's runs and what the budget knows of them, its sorting
    /// scratch and the instances kept of a thinned run, all reused.
    runs: Vec<Run>,
    loads: Vec<Load>,
    order: Vec<u32>,
    thinned: Vec<SoldierInstance>,
    /// Vertices the skinning pass poses this frame.
    threads: u32,
    /// Soldiers the pose pass poses this frame (a workgroup each).
    posed: u32,
}

/// The vertex buffers of the soldiers' draws: the model, then the instances.
fn vertex_buffers() -> [Option<wgpu::VertexBufferLayout<'static>>; 2] {
    [
        Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<ModelVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &MODEL_ATTRIBUTES,
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<SoldierInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRIBUTES,
        }),
    ]
}

/// What a kept mesh's draw reads of an instance: all that places and colours
/// it (the pose is in the mesh).
const KEPT_INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 6] = [
    INSTANCE_ATTRIBUTES[0],
    INSTANCE_ATTRIBUTES[1],
    INSTANCE_ATTRIBUTES[2],
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: offset_of!(SoldierInstance, pos) as u64,
        shader_location: 8,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: offset_of!(SoldierInstance, facing) as u64,
        shader_location: 9,
    },
    wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32,
        offset: offset_of!(SoldierInstance, scale) as u64,
        shader_location: 10,
    },
];
const KEPT_POSITION: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![11 => Float32x3];
const KEPT_GROUND: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![15 => Float32];
const KEPT_SHADE: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![12 => Snorm16x2, 13 => Snorm16x2, 14 => Snorm16x2];

fn kept_instances() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: size_of::<SoldierInstance>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &KEPT_INSTANCE_ATTRIBUTES,
    }
}

fn kept_grounds() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: still::GROUND_BYTES,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &KEPT_GROUND,
    }
}

fn kept_positions() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: still::KEPT_VERTEX_BYTES / 2,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &KEPT_POSITION,
    }
}

/// The vertex buffers of a kept mesh's draw: the model, the instances, the
/// ground under them, then the kept positions and shading.
pub(crate) fn kept_vertex_buffers() -> [Option<wgpu::VertexBufferLayout<'static>>; 5] {
    let [model, _] = vertex_buffers();
    [
        model,
        Some(kept_instances()),
        Some(kept_grounds()),
        Some(kept_positions()),
        Some(wgpu::VertexBufferLayout {
            array_stride: still::KEPT_VERTEX_BYTES / 2,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &KEPT_SHADE,
        }),
    ]
}

/// The pipelines of the frame's soldiers from one of the world shader's
/// texts: the models painted in vertex colours and the textured ones,
/// skinned and kept.
pub(crate) struct SoldierPipelines {
    plain: wgpu::RenderPipeline,
    textured: wgpu::RenderPipeline,
    kept: wgpu::RenderPipeline,
    kept_textured: wgpu::RenderPipeline,
}

#[allow(clippy::too_many_arguments)]
fn soldier_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    label: &str,
    vs: &str,
    target: crate::Target<'_>,
    cull_mode: Option<wgpu::Face>,
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
) -> wgpu::RenderPipeline {
    let (targets, fs) = target.color();
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode,
            ..Default::default()
        },
        depth_stencil: Some(target.depth_state()),
        multisample: target.multisample(),
        fragment: fs.map(|fs| wgpu::FragmentState {
            module: shader,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The bindings of the world pass's model group: the skinned positions, then
/// the material array seen as sRGB (colour layers) and as linear (the normal
/// layer), its sampler, the skinned normals and tangents, where each
/// instance's skinned vertices start, and the shared surface detail array and
/// its repeating sampler. The Ultra group adds one (`soldiers_ultra.rs`).
pub(crate) fn models_layout_entries() -> [wgpu::BindGroupLayoutEntry; 13] {
    let materials = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    };
    let storage = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let sampler = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    };
    [
        storage(0),
        materials(1),
        materials(2),
        sampler(3),
        storage(4),
        storage(5),
        materials(6),
        sampler(7),
        materials(BANK_BINDINGS[1]),
        materials(BANK_BINDINGS[1] + 1),
        materials(BANK_BINDINGS[2]),
        materials(BANK_BINDINGS[2] + 1),
        wgpu::BindGroupLayoutEntry {
            binding: MATERIAL_TABLE,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        },
    ]
}

pub(crate) fn make(
    device: &wgpu::Device,
    world_layout: &wgpu::BindGroupLayout,
    world_pipeline_layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    hdr: crate::Hdr,
) -> SoldiersGpu {
    let storage = |binding, visibility, read_only| wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let compute = wgpu::ShaderStages::COMPUTE;
    let models_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("soldier models"),
        entries: &models_layout_entries(),
    });
    let bindings = vertex_bindings(&device.limits());
    let mut entries = vec![
        wgpu::BindGroupLayoutEntry {
            binding: 8,
            visibility: compute,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        },
        storage(10, compute, true),
        storage(11, compute, true),
        storage(12, compute, false),
        storage(13, compute, false),
        storage(15, compute, false),
        storage(16, compute, true),
    ];
    entries.extend(bindings.iter().map(|b| storage(*b, compute, true)));
    let skin_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("soldier skinning"),
        entries: &entries,
    });
    let wide = (bindings.len() > 2).then(|| {
        device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("world, vertices split wide"),
            source: wgpu::ShaderSource::Wgsl(
                split_wide(&crate::rock::world_source_for(false), bindings).into(),
            ),
        })
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("soldiers"),
        bind_group_layouts: &[Some(world_layout), Some(&models_layout)],
        immediate_size: 0,
    });
    let skin_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("soldier skinning"),
        bind_group_layouts: &[Some(world_layout), Some(&skin_layout)],
        immediate_size: 0,
    });
    let compute_pipeline = |label, entry| {
        device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(label),
            layout: Some(&skin_pipeline_layout),
            module: wide.as_ref().unwrap_or(shader),
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: None,
        })
    };
    let pose_pipeline = compute_pipeline("soldier posing", "cs_pose");
    let skin_pipeline = compute_pipeline("soldier skinning", "cs_skin");
    let skin_still_pipeline = compute_pipeline("skinning to keep", "cs_skin_still");
    let still_ground_pipeline =
        compute_pipeline("ground under what stands still", "cs_still_ground");
    let pipeline = |label, vs, target: crate::Target<'_>, cull_mode, buffers: &[_]| {
        soldier_pipeline(
            device, &layout, shader, label, vs, target, cull_mode, buffers,
        )
    };
    let buffers = vertex_buffers();
    // The low-poly packs model cloaks and blades as single faces; textured
    // models are built closed, so their back faces can be skipped.
    let textured_pipeline = pipeline(
        "textured soldiers",
        "vs_soldier_textured",
        crate::Target::Color(hdr, "fs_soldier_textured"),
        Some(wgpu::Face::Back),
        &buffers,
    );
    // The shadow map needs only the skinned positions, no vertex buffers.
    let shadow_pipeline = pipeline(
        "soldier shadows",
        "vs_soldier_depth",
        crate::Target::Shadow,
        None,
        &[],
    );
    let kept_buffers = kept_vertex_buffers();
    let kept_textured_pipeline = pipeline(
        "kept textured soldiers",
        "vs_still_textured",
        crate::Target::Color(hdr, "fs_soldier_textured"),
        Some(wgpu::Face::Back),
        &kept_buffers,
    );
    let kept_pipeline = pipeline(
        "kept soldiers",
        "vs_still",
        crate::Target::Color(hdr, "fs_soldier"),
        None,
        &kept_buffers,
    );
    let kept_shadow_pipeline = pipeline(
        "kept soldier shadows",
        "vs_still_depth",
        crate::Target::Shadow,
        None,
        &[
            Some(kept_instances()),
            Some(kept_grounds()),
            Some(kept_positions()),
        ],
    );
    // A ghost (a shadowless batch), textured or not, in one flat colour.
    let ghost_pipeline = pipeline(
        "soldier ghosts",
        "vs_soldier",
        crate::Target::Color(hdr, "fs_ghost"),
        None,
        &buffers,
    );
    let pipeline = pipeline(
        "soldiers",
        "vs_soldier",
        crate::Target::Color(hdr, "fs_soldier"),
        None,
        &buffers,
    );
    // Under each soldier a quad on the ground, darkening what is below it.
    // It needs only the instance's place, lift and size.
    let contact_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("soldier contact shadows"),
        layout: Some(world_pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_contact"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<SoldierInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &CONTACT_ATTRIBUTES,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            cull_mode: None,
            ..Default::default()
        },
        // Tested against the soldiers and the ground, writing nothing; a
        // little toward the camera so the ground's coarser triangles at a
        // distance do not cut it.
        depth_stencil: Some(wgpu::DepthStencilState {
            format: crate::DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: wgpu::DepthBiasState {
                constant: -4,
                slope_scale: -2.0,
                clamp: 0.0,
            },
        }),
        multisample: hdr.multisample(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_contact"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: hdr.format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    let instances = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("soldier instances"),
        size: (MAX_SOLDIER_INSTANCES * size_of::<SoldierInstance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX
            | wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    SoldiersGpu {
        layout,
        pipeline,
        textured_pipeline,
        ghost_pipeline,
        shadow_pipeline,
        kept_pipeline,
        kept_textured_pipeline,
        kept_shadow_pipeline,
        skin_still_pipeline,
        still_ground_pipeline,
        kept: Vec::new(),
        uploaded: 0,
        still_bytes: still::STILL_CACHE_BYTES,
        still_casters: 0,
        casters: Casters::default(),
        still_order: Order::default(),
        staged: Vec::new(),
        pose_pipeline,
        contact_pipeline,
        skin_pipeline,
        models_layout,
        skin_layout,
        ultra: None,
        ultra_on: false,
        instances,
        models: None,
        motion: None,
        draws: Vec::new(),
        jobs: Vec::new(),
        origins: Vec::new(),
        runs: Vec::new(),
        loads: Vec::new(),
        order: Vec::new(),
        thinned: Vec::new(),
        threads: 0,
        posed: 0,
    }
}

impl SoldiersGpu {
    /// The coloured and the textured soldiers' pipelines made from `shader`,
    /// the world shader's other text (the ones in `self` are the first
    /// tier's).
    pub fn other_pipelines(
        &self,
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        hdr: crate::Hdr,
    ) -> SoldierPipelines {
        let (buffers, kept) = (vertex_buffers(), kept_vertex_buffers());
        let make = |label, vs, fs, cull_mode, buffers: &[_]| {
            soldier_pipeline(
                device,
                &self.layout,
                shader,
                label,
                vs,
                crate::Target::Color(hdr, fs),
                cull_mode,
                buffers,
            )
        };
        let back = Some(wgpu::Face::Back);
        SoldierPipelines {
            plain: make("soldiers", "vs_soldier", "fs_soldier", None, &buffers),
            textured: make(
                "textured soldiers",
                "vs_soldier_textured",
                "fs_soldier_textured",
                back,
                &buffers,
            ),
            kept: make("kept soldiers", "vs_still", "fs_soldier", None, &kept),
            kept_textured: make(
                "kept textured soldiers",
                "vs_still_textured",
                "fs_soldier_textured",
                back,
                &kept,
            ),
        }
    }

    /// The Ultra world-pass group for the uploaded models, from the Ultra
    /// detail that is made.
    pub(crate) fn make_ultra_group(&mut self, device: &wgpu::Device) {
        if let (Some(u), Some(m)) = (&self.ultra, &mut self.models) {
            m.ultra_group = Some(u.bind_group(device, &m.parts()));
            m.spare = None;
        }
    }

    /// Plan the frame's soldiers and upload them: `instances` by `batches`,
    /// each at its level of detail. Gives every skinned soldier a place for
    /// its vertices and uploads where they are. A frame that would draw more
    /// than [`SKIN_VERTICES`], skinned or kept, draws some coarser and then
    /// leaves some out, as [`budget::fit`] orders it; a thinned run's kept
    /// figures are uploaded over its range. Settled batches are drawn from
    /// kept meshes, and a few missing meshes are made when `can_make` (the
    /// frame runs the compute pass). Returns how many were left out.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        instances: &[SoldierInstance],
        batches: &[SoldierBatch],
        can_make: bool,
    ) -> usize {
        let count = instances.len();
        self.draws.clear();
        self.kept.clear();
        self.jobs.clear();
        self.threads = 0;
        self.posed = 0;
        self.uploaded = 0;
        if let Some(models) = &mut self.models {
            models.still.begin();
        }
        let Some(models) = self.models.as_ref().filter(|_| count > 0) else {
            self.still_casters = self.casters.note(0, 0);
            return 0;
        };
        self.origins.clear();
        self.origins.resize(count, 0);
        // The runs to draw, in the batches' order (which keeps the pipeline
        // switches the caller chose), and what the budget knows of each.
        self.runs.clear();
        self.loads.clear();
        for b in batches {
            let Some(&ModelInfo {
                levels,
                textured,
                bones,
                fit,
            }) = models.levels.get(b.model as usize)
            else {
                continue;
            };
            let end = (b.first + b.count).min(count as u32);
            // A level with no vertices is nothing to pose or draw.
            if b.first >= end || levels.iter().any(|l| l.len == 0) {
                continue;
            }
            let full = (end - b.first) as usize;
            let settled = b.settled && !b.shadowless && self.still_bytes > 0;
            self.runs.push(Run {
                model: b.model,
                first: b.first,
                full,
                levels,
                textured,
                bones,
                fit,
                shadowless: b.shadowless,
                on_screen: b.on_screen,
                figure: b.figure,
                settled,
            });
            // (What is drawn from a kept mesh takes no bones.)
            let bones = if settled { 0 } else { bones };
            self.loads.push(load_of(b, full, &levels, bones));
        }
        // Each instance has one origin, so runs must not share instances.
        debug_assert!(
            {
                let mut spans: Vec<_> = self.runs.iter().map(|r| (r.first, r.full)).collect();
                spans.sort_unstable();
                spans
                    .windows(2)
                    .all(|w| w[0].0 as usize + w[0].1 <= w[1].0 as usize)
            },
            "soldier batches overlap"
        );
        let mut left_out = budget::fit(
            &mut self.loads,
            &mut self.order,
            SKIN_VERTICES,
            PALETTE_BONES,
        );
        let settled = self.runs.iter().any(|r| r.settled);
        let instances = if settled {
            self.plan_still(instances, can_make);
            // Those with no mesh yet are skinned after all, and take bones.
            left_out += budget::fit(
                &mut self.loads,
                &mut self.order,
                SKIN_VERTICES,
                PALETTE_BONES,
            );
            &self.staged
        } else {
            self.still_casters = self.casters.note(0, 0);
            instances
        };
        queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(instances));
        self.uploaded = count as u64 * INSTANCE_BYTES;
        for (run, load) in self.runs.iter().zip(&self.loads) {
            if load.n == 0 || load.n == run.full {
                continue;
            }
            let from = run.first as usize;
            self.thinned.clear();
            self.thinned
                .extend_from_slice(&instances[from..from + run.full]);
            budget::thin(&mut self.thinned, load.n, steady_key);
            queue.write_buffer(
                &self.instances,
                u64::from(run.first) * INSTANCE_BYTES,
                bytemuck::cast_slice(&self.thinned),
            );
        }
        // A job per run, as many as the pack's models can make (see
        // `MAX_JOBS`).
        debug_assert!(
            self.runs.len() <= MAX_JOBS,
            "more soldier batches than jobs"
        );
        let (mut slots, mut palette, mut posed, mut top) = (0, 0, 0, 0);
        for (k, (r, load)) in self.runs.iter().zip(&self.loads).enumerate() {
            if k >= MAX_JOBS {
                left_out += load.n;
                continue;
            }
            if load.n == 0 {
                continue;
            }
            let level = r.levels[load.lod];
            // Soldier `i` of the run has its vertices from `slots + i *
            // len`, in the order of the level's. The shaders find them by
            // adding the vertex index, which counts from the level's first.
            for i in 0..load.n {
                self.origins[r.first as usize + i] = slots as u32 + i as u32 * level.len;
            }
            self.jobs.push([
                r.first,
                level.first,
                level.len,
                slots as u32,
                palette as u32,
                load.bones as u32,
                r.fit,
                posed as u32,
            ]);
            self.draws.push(Draw {
                first: r.first,
                end: r.first + load.n as u32,
                asked: load.asked,
                level,
                textured: r.textured && level.textured,
                shadowless: r.shadowless,
                on_screen: r.on_screen,
                figure: r.figure,
            });
            slots += load.n * level.len as usize;
            palette += load.n * load.bones;
            posed += load.n;
            top = top.max(r.first as usize + load.n);
        }
        self.threads = slots as u32;
        self.posed = posed as u32;
        if slots > 0 {
            // Room for this frame's vertices (the bind groups change with
            // the buffers, so the borrow is taken afresh).
            if let Some(mut models) = self.models.take() {
                models.grow(device, self, slots, palette);
                if let Some((mut motion, views)) = self.motion.take() {
                    motion.begin(top, models.turn_about(device, self));
                    // (A thinned run's are not in `instances` as drawn.)
                    let whole = self.runs.iter().zip(&self.loads);
                    for (r, load) in whole
                        .filter(|(r, l)| r.on_screen && !r.shadowless && l.n == r.full && l.n > 0)
                    {
                        let [mesh, _] = r.levels[load.lod].mesh;
                        let run = r.first as usize..r.first as usize + r.full;
                        for (i, s) in run.clone().zip(&instances[run]) {
                            motion.note(i, s, mesh, self.origins[i]);
                        }
                    }
                    let was = &models.spare.as_ref().expect("turned about").pos;
                    motion.finish(
                        device,
                        queue,
                        &views,
                        [&models.skin_pos, was, &models.origins],
                    );
                    self.motion = Some((motion, views));
                }
                self.models = Some(models);
            }
            let models = self.models.as_ref().expect("models were just put back");
            let header = [
                self.jobs.len() as u32,
                self.threads,
                models.split,
                self.posed,
            ];
            queue.write_buffer(&models.jobs, 0, bytemuck::bytes_of(&header));
            queue.write_buffer(&models.jobs, 16, bytemuck::cast_slice(&self.jobs));
            queue.write_buffer(
                &models.origins,
                0,
                bytemuck::cast_slice(&self.origins[..top]),
            );
            self.uploaded += (16 + self.jobs.len() * JOB_BYTES + top * 4) as u64;
        }
        if let Some(models) = &mut self.models {
            let split = models.split;
            if models.still.finish(device, queue, split) {
                let groups = models
                    .still
                    .rebind(device, &self.skin_layout, &models.parts());
                models.still.set_groups(groups);
            }
        }
        left_out
    }

    /// Plan the settled runs: figures whose meshes are kept (or made now) are
    /// drawn from them, and the run is left with the rest, to be skinned.
    /// `staged` takes the frame's instances, each settled run's in the order
    /// it is drawn.
    fn plan_still(&mut self, instances: &[SoldierInstance], can_make: bool) {
        let Some(ModelGpu { still, levels, .. }) = &mut self.models else {
            return;
        };
        self.staged.clear();
        self.staged.extend_from_slice(instances);
        self.still_order.begin();
        let settled = |(r, _): &(&mut Run, &mut Load)| r.settled;
        for (r, load) in (self.runs.iter_mut().zip(&mut self.loads)).filter(settled) {
            let from = r.first as usize;
            if load.n < r.full {
                self.thinned.clear();
                self.thinned
                    .extend_from_slice(&instances[from..from + r.full]);
                budget::thin(&mut self.thinned, load.n, steady_key);
                self.staged[from..from + load.n].copy_from_slice(&self.thinned);
            }
            let run = &self.staged[from..from + load.n];
            (self.still_order).read(run, r.model, load.lod, r.fit != 0, &mut still.cache);
        }
        if can_make {
            // (A few more tries than are made: one may be too large for the
            // room there is.)
            let missing = self.still_order.missing().iter();
            for &(key, _) in missing.take(2 * still::MAKES_A_FRAME) {
                let info = &levels[key.model as usize];
                still.make(key, info.levels[key.lod as usize], info.bones, info.fit);
            }
        }
        let (mut sum, mut casters) = (0u64, 0);
        let settled = self.runs.iter_mut().zip(&mut self.loads).filter(settled);
        for (k, (r, load)) in settled.enumerate() {
            let run = r.first as usize..r.first as usize + load.n;
            // As it was read: a thinned run is not as it came.
            let came = if load.n < r.full {
                self.thinned.clear();
                self.thinned.extend_from_slice(&self.staged[run.clone()]);
                &self.thinned
            } else {
                &instances[run.clone()]
            };
            let into = &mut self.staged[run];
            let laid = (self.still_order).laid(k, came, into, &mut still.cache);
            sum = sum.wrapping_add(laid.casters);
            casters += laid.kept;
            for (at, count) in self.still_order.groups(k) {
                self.kept.push(KeptDraw {
                    first: r.first,
                    end: r.first + count,
                    asked: load.asked,
                    level: r.levels[load.lod],
                    at,
                    textured: r.textured && r.levels[load.lod].textured,
                    on_screen: r.on_screen,
                    figure: r.figure,
                });
                r.first += count;
            }
            load.n -= laid.kept;
            load.bones = r.bones as usize;
            r.full = load.n;
        }
        self.still_casters = self.casters.note(sum, casters);
    }

    /// Build the planned soldiers' bone matrices, then pose their vertices
    /// with them, and those of the meshes to keep. `world` is the camera's
    /// bind group, which holds the terrain the soldiers stand on.
    pub fn skin(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        world: &wgpu::BindGroup,
        timer: Option<&mut crate::timing::GpuTimer>,
    ) {
        let Some(models) = &mut self.models else {
            return;
        };
        models.still.move_over(encoder);
        let (made, made_threads) = (models.still.made() as u32, models.still.threads());
        // Past the last figure drawn from a kept mesh.
        let kept_end = self.kept.iter().map(|d| d.end).max();
        if self.threads == 0 && made == 0 && kept_end.is_none() {
            return;
        }
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("skin soldiers"),
            timestamp_writes: timer.and_then(|t| t.compute_pass("skin")),
        });
        pass.set_bind_group(0, world, &[]);
        // Each dispatch is its own usage scope, so the skinning dispatch
        // sees the palette the posing one wrote.
        if self.threads > 0 {
            pass.set_bind_group(1, &models.skin_group, &[]);
            pass.set_pipeline(&self.pose_pipeline);
            pass.dispatch_workgroups(self.posed.min(POSE_ROW), self.posed.div_ceil(POSE_ROW), 1);
            pass.set_pipeline(&self.skin_pipeline);
            pass.dispatch_workgroups(self.threads.div_ceil(SKIN_GROUP), 1, 1);
        }
        if made > 0 {
            pass.set_bind_group(1, models.still.group(), &[]);
            pass.set_pipeline(&self.pose_pipeline);
            pass.dispatch_workgroups(made, 1, 1);
            pass.set_pipeline(&self.skin_still_pipeline);
            pass.dispatch_workgroups(made_threads.div_ceil(SKIN_GROUP), 1, 1);
        }
        if let Some(end) = kept_end {
            pass.set_bind_group(1, models.still.ground_group(), &[]);
            pass.set_pipeline(&self.still_ground_pipeline);
            pass.dispatch_workgroups(end.div_ceil(SKIN_GROUP), 1, 1);
        }
    }

    /// Bytes uploaded for this frame's figures: their instances, and the
    /// skinned ones' jobs and vertex places.
    pub fn uploaded_bytes(&self) -> u64 {
        self.uploaded
    }

    /// Vertices the skinning pass poses this frame.
    pub fn posed_vertices(&self) -> u64 {
        let made = self.models.as_ref().map_or(0, |m| m.still.threads());
        u64::from(self.threads) + u64::from(made)
    }

    /// Vertices of the figures the world pass draws, and how many of those
    /// figures are drawn from kept meshes.
    pub fn drawn_vertices(&self) -> (u64, u32) {
        let skinned: u64 = (self.draws.iter().filter(|d| d.on_screen))
            .map(|d| u64::from(d.level.len) * u64::from(d.end - d.first))
            .sum();
        let kept = self.kept.iter().filter(|d| d.on_screen);
        let (vertices, figures) = kept.fold((0, 0), |(v, n), d| {
            (
                v + u64::from(d.level.len) * u64::from(d.end - d.first),
                n + (d.end - d.first),
            )
        });
        (skinned + vertices, figures)
    }

    /// Draw the planned soldiers `which` into the frame or (with `shadow`)
    /// the shadow map. Returns draw calls, soldiers and triangles drawn.
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        shadow: bool,
        other: Option<&SoldierPipelines>,
        which: Which,
    ) -> (u32, u32, u64) {
        let (mut calls, mut drawn, mut tris) = (0, 0, 0);
        let Some(models) = self.models.as_ref() else {
            return (calls, drawn, tris);
        };
        let skinned: &[Draw] = if which == Which::Kept {
            &[]
        } else {
            &self.draws
        };
        let kept: &[KeptDraw] = if which == Which::Skinned {
            &[]
        } else {
            &self.kept
        };
        if skinned.is_empty() && kept.is_empty() {
            return (calls, drawn, tris);
        }
        pass.set_bind_group(1, &models.bind_group, &[]);
        // The Ultra textured pipeline has a group of its own (more bindings).
        let ultra = self
            .ultra
            .as_ref()
            .zip(models.ultra_group.as_ref())
            .filter(|_| !shadow && self.ultra_on);
        pass.set_index_buffer(models.indices.slice(..), wgpu::IndexFormat::Uint32);
        if !skinned.is_empty() {
            if shadow {
                pass.set_pipeline(&self.shadow_pipeline);
            } else {
                pass.set_vertex_buffer(1, self.instances.slice(..));
            }
        }
        let mut kind_now = None;
        let mut bound_at = None;
        for d in skinned.iter().filter(|d| drawn_in(d, shadow)) {
            let kind = (d.shadowless, d.textured);
            if !shadow && kind_now != Some(kind) {
                let was_ultra = matches!(kind_now, Some((false, true))) && ultra.is_some();
                match (kind, ultra) {
                    ((false, true), Some((u, group))) => {
                        pass.set_pipeline(&u.pipeline);
                        pass.set_bind_group(1, group, &[]);
                    }
                    _ => {
                        pass.set_pipeline(match kind {
                            (true, _) => &self.ghost_pipeline,
                            (false, true) => other.map_or(&self.textured_pipeline, |o| &o.textured),
                            (false, false) => other.map_or(&self.pipeline, |o| &o.plain),
                        });
                        if was_ultra {
                            pass.set_bind_group(1, &models.bind_group, &[]);
                        }
                    }
                }
                kind_now = Some(kind);
            }
            // The sun only needs a silhouette, so its pass never draws the
            // finer meshes, however close the soldier is to the camera.
            let [first, len] = d.level.drawn(shadow);
            // Indices count from the level's first vertex, so the bound
            // vertices start there. (Never with a base vertex: the Macs
            // GitHub tests on draw the wrong vertices when it isn't zero.)
            if !shadow && bound_at != Some(d.level.first) {
                pass.set_vertex_buffer(0, models.level_vertices(d.level));
                bound_at = Some(d.level.first);
            }
            pass.draw_indexed(first..first + len, 0, d.first..d.end);
            calls += 1;
            drawn += d.end - d.first;
            tris += u64::from(len / 3) * u64::from(d.end - d.first);
        }
        if !kept.is_empty() {
            let still = &models.still;
            if shadow {
                pass.set_pipeline(&self.kept_shadow_pipeline);
                pass.set_vertex_buffer(0, self.instances.slice(..));
                pass.set_vertex_buffer(1, still.grounds());
            } else {
                pass.set_bind_group(1, &models.bind_group, &[]);
                pass.set_vertex_buffer(1, self.instances.slice(..));
                pass.set_vertex_buffer(2, still.grounds());
            }
            let mut textured_now = None;
            for d in kept.iter().filter(|d| shadow || d.on_screen) {
                let level = d.level;
                let positions = still.positions(d.at, level.len);
                if shadow {
                    pass.set_vertex_buffer(2, positions);
                } else {
                    if textured_now != Some(d.textured) {
                        let was_ultra = textured_now == Some(true) && ultra.is_some();
                        match (d.textured, ultra) {
                            (true, Some((u, group))) => {
                                pass.set_pipeline(&u.kept);
                                pass.set_bind_group(1, group, &[]);
                            }
                            (textured, _) => {
                                pass.set_pipeline(if textured {
                                    other.map_or(&self.kept_textured_pipeline, |o| &o.kept_textured)
                                } else {
                                    other.map_or(&self.kept_pipeline, |o| &o.kept)
                                });
                                if was_ultra {
                                    pass.set_bind_group(1, &models.bind_group, &[]);
                                }
                            }
                        }
                        textured_now = Some(d.textured);
                    }
                    pass.set_vertex_buffer(0, models.level_vertices(level));
                    pass.set_vertex_buffer(3, positions);
                    pass.set_vertex_buffer(4, still.shading(d.at, level.len));
                }
                let [first, len] = level.drawn(shadow);
                pass.draw_indexed(first..first + len, 0, d.first..d.end);
                calls += 1;
                drawn += d.end - d.first;
                tris += u64::from(len / 3) * u64::from(d.end - d.first);
            }
        }
        (calls, drawn, tris)
    }

    /// Draw how far the men on the screen moved; the number of draw calls.
    pub fn draw_motion(&self, pass: &mut wgpu::RenderPass<'_>) -> u32 {
        let (Some(models), Some((motion, _))) = (&self.models, &self.motion) else {
            return 0;
        };
        if self.draws.is_empty() || !motion.bind(pass) {
            return 0;
        }
        pass.set_index_buffer(models.indices.slice(..), wgpu::IndexFormat::Uint32);
        let mut calls = 0;
        for d in (self.draws.iter()).filter(|d| d.on_screen && !d.shadowless) {
            let [first, len] = d.level.drawn(false);
            pass.draw_indexed(first..first + len, 0, d.first..d.end);
            calls += 1;
        }
        calls
    }

    /// Soft dark patches on the ground under the men drawn near enough (and
    /// whatever else is drawn at the finest levels), after the soldiers so
    /// they hide them; the number of draw calls.
    pub fn draw_contacts(&self, pass: &mut wgpu::RenderPass<'_>) -> u32 {
        pass.set_pipeline(&self.contact_pipeline);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        let mut calls = 0;
        let patched = |asked: usize, figure: Figure| {
            asked <= CONTACT_MAX_LOD_OTHERS
                || (asked <= CONTACT_MAX_LOD && figure == Figure::Living)
        };
        let skinned = (self.draws.iter())
            .filter(|d| !d.shadowless && d.on_screen && patched(d.asked, d.figure))
            .map(|d| d.first..d.end);
        let kept = (self.kept.iter())
            .filter(|d| d.on_screen && patched(d.asked, d.figure))
            .map(|d| d.first..d.end);
        // Adjacent runs (the batches are usually laid out in instance
        // order) go in one call.
        let mut run = 0..0;
        for d in skinned.chain(kept) {
            if d.start != run.end {
                if !run.is_empty() {
                    pass.draw(0..4, run.clone());
                    calls += 1;
                }
                run.start = d.start;
            }
            run.end = d.end;
        }
        if !run.is_empty() {
            pass.draw(0..4, run);
            calls += 1;
        }
        calls
    }
}

pub(crate) fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    soldiers: &SoldiersGpu,
    m: &Models<'_>,
    detail: Option<&gc_assets::detail::Detail<'_>>,
    halved: u8,
) -> Result<ModelGpu, String> {
    let mut up = Uploader::new(device, queue);
    let empty = |label, size: usize, usage| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: size as u64,
            usage,
            mapped_at_creation: false,
        })
    };
    let mut levels = level_vertices(m);
    // The skinning pass's bindings must hold the vertices (see
    // `vertex_split`), and the buffer itself must fit.
    let count = levels.vertices.len() as u64;
    let limits = device.limits();
    let split = vertex_split(&limits, count);
    let parts = vertex_bindings(&limits).len() as u64;
    if count > split * parts || count * VERTEX_BYTES > limits.max_buffer_size {
        return Err(format!(
            "{} MB of model vertices, more than this GPU binds ({parts} times {} MB) or holds ({} MB)",
            (count * VERTEX_BYTES) >> 20,
            limits.max_storage_buffer_binding_size >> 20,
            limits.max_buffer_size >> 20
        ));
    }
    let split = split as u32;
    let vertices = up.buffer(
        "model vertices",
        bytemuck::cast_slice(&levels.vertices),
        wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::STORAGE,
    );
    let indices = up.buffer(
        "model indices",
        bytemuck::cast_slice(&levels.indices),
        wgpu::BufferUsages::INDEX,
    );
    // Hundreds of megabytes with all the art, done with before the maps.
    levels.vertices = Vec::new();
    levels.indices = Vec::new();
    let origins = empty(
        "skin origins",
        MAX_SOLDIER_INSTANCES * 4,
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    );
    let jobs = empty(
        "skin jobs",
        16 + MAX_JOBS * JOB_BYTES,
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    );
    let rows = m.bone_rows().max(1);
    let size = wgpu::Extent3d {
        width: BONE_TEXELS_PER_ROW,
        height: rows,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("bone animation"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let mut texels: Vec<[u16; 4]> = m.bones.to_vec();
    texels.resize((BONE_TEXELS_PER_ROW * rows) as usize, [0; 4]);
    up.texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        bytemuck::cast_slice(&texels),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(BONE_TEXELS_PER_ROW * 8),
            rows_per_image: Some(rows),
        },
        size,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    // Without BC7, or room for every material's layers, the textured
    // models draw in their vertex colours.
    let textures = device
        .features()
        .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
        && m.materials() > 0
        && bank_layers(m)
            .iter()
            .all(|&n| n <= device.limits().max_texture_array_layers);
    let materials = Materials::upload(&mut up, m, textures, halved)?;
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("soldier materials"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: 4,
        ..Default::default()
    });
    let detail = DetailGpu::new(&mut up, detail);
    let (anim_head, fits) = anim_gpu(m);
    let levels_of = levels
        .models
        .iter()
        .zip(m.models)
        .zip(fits)
        .map(|((levels, r), fit)| ModelInfo {
            levels: *levels,
            textured: textures
                && m.vertices
                    .get(r.first_vertex as usize)
                    .is_some_and(|v| v.material > 0),
            bones: r.bones,
            fit,
        });
    // The poses straight from the pack, then the skeletons and fits after.
    let poses = 1 + m.anim.frames.len() as u64;
    let anim_bytes = (poses + anim_head.len() as u64) * 16;
    if anim_bytes > limits.max_storage_buffer_binding_size {
        return Err(format!(
            "{} MB of skeletons and moves, more than this GPU binds ({} MB)",
            anim_bytes >> 20,
            limits.max_storage_buffer_binding_size >> 20
        ));
    }
    let anim = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("skeletons and poses"),
        size: anim_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    up.write(&anim, 16, bytemuck::cast_slice(m.anim.frames));
    up.write(&anim, poses * 16, bytemuck::cast_slice(&anim_head));
    let (skin_pos, skin_shade) = skin_buffers(device, SKIN_START);
    let palette = palette_buffer(device, PALETTE_START);
    let parts = Parts {
        vertices: &vertices,
        split,
        origins: &origins,
        jobs: &jobs,
        skin_pos: &skin_pos,
        skin_shade: &skin_shade,
        palette: &palette,
        anim: &anim,
        bones: &view,
        materials: &materials,
        sampler: &sampler,
        detail: &detail.view,
        detail_sampler: &detail.sampler,
    };
    let (bind_group, skin_group) = bind_groups(device, soldiers, &parts);
    let still = StillGpu::new(
        device,
        &soldiers.skin_layout,
        &parts,
        &soldiers.instances,
        soldiers.still_bytes,
    );
    Ok(ModelGpu {
        fixed_bytes: vertices.size()
            + indices.size()
            + origins.size()
            + jobs.size()
            + anim.size()
            + (texels.len() * 8) as u64
            + if textures {
                map_bytes(m) >> (2 * halved)
            } else {
                4
            },
        vertices,
        indices,
        origins,
        jobs,
        skin_pos,
        skin_shade,
        skin_capacity: SKIN_START,
        palette,
        palette_capacity: PALETTE_START,
        anim,
        still,
        bones: view,
        materials,
        sampler,
        detail,
        bind_group,
        ultra_group: None,
        spare: None,
        skin_group,
        levels: levels_of.collect(),
        split,
    })
}

/// The anim buffer the pose pass reads (`anim` in world.wgsl) is vectors
/// of four words: one unused, then every joint pose of the pack (as stored:
/// eight half floats each), then what this returns, which starts right after
/// them, with per model where its fit starts (0 for none):
///
/// - Per skeleton, a vector per joint: its parent (255 for a root), depth,
///   the masks it is in (one bit each), and its role (low byte), mirror
///   (next byte) and fix (the third byte, see [`rig_of`]).
/// - Per fitted model: its skeleton's first joint, joint count, deepest
///   depth and first pose, then its skeleton's rig ([`rig_of`]), then its
///   skeleton-to-model matrix and per bone its fix, three rows of floats
///   each.
fn anim_gpu(m: &Models<'_>) -> (Vec<[u32; 4]>, Vec<u32>) {
    let start = 1 + m.anim.frames.len() as u32;
    let mut out = Vec::new();
    let mut joints_at = Vec::with_capacity(m.anim.skeletons.len());
    let mut deepest = Vec::with_capacity(m.anim.skeletons.len());
    let mut rigs = Vec::with_capacity(m.anim.skeletons.len());
    for s in 0..m.anim.skeletons.len() {
        joints_at.push(start + out.len() as u32);
        let joints = m.anim.joints_of(s);
        // The loader has checked that the parents do not loop.
        let depths = gc_assets::anim::depths(joints).unwrap_or_default();
        deepest.push(depths.iter().copied().max().map_or(0, u32::from));
        let (head, fixes) = rig_of(joints);
        rigs.push(head);
        for ((j, depth), fix) in joints.iter().zip(depths).zip(fixes) {
            out.push([
                u32::from(j.parent),
                u32::from(depth),
                u32::from(j.masks),
                u32::from(j.role) | u32::from(j.mirror) << 8 | u32::from(fix) << 16,
            ]);
        }
    }
    let fits = (0..m.models.len())
        .map(|model| {
            let Some(fit) = m.anim.fit(model) else {
                return 0;
            };
            let at = start + out.len() as u32;
            let s = fit.skeleton as usize;
            let skeleton = &m.anim.skeletons[s];
            out.push([
                joints_at[s],
                skeleton.joints,
                deepest[s],
                1 + skeleton.first_pose,
            ]);
            out.push(rigs[s]);
            let fixes =
                &m.anim.fixes[fit.first_fix as usize..][..1 + m.models[model].bones as usize];
            // A soldier stands on his feet: moved forward from where the
            // bake centred him (`Models::feet_shift`).
            let mut pre = fixes[0];
            pre[11] += m.feet_shift(model);
            out.extend_from_slice(bytemuck::cast_slice::<_, [u32; 4]>(&[pre]));
            out.extend_from_slice(bytemuck::cast_slice::<_, [u32; 4]>(&fixes[1..]));
            at
        })
        .collect();
    (out, fits)
}

/// A joint missing from a skeleton's rig.
const NO_JOINT: u32 = 255;

/// The joints `cs_pose` bends for foot IK and turns for look-at, and which
/// of its fixes each joint takes. The rig is one vector: the left leg's
/// upper, lower and foot joints (a byte each; `NO_JOINT` for both legs
/// unless each is a chain it can bend), the right leg's, then chest, neck
/// and head. A joint takes the fix
/// of the nearest of those at or above it: 1 to 3 the left leg's upper, lower
/// and foot, 4 to 6 the right's, 7 to 9 chest, neck and head, 0 none (only
/// the drop of the whole body).
fn rig_of(joints: &[JointRecord]) -> ([u32; 4], Vec<u8>) {
    let find = |r: Role| joints.iter().position(|j| j.role == r as u8);
    let leg = |upper, lower, foot| {
        let (u, l, f) = (find(upper)?, find(lower)?, find(foot)?);
        // Only a chain the two-bone solve can bend.
        (usize::from(joints[f].parent) == l && usize::from(joints[l].parent) == u)
            .then_some([u, l, f])
    };
    let mut fixed = [None; 9];
    // Both legs or neither: the body drops to the lower foot, so a leg that
    // cannot bend would sink into the ground.
    if let (Some(l), Some(r)) = (
        leg(Role::UpperLegL, Role::LowerLegL, Role::FootL),
        leg(Role::UpperLegR, Role::LowerLegR, Role::FootR),
    ) {
        fixed[..3].copy_from_slice(&l.map(Some));
        fixed[3..6].copy_from_slice(&r.map(Some));
    }
    for (k, r) in [Role::Chest, Role::Neck, Role::Head]
        .into_iter()
        .enumerate()
    {
        fixed[6 + k] = find(r);
    }
    let byte = |j: Option<usize>| j.map_or(NO_JOINT, |j| j as u32);
    let word = |k: usize| byte(fixed[k]) | byte(fixed[k + 1]) << 8 | byte(fixed[k + 2]) << 16;
    let fixes = (0..joints.len())
        .map(|j| {
            let mut at = j;
            // The loader has checked that the parents do not loop.
            for _ in 0..joints.len() {
                if let Some(k) = fixed.iter().position(|&f| f == Some(at)) {
                    return k as u8 + 1;
                }
                match joints[at].parent {
                    p if usize::from(p) < joints.len() => at = usize::from(p),
                    _ => break,
                }
            }
            0
        })
        .collect();
    ([word(0), word(3), word(6), 0], fixes)
}

/// Texels a side of the arrays the materials' maps lie in. A material goes in
/// the array of its own size; one bigger than the last goes in that without
/// its largest mips.
const BANK_SIDES: [u32; 3] = [TEXTURE_SIZE, 1024, 2048];
/// Each array's first binding (its layers as sRGB, the next as linear).
const BANK_BINDINGS: [u32; 3] = [1, 18, 20];
/// The binding of the materials' table (`material_table` in world.wgsl).
const MATERIAL_TABLE: u32 = 22;

/// One array of [`Materials`].
struct Bank {
    srgb: wgpu::TextureView,
    linear: wgpu::TextureView,
}

/// Every model's maps on the GPU: an array of layers for each size of map,
/// and which array and layer each material's start at.
pub(crate) struct Materials {
    banks: [Bank; BANK_SIDES.len()],
    table: wgpu::Buffer,
    arrays: [wgpu::Texture; BANK_SIDES.len()],
    /// Each material's record, and its first layer in its array, if any
    /// model wears it. Empty when the models draw without maps.
    places: Vec<(MaterialRecord, Option<u32>)>,
    /// How many times the maps' sides are halved.
    halved: u8,
}

/// The array a material of `side` texels a side goes in.
fn bank_of(side: u32) -> usize {
    let fits = BANK_SIDES.iter().position(|&s| side <= s);
    fits.unwrap_or(BANK_SIDES.len() - 1)
}

/// Which of `m`'s materials a model that may be drawn wears: not those of
/// models others have replaced alone, which would fill the GPU for nothing.
fn worn(m: &Models<'_>) -> Vec<bool> {
    let mut worn = vec![false; m.materials()];
    for r in m.models.iter().filter(|r| !r.replaced()) {
        let own = &m.vertices[r.first_vertex as usize..][..r.vertex_count as usize];
        for v in own.iter().filter(|v| v.material > 0) {
            worn[r.painted_with(v) - 1] = true;
        }
    }
    worn
}

/// The materials of `m` that are worn, by number.
fn worn_materials(m: &Models<'_>) -> impl Iterator<Item = (usize, MaterialRecord)> {
    (worn(m).into_iter().enumerate())
        .filter(|&(_, worn)| worn)
        .map(|(n, _)| (n, m.material(n)))
}

/// How many layers each array of `m`'s maps has.
fn bank_layers(m: &Models<'_>) -> [u32; BANK_SIDES.len()] {
    let mut layers = [0; BANK_SIDES.len()];
    for (_, r) in worn_materials(m) {
        layers[bank_of(r.side)] += r.layers() as u32;
    }
    layers
}

/// Bytes of all of `m`'s maps that are worn, whether or not it holds them
/// itself.
fn map_bytes(m: &Models<'_>) -> u64 {
    let blocks: usize = worn_materials(m).map(|(_, r)| r.blocks()).sum();
    (blocks * size_of::<Block>()) as u64
}

/// A material's entry in the table: its first layer in its array (bits 0 to
/// 11), the array (12 and 13), its flags (16 on) and the seasons it has a
/// look for (19 on).
fn table_entry(bank: usize, first: u32, r: &MaterialRecord) -> u32 {
    first
        | (bank as u32) << 12
        | u32::from(r.flags & (CUTOUT | SHADED | GLASS)) << 16
        | u32::from(r.seasons) << 19
}

impl Materials {
    /// The bindings [`Materials::entries`] fills, at the numbers `models_layout_entries`
    /// has them, for a group of nothing else.
    pub(crate) fn layout_entries() -> Vec<wgpu::BindGroupLayoutEntry> {
        let mut entries = models_layout_entries().to_vec();
        entries.retain(|e| {
            let maps = BANK_BINDINGS
                .iter()
                .any(|&at| e.binding == at || e.binding == at + 1);
            maps || e.binding == 3 || e.binding == MATERIAL_TABLE
        });
        entries
    }

    pub(crate) fn entries<'a>(
        &'a self,
        sampler: &'a wgpu::Sampler,
    ) -> Vec<wgpu::BindGroupEntry<'a>> {
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let view = wgpu::BindingResource::TextureView;
        let mut entries = vec![
            entry(3, wgpu::BindingResource::Sampler(sampler)),
            entry(MATERIAL_TABLE, self.table.as_entire_binding()),
        ];
        for (bank, at) in self.banks.iter().zip(BANK_BINDINGS) {
            entries.push(entry(at, view(&bank.srgb)));
            entries.push(entry(at + 1, view(&bank.linear)));
        }
        entries
    }

    /// Upload every layer with its mips (BC7), or only make room for them
    /// when `m` was joined without its maps ([`Materials::put`]). An array
    /// nothing goes in, and every array without `textures`, is a single
    /// blank texel, since the binding must exist. Every map is left without its
    /// `halved` largest mips.
    pub(crate) fn upload(
        up: &mut Uploader<'_>,
        m: &Models<'_>,
        textures: bool,
        halved: u8,
    ) -> Result<Materials, String> {
        let layers = if textures { bank_layers(m) } else { [0; 3] };
        let arrays: [wgpu::Texture; BANK_SIDES.len()] = std::array::from_fn(|k| {
            let (format, side) = match layers[k] {
                0 => (wgpu::TextureFormat::Rgba8Unorm, 1),
                _ => (wgpu::TextureFormat::Bc7RgbaUnorm, BANK_SIDES[k] >> halved),
            };
            up.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("model materials"),
                size: wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: layers[k].max(1),
                },
                mip_level_count: if side == 1 { 1 } else { mips_of(side) },
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[format.add_srgb_suffix()],
            })
        });
        let mut table = [0u32; MAX_MATERIALS];
        let mut next = [0; BANK_SIDES.len()];
        let mut places = Vec::new();
        if textures {
            places.extend((0..m.materials()).map(|n| (m.material(n), None)));
            for (n, r) in worn_materials(m) {
                let k = bank_of(r.side);
                table[n] = table_entry(k, next[k], &r);
                places[n].1 = Some(next[k]);
                next[k] += r.layers() as u32;
            }
        }
        let buffer = up.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("material table"),
            size: size_of_val(&table) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        up.write(&buffer, 0, bytemuck::cast_slice(&table));
        let banks = arrays.each_ref().map(|t| {
            let view = |format: wgpu::TextureFormat| {
                t.create_view(&wgpu::TextureViewDescriptor {
                    format: Some(format),
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                })
            };
            Bank {
                srgb: view(t.format().add_srgb_suffix()),
                linear: view(t.format()),
            }
        });
        let materials = Materials {
            banks,
            table: buffer,
            arrays,
            places,
            halved,
        };
        if !m.textures.is_empty() {
            materials.put(up, 0, m)?;
        }
        Ok(materials)
    }

    /// Upload the maps of `m`, whose materials are those from `first` on in
    /// the models these were made for.
    pub fn put(&self, up: &mut Uploader<'_>, first: usize, m: &Models<'_>) -> Result<(), String> {
        if self.places.is_empty() {
            return Ok(());
        }
        let own = (0..m.materials()).map(|n| m.material(n));
        let places = self.places.get(first..first + own.len());
        let alike = |places: &&[(MaterialRecord, Option<u32>)]| {
            let look = |r: &MaterialRecord| (r.side, r.seasons, r.flags);
            places
                .iter()
                .map(|(r, _)| look(r))
                .eq(own.clone().map(|r| look(&r)))
        };
        let Some(places) = places.filter(alike) else {
            return Err(format!("materials from {first} on are not these maps'"));
        };
        // No pack has one yet; its half-size layer needs an array of its own.
        if own.clone().any(|r| r.flags & HALF_GLOW != 0) {
            return Err("a glow layer of half size is not drawn yet".into());
        }
        for (r, &(_, at)) in own.zip(places) {
            let Some(at) = at else {
                continue;
            };
            let k = bank_of(r.side);
            // A map bigger than its array leaves its largest mips behind, as do
            // all of them where the maps are halved.
            let side = r.side.min(BANK_SIDES[k]) >> self.halved;
            let skip = blocks_per_layer(r.side) - blocks_per_layer(side);
            for layer in 0..r.layers() {
                let blocks = &m.textures[r.layer(layer)][skip..];
                let to = at + layer as u32;
                upload_bc7_layers_from(up, &self.arrays[k], blocks, side, mips_of(side), to);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vertex_names_any_material_a_joined_pack_holds() {
        let mut r: ModelRecord = bytemuck::Zeroable::zeroed();
        let mut v: ModelVertex = bytemuck::Zeroable::zeroed();
        for (first, own) in [(0, 1), (0, 255), (1, 255), (300, 1), (900, 124)] {
            for sign in [-127i8, 127] {
                r.first_material = first;
                v.material = own;
                v.tangent[3] = sign;
                let g = numbered(&r, v);
                // As `textured` in world.wgsl reads it back.
                let w = f32::from(g.tangent[3]) / 127.0;
                let past = 127 - (w.abs() * 127.0).round() as usize;
                let n = past * 255 + usize::from(g.material) - 1;
                assert_eq!(n, r.painted_with(&v) - 1);
                assert_eq!(w < 0.0, sign < 0);
            }
        }
        v.material = 0;
        assert_eq!(numbered(&r, v), v, "a far mesh's colours are left alone");
    }

    #[test]
    fn a_map_goes_in_the_array_of_its_size() {
        assert_eq!([512, 1024, 2048, 4096].map(bank_of), [0, 1, 2, 2]);
        // The most layers a GPU gives an array fit the entry's twelve bits.
        let r = MaterialRecord {
            first_block: 0,
            side: 2048,
            seasons: 0b11000,
            flags: 5,
        };
        assert_eq!(
            table_entry(2, 2047, &r),
            2047 | 2 << 12 | 5 << 16 | 0b11 << 22
        );
    }

    #[test]
    fn a_pitch_is_a_tip_toward_the_back_for_a_climb_and_the_front_for_a_descent() {
        assert_eq!(pitch_bytes(0.0)[0], 0, "level is upright");
        let up = pitch_bytes(0.2);
        let down = pitch_bytes(-0.2);
        assert_eq!(up[0], down[0]);
        assert!((32..=33).contains(&up[0]), "{up:?}");
        assert_eq!((up[1], down[1]), (128, 0));
        // Never the quarter turn that means lying down.
        assert_eq!(pitch_bytes(5.0)[0], 254);
    }

    #[test]
    fn the_rig_names_the_legs_it_can_bend_and_each_joint_takes_its_fix() {
        let j = |parent: u8, role: Role| JointRecord {
            parent,
            masks: 1,
            mirror: 0,
            role: role as u8,
        };
        // hips, chest, head, left leg (upper, lower, foot, toe), a right leg
        // whose foot hangs off the upper leg, and a hand on the chest.
        let mut joints = vec![
            j(gc_assets::anim::ROOT, Role::Hips),
            j(0, Role::Chest),
            j(1, Role::Head),
            j(0, Role::UpperLegL),
            j(3, Role::LowerLegL),
            j(4, Role::FootL),
            j(5, Role::None),
            j(0, Role::UpperLegR),
            j(7, Role::LowerLegR),
            j(7, Role::FootR),
            j(1, Role::None),
        ];
        let none = NO_JOINT | NO_JOINT << 8 | NO_JOINT << 16;
        // One leg that cannot bend leaves both alone.
        let (head, fixes) = rig_of(&joints);
        assert_eq!(head[..2], [none, none]);
        assert_eq!(head[2], 1 | NO_JOINT << 8 | 2 << 16);
        assert_eq!(fixes, vec![0, 7, 9, 0, 0, 0, 0, 0, 0, 0, 7]);
        // With the right foot on its lower leg, both legs bend.
        joints[9].parent = 8;
        let (head, fixes) = rig_of(&joints);
        assert_eq!(head[0], 3 | 4 << 8 | 5 << 16);
        assert_eq!(head[1], 7 | 8 << 8 | 9 << 16);
        assert_eq!(fixes, vec![0, 7, 9, 1, 2, 3, 3, 4, 5, 6, 7]);
    }

    /// One model of six vertices (a strip), with a different mesh at each
    /// level of detail.
    fn strip() -> (Vec<ModelRecord>, Vec<ModelVertex>, Vec<u16>) {
        let mut record = ModelRecord::zeroed();
        record.vertex_count = 6;
        // Level 0 uses all six vertices, 1 uses 0 to 3, 2 uses 0, 2 and 4,
        // and 3 uses 0, 2 and 5.
        let meshes: [&[u16]; LODS] = [
            &[0, 1, 2, 1, 3, 2, 2, 3, 4, 3, 5, 4],
            &[0, 1, 2, 1, 3, 2],
            &[0, 2, 4],
            &[0, 2, 5],
        ];
        let mut indices = Vec::new();
        for (lod, mesh) in meshes.iter().enumerate() {
            record.lods[lod] = [indices.len() as u32, mesh.len() as u32];
            indices.extend_from_slice(mesh);
        }
        let vertices = (0..6)
            .map(|i| {
                let mut v = ModelVertex::zeroed();
                v.pos = [i, 0, 0];
                v
            })
            .collect();
        (vec![record], vertices, indices)
    }

    fn models<'a>(
        records: &'a [ModelRecord],
        vertices: &'a [ModelVertex],
        indices: &'a [u16],
    ) -> Models<'a> {
        Models {
            models: records,
            vertices,
            indices,
            clips: &[],
            bones: &[],
            textures: &[],
            materials: &[],
            anim: Default::default(),
        }
    }

    #[test]
    fn a_level_holds_only_the_vertices_its_meshes_use() {
        let (records, vertices, indices) = strip();
        let m = models(&records, &vertices, &indices);
        let out = level_vertices(&m);
        let [l0, l1, l2, l3] = out.models[0];
        // The finest level poses everything. The others pose what their own
        // mesh and the shadow mesh (level 2 at the finest) use together.
        assert_eq!([l0.len, l1.len, l2.len, l3.len], [6, 5, 3, 3]);
        // They share what they can: the last level has its own copy.
        assert_eq!(out.vertices.len(), 9);
        assert!(l1.first + l1.len <= 6 && l2.first + l2.len <= 6);
        assert_eq!(l3.first, 6);
    }

    #[test]
    fn levels_share_vertices_wherever_each_ones_lie_together() {
        let whole = |used: &[u8], shared| {
            share(used, shared).map(|(order, levels)| {
                for (lod, [first, len]) in levels.into_iter().enumerate() {
                    let theirs = &order[first as usize..(first + len) as usize];
                    let mut theirs: Vec<u16> = theirs.iter().map(|v| v.1).collect();
                    theirs.sort_unstable();
                    let all =
                        (0..used.len() as u16).filter(|i| used[usize::from(*i)] & 1 << lod != 0);
                    assert!(theirs.into_iter().eq(all), "level {lod}");
                }
                order.len()
            })
        };
        // Level 3 a far mesh with vertices of its own: nothing is copied.
        assert_eq!(whole(&[1, 1, 3, 7, 2, 8, 8], 0b1111), Some(7));
        // Cut from the others, it cannot also lie beside its own.
        let nested = [1, 3, 7, 15, 2, 8];
        assert_eq!(whole(&nested, 0b1111), None);
        assert_eq!(whole(&nested, 0b0111), Some(7));
        // Whatever the levels use, one on its own lies together.
        let any: Vec<u8> = (0..16).collect();
        assert_eq!(whole(&any, 0), Some(32));
    }

    #[test]
    fn the_wide_split_finds_the_shader_to_change() {
        let world = crate::rock::world_source_for(false);
        assert!(world.contains(SET_VERTEX));
        let wide = split_wide(&world, &[9, 14, 24, 25]);
        assert!(wide.contains("case 3u: { return set_vertices_25[at]; }"));
        assert!(!wide.contains(SET_VERTEX));
    }

    #[test]
    fn indices_still_name_the_same_vertices() {
        let (records, vertices, indices) = strip();
        let m = models(&records, &vertices, &indices);
        let out = level_vertices(&m);
        for (lod, level) in out.models[0].iter().enumerate() {
            let shadow_lod = lod.max(SHADOW_MIN_LOD);
            for (mesh, source) in [(level.mesh, lod), (level.shadow_mesh, shadow_lod)] {
                let [first, len] = mesh;
                let [from, count] = records[0].lods[source];
                assert_eq!(len, count);
                for k in 0..len as usize {
                    let new = out.indices[first as usize + k] as usize;
                    // Within the level's own vertices, and the same one.
                    assert!(new < level.len as usize);
                    let old = indices[from as usize + k] as usize;
                    assert_eq!(
                        out.vertices[level.first as usize + new].pos,
                        vertices[old].pos
                    );
                }
            }
        }
    }

    #[test]
    fn a_far_level_is_plain_and_the_levels_before_it_cast_level_1() {
        let (mut records, mut vertices, mut indices) = strip();
        vertices.iter_mut().for_each(|v| v.material = 1);
        for (lod, i) in [(2, 6), (3, 7)] {
            let mut far = ModelVertex::zeroed();
            far.normal[3] = gc_assets::model::COARSE_MARK as i8;
            vertices.push(far);
            records[0].lods[lod] = [indices.len() as u32, 3];
            indices.extend([i; 3]);
        }
        records[0].vertex_count = vertices.len() as u32;
        let out = level_vertices(&models(&records, &vertices, &indices));
        let levels = out.models[0];
        assert_eq!(levels.map(|l| l.textured), [true, true, false, false]);
        let [l0, l1, l2, l3] = levels;
        assert_eq!(l0.shadow_mesh[1], records[0].lods[1][1]);
        // Level 1's vertices are among level 0's, so its shadow poses no more.
        assert_eq!((l0.len, l1.len), (6, 4));
        assert_eq!(l1.shadow_mesh, l1.mesh);
        assert_eq!([l2.shadow_mesh, l3.shadow_mesh], [l2.mesh, l3.mesh]);
    }

    #[test]
    fn the_shadow_mesh_is_never_finer_than_the_limit() {
        let (records, vertices, indices) = strip();
        let m = models(&records, &vertices, &indices);
        let out = level_vertices(&m);
        let [l0, l1, l2, l3] = out.models[0];
        assert_eq!(l0.shadow_mesh[1], records[0].lods[SHADOW_MIN_LOD][1]);
        assert_eq!(l1.shadow_mesh[1], records[0].lods[SHADOW_MIN_LOD][1]);
        // From there on the sun draws what the camera does.
        assert_eq!(l2.shadow_mesh, l2.mesh);
        assert_eq!(l3.shadow_mesh, l3.mesh);
    }
}
