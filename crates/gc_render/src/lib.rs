//! Grubcraft renderer: wgpu on Metal (macOS), DirectX 12 (Windows) and Vulkan.
//!
//! Current scope: heightmap terrain drawn in frustum-culled chunks, soldier
//! models animated from a bone texture (one instanced draw per model and
//! level of detail), and instanced boxes for markers, arrows and unit types
//! without a model, all lit by the sun with a shadow map, drawn in HDR and
//! tone-mapped with a glow around the brightest light. See
//! `docs/10-architecture.md#rendering` for where this is heading.
//!
//! The renderer knows nothing about windows or input: the caller hands it a
//! surface target and per-frame camera and instance data.

mod art_packs;
mod baked;
mod beyond;
mod bridge_bend;
mod budget;
mod calm;
mod chunks;
mod contact;
mod covered;
mod cull;
mod debug_font;
mod detail;
mod ecology;
mod effects;
mod faction_ground;
mod families;
mod frame;
mod grade_lut;
mod grass;
mod ground_cut;
mod ground_ultra;
mod kept_ground;
mod lights;
mod look;
mod map_data;
mod motion;
mod overlay;
mod particle_atlas;
mod particles;
mod plant_maps;
mod plants;
mod post;
mod quality;
mod real;
mod rock;
mod scenery;
mod scenery_ultra;
mod screen;
mod scroll;
mod settle;
mod shader;
mod shadow_ultra;
mod shadows;
mod soldiers;
mod soldiers_ultra;
mod start;
mod still;
mod still_plan;
mod surface;
mod targets;
mod temporal;
mod timing;
mod trample;
mod ui_pictures;
mod ui_text;
mod upload;
mod water;
mod water_data;
mod water_waves;
mod weather;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

/// Tiles per terrain chunk side (chunks are the unit of culling).
pub const CHUNK_TILES: u32 = 32;
/// Quads per chunk side at the finest level of detail; vertices sit every
/// half tile.
const CHUNK_QUADS: u32 = 64;
/// Levels of detail a chunk can be drawn at. Level `n` has `CHUNK_QUADS >> n`
/// quads a side: 64, 32, 16 and 8, so a vertex every half tile, tile, two
/// tiles and four tiles. Each level's vertices are every second vertex of
/// the one below, which is what lets neighbours of different levels meet
/// without cracks (see `vs_terrain` in world.wgsl).
const TERRAIN_LEVELS: usize = 4;
// A level takes two bits of the packed instance word (`chunk_instance`).
const _: () = assert!(TERRAIN_LEVELS <= 4);
pub use rock::RELIEF_MAX;
/// Bytes of per-chunk instance data: the chunk's coordinates and a word
/// packing its level and its four neighbours' levels.
const CHUNK_INSTANCE_BYTES: u64 = 12;
/// Fixed capacity of the box instance buffer (soldiers and markers); never reallocated.
pub const MAX_BOX_INSTANCES: usize = 65_536;
pub use baked::BakedTerrain;
pub use beyond::{Image, images};
pub use bridge_bend::Bend;
pub use contact::{Occluder, TILES as CONTACT_TILES};
pub use effects::{DUST, Effects, Flash, GHOST, Glow, Heat, HitStyle, ICHOR};
pub use families::{Families, drawable};
pub use ground_cut::GroundCut;
pub use lights::{BASE_LIGHTS, MAX_LIGHTS, PointLight};
pub use look::{KNOBS, Knob, LandAir, Look, LookPreset, Weather};
pub use overlay::{MAX_OVERLAY_CHARS, UiQuad};
pub use particles::battle_fx::SheetPack;
pub use particles::spells::{Band, Mark, Ribbon, Rim, Sigil};
pub use particles::{MAX_PARTICLES, Particle, Shape, flags as particle_flags};
pub use post::{Cinema, Distortion, MAX_DISTORTIONS};
pub use quality::{
    Air, Quality, SHED_FLUTTER_AT, SHED_LIGHTS_AT, SHED_MARKS_AT, SHED_NEAR_AT, SHED_ORDER,
    SHED_PCSS_AT, SHED_SHAFTS_AT, SHED_STEPS, Spend, Tier,
};
pub use screen::Photograph;
pub use scroll::{SCROLL_SCENES, SCROLL_STRIP, SCROLL_WIDE, ScrollStrip, ScrollView};
pub use timing::GpuTimes;
pub use trample::{Resolved as ResolvedMark, Stamp, StampKind};
pub use ui_pictures::{PICTURE_SIDE, PORTRAIT_SIDE, decode_rgba};
pub use water::{ChannelWater, WaterTile};
pub use water_data::flow_vector;
/// Most quads one frame of menu UI may draw.
pub const MAX_UI_QUADS: usize = 8192;
pub use budget::Figure;
pub use scenery::{MAX_SCENERY_INSTANCES, SceneryBatch, SceneryInstance, surface_kind};
pub use soldiers::{
    BEACON_HIGHLIGHT, Budgeted, FEET_AS_POSED, GHOST_HIGHLIGHT, LAYER_ADDITIVE, MAX_JOBS,
    MAX_SOLDIER_INSTANCES, POSE_LAYERS, PoseLayer, SHADOW_MIN_LOD, SoldierBatch, SoldierInstance,
    TONE_ENGINE, TONE_NEUTRAL, budget_meter, pitch_bytes,
};
pub use still::{STILL_CACHE_BYTES, STILL_CACHE_BYTES_BATTERY};
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

use chunks::{ChunkList, TerrainGpu, chunk_floors};
pub use cull::{Cull, Shown};
use cull::{FLOOR_MARGIN, SOFT_TEXELS, Sweep, aabb_visible, frustum_planes, unit_planes};
use frame::StillKey;
use map_data::{ground_slopes, half, river_texels, water_base};
use start::GpuHealth;
pub(crate) use targets::{Hdr, Target};
use targets::{WorldTargets, make_pipeline, make_world_targets};

#[derive(Debug)]
pub enum InitError {
    Surface(wgpu::CreateSurfaceError),
    Adapter(wgpu::RequestAdapterError),
    Device(wgpu::RequestDeviceError),
    /// The GPU lacks something soldier skinning needs.
    Unsupported(&'static str),
}

impl std::fmt::Display for InitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InitError::Surface(e) => write!(f, "could not create a drawing surface: {e}"),
            InitError::Adapter(e) => write!(f, "no suitable GPU found: {e}"),
            InitError::Device(e) => write!(f, "could not open the GPU: {e}"),
            InitError::Unsupported(what) => write!(f, "this GPU cannot {what}"),
        }
    }
}

impl std::error::Error for InitError {}

/// Terrain heightmap: `size × size` samples, `samples_per_tile` per tile edge.
pub struct Terrain<'a> {
    pub size: u32,
    pub samples_per_tile: u32,
    /// Height of a sample value of `u16::MAX`, in tiles.
    pub max_height: f32,
    pub water_level: f32,
    /// Each tile's own water level in tiles, row by row, `size - 1` over
    /// `samples_per_tile` tiles a side: higher than `water_level` on a
    /// grown map's highland lakes and rivers and their shores (docs/27
    /// stage 5). Empty when every tile's water is at `water_level`.
    pub water_levels: &'a [f32],
    pub heights: &'a [u16],
    /// The cliff cells (`gc_map::Map::cliff_cells`): 1 for each half-tile cell
    /// too steep to climb, row by row, a square of `2 * tiles` cells a side;
    /// empty for none. The relief the shader adds is only on these.
    pub cliff: &'a [u8],
    /// The colour of the grass by the land it grows in, sRGB, `tint_side`
    /// texels a side over the whole map, row by row; empty for the plain
    /// palette. The terrain shader blends between texels, so borders
    /// between lands are soft.
    pub tint: &'a [[u8; 4]],
    pub tint_side: u32,
    /// How each tile's ground looks, row by row, `size - 1` over
    /// `samples_per_tile` tiles a side: red, green and blue multiply the
    /// grass (128 leaves it as it is, 255 doubles it; blended between tiles),
    /// and alpha's low four bits are one of the `GROUND_*` patterns drawn
    /// over it (0 for none), its high four how much snow lies on it whatever
    /// the weather (0 to 15, the Highland's peaks). Empty for none.
    pub look: &'a [[u8; 4]],
    /// The current on each tile's water, row by row, as the simulation's
    /// flow layer holds it (`gc_sim::Flow`: 0 for still water, else the way
    /// in the low three bits and the speed 1 to 3 above them); empty when
    /// every tile's water is still. Only the picture reads it.
    pub flow: &'a [u8],
}

/// One shaded box draped on the terrain: a soldier, a ground marker or an
/// arrow in flight. 36 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct BoxInstance {
    /// Centre on the map, in tiles.
    pub pos: [f32; 2],
    /// Unit vector the box faces.
    pub facing: [f32; 2],
    /// Width (across the facing), height and depth in tiles. A negative
    /// height is drawn as positive, but the box casts no shadow (smoke,
    /// dust and flames).
    pub size: [f32; 3],
    /// Team colour (rgb) and selection highlight (a).
    pub color: [u8; 4],
    /// Height above the ground, in tiles (arrows in flight).
    pub lift: f32,
}

/// The kinds of land the grid given to `Renderer::set_land` can hold in its
/// green byte (the shader's `LAND_*` are these).
pub const LAND_BROOD: u8 = 1;
pub const LAND_CLANS: u8 = 2;
pub const LAND_CHOIR: u8 = 3;
pub const LAND_CONCORD: u8 = 4;

/// The patterns a tile's ground look (`Terrain::look`) can ask for in its
/// alpha byte, by the name the shader's `GROUND_*` carries. They are drawn over
/// the grass where the tile is, with ragged edges.
pub const GROUND_CLASSES: [(&str, u8); 12] = [
    ("BOG", GROUND_BOG),
    ("MUD", GROUND_MUD),
    ("DAMP", GROUND_DAMP),
    ("FLOWERS", GROUND_FLOWERS),
    ("HEATHER", GROUND_HEATHER),
    ("GRAVEL", GROUND_GRAVEL),
    ("CRUST", GROUND_CRUST),
    ("RIPPLE", GROUND_RIPPLE),
    ("STRAW", GROUND_STRAW),
    ("LITTER", GROUND_LITTER),
    ("BONE", GROUND_BONE),
    ("MOSS", GROUND_MOSS),
];
pub const GROUND_BOG: u8 = 1;
pub const GROUND_MUD: u8 = 2;
pub const GROUND_DAMP: u8 = 3;
pub const GROUND_FLOWERS: u8 = 4;
pub const GROUND_HEATHER: u8 = 5;
pub const GROUND_GRAVEL: u8 = 6;
pub const GROUND_CRUST: u8 = 7;
pub const GROUND_RIPPLE: u8 = 8;
pub const GROUND_STRAW: u8 = 9;
pub const GROUND_LITTER: u8 = 10;
pub const GROUND_BONE: u8 = 11;
pub const GROUND_MOSS: u8 = 12;

/// The lowest share of the frame's resolution [`Renderer::set_world_scale`]
/// draws the world at.
pub const MIN_WORLD_SCALE: f32 = 0.5;

/// How the renderer is set up. The draw switches exist to measure what each
/// part of the frame costs on real machines.
#[derive(Clone, Copy, Debug)]
pub struct RendererOptions {
    /// Frames the GPU may queue (1 to 3). Each holds a full-window image.
    pub frame_latency: u32,
    /// Fraction of the window's pixels to render (0.25 to 1.0); the system
    /// compositor scales the image up to fill the window. Under Vulkan it
    /// does not, and only the world is drawn smaller.
    pub render_scale: f32,
    pub draw_terrain: bool,
    pub draw_blocks: bool,
    /// The sun casts shadows (an 8 MB shadow map drawn every frame).
    pub shadows: bool,
    /// Bright light glows (a chain of half-size images every frame).
    pub glow: bool,
    /// Samples a pixel for anti-aliasing: 4, or 1 for none. Falls back to 1
    /// where the GPU cannot draw the HDR image multisampled.
    pub msaa: u32,
    /// Keep what the ground is at each pixel while the camera holds still,
    /// and only light it again (see `kept_ground`): about a quarter of a
    /// still frame's work, for 32 bytes a pixel of the world's image.
    pub keep_ground: bool,
    /// Keep the posed meshes of what stands still and draw it from them
    /// ([`Renderer::set_still_cache`]). Off, everything is skinned every
    /// frame, to compare.
    pub keep_still: bool,
    /// Keep a figure only the sun sees just when its shadow can reach the
    /// view ([`Cull::shown`]), and draw it for the shadow alone. Off, every
    /// figure in the sun's square is posed and drawn like one on screen. A
    /// dev switch to compare in screenshots.
    pub sweep_casters: bool,
    /// Ultra's relief from the textures' heights (parallax on the ground
    /// near the eye, cavity occlusion, rock relief; docs/31-surface-
    /// detail.md, "Ultra textures, stage 2"). A dev switch to compare in
    /// screenshots: it is one lane of the globals (`ext.z`), not a pipeline,
    /// and does nothing below Ultra.
    pub ultra_relief: bool,
    /// The heat haze and shock rings (docs/31-surface-detail.md,
    /// "Graphics stage 4"). A dev switch to compare in screenshots; the
    /// sources are simply left out of the grade when it is off.
    pub haze: bool,
    /// Ultra's detail over buildings and units (the 512 px classes
    /// and the steep parallax; docs/31-surface-detail.md, "Ultra textures,
    /// stage 4"). A dev switch to compare in screenshots: off, Ultra
    /// draws them with High's 256 px detail as High does. It does
    /// nothing below Ultra.
    pub ultra_detail: bool,
    /// Ultra's shadows and light in the air (a second, near shadow map over
    /// the square the camera looks at, shadow edges that harden toward the
    /// foot of what casts them, and the sun's light marched through the
    /// air; docs/31-surface-detail.md, "Graphics stage 6"). A dev switch for
    /// A/B screenshots: off, Ultra draws High's shadows. It does nothing
    /// below Ultra.
    pub ultra_shadows: bool,
    /// The hue-keeping film curve and grade table, in place of
    /// the plain curve (docs/30-cinematic-lighting.md, "Air, light and
    /// colour"). A dev switch for A/B screenshots, and the tuning panel's
    /// (`Renderer::set_filmic`).
    pub filmic: bool,
    /// The tier the game will start at ([`Renderer::set_quality`] comes
    /// later).
    pub first_tier: Tier,
    /// How many times the sides of the models', plants' and Ultra ground's
    /// textures are halved.
    pub halve_maps: u8,
}

impl Default for RendererOptions {
    fn default() -> Self {
        RendererOptions {
            frame_latency: 2,
            render_scale: 1.0,
            draw_terrain: true,
            draw_blocks: true,
            shadows: true,
            glow: true,
            msaa: 4,
            keep_ground: true,
            keep_still: true,
            sweep_casters: true,
            ultra_relief: true,
            haze: true,
            ultra_detail: true,
            ultra_shadows: true,
            filmic: true,
            first_tier: Tier::High,
            halve_maps: 0,
        }
    }
}

pub struct FrameParams {
    pub view_proj: Mat4,
    pub camera_pos: Vec3,
    pub time_seconds: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameOutcome {
    Presented,
    /// Nothing drawn this frame (window hidden, surface busy or reconfigured).
    Skipped,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RenderStats {
    pub draw_calls: u32,
    pub chunks_drawn: u32,
    pub chunks_total: u32,
    pub boxes_drawn: u32,
    pub soldiers_drawn: u32,
    /// Scenery instances drawn in the world pass (trees, bushes, grass, rocks).
    pub scenery_drawn: u32,
    /// Triangles drawn in the world pass, soldiers and scenery.
    pub triangles: u64,
    /// Boxes and soldiers asked for beyond the fixed instance buffers this
    /// frame, so left undrawn. Zero unless a match outgrows the capacity.
    pub dropped: u32,
    /// Vertices the compute pass posed this frame: the skinned soldiers', and
    /// those of meshes it made to keep.
    pub posed_vertices: u64,
    /// Vertices of the figures the world pass drew, and how many of those
    /// figures were drawn from kept meshes.
    pub figure_vertices: u64,
    pub kept_figures: u32,
    /// Meshes kept for what stands still, and the bytes they take.
    pub kept_meshes: u32,
    pub kept_bytes: u64,
    /// Bytes uploaded for the figures: their instances, and the skinned
    /// ones' jobs and vertex places.
    pub figure_bytes: u64,
}

/// What Ultra's shadows read besides `Globals` (`NearShadow` in
/// `shaders/shadow_ultra.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct NearShadow {
    /// World to the near shadow map.
    view_proj: [[f32; 4]; 4],
    /// x: how far to push a lookup out along the surface normal (tiles), y:
    /// 1 when the near map is drawn this frame, z: one near texel in tiles,
    /// w: how deep both maps reach, in tiles.
    near: [f32; 4],
    /// x: 1 for contact-hardening edges, 0 for the fixed one; y: the sun's
    /// apparent radius ([`Look::sun_size`]); z: one far texel in tiles, w: 1 to mark the near square (a dev aid).
    soft: [f32; 4],
    /// x: how strong the sun's light in the air is (0 for none), y: how far
    /// along the view ray it is looked for, in tiles.
    shaft: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    sun_dir: [f32; 4],
    map: [f32; 4],
    fog: [f32; 4],
    misc: [f32; 4],
    sun_view_proj: [[f32; 4]; 4],
    shadow: [f32; 4],
    /// The camera's view backwards, for the sky.
    inv_view_proj: [[f32; 4]; 4],
    /// The `Look`, packed (see the `Globals` struct in `shaders/world.wgsl`).
    sun_color: [f32; 4],
    sky_ambient: [f32; 4],
    ground_ambient: [f32; 4],
    haze: [f32; 4],
    air: [f32; 4],
    sky_top: [f32; 4],
    sky_horizon: [f32; 4],
    /// x: how many point lights there are (see [`lights`]), y: how much snow
    /// lies ([`Look::snow`]), z: the stars ([`Look::stars`]), w: the cloud
    /// cover ([`Look::cloud`]).
    light_meta: [f32; 4],
    /// Each light's position and radius, then its colour and seed.
    lights: [[f32; 4]; 2 * BASE_LIGHTS],
    /// The lanes later looks need, added together in one change so the layout
    /// moves once (docs/31-surface-detail.md, "Water, stage 1"). x: the quality
    /// tier (1 High, 2 Ultra), y: 1 under Clarity (see [`quality`]).
    quality: [f32; 4],
    /// x, z: the wind's direction and strength in tiles a second, w: spare
    /// ([`Renderer::set_wind`]).
    wind: [f32; 4],
    /// x: how far a flood or the melt has raised the water over the map's
    /// line, in tiles (zero in a dry summer); y: the highest the water can
    /// stand anywhere on the map, in tiles of height (the early-out for deep
    /// water rules dry ground out against it); z, w spare.
    ext: [f32; 4],
    /// The air and the governor's lanes (docs/30-cinematic-lighting.md,
    /// "Air, light and colour"). x: how many of Ultra's extras the governor
    /// has shed ([`Quality::shed`]); y: the ceiling on a world colour before
    /// the multisamples are resolved, in the HDR scale (0 for none); z: how
    /// thick the mist on the water is, 0 to 1 ([`Renderer::set_air`]); w
    /// spare.
    fx: [f32; 4],
    /// The lights past the first [`BASE_LIGHTS`], for Ultra.
    lights_extra: [[f32; 4]; 2 * (MAX_LIGHTS - BASE_LIGHTS)],
    /// The ground marks (trample.rs): xy the window's corner in tiles, z the
    /// share of the marks drawn (0 off, 1 on, a half under Clarity), w 1 with
    /// Full blood (blood is drawn red), else 0.
    marks: [f32; 4],
    /// Which lights reach where ([`lights::cells`]).
    light_area: [f32; 4],
    light_cells: [[u32; 4]; lights::CELLS * lights::CELLS / 2],
    /// The Gut Fog's banks ([`Renderer::set_gut_fog`]).
    gut: [[f32; 4]; GUT_BANKS],
}

/// The most banks of Gut Fog there can be.
const GUT_BANKS: usize = 4;

/// The map's own textures in the world bind group.
struct WorldViews {
    heightmap: wgpu::TextureView,
    fog: wgpu::TextureView,
    tint: wgpu::TextureView,
    cliff: wgpu::TextureView,
    occlusion: wgpu::TextureView,
    land: wgpu::TextureView,
    scar: wgpu::TextureView,
    look: wgpu::TextureView,
    river: wgpu::TextureView,
    slope: wgpu::TextureView,
    water_data: wgpu::TextureView,
    ecology: wgpu::TextureView,
    contact: wgpu::TextureView,
    /// The ground marks map, or a blank texel while there is none.
    trample: wgpu::TextureView,
}

pub struct Renderer {
    surface: screen::Screen,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    options: RendererOptions,
    /// How far from the camera the shadow map reaches, in tiles.
    shadow_range: f32,
    /// The depth buffer and, with anti-aliasing, the multisampled colour.
    world_targets: WorldTargets,
    hdr_target: Hdr,
    globals: wgpu::Buffer,
    /// `Globals` as the sun sees the map, for the shadow pass.
    shadow_globals: wgpu::Buffer,
    bind_group_layout: wgpu::BindGroupLayout,
    terrain_pipeline: wgpu::RenderPipeline,
    /// Where the GPU can write images from a fragment shader and it is not
    /// switched off.
    kept_ground: Option<kept_ground::KeptGround>,
    block_pipeline: wgpu::RenderPipeline,
    terrain_shadow_pipeline: wgpu::RenderPipeline,
    block_shadow_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    /// The sky and weather pictures (weather.rs).
    weather: weather::WeatherGpu,
    shadow_map: wgpu::TextureView,
    shadow_texture: wgpu::Texture,
    /// Ultra's near shadow map, made with the Ultra ground, and the buffers
    /// it is drawn and read with: `Globals` as the near map's sun sees the
    /// map, and what the Ultra shadows read (`NearShadow`).
    near_shadow: Option<NearMap>,
    near_globals: wgpu::Buffer,
    near_uniform: wgpu::Buffer,
    /// The chunks the near map's sun sees, drawn into it each frame.
    near_chunks: ChunkList,
    /// The near map's fit this frame (none when it is not drawn), for the
    /// frame's timings and tests.
    near_drawn: bool,
    /// `GC_SHADOW_NEAR_MARK`: draw the near map's square darker.
    near_mark: bool,
    /// The sun's view of what holds still (the ground, and scenery that
    /// does not sway), kept between frames and copied into the shadow map
    /// before what moves is drawn over it, and what it was drawn for. Most
    /// of the sun's work is the ground and the rocks, which only need
    /// drawing again when the camera, the sun or the land moves. It is
    /// kept only once that key holds for two frames running (`still`):
    /// while the camera moves, one pass draws everything straight into the
    /// shadow map, as without it.
    shadow_still: wgpu::Texture,
    shadow_still_view: wgpu::TextureView,
    still: settle::Settle<StillKey>,
    /// Last frame's chunks the sun saw, and a count of the frames they
    /// differed from the one before.
    sun_chunks_before: ChunkList,
    chunk_changes: u64,
    /// Counts the ground's reshapings (`set_terrain`, `set_ground_cuts`),
    /// which the kept shadow map is drawn again after.
    land_changes: u64,
    /// Chunk-localized dirty tracking for `set_river_water` (independent of
    /// `kept_ground` so `StillKey` shadows stay accurate under `--no-kept-ground`).
    river_marks: kept_ground::RiverMarks,
    /// Reusable `Rg16Float` scratch buffer for sub-rect `river_map` uploads.
    river_scratch: Vec<[u16; 2]>,
    /// Counts the maps (`set_terrain`), after which the frames gathered over
    /// time start anew. A river that rises or a ditch is no new picture.
    maps: u64,
    shadow_sampler: wgpu::Sampler,
    /// Soft edges for the fog map, and the ground tint blended between
    /// its texels.
    soft_sampler: wgpu::Sampler,
    /// The rock textures for mountains (see rock.rs), and a repeating
    /// anisotropic sampler for them.
    rock: rock::RockTextures,
    rock_sampler: wgpu::Sampler,
    /// The grass and soil the ground is blended from, and the bark and moss
    /// scenery is (see surface.rs); both share the rock's sampler.
    ground: rock::RockTextures,
    scenery_detail: rock::RockTextures,
    /// The Ultra ground's pack, as the game gave it (see
    /// [`Renderer::set_ground_pack`]), and what was made of it: only while the
    /// tier is Ultra, and the GPU reads BC7.
    ground_pack: Option<(
        gc_assets::ground::Ground<'static>,
        gc_assets::ground::Ground<'static>,
    )>,
    ultra: Option<ground_ultra::UltraGround>,
    /// The water's own surface (water.rs), and what it needs of the map.
    water: Option<water::Water>,
    /// The ground cut away under dug channels (ground_cut.rs).
    cuts: ground_cut::Cuts,
    water_ground: Option<water::WaterGround>,
    water_said: water::WaterSaid,
    /// The Ultra ground could not be made (said once, not tried again).
    ultra_failed: bool,
    /// The Ultra detail pack (`assets/detail-ultra.pak`), as the game gave it
    /// (see [`Renderer::set_detail`]).
    detail_pack: Option<gc_assets::detail::Detail<'static>>,
    /// The Ultra soldier detail could not be made (said once, not tried again).
    soldier_ultra_failed: bool,
    /// The world pipelines' layout, for the Ultra ones.
    world_layout: wgpu::PipelineLayout,
    /// Bound where the shadow map would be while the shadow map is drawn.
    no_shadow_map: wgpu::TextureView,
    post: post::PostGpu,
    post_targets: post::PostTargets,
    /// Gathers the frames into one picture, in place of multisampling.
    temporal: Option<temporal::Temporal>,
    /// How the world is lit and the frame graded (see [`Renderer::set_look`]).
    look: Look,
    /// The frame's point lights (see [`Renderer::set_lights`]).
    lights: Vec<PointLight>,
    /// The sources of heat haze and shock rings (see
    /// [`Renderer::set_distortions`]).
    distortions: Vec<Distortion>,
    /// Which looks to draw (see [`Renderer::set_quality`]).
    quality: Quality,
    /// What the weather puts in the air (see [`Renderer::set_air`]).
    air: Air,
    /// The tuning panel's switch for the film curve ([`Renderer::set_filmic`]).
    filmic_tuned: bool,
    /// The contact and canopy occlusion field (contact.rs).
    contact: contact::Contact,
    /// The ground's memory of fights: trample, blood, scorch, snow tracks
    /// (trample.rs), made when the tier first is High.
    trample: Option<trample::Trample>,
    /// What the map held when it was replaced or dropped, resolved for the
    /// game's scars at the next `take_resolved_marks`.
    trample_carry: Vec<ResolvedMark>,
    /// What stands in for it in the bind group until then.
    trample_blank: wgpu::TextureView,
    /// 0 off, 1 on, a half under Clarity: the shader's `marks.z` (`marks.w` is Full blood).
    trample_gate: f32,
    /// Full blood: the marks' blood is drawn red, not as a dark stain.
    full_blood: bool,
    /// The wind in tiles a second along x and z (see [`Renderer::set_wind`]).
    wind: [f32; 2],
    /// The Gut Fog's banks (see [`Renderer::set_gut_fog`]).
    gut_fog: [[f32; 4]; GUT_BANKS],
    /// How deep into the view a contact shadow has faded to nothing, in
    /// tiles; 0 for never ([`Renderer::set_contact_reach`]).
    contact_reach: f32,
    /// The chunk grid's triangles at every level of detail, one after the
    /// other (see [`chunks::level_indices`]).
    chunk_indices: wgpu::Buffer,
    chunk_instances: wgpu::Buffer,
    chunk_instance_capacity: u32,
    box_instances: wgpu::Buffer,
    terrain: Option<TerrainGpu>,
    /// GPU memory we allocated ourselves (excludes the swapchain and driver).
    static_gpu_bytes: u64,
    terrain_gpu_bytes: u64,
    stats: RenderStats,
    adapter_info: wgpu::AdapterInfo,
    /// What the GPU driver reported behind our back; see [`GpuHealth`].
    health: Arc<GpuHealth>,
    /// Scratch lists of the chunks the camera and the sun see, by level,
    /// reused every frame.
    visible_chunks: ChunkList,
    sun_chunks: ChunkList,
    /// Each chunk's level of detail this frame, row by row; the same for
    /// the camera's pass and the sun's, so the shadows are cast by the
    /// surface that is drawn.
    chunk_levels: Vec<u8>,
    overlay: OverlayGpu,
    soldiers: soldiers::SoldiersGpu,
    scenery: scenery::SceneryGpu,
    particles: particles::ParticlesGpu,
    /// The effects clock, in seconds: the frame clock, less the time the
    /// effects were paused or slowed for (see [`Renderer::set_effects_speed`]).
    fx_time: f32,
    fx_speed: f32,
    /// The picture's shake and letterbox bars (see [`Cinema`]).
    cinema: Cinema,
    last_frame_time: Option<f32>,
    waited: std::time::Duration,
    /// Menu and lobby screens, drawn under the dev overlay.
    ui: ui_text::UiPass,
    /// Skip every frame as a hidden window does (see
    /// [`Renderer::pretend_hidden`]).
    hidden: bool,
    /// The last frame handed to the GPU, when drawing into an image.
    image_frame: Option<wgpu::SubmissionIndex>,
    /// GPU timings per pass, where the GPU can take them; written only
    /// while `timing` is on (see [`Renderer::set_gpu_timing`]).
    timer: Option<timing::GpuTimer>,
    timing: bool,
    /// What opaque interface hides, as shares of the window (see
    /// [`Renderer::set_covered`]), and the mask it is drawn as.
    covered: Vec<[f32; 4]>,
    /// The war scroll, while one hangs over the window.
    scroll: Option<scroll::Scroll>,
    /// A photograph of the world was asked for, and the last one taken.
    photo_wanted: bool,
    photo: Option<Photograph>,
    mask: covered::Mask,
    /// Screen pixels per UI pixel, as last given to [`Renderer::set_ui`].
    ui_scale: f32,
    /// The 3D world's resolution as a share of the frame's, each way (see
    /// [`Renderer::set_world_scale`]).
    world_scale: f32,
    /// [`RendererOptions::render_scale`] where the system does not stretch
    /// a small surface, so that the world alone takes it; else 1.
    world_share: f32,
}

struct OverlayGpu {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    globals: wgpu::Buffer,
    instances: wgpu::Buffer,
    glyphs: Vec<UiQuad>,
    count: u32,
    scale: f32,
    gpu_bytes: u64,
}

impl Renderer {
    /// The last frame of a [`Renderer::headless`] renderer as RGBA bytes,
    /// row by row from the top.
    pub fn read_image(&self) -> Option<Vec<u8>> {
        match &self.surface {
            screen::Screen::Image(t) => screen::read(&self.device, &self.queue, t),
            screen::Screen::Window(_) => None,
        }
    }

    /// Whether the GPU can time its passes (`gpu_times` answers).
    pub fn can_time_passes(&self) -> bool {
        self.timer.is_some()
    }

    /// Whether the GPU reads BC-compressed textures (Ultra's ground and
    /// scenery packs are BC7).
    pub fn reads_bc_textures(&self) -> bool {
        self.device
            .features()
            .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
    }

    /// Whether the adapter is a software renderer (a CPU standing in for a
    /// GPU, as lavapipe is).
    pub fn is_software(&self) -> bool {
        self.adapter_info.device_type == wgpu::DeviceType::Cpu
    }

    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.adapter_info
    }

    /// True once the GPU device is gone (driver reset, GPU unplugged). The
    /// renderer cannot draw any more; the game should save and leave.
    pub fn device_lost(&self) -> bool {
        self.health.lost.load(Ordering::Acquire)
    }

    /// Take the driver messages (device loss, uncaptured errors) gathered
    /// since the last call, for the game to log.
    pub fn take_gpu_messages(&self) -> Vec<String> {
        self.health
            .messages
            .lock()
            .map(|mut m| std::mem::take(&mut m.pending))
            .unwrap_or_default()
    }

    /// Shake the picture and draw letterbox bars, from the next frame on
    /// (the HUD stays still and clear of the bars).
    pub fn set_cinema(&mut self, cinema: Cinema) {
        self.cinema = cinema;
    }

    /// Light and grade the world as `look` says, from the next frame on.
    pub fn set_look(&mut self, look: Look) {
        self.look = real::look(look);
    }

    /// Which looks to draw from the next frame on: the Graphics preset's
    /// tier, its spend and Clarity. The shaders read them each frame, so most
    /// changes cost nothing; another `spend.size` or `spend.shadow_halved`
    /// makes the images it sizes again.
    ///
    /// The ground's pipelines are made for a tier when it is first drawn (a
    /// hitch of a fraction of a second, so the game sets the tier before the map
    /// loads).
    pub fn set_quality(&mut self, quality: &Quality) {
        let size = self.world_size();
        self.quality = *quality;
        if self.world_size() != size {
            self.remake_world_targets();
        }
        self.refresh_sun_maps();
        self.particles
            .prepare(&self.device, &self.queue, quality.tier);
        self.refresh_ultra(None);
        self.refresh_near();
        self.refresh_trample();
        self.refresh_water();
        // The Ultra soldier detail is made when the tier first is Ultra and
        // kept while the preset is Ultra (the frame-time governor steps the
        // tier down and up again, and making it again costs a shader compile
        // and the pack's upload in the middle of a match); the draw takes the
        // pipeline of the tier it is at. It is dropped when the preset leaves
        // Ultra, the models change or the pack does.
        self.soldiers.ultra_on = quality.tier == Tier::Ultra;
        let has = self.soldiers.ultra.is_some();
        if has != quality.may_reach(Tier::Ultra) && (has || quality.tier == Tier::Ultra) {
            self.refresh_soldier_ultra();
        }
    }

    /// The wind, in tiles a second along x and z, from the next frame on
    /// (the sky's, from the game).
    pub fn set_wind(&mut self, wind: [f32; 2]) {
        self.wind = wind;
    }

    /// The banks of Gut Fog, from the next frame on: each one's middle, its
    /// reach and the height of the ground there, in tiles. They are
    /// drawn as fog.
    pub fn set_gut_fog(&mut self, banks: impl Iterator<Item = [f32; 4]>) {
        self.gut_fog = [[0.0; 4]; GUT_BANKS];
        for (to, bank) in self.gut_fog.iter_mut().zip(banks) {
            *to = bank;
        }
    }

    /// Keep at most `bytes` of posed meshes for what stands still
    /// ([`STILL_CACHE_BYTES`] from the start), 0 to skin everything every
    /// frame. A change drops what is kept.
    pub fn set_still_cache(&mut self, bytes: u64) {
        let bytes = if self.options.keep_still { bytes } else { 0 };
        if self.soldiers.still_bytes == bytes {
            return;
        }
        self.soldiers.still_bytes = bytes;
        if let Some(mut models) = self.soldiers.models.take() {
            let soldiers = &self.soldiers;
            models.set_still_budget(
                &self.device,
                &soldiers.skin_layout,
                &soldiers.instances,
                bytes,
            );
            self.soldiers.models = Some(models);
        }
    }

    /// Where the men's contact shadows end: they fade out by `tiles` deep
    /// into the view, where a man goes down to the last level of detail.
    pub fn set_contact_reach(&mut self, tiles: f32) {
        self.contact_reach = tiles;
    }

    /// Switch the film curve and grade table on or off (the A/B of the tuning
    /// panel, F10), from the next frame on.
    pub fn set_filmic(&mut self, on: bool) {
        self.filmic_tuned = on;
    }

    /// What the weather puts in the air, from the next frame on: the mist on
    /// the water, the rain and the snow falling, and the dust of the waste (the
    /// game's, from the atmosphere).
    pub fn set_air(&mut self, air: Air) {
        self.air = air.clamped();
    }

    /// The point lights of the next frame (the first [`MAX_LIGHTS`] are
    /// used); an empty list, the daytime case, costs nothing.
    pub fn set_lights(&mut self, lights: &[PointLight]) {
        self.lights.clear();
        self.lights.extend(lights.iter().take(MAX_LIGHTS));
    }

    /// The places the air bends the picture this frame: a shimmer over each
    /// fire and a ring from each blast (the first [`MAX_DISTORTIONS`] in front
    /// of the camera are used). Not under Clarity; an empty list costs nothing.
    pub fn set_distortions(&mut self, list: &[Distortion]) {
        self.distortions.clear();
        self.distortions.extend_from_slice(list);
    }

    /// How many lights this frame draws: Ultra's forty until the governor has
    /// shed them, else [`BASE_LIGHTS`].
    fn light_cap(&self) -> usize {
        if self.quality.tier == Tier::Ultra && self.quality.shed < quality::SHED_LIGHTS_AT {
            MAX_LIGHTS
        } else {
            BASE_LIGHTS
        }
    }

    /// Start particles at the next frame (see [`Particle`], and the recipes
    /// in [`Effects`]). More than [`MAX_PARTICLES`] at once overwrite the
    /// oldest.
    pub fn spawn_particles(&mut self, particles: &[Particle]) {
        self.particles.spawn(particles);
    }

    /// Remove every particle: a new match starts with a clear sky.
    pub fn clear_particles(&mut self) {
        self.particles.clear();
    }

    /// How fast particles age against the frame clock: 1 normally, 0 to
    /// freeze them while the game is paused, between for slow motion.
    pub fn set_effects_speed(&mut self, speed: f32) {
        self.fx_speed = speed.clamp(0.0, 4.0);
    }

    pub fn stats(&self) -> RenderStats {
        self.stats
    }

    /// What a frame seen through `view_proj` will draw, for [`Cull::sees`],
    /// under interface that will surely be opaque at `covered`: left, top,
    /// right and bottom as shares of the window, two at most.
    pub fn cull(&self, view_proj: Mat4, covered: &[[f32; 4]]) -> Cull {
        let sun = self.terrain.as_ref().and_then(|t| {
            let (m, texel) = self.sun_view(view_proj, t)?;
            let sweep = self.options.sweep_casters.then(|| Sweep {
                toward_sun: self.look.sun_dir(),
                floor: t.floor_in_view(&frustum_planes(view_proj)) - FLOOR_MARGIN,
                soft: texel * SOFT_TEXELS,
            });
            Some((m, sweep))
        });
        let size = self.world_size();
        let mut hidden = Vec::new();
        covered::hidden(covered, size, &mut hidden);
        Cull::new(view_proj, sun).beside(view_proj, &hidden, size)
    }

    /// Tell the renderer which parts of the UI last given to
    /// [`Renderer::set_ui`] are opaque: left, top, right and bottom in its
    /// pixels, eight at most. The world under them is not shaded. Every
    /// `set_ui` starts with none.
    pub fn set_covered(&mut self, rects: impl IntoIterator<Item = [f32; 4]>) {
        let scale = self.ui_scale;
        let (w, h) = (self.config.width as f32, self.config.height as f32);
        self.covered.clear();
        self.covered.extend(
            (rects.into_iter().take(covered::MAX_RECTS))
                .map(|r| [r[0] / w, r[1] / h, r[2] / w, r[3] / h].map(|v| v * scale)),
        );
    }

    /// Reach the sun's shadow map out to `tiles` from the camera, or back to
    /// the default (the bird's-eye camera's widest view) with `None`. A
    /// low camera that sees a long strip of ground asks for less, so the
    /// map's texels go to the soldiers near it.
    pub fn set_shadow_range(&mut self, tiles: Option<f32>) {
        self.shadow_range = tiles.unwrap_or(shadows::SHADOW_RANGE);
    }

    /// What the graphics driver holds for the renderer, by label, biggest
    /// first (where wgpu keeps count: not through Metal).
    pub fn print_allocations(&self) {
        let Some(report) = self.device.generate_allocator_report() else {
            return;
        };
        let mut by_name = std::collections::BTreeMap::<&str, (u64, u32)>::new();
        for a in &report.allocations {
            let sum = by_name.entry(&a.name).or_default();
            *sum = (sum.0 + a.size, sum.1 + 1);
        }
        let mut all: Vec<_> = by_name.into_iter().collect();
        all.sort_unstable_by_key(|&(name, (bytes, _))| (std::cmp::Reverse(bytes), name));
        let mb = |bytes: u64| bytes as f64 / f64::from(1 << 20);
        eprintln!(
            "graphics memory by label (MB): {:.1} in use, {:.1} reserved",
            mb(report.total_allocated_bytes),
            mb(report.total_reserved_bytes)
        );
        for (name, (bytes, n)) in all.into_iter().take(40) {
            eprintln!("  {:>8.1}  {n:>4}  {name}", mb(bytes));
        }
    }

    /// GPU memory allocated by the renderer itself, in bytes: the sizes of the
    /// buffers and textures it creates, added up by hand (there is no
    /// allocation wrapper), so a figure to read, not to enforce.
    pub fn gpu_bytes(&self) -> u64 {
        self.static_gpu_bytes
            + self.near_shadow.as_ref().map_or(0, |n| n.bytes)
            + self.particles.picture_bytes()
            + self.terrain_gpu_bytes
            + self.cuts.bytes()
            + self.world_targets.bytes
            + self
                .kept_ground
                .as_ref()
                .map_or(0, kept_ground::KeptGround::bytes)
            + self.trample.as_ref().map_or(0, trample::Trample::bytes)
            + self.water.as_ref().map_or(0, |w| w.bytes)
            + self.post_targets.gpu_bytes
            + self.temporal.as_ref().map_or(0, temporal::Temporal::bytes)
            + self.overlay.gpu_bytes
            + self.ui.gpu_bytes()
            + self.scenery.model_bytes()
            + self
                .soldiers
                .models
                .as_ref()
                .map_or(0, soldiers::ModelGpu::gpu_bytes)
    }

    /// Hand over the frame's scenery: `instances` in runs, each run a batch
    /// (a model at a level of detail) the next [`Renderer::render`] draws.
    /// Instances past [`MAX_SCENERY_INSTANCES`] are left out and counted in
    /// [`RenderStats::dropped`]. Does nothing before [`Renderer::set_scenery`].
    pub fn set_scenery_frame(&mut self, instances: &[SceneryInstance], batches: &[SceneryBatch]) {
        let plain_shadows = self.quality.spend.shadow_halved > 0;
        self.scenery
            .set_frame(&self.queue, instances, batches, plain_shadows);
    }

    /// Show `text` in the dev overlay (lines separated by `\n`), or hide it
    /// with `None`. `scale` is the pixel size of one font texel, usually the
    /// display's scale factor; the panel starts `top` window pixels down.
    /// Call when the text changes, not every frame.
    pub fn set_overlay(&mut self, text: Option<&str>, scale: f32, top: f32) {
        let o = &mut self.overlay;
        o.scale = (scale * self.options.render_scale).round().max(1.0);
        match text {
            Some(text) => {
                let top = (top * self.options.render_scale / o.scale).ceil() as u16;
                overlay::layout(text, top, &mut o.glyphs);
                o.count = o.glyphs.len() as u32;
                if o.count > 0 {
                    self.queue
                        .write_buffer(&o.instances, 0, bytemuck::cast_slice(&o.glyphs));
                }
            }
            None => o.count = 0,
        }
    }

    /// Show menu UI: `quads` in UI pixels, drawn at `scale` physical pixels
    /// per UI pixel (not rounded, so UI scales like 125% work). Call every
    /// frame the UI is up, and [`Renderer::clear_ui`] when it closes.
    pub fn set_ui(&mut self, quads: &[UiQuad], scale: f32) {
        let scale = (scale * self.options.render_scale).max(0.25);
        let quads = &quads[..quads.len().min(MAX_UI_QUADS)];
        self.ui.set(&self.device, &self.queue, quads, scale);
        self.ui_scale = scale;
        self.covered.clear();
    }

    /// The picture the UI's live-picture quads show: [`PICTURE_SIDE`] a
    /// side, straight RGBA, sRGB. `id` changes with the pixels: the one
    /// last taken is not uploaded again.
    pub fn set_ui_picture(&mut self, id: u64, rgba: &[u8]) {
        self.ui.set_live(&self.queue, id, rgba);
    }

    /// Hang up a war scroll `height` rows tall, with nothing on it yet; or
    /// put the one there away. Whether it hangs.
    pub fn hang_scroll(&mut self, height: Option<u32>) -> bool {
        self.scroll = height.and_then(|h| scroll::Scroll::new(&self.device, self.config.format, h));
        self.scroll.is_some()
    }

    /// Give the scroll a strip of its sheet.
    pub fn set_scroll_strip(&mut self, strip: &ScrollStrip) {
        if let Some(s) = &self.scroll {
            s.upload(&self.queue, strip);
        }
    }

    /// How the scroll hangs from now on (`None`: it is not drawn).
    pub fn set_scroll_view(&mut self, view: Option<ScrollView>) {
        if let Some(s) = &mut self.scroll {
            s.view = view;
        }
    }

    /// Have the next frame drawn photographed: the finished picture of the
    /// world, without the interface.
    pub fn photograph(&mut self) {
        self.photo_wanted = true;
    }

    /// The photograph asked for, once it is taken.
    pub fn take_photograph(&mut self) -> Option<Photograph> {
        self.photo.take()
    }

    /// The atlas the UI's portrait quads are cut from, a PNG of cells
    /// [`PORTRAIT_SIDE`] a side. Returns false for a file it can't read.
    pub fn set_ui_portraits(&mut self, png: &[u8]) -> bool {
        let Some((size, rgba)) = ui_pictures::decode_rgba(png) else {
            return false;
        };
        self.ui
            .set_portraits(&self.device, &self.queue, size, &rgba);
        true
    }

    pub fn clear_ui(&mut self) {
        self.ui.count = 0;
    }

    /// Follow a window resize; sizes are the window's, in physical pixels.
    pub fn resize(&mut self, window_width: u32, window_height: u32) {
        if window_width == 0 || window_height == 0 {
            return;
        }
        let (width, height) = scaled(window_width, window_height, self.options.render_scale);
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.remake_world_targets();
    }

    /// Size the images the 3D world is drawn into to the frame and the
    /// world's scale.
    fn remake_world_targets(&mut self) {
        let size = self.world_size();
        self.world_targets = make_world_targets(
            &self.device,
            size,
            self.hdr_target,
            self.adapter_info.transient_saves_memory == Some(true),
            self.temporal.is_some(),
        );
        self.post_targets = self.post.targets(&self.device, size.0, size.1);
        if let Some(t) = &mut self.temporal {
            t.read(
                &self.device,
                &self.post_targets.hdr,
                &self.world_targets.depth,
                (self.config.width, self.config.height),
            );
            self.post
                .gather_from(&self.device, &mut self.post_targets, t.images());
        }
        if let Some(k) = &mut self.kept_ground {
            k.resize(&self.device, size);
        }
    }

    /// The size of the images the 3D world is drawn into.
    pub fn world_size(&self) -> (u32, u32) {
        let mut scale = self.world_scale * self.world_share;
        if self.temporal.is_some() {
            scale = (scale * f32::from(self.quality.spend.size) / 100.0)
                .max(temporal::LEAST_SHARE.min(scale));
        }
        scaled(self.config.width, self.config.height, scale)
    }

    /// Draw the 3D world at `scale` of the frame's resolution each way (0.5
    /// to 1, in steps of a twentieth), scaled up and sharpened onto the
    /// screen by the composite; the interface stays at full resolution. On a
    /// Retina screen 0.75 keeps the world at 1.5 pixels a point, at a little
    /// over half the cost. Remakes the world's images when the step changes.
    pub fn set_world_scale(&mut self, scale: f32) {
        let step = (scale.clamp(MIN_WORLD_SCALE, 1.0) * 20.0).round() / 20.0;
        if step.is_finite() && step != self.world_scale {
            let size = self.world_size();
            self.world_scale = step;
            if self.world_size() != size {
                self.remake_world_targets();
            }
        }
    }

    /// The 3D world's resolution as a share of the frame's, each way.
    pub fn world_scale(&self) -> f32 {
        self.world_scale
    }

    pub fn aspect_ratio(&self) -> f32 {
        self.config.width as f32 / self.config.height as f32
    }

    /// Whether the contact field (the shadow the trees, rocks and buildings
    /// leave in the ambient light) wants the occluders of a new square, and
    /// where its corner would be: the camera has moved out of the old one,
    /// the scenery's `version` has changed, or it holds nothing yet. The answer
    /// is followed by [`Renderer::set_contacts`].
    pub fn contacts_wanted(&mut self, focus: [f32; 2], version: u64) -> Option<[f32; 2]> {
        self.terrain.as_ref()?;
        self.contact.wants(focus, version)
    }

    /// The occluders of the square whose corner is `origin` (as
    /// `contacts_wanted` said), made by `version` of the scenery. Drawn into
    /// the field in the next frame.
    pub fn set_contacts(&mut self, origin: [f32; 2], version: u64, occluders: &[Occluder]) {
        self.contact.fill(&self.queue, origin, version, occluders);
    }

    /// The ground marks map's view for the bind group: the real one, or a
    /// blank texel where there is none.
    fn trample_view(&self) -> wgpu::TextureView {
        self.trample
            .as_ref()
            .map_or_else(|| self.trample_blank.clone(), |t| t.view.clone())
    }

    /// Hand over what the viewer's side saw mark the ground this frame
    /// (`Effects::take_stamps`, already filtered to what it sees) and move
    /// the marks' window to follow `focus`. Does nothing before
    /// `set_terrain`. Call it every frame the camera moves, with an
    /// empty list if nothing marked the ground.
    pub fn stamp_ground(&mut self, focus: [f32; 2], stamps: &[Stamp]) {
        if self.terrain.is_none() {
            return;
        }
        if let Some(t) = &mut self.trample {
            t.follow(focus);
            t.add(stamps);
        }
    }

    /// Whether blood in the ground's marks is red (the Settings' Full blood)
    /// or only a dark stain in the soil, the default. From the next frame on.
    pub fn set_full_blood(&mut self, full: bool) {
        self.full_blood = full;
    }

    /// The tiles the ground marks' window has left behind since the last
    /// call, with what they held, for the game to carry into its per-tile
    /// scars (the window follows the camera; the ground does not forget).
    pub fn take_resolved_marks(&mut self) -> Vec<ResolvedMark> {
        let mut out = std::mem::take(&mut self.trample_carry);
        if let Some(t) = &mut self.trample {
            out.extend(t.take_resolved());
        }
        out
    }

    /// Make, grow or drop the ground marks map for the tier: 8 texels a tile on
    /// High, 16 on Ultra. It never shrinks (the governor steps between them;
    /// the map stays, at 16 MB after Ultra). A new map starts empty; what the
    /// old held goes to the scars.
    fn refresh_trample(&mut self) {
        let may_grow = self.quality.may_reach(Tier::Ultra);
        let want = match self.quality.tier {
            // Never shown at this preset.
            _ if !may_grow && self.quality.trample_gate() == 0.0 => 0,
            Tier::High => trample::TEXELS_HIGH,
            Tier::Ultra => trample::TEXELS_ULTRA,
        };
        let have = self.trample.as_ref().map_or(0, |t| t.per);
        if want == have || (want > 0 && have > want && may_grow) {
            return;
        }
        // What the old map held is not lost with it: it goes to the scars.
        if let Some(old) = &mut self.trample {
            self.trample_carry.extend(old.drain());
        }
        self.trample = (want > 0).then(|| trample::Trample::new(&self.device, want));
        if let Some(t) = &mut self.terrain {
            t.views.trample = self
                .trample
                .as_ref()
                .map_or_else(|| self.trample_blank.clone(), |m| m.view.clone());
        }
        self.rebind_world();
    }

    /// Wait (up to a minute) for the GPU to finish everything submitted so
    /// far, so a memory reading counts what is kept rather than work still
    /// queued: Windows' software GPU in CI runs well behind the game.
    pub fn wait_idle(&self) {
        let index = self.queue.submit([]);
        let wait = wgpu::PollType::Wait {
            submission_index: Some(index),
            timeout: Some(std::time::Duration::from_secs(60)),
        };
        if let Err(e) = self.device.poll(wait) {
            gc_platform::logln!("waiting for the GPU: {e}");
        }
    }

    /// Skip every frame as a hidden window does, until called with false:
    /// lets a test on any platform check that a hidden window's frames do
    /// not pile up memory (`--hidden-frames`, run by `scripts/smoke-run.py`).
    pub fn pretend_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
    }

    /// Wait for the screen's refresh before showing each frame (on), or
    /// show it as soon as it is drawn (off; tearing where the system allows
    /// it). Settings' V-sync.
    pub fn set_vsync(&mut self, on: bool) {
        let mode = if on {
            wgpu::PresentMode::AutoVsync
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        if self.config.present_mode != mode {
            self.config.present_mode = mode;
            self.surface.configure(&self.device, &self.config);
        }
    }

    /// Time each pass of the frame on the GPU, where it can be (the dev
    /// overlay and `--gpu-times`). Turning it on starts the averages afresh.
    /// With `splits`, the world pass's parts are timed too where the GPU
    /// can (a few more timestamps inside the pass; for the overlay).
    pub fn set_gpu_timing(&mut self, on: bool, splits: bool) {
        if let Some(t) = &mut self.timer {
            if on && !self.timing {
                t.start();
            }
            t.splits = splits;
        }
        self.timing = on;
    }

    /// How long the last [`Renderer::render`] waited for the screen or the
    /// GPU, rather than work.
    pub fn waited(&self) -> std::time::Duration {
        self.waited
    }

    /// Frames timed since timing was turned on or `reset_gpu_times`; 0
    /// where the GPU cannot time passes.
    pub fn gpu_frames(&self) -> u32 {
        self.timer.as_ref().map_or(0, timing::GpuTimer::frames)
    }

    /// The average GPU time of each pass since timing was turned on (or
    /// `reset_gpu_times`); `None` where the GPU cannot time passes.
    pub fn gpu_times(&self) -> Option<GpuTimes> {
        self.timer.as_ref().map(timing::GpuTimer::times)
    }

    pub fn reset_gpu_times(&mut self) {
        if let Some(t) = &mut self.timer {
            t.reset();
        }
    }
}

fn scaled(width: u32, height: u32, scale: f32) -> (u32, u32) {
    let s = |v: u32| ((v as f32 * scale).round() as u32).max(1);
    (s(width), s(height))
}

/// Ultra's near shadow map: a depth texture of the far map's size, made with
/// the Ultra ground and dropped with it.
struct NearMap {
    /// Kept to be drawn into (`view`) and counted.
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    bytes: u64,
}

fn srgb_to_linear(c: f32) -> f64 {
    let c = f64::from(c);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunks::{chunk_grid_indices, chunk_instance, chunk_level, level_indices, reaches};
    use crate::cull::{MIN_SUN_HEIGHT, inside};
    use crate::shadows::SHADOW_SIZE;
    use crate::start::{MAX_GPU_DISTINCT, MAX_GPU_MESSAGES};

    /// Each sample's reach is the lowest and highest of the samples round it
    /// that the drawn ground there may be read from, at the map's edges too.
    #[test]
    fn a_samples_reach_holds_all_the_ground_near_it() {
        let side = 9;
        let heights: Vec<u16> = (0..side * side)
            .map(|i| ((i * 7919 + (i / side) * 104_729) % 65_536) as u16)
            .collect();
        for (per_tile, radius) in [(1, 2), (2, 2), (4, 3)] {
            let reach = reaches(&heights, side, per_tile);
            for (i, &got) in reach.iter().enumerate() {
                let near = (heights.iter().enumerate())
                    .filter(|(k, _)| (k / side).abs_diff(i / side) <= radius)
                    .filter(|(k, _)| (k % side).abs_diff(i % side) <= radius)
                    .map(|(_, &h)| h);
                let want = [near.clone().min().unwrap(), near.max().unwrap()];
                assert_eq!(got, want, "sample {i}, {per_tile} a tile");
            }
        }
    }

    /// The slope map, filtered, gives the smooth ground's normal as the
    /// terrain shader used to work it out: from the bilinear height a sample
    /// to either side (edge samples standing in past the edge).
    #[test]
    fn filtered_slopes_match_differenced_bilinear_heights() {
        let size = 9usize;
        let max_height = 12.0;
        let heights: Vec<u16> = (0..size * size)
            .map(|i| ((i * 7919 + (i / size) * 104_729) % 65_536) as u16)
            .collect();
        let slopes = ground_slopes(&heights, size as u32, max_height);
        let sample = |x: i32, z: i32| {
            let c = |v: i32| v.clamp(0, size as i32 - 1) as usize;
            f32::from(heights[c(z) * size + c(x)]) * max_height / 65535.0
        };
        let bilinear = |f: &dyn Fn(i32, i32) -> f32, s: [f32; 2]| {
            let (i, j) = (s[0].floor() as i32, s[1].floor() as i32);
            let (fx, fz) = (s[0].fract(), s[1].fract());
            let top = f(i, j) * (1.0 - fx) + f(i + 1, j) * fx;
            let bottom = f(i, j + 1) * (1.0 - fx) + f(i + 1, j + 1) * fx;
            top * (1.0 - fz) + bottom * fz
        };
        let slopes = &slopes;
        let slope = |k: usize| {
            move |x: i32, z: i32| {
                let c = |v: i32| v.clamp(0, size as i32 - 1) as usize;
                gc_assets::model::f16_value(slopes[c(z) * size + c(x)][k])
            }
        };
        for s in [[0.0, 0.0], [3.25, 4.5], [7.9, 0.1], [8.0, 8.0], [5.5, 2.75]] {
            let height = |x, z| sample(x, z);
            let across =
                bilinear(&height, [s[0] - 1.0, s[1]]) - bilinear(&height, [s[0] + 1.0, s[1]]);
            let down =
                bilinear(&height, [s[0], s[1] - 1.0]) - bilinear(&height, [s[0], s[1] + 1.0]);
            let (sx, sz) = (slope(0), slope(1));
            // Half floats keep 11 bits: each slope is within 1/2048 of
            // itself, so a blend of them within that of the steepest.
            let near = |a: f32, b: f32| (a - b).abs() <= 2.0 * max_height / 2048.0;
            assert!(
                near(bilinear(&sx, s), across),
                "{s:?}: {} vs {across}",
                bilinear(&sx, s)
            );
            assert!(
                near(bilinear(&sz, s), down),
                "{s:?}: {} vs {down}",
                bilinear(&sz, s)
            );
        }
    }

    #[test]
    fn half_floats_match_the_standard() {
        assert_eq!(half(0.0), 0);
        assert_eq!(half(1.0), 0x3c00);
        assert_eq!(half(-2.0), 0xc000);
        assert_eq!(half(0.5), 0x3800);
        assert_eq!(half(65504.0), 0x7bff);
        assert_eq!(half(1e9), 0x7bff);
        assert_eq!(half(1e-9), 0);
        // Within a half float's step of what went in, over the water's range.
        for k in 0..2000 {
            let v = k as f32 * 0.013;
            let h = half(v);
            let exp = i32::from((h >> 10) & 0x1f) - 15;
            let back = (1.0 + f32::from(h & 0x3ff) / 1024.0) * 2f32.powi(exp);
            let back = if h == 0 { 0.0 } else { back };
            assert!((back - v).abs() <= v * 0.001 + 1e-4, "{v} came back {back}");
        }
    }

    #[test]
    fn water_base_is_empty_without_high_water() {
        assert!(water_base(&[], 1.5, 2).is_empty());
        assert!(water_base(&[1.5; 4], 1.5, 2).is_empty());
        assert_eq!(
            water_base(&[1.5, 3.0, 1.0, 1.5], 1.5, 2),
            vec![0.0, 1.5, 0.0, 0.0]
        );
    }

    #[test]
    fn grid_indices_cover_every_quad() {
        let idx = chunk_grid_indices(CHUNK_QUADS);
        assert_eq!(idx.len() as u32, CHUNK_QUADS * CHUNK_QUADS * 6);
        let max = u32::from(*idx.iter().max().unwrap());
        assert_eq!(max, (CHUNK_QUADS + 1) * (CHUNK_QUADS + 1) - 1);
    }

    #[test]
    fn each_level_has_a_quarter_of_the_triangles_and_its_own_index_range() {
        let mut end = 0;
        for level in 0..TERRAIN_LEVELS {
            let range = level_indices(level);
            assert_eq!(range.start, end);
            end = range.end;
            let quads = CHUNK_QUADS >> level;
            assert_eq!((range.end - range.start) / 3, quads * quads * 2);
            let indices = chunk_grid_indices(quads);
            assert_eq!(indices.len() as u32, range.end - range.start);
        }
    }

    #[test]
    fn chunks_get_coarser_with_distance_from_the_eye() {
        let height = 20.0;
        let eye = Vec3::new(0.0, 90.0, 0.0);
        assert_eq!(chunk_level(eye, [0, 0], height), 0);
        let levels: Vec<usize> = (0..24)
            .map(|cx| chunk_level(eye, [cx, 0], height))
            .collect();
        assert!(levels.windows(2).all(|w| w[0] <= w[1]), "{levels:?}");
        assert_eq!(*levels.first().unwrap(), 0);
        assert_eq!(*levels.last().unwrap(), TERRAIN_LEVELS - 1);
        // Neighbours are never more than one level apart.
        assert!(levels.windows(2).all(|w| w[1] - w[0] <= 1), "{levels:?}");
        // The distance is to the nearest point of the chunk, not its middle.
        // Its middle is 135 tiles away, past level 0's 128; its edge is 120.
        let beside = Vec3::new(31.0 + 120.0, 1.0, 16.0);
        assert_eq!(chunk_level(beside, [0, 0], height), 0);
    }

    #[test]
    fn chunk_instances_name_their_neighbours_levels() {
        // A 3 x 3 grid, levels by row: 0 0 1 / 1 2 3 / 3 3 3.
        let levels = [0, 0, 1, 1, 2, 3, 3, 3, 3];
        let unpack = |w: u32| [w & 3, w >> 2 & 3, w >> 4 & 3, w >> 6 & 3, w >> 8 & 3];
        // The middle chunk: own 2; west 1, east 3, north 0, south 3.
        let [x, z, word] = chunk_instance(&levels, 3, [1, 1]);
        assert_eq!([x, z], [1, 1]);
        assert_eq!(unpack(word), [2, 1, 3, 0, 3]);
        // The corner chunk has no west or north, which count as its own level.
        let [_, _, word] = chunk_instance(&levels, 3, [0, 0]);
        assert_eq!(unpack(word), [0, 0, 0, 0, 1]);
        let [_, _, word] = chunk_instance(&levels, 3, [2, 2]);
        assert_eq!(unpack(word), [3, 3, 3, 3, 3]);
    }

    /// The terrain vertex shader's edge rule, in Rust: where one chunk's
    /// vertices land along an edge it shares with a neighbour.
    fn edge_positions(level: u32, neighbour: u32) -> Vec<u32> {
        let quads = CHUNK_QUADS >> level;
        (0..=quads)
            .map(|i| {
                let p = i << level;
                if neighbour > level {
                    (p >> neighbour) << neighbour
                } else {
                    p
                }
            })
            .collect()
    }

    #[test]
    fn a_finer_chunks_edge_lands_on_the_coarser_chunks_vertices() {
        for coarse in 1..TERRAIN_LEVELS as u32 {
            let theirs = edge_positions(coarse, 0);
            for fine in 0..coarse {
                let ours = edge_positions(fine, coarse);
                // Every vertex drawn on the edge is one of the neighbour's,
                // so the two edges are the same polyline.
                assert!(ours.iter().all(|p| theirs.contains(p)), "{fine} {coarse}");
                // Both run corner to corner, in order.
                assert_eq!((ours[0], *ours.last().unwrap()), (0, CHUNK_QUADS));
                assert!(ours.windows(2).all(|w| w[0] <= w[1]));
            }
        }
    }

    #[test]
    fn frustum_culls_boxes_behind_camera() {
        use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};
        let view = look_at_mat4(
            Vec3::new(0.0, 10.0, 0.0),
            Vec3::new(0.0, 0.0, -10.0),
            Vec3::Y,
        );
        let proj = perspective(1.0, 1.5, 0.5, 500.0);
        let planes = frustum_planes(proj * view);
        assert!(aabb_visible(
            &planes,
            Vec3::new(-5.0, 0.0, -30.0),
            Vec3::new(5.0, 2.0, -20.0)
        ));
        assert!(!aabb_visible(
            &planes,
            Vec3::new(-5.0, 0.0, 20.0),
            Vec3::new(5.0, 2.0, 30.0)
        ));
    }

    #[test]
    fn soldiers_off_screen_are_culled_unless_the_sun_sees_them() {
        use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};
        let view = look_at_mat4(
            Vec3::new(0.0, 10.0, 0.0),
            Vec3::new(0.0, 0.0, -10.0),
            Vec3::Y,
        );
        let proj = perspective(1.0, 1.5, 0.5, 500.0);
        let on_screen = Vec3::new(0.0, 1.0, -25.0);
        let behind = Vec3::new(0.0, 1.0, 25.0);
        let cull = Cull::new(proj * view, None);
        assert!(cull.sees(on_screen, 1.0));
        assert!(!cull.sees(behind, 1.0));
        // A soldier's size counts: its edge reaches the screen.
        let beside = Vec3::new(-30.0, 1.0, -10.0);
        assert!(!cull.sees(beside, 1.0));
        assert!(cull.sees(beside, 20.0));
        // Behind the camera but inside the sun's box: still drawn, for the
        // shadow it casts.
        let sun_view = look_at_mat4(Vec3::new(0.0, 50.0, 30.0), Vec3::ZERO, Vec3::Y);
        let sun_proj =
            glam::camera::rh::proj::directx::orthographic(-40.0, 40.0, -40.0, 40.0, 0.0, 200.0);
        let cull = Cull::new(proj * view, Some((sun_proj * sun_view, None)));
        assert!(cull.sees(behind, 1.0));
        assert!(Cull::EVERYTHING.sees(behind, 0.0));
        assert!(Cull::new(Mat4::from_cols_array(&[f32::NAN; 16]), None).sees(behind, 0.0));
    }

    /// The test by shadows: no caster whose shadow can be seen is left out,
    /// for any camera and sun. A shadow point is found by stepping from a
    /// point of the caster along the light down to the ground.
    #[test]
    fn a_shadow_that_reaches_the_view_is_never_left_out() {
        use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};
        // A xorshift, so the cases are the same every run.
        let mut seed = 0x2545_f491_u64;
        let mut unit = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % 10_000) as f32 / 10_000.0
        };
        let (mut shadows, mut only_shadow, mut rejected) = (0, 0, 0);
        for case in 0..60 {
            let sun = LookPreset::ALL[case % LookPreset::ALL.len()]
                .look()
                .sun_dir();
            let floor = unit() * 6.0;
            let top = floor + unit() * 14.0;
            let focus = Vec3::new(200.0 + unit() * 100.0, floor, 200.0 + unit() * 100.0);
            let back = 14.0 + unit() * 200.0;
            let pitch = 0.2 + unit() * 1.2;
            let yaw = unit() * std::f32::consts::TAU;
            let away = Vec3::new(
                yaw.cos() * pitch.cos(),
                pitch.sin(),
                yaw.sin() * pitch.cos(),
            );
            let camera = perspective(0.61, 1.7, 1.0, 1080.0)
                * look_at_mat4(focus + away * back, focus, Vec3::Y);
            let (sun_map, texel) = shadows::sun_view_proj(
                camera,
                sun,
                512.0,
                top + 6.0,
                shadows::SHADOW_RANGE,
                SHADOW_SIZE,
            );
            let sweep = Sweep {
                toward_sun: sun,
                floor,
                soft: texel,
            };
            let cull = Cull::new(camera, Some((sun_map, Some(sweep))));
            let planes = unit_planes(frustum_planes(camera));
            for _ in 0..600 {
                let spread = back * 3.0;
                let center = Vec3::new(
                    focus.x + (unit() - 0.5) * spread,
                    floor + unit() * (top - floor + 4.0),
                    focus.z + (unit() - 0.5) * spread,
                );
                let radius = 0.5 + unit() * 3.0;
                let shown = cull.shown(center, radius);
                let in_map = inside(&unit_planes(frustum_planes(sun_map)), center, radius);
                // Points of the caster, and where each one's shadow falls on
                // ground at or above the floor.
                let seen = (0..24).any(|k| {
                    let dir = Vec3::new(unit() - 0.5, unit() - 0.5, unit() - 0.5);
                    let q = center + dir.normalize_or_zero() * radius * (k % 2) as f32;
                    let run = ((q.y - floor) / sun.y.max(MIN_SUN_HEIGHT)).max(0.0);
                    (0..=40).any(|s| inside(&planes, q - sun * (run * s as f32 / 40.0), 0.0))
                });
                if seen && in_map {
                    shadows += 1;
                    assert_ne!(shown, Shown::Hidden, "case {case}: {center} r {radius}");
                    only_shadow += usize::from(shown == Shown::ShadowOnly);
                }
                rejected += usize::from(in_map && shown == Shown::Hidden);
            }
        }
        assert!(shadows > 500 && only_shadow > 50, "{shadows} {only_shadow}");
        assert!(rejected > 1000, "the test rejects what it can: {rejected}");
    }

    /// Whether `block` of `module` reaches a barrier after a `return` (once
    /// `returned`) on some path: branches each start from the flag before
    /// them, a loop's body is read twice (its next pass follows a return in
    /// this one), and a called function is read for its own returns before
    /// its barriers (which go back to the caller).
    fn barrier_after_return(
        module: &naga::Module,
        block: &naga::Block,
        returned: &mut bool,
    ) -> bool {
        use naga::Statement as S;
        let check = |b, returned: &mut bool| barrier_after_return(module, b, returned);
        block.iter().any(|s| match s {
            S::Return { .. } | S::Kill => {
                *returned = true;
                false
            }
            // `workgroupUniformLoad` is a barrier on each side of a load.
            S::ControlBarrier(_) | S::MemoryBarrier(_) | S::WorkGroupUniformLoad { .. } => {
                *returned
            }
            S::Block(b) => check(b, returned),
            S::If { accept, reject, .. } => {
                let (mut a, mut r) = (*returned, *returned);
                let found = check(accept, &mut a) || check(reject, &mut r);
                *returned = a || r;
                found
            }
            S::Switch { cases, .. } => {
                let before = *returned;
                cases.iter().any(|c| {
                    let mut here = before;
                    let found = check(&c.body, &mut here);
                    *returned |= here;
                    found
                })
            }
            S::Loop {
                body, continuing, ..
            } => (0..2).any(|_| check(body, returned) || check(continuing, returned)),
            S::Call { function, .. } => {
                check(&module.functions[*function].body, &mut returned.clone())
            }
            _ => false,
        })
    }

    #[test]
    fn barrier_after_return_cases() {
        let reaches = |body: &str| {
            let src = format!(
                "var<workgroup> w: u32;\nfn helper(a: u32) {{ if a > 1u {{ return; }} workgroupBarrier(); }}\n\
                 @compute @workgroup_size(1) fn main(@builtin(local_invocation_index) a: u32) {{ {body} }}"
            );
            let module = naga::front::wgsl::parse_str(&src).expect("test shader parses");
            barrier_after_return(&module, &module.entry_points[0].function.body, &mut false)
        };
        assert!(reaches("if a > 0u { return; } workgroupBarrier();"));
        assert!(reaches(
            "loop { workgroupBarrier(); if a > 0u { return; } }"
        ));
        assert!(reaches("helper(a);"));
        assert!(!reaches("workgroupBarrier(); if a > 0u { return; }"));
        assert!(!reaches(
            "if a > 0u { return; } else { workgroupBarrier(); }"
        ));
    }

    #[test]
    fn shaders_validate() {
        let mut sources = vec![
            include_str!("shaders/overlay.wgsl").to_string(),
            include_str!("shaders/covered.wgsl").to_string(),
            include_str!("shaders/ui.wgsl").to_string(),
            include_str!("shaders/scroll.wgsl").to_string(),
            include_str!("shaders/post.wgsl").to_string(),
            // The ground marks' passes.
            include_str!("shaders/trample.wgsl").to_string(),
        ];
        // Ultra's shadows and light in the air (the three Ultra entries
        // splice them in; each must also translate to Metal).
        sources.push(rock::world_source_ultra().expect("the Ultra shadows splice in"));
        sources.push(plants::shader_source());
        sources.push(particles::battle_fx::source());
        sources.push(particles::spells::source());
        sources.push(water::source().expect("the Ultra text"));
        sources.push(weather::sky_source());
        sources.push(rock::world_source());
        sources.push(scenery::shader_source());
        sources.push(particles::shader_source());
        for src in sources.iter().map(String::as_str) {
            let module = naga::front::wgsl::parse_str(src)
                .unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
            let info = naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(src)));
            // Metal builds a struct constant holding a vec3 with a global
            // constructor, which it refuses: the pipeline fails on every Mac
            // and every frame is thrown away (a black window). Use a function.
            let holds_struct = |mut ty: naga::Handle<naga::Type>| loop {
                match module.types[ty].inner {
                    naga::TypeInner::Struct { .. } => break true,
                    naga::TypeInner::Array { base, .. } => ty = base,
                    _ => break false,
                }
            };
            for (_, c) in module.constants.iter() {
                assert!(
                    !holds_struct(c.ty),
                    "constant {:?} holds a struct: make it a function (Metal cannot build it)",
                    c.name
                );
            }
            // A barrier after a return in `cs_pose`, even one the whole
            // workgroup takes, crashed Windows' software GPU (WARP): compiling
            // it, WARP wrote 512 MB past a table, so the game crashed or
            // corrupted its memory now and then (the Windows smoke run,
            // October 2026; 22 of 32 runs under a memory checker, none once
            // the returns moved after the barriers).
            for e in &module.entry_points {
                assert!(
                    !barrier_after_return(&module, &e.function.body, &mut false),
                    "{} reaches a barrier after a return (it has crashed WARP)",
                    e.name
                );
            }
            // Macs run the shaders as Metal: they must translate to it too,
            // overrides filled in as wgpu does.
            let (module, info) = naga::back::pipeline_constants::process_overrides(
                &module,
                &info,
                None,
                &Default::default(),
            )
            .unwrap_or_else(|e| panic!("{e:?}"));
            let options = naga::back::msl::Options {
                lang_version: (2, 1),
                ..Default::default()
            };
            naga::back::msl::write_string(
                &module,
                &info,
                &options,
                &naga::back::msl::PipelineOptions::default(),
            )
            .unwrap_or_else(|e| panic!("{e:?}"));
        }
    }

    /// `NearShadow` is written to the GPU as bytes and read by
    /// shadow_ultra.wgsl's struct of the same name.
    #[test]
    fn the_near_shadow_uniform_matches_its_shader_struct() {
        assert_eq!(size_of::<NearShadow>(), 64 + 3 * 16);
        assert_eq!(std::mem::offset_of!(NearShadow, near), 64);
        assert_eq!(std::mem::offset_of!(NearShadow, soft), 80);
        assert_eq!(std::mem::offset_of!(NearShadow, shaft), 96);
        let source = rock::world_source_ultra().unwrap();
        let at = source.find("struct NearShadow {").expect("declared");
        let decl: String = source[at..]
            .lines()
            .take_while(|l| !l.starts_with("};"))
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let fields: Vec<&str> = decl.lines().skip(1).map(str::trim).collect();
        assert_eq!(
            fields,
            [
                "view_proj: mat4x4<f32>,",
                "near: vec4<f32>,",
                "soft: vec4<f32>,",
                "shaft: vec4<f32>,"
            ]
        );
        // The Ultra shadows' bindings are the layout's last two.
        assert!(source.contains("@group(0) @binding(25) var shadow_near: texture_depth_2d;"));
        assert!(source.contains("@group(0) @binding(26) var<uniform> ns: NearShadow;"));
    }

    /// `Globals` is written to the GPU as bytes and read by `world.wgsl`'s
    /// struct of the same name, which every world shader shares: the two
    /// must move together. The last three vectors are the lanes added for
    /// the quality tier, the wind and later looks (docs/31-surface-detail.md,
    /// "Water, stage 1").
    #[test]
    fn globals_layout_is_stable() {
        // 3 matrices, 14 vectors, 48 for the lights, 4 appended, then Ultra's
        // sixteen more lights, the ground marks' vector, the lights' grid
        // and the Gut Fog's banks.
        assert_eq!(
            size_of::<Globals>(),
            (3 * 4 + 14 + 2 * BASE_LIGHTS + 4 + 2 * (MAX_LIGHTS - BASE_LIGHTS) + 2 + 128 + 4) * 16
        );
        assert_eq!(size_of::<Globals>() % 16, 0);
        assert_eq!(std::mem::offset_of!(Globals, quality), 1184);
        assert_eq!(std::mem::offset_of!(Globals, wind), 1200);
        assert_eq!(std::mem::offset_of!(Globals, ext), 1216);
        assert_eq!(std::mem::offset_of!(Globals, fx), 1232);
        let shader = rock::world_source();
        let tail = shader
            .split("struct Globals {")
            .nth(1)
            .and_then(|s| s.split("};").next())
            .expect("the Globals struct");
        let names: Vec<&str> = tail
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .filter_map(|l| l.split(':').next())
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .collect();
        assert_eq!(
            &names[names.len() - 10..],
            [
                "lights",
                "quality",
                "wind",
                "ext",
                "fx",
                "lights_extra",
                "marks",
                "light_area",
                "light_cells",
                "gut"
            ]
        );
    }

    #[test]
    fn overlay_instance_layout_is_stable() {
        assert_eq!(size_of::<UiQuad>(), 16);
    }

    #[test]
    fn regiment_instance_layout_is_stable() {
        assert_eq!(size_of::<BoxInstance>(), 36);
        assert_eq!(size_of::<SoldierInstance>(), 64);
    }

    #[test]
    fn a_repeating_gpu_error_is_reported_once() {
        let health = GpuHealth::default();
        let take = |h: &GpuHealth| std::mem::take(&mut h.messages.lock().unwrap().pending);
        for _ in 0..1000 {
            health.report("bad bind group".into());
        }
        assert_eq!(take(&health).len(), 1);
        health.report("something else".into());
        health.report("bad bind group".into());
        assert_eq!(take(&health).len(), 1);
        // Endless different messages are bounded too.
        for n in 0..1000 {
            health.report(format!("error {n}"));
        }
        let m = health.messages.lock().unwrap();
        assert!(m.seen.len() <= MAX_GPU_DISTINCT);
        assert!(m.pending.len() <= MAX_GPU_MESSAGES);
    }
}
