//! Buildings on the field (Conquest, docs/21-buildings.md): where they
//! stand, what is left of them, and regiments knocking them down.
//!
//! A building stands on a rectangle of whole tiles, its footprint, which no
//! regiment can walk on while it stands (see `Nav::set_built`): armies march
//! round it. Regiments ordered against one ([`crate::Command::AttackStructure`])
//! close to its wall, or come into range, and hit it. A blow on a building
//! always lands, since buildings don't parry; its damage is scaled by the
//! attacker's [`Breaker`] class against the building's [`Armour`]:
//!
//! | Attacker | Structure | Fortified | Living |
//! |---|---|---|---|
//! | Regiments | ×1.0 | ×0.5 | ×1.0 |
//! | Heroes | ×1.0 | ×1.0 | ×1.0 |
//! | Siege | ×2.0 | ×3.0 | ×2.0 |
//! | Artillery | ×1.5 | ×1.0 | ×1.5 |
//!
//! Melee regiments strike once a second with their front rank (and spears
//! their second, as against regiments); shooters loose a volley each
//! reload in which every arrow hits. A building brought to nothing is gone,
//! and its ground is free again.
//!
//! Only a Conquest world has buildings (see [`crate::World::conquest`]);
//! a Field Battle's state and hash are as they were before buildings
//! existed.

use alloc::vec;
use alloc::vec::Vec;

use gc_fixed::{Angle, Fx, FxVec2};

use crate::combat::Block;
use crate::conquest::ConquestUnit;
use crate::economy::Resource;
use crate::gates::GateMode;
use crate::nav::{CELLS_PER_TILE, CLEARANCE, Door, Nav};
use crate::regiments::{Order, RegimentHandle, Regiments};
use crate::room::Room;
use crate::siege_kit::{
    BRACE_TILES, BRACED_PERCENT, BREACH_RUBBLE_TILES, BREAKER_MIN_TILES, Engine, KitTwist,
    SPREAD_HALF_PERCENT, SPREAD_PERCENT, SPREAD_TILES,
};
use crate::veins::foot_reaches;
use crate::verdict::Mains;
use crate::{PlayerId, StateHasher, TICKS_PER_SECOND, UnitId, UnitStats};

/// Index of a building type in the match's building table.
pub type BuildingId = u16;

/// What a building is for (docs/21-buildings.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Role {
    /// The main building (a Hall, Hive, Spire or Counting House, at any
    /// tier): the ones Annihilation counts.
    Main = 0,
    /// A cheaper hall for expansions.
    Outpost = 1,
    Housing = 2,
    Economy = 3,
    Production = 4,
    Tech = 5,
    Heroes = 6,
    Defence = 7,
    Wall = 8,
    /// A drawn bridge over water (see `gc_sim::bridges`).
    Bridge = 9,
    /// A drawn line of stakes (see `gc_sim::fieldworks`).
    Stakes = 10,
    /// A drawn barricade (see `gc_sim::fieldworks`).
    Barricade = 11,
    /// A hidden trap (see `gc_sim::traps`).
    Trap = 12,
    /// A drawn dam across a river, holding back a reservoir (see
    /// `gc_sim::rivers::dams`): walked over as a bridge is.
    Dam = 13,
    /// A drawn siege ramp up a cliff, at a Siege map's ramp site (see
    /// `gc_sim::ramps`).
    Ramp = 14,
    /// A drawn earth bank, walked over, that keeps a flood off the land
    /// behind it (see `gc_sim::rivers::dikes`).
    Bank = 15,
    /// A drawn channel that fills from a river or lake beside it and bars
    /// the way: a moat (see `gc_sim::moats`).
    Channel = 16,
}

impl Role {
    /// How far a building of this role sees in fog of war, edge to edge,
    /// in tiles (see [`crate::vision`]): towers see past their reach, a
    /// wall hardly at all.
    pub const fn sight(self) -> Fx {
        Fx::from_int(match self {
            Role::Main => 32,
            Role::Outpost => 28,
            Role::Defence => 36,
            Role::Wall
            | Role::Bridge
            | Role::Dam
            | Role::Stakes
            | Role::Barricade
            | Role::Ramp
            | Role::Bank
            | Role::Channel => 8,
            _ => 20,
        })
    }

    pub const ALL: [Role; 17] = [
        Role::Main,
        Role::Outpost,
        Role::Housing,
        Role::Economy,
        Role::Production,
        Role::Tech,
        Role::Heroes,
        Role::Defence,
        Role::Wall,
        Role::Bridge,
        Role::Stakes,
        Role::Barricade,
        Role::Trap,
        Role::Dam,
        Role::Ramp,
        Role::Bank,
        Role::Channel,
    ];

    pub fn from_u8(v: u8) -> Option<Role> {
        Role::ALL.get(usize::from(v)).copied()
    }
}

/// What a faction's top wall level does besides stand there (docs/26,
/// stage 4c; see [`crate::twists`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum WallTwist {
    #[default]
    None = 0,
    /// The Ember Castle Wall: stones on those who strike it, loopholes
    /// for the archers on it.
    Stones = 1,
    /// The Concord Mausoleum Wall: mended by the dead at its foot.
    Mends = 2,
    /// The Choir Singing Wall: those who strike it are slowed.
    Sings = 3,
    /// The Brood Thorn Bulwark: each melee blow on it hurts the striker.
    Thorns = 4,
}

impl WallTwist {
    pub const ALL: [WallTwist; 5] = [
        WallTwist::None,
        WallTwist::Stones,
        WallTwist::Mends,
        WallTwist::Sings,
        WallTwist::Thorns,
    ];

    pub fn from_u8(v: u8) -> Option<WallTwist> {
        WallTwist::ALL.get(usize::from(v)).copied()
    }
}

/// What a hidden trap does to the first enemy regiment onto it (docs/26
/// stage 6; see [`crate::traps`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trap {
    #[default]
    None,
    /// The Ember spike pit: the regiment's front rank is hurt.
    Pit,
    /// The Concord grave-hands: the regiment is held where it stands.
    Hands,
    /// The Choir shard mine: the regiment is stunned.
    Mine,
    /// The Brood burrow nest: a regiment of this unit bursts out.
    Nest(UnitId),
}

impl Trap {
    /// Its kind as a byte, 0 for none (a nest's unit apart).
    pub fn kind(self) -> u8 {
        match self {
            Trap::None => 0,
            Trap::Pit => 1,
            Trap::Hands => 2,
            Trap::Mine => 3,
            Trap::Nest(_) => 4,
        }
    }

    /// The trap of kind `kind` ([`Trap::kind`]), a nest's regiment being
    /// of `unit`.
    pub fn from_kind(kind: u8, unit: UnitId) -> Option<Trap> {
        Some(match kind {
            0 => Trap::None,
            1 => Trap::Pit,
            2 => Trap::Hands,
            3 => Trap::Mine,
            4 => Trap::Nest(unit),
            _ => return None,
        })
    }
}

/// A building's armour type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Armour {
    Structure = 0,
    Fortified = 1,
    Living = 2,
}

/// How hard a unit's blows fall on buildings (the rows of the table above).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Breaker {
    #[default]
    Regiment = 0,
    Hero = 1,
    /// Battering rams and the like.
    Siege = 2,
    /// Rocket carts and the like.
    Artillery = 3,
}

impl Armour {
    pub fn from_u8(v: u8) -> Option<Armour> {
        [Armour::Structure, Armour::Fortified, Armour::Living]
            .get(usize::from(v))
            .copied()
    }
}

impl Breaker {
    /// Whether it is an engine: a ram, a cart or the like.
    pub(crate) fn is_engine(self) -> bool {
        matches!(self, Breaker::Siege | Breaker::Artillery)
    }

    pub fn from_u8(v: u8) -> Option<Breaker> {
        [
            Breaker::Regiment,
            Breaker::Hero,
            Breaker::Siege,
            Breaker::Artillery,
        ]
        .get(usize::from(v))
        .copied()
    }

    /// Percent of its damage a blow of this class does to `armour`.
    pub fn percent(self, armour: Armour) -> u32 {
        match (self, armour) {
            (Breaker::Regiment, Armour::Fortified) => 50,
            (Breaker::Regiment | Breaker::Hero, _) | (Breaker::Artillery, Armour::Fortified) => 100,
            (Breaker::Siege, Armour::Fortified) => 300,
            (Breaker::Siege, _) => 200,
            (Breaker::Artillery, _) => 150,
        }
    }
}

/// Why a building can't go up where it was asked to, or a building can't
/// train or upgrade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Not a Conquest match.
    NoBuildings,
    /// No such building type.
    Unknown,
    /// Some of it would be off the map.
    OffMap,
    /// Ground no regiment can walk on.
    Rough,
    /// Another building is there.
    Built,
    /// A regiment is standing there.
    Crowded,
    /// Its owner's tier is too low for it.
    Tier,
    /// Its owner can't pay for it.
    Price,
    /// A Grub seep or Marrow vein is there.
    Node,
    /// The building is going up, already upgrading, or its queue is full.
    Busy,
    /// It hatches from a larva, and its owner has none ready.
    Larva,
    /// It needs power, and none of its owner's fields reach there.
    Unpowered,
    /// A power used too lately to use again yet (see [`crate::powers`]).
    Cooling,
    /// An Edict, and its owner has no finished Shrine to cast it from.
    NoShrine,
    /// Something grows there: a wall's ground must be cleared first.
    Overgrown,
    /// The match has no room for that many more buildings.
    NoRoom,
    /// It grows only on its owner's root-veins, and they don't reach there.
    NoVeins,
    /// A wall of the first level, with no walkway to man (see
    /// [`crate::manning`]).
    NoWalkway,
    /// A bridge drawn at a slant: it must run straight across (see
    /// [`crate::bridges`]).
    Crooked,
    /// Its owner has no supply room for it.
    Supply,
    /// An evolution, and its owner has no finished building that unlocks
    /// it (see [`crate::evolve`]).
    NoChamber,
    /// A raising with too few corpses where it was cast (see
    /// [`crate::tithe`]).
    NoCorpses,
    /// A hiring with no hamlet near where it was cast that no enemy holds
    /// (see [`crate::tithe`]).
    NoHamlet,
    /// A hero its owner already has, standing or in training (see
    /// [`crate::heroes`]).
    HeroTaken,
    /// As many heroes as its owner's tier allows (one a tier), counting
    /// the fallen and those in training.
    HeroLimit,
    /// A hero ability its hero's level hasn't opened yet (see
    /// [`crate::abilities`]).
    Locked,
    /// A hero stunned or in a cocoon: it can't cast.
    Stunned,
    /// A target the caster's side can't see, or not an enemy.
    Unseen,
    /// A Foreclosure on a regiment not below half strength.
    Sturdy,
    /// Within a creep camp's leash: clear the camp first (see
    /// [`crate::camps`]).
    Guarded,
    /// A dam where none may stand: not across one stretch of a river,
    /// too wide a river, or too near another dam (see
    /// [`crate::rivers::dams`]).
    Undammable,
    /// A dam whose full reservoir would drown a main building, the Heart,
    /// a Shrine or a hamlet.
    Drowns,
    /// As many dams as a player, or the map, may have.
    DamLimit,
    /// A spillway opened on a reservoir under a third full.
    Low,
}

/// Bits of [`BuildingStats::flags`].
pub const DROP_OFF_GRUB: u16 = 1;
pub const DROP_OFF_MARROW: u16 = 2;
/// Choir: powers buildings around it.
pub const POWERS_FIELD: u16 = 4;
/// Its attack can hit flying units.
pub const ANTI_AIR: u16 = 8;
/// Brood: holds larvae and grows them (see [`crate::larvae`]).
pub const LARVAE: u16 = 16;
/// Brood: spreads root-veins (see [`crate::veins`]).
pub const VEINS: u16 = 32;
/// Choir: works only inside a field of power (see [`crate::power`]).
pub const NEEDS_POWER: u16 = 64;
/// Clans: earns its owner Honor while it stands (see [`crate::honor`]).
pub const HONOR: u16 = 128;
/// Concord: its owner's caravans can trade at it, at half rate (see
/// [`crate::economy`]).
pub const TRADE_POST: u16 = 256;
/// Concord: its tower earns its owner a Grub for every
/// [`crate::towers::TOLL_HP`] hit points it takes.
pub const TOLL: u16 = 512;
/// Choir: its tower tolls a bell that silences enemy powers near it (see
/// [`crate::towers`]).
pub const SILENCES: u16 = 1024;
/// A gate: a wall its owner's side walks through (see [`crate::gates`]).
pub const GATE: u16 = 2048;
/// A wall drawn as a line, a building a tile (see [`crate::walls`]).
pub const LINE: u16 = 4096;
/// Choir: a wall its owner's side walks straight through, and everyone
/// does once it has no power (see [`crate::gates`]).
pub const PASS: u16 = 8192;
/// Brood: a drawn wall grown along its owner's root-veins with no worker,
/// that withers off them (see [`crate::walls`]).
pub const GROWN: u16 = 16384;
/// Concord: collects Tithe from the dead near it and keeps its owner's
/// undead from crumbling (see [`crate::tithe`]).
pub const TITHE: u16 = 32768;
/// The furthest a field or tuning reaches, in tiles.
pub const MAX_REACH: u8 = 30;

/// What a tower looses (docs/26, stage 5; see [`crate::towers`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum TowerShot {
    /// A volley of light shots: the arrow towers.
    #[default]
    Arrows = 0,
    /// One heavy shot that runs down a file of soldiers, and hits big
    /// soldiers (monsters, riders, engines) twice as hard.
    Bolt = 1,
    /// Splash lobbed into packed blocks and the regiments beside them,
    /// never at anyone close.
    Blast = 2,
}

impl TowerShot {
    pub fn from_u8(v: u8) -> Option<TowerShot> {
        [TowerShot::Arrows, TowerShot::Bolt, TowerShot::Blast]
            .get(usize::from(v))
            .copied()
    }
}

/// What a tower's hits do besides hurt (docs/26, stage 5; see
/// [`crate::towers`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quirk {
    #[default]
    None,
    /// Fire-pots: burning ground where they land, and growth there alight.
    Burns,
    /// Each soldier it kills pays its owner Grub.
    Collects,
    /// The soldiers it kills rise beside it as its owner's regiment of
    /// this unit.
    Raises(UnitId),
    /// Its bolt runs on through the enemy regiments in line behind its
    /// target.
    Pierces,
    /// Its hits throw the regiments struck into disorder.
    Disorders,
    /// Its hit drags the regiment struck a few steps toward it.
    Drags,
    /// Its hits leave a pool of acid for a few seconds.
    Acid,
    /// Fire arrows: its hits set the growth where they land alight.
    Kindles,
}

impl Quirk {
    /// Its kind as baked (`gc_data`'s `QUIRK_*`).
    pub fn kind(self) -> u8 {
        match self {
            Quirk::None => 0,
            Quirk::Burns => 1,
            Quirk::Collects => 2,
            Quirk::Raises(_) => 3,
            Quirk::Pierces => 4,
            Quirk::Disorders => 5,
            Quirk::Drags => 6,
            Quirk::Acid => 7,
            Quirk::Kindles => 8,
        }
    }

    /// The quirk of kind `kind` (see [`Quirk::kind`]); `unit` is what a
    /// tower that raises the dead raises.
    pub fn from_kind(kind: u8, unit: UnitId) -> Option<Quirk> {
        Some(match kind {
            0 => Quirk::None,
            1 => Quirk::Burns,
            2 => Quirk::Collects,
            3 => Quirk::Raises(unit),
            4 => Quirk::Pierces,
            5 => Quirk::Disorders,
            6 => Quirk::Drags,
            7 => Quirk::Acid,
            8 => Quirk::Kindles,
            _ => return None,
        })
    }
}

/// A tower's shooting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TowerAttack {
    pub range: Fx,
    /// Hit points each shot takes.
    pub damage: u16,
    pub reload_ticks: u16,
    pub shots: u8,
    pub shot: TowerShot,
    pub quirk: Quirk,
}

/// What the simulation needs from a building type. The game builds these
/// from the baked building table (`gc_data`); tests build them by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildingStats {
    pub role: Role,
    /// Main-building tier needed to place it (for an upgrade, the tier it
    /// gives).
    pub tier: u8,
    /// For a main building's tier 2 and 3: the building it upgrades.
    pub upgrades_from: Option<BuildingId>,
    pub cost_grub: u16,
    pub cost_marrow: u16,
    /// Ticks to build at Standard tempo.
    pub build_ticks: u16,
    pub hp: u16,
    pub armour: Armour,
    /// Footprint in tiles, across (x) and deep (y), each 1 to
    /// [`MAX_FOOTPRINT`].
    pub width: u8,
    pub depth: u8,
    /// What it adds to its owner's supply cap.
    pub supply: u8,
    /// `DROP_OFF_*`, [`POWERS_FIELD`], [`ANTI_AIR`], [`LARVAE`], [`VEINS`],
    /// [`NEEDS_POWER`], [`HONOR`], [`TRADE_POST`], [`TOLL`], [`SILENCES`]
    /// and [`GATE`] bits.
    pub flags: u16,
    pub attack: Option<TowerAttack>,
    /// How far its field of power ([`POWERS_FIELD`]) or its root-veins
    /// ([`VEINS`]) reach from its edge, in tiles.
    pub field: u8,
    /// The nodes it works with no workers, and how far from its edge, in
    /// tiles (the Choir's Resonators and Siphons, see [`crate::power`]).
    pub tunes: Option<(Resource, u8)>,
    /// How far apart, centre to centre in tiles, two of its owner's
    /// buildings that link stand at most to link; three mutually linked
    /// form a chord (the Choir's Resonators and Siphons, see
    /// [`crate::chords`]). 0 for one that doesn't link.
    pub links: u8,
    /// A drawn wall's faction twist ([`WallTwist::None`] for any other
    /// building).
    pub twist: WallTwist,
    /// A hidden trap's kind ([`Trap::None`] for any other building).
    pub trap: Trap,
}

/// Largest footprint side, in tiles.
pub const MAX_FOOTPRINT: u8 = 5;

/// Ways a building can be turned: quarter turns clockwise, 0 as drawn.
pub const TURNS: u8 = 4;

/// The way a building turned `turn` quarter turns faces, as a step in
/// tiles (x east, y south): south as drawn, then west, north and east,
/// clockwise seen from above. Its front, where what it trains comes out.
pub fn front(turn: u8) -> (i32, i32) {
    [(0, 1), (-1, 0), (0, -1), (1, 0)][usize::from(turn % TURNS)]
}

impl BuildingStats {
    /// Whether it is a bridge (see [`crate::bridges`]).
    pub fn is_bridge(&self) -> bool {
        self.role == Role::Bridge
    }

    /// Whether it is walked over as a deck above the water: a bridge or a
    /// dam (see [`crate::bridges`], [`crate::rivers::dams`]).
    pub fn is_deck(&self) -> bool {
        matches!(self.role, Role::Bridge | Role::Dam)
    }

    /// Whether it is a dam (see [`crate::rivers::dams`]).
    pub fn is_dam(&self) -> bool {
        self.role == Role::Dam
    }

    /// Whether it is a siege ramp (see [`crate::ramps`]).
    pub fn is_ramp(&self) -> bool {
        self.role == Role::Ramp
    }

    /// Whether it is laid whole and built a tile at a time out from one
    /// end, each tile shut until it is finished: a bridge or a dam from
    /// the bank, a ramp from its foot.
    pub fn builds_out(&self) -> bool {
        self.is_deck() || self.is_ramp()
    }

    /// Whether any worker builds it by hand, even one used up on the other
    /// buildings it starts (the Brood's Gnawers): bridges, dams, ramps and
    /// field works.
    pub fn spares_builder(&self) -> bool {
        matches!(
            self.role,
            Role::Bridge
                | Role::Dam
                | Role::Ramp
                | Role::Stakes
                | Role::Barricade
                | Role::Bank
                | Role::Channel
        )
    }

    /// Whether it is walked through or over, built or not, so it never
    /// stands on the walkable grid: stakes (see [`crate::fieldworks`]),
    /// traps (see [`crate::traps`]), earth banks (see
    /// [`crate::rivers::dikes`]) and channels, but for those full of water
    /// (see [`crate::moats`]).
    pub fn walked_through(&self) -> bool {
        matches!(
            self.role,
            Role::Stakes | Role::Trap | Role::Bank | Role::Channel
        )
    }

    /// Whether it is a channel (see [`crate::moats`]).
    pub fn is_channel(&self) -> bool {
        self.role == Role::Channel
    }

    /// Whether only its owner ever sees it: a trap (see [`crate::traps`]).
    pub fn hidden(&self) -> bool {
        self.role == Role::Trap
    }

    /// Its footprint, `(width, depth)` in tiles, turned `turn` quarter
    /// turns: an odd turn swaps the sides.
    pub fn size(&self, turn: u8) -> (u8, u8) {
        if turn % 2 == 1 {
            (self.depth, self.width)
        } else {
            (self.width, self.depth)
        }
    }

    /// Its footprint `[x, y, width, depth]` in tiles with its north-west
    /// tile at `tile`, turned `turn` quarter turns.
    pub fn footprint(&self, tile: (i32, i32), turn: u8) -> [i32; 4] {
        let (w, d) = self.size(turn);
        [tile.0, tile.1, i32::from(w), i32::from(d)]
    }

    /// The same stats forced into the ranges the simulation relies on.
    pub fn sanitized(self) -> BuildingStats {
        // A wall drawn as a line is a tile a building; what only such a
        // wall can be goes with it.
        let line = self.width == 1 && self.depth == 1;
        let flags = if line {
            self.flags
        } else {
            self.flags & !(LINE | PASS | GROWN)
        };
        BuildingStats {
            flags,
            hp: self.hp.max(1),
            width: self.width.clamp(1, MAX_FOOTPRINT),
            depth: self.depth.clamp(1, MAX_FOOTPRINT),
            build_ticks: self.build_ticks.max(1),
            field: self.field.min(MAX_REACH),
            tunes: self.tunes.map(|(r, tiles)| (r, tiles.min(MAX_REACH))),
            links: self.links.min(MAX_REACH),
            twist: if flags & LINE != 0 {
                self.twist
            } else {
                WallTwist::None
            },
            attack: self.attack.map(|a| TowerAttack {
                range: a.range.max(Fx::ZERO),
                reload_ticks: a.reload_ticks.max(1),
                ..a
            }),
            trap: if self.role == Role::Trap && line {
                self.trap
            } else {
                Trap::None
            },
            ..self
        }
    }

    fn hash_into(&self, h: &mut StateHasher) {
        h.u8(self.role as u8);
        h.u8(self.tier);
        h.u16(self.upgrades_from.unwrap_or(u16::MAX));
        h.u16(self.cost_grub);
        h.u16(self.cost_marrow);
        h.u16(self.build_ticks);
        h.u16(self.hp);
        h.u8(self.armour as u8);
        h.u8(self.width);
        h.u8(self.depth);
        h.u8(self.supply);
        h.u16(self.flags);
        if let Some(a) = self.attack {
            h.i32(a.range.raw());
            h.u16(a.damage);
            h.u16(a.reload_ticks);
            h.u8(a.shots);
            // Nothing for arrow towers, so the hashes of worlds without
            // the stage 5 towers stay as they were.
            if (a.shot, a.quirk) != (TowerShot::Arrows, Quirk::None) {
                h.u8(a.shot as u8);
                h.u8(a.quirk.kind());
                if let Quirk::Raises(unit) = a.quirk {
                    h.u16(unit);
                }
            }
        }
        h.u8(self.field);
        match self.tunes {
            Some((r, tiles)) => {
                h.u8(1 + r as u8);
                h.u8(tiles);
            }
            None => h.u8(0),
        }
        h.u8(self.links);
        h.u8(self.twist as u8);
        // Nothing for most buildings, so the hashes of worlds without
        // traps stay as they were.
        if self.trap != Trap::None {
            h.u8(self.trap.kind());
            if let Trap::Nest(unit) = self.trap {
                h.u16(unit);
            }
        }
    }
}

/// Generational handle to a building, like [`crate::RegimentHandle`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StructureHandle {
    pub index: u32,
    pub generation: u16,
}

/// A building as the game sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StructureView {
    pub handle: StructureHandle,
    pub owner: PlayerId,
    pub building: BuildingId,
    /// The footprint's north-west tile.
    pub tile: (i32, i32),
    /// The footprint's sides in tiles, as it stands (turned).
    pub width: u8,
    pub depth: u8,
    /// Quarter turns clockwise from as drawn (below [`TURNS`]).
    pub turn: u8,
    /// Hit points left (rounded up: a building with any left shows 1).
    pub hp: u32,
    pub max_hp: u32,
    /// Percent built: 100 once finished.
    pub built_percent: u8,
    /// While its main building's tier upgrade goes on: the building it
    /// becomes, and percent done.
    pub upgrading: Option<(BuildingId, u8)>,
    /// It is going up on its own, having used up the worker that started
    /// it (see [`ConquestUnit::consumed`]).
    pub growing: bool,
    /// The parties that have seen it: every party outside fog of war.
    pub seen: u8,
    /// A gate: how it is set (see [`crate::gates`]).
    pub gate: Option<GateMode>,
    /// A gate open to everyone (its gates swung back); a shut one still
    /// lets its own side through unless it is Locked.
    pub open: bool,
    /// How far gone a wall tile is (see [`crate::breaches`]).
    pub wear: crate::breaches::Wear,
    /// A tile of a drawn wall: the ends of the line it was drawn in, in
    /// tiles, `[x0, y0, x1, y1]` (None for any other building). On a curve,
    /// the line along the curve near it (see [`crate::drawn::DrawnPath::chord`]).
    pub line: Option<[i32; 4]>,
    /// A tile laid along a drawn line: which (see [`crate::World::drawing`]).
    pub drawing: Option<u32>,
}

impl StructureView {
    /// Whether `party` has seen it.
    pub fn seen_by(&self, party: PlayerId) -> bool {
        self.seen & (1 << party) != 0
    }

    pub fn finished(&self) -> bool {
        self.built_percent == 100
    }

    /// Centre of the footprint.
    pub fn centre(&self) -> FxVec2 {
        footprint_centre(self.footprint())
    }

    /// The tiles it covers, `[x, y, width, depth]`.
    pub fn footprint(&self) -> [i32; 4] {
        let (x, y) = self.tile;
        [x, y, i32::from(self.width), i32::from(self.depth)]
    }
}

/// Centre of the footprint `[x, y, width, depth]` (tiles).
pub(crate) fn footprint_centre([x, y, w, d]: [i32; 4]) -> FxVec2 {
    FxVec2::new(
        Fx::from_int(x) + Fx::from_ratio(w, 2),
        Fx::from_int(y) + Fx::from_ratio(d, 2),
    )
}

/// The footprint `[x, y, width, depth]` (tiles) as a block, for sight.
pub(crate) fn foot_block(foot: [i32; 4]) -> Block {
    Block::square(
        footprint_centre(foot),
        Fx::from_ratio(foot[2], 2),
        Fx::from_ratio(foot[3], 2),
    )
}

/// The point of a footprint nearest `here`.
pub(crate) fn nearest_point([x, y, w, d]: [i32; 4], here: FxVec2) -> FxVec2 {
    FxVec2::new(
        here.x.clamp(Fx::from_int(x), Fx::from_int(x + w)),
        here.y.clamp(Fx::from_int(y), Fx::from_int(y + d)),
    )
}

/// A regiment and a building's footprint: how far apart they are, and
/// where it would stand against it. Shared by sieges and by workers
/// bringing in what they gathered ([`crate::economy`]).
pub(crate) struct Approach {
    /// The nearest point of the footprint, and its centre.
    near: FxVec2,
    centre: FxVec2,
    /// From the regiment's centre to `near`.
    pub(crate) gap: Fx,
    /// Half the regiment's block depth.
    half: Fx,
}

impl Approach {
    pub(crate) fn of(regs: &Regiments, unit: &UnitStats, r: usize, foot: [i32; 4]) -> Approach {
        let here = regs.position[r];
        let near = nearest_point(foot, here);
        let (_, depth) = unit.block_size_in(regs.formation[r], regs.files[r], regs.models[r]);
        Approach {
            near,
            centre: footprint_centre(foot),
            gap: (near - here).length(),
            half: Fx::from_raw(depth.raw() / 2),
        }
    }

    /// How near its front rank must come to touch the wall.
    pub(crate) fn reach(&self) -> Fx {
        self.half + MELEE_REACH
    }

    /// Order regiment slot `r` to stand just off the nearest point of the
    /// footprint, facing the building.
    pub(crate) fn walk(&self, regs: &mut Regiments, r: usize) {
        self.stand_off(regs, r, self.half + Fx::ONE);
    }

    /// Order regiment slot `r` back to stand `gap` off the nearest point of
    /// the footprint, facing the building (a wall-breaker too near it).
    pub(crate) fn stand_off(&self, regs: &mut Regiments, r: usize, gap: Fx) {
        let here = regs.position[r];
        let out = if self.near == here {
            here - self.centre
        } else {
            here - self.near
        }
        .normalized();
        let stand = self.near + out * gap;
        let h = regs.handle(r);
        regs.order(
            h,
            Order {
                target: stand,
                facing: Some(Angle::of_vec(self.centre - stand)),
                files: 0,
                pace: Fx::ZERO,
            },
        );
    }

    /// Regiment slot `r` is there: it stops and faces the building.
    pub(crate) fn arrive(&self, regs: &mut Regiments, r: usize) {
        if regs.target[r].is_some() {
            regs.target[r] = None;
            regs.target_facing[r] = Some(Angle::of_vec(self.centre - regs.position[r]));
        }
    }
}

/// Hit points are kept in hundredths, so a halved blow of 1 still counts.
pub(crate) const HP_SCALE: u32 = 100;
/// How far beyond its block's front a melee regiment reaches a wall, in
/// tiles: a regiment's centre keeps about a tile and a quarter from
/// blocked ground, so this lets the front rank touch it.
const MELEE_REACH: Fx = Fx::from_int(2);
/// Ticks a regiment that can't get at its building waits before trying
/// again.
pub(crate) const RETRY_TICKS: u16 = TICKS_PER_SECOND as u16;
/// Tries in a row that bring a regiment no nearer before it gives up.
pub(crate) const STALLS: u8 = 3;
/// A building goes up at this percent of its hit points and fills up as
/// it is built.
const FOUNDATION_PERCENT: u32 = 10;
/// Work a builder does a tick, in hundredths of a tick of build time: the
/// first at full speed, each other at half, up to [`CREW`] at once.
const FIRST_HAND: u32 = 100;
const OTHER_HAND: u32 = 50;
const CREW: u8 = 4;
/// Hit points a builder mends a second on a finished building.
const REPAIR_HP: u32 = 8;
/// Percent of its cost a building still going up gives back when
/// cancelled.
pub const CANCEL_REFUND_PERCENT: u32 = 75;

/// What a regiment does at a building it was sent to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Work {
    /// Knock it down (an enemy's).
    Attack = 0,
    /// Build it, or mend it once it is up (its owner's).
    Build = 1,
    /// Climb up onto the wall by it (its owner's; see [`crate::manning`]).
    Man = 2,
    /// Climb onto it on ladders (an enemy's wall; see [`crate::manning`]).
    Climb = 3,
}

/// Every building on the field, and which regiments are attacking which.
#[derive(Clone)]
pub struct Structures {
    buildings: Vec<BuildingStats>,
    generation: Vec<u16>,
    owner: Vec<PlayerId>,
    building: Vec<BuildingId>,
    tile: Vec<(i32, i32)>,
    /// Quarter turns clockwise from as drawn (below [`TURNS`]).
    turn: Vec<u8>,
    /// Hit points left, in hundredths; 0 for a free slot.
    hp: Vec<u32>,
    free: Vec<u32>,
    /// Build work left and in all, in hundredths of a tick (see
    /// [`FIRST_HAND`]); `work_left` is 0 once finished.
    work_left: Vec<u32>,
    work_full: Vec<u32>,
    /// A main building's tier upgrade going on: what it becomes, and ticks
    /// left and in all.
    upgrade_to: Vec<Option<BuildingId>>,
    upgrade_left: Vec<u32>,
    upgrade_full: Vec<u32>,
    /// Builders who worked on each building this tick.
    crew: Vec<u8>,
    /// A building going up on its own, having used up the worker that
    /// started it (the Brood's, see [`ConquestUnit::consumed`]).
    pub(crate) growing: Vec<bool>,
    /// Brood: larvae each building holds, and ticks until its next one
    /// (0 while full); see [`crate::larvae`].
    pub(crate) larvae: Vec<u8>,
    pub(crate) larva_clock: Vec<u32>,
    /// A haste (see [`crate::powers`]): ticks left (0 for none), and how
    /// many percent faster.
    pub(crate) haste_left: Vec<u16>,
    pub(crate) haste_percent: Vec<u8>,
    /// The fewest hit points a repossessor has been paid to bring it down
    /// to (see [`crate::tricks::REPOSSESS`]); `u32::MAX` for none.
    repossessed: Vec<u32>,
    /// Root-veins, worked out each tick (see [`crate::veins`]): the slot
    /// each linked veins building links through, the linked slots, and the
    /// unlinked veins buildings looked at on the way.
    pub(crate) vein_from: Vec<u32>,
    pub(crate) vein_linked: Vec<u32>,
    pub(crate) vein_cands: Vec<u32>,
    /// Power and tuning, worked out each tick (see [`crate::power`]): the
    /// standing finished buildings that power a field, those that tune
    /// nodes (and last tick's), and a count bumped whenever the tuners
    /// change, so the economy only reassigns nodes then.
    pub(crate) powerers: Vec<StructureHandle>,
    pub(crate) tuners: Vec<StructureHandle>,
    pub(crate) tuners_was: Vec<StructureHandle>,
    /// The Choir's chords (see [`crate::chords`]): this tick's standing
    /// finished buildings that link, by owner (and last tick's), the
    /// chords and links they make, how many chords each player has and
    /// how many of them charge, and each player's Resonance.
    pub(crate) linkers: Vec<StructureHandle>,
    pub(crate) linkers_was: Vec<StructureHandle>,
    pub(crate) chords: Vec<crate::chords::Chord>,
    pub(crate) links: Vec<crate::chords::Link>,
    pub(crate) chord_count: [u8; crate::MAX_PARTIES],
    pub(crate) charging: [u8; crate::MAX_PARTIES],
    pub(crate) resonance: [u32; crate::MAX_PARTIES],
    /// By player: ticks left of a Symphony (see [`crate::abilities`]), their
    /// chords' seeps yielding twice the Grub and their Resonance charging
    /// twice as fast.
    pub(crate) symphony_left: [u16; crate::MAX_PARTIES],
    /// Bumped whenever the tuners or the chords change, so the economy
    /// only works out again which tuner and chord each node has then.
    pub(crate) power_stamp: u32,
    /// A Siege's defenders (see [`crate::siege`]), who share their works:
    /// any of them mans another's walls, sets their gates and counts as
    /// inside their town. 0 outside a Siege.
    pub(crate) shared: u8,
    /// A Siege's supply caps, by player, in place of what buildings add.
    pub(crate) siege_supply: Option<[u32; crate::MAX_PARTIES]>,
    /// Set when a building upgrades into another, whose tuning or links
    /// may differ, so they are worked out again next tick.
    pub(crate) restats: bool,
    /// Tempo: build and upgrade times at this percent of Standard.
    build_percent: u32,
    /// By regiment slot: the building it is attacking, and the generation
    /// of the regiment the order was given to (a slot reused by a new
    /// regiment doesn't inherit it).
    siege: Vec<Option<StructureHandle>>,
    siege_gen: Vec<u16>,
    /// By regiment slot: what it does there.
    work: Vec<Work>,
    /// By regiment slot: ticks until its next blow, or its next try to
    /// reach the building.
    siege_clock: Vec<u16>,
    /// By regiment slot: how far it was from the building when it last set
    /// off for it, and how many times in a row that brought it no nearer.
    siege_gap: Vec<Fx>,
    siege_stalls: Vec<u8>,
    /// By regiment slot: whether it is on its way to a building that is gone
    /// (see [`Structures::go_and_see`]), to halt once its side finds out.
    seeking: Vec<bool>,
    /// By regiment slot: soldiers a Corpse Flinger's shots have killed on
    /// the walls toward its next raising (see [`crate::siege_kit`]).
    pub(crate) flung: Vec<u8>,
    /// Buildings brought down in the last tick, for the events.
    pub(crate) fallen: Vec<StructureHandle>,
    /// The ground those left, each as its footprint, for the rubble.
    pub(crate) rubble: Vec<[i32; 4]>,
    /// Bridge tiles finished (`true`) or fallen since the ground last
    /// heard, each as its footprint (see [`crate::bridges::settle_decks`]).
    pub(crate) decks: Vec<([i32; 4], bool)>,
    /// Ramp tiles finished (`true`) or fallen since the ground last heard,
    /// each as its footprint (see [`crate::ramps::settle_ramps`]).
    pub(crate) ramps: Vec<([i32; 4], bool)>,
    /// A Siege's ramp sites (see [`crate::ramps`]); empty outside one.
    pub(crate) ramp_sites: Vec<crate::ramps::RampSetup>,
    /// Each site's tiles ([`crate::ramps::RampSetup::tiles`]), worked out
    /// once when the Siege is laid.
    pub(crate) ramp_tiles: Vec<Vec<(i32, i32)>>,
    /// Bridge tiles brought down (worn, struck or swept to no hit points,
    /// not taken away) since the rivers last heard, each as its footprint:
    /// over running river they float on as wrecks.
    pub(crate) sunk: Vec<[i32; 4]>,
    /// Field work tiles finished or gone since the ground last heard (see
    /// [`crate::fieldworks::settle_field`]).
    pub(crate) field: Vec<crate::fieldworks::FieldMark>,
    /// Every standing stake and trap tile, finished or not, by tile, sorted
    /// (see [`BuildingStats::walked_through`]): they aren't on the walkable
    /// grid, so this is how they are found.
    pub(crate) walked_tiles: Vec<((i32, i32), u32)>,
    /// How many traps stand, finished or not (see [`crate::traps`]).
    pub(crate) traps: u32,
    /// The finished traps, while [`crate::traps::spring`] looks them over
    /// (kept so a tick doesn't allocate).
    pub(crate) trap_scratch: Vec<usize>,
    /// Blows struck on buildings in the last tick, and by whom, for the
    /// events (one a regiment at most).
    pub(crate) struck: Vec<(StructureHandle, RegimentHandle)>,
    /// Workers used up in the last tick by the buildings they started.
    pub(crate) consumed: Vec<(RegimentHandle, StructureHandle)>,
    /// Regiments that reached the foot of a wall to climb in the last tick
    /// (see [`Work::Man`]).
    pub(crate) climbed: Vec<RegimentHandle>,
    /// Wall twists that answered in the last tick, for the events (see
    /// [`crate::twists`]).
    pub(crate) twisted: Vec<crate::twists::Twisted>,
    /// Traps that went off in the last tick (see [`crate::traps`]).
    pub(crate) sprung: Vec<crate::traps::Sprung>,
    /// Scratch for [`Structures::mend_by_the_dead`], kept so a tick never
    /// allocates.
    pub(crate) mending: Vec<u32>,
    /// The parties that have seen each building, its owner first: in fog of
    /// war a building stays known once seen (see [`crate::vision`]).
    seen: Vec<u8>,
    /// Fog of war: buildings are known only once seen.
    fog: bool,
    /// Buildings gone that some party doesn't know are.
    pub(crate) remembered: crate::remembered::Remembered,
    /// Towers, by slot (see [`crate::towers`]): ticks until the next
    /// volley, the regiment its owner told it to shoot, hit points toward
    /// a Tollgate's next Grub or soldiers toward a Corpse Catapult's next
    /// raising, ticks until a Bell Tower may toll again, and ticks of its
    /// silence left.
    pub(crate) reload: Vec<u16>,
    pub(crate) focus: Vec<Option<RegimentHandle>>,
    pub(crate) tally: Vec<u8>,
    pub(crate) bell: Vec<u16>,
    pub(crate) silence: Vec<u16>,
    /// Bells tolled in the last tick, for the events.
    pub(crate) tolled: Vec<StructureHandle>,
    /// Burning ground and acid the towers' hits left (see
    /// [`crate::towers::Pool`]).
    pub(crate) pools: Vec<crate::towers::Pool>,
    /// Tiles burning ground covers, to be set alight (the world's fires
    /// take them each tick).
    pub(crate) kindle: Room<(i32, i32)>,
    /// The walled towns (see [`crate::towns`]).
    pub(crate) towns: crate::towns::Towns,
    /// Gates, by slot (see [`crate::gates`]): how each is set, whom its
    /// door lets through now, and ticks an Auto gate stays open.
    pub(crate) gate: Vec<GateMode>,
    pub(crate) gate_door: Vec<Door>,
    pub(crate) gate_hold: Vec<u16>,
    /// Drawn walls, by slot (see [`crate::walls`]): the ends of the line
    /// each tile was drawn in, in tiles (zero for other buildings).
    pub(crate) line: Vec<[i16; 4]>,
    /// Drawn tiles, by slot: the drawing each was laid along
    /// ([`crate::drawn::NO_DRAWING`] for none), and whether it was laid on
    /// dry ground (a bridge's builders reach it from the bank).
    pub(crate) drawing: Vec<u32>,
    pub(crate) ashore: Vec<bool>,
    /// A channel tile's water: [`crate::moats::WET`] and
    /// [`crate::moats::COVERED`] bits (0 for any other building).
    pub(crate) moat: Vec<u8>,
    /// A gate: seconds an enemy up on the wall has been at its winch (see
    /// [`crate::manning::along`]), and the gates just opened so.
    pub(crate) winched: Vec<u8>,
    /// A wall tile beaten down to a gap, and one whose builders an enemy is
    /// close by (see [`crate::breaches`]).
    pub(crate) gapped: Vec<bool>,
    pub(crate) under_fire: Vec<bool>,
    pub(crate) seized: Vec<StructureHandle>,
    /// The channel tiles iced over now, as `(x, y)`, sorted, and room to
    /// weigh them in.
    pub(crate) moat_ice: Vec<(i32, i32)>,
    pub(crate) moat_room: crate::moats::Room,
    /// Every line drawn in the match (see [`crate::drawn`]).
    pub(crate) drawings: crate::drawn::Drawings,
}

/// The match's building table, each made sane, and with no tier upgrade
/// from a building of another footprint (it would grow over its ground).
fn sanitized(buildings: &[BuildingStats]) -> Vec<BuildingStats> {
    let mut table: Vec<BuildingStats> = buildings.iter().map(|b| b.sanitized()).collect();
    for i in 0..table.len() {
        let size = |b: &BuildingStats| (b.width, b.depth);
        if let Some(from) = table[i].upgrades_from
            && table
                .get(usize::from(from))
                .is_none_or(|f| size(f) != size(&table[i]))
        {
            table[i].upgrades_from = None;
        }
    }
    table
}

impl Structures {
    pub(crate) fn new(
        buildings: &[BuildingStats],
        capacity: u32,
        regiments: usize,
        build_percent: u32,
    ) -> Structures {
        let n = capacity as usize;
        Structures {
            buildings: sanitized(buildings),
            generation: vec![0; n],
            owner: vec![0; n],
            building: vec![0; n],
            tile: vec![(0, 0); n],
            turn: vec![0; n],
            hp: vec![0; n],
            free: (0..capacity).rev().collect(),
            work_left: vec![0; n],
            work_full: vec![0; n],
            upgrade_to: vec![None; n],
            upgrade_left: vec![0; n],
            upgrade_full: vec![0; n],
            crew: vec![0; n],
            growing: vec![false; n],
            larvae: vec![0; n],
            larva_clock: vec![0; n],
            haste_left: vec![0; n],
            haste_percent: vec![0; n],
            repossessed: vec![u32::MAX; n],
            vein_from: vec![crate::veins::UNLINKED; n],
            vein_linked: Vec::with_capacity(n),
            vein_cands: Vec::with_capacity(n),
            powerers: Vec::with_capacity(n),
            tuners: Vec::with_capacity(n),
            tuners_was: Vec::with_capacity(n),
            linkers: Vec::with_capacity(n),
            linkers_was: Vec::with_capacity(n),
            chords: Vec::with_capacity(crate::chords::MAX_CHORDS_EACH * crate::MAX_PARTIES),
            links: Vec::with_capacity(crate::chords::MAX_LINKS_EACH * crate::MAX_PARTIES),
            chord_count: [0; crate::MAX_PARTIES],
            charging: [0; crate::MAX_PARTIES],
            resonance: [0; crate::MAX_PARTIES],
            symphony_left: [0; crate::MAX_PARTIES],
            power_stamp: 0,
            shared: 0,
            siege_supply: None,
            restats: false,
            build_percent: build_percent.clamp(10, 1000),
            siege: vec![None; regiments],
            siege_gen: vec![0; regiments],
            work: vec![Work::Attack; regiments],
            siege_clock: vec![0; regiments],
            siege_gap: vec![Fx::ZERO; regiments],
            siege_stalls: vec![0; regiments],
            seeking: vec![false; regiments],
            flung: vec![0; regiments],
            fallen: Vec::with_capacity(n),
            rubble: Vec::with_capacity(8),
            decks: Vec::with_capacity(n),
            ramps: Vec::new(),
            ramp_sites: Vec::new(),
            ramp_tiles: Vec::new(),
            sunk: Vec::new(),
            field: Vec::new(),
            walked_tiles: Vec::new(),
            traps: 0,
            trap_scratch: Vec::new(),
            struck: Vec::with_capacity(regiments),
            consumed: Vec::with_capacity(regiments),
            climbed: Vec::with_capacity(regiments),
            // A blow's answer from each regiment, and a mended tile for each.
            twisted: Vec::with_capacity(2 * regiments),
            sprung: Vec::new(),
            mending: Vec::with_capacity(n),
            seen: vec![0; n],
            fog: false,
            remembered: crate::remembered::Remembered::default(),
            reload: vec![0; n],
            focus: vec![None; n],
            tally: vec![0; n],
            bell: vec![0; n],
            silence: vec![0; n],
            tolled: Vec::with_capacity(n),
            pools: Vec::with_capacity(crate::towers::MAX_POOLS),
            // Each pool covers a 5 x 5 square.
            kindle: Room::of(crate::towers::MAX_POOLS * 25),
            towns: Default::default(),
            gate: vec![GateMode::Auto; n],
            gate_door: vec![Door::default(); n],
            gate_hold: vec![0; n],
            line: vec![[0; 4]; n],
            drawing: vec![crate::drawn::NO_DRAWING; n],
            ashore: vec![false; n],
            moat: vec![0; n],
            winched: vec![0; n],
            gapped: vec![false; n],
            under_fire: vec![false; n],
            seized: Vec::with_capacity(n),
            moat_ice: Vec::new(),
            moat_room: Default::default(),
            drawings: crate::drawn::Drawings::default(),
        }
    }

    /// The match's building types, indexed by [`BuildingId`].
    pub fn buildings(&self) -> &[BuildingStats] {
        &self.buildings
    }

    pub fn len(&self) -> usize {
        self.hp.len() - self.free.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(crate) fn resolve(&self, h: StructureHandle) -> Option<usize> {
        let i = h.index as usize;
        (self.hp.get(i).is_some_and(|&hp| hp > 0) && self.generation[i] == h.generation)
            .then_some(i)
    }

    pub(crate) fn handle(&self, i: usize) -> StructureHandle {
        StructureHandle {
            index: i as u32,
            generation: self.generation[i],
        }
    }

    pub fn owner(&self, h: StructureHandle) -> Option<PlayerId> {
        self.resolve(h).map(|i| self.owner[i])
    }

    /// Building `h`'s slot, if it stands and is `player`'s.
    pub(crate) fn owned(&self, h: StructureHandle, player: PlayerId) -> Option<usize> {
        self.resolve(h).filter(|&i| self.owner[i] == player)
    }

    /// Building `h`'s slot, if it stands and `player` may use it: their
    /// own, or, in a Siege, a fellow defender's.
    pub(crate) fn usable(&self, h: StructureHandle, player: PlayerId) -> Option<usize> {
        self.resolve(h)
            .filter(|&i| self.shares(self.owner[i], player))
    }

    /// Whether `player` may use `owner`'s works (see [`Structures::usable`]).
    pub(crate) fn shares(&self, owner: PlayerId, player: PlayerId) -> bool {
        let sharing = |p: PlayerId| {
            self.shared
                .checked_shr(u32::from(p))
                .is_some_and(|m| m & 1 == 1)
        };
        owner == player || (sharing(owner) && sharing(player))
    }

    /// Whether these are a Siege's works (its supply capped by holdings),
    /// where the siege kit's rules hold (see [`crate::siege_kit`]).
    pub(crate) fn in_siege(&self) -> bool {
        self.siege_supply.is_some()
    }

    /// Whether `player` is a Siege's attacker: in a Siege, and not one of
    /// the defenders sharing the works.
    pub(crate) fn attacks(&self, player: PlayerId) -> bool {
        self.in_siege() && self.shared & crate::events::owner_bit(player) == 0
    }

    /// Share the works of the players in `mask` among them (a Siege's
    /// defenders).
    pub(crate) fn share(&mut self, mask: u8) {
        self.shared = mask;
    }

    /// Cap each player's supply at `caps` from now on, whatever their
    /// buildings add (a Siege's).
    pub(crate) fn cap_supply(&mut self, caps: [u32; crate::MAX_PARTIES]) {
        self.siege_supply = Some(caps);
    }

    /// Building slot `i`, a foundation, stands finished at `percent` of
    /// its hit points (a Siege map's works, see [`crate::siege`]).
    pub(crate) fn finish_whole(&mut self, i: usize, percent: u32) {
        self.work_left[i] = 0;
        self.growing[i] = false;
        self.larvae[i] = Structures::whole_larvae(self.stats_of(i).flags);
        self.set_hp_percent(i, percent);
        self.ground_up(i);
    }

    /// Leave building `h` at `percent` of its hit points.
    pub(crate) fn weaken(&mut self, h: StructureHandle, percent: u32) {
        if let Some(i) = self.resolve(h) {
            self.set_hp_percent(i, percent);
        }
    }

    /// Building slot `i` at `percent` (1 to 100) of its whole hit points.
    fn set_hp_percent(&mut self, i: usize, percent: u32) {
        let whole = u64::from(self.whole_hp(i));
        self.hp[i] = (whole * u64::from(percent.clamp(1, 100)) / 100).max(1) as u32;
    }

    pub fn get(&self, h: StructureHandle) -> Option<StructureView> {
        self.resolve(h).map(|i| self.view(i))
    }

    pub(crate) fn view(&self, i: usize) -> StructureView {
        let b = &self.buildings[self.building[i] as usize];
        let (width, depth) = b.size(self.turn[i]);
        StructureView {
            handle: self.handle(i),
            owner: self.owner[i],
            building: self.building[i],
            tile: self.tile[i],
            width,
            depth,
            turn: self.turn[i],
            hp: self.hp[i].div_ceil(HP_SCALE),
            max_hp: u32::from(b.hp),
            built_percent: if self.finished(i) {
                100
            } else {
                // Never 100 until it is.
                (99 - u64::from(self.work_left[i]) * 99 / u64::from(self.work_full[i].max(1))) as u8
            },
            upgrading: self.upgrade_to[i].map(|to| {
                let done = self.upgrade_full[i] - self.upgrade_left[i];
                (to, (done * 100 / self.upgrade_full[i].max(1)) as u8)
            }),
            growing: self.growing(i),
            seen: self.seen(i),
            gate: self.is_gate(i).then_some(self.gate[i]),
            open: self.gate_door[i].others,
            wear: self.wear_of(i),
            line: self.is_line(i).then(|| self.line[i].map(i32::from)),
            drawing: (self.is_line(i) && self.drawing[i] != crate::drawn::NO_DRAWING)
                .then_some(self.drawing[i]),
        }
    }

    /// Whether building slot `i` is finished.
    pub(crate) fn finished(&self, i: usize) -> bool {
        self.work_left[i] == 0
    }

    /// The slots of `owner`'s finished buildings, in index order.
    pub(crate) fn finished_of(&self, owner: PlayerId) -> impl Iterator<Item = usize> + '_ {
        self.standing()
            .filter(move |&i| self.owner[i] == owner && self.finished(i))
    }

    /// The slots of `owner`'s finished buildings whose flags have `flag`,
    /// in index order.
    pub(crate) fn finished_with(
        &self,
        owner: PlayerId,
        flag: u16,
    ) -> impl Iterator<Item = usize> + '_ {
        self.finished_of(owner)
            .filter(move |&i| self.stats_of(i).flags & flag != 0)
    }

    /// `owner`'s tier: the highest of their finished main buildings', 0
    /// with none.
    pub fn tier_of(&self, owner: PlayerId) -> u8 {
        self.finished_of(owner)
            .map(|i| self.stats_of(i))
            .filter(|b| b.role == Role::Main)
            .map(|b| b.tier.max(1))
            .max()
            .unwrap_or(0)
    }

    /// Whether building type `building` is `of` or one of its tier
    /// upgrades.
    pub fn grew_from(&self, mut building: BuildingId, of: BuildingId) -> bool {
        // Upgrades chain at most a few deep; the bound keeps a bad table
        // from looping.
        for _ in 0..self.buildings.len() {
            if building == of {
                return true;
            }
            match self
                .buildings
                .get(building as usize)
                .and_then(|b| b.upgrades_from)
            {
                Some(from) => building = from,
                None => return false,
            }
        }
        false
    }

    /// The building type that upgrades building type `building`, if any.
    pub fn upgrade_of(&self, building: BuildingId) -> Option<BuildingId> {
        self.buildings
            .iter()
            .position(|b| b.upgrades_from == Some(building))
            .map(|i| i as BuildingId)
    }

    /// The type of building slot `i`.
    pub(crate) fn kind_of(&self, i: usize) -> BuildingId {
        self.building[i]
    }

    /// The flags of building slot `i`'s type.
    pub(crate) fn flags_of(&self, i: usize) -> u16 {
        self.stats_of(i).flags
    }

    /// Whether a building stands in slot `i`.
    pub(crate) fn stands(&self, i: usize) -> bool {
        self.hp[i] > 0
    }

    /// `ticks` at Standard tempo, at the match's tempo.
    pub(crate) fn tempo_ticks(&self, ticks: u32) -> u32 {
        crate::conquest::at_tempo(ticks, self.build_percent)
    }

    /// Whether building slot `i` is going up on its own (see
    /// [`ConquestUnit::consumed`]).
    pub(crate) fn growing(&self, i: usize) -> bool {
        self.growing[i] && !self.finished(i)
    }

    /// The way building slot `i`'s front faces, as an angle: what it
    /// trains comes out facing this way.
    pub(crate) fn facing(&self, i: usize) -> Angle {
        Angle(
            Angle::QUARTER
                .0
                .wrapping_mul(u16::from(self.turn[i] % TURNS) + 1),
        )
    }

    /// Where what building slot `i` trains comes out: two tiles off the
    /// middle of its front, or of its other sides where that is blocked
    /// (the one on its left, its right, then its back). Its front is its
    /// south side as drawn, turned with it: a quarter turn puts it west.
    pub(crate) fn door(&self, i: usize, nav: &Nav) -> FxVec2 {
        let [x, y, w, d] = self.footprint(i);
        let owner = self.owner[i];
        let (mid_x, mid_y) = (
            Fx::from_int(x) + Fx::from_ratio(w, 2),
            Fx::from_int(y) + Fx::from_ratio(d, 2),
        );
        // Two tiles out from the middle of the side `k` quarter turns on
        // from its front.
        let side = |k: u8| {
            let (dx, dy) = front(self.turn[i] + k);
            let out = |dv: i32, half: i32| Fx::from_ratio(dv * half, 2) + Fx::from_int(2 * dv);
            FxVec2::new(mid_x + out(dx, w), mid_y + out(dy, d))
        };
        let front = side(0);
        [side(3), side(1), side(2)]
            .into_iter()
            .find(|&p| !nav.walkable(owner, front) && nav.walkable(owner, p))
            .unwrap_or(front)
    }

    /// Live buildings in index order.
    pub fn iter(&self) -> impl Iterator<Item = StructureView> + '_ {
        self.standing().map(|i| self.view(i))
    }

    /// The parties with a main building finished, and with one going up.
    pub(crate) fn mains(&self) -> Mains {
        let mut m = Mains::default();
        for i in self.standing() {
            if self.stats_of(i).role == Role::Main {
                let bit = 1 << self.owner[i];
                if self.finished(i) {
                    m.built |= bit;
                } else {
                    m.rising |= bit;
                }
            }
        }
        m
    }

    /// How many building slots there are, standing or free.
    pub(crate) fn slots(&self) -> usize {
        self.hp.len()
    }

    /// The slots of the buildings standing, in index order.
    pub(crate) fn standing(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.hp.len()).filter(|&i| self.hp[i] > 0)
    }

    pub(crate) fn stats_of(&self, i: usize) -> &BuildingStats {
        &self.buildings[self.building[i] as usize]
    }

    /// Building slot `i`'s footprint as a block, for sight.
    pub(crate) fn block(&self, i: usize) -> Block {
        foot_block(self.footprint(i))
    }

    /// How far building slot `i` sees (see [`Role::sight`]).
    pub(crate) fn sight(&self, i: usize) -> Fx {
        self.stats_of(i).role.sight()
    }

    pub(crate) fn owner_of(&self, i: usize) -> PlayerId {
        self.owner[i]
    }

    pub(crate) fn building_of(&self, i: usize) -> BuildingId {
        self.building[i]
    }

    /// Play in fog of war from now on.
    pub(crate) fn fog(&mut self) {
        self.fog = true;
        self.remembered.reserve();
    }

    pub(crate) fn in_fog(&self) -> bool {
        self.fog
    }

    /// The parties that have seen building slot `i`: all of them outside
    /// fog of war.
    pub(crate) fn seen(&self, i: usize) -> u8 {
        self.seen[i]
    }

    /// Parties in `mask` have now seen building slot `i`.
    pub(crate) fn mark_seen(&mut self, i: usize, mask: u8) {
        self.seen[i] |= mask;
    }

    /// Nobody has seen the buildings of the parties in `out`.
    pub(crate) fn unsee(&mut self, out: u8) {
        for (seen, &owner) in self.seen.iter_mut().zip(&self.owner) {
            if out & (1 << owner) != 0 {
                *seen = 0;
            }
        }
    }

    /// Centre of building slot `i`'s footprint.
    pub(crate) fn centre(&self, i: usize) -> FxVec2 {
        footprint_centre(self.footprint(i))
    }

    /// The footprint of building slot `i`: x, y, width, depth in tiles.
    pub(crate) fn footprint(&self, i: usize) -> [i32; 4] {
        self.stats_of(i).footprint(self.tile[i], self.turn[i])
    }

    /// The footprint of the finished building of `owner`'s nearest `here`
    /// that `keep` takes (by slot).
    fn nearest_finished(
        &self,
        owner: PlayerId,
        here: FxVec2,
        mut keep: impl FnMut(usize) -> bool,
    ) -> Option<[i32; 4]> {
        self.finished_of(owner)
            .filter(|&i| keep(i))
            .map(|i| self.footprint(i))
            .min_by_key(|&foot| (nearest_point(foot, here) - here).length_sq_raw())
    }

    /// The footprint of the standing building of `owner`'s nearest `here`
    /// whose flags have `flag` (a drop-off for what a worker carries).
    pub(crate) fn nearest_drop_off(
        &self,
        owner: PlayerId,
        flag: u16,
        here: FxVec2,
    ) -> Option<[i32; 4]> {
        self.nearest_finished(owner, here, |i| self.stats_of(i).flags & flag != 0)
    }

    /// The footprint of the finished main building of `owner`'s nearest
    /// `here`: where a caravan's cargo comes home to.
    pub(crate) fn nearest_main(&self, owner: PlayerId, here: FxVec2) -> Option<[i32; 4]> {
        self.main_near(owner, here).map(|i| self.footprint(i))
    }

    /// The finished main building of `owner`'s nearest `here`.
    pub(crate) fn main_near(&self, owner: PlayerId, here: FxVec2) -> Option<usize> {
        (self.finished_of(owner))
            .filter(|&i| self.stats_of(i).role == Role::Main)
            .min_by_key(|&i| (nearest_point(self.footprint(i), here) - here).length_sq_raw())
    }

    /// `owner`'s supply cap: what their finished buildings add, up to
    /// [`crate::economy::SUPPLY_LIMIT`]; in a Siege, what its holdings
    /// allow (see [`crate::siege`]).
    pub(crate) fn supply_cap(&self, owner: PlayerId) -> u32 {
        match &self.siege_supply {
            Some(caps) => caps.get(usize::from(owner)).copied().unwrap_or(0),
            None => self.supply_of(owner).min(crate::economy::SUPPLY_LIMIT),
        }
    }

    /// Building slot `i`'s hit points left, in thousandths of its whole.
    pub(crate) fn left_permille(&self, i: usize) -> u16 {
        let whole = u64::from(self.whole_hp(i));
        (u64::from(self.hp[i]) * 1000 / whole.max(1)).min(1000) as u16
    }

    /// Building slot `i` was brought down: told to the events, and to the
    /// rivers if it is a deck (bridge or dam) tile.
    fn fell(&mut self, i: usize) {
        self.fallen.push(self.handle(i));
        if self.is_deck(i) && self.finished(i) {
            self.sunk.push(self.footprint(i));
        }
    }

    /// Building slot `i`'s full hit points (scaled).
    pub(crate) fn whole_hp(&self, i: usize) -> u32 {
        u32::from(self.stats_of(i).hp) * HP_SCALE
    }

    /// Whether building slot `i` is below its full hit points.
    pub(crate) fn hurt(&self, i: usize) -> bool {
        self.hp[i] < self.whole_hp(i)
    }

    /// Building slot `i` regrows `per_second` hit points a second, up to
    /// its full.
    pub(crate) fn heal(&mut self, i: usize, per_second: u32) {
        self.add_hp(i, per_second * HP_SCALE / TICKS_PER_SECOND);
    }

    /// Building slot `i` gains `scaled` hundredths of a hit point, up to its
    /// full.
    fn add_hp(&mut self, i: usize, scaled: u32) {
        let max = self.whole_hp(i);
        self.hp[i] = (self.hp[i] + scaled).min(max);
    }

    /// Building slot `i` is mended by `hp` hit points, up to its full.
    pub(crate) fn mend(&mut self, i: usize, hp: u32) {
        self.add_hp(i, hp * HP_SCALE);
    }

    /// Building slot `i` loses `scaled` hit points (in 1/[`HP_SCALE`]),
    /// and falls at none.
    pub(crate) fn wear_down(&mut self, i: usize, scaled: u32, nav: &mut Nav, regs: &Regiments) {
        self.hp[i] = self.hp[i].saturating_sub(scaled);
        if self.hp[i] == 0 {
            self.fell(i);
            self.remove(i, nav, regs);
        }
    }

    /// Every standing building that `hit` picks loses `scaled` hit points
    /// (in 1/[`HP_SCALE`]); those left with none fall together. How many.
    pub(crate) fn wear_down_all(
        &mut self,
        scaled: u32,
        nav: &mut Nav,
        regs: &Regiments,
        hit: impl Fn(&Structures, usize) -> bool,
    ) -> usize {
        // (Allocates only once something falls.)
        let mut gone = Vec::new();
        for i in 0..self.hp.len() {
            if self.stands(i) && hit(self, i) {
                self.hp[i] = self.hp[i].saturating_sub(scaled);
                if self.hp[i] == 0 {
                    gone.push(i);
                }
            }
        }
        for &i in &gone {
            self.fell(i);
        }
        self.remove_all(&gone, nav, regs);
        gone.len()
    }

    /// One second of floods: each building but a bridge whose middle
    /// stands on floodplain the river has shut loses
    /// [`crate::rivers::DROWNED_PERCENT`] of its hit points, and falls at
    /// none.
    pub(crate) fn drown(
        &mut self,
        rivers: &crate::rivers::Rivers,
        nav: &mut Nav,
        regs: &Regiments,
    ) {
        // (Allocates only once something falls.)
        let mut gone = Vec::new();
        for i in 0..self.hp.len() {
            if !self.stands(i) || self.stats_of(i).is_deck() {
                continue;
            }
            let c = self.centre(i);
            if rivers.shuts(c.x.floor_int(), c.y.floor_int()) {
                let whole = self.whole_hp(i);
                let loss = (whole * crate::rivers::DROWNED_PERCENT / 100).max(1);
                self.hp[i] = self.hp[i].saturating_sub(loss);
                if self.hp[i] == 0 {
                    gone.push(i);
                }
            }
        }
        // All that fell this second come down together, leaving rubble.
        for &i in &gone {
            self.fallen.push(self.handle(i));
            self.rubble.push(self.footprint(i));
        }
        self.remove_all(&gone, nav, regs);
    }

    /// Building slot `i` loses `per_second` hit points a second; whether
    /// that wears it out. A worn-out building is left at its last hit point
    /// for the caller to take down.
    pub(crate) fn wear(&mut self, i: usize, per_second: u32) -> bool {
        let loss = per_second * HP_SCALE / TICKS_PER_SECOND;
        let out = self.hp[i] <= loss;
        self.hp[i] = if out { 1 } else { self.hp[i] - loss };
        out
    }

    /// Whether building slot `i` has a tier upgrade going on.
    pub(crate) fn upgrading(&self, i: usize) -> bool {
        self.upgrade_to[i].is_some()
    }

    /// Building slot `i`'s owner, if the building of generation
    /// `generation` still stands there.
    pub(crate) fn live_slot(&self, i: usize, generation: u16) -> Option<PlayerId> {
        (self.hp[i] > 0 && self.generation[i] == generation).then(|| self.owner[i])
    }

    /// What `owner`'s finished buildings add to their supply cap.
    pub(crate) fn supply_of(&self, owner: PlayerId) -> u32 {
        self.finished_of(owner)
            .map(|i| u32::from(self.stats_of(i).supply))
            .sum()
    }

    /// Whether a building of type `building` may stand with its north-west
    /// tile at `tile`, turned `turn` quarter turns: on the map, on ground
    /// regiments can walk (some of it, for a drawn line's), clear of other
    /// buildings (see `Nav::footing`),
    /// and with no regiment standing on it (none looked for without `regs`:
    /// for laying out what is built later) or node (`nodes`) within it.
    /// `spare` counts what stands on a tile that will be gone first:
    /// thicket, cleared first (docs/32-changing-land.md), and the wall tiles
    /// a gate replaces.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn check(
        &self,
        building: BuildingId,
        tile: (i32, i32),
        turn: u8,
        nav: &Nav,
        regs: Option<&Regiments>,
        nodes: &[FxVec2],
        spare: impl Fn(i32, i32) -> u8,
    ) -> Result<(), Refusal> {
        let b = self
            .buildings
            .get(building as usize)
            .ok_or(Refusal::Unknown)?;
        if turn >= TURNS {
            return Err(Refusal::Unknown);
        }
        let foot @ [_, _, w, d] = b.footprint(tile, turn);
        nav.footing(foot, b.flags & LINE != 0, spare)?;
        // No regiment's centre on ground it couldn't stand on once the
        // building is up.
        let margin = Fx::from_ratio(i32::from(CLEARANCE), CELLS_PER_TILE);
        let (lo, hi) = (
            FxVec2::from_ints(tile.0, tile.1) - FxVec2::new(margin, margin),
            FxVec2::from_ints(tile.0 + w, tile.1 + d) + FxVec2::new(margin, margin),
        );
        let near = |p: FxVec2| p.x > lo.x && p.y > lo.y && p.x < hi.x && p.y < hi.y;
        let crowded = regs.is_some_and(|regs| {
            (0..regs.alive.len()).any(|i| regs.alive[i] && near(regs.position[i]))
        });
        if crowded {
            Err(Refusal::Crowded)
        } else if nodes.iter().any(|&at| near(at)) {
            // Workers must be able to stand at it.
            Err(Refusal::Node)
        } else {
            Ok(())
        }
    }

    /// Put up a finished building for `owner`, turned `turn` quarter turns. `None` when the pool is
    /// full; the caller has checked [`Structures::check`].
    pub(crate) fn spawn(
        &mut self,
        owner: PlayerId,
        building: BuildingId,
        tile: (i32, i32),
        turn: u8,
        nav: &mut Nav,
        regs: &Regiments,
    ) -> Option<StructureHandle> {
        let i = self.take_slot(owner, building, tile, turn)?;
        // A bridge goes in as built too: `ground_up` swaps that for a deck.
        // (A ramp tile's ground is shut by its site already; `ground_up`
        // opens it.)
        if self.walls_ground(i) || self.stats_of(i).is_deck() {
            nav.set_built(self.footprint(i), true, regs);
        }
        self.ground_up(i);
        Some(self.handle(i))
    }

    /// Free building slots.
    pub(crate) fn free_slots(&self) -> usize {
        self.free.len()
    }

    /// Take a free slot for a finished building of `owner`'s, not yet in
    /// the walking grid. `None` when the pool is full.
    pub(crate) fn take_slot(
        &mut self,
        owner: PlayerId,
        building: BuildingId,
        tile: (i32, i32),
        turn: u8,
    ) -> Option<usize> {
        let index = self.free.pop()?;
        let i = index as usize;
        self.owner[i] = owner;
        self.building[i] = building;
        self.tile[i] = tile;
        self.turn[i] = turn;
        self.hp[i] = u32::from(self.buildings[building as usize].hp) * HP_SCALE;
        self.work_left[i] = 0;
        self.upgrade_to[i] = None;
        self.growing[i] = false;
        self.larvae[i] = Structures::whole_larvae(self.buildings[building as usize].flags);
        self.larva_clock[i] = 0;
        self.haste_left[i] = 0;
        self.haste_percent[i] = 0;
        self.repossessed[i] = u32::MAX;
        // A trap is hidden from all but its owner, fog or none.
        let stats = self.buildings[building as usize];
        self.traps += u32::from(stats.role == Role::Trap);
        self.seen[i] = if self.fog || stats.hidden() {
            1 << owner
        } else {
            u8::MAX
        };
        self.reload[i] = 0;
        self.focus[i] = None;
        self.tally[i] = 0;
        self.bell[i] = 0;
        self.silence[i] = 0;
        self.gate[i] = GateMode::Auto;
        self.gate_door[i] = Door::default();
        self.gate_hold[i] = 0;
        self.line[i] = [0; 4];
        self.drawing[i] = crate::drawn::NO_DRAWING;
        self.ashore[i] = false;
        self.moat[i] = 0;
        self.winched[i] = 0;
        self.gapped[i] = false;
        self.under_fire[i] = false;
        if self.buildings[building as usize].walked_through() {
            let at = self.walked_tiles.partition_point(|&(t, _)| t < tile);
            self.walked_tiles.insert(at, (tile, index));
        }
        Some(i)
    }

    /// Lay the foundation of a building for `owner`: it stands at
    /// [`FOUNDATION_PERCENT`] of its hit points until built. `None` when
    /// the pool is full; the caller has checked [`Structures::check`].
    pub(crate) fn found(
        &mut self,
        owner: PlayerId,
        building: BuildingId,
        tile: (i32, i32),
        turn: u8,
        nav: &mut Nav,
        regs: &Regiments,
    ) -> Option<StructureHandle> {
        let i = self.take_slot(owner, building, tile, turn)?;
        self.lay_foundation(i);
        if self.walls_ground(i) {
            nav.set_built(self.footprint(i), true, regs);
        }
        Some(self.handle(i))
    }

    /// Turn building slot `i`, just taken, into a foundation to build.
    pub(crate) fn lay_foundation(&mut self, i: usize) {
        let b = self.buildings[self.building[i] as usize];
        self.hp[i] = (u32::from(b.hp) * HP_SCALE * FOUNDATION_PERCENT / 100).max(1);
        self.work_full[i] = u32::from(b.build_ticks) * self.build_percent;
        self.work_left[i] = self.work_full[i];
        // A larvae building built from a foundation starts empty.
        self.larvae[i] = 0;
    }

    /// Start building slot `i`'s upgrade to building type `to`: a tier
    /// upgrade, which goes on by itself, or a drawn wall's next level,
    /// which builders work on as they build (see [`Structures::by_hand`]).
    pub(crate) fn start_upgrade(&mut self, i: usize, to: BuildingId) {
        let ticks = u32::from(self.buildings[to as usize].build_ticks);
        self.upgrade_to[i] = Some(to);
        self.upgrade_full[i] = if self.by_hand(i) {
            ticks * self.build_percent
        } else {
            self.tempo_ticks(ticks)
        };
        self.upgrade_left[i] = self.upgrade_full[i];
    }

    /// Whether building slot `i` is grown and cut off from its veins, so
    /// it doesn't grow.
    pub(crate) fn cut_off(&self, i: usize) -> bool {
        self.flags_of(i) & GROWN != 0 && !self.rooted(i)
    }

    /// Whether building slot `i`'s upgrade goes on only while builders
    /// work at it (see [`Structures::raised_by_hand`]).
    pub(crate) fn by_hand(&self, i: usize) -> bool {
        self.raised_by_hand(self.building[i])
    }

    /// Whether building type `b` goes up a level only while builders work
    /// at it: a drawn wall that isn't grown.
    pub fn raised_by_hand(&self, b: BuildingId) -> bool {
        let f = self.buildings.get(usize::from(b)).map_or(0, |s| s.flags);
        f & LINE != 0 && f & GROWN == 0
    }

    /// Building slot `i` gains hit points it never had, unlike mending's:
    /// a repossessor is paid for them too.
    fn raise(&mut self, i: usize, hp: u32) {
        self.hp[i] += hp;
        self.repossessed[i] = self.repossessed[i].saturating_add(hp);
    }

    /// Building slot `i`'s upgrade is done: it turns into its upgrade,
    /// keeping the damage it has taken.
    fn finish_upgrade(&mut self, i: usize) {
        let Some(to) = self.upgrade_to[i].take() else {
            return;
        };
        let gain = u32::from(self.buildings[to as usize].hp)
            .saturating_sub(u32::from(self.stats_of(i).hp));
        self.raise(i, gain * HP_SCALE);
        self.building[i] = to;
        self.restats = true;
    }

    /// What building slot `i` cost to start: a foundation's full price, or
    /// its upgrade's, while going on; `None` when there is nothing to call
    /// off. Calling it off stops it.
    pub(crate) fn call_off(
        &mut self,
        i: usize,
        nav: &mut Nav,
        regs: &Regiments,
    ) -> Option<(u32, u32)> {
        let cost = |b: &BuildingStats| (u32::from(b.cost_grub), u32::from(b.cost_marrow));
        if let Some(to) = self.upgrade_to[i].take() {
            return Some(cost(&self.buildings[to as usize]));
        }
        if self.finished(i) {
            return None;
        }
        let paid = cost(self.stats_of(i));
        self.remove(i, nav, regs);
        Some(paid)
    }

    /// Take a building off the field; its ground is free again.
    pub(crate) fn despawn(&mut self, h: StructureHandle, nav: &mut Nav, regs: &Regiments) -> bool {
        let Some(i) = self.resolve(h) else {
            return false;
        };
        self.remove(i, nav, regs);
        true
    }

    /// Take every building in `all` away at once (a player put out of the
    /// match), freeing their ground together: much cheaper than one by one.
    pub(crate) fn despawn_all(&mut self, all: &[StructureHandle], nav: &mut Nav, regs: &Regiments) {
        let slots: Vec<usize> = all.iter().filter_map(|&h| self.resolve(h)).collect();
        self.take_off(&slots, false, nav, regs);
    }

    /// [`Structures::remove`] for every slot in `slots` at once (the wall
    /// tiles a gate replaces), freeing their ground together.
    pub(crate) fn remove_all(&mut self, slots: &[usize], nav: &mut Nav, regs: &Regiments) {
        self.take_off(slots, true, nav, regs);
    }

    /// Free every slot in `slots`, their ground together; with `hand_on`,
    /// builders on their way to an unfinished wall tile among them go on
    /// to the next (see [`Structures::hand_on_wall`]).
    fn take_off(&mut self, slots: &[usize], hand_on: bool, nav: &mut Nav, regs: &Regiments) {
        if slots.is_empty() {
            return;
        }
        for &i in slots {
            self.shut_door(i, nav, regs);
        }
        let feet: Vec<[i32; 4]> = (slots.iter())
            .filter(|&&i| self.walls_ground(i))
            .map(|&i| self.footprint(i))
            .collect();
        let water = slots.iter().any(|&i| self.full(i));
        // One by one, so a builder handed on to another of them is handed
        // on again.
        for &i in slots {
            if hand_on {
                self.hand_on_wall(i, regs);
            }
            self.ground_down(i);
            self.free_slot(i);
        }
        nav.freeing(water, |nav| nav.set_built_all(&feet, false, regs));
    }

    /// Free building slot `i` (standing, or just brought to nothing).
    pub(crate) fn remove(&mut self, i: usize, nav: &mut Nav, regs: &Regiments) {
        self.hand_on_wall(i, regs);
        self.shut_door(i, nav, regs);
        if self.walls_ground(i) {
            let foot = self.footprint(i);
            nav.freeing(self.full(i), |nav| nav.set_built(foot, false, regs));
        }
        self.ground_down(i);
        self.free_slot(i);
    }

    /// Whether building slot `i` is a tower (it has an attack).
    pub(crate) fn is_tower(&self, i: usize) -> bool {
        self.stats_of(i).attack.is_some()
    }

    /// Building slot `i`, about to come down, is a tile of a wall with work
    /// left (see [`Structures::wall_work_left`]): those on their way to build it go on to the next tile of the
    /// wall instead (see [`Structures::next_wall_tile`]), so one tile called
    /// off or knocked down doesn't leave the rest standing unbuilt.
    fn hand_on_wall(&mut self, i: usize, regs: &Regiments) {
        if !self.is_line(i) || !self.wall_work_left(i) {
            return;
        }
        let Some(next) = self.next_wall_tile(self.owner[i], i) else {
            return;
        };
        let (here, next) = (self.handle(i), self.handle(next));
        for r in 0..self.siege.len() {
            if self.work[r] == Work::Build && self.siege_of(regs, r) == Some(here) {
                self.siege[r] = Some(next);
                self.siege_clock[r] = 0;
                self.siege_gap[r] = Fx::MAX;
                self.siege_stalls[r] = 0;
            }
        }
    }

    /// Mark slot `i` free, its ground already given back.
    fn free_slot(&mut self, i: usize) {
        self.keep_in_mind(i);
        self.traps -= u32::from(self.stats_of(i).role == Role::Trap);
        if self.stats_of(i).walked_through() {
            self.walked_tiles.retain(|&(_, s)| s as usize != i);
        }
        self.generation[i] = self.generation[i].wrapping_add(1);
        self.hp[i] = 0;
        self.work_left[i] = 0;
        self.upgrade_to[i] = None;
        self.free.push(i as u32);
    }

    /// Order regiment slot `r` to attack building `target`. The caller has
    /// checked the regiment is the issuer's and the building an enemy's.
    pub(crate) fn besiege(&mut self, regs: &mut Regiments, r: usize, target: StructureHandle) {
        self.send(regs, r, target, Work::Attack);
    }

    /// Send regiment slot `r` to building `target` to do `work` there. The
    /// caller has checked the regiment is the issuer's, and the building an
    /// enemy's to attack or the issuer's own to build.
    pub(crate) fn send(
        &mut self,
        regs: &mut Regiments,
        r: usize,
        target: StructureHandle,
        work: Work,
    ) {
        // Whatever it was doing, it stops to see to this.
        regs.halt(r);
        self.work[r] = work;
        self.siege[r] = Some(target);
        // A Corpse Flinger's kills stay with it, not with the slot.
        if self.siege_gen[r] != regs.generation[r] {
            self.flung[r] = 0;
        }
        self.siege_gen[r] = regs.generation[r];
        self.siege_clock[r] = 0;
        self.siege_gap[r] = Fx::MAX;
        self.siege_stalls[r] = 0;
        self.seeking[r] = false;
    }

    /// Regiment slot `r` was given another order: it leaves off attacking.
    pub(crate) fn stop(&mut self, r: usize) {
        self.siege[r] = None;
    }

    /// The building regiment slot `r` was sent to, and what to do there.
    pub(crate) fn job_of(&self, regs: &Regiments, r: usize) -> Option<(StructureHandle, Work)> {
        Some((self.siege_of(regs, r)?, self.work[r]))
    }

    /// The building regiment slot `r` was sent to, if any (and if both
    /// still stand, or its side doesn't know the building is gone).
    pub(crate) fn siege_of(&self, regs: &Regiments, r: usize) -> Option<StructureHandle> {
        self.siege[r].filter(|&s| {
            regs.alive[r]
                && regs.generation[r] == self.siege_gen[r]
                && (self.resolve(s).is_some() || self.remembers(regs.owner[r], s))
        })
    }

    /// Regiment slot `r` is on its way to building `target`, which is gone
    /// without its side knowing: it goes right up to where it stood, as to
    /// one that stands. It stops when its side sees the spot (see
    /// [`crate::remembered`]), and there at the latest.
    fn go_and_see(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        r: usize,
        target: StructureHandle,
    ) {
        // Whoever watched it go learns so at the end of this tick.
        if self.remembered.just_gone(target) {
            return;
        }
        let owner = regs.owner[r];
        let Some(v) = self.recall(owner, target) else {
            self.siege[r] = None;
            return;
        };
        self.seeking[r] = true;
        let way = Approach::of(regs, &units[usize::from(regs.unit[r])], r, v.footprint());
        if way.gap > way.reach() {
            if regs.target[r].is_none() {
                self.close_in(regs, r, &way);
            }
            return;
        }
        way.arrive(regs, r);
        self.found_gone(owner, target);
        self.siege[r] = None;
    }

    /// One tick of regiments attacking buildings: close in, then hit.
    pub(crate) fn update(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        kinds: &[ConquestUnit],
        nav: &mut Nav,
        air: crate::Air,
    ) {
        self.fallen.clear();
        self.seized.clear();
        self.struck.clear();
        self.consumed.clear();
        self.climbed.clear();
        self.twisted.clear();
        self.sprung.clear();
        self.upgrades();
        self.crew.fill(0);
        // A building that used up its worker grows as one builder would
        // build it; a grown wall only while its veins reach it.
        for s in 0..self.hp.len() {
            if self.hp[s] > 0 && self.growing(s) && !self.cut_off(s) {
                self.build(s, 1);
            }
        }
        let in_siege = self.in_siege();
        for r in 0..self.siege.len() {
            let Some(target) = self.siege_of(regs, r) else {
                // No order, or the building or the regiment is gone.
                let same = regs.alive[r] && regs.generation[r] == self.siege_gen[r];
                if self.siege[r].is_some() && self.seeking[r] && same {
                    // Its side has just seen that there is nothing there.
                    regs.halt(r);
                }
                self.siege[r] = None;
                continue;
            };
            if regs.morale_state[r].broken() {
                self.siege[r] = None;
                continue;
            }
            // Fighting a regiment comes first.
            if regs.engaged[r].is_some() {
                continue;
            }
            // A hasted regiment strikes buildings faster too; one a Singing
            // Wall slows, half as fast.
            if !crate::twists::sung_rest(regs.sung_left[r]) {
                self.siege_clock[r] = self.siege_clock[r].saturating_sub(regs.steps(r));
            }
            // Standing (in reach or not) until its next blow or try.
            if self.siege_clock[r] > 0 && regs.target[r].is_none() {
                continue;
            }
            if self.resolve(target).is_none() {
                self.go_and_see(regs, units, r, target);
                continue;
            }
            let s = target.index as usize;
            let unit = &units[regs.unit[r] as usize];
            let kind = kinds.get(usize::from(regs.unit[r]));
            let way = Approach::of(regs, unit, r, self.footprint(s));
            let building = self.work[r] == Work::Build;
            let attacking = self.work[r] == Work::Attack;
            let reach = if unit.range > Fx::ZERO && attacking {
                // Archers' range, as the sky lets them shoot.
                air.sight(unit.range)
            } else {
                way.reach()
            };
            // In a Siege a wall-breaker can't hit a building this near: it
            // backs off to shoot (see `siege_kit`).
            let breaker_engine = kind.is_some_and(|k| k.engine == Some(Engine::Breaker));
            // One whose sight (night, fog) cuts its reach inside that can't
            // shoot at all: it waits out of the way rather than going in and
            // backing off again.
            let too_near = Fx::from_int(BREAKER_MIN_TILES);
            let stand = too_near + Fx::from_int(2);
            let blind = reach < stand;
            if attacking && breaker_engine && in_siege && (way.gap < too_near || blind) {
                if regs.target[r].is_none() {
                    if way.gap < too_near {
                        way.stand_off(regs, r, stand);
                    }
                    self.siege_clock[r] = RETRY_TICKS;
                }
                continue;
            }
            if way.gap > reach {
                // Close in, unless already on the way.
                if regs.target[r].is_none() {
                    self.close_in(regs, r, &way);
                }
                continue;
            }
            way.arrive(regs, r);
            if matches!(self.work[r], Work::Man | Work::Climb) {
                // At the foot of the wall: it climbs (see `crate::manning`).
                self.climbed.push(regs.handle(r));
                self.siege[r] = None;
                continue;
            }
            if building
                && kinds
                    .get(usize::from(regs.unit[r]))
                    .is_some_and(|k| k.consumed)
                && !self.stats_of(s).spares_builder()
            {
                // Used up to start it growing, if nothing has yet (a bridge
                // or field work is built by hand, so a Gnawer can carry one
                // across).
                if !self.finished(s) && !self.growing(s) {
                    self.growing[s] = true;
                    let worker = regs.handle(r);
                    self.consumed.push((worker, target));
                    regs.despawn(worker);
                }
                self.siege[r] = None;
                continue;
            }
            if building {
                // A hasted building or builder builds faster (see
                // [`crate::powers`]).
                if !self.build(s, u32::from(regs.steps(r))) {
                    // Built and whole: its work is done, but for a wall,
                    // whose builder goes on to the next tile of it.
                    let next = (self.is_line(s))
                        .then(|| self.next_wall_tile(self.owner[s], s))
                        .flatten();
                    match next {
                        Some(next) => {
                            let next = self.handle(next);
                            self.send(regs, r, next, Work::Build);
                        }
                        None => self.siege[r] = None,
                    }
                }
                continue;
            }
            if self.siege_clock[r] > 0 {
                continue;
            }
            let breaker = kind.map_or(Breaker::Regiment, |k| k.breaker);
            let unpaid = self.hp[s].min(self.repossessed[s]);
            let dealt = self.blow(regs, kinds, unit, breaker, r, s);
            if unit.has(crate::tricks::REPOSSESS) {
                let stats = self.stats_of(s);
                // What was mended since pays nobody twice.
                let taken = u64::from(unpaid.saturating_sub(self.hp[s]));
                let full = u64::from(u32::from(stats.hp) * HP_SCALE).max(1);
                regs.repossess(r, taken * u64::from(stats.cost_grub), full);
                self.repossessed[s] = unpaid.min(self.hp[s]);
            }
            self.struck.push((target, regs.handle(r)));
            if self.hp[s] > 0 {
                // A wall still standing answers the blow.
                self.twist_blow(regs, r, s, unit.range > Fx::ZERO);
            }
            // A Spitting Gorge's hits leave acid (see `siege_kit`).
            if in_siege && kind.is_some_and(|k| k.kit_twist == KitTwist::Acid) {
                let at = nearest_point(self.footprint(s), regs.position[r]);
                self.lay_pool(regs.owner[r], true, at);
            }
            // In a Siege an engine's blow on a wall spreads along it (see
            // `siege_kit`).
            if in_siege && breaker.is_engine() {
                let half = kind.is_some_and(|k| k.kit_twist == KitTwist::SpreadsHalf);
                let percent = if half {
                    SPREAD_HALF_PERCENT
                } else {
                    SPREAD_PERCENT
                };
                self.spread_blow(s, dealt * percent / 100, nav, regs, r);
            }
            if self.hp[s] == 0 {
                self.bring_down(s, nav, regs, r);
                self.siege[r] = None;
            }
        }
    }

    /// One builder's tick on building slot `s`, doing `steps` ticks' work
    /// (more when hasted): build it, or once it is up, mend it. Returns
    /// false when there is nothing left to do (or the crew is full, which
    /// the builder waits out).
    fn build(&mut self, s: usize, steps: u32) -> bool {
        let steps = steps + self.steps(s) - 1;
        let max = u32::from(self.stats_of(s).hp) * HP_SCALE;
        if self.crew[s] >= CREW {
            return true;
        }
        let hand = if self.crew[s] == 0 {
            FIRST_HAND
        } else {
            OTHER_HAND
        };
        // With an enemy close by, a wall goes up slowly.
        let pace = if self.under_fire[s] {
            crate::breaches::UNDER_FIRE_PERCENT
        } else {
            100
        };
        if self.finished(s) && self.upgrade_to[s].is_some() && self.by_hand(s) {
            // A drawn wall going up a level: the builders raise it.
            self.crew[s] += 1;
            self.upgrade_left[s] = self.upgrade_left[s].saturating_sub(hand * steps);
            if self.upgrade_left[s] == 0 {
                self.finish_upgrade(s);
            }
            return true;
        }
        if self.finished(s) {
            if self.hp[s] >= max {
                return false;
            }
            self.crew[s] += 1;
            self.heal(s, REPAIR_HP * pace / 100);
            return true;
        }
        self.crew[s] += 1;
        let hand = hand * pace / 100;
        // Hit points rise with the work done, from the foundation's to
        // full, so damage taken while building stays taken.
        let full = u64::from(self.work_full[s].max(1));
        let rise = u64::from(max) * u64::from(100 - FOUNDATION_PERCENT) / 100;
        let risen = |left: u32| (rise * (full - u64::from(left)) / full) as u32;
        let before = risen(self.work_left[s]);
        self.work_left[s] = self.work_left[s].saturating_sub(hand * steps);
        let gain = (risen(self.work_left[s]) - before).min(max.saturating_sub(self.hp[s]));
        self.raise(s, gain);
        if self.work_left[s] == 0 {
            // A bridge's deck opens, a field work starts working.
            self.ground_up(s);
        }
        true
    }

    /// Tier upgrades (and grown walls' levels) go on by themselves; a
    /// drawn wall's level goes on only as builders work it (see
    /// [`Structures::build`]).
    fn upgrades(&mut self) {
        for i in 0..self.hp.len() {
            if self.hp[i] == 0 || self.upgrade_to[i].is_none() || self.by_hand(i) {
                continue;
            }
            if self.cut_off(i) {
                // A grown wall cut off from its veins stops growing.
                continue;
            }
            self.upgrade_left[i] = self.upgrade_left[i].saturating_sub(self.steps(i));
            if self.upgrade_left[i] == 0 {
                self.finish_upgrade(i);
            }
        }
    }

    /// Send regiment slot `r` up to its building (see [`Approach::walk`]).
    /// After [`STALLS`] tries in a row that brought it no nearer (no way
    /// there), it gives up.
    fn close_in(&mut self, regs: &mut Regiments, r: usize, way: &Approach) {
        let gap = way.gap;
        if gap >= self.siege_gap[r] {
            self.siege_stalls[r] += 1;
            if self.siege_stalls[r] >= STALLS {
                self.siege[r] = None;
                return;
            }
        } else {
            self.siege_stalls[r] = 0;
        }
        self.siege_gap[r] = gap;
        way.walk(regs, r);
        self.siege_clock[r] = RETRY_TICKS;
    }

    /// Building slot `s` falls to regiment slot `by`'s blows, whose side
    /// knows it, seen or not: down it comes, leaving rubble (in a
    /// Siege a wall's or gate's spreads round the breach, see
    /// [`crate::siege_kit`]).
    fn bring_down(&mut self, s: usize, nav: &mut Nav, regs: &Regiments, by: usize) {
        let h = self.handle(s);
        self.fell(s);
        let [x, y, w, d] = self.footprint(s);
        let breach = self.in_siege() && self.wall_piece(s);
        let n = if breach { BREACH_RUBBLE_TILES } else { 0 };
        // (A channel filled in leaves firm ground.)
        if !self.stats_of(s).is_channel() {
            self.rubble.push([x - n, y - n, w + 2 * n, d + 2 * n]);
        }
        self.remove(s, nav, regs);
        self.found_gone(regs.owner[by], h);
    }

    /// `damage` (scaled) spreads from wall slot `s`, struck by an engine,
    /// to each wall tile of its side touching it, at most two, nearest
    /// first (see [`crate::siege_kit`]); one it leaves at none falls. Regiment
    /// slot `r` struck.
    fn spread_blow(&mut self, s: usize, damage: u64, nav: &mut Nav, regs: &Regiments, r: usize) {
        if damage == 0 || self.stats_of(s).role != Role::Wall {
            return;
        }
        let (foot, owner, centre) = (self.footprint(s), self.owner_of(s), self.centre(s));
        let mut near: Vec<(i64, usize)> = self
            .standing()
            .filter(|&j| {
                j != s
                    && self.stats_of(j).role == Role::Wall
                    && self.shares(self.owner_of(j), owner)
                    && foot_reaches(self.footprint(j), foot, 0)
            })
            .map(|j| ((self.centre(j) - centre).length_sq_raw() as i64, j))
            .collect();
        near.sort_unstable();
        for (_, j) in near.into_iter().take(SPREAD_TILES) {
            self.hp[j] = self.hp[j].saturating_sub(u32::try_from(damage).unwrap_or(u32::MAX));
            if self.hp[j] == 0 {
                self.bring_down(j, nav, regs, r);
            }
        }
    }

    /// Whether gate slot `s` is braced: shut to its enemies, with a foot
    /// regiment of its side (one that mans walls) standing in its gateway,
    /// steady and on the ground (see [`crate::siege_kit`]).
    fn braced(&self, regs: &Regiments, kinds: &[ConquestUnit], s: usize) -> bool {
        if !self.is_gate(s) || self.gate_door[s].others {
            return false;
        }
        let (foot, owner) = (self.footprint(s), self.owner_of(s));
        (0..regs.alive.len()).any(|r| {
            regs.alive[r]
                && !regs.on_wall[r]
                && !regs.morale_state[r].broken()
                && self.shares(owner, regs.owner[r])
                && kinds
                    .get(usize::from(regs.unit[r]))
                    .is_some_and(|k| k.mans_walls)
                && crate::veins::within(foot, regs.position[r], BRACE_TILES)
        })
    }

    /// Regiment slot `r` (of type `unit`) strikes building slot `s`: a
    /// volley each reload, or its front rank's blows once a second. The
    /// blow's damage (scaled), even past what the building had left.
    fn blow(
        &mut self,
        regs: &Regiments,
        kinds: &[ConquestUnit],
        unit: &UnitStats,
        breaker: Breaker,
        r: usize,
        s: usize,
    ) -> u64 {
        let (base, every) = if unit.range > Fx::ZERO {
            (
                u64::from(regs.models[r]) * u64::from(unit.missile_damage) * u64::from(HP_SCALE),
                unit.reload_ticks.max(1),
            )
        } else {
            // As against regiments: who can reach, and room to swing.
            (
                unit.front_fighters_percent(regs.files[r], regs.models[r])
                    * u64::from(unit.melee_damage)
                    * unit.weapon_room_percent(regs.formation[r])
                    / 100,
                TICKS_PER_SECOND as u16,
            )
        };
        self.siege_clock[r] = every;
        let armour = self.buildings[self.building[s] as usize].armour;
        let mut damage = base * u64::from(breaker.percent(armour)) / 100;
        if unit.has(crate::tricks::SONIC_BEAM) {
            damage = damage * crate::tricks::SONIC_PERCENT / 100;
        }
        damage = damage * regs.lore_of(r).on_walls() / 100;
        // A walled town's buildings stand up better to ordinary regiments.
        if breaker == Breaker::Regiment && self.towns.inside_at(self.owner[s], self.centre(s)) {
            damage = damage * crate::towns::SHELTERED_PERCENT / 100;
        }
        // In a Siege a gate braced from behind stands up better.
        if self.in_siege() && self.braced(regs, kinds, s) {
            damage = damage * BRACED_PERCENT / 100;
        }
        self.hp[s] = self.hp[s].saturating_sub(u32::try_from(damage).unwrap_or(u32::MAX));
        damage
    }

    pub(crate) fn hash_into(&self, regs: &Regiments, h: &mut StateHasher) {
        h.u32(self.buildings.len() as u32);
        self.towns.hash_into(h);
        for b in &self.buildings {
            b.hash_into(h);
        }
        for i in 0..self.hp.len() {
            h.u16(self.generation[i]);
            h.u32(self.hp[i]);
            if self.hp[i] == 0 {
                continue;
            }
            h.u8(self.owner[i]);
            h.u16(self.building[i]);
            h.i32(self.tile[i].0);
            h.i32(self.tile[i].1);
            h.u8(self.turn[i]);
            h.u32(self.work_left[i]);
            if self.work_left[i] > 0 {
                h.u32(self.work_full[i]);
                h.u8(u8::from(self.growing[i]));
            }
            h.u8(self.seen[i]);
            if self.is_line(i) {
                self.line[i].iter().for_each(|&v| h.u16(v as u16));
                h.u32(self.drawing[i]);
                h.u8(u8::from(self.ashore[i])
                    | self.moat[i] << 1
                    | u8::from(self.gapped[i]) << 4
                    | u8::from(self.under_fire[i]) << 5);
            }
            if self.stats_of(i).flags & LARVAE != 0 {
                h.u8(self.larvae[i]);
                h.u32(self.larva_clock[i]);
            }
            if let Some(to) = self.upgrade_to[i] {
                h.u16(to);
                h.u32(self.upgrade_left[i]);
                h.u32(self.upgrade_full[i]);
            }
            h.u16(self.haste_left[i]);
            if self.haste_left[i] > 0 {
                h.u8(self.haste_percent[i]);
            }
            if self.repossessed[i] != u32::MAX {
                h.u32(self.repossessed[i]);
            }
            if self.stats_of(i).attack.is_some() {
                self.hash_tower(i, h);
            }
            if self.is_door(i) || self.gapped[i] {
                self.hash_gate(i, h);
            }
        }
        h.u32(self.build_percent);
        // (Only a Siege with ramp sites has any.)
        if !self.ramp_sites.is_empty() {
            h.u8(self.ramp_sites.len() as u8);
            self.ramp_sites.iter().for_each(|r| r.hash_into(h));
        }
        self.drawings.hash_into(h);
        for &r in &self.resonance {
            h.u32(r);
        }
        for &s in &self.symphony_left {
            h.u16(s);
        }
        self.hash_pools(h);
        self.remembered.hash_into(h);
        for r in 0..self.siege.len() {
            match self.siege_of(regs, r) {
                Some(s) => {
                    h.u8(1 + self.work[r] as u8);
                    h.u32(s.index);
                    h.u16(s.generation);
                    h.u16(self.siege_clock[r]);
                    h.i32(self.siege_gap[r].raw());
                    h.u8(self.siege_stalls[r]);
                    // (Only ever set in fog of war.)
                    if self.seeking[r] {
                        h.u8(1);
                    }
                }
                None => h.u8(0),
            }
            // Kept past its siege (only a Corpse Flinger's is ever set).
            if self.flung[r] > 0 {
                h.u8(self.flung[r]);
            }
        }
    }
}
