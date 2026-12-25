//! The deterministic Grubcraft simulation.
//!
//! Rules this crate lives by (see `docs/10-architecture.md`):
//! - No floating point. Use `gc_fixed`. Enforced by `tests/no_floats.rs`.
//! - No OS access: no clock, files, threads or randomness from outside. `no_std`.
//! - No heap allocation inside [`World::tick`]. All storage is reserved when the
//!   world is created. Enforced by `tests/no_alloc_in_tick.rs`.
//! - Iterate in index order; never iterate a hash map.

#![no_std]
// Float maths through inferred types or literals, which the token check in
// `tests/no_floats.rs` can miss. Test modules may use floats as a reference.
#![cfg_attr(not(test), deny(clippy::float_arithmetic))]

extern crate alloc;

use alloc::vec::Vec;

pub mod abilities;
#[cfg(test)]
mod ability_tests;
pub mod arrange;
pub mod blueprints;
pub mod bodies;
pub mod breaches;
pub mod bridges;
pub mod brigades;
#[cfg(test)]
mod camp_sim_tests;
pub mod camps;
pub mod champions;
pub mod chords;
pub mod clearing;
pub mod combat;
pub mod companies;
pub mod conquest;
pub mod council;
pub mod deploy;
pub mod drawn;
pub mod drops;
pub mod economy;
pub mod events;
pub mod evolve;
#[cfg(test)]
mod faction_tests;
#[cfg(test)]
mod field_hero_tests;
pub mod fieldworks;
pub mod fire;
pub mod flood;
pub mod fork;
pub mod formation;
pub mod gates;
pub mod generals;
pub mod gut_fog;
#[cfg(test)]
mod hamlet_sim_tests;
pub mod hamlets;
mod hash;
#[cfg(test)]
mod hero_tests;
pub mod heroes;
pub mod honor;
pub mod ice;
pub mod items;
pub mod larvae;
pub mod lines;
pub mod manning;
pub mod moats;
pub mod morale;
pub mod nav;
pub mod omens;
pub mod orders;
mod passages;
pub mod pleas;
pub mod power;
pub mod powers;
#[cfg(test)]
mod prisoner_tests;
pub mod prisoners;
pub mod production;
pub mod ramps;
mod regiments;
pub mod reinforce;
pub mod relations;
mod remembered;
pub mod research;
pub mod rivers;
mod room;
pub mod scenario;
pub mod shrines;
pub mod siege;
mod siege_beats;
pub mod siege_kit;
#[cfg(test)]
mod siege_tests;
pub mod sites;
pub mod sky;
pub mod stances;
pub mod standards;
#[cfg(test)]
mod standards_tests;
mod state;
#[cfg(test)]
mod steer_tests;
pub mod steering;
pub mod structures;
pub mod terrain;
#[cfg(test)]
mod test_util;
pub mod titan;
#[cfg(test)]
mod titan_sim_tests;
pub mod tithe;
pub mod towers;
pub mod towns;
pub mod traps;
pub mod tricks;
pub mod twists;
pub mod veins;
pub mod verdict;
pub mod veterancy;
pub mod vision;
#[cfg(test)]
mod wait_tests;
pub mod walls;

pub use champions::Challenge;
use conquest::Conquest;
pub use conquest::{ConquestSetup, ConquestUnit};
pub use economy::{Bank, Economy, NodeSetup, NodeView, Resource, TradePost};
pub use events::Shooter;
pub use fire::Burn;
pub use fork::Standing;
pub use generals::General;
pub use hash::StateHasher;
pub use morale::MoraleState;
use powers::Cast;
pub use powers::{Meter, PowerEffect, PowerStats, PowerTarget};
pub use production::Production;
pub use regiments::{
    ABOUT_FACE_TICKS, Doing, Feedback, Order, RegimentHandle, RegimentView, Regiments, Waiting,
};
pub use research::{Research, ResearchStats};
pub use stances::Stances;
use structures::Work;
pub use structures::{
    BuildingId, BuildingStats, Refusal, StructureHandle, StructureView, Structures,
};
pub use terrain::{Cover, Flow, Footing, Ground, Growth, Terrain};
pub use verdict::{
    EXILE_TICKS, HEART_HOLD_TICKS, HEART_REACH, HEART_UNLOCK_TICKS, HEART_WAKES, HOLD_TICKS,
    HeartPace, HeartView, Verdict, Victories, Win,
};
pub use vision::Ambush;
pub use walls::WallRaise;

use champions::Champions;
use combat::Combat;
use deploy::{Deployment, Zone};
use events::Events;
use formation::MAX_MODELS;
use gc_fixed::{Angle, Fx, FxVec2, Pcg32};
use generals::Generals;
use nav::{Load, Nav};
use sky::SkyState;
pub use sky::{Air, Daylight, Sky, Spell, Weather, WeatherKind};
use vision::Vision;

/// The parts of the simulation's state, in the order [`World::state_hash`]
/// hashes them and [`World::system_hashes`] lists them.
pub const SYSTEMS: [&str; 15] = [
    "clock",
    "random streams",
    "unit stats",
    "regiments",
    "combat",
    "pathfinding",
    "vision",
    "deployment",
    "verdict",
    "champions",
    "generals",
    "structures",
    "economy",
    "production",
    "ground",
];

/// The simulation's rules version. Two builds with the same version play
/// the same commands out the same way, whatever else differs, so the
/// lobby lets them play together and a replay made on one plays as
/// recorded on the other. Bump it in any change that makes the golden
/// replays need blessing (`gc_replay/tests/goldens.rs` checks), with
/// `scripts/rules-bump.py`, which takes the next number free on main.
// scripts/rules-bump.py reads and sets this line as written.
pub const SIM_VERSION: u32 = 136;

/// A tile in a command, widened.
fn tile(t: (i16, i16)) -> (i32, i32) {
    (i32::from(t.0), i32::from(t.1))
}

/// Simulation ticks per second. One lockstep turn equals one tick.
pub const TICKS_PER_SECOND: u32 = 20;

/// Player slot index (0..=5 for the six lobby slots; more reserved for neutrals).
pub type PlayerId = u8;

/// Most parties (players, and later other factions) a match may have,
/// numbered from 0. Combat and sight keep one slot each (8-bit masks);
/// widening them is engine hook 8 (docs/18-ai.md). Regiments for a party
/// past this are refused.
pub const MAX_PARTIES: usize = 8;

/// The world's own parties (docs/47, choice 1): a match holds at most six
/// players, so the last two party slots belong to the Reach itself.
/// Creep camps' Titan-spawn fight every player, and never the Grubfolk.
pub const TITAN_SPAWN: PlayerId = 6;
/// The Grubfolk: hamlets' garrisons and mercenary companies between
/// contracts.
pub const GRUBFOLK: PlayerId = 7;
/// The most players a match with world parties may have.
pub const MAX_PLAYERS: usize = TITAN_SPAWN as usize;

/// Fixed capacities reserved when a match starts.
#[derive(Clone, Copy, Debug)]
pub struct Capacities {
    pub regiments: u32,
}

impl Capacities {
    /// The most regiments a match may reserve room for: far past any
    /// battle, and what anything reading a match from outside (a replay
    /// file) refuses beyond. One short of 65,536, so a regiment's index
    /// and an end marker both fit in 16 bits.
    pub const MAX_REGIMENTS: u32 = u16::MAX as u32;
}

/// The largest map a match may be on, in tiles a side: far past any battle
/// map, small enough that its grids' sizes can't overflow.
pub const MAX_MAP_TILES: u32 = 4096;

impl Default for Capacities {
    fn default() -> Self {
        // Warfield sizing from docs/10-architecture.md.
        Capacities { regiments: 1536 }
    }
}

/// Index of a regiment type in the match's unit table.
pub type UnitId = u16;

/// How heavy a regiment's soldiers are when two lines crush together
/// (docs/05-combat.md): swarms are light, cavalry and monsters heavy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Mass {
    Light = 0,
    #[default]
    Medium = 1,
    Heavy = 2,
}

impl Mass {
    pub const ALL: [Mass; 3] = [Mass::Light, Mass::Medium, Mass::Heavy];

    pub fn from_u8(v: u8) -> Option<Mass> {
        Mass::ALL.get(v as usize).copied()
    }

    pub fn name(self) -> &'static str {
        match self {
            Mass::Light => "light",
            Mass::Medium => "medium",
            Mass::Heavy => "heavy",
        }
    }

    /// How much a blow weighs when lines push (docs/05-combat.md, "Lines
    /// that push"): monsters and cavalry shove hardest, swarms least.
    pub fn heft(self) -> u64 {
        match self {
            Mass::Light => 1,
            Mass::Medium => 2,
            Mass::Heavy => 4,
        }
    }
}

/// How closely a regiment's soldiers stand (docs/05-combat.md, "Weapon
/// room"). The order changes the block's size, and with it how many arrows
/// find a mark, and how well each kind of weapon fights.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Formation {
    /// The unit's own spacing. Nothing changes.
    #[default]
    Line = 0,
    /// Closer ranks: +[`TIGHT_DEFENCE`] melee defence, but a denser target
    /// for arrows, and swinging weapons are cramped.
    Tight = 1,
    /// Spread out: fewer arrows hit, but gaps cost [`LOOSE_DEFENCE`] melee
    /// defence (not for swinging weapons, which want the room), and spears
    /// and shields lose their mutual support.
    Loose = 2,
    /// Shields locked (shielded regiments only): as Tight from the front,
    /// where arrows mostly glance off too, but no help on the flanks; it
    /// marches at half pace and can't charge.
    ShieldWall = 3,
    /// A marching column, at most [`COLUMN_FILES`] wide: it marches
    /// [`COLUMN_PACE_PERCENT`] of its pace and fits gates and bridges
    /// without narrowing, but can't charge and, strung out, loses
    /// [`COLUMN_DEFENCE`] melee defence.
    Column = 4,
    /// Cavalry's wedge ([`UnitStats::can_wedge`]), [`WEDGE_RANKS`] deep: a
    /// narrow point whose charge carries [`WEDGE_CHARGE_PERCENT`] of its
    /// bonus and ploughs in as much harder, but which loses
    /// [`WEDGE_DEFENCE`] melee defence in a standing fight.
    Wedge = 5,
}

/// Widest a column stands, in soldiers.
pub const COLUMN_FILES: u16 = 4;
/// Marching pace of a column, percent of the regiment's pace.
pub const COLUMN_PACE_PERCENT: i64 = 125;
/// Melee defence a regiment caught in column loses.
pub const COLUMN_DEFENCE: i32 = 10;
/// Ranks of a wedge: its frontage is its riders shared among them.
pub const WEDGE_RANKS: u16 = 3;
/// Charge bonus, and weight ploughing in, of a wedge, percent.
pub const WEDGE_CHARGE_PERCENT: u64 = 150;
/// Melee defence a wedge loses.
pub const WEDGE_DEFENCE: i32 = 10;

/// Melee defence a regiment gains in Tight order or a shield wall.
pub const TIGHT_DEFENCE: i32 = 10;
/// Percent of its own melee defence a disciplined regiment adds standing
/// still in Tight order or a shield wall (rounded down, at least 1).
pub const DISCIPLINE_PERCENT: i32 = 15;
/// Melee defence a regiment loses in Loose order (unless its weapons
/// need room to swing).
pub const LOOSE_DEFENCE: i32 = 10;
/// Damage, percent, swinging weapons deal from Tight order or a shield wall.
pub const CRAMPED_SWING_PERCENT: u64 = 80;
/// Damage, percent, spears and shields deal in Loose order.
pub const LOOSE_SUPPORT_PERCENT: u64 = 85;
/// Damage, percent, arrows do to a shield wall from the front.
pub const SHIELD_WALL_ARROW_PERCENT: u64 = 30;
/// Marching pace of a shield wall, percent of the regiment's speed.
pub const SHIELD_WALL_PACE_PERCENT: i32 = 50;
/// How much the second rank of a spear or pike regiment adds, percent of
/// a front-rank soldier's blow.
pub const SECOND_RANK_PERCENT: u64 = 50;

impl Formation {
    pub const ALL: [Formation; 6] = [
        Formation::Line,
        Formation::Tight,
        Formation::Loose,
        Formation::ShieldWall,
        Formation::Column,
        Formation::Wedge,
    ];

    pub fn from_u8(v: u8) -> Option<Formation> {
        Formation::ALL.get(v as usize).copied()
    }

    pub fn name(self) -> &'static str {
        match self {
            Formation::Line => "Line",
            Formation::Tight => "Tight",
            Formation::Loose => "Loose",
            Formation::ShieldWall => "Shield wall",
            Formation::Column => "Column",
            Formation::Wedge => "Wedge",
        }
    }

    /// `spacing` (a unit's file or rank spacing) in this formation.
    pub fn space(self, spacing: Fx) -> Fx {
        let percent = match self {
            Formation::Line => 100,
            Formation::Tight => 80,
            Formation::Loose => 150,
            Formation::ShieldWall => 70,
            Formation::Column | Formation::Wedge => 100,
        };
        Fx::from_raw((i64::from(spacing.raw()) * percent / 100).max(1) as i32)
    }

    /// Whether the soldiers stand closer than usual.
    pub fn close(self) -> bool {
        matches!(self, Formation::Tight | Formation::ShieldWall)
    }

    /// Marching pace, percent of the regiment's speed.
    pub fn pace_percent(self) -> i32 {
        match self {
            Formation::ShieldWall => SHIELD_WALL_PACE_PERCENT,
            _ => 100,
        }
    }

    /// Whether this formation stands in close order on the side it is hit
    /// from: a shield wall guards its front only.
    pub fn close_on(self, front: bool) -> bool {
        self.close() && (front || self != Formation::ShieldWall)
    }

    /// Percent of their weight its ranks put against a charge on their
    /// front (docs/05-combat.md, "Charges that plough in"): close order
    /// half again, gaps a third less. Nobody braces a side, so any order
    /// holds a flank or rear alike.
    pub fn hold_percent(self, front: bool) -> u64 {
        match self {
            _ if !front => 100,
            f if f.close() => 150,
            Formation::Loose => 67,
            _ => 100,
        }
    }

    /// Whether a regiment in this formation can charge.
    pub fn can_charge(self) -> bool {
        !matches!(self, Formation::ShieldWall | Formation::Column)
    }

    /// The frontage a regiment of `models` soldiers given `files` stands
    /// at in this formation: a column at most [`COLUMN_FILES`] wide, a
    /// wedge [`WEDGE_RANKS`] deep, any other as given.
    pub fn files(self, files: u16, models: u16) -> u16 {
        match self {
            Formation::Column => files.min(COLUMN_FILES),
            Formation::Wedge => models.div_ceil(WEDGE_RANKS),
            _ => files,
        }
        .clamp(1, models.max(1))
    }

    /// Whether this formation has a frontage of its own (a column's width,
    /// a wedge's depth) rather than the one the regiment is given.
    pub fn own_frontage(self) -> bool {
        matches!(self, Formation::Column | Formation::Wedge)
    }

    /// Percent of its charge bonus (and of its weight ploughing in) a
    /// regiment's charge carries in this formation.
    pub fn charge_percent(self) -> u64 {
        if self == Formation::Wedge {
            WEDGE_CHARGE_PERCENT
        } else {
            100
        }
    }

    /// Damage, percent, a volley does to a regiment in this formation,
    /// landing on its `front` or not.
    pub fn arrow_percent(self, front: bool) -> u64 {
        match self {
            Formation::ShieldWall if front => SHIELD_WALL_ARROW_PERCENT,
            _ => 100,
        }
    }
}

/// Weapon flags as bits ([`UnitStats::weapons`]), as the data, the network
/// and replays carry them.
pub const WEAPON_REACH: u8 = 1;
pub const WEAPON_SWING_ROOM: u8 = 2;
pub const WEAPON_SHIELD: u8 = 4;
pub const WEAPON_DISCIPLINE: u8 = 8;

/// What the simulation needs from a regiment type's definition. The game
/// builds these from the baked data tables (`gc_data`); tests build them by
/// hand so golden hashes don't move when balance numbers are tuned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitStats {
    /// Marching speed, tiles per second.
    pub speed: Fx,
    /// Turning speed, in [`Angle`] steps per second (65,536 is a full turn).
    pub turn_rate: u32,
    /// Soldiers at full strength, at most [`MAX_MODELS`].
    pub models: u16,
    pub hp_per_model: u16,
    /// Soldiers per rank when the regiment is raised.
    pub files: u16,
    /// Distance between neighbouring soldiers in a rank, in tiles.
    pub file_spacing: Fx,
    /// Distance between ranks, in tiles.
    pub rank_spacing: Fx,
    /// Melee skill and defence, 0 to 100. A blow lands with chance
    /// 50 + attack - defence percent, kept between 10 and 90.
    pub melee_attack: u8,
    pub melee_defence: u8,
    /// Hit points a landed melee blow takes.
    pub melee_damage: u16,
    /// Extra melee damage, percent, at the moment a charge hits home.
    pub charge_bonus: u8,
    /// Shooting range in tiles; zero for regiments that don't shoot.
    pub range: Fx,
    /// Hit points a landed arrow takes.
    pub missile_damage: u16,
    /// Ticks between volleys.
    pub reload_ticks: u16,
    /// Percent of arrows that hit a block of normal density.
    pub accuracy: u8,
    /// Morale when fresh, 1 to 100 (see [`morale`]). Zero means the regiment
    /// never routs (the Concord's undead).
    pub morale: u8,
    /// How heavy its soldiers are, for lines that push.
    pub mass: Mass,
    /// Spears and pikes: the second rank fights too, at
    /// [`SECOND_RANK_PERCENT`], and they strike at once when lines meet.
    pub reach: bool,
    /// Big swinging weapons: cramped in Tight order, at home in Loose.
    pub swing_room: bool,
    /// Shields: may form a shield wall.
    pub shield: bool,
    /// The Clans' formation discipline: [`DISCIPLINE_PERCENT`] more melee
    /// defence standing still in close order (see
    /// [`UnitStats::melee_defence_in`]).
    pub discipline: bool,
    /// What it does that these numbers don't say, and what it is to others
    /// that do: the bits of [`tricks`].
    pub tricks: u64,
}

impl UnitStats {
    /// The same stats forced into the ranges the simulation relies on, so
    /// it is safe whatever it is handed. The unit data's own checks
    /// (`gc_data`) are mostly stricter but not the same: a turn rate under
    /// one step a tick passes them and is raised to one step a tick here.
    pub fn sanitized(self) -> UnitStats {
        let models = self.models.clamp(1, MAX_MODELS);
        UnitStats {
            speed: self.speed.max(Fx::ZERO),
            turn_rate: self.turn_rate.max(TICKS_PER_SECOND),
            models,
            hp_per_model: self.hp_per_model.max(1),
            files: self.files.clamp(1, models),
            file_spacing: self.file_spacing.max(Fx::from_raw(1)),
            rank_spacing: self.rank_spacing.max(Fx::from_raw(1)),
            melee_attack: self.melee_attack.min(100),
            melee_defence: self.melee_defence.min(100),
            accuracy: self.accuracy.min(100),
            range: self.range.max(Fx::ZERO),
            morale: self.morale.min(100),
            tricks: self.tricks & tricks::ALL,
            ..self
        }
    }

    fn hash_into(&self, h: &mut StateHasher) {
        h.i32(self.speed.raw());
        h.u32(self.turn_rate);
        h.u16(self.models);
        h.u16(self.hp_per_model);
        h.u16(self.files);
        h.i32(self.file_spacing.raw());
        h.i32(self.rank_spacing.raw());
        h.u8(self.melee_attack);
        h.u8(self.melee_defence);
        h.u16(self.melee_damage);
        h.u8(self.charge_bonus);
        h.i32(self.range.raw());
        h.u16(self.missile_damage);
        h.u16(self.reload_ticks);
        h.u8(self.accuracy);
        h.u8(self.morale);
        // Only when set, so unit tables from before weapon room hash as
        // they did.
        if self.mass != Mass::Medium || self.weapons() != 0 {
            h.u8(self.mass as u8);
            h.u8(self.weapons());
        }
        tricks::hash_into(self.tricks, h);
    }

    /// The weapon flags as `WEAPON_*` bits.
    pub fn weapons(&self) -> u8 {
        let bit = |on: bool, b: u8| if on { b } else { 0 };
        bit(self.reach, WEAPON_REACH)
            | bit(self.swing_room, WEAPON_SWING_ROOM)
            | bit(self.shield, WEAPON_SHIELD)
            | bit(self.discipline, WEAPON_DISCIPLINE)
    }

    /// The same stats with the weapon flags `bits` (as [`Self::weapons`]
    /// gives them); `None` if a bit is unknown.
    pub fn with_weapons(self, bits: u8) -> Option<UnitStats> {
        let known = WEAPON_REACH | WEAPON_SWING_ROOM | WEAPON_SHIELD | WEAPON_DISCIPLINE;
        (bits & !known == 0).then_some(UnitStats {
            reach: bits & WEAPON_REACH != 0,
            swing_room: bits & WEAPON_SWING_ROOM != 0,
            shield: bits & WEAPON_SHIELD != 0,
            discipline: bits & WEAPON_DISCIPLINE != 0,
            ..self
        })
    }

    /// File and rank spacing in `formation`.
    pub fn spacing(&self, formation: Formation) -> (Fx, Fx) {
        (
            formation.space(self.file_spacing),
            formation.space(self.rank_spacing),
        )
    }

    /// Size of a block of `models` soldiers in `files` files, standing in
    /// `formation`: (width, depth).
    pub fn block_size_in(&self, formation: Formation, files: u16, models: u16) -> (Fx, Fx) {
        let (fs, rs) = self.spacing(formation);
        formation::block_size(files, models, fs, rs)
    }

    /// Whether this regiment may stand in `formation`.
    pub fn can_form(&self, formation: Formation) -> bool {
        match formation {
            Formation::ShieldWall => self.shield,
            Formation::Wedge => self.can_wedge(),
            _ => true,
        }
    }

    /// Whether this is charging cavalry, which can form a wedge: fast
    /// (5 tiles a second or more, as [`arrange::Role::guess`]'s
    /// flankers), with a real charge (a bonus of 40 or more), no bows,
    /// and at least [`WEDGE_RANKS`] riders.
    pub fn can_wedge(&self) -> bool {
        self.speed >= tricks::HORSE_SPEED
            && self.charge_bonus >= 40
            && self.range.raw() == 0
            && self.models >= WEDGE_RANKS
    }

    /// Whether this regiment can skirmish ([`Command::Skirmish`]): it
    /// shoots.
    pub fn can_skirmish(&self) -> bool {
        self.range.raw() > 0
    }

    /// Soldiers who strike at a foe ahead, in percent of a soldier: the
    /// front rank, and for spears and pikes the second rank at
    /// [`SECOND_RANK_PERCENT`].
    pub fn front_fighters_percent(&self, files: u16, models: u16) -> u64 {
        let front = u64::from(files.min(models));
        let second = if self.reach {
            front.min(u64::from(models) - front)
        } else {
            0
        };
        front * 100 + second * SECOND_RANK_PERCENT
    }

    /// Percent of its usual melee damage it deals in `formation`.
    pub fn weapon_room_percent(&self, formation: Formation) -> u64 {
        if self.swing_room && formation.close() {
            CRAMPED_SWING_PERCENT
        } else if (self.reach || self.shield) && formation == Formation::Loose {
            LOOSE_SUPPORT_PERCENT
        } else {
            100
        }
    }

    /// Melee defence in `formation` against a blow on its `front` or not,
    /// `still` meaning it isn't marching: its own, plus what close order
    /// gives or gaps cost. A shield wall guards its front only. A
    /// disciplined regiment standing still in close order has
    /// [`DISCIPLINE_PERCENT`] more of its own, at least 1 (a shield wall's
    /// flanks get neither bonus).
    pub fn melee_defence_in(&self, formation: Formation, front: bool, still: bool) -> i32 {
        i32::from(self.melee_defence)
            + match formation {
                f if f.close_on(front) => TIGHT_DEFENCE + self.discipline_bonus(still),
                Formation::ShieldWall => 0,
                Formation::Loose if !self.swing_room => -LOOSE_DEFENCE,
                Formation::Column => -COLUMN_DEFENCE,
                Formation::Wedge => -WEDGE_DEFENCE,
                _ => 0,
            }
    }

    /// What formation discipline adds to melee defence (in close order).
    fn discipline_bonus(&self, still: bool) -> i32 {
        if self.discipline && still {
            (i32::from(self.melee_defence) * DISCIPLINE_PERCENT / 100).max(1)
        } else {
            0
        }
    }
}

/// Everything needed to start a match identically on every machine.
#[derive(Clone, Copy, Debug)]
pub struct MatchSetup<'a> {
    pub seed: u64,
    pub capacities: Capacities,
    pub units: &'a [UnitStats],
    /// Map edge length in tiles; fleeing regiments stay inside it. Zero means
    /// no edge (tests on an open plane).
    pub map_tiles: u32,
    /// Ground cost of each half-tile cell, row by row (see [`nav`]): 0 is
    /// blocked, 1 open, higher is slow going routes avoid. Empty means an
    /// open plane where regiments walk in straight lines.
    pub nav: &'a [u8],
    /// Each party's team (see [`Stances`]): allies share a number. Empty
    /// means every party fights every other.
    pub teams: &'a [u8],
    /// The map's heights, water line and cover, for the terrain rules (see
    /// [`terrain`]) and hiding (see [`vision`]). [`Ground::FLAT`] means
    /// flat, dry, open ground.
    pub ground: Ground<'a>,
    /// Whether champions may duel between the lines before battle (see
    /// [`champions`]): the lobby's option, for battles with a computer
    /// player.
    pub champions: bool,
    /// Where the clock starts and what the weather does (see [`sky`]).
    /// [`Sky::STILL`] is a fair afternoon that never moves on.
    pub sky: Sky<'a>,
    /// Whether each side's general rides with it (see [`generals`]):
    /// every Field Battle has them (Conquest takes them off); tests of
    /// other morale rules leave them out.
    pub generals: bool,
}

/// A player's order. The only way anything outside the sim changes the sim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Debug/sandbox: create a full-strength regiment. Real production comes with M3.
    SpawnRegiment {
        unit: UnitId,
        position: FxVec2,
        facing: Angle,
    },
    /// Put hero `unit` on the field at `level` (1 to
    /// [`heroes::MAX_LEVEL`]), with the experience that level took: a
    /// Field Battle's army raises its heroes so (docs/43-heroes.md, H3),
    /// and the sandbox can. Refused without the hero table
    /// ([`World::field_roster`], or Conquest's), for a unit that isn't a
    /// hero, or if the player has that hero already or as many as anyone
    /// may ([`heroes::MAX_HEROES`]). Like [`Command::SpawnRegiment`], set
    /// down on standable ground, inside the player's zone while deploying.
    SpawnHero {
        unit: UnitId,
        position: FxVec2,
        facing: Angle,
        level: u8,
    },
    /// Put a regiment on the field as it stood in an earlier battle
    /// ("Restage this battle", docs/47-the-reach-lives.md, stage 5): like
    /// [`Command::SpawnRegiment`], but with only `models` soldiers (each at
    /// full hit points, at most full strength), `files` to a rank and at
    /// veteran `rank` (0 to 3), fighting with what its side had studied
    /// (`lore`). With `level` above 0 it is a hero raised as
    /// by [`Command::SpawnHero`] instead, carrying `items` (the hero item
    /// ids, see [`items`]). Setup, not a player's order.
    SpawnCopy {
        unit: UnitId,
        position: FxVec2,
        facing: Angle,
        files: u16,
        models: u16,
        rank: u8,
        lore: research::Lore,
        level: u8,
        items: [Option<items::ItemId>; items::SLOTS],
    },
    /// March the block's centre to `target`. Group orders are expanded into
    /// one of these per regiment by [`formation::group_move`]. While the
    /// armies deploy, the regiment is put straight down there instead, if
    /// that is inside its owner's zone (see [`deploy`]).
    MoveTo {
        regiment: RegimentHandle,
        target: FxVec2,
        /// Facing on arrival; `None` keeps the direction of travel.
        facing: Option<Angle>,
        /// New frontage in soldiers; 0 keeps the current one.
        files: u16,
        /// Tiles per second; zero means the regiment's own speed.
        pace: Fx,
        /// The brigade it marches in (see [`brigades`]): the moves one
        /// player gives with the same number keep together on the way.
        /// 0 for none.
        brigade: u16,
    },
    /// Close with an enemy regiment and fight it (melee), or move into range
    /// and shoot it (ranged). The target must be one the player's side can
    /// see (see [`vision`]).
    Attack {
        regiment: RegimentHandle,
        target: RegimentHandle,
    },
    /// Attack-move: march to `target` as [`Command::MoveTo`], but stop to
    /// fight any enemy regiment met on the way, then march on (see
    /// [`orders`]). While the armies deploy, a plain placement.
    AttackMove {
        regiment: RegimentHandle,
        target: FxVec2,
        facing: Option<Angle>,
        files: u16,
        pace: Fx,
        brigade: u16,
    },
    /// A Shift-queued order: carry out `step` once everything the regiment
    /// was ordered before is done, or at once if it has nothing to do.
    /// Refused when its queue is full ([`orders::QUEUE_LEN`]), and while
    /// the armies deploy.
    Then {
        regiment: RegimentHandle,
        step: orders::Step,
    },
    /// Sandbox: take a regiment off the field (any player's).
    RemoveRegiment { regiment: RegimentHandle },
    /// Sandbox: change a regiment type's stats mid-match. Regiments already
    /// on the field take the new speed, turn rate and fighting stats at once;
    /// their soldiers keep the hit points they have.
    TuneUnit { unit: UnitId, stats: UnitStats },
    /// Change how closely a regiment's soldiers stand (see [`Formation`]).
    /// Only shielded regiments can form a shield wall; regiments locked in
    /// melee or running can't re-form.
    SetFormation {
        regiment: RegimentHandle,
        formation: Formation,
    },
    /// Pull a regiment out of its fight in good order: it backs away
    /// [`combat::FALL_BACK_TILES`] straight back from its foe (or from where
    /// it faces, if it isn't fighting) at half pace, still facing the
    /// enemy. Its foes get one parting blow and don't follow; an enemy that
    /// reaches its flank or rear catches it (docs/05-combat.md).
    FallBack { regiment: RegimentHandle },
    /// Set spears or pikes against a charge, or lift them (`on` false): a
    /// braced regiment stands, and a charge into its front runs onto the
    /// points (docs/05-combat.md). Only regiments with long weapons, out of
    /// melee, can brace; any move or attack order lifts it.
    Brace { regiment: RegimentHandle, on: bool },
    /// Stand fast, or stop (`on` false): a held regiment halts where it
    /// stands, fights only what reaches it, never presses after a foe or
    /// steps aside for friends, and gives ground at
    /// [`regiments::HOLD_DRIVEN_PERCENT`] of the pace (docs/05-combat.md,
    /// "Hold"). Any regiment not routing, in a fight too; any move,
    /// attack, fall back or run lifts it.
    Hold { regiment: RegimentHandle, on: bool },
    /// Keep away from melee, or stop (`on` false): a skirmishing regiment
    /// that shoots steps back [`combat::SKIRMISH_STEP`] whenever an enemy
    /// melee regiment comes within [`combat::SKIRMISH_GAP`], and turns to
    /// shoot again. Only regiments that shoot; it lasts until lifted.
    Skirmish { regiment: RegimentHandle, on: bool },
    /// Run: the regiment's march or attack goes at
    /// [`regiments::RUN_PERCENT`] of its pace for up to
    /// [`regiments::RUN_TICKS`], until it arrives or meets a foe; then it
    /// is winded for [`regiments::WINDED_TICKS`] (slower, weaker blows, no
    /// second run). Refused for a regiment with nowhere to go, fighting,
    /// falling back, routing, winded or in a shield wall.
    Run { regiment: RegimentHandle },
    /// Light a regiment's torches, or put them out (`lit` false). They burn
    /// only in the dark ([`Air::dark`]): a lit regiment is never hidden,
    /// and lights the ground round it, so it sees further and is seen and
    /// shot from much further (see [`vision`]). Any of the issuer's
    /// regiments, at any time, deploying too.
    Torches { regiment: RegimentHandle, lit: bool },
    /// Set the woods beside a regiment alight: the burnable tile (scrub,
    /// woods or thicket, or debris jammed against a bridge) nearest its
    /// centre within a tile of its block catches, and the fire spreads
    /// with the wind (see [`fire`]; a jam burns down where it lies and the
    /// deck above with it, docs/39-water-engine.md, "Burning it"). The
    /// issuer's own regiment, not fighting or routed; refused when nothing
    /// is in reach or the ground is too wet to catch. Not while deploying.
    Burn { regiment: RegimentHandle },
    /// Field Battle: give the issuing player a deployment zone. The first
    /// one starts the deployment phase (see [`deploy`]); more are accepted
    /// until the battle begins, one per player.
    DeployZone { center: FxVec2, radius: Fx },
    /// During deployment: you are done placing. The battle starts when
    /// every player with a zone is, or when time runs out.
    Ready,
    /// Conquest setup and sandbox: put up a finished building of the
    /// issuing player's with its north-west tile at `tile`, turned `turn`
    /// quarter turns clockwise (see [`structures`]). Refused where it
    /// doesn't fit, or for a turn of [`structures::TURNS`] or more.
    SpawnStructure {
        building: BuildingId,
        tile: (i16, i16),
        turn: u8,
    },
    /// Close with an enemy building and knock it down. In fog of war, only
    /// one the issuer's side has seen.
    AttackStructure {
        regiment: RegimentHandle,
        structure: StructureHandle,
    },
    /// Conquest: a worker regiment gathers at node `node` (a Grub seep or
    /// Marrow vein, see [`economy`]) and carries each load home, until
    /// given another order.
    Gather { regiment: RegimentHandle, node: u16 },
    /// Conquest: a caravan (a unit that trades) shuttles between its
    /// owner's nearest main building and a trade post, banking each
    /// delivery as Grub, until given another order (see [`economy`]).
    /// Refused for any other unit, and for a post that is none for its
    /// owner: not a Waystation of theirs or an ally's main building, or
    /// not there.
    Trade {
        regiment: RegimentHandle,
        post: TradePost,
    },
    /// Conquest: a worker lays the foundation of a building of type
    /// `building` with its north-west tile at `tile`, turned `turn` quarter
    /// turns clockwise, pays for it, and builds it (see [`structures`]).
    /// Refused where it doesn't fit, before its owner's tier allows it,
    /// when they can't pay, or for a turn of [`structures::TURNS`] or more.
    Build {
        regiment: RegimentHandle,
        building: BuildingId,
        tile: (i16, i16),
        turn: u8,
    },
    /// Conquest: a worker clears what grows on the `size.0` × `size.1`
    /// tiles from `tile` (north-west corner), at most
    /// [`clearing::MAX_CLEAR_SIDE`] a side: scrub, woods and thicket (see
    /// [`clearing`]). Refused for an area with nothing to clear.
    Clear {
        regiment: RegimentHandle,
        tile: (i16, i16),
        size: (u8, u8),
    },
    /// Conquest: [`Command::Clear`], felling the woods and thicket beside
    /// a river into it ([`clearing::Work::Fell`]). Only for workers whose
    /// faction fells ([`clearing::ClearStyle::fells`]).
    Fell {
        regiment: RegimentHandle,
        tile: (i16, i16),
        size: (u8, u8),
    },
    /// Conquest: a worker walks to the bank of river tile `tile` and tips
    /// a raft in ([`clearing::Work::Dump`], docs/39 section 3), paying
    /// [`rivers::debris::RAFT_GRUB`] when it goes in. Refused for a tile
    /// that isn't running river, a player who can't pay, or one with
    /// [`rivers::debris::SHARE`] pieces on the water already.
    Dump {
        regiment: RegimentHandle,
        tile: (i16, i16),
    },
    /// Conquest: a worker helps build one of its owner's buildings, or
    /// mends it once it is up.
    Construct {
        regiment: RegimentHandle,
        structure: StructureHandle,
    },
    /// Conquest: a building begins study `item` of the match's research
    /// (see [`research`]), paid for now.
    Research {
        structure: StructureHandle,
        item: u8,
    },
    /// Conquest: call off a building still going up, its tier upgrade or
    /// its study, for most of what it cost.
    CallOff { structure: StructureHandle },
    /// Conquest: a building queues a regiment of type `unit` (see
    /// [`production`]), paid for now.
    Train {
        structure: StructureHandle,
        unit: UnitId,
    },
    /// Conquest: take the last regiment off a building's queue, for all it
    /// cost.
    Untrain { structure: StructureHandle },
    /// Conquest: a main building starts its tier upgrade.
    Upgrade { structure: StructureHandle },
    /// Conquest: where what a building trains marches to.
    Rally {
        structure: StructureHandle,
        at: FxVec2,
    },
    /// Sandbox: take a building off the field (any player's).
    RemoveStructure { structure: StructureHandle },
    /// Hand the issuing player's army to an ally, who then gives its
    /// orders (moving, attacking, formations); `to` the issuer itself takes
    /// it back (see [`Stances::commander`]). Refused for an enemy.
    HandOver { to: PlayerId },
    /// The issuing party surrenders: once everyone left in the match who
    /// hasn't is on one side, that side wins ([`Win::Surrender`], see
    /// [`verdict`]). A network match's host gives it for each player of a
    /// team whose surrender vote passed, so it is not a player order.
    /// Refused while the armies deploy and once the match is decided.
    Concede,
    /// Conquest: use faction power `power` (an index into
    /// [`ConquestSetup::powers`]) on `target`, paid from the issuer's
    /// faction meter (see [`powers`]). Refused before their tier allows it,
    /// while it cools down, or when they can't pay.
    UsePower { power: u8, target: PowerTarget },
    /// Conquest: hero `regiment` casts its ability `ability` (0 its basic
    /// one, 1 its ultimate) at `target` (see [`abilities`]). Refused before
    /// its level opens it, while it cools down, while the hero is stunned
    /// or cocooned, and for a target its side can't see. Out of reach, the
    /// hero walks into reach and casts there; another order calls it off.
    Cast {
        regiment: RegimentHandle,
        ability: u8,
        target: abilities::CastTarget,
    },
    /// Conquest: the issuer's regiment cocoons where it stands and comes
    /// out as `into`, one of its unit type's evolutions (see [`evolve`]).
    /// Refused unless they are at its tier, have a finished building that
    /// unlocks it, supply room and the price, and the regiment is out of
    /// melee, not routing, off the walls and not in a cocoon already.
    Evolve {
        regiment: RegimentHandle,
        into: UnitId,
    },
    /// Conquest: the issuer ransoms the oldest lot (at most a full
    /// regiment) of their soldiers of `unit` that player `from` holds
    /// prisoner, paying `from` what reinforcing them would cost; it comes
    /// out at the issuer's main building (see [`prisoners`]). Refused
    /// unless `from` is hostile and holds some, and the issuer has a
    /// finished main building, the supply and the price.
    Ransom { from: PlayerId, unit: UnitId },
    /// Conquest: the issuer takes the oldest lot (at most a full regiment)
    /// of player `from`'s soldiers of `unit` that they hold prisoner into
    /// their own army, for half what reinforcing them would cost. It
    /// stands up at its stockade's door, keeping its rank, at half its
    /// morale, and is never reinforced or evolved (see [`prisoners`]).
    /// Refused unless the issuer holds some and has the supply and the
    /// price.
    Recruit { from: PlayerId, unit: UnitId },
    /// First person (docs/46, stage B): steer hero `regiment` by hand. Its
    /// legs go along `move_heading` at `gait`'s pace while its body turns
    /// to `face`; a steer lapses to a stop after a short while unless it is
    /// sent again. `seq` is the client's sequence number (wraps), kept for
    /// its prediction. Refused unless `regiment` is a hero the issuer
    /// commands (see [`steering`]).
    Steer {
        regiment: RegimentHandle,
        move_heading: Angle,
        face: Angle,
        gait: steering::Gait,
        seq: u8,
    },
    /// First person: steered hero `regiment` swings at `aim` (a light or a
    /// heavy blow, see [`steering`]). Refused unless it is steered, in
    /// contact with a foe and not breaking out.
    Strike {
        regiment: RegimentHandle,
        aim: Angle,
        power: steering::Power,
    },
    /// First person: steered hero `regiment` raises (`up`) or lowers its
    /// guard (see [`steering`]).
    Guard { regiment: RegimentHandle, up: bool },
    /// Conquest: the issuer puts to death every prisoner they hold at
    /// their building `stockade`. Their owners can never ransom them, and
    /// from then on those owners' regiments never give themselves up to
    /// the issuer (see [`prisoners`]). Refused unless the issuer holds
    /// some there.
    Execute { stockade: StructureHandle },
    /// Conquest: the issuer's worker or caravan `trader`, within
    /// [`hamlets::TRADE_TILES`] of hamlet `hamlet`, trades one lot there:
    /// 100 Grub for Marrow (`buy`), or Marrow for 100 Grub (see
    /// [`hamlets`]). Refused unless the hamlet is known, standing, not
    /// Hostile and not held against the issuer, and they can pay.
    Barter {
        trader: RegimentHandle,
        hamlet: u8,
        buy: bool,
    },
    /// Conquest: the issuer gives hamlet `hamlet` `lots` of 100 Grub, for
    /// its liking (see [`relations`]). Refused unless they have met it and
    /// it stands.
    Gift { hamlet: u8, lots: u8 },
    /// Conquest: the issuer hires a mercenary of kind `kind` (a
    /// [`hamlets::Hire`]) at hamlet `hamlet`, with one of their regiments
    /// within [`hamlets::TRADE_TILES`] of it. Refused unless the hamlet is
    /// known, standing, Neutral or better and not held against them, has
    /// one left in its pool, and the issuer has the supply and can pay the
    /// fee and the first minute's upkeep.
    Hire { hamlet: u8, kind: u8 },
    /// Conquest: the issuer's mercenary `regiment` leaves their service.
    /// Refused while it fights.
    Dismiss { regiment: RegimentHandle },
    /// Conquest: the issuer buys a rumour at hamlet `hamlet`, with one of
    /// their regiments there: sight round `at` for a while (see
    /// [`hamlets`]).
    Rumour { hamlet: u8, at: FxVec2 },
    /// Conquest: the issuer's hero `hero`, within
    /// [`hamlets::TRADE_TILES`] of hamlet `hamlet`, buys the item in slot
    /// `slot` of its shop.
    BuyItem {
        hero: RegimentHandle,
        hamlet: u8,
        slot: u8,
    },
    /// Conquest: the issuer robs the lost caravan at frontier site `site`,
    /// with one of their regiments within [`hamlets::TRADE_TILES`] of it
    /// (see [`sites`]).
    Rob { site: u8 },
    /// Conquest: the issuer keeps the grain a hamlet asked them for, lying
    /// at the camp they cleared (see [`pleas`]).
    KeepGrain,
    /// Conquest: the issuer hires mercenary company `company`, with one of
    /// their regiments near it (see [`companies`]).
    HireCompany { company: u8 },
    /// Conquest: the issuer lets company `company`, which serves them, go
    /// once it is out of a fight.
    DismissCompany { company: u8 },
    /// Conquest: the issuer offers company `company` more than its employer
    /// pays, with one of their regiments near it (see [`companies`]).
    Outbid { company: u8 },
    /// Conquest: one of the issuer's towers shoots enemy regiment `target`
    /// first whenever it is in range, until it falls; `None` lets the tower
    /// choose again (see [`towers`]). The target must be one the issuer's
    /// side can see.
    FocusTower {
        structure: StructureHandle,
        target: Option<RegimentHandle>,
    },
    /// Conquest: open or close the spillway of the issuer's dam that
    /// `structure` (any tile of it) belongs to (see [`rivers::dams`]):
    /// opening sends a flood down the river below. In a Siege, a dam with
    /// a holding by it is worked by that holding's holder instead.
    Spillway {
        structure: StructureHandle,
        open: bool,
    },
    /// Conquest: everyone the issuer has on the wall `structure` is a piece
    /// of falls back to the next wall or the keep, and the gate is shut
    /// behind them (see [`manning::withdraw`]).
    LeaveWall { structure: StructureHandle },
    /// Siege: light beacon `beacon` (see [`siege_beats`]), while a
    /// defender holds it; its relief army comes to the issuer.
    LightBeacon { beacon: u8 },
    /// Siege: the issuer calls move `what` of the war council at `at`, paid
    /// from the war chest (see [`council::Move`]; `at` is not looked at for
    /// a move that isn't aimed).
    Council { what: u8, at: FxVec2 },
    /// Conquest: set one of the issuer's gates Auto, Locked or Open (see
    /// [`gates`]). Takes effect once it is built.
    SetGate {
        structure: StructureHandle,
        mode: gates::GateMode,
    },
    /// Conquest: one of the issuer's workers draws a wall of type
    /// `building` from tile `from` to tile `to`, pays for it and builds it
    /// tile by tile (see [`walls`]). A wall grown along veins (the
    /// Brood's) takes no worker: `regiment` is `None` for it.
    BuildWall {
        regiment: Option<RegimentHandle>,
        building: BuildingId,
        from: (i16, i16),
        to: (i16, i16),
    },
    /// Conquest: one of the issuer's workers draws a wall or bridge of type
    /// `building` along `path`, a bridge `width` tiles across (see
    /// [`drawn`]), pays for it and builds it tile by tile, as
    /// [`Command::BuildWall`] does for a straight line. A wall grown along
    /// veins takes no worker: `regiment` is `None` for it.
    DrawLine {
        regiment: Option<RegimentHandle>,
        building: BuildingId,
        path: drawn::DrawnPath,
        width: u8,
    },
    /// Conquest: plan a wall of type `building` along `path` as a
    /// blueprint (see [`blueprints`]), as [`Command::PlanWall`] does for a
    /// straight line.
    PlanLine {
        building: BuildingId,
        path: drawn::DrawnPath,
    },
    /// Conquest: raise the stretch of the issuer's wall joined to tile
    /// `structure` a level, paying for every tile now (see
    /// [`Conquest::wall_level`](conquest::Conquest)). A drawn wall's tiles go
    /// up as builders work them, and the worker `regiment`, if named, goes
    /// and works along; a grown wall's grow on their own (`regiment` is
    /// `None` for it).
    RaiseWall {
        structure: StructureHandle,
        regiment: Option<RegimentHandle>,
    },
    /// Conquest: plan a wall of type `building` from tile `from` to tile
    /// `to` as a blueprint, paid for and laid tile by tile as workers set to
    /// the plans reach it (see [`blueprints`]).
    PlanWall {
        building: BuildingId,
        from: (i16, i16),
        to: (i16, i16),
    },
    /// Conquest: drop the issuer's planned tiles on the line from tile
    /// `from` to tile `to`.
    DropPlan { from: (i16, i16), to: (i16, i16) },
    /// Conquest: one of the issuer's workers works the issuer's plans (see
    /// [`blueprints`]) until given another order.
    WorkPlan { regiment: RegimentHandle },
    /// Conquest: a regiment of foot or archers mans the issuer's wall of
    /// level 2 or 3 at tile `structure`: it climbs at the nearest stair and
    /// holds the walkway until given another order (see [`manning`]).
    ManWall {
        regiment: RegimentHandle,
        structure: StructureHandle,
    },
    /// Conquest: a regiment of foot or archers climbs an enemy's wall of
    /// level 2 or 3 at tile `structure` on ladders: it fights whoever
    /// holds that tile from the ladder head, then takes the wall (see
    /// [`manning`]).
    Climb {
        regiment: RegimentHandle,
        structure: StructureHandle,
    },
    /// Conquest: a regiment of spearmen or archers halts and hammers a
    /// free line of stakes of type `building` across its front (see
    /// [`fieldworks`]).
    PlantStakes {
        regiment: RegimentHandle,
        building: BuildingId,
    },
}

impl Command {
    /// The command that gives regiment `h` the order `step`: queued after
    /// its others (`queued`, as with Shift held), or in their place.
    pub fn of_step(regiment: RegimentHandle, step: orders::Step, queued: bool) -> Command {
        if queued {
            return Command::Then { regiment, step };
        }
        match step {
            orders::Step::Move {
                target,
                facing,
                files,
                pace,
                hunt: false,
                brigade,
            } => Command::MoveTo {
                regiment,
                target,
                facing,
                files,
                pace,
                brigade,
            },
            orders::Step::Move {
                target,
                facing,
                files,
                pace,
                hunt: true,
                brigade,
            } => Command::AttackMove {
                regiment,
                target,
                facing,
                files,
                pace,
                brigade,
            },
            orders::Step::Attack { target } => Command::Attack { regiment, target },
        }
    }

    /// Whether this is one of a player's own orders to their regiments (or
    /// Ready), rather than setup (zones, raising armies) or the sandbox's
    /// tools (removing, tuning). In a network match only the host may send
    /// the rest. No `_` arm: a new kind of command must be decided here.
    /// The regiment a work order (siege, gathering, building, the walls)
    /// sets to work, in place of its queued orders and any attack-move.
    pub fn sets_to_work(&self) -> Option<RegimentHandle> {
        match *self {
            Command::AttackStructure { regiment, .. }
            | Command::Gather { regiment, .. }
            | Command::Trade { regiment, .. }
            | Command::Build { regiment, .. }
            | Command::Clear { regiment, .. }
            | Command::Fell { regiment, .. }
            | Command::Dump { regiment, .. }
            | Command::Construct { regiment, .. }
            | Command::WorkPlan { regiment, .. }
            | Command::ManWall { regiment, .. }
            | Command::Climb { regiment, .. }
            | Command::PlantStakes { regiment, .. } => Some(regiment),
            Command::BuildWall { regiment, .. } | Command::RaiseWall { regiment, .. } => regiment,
            _ => None,
        }
    }

    /// The regiment a move, attack or work order sends elsewhere: a hero's
    /// waiting cast (see [`abilities`]) is called off by it.
    pub fn redirects(&self) -> Option<RegimentHandle> {
        match *self {
            Command::MoveTo { regiment, .. }
            | Command::AttackMove { regiment, .. }
            | Command::Attack { regiment, .. }
            | Command::FallBack { regiment }
            | Command::Hold { regiment, on: true } => Some(regiment),
            _ => self.sets_to_work(),
        }
    }

    /// The regiment an ordinary order from its player sends elsewhere or
    /// changes the stance of: a hero steered by hand is let go by it
    /// ([`World::release_steering`]), as another order calls off a cast.
    /// Not `Cast`, `Steer`, `Strike` or `Guard`, which are the hero's own.
    pub fn releases_steering(&self) -> Option<RegimentHandle> {
        match *self {
            Command::Then { regiment, .. }
            | Command::FallBack { regiment }
            | Command::Brace { regiment, .. }
            | Command::Hold { regiment, .. }
            | Command::Skirmish { regiment, .. }
            | Command::Run { regiment } => Some(regiment),
            _ => self.redirects(),
        }
    }

    pub fn is_player_order(&self) -> bool {
        match self {
            Command::MoveTo { .. }
            | Command::Attack { .. }
            | Command::AttackMove { .. }
            | Command::Then { .. }
            | Command::SetFormation { .. }
            | Command::Ready
            | Command::FallBack { .. }
            | Command::Brace { .. }
            | Command::Hold { .. }
            | Command::Skirmish { .. }
            | Command::Run { .. }
            | Command::Torches { .. }
            | Command::Burn { .. }
            | Command::AttackStructure { .. }
            | Command::Gather { .. }
            | Command::Trade { .. }
            | Command::Build { .. }
            | Command::Clear { .. }
            | Command::Fell { .. }
            | Command::Dump { .. }
            | Command::Construct { .. }
            | Command::CallOff { .. }
            | Command::Train { .. }
            | Command::Untrain { .. }
            | Command::Upgrade { .. }
            | Command::Research { .. }
            | Command::UsePower { .. }
            | Command::Cast { .. }
            | Command::Evolve { .. }
            | Command::Ransom { .. }
            | Command::Recruit { .. }
            | Command::Steer { .. }
            | Command::Strike { .. }
            | Command::Guard { .. }
            | Command::Execute { .. }
            | Command::Barter { .. }
            | Command::Gift { .. }
            | Command::Hire { .. }
            | Command::Dismiss { .. }
            | Command::Rumour { .. }
            | Command::BuyItem { .. }
            | Command::Rob { .. }
            | Command::KeepGrain
            | Command::HireCompany { .. }
            | Command::DismissCompany { .. }
            | Command::Outbid { .. }
            | Command::FocusTower { .. }
            | Command::SetGate { .. }
            | Command::Spillway { .. }
            | Command::LightBeacon { .. }
            | Command::Council { .. }
            | Command::BuildWall { .. }
            | Command::DrawLine { .. }
            | Command::PlanLine { .. }
            | Command::RaiseWall { .. }
            | Command::PlanWall { .. }
            | Command::DropPlan { .. }
            | Command::WorkPlan { .. }
            | Command::ManWall { .. }
            | Command::LeaveWall { .. }
            | Command::Climb { .. }
            | Command::PlantStakes { .. }
            | Command::Rally { .. }
            | Command::HandOver { .. } => true,
            Command::SpawnRegiment { .. }
            | Command::SpawnHero { .. }
            | Command::SpawnCopy { .. }
            | Command::RemoveRegiment { .. }
            | Command::TuneUnit { .. }
            | Command::DeployZone { .. }
            | Command::SpawnStructure { .. }
            | Command::RemoveStructure { .. }
            | Command::Concede => false,
        }
    }
}

/// A command tagged with who issued it. Turn bundles carry these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerCommand {
    pub player: PlayerId,
    pub command: Command,
}

/// Per-tick timing-independent counters, useful for tests and the dev overlay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TickStats {
    pub commands_applied: u32,
    pub commands_rejected: u32,
}

/// One match: the whole simulation. A copy goes on exactly as the one it
/// was copied from, given the same commands, tick for tick and hash for
/// hash (it costs a few milliseconds and as much memory again, 7 to 26 MB):
/// for a twin that ticks on another core, a replay's bookmarks, or trying
/// something out.
#[derive(Clone)]
pub struct World {
    tick: u32,
    rng: Pcg32,
    combat_rng: Pcg32,
    combat: Combat,
    /// The working lists for men's bodies (see [`bodies`]): not state.
    body_scratch: bodies::Scratch,
    /// Who goes through which bridge or gate just now: not state (see
    /// [`passages`]).
    filing: passages::Filing,
    units: Vec<UnitStats>,
    map_tiles: u32,
    nav: Nav,
    stances: Stances,
    /// Its layers are shared with this world's scratch copies (see
    /// [`fork`]).
    terrain: Terrain,
    vision: Vision,
    deploy: Deployment,
    /// Only in matches that allow champions.
    champions: Option<Champions>,
    /// Field Battles' generals (see [`generals`]); not in Conquest or in a
    /// rehearsal.
    generals: Option<Generals>,
    /// Who holds the field, and who won (see [`verdict`]).
    judge: verdict::Judge,
    /// A scratch copy (see [`World::scratch`]), the only kind that may be
    /// changed other than by commands: rehearsals set out their own field.
    scratch: bool,
    /// What happened in the last tick (see [`events`]); not part of the
    /// match's state.
    events: Events,
    /// Conquest only: the buildings and the economy (see
    /// [`World::conquest`]).
    conquest: Option<Conquest>,
    /// The weather and the time of day (see [`sky`]).
    sky: SkyState,
    /// Woods burning (see [`fire`]).
    fires: fire::Fires,
    /// The rivers in flood (see [`flood`]).
    flood: flood::Flood,
    /// Room for the slots a flood leaves stranded, kept between seconds.
    stranded: Vec<usize>,
    /// The rain's flood has just shut every ford (`Some(true)`) or opened
    /// them, for the walkable grid this tick (see `World::flash`).
    flood_fords: Option<bool>,
    /// The brigades on the march (see [`brigades`]).
    brigades: brigades::Brigades,
    /// Soldiers taken prisoner (see [`prisoners`]).
    prisoners: prisoners::Prisoners,
    /// The Conquest unit table, for heroes' growth and abilities (see
    /// [`heroes`]): Conquest's own, or a Field Battle's
    /// ([`World::field_roster`]); empty where there are no heroes.
    roster: Vec<ConquestUnit>,
    /// Every player's heroes (see [`heroes`]).
    heroes: heroes::Heroes,
    /// The heroes a player has taken command of (see [`steering`]).
    steering: steering::Steering,
    /// The creep camps (see [`camps`]; Conquest only).
    camps: camps::Camps,
    /// Scratch for the camps' looks, kept so a tick never allocates.
    camp_moves: Vec<camps::Move>,
    /// The hamlets and the ledger (see [`hamlets`]; Conquest only).
    hamlets: hamlets::Hamlets,
    /// The frontier sites (see [`sites`]; Conquest only).
    sites: sites::Sites,
    /// The mercenary companies (see [`companies`]; Conquest only).
    companies: companies::Companies,
    /// The Titan Events (see [`titan`]; Conquest only).
    titan: titan::Titan,
    /// The neutral Shrines (see [`shrines`]; Conquest only).
    shrines: shrines::Shrines,
    /// The Gut Fog's banks (see [`gut_fog`]; Conquest only).
    gut_fog: gut_fog::GutFog,
    /// A Siege (see [`siege`]; Conquest only).
    siege: Option<siege::Siege>,
    /// Scratch for the hamlets' looks.
    hamlet_moves: Vec<hamlets::Move>,
    pub regiments: Regiments,
}

impl World {
    pub fn new(setup: &MatchSetup) -> World {
        assert!(setup.teams.len() <= MAX_PARTIES, "too many parties");
        let stances = Stances::from_teams(setup.teams);
        let mut terrain = Terrain::new(&setup.ground, setup.map_tiles);
        // Thicket stands on the walkable grid until it is cleared.
        let mut nav = Nav::standing(
            setup.nav,
            setup.map_tiles,
            setup.capacities.regiments as usize,
            terrain.thicket(),
            nav::going_of(&terrain, setup.map_tiles),
        );
        nav.set_sides(setup.teams.len(), |a, b| !stances.hostile(a, b));
        let vision = Vision::new(setup.capacities.regiments as usize, &terrain, &stances);
        let flood = flood::Flood::new(&terrain, &nav, setup.map_tiles, setup.seed);
        terrain.set_rivers(flood.rivers.water());
        World {
            tick: 0,
            rng: Pcg32::new(setup.seed, streams::WORLD),
            combat_rng: Pcg32::new(setup.seed, streams::COMBAT),
            titan: titan::Titan::seeded(setup.seed),
            shrines: shrines::Shrines::default(),
            gut_fog: gut_fog::GutFog::seeded(setup.seed),
            siege: None,
            combat: Combat::new(setup.capacities.regiments as usize),
            body_scratch: bodies::Scratch::new(),
            filing: passages::Filing::default(),
            units: setup.units.iter().map(|u| u.sanitized()).collect(),
            map_tiles: setup.map_tiles,
            nav,
            stances,
            terrain,
            vision,
            deploy: Deployment::default(),
            champions: setup.champions.then(|| {
                Champions::new(
                    setup.capacities.regiments,
                    Pcg32::new(setup.seed, streams::EVENTS),
                )
            }),
            generals: setup.generals.then(Generals::new),
            judge: verdict::Judge::default(),
            events: Events::new(setup.capacities.regiments as usize),
            scratch: false,
            conquest: None,
            sky: SkyState::new(&setup.sky),
            fires: fire::Fires::new(setup.seed),
            flood,
            stranded: Vec::new(),
            flood_fords: None,
            brigades: brigades::Brigades::new(setup.capacities.regiments as usize),
            prisoners: prisoners::Prisoners::with_capacity(setup.capacities.regiments as usize),
            roster: Vec::new(),
            heroes: heroes::Heroes::new(),
            steering: steering::Steering::new(),
            camps: camps::Camps::default(),
            hamlets: hamlets::Hamlets::default(),
            sites: sites::Sites::default(),
            companies: companies::Companies::default(),
            hamlet_moves: Vec::new(),
            camp_moves: Vec::new(),
            regiments: {
                let mut regs = Regiments::with_capacity(setup.capacities.regiments);
                regs.loads = setup.units.iter().map(|u| load_of(u, None)).collect();
                regs
            },
        }
        .with_air()
    }

    /// Tell the systems that see, shoot and march what the sky lets them.
    fn with_air(mut self) -> World {
        self.set_air();
        self
    }

    fn set_air(&mut self) {
        let air = self.sky.air();
        self.combat.set_air(air);
        self.vision.set_air(air);
    }

    /// The weather now (see [`sky`]), for drawing it.
    pub fn weather(&self) -> Weather {
        self.sky.weather()
    }

    /// The time of day now (see [`sky`]).
    pub fn daylight(&self) -> Daylight {
        self.sky.daylight(self.tick)
    }

    /// What the sky does in play now: how far troops see and shoot, and how
    /// fast they march.
    pub fn air(&self) -> Air {
        self.sky.air()
    }

    /// Give a match without buildings the Conquest unit table `units`, so
    /// that heroes can take the field in it ([`Command::SpawnHero`]): a
    /// Field Battle's, or the sandbox's on the roster table. Only on a
    /// match's own world, before its first tick, once, and not in
    /// Conquest (which has its own); returns whether it was done.
    pub fn field_roster(&mut self, units: &[ConquestUnit]) -> bool {
        if self.tick != 0 || self.scratch || self.conquest.is_some() || !self.roster.is_empty() {
            return false;
        }
        self.roster = units.to_vec();
        true
    }

    /// The Conquest unit table a match without buildings was given for
    /// its heroes ([`World::field_roster`]): empty in Conquest, which has
    /// its own ([`World::conquest_units`]), and where there is none.
    pub fn field_units(&self) -> &[ConquestUnit] {
        if self.conquest.is_some() {
            &[]
        } else {
            &self.roster
        }
    }

    /// Make this a Conquest match: buildings and the economy. Only
    /// on a match's own world with a map, before its first tick, once;
    /// returns whether it was done.
    pub fn conquest(&mut self, setup: &ConquestSetup) -> bool {
        if self.tick != 0 || self.scratch || self.conquest.is_some() || !self.nav.has_map() {
            return false;
        }
        self.conquest = Some(Conquest::new(setup, self.regiments.capacity()));
        self.roster = setup.units.to_vec();
        self.regiments.loads = (self.units.iter().enumerate())
            .map(|(u, stats)| load_of(stats, self.roster.get(u)))
            .collect();
        self.combat.reserve_towers();
        let conquest = self.conquest.as_ref().unwrap();
        self.combat.set_civil((0..self.units.len()).map(|u| {
            let unit = conquest.unit(u as UnitId);
            unit.worker || unit.trades()
        }));
        // Conquest's commanders will be its heroes.
        self.generals = None;
        // The creep camps sleep at their posts, in a match with room for
        // the world's own parties.
        if !setup.camps.is_empty() && self.stances.is_world(TITAN_SPAWN) {
            let (regs, units, nav) = (&mut self.regiments, &self.units, &self.nav);
            self.camps = camps::Camps::lay_out(setup.camps, |unit, at, facing| {
                let stats = units.get(usize::from(unit))?;
                let spots = core::iter::once(at).chain(powers::rings_round(at, 0));
                let spot = powers::spot_among(regs, nav, stats, TITAN_SPAWN, spots)?;
                Some((regs.spawn(TITAN_SPAWN, unit, spot, facing, stats)?, spot))
            });
            self.camp_moves = Vec::with_capacity(self.camps.list.len() * camps::MAX_CAMP_REGIMENTS);
            // Nothing is built near a camp laid out (see `camps`).
            let c = self.conquest.as_mut().unwrap();
            c.guarded.extend(self.camps.list.iter().map(|c| c.setup.at));
            for c in &self.camps.list {
                for h in c.members.iter().flatten() {
                    self.vision.start(
                        &self.regiments,
                        &self.units,
                        &self.terrain,
                        h.index as usize,
                    );
                }
            }
        }
        self.lay_out_hamlets(setup.hamlets, setup.hires, setup.omen.hamlet_liking);
        self.lay_out_sites(setup.sites, setup.camps);
        self.lay_out_companies(setup.companies, setup.omen.company_percent);
        self.shrines = shrines::Shrines::lay_out(setup.shrines);
        self.gut_fog.start(&setup.gut_fog);
        self.vision.reserve_banks(self.gut_fog.banks.len());
        if let Some(t) = &setup.titan {
            let first = setup.nodes.len();
            (self.titan).start(
                t,
                first,
                setup.heart,
                setup.build_percent,
                setup.omen.tremor_minutes,
            );
        }
        self.events
            .reserve(setup.structures as usize, self.regiments.capacity());
        // A match played for a victory is won only that way; the sandbox's
        // buildings leave holding the field as it was, and everything in
        // sight.
        // The Heart counts only on a map that has it.
        let mut v = setup.victories;
        v.heart &= setup.heart.is_some();
        if v.any() {
            // The Titan wakes only where its other events happen too.
            self.judge.conquest(verdict::Throne::new(
                v,
                setup.heart,
                setup.build_percent,
                self.titan.on(),
            ));
            // ...and in fog of war.
            if let Some(c) = &mut self.conquest {
                c.structures.fog();
            }
            (self.vision).fog(
                self.regiments.capacity(),
                setup.structures as usize,
                self.map_tiles,
            );
        }
        true
    }

    /// Whether player `p` has a walled town (see [`towns`]).
    pub fn walled_town(&self, p: PlayerId) -> bool {
        self.structures().is_some_and(|s| s.towns().walled(p))
    }

    /// Whether a walled town's ground stops at tile `(x, y)` of itself,
    /// with no wall there: a cliff, deep water, the map's edge (see
    /// [`towns`]). For laying out a ring.
    pub fn town_ground_shut(&self, x: i32, y: i32) -> bool {
        towns::shut_ground(&self.nav, &self.terrain, x, y)
    }

    /// The buildings on the field (Conquest only).
    pub fn structures(&self) -> Option<&Structures> {
        Some(&self.conquest.as_ref()?.structures)
    }

    /// Whether regiment `h` is short of soldiers and of a type that
    /// reinforces (see [`reinforce`]; Conquest only): something trains it
    /// (or the form it evolved from) and it isn't summoned or in a cocoon,
    /// or it is undead (refilled with Tithe). Says nothing of where it
    /// stands.
    pub fn can_reinforce(&self, h: RegimentHandle) -> bool {
        let (Some(c), Some(i)) = (&self.conquest, self.regiments.resolve(h)) else {
            return false;
        };
        c.short_of_men(&self.regiments, &self.units, i)
    }

    /// Whether `at` is in reach of one of player `p`'s reinforcement
    /// points (see [`reinforce`]; Conquest only).
    pub fn reinforces_at(&self, p: PlayerId, at: FxVec2) -> bool {
        self.conquest
            .as_ref()
            .is_some_and(|c| c.reinforces_at(p, at))
    }

    /// Where a regiment of player `p`'s at `from` might stand to
    /// reinforce: a few tiles out from the nearest of `p`'s reinforcement
    /// points, on the side facing `from` (Conquest only; `None` with none).
    pub fn reinforce_spot(&self, p: PlayerId, from: FxVec2) -> Option<FxVec2> {
        self.conquest.as_ref()?.reinforce_spot(p, from)
    }

    /// Whether regiment `h` stands where it would be refilled: in reach of
    /// its owner's reinforcement points, or for the Concord's undead of
    /// one of their Reliquaries (see [`tithe`]; Conquest only).
    pub fn refills_here(&self, h: RegimentHandle) -> bool {
        let (Some(c), Some(i)) = (&self.conquest, self.regiments.resolve(h)) else {
            return false;
        };
        c.refills_here(&self.regiments, i)
    }

    /// Where regiment `h` might stand to be refilled (see
    /// [`World::reinforce_spot`]; the undead by a Reliquary). `None` with
    /// nowhere.
    pub fn refill_spot(&self, h: RegimentHandle) -> Option<FxVec2> {
        let (Some(c), Some(i)) = (&self.conquest, self.regiments.resolve(h)) else {
            return None;
        };
        c.refill_spot(&self.regiments, i)
    }

    /// The Conquest unit table (empty outside a Conquest match).
    pub fn conquest_units(&self) -> &[ConquestUnit] {
        self.conquest.as_ref().map_or(&[], |c| &c.units)
    }

    /// Whether `point` is where `player`'s undead don't crumble: near one
    /// of their finished Reliquaries or main buildings (see [`tithe`]).
    pub fn keeps_at(&self, player: PlayerId, point: FxVec2) -> bool {
        self.conquest
            .as_ref()
            .is_some_and(|c| c.keeps_at(player, point))
    }

    /// The hamlet nearest `at`, within `tiles` of it, that `player` could
    /// hire militia from: one no enemy of theirs holds (see [`tithe`]).
    pub fn hamlet_near(&self, player: PlayerId, at: FxVec2, tiles: u8) -> Option<FxVec2> {
        (self.conquest.as_ref())?.hamlet_near(&self.regiments, &self.stances, player, at, tiles)
    }

    /// What `player`'s evolving their regiment `h` into unit type `into`
    /// now would take and give (see [`Command::Evolve`]), or why they
    /// can't.
    pub fn can_evolve(
        &self,
        player: PlayerId,
        h: RegimentHandle,
        into: UnitId,
    ) -> Result<evolve::Evolution, Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        c.can_evolve(&self.regiments, &self.units, player, h, into)
    }

    /// Regiment `h`'s cocoon (see [`evolve`]): ticks left and the unit type
    /// it comes out as, if it is in one.
    pub fn cocoon_of(&self, h: RegimentHandle) -> Option<(u16, UnitId)> {
        self.regiments.cocoon_of(h)
    }

    /// The field's graves (see [`tithe`]): where each lies and its
    /// corpses, oldest first. None outside a Conquest match with a Tithe
    /// player.
    pub fn graves(&self) -> impl Iterator<Item = (FxVec2, u16)> + '_ {
        self.conquest.iter().flat_map(|c| c.tithe.graves())
    }

    /// The corpses within `tiles` of `at` (see [`tithe`]).
    pub fn corpses_near(&self, at: FxVec2, tiles: u8) -> u32 {
        self.conquest
            .as_ref()
            .map_or(0, |c| c.tithe.corpses_near(at, tiles))
    }

    /// Grub, Marrow and the nodes (Conquest only).
    pub fn economy(&self) -> Option<&Economy> {
        Some(&self.conquest.as_ref()?.economy)
    }

    /// Player `p`'s store and supply (Conquest only).
    pub fn bank(&self, p: PlayerId) -> Option<Bank> {
        Some(self.conquest.as_ref()?.bank(&self.regiments, p))
    }

    /// Training queues and rally points (Conquest only).
    pub fn production(&self) -> Option<&Production> {
        Some(&self.conquest.as_ref()?.production)
    }

    /// How far the regiment at the front of building `h`'s queue has
    /// trained, in percent (Conquest only).
    pub fn training_percent(&self, h: StructureHandle) -> Option<u8> {
        self.queue_percent(h, 0)
    }

    /// How far regiment `k` of building `h`'s queue has trained, in
    /// percent (Conquest only). Behind the front only units that hatch
    /// train, all at once.
    pub fn queue_percent(&self, h: StructureHandle, k: usize) -> Option<u8> {
        let c = self.conquest.as_ref()?;
        c.production.percent(h, k, &c.units)
    }

    /// Larvae ready in building `h`, if it is one that holds them
    /// (Conquest only).
    pub fn larvae_in(&self, h: StructureHandle) -> Option<u8> {
        let structures = self.structures()?;
        structures.larvae_in(structures.resolve(h)?)
    }

    /// The root-veins buildings linked to a main building (Conquest only).
    pub fn veins(&self) -> impl Iterator<Item = veins::VeinView> + '_ {
        self.structures()
            .into_iter()
            .flat_map(Structures::vein_views)
    }

    /// For a building that regrows on root-veins (a finished Living one):
    /// whether it stands on its owner's linked veins now. `None` for any
    /// other (Conquest only).
    pub fn rooted(&self, h: StructureHandle) -> Option<bool> {
        let s = self.structures()?;
        let i = s.resolve(h)?;
        s.regrows(i).then(|| s.rooted(i))
    }

    /// The brigade regiment `h` marches in and its place in it (see
    /// [`brigades`]), if it marches in one.
    pub fn brigade(&self, h: RegimentHandle) -> Option<brigades::BrigadeView> {
        let i = self.regiments.resolve(h)?;
        self.brigades.view(&self.regiments, i)
    }

    /// Whether regiment `h` is a worker (Conquest only).
    pub fn is_worker(&self, h: RegimentHandle) -> bool {
        let Some(c) = &self.conquest else {
            return false;
        };
        self.regiments.get(h).is_some_and(|r| c.unit(r.unit).worker)
    }

    /// Whether regiment `h` is a worker that burrows in where it gathers
    /// (see [`ConquestUnit::burrows`]).
    pub fn burrows(&self, h: RegimentHandle) -> bool {
        let Some(c) = &self.conquest else {
            return false;
        };
        self.regiments
            .get(h)
            .is_some_and(|r| c.unit(r.unit).burrows)
    }

    /// The node regiment `h` is burrowed at, if it is a worker that burrows
    /// standing at the node it works.
    pub fn burrowed_at(&self, h: RegimentHandle) -> Option<u16> {
        if !self.burrows(h) {
            return None;
        }
        let node = self.gathers_at(h)?;
        let at = *self.economy()?.node_positions().get(usize::from(node))?;
        let reach = u64::from(economy::NODE_REACH.raw().unsigned_abs());
        let here = self.regiments.get(h)?.position;
        ((at - here).length_sq_raw() <= reach * reach).then_some(node)
    }

    /// The linked root-veins building that carries home what `owner`
    /// gathers at `point`: of those whose veins reach it, the nearest.
    pub fn vein_home(&self, owner: PlayerId, point: FxVec2) -> Option<veins::VeinView> {
        self.structures()?.vein_home_view(owner, point)
    }

    /// Whether `point` lies on `owner`'s linked root-veins.
    pub fn on_veins(&self, owner: PlayerId, point: FxVec2) -> bool {
        self.structures().is_some_and(|s| s.on_veins(owner, point))
    }

    /// This tick's chords (Conquest only; see [`chords`]).
    pub fn chords(&self) -> &[chords::Chord] {
        self.structures().map_or(&[], Structures::chords)
    }

    /// This tick's links, each with the harmony of the best chord it is an
    /// edge of (Conquest only; see [`chords`]).
    pub fn links(&self) -> &[chords::Link] {
        self.structures().map_or(&[], Structures::links)
    }

    /// The finished buildings powering a field (Conquest only).
    pub fn power_fields(&self) -> impl Iterator<Item = power::FieldView> + '_ {
        self.structures()
            .into_iter()
            .flat_map(Structures::field_views)
    }

    /// For a building that needs power: whether it has it now. `None` for
    /// any other (Conquest only).
    pub fn powered(&self, h: StructureHandle) -> Option<bool> {
        let s = self.structures()?;
        let i = s.resolve(h)?;
        s.needs_power(i).then(|| s.powered(i))
    }

    /// Whether one of `owner`'s fields of power reaches a building of type
    /// `building` with its north-west tile at `tile`, turned `turn` quarter
    /// turns (Conquest only).
    pub fn power_reaches(
        &self,
        owner: PlayerId,
        building: BuildingId,
        tile: (i32, i32),
        turn: u8,
    ) -> bool {
        self.structures().is_some_and(|s| {
            (s.buildings().get(usize::from(building)))
                .is_some_and(|b| s.power_reaches(owner, b.footprint(tile, turn)))
        })
    }

    /// Whether regiment `h` is a worker that builds but does not gather
    /// (see [`ConquestUnit::builds_only`]).
    pub fn builds_only(&self, h: RegimentHandle) -> bool {
        let Some(c) = &self.conquest else {
            return false;
        };
        self.regiments
            .get(h)
            .is_some_and(|r| c.unit(r.unit).builds_only)
    }

    /// Whether `player` could have a worker lay a building of type
    /// `building` at `tile`, turned `turn` quarter turns, now, and if not,
    /// why: the check [`Command::Build`] makes.
    pub fn can_lay(
        &self,
        player: PlayerId,
        building: BuildingId,
        tile: (i32, i32),
        turn: u8,
    ) -> Result<(), Refusal> {
        self.conquest.as_ref().ok_or(Refusal::NoBuildings)?.can_lay(
            player,
            building,
            tile,
            turn,
            &self.nav,
            &self.regiments,
            &self.terrain,
        )
    }

    /// The tiles of a wall of type `building` that `player` would draw
    /// from tile `from` to tile `to`, each with whether it can go up there
    /// now, or why the whole line can't (see [`walls`]). The check
    /// [`Command::BuildWall`] makes: the tiles that can go up do, a wall's
    /// tiles that only wait (see [`walls::passing`]) are planned for its
    /// worker, and the rest are left out.
    pub fn wall_plan(
        &self,
        player: PlayerId,
        building: BuildingId,
        from: (i32, i32),
        to: (i32, i32),
    ) -> Result<Vec<walls::WallTile>, Refusal> {
        self.line_plan(player, building, &walls::Line::straight(from, to))
    }

    /// [`World::wall_plan`] for a line drawn along a path, the check
    /// [`Command::DrawLine`] makes (see [`drawn`]).
    pub fn line_plan(
        &self,
        player: PlayerId,
        building: BuildingId,
        line: &walls::Line,
    ) -> Result<Vec<walls::WallTile>, Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        if self.is_dam_building(building) {
            self.dam_site(player, line)?;
        }
        (c.wall_plan(
            player,
            building,
            line,
            &self.nav,
            &self.regiments,
            &self.terrain,
        ))
        .map(|l| l.tiles)
    }

    /// [`World::wall_plan`] without the price or the room left in the
    /// match: the tiles not yet walled, each with whether it could go up
    /// now, for a wall `player` may lay at all. For previews of orders
    /// priced as a whole (the ring tool).
    pub fn wall_fits(
        &self,
        player: PlayerId,
        building: BuildingId,
        from: (i32, i32),
        to: (i32, i32),
    ) -> Result<Vec<walls::WallTile>, Refusal> {
        self.line_fits(player, building, &walls::Line::straight(from, to))
    }

    /// Whether a tile of wall `building` could go up at `tile` for
    /// `player` going by the ground alone, whoever stands there now and
    /// whatever of its own is built there: for laying out a wall to draw
    /// later. The wall's tier and price are not looked at.
    pub fn wall_ground(
        &self,
        player: PlayerId,
        building: BuildingId,
        tile: (i32, i32),
    ) -> Result<(), Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        c.wall_tile_ground(player, building, tile, &self.nav, None, &self.terrain)
    }

    /// [`World::wall_fits`] for a line drawn along a path.
    pub fn line_fits(
        &self,
        player: PlayerId,
        building: BuildingId,
        line: &walls::Line,
    ) -> Result<Vec<walls::WallTile>, Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        (c.wall_fits(
            player,
            building,
            line,
            &self.nav,
            &self.regiments,
            &self.terrain,
        ))
        .map(|l| l.tiles)
    }

    /// The tiles of a wall `player` would plan from tile `from` to tile
    /// `to` as a blueprint, each with whether it could go up now, or why
    /// the whole line can't be planned: the check [`Command::PlanWall`]
    /// makes (see [`blueprints`]).
    pub fn blueprint(
        &self,
        player: PlayerId,
        building: BuildingId,
        from: (i32, i32),
        to: (i32, i32),
    ) -> Result<Vec<walls::WallTile>, Refusal> {
        self.line_blueprint(player, building, &walls::Line::straight(from, to))
    }

    /// [`World::blueprint`] for a line drawn along a path, the check
    /// [`Command::PlanLine`] makes.
    pub fn line_blueprint(
        &self,
        player: PlayerId,
        building: BuildingId,
        line: &walls::Line,
    ) -> Result<Vec<walls::WallTile>, Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        (c.blueprint(
            player,
            building,
            line,
            &self.nav,
            &self.regiments,
            &self.terrain,
        ))
        .map(|l| l.tiles)
    }

    /// Drawn line `id` (a tile's [`structures::StructureView::drawing`]):
    /// its path, width, owner and the seed its look is laid out from. Kept
    /// for the whole match, so the land remembers every line drawn on it.
    pub fn drawing(&self, id: u32) -> Option<drawn::Drawing> {
        (self.conquest.as_ref()).and_then(|c| c.structures.drawings.get(id).copied())
    }

    /// Set down `line` of `owner`'s drawn building `building`, whole, now and
    /// free, wherever the ground lets it. Whether any went up. For scenes and
    /// tests to stage: no command does it, so never in a match others play.
    pub fn stage_line(
        &mut self,
        owner: PlayerId,
        building: BuildingId,
        line: &walls::Line,
    ) -> bool {
        let ground = (&mut self.nav, &self.regiments, &self.terrain);
        (self.conquest.as_mut())
            .is_some_and(|c| c.lay_finished_line(owner, building, line, 100, ground))
    }

    /// Whether regiment `r` may man wall tile `h` (see
    /// [`Command::ManWall`]), or why not.
    pub fn man_check(&self, r: RegimentHandle, h: StructureHandle) -> Result<(), Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        let i = self.regiments.resolve(r).ok_or(Refusal::Unknown)?;
        c.man_check(self.regiments.owner[i], i, &self.regiments, h)
            .map(|_| ())
    }

    /// Whether regiment `r` may plant stakes of type `building` (see
    /// [`Command::PlantStakes`]), or why not.
    pub fn plant_check(&self, r: RegimentHandle, building: BuildingId) -> Result<(), Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        let i = self.regiments.resolve(r).ok_or(Refusal::Unknown)?;
        c.plant_check(i, &self.regiments, &self.units, building)
    }

    /// Whether regiment `r` may climb enemy wall tile `h` on ladders (see
    /// [`Command::Climb`]), or why not.
    pub fn climb_check(&self, r: RegimentHandle, h: StructureHandle) -> Result<(), Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        let i = self.regiments.resolve(r).ok_or(Refusal::Unknown)?;
        let owner = self.regiments.owner[i];
        if !self.may_assault(owner, h) {
            return Err(Refusal::Unknown);
        }
        if c.structures.get(h).is_none() {
            return c.climb_remembered(i, &self.regiments, h);
        }
        c.climb_check(i, &self.regiments, h).map(|_| ())
    }

    /// The wall tile siege tower `r` is sent to, and whether it has docked
    /// there (see [`siege_kit`]), if it is sent to one.
    pub fn dock_of(&self, r: RegimentHandle) -> Option<(StructureHandle, bool)> {
        let c = self.conquest.as_ref()?;
        (c.manning.docks.iter())
            .find(|d| d.tower == r)
            .map(|d| (d.tile, d.phase == manning::DockPhase::Docked))
    }

    /// How many more regiments may go over siege tower `r`: none till it
    /// has docked (see [`siege_kit::TOWER_REGIMENTS`]).
    pub fn dock_room(&self, r: RegimentHandle) -> u8 {
        let Some(c) = self.conquest.as_ref() else {
            return 0;
        };
        (c.manning.docks.iter())
            .find(|d| d.tower == r && d.phase == manning::DockPhase::Docked)
            .map_or(0, |d| siege_kit::TOWER_REGIMENTS.saturating_sub(d.over))
    }

    /// Whether `player`'s regiments may assault building `h`: an enemy's,
    /// and in fog of war only one their side has seen. It may be gone without
    /// their side knowing: they are sent there and find out.
    fn may_assault(&self, player: PlayerId, h: StructureHandle) -> bool {
        (self.structures())
            .and_then(|s| s.recall(player, h))
            .is_some_and(|v| self.stances.hostile(player, v.owner))
    }

    /// Whether regiment `h` stands on a wall (see [`manning`]).
    pub fn on_wall(&self, h: RegimentHandle) -> bool {
        self.regiments
            .resolve(h)
            .is_some_and(|i| self.regiments.on_wall[i])
    }

    /// The wall tiles regiment `h` holds, in the order its soldiers stand
    /// on them (soldier `k` on tile `k` modulo their number); empty unless
    /// it is on a wall.
    pub fn wall_tiles(&self, h: RegimentHandle) -> &[StructureHandle] {
        self.conquest
            .as_ref()
            .map_or(&[], |c| c.manning.tiles_of(h))
    }

    /// The pieces of raised wall joined to wall piece `h` that can be
    /// walked along from it, itself first and the nearest along it next.
    pub fn walkway_from(&self, h: StructureHandle) -> Vec<StructureHandle> {
        (self.conquest.as_ref()).map_or(Vec::new(), |c| c.walkway_from(h))
    }

    /// What raising `player`'s wall tile `h` a level would do: the next
    /// level, how many tiles it raises and what that costs, or why it
    /// can't (see [`Command::RaiseWall`]). A side that can't pay gets
    /// [`WallRaise::afford`] false, not a refusal, so the price can still
    /// be shown.
    pub fn wall_level(&self, player: PlayerId, h: StructureHandle) -> Result<WallRaise, Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        c.wall_level(player, h).map(|(raise, _)| raise)
    }

    /// Every side's planned wall tiles (Conquest only), in the order they
    /// were planned (see [`blueprints`]).
    pub fn plans(&self) -> &[blueprints::Plan] {
        self.conquest.as_ref().map_or(&[], |c| c.blueprints.plans())
    }

    /// Whether worker `h` is working its side's plans.
    pub fn works_plans(&self, h: RegimentHandle) -> bool {
        self.conquest
            .as_ref()
            .is_some_and(|c| c.blueprints.workers().contains(&h))
    }

    /// Whether `player` could have a worker lay a building of type
    /// `building` somewhere now: [`World::can_lay`] without the ground.
    pub fn may_lay(&self, player: PlayerId, building: BuildingId) -> Result<(), Refusal> {
        self.conquest
            .as_ref()
            .ok_or(Refusal::NoBuildings)?
            .may_lay(player, building)
    }

    /// Whether `player`'s buildings of type `building` train regiments of
    /// type `unit` (in a Siege an attacker's camps train the siege kit, see
    /// [`siege_kit`]).
    pub fn trains(&self, player: PlayerId, building: BuildingId, unit: UnitId) -> bool {
        self.conquest
            .as_ref()
            .is_some_and(|c| c.trains(player, building, unit))
    }

    /// Whether `player`'s building `h` could queue a regiment of type `unit`
    /// now, and if not, why: the check [`Command::Train`] makes.
    pub fn can_train(
        &self,
        player: PlayerId,
        h: StructureHandle,
        unit: UnitId,
    ) -> Result<(), Refusal> {
        self.conquest
            .as_ref()
            .ok_or(Refusal::NoBuildings)?
            .can_train(&self.heroes, player, h, unit)
    }

    /// What `player`'s building `h` would upgrade into now, or why it
    /// can't: the check [`Command::Upgrade`] makes.
    pub fn can_upgrade(&self, player: PlayerId, h: StructureHandle) -> Result<BuildingId, Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        c.can_upgrade(player, h).map(|(_, to)| to)
    }

    /// Whether `player`'s building `h` could begin study `item` now, and if
    /// not, why: the check [`Command::Research`] makes.
    pub fn can_research(
        &self,
        player: PlayerId,
        h: StructureHandle,
        item: u8,
    ) -> Result<(), Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        c.can_study(player, h, item).map(drop)
    }

    /// The match's research: its studies, and what each side knows and has
    /// under way (Conquest only).
    pub fn research(&self) -> Option<&Research> {
        Some(&self.conquest.as_ref()?.research)
    }

    /// Whether a building of type `building` could go up now with its
    /// north-west tile at `tile`, turned `turn` quarter turns, and if not,
    /// why: the check [`Command::SpawnStructure`] makes.
    pub fn can_build(
        &self,
        building: BuildingId,
        tile: (i32, i32),
        turn: u8,
    ) -> Result<(), Refusal> {
        self.conquest.as_ref().ok_or(Refusal::NoBuildings)?.check(
            &[],
            building,
            tile,
            turn,
            &self.nav,
            &self.regiments,
            &self.terrain,
        )
    }

    /// Whether anything grows on the tiles `[x, y, w, d]` that must be
    /// cleared before a building goes up there (see [`clearing`]).
    pub fn overgrown(&self, foot: [i32; 4]) -> bool {
        conquest::overgrown(&self.terrain, foot)
    }

    /// Whether workers have anything to clear in `area`: something grows
    /// there, or debris is jammed against a bridge there (docs/39
    /// section 4).
    pub fn clearable(&self, area: [i32; 4]) -> bool {
        self.overgrown(area) || self.flood.rivers.jammed_in(area)
    }

    /// Whether `player` may tip a raft into tile `(x, y)` now: it is
    /// running river and the player's share of the debris isn't used up
    /// (docs/39 section 3; the price is checked when ordered).
    pub fn takes_raft(&self, player: PlayerId, x: i32, y: i32) -> bool {
        self.flood.rivers.takes_raft(&self.terrain, x, y, player)
    }

    /// Whether land tile `(x, y)` is beside running river, so felling it
    /// drops it in.
    pub fn fells_into(&self, x: i32, y: i32) -> bool {
        self.flood.rivers.fells_into(&self.terrain, x, y)
    }

    /// What worker `h` is clearing, if it is clearing (Conquest only).
    pub fn clearing_of(&self, h: RegimentHandle) -> Option<clearing::ClearingView> {
        let c = self.conquest.as_ref()?;
        let (area, then) = c
            .clearing
            .job_of(&self.regiments, self.regiments.resolve(h)?)?;
        Some(clearing::ClearingView {
            area,
            then: then.map(|p| (p.building, p.tile, p.turn)),
        })
    }

    /// The tile worker `h` is clearing, once work has begun on it and
    /// unless the worker is fighting (Conquest only). The game shows the
    /// felling with it, and checks the worker is at the tile; nothing in
    /// the simulation reads it.
    pub fn clearing_tile_of(&self, h: RegimentHandle) -> Option<(i32, i32)> {
        let c = self.conquest.as_ref()?;
        let side = self.terrain.growth_side();
        c.clearing
            .working_tile(&self.regiments, self.regiments.resolve(h)?, side)
    }

    /// Every building paid for and waiting on its ground being cleared:
    /// its owner, type, north-west tile and quarter turns (Conquest only).
    pub fn pledged(&self) -> impl Iterator<Item = (PlayerId, BuildingId, (i32, i32), u8)> + '_ {
        (self.conquest.iter())
            .flat_map(|c| c.clearing.pledges())
            .map(|p| (p.owner, p.building, p.tile, p.turn))
    }

    /// The node regiment `h` is gathering at, if any (Conquest only): not
    /// a pile laid in the slot of the one it emptied, while it takes that
    /// one's last load home.
    pub fn gathers_at(&self, h: RegimentHandle) -> Option<u16> {
        let i = self.regiments.resolve(h)?;
        self.economy()?.gathers_from(&self.regiments, i)
    }

    /// `player`'s workers with nothing to do (Conquest only): standing
    /// still, unbroken, out of melee, and gathering, building, clearing,
    /// working the plans or attacking nothing.
    pub fn idle_workers(&self, player: PlayerId) -> impl Iterator<Item = RegimentHandle> + '_ {
        self.conquest.iter().flat_map(move |c| {
            self.regiments
                .iter()
                .filter(move |r| {
                    r.owner == player
                        && !r.moving
                        && !r.engaged
                        && !r.morale.broken()
                        && c.units.get(usize::from(r.unit)).is_some_and(|u| u.worker)
                        && !c.blueprints.workers().contains(&r.handle)
                        && (self.regiments.resolve(r.handle))
                            .is_some_and(|i| !c.has_job(&self.regiments, i))
                })
                .map(|r| r.handle)
        })
    }

    /// The map's neutral trade posts, in tiles, by the index
    /// [`TradePost::Hamlet`] names them with (Conquest only).
    pub fn trade_posts(&self) -> &[FxVec2] {
        self.economy().map_or(&[], Economy::posts)
    }

    /// Whether regiment `h` trades (see [`ConquestUnit::trades`]).
    pub fn trades(&self, h: RegimentHandle) -> bool {
        let Some(c) = &self.conquest else {
            return false;
        };
        self.regiments
            .get(h)
            .is_some_and(|r| c.unit(r.unit).trades())
    }

    /// The trade post caravan `h` is working, if it is trading (Conquest
    /// only).
    pub fn trades_at(&self, h: RegimentHandle) -> Option<TradePost> {
        let i = self.regiments.resolve(h)?;
        self.economy()?.trade_of(&self.regiments, i)
    }

    /// What caravan `h` carries, in whole Grub, if it carries any
    /// (Conquest only).
    pub fn cargo(&self, h: RegimentHandle) -> Option<u32> {
        let i = self.regiments.resolve(h)?;
        Some(self.economy()?.cargo_of(&self.regiments, i)).filter(|&g| g > 0)
    }

    /// Whether `post` is a trade post for `player`'s caravans now: the
    /// check [`Command::Trade`] makes of it (Conquest only).
    pub fn is_trade_post(&self, player: PlayerId, post: TradePost) -> bool {
        (self.conquest.as_ref()).is_some_and(|c| c.is_trade_post(player, &self.stances, post))
    }

    /// Whether regiment `h` could be sent to gather at `node`: the check
    /// [`Command::Gather`] makes. A worker whose owner has nowhere to
    /// take what the node yields (the Concord's Clerks, at Grub) is
    /// refused (Conquest only).
    pub fn can_gather(&self, h: RegimentHandle, node: u16) -> bool {
        let Some(r) = self.regiments.resolve(h) else {
            return false;
        };
        (self.conquest.as_ref()).is_some_and(|c| c.can_gather(&self.regiments, r, node))
    }

    /// `player`'s caravans with nothing to do (Conquest only): standing
    /// still, unbroken and out of melee, and trading nowhere.
    pub fn idle_traders(&self, player: PlayerId) -> impl Iterator<Item = RegimentHandle> + '_ {
        self.conquest.iter().flat_map(move |c| {
            self.regiments
                .iter()
                .filter(move |r| {
                    r.owner == player
                        && !r.moving
                        && !r.engaged
                        && !r.morale.broken()
                        && c.unit(r.unit).trades()
                        && self.trades_at(r.handle).is_none()
                })
                .map(|r| r.handle)
        })
    }

    /// What regiment `h` carries, if anything (Conquest only).
    pub fn carries(&self, h: RegimentHandle) -> Option<(Resource, u32)> {
        let i = self.regiments.resolve(h)?;
        self.economy()?.carried(&self.regiments, i)
    }

    /// The building regiment `h` is attacking, if any.
    pub fn siege_target(&self, h: RegimentHandle) -> Option<StructureHandle> {
        self.job_of(h, Work::Attack)
    }

    /// The building regiment `h` is building or mending, if any.
    pub fn building_target(&self, h: RegimentHandle) -> Option<StructureHandle> {
        self.job_of(h, Work::Build)
    }

    fn job_of(&self, h: RegimentHandle, work: Work) -> Option<StructureHandle> {
        let i = self.regiments.resolve(h)?;
        self.structures()?
            .job_of(&self.regiments, i)
            .filter(|&(_, w)| w == work)
            .map(|(s, _)| s)
    }

    /// The match's regiment types, indexed by [`UnitId`].
    pub fn units(&self) -> &[UnitStats] {
        &self.units
    }

    /// Number of ticks simulated so far.
    pub fn tick_count(&self) -> u32 {
        self.tick
    }

    /// Advance the world by one tick, applying this turn's commands.
    ///
    /// `commands` must already be in canonical order (the host's turn bundle
    /// order). The same world plus the same commands always yields the same
    /// world, bit for bit, on every platform.
    pub fn tick(&mut self, commands: &[PlayerCommand]) -> TickStats {
        let mut stats = TickStats::default();
        // Summoned regiments whose time is up are gone before anything else
        // happens (not told as losses, like a removed regiment).
        let conquest = &mut self.conquest;
        self.regiments.expire_summons(|i| {
            if let Some(c) = conquest {
                c.stop_work(i);
            }
        });
        self.steering.prune(&self.regiments);
        for pc in commands {
            if self.apply(pc) {
                if let Some(h) = pc.command.sets_to_work() {
                    self.regiments.fresh(h, None);
                }
                // A hero given another order forgets the cast it walked to.
                if let Some(h) = pc.command.redirects() {
                    self.call_off_cast(h);
                }
                // ... and one steered by hand is let go of by any ordinary
                // order, which would otherwise be erased for two seconds.
                if let Some(h) = pc.command.releases_steering() {
                    self.release_steering(h);
                }
                stats.commands_applied += 1;
            } else {
                stats.commands_rejected += 1;
            }
        }
        // Regiments on the walls given other orders come down first.
        if let Some(c) = &mut self.conquest {
            c.release_held(&mut self.regiments, &self.units, &self.nav);
        }
        if !self.deploying() {
            self.advance_orders();
        }
        self.events.clear();
        // The sky moves on even while the armies deploy.
        // The spells under way at the start count as begun on the first tick.
        let begun = if self.tick == 0 { 0 } else { self.sky.begun() };
        if self.sky.tick(self.tick) {
            self.set_air();
        }
        // The ground's wetness moves once a second.
        if self.tick.is_multiple_of(TICKS_PER_SECOND) {
            self.terrain.soak(self.sky.wet());
            self.rivers();
            self.seasons();
        }
        // After the seasons, so a storm on the first tick of spring finds
        // the water thawed.
        self.flash(begun);
        // Time stands still while the armies deploy.
        if self.deploying() {
            self.judge.deploying();
            self.tick += 1;
            return stats;
        }
        // A rehearsal has nobody to tell.
        if !self.scratch {
            self.events.before(&self.regiments);
        }
        self.regiments.mark_positions();
        self.combat.before_move(
            &mut self.regiments,
            &self.units,
            &self.stances,
            &self.terrain,
            &self.vision,
            &self.nav,
            &self.brigades,
            self.conquest.as_ref(),
            &self.steering,
            self.tick,
        );
        // What each steered hero does this tick, now its fight is found.
        self.steering
            .drive_all(&mut self.regiments, &self.units, &self.stances, self.tick);
        self.combat.push_lines(
            &mut self.regiments,
            &self.stances,
            &self.terrain,
            &self.units,
            &self.nav,
            self.map_tiles,
        );
        self.brigades.step(
            &mut self.regiments,
            &self.units,
            &mut self.nav,
            &self.terrain,
            self.tick,
        );
        self.nav.plan(&mut self.regiments, &self.units, self.tick);
        self.combat.mark_holders(&self.regiments, &self.nav);
        self.filing.tell_off(
            &self.regiments,
            &self.units,
            &self.stances,
            &self.vision,
            &self.nav,
        );
        self.regiments.step_movement(
            &mut self.nav,
            &self.terrain,
            &self.combat,
            &self.units,
            &self.stances,
            &self.steering,
            &self.filing,
            self.tick,
        );
        // Men near a fight are pushed off their slots before melee picks
        // who strikes whom (docs/28, stage 7).
        bodies::step(
            &mut self.regiments,
            &self.units,
            &self.combat,
            &self.stances,
            self.tick,
            &mut self.body_scratch,
        );
        self.burn();
        let struck = (self.flood.rivers).strike(&mut self.regiments, &self.units, &self.terrain);
        if struck != 0 && !self.scratch {
            self.events.debris_struck(struck);
        }
        if self.tick.is_multiple_of(TICKS_PER_SECOND) {
            self.sweep_fords();
            self.wade_out();
        }
        self.combat.after_move(
            &mut self.regiments,
            &self.units,
            &self.stances,
            &self.terrain,
            &self.vision,
            &self.nav,
            &mut self.steering,
            self.tick,
            &mut self.combat_rng,
        );
        self.steering.prune(&self.regiments);
        self.terrain.settle_rubble();
        // Heroes cast: before the towers and the tick's dead are counted.
        self.abilities();
        if let Some(conquest) = &mut self.conquest {
            conquest.towers(
                &mut self.combat,
                &mut self.regiments,
                &self.units,
                &self.nav,
                &self.stances,
                &self.terrain,
                &self.vision,
                self.tick,
            );
            conquest.drops(
                &mut self.combat,
                &self.regiments,
                &self.units,
                &self.stances,
                &self.vision,
                self.tick,
            );
            // Burning ground sets the growth under it alight.
            for (x, y) in conquest.structures.kindle.drain(..) {
                self.fires.kindle(&self.terrain, x, y);
            }
            conquest.update(
                &mut self.regiments,
                &self.units,
                &mut self.nav,
                &self.stances,
                self.judge.throne().map_or(0, verdict::Throne::out_mask),
                self.sky.air(),
                &self.steering,
                &self.terrain,
                self.tick,
            );
            if self.tick.is_multiple_of(towns::SURVEY_TICKS) {
                (conquest.structures).survey_towns(&self.nav, &self.terrain, &mut self.regiments);
                self.events.towns(&conquest.structures.towns.changed);
            }
            self.regiments.open_cocoons(&self.units);
            if self.tick.is_multiple_of(TICKS_PER_SECOND) {
                towns::mend_in_towns(&conquest.structures.towns, &mut self.regiments, &self.units);
                conquest.reinforce(&mut self.regiments, &self.units);
                conquest.crumble(&mut self.regiments, &self.units);
                if self.flood.rivers.floodplain_shut() {
                    (conquest.structures).drown(&self.flood.rivers, &mut self.nav, &self.regiments);
                }
            }
            for foot in conquest.structures.rubble.drain(..) {
                self.terrain.spread_rubble(foot);
            }
            // What the debris and the water did to the bridges this tick
            // (docs/39-water-engine.md, section 4), told after the update
            // so a tile brought down is in its fallen.
            for (slot, per) in self.flood.rivers.blows().drain(..) {
                (conquest.structures).batter(slot, per, &mut self.nav, &self.regiments);
            }
            // A tile that fell over the river lets its jam go and floats
            // on as a wreck.
            for [x, y, _, _] in conquest.structures.sunk.drain(..) {
                (self.flood.rivers).bridge_fell(&self.terrain, x, y, self.tick);
            }
            bridges::settle_decks(
                &mut conquest.structures.decks,
                &mut self.nav,
                &mut self.terrain,
                &mut self.brigades,
                &mut self.regiments,
                &self.units,
            );
            let mut ramped = core::mem::take(&mut conquest.structures.ramps);
            ramps::settle_ramps(
                &mut ramped,
                &conquest.structures,
                &mut self.nav,
                &mut self.brigades,
                &mut self.regiments,
                &self.units,
            );
            conquest.structures.ramps = ramped;
            fieldworks::stakes_bite(
                &mut conquest.structures,
                &mut self.regiments,
                &self.units,
                &self.terrain,
                &mut self.nav,
            );
            conquest.tend_planting(
                &mut self.regiments,
                &self.units,
                &mut self.nav,
                &self.terrain,
            );
            traps::spring(
                &mut conquest.structures,
                &mut self.regiments,
                &self.units,
                &mut self.nav,
                &self.combat,
                &self.stances,
            );
            // A burrow nest's regiment looks about it from where it stands.
            for h in conquest.structures.sprung.iter().filter_map(|s| s.raised) {
                self.vision.start(
                    &self.regiments,
                    &self.units,
                    &self.terrain,
                    h.index as usize,
                );
            }
            fieldworks::settle_field(&mut conquest.structures.field, &mut self.terrain);
            self.clear_land();
            if let Some(c) = &mut self.conquest {
                c.tend_plans(&mut self.nav, &mut self.regiments, &self.terrain);
            }
        }
        // Once the towers and the traps have killed too.
        self.tricks();
        if self.conquest.is_some() {
            // The tick's dead lie down and pay their Tithe, before the
            // count is cleared, and before a regiment trained now can take
            // the slot of one wiped out (which clears its count).
            if let Some(c) = &mut self.conquest {
                c.tithe
                    .collect(&c.meters, &c.structures, &self.regiments, self.tick);
            }
            (self.heroes).earn(
                &mut self.regiments,
                &self.units,
                &self.roster,
                &self.stances,
            );
            self.plant_fallen();
            self.tricks_late();
            self.abilities_late();
            self.tend_camps();
            self.tend_hamlets();
            self.tend_sites();
            self.tend_companies();
            self.tend_titan();
            self.tend_shrines();
            self.tend_council();
            self.tend_siege();
            self.tend_standards();
            if !self.gut_fog.banks.is_empty() && self.tick.is_multiple_of(TICKS_PER_SECOND) {
                self.gut_fog.tend(self.tick);
                self.vision.drift(self.gut_fog.banks.iter().map(|b| b.at));
            }
            if let Some(c) = &self.conquest
                && !self.scratch
            {
                for &(owner, item) in &c.research.done {
                    self.events.researched(owner, item);
                }
            }
            self.raise_trained();
        } else if !self.heroes.is_empty() {
            // A Field Battle's heroes level as they fight, and cast.
            (self.heroes).earn(
                &mut self.regiments,
                &self.units,
                &self.roster,
                &self.stances,
            );
            self.abilities_late();
        }
        // What powers left on regiments wears off in any world, a copy of
        // one for a forecast too.
        self.regiments.wear_powers();
        self.regiments.wear_orders();
        // Generals and heroes mark the regiments they lead afresh.
        self.regiments.led.fill(false);
        if let Some(generals) = &mut self.generals {
            generals.update(
                &mut self.regiments,
                &self.combat,
                &self.units,
                &self.stances,
                &self.vision,
                &self.heroes,
                self.tick,
            );
        }
        (self.heroes).update(
            &mut self.regiments,
            &self.combat,
            &self.units,
            &self.roster,
            &self.stances,
            self.generals.as_ref(),
        );
        morale::update(
            &mut self.regiments,
            &self.combat,
            &self.units,
            &self.stances,
            &self.vision,
            self.tick,
            self.map_tiles,
            |regs, i| match &self.conquest {
                Some(c) => c.home_of(regs, i),
                None => self.deploy.home_of(regs, i),
            },
        );
        self.take_prisoners();
        self.tend_prisoners();
        if let Some(c) = &mut self.conquest {
            c.see_off_shattered(&mut self.regiments);
            let shrines = self.shrines.held();
            (c.honor).earn(
                &c.meters,
                &c.structures,
                shrines,
                &self.regiments,
                self.tick,
            );
        }
        if let Some(champions) = &mut self.champions {
            champions.update(
                &mut self.regiments,
                &self.units,
                &self.stances,
                &self.vision,
                self.generals.as_ref(),
                self.tick,
            );
        }
        // Once the Titan has begun to wake, everyone sees the ground its
        // beat heals.
        let bared = (self.heart())
            .filter(|h| h.woken() && self.titan.beating(self.tick))
            .map(|h| h.at);
        if !self.hamlets.is_empty()
            || !self.sites.is_empty()
            || !self.shrines.list.is_empty()
            || self.titan.on()
        {
            let rumours = (self.hamlets.services.rumours.iter()).map(|r| (r.owner, r.at));
            let watches = self.sites.watches().chain(self.shrines.watches());
            let far = hamlets::rumour_sight();
            let watched = rumours.chain(watches).map(|(p, at)| (p, at, far));
            let reach = Fx::from_int(titan::HEARTBEAT_TILES);
            let beat = (bared.into_iter())
                .flat_map(|at| verdict::parties(u8::MAX).map(move |p| (p, at, reach)));
            self.vision.hear(beat.chain(watched));
        }
        self.vision.update(
            &mut self.regiments,
            &self.combat,
            &self.units,
            &self.stances,
            &self.terrain,
            &self.fires,
            self.conquest.as_mut().map(|c| &mut c.structures),
            self.tick,
        );
        if !self.scratch {
            let (consumed, left) = self.conquest.as_ref().map_or((&[][..], &[][..]), |c| {
                (&c.structures.consumed[..], &c.left[..])
            });
            self.events.after(
                &self.regiments,
                &self.combat,
                self.vision.ambushes(),
                consumed,
                left,
                &self.prisoners.gone,
            );
            if let Some(conquest) = &self.conquest {
                let s = &conquest.structures;
                self.events.fallen(
                    &s.tolled, &s.struck, &s.twisted, &s.sprung, &s.fallen, &s.seized,
                );
            }
        }
        self.tick += 1;
        self.judge
            .update(&self.regiments, &self.stances, &self.vision, self.tick);
        self.judge_conquest();
        (self.judge).update_surrender(&self.regiments, &self.stances, self.tick);
        stats
    }

    /// Conquest's once-a-second look (see [`verdict`]): who still has a
    /// main building, who is at the Heart, and who is out.
    fn judge_conquest(&mut self) {
        let Some(c) = &mut self.conquest else {
            return;
        };
        let battle = self.deploy.battle_ticks(self.tick);
        let out = self.judge.update_conquest(
            &self.regiments,
            || c.structures.mains(),
            &self.stances,
            self.tick,
            battle,
        );
        if out != 0 {
            self.prisoners.forget_owners(out);
            c.eliminate(out, &mut self.regiments, &mut self.nav);
            self.stances.take_back_from(out);
        }
    }

    fn apply(&mut self, pc: &PlayerCommand) -> bool {
        // While the armies deploy, only setting out and placing armies,
        // formations, bracing, torches, readiness and hand-overs are
        // accepted.
        if self.deploying()
            && !matches!(
                pc.command,
                Command::DeployZone { .. }
                    | Command::SpawnRegiment { .. }
                    | Command::SpawnHero { .. }
                    | Command::SpawnCopy { .. }
                    | Command::SpawnStructure { .. }
                    | Command::MoveTo { .. }
                    | Command::AttackMove { .. }
                    | Command::SetFormation { .. }
                    | Command::Brace { .. }
                    | Command::Hold { .. }
                    | Command::Skirmish { .. }
                    | Command::Torches { .. }
                    | Command::Ready
                    | Command::HandOver { .. }
            )
        {
            return false;
        }
        if self.siege.is_some() && !self.siege_allows(pc) {
            return false;
        }
        match pc.command {
            Command::SpawnRegiment {
                unit,
                position,
                facing,
            } => self
                .spawn_regiment(pc.player, unit, position, facing)
                .is_some(),
            Command::SpawnHero {
                unit,
                position,
                facing,
                level,
            } => self.spawn_hero(pc.player, unit, position, facing, level),
            Command::SpawnCopy {
                unit,
                position,
                facing,
                files,
                models,
                rank,
                lore,
                level,
                items,
            } => self.spawn_copy(
                pc.player,
                unit,
                (position, facing),
                (files, models, rank, lore),
                level,
                items,
            ),
            Command::MoveTo {
                regiment,
                target,
                facing,
                files,
                pace,
                brigade,
            }
            | Command::AttackMove {
                regiment,
                target,
                facing,
                files,
                pace,
                brigade,
            } => {
                if self.deploying() {
                    return self.place(pc.player, regiment, target, facing, files);
                }
                // Players may only order the regiments they command.
                if !self.commands(pc.player, regiment) {
                    return false;
                }
                let hunt = matches!(pc.command, Command::AttackMove { .. });
                let step = orders::Step::Move {
                    target,
                    facing,
                    files,
                    pace,
                    hunt,
                    brigade,
                };
                // A hero told to go elsewhere while it fights cuts its way
                // out (see `heroes`); anyone else marches on once free.
                let hero = self.hero_of(regiment).is_some();
                let held = self.regiments.resolve(regiment).is_some_and(|i| {
                    self.regiments.engaged[i].is_some() || self.regiments.breaking_out(i)
                });
                // A hero steered before pays the steered break-out's
                // cooldown (and keeps one under way) however it is sent.
                let barred = self
                    .regiments
                    .resolve(regiment)
                    .is_some_and(|i| self.steering.bars_break_out(&self.regiments, i, self.tick));
                let done = self.march(regiment, step);
                if done {
                    if hero && held && !hunt && !barred {
                        self.regiments.break_out(regiment);
                    }
                    self.regiments.fresh(regiment, hunt.then_some(step));
                }
                done
            }
            Command::Attack { regiment, target } => {
                let done = self.commands(pc.player, regiment) && self.charge_at(regiment, target);
                if done {
                    self.regiments.fresh(regiment, None);
                }
                done
            }
            Command::Then { regiment, step } => {
                let Some(i) = self.regiments.resolve(regiment) else {
                    return false;
                };
                if self.deploying() || !self.commands(pc.player, regiment) {
                    return false;
                }
                if self.regiments.morale_state[i].broken() {
                    return false;
                }
                // Behind anything it is still to do, its work included.
                let mut plan = self.regiments.plan(i);
                if self.free(i) && plan.queue.is_empty() && !self.held_by_water(i) {
                    self.start_step(i, step)
                } else {
                    plan.queue.push(step) && self.regiments.set_plan(i, plan)
                }
            }
            Command::RemoveRegiment { regiment } => self.regiments.despawn(regiment),
            Command::TuneUnit { unit, stats } => {
                let Some(slot) = self.units.get_mut(unit as usize) else {
                    return false;
                };
                *slot = stats.sanitized();
                self.regiments.retune(unit, slot);
                true
            }
            Command::SetFormation {
                regiment,
                formation,
            } => match self.regiments.owner(regiment) {
                _ if self.on_wall(regiment) => false,
                Some(owner) if self.stances.can_command(pc.player, owner) => self
                    .regiments
                    .set_formation(regiment, formation, &self.units),
                _ => false,
            },
            Command::FallBack { regiment } => match self.regiments.resolve(regiment) {
                Some(i) if self.stances.can_command(pc.player, self.regiments.owner[i]) => {
                    if let Some(c) = &mut self.conquest {
                        // Falling back takes a worker off the plans.
                        c.blueprints.forget(i);
                    }
                    let to = self.fall_back_point(i);
                    let done = self.regiments.fall_back(regiment, to);
                    if done {
                        self.regiments.fresh(regiment, None);
                    }
                    done
                }
                _ => false,
            },
            Command::Brace { regiment, on } => match self.regiments.owner(regiment) {
                // The wall holds a regiment on it in its rank.
                _ if self.on_wall(regiment) => false,
                Some(owner) if self.stances.can_command(pc.player, owner) => {
                    self.regiments.brace(regiment, on, &self.units)
                }
                _ => false,
            },
            Command::Hold { regiment, on } => {
                // (On a wall it keeps to its stretch: see `manning::along`.)
                let done = self.commands(pc.player, regiment) && self.regiments.hold(regiment, on);
                if done && on {
                    self.regiments.fresh(regiment, None);
                    if let Some(c) = &mut self.conquest {
                        c.halt_along(regiment);
                    }
                }
                done
            }
            Command::Skirmish { regiment, on } => {
                self.commands(pc.player, regiment)
                    && self.regiments.set_skirmish(regiment, on, &self.units)
            }
            Command::Run { regiment } => {
                !self.on_wall(regiment)
                    && self.commands(pc.player, regiment)
                    && self.regiments.run(regiment)
            }
            Command::Torches { regiment, lit } => match self.regiments.owner(regiment) {
                Some(owner) if self.stances.can_command(pc.player, owner) => {
                    self.regiments.light(regiment, lit)
                }
                _ => false,
            },
            Command::Burn { regiment } => match self.regiments.resolve(regiment) {
                Some(i)
                    if self.stances.can_command(pc.player, self.regiments.owner[i])
                        && self.regiments.engaged[i].is_none()
                        && !self.regiments.morale_state[i].broken()
                        && self.weather_lets_fire() =>
                {
                    // The nearest of the woods and the jams against bridges
                    // in reach (docs/39, "Burning it").
                    let rivers = &mut self.flood.rivers;
                    let lit = (self.fires)
                        .tinder(
                            &self.terrain,
                            &self.regiments,
                            &self.units,
                            i,
                            rivers.unlit_jams(),
                        )
                        .filter(|&(x, y)| {
                            if rivers.light_jam(x, y) {
                                // A jam catching is told as woods catching are.
                                self.fires.kindled.push((x, y));
                                return true;
                            }
                            self.fires.kindle(&self.terrain, x, y)
                        });
                    lit.is_some()
                }
                _ => false,
            },
            Command::DeployZone { center, radius } => {
                self.deploy
                    .set_zone(pc.player, Zone { center, radius }, self.tick)
            }
            Command::Ready => self.deploy.set_ready(pc.player, self.tick),
            Command::Concede => self.judge.concede(pc.player),
            // Nobody hands an army to, or from, a party that is out.
            Command::HandOver { to } => {
                !self.is_out(pc.player) && !self.is_out(to) && self.stances.hand_over(pc.player, to)
            }
            Command::SpawnStructure {
                building,
                tile,
                turn,
            } => {
                let Some(conquest) = &mut self.conquest else {
                    return false;
                };
                let tile = (i32::from(tile.0), i32::from(tile.1));
                if usize::from(pc.player) >= MAX_PARTIES
                    || conquest
                        .check(
                            &[],
                            building,
                            tile,
                            turn,
                            &self.nav,
                            &self.regiments,
                            &self.terrain,
                        )
                        .is_err()
                    || conquest
                        .structures
                        .spawn(
                            pc.player,
                            building,
                            tile,
                            turn,
                            &mut self.nav,
                            &self.regiments,
                        )
                        .is_none()
                {
                    return false;
                }
                // A finished building stands on cleared ground.
                let [x, y, w, d] =
                    conquest.structures.buildings()[usize::from(building)].footprint(tile, turn);
                self.change_ground((y..y + d).flat_map(|y| (x..x + w).map(move |x| (x, y, false))));
                true
            }
            Command::AttackStructure {
                regiment,
                structure,
            } => {
                let r = self.regiments.resolve(regiment).filter(|&r| {
                    let owner = self.regiments.owner[r];
                    self.stances.can_command(pc.player, owner)
                        && !self.leaving_company(regiment)
                        && self.may_assault(owner, structure)
                        && !self.regiments.morale_state[r].broken()
                });
                let (Some(r), Some(conquest)) = (r, &mut self.conquest) else {
                    return false;
                };
                conquest.stop_work(r);
                conquest
                    .structures
                    .besiege(&mut self.regiments, r, structure);
                true
            }
            Command::Gather { regiment, node } => {
                let Some(conquest) = &mut self.conquest else {
                    return false;
                };
                match self.regiments.resolve(regiment) {
                    Some(r)
                        if self.regiments.owner[r] == pc.player
                            && !self.regiments.morale_state[r].broken() =>
                    {
                        conquest.order_gather(&mut self.regiments, r, node)
                    }
                    _ => false,
                }
            }
            Command::Trade { regiment, post } => {
                let Some(conquest) = &mut self.conquest else {
                    return false;
                };
                match self.regiments.resolve(regiment) {
                    Some(r)
                        if self.regiments.owner[r] == pc.player
                            && !self.regiments.morale_state[r].broken() =>
                    {
                        conquest.order_trade(&mut self.regiments, &self.stances, r, post)
                    }
                    _ => false,
                }
            }
            Command::Build {
                regiment,
                building,
                tile,
                turn,
            } => {
                let tile = (i32::from(tile.0), i32::from(tile.1));
                let laid = match (self.worker_of(pc.player, regiment), &mut self.conquest) {
                    (Some(r), Some(c)) => c.lay(
                        pc.player,
                        r,
                        building,
                        tile,
                        turn,
                        &mut self.nav,
                        &mut self.regiments,
                        &self.terrain,
                    ),
                    _ => false,
                };
                if laid {
                    self.siege_laid(pc.player, building);
                }
                laid
            }
            Command::BuildWall {
                regiment,
                building,
                from,
                to,
            } => {
                match (
                    self.optional_worker(pc.player, regiment),
                    &mut self.conquest,
                ) {
                    (Some(r), Some(c)) => c.lay_wall(
                        pc.player,
                        r,
                        building,
                        &walls::Line::straight(tile(from), tile(to)),
                        &mut self.nav,
                        &mut self.regiments,
                        &self.terrain,
                    ),
                    _ => false,
                }
            }
            Command::DrawLine {
                regiment,
                building,
                path,
                width,
            } => {
                let line = walls::Line::drawn(path, width);
                if self.is_dam_building(building) {
                    return (self.optional_worker(pc.player, regiment))
                        .is_some_and(|r| self.lay_dam(pc.player, r, building, &line));
                }
                match (
                    self.optional_worker(pc.player, regiment),
                    &mut self.conquest,
                ) {
                    (Some(r), Some(c)) => c.lay_wall(
                        pc.player,
                        r,
                        building,
                        &line,
                        &mut self.nav,
                        &mut self.regiments,
                        &self.terrain,
                    ),
                    _ => false,
                }
            }
            Command::RaiseWall {
                structure,
                regiment,
            } => {
                match (
                    self.optional_worker(pc.player, regiment),
                    &mut self.conquest,
                ) {
                    (Some(r), Some(c)) => {
                        c.raise_wall(pc.player, structure, r, &mut self.regiments)
                    }
                    _ => false,
                }
            }
            Command::PlanWall { building, from, to } => self.conquest.as_mut().is_some_and(|c| {
                c.plan_wall(
                    pc.player,
                    building,
                    &walls::Line::straight(tile(from), tile(to)),
                    &self.nav,
                    &self.regiments,
                    &self.terrain,
                )
            }),
            Command::PlanLine { building, path } => self.conquest.as_mut().is_some_and(|c| {
                let line = walls::Line::drawn(path, 1);
                c.plan_wall(
                    pc.player,
                    building,
                    &line,
                    &self.nav,
                    &self.regiments,
                    &self.terrain,
                )
            }),
            Command::DropPlan { from, to } => (self.conquest.as_mut())
                .is_some_and(|c| c.drop_plan(pc.player, tile(from), tile(to))),
            Command::ManWall {
                regiment,
                structure,
            } => {
                let Some(conquest) = &mut self.conquest else {
                    return false;
                };
                match self.regiments.resolve(regiment) {
                    Some(r) if self.stances.can_command(pc.player, self.regiments.owner[r]) => {
                        let owner = self.regiments.owner[r];
                        conquest.man_wall(
                            owner,
                            r,
                            structure,
                            &mut self.regiments,
                            &self.units,
                            &self.nav,
                        )
                    }
                    _ => false,
                }
            }
            Command::LeaveWall { structure } => self.leave_the_wall(pc.player, structure),
            Command::Climb {
                regiment,
                structure,
            } => {
                let r = self.regiments.resolve(regiment).filter(|&r| {
                    let owner = self.regiments.owner[r];
                    self.stances.can_command(pc.player, owner)
                        && !self.leaving_company(regiment)
                        && self.may_assault(owner, structure)
                });
                let (Some(r), Some(conquest)) = (r, &mut self.conquest) else {
                    return false;
                };
                if conquest.structures.get(structure).is_none() {
                    // A wall that is gone, though its side doesn't know: it
                    // goes there and finds out.
                    if (conquest.climb_remembered(r, &self.regiments, structure)).is_err() {
                        return false;
                    }
                    conquest.stop_work(r);
                    (conquest.structures).besiege(&mut self.regiments, r, structure);
                    return true;
                }
                conquest.climb_wall(r, structure, &mut self.regiments, &self.units, &self.nav)
            }
            Command::PlantStakes { regiment, building } => {
                let r = self
                    .regiments
                    .resolve(regiment)
                    .filter(|&r| self.stances.can_command(pc.player, self.regiments.owner[r]));
                let (Some(r), Some(conquest)) = (r, &mut self.conquest) else {
                    return false;
                };
                conquest.plant_stakes(r, &mut self.regiments, &self.units, building)
            }
            Command::WorkPlan { regiment } => {
                match (self.worker_of(pc.player, regiment), &mut self.conquest) {
                    (Some(r), Some(c)) => c.work_plans(pc.player, r, &self.regiments),
                    _ => false,
                }
            }
            Command::Clear {
                regiment,
                tile,
                size,
            }
            | Command::Fell {
                regiment,
                tile,
                size,
            } => {
                let side = 1..=clearing::MAX_CLEAR_SIDE;
                let (w, d) = (i32::from(size.0), i32::from(size.1));
                let area = [i32::from(tile.0), i32::from(tile.1), w, d];
                let work = match pc.command {
                    Command::Fell { .. } => clearing::Work::Fell,
                    _ => clearing::Work::Clear,
                };
                let clearable = self.clearable(area);
                match (self.worker_of(pc.player, regiment), &mut self.conquest) {
                    (Some(r), Some(c)) if side.contains(&w) && side.contains(&d) && clearable => {
                        c.clear(&mut self.regiments, r, area, work)
                    }
                    _ => false,
                }
            }
            Command::Dump { regiment, tile: t } => {
                let (x, y) = tile(t);
                let takes = (self.flood.rivers).takes_raft(&self.terrain, x, y, pc.player);
                match (self.worker_of(pc.player, regiment), &mut self.conquest) {
                    (Some(r), Some(c)) if takes => {
                        c.dump(pc.player, &mut self.regiments, r, (x, y))
                    }
                    _ => false,
                }
            }
            Command::Construct {
                regiment,
                structure,
            } => match self.worker_of(pc.player, regiment) {
                Some(r) => {
                    self.mend_dam(pc.player, r, structure)
                        || (self.conquest.as_mut()).is_some_and(|c| {
                            c.construct(pc.player, r, structure, &mut self.regiments)
                        })
                }
                None => false,
            },
            Command::CallOff { structure } => self
                .conquest
                .as_mut()
                .is_some_and(|c| c.call_off(pc.player, structure, &mut self.nav, &self.regiments)),
            Command::Train { structure, unit } => self
                .conquest
                .as_mut()
                .is_some_and(|c| c.train(&self.heroes, pc.player, structure, unit)),
            Command::Untrain { structure } => self
                .conquest
                .as_mut()
                .is_some_and(|c| c.untrain(&self.heroes, pc.player, structure)),
            Command::Upgrade { structure } => self
                .conquest
                .as_mut()
                .is_some_and(|c| c.upgrade(pc.player, structure)),
            Command::Research { structure, item } => self
                .conquest
                .as_mut()
                .is_some_and(|c| c.study(pc.player, structure, item)),
            Command::Rally { structure, at } => self
                .conquest
                .as_mut()
                .is_some_and(|c| c.set_rally(pc.player, structure, at)),
            Command::UsePower { power, target } => self.use_power(pc.player, power, target),
            Command::Cast {
                regiment,
                ability,
                target,
            } => self.cast(pc.player, regiment, ability, target),
            Command::Evolve { regiment, into } => self.conquest.as_mut().is_some_and(|c| {
                c.evolve(&mut self.regiments, &self.units, pc.player, regiment, into)
            }),
            Command::Ransom { from, unit } => self.ransom(pc.player, from, unit),
            Command::Recruit { from, unit } => self.recruit(pc.player, from, unit),
            Command::Steer {
                regiment,
                move_heading,
                face,
                gait,
                seq,
            } => self.steer(pc.player, regiment, move_heading, face, gait, seq),
            Command::Strike {
                regiment,
                aim,
                power,
            } => self.strike(pc.player, regiment, aim, power),
            Command::Guard { regiment, up } => self.guard(pc.player, regiment, up),
            Command::Execute { stockade } => self.execute(pc.player, stockade),
            Command::Barter {
                trader,
                hamlet,
                buy,
            } => self.barter(pc.player, trader, hamlet, buy),
            Command::Gift { hamlet, lots } => self.gift(pc.player, hamlet, lots),
            Command::Hire { hamlet, kind } => self.hire(pc.player, hamlet, kind),
            Command::Dismiss { regiment } => self.dismiss(pc.player, regiment),
            Command::Rumour { hamlet, at } => self.rumour(pc.player, hamlet, at),
            Command::BuyItem { hero, hamlet, slot } => self.buy_item(pc.player, hero, hamlet, slot),
            Command::Rob { site } => self.rob(pc.player, site),
            Command::KeepGrain => self.keep_grain(pc.player),
            Command::HireCompany { company } => self.hire_company(pc.player, company),
            Command::DismissCompany { company } => self.dismiss_company(pc.player, company),
            Command::Outbid { company } => self.outbid(pc.player, company),
            Command::FocusTower { structure, target } => {
                self.focus_tower(pc.player, structure, target)
            }
            Command::Spillway { structure, open } => self.spillway(pc.player, structure, open),
            Command::LightBeacon { beacon } => self.light_beacon(pc.player, beacon),
            Command::Council { what, at } => self.call_council(pc.player, what, at),
            Command::SetGate { structure, mode } => self.conquest.as_mut().is_some_and(|c| {
                let s = &mut c.structures;
                let Some(i) = s.usable(structure, pc.player).filter(|&i| s.is_gate(i)) else {
                    return false;
                };
                s.set_gate(i, mode);
                true
            }),
            Command::RemoveStructure { structure } => self.conquest.as_mut().is_some_and(|c| {
                c.structures
                    .despawn(structure, &mut self.nav, &self.regiments)
            }),
        }
    }

    /// `player` uses faction power `power` on `target` (see
    /// [`Command::UsePower`]). A regiment shifted stops what it was doing
    /// and looks about it from where it stands now.
    fn use_power(&mut self, player: PlayerId, power: u8, target: PowerTarget) -> bool {
        if self.power_silenced(player, target) {
            return false;
        }
        let Some(c) = &mut self.conquest else {
            return false;
        };
        // Foreclose needs a camp to take before it is paid for.
        let foreclose = match (
            c.powers.stats().get(usize::from(power)).map(|p| p.effect),
            target,
        ) {
            (Some(PowerEffect::Foreclose { tiles }), PowerTarget::Point(at)) => {
                match self.camps.foreclosable(&self.regiments, at, tiles) {
                    Some(k) => Some(k),
                    None => return false,
                }
            }
            _ => None,
        };
        let cast = c.use_power(
            &mut self.regiments,
            &self.nav,
            &self.units,
            &self.stances,
            player,
            power,
            target,
            self.tick,
        );
        if let (Cast::Done, Some(k)) = (cast, foreclose) {
            let lasts = (c.powers.stats().get(usize::from(power))).map_or(0, |p| p.duration_ticks);
            let mut slots = [0; camps::MAX_CAMP_REGIMENTS];
            let n = (self.camps).foreclose(
                &mut self.regiments,
                k,
                player,
                self.tick + lasts,
                &mut slots,
            );
            for &i in &slots[..n] {
                self.vision
                    .start(&self.regiments, &self.units, &self.terrain, i);
            }
        }
        if let (Cast::Done, PowerTarget::Shift { regiment, .. }) = (cast, target)
            && let Some(r) = self.regiments.resolve(regiment)
        {
            c.stop_work(r);
            c.leave_wall(&mut self.regiments, r);
            self.vision
                .start(&self.regiments, &self.units, &self.terrain, r);
        }
        // A summoned regiment looks about it from where it stands.
        if let Cast::Raised(h) = cast {
            self.vision.start(
                &self.regiments,
                &self.units,
                &self.terrain,
                h.index as usize,
            );
        }
        cast != Cast::Refused
    }

    /// `player` tells their tower `structure` whom to shoot first (see
    /// [`Command::FocusTower`]).
    fn focus_tower(
        &mut self,
        player: PlayerId,
        structure: StructureHandle,
        target: Option<RegimentHandle>,
    ) -> bool {
        let Some(c) = &mut self.conquest else {
            return false;
        };
        let Some(i) = c
            .structures
            .owned(structure, player)
            .filter(|&i| c.structures.is_tower(i))
        else {
            return false;
        };
        let target = match target {
            None => None,
            Some(h) => {
                let Some(j) = self.regiments.resolve(h) else {
                    return false;
                };
                let enemy = self.regiments.owner[j];
                if !self.stances.hostile(player, enemy) || !self.vision.sees(player, j, enemy) {
                    return false;
                }
                Some(h)
            }
        };
        c.structures.set_focus(i, target);
        true
    }

    /// Whether a power `player` uses on something at `at` would be
    /// silenced by an enemy Bell Tower (see [`towers`]).
    pub fn silenced(&self, player: PlayerId, at: FxVec2) -> bool {
        self.conquest
            .as_ref()
            .is_some_and(|c| c.structures.silenced(&self.stances, player, at))
    }

    /// Whether `player`'s power on `target` would be silenced: what it
    /// lands on (a shift's regiment where it stands) is near an enemy Bell
    /// Tower that has just tolled. A power on the caster never is.
    pub fn power_silenced(&self, player: PlayerId, target: PowerTarget) -> bool {
        let Some(c) = &self.conquest else {
            return false;
        };
        let regiment_at = |h| self.regiments.position(h);
        let at = match target {
            PowerTarget::Caster => None,
            PowerTarget::Structure(h) => c.structures.resolve(h).map(|i| c.structures.centre(i)),
            PowerTarget::Regiment(h) | PowerTarget::Shift { regiment: h, .. } => regiment_at(h),
            PowerTarget::Point(at) => Some(at),
        };
        at.is_some_and(|at| self.silenced(player, at))
    }

    /// Whether faction power `power`, a summons, has room to put its
    /// regiment down round `player`'s Shrine `shrine`: the room check a
    /// use of it is refused by (the Honor and cooldown aside, see
    /// [`World::can_use_power`]). False for any other power.
    pub fn can_summon_at(&self, player: PlayerId, power: u8, shrine: StructureHandle) -> bool {
        self.conquest.as_ref().is_some_and(|c| {
            c.can_summon_at(
                &self.regiments,
                &self.nav,
                &self.units,
                player,
                power,
                shrine,
            )
        })
    }

    /// The faction powers of this Conquest match (none outside one).
    pub fn powers(&self) -> &[PowerStats] {
        self.conquest.as_ref().map_or(&[], |c| c.powers.stats())
    }

    /// Whether `player` could use faction power `power` now, and if not,
    /// why: the check [`Command::UsePower`] makes before its target.
    pub fn can_use_power(&self, player: PlayerId, power: u8) -> Result<(), Refusal> {
        let c = self.conquest.as_ref().ok_or(Refusal::NoBuildings)?;
        c.can_use_power(player, power, self.tick).map(|_| ())
    }

    /// Ticks until `player` can use faction power `power` again: 0 when it
    /// is ready.
    pub fn power_cooling(&self, player: PlayerId, power: u8) -> u32 {
        self.conquest
            .as_ref()
            .map_or(0, |c| c.powers.cooling(player, power, self.tick))
    }

    /// Ticks left of the haste on building `h` (see [`powers`]).
    pub fn structure_haste(&self, h: StructureHandle) -> u16 {
        self.conquest
            .as_ref()
            .map_or(0, |c| c.structures.haste_left(h))
    }

    /// Ticks left of the haste on regiment `h` (see [`powers`]).
    pub fn regiment_haste(&self, h: RegimentHandle) -> u16 {
        self.regiments.haste_left(h)
    }

    /// Ticks left of regiment `h`'s march (see [`powers`]).
    pub fn regiment_march(&self, h: RegimentHandle) -> u16 {
        self.regiments.march_left(h)
    }

    /// Ticks left that regiment `h` can't rout (see [`powers`]).
    pub fn regiment_steadfast(&self, h: RegimentHandle) -> u16 {
        self.regiments.steadfast_left(h)
    }

    /// Ticks left of regiment `h`'s life as a summoned regiment (see
    /// [`powers`]): 0 for one that isn't summoned.
    pub fn regiment_summoned(&self, h: RegimentHandle) -> u16 {
        self.regiments.summoned_left(h)
    }

    /// `player`'s faction meter in this Conquest match.
    pub fn meter(&self, player: PlayerId) -> Meter {
        (self.conquest.as_ref())
            .and_then(|c| c.meters.get(usize::from(player)).copied())
            .unwrap_or_default()
    }

    /// [`World::worker_of`] for an order that may name no worker: `None`
    /// when one is named but isn't `player`'s, `Some(None)` when none is.
    fn optional_worker(
        &self,
        player: PlayerId,
        h: Option<RegimentHandle>,
    ) -> Option<Option<usize>> {
        match h {
            Some(h) => self.worker_of(player, h).map(Some),
            None => Some(None),
        }
    }

    /// The slot of `player`'s regiment `h`, if it is theirs and not
    /// broken: one they can set to work.
    fn worker_of(&self, player: PlayerId, h: RegimentHandle) -> Option<usize> {
        self.regiments.standing(h, player)
    }

    /// A tick of workers clearing land (see [`clearing`]): timber paid,
    /// the cleared tiles opened, and buildings laid on cleared footprints.
    fn clear_land(&mut self) {
        let Some(c) = &mut self.conquest else {
            return;
        };
        c.clearing.update(
            &mut self.regiments,
            &self.units,
            &c.units,
            &self.terrain,
            &self.flood.rivers,
        );
        if c.clearing.done.is_empty() {
            return;
        }
        // Taken out and put back, so the list keeps its room. The cleared
        // tiles change the ground together, before any building is laid.
        let done = core::mem::take(&mut c.clearing.done);
        let tick = self.tick;
        for d in &done {
            match *d {
                clearing::Done::Tile {
                    x,
                    y,
                    owner,
                    pays,
                    burnt,
                    logs,
                } => {
                    c.economy.earn_grub(owner, pays, &self.regiments, &c.units);
                    let rivers = &mut self.flood.rivers;
                    if logs > 0 {
                        rivers.fell_in(&self.terrain, x, y, logs, owner, tick);
                    } else if burnt {
                        // Bank woods burnt off topple as a fire's do.
                        rivers.topple(&self.terrain, x, y, tick);
                    }
                }
                clearing::Done::Unjam { x, y, owner, mass } => {
                    if self.flood.rivers.pull_jam(x, y, mass) {
                        let grub = rivers::debris::piers::UNJAM_GRUB;
                        c.economy.earn_grub(owner, grub, &self.regiments, &c.units);
                    }
                }
                clearing::Done::Raft { x, y, owner } => {
                    // Paid for only when the raft goes in.
                    let raft = rivers::debris::RAFT_GRUB;
                    if c.economy.can_afford(owner, raft, 0)
                        && self.flood.rivers.dump(&self.terrain, x, y, owner, tick)
                    {
                        c.economy.spend(owner, raft, 0);
                    }
                }
                _ => {}
            }
        }
        self.change_ground(done.iter().filter_map(|d| match *d {
            clearing::Done::Tile { x, y, burnt, .. } => Some((x, y, burnt)),
            _ => None,
        }));
        for d in &done {
            match *d {
                clearing::Done::Tile { .. }
                | clearing::Done::Raft { .. }
                | clearing::Done::Unjam { .. } => {}
                clearing::Done::Lay { r, pledge } => {
                    if let Some(c) = &mut self.conquest {
                        c.lay_pledged(r, pledge, &mut self.nav, &mut self.regiments, &self.terrain);
                    }
                }
                clearing::Done::Refund { pledge } => {
                    if let Some(c) = &mut self.conquest {
                        c.economy.refund(pledge.owner, pledge.grub, pledge.marrow);
                    }
                }
            }
        }
        if let Some(c) = &mut self.conquest {
            c.clearing.done = done;
        }
    }

    /// The one way the ground changes mid-match (docs/32-changing-land.md):
    /// nothing grows on `tiles` any more. Their cover goes, thicket stops
    /// standing on the walkable grid, the change goes into the state hash,
    /// and the game is told ([`Event::Cleared`]). Tiles with nothing
    /// growing are left as they are.
    pub(crate) fn change_ground(&mut self, tiles: impl IntoIterator<Item = (i32, i32, bool)>) {
        let mut thicket = Vec::new();
        let mut going = Vec::new();
        for (x, y, burnt) in tiles {
            // Nothing to change (and no copy of a shared terrain made)
            // where nothing grows.
            if self.terrain.growth(x, y) == Growth::Open {
                continue;
            }
            let Some(was) = self.terrain.clear(x, y) else {
                continue;
            };
            if was == Growth::Thicket {
                thicket.push([x, y, 1, 1]);
            }
            going.push((x, y, self.terrain.going_percent(x, y)));
            if !self.scratch {
                self.events.cleared(x, y, was, burnt);
            }
            // Nothing is left to burn there (cleared by workers; a tile
            // that burned out is out of the fires already).
            self.fires.put_out(x, y);
        }
        if !thicket.is_empty() {
            self.nav.set_built_all(&thicket, false, &self.regiments);
        }
        // Routes price the ground anew: open where woods stood.
        if !going.is_empty() {
            self.nav.set_going(&going, &self.regiments);
        }
    }

    /// [`Command::SpawnHero`]: `player` puts hero `unit` down at
    /// `position`, at `level`.
    fn spawn_hero(
        &mut self,
        player: PlayerId,
        unit: UnitId,
        position: FxVec2,
        facing: Angle,
        level: u8,
    ) -> bool {
        let Some(stats) = self.units.get(usize::from(unit)).copied() else {
            return false;
        };
        let Some(growth) = self.roster.get(usize::from(unit)).and_then(|u| u.hero) else {
            return false;
        };
        let kit = self.roster[usize::from(unit)].kit;
        if usize::from(player) >= MAX_PARTIES
            || !(1..=heroes::MAX_LEVEL).contains(&level)
            || self.heroes.check_place(player, unit).is_err()
            || !self.nav.standable(player, position)
        {
            return false;
        }
        if self.deploying() && (self.deploy.zone(player)).is_some_and(|z| !z.contains(position)) {
            return false;
        }
        let Some(h) = (self.regiments).spawn(player, unit, position, facing, &stats) else {
            return false;
        };
        let kit = (growth, kit);
        (self.heroes).raised(&mut self.regiments, &stats, kit, player, unit, h, level);
        self.vision.start(
            &self.regiments,
            &self.units,
            &self.terrain,
            h.index as usize,
        );
        true
    }

    /// [`Command::SpawnRegiment`]: a full-strength regiment of `unit` for
    /// `player`, on ground a soldier can stand on (a regiment set down off
    /// the edge, in deep water or inside a cliff would fall or be stuck
    /// from its first tick) and inside their zone while deploying, if they
    /// have one.
    fn spawn_regiment(
        &mut self,
        player: PlayerId,
        unit: UnitId,
        position: FxVec2,
        facing: Angle,
    ) -> Option<RegimentHandle> {
        let stats = self.units.get(usize::from(unit))?;
        if !self.nav.standable(player, position)
            || (self.deploying()
                && (self.deploy.zone(player)).is_some_and(|z| !z.contains(position)))
        {
            return None;
        }
        let h = (self.regiments).spawn(player, unit, position, facing, stats)?;
        // Hidden or seen from the moment it is placed.
        (self.vision).start(
            &self.regiments,
            &self.units,
            &self.terrain,
            h.index as usize,
        );
        Some(h)
    }

    /// [`Command::SpawnCopy`]: a hero raised at `level` with its `items`,
    /// or a regiment of `models` soldiers, `files` to a rank, at veteran
    /// rank `rank`.
    fn spawn_copy(
        &mut self,
        player: PlayerId,
        unit: UnitId,
        (position, facing): (FxVec2, Angle),
        (files, models, rank, lore): (u16, u16, u8, research::Lore),
        level: u8,
        items: [Option<items::ItemId>; items::SLOTS],
    ) -> bool {
        if level > 0 {
            if !self.spawn_hero(player, unit, position, facing, level) {
                return false;
            }
            if let Some(h) = self.heroes.find(player, unit).and_then(|h| h.regiment) {
                self.regiments.lore[h.index as usize] = lore.0;
                for item in items.into_iter().flatten() {
                    if usize::from(item) < items::ITEMS.len() {
                        (self.heroes).give(h, item, &mut self.regiments, &self.units, &self.roster);
                    }
                }
            }
            return true;
        }
        let Some(h) = self.spawn_regiment(player, unit, position, facing) else {
            return false;
        };
        let stats = self.units[usize::from(unit)];
        fork::wear(
            &mut self.regiments,
            h.index as usize,
            &stats,
            models,
            files,
            rank,
        );
        self.regiments.lore[h.index as usize] = lore.0;
        true
    }

    /// Put the regiments that finished training this tick on the field,
    /// out of the building's front (its south side as drawn, turned with
    /// it), facing out of it and marching to its rally point.
    fn raise_trained(&mut self) {
        let Some(conquest) = &mut self.conquest else {
            return;
        };
        // Taken out and put back, so the list keeps its room.
        let trained = core::mem::take(&mut conquest.production.trained);
        for t in &trained {
            let spawned = self
                .units
                .get(usize::from(t.unit))
                .and_then(|stats| self.regiments.spawn(t.owner, t.unit, t.at, t.facing, stats));
            let Some(h) = spawned else {
                // No room for it: what it cost comes back.
                let (grub, marrow) = conquest.price(&self.heroes, t.owner, t.unit);
                conquest.economy.refund(t.owner, grub, marrow);
                continue;
            };
            // The rank of a fallen one whose standard came home.
            let rank = conquest.standards.claim(t.owner, t.unit);
            self.regiments.xp[h.index as usize] = veterancy::xp_for(rank);
            let u = conquest.unit(t.unit);
            if let Some(growth) = u.hero {
                let stats = &self.units[usize::from(t.unit)];
                let kit = (growth, u.kit);
                (self.heroes).raised(&mut self.regiments, stats, kit, t.owner, t.unit, h, 1);
            }
            self.vision.start(
                &self.regiments,
                &self.units,
                &self.terrain,
                h.index as usize,
            );
            if let Some(target) = t.rally {
                self.regiments.order(
                    h,
                    Order {
                        target,
                        facing: None,
                        files: 0,
                        pace: Fx::ZERO,
                    },
                );
                let i = h.index as usize;
                stand_back(&mut self.regiments, &self.units, &self.nav, &self.combat, i);
            }
        }
        conquest.production.trained = trained;
    }

    /// Regiment `h` was given another order: it stops attacking any
    /// building, gathering, trading and planting stakes (see
    /// `Conquest::stop_work`).
    pub(crate) fn leave_off(&mut self, h: RegimentHandle) {
        if let (Some(conquest), Some(i)) = (&mut self.conquest, self.regiments.resolve(h)) {
            conquest.stop_work(i);
        }
    }

    /// Whether `player` may give regiment `h` orders.
    fn commands(&self, player: PlayerId, h: RegimentHandle) -> bool {
        self.regiments
            .owner(h)
            .is_some_and(|owner| self.stances.can_command(player, owner))
            && !self.leaving_company(h)
    }

    /// Whether slot `i` has nothing to carry out: no march, no enemy to
    /// attack and no work.
    fn free(&self, i: usize) -> bool {
        self.regiments.idle(i)
            && self
                .conquest
                .as_ref()
                .is_none_or(|c| !c.has_job(&self.regiments, i))
    }

    /// Whether slot `i` waits at the water's edge to finish its march: its
    /// queued orders wait too. (One a wall or a cliff stopped goes on to
    /// the next.) It is the water that stops it if any lies shut between.
    fn held_by_water(&self, i: usize) -> bool {
        let Some(orders::Wait {
            march: orders::Step::Move { target, .. },
            open,
        }) = self.regiments.plan(i).waits
        else {
            return false;
        };
        let (tread, here) = (self.regiments.tread(i), self.regiments.position[i]);
        let way = target - here;
        let steps = way.x.abs().max(way.y.abs()).ceil_int().max(1);
        open || (0..=steps)
            .map(|k| here + way * Fx::from_ratio(k, steps))
            .filter(|&p| self.nav.blocked(tread, p))
            .any(|p| {
                let (x, y) = (p.x.floor_int(), p.y.floor_int());
                self.terrain.tile_under_water(x, y) || self.nav.flooded(p) || self.moat_at(p)
            })
    }

    /// Send regiment `h` on the march `step` (a [`orders::Step::Move`]);
    /// the caller has checked who may order it.
    fn march(&mut self, h: RegimentHandle, step: orders::Step) -> bool {
        let orders::Step::Move {
            target,
            facing,
            files,
            pace,
            hunt,
            brigade,
        } = step
        else {
            return false;
        };
        // The same order sent again to a regiment marching in that
        // brigade changes nothing.
        if brigade != 0
            && (self.regiments.resolve(h)).is_some_and(|i| {
                let regs = &self.regiments;
                let pace = regs.pace_for(i, pace);
                (self.brigades).marching_to(regs, i, brigade, target, facing, pace, hunt)
            })
        {
            return true;
        }
        let order = Order {
            target,
            facing,
            files,
            pace,
        };
        if !self.regiments.order(h, order) {
            return false;
        }
        let i = h.index as usize;
        stand_back(&mut self.regiments, &self.units, &self.nav, &self.combat, i);
        self.leave_off(h);
        // Not while the armies deploy (nobody marches yet), and not
        // workers or caravans, who go about their own business.
        if brigade != 0 && !self.deploying() && !self.is_worker(h) && !self.trades(h) {
            self.brigades.join(&mut self.regiments, i, brigade, hunt);
        }
        true
    }

    /// Send regiment `h` at the enemy regiment `target`, if its side is
    /// hostile and can see it.
    fn charge_at(&mut self, h: RegimentHandle, target: RegimentHandle) -> bool {
        let (Some(owner), Some(enemy)) = (self.regiments.owner(h), self.regiments.owner(target))
        else {
            return false;
        };
        if !self.stances.hostile(owner, enemy) || !self.faces(owner, target) {
            return false;
        }
        let done = self.regiments.attack(h, target);
        if done {
            self.leave_off(h);
            self.provoke(owner, target);
        }
        done
    }

    /// Slot `i` takes up `step`, keeping the rest of its queue. False when
    /// the step can't be carried out (its target gone or unseen).
    fn start_step(&mut self, i: usize, step: orders::Step) -> bool {
        let h = self.regiments.handle(i);
        let done = match step {
            orders::Step::Move { .. } => self.march(h, step),
            orders::Step::Attack { target } => self.charge_at(h, target),
        };
        if done {
            let hunt = matches!(step, orders::Step::Move { hunt: true, .. });
            self.regiments.on_hunt(i, hunt.then_some(step));
        }
        done
    }

    /// Queued orders and attack-moves (see [`orders`]): a regiment on an
    /// attack-move that sees an enemy near turns on it, setting its march
    /// aside; one with nothing left to do takes up its next queued step.
    fn advance_orders(&mut self) {
        self.ways_open();
        for i in 0..self.regiments.alive.len() {
            let regs = &self.regiments;
            if !regs.alive[i]
                || !regs.planned(i)
                || regs.on_wall[i]
                || regs.engaged[i].is_some()
                || regs.falling_back[i] > 0
                || regs.morale_state[i].broken()
            {
                continue;
            }
            let plan = regs.plan(i);
            // Waiting for a way there: off again, if it isn't after an
            // enemy or still walking out of the water.
            if let Some(orders::Wait { march, open: true }) = plan.waits
                && regs.attack_target[i].is_none()
                && (regs.target[i].is_none() || regs.seeks_place(i))
                && !self.brigades.steers(regs, i)
            {
                self.regiments.set_wait(i, None);
                self.nav.lost(i);
                self.start_step(i, march);
                continue;
            }
            // One a brigade steers has not arrived when it gets to the
            // point it was given to walk at: its brigade sends it on
            // (see `Brigades::step`).
            let led = self.brigades.steers(regs, i);
            if let Some(hunt) = plan.hunt {
                // A beaten foe is left to run.
                if let Some(t) = regs.attack_target[i]
                    && regs
                        .resolve(t)
                        .is_none_or(|j| regs.morale_state[j].broken())
                {
                    self.regiments.attack_target[i] = None;
                }
                let regs = &self.regiments;
                if plan.diverted {
                    // The way to it shut (a gate, a fallen bridge): it is
                    // left alone.
                    if (self.tick + i as u32).is_multiple_of(orders::HUNT_EVERY)
                        && let Some(j) = regs.attack_target[i].and_then(|t| regs.resolve(t))
                        && !self.can_get_at(i, j)
                    {
                        self.regiments.attack_target[i] = None;
                    }
                    // The fight is over: the march goes on.
                    if self.regiments.attack_target[i].is_none() {
                        self.start_step(i, hunt);
                    }
                } else if regs.idle(i) && !led {
                    // Arrived: the attack-move is done.
                    self.regiments.on_hunt(i, None);
                } else if regs.target[i].is_some()
                    && regs.attack_target[i].is_none()
                    && (self.tick + i as u32).is_multiple_of(orders::HUNT_EVERY)
                    && let Some(foe) = self.foe_near(i, hunt)
                    && self.charge_at(self.regiments.handle(i), foe)
                {
                    let plan = orders::Plan {
                        diverted: true,
                        ..plan
                    };
                    self.regiments.set_plan(i, plan);
                }
            }
            while !led && self.free(i) {
                let mut plan = self.regiments.plan(i);
                // (Looked along the way only if something is queued.)
                let Some(step) = plan.queue.pop().filter(|_| !self.held_by_water(i)) else {
                    break;
                };
                self.regiments.set_plan(i, plan);
                if self.start_step(i, step) {
                    break;
                }
            }
        }
    }

    /// Regiments that every way was shut to (see [`orders::Wait`]) set out
    /// again where water that fell, froze or was bridged has opened one.
    /// Only then is it looked at, by whether the two ends are joined: a
    /// waiting regiment costs no search. One a gate or a wall kept out does
    /// not walk in when that opens, long after it was told to; one held by
    /// water takes any way that opens.
    fn ways_open(&mut self) {
        let freed = self.nav.take_freed();
        if freed == nav::Freed::default() {
            return;
        }
        for i in 0..self.regiments.alive.len() {
            let regs = &self.regiments;
            if !regs.alive[i] {
                continue;
            }
            let (tread, here) = (regs.tread(i), regs.position[i]);
            if let Some(wait) = regs.plan(i).waits
                && let orders::Step::Move { target, .. } = wait.march
                && !wait.open
                && self.nav.way_to(tread, here, target)
            {
                let open = freed.water || self.held_by_water(i);
                let wait = orders::Wait { open: true, ..wait };
                self.regiments.set_wait(i, open.then_some(wait));
            } else if let Some(target) = regs.target[i]
                && freed.water
                && regs.attack_target[i].is_some()
                && self.nav.ends_short(i)
                && self.nav.way_to(tread, here, target)
            {
                // Sent at an enemy, it stood as near as it could get.
                self.nav.lost(i);
            }
        }
    }

    /// Whether slot `i`'s regiment can fight slot `j`'s: with its bows from
    /// where it stands, or by walking up to it.
    fn can_get_at(&self, i: usize, j: usize) -> bool {
        let regs = &self.regiments;
        let (here, there) = (regs.position[i], regs.position[j]);
        let range = self.units[usize::from(regs.unit[i])].range;
        (range > Fx::ZERO && (self.terrain).in_range(self.vision.reach_at(range, j), here, there))
            || self.nav.joined(regs.tread(i), here, there)
    }

    /// The nearest enemy regiment slot `i`'s side can see and get at,
    /// standing (and not on a wall, out of the reach of those below) and
    /// within [`orders::HUNT_RADIUS`] of it (or its bows' reach, if
    /// further); for one advancing in line, the one opposite it (see
    /// below).
    /// Looked up in last tick's combat grid, so a regiment that
    /// only arrived this tick is noticed at the next look.
    fn foe_near(&self, i: usize, hunt: orders::Step) -> Option<RegimentHandle> {
        let regs = &self.regiments;
        let owner = regs.owner[i];
        let reach = self.units[regs.unit[i] as usize]
            .range
            .max(orders::HUNT_RADIUS);
        let here = regs.position[i];
        // One advancing in line with a brigade takes the enemy opposite
        // it, not whichever is nearest: across the way counts double (and
        // back along it, behind, double too), and a foe friends already
        // fight or go for counts as further by the hunt's reach for each,
        // so a line takes on a line. And while friends of its line fight
        // near by, one with nothing in reach looks as far as its brigade
        // halts for them, so a wing the enemy's line does not reach wheels
        // in on its flank instead of walking on past.
        let line = match hunt {
            orders::Step::Move {
                brigade, target, ..
            } if brigade != 0 => {
                let ahead =
                    (self.brigades.heading(regs, i)).unwrap_or((target - here).normalized());
                (ahead != FxVec2::ZERO).then_some((ahead, brigade))
            }
            _ => None,
        };
        let look = |reach: Fx, wide: bool| {
            let mut best: Option<(Fx, usize)> = None;
            let slack = reach + self.combat.max_step();
            self.combat.near_enemies(here, slack, owner, |j| {
                if !regs.alive[j]
                    || regs.on_wall[j]
                    || regs.morale_state[j].broken()
                    || !regs.fights(&self.stances, i, j)
                {
                    return;
                }
                let to = regs.position[j] - here;
                let d = to.length();
                let mut score = line.map_or(d, |(ahead, _)| {
                    let along = to.dot(ahead);
                    let along = if along < Fx::ZERO {
                        Fx::ZERO - along * 2
                    } else {
                        along
                    };
                    along + to.dot(brigades::right_of(ahead)).abs() * 2
                });
                // (A regiment filed in more than one cell is met more than
                // once.)
                if d > reach
                    || best.is_some_and(|b| b.1 == j || (score, j) >= b)
                    || !self.vision.sees(owner, j, regs.owner[j])
                    || !self.can_get_at(i, j)
                    // Looking further, only one with open ground straight
                    // to it: not over a wall or across deep water.
                    || (wide && self.nav.blocks(self.regiments.tread(i), here, regs.position[j]))
                {
                    return;
                }
                if line.is_some() {
                    let foe = Some(regs.handle(j));
                    let on = (0..regs.alive.len())
                        .filter(|&k| {
                            (regs.attack_target[k] == foe || regs.engaged[k] == foe)
                                && regs.alive[k]
                                && regs.owner[k] == owner
                        })
                        .count();
                    score += orders::HUNT_RADIUS * on as i32;
                }
                if best.is_none_or(|b| (score, j) < b) {
                    best = Some((score, j));
                }
            });
            best.map(|(_, j)| regs.handle(j))
        };
        look(reach, false).or_else(|| match line {
            Some((_, number))
                if reach < brigades::HUNT_NEAR
                    && brigades::fights_near(regs, owner, number, here) =>
            {
                look(brigades::HUNT_NEAR, true)
            }
            _ => None,
        })
    }

    /// Where regiment slot `i` falls back to: [`combat::FALL_BACK_TILES`]
    /// straight back from the foe it is fighting, or behind it if it isn't
    /// fighting, kept on the map.
    fn fall_back_point(&self, i: usize) -> FxVec2 {
        let regs = &self.regiments;
        let here = regs.position[i];
        let behind = regs.facing[i].to_vec() * -Fx::ONE;
        let away = regs
            .foe(i)
            .map(|j| here - regs.position[j])
            .filter(|d| *d != FxVec2::ZERO)
            .map_or(behind, FxVec2::normalized);
        let to = here + away * combat::FALL_BACK_TILES;
        if self.map_tiles == 0 {
            return to;
        }
        let edge = Fx::from_int(self.map_tiles as i32);
        FxVec2::new(to.x.clamp(Fx::ZERO, edge), to.y.clamp(Fx::ZERO, edge))
    }

    /// Deployment: put `player`'s `regiment` straight down at `position`,
    /// inside their zone, on the map and on ground it can stand on.
    fn place(
        &mut self,
        player: PlayerId,
        regiment: RegimentHandle,
        position: FxVec2,
        facing: Option<Angle>,
        files: u16,
    ) -> bool {
        let edge = Fx::from_int(self.map_tiles as i32);
        let on_map =
            (Fx::ZERO..=edge).contains(&position.x) && (Fx::ZERO..=edge).contains(&position.y);
        let Some(r) = self.regiments.get(regiment) else {
            return false;
        };
        // Whoever commands the regiment places it, inside its owner's zone.
        let allowed = self.stances.can_command(player, r.owner)
            && on_map
            && self
                .deploy
                .zone(r.owner)
                .is_some_and(|z| z.contains(position))
            && self.nav.walkable(r.owner, position);
        let Some(i) = allowed
            .then(|| {
                self.regiments
                    .place(regiment, position, facing.unwrap_or(r.facing), files)
            })
            .flatten()
        else {
            return false;
        };
        self.vision
            .start(&self.regiments, &self.units, &self.terrain, i);
        true
    }

    /// Whether the armies are still deploying: time stands still, and only
    /// placing, formations and readiness are accepted (see [`deploy`]).
    pub fn deploying(&self) -> bool {
        self.deploy.active(self.tick)
    }

    /// `player`'s deployment zone, if the match has a deployment phase.
    pub fn deploy_zone(&self, player: PlayerId) -> Option<Zone> {
        self.deploying().then(|| self.deploy.zone(player)).flatten()
    }

    /// Whether `player` has said they are done deploying.
    pub fn deploy_ready(&self, player: PlayerId) -> bool {
        self.deploy.is_ready(player)
    }

    /// Ticks of battle so far: the ticks since deployment ended, or all of
    /// them in a match without one.
    pub fn battle_ticks(&self) -> u32 {
        self.deploy.battle_ticks(self.tick)
    }

    /// Ticks until the battle starts, while deploying.
    pub fn deploy_ticks_left(&self) -> u32 {
        self.deploy.ticks_left(self.tick)
    }

    /// Who fights whom.
    pub fn stances(&self) -> &Stances {
        &self.stances
    }

    /// Whether `a`'s regiments fight `b`'s (see [`Stances::hostile`]).
    pub fn hostile(&self, a: PlayerId, b: PlayerId) -> bool {
        self.stances.hostile(a, b)
    }

    /// Whether the ground is dry enough for woods to catch (see
    /// [`Command::Burn`]).
    pub fn weather_lets_fire(&self) -> bool {
        self.sky.wet() < fire::DAMP_WET
    }

    /// Whether `regiment` touches burning woods (see [`fire`]): it burns,
    /// and is never hidden.
    pub fn in_fire(&self, regiment: RegimentHandle) -> bool {
        self.regiments
            .resolve(regiment)
            .is_some_and(|i| self.vision.in_fire(i))
    }

    /// The tiles burning now, by row then column (see [`fire`]).
    pub fn fires(&self) -> &[Burn] {
        self.fires.burning()
    }

    /// One tick of the fires, a storm's lightning first (before the fallen are taken off the field,
    /// so those the fire kills fall with the rest): the tiles that burn out
    /// go through the ground change as burnt.
    fn burn(&mut self) {
        let strike =
            (self.fires).lightning(self.tick, &self.terrain, self.sky.weather(), self.sky.wet());
        if let Some((x, y, caught)) = strike
            && !self.scratch
        {
            self.events.lightning(x, y, caught);
        }
        self.fires.update(
            self.tick,
            &self.terrain,
            self.sky.weather(),
            self.sky.wet(),
            self.sky
                .season(self.tick)
                .map_or(100, |s| s.season.fire_percent()),
            &mut self.regiments,
            &self.units,
        );
        if !self.scratch {
            for &(x, y) in &self.fires.kindled {
                self.events.kindled(x, y);
            }
        }
        self.fires.kindled.clear();
        if !self.fires.burnt.is_empty() {
            let burnt = core::mem::take(&mut self.fires.burnt);
            // Woods burnt out on a bank may topple into the river.
            for &(x, y) in &burnt {
                (self.flood.rivers).topple(&self.terrain, x, y, self.tick);
            }
            self.change_ground(burnt.iter().map(|&(x, y)| (x, y, true)));
            // Put back, so the list keeps its room.
            self.fires.burnt = burnt;
            self.fires.burnt.clear();
        }
    }

    /// One second of the rivers (see [`flood`]): the water rises or goes
    /// down with the ground's wetness, and the fords shut or open with it;
    /// and the rivers' own water (see [`rivers`]) takes the rain and runs
    /// on down them.
    fn rivers(&mut self) {
        let at = self.sky.season(self.tick);
        let weather = self.sky.weather();
        let (snow, rain) = match weather.kind {
            WeatherKind::Snow => (weather.strength, 0),
            WeatherKind::Rain => (0, weather.strength),
            _ => (0, 0),
        };
        let wet = self.sky.wet();
        let turn = (self.flood).second(&mut self.terrain, wet, at, snow, rain, !self.scratch);
        // The walkable grid follows in `World::flash`, once the rivers'
        // own fords are weighed.
        self.flood_fords = turn.fords;
        if let Some(open) = turn.shallows {
            let tiles = (self.flood.shallows()).map(|(x, y)| (y, x)).collect();
            self.expose(tiles, open);
            self.events.shallows(open);
        }
    }

    /// One tick of the rivers' fronts and fords (see [`rivers`]): a storm
    /// among the spells begun since `begun` may set a flash flood off,
    /// fronts run on down their rivers, and fords shut and open with the
    /// water over them; then the walkable grid is brought to it in one
    /// place. Every ford is shut while a rain flood is up; as it goes, the
    /// fords the rivers hold stay shut. A rehearsal sets no front off, but
    /// a running one runs on in it, and it never changes the walkable grid
    /// it shares.
    fn flash(&mut self, begun: usize) {
        let flood = self.flood_fords.take();
        let mut river = None;
        if self.flood.rivers.any() {
            river = self.run_rivers(begun);
        }
        if self.scratch {
            return;
        }
        match flood {
            Some(true) => {
                (self.nav).set_flooded_all(self.flood.runs(), true, &self.regiments);
                self.events.flooded(true);
            }
            Some(false) => {
                let rivers = &self.flood.rivers;
                let open: Vec<[i32; 4]>;
                let runs = if rivers.shut() {
                    let fords: Vec<_> = (self.flood.fords())
                        .filter(|&(x, y)| !rivers.shuts(x, y))
                        .map(|(x, y)| (y, x))
                        .collect();
                    open = flood::runs_of(&fords);
                    &open[..]
                } else {
                    self.flood.runs()
                };
                (self.nav).set_flooded_all(runs, false, &self.regiments);
                self.events.flooded(false);
                if self.flood.rivers.shut() {
                    self.events.flash(rivers::Stage::Here);
                }
            }
            None if !self.flood.closed() => {
                for shut in [true, false] {
                    let runs = self.flood.rivers.changed_runs(shut);
                    if !runs.is_empty() {
                        (self.nav).set_flooded_all(runs, shut, &self.regiments);
                    }
                }
                if let Some(stage) = river {
                    self.events.flash(stage);
                }
            }
            None => {}
        }
        self.bare_beds();
        self.fill_moats();
        for high in [true, false] {
            let runs = self.flood.rivers.changed_high_runs(high);
            (self.nav).set_barred_all(Load::Engine, runs, high, &self.regiments);
        }
        // The floodplain shuts and opens whatever the map-wide flood does.
        for shut in [true, false] {
            let runs = self.flood.rivers.changed_plain_runs(shut);
            if !runs.is_empty() {
                (self.nav).set_flooded_all(runs, shut, &self.regiments);
            }
        }
    }

    /// Bring the walkable grid to the deep river the dams' low water bared
    /// this tick, or went deep again over (see [`rivers::low`]).
    fn bare_beds(&mut self) {
        for open in [true, false] {
            let tiles = self.flood.rivers.changed_beds(open);
            self.expose(tiles, open);
        }
    }

    /// Open the deep water on `tiles`, as `(y, x)`, on the walkable grid,
    /// or shut it again but where something else still makes it passable
    /// (see [`flood::Flood::passable_deep`]).
    fn expose(&mut self, mut tiles: Vec<(i32, i32)>, open: bool) {
        if !open {
            tiles.retain(|&(y, x)| !self.flood.passable_deep(x, y));
        }
        if tiles.is_empty() {
            return;
        }
        tiles.sort_unstable();
        (self.nav).set_exposed_all(&flood::runs_of(&tiles), open, &self.regiments);
    }

    /// The rivers' part of [`World::flash`]: storms, fronts and fords, and
    /// the terrain's copy of the water. Returns whether the rivers first
    /// shut a ford or opened the last.
    fn run_rivers(&mut self, begun: usize) -> Option<rivers::Stage> {
        if !self.scratch {
            let season = self.sky.season(self.tick).map(|s| s.season);
            let (frozen, wet) = (self.terrain.frozen(), self.sky.wet());
            let (rise, snowpack) = (self.terrain.rise(), self.flood.snowpack());
            for spell in self.sky.spells_since(begun) {
                let band = (self.flood.rivers).storm(spell, season, frozen, wet, rise, snowpack);
                if let Some(band) = band.filter(|&b| b >= rivers::Band::Major) {
                    self.events.great_flood(band);
                }
            }
        }
        let second = self.tick.is_multiple_of(TICKS_PER_SECOND);
        if second {
            self.weigh_dams();
        }
        // (The dikes first: the turn tells what shut and opened by them.)
        if second && let Some(c) = &self.conquest {
            (self.flood.rivers).set_piers(c.structures.piers(), &self.terrain);
            (self.flood.rivers).set_dikes(&c.structures, &self.terrain);
        }
        let lift = self.water_lift();
        let turn = self.flood.rivers.tick(lift, second);
        let (coming, stage, water) = (turn.coming, turn.stage, turn.water);
        if water && let Some(copy) = self.terrain.rivers_mut() {
            self.flood.rivers.write_water(copy);
        }
        if second && !self.weather_lets_fire() {
            self.flood.rivers.douse_jams();
        }
        let snags = (self.flood.rivers).drift(&self.terrain, lift, self.tick, second);
        let jammed = self.flood.rivers.take_jammed();
        if jammed != 0 && !self.scratch {
            self.events.bridge_jammed(jammed);
        }
        if snags && let Some(copy) = self.terrain.rivers_mut() {
            self.flood.rivers.write_snags(copy);
        }
        if coming && !self.scratch {
            self.events.flash(rivers::Stage::Coming);
        }
        stage
    }

    /// One second of the summer fords gone deep again (with seasons), and
    /// the river beds a dam had bared: regiments still standing in their
    /// deep water (or a siege engine in a ford now too high for it) with
    /// nowhere else to go (no order, or a chase, and not fighting, as in a shut ford) are
    /// ordered to the nearest bank where their block fits.
    fn wade_out(&mut self) {
        let rivers = &self.flood.rivers;
        let wet = (self.conquest.as_ref()).is_some_and(|c| c.structures.moated());
        // (A river bed may shut on a fight long over once its water is
        // back, so a map with beds is always looked over.)
        if self.season().is_none() && !rivers.has_beds() && !wet && !self.nav.bars_any() {
            return;
        }
        let mut stuck = core::mem::take(&mut self.stranded);
        stuck.clear();
        let r = &self.regiments;
        stuck.extend((0..r.alive.len()).filter(|&i| {
            let p = r.position[i];
            r.alive[i]
                && r.models[i] > 0
                && (r.target[i].is_none() || r.attack_target[i].is_some())
                && r.foe(i).is_none()
                && !self.terrain.on_deck(p)
                && self.nav.blocked(r.tread(i), p)
                && (self.flood.deep_again(p.x.floor_int(), p.y.floor_int())
                    || wet && self.moat_at(p)
                    || !self.nav.blocked(r.owner[i], p))
        }));
        self.send_to_bank(stuck);
    }

    /// One second of the regiments caught in shut fords (see
    /// [`flood::Flood::sweep`]): those with nowhere else to go are ordered
    /// to the nearest bank where their block fits.
    fn sweep_fords(&mut self) {
        self.sweep_away();
        let mut stuck = core::mem::take(&mut self.stranded);
        self.flood
            .sweep(&mut self.regiments, &self.terrain, &mut stuck);
        self.send_to_bank(stuck);
    }

    /// One second of a flash flood (see [`rivers`]): a regiment in a ford
    /// the river has shut, or on the bed a dam had bared, with a front over it, is swept away. The front
    /// carries it down the river ([`rivers::CARRY_TILES`]);
    /// [`rivers::DROWN_PERCENT`] of it
    /// drowns, and the rest wash up on the nearest bank there, in
    /// disorder and shaken.
    /// A rehearsal leaves its troops in the fords: it shares a walkable
    /// grid it never shuts them on, so they could wash up in another.
    fn sweep_away(&mut self) {
        if self.scratch || !self.flood.rivers.running() {
            return;
        }
        let mut swept = 0u16;
        for i in 0..self.regiments.alive.len() {
            let r = &self.regiments;
            if !r.alive[i] || r.models[i] == 0 || r.on_wall[i] {
                continue;
            }
            let p = r.position[i];
            let (x, y) = (p.x.floor_int(), p.y.floor_int());
            if !self.flood.rivers.carries(x, y) || self.terrain.on_deck(p) {
                continue;
            }
            let (tread, h) = (r.tread(i), r.handle(i));
            let drown = u32::from(r.models[i]) * rivers::DROWN_PERCENT / 100;
            self.regiments.kill_last(i, drown as usize);
            swept = swept.saturating_add(1);
            // Out of any fight, and off any work.
            self.regiments.vanish_from_fight(i);
            self.leave_off(h);
            self.regiments.disorder(i);
            morale::shake(
                &mut self.regiments,
                i,
                rivers::SWEPT_AWAY_MORALE,
                morale::WHY_WATER,
            );
            let (cx, cy) = self.flood.rivers.carried(&self.terrain, x, y);
            let to = FxVec2::new(Fx::from_int(cx) + Fx::HALF, Fx::from_int(cy) + Fx::HALF);
            // Washed up there, or failing any bank near it, back by the ford.
            let World {
                nav,
                brigades,
                regiments: regs,
                units,
                ..
            } = self;
            let bank = bridges::wash_up(nav, brigades, regs, units, i, to);
            if !nav.walkable(tread, bank) {
                bridges::wash_up(nav, brigades, regs, units, i, p);
            }
        }
        // One event for them all, so the event list's room holds.
        if swept > 0 {
            self.events.swept_away(swept);
        }
    }

    /// The regiments `stuck` go to the nearest bank where their block
    /// fits, as a player's move order would, leaving off any work; the
    /// list is kept for its room.
    fn send_to_bank(&mut self, stuck: Vec<usize>) {
        for &i in &stuck {
            let (h, here) = (self.regiments.handle(i), self.regiments.position[i]);
            let berth = self.regiments.berth(&self.units, i);
            let bank = self.nav.settle(self.regiments.tread(i), here, berth);
            if bank == here {
                continue;
            }
            let order = Order {
                target: bank,
                facing: None,
                files: 0,
                pace: Fx::ZERO,
            };
            // It takes its march up again from the bank.
            let wait = self.brigades.let_go(&mut self.regiments, i);
            if self.regiments.order(h, order) {
                // Its march is now to the bank, and hunts nobody.
                self.regiments.on_hunt(i, None);
                self.regiments.set_wait(i, wait);
                self.leave_off(h);
            }
        }
        self.stranded = stuck;
    }

    /// The season's rules (see [`sky::Season`]), worked out from the tick
    /// each second: how fast Grub is gathered, and in a winter with no
    /// flood, the water frozen over (fire asks the sky itself). Tells of
    /// each new season after the first spring.
    fn seasons(&mut self) {
        let Some(at) = self.sky.season(self.tick) else {
            return;
        };
        let season = at.season;
        if at.into < TICKS_PER_SECOND
            && (at.year, season) != (0, sky::Season::Spring)
            && !self.scratch
        {
            self.events.season(season);
        }
        if let Some(c) = &mut self.conquest {
            c.economy.set_season(season.grub_percent());
        }
        let winter = season == sky::Season::Winter;
        let still = self.terrain.rise() == 0 && !self.flood.rivers.restless();
        let frozen = winter && still;
        if frozen != self.terrain.frozen() {
            // Routes cost the frozen fords as open ground till the thaw.
            self.nav.set_frozen(frozen, &self.regiments);
        }
        self.terrain.set_frozen(frozen);
        self.freeze_rivers(winter, still);
    }

    /// One second of the deep rivers' ice (see [`ice`]): it comes to bear
    /// troops or breaks up, holes freeze over, and heavy regiments on it go
    /// through. (A rehearsal leaves it as it found it: it shares the
    /// walkable grid.)
    fn freeze_rivers(&mut self, winter: bool, still: bool) {
        if self.scratch {
            return;
        }
        let snow = self.sky.weather().kind == WeatherKind::Snow;
        let ice = &mut self.flood.ice;
        let mut broken = Vec::new();
        if let Some(thick) = ice.second(winter, snow, still) {
            let tiles = ice.frozen().to_vec();
            let runs = flood::runs_of(&tiles);
            for load in [Load::Heavy, Load::Engine] {
                (self.nav).set_barred_all(load, &runs, thick, &self.regiments);
            }
            self.expose(tiles.clone(), thick);
            self.events.ice(thick);
            if !thick {
                broken = tiles;
            }
        } else if ice.thick() {
            let mut closed = Vec::new();
            ice.freeze_holes(&mut closed);
            self.expose(closed, true);
            broken = self.flood.ice.crack(&self.regiments, &self.terrain);
            if let Some(&(y, x)) = broken.first() {
                self.expose(broken.clone(), false);
                self.events.ice_broke((x, y));
            }
        }
        if !broken.is_empty() {
            // Those on it go in, and struggle out.
            let on = |x: i32, y: i32| broken.binary_search(&(y, x)).is_ok();
            let brigades = &mut self.brigades;
            bridges::drop_where(
                on,
                &self.nav,
                brigades,
                &mut self.regiments,
                &self.units,
                |p| p,
            );
        }
    }

    /// Where the year stands (`None` in a match with no seasons): the
    /// season, how far into it, and which year.
    pub fn season(&self) -> Option<sky::SeasonAt> {
        self.sky.season(self.tick)
    }

    /// Whether this is a rehearsal's world (see [`World::fork_region`]):
    /// it sets no flood or flash flood going, and keeps the fords as it
    /// found them.
    pub fn is_scratch(&self) -> bool {
        self.scratch
    }

    /// The rivers' fords, and whether a flood has shut them (how far it
    /// has raised the water is [`Terrain::rise`]).
    pub fn flood(&self) -> &flood::Flood {
        &self.flood
    }

    /// Where a raft tipped into river tile `(x, y)` would drift now: the
    /// first bridge pier within `most` tiles down the river, and how long
    /// it would take (see [`rivers::Rivers::drifts_to`]). Read only.
    pub fn raft_drift(&self, x: i32, y: i32, most: u16) -> Option<rivers::debris::piers::Drift> {
        let lift = self.water_lift();
        (self.flood.rivers).drifts_to(&self.terrain, x, y, lift, most)
    }

    /// Whether a raft tipped into river tile `(x, y)` would drift onto a
    /// tile `hits` picks within `most` tiles: the tiles and seconds to it
    /// (see [`rivers::Rivers::drifts_onto`]). Read only.
    pub fn raft_drifts_onto(
        &self,
        x: i32,
        y: i32,
        most: u16,
        hits: impl Fn(i32, i32) -> bool,
    ) -> Option<(u16, u32)> {
        let lift = self.water_lift();
        (self.flood.rivers).drifts_onto(&self.terrain, x, y, lift, most, hits)
    }

    /// The tile a Burn order to regiment `h` would set alight now: the
    /// nearest of the woods and grass its block touches and the unlit jams
    /// against bridges in its reach (as [`Command::Burn`] picks). Read
    /// only; none for a regiment that isn't there.
    pub fn burn_target(&self, h: RegimentHandle) -> Option<(i32, i32)> {
        let i = self.regiments.resolve(h)?;
        (self.fires).tinder(
            &self.terrain,
            &self.regiments,
            &self.units,
            i,
            self.flood.rivers.unlit_jams(),
        )
    }

    /// How far the water stands above the land's lowest, for the
    /// debris' drift: the terrain's rise over its low.
    fn water_lift(&self) -> i32 {
        i32::from(self.terrain.rise()) - i32::from(self.terrain.low())
    }

    /// Whether regiment `h` is caught in a ford the flood has shut.
    pub fn swept(&self, h: RegimentHandle) -> bool {
        (self.regiments.resolve(h))
            .is_some_and(|i| self.flood.sweeps(self.regiments.position[i], &self.terrain))
    }

    /// The ground's heights, water and cover, and what they do in a fight.
    pub fn terrain(&self) -> &Terrain {
        &self.terrain
    }

    /// Whether the match is played in fog of war (see [`vision`]).
    pub fn fog(&self) -> bool {
        self.vision.fogged()
    }

    /// Where `party`'s side looks round from in fog of war, into `out`,
    /// which is cleared first: one [`lines::Look`] for each of the side's
    /// regiments and buildings, reaching as far as it sees straight out
    /// from its longer sides, and for each rumour. The simulation's own
    /// sight is edge to edge, so it reaches a little further at the corners
    /// and less off the short sides.
    pub fn looks(&self, party: PlayerId, out: &mut Vec<lines::Look>) {
        out.clear();
        let friend = |owner| !self.stances.hostile(party, owner);
        let round = |b: combat::Block, sight: Fx, eyes| lines::Look {
            at: b.centre,
            reach: sight + b.half_width.max(b.half_depth),
            eyes,
        };
        let regs = &self.regiments;
        for i in (0..regs.alive.len()).filter(|&i| regs.alive[i] && friend(regs.owner[i])) {
            let unit = &self.units[usize::from(regs.unit[i])];
            out.push(round(
                combat::Block::of(regs, &self.units, i),
                self.vision.sight(unit),
                Some(lines::eyes_of(unit)),
            ));
        }
        let posts = self.vision.posts().filter(|&(owner, ..)| friend(owner));
        out.extend(posts.map(|(_, block, sight, eyes)| round(block, sight, eyes)));
    }

    /// Whether `party` may go after regiment `h`: it sees it, or only the
    /// dark hides it from it (an army is heard in the dark, but not through
    /// fog of war; see [`vision`]).
    pub fn faces(&self, party: PlayerId, h: RegimentHandle) -> bool {
        self.sees(party, h)
            || (!self.deploying()
                && self
                    .regiments
                    .resolve(h)
                    .is_some_and(|i| self.vision.faces(party, i, self.regiments.owner[i])))
    }

    /// Whether regiment `h` is hidden from its enemies by the dark alone,
    /// not by cover (see [`vision`]).
    pub fn in_dark(&self, h: RegimentHandle) -> bool {
        !self.deploying()
            && self
                .regiments
                .resolve(h)
                .is_some_and(|i| self.vision.in_dark(i))
    }

    /// How far each soldier of regiment `h` stands off his slot, in slot
    /// order: nothing while it sleeps, or if `h` is gone (see [`bodies`]).
    pub fn men_off_slot(&self, h: RegimentHandle) -> impl Iterator<Item = FxVec2> + '_ {
        let i = self.regiments.resolve(h);
        let n = i.map_or(0, |i| usize::from(self.regiments.models[i]));
        (0..n).map(move |k| i.map_or(FxVec2::ZERO, |i| self.regiments.off_slot(i, k as u16)))
    }

    /// The middle line of the bridge regiment `h` is on or within a few
    /// tiles of either end of, mouth to mouth, if it bends; empty otherwise.
    pub fn winding(&self, h: RegimentHandle) -> &[FxVec2] {
        self.regiments.resolve(h).map_or(&[], |i| {
            passages::winding(self.nav.passages(), self.regiments.position[i])
        })
    }

    /// Where each soldier of regiment `h` stands, in slot order: his slot,
    /// or where his body has been pushed to off it (see [`bodies`]);
    /// nothing if `h` is gone.
    pub fn men_at(&self, h: RegimentHandle) -> impl Iterator<Item = FxVec2> + '_ {
        let i = self.regiments.resolve(h);
        let n = i.map_or(0, |i| self.regiments.models[i]);
        (0..n).filter_map(move |k| i.map(|i| combat::man_pos(&self.regiments, &self.units, i, k)))
    }

    /// Whether `party`'s side can see regiment `h` (see [`vision`]). Always
    /// true on a map with no cover and no fog of war, and for a party's own
    /// and its allies' regiments; false for a regiment that is gone.
    /// While deploying, no enemy regiment is seen.
    pub fn sees(&self, party: PlayerId, h: RegimentHandle) -> bool {
        self.regiments.resolve(h).is_some_and(|i| {
            let owner = self.regiments.owner[i];
            !(self.deploying() && self.stances.hostile(party, owner))
                && self.vision.sees(party, i, owner)
        })
    }

    /// Whether `party`'s side sees building `v`, or the spot where it stood,
    /// at this moment, as fog of war has it: its own and its allies' always.
    /// (That it has seen it once is [`structures::StructureView::seen_by`].)
    pub fn sees_building(&self, party: PlayerId, v: &structures::StructureView) -> bool {
        self.structures().is_none_or(|s| {
            !s.in_fog()
                || self.vision.sees_building(
                    &self.regiments,
                    &self.combat,
                    &self.units,
                    &self.stances,
                    &self.terrain,
                    s,
                    party,
                    v,
                )
        })
    }

    /// How the battle was decided, once it has been: a side held the field
    /// (see [`verdict`]).
    pub fn verdict(&self) -> Option<Verdict> {
        self.judge.verdict()
    }

    /// The tick Conquest player `party` is out unless it lays a main
    /// building first, while it has none ([`EXILE_TICKS`] after it lost
    /// its last).
    pub fn exiled(&self, party: PlayerId) -> Option<u32> {
        self.judge.throne()?.exiled(party)
    }

    /// Whether `party` has surrendered ([`Command::Concede`]).
    pub fn has_conceded(&self, party: PlayerId) -> bool {
        self.judge.has_conceded(party)
    }

    /// Whether Conquest player `party` is out of the match.
    pub fn is_out(&self, party: PlayerId) -> bool {
        self.judge.throne().is_some_and(|t| t.is_out(party))
    }

    /// The Titan's Heart, in a Conquest match played for it.
    pub fn heart(&self) -> Option<HeartView> {
        self.judge.throne()?.heart(self.battle_ticks())
    }

    /// The party holding the field right now, if one is (see [`verdict`]).
    pub fn holding_the_field(&self) -> Option<PlayerId> {
        // Conquest's rulings don't count it.
        if self.deploying() || self.judge.throne().is_some() {
            return None;
        }
        verdict::holding_the_field(&self.regiments, &self.stances, &self.vision)
    }

    /// Whether cover or the lie of the land hides regiment `h` from every
    /// enemy of its owner (see [`vision`]; being out of reach in fog of war
    /// is not hiding).
    pub fn hidden(&self, h: RegimentHandle) -> bool {
        self.regiments.resolve(h).is_some_and(|i| {
            let owner = self.regiments.owner[i];
            self.vision.hidden(i, owner) || self.vision.in_dead_ground(i, owner)
        })
    }

    /// Whether regiment `h` is caught off guard by an ambush: its blows deal
    /// less damage for a few seconds.
    pub fn caught_off_guard(&self, h: RegimentHandle) -> bool {
        self.regiments
            .resolve(h)
            .is_some_and(|i| self.vision.off_guard(i))
    }

    /// What happened in the last tick, in a fixed order: volleys loosed,
    /// volleys landed, then each regiment's losses, change of heart and
    /// first contact, by slot, then ambushes. None in a rehearsal's scratch
    /// world.
    pub fn events(&self) -> &[events::Event] {
        self.events.list()
    }

    /// The melee blows struck in the last tick, soldier on soldier, in the
    /// order they were struck (docs/28-soldier-combat.md). None in a
    /// rehearsal's scratch world; in a very big battle some may be left out.
    pub fn blows(&self) -> &[combat::Blow] {
        self.combat.blows()
    }

    /// The ambushes sprung in the last tick.
    pub fn ambushes(&self) -> &[Ambush] {
        self.vision.ambushes()
    }

    /// The walkable ground and the route searches in progress.
    pub fn nav(&self) -> &Nav {
        &self.nav
    }

    /// Where a regiment is still headed: the waypoints ahead of it, ending
    /// at its destination. Empty when it is standing, or waiting for a route.
    /// For one marching in a brigade (see [`brigades`]), the turns of the
    /// brigade's way ahead of it; [`World::goal`] is where it goes from the
    /// last of them.
    pub fn route(&self, h: RegimentHandle) -> &[FxVec2] {
        match self.regiments.resolve(h) {
            Some(i) => match self.brigades.way(&self.regiments, i) {
                Some(way) => way,
                None => self.nav.route_ahead(i, self.regiments.target[i]),
            },
            None => &[],
        }
    }

    /// Where a regiment's march ends: the place its order sent it (marching
    /// in a brigade, that is not the point it walks at now). `None` when it
    /// has nowhere to go.
    pub fn goal(&self, h: RegimentHandle) -> Option<FxVec2> {
        let i = self.regiments.resolve(h)?;
        match self.brigades.of(&self.regiments, i) {
            Some((_, end)) => Some(end),
            None => self.regiments.target[i],
        }
    }

    /// The facing regiment `h` was ordered to take where it is going, if
    /// any.
    pub fn goal_facing(&self, h: RegimentHandle) -> Option<Angle> {
        self.regiments.target_facing[self.regiments.resolve(h)?]
    }

    /// Volleys in flight, for drawing arrows.
    pub fn volleys(&self) -> impl Iterator<Item = combat::VolleyView> + '_ {
        self.combat.volleys()
    }

    /// 64-bit hash of the complete simulation state, for desync detection.
    pub fn state_hash(&self) -> u64 {
        let mut h = StateHasher::new();
        for system in 0..SYSTEMS.len() {
            self.hash_system(system, &mut h);
        }
        h.finish()
    }

    /// Each part of [`World::state_hash`] hashed on its own, in the order
    /// of [`SYSTEMS`]: when two machines' worlds part, comparing these
    /// names the system that went first (review fix R12).
    pub fn system_hashes(&self) -> [u64; SYSTEMS.len()] {
        core::array::from_fn(|system| {
            let mut h = StateHasher::new();
            self.hash_system(system, &mut h);
            h.finish()
        })
    }

    /// Feed one of [`SYSTEMS`] into `h`. Matching on the name keeps each
    /// arm tied to its entry: a name with no arm fails every test that
    /// hashes a world.
    fn hash_system(&self, system: usize, h: &mut StateHasher) {
        match SYSTEMS[system] {
            "clock" => {
                h.u32(self.tick);
                self.sky.hash_into(h);
            }
            "random streams" => {
                for rng in [&self.rng, &self.combat_rng] {
                    let (state, inc) = rng.raw_state();
                    h.u64(state);
                    h.u64(inc);
                }
            }
            "unit stats" => {
                h.u32(self.units.len() as u32);
                for u in &self.units {
                    u.hash_into(h);
                }
                // A Field Battle's hero table (Conquest's is hashed with
                // its buildings); none where there are no heroes.
                for u in self.field_units() {
                    u.hash_into(h);
                }
            }
            "regiments" => {
                self.regiments.hash_into(h);
                self.stances.hash_into(h);
                self.brigades.hash_into(&self.regiments, h);
                self.prisoners.hash_into(h);
                self.camps.hash_into(h);
                self.hamlets.hash_into(h);
                self.sites.hash_into(h);
                self.companies.hash_into(h);
                self.titan.hash_into(h);
                self.shrines.hash_into(h);
                self.gut_fog.hash_into(h);
                // Only in a Siege, so other matches hash as they did.
                if let Some(siege) = &self.siege {
                    siege.hash_into(h);
                }
            }
            "combat" => self.combat.hash_into(h),
            "pathfinding" => self.nav.hash_into(h),
            "vision" => self.vision.hash_into(&self.regiments, h),
            "deployment" => self.deploy.hash_into(h),
            "verdict" => self.judge.hash_into(h),
            // Generals are not in Conquest; heroes only once someone has
            // one.
            "generals" => {
                if let Some(generals) = &self.generals {
                    generals.hash_into(h);
                }
                if !self.heroes.is_empty() {
                    self.heroes.hash_into(h);
                }
                self.steering.hash_into(h);
            }
            // Only in matches that allow champions, so other worlds hash as
            // they did before champions existed.
            "champions" => {
                if let Some(champions) = &self.champions {
                    champions.hash_into(h);
                }
            }
            // Only in Conquest, so Field Battles hash as before buildings.
            "structures" => {
                if let Some(conquest) = &self.conquest {
                    conquest.hash_structures(&self.regiments, h);
                }
            }
            "economy" => {
                if let Some(economy) = self.economy() {
                    economy.hash_into(&self.regiments, h);
                }
            }
            "production" => {
                if let Some(c) = &self.conquest {
                    c.production.hash_into(&c.structures, h);
                }
            }
            // Ground changed mid-match: soaked by rain, and land being
            // cleared (only in Conquest).
            "ground" => {
                // Ground the rain has soaked (none in a dry match, which
                // hashes as before).
                if self.terrain.soaked() > 0 {
                    h.u32(self.terrain.soaked());
                }
                // Rubble lying where buildings fell (none until one does).
                for &(i, left) in self.terrain.rubble() {
                    h.u32(i);
                    h.u16(left);
                }
                // Changed only by clearing (in Conquest) and fire (once one
                // has been lit), so other matches hash as before.
                if self.conquest.is_some() || self.fires.ever() {
                    h.u64(self.terrain.changes());
                }
                if let Some(c) = &self.conquest {
                    c.clearing.hash_into(&self.regiments, h);
                }
                if self.fires.ever() {
                    self.fires.hash_into(h);
                }
                // Only while the rivers are up, so a dry match hashes as
                // before.
                let (rise, low) = (self.terrain.rise(), self.terrain.low());
                if rise > 0 || self.flood.seasonal(low) {
                    self.flood.hash_into(rise, low, h);
                }
                // Only while the rivers hold anything.
                self.flood.rivers().hash_into(h);
                self.flood.ice().hash_into(h);
            }
            other => unreachable!("no hash for system {other}"),
        }
    }

    /// The champions' challenge, once one has been called (it stays after
    /// the duel is over).
    pub fn challenge(&self) -> Option<&Challenge> {
        self.champions.as_ref()?.challenge()
    }

    /// Each side's general, once picked (see [`generals`]): none in
    /// Conquest.
    pub fn generals(&self) -> impl Iterator<Item = &General> {
        self.generals.iter().flat_map(Generals::iter)
    }

    /// Every player's heroes, standing or fallen (see [`heroes`]): hired
    /// in Conquest, or placed in a Field Battle ([`Command::SpawnHero`]).
    pub fn heroes(&self) -> impl Iterator<Item = &heroes::Hero> {
        self.heroes.iter()
    }

    /// Regiment `h`'s hit points left and at full strength (a hero's
    /// with its level's).
    pub fn health_of(&self, h: RegimentHandle) -> Option<(u32, u32)> {
        let i = self.regiments.resolve(h)?;
        let stats = self.units.get(usize::from(self.regiments.unit[i]))?;
        let left = self
            .regiments
            .model_hp(h)?
            .iter()
            .map(|&hp| u32::from(hp))
            .sum();
        Some((left, self.regiments.full_hp(i, stats)))
    }

    /// The hero regiment `h` is, if it is one.
    pub fn hero_of(&self, h: RegimentHandle) -> Option<&heroes::Hero> {
        self.heroes.of_regiment(h)
    }

    /// What `player` would pay now for a regiment of type `unit` (Grub,
    /// Marrow): a fallen hero's revive is priced by its level.
    pub fn price_of(&self, player: PlayerId, unit: UnitId) -> Option<(u32, u32)> {
        Some(self.conquest.as_ref()?.price(&self.heroes, player, unit))
    }
}

/// Random substream ids, so adding draws in one system never shifts another.
pub mod streams {
    pub const WORLD: u64 = 1;
    pub const COMBAT: u64 = 2;
    pub const EVENTS: u64 = 3;
    /// Only for drawing a match's changing weather (see [`crate::sky::changing`]).
    pub const SKY: u64 = 4;
    /// Only for the Titan Events' draws (see [`crate::titan`]).
    pub const TITAN: u64 = 5;
    /// Only for the Gut Fog's draws (see [`crate::gut_fog`]).
    pub const GUT_FOG: u64 = 6;
}

/// What a unit type with `stats`, `unit` in Conquest, weighs on the ground
/// (see [`nav::Load`]): siege engines and artillery most, then heavy
/// cavalry and monsters.
fn load_of(stats: &UnitStats, unit: Option<&ConquestUnit>) -> Load {
    if stats.mass != Mass::Heavy {
        Load::Foot
    } else if unit.is_some_and(|u| u.engine.is_some() || u.breaker.is_engine()) {
        Load::Engine
    } else {
        Load::Heavy
    }
}

/// Slot `i` was just sent somewhere: if its block would hang over the
/// water there, it stands back from the edge instead (see [`Nav::settle`]),
/// and if a friend is going to that very spot already, it takes a place
/// beside it (see [`Combat::own_place`]), which it looks at again as it
/// arrives.
fn stand_back(regs: &mut Regiments, units: &[UnitStats], nav: &Nav, combat: &Combat, i: usize) {
    if let Some(target) = regs.target[i] {
        let berth = regs.berth(units, i);
        let target = nav.settle(regs.tread(i), target, berth);
        regs.spot[i] = target;
        regs.target[i] = Some(combat.own_place(regs, units, nav, i, target, false));
        regs.set_seeks_place(i, true);
    }
}
