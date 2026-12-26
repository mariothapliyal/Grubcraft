//! Siege (docs/48-siege.md): a war over one piece of land. One side, the
//! defenders, holds it with the map's walls, gates, towers and forts; the
//! other, the attackers, has come to take it. Siege runs on the Conquest
//! world (buildings, training, tiers, upkeep) with these differences:
//!
//! - **The war chest.** Nobody gathers: every player is paid
//!   [`CHEST_GRUB_PER_MIN`] Grub and [`CHEST_MARROW_PER_MIN`] Marrow a
//!   minute, every [`PAY_SECS`] seconds, the attackers
//!   [`SiegeSetup::attacker_percent`] of that, and every holding pays its
//!   holder [`HOLDING_GRUB_PER_MIN`] and [`HOLDING_MARROW_PER_MIN`] on top.
//!   Grub is cut by upkeep as gathered Grub is.
//! - **The stores.** The defenders are shut in: their chest and supply cap
//!   run down evenly to [`STORES_LEAST_PERCENT`] over the starting clock.
//! - **Holdings** (the map's objectives) are taken as a Shrine is: a side's
//!   standing regiments within [`TAKE_TILES`] for [`TAKE_SECS`] seconds,
//!   with no hostile regiment as near; regiments up on a walkway don't
//!   count. A holding raises its holder's supply cap by
//!   [`SUPPLY_PER_HOLDING`] (from [`SUPPLY_BASE`] up to [`SUPPLY_MAX`],
//!   an attacker's cap times [`SiegeSetup::attacker_percent`] as its chest
//!   is; housing doesn't count in a Siege). When the attackers take one, every
//!   defending regiment loses [`LOST_GROUND_MORALE`] morale, and the first
//!   time they take one that adds time the clock runs [`ADD_SECS`] longer.
//! - **The last objective.** Attackers holding it (taken, then held) for
//!   [`KEEP_HOLD_SECS`] win ([`Win::Keep`]). A hostile regiment there pauses
//!   the hold rather than starting it again; the defenders retaking it
//!   does start it again.
//! - **Acts fall.** Once the attackers hold ground of an act and the
//!   defenders none of it (nor of those before it), it is the attackers'
//!   for good ([`Holding::locked`]), with what nobody held of it: the
//!   defenders can't retake it. Their broken regiments rally and none of
//!   theirs can rout for [`FALL_BACK_SECS`], to fall back in good order. The
//!   act of the last objective never falls: the hold there decides it.
//! - **The clock.** When it runs out, the defenders win ([`Win::Clock`]),
//!   unless the attackers are in the last objective: then the match goes on
//!   while they are, [`EXTRA_SECS`] at most.
//! - **The war council** ([`crate::council`]): the great moves each side
//!   buys from its chest.
//!   Annihilation still ends the match either way.
//! - **Works.** The map's fortifications are laid finished, at their hit
//!   points, when the match is made ([`SiegeSetup::works`]), and every
//!   defending player shares them: anyone of the defenders mans their walls,
//!   sets their gates and counts as inside their town.
//! - **No new main buildings,** except an attacker's at a forward camp
//!   (within [`FORWARD_CAMP_TILES`] of a holding it holds); at most
//!   [`TOWER_CAP`] towers laid by each player; no gathering, trade, hamlets,
//!   ransom or execution; and the Concord's permanent raised dead take
//!   [`BOUND_SUPPLY`] supply.
//!
//! - **Story beats** ([`crate::siege_beats`]): a beacon the defenders
//!   light once while they hold it, bringing a relief army in later; a
//!   hidden way shut to everyone until the attackers hold the hut beside
//!   it; and a dam whose holding, not its owner, works the spillway.
//!
//! Decided once a second, everything reserved when the match is made and
//! hashed.

use alloc::vec::Vec;
use gc_fixed::FxVec2;

use crate::events::{Event, owner_bit};
use crate::generals::near;
use crate::hash::StateHasher;
use crate::structures::{BuildingId, Role, footprint_centre};
use crate::verdict::{Verdict, Win, parties};
use crate::{Command, MAX_PARTIES, PlayerCommand, PlayerId, TICKS_PER_SECOND};

/// What every player is paid a minute, before the attackers' share.
pub const CHEST_GRUB_PER_MIN: u32 = 3000;
pub const CHEST_MARROW_PER_MIN: u32 = 600;
/// What each player starts with in store.
pub const START_STORE: (u32, u32) = (5000, 1500);
/// The attackers' share of the chest, in percent of the defenders', unless
/// the map says otherwise.
pub const ATTACKER_PERCENT: u32 = 130;
/// How often the chest pays, seconds.
pub const PAY_SECS: u32 = 5;
/// The defenders are shut in: their stores run down evenly from full to
/// this many percent over the clock the match started with, and stay there.
/// Their chest and their supply cap are this share of what they were.
pub const STORES_LEAST_PERCENT: u32 = 65;
/// What each holding pays its holder a minute, on top.
pub const HOLDING_GRUB_PER_MIN: u32 = 200;
pub const HOLDING_MARROW_PER_MIN: u32 = 50;
/// The supply cap in a Siege: where it starts, what each holding held adds,
/// and the most it can be.
pub const SUPPLY_BASE: u32 = 120;
pub const SUPPLY_PER_HOLDING: u32 = 10;
pub const SUPPLY_MAX: u32 = 180;
/// Regiments this near a holding take or contest it, tiles.
pub const TAKE_TILES: i32 = crate::shrines::CAPTURE_TILES;
/// How long a side must stand at a holding to take it, seconds.
pub const TAKE_SECS: u8 = crate::shrines::CAPTURE_SECS;
/// What every defending regiment loses, in whole points, when the attackers
/// take a holding.
pub const LOST_GROUND_MORALE: i16 = 10;
/// How much longer the clock runs the first time the attackers take a
/// holding that adds time, seconds.
pub const ADD_SECS: u32 = 180;
/// How long after an act falls no defending regiment can rout, seconds.
pub const FALL_BACK_SECS: u32 = 20;
/// The longest a match goes on past its clock with the attackers in the
/// last objective, seconds.
pub const EXTRA_SECS: u32 = 300;
/// How long the attackers must hold the last objective to win, seconds.
pub const KEEP_HOLD_SECS: u32 = 120;
/// An attacker may lay a main building this near a holding it holds.
pub const FORWARD_CAMP_TILES: i32 = 16;
/// The most towers each player may lay in a Siege, beyond the map's own.
pub const TOWER_CAP: u8 = 12;
/// What a permanent regiment that otherwise takes no supply (the Concord's
/// Indentured dead) takes in a Siege.
pub const BOUND_SUPPLY: u32 = 3;
/// The most holdings a map may have.
pub const MAX_HOLDINGS: usize = 16;
/// The most beacons, hidden ways, dams and relief regiments a map may have.
pub const MAX_BEACONS: usize = 4;
pub const MAX_WAYS: usize = 4;
pub const MAX_DAMS: usize = 4;
pub const MAX_RELIEF: usize = 48;
/// The most points on a relief army's road.
pub const ROAD_POINTS: usize = 5;
/// How long after a beacon is lit its relief army comes, seconds, unless
/// the map says otherwise.
pub const BEACON_DELAY_SECS: u32 = 360;
/// How long the attackers must hold a hut, once taken, before its hidden
/// way opens, seconds: with the taking, 30 in all.
pub const HUT_HOLD_SECS: u32 = 10;

/// The most works and wall lines a recording keeps (the sim lays whatever
/// fits its pool).
pub const MAX_WORKS: usize = 2048;
pub const MAX_LINES: usize = 1024;

/// What a holding is, beyond ground fought over (docs/48, "Story beats").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HoldingKind {
    /// Ground: it pays its holder, raises their supply, and its taking by
    /// the attackers shakes the defenders.
    #[default]
    Ground,
    /// A beacon: ground too, and while the defenders hold it one of them
    /// may light it once (see [`BeaconSetup`]).
    Beacon,
    /// The hut by hidden way `way` (an index into [`SiegeSetup::ways`]):
    /// it pays nothing, raises no supply and shakes nobody, and the way
    /// opens once the attackers have held it [`HUT_HOLD_SECS`].
    Hut { way: u8 },
    /// Ground by the dam [`SiegeSetup::dams`] lays as its `dam`th: whoever
    /// holds it, and nobody else, works the dam's spillway.
    Dam { dam: u8 },
}

impl HoldingKind {
    /// Whether it counts as ground: pays, raises supply, shakes the
    /// defenders when taken and runs the clock longer.
    pub fn is_ground(self) -> bool {
        !matches!(self, HoldingKind::Hut { .. })
    }
}

/// A holding as the map writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldingSetup {
    pub at: FxVec2,
    /// Its act, 1 to 3 (the story's order; any holding can be taken any
    /// time).
    pub act: u8,
    /// Whether this is the last objective.
    pub last: bool,
    /// Whether the attackers' first taking of it runs the clock longer.
    pub adds_time: bool,
    /// Who holds it at the start (a defender), if anyone.
    pub holder: Option<PlayerId>,
    pub kind: HoldingKind,
}

/// A beacon (docs/48, "Story beats"): holding `holding`, while a defender
/// holds it, may be lit once by any defender; `delay_ticks` later, and not
/// before the day's `hour` if set, that defender's relief army
/// ([`ReliefSetup`]) comes in at `from` and marches the `road` (its first
/// `road_len` points), fighting what it meets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BeaconSetup {
    pub holding: u8,
    pub from: FxVec2,
    pub road: [FxVec2; ROAD_POINTS],
    pub road_len: u8,
    pub delay_ticks: u32,
    pub hour: Option<u8>,
}

/// One regiment of a beacon's relief army: it comes for `owner`, a
/// defender, if they are the one who lit beacon `beacon`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReliefSetup {
    pub beacon: u8,
    pub owner: PlayerId,
    pub unit: crate::UnitId,
}

/// The most points a hidden way's track bends through.
pub const WAY_POINTS: usize = 8;

/// A hidden way: the tiles along the track through its first `len`
/// `points` (2 at least), `width` across, shut to everyone until the
/// attackers find it by holding its hut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaySetup {
    pub points: [(i16, i16); WAY_POINTS],
    pub len: u8,
    pub width: u8,
}

impl WaySetup {
    /// A straight way from `from` to `to`.
    pub fn straight(from: (i16, i16), to: (i16, i16), width: u8) -> WaySetup {
        let mut points = [(0, 0); WAY_POINTS];
        (points[0], points[1]) = (from, to);
        WaySetup {
            points,
            len: 2,
            width,
        }
    }

    /// Its track's points.
    pub fn track(&self) -> &[(i16, i16)] {
        &self.points[..usize::from(self.len).min(WAY_POINTS)]
    }

    /// The tiles it shuts on a map `tiles` across: each leg's band `width`
    /// tiles across, as drawn lines' are, in runs along each row.
    pub fn boxes(&self, tiles: u32) -> Vec<[i32; 4]> {
        let on = |v: i32| (0..tiles as i32).contains(&v);
        let band = self.track().windows(2).flat_map(|leg| {
            let ends = (crate::tile(leg[0]), crate::tile(leg[1]));
            crate::drawn::DrawnPath::straight(ends.0, ends.1)
                .curve()
                .band(self.width.max(1))
        });
        let mut rows: Vec<(i32, i32)> = band
            .filter(|&(x, y)| on(x) && on(y))
            .map(|(x, y)| (y, x))
            .collect();
        rows.sort_unstable();
        rows.dedup();
        crate::flood::runs_of(&rows)
    }
}

/// A finished dam the map lays across a river: building `building` (a
/// dam) from `from` to `to`, `width` tiles thick, for `owner`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamSetup {
    pub building: BuildingId,
    pub from: (i16, i16),
    pub to: (i16, i16),
    pub width: u8,
    pub owner: PlayerId,
}

/// A finished building the map lays when the match is made: a wall tile,
/// a gate, a tower, a hall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkSetup {
    pub building: BuildingId,
    /// Its north-west tile.
    pub tile: (i16, i16),
    /// Quarter turns clockwise.
    pub turn: u8,
    pub owner: PlayerId,
    /// Its hit points, in percent of its whole (a weak piece: a culvert, a
    /// breach mended in haste); 100 for a sound one.
    pub hp_percent: u8,
}

/// A finished wall the map lays along a straight line, at any level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineSetup {
    /// A drawn wall (any level of it).
    pub building: BuildingId,
    pub from: (i16, i16),
    pub to: (i16, i16),
    pub owner: PlayerId,
    /// Its hit points, in percent of its whole.
    pub hp_percent: u8,
}

/// What makes a Conquest match a Siege (see [`crate::World::siege`]).
#[derive(Clone, Copy, Debug)]
pub struct SiegeSetup<'a> {
    /// The attacking players, as a bitmask; every other player defends.
    pub attackers: u8,
    /// The clock, in ticks from the start of the battle; 0 for none.
    pub clock_ticks: u32,
    /// The attackers' share of the chest and of the supply cap, in percent
    /// of the defenders'.
    pub attacker_percent: u32,
    pub holdings: &'a [HoldingSetup],
    /// Laid first, so walls run up to the gates and towers.
    pub works: &'a [WorkSetup],
    pub lines: &'a [LineSetup],
    pub beacons: &'a [BeaconSetup],
    pub relief: &'a [ReliefSetup],
    pub ways: &'a [WaySetup],
    pub dams: &'a [DamSetup],
    /// The ramp sites, shut until an attacker's ramp is built on one (see
    /// [`crate::ramps`]).
    pub ramps: &'a [crate::ramps::RampSetup],
    /// The regiments each player's Fresh host or Townsfolk brings (see
    /// [`crate::council`]).
    pub hosts: &'a [crate::council::HostSetup],
}

/// A holding in play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Holding {
    pub at: FxVec2,
    pub act: u8,
    pub last: bool,
    pub adds_time: bool,
    /// Who holds it.
    pub holder: Option<PlayerId>,
    /// The tick its holder took it (0 for a holding held from the start).
    pub since: u32,
    /// Who is taking it, and for how many seconds so far.
    pub taking: Option<(PlayerId, u8)>,
    /// Whether the attackers have taken it before.
    pub taken_once: bool,
    /// Its act has fallen: it is the attackers' for good.
    pub locked: bool,
    pub kind: HoldingKind,
    /// A dam holding's dam, by where the rivers keep it (see
    /// [`crate::rivers::dams::Dam::at`]), once laid.
    pub dam_at: Option<(i32, i32)>,
}

impl Holding {
    /// The attackers have it: the first time, it may put time on the clock
    /// that ends at `clock_end` (0 for none); not once it has run out into
    /// `extra` time.
    fn first_take(&mut self, clock_end: &mut u32, extra: bool) {
        if !self.taken_once && self.adds_time && *clock_end > 0 && !extra {
            *clock_end += ADD_SECS * TICKS_PER_SECOND;
        }
        self.taken_once = true;
    }
}

/// A beacon in play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beacon {
    pub setup: BeaconSetup,
    /// Who lit it, and the tick its relief army comes on.
    pub lit: Option<(PlayerId, u32)>,
    /// Once its time has come, how many regiments of its relief army came
    /// (none for a lighter put out of the match, or with no room).
    pub came: Option<u8>,
}

/// A hidden way in play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Way {
    pub setup: WaySetup,
    pub open: bool,
}

/// The Siege as the game shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SiegeView {
    pub attackers: u8,
    pub defenders: u8,
    /// The battle tick the clock runs out on, if there is one.
    pub clock_end: Option<u32>,
    /// How long the attackers have held the last objective, ticks.
    pub keep_held: u32,
    /// The attackers' share of the chest and the supply cap, percent.
    pub attacker_percent: u32,
    /// What is left of the defenders' stores: their share of the chest and
    /// the supply cap, percent.
    pub stores: u32,
    /// How many acts have fallen.
    pub acts_fallen: u8,
    /// Whether the clock has run out with the attackers in the last
    /// objective, so the match goes on.
    pub extra_time: bool,
}

impl SiegeView {
    /// Whether player `p` attacks.
    pub fn attacks(&self, p: PlayerId) -> bool {
        self.attackers & owner_bit(p) != 0
    }

    /// Whether player `p` defends.
    pub fn defends(&self, p: PlayerId) -> bool {
        self.defenders & owner_bit(p) != 0
    }
}

/// A Siege in play.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Siege {
    pub(crate) attackers: u8,
    pub(crate) defenders: u8,
    pub(crate) holdings: Vec<Holding>,
    /// The battle tick the clock runs out on; 0 for none.
    pub(crate) clock_end: u32,
    /// Ticks the attackers have held the last objective.
    pub(crate) keep_held: u32,
    pub(crate) attacker_percent: u32,
    /// The clock the match started with, ticks; 0 for none.
    clock: u32,
    /// What is left of the defenders' stores, percent.
    pub(crate) stores: u32,
    /// Towers each player has laid.
    pub(crate) towers_laid: [u8; MAX_PARTIES],
    pub(crate) beacons: Vec<Beacon>,
    pub(crate) relief: Vec<ReliefSetup>,
    pub(crate) ways: Vec<Way>,
    /// How many acts have fallen, the first ones first.
    pub(crate) acts_fallen: u8,
    /// The match goes on past its clock.
    pub(crate) extra_time: bool,
    pub(crate) council: crate::council::Council,
}

impl Siege {
    pub(crate) fn new(setup: &SiegeSetup, players: u8) -> Siege {
        let attackers = setup.attackers & players;
        let defenders = players & !attackers;
        Siege {
            attackers,
            defenders,
            holdings: (setup.holdings.iter().take(MAX_HOLDINGS))
                .map(|h| Holding {
                    at: h.at,
                    act: h.act,
                    // A hut is never the last objective.
                    last: h.last && h.kind.is_ground(),
                    adds_time: h.adds_time,
                    holder: h.holder.filter(|&p| defenders & owner_bit(p) != 0),
                    since: 0,
                    taking: None,
                    taken_once: false,
                    locked: false,
                    kind: h.kind,
                    dam_at: None,
                })
                .collect(),
            clock_end: setup.clock_ticks,
            keep_held: 0,
            attacker_percent: setup.attacker_percent,
            clock: setup.clock_ticks,
            stores: 100,
            towers_laid: [0; MAX_PARTIES],
            beacons: (setup.beacons.iter().take(MAX_BEACONS))
                .map(|&b| Beacon {
                    setup: b,
                    lit: None,
                    came: None,
                })
                .collect(),
            relief: (setup.relief.iter().take(MAX_RELIEF))
                .copied()
                .filter(|r| defenders & owner_bit(r.owner) != 0)
                .collect(),
            ways: (setup.ways.iter().take(MAX_WAYS))
                .map(|&w| Way {
                    setup: w,
                    open: false,
                })
                .collect(),
            acts_fallen: 0,
            extra_time: false,
            council: crate::council::Council::new(setup.hosts),
        }
    }

    pub(crate) fn attacks(&self, p: PlayerId) -> bool {
        self.attackers & owner_bit(p) != 0
    }

    pub(crate) fn defends(&self, p: PlayerId) -> bool {
        self.defenders & owner_bit(p) != 0
    }

    /// How many holdings of ground each player holds.
    pub(crate) fn held(&self) -> [u32; MAX_PARTIES] {
        let mut held = [0; MAX_PARTIES];
        for h in self.holdings.iter().filter(|h| h.kind.is_ground()) {
            if let Some(n) = h.holder.and_then(|p| held.get_mut(usize::from(p))) {
                *n += 1;
            }
        }
        held
    }

    /// Each player's supply cap now: from [`SUPPLY_BASE`] up to
    /// [`SUPPLY_MAX`] by holdings held, and an attacker's that times
    /// `attacker_percent`, as its war chest is (Mario, 2026-12-06: else
    /// both sides sit at the same cap and the bigger chest buys nothing).
    pub(crate) fn supply_caps(&self) -> [u32; MAX_PARTIES] {
        let held = self.held();
        core::array::from_fn(|p| {
            let cap = (SUPPLY_BASE + SUPPLY_PER_HOLDING * held[p]).min(SUPPLY_MAX);
            cap * self.share(p as PlayerId) / 100
        })
    }

    /// Player `p`'s share of the chest and of the supply cap, percent:
    /// `attacker_percent` for an attacker, what is left of the stores for a
    /// defender.
    fn share(&self, p: PlayerId) -> u32 {
        if self.attacks(p) {
            self.attacker_percent
        } else {
            self.stores
        }
    }

    /// The defenders' stores `now` battle ticks in (see
    /// [`STORES_LEAST_PERCENT`]).
    fn eat_stores(&mut self, now: u32) {
        if self.clock > 0 {
            let gone = u64::from(100 - STORES_LEAST_PERCENT) * u64::from(now.min(self.clock));
            self.stores = 100 - (gone / u64::from(self.clock)) as u32;
        }
    }

    /// Whether `p` may lay a main building at `at`: only an attacker, near
    /// a holding it holds.
    pub(crate) fn may_found(&self, p: PlayerId, at: FxVec2) -> bool {
        // A hut only opens its way: no camp is founded by it.
        self.attacks(p)
            && (self.holdings.iter()).any(|h| {
                h.holder == Some(p) && h.kind.is_ground() && near(h.at, at, FORWARD_CAMP_TILES)
            })
    }

    /// Whether `p` may lay another tower.
    pub(crate) fn may_raise_tower(&self, p: PlayerId) -> bool {
        self.towers_laid
            .get(usize::from(p))
            .is_some_and(|&n| n < TOWER_CAP)
    }

    pub(crate) fn laid_tower(&mut self, p: PlayerId) {
        if let Some(n) = self.towers_laid.get_mut(usize::from(p)) {
            *n = n.saturating_add(1);
        }
    }

    /// What player `p` is paid each [`PAY_SECS`]: (Grub, Marrow).
    pub(crate) fn pay(&self, p: PlayerId, held: u32) -> (u32, u32) {
        let share = self.share(p);
        let grub = CHEST_GRUB_PER_MIN * share / 100 + HOLDING_GRUB_PER_MIN * held;
        let marrow = CHEST_MARROW_PER_MIN * share / 100 + HOLDING_MARROW_PER_MIN * held;
        (grub * PAY_SECS / 60, marrow * PAY_SECS / 60)
    }

    pub(crate) fn view(&self) -> SiegeView {
        SiegeView {
            attackers: self.attackers,
            defenders: self.defenders,
            clock_end: (self.clock_end > 0).then_some(self.clock_end),
            keep_held: self.keep_held,
            attacker_percent: self.attacker_percent,
            stores: self.stores,
            acts_fallen: self.acts_fallen,
            extra_time: self.extra_time,
        }
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        h.u8(self.attackers);
        h.u8(self.defenders);
        h.u32(self.clock_end);
        h.u32(self.keep_held);
        h.u32(self.attacker_percent);
        h.u32(self.stores);
        for n in self.towers_laid {
            h.u8(n);
        }
        h.u32(self.holdings.len() as u32);
        for s in &self.holdings {
            h.u8(s.holder.unwrap_or(u8::MAX));
            h.u32(s.since);
            let (p, secs) = s.taking.unwrap_or((u8::MAX, 0));
            h.u8(p);
            h.u8(secs);
            h.u8(u8::from(s.taken_once));
        }
        for b in &self.beacons {
            let (p, at) = b.lit.unwrap_or((u8::MAX, 0));
            h.u8(p);
            h.u32(at);
            h.u8(b.came.map_or(u8::MAX, |n| n.min(u8::MAX - 1)));
        }
        for w in &self.ways {
            h.u8(u8::from(w.open));
        }
        h.u8(self.acts_fallen);
        h.u8(u8::from(self.extra_time));
        self.council.hash_into(h);
    }
}

/// The tiles of footprint `[x, y, width, depth]`, as cleared ground.
fn foot_tiles([x, y, w, d]: [i32; 4]) -> impl Iterator<Item = (i32, i32, bool)> {
    (y..y + d).flat_map(move |y| (x..x + w).map(move |x| (x, y, false)))
}

impl crate::World {
    /// Make this Conquest match a Siege (see the module docs): lay the
    /// map's works, share them among the defenders, and start the clock.
    /// Only on a Conquest match's own world, before its first tick, once,
    /// with sides that are the match's teams; returns whether it was done.
    pub fn siege(&mut self, setup: &SiegeSetup) -> bool {
        if self.tick != 0 || self.scratch || self.siege.is_some() {
            return false;
        }
        let players = self.stances.players_mask();
        let mut siege = Siege::new(setup, players);
        // The sides must be the match's teams: every attacker an enemy of
        // every defender, and no side at war within itself.
        let hostile = |p, q| self.stances.hostile(p, q);
        let one_side = |m: u8| parties(m).all(|p| parties(m).all(|q| !hostile(p, q)));
        let at_war =
            parties(siege.attackers).all(|a| parties(siege.defenders).all(|d| hostile(a, d)));
        let both = siege.attackers != 0 && siege.defenders != 0;
        if !(both && at_war && one_side(siege.attackers) && one_side(siege.defenders)) {
            return false;
        }
        let Some(c) = &mut self.conquest else {
            return false;
        };
        c.economy.count_bound(BOUND_SUPPLY);
        c.structures.share(siege.defenders);
        c.structures.cap_supply(siege.supply_caps());
        c.structures.set_ramp_sites(setup.ramps);
        // Siege engines strike only buildings (see `siege_kit`).
        let engines = (0..self.units.len()).map(|u| c.unit(u as crate::UnitId).engine);
        self.combat.set_engines(engines);
        // A map's works stand on cleared ground: the woods under them go
        // first, or a wood would leave a gap in a wall.
        let feet: Vec<[i32; 4]> = (setup.works.iter())
            .filter_map(|w| {
                let b = c.structures.buildings().get(usize::from(w.building))?;
                Some(b.footprint(crate::tile(w.tile), w.turn))
            })
            .collect();
        self.change_ground(feet.into_iter().flat_map(foot_tiles));
        let Some(c) = &mut self.conquest else {
            return false;
        };
        for w in setup.works {
            let tile = crate::tile(w.tile);
            let fits = usize::from(w.owner) < MAX_PARTIES
                && (c.check(
                    &[],
                    w.building,
                    tile,
                    w.turn,
                    &self.nav,
                    &self.regiments,
                    &self.terrain,
                ))
                .is_ok();
            let laid = fits
                .then(|| {
                    (c.structures).spawn(
                        w.owner,
                        w.building,
                        tile,
                        w.turn,
                        &mut self.nav,
                        &self.regiments,
                    )
                })
                .flatten();
            if let Some(h) = laid {
                c.structures.weaken(h, u32::from(w.hp_percent));
            }
        }
        // The woods on the walls' lines go before they are laid.
        let lines = || (setup.lines.iter()).filter(|l| usize::from(l.owner) < MAX_PARTIES);
        let mut woods = Vec::new();
        for l in lines() {
            let ends = (crate::tile(l.from), crate::tile(l.to));
            let ground = (&mut self.nav, &self.regiments, &self.terrain);
            c.lay_finished_wall(l.owner, l.building, ends, 100, ground, Some(&mut woods));
        }
        self.change_ground(woods.into_iter().map(|(x, y)| (x, y, false)));
        let Some(c) = &mut self.conquest else {
            return false;
        };
        for l in lines() {
            let ends = (crate::tile(l.from), crate::tile(l.to));
            let ground = (&mut self.nav, &self.regiments, &self.terrain);
            c.lay_finished_wall(
                l.owner,
                l.building,
                ends,
                u32::from(l.hp_percent),
                ground,
                None,
            );
        }
        self.lay_beats(setup, &mut siege);
        self.siege = Some(siege);
        true
    }

    /// The Siege, in a Siege match.
    pub fn siege_view(&self) -> Option<SiegeView> {
        self.siege.as_ref().map(Siege::view)
    }

    /// Whether a Siege allows command `pc` (see the module docs): no
    /// gathering, trade, hamlets, ransom or execution; a main building only
    /// at an attacker's forward camp; at most [`TOWER_CAP`] towers.
    pub(crate) fn siege_allows(&self, pc: &PlayerCommand) -> bool {
        let (Some(siege), Some(c)) = (&self.siege, &self.conquest) else {
            return true;
        };
        match pc.command {
            Command::Gather { .. }
            | Command::Trade { .. }
            | Command::Ransom { .. }
            | Command::Recruit { .. }
            | Command::Execute { .. }
            | Command::Barter { .. }
            | Command::Gift { .. }
            | Command::Hire { .. }
            | Command::Rumour { .. }
            | Command::BuyItem { .. }
            | Command::Rob { .. }
            | Command::KeepGrain
            | Command::HireCompany { .. }
            | Command::Outbid { .. } => false,
            Command::Build {
                building,
                tile,
                turn,
                ..
            } => {
                let Some(b) = c.structures.buildings().get(usize::from(building)) else {
                    return false;
                };
                let tile = crate::tile(tile);
                match b.role {
                    Role::Main | Role::Outpost => {
                        siege.may_found(pc.player, footprint_centre(b.footprint(tile, turn)))
                    }
                    Role::Defence => siege.may_raise_tower(pc.player),
                    _ => true,
                }
            }
            _ => true,
        }
    }

    /// `player` laid a building of type `building` in a Siege: count its
    /// towers.
    pub(crate) fn siege_laid(&mut self, player: PlayerId, building: BuildingId) {
        let tower = (self.conquest.as_ref())
            .and_then(|c| c.structures.buildings().get(usize::from(building)))
            .is_some_and(|b| b.role == Role::Defence);
        if let (true, Some(siege)) = (tower, &mut self.siege) {
            siege.laid_tower(player);
        }
    }

    /// A Siege's holdings (empty outside one).
    pub fn holdings(&self) -> &[Holding] {
        self.siege.as_ref().map_or(&[], |s| &s.holdings)
    }

    /// A second goes by in the Siege (see the module docs).
    pub(crate) fn tend_siege(&mut self) {
        if self.siege.is_none() || !self.tick.is_multiple_of(TICKS_PER_SECOND) || self.deploying() {
            return;
        }
        let n = self.siege.as_ref().map_or(0, |s| s.holdings.len());
        self.tend_beats();
        // The last objectives' hold: every one held by the attackers,
        // none just taken; a contest at any pauses it.
        let (mut held, mut contested) = (n > 0, false);
        for k in 0..n {
            let keep = self.tend_holding(k);
            if let Some((held_now, contested_now)) = keep {
                held &= held_now;
                contested |= contested_now;
            }
        }
        if let Some(siege) = &mut self.siege
            && siege.holdings.iter().any(|h| h.last)
        {
            if !held {
                siege.keep_held = 0;
            } else if !contested {
                siege.keep_held += TICKS_PER_SECOND;
            }
        }
        self.acts_fall();
        let now = self.battle_ticks();
        if let Some(siege) = &mut self.siege {
            siege.eat_stores(now);
        }
        self.pay_the_chest();
        let caps = self.siege.as_ref().map(Siege::supply_caps);
        if let (Some(c), Some(caps)) = (&mut self.conquest, caps) {
            c.structures.cap_supply(caps);
        }
        self.judge_siege();
    }

    /// Holding `k`'s second. For a last objective, whether the attackers
    /// hold it (and didn't just take it) and whether it is contested.
    fn tend_holding(&mut self, k: usize) -> Option<(bool, bool)> {
        let siege = self.siege.as_mut()?;
        let regs = &self.regiments;
        let stances = &self.stances;
        let players = siege.attackers | siege.defenders;
        let attackers = siege.attackers;
        let holding = &mut siege.holdings[k];
        // An act that has fallen is not fought over again.
        if holding.locked {
            return None;
        }
        // Regiments manning a wall hold it, not the ground.
        let present = crate::shrines::presence(regs, holding.at, |i, p| {
            !regs.on_wall[i] && players & owner_bit(p) != 0
        });
        let taken =
            crate::shrines::capture(&mut holding.holder, &mut holding.taking, present, stances);
        if taken.is_some() {
            holding.since = self.tick;
        }
        let keep = holding.last.then(|| {
            let held = taken.is_none()
                && holding
                    .holder
                    .is_some_and(|h| attackers & owner_bit(h) != 0);
            let contested = parties(present & !attackers)
                .any(|q| parties(attackers).any(|a| stances.hostile(a, q)));
            (held, contested)
        });
        let Some((by, from)) = taken else { return keep };
        let by_attackers = attackers & owner_bit(by) != 0 && holding.kind.is_ground();
        if by_attackers {
            holding.first_take(&mut siege.clock_end, siege.extra_time);
        }
        (self.events).hamlet(Event::HoldingTaken {
            holding: k as u8,
            by,
            from,
        });
        if by_attackers {
            for i in 0..self.regiments.alive.len() {
                let p = self.regiments.owner[i];
                if self.regiments.alive[i] && siege.defends(p) {
                    crate::morale::shake(
                        &mut self.regiments,
                        i,
                        LOST_GROUND_MORALE,
                        crate::morale::WHY_GROUND,
                    );
                }
            }
        }
        keep
    }

    /// The next act falls, for good, once the attackers hold half its ground
    /// or more and the defenders neither hold nor are taking any.
    fn acts_fall(&mut self) {
        let Some(siege) = &mut self.siege else { return };
        let act = siege.acts_fallen + 1;
        let ground = |h: &&Holding| h.kind.is_ground();
        let last_act = (siege.holdings.iter()).filter(|h| h.last).map(|h| h.act);
        if last_act.min().is_none_or(|last| act >= last) {
            return;
        }
        let of_it = || {
            (siege.holdings.iter())
                .filter(ground)
                .filter(|h| h.act == act)
        };
        // (An act with no ground of its own falls with the one before.)
        if of_it().next().is_none() {
            siege.acts_fallen = act;
            return;
        }
        let defended = |h: &Holding| {
            let taking = h.taking.map(|(p, _)| p);
            (h.holder.into_iter().chain(taking)).any(|p| siege.defends(p))
        };
        if of_it().any(defended) {
            return;
        }
        let held = of_it().filter(|h| h.holder.is_some()).count();
        if held * 2 < of_it().count() {
            return;
        }
        // Whoever took ground of it last also gets what nobody held.
        let Some(by) = of_it()
            .filter(|h| h.holder.is_some())
            .max_by_key(|h| h.since)
            .and_then(|h| h.holder)
        else {
            return;
        };
        siege.acts_fallen = act;
        for h in (siege.holdings.iter_mut()).filter(|h| h.act == act && h.kind.is_ground()) {
            h.locked = true;
            h.taking = None;
            if h.holder.is_none() {
                h.holder = Some(by);
                h.since = self.tick;
            }
            h.first_take(&mut siege.clock_end, siege.extra_time);
        }
        let lasts = (FALL_BACK_SECS * TICKS_PER_SECOND) as u16;
        let regs = &mut self.regiments;
        for i in 0..regs.alive.len() {
            if regs.alive[i] && siege.defends(regs.owner[i]) {
                crate::morale::rally_now(regs, i);
                regs.steady(i, lasts);
            }
        }
        self.events.hamlet(Event::ActFallen { act });
    }

    /// Whether the attackers hold or stand in a last objective.
    pub fn in_the_keep(&self) -> bool {
        let Some(siege) = &self.siege else {
            return false;
        };
        siege.holdings.iter().filter(|h| h.last).any(|h| {
            h.holder.is_some_and(|p| siege.attacks(p))
                || crate::shrines::presence(&self.regiments, h.at, |i, p| {
                    !self.regiments.on_wall[i] && siege.attacks(p)
                }) != 0
        })
    }

    /// Every [`PAY_SECS`] the chest pays every player still in.
    fn pay_the_chest(&mut self) {
        if !self.tick.is_multiple_of(PAY_SECS * TICKS_PER_SECOND) {
            return;
        }
        let (Some(siege), Some(c)) = (&self.siege, &mut self.conquest) else {
            return;
        };
        let held = siege.held();
        for p in parties(siege.attackers | siege.defenders) {
            if self.judge.throne().is_some_and(|t| t.is_out(p)) {
                continue;
            }
            let (grub, marrow) = siege.pay(p, held[usize::from(p)]);
            c.economy.earn_grub(p, grub, &self.regiments, &c.units);
            c.economy.refund(p, 0, marrow);
        }
    }

    /// The Siege's rulings: the last objective held long enough, or the
    /// clock run out.
    fn judge_siege(&mut self) {
        let Some(siege) = &self.siege else { return };
        if self.judge.verdict().is_some() {
            return;
        }
        let lowest = |mask: u8| {
            parties(mask)
                .find(|&p| !self.judge.throne().is_some_and(|t| t.is_out(p)))
                .or_else(|| parties(mask).next())
        };
        let battle = self.battle_ticks();
        let time_up = siege.clock_end > 0 && battle >= siege.clock_end;
        let extra = time_up
            && battle < siege.clock_end + EXTRA_SECS * TICKS_PER_SECOND
            && self.in_the_keep();
        let verdict = if siege.keep_held >= KEEP_HOLD_SECS * TICKS_PER_SECOND {
            lowest(siege.attackers).map(|holder| (holder, Win::Keep))
        } else if time_up && !extra {
            lowest(siege.defenders).map(|holder| (holder, Win::Clock))
        } else {
            None
        };
        if let Some((holder, by)) = verdict {
            self.judge.decide(Verdict {
                holder,
                tick: self.tick,
                by,
            });
        } else if extra
            && let Some(siege) = &mut self.siege
            && !siege.extra_time
        {
            siege.extra_time = true;
            self.events.hamlet(Event::LastMinute);
        }
    }
}
