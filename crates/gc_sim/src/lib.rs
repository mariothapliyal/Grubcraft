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
mod apply;
pub mod arrange;
pub mod blueprints;
pub mod bodies;
pub mod breaches;
pub mod bridges;
pub mod brigades;
#[cfg(test)]
mod camp_sim_tests;
pub mod camps;
mod casting;
pub mod champions;
mod checks;
pub mod chords;
pub mod clearing;
pub mod combat;
mod command;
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
mod ground_change;
pub mod gut_fog;
#[cfg(test)]
mod hamlet_sim_tests;
pub mod hamlets;
mod hash;
#[cfg(test)]
mod hero_tests;
pub mod heroes;
pub mod honor;
mod hunting;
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
mod spawning;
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
mod tick;
pub mod titan;
#[cfg(test)]
mod titan_sim_tests;
pub mod tithe;
pub mod towers;
pub mod towns;
pub mod traps;
pub mod tricks;
pub mod twists;
mod unit;
pub mod veins;
pub mod verdict;
pub mod veterancy;
mod views;
pub mod vision;
#[cfg(test)]
mod wait_tests;
pub mod walls;
mod waters;
mod world_hash;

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
pub use powers::{Meter, PowerEffect, PowerStats, PowerTarget};
pub use production::Production;
pub use regiments::{
    ABOUT_FACE_TICKS, Doing, Feedback, Order, RegimentHandle, RegimentView, Regiments, Waiting,
};
pub use research::{Research, ResearchStats};
pub use stances::Stances;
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
use deploy::Deployment;
use events::Events;
use formation::MAX_MODELS;
use gc_fixed::{FxVec2, Pcg32};
use generals::Generals;
use nav::Nav;
use sky::SkyState;
pub use sky::{Air, Daylight, Sky, Spell, Weather, WeatherKind};
use vision::Vision;

pub use command::{Command, PlayerCommand};
use spawning::load_of;
pub use unit::{
    COLUMN_DEFENCE, COLUMN_FILES, COLUMN_PACE_PERCENT, CRAMPED_SWING_PERCENT, DISCIPLINE_PERCENT,
    Formation, LOOSE_DEFENCE, LOOSE_SUPPORT_PERCENT, Mass, SECOND_RANK_PERCENT,
    SHIELD_WALL_ARROW_PERCENT, SHIELD_WALL_PACE_PERCENT, TIGHT_DEFENCE, UnitId, UnitStats,
    WEAPON_DISCIPLINE, WEAPON_REACH, WEAPON_SHIELD, WEAPON_SWING_ROOM, WEDGE_CHARGE_PERCENT,
    WEDGE_DEFENCE, WEDGE_RANKS,
};
pub use world_hash::SYSTEMS;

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
