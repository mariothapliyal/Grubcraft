//! Melee and ranged combat (docs/05-combat.md, docs/10-architecture.md).
//!
//! Each tick, in this order:
//! 1. [`Combat::before_move`] finds which enemy blocks touch (oriented
//!    rectangles plus a little reach). A regiment in contact is locked in
//!    melee with the nearest one, and stays locked with it until the lines
//!    are clearly apart; contact made at speed starts a charge. Regiments
//!    ordered to attack chase their target.
//! 2. [`Combat::push_lines`]: a regiment losing its melee gives ground and
//!    the enemies fighting it follow; one with nowhere to go is pinned.
//!    Lines that have drifted a little apart close up again.
//! 3. The regiments move (`Regiments::step_movement`).
//! 4. [`Combat::after_move`] resolves melee blows, looses and lands volleys,
//!    and removes regiments with no soldiers left.
//!
//! Every regiment strikes once a second, staggered by pool index so the work
//! spreads over the ticks. On its turn each of its soldiers who can reach the
//! foe strikes the enemy soldier across from him (see [`duel`]): the blow
//! lands with the chance to hit, and one that lands takes its damage, rolled
//! ±25% on the combat random stream, off that one man. Damage is carried in
//! 1/256ths of a hit point so small hits add up, and a soldier dies when his
//! own hit points run out (docs/28-soldier-combat.md, option B).

mod aimed;
mod block;
mod contact;
mod crowd;
mod duel;
mod grid;
mod melee;
mod push;
mod round;
mod volleys;

pub(crate) use block::Block;
pub use block::Side;
pub(crate) use melee::hurt;
pub use melee::{heart_percent, hit_percent};
pub(crate) use round::man_pos;
pub use volleys::VolleyView;
use volleys::Volleys;
pub(crate) use volleys::{Shot, TowerHit};

use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;

use gc_fixed::{Angle, Fx, FxVec2};

use crate::events::{Event, Shooter, VolleyId};
use crate::regiments::{RegimentHandle, Regiments, hash_handle};
use crate::room::Room;
use crate::sky::Air;
use crate::steering;
use crate::structures::TowerShot;
use crate::{PlayerId, Stances, StateHasher, TICKS_PER_SECOND, UnitStats, formation, tricks};

/// Percent of its full weight a melee blow lands with: the one knob for how
/// long fights last. Below 100, locked lines bleed (and so lose heart, see
/// [`crate::morale`]) more slowly and battles draw out without retuning any
/// unit.
pub const BATTLE_PACE_PERCENT: u64 = 70;
/// Percent of its full weight a volley lands with. Arrows are slowed half as
/// much as blows: the march into contact, when most of them are loosed,
/// takes as long as ever, and slowing them as much would rob archers of
/// their share of the fight.
pub const VOLLEY_PACE_PERCENT: u64 = (100 + BATTLE_PACE_PERCENT) / 2;
/// Ticks between a regiment's melee blows.
pub const STRIKE_INTERVAL: u32 = TICKS_PER_SECOND;
/// How far apart two blocks' edges can be and still fight, in tiles.
pub const REACH: Fx = Fx::from_ratio(1, 2);
/// A regiment locked in melee stays locked with its foe until their edges
/// are this far apart, in tiles: lines that shrink as soldiers fall or
/// turn to face each other don't brush apart, and a nearer enemy coming up
/// doesn't pull a regiment off the foe it is fighting.
const LET_GO: Fx = Fx::from_int(2);
/// A regiment locked in a fight with fewer than a quarter of its files able
/// to strike (its foe's side is full, or only a corner touches) for this
/// many turns in a row looks for a less crowded side to go round to.
pub const CROWDED_TURNS: u8 = 2;
/// How long a charge bonus lasts after contact, fading to nothing.
pub const CHARGE_TICKS: u16 = 3 * TICKS_PER_SECOND as u16;
/// How many ticks a regiment must have stepped forward since it last halted
/// or fought for hitting home to count as a charge: lines that brush apart
/// and close again, or a block that starts next to its foe, don't charge.
pub const RUN_UP_TICKS: u8 = TICKS_PER_SECOND as u8;
/// Falling back (docs/05-combat.md): a regiment pulls out of its fight to
/// this many tiles straight back from its foe, ...
pub const FALL_BACK_TILES: Fx = Fx::from_int(8);
/// ... and stops wherever it has got to after this long (8 s; at half pace
/// infantry covers the distance in about 5).
pub const FALL_BACK_TICKS: u16 = 8 * TICKS_PER_SECOND as u16;
/// Arrow flight speed, tiles per tick (20 tiles per second).
pub const MISSILE_SPEED: Fx = Fx::ONE;
/// Volleys in flight at once, across all players.
pub const MAX_VOLLEYS: usize = 2048;
/// Room for this many melee blows a tick per regiment the match holds:
/// about one regiment in twenty strikes on any one tick, with at most a
/// regiment's worth of soldiers each, so in all but the biggest battles
/// none are left untold.
const MAX_BLOWS_PER_REGIMENT: usize = 8;
/// A marching regiment stops short of a friendly block it would overlap by
/// more than this, in tiles (see [`Combat::friend_in_the_way`]).
const CROWDING: Fx = Fx::from_ratio(1, 4);
/// A regiment overlapping a friendly block by more than this, in tiles, is
/// pushing through it (or being pushed through): it slows and falls into
/// disorder. Neighbours in a line brushing or wheeling into each other
/// overlap less than this.
pub const PUSHING: Fx = Fx::ONE;
/// A regiment out of order takes this long to re-form once clear (3 s).
pub const DISORDER_TICKS: u8 = 3 * TICKS_PER_SECOND as u8;
/// At full disorder a regiment deals this much less melee damage, and
/// takes this much more, in percent.
pub const DISORDER_PERCENT: u64 = 20;
/// With nothing blocked within this many tiles a marching regiment still
/// keeps its spacing and goes round friends standing in its way (see
/// [`Combat::keep_apart`]), though it is in a base or near a wall; nearer
/// than that (a gateway, a ford, a street) a step aside would only push
/// it into the wall or the water.
pub(crate) const ELBOW_ROOM: i32 = 5;
/// Pushing into friends slows a regiment to this share of its pace, in
/// percent, once it is [`PUSH_RAMP`] past [`CROWDING`] deep.
const PUSH_PERCENT: i64 = 40;
const PUSH_RAMP: Fx = Fx::ONE;
/// `step` for a hero steered by hand shouldering through the friends ahead
/// of it: [`steering::SHOULDER_PERCENT`] of it once it is more than
/// [`CROWDING`] into them (the crowd check's own slowdown is for a march's
/// whole block; a hero is one small block and never gets deep enough).
pub(crate) fn shouldering(step: Fx, crowd: Fx) -> Fx {
    if crowd <= CROWDING {
        return step;
    }
    steering::percent_of(step, steering::SHOULDER_PERCENT).max(Fx::from_raw(1))
}

/// `step` slowed for pushing `crowd` tiles deep into friendly blocks:
/// untouched up to [`CROWDING`], then down to [`PUSH_PERCENT`] of it.
pub(crate) fn pushing(step: Fx, crowd: Fx) -> Fx {
    if crowd <= CROWDING {
        return step;
    }
    let deep = i64::from((crowd - CROWDING).min(PUSH_RAMP).raw());
    let percent = 100 - (100 - PUSH_PERCENT) * deep / i64::from(PUSH_RAMP.raw());
    Fx::from_raw((i64::from(step.raw()) * percent / 100) as i32).max(Fx::from_raw(1))
}
/// It waits this long behind a friend that is only standing or waiting,
/// then walks through, so no order is stuck for good. Friends locked in
/// melee are never walked through.
pub const PATIENCE: u16 = 3 * TICKS_PER_SECOND as u16;
/// With nothing blocked within this many tiles there is always room to
/// pass beside a friend, so nobody queues behind one (see
/// [`Combat::friend_in_the_way`]).
pub(crate) const OPEN_GROUND: i32 = 10;
/// Lines that push (docs/05-combat.md): a regiment losing the melee
/// exchange gives ground at up to this many tiles a tick (0.4 a second),
/// and the enemies fighting it follow.
pub const GIVE_GROUND: Fx = Fx::from_ratio(1, 50);
/// Charges by weight and speed (docs/05-combat.md): a charger weighs its
/// mass's heft once over for every this many hundredths of a tile a second
/// it hits home at (its momentum, see [`impact_percent`]), so cavalry at
/// the gallop (6.5 tiles a second) weighs 3.25 times its heft, a charger at
/// 4 twice (as every charge at the run did before speed counted) and
/// infantry at 3 one and a half times...
pub const PLOUGH_AT: u64 = 200;
/// ...against the heft of the ranks it hits: up to this many deep on its
/// front, one on its flank or rear (nobody braces a side), weighed by how
/// closely they stand (see [`hold_weight`], [`crate::Formation::hold_percent`]).
const PLOUGH_DEPTH: u16 = 4;

/// How heavy each man of regiment `i` comes on as it hits home, in
/// hundredths of a heft (see [`PLOUGH_AT`]): its heft times its momentum,
/// harder in a wedge.
pub(crate) fn run_weight(regs: &Regiments, units: &[UnitStats], i: usize) -> u16 {
    (units[regs.unit[i] as usize].mass.heft()
        * u64::from(regs.momentum[i])
        * regs.formation[i].charge_percent()
        / PLOUGH_AT)
        .clamp(1, u64::from(u16::MAX)) as u16
}

/// How heavily each man of regiment `j` stands against a charge on its
/// `front` or not, in hundredths of a heft: his heft times the ranks
/// behind him (up to [`PLOUGH_DEPTH`] on its front, one on a flank or rear,
/// since nobody braces a side), weighed by how closely they stand
/// ([`crate::Formation::hold_percent`]).
pub(crate) fn hold_weight(regs: &Regiments, units: &[UnitStats], j: usize, front: bool) -> u16 {
    let depth = if front {
        formation::ranks(regs.files[j], regs.models[j]).min(PLOUGH_DEPTH)
    } else {
        1
    };
    (units[regs.unit[j] as usize].mass.heft()
        * u64::from(depth)
        * regs.formation[j].hold_percent(front))
    .clamp(1, u64::from(u16::MAX)) as u16
}

/// The most a charge's speed can add to its unit's charge bonus, percent:
/// running downhill or at the run, faster than it marches.
const IMPACT_MAX_PERCENT: u64 = 150;
/// How hard regiment `i` hits home, in percent of its unit's charge: its
/// real speed over the last second (its momentum) against its own marching
/// speed. A charge from a standstill hits soft, one slowed by mud, woods
/// or a climb softer, one at the run or downhill harder, up to
/// [`IMPACT_MAX_PERCENT`].
pub(crate) fn impact_percent(regs: &Regiments, i: usize) -> u64 {
    let speed = u64::from(crate::regiments::hundredths_per_second(regs.speed[i]));
    if speed == 0 {
        return 0;
    }
    (u64::from(regs.momentum[i]) * 100 / speed).min(IMPACT_MAX_PERCENT)
}

/// A skirmisher steps back when an enemy melee block comes within this
/// many tiles of its own block, by this many tiles, looking every this
/// many ticks (staggered by slot); a step back lasts at most this long.
pub const SKIRMISH_GAP: Fx = Fx::from_int(6);
pub const SKIRMISH_STEP: Fx = Fx::from_int(8);
const BUCKETS: usize = 1024;
const EMPTY: u32 = u32::MAX;
const FINE_BUCKETS: usize = 256;
/// The end of a fine hash chain. Chains hold 16-bit regiment indexes to
/// save sim memory, which [`Capacities::MAX_REGIMENTS`] leaves room for.
///
/// [`Capacities::MAX_REGIMENTS`]: crate::Capacities::MAX_REGIMENTS
const FINE_EMPTY: u16 = u16::MAX;
/// The grid keeps each owner's regiments apart (by `owner % OWNER_SLOTS`) so a
/// search for enemies skips crowds of its own regiments, and a search for
/// friends only visits its own and its allies'.
const OWNER_SLOTS: usize = crate::MAX_PARTIES;
/// Grid cells one regiment may occupy before it is checked by everyone instead.
const MAX_CELLS_PER_REGIMENT: usize = 9;
/// Combat state that isn't per regiment: the volleys in flight, and scratch
/// space for the spatial hash. All of it is allocated when the match starts.
#[derive(Clone)]
pub struct Combat {
    /// Spatial hash: first entry per bucket, then a linked list of entries.
    /// A regiment has an entry in every cell its footprint (plus reach)
    /// covers, up to `MAX_CELLS_PER_REGIMENT`; bigger ones go in `big`.
    head: Vec<u32>,
    entry_next: Vec<u32>,
    /// The regiment of each entry: a `u16`, as in the finer hash, to keep
    /// the sim heap under its budget (regiment slots stay under
    /// `FINE_EMPTY`).
    entry_regiment: Vec<u16>,
    entries: usize,
    big: Vec<u32>,
    /// The finer hash: first regiment per bucket, the next in the same
    /// bucket, and the cell each was filed under (see `each_friend_near`).
    fine_head: Vec<u16>,
    fine_next: Vec<u16>,
    fine_cell: Vec<u16>,
    /// Every live regiment's footprint at the start of this tick.
    blocks: Vec<Block>,
    radius: Vec<Fx>,
    /// The biggest of `radius` this tick.
    max_radius: Fx,
    /// The furthest any regiment can step this tick (its speed, and never
    /// less than [`GIVE_GROUND`], the most a line that pushes moves it; a
    /// pushed regiment is in melee, so it doesn't also march). The grid is
    /// filled at the start of the tick, so searches during movement add
    /// this much slack.
    max_step: Fx,
    /// Per grid bucket and owner slot (as `head`): whether a regiment that
    /// may hold its ground this tick (fighting, standing or queuing) is
    /// listed there, so marching regiments far from any skip the search
    /// for friends in their way. `big_holder`: one too big for the grid is.
    holder: Vec<bool>,
    big_holder: bool,
    /// Per regiment: whether it is listed in `holder` this tick.
    marked: Vec<bool>,
    /// Per regiment: whether a player's hand is on it this tick (a hero
    /// with a live steer), so crowding never reads it as at ease.
    steered: Vec<bool>,
    /// Marks for visiting each regiment once per search (see `each_near`).
    seen: Vec<Cell<u32>>,
    search: Cell<u32>,
    /// By unit: whether it is a worker or a caravan (Conquest only, see
    /// [`Combat::set_civil`]); empty when none is.
    civil: Vec<bool>,
    /// By unit: the siege engine it is, in a Siege (see
    /// [`Combat::set_engines`]); empty outside one.
    engines: Vec<Option<crate::siege_kit::Engine>>,
    /// Ground each regiment gives this tick (see [`Combat::push_lines`]).
    give: Vec<FxVec2>,
    /// Where each regiment steps in [`Combat::push_lines`], worked out for
    /// everyone before anyone moves.
    steps: Vec<Option<FxVec2>>,
    /// Whether any regiment stayed locked with a foe out of reach this
    /// tick, so someone may close up (see [`Combat::close_up`]).
    drifted: bool,
    volleys: Volleys,
    /// Volleys loosed this tick: (volley, shooter, target), for vision
    /// and the tick's events.
    loosed: Vec<(VolleyId, Shooter, RegimentHandle)>,
    /// Sacs that came down this tick (see [`tricks::LARVA_SAC`]): whose and
    /// where. Hatched the same tick.
    pub(crate) sacs: Vec<(PlayerId, FxVec2)>,
    /// Tower volleys that came down this tick, one for each regiment they
    /// fell on (see [`crate::towers`]). No room is kept for them until a
    /// match has buildings ([`Combat::reserve_towers`]).
    tower_hits: Room<TowerHit>,
    /// Volleys that came down this tick, for the tick's events (kept only
    /// while `tell`: a rehearsal's world tells no one).
    landed: Vec<Event>,
    /// Melee blows struck this tick, for the screen (kept only while
    /// `tell`, and only as many as there is room for).
    blows: Room<Blow>,
    /// Aimed blows (see [`crate::steering`]) that found no soldier this
    /// tick, with where they were aimed (kept only while `tell`).
    whiffs: Vec<(RegimentHandle, Angle)>,
    tell: bool,
    /// How far the sky lets archers shoot, and how fast troops march (see
    /// [`crate::sky`]).
    air: Air,
}

/// One soldier's melee blow on another (docs/28-soldier-combat.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blow {
    pub striker: RegimentHandle,
    /// The striker's slot in his regiment.
    pub striker_slot: u8,
    pub target: RegimentHandle,
    /// The target's slot in his regiment when the blow landed. A man who
    /// is killed leaves it to the soldier from the regiment's last slot,
    /// who steps up into the gap.
    pub target_slot: u8,
    pub outcome: Outcome,
}

/// What a melee blow did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It missed, was parried or blocked, or glanced off without a wound.
    Parried,
    /// It landed and wounded him.
    Wounded,
    /// It landed and killed him, and with a blow to spare, as many more
    /// (`men` in all) of the soldiers who stepped up into his place.
    Killed { men: u8 },
}

/// Where every regiment is, borrowed field by field from [`Regiments`] so a
/// search can run while the caller changes other fields.
pub(crate) struct Placement<'a> {
    pub alive: &'a [bool],
    pub owner: &'a [PlayerId],
    pub band: &'a [u8],
    pub position: &'a [FxVec2],
    pub stances: &'a Stances,
}

/// Borrow where everyone is without borrowing the rest of the pool.
macro_rules! placement {
    ($regs:expr, $stances:expr) => {
        $crate::combat::Placement {
            alive: &$regs.alive,
            owner: &$regs.owner,
            band: &$regs.band,
            position: &$regs.position,
            stances: $stances,
        }
    };
}
pub(crate) use placement;

/// Whose regiments a search around a point visits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Whose {
    /// Every regiment of a party hostile to this one (what sight asks).
    Enemies(PlayerId),
    /// The regiments a regiment of this party in this band fights (see
    /// [`Stances::fights`]): what blows, morale and missiles ask.
    Foes(PlayerId, u8),
    Friends(PlayerId),
}

/// Parts of a hit point a shot's damage is counted in.
pub(crate) const SHOT_SCALE: u32 = 256;
/// The most one shot does, so that no table of units overflows what a
/// volley adds up to (see [`melee::falls_on`]).
const SHOT_MOST: u64 = u16::MAX as u64 * SHOT_SCALE as u64;

impl Combat {
    pub(crate) fn set_air(&mut self, air: Air) {
        self.air = air;
    }

    /// What the sky lets troops do now (see [`crate::sky`]).
    pub(crate) fn air(&self) -> Air {
        self.air
    }

    pub fn new(regiment_capacity: usize) -> Combat {
        debug_assert!(
            regiment_capacity <= usize::from(FINE_EMPTY),
            "too many regiments for the fine hash"
        );
        let none = RegimentHandle {
            index: 0,
            generation: 0,
        };
        Combat {
            air: Air::CLEAR,
            head: vec![EMPTY; BUCKETS * OWNER_SLOTS],
            entry_next: vec![EMPTY; regiment_capacity * MAX_CELLS_PER_REGIMENT],
            entry_regiment: vec![0; regiment_capacity * MAX_CELLS_PER_REGIMENT],
            entries: 0,
            big: Vec::with_capacity(regiment_capacity),
            fine_head: vec![FINE_EMPTY; FINE_BUCKETS],
            fine_next: vec![FINE_EMPTY; regiment_capacity],
            fine_cell: vec![0; regiment_capacity],
            blocks: vec![
                Block {
                    centre: FxVec2::ZERO,
                    forward: FxVec2::ZERO,
                    right: FxVec2::ZERO,
                    half_width: Fx::ZERO,
                    half_depth: Fx::ZERO,
                };
                regiment_capacity
            ],
            radius: vec![Fx::ZERO; regiment_capacity],
            max_radius: Fx::ZERO,
            max_step: GIVE_GROUND,
            holder: vec![false; BUCKETS * OWNER_SLOTS],
            big_holder: false,
            marked: vec![false; regiment_capacity],
            steered: vec![false; regiment_capacity],
            seen: vec![Cell::new(0); regiment_capacity],
            search: Cell::new(0),
            civil: Vec::new(),
            engines: Vec::new(),
            give: vec![FxVec2::ZERO; regiment_capacity],
            steps: vec![None; regiment_capacity],
            drifted: false,
            volleys: Volleys {
                alive: vec![false; MAX_VOLLEYS],
                owner: vec![0; MAX_VOLLEYS],
                target: vec![none; MAX_VOLLEYS],
                shooter: vec![Shooter::Regiment(none); MAX_VOLLEYS],
                from: vec![FxVec2::ZERO; MAX_VOLLEYS],
                aim: vec![FxVec2::ZERO; MAX_VOLLEYS],
                launch: vec![0; MAX_VOLLEYS],
                impact: vec![0; MAX_VOLLEYS],
                shots: vec![0; MAX_VOLLEYS],
                damage: vec![0; MAX_VOLLEYS],
                accuracy: vec![0; MAX_VOLLEYS],
                kind: vec![TowerShot::Arrows; MAX_VOLLEYS],
                tricks: vec![0; MAX_VOLLEYS],
                free: (0..MAX_VOLLEYS as u32).rev().collect(),
            },
            loosed: Vec::with_capacity(MAX_VOLLEYS),
            sacs: Vec::with_capacity(tricks::SACS_MOST),
            tower_hits: Room::NONE,
            landed: Vec::with_capacity(MAX_VOLLEYS),
            blows: Room::of(regiment_capacity * MAX_BLOWS_PER_REGIMENT),
            whiffs: Vec::new(),
            tell: true,
        }
    }

    /// A combat for a copy of this one's world: with the same workers and
    /// caravans (see [`Combat::set_civil`]).
    pub(crate) fn like(mut self, other: &Combat) -> Combat {
        self.civil.clone_from(&other.civil);
        self.engines.clone_from(&other.engines);
        self
    }

    /// This combat for a world that tells no one what happens in it.
    pub(crate) fn untold(self) -> Combat {
        Combat {
            landed: Vec::new(),
            blows: Room::NONE,
            whiffs: Vec::new(),
            tell: false,
            ..self
        }
    }

    /// The melee blows struck in the last tick, in the order they were
    /// struck (none in a world that tells no one). In a very big battle
    /// some may be left out when there is no room for them.
    pub(crate) fn blows(&self) -> &[Blow] {
        &self.blows
    }

    /// Tell which units are workers and caravans, by unit: they go about
    /// their business among the regiments, so they neither make room for
    /// friends standing in them nor are made room for.
    pub(crate) fn set_civil(&mut self, civil: impl Iterator<Item = bool>) {
        self.civil = civil.collect();
    }

    /// Tell which units are siege engines, by unit (a Siege's, see
    /// [`crate::siege_kit`]): they shoot and strike only buildings.
    pub(crate) fn set_engines(
        &mut self,
        engines: impl Iterator<Item = Option<crate::siege_kit::Engine>>,
    ) {
        self.engines = engines.collect();
    }

    /// The siege engine regiment `i` is, in a Siege.
    fn engine(&self, regs: &Regiments, i: usize) -> Option<crate::siege_kit::Engine> {
        self.engines
            .get(usize::from(regs.unit[i]))
            .copied()
            .flatten()
    }

    /// Whether regiment `i` is a worker or a caravan.
    pub(crate) fn civil(&self, regs: &Regiments, i: usize) -> bool {
        self.civil_unit(regs.unit[i])
    }

    /// Whether unit type `unit` is a worker or a caravan.
    pub(crate) fn civil_unit(&self, unit: crate::UnitId) -> bool {
        (self.civil.get(usize::from(unit))).is_some_and(|&c| c)
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        let v = &self.volleys;
        for i in 0..MAX_VOLLEYS {
            if !v.alive[i] {
                continue;
            }
            h.u32(i as u32);
            h.u8(v.owner[i]);
            hash_handle(h, Some(v.target[i]));
            h.i32(v.from[i].x.raw());
            h.i32(v.from[i].y.raw());
            h.i32(v.aim[i].x.raw());
            h.i32(v.aim[i].y.raw());
            h.u32(v.launch[i]);
            h.u32(v.impact[i]);
            h.u16(v.shots[i]);
            h.u32(v.damage[i]);
            h.u8(v.accuracy[i]);
            tricks::hash_into(v.tricks[i], h);
            if let Shooter::Tower(t) = v.shooter[i] {
                h.u32(t.index);
                h.u16(t.generation);
                // Nothing for arrows, so worlds without the stage 5
                // towers hash as they did.
                if v.kind[i] != TowerShot::Arrows {
                    h.u8(v.kind[i] as u8);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU8;

    use gc_fixed::FxVec2;

    use super::round::{men_under, nearest_man};
    use super::{Block, CROWDED_TURNS, SKIRMISH_STEP};
    use crate::scenario::{DRILL_UNITS, NORTH};
    use crate::test_util::{order, spawn};
    use crate::{Command, RegimentHandle, UnitStats, World};

    /// Drill unit 0: a melee block.
    const FOOT: u16 = 0;
    /// Drill unit 2: a block that shoots.
    const BOWS: u16 = 2;

    fn world() -> World {
        // Morale off, so nobody runs.
        let units: [UnitStats; 4] = DRILL_UNITS.map(|u| UnitStats { morale: 0, ..u });
        crate::test_util::world(&units)
    }

    /// Two blocks of foot of either side close enough to fight, and
    /// nobody yet striking: the second's handle, both slots, and both
    /// blocks.
    fn locked_pair(w: &mut World) -> (RegimentHandle, usize, usize, Block, Block) {
        let a = spawn(w, 0, FOOT, 60, 60);
        let b = spawn(w, 1, FOOT, 60, 52);
        let (i, j) = (
            w.regiments.resolve(a).unwrap(),
            w.regiments.resolve(b).unwrap(),
        );
        let (me, them) = (
            Block::of(&w.regiments, &w.units, i),
            Block::of(&w.regiments, &w.units, j),
        );
        (b, i, j, me, them)
    }

    /// Going round called off (here by a move order, which lifts the
    /// attack it went round for) leaves no count behind: its ticks on the
    /// way are not crowded turns of a later fight.
    #[test]
    fn a_round_called_off_leaves_no_crowded_turns() {
        let mut w = world();
        let h = spawn(&mut w, 0, FOOT, 60, 60);
        let i = w.regiments.resolve(h).unwrap();
        w.regiments.round[i] = NonZeroU8::new(1);
        w.regiments.crowded[i] = 30;
        w.regiments.attack_target[i] = None;
        w.tick(&[]);
        assert_eq!(w.regiments.round[i], None);
        assert_eq!(w.regiments.crowded[i], 0);
    }

    /// Crowded turns count in a row in one fight: when the fight ends (here
    /// its foe is gone) the count goes, so it cannot send the block round
    /// its next foe on the first crowded turn of that fight.
    #[test]
    fn a_fight_ended_leaves_no_crowded_turns() {
        let mut w = world();
        let a = spawn(&mut w, 0, FOOT, 60, 60);
        let b = spawn(&mut w, 1, FOOT, 60, 40);
        let i = w.regiments.resolve(a).unwrap();
        assert!(order(
            &mut w,
            0,
            Command::Attack {
                regiment: a,
                target: b,
            }
        ));
        for _ in 0..400 {
            if w.regiments.engaged[i].is_some() {
                break;
            }
            w.tick(&[]);
        }
        assert_eq!(w.regiments.engaged[i], Some(b), "never came to blows");
        // One crowded turn short of going round, and its foe is gone.
        w.regiments.crowded[i] = CROWDED_TURNS - 1;
        w.regiments.round[i] = None;
        assert!(w.regiments.despawn(b));
        w.tick(&[]);
        assert_eq!(w.regiments.engaged[i], None);
        assert_eq!(w.regiments.crowded[i], 0);
    }

    /// A fight left outside the combat step (here by `leave_fight`, as a
    /// fall back, a river or a vanishing foe leave it) keeps no crowded
    /// turns either: the next fight starts its count afresh.
    #[test]
    fn a_fight_left_elsewhere_leaves_no_crowded_turns() {
        let mut w = world();
        let a = spawn(&mut w, 0, FOOT, 60, 60);
        let b = spawn(&mut w, 1, FOOT, 60, 40);
        let i = w.regiments.resolve(a).unwrap();
        assert!(order(
            &mut w,
            0,
            Command::Attack {
                regiment: a,
                target: b,
            }
        ));
        for _ in 0..400 {
            if w.regiments.engaged[i].is_some() {
                break;
            }
            w.tick(&[]);
        }
        assert_eq!(w.regiments.engaged[i], Some(b), "never came to blows");
        w.regiments.crowded[i] = CROWDED_TURNS - 1;
        w.regiments.round[i] = None;
        w.regiments.leave_fight(i);
        w.tick(&[]);
        assert_eq!(w.regiments.engaged[i], Some(b), "took the fight up again");
        assert_eq!(w.regiments.crowded[i], 0);
    }

    /// Only turns it was free to go round count: one let go from holding
    /// fast still waits its crowded turns before it leaves its line.
    #[test]
    fn crowded_turns_held_fast_do_not_count() {
        let mut w = world();
        let (_, i, j, me, them) = locked_pair(&mut w);
        w.regiments.hold[i] = true;
        for _ in 0..CROWDED_TURNS + 1 {
            super::duel::crowded_out(&mut w.regiments, &w.nav, i, j, &me, &them);
        }
        assert_eq!(w.regiments.crowded[i], 0);
        w.regiments.hold[i] = false;
        super::duel::crowded_out(&mut w.regiments, &w.nav, i, j, &me, &them);
        assert_eq!(w.regiments.crowded[i], 1);
        assert_eq!(
            w.regiments.round[i], None,
            "went round on its first free turn"
        );
    }

    /// Going round a crowded fight is an attack on that foe: like an
    /// attack order it ends seeking the spot the block was once sent to,
    /// so losing sight of the foe within reach of that spot does not turn
    /// it back there.
    #[test]
    fn going_round_forgets_the_spot_it_was_sent_to() {
        let mut w = world();
        let (b, i, j, me, them) = locked_pair(&mut w);
        w.regiments.set_seeks_place(i, true);
        for _ in 0..CROWDED_TURNS {
            super::duel::crowded_out(&mut w.regiments, &w.nav, i, j, &me, &them);
        }
        assert!(
            w.regiments.round[i].is_some(),
            "found no side to go round to"
        );
        assert_eq!(w.regiments.attack_target[i], Some(b));
        assert!(!w.regiments.seeks_place(i), "still seeks its old spot");
    }

    /// A skirmisher sent to a spot, standing there, steps back from melee
    /// and keeps going back: the step back is not the order that sent it
    /// there, so it does not turn round to take its place at the spot
    /// again (towards the enemy it keeps away from).
    #[test]
    fn a_skirmisher_sent_to_a_spot_keeps_stepping_back() {
        let mut w = world();
        let s = spawn(&mut w, 0, BOWS, 60, 70);
        let spot = FxVec2::from_ints(60, 64);
        assert!(order(
            &mut w,
            0,
            Command::MoveTo {
                regiment: s,
                target: spot,
                facing: Some(NORTH),
                files: 0,
                pace: gc_fixed::Fx::ZERO,
                brigade: 0,
            }
        ));
        let i = w.regiments.resolve(s).unwrap();
        for _ in 0..400 {
            if w.regiments.target[i].is_none() {
                break;
            }
            w.tick(&[]);
        }
        assert_eq!(w.regiments.target[i], None, "never got to its spot");
        let spot = w.regiments.spot[i];
        assert!(order(
            &mut w,
            0,
            Command::Skirmish {
                regiment: s,
                on: true,
            }
        ));
        // A melee block comes near, north of it.
        let at = w.regiments.position[i];
        spawn(&mut w, 1, FOOT, at.x.floor_int(), at.y.floor_int() - 12);
        let mut backing = false;
        for _ in 0..60 {
            w.tick(&[]);
            if w.regiments.backing[i] > 0 {
                backing = true;
                break;
            }
        }
        assert!(backing, "never stepped back");
        let away = w.regiments.target[i].unwrap();
        assert!((away - spot).length() > SKIRMISH_STEP / 2);
        for _ in 0..40 {
            w.tick(&[]);
            if let Some(t) = w.regiments.target[i] {
                assert_eq!(t, away, "turned round towards {t:?}, its spot {spot:?}");
            }
        }
        assert!((w.regiments.position[i] - spot).length() > SKIRMISH_STEP / 2);
    }

    /// A blow on men running away falls on the one standing nearest.
    #[test]
    fn a_blow_on_a_rout_falls_on_the_nearest_man() {
        let mut w = world();
        let h = spawn(&mut w, 0, FOOT, 60, 60);
        let i = w.regiments.resolve(h).unwrap();
        let p = FxVec2::from_ints(70, 60);
        assert_ne!(nearest_man(&w.regiments, &DRILL_UNITS, i, p), 5);
        w.regiments.awake[i] = 1;
        w.regiments.men_of_mut(i)[5] = crate::bodies::Body {
            dx: 3 * 256,
            ..Default::default()
        };
        let at = super::round::man_pos(&w.regiments, &DRILL_UNITS, i, 5);
        let theirs = nearest_man(&w.regiments, &DRILL_UNITS, i, at);
        assert_eq!(theirs, 5);
    }

    /// A volley falls on the men under it: all of a block standing where
    /// it was aimed, part of one that has walked half out from under it.
    #[test]
    fn a_volley_falls_on_the_men_under_it() {
        let mut w = world();
        let h = spawn(&mut w, 0, FOOT, 60, 60);
        let i = w.regiments.resolve(h).unwrap();
        let r = &w.regiments;
        let block = Block::of(r, &DRILL_UNITS, i);
        let models = r.models[i];
        assert_eq!(men_under(r, &DRILL_UNITS, i, &block, block.centre), models);
        let at = block.centre + block.forward * (block.half_depth + gc_fixed::Fx::ONE);
        let under = men_under(r, &DRILL_UNITS, i, &block, at);
        assert!(under > 0 && under < models, "{under} of {models}");
        let away =
            block.centre + block.forward * (block.half_depth * 2 + gc_fixed::Fx::from_int(3));
        assert_eq!(men_under(r, &DRILL_UNITS, i, &block, away), 0);
    }

    /// Archers lead a marching block: the volley is aimed where it will
    /// stand when the arrows land, and at a block standing still, at it.
    #[test]
    fn a_volley_is_aimed_ahead_of_a_marching_block() {
        use super::volleys::Shot;
        use super::{MISSILE_SPEED, SHOT_SCALE, Shooter, TowerShot};
        let mut w = world();
        let h = spawn(&mut w, 0, FOOT, 60, 60);
        let i = w.regiments.resolve(h).unwrap();
        let shot = Shot {
            shooter: Shooter::Regiment(h),
            owner: 1,
            from: FxVec2::from_ints(60, 40),
            shots: 10,
            damage: 10 * SHOT_SCALE,
            accuracy: 50,
            kind: TowerShot::Arrows,
            tricks: 0,
        };
        let aim = |w: &mut World| {
            assert!(w.combat.loose(&w.regiments, i, shot, 0));
            w.combat.volleys().last().unwrap().aim
        };
        w.regiments.mark_positions();
        assert_eq!(aim(&mut w), w.regiments.position[i], "standing still");
        // It marched a tenth of a tile north this tick: 20 ticks of flight.
        let step = FxVec2::new(gc_fixed::Fx::ZERO, gc_fixed::Fx::from_ratio(1, 10));
        w.regiments.was_at[i] = w.regiments.position[i] - step;
        let ticks = FxVec2::from_ints(0, 20).length().raw() / MISSILE_SPEED.raw();
        let lead = step * gc_fixed::Fx::from_int(ticks);
        let got = aim(&mut w);
        assert_eq!(got, w.regiments.position[i] + lead);
    }

    /// The heaviest shots a table of units can ask for, loosed by a hero
    /// far past any level, still add up on a packed block caught behind.
    #[test]
    fn the_heaviest_volley_does_not_overflow() {
        use super::melee::{Fall, falls_on};
        use super::volleys::shot_damage;
        use super::{Block, SHOT_MOST, TowerShot};
        let mut w = world();
        let h = spawn(&mut w, 0, FOOT, 60, 60);
        let i = w.regiments.resolve(h).unwrap();
        w.regiments.missile_bonus[i] = u16::MAX;
        let heavy = crate::UnitStats {
            missile_damage: u16::MAX,
            ..w.units[usize::from(FOOT)]
        };
        let damage = shot_damage(&w.regiments, &heavy, i);
        assert_eq!(u64::from(damage), SHOT_MOST);
        let block = Block::of(&w.regiments, &w.units, i);
        let fall = Fall {
            owner: 1,
            from: block.centre - block.forward * gc_fixed::Fx::from_int(20),
            aim: block.centre,
            shots: crate::formation::MAX_MODELS,
            damage,
            accuracy: 100,
            tower: false,
            kind: TowerShot::Arrows,
            tricks: 0,
        };
        let (hurt, side) = falls_on(&w.regiments, &w.units, &w.terrain, i, &block, &fall);
        assert_eq!(side, super::block::Side::Rear);
        assert!(hurt > SHOT_MOST, "{hurt}");
    }
}
