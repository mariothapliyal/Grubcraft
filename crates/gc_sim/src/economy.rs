//! The Conquest economy (docs/04-economy.md): Grub seeps and Marrow veins,
//! workers carrying what they gather to a drop-off, each player's store,
//! the supply cap and upkeep.
//!
//! - **Nodes.** A seep starts with [`SEEP_GRUB`] and a vein with
//!   [`VEIN_MARROW`] (the map may give others). Each takes so many workers
//!   at once ([`GRUB_SLOTS`], [`MARROW_SLOTS`]); a worker who finds it full
//!   waits beside it for a place. A node run dry turns to **dregs**: it
//!   still yields, at [`DREGS_PERCENT`] of the rate, forever.
//! - **Workers** are regiments of a worker type (`ConquestUnit::worker`).
//!   Ordered to a node ([`crate::Command::Gather`]) a worker walks there,
//!   fills its load over [`GRUB_TICKS`] (or [`MARROW_TICKS`]), carries it
//!   to the nearest of its owner's buildings that takes that resource,
//!   puts it in the store and goes back for more, until given another
//!   order. A worker given another order keeps what it carries, and drops
//!   it off first the next time it is sent to gather.
//! - **Burrowing workers** (`ConquestUnit::burrows`, the Brood's Gnawers)
//!   stay at their node: each load takes [`VEIN_FLOW_TICKS`] longer, and
//!   then comes into the store through their owner's root-veins, if the
//!   node is on them; off them, it waits there until it is (see
//!   [`crate::veins`]).
//! - **Tuned nodes** (the Choir's): a node a finished building that tunes
//!   its kind has taken (a Resonator for seeps, a Siphon for veins, one
//!   node each, see [`crate::power`]) yields a load every [`TUNED_GRUB_TICKS`]
//!   (or [`TUNED_MARROW_TICKS`]) into that building's owner's store, with
//!   no workers, as it runs dry and to dregs like any node. Workers can
//!   still gather there too.
//! - **Trade** (the Concord's Caravans, see [`trade`]): a caravan ordered to
//!   a trade post ([`crate::Command::Trade`]) shuttles between its owner's
//!   main building and the post, picking up cargo there and banking it as
//!   Grub on arrival, until given another order. One that is destroyed
//!   with cargo drops half of it as a **Grub pile**, a temporary node
//!   anyone's workers can gather, gone when it is empty.
//! - **Supply.** A player's cap is what their standing buildings add, up to
//!   [`SUPPLY_LIMIT`]; what their regiments take counts against it.
//! - **Upkeep.** Grub brought in is cut by how much supply is in use: all
//!   of it up to 60, 75% up to 100, 55% beyond. Marrow is never cut.
//! - **Tempo** scales gathering: a worker fills its load in
//!   `100 / gather_percent` of the time.
//!
//! - **Gathering speed** is per worker type
//!   ([`ConquestUnit::gather_percent`]): the Clans' Hands fill a load in
//!   two thirds of the time, which with the walk brings in about a fifth
//!   more.
//!
//! Five workers on a seep seven tiles from their hall bring in about 200
//! Grub a minute (the Clans' Hands about 240), and three on a vein about
//! 50 Marrow, as docs/04 sets; a tuned seep about 109 and a tuned vein
//! about 40, since a tuner needs no workers or supply.

use alloc::vec;
use alloc::vec::Vec;

use gc_fixed::{Fx, FxVec2};

mod trade;
pub use trade::{ALLY_PERCENT, LOAD_TICKS, MAX_PILES, POST_REACH, TradePost, WAYSTATION_PERCENT};

use crate::conquest::{ConquestSetup, ConquestUnit};
use crate::power::TuneScratch;
use crate::regiments::{Order, Regiments};
use crate::stances::Stances;
use crate::structures::{Approach, DROP_OFF_GRUB, DROP_OFF_MARROW, StructureHandle, Structures};
use crate::veins::VEIN_FLOW_TICKS;
use crate::{MAX_PARTIES, PlayerId, StateHasher, TICKS_PER_SECOND, UnitStats};

/// What a node yields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Resource {
    Grub = 0,
    Marrow = 1,
}

impl Resource {
    pub fn from_u8(v: u8) -> Option<Resource> {
        [Resource::Grub, Resource::Marrow]
            .get(usize::from(v))
            .copied()
    }

    /// Workers who can gather at one node at once.
    pub fn slots(self) -> u8 {
        match self {
            Resource::Grub => GRUB_SLOTS,
            Resource::Marrow => MARROW_SLOTS,
        }
    }

    /// A worker's load.
    pub fn load(self) -> u32 {
        match self {
            Resource::Grub => GRUB_LOAD,
            Resource::Marrow => MARROW_LOAD,
        }
    }

    /// Ticks to fill a load at Standard tempo.
    pub fn fill_ticks(self) -> u32 {
        match self {
            Resource::Grub => GRUB_TICKS,
            Resource::Marrow => MARROW_TICKS,
        }
    }

    /// Ticks a tuned node takes to yield a load at Standard tempo.
    pub fn tune_ticks(self) -> u32 {
        match self {
            Resource::Grub => TUNED_GRUB_TICKS,
            Resource::Marrow => TUNED_MARROW_TICKS,
        }
    }

    /// The building flag of a drop-off that takes it.
    pub fn drop_off(self) -> u16 {
        match self {
            Resource::Grub => DROP_OFF_GRUB,
            Resource::Marrow => DROP_OFF_MARROW,
        }
    }
}

/// A fresh seep's Grub and a fresh vein's Marrow.
pub const SEEP_GRUB: u32 = 7_500;
pub const VEIN_MARROW: u32 = 3_000;
/// Workers who can gather at a seep, and at a vein, at once.
pub const GRUB_SLOTS: u8 = 5;
pub const MARROW_SLOTS: u8 = 3;
/// A worker's load.
pub const GRUB_LOAD: u32 = 10;
pub const MARROW_LOAD: u32 = 5;
/// Ticks to fill a load at Standard tempo.
pub const GRUB_TICKS: u32 = 9 * TICKS_PER_SECOND;
pub const MARROW_TICKS: u32 = 12 * TICKS_PER_SECOND;
/// Ticks a tuned seep, and a tuned vein, takes to yield a load at
/// Standard tempo: about 109 Grub and 40 Marrow a minute (a tuner works
/// one node, needs no workers and takes no supply, so it yields less than
/// five workers do).
pub const TUNED_GRUB_TICKS: u32 = 11 * TICKS_PER_SECOND / 2;
pub const TUNED_MARROW_TICKS: u32 = 15 * TICKS_PER_SECOND / 2;
/// A dry node still yields at this percent of its rate.
pub const DREGS_PERCENT: u32 = 25;
/// The most supply a player can have.
pub const SUPPLY_LIMIT: u32 = 150;
/// Upkeep: (supply in use up to, percent of Grub kept).
pub const UPKEEP: [(u32, u32); 3] = [(60, 100), (100, 75), (SUPPLY_LIMIT, 55)];
/// How near a worker's centre must come to a node's to gather from it.
pub const NODE_REACH: Fx = Fx::from_int(2);
/// Ticks a worker that can't get on waits before trying again.
const RETRY_TICKS: u16 = TICKS_PER_SECOND as u16;
/// Tries in a row that bring a worker no nearer before it gives up.
const STALLS: u8 = 3;
/// Grub is kept in hundredths, so upkeep's cut of a small load isn't lost.
const GRUB_SCALE: u32 = 100;
/// How much a Market Crash cuts its victims' Grub income, in percent.
pub const CRASH_PERCENT: u32 = 50;

/// A seep or vein as the map places it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeSetup {
    pub resource: Resource,
    /// Its centre.
    pub at: FxVec2,
    /// What it holds before it runs to dregs.
    pub amount: u32,
}

/// A node as the game sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeView {
    pub index: u16,
    pub resource: Resource,
    pub at: FxVec2,
    /// Left before dregs.
    pub left: u32,
    pub full: u32,
    /// Workers filling a load there, as of the last tick.
    pub workers: u8,
    /// The building tuning it, as of the last tick.
    pub tuner: Option<StructureHandle>,
    /// How many percent more it yields under its tuner's best chord.
    pub harmony: u8,
    /// A Grub pile a destroyed caravan dropped: it has no dregs, and is
    /// gone once empty.
    pub temporary: bool,
}

/// A player's store and supply, as the game's top bar shows them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bank {
    pub grub: u32,
    pub marrow: u32,
    pub supply_used: u32,
    pub supply_cap: u32,
    /// Brood: larvae ready in their finished Hives and Hatchery Pits, and
    /// how many those can hold (both 0 for a player with none).
    pub larvae: u32,
    pub larva_room: u32,
    /// Choir: Resonance, 0 to [`crate::chords::MAX_RESONANCE`], and the
    /// chords charging it (both 0 for a player with none).
    pub resonance: u32,
    pub chords: u32,
    /// Clans: Honor, 0 to [`crate::honor::MAX_HONOR`] (0 for a player whose
    /// meter isn't Honor).
    pub honor: u32,
    /// Concord: Tithe, 0 to [`crate::tithe::MAX_TITHE`] (0 for a player
    /// whose meter isn't Tithe).
    pub tithe: u32,
}

impl Bank {
    /// Percent of Grub brought in that the player keeps.
    pub fn upkeep_percent(&self) -> u32 {
        upkeep_percent(self.supply_used)
    }
}

fn upkeep_percent(supply_used: u32) -> u32 {
    UPKEEP
        .iter()
        .find(|&&(up_to, _)| supply_used <= up_to)
        .map_or(UPKEEP[UPKEEP.len() - 1].1, |&(_, keep)| keep)
}

/// Where a worker is in its round.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
enum Step {
    /// Not gathering.
    #[default]
    Idle = 0,
    /// Walking to its node, or waiting beside it for a place.
    ToNode = 1,
    /// Filling its load; the clock counts down.
    Filling = 2,
    /// Carrying its load to a drop-off.
    Carrying = 3,
    /// A caravan walking to its trade post (see [`trade`]).
    ToPost = 4,
    /// A caravan taking on cargo at its post; the clock counts down.
    Loading = 5,
    /// A caravan bringing its cargo home.
    Hauling = 6,
}

impl Step {
    /// Whether it is a caravan's round.
    fn trading(self) -> bool {
        matches!(self, Step::ToPost | Step::Loading | Step::Hauling)
    }

    /// Whether it is a worker's round, at a node.
    fn gathers(self) -> bool {
        matches!(self, Step::ToNode | Step::Filling | Step::Carrying)
    }
}

/// The match's nodes, each player's store and every worker's round.
#[derive(Clone)]
pub struct Economy {
    gather_percent: u32,
    /// Percent of the usual speed Grub is gathered at in this season
    /// (see [`crate::sky::Season::grub_percent`]); 100 with no seasons.
    /// Follows the match's tick, so it isn't hashed.
    season_percent: u32,
    /// How many of the node arrays' entries are the map's nodes; the
    /// [`MAX_PILES`] after them are the slots Grub piles take (one holds a
    /// pile while its `node_full` is above 0).
    real: usize,
    /// The real nodes from this one on are the Bloodseeps (see
    /// [`crate::titan`]), gathered at [`crate::titan::BLOODSEEP_PERCENT`].
    seeps_from: usize,
    /// The Bloodseeps still sealed, a bit each from `seeps_from`.
    sealed: u16,
    /// The map's neutral trade posts, in tiles.
    posts: Vec<FxVec2>,
    /// The posts closed to trade (a sacked hamlet, see
    /// [`crate::hamlets`]), as a bitmask by index.
    closed: u32,
    /// The supply each player's mercenaries take (their units have no
    /// roster entry; see [`crate::hamlets`]), as the hamlets last worked
    /// it out.
    hired: [u32; MAX_PARTIES],
    /// In a Siege, the supply a permanent regiment whose unit takes none
    /// takes after all (see [`crate::siege::BOUND_SUPPLY`]); 0 elsewhere.
    bound_supply: u32,
    node_resource: Vec<Resource>,
    node_at: Vec<FxVec2>,
    node_left: Vec<u32>,
    node_full: Vec<u32>,
    /// Each pile slot's pile: one more for every pile laid in it, so a
    /// worker still about the last one can tell a new pile there isn't its
    /// own (the map's nodes stay at 0).
    node_gen: Vec<u16>,
    /// Workers filling a load at each node; counted afresh each tick.
    node_busy: Vec<u8>,
    /// The building tuning each node, worked out again whenever the
    /// tuners change (the [`Structures::power_stamp`] last seen), and
    /// ticks it has worked towards its next load (back to 0 when another
    /// takes over).
    node_tuner: Vec<Option<StructureHandle>>,
    /// How many percent more each tuned seep yields from its tuner's
    /// owner's best chord over it (see [`crate::chords`]), worked out at
    /// the same time.
    node_harmony: Vec<u8>,
    power_seen: Option<u32>,
    /// Room for working out who tunes what, kept between ticks.
    tune_scratch: TuneScratch,
    tune_clock: Vec<u32>,
    /// Grub in hundredths, and Marrow, by player.
    grub: [u32; MAX_PARTIES],
    marrow: [u32; MAX_PARTIES],
    /// By player: ticks left of a Market Crash (see [`crate::abilities`]),
    /// cutting their Grub income by [`CRASH_PERCENT`].
    crash_left: [u16; MAX_PARTIES],
    /// By regiment slot: its round, the node it works, the generation of
    /// the regiment sent (a slot reused by a new regiment doesn't inherit
    /// it), what it carries, and ticks until its load is full or its next
    /// try.
    step: Vec<Step>,
    node: Vec<u16>,
    work_gen: Vec<u16>,
    /// By regiment slot: the [`Economy::node_gen`] of the pile it was sent
    /// to, so it doesn't go on to whatever pile is laid in the same slot
    /// once its own is gone.
    pile_gen: Vec<u16>,
    load: Vec<Option<(Resource, u8)>>,
    clock: Vec<u16>,
    /// By regiment slot, while filling: what it took from the node when it
    /// began (0 from dregs), given back if it stops before its load is full.
    taking: Vec<u8>,
    /// By regiment slot: how far it was from where it was going when it
    /// last set off, and how many times in a row that brought it no nearer.
    gap: Vec<Fx>,
    stalls: Vec<u8>,
    /// By regiment slot, for caravans: the post it trades at, what it
    /// carries (Grub in hundredths) and which ally gets a share of it, if
    /// one does. A run that ends clears its post.
    post: Vec<Option<TradePost>>,
    cargo: Vec<u32>,
    cargo_ally: Vec<Option<PlayerId>>,
}

impl Economy {
    pub(crate) fn new(setup: &ConquestSetup, regiments: usize) -> Economy {
        let n = regiments;
        // The map's nodes, then the Bloodseeps (sealed till their Tremor,
        // see `titan`), then the pile slots (empty, in Grub).
        let seeps = setup.titan.map_or(&[][..], |t| t.bloodseeps);
        let seeps = &seeps[..seeps.len().min(crate::titan::MAX_BLOODSEEPS)];
        let bloodseep = |&at: &FxVec2| NodeSetup {
            resource: Resource::Grub,
            at,
            amount: crate::titan::BLOODSEEP_GRUB,
        };
        let all: Vec<NodeSetup> = (setup.nodes.iter().copied())
            .chain(seeps.iter().map(bloodseep))
            .collect();
        let real = all.len();
        let slots = real + MAX_PILES;
        let nodes = |f: fn(&NodeSetup) -> u32| {
            (all.iter().map(f))
                .chain(core::iter::repeat_n(0, MAX_PILES))
                .collect::<Vec<u32>>()
        };
        Economy {
            gather_percent: setup.gather_percent.clamp(10, 1000),
            season_percent: 100,
            real,
            seeps_from: setup.nodes.len(),
            sealed: (1u16 << seeps.len()) - 1,
            posts: setup.posts.to_vec(),
            closed: 0,
            hired: [0; MAX_PARTIES],
            bound_supply: 0,
            node_resource: (all.iter().map(|n| n.resource))
                .chain(core::iter::repeat_n(Resource::Grub, MAX_PILES))
                .collect(),
            node_at: (all.iter().map(|n| n.at))
                .chain(core::iter::repeat_n(FxVec2::ZERO, MAX_PILES))
                .collect(),
            node_left: nodes(|n| n.amount),
            node_full: nodes(|n| n.amount),
            node_gen: vec![0; slots],
            node_busy: vec![0; slots],
            node_tuner: vec![None; slots],
            node_harmony: vec![0; slots],
            power_seen: None,
            tune_scratch: TuneScratch::with_room(real),
            tune_clock: vec![0; slots],
            grub: setup.start.map(|(g, _)| g.saturating_mul(GRUB_SCALE)),
            marrow: setup.start.map(|(_, m)| m),
            crash_left: [0; MAX_PARTIES],
            step: vec![Step::Idle; n],
            node: vec![0; n],
            work_gen: vec![0; n],
            pile_gen: vec![0; n],
            load: vec![None; n],
            clock: vec![0; n],
            taking: vec![0; n],
            gap: vec![Fx::MAX; n],
            stalls: vec![0; n],
            post: vec![None; n],
            cargo: vec![0; n],
            cargo_ally: vec![None; n],
        }
    }

    /// Player `p`'s Grub and Marrow.
    pub fn store(&self, p: PlayerId) -> (u32, u32) {
        let i = usize::from(p);
        if i >= MAX_PARTIES {
            return (0, 0);
        }
        (self.grub[i] / GRUB_SCALE, self.marrow[i])
    }

    /// Each player's supply in use: what their regiments take. (Their cap
    /// is what their standing buildings add, up to [`SUPPLY_LIMIT`].)
    pub(crate) fn supply_in_use(
        &self,
        units: &[ConquestUnit],
        regs: &Regiments,
    ) -> [u32; MAX_PARTIES] {
        let mut used = self.hired;
        for r in 0..regs.alive.len() {
            if regs.alive[r]
                && let Some(u) = used.get_mut(usize::from(regs.owner[r]))
            {
                // A cocoon takes its new form's supply.
                let unit = if regs.cocooned(r) {
                    regs.cocoon_into[r]
                } else {
                    regs.unit[r]
                };
                *u += match units.get(usize::from(unit)) {
                    Some(stats) if stats.supply == 0 && regs.summoned_left[r] == 0 => {
                        self.bound_supply
                    }
                    Some(stats) => u32::from(stats.supply),
                    None => 0,
                };
            }
        }
        used
    }

    /// From now on a permanent regiment whose unit takes no supply takes
    /// `supply` (a Siege's, see [`crate::siege::BOUND_SUPPLY`]).
    pub(crate) fn count_bound(&mut self, supply: u32) {
        self.bound_supply = supply;
    }

    /// The supply player `p`'s mercenaries take.
    pub fn hired(&self, p: PlayerId) -> u32 {
        self.hired.get(usize::from(p)).copied().unwrap_or(0)
    }

    /// The supply each player's mercenaries take now.
    pub(crate) fn set_hired(&mut self, hired: [u32; MAX_PARTIES]) {
        self.hired = hired;
    }

    /// Whether `p` has `grub` and `marrow` in store.
    pub(crate) fn can_afford(&self, p: PlayerId, grub: u32, marrow: u32) -> bool {
        let i = usize::from(p);
        i < MAX_PARTIES && self.grub[i] >= grub * GRUB_SCALE && self.marrow[i] >= marrow
    }

    /// Take `grub` and `marrow` from `p`'s store, if they have it.
    pub(crate) fn spend(&mut self, p: PlayerId, grub: u32, marrow: u32) -> bool {
        if !self.can_afford(p, grub, marrow) {
            return false;
        }
        let i = usize::from(p);
        self.grub[i] -= grub * GRUB_SCALE;
        self.marrow[i] -= marrow;
        true
    }

    /// Give `grub` and `marrow` back to `p`'s store.
    pub(crate) fn refund(&mut self, p: PlayerId, grub: u32, marrow: u32) {
        let i = usize::from(p);
        if i < MAX_PARTIES {
            self.grub[i] = self.grub[i].saturating_add(grub * GRUB_SCALE);
            self.marrow[i] = self.marrow[i].saturating_add(marrow);
        }
    }

    /// Every node, in index order: the map's, then the Grub piles there
    /// are.
    pub fn nodes(&self) -> impl Iterator<Item = NodeView> + '_ {
        (0..self.node_at.len())
            .filter(|&i| self.is_live(i))
            .map(|i| NodeView {
                index: i as u16,
                resource: self.node_resource[i],
                at: self.node_at[i],
                left: self.node_left[i],
                full: self.node_full[i],
                workers: self.node_busy[i],
                tuner: self.node_tuner[i],
                harmony: self.node_harmony[i],
                temporary: i >= self.real,
            })
    }

    /// How many node indexes there can be: the map's nodes and every pile
    /// slot, live or not (a [`NodeView::index`] is below it, and
    /// [`Economy::nodes`] skips the slots that hold nothing).
    pub fn node_slots(&self) -> usize {
        self.node_at.len()
    }

    /// Where each of the map's nodes is, by index (the Grub piles aren't
    /// in it: nothing is built round one).
    pub fn node_positions(&self) -> &[FxVec2] {
        &self.node_at[..self.real]
    }

    /// Whether node `n` is the map's (not a sealed Bloodseep) or a pile
    /// that still holds Grub.
    fn is_live(&self, n: usize) -> bool {
        if n < self.real {
            return !self.is_sealed(n);
        }
        self.node_full.get(n).is_some_and(|&full| full > 0)
    }

    /// Whether node `n` is a Bloodseep not yet opened.
    fn is_sealed(&self, n: usize) -> bool {
        self.seep_bit(n).is_some_and(|k| self.sealed >> k & 1 == 1)
    }

    /// Bloodseep node `n`'s bit in `sealed`, if it is one.
    fn seep_bit(&self, n: usize) -> Option<usize> {
        (n.checked_sub(self.seeps_from)).filter(|&k| k < crate::titan::MAX_BLOODSEEPS)
    }

    /// Node `n`'s gathering rate, percent: a Bloodseep's is higher.
    pub(crate) fn rate_percent(&self, n: usize) -> u32 {
        if (self.seeps_from..self.real).contains(&n) {
            crate::titan::BLOODSEEP_PERCENT
        } else {
            100
        }
    }

    /// Bloodseep node `n` opens: it can be gathered and tuned.
    pub(crate) fn unseal(&mut self, n: usize) {
        if let Some(k) = self.seep_bit(n) {
            self.sealed &= !(1 << k);
            self.power_seen = None;
        }
    }

    /// Whether the map's node `n` holds less than it did at first.
    pub(crate) fn below_full(&self, n: usize) -> bool {
        n < self.real && self.node_left[n] < self.node_full[n]
    }

    /// Node `n` loses `amount` (as if gathered).
    #[cfg(test)]
    pub(crate) fn drain(&mut self, n: usize, amount: u32) {
        self.node_left[n] = self.node_left[n].saturating_sub(amount);
    }

    /// The map's node `n` fills again (a Marrow Bloom); where it is.
    pub(crate) fn refill(&mut self, n: usize) -> FxVec2 {
        self.node_left[n] = self.node_full[n];
        self.power_seen = None;
        self.node_at[n]
    }

    /// Whether node `n` is a Grub pile.
    fn is_pile(&self, n: usize) -> bool {
        n >= self.real
    }

    /// Whether the node regiment slot `r` was sent to is still the one in
    /// its slot: a map's node always is; a pile slot may have been cleared
    /// and laid again with another pile since.
    fn same_node(&self, r: usize) -> bool {
        let n = usize::from(self.node[r]);
        !self.is_pile(n) || self.node_gen[n] == self.pile_gen[r]
    }

    /// Whether the regiment in slot `r` is the one this economy's record
    /// for the slot is about.
    fn ours(&self, regs: &Regiments, r: usize) -> bool {
        regs.alive[r] && regs.generation[r] == self.work_gen[r]
    }

    /// The node regiment slot `r` is working, if it is. One taking home
    /// its last load from a pile that is gone still works it (it is on
    /// its round), whether or not another pile has been laid in the slot.
    pub(crate) fn work_of(&self, regs: &Regiments, r: usize) -> Option<u16> {
        (self.step[r].gathers() && self.ours(regs, r)).then_some(self.node[r])
    }

    /// The node regiment slot `r` works, as those outside the simulation
    /// see it: as [`Economy::work_of`], but not a pile slot laid again
    /// since the pile it was sent to (one taking home the last load of
    /// that pile does not work the new one).
    pub(crate) fn gathers_from(&self, regs: &Regiments, r: usize) -> Option<u16> {
        self.work_of(regs, r).filter(|_| self.same_node(r))
    }

    /// Whether regiment slot `r` works `node` itself, not a pile laid in
    /// the slot of one it emptied (to which an order to gather there is a
    /// new one).
    pub(crate) fn works_at(&self, regs: &Regiments, r: usize, node: u16) -> bool {
        self.work_of(regs, r) == Some(node) && self.same_node(r)
    }

    /// What regiment slot `r` carries: how much of what.
    pub(crate) fn carried(&self, regs: &Regiments, r: usize) -> Option<(Resource, u32)> {
        let (kind, amount) = self.load[r].filter(|_| self.ours(regs, r))?;
        Some((kind, u32::from(amount)))
    }

    /// What node `node` yields, if it is there: the map's, or a pile that
    /// still holds Grub.
    pub(crate) fn resource_at(&self, node: u16) -> Option<Resource> {
        let n = usize::from(node);
        self.is_live(n).then(|| self.node_resource[n])
    }

    /// Send worker slot `r` to gather at `node`; the caller has checked
    /// [`Economy::can_gather`]. A worker still carrying a load takes it
    /// home first.
    pub(crate) fn gather(&mut self, regs: &mut Regiments, r: usize, node: u16) {
        if !self.ours(regs, r) {
            // A new regiment in the slot: nothing carried over.
            self.load[r] = None;
        }
        regs.halt(r);
        self.step[r] = if self.load[r].is_some() {
            Step::Carrying
        } else {
            Step::ToNode
        };
        self.node[r] = node;
        self.pile_gen[r] = self.node_gen[usize::from(node)];
        self.work_gen[r] = regs.generation[r];
        self.clock[r] = 0;
        self.set_off(r);
    }

    /// Regiment slot `r` was given another order: it stops gathering, but
    /// keeps what it carries.
    pub(crate) fn stop(&mut self, r: usize) {
        self.leave_node(r);
        self.go_idle(r);
    }

    /// Slot `r`'s round is over: it has no node's or post's work to do.
    fn go_idle(&mut self, r: usize) {
        self.step[r] = Step::Idle;
        self.post[r] = None;
    }

    /// A worker filling a load stops short: what it took goes back to the
    /// node, and it is back on its way there. (Not to a pile that has been
    /// cleared away and may hold another's since: it was gone by then.)
    fn leave_node(&mut self, r: usize) {
        if self.step[r] == Step::Filling {
            let n = usize::from(self.node[r]);
            if self.is_live(n) {
                // Never past full: a Bloom may have refilled it meanwhile.
                let left = self.node_left[n] + u32::from(self.taking[r]);
                self.node_left[n] = left.min(self.node_full[n]);
            }
            self.taking[r] = 0;
            self.step[r] = Step::ToNode;
        }
    }

    /// Gather Grub at `percent` of the usual speed, for the season.
    pub(crate) fn set_season(&mut self, percent: u32) {
        self.season_percent = percent.max(1);
    }

    /// `ticks` to gather a load of `kind` in the usual season, in this
    /// one: Grub follows the seasons, Marrow doesn't.
    fn in_season(&self, kind: Resource, ticks: u32) -> u32 {
        match kind {
            Resource::Grub => ticks * 100 / self.season_percent,
            Resource::Marrow => ticks,
        }
    }

    /// `ticks` at Standard tempo, at this match's tempo.
    fn tempo(&self, ticks: u32) -> u32 {
        (ticks * 100 / self.gather_percent).max(1)
    }

    /// A clock set to `ticks` at Standard tempo, at this match's tempo.
    fn clock_for(&self, ticks: u32) -> u16 {
        u16::try_from(self.tempo(ticks)).unwrap_or(u16::MAX)
    }

    /// Slot `r` sets off somewhere new: no tries counted yet.
    fn set_off(&mut self, r: usize) {
        self.gap[r] = Fx::MAX;
        self.stalls[r] = 0;
    }

    /// Slot `r`, `gap` from where it is going, sets off for it again.
    /// Returns false, and gives up gathering, once tries in a row have
    /// brought it no nearer.
    fn try_again(&mut self, r: usize, gap: Fx) -> bool {
        if gap >= self.gap[r] {
            self.stalls[r] += 1;
        } else {
            self.stalls[r] = 0;
        }
        self.gap[r] = gap;
        if self.stalls[r] >= STALLS {
            self.go_idle(r);
            return false;
        }
        self.clock[r] = RETRY_TICKS;
        true
    }

    /// Whether slot `r` is on its way somewhere, or waiting to try again.
    fn travelling(&self, regs: &Regiments, r: usize) -> bool {
        regs.target[r].is_some() || self.clock[r] > 0
    }

    /// Whether slot `r` stands at the building with footprint `foot`; if
    /// not, it heads there.
    fn reach(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        r: usize,
        foot: [i32; 4],
    ) -> bool {
        if self.travelling(regs, r) {
            return false;
        }
        let way = Approach::of(regs, &units[usize::from(regs.unit[r])], r, foot);
        if way.gap > way.reach() {
            if self.try_again(r, way.gap) {
                way.walk(regs, r);
            }
            return false;
        }
        true
    }

    /// One tick of the economy: every worker on its round.
    pub(crate) fn update(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        kinds: &[ConquestUnit],
        structures: &Structures,
        stances: &Stances,
        out: u8,
    ) {
        for left in &mut self.crash_left {
            *left = left.saturating_sub(1);
        }
        // Regiments gone from their slots stop first, so what a dead worker
        // took goes back to its pile before the pile can be cleared away.
        for r in 0..self.step.len() {
            if self.step[r] != Step::Idle && !self.ours(regs, r) {
                self.stop(r);
            }
        }
        self.node_busy.fill(0);
        for r in 0..self.step.len() {
            if self.step[r] == Step::Filling {
                self.node_busy[usize::from(self.node[r])] += 1;
            }
        }
        // A pile nobody is filling a load from, and that holds nothing, is
        // gone.
        for n in self.real..self.node_full.len() {
            if self.node_full[n] > 0 && self.node_left[n] == 0 && self.node_busy[n] == 0 {
                self.node_full[n] = 0;
            }
        }
        // Each player's supply in use, counted at the first Grub brought in.
        let mut used = None;
        self.tune(regs, kinds, structures, &mut used);
        self.strongboxes(regs);
        let at = trade::Field {
            units,
            kinds,
            structures,
            stances,
            out,
        };
        for r in 0..self.step.len() {
            if self.step[r] == Step::Idle {
                continue;
            }
            if regs.morale_state[r].broken() {
                // Running for it (a Caravan: workers never rout); back to work
                // once rallied.
                self.leave_node(r);
                continue;
            }
            if regs.engaged[r].is_some() {
                continue;
            }
            self.clock[r] = self.clock[r].saturating_sub(1);
            let n = usize::from(self.node[r]);
            let kind = kinds.get(usize::from(regs.unit[r]));
            let burrows = kind.is_some_and(|u| u.burrows);
            let quick = kind.map_or(100, ConquestUnit::gather_percent);
            match self.step[r] {
                Step::ToPost | Step::Loading | Step::Hauling => {
                    self.trade_round(regs, &at, r, &mut used);
                }
                // Its pile is gone, even if another lies in its slot now.
                Step::ToNode if !self.is_live(n) || !self.same_node(r) => self.stop(r),
                Step::ToNode => self.walk_to_node(regs, r, n, burrows, quick),
                Step::Filling if self.clock[r] == 0 => self.fill(r, n),
                Step::Carrying if burrows => self.send_home(regs, kinds, structures, r, &mut used),
                Step::Carrying => self.carry(regs, units, kinds, structures, r, &mut used),
                Step::Idle | Step::Filling => {}
            }
        }
    }

    /// Walk to node `n`, and start filling once there and a place is free
    /// (a worker that `burrows` takes its load's flow home with it), at
    /// `quick` percent of the usual speed.
    fn walk_to_node(
        &mut self,
        regs: &mut Regiments,
        r: usize,
        n: usize,
        burrows: bool,
        quick: u32,
    ) {
        if !self.at_node(regs, r, n) {
            return;
        }
        let kind = self.node_resource[n];
        // A pile holds what it holds: none left, nothing more to take (it
        // is gone as soon as the others filling at it are done).
        if self.node_busy[n] >= kind.slots() || (self.is_pile(n) && self.node_left[n] == 0) {
            return;
        }
        self.node_busy[n] += 1;
        self.step[r] = Step::Filling;
        self.set_off(r);
        // The load is taken from the node now, so workers filling at once
        // can't take more than it holds. A dry node gives a whole load,
        // only slower.
        let left = self.node_left[n];
        self.taking[r] = kind.load().min(left) as u8;
        self.node_left[n] = left - u32::from(self.taking[r]);
        let quick = quick * self.rate_percent(n) / 100;
        let mut ticks = self.in_season(kind, kind.fill_ticks()) * 100 / quick.max(1);
        if left == 0 {
            ticks = ticks * 100 / DREGS_PERCENT;
        }
        if burrows {
            ticks += VEIN_FLOW_TICKS;
        }
        self.clock[r] = self.clock_for(ticks);
    }

    /// Whether worker slot `r` is at node `n`; if not, it heads there.
    fn at_node(&mut self, regs: &mut Regiments, r: usize, n: usize) -> bool {
        self.at_point(regs, r, self.node_at[n], NODE_REACH)
    }

    /// Whether slot `r` is within `reach` of `at`; if not, it heads there.
    fn at_point(&mut self, regs: &mut Regiments, r: usize, at: FxVec2, reach: Fx) -> bool {
        let here = regs.position[r];
        let reach = u64::from(reach.raw().unsigned_abs());
        if (at - here).length_sq_raw() > reach * reach {
            if regs.target[r].is_none()
                && self.clock[r] == 0
                && self.try_again(r, (at - here).length())
            {
                // A tile short on the side it comes from, so workers
                // arriving from different ways don't all crowd one point.
                let stand = at + (here - at).normalized();
                let h = regs.handle(r);
                regs.order(
                    h,
                    Order {
                        target: stand,
                        facing: None,
                        files: 0,
                        pace: Fx::ZERO,
                    },
                );
            }
            return false;
        }
        regs.target[r] = None;
        true
    }

    /// The load from node `n` is full: take it and head for a drop-off.
    fn fill(&mut self, r: usize, n: usize) {
        let kind = self.node_resource[n];
        let take = match self.taking[r] {
            0 => kind.load(),
            some => u32::from(some),
        };
        self.taking[r] = 0;
        self.node_busy[n] -= 1;
        self.load[r] = Some((kind, take as u8));
        self.step[r] = Step::Carrying;
        self.clock[r] = 0;
    }

    /// Carry the load to the nearest drop-off and put it in the store.
    fn carry(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        kinds: &[ConquestUnit],
        structures: &Structures,
        r: usize,
        used: &mut Option<[u32; MAX_PARTIES]>,
    ) {
        if self.travelling(regs, r) {
            return;
        }
        let Some((kind, _)) = self.load[r] else {
            self.step[r] = Step::ToNode;
            return;
        };
        let owner = regs.owner[r];
        let Some(foot) = structures.nearest_drop_off(owner, kind.drop_off(), regs.position[r])
        else {
            // Nowhere to take it: wait for one to go up.
            self.clock[r] = RETRY_TICKS;
            return;
        };
        if self.reach(regs, units, r, foot) {
            self.bank(regs, kinds, r, used);
        }
    }

    /// A burrowed worker's load comes home through the root-veins once it
    /// is at its node and the node is on its owner's veins; else it tries
    /// again in a while. (A worker sent elsewhere with a load takes it to
    /// its new node first.) One whose pile is gone and another laid in its
    /// slot goes on to where it was walking, as it would with the slot
    /// empty, or banks where it stands; never at the new pile.
    fn send_home(
        &mut self,
        regs: &mut Regiments,
        kinds: &[ConquestUnit],
        structures: &Structures,
        r: usize,
        used: &mut Option<[u32; MAX_PARTIES]>,
    ) {
        if self.clock[r] > 0 {
            return;
        }
        let n = usize::from(self.node[r]);
        let at = if self.same_node(r) {
            self.node_at[n]
        } else {
            // The old pile's spot is no longer known, but the way it was
            // walking there (a tile short of it, see `at_point`) is.
            regs.target[r].unwrap_or(regs.position[r])
        };
        if !self.at_point(regs, r, at, NODE_REACH) {
            return;
        }
        if !structures.on_veins(regs.owner[r], at) {
            self.clock[r] = RETRY_TICKS;
            return;
        }
        self.bank(regs, kinds, r, used);
    }

    /// Every tuned node works towards its next load, and yields it into
    /// its tuner's owner's store once done.
    fn tune(
        &mut self,
        regs: &Regiments,
        kinds: &[ConquestUnit],
        structures: &Structures,
        used: &mut Option<[u32; MAX_PARTIES]>,
    ) {
        if self.power_seen != Some(structures.power_stamp) {
            self.power_seen = Some(structures.power_stamp);
            let mut scratch = core::mem::take(&mut self.tune_scratch);
            let real = self.real;
            let left = &self.node_left;
            structures.tunings(
                &self.node_resource[..real],
                &self.node_at[..real],
                |n| left[n] == 0,
                |n| self.is_sealed(n),
                &mut scratch,
            );
            for (n, &tuner) in scratch.of.iter().enumerate() {
                let handle = tuner.map(|s| structures.handle(s));
                if handle != self.node_tuner[n] {
                    self.node_tuner[n] = handle;
                    self.tune_clock[n] = 0;
                }
                // Chords sing over seeps, not veins.
                let harmony = match (tuner, self.node_resource[n]) {
                    (Some(s), Resource::Grub) => {
                        structures.harmony_at(structures.owner_of(s), self.node_at[n])
                    }
                    _ => 0,
                };
                self.node_harmony[n] = harmony;
            }
            self.tune_scratch = scratch;
        }
        for n in 0..self.real {
            let kind = self.node_resource[n];
            // A tuner fallen since this tick's links works nothing.
            let Some(s) = self.node_tuner[n].and_then(|h| structures.resolve(h)) else {
                continue;
            };
            let left = self.node_left[n];
            // A hasted tuner works faster (see [`crate::powers`]).
            self.tune_clock[n] += structures.steps(s);
            let period = self.tune_period(n);
            if self.tune_clock[n] < period {
                continue;
            }
            // A hasted tuner's step past the load counts toward the next.
            self.tune_clock[n] -= period;
            // A dry node gives a whole load, only slower.
            let take = if left == 0 {
                kind.load()
            } else {
                kind.load().min(left)
            };
            self.node_left[n] = left.saturating_sub(take);
            if left > 0 && self.node_left[n] == 0 {
                // Run dry: its tuner may have a fuller node in reach.
                self.power_seen = None;
            }
            // A Symphony doubles what a chord's seeps yield (see
            // [`crate::abilities`]).
            let owner = structures.owner_of(s);
            let sung =
                kind == Resource::Grub && self.node_harmony[n] > 0 && structures.in_symphony(owner);
            let take = if sung { take * 2 } else { take };
            self.deposit(owner, kind, take, regs, kinds, used);
        }
    }

    /// Player `p`'s Grub income is cut by [`CRASH_PERCENT`] for `ticks`
    /// (a Market Crash); over another, the longer.
    pub(crate) fn crash(&mut self, p: PlayerId, ticks: u16) {
        if let Some(left) = self.crash_left.get_mut(usize::from(p)) {
            *left = (*left).max(ticks);
        }
    }

    /// Ticks left of player `p`'s Market Crash.
    #[cfg(test)]
    pub fn crashed_left(&self, p: PlayerId) -> u16 {
        self.crash_left.get(usize::from(p)).copied().unwrap_or(0)
    }

    /// Ticks between loads from tuned node `n`: slower once it runs dry,
    /// faster under a chord, and scaled by tempo.
    fn tune_period(&self, n: usize) -> u32 {
        let kind = self.node_resource[n];
        let mut ticks = self.in_season(kind, kind.tune_ticks());
        if self.node_left[n] == 0 {
            ticks = ticks * 100 / DREGS_PERCENT;
        }
        ticks = ticks * 100 / (100 + u32::from(self.node_harmony[n]));
        ticks = ticks * 100 / self.rate_percent(n);
        self.tempo(ticks)
    }

    /// How much the nodes tuned by building `h` yield a minute, as things
    /// stand: dry nodes, chords and tempo counted, before any upkeep cut
    /// to Grub.
    pub fn tuned_per_minute(&self, h: StructureHandle) -> u32 {
        (0..self.real)
            .filter(|&n| self.node_tuner[n] == Some(h))
            .map(|n| self.node_resource[n].load() * 60 * TICKS_PER_SECOND / self.tune_period(n))
            .sum()
    }

    /// `amount` of `kind` goes into player `p`'s store: Grub cut by their
    /// upkeep.
    fn deposit(
        &mut self,
        p: PlayerId,
        kind: Resource,
        amount: u32,
        regs: &Regiments,
        kinds: &[ConquestUnit],
        used: &mut Option<[u32; MAX_PARTIES]>,
    ) {
        match kind {
            Resource::Grub => {
                self.deposit_grub(p, amount * GRUB_SCALE, regs, kinds, used);
            }
            Resource::Marrow => {
                if let Some(m) = self.marrow.get_mut(usize::from(p)) {
                    *m = m.saturating_add(amount);
                }
            }
        }
    }

    /// `hundredths` of a Grub goes into player `p`'s store, cut by their
    /// upkeep.
    /// `p` earns `grub` Grub other than by gathering (a Tollgate's toll),
    /// less upkeep as gathered Grub is.
    pub(crate) fn earn_grub(
        &mut self,
        p: PlayerId,
        grub: u32,
        regs: &Regiments,
        kinds: &[ConquestUnit],
    ) {
        if grub > 0 {
            self.deposit_grub(p, grub * GRUB_SCALE, regs, kinds, &mut None);
        }
    }

    fn deposit_grub(
        &mut self,
        p: PlayerId,
        hundredths: u32,
        regs: &Regiments,
        kinds: &[ConquestUnit],
        used: &mut Option<[u32; MAX_PARTIES]>,
    ) {
        let p = usize::from(p);
        if p >= MAX_PARTIES {
            return;
        }
        let used = used.get_or_insert_with(|| self.supply_in_use(kinds, regs))[p];
        let mut kept = hundredths * upkeep_percent(used) / 100;
        if self.crash_left[p] > 0 {
            kept = kept * (100 - CRASH_PERCENT) / 100;
        }
        self.grub[p] = self.grub[p].saturating_add(kept);
    }

    /// Worker slot `r`'s load goes into its owner's store, and it goes back
    /// for more.
    fn bank(
        &mut self,
        regs: &Regiments,
        kinds: &[ConquestUnit],
        r: usize,
        used: &mut Option<[u32; MAX_PARTIES]>,
    ) {
        let Some((kind, amount)) = self.load[r] else {
            self.step[r] = Step::ToNode;
            return;
        };
        self.deposit(regs.owner[r], kind, u32::from(amount), regs, kinds, used);
        self.load[r] = None;
        self.step[r] = Step::ToNode;
        self.set_off(r);
    }

    pub(crate) fn hash_into(&self, regs: &Regiments, h: &mut StateHasher) {
        h.u32(self.gather_percent);
        h.u32(self.real as u32);
        if self.seeps_from < self.real {
            h.u32(self.seeps_from as u32);
            h.u16(self.sealed);
        }
        for i in 0..self.node_at.len() {
            // A free pile slot holds nothing to tell apart but how many
            // piles it has held: a worker about the last one reads it (see
            // `same_node`). Never held one, it hashes as it always did.
            if self.is_pile(i) && !self.is_live(i) {
                match self.node_gen[i] {
                    0 => h.u8(0),
                    held => {
                        h.u8(u8::MAX);
                        h.u16(held);
                    }
                }
                continue;
            }
            h.u8(1 + self.node_resource[i] as u8);
            h.i32(self.node_at[i].x.raw());
            h.i32(self.node_at[i].y.raw());
            h.u32(self.node_left[i]);
            h.u32(self.node_full[i]);
            h.u32(self.tune_clock[i]);
            // (The map's nodes are never laid again: always 0.)
            if self.is_pile(i) {
                h.u16(self.node_gen[i]);
            }
        }
        h.u32(self.posts.len() as u32);
        for at in &self.posts {
            h.i32(at.x.raw());
            h.i32(at.y.raw());
        }
        h.u32(self.closed);
        for v in self.hired {
            h.u32(v);
        }
        for p in 0..MAX_PARTIES {
            h.u32(self.grub[p]);
            h.u32(self.marrow[p]);
            h.u16(self.crash_left[p]);
        }
        for r in 0..self.step.len() {
            // A caravan's cargo outlives its orders, until it is banked or
            // dropped.
            let ours = self.ours(regs, r);
            let cargo = if ours { self.cargo[r] } else { 0 };
            if !ours || (self.step[r] == Step::Idle && self.load[r].is_none() && cargo == 0) {
                h.u8(0);
                continue;
            }
            h.u8(1 + self.step[r] as u8);
            h.u16(self.node[r]);
            if self.is_pile(usize::from(self.node[r])) {
                h.u16(self.pile_gen[r]);
            }
            let (kind, amount) = self.load[r].map_or((0, 0), |(k, a)| (k as u8 + 1, a));
            h.u8(kind);
            h.u8(amount);
            h.u16(self.clock[r]);
            h.u8(self.taking[r]);
            h.i32(self.gap[r].raw());
            h.u8(self.stalls[r]);
            self.hash_trade(r, cargo, h);
        }
    }
}
