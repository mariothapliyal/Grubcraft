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

use gc_platform::logln;

mod baked;
mod beyond;
mod bridge_bend;
mod budget;
mod calm;
mod contact;
mod covered;
mod debug_font;
mod detail;
mod ecology;
mod effects;
mod faction_ground;
mod families;
mod grade_lut;
mod grass;
mod ground_cut;
mod ground_once;
mod ground_ultra;
mod kept_ground;
mod lights;
mod look;
mod looks;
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
mod still;
mod still_plan;
mod surface;
mod temporal;
mod timing;
mod trample;
mod ui_pictures;
mod ui_text;
mod upload;
mod variant;
mod water;
mod water_data;
mod water_waves;
mod weather;

use std::num::NonZeroU64;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};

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
pub use real::set_realistic;
pub use rock::RELIEF_MAX;
/// How far from the eye (in tiles, to the nearest point of the chunk's box)
/// a chunk stays at level 0, 1 and 2; beyond the last it is level 3.
/// Level 0 reaches four chunks out. At the play camera's default zoom (110
/// tiles from the ground it looks at) the ground from the bottom of the
/// screen to a little past the middle stays at today's detail and only the
/// far strip along the top steps down; zoomed in closer than about 90
/// tiles, everything on screen is level 0. The steps are further apart
/// than a chunk's diagonal (45 tiles), so neighbouring chunks differ by at
/// most one level and the snapped edge strip stays narrow. Past a hundred
/// tiles a level 1 quad (one tile) is only a few pixels across, and the
/// per-pixel normals in `fs_terrain` keep the lighting the same at every
/// level.
const LOD_DISTANCES: [f32; TERRAIN_LEVELS - 1] = [128.0, 256.0, 384.0];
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
pub use families::Families;
pub use ground_cut::GroundCut;
pub use lights::{BASE_LIGHTS, MAX_LIGHTS, PointLight};
use look::rgba;
pub use look::{KNOBS, Knob, LandAir, Look, LookPreset, Weather};
pub use overlay::{MAX_OVERLAY_CHARS, UiQuad};
pub use particles::battle_fx::ReadSheets;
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
pub use weather::draws_ground_fog;
/// Most quads one frame of menu UI may draw.
pub const MAX_UI_QUADS: usize = 8192;
pub use budget::Figure;
use scenery::Part;
pub use scenery::{MAX_SCENERY_INSTANCES, SceneryBatch, SceneryInstance, surface_kind};
pub use soldiers::{
    BEACON_HIGHLIGHT, Budgeted, FEET_AS_POSED, GHOST_HIGHLIGHT, LAYER_ADDITIVE, MAX_JOBS,
    MAX_SOLDIER_INSTANCES, POSE_LAYERS, PoseLayer, SHADOW_MIN_LOD, SoldierBatch, SoldierInstance,
    TONE_ENGINE, TONE_NEUTRAL, measure_budget, pitch_bytes,
};
pub use still::{STILL_CACHE_BYTES, STILL_CACHE_BYTES_BATTERY};
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
use shadows::{SHADOW_BIAS, SHADOW_FORMAT, SHADOW_SIZE};
use soldiers::Which;

/// Ultra's sun in the air: how strong it is at 1 on a look's `shafts` (an
/// artistic multiplier on the physical amount, which at these air densities
/// is too faint to see), and how far along the view ray it is looked for.
const SHAFT_SCATTER: f32 = 1.0;
const SHAFT_REACH: f32 = 100.0;
/// The near shadow map is not drawn with the sun lower than this (its
/// height as a share of its length): the square's fit would be a long sliver.
const NEAR_SUN_LOW: f32 = 0.03;
/// The colour a frame with nothing drawn shows, in sRGB.
const SKY: [f32; 3] = [0.62, 0.66, 0.70];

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
    /// High and Ultra's heat haze and shock rings (docs/31-surface-detail.md,
    /// "Graphics stage 4"). A dev switch to compare in screenshots; the
    /// sources are simply left out of the grade when it is off.
    pub haze: bool,
    /// Ultra's detail over buildings and units (the 512 px classes, the unit
    /// class maps and the steep parallax; docs/31-surface-detail.md, "Ultra
    /// textures, stage 4"). A dev switch to compare in screenshots: off, Ultra
    /// draws them with the Standard 256 px detail as High does. It does
    /// nothing below Ultra.
    pub ultra_detail: bool,
    /// Ultra's shadows and light in the air (a second, near shadow map over
    /// the square the camera looks at, shadow edges that harden toward the
    /// foot of what casts them, and the sun's light marched through the
    /// air; docs/31-surface-detail.md, "Graphics stage 6"). A dev switch for
    /// A/B screenshots: off, Ultra draws High's shadows. It does nothing
    /// below Ultra.
    pub ultra_shadows: bool,
    /// High and Ultra's hue-keeping film curve and grade table, in place of
    /// the plain curve (docs/30-cinematic-lighting.md, "Air, light and
    /// colour"). A dev switch for A/B screenshots, and the tuning panel's
    /// (`Renderer::set_filmic`); it does nothing below High.
    pub filmic: bool,
    /// The tier the game will start at ([`Renderer::set_quality`] comes
    /// later). The world's pipelines are made first from the shader text of
    /// this tier (Standard's, or High and Ultra's: `variant.rs`), so a player
    /// who starts on High does not wait for both; the other text's are made
    /// when the tier first needs them.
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
            first_tier: Tier::Standard,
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

/// What a frame draws, for leaving out the soldiers nobody would see: the
/// camera's view less what the interface covers and, with shadows on, what
/// can cast a shadow into it (a soldier outside the screen can still be
/// seen by his shadow). Also the camera's whole view, for sounds and effects
/// that should start under the interface too (`in_view`).
#[derive(Clone, Copy, Debug)]
pub struct Cull {
    camera: [Vec4; 6],
    /// What opaque interface hides, each a wedge from the eye.
    covered: [Option<[Vec4; 5]>; CULL_RECTS],
    sun: Option<SunCull>,
}

/// The sun's side of a [`Cull`].
#[derive(Clone, Copy, Debug)]
struct SunCull {
    /// The sun's shadow map, past which nothing casts.
    planes: [Vec4; 6],
    /// Where shadows can land, if casters are tested against the view; none
    /// to keep all the map holds (the old test).
    sweep: Option<Sweep>,
}

/// How far a shadow can run: down the light to the lowest ground in view.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sweep {
    /// Toward the sun (unit length).
    pub toward_sun: Vec3,
    /// The lowest ground a shadow could be seen on, in tiles.
    pub floor: f32,
    /// How far past a caster's own width its shadow's soft edge reaches.
    pub soft: f32,
}

/// The most covered rectangles a [`Cull`] knows.
const CULL_RECTS: usize = 2;

/// Where a figure is seen ([`Cull::shown`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// The camera sees it.
    Screen,
    /// Only its shadow is seen: it is posed and drawn into the sun's map
    /// alone.
    ShadowOnly,
    /// Nothing of it is.
    Hidden,
}

/// The least the sun stands above the horizon for a shadow's run, so a sun
/// on it does not ask for an endless one.
const MIN_SUN_HEIGHT: f32 = 0.02;

impl Sweep {
    /// Whether the shadow of a sphere of `radius` around `center` can touch
    /// `planes`: the shadow runs from the sphere along the light down to the
    /// floor, a capsule, and it is outside only when one plane has both ends
    /// behind it.
    fn reaches(&self, planes: &[Vec4; 6], center: Vec3, radius: f32) -> bool {
        let radius = radius + self.soft;
        let height = (center.y + radius - self.floor).max(0.0);
        let end = center - self.toward_sun * (height / self.toward_sun.y.max(MIN_SUN_HEIGHT));
        planes.iter().all(|p| {
            let d = |at: Vec3| p.truncate().dot(at) + p.w;
            d(center).max(d(end)) >= -radius
        })
    }
}

impl Cull {
    /// Sees everything; for before the first frame.
    pub const EVERYTHING: Cull = Cull {
        camera: [Vec4::new(0.0, 0.0, 0.0, 1.0); 6],
        covered: [None; CULL_RECTS],
        sun: None,
    };

    /// `camera` is the camera's view; `sun` the sun's map and, to test
    /// casters against the view, how far their shadows run.
    fn new(camera: Mat4, sun: Option<(Mat4, Option<Sweep>)>) -> Cull {
        // A broken matrix (a window with no size yet) draws everything
        // rather than nothing.
        if !camera.is_finite() || sun.is_some_and(|(m, _)| !m.is_finite()) {
            return Cull::EVERYTHING;
        }
        Cull {
            camera: unit_planes(frustum_planes(camera)),
            covered: [None; CULL_RECTS],
            sun: sun.map(|(m, sweep)| SunCull {
                planes: unit_planes(frustum_planes(m)),
                sweep,
            }),
        }
    }

    /// The cull a renderer would make, without one, for measuring: a camera
    /// seen through `view_proj` under a sun toward `toward_sun`, on a map
    /// `map_size` tiles across whose ground lies between `floor` and
    /// `max_height`. Without `sweep`, the old test.
    pub fn measuring(
        view_proj: Mat4,
        toward_sun: Vec3,
        map_size: f32,
        floor: f32,
        max_height: f32,
        sweep: bool,
    ) -> Cull {
        let (sun, texel) = shadows::sun_view_proj(
            view_proj,
            toward_sun,
            map_size,
            max_height,
            shadows::SHADOW_RANGE,
            SHADOW_SIZE,
        );
        let sweep = sweep.then_some(Sweep {
            toward_sun,
            floor: floor - FLOOR_MARGIN,
            soft: texel * SOFT_TEXELS,
        });
        Cull::new(view_proj, Some((sun, sweep)))
    }

    /// This cull with `hidden`, in the pixels of a world drawn at `size`,
    /// covered too.
    fn beside(mut self, view_proj: Mat4, hidden: &[covered::Pixels], size: (u32, u32)) -> Cull {
        if view_proj.is_finite() {
            for (c, &r) in self.covered.iter_mut().zip(hidden) {
                *c = Some(covered::wedge(view_proj, r, size));
            }
        }
        self
    }

    /// Whether a sphere of `radius` around `center` touches the camera's
    /// whole view, the part under the interface too: for sounds, and for
    /// effects that may rise into what is drawn.
    pub fn in_view(&self, center: Vec3, radius: f32) -> bool {
        inside(&self.camera, center, radius)
    }

    /// Whether a sphere of `radius` around `center` touches the camera's
    /// view (not only the sun's), and not all of it is under the interface.
    pub fn on_screen(&self, center: Vec3, radius: f32) -> bool {
        self.in_view(center, radius)
            && !(self.covered.iter().flatten())
                .any(|w| w.iter().all(|p| p.truncate().dot(center) + p.w >= radius))
    }

    /// Where a caster within `radius` of `center` is seen. With the sweep
    /// off (the old test) all the sun's map holds counts as on screen.
    pub fn shown(&self, center: Vec3, radius: f32) -> Shown {
        if self.on_screen(center, radius) {
            return Shown::Screen;
        }
        match &self.sun {
            Some(sun) if inside(&sun.planes, center, radius) => match &sun.sweep {
                Some(s) if s.reaches(&self.camera, center, radius) => Shown::ShadowOnly,
                Some(_) => Shown::Hidden,
                None => Shown::Screen,
            },
            _ => Shown::Hidden,
        }
    }

    /// Whether a sphere of `radius` around `center` touches what is drawn,
    /// or casts a shadow on it.
    pub fn sees(&self, center: Vec3, radius: f32) -> bool {
        self.shown(center, radius) != Shown::Hidden
    }
}

/// Whether a sphere of `radius` around `center` touches what `planes` hold.
fn inside(planes: &[Vec4; 6], center: Vec3, radius: f32) -> bool {
    planes
        .iter()
        .all(|p| p.truncate().dot(center) + p.w >= -radius)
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
    /// The lanes later looks need, added together in one change so the
    /// layout moves once (docs/31-surface-detail.md, "Water, stage 1").
    /// x: the quality tier (0 standard, 1 High, 2 Ultra), y: 1 under
    /// Clarity (see [`quality`]).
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
    /// The lights past the first [`BASE_LIGHTS`], for Ultra (High and Ultra's
    /// shader text only; the Standard struct stops short of `fx`).
    lights_extra: [[f32; 4]; 2 * (MAX_LIGHTS - BASE_LIGHTS)],
    /// The ground marks (trample.rs; High and Ultra's text only): xy the
    /// window's corner in tiles, z the share of the marks drawn (0 off, 1 on,
    /// a half under Clarity), w 1 with Full blood (blood is drawn red), else 0.
    marks: [f32; 4],
    /// Which lights reach where ([`lights::cells`]).
    light_area: [f32; 4],
    light_cells: [[u32; 4]; lights::CELLS * lights::CELLS / 2],
    /// The Gut Fog's banks ([`Renderer::set_gut_fog`]).
    gut: [[f32; 4]; GUT_BANKS],
}

/// The most banks of Gut Fog there can be.
const GUT_BANKS: usize = 4;

/// The most a world colour may be before the samples are averaged, in the
/// HDR scale (sunlit white paint is about 1.7): High and Ultra only.
const WORLD_CEILING: f32 = 24.0;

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

struct TerrainGpu {
    bind_group: wgpu::BindGroup,
    /// What the bind groups are made of, to make them again when the
    /// ground arrays change (see [`Renderer::set_quality`]).
    views: WorldViews,
    /// The same with the sun's view, for drawing the shadow map.
    shadow_bind_group: wgpu::BindGroup,
    /// The same with the near map's sun, for drawing it.
    near_bind_group: wgpu::BindGroup,
    /// The heightmap's samples, to stand the near map's square on the ground.
    heights: Vec<u16>,
    /// What `WorldViews::ecology` shows, which says where ditches are.
    ecology_map: wgpu::Texture,
    ecology: Vec<[u8; 4]>,
    heights_side: u32,
    /// The lowest and highest ground about each height sample ([`reaches`]).
    reaches: Vec<[u16; 2]>,
    /// The lowest ground of each chunk, in tiles ([`chunk_floors`]).
    chunk_floors: Vec<f32>,
    tiles: u32,
    chunks_per_side: u32,
    max_height: f32,
    samples_per_tile: u32,
    water_level: f32,
    /// The map's own water line, which `water_level` is raised from by a
    /// flood (the difference is the silt's cue, `Globals.ext.x`).
    map_water_level: f32,
    /// Two bytes per tile: how much of the ground is in view (see
    /// [`Renderer::set_fog`]), and what is calm there ([`calm`]).
    fog_map: wgpu::Texture,
    /// What the fog map holds.
    calm: calm::Calm,
    /// Whether the fog map holds anything but all-clear.
    fogged: bool,
    /// One RGBA texel per tile: where a faction's land has spread over the
    /// ground (see [`Renderer::set_land`]).
    land_map: wgpu::Texture,
    /// Whether the land map holds anything but bare ground.
    landed: bool,
    /// One RGBA texel per tile: how the ground has been marked (see
    /// [`Renderer::set_scars`]).
    scar_map: wgpu::Texture,
    /// Whether the scar map holds any mark.
    scarred: bool,
    /// Two half floats a tile: how far the water there stands over the
    /// water line, in tiles, with how far the rivers raise it (see
    /// [`Renderer::set_river_water`]), and its own level (`water_base`)
    /// alone.
    river_map: wgpu::Texture,
    /// Each tile's own level over the map's water line, in tiles; empty
    /// when every tile's water is at the line.
    water_base: Vec<f32>,
    /// Whether the river map holds any rise.
    rivered: bool,
    /// The greatest of `water_base`, tiles (zero when it is empty).
    water_base_top: f32,
}

impl TerrainGpu {
    /// The fog map as `calm` has it.
    fn write_fog(&self, queue: &wgpu::Queue) {
        let texels = bytemuck::cast_slice(&self.calm.texels);
        Renderer::write_tile_map(queue, &self.fog_map, self.tiles, 2, texels);
    }

    /// The ground's height at `xz` tiles, from the nearest height sample.
    fn ground_height(&self, xz: glam::Vec2) -> f32 {
        let h = self.heights.get(self.sample(xz)).copied().unwrap_or(0);
        f32::from(h) * (self.max_height / 65535.0)
    }

    /// Between which heights the drawn ground at `xz` tiles is: its relief
    /// raises it, and reads the map up to half a tile to the side.
    fn ground_range(&self, xz: glam::Vec2) -> [f32; 2] {
        let reach = self.reaches.get(self.sample(xz)).copied();
        let [low, high] = reach.unwrap_or([0, u16::MAX]);
        let tiles = |h: u16| f32::from(h) * (self.max_height / 65535.0);
        [tiles(low), tiles(high) + RELIEF_MAX]
    }

    /// The nearest height sample to `xz` tiles.
    fn sample(&self, xz: glam::Vec2) -> usize {
        let side = i64::from(self.heights_side.max(1));
        let at = |v: f32| {
            // (Past the map's edge the land is the map's, in a mirror.)
            let v = beyond::fold(v, self.tiles as f32) * self.samples_per_tile as f32;
            (v.round() as i64).clamp(0, side - 1)
        };
        (at(xz.y) * side + at(xz.x)) as usize
    }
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
    /// The ground worked out once a pixel, where frames are gathered.
    ground_once: Option<ground_once::GroundOnce>,
    block_pipeline: wgpu::RenderPipeline,
    terrain_shadow_pipeline: wgpu::RenderPipeline,
    block_shadow_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    /// The realistic look's sky and weather pictures (weather.rs).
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
    /// Counts the ground's reshapings (`set_terrain`, `set_river_water`),
    /// which the kept shadow map is drawn again after.
    land_changes: u64,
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
    /// Whether the pipelines above were made from the High and Ultra shader
    /// text (`RendererOptions::first_tier`), and the ones from the other
    /// text, made when the tier first wants them (see looks.rs).
    first_high: bool,
    other: Option<looks::OtherLooks>,
    /// The water's own surface, for the realistic look (water.rs), and what it
    /// needs of the map.
    water: Option<water::Water>,
    /// The ground cut away under dug channels (ground_cut.rs).
    cuts: ground_cut::Cuts,
    water_ground: Option<water::WaterGround>,
    water_said: water::WaterSaid,
    other_failed: bool,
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
    /// The display's peak white, in the HDR scale (1 for an ordinary screen).
    peak_white: f32,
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
    /// What stands in for it in the bind group until then (and on Standard).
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
    /// other (see [`level_indices`]).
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

/// How many driver messages are kept between two looks at them, and how
/// many different ones are remembered so a repeating error is logged once.
const MAX_GPU_MESSAGES: usize = 16;
const MAX_GPU_DISTINCT: usize = 64;

/// Problems the GPU driver reports from its own threads: a lost device, or
/// (in release builds, where we log instead of panicking) an error that no
/// code was waiting for. The game polls it once a frame.
#[derive(Default)]
struct GpuHealth {
    lost: AtomicBool,
    messages: Mutex<GpuMessages>,
}

#[derive(Default)]
struct GpuMessages {
    /// Not yet taken by the game.
    pending: Vec<String>,
    /// Everything reported so far; a repeat is dropped, since an error that
    /// recurs every frame would otherwise flood the log.
    seen: Vec<String>,
}

impl GpuHealth {
    fn report(&self, message: String) {
        let Ok(mut m) = self.messages.lock() else {
            return;
        };
        if m.seen.contains(&message) || m.seen.len() >= MAX_GPU_DISTINCT {
            return;
        }
        m.seen.push(message.clone());
        if m.pending.len() < MAX_GPU_MESSAGES {
            m.pending
                .push(format!("{message} (repeats are not logged again)"));
        }
    }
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

/// Graphics APIs to try, in order, each with the Direct3D 12 shader compiler
/// it uses (ignored by the others). On Windows: Vulkan first, then Direct3D
/// 12 with DXC, then Direct3D 12 with FXC in case DXC would not load. From a
/// clean Windows machine's main menu (December 2026, software drivers) the
/// first frame took 11 s through Vulkan, 65 s through Direct3D 12 with DXC
/// and 113 s with FXC, the window black all the while; Vulkan is also the
/// path the Linux CI tests every shader on. `WGPU_BACKEND` (for example
/// `dx12`) picks one instead, if this build has it.
fn backend_order() -> Vec<(wgpu::Backends, wgpu::Dx12Compiler)> {
    use wgpu::{Backends, Dx12Compiler::Fxc};
    let chosen = Backends::from_env().map(|b| b & Backends::PRIMARY);
    if let Some(chosen) = chosen.filter(|b| !b.is_empty()) {
        vec![(chosen, dx12_compiler())]
    } else if cfg!(windows) {
        let compiler = dx12_compiler();
        let fxc_too = (!matches!(compiler, Fxc)).then_some((Backends::DX12, Fxc));
        [(Backends::VULKAN, Fxc), (Backends::DX12, compiler)]
            .into_iter()
            .chain(fxc_too)
            .collect()
    } else {
        vec![(Backends::PRIMARY, Fxc)]
    }
}

/// The first hardware GPU, through the APIs of [`backend_order`], that can
/// draw to the window and do what the renderer needs. A software renderer
/// (WARP, lavapipe) is taken only when no API offers a hardware one: a PC
/// whose GPU has no Vulkan driver still gets it through Direct3D 12. With
/// none at all, the first API's error.
async fn open_adapter(
    target: impl Into<wgpu::SurfaceTarget<'static>> + Clone,
) -> Result<(wgpu::Surface<'static>, wgpu::Adapter), InitError> {
    let mut software = None;
    let mut failure = None;
    for (backends, compiler) in backend_order() {
        let label = match (backends, &compiler) {
            (wgpu::Backends::VULKAN, _) => "Vulkan".to_string(),
            (wgpu::Backends::DX12, wgpu::Dx12Compiler::Fxc) => "Direct3D 12 (FXC)".into(),
            (wgpu::Backends::DX12, _) => "Direct3D 12 (DXC)".into(),
            _ => format!("{backends:?}"),
        };
        match try_backend(backends, compiler, target.clone()).await {
            Ok((surface, adapter)) => {
                if adapter.get_info().device_type != wgpu::DeviceType::Cpu {
                    logln!("grubcraft: using {label}");
                    return Ok((surface, adapter));
                }
                logln!("grubcraft: only a software GPU through {label}");
                if software.is_none() {
                    logln!("grubcraft: using {label} unless a hardware GPU turns up");
                    software = Some((surface, adapter));
                }
            }
            Err(e) => {
                logln!("grubcraft: no GPU through {label}: {e}");
                failure.get_or_insert(e);
            }
        }
    }
    software.ok_or_else(|| failure.unwrap_or(InitError::Unsupported("find any graphics API")))
}

/// The Direct3D 12 shader compiler: `WGPU_DX12_COMPILER` if set, else the
/// `dxcompiler.dll` the Windows zip carries beside the exe, else FXC (slow:
/// see [`backend_order`]). Only the DLL beside the exe is used, never one
/// elsewhere on the PATH, whose version nobody tested.
fn dx12_compiler() -> wgpu::Dx12Compiler {
    if let Some(chosen) = wgpu::Dx12Compiler::from_env() {
        return chosen;
    }
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("dxcompiler.dll")))
        .filter(|dll| dll.is_file());
    match beside_exe {
        Some(dll) => {
            logln!("grubcraft: DXC for Direct3D 12: {}", dll.display());
            wgpu::Dx12Compiler::DynamicDxc {
                dxc_path: dll.to_string_lossy().into_owned(),
            }
        }
        None => wgpu::Dx12Compiler::Fxc,
    }
}

/// The preferred GPU through `backends` that passes [`check_adapter`].
async fn try_backend(
    backends: wgpu::Backends,
    compiler: wgpu::Dx12Compiler,
    target: impl Into<wgpu::SurfaceTarget<'static>>,
) -> Result<(wgpu::Surface<'static>, wgpu::Adapter), InitError> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    desc.backends = backends;
    desc.backend_options.dx12.shader_compiler = compiler;
    let instance = wgpu::Instance::new(desc);
    let surface = instance
        .create_surface(target)
        .map_err(InitError::Surface)?;
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            // Integrated GPUs are the target and save laptop battery.
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        })
        .await
        .map_err(InitError::Adapter)?;
    check_adapter(&adapter)?;
    Ok((surface, adapter))
}

/// The preferred GPU that passes [`check_adapter`], with no window to show
/// its frames in.
async fn open_headless() -> Result<wgpu::Adapter, InitError> {
    let mut failure = None;
    for (backends, compiler) in backend_order() {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        desc.backends = backends;
        desc.backend_options.dx12.shader_compiler = compiler;
        let adapter = wgpu::Instance::new(desc)
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(InitError::Adapter);
        match adapter.and_then(|a| check_adapter(&a).map(|()| a)) {
            Ok(adapter) => return Ok(adapter),
            Err(e) => failure = Some(e),
        }
    }
    Err(failure.unwrap_or(InitError::Unsupported("find any graphics API")))
}

/// Soldiers are posed by a compute pass into buffers that the vertex
/// shaders read. Vulkan, Metal and Direct3D 12 all can.
fn check_adapter(adapter: &wgpu::Adapter) -> Result<(), InitError> {
    let downlevel = adapter.get_downlevel_capabilities().flags;
    for (flag, what) in [
        (wgpu::DownlevelFlags::COMPUTE_SHADERS, "run compute shaders"),
        (
            wgpu::DownlevelFlags::VERTEX_STORAGE,
            "read storage buffers in vertex shaders",
        ),
    ] {
        if !downlevel.contains(flag) {
            return Err(InitError::Unsupported(what));
        }
    }
    if adapter.limits().max_storage_buffers_per_shader_stage < soldiers::POSE_STORAGE_BUFFERS {
        return Err(InitError::Unsupported(
            "bind the seven storage buffers soldier posing needs",
        ));
    }
    Ok(())
}

impl Renderer {
    /// Create the renderer for a window (or any surface target).
    pub async fn new(
        target: impl Into<wgpu::SurfaceTarget<'static>> + Clone,
        window_width: u32,
        window_height: u32,
        options: RendererOptions,
    ) -> Result<Renderer, InitError> {
        let (surface, adapter) = open_adapter(target).await?;
        // `GC_SHOT` draws into an image, so a covered window still draws.
        let surface = screen::shot_wanted().is_none().then_some(surface);
        Renderer::build(surface, adapter, window_width, window_height, options).await
    }

    /// A renderer that draws into an image in memory instead of a window,
    /// which [`Renderer::read_image`] reads back: for picture tests. An error
    /// where there is no GPU.
    pub async fn headless(
        width: u32,
        height: u32,
        options: RendererOptions,
    ) -> Result<Renderer, InitError> {
        let adapter = open_headless().await?;
        Renderer::build(None, adapter, width, height, options).await
    }

    /// The last frame of a [`Renderer::headless`] renderer as RGBA bytes,
    /// row by row from the top.
    pub fn read_image(&self) -> Option<Vec<u8>> {
        match &self.surface {
            screen::Screen::Image(t) => screen::read(&self.device, &self.queue, t),
            screen::Screen::Window(_) => None,
        }
    }

    async fn build(
        surface: Option<wgpu::Surface<'static>>,
        adapter: wgpu::Adapter,
        window_width: u32,
        window_height: u32,
        options: RendererOptions,
    ) -> Result<Renderer, InitError> {
        // Vulkan shows a surface smaller than its window as it is, in the
        // corner: there only the world is drawn smaller.
        let stretched = adapter.get_info().backend != wgpu::Backend::Vulkan;
        let share = options.render_scale.clamp(0.25, 1.0);
        let (render_scale, world_share) = if stretched {
            (share, 1.0)
        } else {
            (1.0, share)
        };
        let options = RendererOptions {
            frame_latency: options.frame_latency.clamp(1, 3),
            render_scale,
            ..options
        };
        let (width, height) = scaled(window_width, window_height, options.render_scale);
        let downlevel = adapter.get_downlevel_capabilities().flags;
        // The HDR image at 4 bytes a pixel where the GPU can draw into that
        // format (Apple, most desktop GPUs), else 8.
        let small_hdr = adapter
            .features()
            .contains(wgpu::Features::RG11B10UFLOAT_RENDERABLE);
        // Soldier textures are BC7, which every Mac and Windows GPU we
        // target reads; without it textured models fall back to their
        // vertex colours.
        let wanted = wgpu::Features::RG11B10UFLOAT_RENDERABLE
            | wgpu::Features::TEXTURE_COMPRESSION_BC
            | ground_once::FEATURE;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("grubcraft"),
                required_features: (adapter.features() & wanted)
                    | timing::GpuTimer::features(adapter.features()),
                required_limits: wgpu::Limits {
                    // Soldier and building materials take three layers
                    // each: ask for all the GPU has (2,048 on every desktop
                    // GPU we target).
                    max_texture_array_layers: adapter.limits().max_texture_array_layers,
                    // All the models' skeletons and moves are read at once.
                    max_storage_buffer_binding_size: adapter
                        .limits()
                        .max_storage_buffer_binding_size,
                    max_buffer_size: adapter.limits().max_buffer_size,
                    // Seven for posing and skinning soldiers (see
                    // `POSE_STORAGE_BUFFERS`); every desktop GPU has them.
                    max_storage_buffers_per_shader_stage: adapter
                        .limits()
                        .max_storage_buffers_per_shader_stage,
                    // The soldiers' pipeline (the ground bindings plus its
                    // materials) has grown past the 16 sampled textures the
                    // baseline allows; every desktop GPU we target allows
                    // 128 or more.
                    max_sampled_textures_per_shader_stage: adapter
                        .limits()
                        .max_sampled_textures_per_shader_stage,
                    ..wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits())
                },
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                ..Default::default()
            })
            .await
            .map_err(InitError::Device)?;
        let health = Arc::new(GpuHealth::default());
        let lost = health.clone();
        device.set_device_lost_callback(move |reason, message| {
            // Destroyed is our own teardown at exit, not a failure.
            if matches!(reason, wgpu::DeviceLostReason::Destroyed) {
                return;
            }
            // Never deduplicated or dropped: it is why the game is quitting.
            if let Ok(mut m) = lost.messages.lock() {
                m.pending
                    .push(format!("GPU device lost ({reason:?}): {message}"));
            }
            lost.lost.store(true, Ordering::Release);
        });
        // wgpu's default handler panics. Debug builds keep that, so a
        // validation error is a loud bug. A release build logs it and carries
        // on, since one bad draw is better than a crash in a friend's game.
        if !cfg!(debug_assertions) {
            let errors = health.clone();
            device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
                errors.report(format!("GPU error: {e}"));
            }));
        }

        let (surface, config) = match surface {
            Some(surface) => {
                let caps = surface.get_capabilities(&adapter);
                let format = caps
                    .formats
                    .iter()
                    .copied()
                    .find(wgpu::TextureFormat::is_srgb)
                    .unwrap_or(caps.formats[0]);
                let config = wgpu::SurfaceConfiguration {
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    format,
                    width,
                    height,
                    present_mode: wgpu::PresentMode::AutoVsync,
                    // Frames in flight. Each one can hold a full-window drawable
                    // (about 15 MB at Retina resolution).
                    desired_maximum_frame_latency: options.frame_latency,
                    // Opaque where offered: the system may then show the frames
                    // without blending them over the desktop (on a Mac, straight to
                    // the display in fullscreen).
                    alpha_mode: if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
                        wgpu::CompositeAlphaMode::Opaque
                    } else {
                        caps.alpha_modes[0]
                    },
                    view_formats: vec![],
                    ..surface.get_default_config(&adapter, width, height).unwrap()
                };
                surface.configure(&device, &config);
                (screen::Screen::Window(surface), config)
            }
            None => {
                let config = screen::image_config(width, height);
                let image = screen::image(&device, &config);
                (screen::Screen::Image(image), config)
            }
        };
        let format = config.format;

        let uniform = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size_of::<Globals>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let globals = uniform("globals");
        let shadow_globals = uniform("sun globals");
        let near_globals = uniform("near sun globals");
        let near_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("near shadow"),
            size: size_of::<NearShadow>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // The skinning pass stands soldiers on the terrain too.
        let world_stages = wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE;
        // The shadow map, its sampler and the fog map: read by the particle
        // vertex shader (lighting at a particle's centre) as well as fragments.
        let lit_stages = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("world"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: world_stages,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(size_of::<Globals>() as u64),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: world_stages,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: lit_stages,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: lit_stages,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: lit_stages,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 9,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 11,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 12,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 13,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 14,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 15,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 16,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 17,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 18,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 19,
                    // (Soldiers, scenery and particles stand on the water too.)
                    visibility: world_stages,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 20,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 21,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // The ecology bake and the contact field: read by `shade`,
                // which models light with in the vertex stage too.
                wgpu::BindGroupLayoutEntry {
                    binding: 22,
                    visibility: world_stages,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 23,
                    visibility: world_stages,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // The ground marks (trample.rs): read in the fragment stage.
                wgpu::BindGroupLayoutEntry {
                    binding: 24,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // Ultra's near shadow map and what its shadows read besides
                // `Globals` (shadow_ultra.wgsl). Only the Ultra shader text
                // declares them (the others leave them be); the vertex stage
                // may reach them through `sunlight_taps`, like the far map.
                wgpu::BindGroupLayoutEntry {
                    binding: 25,
                    visibility: lit_stages,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 26,
                    visibility: lit_stages,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(size_of::<NearShadow>() as u64),
                    },
                    count: None,
                },
                weather::layout_entry(27),
                weather::layout_entry(28),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("world"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let first_high = options.first_tier != Tier::Standard;
        let shader = crate::shader::module(
            &device,
            wgpu::ShaderModuleDescriptor {
                label: Some("world.wgsl"),
                source: wgpu::ShaderSource::Wgsl(rock::world_source_for(first_high).into()),
            },
        );

        // (Frames gathered over time smooth the edges instead of the
        // multisampling below, where they are. The gathering reads the marks
        // that clouds and lights leave in the alpha, which the small format
        // does not have.)
        let gathers = options.msaa >= 4 && temporal::wanted();
        let hdr_format = if small_hdr && !gathers {
            wgpu::TextureFormat::Rg11b10Ufloat
        } else {
            wgpu::TextureFormat::Rgba16Float
        };
        // Anti-aliasing needs the HDR image drawn multisampled and resolved.
        let temporal =
            gathers.then(|| temporal::Temporal::new(&device, (config.width, config.height)));
        let samples = {
            let f = adapter.get_texture_format_features(hdr_format);
            let ok = options.msaa >= 4
                && temporal.is_none()
                && f.flags.sample_count_supported(4)
                && f.flags
                    .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE)
                && f.allowed_usages
                    .contains(wgpu::TextureUsages::RENDER_ATTACHMENT);
            if ok { 4 } else { 1 }
        };
        let once = temporal.is_some() && ground_once::wanted(&device);
        let hdr_target = Hdr {
            format: hdr_format,
            samples,
            depth: if once {
                ground_once::STENCILED
            } else {
                DEPTH_FORMAT
            },
        };
        let terrain_with = |layout: &wgpu::PipelineLayout, color| {
            make_pipeline(
                &device,
                layout,
                &shader,
                "terrain",
                "vs_terrain",
                color,
                wgpu::VertexBufferLayout {
                    array_stride: CHUNK_INSTANCE_BYTES,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Uint32x2, 1 => Uint32],
                },
            )
        };
        let terrain = |color| terrain_with(&layout, color);
        let terrain_pipeline = terrain(Target::Color(hdr_target, "fs_terrain"));
        let terrain_shadow_pipeline = terrain(Target::Shadow);
        let ground_once = once.then(|| {
            let under = terrain(Target::Color(ground_once::UNDER, "fs_terrain_under"));
            ground_once::GroundOnce::new(&device, &bind_group_layout, &shader, under, hdr_target)
        });
        let kept_ground = (options.keep_ground
            && temporal.is_none()
            && downlevel.contains(wgpu::DownlevelFlags::FRAGMENT_WRITABLE_STORAGE))
        .then(|| {
            let layouts = kept_ground::KeptGround::layouts(&device);
            let with = |second: &wgpu::BindGroupLayout, fs| {
                let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("world and kept ground"),
                    bind_group_layouts: &[Some(&bind_group_layout), Some(second)],
                    immediate_size: 0,
                });
                terrain_with(&layout, Target::Color(hdr_target, fs))
            };
            let keep = with(&layouts.0, "fs_terrain_keep");
            let kept = with(&layouts.1, "fs_terrain_kept");
            kept_ground::KeptGround::new(
                &device,
                layouts,
                keep,
                kept,
                (config.width, config.height),
            )
        });
        let block = |color, entry| make_block_pipeline(&device, &layout, &shader, color, entry);
        let block_pipeline = block(Target::Color(hdr_target, "fs_block"), "vs_block");
        let block_shadow_pipeline = block(Target::Shadow, "vs_block_shadow");
        let sky_pipeline = make_sky_pipeline(&device, &layout, &shader, hdr_target);

        let mask = covered::Mask::new(&device, hdr_target);
        let mut soldiers =
            soldiers::make(&device, &bind_group_layout, &layout, &shader, hdr_target);
        if !options.keep_still {
            soldiers.still_bytes = 0;
        }
        let scenery = scenery::make(&device, &layout, hdr_target, first_high);
        let particles =
            particles::make(&device, &queue, &bind_group_layout, hdr_target, first_high);
        let shadow_side = if options.shadows { SHADOW_SIZE } else { 1 };
        let [shadow_texture, shadow_still] = sun_maps(&device, shadow_side);
        let shadow_map = shadow_texture.create_view(&Default::default());
        let shadow_still_view = shadow_still.create_view(&Default::default());
        let no_shadow_map = depth_map(
            &device,
            "no shadow map",
            1,
            wgpu::TextureUsages::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sun shadow"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let soft_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("fog of war and ground tint"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            // The land past the map's edge mirrors it (beyond.rs).
            address_mode_u: wgpu::AddressMode::MirrorRepeat,
            address_mode_v: wgpu::AddressMode::MirrorRepeat,
            ..Default::default()
        });
        let rock = rock::load(&device, &queue);
        let ground = surface::load(&device, &queue, "ground", surface::GROUND);
        let scenery_detail = surface::load(&device, &queue, "scenery detail", surface::SCENERY);
        let rock_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("rock"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let post = post::make(&device, hdr_format, format, options.glow);
        let post_targets = post.targets(&device, config.width, config.height);

        let chunk_indices = {
            let indices: Vec<u16> = (0..TERRAIN_LEVELS)
                .flat_map(|level| chunk_grid_indices(CHUNK_QUADS >> level))
                .collect();
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("chunk grid indices"),
                size: (indices.len() * 2) as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&indices));
            buffer
        };

        let box_instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("box instances"),
            size: (MAX_BOX_INSTANCES * size_of::<BoxInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // Placeholder until terrain arrives; replaced by `set_terrain`.
        let chunk_instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("chunk instances"),
            size: CHUNK_INSTANCE_BYTES,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let overlay = make_overlay(&device, &queue, format, MAX_OVERLAY_CHARS);
        let ui = ui_text::UiPass::new(&device, format, MAX_UI_QUADS);
        let adapter_info = adapter.get_info();
        let timer = timing::GpuTimer::new(&device, &queue);
        let world_targets = make_world_targets(
            &device,
            (config.width, config.height),
            hdr_target,
            adapter_info.transient_saves_memory == Some(true),
            false,
        );
        let contact = contact::Contact::new(&device);
        let trample_blank = trample_blank_view(&device, &queue);
        let weather = weather::WeatherGpu::new(&device);
        let static_gpu_bytes = rock.bytes
            + weather.gpu_bytes()
            + contact.bytes()
            + ground.bytes
            + scenery_detail.bytes
            + 3 * size_of::<Globals>() as u64
            + size_of::<NearShadow>() as u64
            + 2 * shadows::map_bytes(shadow_side)
            + chunk_indices.size()
            + box_instances.size()
            + soldiers.instances.size()
            + scenery.instance_bytes()
            + particles.fixed_bytes()
            + chunk_instances.size();

        let mut renderer = Renderer {
            surface,
            device,
            queue,
            config,
            options,
            shadow_range: shadows::SHADOW_RANGE,
            world_targets,
            hdr_target,
            globals,
            shadow_globals,
            bind_group_layout,
            terrain_pipeline,
            kept_ground,
            ground_once,
            block_pipeline,
            terrain_shadow_pipeline,
            block_shadow_pipeline,
            sky_pipeline,
            weather,
            shadow_map,
            shadow_texture,
            near_shadow: None,
            near_globals,
            near_uniform,
            near_chunks: ChunkList::default(),
            near_drawn: false,
            near_mark: std::env::var_os("GC_SHADOW_NEAR_MARK").is_some_and(|v| v != "0"),
            shadow_still,
            shadow_still_view,
            still: settle::Settle::default(),
            sun_chunks_before: ChunkList::default(),
            chunk_changes: 0,
            land_changes: 0,
            maps: 0,
            shadow_sampler,
            soft_sampler,
            rock,
            rock_sampler,
            ground,
            scenery_detail,
            ground_pack: None,
            ultra: None,
            ultra_failed: false,
            first_high,
            other: None,
            water: None,
            cuts: ground_cut::Cuts::default(),
            water_ground: None,
            water_said: Default::default(),
            other_failed: false,
            detail_pack: None,
            soldier_ultra_failed: false,
            world_layout: layout,
            no_shadow_map,
            post,
            post_targets,
            temporal,
            look: Look::default(),
            lights: Vec::new(),
            distortions: Vec::new(),
            // The game's first tier, so that nothing is made for another.
            quality: Quality {
                tier: options.first_tier,
                ..Quality::default()
            },
            air: Air::default(),
            filmic_tuned: true,
            peak_white: 1.0,
            contact,
            trample: None,
            trample_carry: Vec::new(),
            trample_blank,
            trample_gate: 0.0,
            full_blood: false,
            wind: [0.0; 2],
            gut_fog: [[0.0; 4]; GUT_BANKS],
            contact_reach: 0.0,
            chunk_indices,
            chunk_instances,
            chunk_instance_capacity: 1,
            box_instances,
            terrain: None,
            static_gpu_bytes,
            terrain_gpu_bytes: 0,
            stats: RenderStats::default(),
            adapter_info,
            health,
            visible_chunks: ChunkList::default(),
            sun_chunks: ChunkList::default(),
            chunk_levels: Vec::new(),
            overlay,
            soldiers,
            scenery,
            particles,
            fx_time: 0.0,
            fx_speed: 1.0,
            cinema: Cinema::default(),
            last_frame_time: None,
            waited: std::time::Duration::ZERO,
            ui,
            hidden: false,
            image_frame: None,
            timer,
            timing: false,
            covered: Vec::new(),
            scroll: None,
            photo_wanted: false,
            photo: None,
            mask,
            ui_scale: 1.0,
            world_scale: 1.0,
            world_share,
        };
        if let Some(t) = &renderer.temporal {
            let motion = motion::Motion::new(&renderer.device, renderer.hdr_target.depth);
            renderer.soldiers.motion = Some((motion, t.views().clone()));
        }
        if world_share < 1.0 || renderer.temporal.is_some() {
            renderer.remake_world_targets();
        }
        Ok(renderer)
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
    /// On Ultra, and at every tier of the realistic look, the ground is the
    /// Ultra roster (see [`Renderer::set_ground_pack`]), made when it is
    /// first wanted (a hitch of a fraction of a second, so the game sets the
    /// tier before the map loads) and dropped when it no longer is.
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
        self.refresh_other();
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

    /// Make the water's surface when a tier first wants it.
    fn refresh_water(&mut self) {
        if self.water.is_some() || !real::on() || self.quality.tier == Tier::Standard {
            return;
        }
        match water::Water::new(
            &self.device,
            &self.queue,
            &self.bind_group_layout,
            self.hdr_target,
        ) {
            Ok(mut w) => {
                if let Some(ground) = &self.water_ground {
                    w.set_map(&self.device, &self.queue, ground);
                    w.catch_up(&self.water_said);
                }
                self.water = Some(w);
            }
            Err(e) => logln!("grubcraft: no water: {e}"),
        }
    }

    /// How far each river tile's water runs below its level, a byte a tile as
    /// [`Renderer::set_river_water`]'s are; `None` for none.
    pub fn set_river_low(&mut self, values: Option<&[u8]>) {
        self.water_said.low = values.map(<[u8]>::to_vec);
        if let Some(w) = &mut self.water {
            w.set_low(values);
        }
    }

    /// The ice on each tile's water and the holes in it; `None` for none.
    pub fn set_water_tiles(&mut self, tiles: Option<&[WaterTile]>) {
        self.water_said.tiles = tiles.map(<[WaterTile]>::to_vec);
        if let Some(w) = &mut self.water {
            w.set_tiles(tiles);
        }
    }

    /// The dug channels that hold water now. Cheap when nothing changed.
    pub fn set_channels(&mut self, channels: &[ChannelWater]) {
        if self.water_said.channels == channels {
            return;
        }
        self.water_said.channels = channels.to_vec();
        if let Some(w) = &mut self.water {
            w.set_channels(channels);
        }
    }

    /// Whether the water of [`Renderer::set_channels`] is drawn, on this
    /// tier.
    pub fn draws_channels(&self) -> bool {
        self.water.is_some() && self.quality.tier != Tier::Standard
    }

    /// The ditches the ground is cut away for, all of them each time: the
    /// middle lines of the channels dug now. Cheap when nothing changed.
    pub fn set_ground_cuts(&mut self, cuts: &[GroundCut]) {
        let Some(terrain) = &mut self.terrain else {
            return;
        };
        if (self.cuts).set(&self.device, &self.queue, cuts, terrain.chunks_per_side) {
            self.cuts.clear_grass(&mut terrain.ecology, terrain.tiles);
            Self::write_tile_map(
                &self.queue,
                &terrain.ecology_map,
                terrain.tiles,
                4,
                bytemuck::cast_slice(&terrain.ecology),
            );
            self.land_changes += 1;
        }
    }

    /// Make the pipelines of the world shader's other text when the tier
    /// first wants them (a hitch of seconds, longer where the shaders go
    /// through FXC; the game sets the tier before the map loads, and a player
    /// who starts on High never makes the Standard ones unless the governor
    /// brings the tier down).
    fn refresh_other(&mut self) {
        if self.other.is_some() || self.other_failed || !self.wants_other() {
            return;
        }
        let layouts = self.ground_layouts();
        match looks::OtherLooks::new(
            &self.device,
            !self.first_high,
            self.hdr_target,
            &layouts,
            &self.soldiers,
            &self.particles,
        ) {
            Ok(o) => self.other = Some(o),
            Err(e) => {
                logln!("grubcraft: {e}");
                self.other_failed = true;
            }
        }
    }

    /// Whether the tier draws with the text the first pipelines were not made
    /// from.
    fn wants_other(&self) -> bool {
        (self.quality.tier != Tier::Standard) != self.first_high
    }

    /// The Ultra surface detail (`assets/detail-ultra.pak`: the fifteen
    /// classes at 512 px), embedded by the game. Nothing is uploaded until the tier is Ultra; it is layered
    /// over buildings and units in place of the Standard 256 px pack.
    pub fn set_detail(&mut self, pack: Option<gc_assets::detail::Detail<'static>>) {
        self.detail_pack = pack;
        self.soldier_ultra_failed = false;
        if let Some(u) = self.soldiers.ultra.take() {
            self.static_gpu_bytes -= u.bytes;
            if let Some(m) = &mut self.soldiers.models {
                m.ultra_group = None;
            }
        }
        if self.quality.tier == Tier::Ultra {
            self.refresh_soldier_ultra();
        }
    }

    /// Make or drop the Ultra soldier detail to match the tier and the
    /// models (made on Ultra, kept on High once made).
    fn refresh_soldier_ultra(&mut self) {
        let kept = self.quality.may_reach(Tier::Ultra) && self.soldiers.ultra.is_some();
        let want = (self.quality.tier == Tier::Ultra || kept)
            && self.options.ultra_detail
            && self.detail_pack.is_some()
            && self.soldiers.models.is_some();
        if !want {
            if let Some(u) = self.soldiers.ultra.take() {
                self.static_gpu_bytes -= u.bytes;
            }
            if let Some(m) = &mut self.soldiers.models {
                m.ultra_group = None;
            }
            return;
        }
        if self.soldier_ultra_failed {
            return;
        }
        let Some(pack) = self.detail_pack else { return };
        if self.soldiers.ultra.is_none() {
            let mut up = upload::Uploader::new(&self.device, &self.queue);
            match soldiers_ultra::UltraSoldiers::new(
                &mut up,
                &pack,
                &self.soldiers.textured_layout,
                &self.soldiers.models_layout,
                self.hdr_target,
            ) {
                Ok(u) => {
                    self.static_gpu_bytes += u.bytes;
                    self.soldiers.ultra = Some(u);
                }
                Err(e) => {
                    drop(up);
                    logln!("grubcraft: Ultra detail off: {e}");
                    self.soldier_ultra_failed = true;
                    return;
                }
            }
        }
        self.soldiers.make_ultra_group(&self.device);
    }

    /// The Ultra ground textures (`assets/terrain-ultra.pak`) and the Ultra rock
    /// and bark kits (`assets/scenery-ultra.pak`), embedded by the game, as one
    /// pair that is used together. Nothing is uploaded until the tier is Ultra.
    /// `factions`, the ground of each faction's land, goes behind them in the
    /// realistic look. That look uploads all three here and keeps them, so
    /// `factions` is not held after this returns.
    pub fn set_ground_pack(
        &mut self,
        pack: Option<(
            gc_assets::ground::Ground<'static>,
            gc_assets::ground::Ground<'static>,
        )>,
        factions: Option<&gc_assets::ground::Ground<'_>>,
    ) {
        self.ground_pack = pack;
        self.ultra_failed = false;
        // A new pack replaces the arrays that were made from the old one.
        if let Some(u) = self.ultra.take() {
            self.static_gpu_bytes -= u.bytes;
            self.rebind_world();
        }
        if self.wants_ultra_ground() {
            self.refresh_ultra(factions);
        }
        self.refresh_near();
    }

    /// Make the sun's maps again when the preset asks for another size.
    fn refresh_sun_maps(&mut self) {
        let old = self.shadow_texture.width();
        let side = SHADOW_SIZE >> self.quality.spend.shadow_halved;
        if !self.options.shadows || side == old {
            return;
        }
        [self.shadow_texture, self.shadow_still] = sun_maps(&self.device, side);
        self.shadow_map = self.shadow_texture.create_view(&Default::default());
        self.shadow_still_view = self.shadow_still.create_view(&Default::default());
        self.static_gpu_bytes += 2 * shadows::map_bytes(side);
        self.static_gpu_bytes -= 2 * shadows::map_bytes(old);
        // The kept map is empty.
        self.land_changes += 1;
        self.rebind_world();
    }

    /// Make or drop Ultra's near shadow map (the far map's size, 8 MB) to
    /// match the Ultra ground, whose shader text reads it, and bind it.
    fn refresh_near(&mut self) {
        let want = self.ultra.is_some()
            && self.quality.tier == Tier::Ultra
            && self.options.shadows
            && self.options.ultra_shadows;
        if want == self.near_shadow.is_some() {
            return;
        }
        if want {
            let texture = depth_map(
                &self.device,
                "near sun shadow map",
                SHADOW_SIZE,
                wgpu::TextureUsages::TEXTURE_BINDING,
            );
            let view = texture.create_view(&Default::default());
            let bytes = shadows::map_bytes(SHADOW_SIZE);
            self.near_shadow = Some(NearMap {
                _texture: texture,
                view,
                bytes,
            });
        } else {
            self.near_shadow = None;
            self.near_drawn = false;
        }
        self.rebind_world();
    }

    /// Whether the ground is the Ultra roster: on Ultra, and at every tier of
    /// the realistic look, which has no other.
    fn wants_ultra_ground(&self) -> bool {
        self.quality.tier == Tier::Ultra || real::on()
    }

    /// The pipeline layouts the Ultra ground is drawn with.
    fn ground_layouts(&self) -> ground_ultra::Layouts {
        let (keep, kept) = (self.kept_ground.as_ref())
            .map(|k| k.pipeline_layouts(&self.device, &self.bind_group_layout))
            .unzip();
        ground_ultra::Layouts {
            world: self.world_layout.clone(),
            keep,
            kept,
            once: self.ground_once.as_ref().map(|o| o.shade_layout.clone()),
        }
    }

    /// `tier` may be drawn at soon (the frame-time governor's next step down):
    /// make what it needs beside the game, so going there is no hitch. Cheap
    /// once that has begun.
    pub fn make_ready_for(&mut self, tier: Tier) {
        // (The painted look drops the Ultra ground on any other tier.)
        if !real::on() || self.ultra.as_ref().is_none_or(|u| u.ready_for(tier)) {
            return;
        }
        let layouts = self.ground_layouts();
        if let Some(u) = &mut self.ultra {
            u.make_ready(&self.device, layouts, self.hdr_target, tier);
        }
    }

    /// Make or drop the Ultra ground to match the tier, with that tier's
    /// pipelines, and bind the arrays that are in use to the map's world bind
    /// groups. `factions` is for the arrays' making.
    fn refresh_ultra(&mut self, factions: Option<&gc_assets::ground::Ground<'_>>) {
        let want = self.wants_ultra_ground() && self.ground_pack.is_some();
        if !want {
            if let Some(u) = self.ultra.take() {
                self.static_gpu_bytes -= u.bytes;
                self.rebind_world();
            }
            return;
        }
        let tier = self.quality.tier;
        let made = (self.ultra.as_ref()).is_some_and(|u| u.draws_at() == tier);
        if made || self.ultra_failed {
            return;
        }
        let Some((pack, extra)) = self.ground_pack else {
            return;
        };
        let layouts = self.ground_layouts();
        if let Some(u) = &mut self.ultra {
            if let Err(e) = u.draw_at(&self.device, &layouts, self.hdr_target, tier) {
                logln!("grubcraft: Ultra ground off: {e}");
                self.static_gpu_bytes -= u.bytes;
                self.ultra = None;
                self.ultra_failed = true;
                self.rebind_world();
            }
            return;
        }
        let mut up = upload::Uploader::new(&self.device, &self.queue);
        match ground_ultra::UltraGround::new(
            &mut up,
            (&pack, &extra, factions),
            &layouts,
            self.hdr_target,
            tier,
            self.options.halve_maps,
        ) {
            Ok(u) => {
                drop(up);
                self.static_gpu_bytes += u.bytes;
                self.ultra = Some(u);
                self.rebind_world();
            }
            Err(e) => {
                drop(up);
                logln!("grubcraft: Ultra ground off: {e}");
                self.ultra_failed = true;
            }
        }
    }

    /// Make the map's world bind groups again, for ground arrays that changed.
    fn rebind_world(&mut self) {
        let Some(t) = &self.terrain else { return };
        let near_map = self
            .near_shadow
            .as_ref()
            .map_or(&self.no_shadow_map, |n| &n.view);
        let bind_group = self.world_bind_group(&t.views, &self.globals, &self.shadow_map, near_map);
        let shadow_bind_group = self.world_bind_group(
            &t.views,
            &self.shadow_globals,
            &self.no_shadow_map,
            &self.no_shadow_map,
        );
        let near_bind_group = self.world_bind_group(
            &t.views,
            &self.near_globals,
            &self.no_shadow_map,
            &self.no_shadow_map,
        );
        if let Some(t) = &mut self.terrain {
            t.near_bind_group = near_bind_group;
            t.bind_group = bind_group;
            t.shadow_bind_group = shadow_bind_group;
        }
    }

    /// The wind, in tiles a second along x and z, from the next frame on
    /// (the sky's, from the game).
    pub fn set_wind(&mut self, wind: [f32; 2]) {
        self.wind = wind;
    }

    /// The banks of Gut Fog, from the next frame on: each one's middle, its
    /// reach and the height of the ground there, in tiles. The realistic look
    /// draws them as fog on High and Ultra.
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

    /// Switch High and Ultra's film curve and grade table on or off (the
    /// A/B of the tuning panel, F10), from the next frame on.
    pub fn set_filmic(&mut self, on: bool) {
        self.filmic_tuned = on;
    }

    /// The display's peak white as a multiple of an ordinary screen's, from
    /// the next frame on: 1 for SDR. A bright (HDR) display raises it, and the
    /// ceiling on a world colour and the grade's peak follow.
    pub fn set_peak_white(&mut self, peak: f32) {
        self.peak_white = peak.clamp(1.0, 8.0);
    }

    /// What the weather puts in the air, from the next frame on: the mist
    /// on the water, the rain and the snow falling, and the dust of the
    /// waste (the game's, from the atmosphere). Read by the High and Ultra
    /// looks only.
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
    /// fire and a ring from each blast (the first [`MAX_DISTORTIONS`] in
    /// front of the camera are used). High and Ultra only, and not under
    /// Clarity; an empty list costs nothing.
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

    /// The sun's view and projection, and the size of one shadow texel in
    /// tiles, for a camera seen through `view_proj`; none with shadows off.
    fn sun_view(&self, view_proj: Mat4, terrain: &TerrainGpu) -> Option<(Mat4, f32)> {
        self.options.shadows.then(|| {
            shadows::sun_view_proj(
                view_proj,
                self.look.sun_dir(),
                terrain.tiles as f32,
                terrain.max_height + RELIEF_MAX,
                self.shadow_range,
                self.shadow_texture.width(),
            )
        })
    }

    /// Ultra's near shadow map: its view and projection and its texel's size
    /// in tiles, for a camera looking along its view at what is `air.zoom`
    /// tiles away (see [`shadows::near_centre`]), standing the square on the
    /// ground there.
    fn near_view(
        &self,
        frame: &FrameParams,
        terrain: &TerrainGpu,
        sun: Vec3,
    ) -> Option<(Mat4, f32)> {
        let inv = frame.view_proj.inverse();
        let forward = inv.project_point3(Vec3::new(0.0, 0.0, 1.0))
            - inv.project_point3(Vec3::new(0.0, 0.0, 0.0));
        if !forward.is_finite() {
            return None;
        }
        let side = shadows::near_side(self.air.zoom);
        let centre = shadows::near_centre(
            frame.camera_pos,
            forward,
            self.air.zoom,
            side,
            self.air.ride,
        );
        let ground = terrain.ground_height(centre);
        Some(shadows::near_view_proj(
            centre,
            ground,
            side,
            sun,
            terrain.tiles as f32,
            terrain.max_height + RELIEF_MAX,
        ))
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
            + self.particles.rich_bytes()
            + self.terrain_gpu_bytes
            + self.cuts.bytes()
            + self.world_targets.bytes
            + (self.ground_once.as_ref()).map_or(0, ground_once::GroundOnce::bytes)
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

    /// Upload what the soldier models share, their bone animation texture and
    /// skeletons, and take their meshes and maps from `source` as they are
    /// wanted ([`Renderer::want_models`]). `detail` is the shared surface
    /// detail layered over their textures.
    pub fn set_models(
        &mut self,
        models: &gc_assets::model::Models<'_>,
        source: std::sync::Arc<dyn Families>,
        detail: Option<&gc_assets::detail::Detail<'_>>,
    ) -> Result<(), String> {
        let limit = self.device.limits().max_texture_dimension_2d;
        if models.bone_rows() > limit {
            return Err(format!(
                "{} bone animation rows, more than this GPU's {limit}",
                models.bone_rows()
            ));
        }
        self.soldiers.models = Some(soldiers::upload(
            &self.device,
            &self.queue,
            &self.soldiers,
            models,
            source,
            detail,
            self.options.halve_maps,
        )?);
        // The kept shadow map may hold shadows of the old ones.
        self.land_changes += 1;
        // New models: the Ultra group is made for them from what is there.
        if self.soldiers.ultra.is_some() {
            self.soldiers.make_ultra_group(&self.device);
        } else if self.quality.tier == Tier::Ultra {
            self.refresh_soldier_ultra();
        }
        Ok(())
    }

    /// Read the art of `models` (their numbers) ahead of when they are drawn:
    /// a frame that draws a model whose art is not here waits for it.
    pub fn want_models(&mut self, models: impl Iterator<Item = usize>) {
        if let Some(m) = &mut self.soldiers.models {
            m.want(models);
        }
    }

    /// Let go of the art of every model but `models`, and those that come
    /// with them.
    pub fn hold_models(&mut self, models: impl Iterator<Item = usize>) {
        if let Some(m) = &mut self.soldiers.models {
            m.hold_only(models);
        }
    }

    /// How many families of models are held of how many, and how many a frame
    /// has had to wait for.
    pub fn model_families(&self) -> (usize, usize, u32) {
        (self.soldiers.models.as_ref()).map_or((0, 0, 0), |m| {
            let (held, all) = m.families();
            (held, all, m.late)
        })
    }

    /// Bytes of models' art the last frame copied to the GPU.
    pub fn model_bytes_copied(&self) -> u64 {
        self.soldiers.models.as_ref().map_or(0, |m| m.copied)
    }

    /// Upload the scenery models (trees, bushes, grass, rocks) once.
    pub fn set_scenery(&mut self, scenery: &gc_assets::scenery::Scenery<'_>) -> Result<(), String> {
        self.scenery.upload(&self.device, &self.queue, scenery)
    }

    /// Whether the realistic look is on (real.rs).
    pub fn realistic() -> bool {
        real::on()
    }

    /// Upload the realistic look's own scenery (plants.rs), after
    /// [`Renderer::set_scenery`]: a batch's model past the scenery pack's is
    /// one of these. The `n`th one's top moves `sways[n]` tiles in a gust.
    pub fn set_plants(
        &mut self,
        models: &gc_assets::model::Models<'_>,
        sways: &[f32],
    ) -> Result<(), String> {
        let plants = plants::Plants::new(
            &self.device,
            &self.queue,
            &self.bind_group_layout,
            self.hdr_target,
            models,
            sways,
            self.options.halve_maps,
        )?;
        self.scenery.set_plants(plants);
        Ok(())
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
                &self.world_targets.depth_read,
                (self.config.width, self.config.height),
            );
            self.post
                .gather_from(&self.device, &mut self.post_targets, t.images());
        }
        if let Some(k) = &mut self.kept_ground {
            k.resize(&self.device, size);
        }
        if let Some(o) = &mut self.ground_once {
            o.resize(&self.device, size);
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

    /// Draw this ground from now on. What there was to work out about it is
    /// done ([`BakedTerrain::new`], off this thread on a loading screen):
    /// this only uploads it.
    pub fn set_terrain(&mut self, mut t: BakedTerrain) {
        let tiles = t.tiles;
        self.water_ground = t.water.take();
        self.water_said = Default::default();
        self.cuts = ground_cut::Cuts::default();
        if let (Some(w), Some(ground)) = (&mut self.water, &self.water_ground) {
            w.set_map(&self.device, &self.queue, ground);
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("heightmap"),
            size: wgpu::Extent3d {
                width: t.size,
                height: t.size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(&t.heights),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(t.size * 2),
                rows_per_image: Some(t.size),
            },
            wgpu::Extent3d {
                width: t.size,
                height: t.size,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.land_changes += 1;
        self.maps += 1;
        // A new map is a new match: nothing of the last one's stays kept.
        if let Some(models) = &mut self.soldiers.models {
            models.forget_still();
        }
        // The ground's slope at each height sample, for its normal (see
        // `ground_slopes`).
        let slope_map = self.tile_map("ground slope", wgpu::TextureFormat::Rg16Float, t.size);
        Self::write_tile_map(
            &self.queue,
            &slope_map,
            t.size,
            4,
            bytemuck::cast_slice(&t.slopes),
        );
        let slope_view = slope_map.create_view(&wgpu::TextureViewDescriptor::default());
        let tint_extent = wgpu::Extent3d {
            width: t.tint.side,
            height: t.tint.side,
            depth_or_array_layers: 1,
        };
        let tint_texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ground tint"),
            size: tint_extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tint_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(&t.tint.texels),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(t.tint.side * 4),
                rows_per_image: Some(t.tint.side),
            },
            tint_extent,
        );
        let tint_view = tint_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mask = |label, m: &baked::Square<u8>| {
            rock::upload_mask(&self.device, &self.queue, label, m.side, &m.texels)
        };
        let cliff_view = mask("cliff mask", &t.cliff);
        let occlusion_view = mask("ground occlusion", &t.occlusion);
        // All clear until `set_fog` says otherwise.
        let fog_map = self.tile_map("fog of war", wgpu::TextureFormat::Rg8Unorm, tiles);
        let calm = calm::Calm::new(tiles, &t.look.texels);
        Self::write_tile_map(
            &self.queue,
            &fog_map,
            tiles,
            2,
            bytemuck::cast_slice(&calm.texels),
        );
        let fog_view = fog_map.create_view(&wgpu::TextureViewDescriptor::default());
        // Bare ground (all zero, as a new texture is) until `set_land`.
        let land_map = self.tile_map("faction land", wgpu::TextureFormat::Rgba8Unorm, tiles);
        let land_view = land_map.create_view(&wgpu::TextureViewDescriptor::default());
        let scar_map = self.tile_map("ground scars", wgpu::TextureFormat::Rgba8Unorm, tiles);
        let scar_view = scar_map.create_view(&wgpu::TextureViewDescriptor::default());
        // Each tile's water at its own level, the rivers not raised until
        // `set_river_water`.
        let river_map = self.tile_map("river water", wgpu::TextureFormat::Rg16Float, tiles);
        if !t.river.is_empty() {
            Self::write_tile_map(&self.queue, &river_map, tiles, 4, &t.river);
        }
        let river_view = river_map.create_view(&wgpu::TextureViewDescriptor::default());
        let water_data = self.tile_map("water data", wgpu::TextureFormat::Rgba8Unorm, tiles);
        Self::write_tile_map(
            &self.queue,
            &water_data,
            tiles,
            4,
            bytemuck::cast_slice(&t.water_data),
        );
        let water_data_view = water_data.create_view(&wgpu::TextureViewDescriptor::default());
        let ecology_map = self.tile_map("ground ecology", wgpu::TextureFormat::Rgba8Unorm, tiles);
        Self::write_tile_map(
            &self.queue,
            &ecology_map,
            tiles,
            4,
            bytemuck::cast_slice(&t.ecology),
        );
        let ecology_view = ecology_map.create_view(&wgpu::TextureViewDescriptor::default());
        // The contact field is the renderer's, not the map's, but its
        // contents are the old map's.
        self.contact.invalidate();
        if let Some(marks) = &mut self.trample {
            marks.reset();
        }
        let look_map = self.tile_map("ground look", wgpu::TextureFormat::Rgba8Unorm, t.look.side);
        Self::write_tile_map(
            &self.queue,
            &look_map,
            t.look.side,
            4,
            bytemuck::cast_slice(&t.look.texels),
        );
        let look_view = look_map.create_view(&wgpu::TextureViewDescriptor::default());
        let views = WorldViews {
            heightmap: view,
            fog: fog_view,
            tint: tint_view,
            cliff: cliff_view,
            occlusion: occlusion_view,
            land: land_view,
            scar: scar_view,
            look: look_view,
            river: river_view,
            slope: slope_view,
            water_data: water_data_view,
            ecology: ecology_view,
            contact: self.contact.view.clone(),
            trample: self.trample_view(),
        };
        let shadow_bind_group = self.world_bind_group(
            &views,
            &self.shadow_globals,
            &self.no_shadow_map,
            &self.no_shadow_map,
        );
        let near_bind_group = self.world_bind_group(
            &views,
            &self.near_globals,
            &self.no_shadow_map,
            &self.no_shadow_map,
        );
        let near_map = self
            .near_shadow
            .as_ref()
            .map_or(&self.no_shadow_map, |n| &n.view);
        let bind_group = self.world_bind_group(&views, &self.globals, &self.shadow_map, near_map);

        let chunks_per_side = tiles.div_ceil(CHUNK_TILES);
        // With the land past the edge.
        let chunks_across = chunks_per_side + 2 * beyond::chunks(chunks_per_side);
        let chunk_count = chunks_across * chunks_across;
        self.static_gpu_bytes -= self.chunk_instances.size();
        // The camera's visible chunks, then the sun's, then the near map's.
        self.chunk_instances = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("chunk instances"),
            size: u64::from(chunk_count) * 3 * CHUNK_INSTANCE_BYTES,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.static_gpu_bytes += self.chunk_instances.size();
        self.chunk_instance_capacity = chunk_count;
        self.visible_chunks = ChunkList::with_capacity(chunk_count as usize);
        self.sun_chunks = ChunkList::with_capacity(chunk_count as usize);
        self.near_chunks = ChunkList::with_capacity(chunk_count as usize);
        self.chunk_levels = vec![0; chunk_count as usize];
        self.terrain_gpu_bytes = t.heights.len() as u64 * (2 + 4)
            + (t.tint.texels.len() + t.look.texels.len()) as u64 * 4
            + u64::from(tiles * tiles) * (1 + 4 + 4 + 4 + 4)
            + (t.cliff.texels.len() + t.occlusion.texels.len()) as u64;
        self.terrain = Some(TerrainGpu {
            bind_group,
            shadow_bind_group,
            near_bind_group,
            reaches: reaches(
                t.heights.as_ref(),
                t.size as usize,
                t.samples_per_tile as usize,
            ),
            heights: t.heights,
            ecology_map,
            ecology: t.ecology,
            heights_side: t.size,
            chunk_floors: t.chunk_floors,
            views,
            tiles,
            chunks_per_side,
            max_height: t.max_height,
            samples_per_tile: t.samples_per_tile,
            water_level: t.water_level,
            map_water_level: t.water_level,
            fog_map,
            calm,
            fogged: false,
            land_map,
            landed: false,
            scar_map,
            scarred: false,
            river_map,
            water_base_top: t.water_base.iter().copied().fold(0.0, f32::max),
            water_base: t.water_base,
            rivered: false,
        });
    }

    /// Whether the contact field (the shadow the trees, rocks and buildings
    /// leave in the ambient light) wants the occluders of a new square, and
    /// where its corner would be: the camera has moved out of the old one,
    /// the scenery's `version` has changed, or it holds nothing yet. Always
    /// `None` in the standard tier, which does not read it. The answer is
    /// followed by [`Renderer::set_contacts`].
    pub fn contacts_wanted(&mut self, focus: [f32; 2], version: u64) -> Option<[f32; 2]> {
        if self.quality.tier == Tier::Standard || self.terrain.is_none() {
            return None;
        }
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
    /// the marks' window to follow `focus`. Does nothing below High, or
    /// before `set_terrain`. Call it every frame the camera moves, with an
    /// empty list if nothing marked the ground.
    pub fn stamp_ground(&mut self, focus: [f32; 2], stamps: &[Stamp]) {
        if self.quality.tier == Tier::Standard || self.terrain.is_none() {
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

    /// Make, grow or drop the ground marks map for the tier: 8 texels a tile
    /// on High, 16 on Ultra, none on Standard. It never shrinks while High
    /// or Ultra (the governor steps between them; the map stays, at 16 MB
    /// after Ultra). A new map starts empty; what the old held goes to the
    /// scars.
    fn refresh_trample(&mut self) {
        let may_grow = self.quality.may_reach(Tier::Ultra);
        let want = match self.quality.tier {
            Tier::Standard => 0,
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

    /// The world bind group of the map held in `v`, drawing as `globals` say
    /// with `shadow_map` bound: its ground arrays and the sampler that reads
    /// them are the Ultra ground's while that is made, else the Standard ones.
    fn world_bind_group(
        &self,
        v: &WorldViews,
        globals: &wgpu::Buffer,
        shadow_map: &wgpu::TextureView,
        near_map: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        let (ground_color, ground_normal, ground_sampler) = match &self.ultra {
            Some(u) => (&u.color, &u.normal, &u.sampler),
            None => (&self.ground.color, &self.ground.normal, &self.rock_sampler),
        };
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("world"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&v.heightmap),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(shadow_map),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.shadow_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&v.fog),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&self.soft_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&v.tint),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(&self.rock.color),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::TextureView(&self.rock.normal),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: wgpu::BindingResource::Sampler(ground_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: wgpu::BindingResource::TextureView(&v.cliff),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: wgpu::BindingResource::TextureView(&v.occlusion),
                },
                wgpu::BindGroupEntry {
                    binding: 12,
                    resource: wgpu::BindingResource::TextureView(ground_color),
                },
                wgpu::BindGroupEntry {
                    binding: 13,
                    resource: wgpu::BindingResource::TextureView(ground_normal),
                },
                wgpu::BindGroupEntry {
                    binding: 14,
                    resource: wgpu::BindingResource::TextureView(&self.scenery_detail.color),
                },
                wgpu::BindGroupEntry {
                    binding: 15,
                    resource: wgpu::BindingResource::TextureView(&self.scenery_detail.normal),
                },
                wgpu::BindGroupEntry {
                    binding: 16,
                    resource: wgpu::BindingResource::TextureView(&v.land),
                },
                wgpu::BindGroupEntry {
                    binding: 17,
                    resource: wgpu::BindingResource::TextureView(&v.scar),
                },
                wgpu::BindGroupEntry {
                    binding: 18,
                    resource: wgpu::BindingResource::TextureView(&v.look),
                },
                wgpu::BindGroupEntry {
                    binding: 19,
                    resource: wgpu::BindingResource::TextureView(&v.river),
                },
                wgpu::BindGroupEntry {
                    binding: 20,
                    resource: wgpu::BindingResource::TextureView(&v.slope),
                },
                wgpu::BindGroupEntry {
                    binding: 21,
                    resource: wgpu::BindingResource::TextureView(&v.water_data),
                },
                wgpu::BindGroupEntry {
                    binding: 22,
                    resource: wgpu::BindingResource::TextureView(&v.ecology),
                },
                wgpu::BindGroupEntry {
                    binding: 23,
                    resource: wgpu::BindingResource::TextureView(&v.contact),
                },
                wgpu::BindGroupEntry {
                    binding: 24,
                    resource: wgpu::BindingResource::TextureView(&v.trample),
                },
                wgpu::BindGroupEntry {
                    binding: 25,
                    resource: wgpu::BindingResource::TextureView(near_map),
                },
                wgpu::BindGroupEntry {
                    binding: 26,
                    resource: self.near_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 27,
                    resource: wgpu::BindingResource::TextureView(&self.weather.dome),
                },
                wgpu::BindGroupEntry {
                    binding: 28,
                    resource: wgpu::BindingResource::TextureView(&self.weather.noise),
                },
            ],
        })
    }

    /// A texture with a texel for each map tile, to be filled by
    /// `write_tile_map`.
    fn tile_map(&self, label: &str, format: wgpu::TextureFormat, tiles: u32) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: tiles,
                height: tiles,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }

    /// Fill a `tile_map` of `bytes` a texel from `values`, row by row.
    fn write_tile_map(
        queue: &wgpu::Queue,
        texture: &wgpu::Texture,
        tiles: u32,
        bytes: u32,
        values: &[u8],
    ) {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            values,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(tiles * bytes),
                rows_per_image: Some(tiles),
            },
            wgpu::Extent3d {
                width: tiles,
                height: tiles,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Where the water stands, in tiles: the map's water line, raised by
    /// a flood (docs/32-changing-land.md, "Fords that flood"). Does
    /// nothing before `set_terrain`.
    pub fn set_water_level(&mut self, level: f32) {
        if let Some(terrain) = &mut self.terrain {
            terrain.water_level = level;
        }
    }

    /// Draw the ground as fog of war has it: one byte per map tile, row by
    /// row from the north-west corner, 255 for ground in view, down to 0 for
    /// ground never seen (about 140 is seen before but not now). The edges
    /// are blurred over about a tile. `None` is no fog at all, as after
    /// `set_terrain`; it costs nothing when the ground is already clear.
    /// Cheap enough to call several times a second. Does nothing before
    /// `set_terrain`, or when `values` is not `tiles × tiles` long.
    pub fn set_fog(&mut self, values: Option<&[u8]>) {
        let Some(terrain) = &mut self.terrain else {
            return;
        };
        let tiles = terrain.tiles;
        let n = (tiles * tiles) as usize;
        match values {
            Some(v) if v.len() == n => {}
            None if terrain.fogged => {}
            _ => return,
        }
        terrain.calm.set_fog(values);
        terrain.write_fog(&self.queue);
        terrain.fogged = values.is_some();
    }

    /// Draw the factions' lands over the ground: four bytes per map tile (red,
    /// green, blue, alpha), row by row from the north-west corner. Red is
    /// how much of the tile the land covers (0 bare, 255 fully), green is
    /// whose it is (one of the `LAND_*` kinds, in the low three bits) and what
    /// yard lies there (the next three), blue is its distance from the nearest
    /// source in quarter tiles (the pulses run along it), alpha is how much of
    /// the yard it is. Edges are blurred over about a tile. `None` is bare ground
    /// again, as after `set_terrain`; it costs nothing when the ground is
    /// already bare. Does nothing before `set_terrain`, or when `values` is
    /// not `tiles × tiles × 4` long.
    pub fn set_land(&mut self, values: Option<&[u8]>) {
        let Some(terrain) = &mut self.terrain else {
            return;
        };
        let tiles = terrain.tiles;
        let n = (tiles * tiles) as usize * 4;
        match values {
            Some(v) if v.len() == n => {
                Self::write_tile_map(&self.queue, &terrain.land_map, tiles, 4, v);
            }
            None if terrain.landed => {
                Self::write_tile_map(&self.queue, &terrain.land_map, tiles, 4, &vec![0; n]);
            }
            _ => return,
        }
        terrain.landed = values.is_some();
        if let Some(k) = &mut self.kept_ground {
            k.marks
                .sent(kept_ground::MarkMap::Lands, values, tiles, CHUNK_TILES);
        }
    }

    /// Mark the ground: four bytes per map tile (red, green, blue, alpha),
    /// row by row from the north-west corner. Red is how much of the tile is
    /// felled ground (turned earth where trees stood, 0 to 255), green how
    /// much is scorched, blue how worn it is by marching and fighting, alpha
    /// is spare. Marks blur over about a tile. `None` is unmarked ground, as
    /// after `set_terrain`; it costs nothing when the ground is already
    /// unmarked. Does nothing before `set_terrain`, or when `values` is not
    /// `tiles × tiles × 4` long.
    pub fn set_scars(&mut self, values: Option<&[u8]>) {
        let Some(terrain) = &mut self.terrain else {
            return;
        };
        let tiles = terrain.tiles;
        let n = (tiles * tiles) as usize * 4;
        match values {
            Some(v) if v.len() == n => {
                Self::write_tile_map(&self.queue, &terrain.scar_map, tiles, 4, v);
            }
            None if terrain.scarred => {
                Self::write_tile_map(&self.queue, &terrain.scar_map, tiles, 4, &vec![0; n]);
            }
            _ => return,
        }
        let marks: &[[u8; 4]] = values.map_or(&[], bytemuck::cast_slice);
        terrain.calm.set(calm::MARKS, marks);
        terrain.write_fog(&self.queue);
        terrain.scarred = values.is_some();
        if let Some(k) = &mut self.kept_ground {
            k.marks
                .sent(kept_ground::MarkMap::Scars, values, tiles, CHUNK_TILES);
        }
    }

    /// Raise the rivers' water over its level: one byte per map tile, row
    /// by row from the north-west corner, the rise in half height units (a
    /// tile is 256), so 255 is about two tiles. It is eased between tiles.
    /// `None` is every river at its level again, as after `set_terrain`; it
    /// costs nothing when they already are. Does nothing before
    /// `set_terrain`, or when `values` is not `tiles × tiles` long.
    pub fn set_river_water(&mut self, values: Option<&[u8]>) {
        let Some(terrain) = &mut self.terrain else {
            return;
        };
        self.water_said.rise = values.map(<[u8]>::to_vec);
        if let Some(w) = &mut self.water
            && (values.is_some() || terrain.rivered)
        {
            w.set_rise(values);
        }
        let tiles = terrain.tiles;
        let n = (tiles * tiles) as usize;
        let base = |i: usize| terrain.water_base.get(i).copied().unwrap_or(0.0);
        let texels = match values {
            Some(v) if v.len() == n => river_texels(n, base, |i| f32::from(v[i]) / 128.0),
            None if terrain.rivered => river_texels(n, base, |_| 0.0),
            _ => return,
        };
        Self::write_tile_map(&self.queue, &terrain.river_map, tiles, 4, &texels);
        terrain.rivered = values.is_some();
        // Scenery in a river stands on its water.
        self.land_changes += 1;
    }

    /// A frame left undrawn still hands the GPU the uploads queued since the
    /// last one (particles, instances, lights, the fog and land maps): wgpu
    /// keeps each in its own staging buffer until a submit. A Mac skips
    /// every frame while the window is hidden (covered, minimised or in
    /// another Space), and the game asks for frames as fast as it can, so
    /// without this the uploads piled up by hundreds of MB a second (7 to
    /// 9 GB seen in November 2026).
    fn skip(&self) -> FrameOutcome {
        self.queue.submit([]);
        FrameOutcome::Skipped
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
                t.reset();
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

    /// Draw a frame: the terrain, `soldiers` drawn by `batches` (each names
    /// a model and a run of `soldiers`), and `boxes`.
    pub fn render(
        &mut self,
        frame: &FrameParams,
        boxes: &[BoxInstance],
        soldiers: &[SoldierInstance],
        batches: &[SoldierBatch],
    ) -> FrameOutcome {
        // The effects clock runs with the frame clock; a long stall (a
        // dragged window, a breakpoint) does not age particles by more than
        // a few frames. Particles are written even when the frame is skipped,
        // so a backlog does not arrive all at once.
        let dt = self
            .last_frame_time
            .map_or(0.0, |t| (frame.time_seconds - t).clamp(0.0, 0.25));
        self.last_frame_time = Some(frame.time_seconds);
        self.fx_time += dt * self.fx_speed;
        self.particles
            .flush(&self.device, &self.queue, self.fx_time);
        self.particles
            .look(&self.queue, frame.view_proj, frame.camera_pos);

        let Some(terrain) = self.terrain.as_ref().filter(|_| !self.hidden) else {
            return self.skip();
        };
        let mut reconfigure = false;
        let asked = std::time::Instant::now();
        self.waited = std::time::Duration::ZERO;
        let surface_texture = match &mut self.surface {
            screen::Screen::Image(t) => screen::Drawn::Image(t.clone()),
            screen::Screen::Window(surface) => match surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(t) => screen::Drawn::Window(t),
                wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                    // Draw this one, reconfigure for the next. A scaled-down
                    // surface is "suboptimal" on some platforms by design.
                    reconfigure = self.options.render_scale >= 1.0;
                    screen::Drawn::Window(t)
                }
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    surface.configure(&self.device, &self.config);
                    return self.skip();
                }
                wgpu::CurrentSurfaceTexture::Timeout
                | wgpu::CurrentSurfaceTexture::Occluded
                | wgpu::CurrentSurfaceTexture::Validation => return self.skip(),
            },
        };
        self.waited = asked.elapsed();

        let look = self.look;
        let sun = look.sun_dir();
        let fog_color = look.hdr(look.fog);
        let haze = look.hdr(look.haze);
        let shadows = self.options.shadows;
        let (sun_view_proj, texel) = self
            .sun_view(frame.view_proj, terrain)
            .unwrap_or((Mat4::IDENTITY, 0.0));
        // Ultra's shadows: which of the three looks are on (the governor
        // sheds shafts, then the near map, then the hardening edges), and the
        // near map's fit.
        let looks = self
            .quality
            .shadow_looks(self.ultra.is_some() && self.options.ultra_shadows && shadows);
        let night = sun.y < NEAR_SUN_LOW;
        let near_fit = (looks.near
            && !night
            && self.near_shadow.is_some()
            && self.air.zoom <= shadows::NEAR_REACH)
            .then(|| self.near_view(frame, terrain, sun))
            .flatten();
        self.near_drawn = near_fit.is_some();
        let mut near_uniform = NearShadow {
            view_proj: near_fit.map_or(Mat4::IDENTITY, |n| n.0).to_cols_array_2d(),
            near: [
                near_fit.map_or(0.0, |n| n.1 * 1.5),
                f32::from(u8::from(near_fit.is_some())),
                near_fit.map_or(0.0, |n| n.1),
                shadows::depth_range(sun, terrain.tiles as f32, terrain.max_height + RELIEF_MAX),
            ],
            soft: [
                // (Clarity keeps the old fixed softness.)
                f32::from(u8::from(looks.contact_hardening)),
                look.sun_size.clamp(0.0, 0.5),
                texel,
                // A dev mark (`GC_SHADOW_NEAR_MARK=1`): the near map's square
                // drawn 20% darker, to see its edge and blend band.
                f32::from(u8::from(self.near_mark)),
            ],
            shaft: [
                // (A ride keeps its screen-space shafts instead: the marched
                // ones look away from the sun with the near map's shadows
                // on the trunks beside the eye, and take the glow.)
                if looks.shafts && !night && !self.air.ride {
                    SHAFT_SCATTER * look.shafts.clamp(0.0, 2.0)
                } else {
                    0.0
                },
                SHAFT_REACH,
                0.0,
                0.0,
            ],
        };
        let (drawn_view, noise) = {
            let size = self.world_size();
            match &mut self.temporal {
                Some(t) => {
                    let map = self.maps;
                    let begun = t.begin(&self.queue, frame.view_proj, frame.camera_pos, map, size);
                    self.post_targets.now = t.now();
                    begun
                }
                None => (frame.view_proj, 0.0),
            }
        };
        near_uniform.shaft[2] = noise;
        if let Some(o) = &self.ground_once {
            o.look(&self.queue, drawn_view);
        }
        let lit = &self.lights[..self.lights.len().min(self.light_cap())];
        let (lights_base, lights_extra) = lights::pack(lit);
        let (light_area, light_cells) = lights::cells(lit);
        self.trample_gate = self.quality.trample_gate();
        let mut globals = Globals {
            view_proj: drawn_view.to_cols_array_2d(),
            camera_pos: frame.camera_pos.extend(self.air.rain).to_array(),
            sun_dir: sun.extend(look.moonlit()).to_array(),
            map: [
                terrain.samples_per_tile as f32,
                terrain.max_height,
                CHUNK_TILES as f32,
                CHUNK_QUADS as f32,
            ],
            fog: [fog_color[0], fog_color[1], fog_color[2], look.fog_density],
            misc: [
                terrain.water_level,
                frame.time_seconds,
                self.fx_time,
                look.wet.clamp(0.0, 1.0),
            ],
            sun_view_proj: sun_view_proj.to_cols_array_2d(),
            shadow: [
                texel * 1.5,
                if shadows { 1.0 } else { 0.0 },
                shadows::SHADOW_FADE,
                // Textures are read as finely as the gathered picture shows
                // them, not as the smaller one drawn would.
                if self.temporal.is_some() {
                    self.world_size().1 as f32 / self.config.height.max(1) as f32
                } else {
                    1.0
                },
            ],
            inv_view_proj: drawn_view.inverse().to_cols_array_2d(),
            sun_color: rgba(look.sun_color, look.foliage_glow),
            sky_ambient: rgba(look.sky_ambient, look.rim),
            ground_ambient: rgba(look.ground_ambient, look.cloud_shadows),
            haze: rgba(haze, look.dry.clamp(0.0, 1.0)),
            // How the air thins with height, the ground occlusion, and how
            // thick the air is at the camera (it only changes per frame).
            air: [
                look.fog_falloff,
                look.ground_occlusion,
                (-look.fog_falloff * frame.camera_pos.y).exp(),
                look.autumn.clamp(0.0, 1.0),
            ],
            sky_top: rgba(look.hdr(look.sky_top), look.ice.clamp(0.0, 1.0)),
            sky_horizon: rgba(look.hdr(look.sky_horizon), look.flash),
            light_meta: [
                // Standard's text reads only the first BASE_LIGHTS.
                self.lights.len().min(self.light_cap()).min(BASE_LIGHTS) as f32,
                look.snow.clamp(0.0, 1.0),
                look.stars.clamp(0.0, 1.0),
                look.cloud.clamp(0.0, 1.0),
            ],
            lights: lights_base,
            quality: {
                // z, w: where the contact field's square is (it is made for the
                // Standard tier too, but read only above it).
                let mut lanes = self.quality.lanes();
                // With no square yet the field is far off the map, so nothing is read.
                let [cx, cz] = self.contact.origin.unwrap_or([-1.0e6; 2]);
                lanes[2] = cx;
                lanes[3] = cz;
                lanes
            },
            wind: [
                self.wind[0],
                self.wind[1],
                (self.wind[0] * self.wind[0] + self.wind[1] * self.wind[1]).sqrt(),
                self.contact_reach,
            ],
            // x: how far a flood or the melt has raised the water over the
            // map's line (zero in a dry summer), for the water's silt.
            // y: the highest the water stands anywhere: the line, the
            // tiles' own levels over it and the rivers' greatest rise.
            ext: [
                (terrain.water_level - terrain.map_water_level).max(0.0),
                terrain.water_level
                    + terrain.water_base_top
                    + if terrain.rivered { MAX_RIVER_RISE } else { 0.0 },
                // z: 1 for Ultra's relief from the textures' heights, 0 for
                // the dev switch's off (`RendererOptions::ultra_relief`).
                // The governor's second step switches it off too.
                f32::from(u8::from(
                    self.options.ultra_relief && self.quality.shed_lane() < 1.5,
                )),
                // w: the world image's height over 720 lines, which the
                // relief's zone measures a pixel's footprint by.
                self.world_size().1 as f32 / 720.0,
            ],
            // z: the mist, none under Clarity (a bank hides what stands in it).
            fx: [
                self.quality.shed_lane(),
                // y: the ceiling on a world colour before the multisamples are
                // averaged (High and Ultra; none below).
                if self.quality.tier == Tier::Standard {
                    0.0
                } else {
                    WORLD_CEILING * self.peak_white
                },
                if self.quality.clarity {
                    0.0
                } else {
                    self.air.mist
                },
                // w: how many lights there are in all, for the text that has
                // room for Ultra's forty.
                self.lights.len().min(self.light_cap()) as f32,
            ],
            lights_extra,
            marks: {
                let [ox, oz] = self
                    .trample
                    .as_ref()
                    .and_then(|t| t.origin)
                    .map_or([-1.0e6; 2], |o| [o[0] as f32, o[1] as f32]);
                [
                    ox,
                    oz,
                    self.trample_gate,
                    f32::from(u8::from(self.full_blood)),
                ]
            },
            light_area,
            light_cells,
            gut: if self.quality.clarity {
                [[0.0; 4]; GUT_BANKS]
            } else {
                self.gut_fog
            },
        };
        // Ultra's marched shafts (in the world pass) take the place of the
        // strategy camera's screen-space ones (the composite's); a ride has
        // no marched ones, so it keeps its own.
        let cinema = Cinema {
            shafts: if near_uniform.shaft[0] > 0.0 {
                0.0
            } else {
                self.cinema.shafts
            },
            // Gathering softens a little; this gives it back.
            sharpen: if self.temporal.is_some() {
                self.cinema.sharpen.max(temporal::SHARPEN)
            } else {
                self.cinema.sharpen
            },
            ..self.cinema
        };
        self.post.write_grade(
            &self.queue,
            &look,
            frame.time_seconds,
            &cinema,
            // (Gathered frames are the screen's size.)
            if self.temporal.is_some() {
                1.0
            } else {
                self.world_scale * self.world_share
            },
            &self.quality,
            self.options.filmic && self.filmic_tuned,
            self.world_size().1,
            self.peak_white,
            &self.air,
            // How the wind runs across the screen: its part along the camera's
            // right (the view's first row, on the ground plane).
            {
                let right = glam::Vec2::new(frame.view_proj.x_axis.x, frame.view_proj.z_axis.x)
                    .normalize_or_zero();
                right.dot(glam::Vec2::from(self.wind)) * 0.12
            },
            &post::project_distortions(
                if self.options.haze {
                    &self.distortions
                } else {
                    &[]
                },
                frame.view_proj,
                self.world_size().0 as f32 / self.world_size().1.max(1) as f32,
            ),
        );
        // With nothing to draw the frame is a bare clear: no uploads and no
        // depth buffer, to measure the floor cost of presenting.
        let bare = !self.options.draw_terrain && !self.options.draw_blocks;
        if !bare {
            self.queue
                .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
            if shadows {
                // The shadow pass draws the world from the sun.
                globals.view_proj = globals.sun_view_proj;
                self.queue
                    .write_buffer(&self.shadow_globals, 0, bytemuck::bytes_of(&globals));
                self.queue
                    .write_buffer(&self.near_uniform, 0, bytemuck::bytes_of(&near_uniform));
                if let Some((near_view_proj, _)) = near_fit {
                    globals.view_proj = near_view_proj.to_cols_array_2d();
                    self.queue
                        .write_buffer(&self.near_globals, 0, bytemuck::bytes_of(&globals));
                }
            }
        }

        // Pick each chunk's level of detail from its distance to the eye,
        // then frustum-cull on the CPU and upload only the visible chunks:
        // those the camera sees, then those the sun sees.
        let planes = frustum_planes(frame.view_proj);
        let sun_planes = frustum_planes(sun_view_proj);
        let near_planes = near_fit.map(|n| frustum_planes(n.0));
        if shadows && !bare && self.options.draw_blocks {
            let near = near_planes.map(unit_planes);
            let eye = frame.camera_pos;
            self.scenery.cast(
                &self.queue,
                &unit_planes(sun_planes),
                near.as_ref(),
                |at| terrain.ground_range(at.into()),
                terrain.max_height + RELIEF_MAX,
                (self.air.ride).then(|| glam::Vec2::new(eye.x, eye.z)),
            );
        }
        // The map's chunks, and those of the land past its edge round them.
        let margin = beyond::chunks(terrain.chunks_per_side);
        let n = terrain.chunks_per_side + 2 * margin;
        let size = CHUNK_TILES as f32;
        let place = |c: u32| c as i32 - margin as i32;
        for cz in 0..n {
            for cx in 0..n {
                self.chunk_levels[(cz * n + cx) as usize] = chunk_level(
                    frame.camera_pos,
                    [cx, cz].map(place),
                    terrain.max_height + RELIEF_MAX,
                ) as u8;
            }
        }
        // The camera's chunks fill the instance buffer's first half, the
        // sun's the second.
        self.visible_chunks.clear();
        self.sun_chunks.clear();
        self.near_chunks.clear();
        for cz in 0..n {
            for cx in 0..n {
                let min = Vec3::new(place(cx) as f32 * size, 0.0, place(cz) as f32 * size);
                let max = Vec3::new(min.x + size, terrain.max_height + RELIEF_MAX, min.z + size);
                let camera_sees = aabb_visible(&planes, min, max);
                let sun_sees = shadows && aabb_visible(&sun_planes, min, max);
                let near_sees = near_planes
                    .as_ref()
                    .is_some_and(|planes| aabb_visible(planes, min, max));
                if camera_sees || sun_sees || near_sees {
                    let level = self.chunk_levels[(cz * n + cx) as usize] as usize;
                    let [_, _, word] = chunk_instance(&self.chunk_levels, n, [cx, cz]);
                    // (One west or north of the map wraps round; the shader
                    // reads the number as signed.)
                    let chunk = [cx, cz].map(|c| place(c) as u32);
                    let instance = [chunk[0], chunk[1], word];
                    // Up close, ground with a ditch in it has a mesh of its own.
                    let (level, instance) = if level == 0 && self.cuts.has(chunk) {
                        let [x, z, word] = instance;
                        (TERRAIN_LEVELS, [x, z, word | ground_cut::FINE << 10])
                    } else {
                        (level, instance)
                    };
                    if camera_sees {
                        self.visible_chunks.levels[level].push(instance);
                    }
                    if sun_sees {
                        self.sun_chunks.levels[level].push(instance);
                    }
                    if near_sees {
                        self.near_chunks.levels[level].push(instance);
                    }
                }
            }
        }
        debug_assert!(self.visible_chunks.len() <= self.chunk_instance_capacity as usize);
        let sun_chunks_at = u64::from(self.chunk_instance_capacity) * CHUNK_INSTANCE_BYTES;
        let near_chunks_at = 2 * sun_chunks_at;
        for (chunks, mut at) in [
            (&self.visible_chunks, 0),
            (&self.sun_chunks, sun_chunks_at),
            (&self.near_chunks, near_chunks_at),
        ] {
            for instances in &chunks.levels {
                if !instances.is_empty() {
                    self.queue.write_buffer(
                        &self.chunk_instances,
                        at,
                        bytemuck::cast_slice(instances),
                    );
                    at += instances.len() as u64 * CHUNK_INSTANCE_BYTES;
                }
            }
        }
        if let Some(grass) = self.ultra.as_mut().and_then(|u| u.now.grass.as_mut()) {
            grass.look(
                &self.queue,
                frame.view_proj,
                frame.camera_pos,
                terrain.tiles as f32,
                (0.0, terrain.max_height),
                self.quality.spend.blades,
            );
        }
        if let Some(w) = &mut self.water {
            w.look(
                &self.queue,
                frame.view_proj,
                frame.camera_pos,
                terrain.water_level,
            );
        }
        if !self.options.draw_terrain {
            self.visible_chunks.clear();
            self.sun_chunks.clear();
            self.near_chunks.clear();
        }
        let mut dropped = 0;
        let boxes = if self.options.draw_blocks {
            dropped += boxes.len().saturating_sub(MAX_BOX_INSTANCES);
            &boxes[..boxes.len().min(MAX_BOX_INSTANCES)]
        } else {
            &[]
        };
        if !boxes.is_empty() {
            self.queue
                .write_buffer(&self.box_instances, 0, bytemuck::cast_slice(boxes));
        }
        let soldiers = match &self.soldiers.models {
            Some(_) if self.options.draw_blocks => {
                dropped += soldiers.len().saturating_sub(MAX_SOLDIER_INSTANCES);
                &soldiers[..soldiers.len().min(MAX_SOLDIER_INSTANCES)]
            }
            _ => &[],
        };
        // Which soldiers are drawn at which level of detail, and where the
        // skinning pass puts their vertices.
        dropped += self
            .soldiers
            .prepare(&self.device, &self.queue, soldiers, batches, !bare);
        let (mut soldiers_drawn, mut triangles, mut scenery_drawn) = (0, 0, 0);

        // The overlay draws in the composite pass, which a bare frame skips.
        let overlay_visible = !bare && self.overlay.count > 0;
        let ui_visible = !bare && self.ui.count > 0;
        // A UI that is not drawn hides nothing.
        // (A photograph shows the world under the interface too.)
        let photo = self.photo_wanted && !bare;
        let covered = if ui_visible && !photo {
            &self.covered[..]
        } else {
            &[]
        };
        let mut hidden = Vec::new();
        covered::hidden(covered, self.world_size(), &mut hidden);
        self.mask.set(&self.queue, &hidden, self.world_size());
        // The UI's quads are in screen pixels already, so it has no scale.
        for (globals, scale, visible) in [
            (&self.overlay.globals, self.overlay.scale, overlay_visible),
            (&self.ui.globals, 1.0, ui_visible),
        ] {
            if visible {
                let screen = [
                    self.config.width as f32,
                    self.config.height as f32,
                    scale,
                    0.0,
                ];
                self.queue
                    .write_buffer(globals, 0, bytemuck::bytes_of(&screen));
            }
        }

        // What the kept shadow map would hold: the sun's square, the ground
        // under it, the chunks it is drawn with and the still scenery on it.
        if self.sun_chunks != self.sun_chunks_before {
            self.chunk_changes += 1;
            self.sun_chunks_before.clone_from(&self.sun_chunks);
        }
        let still_key = StillKey {
            sun: sun_view_proj.to_cols_array().map(f32::to_bits),
            land: self.land_changes,
            water: terrain.water_level.to_bits(),
            chunks: self.chunk_changes,
            scenery: self.scenery.still_version(),
            figures: self.soldiers.still_casters,
        };
        let still = self.still.plan(still_key, shadows && !bare);
        let redraw_still = still == settle::Use::Keep;
        let use_still = still != settle::Use::None;

        // What the ground at each pixel was worked out from: while it holds,
        // the ground is stored once and read back after.
        let ground_use = match &mut self.kept_ground {
            Some(k) => {
                k.marks
                    .look(&self.visible_chunks.levels, terrain.chunks_per_side);
                let key = kept_ground::GroundKey {
                    view: frame.view_proj.to_cols_array().map(f32::to_bits),
                    camera: frame.camera_pos.to_array().map(f32::to_bits),
                    land: self.land_changes,
                    water: terrain.water_level.to_bits(),
                    // The tier, and the extras the governor has shed (they are in
                    // what is stored).
                    tier: self.quality.tier as u8 | (self.quality.shed_lane() as u8) << 4,
                    weather: [
                        kept_ground::weather_step(globals.haze[3], 256.0),
                        kept_ground::weather_step(globals.misc[3], 256.0),
                        kept_ground::weather_step(globals.light_meta[1], 1024.0),
                        kept_ground::weather_step(globals.air[3], 64.0),
                    ],
                };
                let drawn = !bare && self.options.draw_terrain && !self.visible_chunks.is_empty();
                k.plan(key, drawn)
            }
            None => settle::Use::None,
        };

        let view = surface_texture
            .texture()
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        // Taken out for the frame, so the passes below can write to it.
        let mut timer = if self.timing { self.timer.take() } else { None };
        if let Some(t) = &mut timer {
            t.begin();
        }
        // Only High's text reads the sky's pictures (`other` below is the
        // text the first pipelines were not made from).
        let other_text = self.other.is_some() && self.wants_other();
        if other_text == self.first_high {
            self.weather.rest();
        } else {
            self.weather.draw(
                &self.queue,
                &mut encoder,
                &look,
                frame.time_seconds,
                self.wind,
                timer.as_mut(),
            );
        }
        let mut draw_calls = 0;
        let draw_boxes = |pass: &mut wgpu::RenderPass<'_>, pipeline| {
            if boxes.is_empty() {
                return 0;
            }
            pass.set_pipeline(pipeline);
            pass.set_vertex_buffer(0, self.box_instances.slice(..));
            pass.draw(0..30, 0..boxes.len() as u32);
            1
        };
        // The pipelines of the world shader's other text, where the tier
        // wants them (looks.rs).
        let wants_other = self.wants_other();
        let other = self.other.as_ref().filter(|_| wants_other);
        // One instanced draw per level of detail that has chunks; each
        // level's chunks sit together in the instance buffer, finest first.
        // The camera's ground is drawn as `ground_use` says.
        let draw_terrain = |pass: &mut wgpu::RenderPass<'_>, which: TerrainPass| {
            let (pipeline, chunks, at) = if which == TerrainPass::Sun {
                (
                    &self.terrain_shadow_pipeline,
                    &self.sun_chunks,
                    sun_chunks_at,
                )
            } else if which == TerrainPass::Near {
                (
                    &self.terrain_shadow_pipeline,
                    &self.near_chunks,
                    near_chunks_at,
                )
            } else if let (TerrainPass::Under, Some(o)) = (which, &self.ground_once) {
                (&o.under, &self.visible_chunks, 0)
            } else if let Some((pipeline, images)) = self.kept_ground.as_ref().and_then(|k| {
                k.pass(
                    ground_use,
                    self.ultra
                        .as_ref()
                        .and_then(|u| u.now.kept.as_ref())
                        .or_else(|| other.and_then(|o| o.kept.as_ref())),
                )
            }) {
                pass.set_bind_group(1, images, &[]);
                (pipeline, &self.visible_chunks, 0)
            } else {
                let plain = self
                    .ultra
                    .as_ref()
                    .map_or(other.map_or(&self.terrain_pipeline, |o| &o.terrain), |u| {
                        &u.now.terrain
                    });
                (plain, &self.visible_chunks, 0)
            };
            if chunks.is_empty() {
                return 0;
            }
            pass.set_pipeline(pipeline);
            pass.set_index_buffer(self.chunk_indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.set_vertex_buffer(0, self.chunk_instances.slice(at..));
            let mut first = 0;
            let mut calls = 0;
            for (level, instances) in chunks.levels.iter().enumerate() {
                let count = instances.len() as u32;
                let cut = level == TERRAIN_LEVELS;
                let left_out = match which {
                    TerrainPass::Under => cut,
                    TerrainPass::Cuts => !cut,
                    _ => false,
                };
                if left_out {
                    first += count;
                    continue;
                }
                if cut {
                    calls += self.cuts.draw(pass, instances, first);
                } else if count > 0 {
                    pass.draw_indexed(level_indices(level), 0, first..first + count);
                    calls += 1;
                }
                first += count;
            }
            calls
        };
        // Pose the soldiers once for both passes below.
        if !bare {
            self.soldiers
                .skin(&mut encoder, &terrain.bind_group, timer.as_mut());
        }
        // The contact field, when the scenery or the camera's square changed.
        if !bare && self.quality.tier != Tier::Standard {
            self.contact.draw(&mut encoder, timer.as_mut());
            // The ground's marks: its stamps, its decay and the clears that
            // follow the camera, only on a frame that has any.
            if let Some(marks) = &mut self.trample {
                if self.trample_gate > 0.0 {
                    marks.draw(&mut encoder, &self.queue, dt, timer.as_mut());
                } else {
                    // Shed: the map is not drawn, but it ages (so what it
                    // held does not come back at full strength).
                    marks.idle(dt);
                }
            }
        }
        if shadows && !bare && !use_still {
            let mut pass = depth_pass(
                &mut encoder,
                "sun shadow",
                &self.shadow_map,
                wgpu::LoadOp::Clear(1.0),
                timer.as_mut().and_then(|t| t.render_pass("shadow")),
            );
            pass.set_bind_group(0, &terrain.shadow_bind_group, &[]);
            draw_calls += draw_terrain(&mut pass, TerrainPass::Sun);
            if self.options.draw_blocks {
                draw_calls += self.scenery.draw(&mut pass, Part::Shadow, None).0;
            }
            draw_calls += self.soldiers.draw(&mut pass, true, None, Which::All).0;
            draw_calls += draw_boxes(&mut pass, &self.block_shadow_pipeline);
        }
        // The figures that stand still are in the kept map once they have
        // held; until then they are drawn with what moves.
        let in_kept = still_key.figures != 0;
        if shadows && !bare && use_still {
            // What holds still, when it has changed; then a copy of it with
            // what moves drawn over. Depth keeps the nearest caster whatever
            // the order, so the map is the one a single pass draws.
            if redraw_still {
                let mut pass = depth_pass(
                    &mut encoder,
                    "sun shadow of what holds still",
                    &self.shadow_still_view,
                    wgpu::LoadOp::Clear(1.0),
                    timer.as_mut().and_then(|t| t.render_pass("shadow still")),
                );
                pass.set_bind_group(0, &terrain.shadow_bind_group, &[]);
                draw_calls += draw_terrain(&mut pass, TerrainPass::Sun);
                if self.options.draw_blocks {
                    draw_calls += self.scenery.draw(&mut pass, Part::StillShadow, None).0;
                }
                if in_kept {
                    draw_calls += self.soldiers.draw(&mut pass, true, None, Which::Kept).0;
                }
            }
            // (Untimed: a copy is no pass. 8 MB, a fraction of a
            // millisecond on a real GPU.)
            encoder.copy_texture_to_texture(
                self.shadow_still.as_image_copy(),
                self.shadow_texture.as_image_copy(),
                self.shadow_texture.size(),
            );
            let mut pass = depth_pass(
                &mut encoder,
                "sun shadow",
                &self.shadow_map,
                wgpu::LoadOp::Load,
                timer.as_mut().and_then(|t| t.render_pass("shadow")),
            );
            pass.set_bind_group(0, &terrain.shadow_bind_group, &[]);
            if self.options.draw_blocks {
                draw_calls += self.scenery.draw(&mut pass, Part::MovingShadow, None).0;
            }
            let moving = if in_kept { Which::Skinned } else { Which::All };
            draw_calls += self.soldiers.draw(&mut pass, true, None, moving).0;
            draw_calls += draw_boxes(&mut pass, &self.block_shadow_pipeline);
        }
        if shadows
            && !bare
            && self.near_drawn
            && let Some(near) = &self.near_shadow
        {
            // Ultra's near map: everything that casts, from the sun, over a
            // small square, every frame (the far map's kept copy does not
            // hold what moves, and its texels are too large for this square).
            let mut pass = depth_pass(
                &mut encoder,
                "sun shadow near",
                &near.view,
                wgpu::LoadOp::Clear(1.0),
                timer.as_mut().and_then(|t| t.render_pass("shadow near")),
            );
            pass.set_bind_group(0, &terrain.near_bind_group, &[]);
            draw_calls += draw_terrain(&mut pass, TerrainPass::Near);
            if self.options.draw_blocks {
                draw_calls += self.scenery.draw(&mut pass, Part::NearShadow, None).0;
            }
            draw_calls += self.soldiers.draw(&mut pass, true, None, Which::All).0;
            draw_calls += draw_boxes(&mut pass, &self.block_shadow_pipeline);
        }
        if ground_use == settle::Use::Keep
            && let Some(k) = &self.kept_ground
        {
            k.clear(&mut encoder);
        }
        // The ground's triangles, for how far off it is.
        let once = (self.ground_once.as_ref()).filter(|_| self.options.draw_terrain && !bare);
        if let Some(o) = once
            && let stamps = timer.as_mut().and_then(|t| t.render_pass("ground's depth"))
            && let Some(mut pass) = o.under_pass(&mut encoder, stamps)
        {
            pass.set_bind_group(0, &terrain.bind_group, &[]);
            draw_calls += draw_terrain(&mut pass, TerrainPass::Under);
        }
        if !bare {
            // Multisampled, then averaged down into the HDR image, which is
            // all that is kept; or straight into the HDR image.
            let hdr = &self.post_targets.hdr;
            let (view, resolve_target, store) = match &self.world_targets.color {
                Some(multisampled) => (multisampled, Some(hdr), wgpu::StoreOp::Discard),
                None => (hdr, None, wgpu::StoreOp::Store),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("world"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(fog_color[0]),
                            g: f64::from(fog_color[1]),
                            b: f64::from(fog_color[2]),
                            a: 1.0,
                        }),
                        store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.world_targets.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: if self.temporal.is_some() {
                            wgpu::StoreOp::Store
                        } else {
                            wgpu::StoreOp::Discard
                        },
                    }),
                    stencil_ops: (self.hdr_target.depth.has_stencil_aspect()).then_some(
                        wgpu::Operations {
                            load: wgpu::LoadOp::Clear(0),
                            store: wgpu::StoreOp::Discard,
                        },
                    ),
                }),
                timestamp_writes: timer.as_mut().and_then(|t| t.render_pass("world")),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let mut split = |pass: &mut wgpu::RenderPass<'_>, name| {
                if let Some(t) = &mut timer {
                    t.split(pass, name);
                }
            };
            // Nothing under the interface's opaque parts is shaded.
            draw_calls += self.mask.draw(&mut pass);
            pass.set_bind_group(0, &terrain.bind_group, &[]);
            // Everything opaque that stands on the ground first, the ground
            // after: its costly pixels behind trees, soldiers and buildings
            // then fail the depth test before they are shaded. (Apple's
            // GPUs sort this out themselves; others do not.)
            let (calls, scenery_instances, scenery_tris) = if self.options.draw_blocks {
                self.scenery.draw(
                    &mut pass,
                    Part::World,
                    self.ultra
                        .as_ref()
                        .map(|u| &u.now.scenery)
                        .or_else(|| other.map(|o| &o.scenery)),
                )
            } else {
                (0, 0, 0)
            };
            draw_calls += calls;
            scenery_drawn = scenery_instances;
            split(&mut pass, "world/scenery");
            let (calls, drawn, tris) =
                self.soldiers
                    .draw(&mut pass, false, other.map(|o| &o.soldiers), Which::All);
            draw_calls += calls;
            soldiers_drawn = drawn;
            triangles = tris + scenery_tris;
            split(&mut pass, "world/soldiers");
            if self.options.draw_terrain
                && let Some(grass) = self.ultra.as_ref().and_then(|u| u.now.grass.as_ref())
            {
                let (calls, tris) = grass.draw(&mut pass);
                draw_calls += calls;
                triangles += tris;
            }
            if let Some(o) = once {
                let shade = match (&self.ultra, other) {
                    (Some(u), _) => u.now.once.as_ref(),
                    (None, Some(other)) => other.once.as_ref(),
                    (None, None) => None,
                };
                draw_calls += draw_terrain(&mut pass, TerrainPass::Cuts);
                draw_calls += o.draw(&mut pass, shade.unwrap_or(&o.shade));
            } else {
                draw_calls += draw_terrain(&mut pass, TerrainPass::Camera);
            }
            split(&mut pass, "world/terrain");
            draw_calls += draw_boxes(&mut pass, other.map_or(&self.block_pipeline, |o| &o.block));
            // Patches in place of shadow at the feet; among grass, which has
            // the real one, they only blot it.
            if self.quality.spend.blades == 0
                || self.ultra.as_ref().is_none_or(|u| u.now.grass.is_none())
            {
                draw_calls += self.soldiers.draw_contacts(&mut pass);
            }
            // The water over its bed and all that stands in it.
            if self.options.draw_terrain
                && self.quality.tier != Tier::Standard
                && let Some(w) = &self.water
            {
                let (calls, tris) = w.draw(&mut pass);
                draw_calls += calls;
                triangles += tris;
            }
            split(&mut pass, "world/water");
            // The sky last, at the far plane: only pixels nothing covered.
            pass.set_pipeline(other.map_or(&self.sky_pipeline, |o| &o.sky));
            pass.draw(0..3, 0..1);
            draw_calls += 1;
            split(&mut pass, "world/boxes+sky");
            // Particles over the finished world and sky.
            draw_calls += self.particles.draw(
                &mut pass,
                other.map(|o| &o.particles),
                // The text the bound pipeline is made from: the other one
                // when it is there, and the other one is High's exactly
                // when the first was not.
                other.is_some() != self.first_high,
            );
            split(&mut pass, "world/particles");
            drop(pass);
            if let Some(t) = &self.temporal {
                let depth = &self.world_targets.depth;
                if let Some(mut pass) = t.motion_pass(&mut encoder, depth, timer.as_mut()) {
                    draw_calls += self.soldiers.draw_motion(&mut pass);
                }
                t.gather(&mut encoder, timer.as_mut());
                draw_calls += 1;
            }
            draw_calls += self
                .post
                .glow(&mut encoder, &self.post_targets, timer.as_mut());
        }
        let size = (self.config.width, self.config.height);
        let scroll = (self.scroll.as_ref()).filter(|s| s.prepare(&self.queue, size));
        let photo = photo.then(|| {
            let mut config = screen::image_config(size.0, size.1);
            config.format = self.config.format;
            let picture = screen::image(&self.device, &config);
            let target = picture.create_view(&wgpu::TextureViewDescriptor::default());
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("photograph"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations::default(),
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(self.post.composite());
            pass.set_bind_group(0, self.post_targets.composite_group(), &[]);
            pass.draw(0..3, 0..1);
            draw_calls += 1;
            picture
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("screen"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        // A bare frame shows the sky colour; others cover
                        // every pixel.
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: srgb_to_linear(SKY[0]),
                            g: srgb_to_linear(SKY[1]),
                            b: srgb_to_linear(SKY[2]),
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: timer.as_mut().and_then(|t| t.render_pass("screen")),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if !bare {
                // Nor is the world composed under them.
                let size = (self.config.width, self.config.height);
                let (mut hidden, mut shown) = (Vec::new(), Vec::new());
                covered::hidden(covered, size, &mut hidden);
                covered::shown(&hidden, size, &mut shown);
                pass.set_pipeline(self.post.composite());
                pass.set_bind_group(0, self.post_targets.composite_group(), &[]);
                for [left, top, right, foot] in shown {
                    pass.set_scissor_rect(left, top, right - left, foot - top);
                    pass.draw(0..3, 0..1);
                    draw_calls += 1;
                }
                pass.set_scissor_rect(0, 0, size.0, size.1);
            }
            if let Some(s) = scroll {
                s.draw(&mut pass);
                draw_calls += 1;
            }
            if ui_visible {
                pass.set_pipeline(&self.ui.pipeline);
                pass.set_bind_group(0, &self.ui.bind_group, &[]);
                pass.set_bind_group(1, self.ui.live_group(), &[]);
                pass.set_vertex_buffer(0, self.ui.instances.slice(..));
                pass.draw(0..4, 0..self.ui.count);
                draw_calls += 1;
            }
            if overlay_visible {
                pass.set_pipeline(&self.overlay.pipeline);
                pass.set_bind_group(0, &self.overlay.bind_group, &[]);
                pass.set_vertex_buffer(0, self.overlay.instances.slice(..));
                pass.draw(0..4, 0..self.overlay.count);
                draw_calls += 1;
            }
        }
        if let Some(t) = &mut timer {
            t.resolve(&mut encoder);
        }
        let submitted = self.queue.submit([encoder.finish()]);
        // A window makes the game wait for the GPU; an image does not, and
        // frames would pile up by the thousand, with gigabytes held for them.
        if let screen::Drawn::Image(_) = &surface_texture
            && let Some(before) = self.image_frame.replace(submitted)
        {
            let wait = wgpu::PollType::Wait {
                submission_index: Some(before),
                timeout: Some(std::time::Duration::from_secs(60)),
            };
            let asked = std::time::Instant::now();
            if let Err(e) = self.device.poll(wait) {
                gc_platform::logln!("waiting for the GPU: {e}");
            }
            self.waited += asked.elapsed();
        }
        if let Some(picture) = photo {
            self.photo_wanted = false;
            self.photo = screen::photograph(&self.device, &self.queue, &picture);
        }
        screen::shoot(&self.device, &self.queue, surface_texture.texture());
        if let screen::Drawn::Window(t) = surface_texture {
            let asked = std::time::Instant::now();
            self.queue.present(t);
            self.waited += asked.elapsed();
        }
        if let Some(mut t) = timer {
            t.after_submit(&self.device);
            self.timer = Some(t);
        }
        if reconfigure {
            self.surface.configure(&self.device, &self.config);
        }

        let (figure_vertices, kept_figures) = if bare {
            (0, 0)
        } else {
            self.soldiers.drawn_vertices()
        };
        let (kept_meshes, kept_bytes) =
            (self.soldiers.models.as_ref()).map_or((0, 0), soldiers::ModelGpu::kept);
        self.stats = RenderStats {
            draw_calls,
            chunks_drawn: self.visible_chunks.len() as u32,
            chunks_total: n * n,
            boxes_drawn: boxes.len() as u32,
            soldiers_drawn,
            scenery_drawn,
            triangles,
            dropped: dropped as u32 + self.scenery.dropped(),
            posed_vertices: if bare {
                0
            } else {
                self.soldiers.posed_vertices()
            },
            figure_vertices,
            kept_figures,
            kept_meshes: kept_meshes as u32,
            kept_bytes,
            figure_bytes: self.soldiers.uploaded_bytes(),
        };
        FrameOutcome::Presented
    }
}

/// The ground's slope at each of the `size` x `size` `heights` (row by row,
/// 0 to 65,535 for 0 to `max_height` tiles), as half floats: the height one
/// sample before less the one after, in tiles, across (x) and down (z), the
/// edge sample standing in for those past the edge. Sampled with bilinear
/// filtering it is exactly what the terrain shader got from four bilinear
/// heights for its normal (bilinear filtering and a whole-sample step
/// commute), from one sample instead of sixteen.
fn ground_slopes(heights: &[u16], size: u32, max_height: f32) -> Vec<[u16; 2]> {
    let n = size as usize;
    let scale = max_height / 65535.0;
    let h = |x: usize, z: usize| f32::from(heights[z * n + x]) * scale;
    let mut out = Vec::with_capacity(n * n);
    for z in 0..n {
        let (up, down) = (z.saturating_sub(1), (z + 1).min(n - 1));
        for x in 0..n {
            let (left, right) = (x.saturating_sub(1), (x + 1).min(n - 1));
            out.push([
                gc_assets::model::f16_bits(h(left, z) - h(right, z)),
                gc_assets::model::f16_bits(h(x, up) - h(x, down)),
            ]);
        }
    }
    out
}

/// The most the river map's rise can hold: a byte of half height units over
/// 128 (see [`Renderer::set_river_water`]) is 255/128 of a tile, and a half
/// float rounds a little: a hair over two tiles bounds both.
const MAX_RIVER_RISE: f32 = 2.01;

/// Each tile's own water level over the map's `line`, in tiles, from
/// [`Terrain::water_levels`]; empty when every tile's is the line (or the
/// levels are not one a tile).
fn water_base(levels: &[f32], line: f32, tiles: u32) -> Vec<f32> {
    if levels.len() != (tiles * tiles) as usize {
        return Vec::new();
    }
    let base: Vec<f32> = levels.iter().map(|&l| (l - line).max(0.0)).collect();
    if base.iter().all(|&b| b == 0.0) {
        return Vec::new();
    }
    base
}

/// The river map's `n` texels for an `Rg16Float` texture, little-endian
/// half floats: red each tile's own level over the line (`base`) with the
/// rivers' `rise` there, green the level alone (for the falls' white water,
/// so a swollen river's sloping rise doesn't froth).
fn river_texels(n: usize, base: impl Fn(usize) -> f32, rise: impl Fn(usize) -> f32) -> Vec<u8> {
    let mut out = Vec::with_capacity(n * 4);
    for i in 0..n {
        let b = base(i);
        out.extend_from_slice(&half(b + rise(i)).to_le_bytes());
        out.extend_from_slice(&half(b).to_le_bytes());
    }
    out
}

/// IEEE half float bits of `v`. Rounds to nearest; too small is zero, too
/// large the largest.
fn half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mantissa = bits & 0x7f_ffff;
    if v.is_nan() {
        return 0x7e00;
    }
    if exp >= 31 {
        return sign | 0x7bff;
    }
    if exp <= 0 {
        return sign;
    }
    // Round to nearest: a carry out of the mantissa bumps the exponent,
    // which is still the right half float (or the largest, at the top).
    let rounded = (((exp as u32) << 10) | (mantissa >> 13)) + ((mantissa >> 12) & 1);
    sign | rounded.min(0x7bff) as u16
}

fn scaled(width: u32, height: u32, scale: f32) -> (u32, u32) {
    let s = |v: u32| ((v as f32 * scale).round() as u32).max(1);
    (s(width), s(height))
}

/// The HDR image the world pass draws into: its format, the samples a pixel
/// takes (1, or 4 with anti-aliasing) and its depth's format.
#[derive(Clone, Copy)]
pub(crate) struct Hdr {
    pub format: wgpu::TextureFormat,
    pub samples: u32,
    /// The depth beside it.
    pub depth: wgpu::TextureFormat,
}

impl Hdr {
    pub(crate) fn multisample(self) -> wgpu::MultisampleState {
        wgpu::MultisampleState {
            count: self.samples,
            ..Default::default()
        }
    }
}

/// What a world pipeline draws into.
#[derive(Clone, Copy)]
pub(crate) enum Target<'a> {
    /// The HDR image, with this fragment entry point.
    Color(Hdr, &'a str),
    /// The sun's shadow map: depth only, pushed away from the sun.
    Shadow,
}

impl<'a> Target<'a> {
    pub(crate) fn depth_state(self) -> wgpu::DepthStencilState {
        let shadow = matches!(self, Target::Shadow);
        wgpu::DepthStencilState {
            format: match self {
                Target::Color(hdr, _) => hdr.depth,
                Target::Shadow => SHADOW_FORMAT,
            },
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: if shadow {
                SHADOW_BIAS
            } else {
                Default::default()
            },
        }
    }

    pub(crate) fn multisample(self) -> wgpu::MultisampleState {
        match self {
            Target::Color(hdr, _) => hdr.multisample(),
            Target::Shadow => Default::default(),
        }
    }

    /// The colour target (none for the shadow map) and fragment entry point.
    pub(crate) fn color(self) -> ([Option<wgpu::ColorTargetState>; 1], Option<&'a str>) {
        match self {
            Target::Color(hdr, fs) => (
                [Some(wgpu::ColorTargetState {
                    format: hdr.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                Some(fs),
            ),
            Target::Shadow => ([None], None),
        }
    }
}

/// The sky: one triangle at the far plane, drawn after everything else.
pub(crate) fn make_sky_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    hdr: Hdr,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sky"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_sky"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: hdr.depth,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: hdr.multisample(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_sky"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: hdr.format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The pipeline that draws the boxes: `entry` is the vertex shader, `color`
/// the target (and its fragment shader).
fn make_block_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    color: Target<'_>,
    entry: &str,
) -> wgpu::RenderPipeline {
    make_pipeline(
        device,
        layout,
        shader,
        "boxes",
        entry,
        color,
        wgpu::VertexBufferLayout {
            array_stride: size_of::<BoxInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x2, 1 => Float32x2, 2 => Float32x3, 3 => Unorm8x4,
                4 => Float32
            ],
        },
    )
}

fn make_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    label: &str,
    vs: &str,
    target: Target<'_>,
    instance_layout: wgpu::VertexBufferLayout<'_>,
) -> wgpu::RenderPipeline {
    let (targets, fs) = target.color();
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers: &[Some(instance_layout)],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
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

fn make_overlay(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    capacity: usize,
) -> OverlayGpu {
    let font_size = wgpu::Extent3d {
        width: overlay::font_width(),
        height: debug_font::GLYPH_HEIGHT,
        depth_or_array_layers: 1,
    };
    let font = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("overlay font"),
        size: font_size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let texels = overlay::font_texels();
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &font,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &texels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(font_size.width),
            rows_per_image: Some(font_size.height),
        },
        font_size,
    );
    let globals = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("overlay globals"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let instances = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("overlay glyphs"),
        size: (capacity * size_of::<UiQuad>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("overlay"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(16),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    });
    let font_view = font.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("overlay"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&font_view),
            },
        ],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("overlay"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let shader = crate::shader::module(
        device,
        wgpu::ShaderModuleDescriptor {
            label: Some("overlay.wgsl"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/overlay.wgsl").into()),
        },
    );
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("overlay"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_glyph"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<UiQuad>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Uint16x2, 1 => Uint16x2, 2 => Uint32, 3 => Unorm8x4
                ],
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            cull_mode: None,
            ..Default::default()
        },
        // Drawn over the finished frame, in the screen pass.
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_glyph"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    OverlayGpu {
        pipeline,
        bind_group,
        gpu_bytes: texels.len() as u64 + globals.size() + instances.size(),
        globals,
        instances,
        glyphs: Vec::with_capacity(if capacity == MAX_OVERLAY_CHARS {
            capacity
        } else {
            0
        }),
        count: 0,
        scale: 1.0,
    }
}

/// What the world pass draws into besides the HDR image.
struct WorldTargets {
    depth: wgpu::TextureView,
    /// The same to read from, without its stencil, if it is kept.
    depth_read: wgpu::TextureView,
    /// The multisampled image resolved into the HDR image; none without
    /// anti-aliasing.
    color: Option<wgpu::TextureView>,
    bytes: u64,
}

fn make_world_targets(
    device: &wgpu::Device,
    (width, height): (u32, u32),
    hdr: Hdr,
    transient_saves_memory: bool,
    keep_depth: bool,
) -> WorldTargets {
    let image = |label, format: wgpu::TextureFormat, kept: bool| {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: hdr.samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            // Cleared and discarded every pass (the colour after it is
            // resolved), so on Apple GPUs they can live in on-chip tile
            // memory only (zero bytes of RAM). A no-op elsewhere.
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | if kept {
                    wgpu::TextureUsages::TEXTURE_BINDING
                } else {
                    wgpu::TextureUsages::TRANSIENT_ATTACHMENT
                },
            view_formats: &[],
        });
        // (A depth beside a stencil has no size of its own: four bytes and one.)
        let texel = u64::from(format.block_copy_size(None).unwrap_or(5));
        let bytes = if transient_saves_memory && !kept {
            0
        } else {
            u64::from(width) * u64::from(height) * u64::from(hdr.samples) * texel
        };
        (
            texture.create_view(&wgpu::TextureViewDescriptor::default()),
            bytes,
        )
    };
    let (depth, depth_bytes) = image("depth", hdr.depth, keep_depth);
    // (Metal makes no second view of an image that is never kept in memory.)
    let depth_read = if keep_depth {
        depth.texture().create_view(&wgpu::TextureViewDescriptor {
            aspect: wgpu::TextureAspect::DepthOnly,
            ..Default::default()
        })
    } else {
        depth.clone()
    };
    let (color, color_bytes) = if hdr.samples > 1 {
        let (view, bytes) = image("multisampled hdr", hdr.format, false);
        (Some(view), bytes)
    } else {
        (None, 0)
    };
    WorldTargets {
        depth,
        depth_read,
        color,
        bytes: depth_bytes + color_bytes,
    }
}

/// Triangle-list indices for a `quads × quads` grid of `(quads+1)²` vertices.
fn chunk_grid_indices(quads: u32) -> Vec<u16> {
    let side = quads + 1;
    assert!(side * side <= u32::from(u16::MAX) + 1);
    let mut out = Vec::with_capacity((quads * quads * 6) as usize);
    for y in 0..quads {
        for x in 0..quads {
            let i = (y * side + x) as u16;
            let right = i + 1;
            let down = i + side as u16;
            let diag = down + 1;
            out.extend_from_slice(&[i, down, right, right, down, diag]);
        }
    }
    out
}

/// Where level `level`'s triangles sit in the shared index buffer: the
/// levels are stored finest first, one after the other.
fn level_indices(level: usize) -> std::ops::Range<u32> {
    let len = |l: usize| {
        let quads = CHUNK_QUADS >> l;
        quads * quads * 6
    };
    let start: u32 = (0..level).map(len).sum();
    start..start + len(level)
}

/// The level of detail for a chunk with these coordinates, seen from `eye`:
/// by the distance to the nearest point of the chunk's box, so a big chunk
/// is as fine as its nearest corner needs.
fn chunk_level(eye: Vec3, chunk: [i32; 2], max_height: f32) -> usize {
    let size = CHUNK_TILES as f32;
    let min = Vec3::new(chunk[0] as f32 * size, 0.0, chunk[1] as f32 * size);
    let max = Vec3::new(min.x + size, max_height, min.z + size);
    let distance = eye.clamp(min, max).distance(eye);
    LOD_DISTANCES
        .iter()
        .position(|&limit| distance < limit)
        .unwrap_or(LOD_DISTANCES.len())
}

/// What the terrain shader needs to know about one chunk: its coordinates,
/// then its level (bits 0-1) and its west, east, north and south
/// neighbours' levels (bits 2-3, 4-5, 6-7, 8-9) packed into one word. A
/// side on the map's edge has no neighbour and counts as the chunk's own
/// level, so its edge is left alone.
fn chunk_instance(levels: &[u8], chunks_per_side: u32, chunk: [u32; 2]) -> [u32; 3] {
    let n = chunks_per_side;
    let at = |x: u32, z: u32| u32::from(levels[(z * n + x) as usize]);
    let [x, z] = chunk;
    let own = at(x, z);
    let west = if x > 0 { at(x - 1, z) } else { own };
    let east = if x + 1 < n { at(x + 1, z) } else { own };
    let north = if z > 0 { at(x, z - 1) } else { own };
    let south = if z + 1 < n { at(x, z + 1) } else { own };
    [x, z, own | west << 2 | east << 4 | north << 6 | south << 8]
}

/// A depth image `side` texels a side for the sun's pass.
fn depth_map(
    device: &wgpu::Device,
    label: &str,
    side: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: SHADOW_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
        view_formats: &[],
    })
}

/// The sun's shadow map, and the kept one of what holds still.
fn sun_maps(device: &wgpu::Device, side: u32) -> [wgpu::Texture; 2] {
    use wgpu::TextureUsages as Use;
    [
        depth_map(
            device,
            "sun shadow map",
            side,
            Use::TEXTURE_BINDING | Use::COPY_DST,
        ),
        depth_map(
            device,
            "sun shadow of what holds still",
            side,
            Use::COPY_SRC,
        ),
    ]
}

/// What the kept shadow map of what holds still was drawn for
/// (`Renderer::shadow_still`): everything the terrain, still scenery and
/// settled figures' shadow shaders read that can change. A new input to them
/// goes here too.
#[derive(Clone, Copy, PartialEq, Eq)]
struct StillKey {
    /// The sun's view and projection, bit for bit.
    sun: [u32; 16],
    /// `Renderer::land_changes`.
    land: u64,
    /// The water line, which scenery standing in water is set on.
    water: u32,
    /// `Renderer::chunk_changes`.
    chunks: u64,
    /// `SceneryGpu::still_version`.
    scenery: u64,
    /// `SoldiersGpu::still_casters`: the figures that stand still and are in
    /// the kept map.
    figures: u64,
}

/// A pass that draws only into the depth map `view` (the sun's), named
/// `label`.
fn depth_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    label: &str,
    view: &'a wgpu::TextureView,
    load: wgpu::LoadOp<f32>,
    timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'a>>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        timestamp_writes,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// Ultra's near shadow map: a depth texture of the far map's size, made with
/// the Ultra ground and dropped with it.
struct NearMap {
    /// Kept to be drawn into (`view`) and counted.
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    bytes: u64,
}

/// Which view the terrain is drawn from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TerrainPass {
    Camera,
    Sun,
    Near,
    /// The camera's, but only how far off it is (`GroundOnce`)...
    Under,
    /// ...and the chunks with a ditch in them, which that leaves out.
    Cuts,
}

/// The chunks one pass draws, grouped by level of detail so that each
/// level is one instanced draw; last, those with a ditch in them.
#[derive(Clone, Default, PartialEq)]
struct ChunkList {
    levels: [Vec<[u32; 3]>; TERRAIN_LEVELS + 1],
}

impl ChunkList {
    fn with_capacity(chunks: usize) -> ChunkList {
        ChunkList {
            levels: std::array::from_fn(|_| Vec::with_capacity(chunks)),
        }
    }

    fn clear(&mut self) {
        self.levels.iter_mut().for_each(Vec::clear);
    }

    fn len(&self) -> usize {
        self.levels.iter().map(Vec::len).sum()
    }

    fn is_empty(&self) -> bool {
        self.levels.iter().all(Vec::is_empty)
    }
}

fn frustum_planes(view_proj: Mat4) -> [Vec4; 6] {
    let r0 = view_proj.row(0);
    let r1 = view_proj.row(1);
    let r2 = view_proj.row(2);
    let r3 = view_proj.row(3);
    // wgpu clip space: x,y in [-w, w], z in [0, w].
    [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2]
}

/// `planes` scaled so each normal has length one, which makes the distance
/// to a plane a distance in tiles.
fn unit_planes(planes: [Vec4; 6]) -> [Vec4; 6] {
    planes.map(|p| {
        let len = p.truncate().length();
        if len > 0.0 { p / len } else { p }
    })
}

/// How far under the lowest ground in view a shadow may still be seen, in
/// tiles: the ground's relief, and water's bed below a bank.
const FLOOR_MARGIN: f32 = 1.0;
/// Texels of the sun's map a shadow's soft edge can reach past its caster.
const SOFT_TEXELS: f32 = 8.0;

/// The lowest and highest of the `side` by `side` `heights` that the drawn
/// ground nearest each may be read from: half a tile round, and the sample
/// past that.
fn reaches(heights: &[u16], side: usize, per_tile: usize) -> Vec<[u16; 2]> {
    let radius = per_tile.div_ceil(2) + 1;
    let about = |i: usize| i.saturating_sub(radius)..(i + radius + 1).min(side);
    let span = |all: &mut dyn Iterator<Item = [u16; 2]>| {
        all.fold([u16::MAX, 0], |[l, h], [low, high]| {
            [l.min(low), h.max(high)]
        })
    };
    // Along the rows, then across them.
    let rows: Vec<[u16; 2]> = (0..heights.len())
        .map(|i| {
            let (row, x) = (i / side * side, i % side);
            span(&mut heights[row..][about(x)].iter().map(|&h| [h, h]))
        })
        .collect();
    (0..heights.len())
        .map(|i| span(&mut about(i / side).map(|z| rows[z * side + i % side])))
        .collect()
}

/// The lowest ground of each chunk of `t`, row by row, `chunks` a side.
fn chunk_floors(t: &Terrain<'_>, chunks: u32) -> Vec<f32> {
    let span = (CHUNK_TILES * t.samples_per_tile) as usize;
    let side = t.size as usize;
    let scale = t.max_height / 65535.0;
    (0..chunks * chunks)
        .map(|i| {
            let (x, z) = ((i % chunks) as usize, (i / chunks) as usize);
            // The samples along the far edges belong to both neighbours.
            let rows = (z * span).min(side - 1)..=((z + 1) * span).min(side - 1);
            let low = rows
                .flat_map(|row| {
                    let from = (x * span).min(side - 1);
                    let to = ((x + 1) * span).min(side - 1);
                    &t.heights[row * side + from..=row * side + to]
                })
                .min();
            f32::from(low.copied().unwrap_or(0)) * scale
        })
        .collect()
}

impl TerrainGpu {
    /// The lowest ground among the chunks `planes` hold, 0 if they hold
    /// none.
    fn floor_in_view(&self, planes: &[Vec4; 6]) -> f32 {
        let size = CHUNK_TILES as f32;
        let n = self.chunks_per_side;
        let low = (self.chunk_floors.iter().enumerate())
            .filter(|&(i, _)| {
                let (x, z) = ((i as u32 % n) as f32, (i as u32 / n) as f32);
                let min = Vec3::new(x * size, 0.0, z * size);
                let max = min + Vec3::new(size, self.max_height + RELIEF_MAX, size);
                aabb_visible(planes, min, max)
            })
            .map(|(_, &low)| low)
            .fold(f32::INFINITY, f32::min);
        if low.is_finite() { low } else { 0.0 }
    }
}

fn aabb_visible(planes: &[Vec4; 6], min: Vec3, max: Vec3) -> bool {
    planes.iter().all(|p| {
        // The box corner furthest along the plane normal.
        let v = Vec3::new(
            if p.x >= 0.0 { max.x } else { min.x },
            if p.y >= 0.0 { max.y } else { min.y },
            if p.z >= 0.0 { max.z } else { min.z },
        );
        p.truncate().dot(v) + p.w >= 0.0
    })
}

fn srgb_to_linear(c: f32) -> f64 {
    let c = f64::from(c);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// A one texel stand-in for the ground marks map where there is none.
fn trample_blank_view(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width: 1,
        height: 1,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("ground marks, blank"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        &[0, 0, 0, 0],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// The Standard tier must not pay for High and Ultra's looks (PR #469:
    /// the software GPU of the Windows smoke run could not finish with them
    /// in its text): none of their code or lanes is in the Standard text of
    /// any shader, and all of it is in the High and Ultra text.
    #[test]
    fn the_standard_text_has_none_of_the_high_looks() {
        const HIGH_ONLY: [&str; 25] = [
            "g.marks",
            "trample_map",
            "hem_wear",
            "crown_light",
            "leaf_flutter",
            "g.fx",
            "fire_ramp",
            "particle_lights",
            "lights_extra",
            "FX_FIRE",
            "veil_alive",
            "fog_bank",
            "ground_bounce",
            "shade_ggx",
            "sky_directional",
            "normal_kernel",
            "film_hue",
            "grade_table",
            "precipitation",
            "lens_ghosts",
            "downsample_karis",
            "grade.air",
            "grade.mode",
            "fs_bloom_prefilter_hq",
            "fs_bloom_up_hq",
        ];
        let post = |high| variant::select(include_str!("shaders/post.wgsl"), high);
        let texts = |high| {
            [
                ("world", rock::world_source_for(high)),
                ("post", post(high)),
                ("scenery", scenery::shader_source_for(high)),
                ("particles", particles::shader_source_for(high)),
            ]
        };
        for (name, text) in texts(false) {
            for word in HIGH_ONLY {
                assert!(!text.contains(word), "the Standard {name} text has {word}");
            }
        }
        for word in HIGH_ONLY {
            let any = texts(true).iter().any(|(_, t)| t.contains(word));
            assert!(any, "no High text has {word}");
        }
    }

    #[test]
    fn shaders_validate() {
        // The Standard text and the High and Ultra text of each shader that
        // has two (`variant.rs`).
        let post = |high| variant::select(include_str!("shaders/post.wgsl"), high);
        let mut sources = vec![
            include_str!("shaders/overlay.wgsl").to_string(),
            include_str!("shaders/covered.wgsl").to_string(),
            include_str!("shaders/ui.wgsl").to_string(),
            include_str!("shaders/scroll.wgsl").to_string(),
            // The ground marks' passes (one text, no variants).
            include_str!("shaders/trample.wgsl").to_string(),
        ];
        // Ultra's shadows and light in the air (the three Ultra entries
        // splice them in; each must also translate to Metal).
        sources.push(rock::world_source_ultra().expect("the Ultra shadows splice in"));
        sources.push(plants::shader_source());
        sources.push(particles::battle_fx::source());
        sources.push(particles::spells::source());
        sources.push(water::source().expect("the Ultra text"));
        // The realistic look's weather, on High and on Ultra, and its sky.
        let weather = weather::apply(&rock::world_body(true)).expect("the weather goes in");
        let ultra = shadow_ultra::apply(&weather).expect("the Ultra shadows still splice in");
        sources.push(rock::world_head() + &weather);
        sources.push(rock::world_head() + &ultra);
        sources.push(weather::sky_source());
        for high in [false, true] {
            let world = rock::world_source_for(high);
            sources.push(world);
            sources.push(post(high));
            sources.push(scenery::shader_source_for(high));
            sources.push(particles::shader_source_for(high));
        }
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
        // The Standard text's struct stops short of `fx`, the lane that only
        // the High and Ultra looks read (the buffer is the longer one, which
        // a uniform binding may be).
        let shader = rock::world_source_for(true);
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
