//! What a siege looks like on screen (docs/21-buildings.md, "Sieges on
//! screen"): the blows the simulation tells (`Event::Struck`) shake the
//! building and knock chips and dust off where they land; archers' arrows
//! and siege engines' shots fly to it; a damaged building smokes, then
//! burns; a building brought down sinks in a cloud of dust and leaves
//! rubble.
//!
//! Only a picture. Every blow drawn is one the simulation struck, but where
//! the chips fly, how a building shakes and how long rubble lies is chosen
//! here and changes nothing in the match. Dust, smoke, flames, sparks and
//! small chips are particles (`gc_render`'s [`Effects`], handed over by
//! [`Siege::take_particles`]); the shots in the air, the big chunks of a
//! collapse, arrows stuck in a wall and the heaps of rubble are boxes.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use gc_data::Faction;
use gc_render::{BoxInstance, Effects, GHOST, ICHOR, Particle, StampKind};
use gc_sim::structures::{Armour, Breaker, Role, WallTwist};
use gc_sim::{PlayerId, RegimentHandle, StructureHandle};
use glam::{Vec2, Vec3};

use crate::art::Art;
use crate::field::{ARROW_COLOR, ARROW_SIZE, ARROWS_PER_VOLLEY};
use crate::missiles::Missile;
use crate::props::{self, Prop};
use crate::skin::Skins;

/// Chunks, shots in the air and arrows stuck in walls at once, at most:
/// when full, a new one takes the place of one at random.
const MAX_CHIPS: usize = 384;
const MAX_SHOTS: usize = 256;
const MAX_STUCK: usize = 192;
/// Fallen buildings sinking or lying in rubble at once, at most.
const MAX_FALLS: usize = 48;
/// A piece of a bridge falls with a tile of it that came down at most this
/// long ago, in seconds, and this far off, in tiles (an arch spans several).
const SPAN_FELL: f32 = 3.0;
/// How long a fallen wall's stump takes to settle when its neighbour comes
/// down as well, in seconds.
const ROW_SETTLES: f32 = 0.6;
/// When the river starts to take a fallen dam's pieces, and how long that
/// takes, in seconds.
const DAM_WASHES: (f32, f32) = (2.5, 3.0);
const SPAN_NEAR: f32 = 2.5;
/// Wall points kept per regiment, where its soldiers last swung.
const TOUCHES: usize = 6;

/// Pull of the ground on chips, in tiles a second a second (a soldier is
/// under a tile tall).
const GRAVITY: f32 = 6.0;
/// A chunk lies this long once down, then sinks out of sight over the last
/// [`CHIP_SINK`] seconds.
const CHIP_LIFE: f32 = 7.0;
const CHIP_SINK: f32 = 1.5;
/// An arrow stays in the wall this long.
const STUCK_SECONDS: f32 = 40.0;
/// The longest frame the continuous effects (smoke, fire, trails) make up
/// for, so a stall or a seek does not release a flood of particles.
const MAX_DT: f32 = 0.25;
/// A building jolted by a blow settles over this long.
const JOLT_SECONDS: f32 = 0.35;
/// A health bar shows white this long after a blow.
const FLASH_SECONDS: f32 = 0.14;
/// A building brought down takes this long to sink.
const COLLAPSE_SECONDS: f32 = 2.4;
/// A wall or tower topples over the first part of it, this share, then
/// sinks (the sinking starts a little before it lies down).
const TOPPLE_SHARE: f32 = 0.6;
const SINK_FROM: f32 = TOPPLE_SHARE * 0.9;
/// Its rubble lies this long, smoulders for the first part of it, and
/// sinks away over the last part.
const RUBBLE_SECONDS: f32 = 90.0;
const SMOULDER_SECONDS: f32 = 25.0;
const RUBBLE_SINK: f32 = 6.0;
/// Chip models drawn for each box of rubble, where the pack has them.
const RUBBLE_CHIPS: usize = 2;
/// A regiment that loosed at a building this recently is still shooting.
const SHOOTING_SECONDS: f32 = 1.2;
/// Dust thrown up by a building going down, in puffs a second.
const COLLAPSE_DUST_RATE: f32 = 36.0;
/// Sounds kept for the game to play at most (more at once are lost in the
/// din, and none pile up while nothing plays them).
const MAX_NOISES: usize = 32;
/// Walls whose twist is remembered, and the seconds before one shows its
/// twist again.
const MAX_TWISTED: usize = 24;
const TWIST_GAP: f32 = 0.5;
/// Thorn splinters and blood, a Singing Wall's pale violet and a mended
/// wall's pale green-white.
const THORN_WOOD: [u8; 3] = [52, 38, 30];
const THORN_BLOOD: [u8; 3] = [110, 22, 28];
const SONG_COLOUR: [u8; 3] = [200, 180, 255];
const MEND_COLOUR: [u8; 3] = [200, 255, 225];
/// How fast soldiers close up to the wall once at a siege, as a share a
/// second; how near it they stand to swing, and how far at most they step
/// up to it on screen.
const LEAN_RATE: f32 = 2.5;
/// How high a ram's head swings, and how steeply a shot comes down on a
/// building, in tiles a tile.
const RAM_HEIGHT: f32 = 0.55;
const SHOT_DROP: f32 = 0.25;
/// How much of an arrow in a wall shows, and how far its head is down.
const ARROW_OUT: f32 = 0.75;
const ARROW_DOWN: f32 = 0.25;
const WALL_GAP: f32 = 0.5;
const WALL_STEP: f32 = 2.4;
/// Below these shares of its hit points a building smokes, and burns.
pub const SMOKES_BELOW: f32 = 0.7;
const BURNS_BELOW: f32 = 0.35;

/// `GC_FX_HURT=SHARE` (a dev knob): draw every building's damage as if it had
/// no more than this share of its health left, to look at a burning town.
fn hurt_knob() -> f32 {
    static MOST: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *MOST.get_or_init(|| {
        std::env::var("GC_FX_HURT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1.0)
    })
}

/// The share of its hit points a building shows it has left (1 when whole).
pub fn health(hp: u32, max_hp: u32) -> f32 {
    (hp as f32 / max_hp.max(1) as f32).min(hurt_knob())
}

/// Whether a building with `hp` of `max_hp` is badly enough hurt to burn.
pub fn burns(hp: u32, max_hp: u32) -> bool {
    health(hp, max_hp) < BURNS_BELOW
}
/// How far a burning building's light reaches past its walls, in tiles.
const FIRE_LIGHT_REACH: f32 = 5.0;
/// Arrows leave the bow this high (as `ARROW_HEIGHT` in the field).
const RELEASE_HEIGHT: f32 = crate::ARROW_HEIGHT;

/// What a blow on a building is, from the unit that struck it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Blades, clubs and claws on the wall.
    Blade,
    /// A ram, or a siege engine at close quarters.
    Ram,
    /// A volley of arrows.
    Arrows,
    /// A siege engine's stone.
    Boulder,
    /// Rockets and fire-pots: a burning shot.
    Fire,
}

/// How hard a blow lands.
struct Force {
    chips: usize,
    puffs: usize,
    /// How far it jolts the building, in tiles.
    jolt: f32,
    /// Heavy: bigger chips and dust.
    big: bool,
}

impl Kind {
    /// How many of `missile` one blow draws in the air.
    fn throws(self, missile: Missile) -> usize {
        match (self, missile) {
            (Kind::Fire | Kind::Boulder, Missile::Rocket) => 3,
            _ => self.count(),
        }
    }

    /// The blow of a unit that shoots (`ranged`) or not, of breaker class
    /// `breaker`.
    pub fn of(ranged: bool, breaker: Breaker) -> Kind {
        match (ranged, breaker) {
            (false, Breaker::Siege | Breaker::Artillery) => Kind::Ram,
            (false, _) => Kind::Blade,
            (true, Breaker::Siege) => Kind::Boulder,
            (true, Breaker::Artillery) => Kind::Fire,
            (true, _) => Kind::Arrows,
        }
    }

    /// Whether it flies to the building.
    pub fn shot(self) -> bool {
        matches!(self, Kind::Arrows | Kind::Boulder | Kind::Fire)
    }

    fn force(self) -> Force {
        let (chips, puffs, jolt) = match self {
            Kind::Blade => (2, 1, 0.025),
            Kind::Arrows => (1, 0, 0.012),
            Kind::Ram => (9, 3, 0.11),
            Kind::Fire => (8, 3, 0.1),
            Kind::Boulder => (14, 5, 0.17),
        };
        Force {
            chips,
            puffs,
            jolt,
            big: !matches!(self, Kind::Blade | Kind::Arrows),
        }
    }

    /// How fast its shot flies, in tiles a second, and how high it arcs
    /// for the length of its flight (arrows at a wall fly flatter than a
    /// volley dropped on a regiment).
    fn flight(self) -> (f32, f32) {
        match self {
            Kind::Arrows => (22.0, 0.12),
            _ => (13.0, 0.32),
        }
    }

    /// Shots drawn per blow.
    fn count(self) -> usize {
        if self == Kind::Arrows {
            ARROWS_PER_VOLLEY
        } else {
            1
        }
    }

    /// What it sounds like landing.
    fn sound(self) -> Sound {
        match self {
            Kind::Blade => Sound::WallHit,
            Kind::Arrows => Sound::Arrows,
            _ => Sound::Impact,
        }
    }
}

/// What kind of thing a building is made of: how blows on it look, and how
/// it falls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Timber and thatch (Ember Clans): splinters, and it burns as it falls.
    Timber,
    /// Dressed stone: chips and sparks, and a heavy fall.
    Stone,
    /// Bone and iron (Carrion Concord): bone scatters, ghost-lights escape.
    Bone,
    /// Crystal (the Choir): it shatters in glittering shards.
    Crystal,
    /// Chitin and flesh (the Brood): ichor sprays and it deflates.
    Shell,
}

/// What a building is made of, for its chips, dust and rubble.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stuff {
    pub style: Style,
    /// Chip and rubble colours, picked among, with their glow (the Choir's
    /// crystal shines).
    pub colours: [[u8; 4]; 3],
    pub dust: [u8; 4],
}

/// What a building of `faction` with `armour` is made of.
pub fn stuff(faction: Option<Faction>, armour: Armour) -> Stuff {
    let wood = [116, 82, 52, 0];
    let stone = [128, 124, 116, 0];
    let dust = [168, 156, 136, 0];
    match (faction, armour) {
        (Some(Faction::Brood), _) | (_, Armour::Living) => Stuff {
            style: Style::Shell,
            colours: [[92, 58, 70, 0], [128, 96, 64, 0], [70, 48, 60, 0]],
            dust: [120, 104, 84, 0],
        },
        (Some(Faction::Choir), _) => Stuff {
            style: Style::Crystal,
            colours: [[150, 190, 214, 70], [196, 216, 230, 70], stone],
            dust: [190, 200, 206, 0],
        },
        (Some(Faction::CarrionConcord), _) => Stuff {
            style: Style::Bone,
            colours: [[214, 204, 178, 0], [96, 92, 86, 0], wood],
            dust: [150, 146, 136, 0],
        },
        (_, Armour::Fortified) => Stuff {
            style: Style::Stone,
            colours: [stone, [104, 100, 94, 0], [150, 146, 136, 0]],
            dust,
        },
        _ => Stuff {
            style: Style::Timber,
            colours: [wood, stone, [176, 160, 132, 0]],
            dust,
        },
    }
}

/// A building as it was last drawn: what a blow on it, or its fall, is
/// shown against.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub handle: StructureHandle,
    pub building: gc_sim::BuildingId,
    /// The corners of its walls on the map, in tiles.
    pub min: Vec2,
    pub max: Vec2,
    /// The height of the ground its model stands on, and the model's top
    /// above that.
    pub base: f32,
    pub top: f32,
    /// Its model, if it has one, drawn this high over the ground at the
    /// middle.
    pub model: Option<usize>,
    pub lift: f32,
    /// The way its model faces (along its line, for a drawn wall's).
    pub facing: Vec2,
    pub owner: PlayerId,
    pub colour: [u8; 3],
    pub stuff: Stuff,
    /// What the building is for, and whether its work is done (the busy
    /// bases' smoke and lights show only on finished buildings).
    pub role: Role,
    pub finished: bool,
    /// Share of its hit points left, as the damage shows (1 while it goes
    /// up: it has few hit points yet, and doesn't smoke for it).
    pub hp: f32,
    /// Whether it smokes and burns when hurt (a stone wall only cracks).
    pub takes_fire: bool,
    /// What it is in the life of a town: a forge, a store, a gate, a tower
    /// (see [`crate::ambient::town`]).
    pub part: crate::ambient::town::Part,
}

impl Look {
    pub fn centre(&self) -> Vec2 {
        (self.min + self.max) / 2.0
    }

    /// The nearest point of the walls to `p` (from outside).
    pub fn nearest(&self, p: Vec2) -> Vec2 {
        p.clamp(self.min, self.max)
    }

    /// How far `p` is from the walls (0 inside).
    pub fn gap(&self, p: Vec2) -> f32 {
        p.distance(self.nearest(p))
    }

    fn size(&self) -> Vec2 {
        self.max - self.min
    }

    /// Its footprint, in square tiles.
    fn area(&self) -> f32 {
        let size = self.size();
        size.x * size.y
    }
}

/// Who struck a blow, as the screen shows them.
#[derive(Clone, Copy, Debug)]
pub struct Attacker {
    pub handle: RegimentHandle,
    pub at: Vec2,
    /// The height of the ground it stands on.
    pub ground: f32,
    pub kind: Kind,
    /// What it throws, as it is drawn.
    pub missile: Missile,
    /// Width of its front, in tiles.
    pub frontage: f32,
    /// The viewer can see it: its shots are drawn.
    pub seen: bool,
}

/// A sound for the game to play where something happened.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Noise {
    pub sound: Sound,
    pub at: Vec2,
}

/// The siege's sounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// A blade on a wall.
    WallHit,
    /// Arrows into a wall.
    Arrows,
    /// A siege engine fires.
    Launch,
    /// A heavy shot or a ram lands.
    Impact,
    /// A building comes down.
    Collapse,
    /// A stone drops from a Castle Wall.
    Stone,
    /// Thorns bite a striker.
    Thorn,
    /// A Singing Wall hums.
    Hum,
    /// A Mausoleum Wall is mended.
    Chime,
    /// A hidden trap goes off.
    Sprung,
    /// A stretch of a fortress wall is felled (see `siege_ui::Breaches`).
    Breach,
    /// A gate or gatehouse is destroyed.
    GateDown,
}

/// A soldier at a building's wall on screen: where he stands, the way he
/// faces, and the point of the wall he swings at, if he can reach it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub pos: Vec2,
    pub facing: Vec2,
    pub swing: Option<Vec2>,
}

/// A colour without its glow.
fn rgb([r, g, b, _]: [u8; 4]) -> [u8; 3] {
    [r, g, b]
}

/// Point `at` on the map, `y` high: where the renderer puts a particle.
fn up(at: Vec2, y: f32) -> Vec3 {
    Vec3::new(at.x, y, at.y)
}

#[derive(Clone, Copy, Debug)]
struct Chip {
    pos: Vec2,
    y: f32,
    vel: Vec2,
    vy: f32,
    size: f32,
    colour: [u8; 4],
    /// What it was knocked off, for its model.
    style: Style,
    facing: Vec2,
    spin: f32,
    /// When it came to rest, once it has.
    rest: Option<f32>,
}

/// An arrow stuck in a wall.
#[derive(Clone, Copy, Debug)]
struct Stuck {
    structure: StructureHandle,
    pos: Vec2,
    y: f32,
    dir: Vec2,
    born: f32,
}

/// Where the arrows of a volley land, and how high.
type Ends = [(Vec2, f32); ARROWS_PER_VOLLEY];

#[derive(Clone, Copy, Debug)]
struct Shot {
    structure: StructureHandle,
    kind: Kind,
    missile: Missile,
    from: Vec2,
    from_y: f32,
    /// Where each arrow of it lands, or its one stone or pot, and how high.
    ends: Ends,
    born: f32,
    flight: f32,
}

impl Shot {
    /// Where arrow (or stone) `k` is at `t` (0 to 1) of its flight, and how
    /// high.
    fn at(&self, k: usize, t: f32) -> (Vec2, f32) {
        let (to, to_y) = self.ends[k];
        let (_, arc) = self.kind.flight();
        let pos = self.from.lerp(to, t);
        let y =
            self.from_y + (to_y - self.from_y) * t + (t * PI).sin() * self.from.distance(to) * arc;
        (pos, y)
    }

    /// The way arrow (or stone) `k` flies.
    fn way(&self, k: usize) -> Vec2 {
        (self.ends[k].0 - self.from).normalize_or(Vec2::X)
    }

    /// Radians nose up arrow `k` flies at `t`.
    fn pitch(&self, k: usize, t: f32) -> f32 {
        let ((a, low), (b, high)) = (self.at(k, t - 0.01), self.at(k, t + 0.01));
        (high - low).atan2(a.distance(b))
    }
}

/// Whether a building of `role` comes down by toppling over: walls and
/// towers, which are tall for how wide they stand.
fn topples(role: Role) -> bool {
    matches!(role, Role::Wall | Role::Defence)
}

/// Whether a building of this kind stands over water, which takes what
/// falls of it and puts out its fire.
fn over_water(role: Role) -> bool {
    matches!(role, Role::Bridge | Role::Dam)
}

/// A building brought down: sinking, then rubble.
#[derive(Clone, Copy, Debug)]
struct Fall {
    look: Look,
    /// When it starts down: once the shots already on their way to it
    /// have landed.
    born: f32,
    seed: u32,
    /// Whether its burst of chips and its crash have gone off yet.
    burst: bool,
    /// The way it topples (a unit step on the map), if it does: tall, thin
    /// things fall along the last blow instead of only sinking.
    topple: Option<Vec2>,
    /// When the wall next to it in the line was down as well, if it is one.
    row_from: Option<f32>,
}

/// A fallen building, for the game to draw in pieces.
#[derive(Clone, Copy, Debug)]
pub struct Wreckage<'a> {
    pub look: &'a Look,
    /// Seconds since it gave way (less than 0 while its last shot flies).
    pub age: f32,
    /// The way it was knocked over, if it was.
    pub way: Option<Vec2>,
    /// How far what is left has sunk into the ground, 0 to 1.
    pub sunk: f32,
    /// How far it has settled, 0 to 1, for a wall whose neighbour in the
    /// line is down too.
    pub in_a_row: f32,
    pub seed: u32,
}

/// A fallen building's model, sinking, for the game to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sinking {
    pub building: gc_sim::BuildingId,
    /// Whether it was built when it came down.
    pub finished: bool,
    pub model: usize,
    /// Whether it has given way yet (its last shot has landed).
    pub going: bool,
    pub pos: Vec2,
    /// The way the model faces, as it did standing.
    pub facing: Vec2,
    pub lift: f32,
    pub colour: [u8; 3],
    /// How far it has tipped over, 0 (upright) to 1 (lying), and toward
    /// which way on the map (zero when it only sinks).
    pub tip: f32,
    pub way: Vec2,
}

/// Where a regiment's soldiers swung at a building's wall.
#[derive(Clone, Copy, Debug)]
struct Touches {
    by: RegimentHandle,
    at: StructureHandle,
    points: [Vec2; TOUCHES],
    n: u8,
}

/// A building shaken by the last blow on it.
#[derive(Clone, Copy, Debug)]
struct Jolt {
    handle: StructureHandle,
    dir: Vec2,
    strength: f32,
    at: f32,
}

/// What a sprung trap leaves lying open.
#[derive(Clone, Copy, Debug)]
pub struct Pit {
    pub trap: gc_sim::structures::Trap,
    pub at: Vec2,
    /// Its owner's colour.
    pub color: [u8; 3],
    since: f32,
}

/// Seconds a sprung trap lies open, those at the end in which it sinks into
/// the ground, and how many do at once.
const PIT_LIFE: f32 = 90.0;
const PIT_SINKS: f32 = 6.0;
const MAX_PITS: usize = 64;

/// Every siege on the field, as drawn.
pub struct Siege {
    time: f32,
    seed: u32,
    looks: Vec<Option<Look>>,
    /// The building models' surfaces; empty, blows land on their boxes.
    skins: Arc<Skins>,
    jolts: Vec<Jolt>,
    chips: Vec<Chip>,
    stuck: Vec<Stuck>,
    pits: Vec<Pit>,
    shots: Vec<Shot>,
    falls: Vec<Fall>,
    /// What fallen bridges come down as.
    pub spans: crate::bridge_fall::Falling,
    /// By regiment slot: when it last struck a building.
    struck: Vec<Option<(RegimentHandle, f32)>>,
    /// By regiment slot: how far its front rank has closed to the wall.
    lean: Vec<f32>,
    /// By regiment slot: where its soldiers swung at the wall of which
    /// building last frame.
    touches: Vec<Option<Touches>>,
    noises: Vec<Noise>,
    /// Buildings that gave way, for the marks they leave (`spells.rs`).
    downs: Vec<Look>,
    /// Living buildings that are done growing, likewise.
    grown: Vec<Look>,
    /// When each wall last showed its twist, so a crowd at one wall does
    /// not show it every tick.
    twisted: Vec<(StructureHandle, f32)>,
    /// Dust, sparks, smoke and fire collected for the frame.
    fx: Effects,
    /// The last frame's length, for the effects that go on and on.
    dt: f32,
}

impl Siege {
    pub fn new(regiments: usize) -> Siege {
        Siege {
            time: 0.0,
            seed: 0x5EED_0001,
            looks: Vec::new(),
            skins: Arc::default(),
            jolts: Vec::new(),
            chips: Vec::with_capacity(MAX_CHIPS),
            stuck: Vec::with_capacity(MAX_STUCK),
            pits: Vec::new(),
            shots: Vec::with_capacity(MAX_SHOTS),
            falls: Vec::with_capacity(MAX_FALLS),
            spans: Default::default(),
            struck: vec![None; regiments],
            lean: vec![0.0; regiments],
            touches: vec![None; regiments],
            downs: Vec::new(),
            grown: Vec::new(),
            noises: Vec::new(),
            twisted: Vec::new(),
            fx: Effects::new(0x51e6_e000),
            dt: 0.0,
        }
    }

    /// How much of every particle effect to spawn (the Graphics preset's
    /// choice), 1 for all of it.
    pub fn set_density(&mut self, density: f32) {
        self.fx.set_density(density);
    }

    /// The dust, sparks, smoke and fire made since this was last called,
    /// ready for `Renderer::spawn_particles`.
    pub fn take_particles(&mut self) -> Vec<Particle> {
        self.fx.take()
    }

    /// The fires that burned since this was last called, for the lights.
    pub fn take_glows(&mut self) -> Vec<gc_render::Glow> {
        self.fx.take_glows()
    }

    /// The marks on the ground (char under fires, a fallen wall's churn)
    /// recorded since the last call.
    pub fn take_stamps(&mut self) -> Vec<gc_render::Stamp> {
        self.fx.take_stamps()
    }

    /// Which tier's ground marks to keep (the particles' recipes stay plain).
    pub fn set_marks_tier(&mut self, tier: gc_render::Tier) {
        self.fx.set_marks_tier(tier);
    }

    /// Draw the big effects from picture sheets.
    pub fn set_sheets(&mut self, on: bool) {
        self.fx.set_sheets(on);
    }

    /// Land shots and rams on the surfaces of the building models.
    pub fn set_skins(&mut self, skins: Arc<Skins>) {
        self.skins = skins;
    }

    /// Where the way from `from` to `to` (their y on the map) first meets
    /// building `look` as drawn. None if it misses, or for one drawn as
    /// boxes or from pieces, such as a wall.
    fn meet(&self, look: &Look, from: Vec3, to: Vec3) -> Option<Vec3> {
        let model = look.model.filter(|_| look.role != Role::Wall)?;
        let floor = Vec3::Y * look.base;
        let hit = (self.skins).hit(model, look.centre(), look.facing, from - floor, to - floor)?;
        Some(hit + floor)
    }

    /// Where the shots of a blow of `kind` from `from` land on `look`: the
    /// walls (or roof) in their way.
    fn ends(&self, look: &Look, shot: (Kind, Missile), from: Vec2, seed: u32) -> Ends {
        let wall = look.nearest(from);
        let toward = (wall - from).normalize_or(Vec2::X);
        let to_y = look.base + (look.top * 0.45).clamp(0.6, 2.5);
        std::array::from_fn(|k| {
            // (A salvo of rockets is spread along the wall, as arrows are.)
            let (wide, tall) = match shot {
                (Kind::Arrows, _) => (1.2, 0.45),
                (_, Missile::Rocket) => (1.4, 0.6),
                _ => (0.0, 0.0),
            };
            let spread = toward.perp() * hash(seed, k as u32, 0) * wide;
            let rise = hash(seed, k as u32, 1) * tall;
            let end = look.nearest(wall + spread);
            let y = to_y + rise;
            if k >= shot.0.throws(shot.1) {
                return (end, y);
            }
            // On past the edge of its yard, coming down a little, to what
            // stands in it: straight on, or else toward the middle.
            [end + toward * look.size().max_element(), look.centre()]
                .into_iter()
                .find_map(|goal| {
                    let far = goal - end;
                    let back = end - far.normalize_or(toward);
                    let drop = SHOT_DROP * back.distance(goal);
                    self.meet(look, up(back, y), up(goal, y - drop))
                })
                .map_or((end, y), |hit| (Vec2::new(hit.x, hit.z), hit.y))
        })
    }

    /// A soldier of a melee regiment at `wall`, standing at `pos` as his
    /// regiment places him: he steps up to the wall as far as `lean` (0 to 1)
    /// has his rank closed, less `draw_back` (a ram between blows), and faces
    /// it. The front rank reaches it and swings; those behind wait. An engine
    /// reaching `front` tiles ahead stands that far from what it strikes.
    pub fn stand_at(
        &self,
        wall: &Look,
        pos: Vec2,
        facing: Vec2,
        lean: f32,
        front: f32,
        draw_back: f32,
    ) -> Stand {
        let edge = wall.nearest(pos);
        let engine = front > 0.0;
        let near = (engine.then(|| {
            let y = wall.base + RAM_HEIGHT;
            let met = self.meet(wall, up(pos, y), up(wall.centre(), y))?;
            Some(Vec2::new(met.x, met.z))
        }))
        .flatten()
        .unwrap_or(edge);
        let to = (near - pos).normalize_or(facing);
        let gap = pos.distance(near);
        let stand = front.max(WALL_GAP);
        // Men only ever step up to it.
        let back = if engine { -WALL_STEP } else { 0.0 };
        let step = (gap - stand).clamp(back, WALL_STEP) * lean;
        Stand {
            pos: pos + to * (step - draw_back),
            facing: to,
            swing: (gap - step <= stand + 0.4).then_some(near),
        }
    }

    /// Forget everything (a new match, or a seek).
    pub fn clear(&mut self) {
        let regiments = self.struck.len();
        let skins = std::mem::take(&mut self.skins);
        *self = Siege::new(regiments);
        self.skins = skins;
    }

    /// Note how building `look.handle` is drawn this frame.
    pub fn remember(&mut self, mut look: Look) {
        look.hp = look.hp.min(hurt_knob());
        let i = look.handle.index as usize;
        if self.looks.len() <= i {
            self.looks.resize(i + 1, None);
        }
        let before = self.look(look.handle).copied();
        if look.stuff.style == Style::Shell
            && look.finished
            && self.fx.sheets()
            && before.is_some_and(|old| !old.finished)
        {
            push_latest(&mut self.grown, look);
        }
        // The arrows in it do not hang where a broken wall was.
        if before.is_some_and(|old| old.model != look.model) {
            self.stuck.retain(|a| a.structure != look.handle);
        }
        self.looks[i] = Some(look);
    }

    /// Building `h` comes back into sight: if it was finished meanwhile, it
    /// did not grow before the viewer's eyes.
    pub fn seen_again(&mut self, h: StructureHandle) {
        if let Some(old) = (self
            .looks
            .get_mut(h.index as usize)
            .and_then(Option::as_mut))
        .filter(|old| old.handle == h)
        {
            old.finished = true;
        }
    }

    /// Every building as last drawn.
    pub fn looks(&self) -> impl Iterator<Item = &Look> {
        self.looks.iter().flatten()
    }

    /// Building `h` as last drawn, if it is still there.
    pub fn look(&self, h: StructureHandle) -> Option<&Look> {
        self.looks
            .get(h.index as usize)?
            .as_ref()
            .filter(|l| l.handle == h)
    }

    /// Regiment `a` struck building `structure` (an `Event::Struck`). Shots
    /// set off for it; other blows land at once.
    pub fn struck(&mut self, structure: StructureHandle, a: Attacker) {
        let Some(look) = self.look(structure).copied() else {
            return;
        };
        let r = a.handle.index as usize;
        if let Some(s) = self.struck.get_mut(r) {
            *s = Some((a.handle, self.time));
        }
        let wall = look.nearest(a.at);
        let toward = (wall - a.at).normalize_or(Vec2::X);
        if a.kind.shot() {
            // (The old look's are all one box.)
            let missile = if self.fx.sheets() {
                a.missile
            } else {
                Missile::Arrow
            };
            self.seed = self.seed.wrapping_add(0x9E37_79B9);
            let ends = self.ends(&look, (a.kind, missile), a.at, self.seed);
            if !a.seen {
                // Unseen archers: their shots land unannounced.
                self.land_shots(&look, (a.kind, missile), |k| (ends[k], toward));
                self.noise(a.kind.sound(), wall);
                return;
            }
            let (speed, _) = a.kind.flight();
            let shot = Shot {
                structure,
                kind: a.kind,
                missile,
                from: a.at,
                from_y: a.ground + RELEASE_HEIGHT,
                ends,
                born: self.time,
                flight: (a.at.distance(wall) / speed).clamp(0.25, 2.5),
            };
            let k = self.pick(MAX_SHOTS);
            push_capped(&mut self.shots, MAX_SHOTS, k, shot);
            if a.kind != Kind::Arrows {
                self.noise(Sound::Launch, a.at);
                if self.fx.sheets() {
                    let from = up(a.at, a.ground + RELEASE_HEIGHT);
                    a.missile.launch(&mut self.fx, from, toward);
                }
            }
            return;
        }
        // A blow from the wall: where its soldiers swung, if they were seen
        // to, or along its front.
        let touches = self.touches.get(r).copied().flatten();
        let swung = touches.filter(|t| t.by == a.handle && t.at == structure && t.n > 0);
        let point = match swung {
            Some(t) => t.points[self.pick(usize::from(t.n))],
            None => {
                let across = Vec2::new(-toward.y, toward.x);
                look.nearest(wall + across * (self.roll() * a.frontage * 0.5))
            }
        };
        let height = if a.kind == Kind::Ram {
            RAM_HEIGHT
        } else {
            0.5 + self.roll().abs() * 0.5
        };
        self.land(&look, a.kind, point, height, toward);
        self.noise(a.kind.sound(), point);
    }

    /// The shots of one blow come down on `look`, each where `at` says, coming
    /// that way.
    fn land_shots(
        &mut self,
        look: &Look,
        (kind, missile): (Kind, Missile),
        at: impl Fn(usize) -> ((Vec2, f32), Vec2),
    ) {
        let n = kind.throws(missile);
        for k in 0..n {
            let ((pos, y), way) = at(k);
            let height = (y - look.base).max(0.3);
            self.land(look, kind, pos, height, way);
            if self.fx.sheets() && kind != Kind::Arrows {
                let size = 1.0 / (n as f32).sqrt();
                let p = up(pos - way * 0.3, look.base + height);
                missile.burst(&mut self.fx, p, true, size);
            }
        }
    }

    /// Wall `structure`'s twist answered (an `Event::Twist`): `front` is
    /// where the regiment it answered stands, if there is one. A stone
    /// drops from the wall top; thorns throw splinters and blood; a song
    /// rings the tile; a mended tile gives off a pale glow.
    pub fn twisted(&mut self, structure: StructureHandle, twist: WallTwist, front: Option<Vec2>) {
        let Some(look) = self.look(structure).copied() else {
            return;
        };
        // Stones come three seconds apart already; the rest show at most
        // twice a second at one wall.
        if twist != WallTwist::Stones {
            let now = self.time;
            match (self.twisted.iter()).position(|t| t.0 == structure) {
                Some(k) if now - self.twisted[k].1 < TWIST_GAP => return,
                Some(k) => self.twisted[k].1 = now,
                None => {
                    let k = self.pick(MAX_TWISTED);
                    push_capped(&mut self.twisted, MAX_TWISTED, k, (structure, now));
                }
            }
        }
        let top = look.base + look.top;
        let centre = look.centre();
        // The wall's foot where the regiment is (or the middle).
        let foot = front.map_or(centre, |f| look.nearest(f));
        let out = (front.map_or(Vec2::ZERO, |f| f - foot)).normalize_or(Vec2::X);
        match twist {
            WallTwist::Stones => {
                let colour = look.stuff.colours[self.pick(3)];
                let spin = self.roll() * 6.0;
                let chip = (look.stuff.style, colour);
                self.chip(foot + out * 0.1, top, out * 0.6, 0.0, 0.3, chip, spin);
                let at = foot + out * 0.5;
                self.fx
                    .dust_cloud(up(at, look.base + 0.2), 0.6, 2.0, rgb(look.stuff.dust));
                self.noise(Sound::Stone, at);
            }
            WallTwist::Thorns => {
                let p = up(foot + out * 0.1, look.base + 0.6);
                self.fx.chips(p, out, THORN_WOOD, 3.0, 0.06);
                self.fx.spray(p, up(out, 0.4), THORN_BLOOD, 5.0);
                self.noise(Sound::Thorn, foot);
            }
            WallTwist::Sings => {
                self.fx.ring(up(centre, top + 0.05), SONG_COLOUR, 1.4);
                self.fx.motes(up(centre, top), 0.4, SONG_COLOUR, 2.0);
                self.noise(Sound::Hum, centre);
            }
            WallTwist::Mends => {
                self.fx.motes(up(centre, top), 0.3, MEND_COLOUR, 3.0);
                self.fx.glow_puff(up(centre, top), MEND_COLOUR);
                self.noise(Sound::Chime, centre);
            }
            WallTwist::None => {}
        }
    }

    /// A sound of the siege's own, told by the game (a breach, a gate down),
    /// heard where it happened.
    pub fn cue(&mut self, sound: Sound, at: Vec2) {
        // Told once in a while, so never crowded out by the blows of a frame.
        self.noises.push(Noise { sound, at });
    }

    fn noise(&mut self, sound: Sound, at: Vec2) {
        if self.noises.len() < MAX_NOISES {
            self.noises.push(Noise { sound, at });
        }
    }

    /// How many of something that comes `rate` times a second come in `dt`
    /// seconds: as many on average at any frame rate, and none while still.
    fn spawns(&mut self, rate: f32, dt: f32) -> usize {
        (rate * dt + (self.roll() + 1.0) / 2.0) as usize
    }

    /// A blow of `kind` lands on building `look` at `at`, `height` over the
    /// ground, travelling along `dir`: it jolts, and chips and dust fly.
    fn land(&mut self, look: &Look, kind: Kind, at: Vec2, height: f32, dir: Vec2) {
        let force = kind.force();
        // A fresh blow restarts the shake, as hard as the harder.
        let old = self.jolts.iter().position(|j| j.handle == look.handle);
        let left = old.map_or(0.0, |k| {
            let j = self.jolts[k];
            j.strength * (1.0 - (self.time - j.at) / JOLT_SECONDS).max(0.0)
        });
        let jolt = Jolt {
            handle: look.handle,
            dir,
            strength: force.jolt.max(left),
            at: self.time,
        };
        match old {
            Some(k) => self.jolts[k] = jolt,
            None => self.jolts.push(jolt),
        }
        self.blow_fx(look, kind, at, look.base + height, dir);
    }

    /// What a blow of `kind` throws up at `at`, `y` high on the wall,
    /// travelling along `dir`: dust, chips and, by what the wall is made
    /// of, sparks, splinters, shards or ichor.
    fn blow_fx(&mut self, look: &Look, kind: Kind, at: Vec2, y: f32, dir: Vec2) {
        let force = kind.force();
        let back = -dir;
        let off = at + back * 0.15;
        let p = up(off, y);
        let away = up(back, 0.3);
        let n = force.chips as f32;
        let size = if force.big { 0.2 } else { 0.1 };
        let colours = look.stuff.colours;
        match look.stuff.style {
            Style::Crystal => self.fx.shards(p, away, n + 2.0),
            Style::Shell => {
                self.fx.spray(p, away, ICHOR, n * 0.8);
                self.fx.chips(p, back, rgb(colours[0]), n * 0.4, size);
            }
            style => {
                for (k, c) in colours.iter().enumerate() {
                    self.fx
                        .chips(p, back, rgb(*c), n / 3.0 + 0.4 * k as f32, size);
                }
                match style {
                    Style::Stone => self.fx.sparks(p, away, if force.big { 6.0 } else { 2.0 }),
                    Style::Bone => self.fx.motes(p, 0.2, GHOST, 1.5),
                    _ => {}
                }
            }
        }
        // A heavy blow knocks real chunks off, which lie where they fall.
        if force.big {
            for _ in 0..(force.chips / 3).max(1) {
                let vel = back * (1.0 + self.roll().abs() * 2.5) + dir.perp() * (self.roll() * 2.0);
                let vy = 1.5 + self.roll().abs() * 3.0;
                let size = 0.12 + self.roll().abs() * 0.22;
                let colour = look.stuff.colours[self.pick(3)];
                let spin = self.roll() * 12.0;
                let chip = (look.stuff.style, colour);
                self.chip(off, y, vel, vy, size, chip, spin);
            }
        }
        let (radius, puffs) = if force.big { (0.8, 1.5) } else { (0.35, 1.0) };
        self.fx
            .dust_cloud(p, radius, force.puffs as f32 * puffs, rgb(look.stuff.dust));
        if kind == Kind::Fire && !self.fx.sheets() {
            // The shot bursts in flame.
            self.fx.fire_hit(p);
        }
        // Arrows stay in timber, flesh and bone.
        if kind == Kind::Arrows
            && matches!(look.stuff.style, Style::Timber | Style::Shell | Style::Bone)
            // Not into a building already coming down.
            && self.look(look.handle).is_some()
        {
            let k = self.pick(MAX_STUCK);
            let stuck = Stuck {
                structure: look.handle,
                pos: at,
                y,
                dir,
                born: self.time,
            };
            push_capped(&mut self.stuck, MAX_STUCK, k, stuck);
        }
    }

    /// Building `structure` was brought down (an `Event::Fallen`): it
    /// sinks into a cloud of dust and leaves rubble, once the shots on
    /// their way to it (the last of them brought it down) have landed.
    pub fn fallen(&mut self, structure: StructureHandle) {
        let Some(look) = self.look(structure).copied() else {
            return;
        };
        let topple = topples(look.role).then(|| {
            // Along the shot still in flight that brought it down, else the
            // last blow; with none told, any way by the seed.
            let shot = (self.shots.iter())
                .filter(|s| s.structure == structure)
                .max_by(|a, b| a.born.total_cmp(&b.born))
                .map(|s| s.way(0));
            (shot.or_else(|| self.jolt_of(structure).map(|j| j.dir)))
                .and_then(Vec2::try_normalize)
                .unwrap_or_else(|| Vec2::from_angle(hash(self.seed, 0, 0) * PI))
        });
        self.forget(structure);
        let due = (self.shots.iter())
            .filter(|s| s.structure == structure)
            .map(|s| s.born + s.flight)
            .fold(self.time, f32::max);
        let now = due <= self.time;
        self.seed = self.seed.wrapping_add(0x9E37_79B9);
        let fall = Fall {
            look,
            born: due,
            seed: self.seed,
            burst: now,
            topple,
            row_from: None,
        };
        let k = self.pick(MAX_FALLS);
        push_capped(&mut self.falls, MAX_FALLS, k, fall);
        if now {
            self.collapse(look);
        }
    }

    /// A hidden trap went off at `at` on ground `y` high (an
    /// `Event::Sprung`): dust and earth for a pit or a nest, a dark puff
    /// with bone for grasping hands, glass and sparkle for a mine. Its
    /// look is dropped, for the trap is gone and did not fall.
    pub fn sprung(
        &mut self,
        structure: StructureHandle,
        at: Vec2,
        y: f32,
        trap: gc_sim::structures::Trap,
        color: [u8; 3],
    ) {
        use gc_sim::structures::Trap;
        self.forget(structure);
        if self.pits.len() == MAX_PITS {
            self.pits.remove(0);
        }
        self.pits.push(Pit {
            trap,
            at,
            color,
            since: self.time,
        });
        let p = up(at, y + 0.1);
        match trap {
            Trap::Mine => {
                self.fx.chips(p, Vec2::ZERO, [190, 236, 250], 6.0, 0.05);
                self.fx.motes(up(at, y + 0.3), 0.35, [214, 246, 255], 6.0);
                self.fx.glow_puff(up(at, y + 0.2), [170, 226, 250]);
                if self.fx.sheets() {
                    self.fx.shards(up(at, y + 0.4), Vec3::Y, 6.0);
                }
                self.noise(Sound::Chime, at);
            }
            Trap::Hands => {
                self.fx.dust_cloud(p, 0.7, 3.0, [54, 44, 50]);
                self.fx.chips(p, Vec2::ZERO, [226, 218, 194], 3.0, 0.05);
                self.noise(Sound::Sprung, at);
            }
            Trap::Pit | Trap::Nest(_) | Trap::None => {
                self.fx.dust_cloud(p, 0.8, 4.0, [128, 98, 70]);
                self.fx.chips(p, Vec2::ZERO, [96, 72, 52], 5.0, 0.07);
                self.noise(Sound::Sprung, at);
            }
        }
    }

    /// The sprung traps still lying open, and how far each has sunk into the
    /// ground, 0 to 1.
    pub fn pits(&self) -> impl Iterator<Item = (&Pit, f32)> {
        self.pits.iter().map(|p| {
            let left = p.since + PIT_LIFE - self.time;
            (p, 1.0 - (left / PIT_SINKS).clamp(0.0, 1.0))
        })
    }

    /// A drawn wall's run faces `facing`, as its line joins it up.
    pub fn stands(&mut self, structure: StructureHandle, facing: Vec2) {
        if let Some(Some(l)) = self.looks.get_mut(structure.index as usize)
            && l.handle == structure
        {
            l.facing = facing;
        }
    }

    /// Building `structure` is gone unseen: drop it without a show.
    pub fn forget(&mut self, structure: StructureHandle) {
        if let Some(l) = self.looks.get_mut(structure.index as usize) {
            *l = None;
        }
        self.jolts.retain(|j| j.handle != structure);
        self.stuck.retain(|a| a.structure != structure);
    }

    /// A building starts down: a burst of chunks and dust from every side,
    /// by what it is made of, and the crash.
    fn collapse(&mut self, look: Look) {
        if self.fx.sheets() {
            push_latest(&mut self.downs, look);
        }
        let centre = look.centre();
        let area = look.area();
        // A bridge breaks into its own pieces, over water that takes no marks.
        let bridge = over_water(look.role);
        let n = if bridge {
            0
        } else {
            (6.0 + area / 2.0).min(16.0) as usize
        };
        for k in 0..n {
            let dir = Vec2::from_angle(k as f32 * 2.4 + self.roll());
            let y = look.base + look.top * (0.3 + self.roll().abs() * 0.5);
            let vel = dir * (1.0 + self.roll().abs() * 3.0);
            let vy = 1.0 + self.roll().abs() * 3.0;
            let size = 0.14 + self.roll().abs() * 0.26;
            let spin = self.roll() * 8.0;
            let edge = look.nearest(centre + dir * 100.0);
            let chip = (look.stuff.style, look.stuff.colours[k % 3]);
            self.chip(edge, y, vel, vy, size, chip, spin);
        }
        let middle = up(centre, look.base + look.top * 0.5);
        let foot = up(centre, look.base);
        let reach = look.size().max_element().clamp(1.5, 6.0);
        let pieces = (12.0 + area).min(48.0);
        let colours = look.stuff.colours;
        // A building coming down churns the ground it stood on, and timber
        // burns it.
        let size = (look.size() * 0.5).max_element().clamp(0.8, 4.0);
        if !bridge {
            self.fx
                .stamp_with(StampKind::Churn, foot, Vec2::X, size, 1.0);
        }
        if look.stuff.style == Style::Timber && !bridge {
            self.fx
                .stamp_with(StampKind::Scorch, foot, Vec2::X, size * 0.9, 0.85);
        }
        self.fx.dust_burst(
            foot,
            reach * 0.8,
            if over_water(look.role) {
                1.0
            } else {
                10.0 + area.min(20.0)
            },
            rgb(look.stuff.dust),
        );
        match look.stuff.style {
            Style::Timber => {
                for c in colours {
                    self.fx.debris(middle, rgb(c), pieces / 3.0, 1.2);
                }
                self.fx.embers(middle, reach * 0.4, 30.0);
            }
            Style::Stone => {
                for c in colours {
                    self.fx.debris(middle, rgb(c), pieces / 2.0, 1.4);
                }
                self.fx.sparks(middle, Vec3::Y, 8.0);
            }
            Style::Bone => {
                for c in colours {
                    self.fx.debris(middle, rgb(c), pieces / 3.0, 1.2);
                }
                self.fx.motes(middle, reach * 0.4, GHOST, 24.0);
            }
            Style::Crystal => {
                // It shatters: shards in every direction.
                for k in 0..6 {
                    let dir = up(Vec2::from_angle(k as f32 * 1.05), 0.6);
                    self.fx.shards(middle, dir, pieces);
                }
            }
            Style::Shell => {
                for k in 0..4 {
                    let dir = up(Vec2::from_angle(k as f32 * 1.6), 0.7);
                    self.fx.spray(middle, dir, ICHOR, pieces / 3.0);
                }
                self.fx.debris(middle, rgb(colours[0]), pieces / 3.0, 1.0);
            }
        }
        self.noise(Sound::Collapse, centre);
    }

    /// A random point over `look`'s footprint, `y` high.
    fn over(&mut self, look: &Look, y: f32) -> Vec3 {
        let at = look.min + (Vec2::new(self.roll(), self.roll()) * 0.5 + 0.5) * look.size();
        up(at, y)
    }

    /// A building going down, for the frame just played: dust rolling off
    /// all along its footprint (a wall's length too), and by what it is
    /// made of, flames, ghost-lights, glitter or ichor.
    fn falling(&mut self, look: &Look) {
        let ground = look.base;
        let dt = self.dt;
        let rate = if over_water(look.role) { 0.04 } else { 1.0 };
        for _ in 0..self.spawns(COLLAPSE_DUST_RATE * rate, dt) {
            let (rise, swell) = (self.roll().abs(), self.roll().abs());
            let at = self.over(look, ground + rise * look.top * 0.4);
            self.fx
                .dust_cloud(at, 0.9 + swell * 0.5, 1.0, rgb(look.stuff.dust));
        }
        if over_water(look.role) {
            // (Its pieces splash as each goes in: `bridge_fall.rs`.)
            return;
        }
        let top = ground + look.top * 0.5;
        if self.fx.sheets() && look.stuff.style == Style::Timber {
            // It goes on burning where it stood, in a few places.
            for k in 0..3 {
                let off = Vec2::new(hash(7, k, 1), hash(7, k, 2)) * look.size() * 0.3;
                self.fx.flames(up(look.centre() + off, ground), 0.6, dt);
            }
        }
        for _ in 0..self.spawns(14.0, dt) {
            let at = self.over(look, top);
            match look.stuff.style {
                Style::Timber => {
                    if !self.fx.sheets() {
                        self.fx.flames(at, 0.7, 0.2);
                    }
                    self.fx.embers(at, 0.2, 2.0);
                }
                Style::Bone => self.fx.motes(at, 0.3, GHOST, 2.0),
                Style::Crystal => self.fx.shards(at, Vec3::Y, 3.0),
                Style::Shell => self.fx.spray(at, Vec3::Y, ICHOR, 2.0),
                Style::Stone => {}
            }
        }
    }

    /// The smoke and fire of the damaged buildings among `shown` that
    /// `visible` (a sphere in the camera's view) takes in, and of rubble
    /// still smouldering, for the frame just played: more columns as a
    /// building gets worse, flames and embers once it burns.
    pub fn emit_damage(
        &mut self,
        shown: impl Iterator<Item = StructureHandle>,
        visible: impl Fn(Vec3, f32) -> bool,
    ) {
        let dt = self.dt;
        for h in shown {
            let Some(look) = (self.look(h).copied()).filter(|l| {
                // A wall has no hearth to smoke: it burns, or it does not.
                let from = if l.role == Role::Wall {
                    BURNS_BELOW
                } else {
                    SMOKES_BELOW
                };
                l.takes_fire && l.hp < from
            }) else {
                continue;
            };
            let roof = look.base + look.top * 0.8;
            let centre = look.centre();
            if !visible(up(centre, roof), look.top + 6.0) {
                continue;
            }
            let area = look.area();
            let spots = 1 + u32::from(area >= 4.0) + u32::from(area >= 12.0);
            let fire = look.hp < BURNS_BELOW;
            let damage = (SMOKES_BELOW - look.hp) / SMOKES_BELOW;
            let seed = h.index.wrapping_mul(0x2545_F491) ^ u32::from(h.generation);
            let thick = 0.35 + damage * if fire { 0.55 } else { 0.3 };
            // The second and third column only once worse hurt.
            for spot in (0..spots).filter(|&k| damage >= 0.25 * k as f32) {
                let off = Vec2::new(hash(seed, spot, 4), hash(seed, spot, 5)) * look.size() * 0.3;
                let at = up(centre + off, roof);
                // A sheet's column is as wide as three tiles of a wall.
                let smokes = !self.fx.sheets() || area >= 2.0 || seed.is_multiple_of(3);
                if smokes {
                    self.fx
                        .smoke(at, thick * 0.7, if fire { 0.85 } else { 0.3 }, dt);
                }
                if fire {
                    // A sheet is a whole fire, as big as the building feeds.
                    let blaze = if self.fx.sheets() {
                        (0.4 + 0.1 * look.size().min_element() + 0.3 * damage).min(1.0)
                    } else {
                        0.45
                    };
                    self.fx.flames(at - Vec3::Y * 0.15, blaze, dt);
                    self.fx.embers(at, 0.3, 2.5 * dt);
                }
            }
            if fire {
                // The fire lights the ground round the building, the wider
                // the bigger it is and the harder it burns.
                let burning = (BURNS_BELOW - look.hp) / BURNS_BELOW;
                let reach = FIRE_LIGHT_REACH + look.size().length() * 0.5 * (1.0 + burning);
                let at = up(centre, look.base + look.top * 0.7);
                self.fx.fire_light(at, reach, 1.15 + 0.35 * burning);
                // A burning building chars the ground under and round it.
                if self.fx.mark_chance(dt * 1.5) {
                    let off = Vec2::new(
                        self.fx.mark_between(-1.0, 1.0),
                        self.fx.mark_between(-1.0, 1.0),
                    ) * look.size()
                        * 0.45;
                    self.fx.stamp_with(
                        StampKind::Scorch,
                        up(centre + off, look.base),
                        Vec2::X,
                        0.7 + look.size().min_element() * 0.12,
                        0.35 + 0.3 * burning,
                    );
                }
            }
        }
        for f in &self.falls {
            let age = self.time - f.born - COLLAPSE_SECONDS * 0.5;
            if !(0.0..SMOULDER_SECONDS).contains(&age) || over_water(f.look.role) {
                continue;
            }
            let at = up(f.look.centre(), f.look.base + 0.4);
            if !visible(at, 3.0) {
                continue;
            }
            let thick = 0.7 * (1.0 - age / SMOULDER_SECONDS);
            self.fx.smoke(at, thick * 0.7, 0.8, dt);
            if f.look.stuff.style == Style::Timber && age < SMOULDER_SECONDS * 0.4 {
                self.fx.flames(at, 0.4, dt);
            }
        }
    }

    /// Start a frame `dt` seconds after the last; `ground` is the height
    /// of the ground at a point.
    pub fn advance(&mut self, dt: f32, ground: impl Fn(Vec2) -> f32) {
        self.time += dt;
        self.dt = dt.min(MAX_DT);
        let now = self.time;
        self.pits.retain(|p| now - p.since < PIT_LIFE);
        self.chips.retain_mut(|c| {
            if let Some(rest) = c.rest {
                return now - rest < CHIP_LIFE;
            }
            c.vy -= GRAVITY * dt;
            c.pos += c.vel * dt;
            c.y += c.vy * dt;
            c.facing = c.facing.rotate(Vec2::from_angle(c.spin * dt));
            let floor = ground(c.pos);
            if c.y <= floor {
                c.y = floor;
                if c.vy < -1.5 {
                    // One small bounce, then it lies.
                    c.vy = -c.vy * 0.3;
                    c.vel *= 0.4;
                    c.spin *= 0.5;
                } else {
                    c.rest = Some(now);
                }
            }
            true
        });
        self.stuck.retain(|s| now - s.born < STUCK_SECONDS);
        // Shots that came down land; fire-pots trail smoke.
        let mut k = 0;
        while k < self.shots.len() {
            let s = self.shots[k];
            let t = (now - s.born) / s.flight;
            if t < 1.0 {
                if s.kind == Kind::Fire && !self.fx.sheets() {
                    let (pos, y) = s.at(0, t);
                    self.fx.trail(up(pos, y), self.dt);
                }
                k += 1;
                continue;
            }
            self.shots.swap_remove(k);
            // The shot that brought it down lands on it as it starts down.
            let fell = (self.falls.iter()).find(|f| f.look.handle == s.structure);
            let Some(look) = self.look(s.structure).copied().or(fell.map(|f| f.look)) else {
                continue;
            };
            self.land_shots(&look, (s.kind, s.missile), |a| (s.at(a, 1.0), s.way(a)));
            self.noise(s.kind.sound(), s.ends[0].0);
        }
        // Collapsing buildings throw up dust as they go down.
        for f in 0..self.falls.len() {
            let Fall {
                look, born, burst, ..
            } = self.falls[f];
            if now < born || now - born >= COLLAPSE_SECONDS {
                continue;
            }
            if !burst {
                self.falls[f].burst = true;
                self.collapse(look);
            }
            self.falling(&look);
        }
        self.spans.advance(now, |at| self.fx.splash(at, 1.3));
        // (A bridge's pieces are `spans`: its fall is no more than the word
        // for them to let go, and must not crowd out what lies in ruins.)
        self.falls.retain(|f| {
            let lasts = match f.look.role {
                Role::Bridge => SPAN_FELL,
                _ => COLLAPSE_SECONDS + RUBBLE_SECONDS,
            };
            now - f.born < lasts
        });
        self.settle_rows();
        self.jolts.retain(|j| now - j.at < JOLT_SECONDS);
    }

    /// The sounds of the frames since this was last called.
    pub fn drain_noises(&mut self) -> impl Iterator<Item = Noise> + '_ {
        self.noises.drain(..)
    }

    fn jolt_of(&self, h: StructureHandle) -> Option<&Jolt> {
        self.jolts.iter().find(|j| j.handle == h)
    }

    /// Whether a blow is still shaking building `h`.
    pub fn shaking(&self, h: StructureHandle) -> bool {
        self.jolt_of(h)
            .is_some_and(|j| self.time - j.at < JOLT_SECONDS)
    }

    /// How far building `h` is shaken off its place now, along the ground
    /// and up.
    pub fn jolt(&self, h: StructureHandle) -> (Vec2, f32) {
        let Some(j) = self.jolt_of(h) else {
            return (Vec2::ZERO, 0.0);
        };
        let t = ((self.time - j.at) / JOLT_SECONDS).min(1.0);
        // Pushed along the blow, then rocking back and settling.
        let rock = (t * 3.0 * TAU).cos() * (1.0 - t) * (1.0 - t);
        (j.dir * (j.strength * rock), -j.strength * 0.3 * rock.abs())
    }

    /// How white building `h`'s health bar shows from a fresh blow, 0 to 1.
    pub fn flash(&self, h: StructureHandle) -> f32 {
        self.jolt_of(h)
            .map_or(0.0, |j| (1.0 - (self.time - j.at) / FLASH_SECONDS).max(0.0))
    }

    /// Seconds since regiment `h` last struck a building, if it has.
    pub fn since_struck(&self, h: RegimentHandle) -> Option<f32> {
        let (s, at) = self.struck.get(h.index as usize).copied().flatten()?;
        (s == h).then_some(self.time - at)
    }

    /// Whether regiment `h` loosed at a building lately: its archers keep
    /// shooting.
    pub fn shooting(&self, h: RegimentHandle) -> bool {
        self.since_struck(h).is_some_and(|t| t < SHOOTING_SECONDS)
    }

    /// How far regiment `h`'s front rank has closed to the wall (0 to 1),
    /// stepping it on by `dt` toward closed while `at_wall`.
    pub fn lean(&mut self, h: RegimentHandle, at_wall: bool, dt: f32) -> f32 {
        let Some(l) = self.lean.get_mut(h.index as usize) else {
            return 0.0;
        };
        let step = LEAN_RATE * dt;
        *l = if at_wall {
            (*l + step).min(1.0)
        } else {
            (*l - step).max(0.0)
        };
        *l
    }

    /// Forget where regiment `h`'s soldiers swung, before this frame's
    /// swings at building `at` are noted.
    pub fn untouch(&mut self, h: RegimentHandle, at: StructureHandle) {
        if let Some(t) = self.touches.get_mut(h.index as usize) {
            *t = Some(Touches {
                by: h,
                at,
                points: [Vec2::ZERO; TOUCHES],
                n: 0,
            });
        }
    }

    /// A soldier of regiment `h` swings at the wall at `p`.
    pub fn touch(&mut self, h: RegimentHandle, p: Vec2) {
        if let Some(Some(t)) = self.touches.get_mut(h.index as usize)
            && t.by == h
            && usize::from(t.n) < TOUCHES
        {
            t.points[usize::from(t.n)] = p;
            t.n += 1;
        }
    }

    /// Fallen buildings' models still sinking.
    pub fn sinking(&self) -> impl Iterator<Item = Sinking> + '_ {
        let now = self.time;
        self.falls.iter().filter_map(move |f| {
            let model = f.look.model?;
            // Standing until its last shot lands.
            let t = ((now - f.born) / COLLAPSE_SECONDS).max(0.0);
            // A wall knocked over lies where it fell, half in the ground.
            let lies = f.look.role == Role::Wall && gc_render::Renderer::realistic();
            if t >= 1.0 && !lies {
                return None;
            }
            let t = t.min(1.0);
            // Slow to give, then gone in a rush, shuddering as it goes. A
            // toppling one tips over first (slowly, then faster) and sinks
            // when it nearly lies.
            let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
            let (down, tip) = match f.topple {
                Some(_) => {
                    let u = (t / TOPPLE_SHARE).min(1.0);
                    (
                        smooth(((t - SINK_FROM) / (1.0 - SINK_FROM)).clamp(0.0, 1.0)),
                        u * u,
                    )
                }
                None => (smooth(t), 0.0),
            };
            let sunk = self.sunk(f);
            let going = if now < f.born { 0.0 } else { 1.0 - t };
            let shudder = (now * 41.0).sin() * 0.06 * going;
            let across = Vec2::new((now * 37.0).cos(), (now * 29.0).sin()) * shudder;
            Some(Sinking {
                building: f.look.building,
                finished: f.look.finished,
                model,
                going: now >= f.born,
                pos: f.look.centre() + across,
                facing: f.look.facing,
                lift: f.look.lift
                    - if lies {
                        0.08 + sunk
                    } else {
                        f.look.top * 1.05 * down
                    },
                colour: f.look.colour,
                tip,
                way: f.topple.unwrap_or(Vec2::ZERO),
            })
        })
    }

    /// How far what is left of `f` has sunk into the ground, 0 to 1.
    fn sunk(&self, f: &Fall) -> f32 {
        let left = f.born + COLLAPSE_SECONDS + RUBBLE_SECONDS - self.time;
        (1.0 - left / RUBBLE_SINK).clamp(0.0, 1.0)
    }

    /// Whether any of a bridge came down just now.
    pub fn span_falling(&self) -> bool {
        self.falls
            .iter()
            .any(|f| over_water(f.look.role) && self.time - f.born < SPAN_FELL)
    }

    /// When the bridge tile that came down nearest `p` just now lets go, and
    /// its side's colour, if one did.
    pub fn span_fell(&self, p: Vec2) -> Option<(f32, [u8; 3])> {
        let apart = |f: &&Fall| f.look.centre().distance_squared(p);
        (self.falls.iter())
            .filter(|f| f.look.role == Role::Bridge && self.time - f.born < SPAN_FELL)
            .filter(|f| apart(f) < SPAN_NEAR * SPAN_NEAR)
            .min_by(|a, b| apart(a).total_cmp(&apart(b)))
            .map(|f| (f.born, f.look.colour))
    }

    /// The siege's time, in seconds: it stands still behind the menu.
    pub fn time(&self) -> f32 {
        self.time
    }

    /// Note which fallen walls have a neighbour in the line down as well:
    /// their stumps settle low, and stay so.
    fn settle_rows(&mut self) {
        let down = |f: &Fall| f.look.role == Role::Wall && self.time >= f.born;
        for k in 0..self.falls.len() {
            let f = &self.falls[k];
            if f.row_from.is_some() || !down(f) {
                continue;
            }
            let near = |o: &Fall| {
                let apart = o.look.centre().distance(f.look.centre());
                down(o) && (0.1..1.6).contains(&apart)
            };
            if self.falls.iter().any(near) {
                self.falls[k].row_from = Some(self.time);
            }
        }
    }

    /// Every building down or coming down, for the ones that break into
    /// pieces of their own (`wreck.rs`).
    pub fn wreckage(&self) -> impl Iterator<Item = Wreckage<'_>> + '_ {
        self.falls.iter().map(|f| {
            let age = self.time - f.born;
            let settled = |from: f32| ((self.time - from) / ROW_SETTLES).clamp(0.0, 1.0);
            // The river takes a dam's stones.
            let washed = match f.look.role {
                Role::Dam => ((age - DAM_WASHES.0) / DAM_WASHES.1).clamp(0.0, 1.0),
                _ => 0.0,
            };
            Wreckage {
                in_a_row: f.row_from.map_or(0.0, settled),
                look: &f.look,
                age,
                way: f.topple,
                sunk: self.sunk(f).max(washed),
                seed: f.seed,
            }
        })
    }

    /// The buildings that gave way since this was last called.
    pub fn take_downs(&mut self) -> Vec<Look> {
        std::mem::take(&mut self.downs)
    }

    /// The Brood's buildings that grew up since this was last called.
    pub fn take_grown(&mut self) -> Vec<Look> {
        std::mem::take(&mut self.grown)
    }

    /// Where each burning shot is in the air, on the map and its height, but
    /// for those whose missile trails fire of its own.
    pub fn burning(&self) -> impl Iterator<Item = (Vec2, f32)> {
        let fires = self.shots.iter().filter(|s| s.kind == Kind::Fire);
        fires
            .filter(|s| s.missile.is_light())
            .map(|s| s.at(0, ((self.time - s.born) / s.flight).clamp(0.0, 1.0)))
    }

    /// Draw the chunks, shots, stuck arrows and rubble, as boxes; `ground`
    /// is the height of the ground at a point. Adds nothing past `limit`
    /// boxes in `out`.
    pub fn push(
        &mut self,
        ground: impl Fn(Vec2) -> f32,
        wakes: &mut Vec<gc_render::Ribbon>,
        limit: usize,
        mut art: Option<&mut Art>,
        out: &mut Vec<BoxInstance>,
    ) {
        let limit = limit.max(out.len());
        let now = self.time;
        for s in &self.shots {
            let t = ((now - s.born) / s.flight).clamp(0.0, 1.0);
            let own = (art.as_deref_mut())
                .filter(|_| self.fx.sheets())
                .and_then(|art| Some((art.props.missiles[s.missile as usize]?, art)));
            if let Some((model, art)) = own {
                for k in 0..s.kind.throws(s.missile) {
                    let place = |t: f32| {
                        let (at, y) = s.at(k, t.clamp(0.0, 1.0));
                        up(at, y)
                    };
                    (s.missile).draw(art, model, place, t, &ground, s.way(k), now * 9.0);
                    let back = |ago: f32| place(t - ago / s.flight);
                    wakes.extend(s.missile.fly(&mut self.fx, back, now, self.dt));
                }
                continue;
            }
            let (size, color, facing) = match s.kind {
                Kind::Arrows => (ARROW_SIZE, ARROW_COLOR, s.way(0)),
                Kind::Fire => ([0.22, 0.22, 0.3], [74, 52, 40, 0], s.way(0)),
                _ => (
                    [0.42, 0.38, 0.42],
                    [96, 92, 86, 0],
                    Vec2::from_angle(now * 9.0),
                ),
            };
            for k in 0..s.kind.count() {
                let (pos, y) = s.at(k, t);
                let floor = ground(pos);
                if let Some(art) = art.as_deref_mut()
                    && let Some(model) = match s.kind {
                        Kind::Arrows => art.props.arrow,
                        Kind::Fire => art.props.missiles[Missile::FirePot as usize],
                        _ => None,
                    }
                {
                    let prop = Prop {
                        facing: s.way(k),
                        pitch: if s.kind == Kind::Arrows {
                            s.pitch(k, t)
                        } else {
                            0.0
                        },
                        lift: y - floor,
                        ..Prop::at(pos)
                    };
                    if props::put(art, model, prop, floor) {
                        continue;
                    }
                }
                out.push(BoxInstance {
                    pos: pos.to_array(),
                    facing: facing.to_array(),
                    size,
                    color,
                    lift: y - floor,
                });
            }
        }
        for a in &self.stuck {
            if let Some(art) = art.as_deref_mut()
                && let Some(model) = art.props.arrow
            {
                // Its head is in the wall.
                let out_of_it = ARROW_SIZE[2] * (ARROW_OUT - 0.5);
                let at = a.pos - a.dir * (out_of_it * ARROW_DOWN.cos());
                let prop = Prop {
                    facing: a.dir,
                    pitch: -ARROW_DOWN,
                    lift: a.y + out_of_it * ARROW_DOWN.sin() - ground(at),
                    still: true,
                    ..Prop::at(at)
                };
                if props::put(art, model, prop, ground(at)) {
                    continue;
                }
            }
            out.push(BoxInstance {
                pos: a.pos.to_array(),
                facing: a.dir.to_array(),
                size: ARROW_SIZE,
                color: ARROW_COLOR,
                lift: a.y - ground(a.pos),
            });
        }
        for c in &self.chips {
            // One lying still is on the ground already.
            let lift = match c.rest {
                Some(rest) => {
                    -c.size * ((now - rest - (CHIP_LIFE - CHIP_SINK)) / CHIP_SINK).max(0.0)
                }
                None => c.y - ground(c.pos),
            };
            if let Some(art) = art.as_deref_mut()
                // One of the three shapes of its stuff, the same each frame.
                && let Some(model) = art.props.chips[c.style as usize][c.size.to_bits() as usize % 3]
            {
                let prop = Prop {
                    facing: c.facing,
                    // The model's origin is its middle.
                    lift: lift + c.size * 0.35,
                    scale: c.size / props::CHIP_LENGTH,
                    ..Prop::at(c.pos)
                };
                if props::put(art, model, prop, ground(c.pos)) {
                    continue;
                }
            }
            out.push(BoxInstance {
                pos: c.pos.to_array(),
                facing: c.facing.to_array(),
                size: [c.size, c.size * 0.7, c.size * 0.9],
                color: c.colour,
                lift,
            });
        }
        for f in &self.falls {
            // (What it broke into lies there instead.)
            let own = (art.as_ref()).and_then(|a| a.wreck(f.look.building, f.look.finished));
            if own.is_none() && !over_water(f.look.role) {
                self.rubble(f, |at, k, b| {
                    let model = (art.as_deref())
                        .and_then(|a| a.props.chips[f.look.stuff.style as usize][k % 3]);
                    let Some((art, model)) = art.as_deref_mut().zip(model) else {
                        out.push(b);
                        return;
                    };
                    // Chips of its stuff: small, so more of them for a box.
                    for n in 0..RUBBLE_CHIPS {
                        let r = |axis| hash(f.seed, (k * RUBBLE_CHIPS + n) as u32, axis);
                        let at = at + Vec2::new(r(4), r(5)) * b.size[0] * 0.7;
                        let size = b.size[0] * (0.45 + 0.2 * r(6));
                        let prop = Prop {
                            facing: Vec2::from_angle(r(7) * PI),
                            // The model's origin is its middle.
                            lift: b.lift + b.size[1] * 0.5,
                            scale: size / props::CHIP_LENGTH,
                            ..Prop::at(at)
                        };
                        props::put(art, model, prop, ground(at));
                    }
                });
            }
        }
        out.truncate(limit);
    }

    /// A fallen building's rubble, once its model is half sunk: a heap,
    /// smouldering at first, that sinks away in the end.
    /// `piece` takes each box of it, with its place and number.
    fn rubble(&self, f: &Fall, mut piece: impl FnMut(Vec2, usize, BoxInstance)) {
        let age = self.time - f.born - COLLAPSE_SECONDS * 0.5;
        if age < 0.0 {
            return;
        }
        let sink = ((age - (RUBBLE_SECONDS - RUBBLE_SINK)) / RUBBLE_SINK).clamp(0.0, 1.0);
        let look = &f.look;
        let size = look.size();
        let n = (look.area() * 1.2).clamp(8.0, 30.0) as usize;
        for k in 0..n {
            let r = |axis| hash(f.seed, k as u32, axis) * 0.5 + 0.5;
            let at = look.min + Vec2::new(r(0), r(1)) * size;
            // Higher in the middle.
            let middle = 1.0
                - ((at - look.centre()) / (size * 0.5).max(Vec2::ONE))
                    .length()
                    .min(1.0);
            let w = 0.35 + r(2) * 0.7;
            let h = (0.2 + middle * (look.top * 0.18).min(1.2)) * (1.0 - sink);
            let box_ = BoxInstance {
                pos: at.to_array(),
                facing: Vec2::from_angle(r(3) * TAU).to_array(),
                size: [w, h.max(0.02), w * 0.8],
                color: look.stuff.colours[k % 3],
                lift: -0.05 - 0.3 * sink,
            };
            piece(at, k, box_);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn chip(
        &mut self,
        pos: Vec2,
        y: f32,
        vel: Vec2,
        vy: f32,
        size: f32,
        (style, colour): (Style, [u8; 4]),
        spin: f32,
    ) {
        let chip = Chip {
            style,
            pos,
            y,
            vel,
            vy,
            size,
            colour,
            facing: Vec2::from_angle(self.roll() * PI),
            spin,
            rest: None,
        };
        let k = self.pick(MAX_CHIPS);
        push_capped(&mut self.chips, MAX_CHIPS, k, chip);
    }

    /// A value in [-1, 1), different each call.
    fn roll(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }

    /// One of `0..n`, different each call.
    fn pick(&mut self, n: usize) -> usize {
        (((self.roll() + 1.0) * 0.5 * n as f32) as usize).min(n.saturating_sub(1))
    }
}

/// Add `look`, and let the oldest of more than [`MAX_FALLS`] go.
fn push_latest(to: &mut Vec<Look>, look: Look) {
    to.push(look);
    if to.len() > MAX_FALLS {
        to.remove(0);
    }
}

/// Add `item` to `pool`, or once it holds `cap`, put it in place of item
/// `k` (one chosen at random).
fn push_capped<T>(pool: &mut Vec<T>, cap: usize, k: usize, item: T) {
    if pool.len() < cap {
        pool.push(item);
    } else {
        pool[k] = item;
    }
}

/// A stable value in [-1, 1) per seed, item and axis.
fn hash(seed: u32, k: u32, axis: u32) -> f32 {
    crate::spread_hash(seed, k as usize, axis)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handle(index: u32) -> StructureHandle {
        StructureHandle {
            index,
            generation: 1,
        }
    }

    fn regiment(index: u32) -> RegimentHandle {
        RegimentHandle {
            index,
            generation: 1,
        }
    }

    fn look(h: StructureHandle, hp: f32) -> Look {
        Look {
            handle: h,
            building: 0,
            min: Vec2::new(10.0, 10.0),
            max: Vec2::new(14.0, 13.0),
            base: 0.0,
            top: 3.0,
            model: Some(2),
            lift: 0.0,
            facing: Vec2::Y,
            owner: 1,
            colour: [200, 0, 0],
            stuff: stuff(Some(Faction::EmberClans), Armour::Structure),
            role: Role::Housing,
            finished: true,
            hp,
            takes_fire: true,
            part: crate::ambient::town::Part::None,
        }
    }

    fn blade(at: Vec2) -> Attacker {
        Attacker {
            handle: regiment(3),
            at,
            ground: 0.0,
            kind: Kind::Blade,
            missile: Missile::Arrow,
            frontage: 4.0,
            seen: true,
        }
    }

    fn flat(_: Vec2) -> f32 {
        0.0
    }

    fn shards(s: &mut Siege) -> Vec<Particle> {
        let mut all = s.take_particles();
        all.retain(|p| p.shape == gc_render::Shape::Shard);
        all
    }

    /// How many of `ps` glow (fire, sparks, shards, ghost-lights).
    fn additive(ps: &[Particle]) -> usize {
        ps.iter()
            .filter(|p| p.flags & gc_render::particle_flags::ADDITIVE != 0)
            .count()
    }

    #[test]
    fn each_wall_twist_shows_and_sounds_and_a_crowd_does_not_repeat_it() {
        let mut s = Siege::new(8);
        let h = handle(0);
        s.remember(look(h, 1.0));
        let front = Some(Vec2::new(12.0, 16.0));
        // A stone drops from the wall top onto the front.
        s.twisted(h, WallTwist::Stones, front);
        assert_eq!(s.chips.len(), 1);
        assert_eq!(s.chips[0].y, 3.0);
        assert_eq!(s.drain_noises().next().map(|n| n.sound), Some(Sound::Stone));
        let _ = s.take_particles();
        // Thorns throw flecks; a second blow at once shows nothing more.
        s.twisted(h, WallTwist::Thorns, front);
        assert!(!s.take_particles().is_empty());
        s.twisted(h, WallTwist::Thorns, front);
        assert!(s.take_particles().is_empty());
        assert_eq!(s.drain_noises().count(), 1);
        // A song rings the tile; a mended tile glows.
        let (song, tomb) = (handle(1), handle(2));
        s.remember(look(song, 1.0));
        s.remember(look(tomb, 1.0));
        s.twisted(song, WallTwist::Sings, front);
        let made = s.take_particles();
        assert!(made.iter().any(|p| p.shape == gc_render::Shape::Ring));
        s.twisted(tomb, WallTwist::Mends, None);
        let made = s.take_particles();
        assert!(made.iter().any(|p| p.shape == gc_render::Shape::Glow));
        let sounds: Vec<_> = s.drain_noises().map(|n| n.sound).collect();
        assert_eq!(sounds, [Sound::Hum, Sound::Chime]);
        // An unknown wall shows nothing.
        s.twisted(handle(5), WallTwist::Sings, front);
        assert!(s.take_particles().is_empty());
    }

    #[test]
    fn a_blow_shakes_the_building_and_chips_fly_off_toward_the_attacker() {
        let mut s = Siege::new(8);
        let h = handle(0);
        s.remember(look(h, 1.0));
        s.struck(h, blade(Vec2::new(12.0, 16.0)));
        assert!(s.flash(h) > 0.9);
        // A small blow throws splinters and dust, no chunks.
        assert!(s.chips.is_empty());
        let made = shards(&mut s);
        assert!(!made.is_empty());
        assert!(
            made.iter().all(|p| p.vel.z > 0.0),
            "back toward the attacker"
        );
        assert_eq!(
            s.drain_noises().next().map(|n| n.sound),
            Some(Sound::WallHit)
        );
        s.advance(0.05, flat);
        assert_ne!(s.jolt(h), (Vec2::ZERO, 0.0));
        // It settles.
        for _ in 0..100 {
            s.advance(0.05, flat);
        }
        assert_eq!(s.jolt(h), (Vec2::ZERO, 0.0));
        assert_eq!(s.flash(h), 0.0);
    }

    #[test]
    fn a_heavy_blow_knocks_chunks_off_that_lie_then_go() {
        let mut s = Siege::new(8);
        let h = handle(0);
        s.remember(look(h, 1.0));
        let mut ram = blade(Vec2::new(12.0, 16.0));
        ram.kind = Kind::Ram;
        s.struck(h, ram);
        assert_eq!(s.chips.len(), 3);
        for _ in 0..100 {
            s.advance(0.05, flat);
        }
        assert!(s.chips.iter().all(|c| c.rest.is_some() && c.y == 0.0));
        for _ in 0..200 {
            s.advance(0.05, flat);
        }
        assert!(s.chips.is_empty());
    }

    #[test]
    fn a_blow_lands_where_the_soldiers_swung() {
        let mut s = Siege::new(8);
        let h = handle(0);
        s.remember(look(h, 1.0));
        let a = blade(Vec2::new(12.0, 16.0));
        s.untouch(a.handle, h);
        s.touch(a.handle, Vec2::new(11.0, 13.0));
        s.struck(h, a);
        let near = |p: &Particle| (p.pos.x - 11.0).abs() < 0.01 && (p.pos.z - 13.15).abs() < 0.01;
        let made = shards(&mut s);
        assert!(!made.is_empty() && made.iter().all(near));
        // Swings noted at another building's wall don't count here.
        let other = handle(1);
        s.remember(look(other, 1.0));
        s.untouch(a.handle, h);
        s.touch(a.handle, Vec2::new(11.0, 13.0));
        s.struck(other, a);
        assert!(!shards(&mut s).iter().any(near));
    }

    #[test]
    fn the_killing_shot_lands_before_the_building_goes_down() {
        let mut s = Siege::new(8);
        let h = handle(0);
        s.remember(look(h, 1.0));
        let mut a = blade(Vec2::new(12.0, 30.0));
        a.kind = Kind::Boulder;
        s.struck(h, a);
        s.fallen(h);
        let _ = s.drain_noises().count();
        // Still standing while the stone flies; nothing piles up while
        // paused.
        for _ in 0..20 {
            s.advance(0.0, flat);
        }
        assert!(s.take_particles().is_empty());
        assert_eq!(s.sinking().next().map(|f| f.lift), Some(0.0));
        assert!(s.drain_noises().next().is_none());
        for _ in 0..60 {
            s.advance(0.05, flat);
        }
        let heard: Vec<_> = s.drain_noises().map(|n| n.sound).collect();
        assert!(heard.contains(&Sound::Impact) && heard.contains(&Sound::Collapse));
        assert!(s.sinking().next().is_some_and(|f| f.lift < 0.0));
    }

    #[test]
    fn a_volley_flies_to_the_wall_and_lands_there() {
        let mut s = Siege::new(8);
        let h = handle(0);
        s.remember(look(h, 1.0));
        let mut a = blade(Vec2::new(12.0, 30.0));
        a.kind = Kind::Arrows;
        s.struck(h, a);
        assert!(s.shooting(a.handle));
        assert_eq!(s.shots.len(), 1);
        assert!(s.chips.is_empty(), "not there yet");
        let mut out = Vec::new();
        s.push(flat, &mut Vec::new(), 1000, None, &mut out);
        assert_eq!(out.len(), ARROWS_PER_VOLLEY);
        for _ in 0..30 {
            s.advance(0.05, flat);
        }
        assert!(s.shots.is_empty());
        // They stay in the timber.
        assert_eq!(s.stuck.len(), ARROWS_PER_VOLLEY);
        assert!(s.drain_noises().any(|n| n.sound == Sound::Arrows));
        s.advance(STUCK_SECONDS, flat);
        assert!(s.stuck.is_empty());
        for _ in 0..30 {
            s.advance(0.05, flat);
        }
        assert!(!s.shooting(a.handle));
    }

    #[test]
    fn a_ram_stands_its_own_length_from_the_wall_and_men_step_up_to_it() {
        let s = Siege::new(8);
        let wall = look(handle(0), 1.0);
        let edge = Vec2::new(12.0, wall.max.y);
        // Driven too close, the ram is drawn back; too far, up to the wall.
        for gap in [1.0, 3.5] {
            let ram = s.stand_at(&wall, edge + Vec2::Y * gap, Vec2::NEG_Y, 1.0, 2.0, 0.0);
            assert!((ram.pos.distance(edge) - 2.0).abs() < 1e-4, "{ram:?}");
            assert_eq!(ram.swing, Some(edge));
        }
        let man = |gap| s.stand_at(&wall, edge + Vec2::Y * gap, Vec2::NEG_Y, 1.0, 0.0, 0.0);
        assert!((man(2.0).pos.distance(edge) - WALL_GAP).abs() < 1e-4);
        assert!((man(0.2).pos.distance(edge) - 0.2).abs() < 1e-4);
        assert_eq!(man(6.0).swing, None);
    }

    #[test]
    fn arrows_do_not_hang_in_the_air_over_a_fallen_building() {
        let mut s = Siege::new(8);
        let h = handle(0);
        s.remember(look(h, 1.0));
        let mut a = blade(Vec2::new(12.0, 16.0));
        a.kind = Kind::Arrows;
        a.seen = false;
        s.struck(h, a);
        assert_eq!(s.stuck.len(), ARROWS_PER_VOLLEY);
        s.fallen(h);
        assert!(s.stuck.is_empty());
        // Shots landing while it goes down stick in nothing.
        s.struck(h, a);
        assert!(s.stuck.is_empty());
    }

    #[test]
    fn a_building_smokes_once_hurt_and_burns_once_badly_hurt() {
        let mut s = Siege::new(8);
        let h = handle(0);
        let count = |s: &mut Siege, hp: f32| {
            s.remember(look(h, hp));
            s.advance(0.5, flat);
            let _ = s.take_particles();
            s.emit_damage([h].into_iter(), |_, _| true);
            let made = s.take_particles();
            (made.len(), additive(&made))
        };
        assert_eq!(count(&mut s, 0.9), (0, 0));
        let (smoke, fire) = count(&mut s, 0.5);
        assert!(smoke > 0 && fire == 0);
        let (more, fire) = count(&mut s, 0.1);
        assert!(more > smoke && fire > 0);
        // None for a building the camera does not see.
        s.emit_damage([h].into_iter(), |_, _| false);
        assert!(s.take_particles().is_empty());
    }

    #[test]
    fn a_wall_topples_along_the_last_blow_then_sinks_and_a_house_only_sinks() {
        let mut s = Siege::new(8);
        let (wall, house) = (handle(0), handle(1));
        s.remember(Look {
            role: Role::Wall,
            ..look(wall, 0.9)
        });
        s.remember(look(house, 0.9));
        // The wall is struck from the south, so the blow travels north.
        s.struck(wall, blade(Vec2::new(12.0, 16.0)));
        let along = s.jolt_of(wall).expect("jolted").dir;
        s.fallen(wall);
        s.fallen(house);
        let tips = |s: &Siege| s.sinking().map(|f| f.tip).fold(0.0_f32, f32::max);
        assert_eq!(tips(&s), 0.0, "upright at first");
        let way = s
            .sinking()
            .find(|f| f.way != Vec2::ZERO)
            .expect("toppling")
            .way;
        assert!(way.dot(along) > 0.99, "falls the way the blow went");
        assert!(
            way.y < -0.99,
            "north, away from the attacker in the south: {way}"
        );
        assert_eq!(
            s.sinking().filter(|f| f.way == Vec2::ZERO).count(),
            1,
            "the house"
        );
        s.advance(COLLAPSE_SECONDS * TOPPLE_SHARE * 0.5, flat);
        let half = tips(&s);
        assert!(half > 0.1 && half < 0.9, "tipping: {half}");
        s.advance(COLLAPSE_SECONDS * TOPPLE_SHARE * 0.5 + 0.01, flat);
        assert!(tips(&s) > 0.99, "lying down");
        assert!(
            s.sinking()
                .filter(|f| f.way == Vec2::ZERO)
                .all(|f| f.tip == 0.0)
        );
    }

    #[test]
    fn a_walls_stump_settles_once_its_neighbour_is_down_and_a_dam_washes_away() {
        let mut s = Siege::new(8);
        let of = |n: u32, role, east: f32| {
            let l = look(handle(n), 0.9);
            Look {
                role,
                min: l.min + Vec2::X * east,
                max: l.min + Vec2::new(east + 1.0, 1.0),
                ..l
            }
        };
        for l in [
            of(0, Role::Wall, 0.0),
            of(1, Role::Wall, 1.0),
            of(2, Role::Dam, 9.0),
        ] {
            s.remember(l);
        }
        let row = |s: &Siege| s.wreckage().next().expect("the first wall").in_a_row;
        s.fallen(handle(0));
        s.fallen(handle(2));
        s.advance(1.0, flat);
        assert_eq!(row(&s), 0.0, "its neighbour stands");
        assert_eq!(s.wreckage().nth(1).expect("the dam").sunk, 0.0);
        s.fallen(handle(1));
        s.advance(0.1, flat);
        s.advance(ROW_SETTLES / 2.0, flat);
        assert!((0.3..0.7).contains(&row(&s)), "it settles, not jumps");
        s.advance(6.0, flat);
        assert_eq!(row(&s), 1.0);
        let sunk: Vec<f32> = s.wreckage().map(|w| w.sunk).collect();
        assert_eq!(sunk, [0.0, 1.0, 0.0], "only the dam's stones are gone");
    }

    #[test]
    fn a_fallen_building_sinks_then_lies_in_rubble_that_goes_in_the_end() {
        let mut s = Siege::new(8);
        let h = handle(0);
        s.remember(look(h, 0.1));
        s.fallen(h);
        assert!(s.drain_noises().any(|n| n.sound == Sound::Collapse));
        let first = s.sinking().next().expect("sinking");
        s.advance(1.0, flat);
        let later = s.sinking().next().expect("still sinking");
        assert!(later.lift < first.lift);
        s.advance(COLLAPSE_SECONDS, flat);
        assert_eq!(s.sinking().count(), 0);
        let mut out = Vec::new();
        s.push(flat, &mut Vec::new(), 10_000, None, &mut out);
        assert!(out.len() >= 8, "rubble");
        // A blow told after it fell finds nothing to hit.
        s.struck(h, blade(Vec2::new(12.0, 16.0)));
        assert!(s.jolts.is_empty());
        for _ in 0..100 {
            s.advance(1.0, flat);
        }
        assert!(s.falls.is_empty());
    }

    #[test]
    fn every_kind_of_building_falls_its_own_way() {
        let fall = |faction, armour| {
            let mut s = Siege::new(8);
            let h = handle(0);
            let mut l = look(h, 0.1);
            l.stuff = stuff(Some(faction), armour);
            s.remember(l);
            s.fallen(h);
            s.advance(0.1, flat);
            s.take_particles()
        };
        let clans = fall(Faction::EmberClans, Armour::Structure);
        let stone = fall(Faction::EmberClans, Armour::Fortified);
        let bones = fall(Faction::CarrionConcord, Armour::Structure);
        let crystal = fall(Faction::Choir, Armour::Structure);
        let shell = fall(Faction::Brood, Armour::Living);
        for made in [&clans, &stone, &bones, &crystal, &shell] {
            assert!(made.len() > 30, "{} particles", made.len());
        }
        // Timbers burn, crystal glitters, stone only throws dust and rock.
        assert!(additive(&clans) > additive(&stone));
        assert!(additive(&crystal) > additive(&stone));
        assert!(additive(&bones) > additive(&stone));
        assert_eq!(additive(&shell), 0);
    }

    #[test]
    fn the_front_rank_closes_to_the_wall_and_falls_back_smoothly() {
        let mut s = Siege::new(8);
        let r = regiment(2);
        assert!(s.lean(r, true, 0.1) > 0.0);
        let mut l = 0.0;
        for _ in 0..20 {
            l = s.lean(r, true, 0.1);
        }
        assert_eq!(l, 1.0);
        assert!(s.lean(r, false, 0.1) < 1.0);
    }

    #[test]
    fn kinds_follow_the_unit() {
        assert_eq!(Kind::of(false, Breaker::Regiment), Kind::Blade);
        assert_eq!(Kind::of(false, Breaker::Siege), Kind::Ram);
        assert_eq!(Kind::of(true, Breaker::Regiment), Kind::Arrows);
        assert_eq!(Kind::of(true, Breaker::Siege), Kind::Boulder);
        assert_eq!(Kind::of(true, Breaker::Artillery), Kind::Fire);
    }
}
