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

use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;
use core::num::NonZeroU8;

use gc_fixed::{Angle, Fx, FxVec2, Pcg32};

use crate::brigades::Brigades;
use crate::conquest::Conquest;
use crate::events::{Event, Shooter, VolleyId};
use crate::morale::{MoraleState, SHOCK_FLANK, SHOCK_PINNED, SHOCK_REAR, WAVERING_DAMAGE_PERCENT};
use crate::nav::Nav;
use crate::regiments::{Order, RegimentHandle, Regiments, Strike, hash_handle};
use crate::room::Room;
use crate::sky::Air;
use crate::steering::{self, Aimed, Power, Steering};
use crate::structures::{StructureHandle, TowerShot};
use crate::terrain::Terrain;
use crate::towers::{
    BLAST_DENSITY_MAX, BLAST_SPLASH, BOLT_BIG_PERCENT, MAX_SPLASHED, SPLASH_PERCENT, big_to_bolt,
};
use crate::vision::{OFF_GUARD_DAMAGE_PERCENT, Vision};
use crate::{
    Formation, PlayerId, Stances, StateHasher, TICKS_PER_SECOND, UnitStats, formation, tricks,
    veterancy,
};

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
/// A regiment closing on its target this near (beyond both blocks' sizes)
/// looks for a freer side of it, if friends already fight on its own.
const APPROACH: Fx = Fx::from_int(6);
/// Going round gives up after this long and takes whatever fight it finds.
const ROUNDING_TICKS: u8 = 8 * TICKS_PER_SECOND as u8;
/// Locked lines that have drifted more than [`REACH`] apart close up again
/// at this many tiles a tick (a tile a second, slower than a walk).
const CLOSE_UP: Fx = Fx::from_ratio(1, 20);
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
/// Room for the tower hits of a tick: every volley landing at once could
/// be a tower's, and blasts splash a few more (past this a splash goes
/// untold to the towers' quirks, though it still hurts).
const TOWER_HITS: usize = 2 * MAX_VOLLEYS;
/// Room for this many melee blows a tick per regiment the match holds:
/// about one regiment in twenty strikes on any one tick, with at most a
/// regiment's worth of soldiers each, so in all but the biggest battles
/// none are left untold.
const MAX_BLOWS_PER_REGIMENT: usize = 8;
/// Ground covered per soldier in a "normal" block (0.8 × 0.8 tiles); denser
/// blocks take more arrow hits, looser ones fewer.
const REFERENCE_AREA_PER_SOLDIER: i64 = (Fx::ONE.raw() as i64 * 64) / 100;

/// A marching regiment stops short of a friendly block it would overlap by
/// more than this, in tiles (see [`Combat::friend_in_the_way`]).
const CROWDING: Fx = Fx::from_ratio(1, 4);
/// Marching regiments keep at least this much room, in tiles, from the
/// blocks of their friends (see [`Combat::keep_apart`]).
const KEEP_GAP: Fx = Fx::from_ratio(1, 2);
/// ... and start round a friend stopped in their way this far short of it.
const KEEP_LOOK: Fx = Fx::from_int(6);
/// A regiment with no friend within this many tiles of the room it keeps
/// may wait longer before it looks again: until one could have come near,
/// at most [`KEEP_QUIET_TICKS`].
const KEEP_QUIET: Fx = Fx::from_int(2);
const KEEP_QUIET_TICKS: u8 = 8;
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
/// Each regiment measures how deep it overlaps its friends every this many
/// ticks (staggered by index; 0.2 s, short against the 3 s it takes to
/// re-form).
const CROWD_EVERY: u32 = 4;
/// A regiment standing with no order steps at most this far, each time it
/// looks (see [`CROWD_EVERY`]), out of the friends standing in it (see
/// [`Combat::make_room`]): a walk of 1.25 tiles a second.
const ROOM_STEP: Fx = Fx::from_ratio(1, 4);
/// A regiment standing at ease makes way for a friend marching at it once
/// the marcher's front is this many tiles off, or nearer (see
/// [`Combat::make_way`]): about the time it takes to sidestep a block's
/// width while the marcher walks this far.
const WAY_AHEAD: Fx = Fx::from_int(6);
/// With an enemy this near, in tiles, a regiment doesn't make way.
const WAY_FOE: Fx = Fx::from_int(20);
/// A regiment still not back where it stood after making way, this many
/// looks (see [`CROWD_EVERY`]; 12 s) after the last friend marched by,
/// marches back to it as on any order: two that were shoved past each
/// other can wedge.
const WAY_PATIENCE: u8 = 60;
/// With nothing blocked within this many tiles a marching regiment still
/// keeps its spacing and goes round friends standing in its way (see
/// [`Combat::keep_apart`]), though it is in a base or near a wall; nearer
/// than that (a gateway, a ford, a street) a step aside would only push
/// it into the wall or the water.
pub(crate) const ELBOW_ROOM: i32 = 5;
/// A regiment sent where a friend stands, or is going, looks this many
/// places each way beside and behind the spot for one of its own, and
/// leaves this much room between itself and its neighbours there (see
/// [`Combat::own_place`]).
const PLACES: i32 = 3;
const PLACE_GAP: Fx = Fx::HALF;
/// It looks again, at the friends standing there too, each time it looks
/// while this near the spot, in tiles.
const PLACE_NEAR: Fx = Fx::from_int(8);
/// A friend whose place is further than this from a place's edge, in
/// tiles, isn't looked at for it (no block is as wide).
const PLACE_REACH: Fx = Fx::from_int(16);
/// It stays put when the friends standing in it push it less than this,
/// in tiles: wedged between two with nowhere to go, it doesn't shuffle to
/// and fro.
const ROOM_QUIET: Fx = Fx::from_ratio(1, 16);
/// Pushing into friends slows a regiment to this share of its pace, in
/// percent, once it is [`PUSH_RAMP`] past [`CROWDING`] deep.
const PUSH_PERCENT: i64 = 40;
const PUSH_RAMP: Fx = Fx::ONE;
/// Overlap past which neither the slowdown nor the disorder grows: the
/// crowd check stops looking once it finds this much, and stores no more.
const SATURATED: Fx = Fx::from_raw(CROWDING.raw() + PUSH_RAMP.raw());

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
/// How far past touching distance the crowd check looks, so a regiment
/// with no friend that near can march a few ticks without looking again.
const LOOK_AHEAD: Fx = Fx::from_int(2);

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
/// closely they stand (see [`hold_weight`], [`Formation::hold_percent`]).
const PLOUGH_DEPTH: u16 = 4;

/// A regiment losing the exchange by up to this share of the blows
/// traded, in percent (weighted by mass), holds its ground; losing by
/// [`DRIVEN_AT`] or more it gives ground at full pace.
const HOLDS_WITHIN: i64 = 20;
const DRIVEN_AT: i64 = 60;
/// How many regiments down a chain of fights a regiment looks for one
/// giving ground to follow (see [`Combat::follow`]).
const FOLLOW_HOPS: usize = 4;

/// How fast regiment `i` should be driven back, in percent of
/// [`GIVE_GROUND`], by the exchange so far: nothing while it holds its own
/// (or until both sides have struck, when nobody knows who is winning), all
/// of it once it is losing badly.
fn driven(regs: &Regiments, i: usize) -> u8 {
    let (dealt, taken) = (i64::from(regs.pressing[i]), i64::from(regs.pressed[i]));
    if regs.engaged[i].is_none() || dealt == 0 || taken == 0 {
        return 0;
    }
    let losing_by = 100 * (taken - dealt) / (taken + dealt);
    ((losing_by - HOLDS_WITHIN) * 100 / (DRIVEN_AT - HOLDS_WITHIN)).clamp(0, 100) as u8
}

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
/// ([`Formation::hold_percent`]).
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
/// A braced regiment stops a charge that comes at its points within this
/// angle of head-on (45 degrees); one that comes in more slantwise glances
/// off them into the ranks, as onto any other front.
const BRACED_ARC: u16 = 0x2000;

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

/// `bonus` scaled by `percent`, as a stored charge bonus.
fn scaled(bonus: u8, percent: u64) -> u8 {
    (u64::from(bonus) * percent / 100).min(u64::from(u8::MAX)) as u8
}

/// Whether regiment `i`, facing as it does, comes at `j` head on: within
/// [`BRACED_ARC`] of straight into `j`'s facing.
fn head_on(regs: &Regiments, i: usize, j: usize) -> bool {
    let off = regs.facing[j]
        .wrapping_add(Angle::HALF)
        .delta_to(regs.facing[i]);
    off.unsigned_abs() <= BRACED_ARC
}

/// A skirmisher steps back when an enemy melee block comes within this
/// many tiles of its own block, by this many tiles, looking every this
/// many ticks (staggered by slot); a step back lasts at most this long.
pub const SKIRMISH_GAP: Fx = Fx::from_int(6);
pub const SKIRMISH_STEP: Fx = Fx::from_int(8);
const SKIRMISH_EVERY: u32 = 5;
const SKIRMISH_TICKS: u8 = 5 * TICKS_PER_SECOND as u8;
/// Turns tried, either way, off straight back from the foe when that way
/// is blocked: about 30 and 60 degrees.
const SKIRMISH_TURNS: [u16; 2] = [0x1555, 0x2AAA];

/// Spatial hash cell edge, in tiles, and bucket count (a power of two).
const CELL_TILES: i32 = 16;
const BUCKETS: usize = 1024;
const EMPTY: u32 = u32::MAX;
/// A finer hash of each regiment's centre alone (cell edge in tiles, bucket
/// count), for the spacing look, which runs often over short distances.
const FINE_TILES: i32 = 4;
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
/// Every owner slot, for searches that look at friends and enemies alike.
const ALL_SLOTS: u32 = (1 << OWNER_SLOTS) - 1;

/// Whether a point of a regiment's rear edge, stepping back to `behind`,
/// meets the end of the ground: blocked ground, the map's edge, or water
/// behind a regiment standing on dry land (a river bank at its back).
fn ground_ends(
    terrain: &Terrain,
    nav: &Nav,
    party: PlayerId,
    map_tiles: u32,
    centre: FxVec2,
    behind: FxVec2,
) -> bool {
    let edge = Fx::from_int(map_tiles as i32);
    let off_map = map_tiles > 0
        && (behind.x < Fx::ZERO || behind.y < Fx::ZERO || behind.x > edge || behind.y > edge);
    off_map || nav.blocked(party, behind) || (terrain.wet(behind) && !terrain.wet(centre))
}

/// Whether regiments `i` and `j` can't lock in melee because one is falling
/// back from the other, which is in front of it, where it backs away in
/// good order (an enemy at its flank or rear catches it). `j`, the one `i`
/// would lock onto, only gets away after the tick it was ordered to fall
/// back: on that tick its foes still hold it, for their parting blow.
fn parted(regs: &Regiments, blocks: &[Block], i: usize, j: usize) -> bool {
    // A hero cutting its way out gets away whichever side its foes are on.
    let backs_away = |k: usize, from: usize| {
        regs.breaking_out(k) || blocks[k].side_facing(blocks[from].centre) == Side::Front
    };
    (regs.falling_back[i] > 0 && backs_away(i, j))
        || ((1..FALL_BACK_TICKS).contains(&regs.falling_back[j]) && backs_away(j, i))
}

/// Which side of a regiment something is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Front,
    Flank,
    Rear,
}

impl Side {
    /// Damage multiplier, percent, for blows landing on this side.
    pub const fn damage_percent(self) -> u64 {
        match self {
            Side::Front => 100,
            Side::Flank => 140,
            Side::Rear => 180,
        }
    }
}

/// A regiment's footprint as an oriented rectangle.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Block {
    pub(crate) centre: FxVec2,
    pub(crate) forward: FxVec2,
    pub(crate) right: FxVec2,
    pub(crate) half_width: Fx,
    pub(crate) half_depth: Fx,
}

impl Block {
    /// The point of the block nearest `p` (`p` itself inside it).
    pub(crate) fn nearest(&self, p: FxVec2) -> FxVec2 {
        let d = p - self.centre;
        let x = d
            .dot(self.right)
            .clamp(Fx::ZERO - self.half_width, self.half_width);
        let y = d
            .dot(self.forward)
            .clamp(Fx::ZERO - self.half_depth, self.half_depth);
        self.centre + self.right * x + self.forward * y
    }

    /// How far `p` is from the block (zero inside it).
    pub(crate) fn distance_to(&self, p: FxVec2) -> Fx {
        (p - self.nearest(p)).length()
    }

    pub(crate) fn of(regs: &Regiments, units: &[UnitStats], i: usize) -> Block {
        Block::at(regs, units, i, regs.position[i])
    }

    /// A block lined up with the map's axes: a building's footprint.
    pub(crate) fn square(centre: FxVec2, half_width: Fx, half_depth: Fx) -> Block {
        Block {
            centre,
            forward: FxVec2::new(Fx::ZERO, Fx::ONE),
            right: FxVec2::new(Fx::ONE, Fx::ZERO),
            half_width,
            half_depth,
        }
    }

    /// Regiment `i`'s block if its centre were at `centre`.
    fn at(regs: &Regiments, units: &[UnitStats], i: usize, centre: FxVec2) -> Block {
        let stats = &units[regs.unit[i] as usize];
        let (w, d) = stats.block_size_in(regs.formation[i], regs.files[i], regs.models[i]);
        let forward = regs.facing[i].to_vec();
        Block {
            centre,
            forward,
            right: FxVec2::new(-forward.y, forward.x),
            half_width: Fx::from_raw(w.raw() / 2),
            half_depth: Fx::from_raw(d.raw() / 2),
        }
    }

    /// Regiment `i`'s block if its centre were at `centre` and it faced
    /// `facing`.
    pub(crate) fn facing(
        regs: &Regiments,
        units: &[UnitStats],
        i: usize,
        centre: FxVec2,
        facing: Angle,
    ) -> Block {
        let forward = facing.to_vec();
        Block {
            forward,
            right: FxVec2::new(-forward.y, forward.x),
            ..Block::at(regs, units, i, centre)
        }
    }

    /// Regiment `i`'s block at `centre` at the frontage it was given,
    /// though it marches narrower now (see [`Regiments::narrowed`]).
    pub(crate) fn drawn_up(
        regs: &Regiments,
        units: &[UnitStats],
        i: usize,
        centre: FxVec2,
    ) -> Block {
        let stats = &units[regs.unit[i] as usize];
        let files = regs.frontage[i].max(regs.files[i]);
        let (w, d) = stats.block_size_in(regs.formation[i], files, regs.models[i]);
        Block {
            half_width: Fx::from_raw(w.raw() / 2),
            half_depth: Fx::from_raw(d.raw() / 2),
            ..Block::at(regs, units, i, centre)
        }
    }

    /// Radius of a circle that holds the block.
    pub(crate) fn radius(&self) -> Fx {
        self.half_width + self.half_depth
    }

    pub(crate) fn extent_along(&self, axis: FxVec2) -> Fx {
        self.half_width * self.right.dot(axis).abs()
            + self.half_depth * self.forward.dot(axis).abs()
    }

    /// Separating-axis test with `gap` of slack between the edges.
    pub(crate) fn touches(&self, other: &Block, gap: Fx) -> bool {
        let d = other.centre - self.centre;
        [self.forward, self.right, other.forward, other.right]
            .iter()
            .all(|&axis| {
                d.dot(axis).abs() <= self.extent_along(axis) + other.extent_along(axis) + gap
            })
    }

    /// How deep the two blocks overlap: the least they would have to move
    /// apart along any of their edges' directions to stop overlapping
    /// (zero when apart).
    fn overlap(&self, other: &Block) -> Fx {
        self.overlap_over(other, Fx::ZERO).unwrap_or(Fx::ZERO)
    }

    /// [`Block::overlap`], if it is more than `limit` (which is not
    /// negative): stops at the first axis that shows it isn't, as most
    /// pairs tested are close but not that deep.
    fn overlap_over(&self, other: &Block, limit: Fx) -> Option<Fx> {
        debug_assert!(
            limit >= Fx::ZERO,
            "overlap_over needs a limit of zero or more"
        );
        let d = other.centre - self.centre;
        let mut least = Fx::MAX;
        for axis in [self.forward, self.right, other.forward, other.right] {
            let depth = self.extent_along(axis) + other.extent_along(axis) - d.dot(axis).abs();
            if depth <= limit {
                return None;
            }
            least = least.min(depth);
        }
        Some(least)
    }

    /// The shortest way for this block out of `other`, if it is more than
    /// `limit` into it: how deep, and the way (a unit vector; along the
    /// axis when the two are dead level on it). The way for `other` out of
    /// this one is the opposite only when asked the same way round, as
    /// which axis is the shortest of two as short depends on the order.
    fn way_out(&self, other: &Block, limit: Fx) -> Option<(Fx, FxVec2)> {
        let d = self.centre - other.centre;
        let mut least = (Fx::MAX, FxVec2::ZERO);
        for axis in [self.forward, self.right, other.forward, other.right] {
            let along = d.dot(axis);
            let depth = self.extent_along(axis) + other.extent_along(axis) - along.abs();
            if depth <= limit {
                return None;
            }
            if depth < least.0 {
                let sign = match along.raw().signum() {
                    0 => Fx::ONE,
                    s => Fx::from_int(s),
                };
                least = (depth, axis * sign);
            }
        }
        Some(least)
    }

    /// The side of this block that faces `point`.
    pub(crate) fn side_facing(&self, point: FxVec2) -> Side {
        let d = point - self.centre;
        let along = d.dot(self.forward);
        let across = d.dot(self.right);
        // Compare |along| / half_depth with |across| / half_width without dividing.
        if (along.abs() * self.half_width).raw() >= (across.abs() * self.half_depth).raw() {
            if along.raw() >= 0 {
                Side::Front
            } else {
                Side::Rear
            }
        } else {
            Side::Flank
        }
    }
}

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

#[derive(Clone)]
struct Volleys {
    alive: Vec<bool>,
    owner: Vec<PlayerId>,
    target: Vec<RegimentHandle>,
    /// Who loosed it. Which regiment only earns it its kills and is told to
    /// viewers, so it isn't hashed; a tower's volley is aimed
    /// shot by shot and earns a Tollgate its toll, so towers are hashed.
    shooter: Vec<Shooter>,
    from: Vec<FxVec2>,
    aim: Vec<FxVec2>,
    launch: Vec<u32>,
    impact: Vec<u32>,
    shots: Vec<u16>,
    /// In 1/256 hit points, as [`Shot::damage`].
    damage: Vec<u32>,
    accuracy: Vec<u8>,
    /// What a tower loosed (arrows for every regiment's volley).
    kind: Vec<TowerShot>,
    /// What the regiment that loosed it does besides ([`UnitStats::tricks`]):
    /// a salvo bursts and acid sticks though its shooters fell meanwhile.
    tricks: Vec<u64>,
    free: Vec<u32>,
}

/// A tower volley that came down on a regiment this tick: what it did, for
/// the tower's quirks (see [`crate::towers`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct TowerHit {
    pub tower: StructureHandle,
    pub target: RegimentHandle,
    /// Where it was aimed.
    pub at: FxVec2,
    /// Soldiers it killed, and hit points it took.
    pub lost: u16,
    pub hp: u32,
    /// Whether this is the regiment it was loosed at, not one beside it
    /// that a blast splashed.
    pub aimed: bool,
}

/// What a volley that comes down is, for the damage it does.
struct Fall {
    owner: PlayerId,
    from: FxVec2,
    aim: FxVec2,
    shots: u16,
    damage: u32,
    accuracy: u8,
    /// A tower's shots are aimed one by one.
    tower: bool,
    kind: TowerShot,
    /// See [`Shot::tricks`].
    tricks: u64,
}

/// Parts of a hit point a shot's damage is counted in.
pub(crate) const SHOT_SCALE: u32 = 256;
/// The most one shot does, so that no table of units overflows what a
/// volley adds up to (see [`falls_on`]).
const SHOT_MOST: u64 = u16::MAX as u64 * SHOT_SCALE as u64;

/// A volley about to be loosed (see [`Combat::loose`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shot {
    pub shooter: Shooter,
    pub owner: PlayerId,
    pub from: FxVec2,
    pub shots: u16,
    /// What each shot that lands takes, in 1/[`SHOT_SCALE`] hit points: a
    /// light arrow gains from a veteran's rank as a heavy ball does.
    pub damage: u32,
    /// Percent of shots that land.
    pub accuracy: u8,
    /// What it is (arrows for any regiment's).
    pub kind: TowerShot,
    /// The shooter's [`UnitStats::tricks`] (none for a tower).
    pub tricks: u64,
}

/// One volley in flight, for presentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VolleyView {
    pub id: VolleyId,
    /// The regiment or tower that loosed it (it may have fallen since).
    pub shooter: Shooter,
    pub owner: PlayerId,
    pub from: FxVec2,
    pub aim: FxVec2,
    pub launch_tick: u32,
    pub impact_tick: u32,
    pub shots: u16,
    /// What it is: arrows, or a tower's bolt or blast.
    pub kind: TowerShot,
}

/// What a regiment at ease finds of the lanes of friends marching through
/// it (see [`Combat::make_way`]).
struct Lanes {
    /// How deep it stands in the lane it is deepest in.
    deepest: Fx,
    /// The way out of that lane, to the near side.
    out: FxVec2,
    /// Whether it stands within a step of a lane's edge, where a step back
    /// would take it into the lane again.
    edge: bool,
    /// Whether any friend near is marching at all.
    passing: bool,
}

/// Whether a regiment of `owner` with `berth` may be moved by the crowd
/// rules from `from` to `to`: never through what blocks it, onto ground it
/// can't stand on or a steep slope, nor off ground where its block fits
/// onto ground where it doesn't (a bank, the foot of a wall).
fn may_step(nav: &Nav, owner: u8, from: FxVec2, to: FxVec2, berth: u8) -> bool {
    !nav.blocks(owner, from, to)
        && nav.standable(owner, to)
        && !nav.steep(owner, to)
        && (nav.fits(owner, to, berth) || !nav.fits(owner, from, berth))
}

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

    pub(crate) fn civil_flags(&self) -> &[bool] {
        &self.civil
    }

    pub(crate) fn engine_flags(&self) -> &[Option<crate::siege_kit::Engine>] {
        &self.engines
    }

    /// Clear all combat state for a fresh untold scratch run of
    /// `regiment_capacity` regiments, growing buffers only when needed.
    pub(crate) fn reset_untold(
        &mut self,
        regiment_capacity: usize,
        civil: &[bool],
        engines: &[Option<crate::siege_kit::Engine>],
    ) {
        debug_assert!(
            regiment_capacity <= usize::from(FINE_EMPTY),
            "too many regiments for the fine hash"
        );
        let none = RegimentHandle {
            index: 0,
            generation: 0,
        };
        let zero_block = Block {
            centre: FxVec2::ZERO,
            forward: FxVec2::ZERO,
            right: FxVec2::ZERO,
            half_width: Fx::ZERO,
            half_depth: Fx::ZERO,
        };
        self.air = Air::CLEAR;
        self.head.fill(EMPTY);
        self.entry_next.clear();
        self.entry_next
            .resize(regiment_capacity * MAX_CELLS_PER_REGIMENT, EMPTY);
        self.entry_regiment.clear();
        self.entry_regiment
            .resize(regiment_capacity * MAX_CELLS_PER_REGIMENT, 0);
        self.entries = 0;
        self.big.clear();
        if self.big.capacity() < regiment_capacity {
            self.big.reserve(regiment_capacity - self.big.capacity());
        }
        self.fine_head.fill(FINE_EMPTY);
        self.fine_next.clear();
        self.fine_next.resize(regiment_capacity, FINE_EMPTY);
        self.fine_cell.clear();
        self.fine_cell.resize(regiment_capacity, 0);
        self.blocks.clear();
        self.blocks.resize(regiment_capacity, zero_block);
        self.radius.clear();
        self.radius.resize(regiment_capacity, Fx::ZERO);
        self.max_radius = Fx::ZERO;
        self.max_step = GIVE_GROUND;
        self.holder.fill(false);
        self.big_holder = false;
        self.marked.clear();
        self.marked.resize(regiment_capacity, false);
        self.steered.clear();
        self.steered.resize(regiment_capacity, false);
        self.seen.clear();
        self.seen.resize_with(regiment_capacity, || Cell::new(0));
        self.search.set(0);
        self.civil.clear();
        self.civil.extend_from_slice(civil);
        self.engines.clear();
        self.engines.extend_from_slice(engines);
        self.give.clear();
        self.give.resize(regiment_capacity, FxVec2::ZERO);
        self.steps.clear();
        self.steps.resize(regiment_capacity, None);
        self.drifted = false;
        self.volleys.alive.fill(false);
        self.volleys.owner.fill(0);
        self.volleys.target.fill(none);
        self.volleys.shooter.fill(Shooter::Regiment(none));
        self.volleys.from.fill(FxVec2::ZERO);
        self.volleys.aim.fill(FxVec2::ZERO);
        self.volleys.launch.fill(0);
        self.volleys.impact.fill(0);
        self.volleys.shots.fill(0);
        self.volleys.damage.fill(0);
        self.volleys.accuracy.fill(0);
        self.volleys.kind.fill(TowerShot::Arrows);
        self.volleys.tricks.fill(0);
        self.volleys.free.clear();
        self.volleys.free.extend((0..MAX_VOLLEYS as u32).rev());
        self.loosed.clear();
        self.sacs.clear();
        if self.tower_hits.capacity() > 0 {
            self.tower_hits = Room::NONE;
        }
        self.landed.clear();
        if self.blows.capacity() > 0 {
            self.blows = Room::NONE;
        }
        self.whiffs.clear();
        self.tell = false;
    }

    /// The melee blows struck in the last tick, in the order they were
    /// struck (none in a world that tells no one). In a very big battle
    /// some may be left out when there is no room for them.
    pub(crate) fn blows(&self) -> &[Blow] {
        &self.blows
    }

    /// The aimed blows of the last tick that struck nobody: (striker,
    /// aim), for [`Event::Whiff`].
    pub(crate) fn whiffs(&self) -> &[(RegimentHandle, Angle)] {
        &self.whiffs
    }

    /// The volleys loosed in the last tick: (volley, shooter, target).
    pub(crate) fn loosed(&self) -> &[(VolleyId, Shooter, RegimentHandle)] {
        &self.loosed
    }

    /// The tower volleys that came down in the last tick, one for each
    /// regiment they fell on.
    pub(crate) fn tower_hits(&self) -> &[TowerHit] {
        &self.tower_hits
    }

    /// Tell the towers of `hit`, while there is room (always, once
    /// [`Combat::reserve_towers`] has kept it; a tick never allocates).
    fn push_hit(&mut self, hit: TowerHit) {
        self.tower_hits.offer(hit);
    }

    /// Keep room for the tower hits a tick can have: a match with
    /// buildings calls this once, so a field battle's heap holds none.
    pub(crate) fn reserve_towers(&mut self) {
        self.tower_hits = Room::of(TOWER_HITS);
    }

    /// Loose `shot` at regiment slot `j`: it flies at [`MISSILE_SPEED`] to
    /// where the target will stand when it lands, if it keeps on as it
    /// moved this tick (archers lead a marching block). False when every
    /// volley is in flight.
    pub(crate) fn loose(&mut self, regs: &Regiments, j: usize, shot: Shot, tick: u32) -> bool {
        let Some(v) = self.volleys.free.pop() else {
            return false;
        };
        let v = v as usize;
        let now = regs.position[j];
        let ahead = ((now - shot.from).length().raw() / MISSILE_SPEED.raw()).max(1);
        let aim = now + regs.moved(j) * Fx::from_int(ahead);
        let flight = ((aim - shot.from).length().raw() / MISSILE_SPEED.raw()).max(1) as u32;
        let target = regs.handle(j);
        self.loosed.push((
            VolleyId {
                slot: v as u32,
                launch_tick: tick,
            },
            shot.shooter,
            target,
        ));
        let vs = &mut self.volleys;
        vs.alive[v] = true;
        vs.shooter[v] = shot.shooter;
        vs.owner[v] = shot.owner;
        vs.target[v] = target;
        vs.from[v] = shot.from;
        vs.aim[v] = aim;
        vs.launch[v] = tick;
        vs.impact[v] = tick + flight;
        vs.shots[v] = shot.shots;
        vs.damage[v] = shot.damage;
        vs.accuracy[v] = shot.accuracy;
        vs.kind[v] = shot.kind;
        vs.tricks[v] = shot.tricks;
        true
    }

    /// The volleys that came down in the last tick, as events.
    pub(crate) fn landed(&self) -> &[Event] {
        &self.landed
    }

    /// Volleys in flight, in pool order.
    pub fn volleys(&self) -> impl Iterator<Item = VolleyView> + '_ {
        let v = &self.volleys;
        (0..MAX_VOLLEYS)
            .filter(|&i| v.alive[i])
            .map(|i| VolleyView {
                id: VolleyId {
                    slot: i as u32,
                    launch_tick: v.launch[i],
                },
                shooter: v.shooter[i],
                owner: v.owner[i],
                from: v.from[i],
                aim: v.aim[i],
                launch_tick: v.launch[i],
                impact_tick: v.impact[i],
                shots: v.shots[i],
                kind: v.kind[i],
            })
    }

    /// The radius of the biggest block on the field at the start of this
    /// tick (the circle that holds it).
    pub(crate) fn max_radius(&self) -> Fx {
        self.max_radius
    }

    pub(crate) fn max_step(&self) -> Fx {
        self.max_step
    }

    fn bucket_of(cx: i32, cy: i32) -> usize {
        let h = (cx as u32).wrapping_mul(0x9E37_79B1) ^ (cy as u32).wrapping_mul(0x85EB_CA77);
        (h >> 22) as usize & (BUCKETS - 1)
    }

    fn fine_cell_of(p: FxVec2) -> (i32, i32) {
        (
            p.x.floor_int().div_euclid(FINE_TILES),
            p.y.floor_int().div_euclid(FINE_TILES),
        )
    }

    /// A fine cell packed into 16 bits, a byte a coordinate: cells 256
    /// apart share a key, which a search over a few cells never meets
    /// (the distance check sorts out the rest).
    fn fine_key((cx, cy): (i32, i32)) -> u16 {
        u16::from(cx as u8) | (u16::from(cy as u8) << 8)
    }

    fn fine_bucket_of(key: u16) -> usize {
        let (cx, cy) = (u32::from(key & 0xFF), u32::from(key >> 8));
        let h = cx.wrapping_mul(0x9E37_79B1) ^ cy.wrapping_mul(0x85EB_CA77);
        (h >> 21) as usize & (FINE_BUCKETS - 1)
    }

    /// Call `f(j, squared distance)` for every live regiment a regiment of
    /// `owner`'s in `band` doesn't fight whose centre is within `range` of `p` now, from the finer
    /// hash (filed at the start of the tick, so it allows for `max_step`).
    fn each_friend_near(
        &self,
        regs: &Placement,
        (owner, band): (PlayerId, u8),
        p: FxVec2,
        range: Fx,
        mut f: impl FnMut(usize, u64),
    ) {
        let slack = range + self.max_step;
        let (x0, y0) = Self::fine_cell_of(p - FxVec2::new(slack, slack));
        let (x1, y1) = Self::fine_cell_of(p + FxVec2::new(slack, slack));
        let range_sq = i64::from(range.raw()) * i64::from(range.raw());
        for y in y0..=y1 {
            for x in x0..=x1 {
                let key = Self::fine_key((x, y));
                let mut e = self.fine_head[Self::fine_bucket_of(key)];
                while e != FINE_EMPTY {
                    let j = e as usize;
                    e = self.fine_next[j];
                    // Another cell hashed to the same bucket.
                    if self.fine_cell[j] != key
                        || !regs.alive[j]
                        || (regs.stances).fights(owner, band, regs.owner[j], regs.band[j])
                    {
                        continue;
                    }
                    let d = (regs.position[j] - p).length_sq_raw();
                    if d as i64 <= range_sq {
                        f(j, d);
                    }
                }
            }
        }
    }

    /// The cells (x0, y0, x1, y1) a circle touches.
    fn cells(p: FxVec2, radius: Fx) -> (i32, i32, i32, i32) {
        let cell = |v: Fx| v.floor_int().div_euclid(CELL_TILES);
        (
            cell(p.x - radius),
            cell(p.y - radius),
            cell(p.x + radius),
            cell(p.y + radius),
        )
    }

    fn build_grid(&mut self, regs: &Regiments, units: &[UnitStats], steering: &Steering) {
        self.head.fill(EMPTY);
        self.entries = 0;
        self.big.clear();
        // Empty only the buckets filed last tick: cheaper than all of them.
        for i in 0..regs.alive.len() {
            self.fine_head[Self::fine_bucket_of(self.fine_cell[i])] = FINE_EMPTY;
        }
        self.max_radius = Fx::ZERO;
        self.max_step = GIVE_GROUND;
        for i in 0..regs.alive.len() {
            if !regs.alive[i] {
                continue;
            }
            self.blocks[i] = Block::of(regs, units, i);
            self.radius[i] = self.blocks[i].radius();
            self.max_radius = self.max_radius.max(self.radius[i]);
            // A step aside (at most a step, square to the march) adds up
            // to half again.
            self.max_step = self.max_step.max(regs.marched(i, regs.speed[i]) * 3 / 2);
            // A steered hero sprints half again as fast, and dodges.
            if steering.is_steered_slot(regs, i) {
                let sprint = regs.marched(i, regs.speed[i]) * 9 / 4;
                self.max_step = (self.max_step.max(sprint)).max(steering::dodge_step() * 3 / 2);
            }
            let key = Self::fine_key(Self::fine_cell_of(regs.position[i]));
            let b = Self::fine_bucket_of(key);
            self.fine_cell[i] = key;
            self.fine_next[i] = self.fine_head[b];
            self.fine_head[b] = i as u16;
            let (x0, y0, x1, y1) = Self::cells(regs.position[i], self.radius[i] + REACH);
            if ((x1 - x0 + 1) * (y1 - y0 + 1)) as usize > MAX_CELLS_PER_REGIMENT {
                self.big.push(i as u32);
                continue;
            }
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let b =
                        Self::bucket_of(x, y) * OWNER_SLOTS + regs.owner[i] as usize % OWNER_SLOTS;
                    let e = self.entries;
                    self.entries += 1;
                    self.entry_regiment[e] = i as u16;
                    self.entry_next[e] = self.head[b];
                    self.head[b] = e as u32;
                }
            }
        }
    }

    /// Call `f` for every live regiment not owned by `friend` whose footprint
    /// may come within `range` of `p` (a superset: callers check the real
    /// distance and whether it is hostile). A regiment can be visited more
    /// than once.
    pub(crate) fn near_enemies(
        &self,
        p: FxVec2,
        range: Fx,
        friend: PlayerId,
        mut f: impl FnMut(usize),
    ) {
        let (x0, y0, x1, y1) = Self::cells(p, range);
        let skip = friend as usize % OWNER_SLOTS;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let b = Self::bucket_of(x, y) * OWNER_SLOTS;
                for slot in (0..OWNER_SLOTS).filter(|&s| s != skip) {
                    let mut e = self.head[b + slot];
                    while e != EMPTY {
                        f(self.entry_regiment[e as usize] as usize);
                        e = self.entry_next[e as usize];
                    }
                }
            }
        }
        for &j in &self.big {
            f(j as usize);
        }
    }

    /// Call `f` once for every live regiment of `whose` whose centre is within
    /// `range` of `p`, as the grid saw them at the start of this tick. Friends
    /// are the party's own regiments and its allies'.
    pub(crate) fn each_near(
        &self,
        regs: &Placement,
        p: FxVec2,
        range: Fx,
        whose: Whose,
        mut f: impl FnMut(usize),
    ) {
        self.each_near_in(regs, p, range, range, whose, |j, _| f(j));
    }

    /// [`Combat::each_near`], looking only in the grid cells within `cells`
    /// of `p` (which may be less than `range` when the caller knows every
    /// regiment it wants is filed nearer), and telling `f` each one's
    /// squared distance from `p` (raw).
    fn each_near_in(
        &self,
        regs: &Placement,
        p: FxVec2,
        cells: Fx,
        range: Fx,
        whose: Whose,
        mut f: impl FnMut(usize, u64),
    ) {
        let (owner, band, friends) = match whose {
            Whose::Enemies(owner) => (owner, None, false),
            Whose::Foes(owner, band) => (owner, Some(band), false),
            Whose::Friends(owner) => (owner, None, true),
        };
        // Enemies can be in any slot but the party's own; friends only in
        // the slots of the party and its allies.
        let slots = if friends {
            regs.stances.friend_slots(owner, OWNER_SLOTS)
        } else {
            !(1 << (owner as usize % OWNER_SLOTS))
        };
        let range_sq = i64::from(range.raw()) * i64::from(range.raw());
        self.each_filed_once(p, cells, slots, regs.alive, |j| {
            let (o, b) = (regs.owner[j], regs.band[j]);
            let wanted = match band {
                Some(band) => regs.stances.fights(owner, band, o, b),
                None => regs.stances.hostile(owner, o) != friends,
            };
            if !wanted {
                return;
            }
            let d = (regs.position[j] - p).length_sq_raw();
            if d as i64 <= range_sq {
                f(j, d);
            }
        });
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

    /// The enemy regiment, not a worker or caravan, not broken and not of
    /// an owner in mask `banned`, with the lowest slot whose block touches
    /// regiment `i`'s at `gap`, as the grid saw them at the start of this
    /// tick (see [`crate::prisoners`]).
    pub(crate) fn catcher(
        &self,
        at: &Placement,
        regs: &Regiments,
        i: usize,
        gap: Fx,
        banned: u8,
    ) -> Option<usize> {
        let me = self.blocks.get(i)?;
        let range = self.radius[i] + self.max_radius + gap;
        let mut best: Option<usize> = None;
        self.each_near(
            at,
            at.position[i],
            range,
            Whose::Foes(at.owner[i], at.band[i]),
            |j| {
                if best.is_some_and(|b| b < j)
                    || self.civil(regs, j)
                    || regs.morale_state[j].broken()
                    || banned & crate::events::owner_bit(regs.owner[j]) != 0
                {
                    return;
                }
                if self.blocks.get(j).is_some_and(|b| me.touches(b, gap)) {
                    best = Some(j);
                }
            },
        );
        best
    }

    /// Whether a regiment of `i`'s side (its owner's or an ally's), other
    /// than `i`, still fighting (not a worker or caravan, not broken), has
    /// its centre within `range` of `i`'s.
    pub(crate) fn friend_fighting_near(
        &self,
        at: &Placement,
        regs: &Regiments,
        i: usize,
        range: Fx,
    ) -> bool {
        let mut found = false;
        self.each_near(
            at,
            at.position[i],
            range,
            Whose::Friends(at.owner[i]),
            |j| {
                found |= j != i && !self.civil(regs, j) && !regs.morale_state[j].broken();
            },
        );
        found
    }

    /// Call `f` for every other live friend of `i` whose bounding circle
    /// touches `i`'s. Any block overlapping `i`'s shares a point inside `i`'s
    /// circle, and every regiment is filed in each cell its circle touches,
    /// so only the cells under `i`'s own circle need looking in.
    fn each_friend_touching(
        &self,
        regs: &Regiments,
        stances: &Stances,
        i: usize,
        mut f: impl FnMut(usize),
    ) {
        let owner = regs.owner[i];
        let slots = stances.friend_slots(owner, OWNER_SLOTS);
        self.each_touching(regs, i, regs.position[i], slots, |j| {
            if !regs.fights(stances, i, j) {
                f(j);
            }
        });
    }

    /// The friendly block regiment `i`'s overlaps deepest at the start of
    /// this tick, if any: only men in the overlap can have their bodies
    /// touch (see [`crate::bodies`]; a body is narrower than the room each
    /// man has).
    pub(crate) fn friend_overlapped(
        &self,
        regs: &Regiments,
        stances: &Stances,
        i: usize,
    ) -> Option<usize> {
        let mut deepest: Option<(Fx, usize)> = None;
        let me = self.blocks[i];
        self.each_friend_touching(regs, stances, i, |j| {
            if let Some(depth) = me.overlap_over(&self.blocks[j], Fx::ZERO)
                && deepest.is_none_or(|(d, _)| depth > d)
            {
                deepest = Some((depth, j));
            }
        });
        deepest.map(|(_, j)| j)
    }

    /// Call `f` for every other live regiment filed under one of the owner
    /// `slots` whose bounding circle touches `i`'s with `i` standing at `p`.
    fn each_touching(
        &self,
        regs: &Regiments,
        i: usize,
        p: FxVec2,
        slots: u32,
        mut f: impl FnMut(usize),
    ) {
        // Up on a wall, a regiment touches and is touched by nobody.
        if regs.on_wall[i] {
            return;
        }
        self.each_filed_once(p, self.radius[i], slots, &regs.alive, |j| {
            let r = (self.radius[i] + self.radius[j]).raw() as u64;
            if j != i && !regs.on_wall[j] && (regs.position[j] - p).length_sq_raw() <= r * r {
                f(j);
            }
        });
    }

    /// Call `f` once for every live regiment filed in a grid cell within
    /// `radius` of `p` under one of the owner `slots` (a bit mask), or in
    /// `big`.
    fn each_filed_once(
        &self,
        p: FxVec2,
        radius: Fx,
        slots: u32,
        alive: &[bool],
        mut f: impl FnMut(usize),
    ) {
        let search = self.search.get().wrapping_add(1);
        self.search.set(search);
        if search == 0 {
            // Wrapped: forget every old mark so none can match by accident.
            self.seen.iter().for_each(|c| c.set(u32::MAX));
        }
        // Most entries are of regiments already seen in another cell, so
        // this test stays inline in the loops and only new ones call `f`.
        let first = |j: usize| {
            let new = self.seen[j].get() != search && alive[j];
            if new {
                self.seen[j].set(search);
            }
            new
        };
        let (x0, y0, x1, y1) = Self::cells(p, radius);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let b = Self::bucket_of(x, y) * OWNER_SLOTS;
                let mut left = slots & ((1 << OWNER_SLOTS) - 1);
                while left != 0 {
                    let slot = left.trailing_zeros() as usize;
                    left &= left - 1;
                    let mut e = self.head[b + slot];
                    while e != EMPTY {
                        let j = self.entry_regiment[e as usize] as usize;
                        if first(j) {
                            f(j);
                        }
                        e = self.entry_next[e as usize];
                    }
                }
            }
        }
        for &j in &self.big {
            let j = j as usize;
            if first(j) {
                f(j);
            }
        }
    }

    /// Note which grid cells hold regiments that may hold their ground this
    /// tick (see `holder`). Called after [`Combat::before_move`], before
    /// anyone moves.
    pub(crate) fn mark_holders(&mut self, regs: &Regiments, nav: &Nav) {
        self.holder.fill(false);
        self.big_holder = false;
        self.marked.fill(false);
        for i in 0..regs.alive.len() {
            if !regs.alive[i]
                || regs.morale_state[i].broken()
                || regs.on_wall[i]
                || !(regs.engaged[i].is_some()
                    || regs.held[i] > 0
                    || (regs.target[i].is_none() && regs.attack_target[i].is_none())
                    || !nav.open_around(regs.tread(i), regs.position[i], OPEN_GROUND))
            {
                continue;
            }
            self.marked[i] = true;
            let (x0, y0, x1, y1) = Self::cells(regs.position[i], self.radius[i]);
            if ((x1 - x0 + 1) * (y1 - y0 + 1)) as usize > MAX_CELLS_PER_REGIMENT {
                self.big_holder = true;
                continue;
            }
            for y in y0..=y1 {
                for x in x0..=x1 {
                    self.holder[Self::bucket_of(x, y) * OWNER_SLOTS
                        + regs.owner[i] as usize % OWNER_SLOTS] = true;
                }
            }
        }
    }

    /// Whether any regiment noted by [`Combat::mark_holders`] in the owner
    /// slots `slots` may be within `range` of `p`.
    fn holder_near(&self, p: FxVec2, range: Fx, slots: u32) -> bool {
        if self.big_holder {
            return true;
        }
        let (x0, y0, x1, y1) = Self::cells(p, range);
        (y0..=y1).any(|y| {
            (x0..=x1).any(|x| {
                let b = Self::bucket_of(x, y) * OWNER_SLOTS;
                (0..OWNER_SLOTS).any(|s| slots & (1 << s) != 0 && self.holder[b + s])
            })
        })
    }

    /// The friendly regiment regiment `i` would push into by moving its
    /// centre to `next`, if any: one whose block it would then overlap by
    /// more than [`CROWDING`], and by no less than it does now (moving out
    /// of an overlap is always allowed). Only friends
    /// holding their ground count: those fighting, waiting in a queue
    /// themselves, or standing still (the last two only for
    /// [`PATIENCE`]); and, also for [`PATIENCE`], friends marching ahead
    /// of it the same way (facing within a right angle of `dir`, its way),
    /// so blocks file through a ford one behind another instead of piling
    /// into each other. Routers neither wait nor are waited for. Only
    /// called in tight ground (see [`OPEN_GROUND`]); in the open, friends
    /// on the march pass through each other.
    pub(crate) fn friend_in_the_way(
        &self,
        regs: &Regiments,
        units: &[UnitStats],
        stances: &Stances,
        i: usize,
        next: FxVec2,
        dir: FxVec2,
    ) -> Result<usize, Fx> {
        if regs.morale_state[i].broken() {
            return Err(Fx::ZERO);
        }
        let patient = regs.held[i] < PATIENCE;
        let me = Block::at(regs, units, i, next);
        let reach = me.radius();
        // How far the search reached before it was narrowed. The holder
        // check and the centre filter keep it, so the result is unchanged:
        // friends that start holding during this tick aren't in the holder
        // grid, and are only found because a marked holder is near them.
        let wide = reach + self.max_radius + LOOK_AHEAD;
        let owner = regs.owner[i];
        if !self.holder_near(next, wide, stances.friend_slots(owner, OWNER_SLOTS)) {
            return Err(LOOK_AHEAD);
        }
        // A friend `j` counts only if its centre is within `reach +
        // radius[j] + 1 + LOOK_AHEAD` of `next` (the circle test below). It
        // started the tick at most `max_step` from where it is now, and is
        // filed in every cell its circle plus REACH touched then, so one of
        // those cells lies within `cells` of `next`.
        let cells = reach + Fx::ONE + LOOK_AHEAD + self.max_step - REACH;
        let mut found: Option<usize> = None;
        let mut gap = LOOK_AHEAD;
        self.each_near_in(
            &placement!(regs, stances),
            next,
            cells,
            wide,
            Whose::Friends(owner),
            |j, d| {
                if j == i
                    || found.is_some_and(|f| f < j)
                    || regs.morale_state[j].broken()
                    || regs.on_wall[j]
                {
                    return;
                }
                // Cheap circle test before the rectangles (radii from the
                // start of the tick, with a tile of slack).
                let touch = reach + self.radius[j] + Fx::ONE;
                let r = (touch + LOOK_AHEAD).raw() as u64;
                if d > r * r {
                    return;
                }
                // A friend marching on ahead only counts in tight ground
                // too (as `mark_holders` lists it): in the open, friends
                // on the march pass through each other.
                let ahead = || {
                    self.marked[j]
                        && (regs.position[j] - regs.position[i]).dot(dir) > Fx::ZERO
                        && regs.facing[j].to_vec().dot(dir) > Fx::ZERO
                        && regs.goes_first(j, i)
                };
                let holding = regs.engaged[j].is_some()
                    || (patient
                        && ((1..PATIENCE).contains(&regs.held[j])
                            || (regs.target[j].is_none() && regs.attack_target[j].is_none())
                            || ahead()));
                if !holding {
                    return;
                }
                let r = touch.raw() as u64;
                if d > r * r {
                    gap = gap.min((regs.position[j] - next).length() - touch);
                    return;
                }
                gap = Fx::ZERO;
                let them = Block::of(regs, units, j);
                // Where `i` stands now: the same block, before this step.
                let now = Block {
                    centre: regs.position[i],
                    ..me
                };
                if me
                    .overlap_over(&them, CROWDING)
                    .is_some_and(|after| now.overlap_over(&them, after).is_none())
                {
                    found = Some(j);
                }
            },
        );
        found.ok_or(gap)
    }

    /// How far marching regiment `i`, going along `dir`, steps aside this
    /// tick to keep its spacing from friendly blocks (docs/29, unit
    /// spacing), square to its way (right positive), at most `most`; and
    /// how many ticks it may wait before it looks again (`floor` at least).
    ///
    /// It steps out of each friend its block comes nearer than
    /// [`KEEP_GAP`] to beside it, or up to [`KEEP_LOOK`] ahead of it when
    /// the friend has no order or is fighting: all of the way, or half
    /// from a friend with an order and not fighting (which steps aside the
    /// other half itself). So blocks marching side by side push gently
    /// apart, and one stopped in the way is gone round. A friend with an
    /// order that stepped forward last tick, ahead and facing about the
    /// same way, is followed instead (only pushing into it slows, see
    /// [`Combat::crowding`]). Routers neither keep their spacing nor are
    /// kept from, and nor is a friend without an order standing on `goal`,
    /// so a block can squeeze in beside it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn keep_apart(
        &self,
        regs: &Regiments,
        units: &[UnitStats],
        stances: &Stances,
        i: usize,
        dir: FxVec2,
        goal: Option<FxVec2>,
        most: Fx,
        floor: u8,
    ) -> (Fx, u8) {
        if regs.morale_state[i].broken() || dir == FxVec2::ZERO {
            return (Fx::ZERO, floor);
        }
        let me = Block::of(regs, units, i);
        let right = FxVec2::new(-dir.y, dir.x);
        let (my_wide, my_long) = (me.extent_along(right), me.extent_along(dir));
        // The look runs KEEP_LOOK ahead but no further back or aside than
        // touching, so search a circle centred half the look ahead.
        let half = KEEP_LOOK / 2;
        let centre = me.centre + dir * half;
        let near = me.radius() + KEEP_GAP + half;
        // Friends further off than this can't come near enough before it
        // looks again (see the return).
        let reach = near + self.max_radius + KEEP_QUIET;
        let mut push = Fx::ZERO;
        // Whether no friend is within KEEP_QUIET of the room it keeps.
        let mut alone = true;
        self.each_friend_near(
            &placement!(regs, stances),
            (regs.owner[i], regs.band[i]),
            centre,
            reach,
            |j, d| {
                if j == i || regs.morale_state[j].broken() || regs.on_wall[j] {
                    return;
                }
                // In one brigade: each in step has its place, and one
                // ahead does not make room for one behind.
                if regs.leaves_be(i, j) {
                    return;
                }
                // Cheap circle test before the rectangles: how far apart
                // their circles are, past the room it keeps.
                let room = near + self.radius[j];
                let r = room.raw() as u64;
                if d > r * r {
                    let far = (room + KEEP_QUIET).raw() as u64;
                    alone &= d > far * far;
                    return;
                }
                alone = false;
                let them = Block::of(regs, units, j);
                let d = them.centre - me.centre;
                let (along, across) = (d.dot(dir), d.dot(right));
                let wide = my_wide + them.extent_along(right) + KEEP_GAP;
                let long = my_long + them.extent_along(dir) + KEEP_GAP;
                if across.abs() >= wide {
                    return;
                }
                let marching = regs.marching(j);
                if marching
                    && along > Fx::ZERO
                    && regs.stepped(j)
                    && them.forward.dot(dir) > Fx::from_ratio(7, 10)
                {
                    return;
                }
                // One stopped in the way ahead it starts round in good time.
                let ahead = if marching { Fx::ZERO } else { KEEP_LOOK };
                if along >= long + ahead || -along >= long {
                    return;
                }
                if !marching
                    && goal
                        .is_some_and(|g| (g - them.centre).length() < me.radius() + them.radius())
                {
                    return;
                }
                // Away from `j`; dead level, the lower slot gives way to its
                // right and the higher the other way (its left, or its
                // right too when the two face each other).
                let sign = match across.raw().signum() {
                    0 if i < j || them.forward.dot(dir) < Fx::ZERO => 1,
                    0 => -1,
                    s => -s,
                };
                let depth = wide - across.abs();
                // (One waiting for its place in a brigade does not step
                // aside itself: see [`crate::brigades`].)
                // One standing aside to make way for it (see
                // [`Combat::make_way`]) steps the other half.
                let share = if (marching && regs.pace[j] > Fx::ZERO) || regs.home[j].is_some() {
                    depth / 2
                } else {
                    depth
                };
                push += share * sign;
            },
        );
        // With no friend near, it needn't look again until one could be:
        // both may close at a full step a tick.
        let wait = if alone {
            (KEEP_QUIET.raw() / (2 * self.max_step.raw()).max(1))
                .clamp(0, i32::from(KEEP_QUIET_TICKS)) as u8
        } else {
            0
        };
        (push.clamp(-most, most), wait.max(floor))
    }

    /// Whether regiment `i`, marching along `dir`, could stand beside
    /// friend `j` instead of behind it: the ground is walkable all the way
    /// from where `i` stands to a place level with `j`, on one side or the
    /// other, clear of it.
    pub(crate) fn room_beside(
        &self,
        regs: &Regiments,
        units: &[UnitStats],
        nav: &Nav,
        i: usize,
        j: usize,
        dir: FxVec2,
    ) -> bool {
        let right = FxVec2::new(-dir.y, dir.x);
        let me = Block::of(regs, units, i);
        let them = Block::of(regs, units, j);
        let apart = me.extent_along(right) + them.extent_along(right);
        let here = regs.position[i];
        [apart, -apart]
            .iter()
            .any(|&d| nav.clear_line(regs.tread(i), here, them.centre + right * d))
    }

    /// Contacts, charges and chasing, before anyone moves this tick.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn before_move(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
        terrain: &Terrain,
        vision: &Vision,
        nav: &Nav,
        brigades: &Brigades,
        conquest: Option<&Conquest>,
        steering: &Steering,
        tick: u32,
    ) {
        self.build_grid(regs, units, steering);
        for i in 0..regs.alive.len() {
            self.steered[i] = regs.alive[i] && steering.live(regs, i, tick);
        }
        self.crowding(regs, units, stances, nav, brigades, conquest, tick);
        self.drifted = false;
        for i in 0..regs.alive.len() {
            if !regs.alive[i] {
                continue;
            }
            if regs.morale_state[i].broken() {
                // Running for their lives: nobody here is fighting back, or
                // backing away in order, or standing braced.
                regs.engaged[i] = None;
                regs.falling_back[i] = 0;
                regs.braced[i] = false;
                regs.hold[i] = false;
                regs.backing[i] = 0;
                continue;
            }
            // A hero a player steers hunts and goes round no one on its own.
            let steered = steering.steered(regs, i, tick);
            if steered {
                regs.end_round(i);
                regs.attack_target[i] = None;
            }
            // Going round a crowded fight (see `open_side`): it takes no
            // fight on the way.
            if regs.round[i].is_some() {
                if regs.attack_target[i].is_some() {
                    if regs.engaged[i].is_some() {
                        regs.leave_fight(i);
                    }
                    continue;
                }
                // Called off (another order): the ticks it spent on the
                // way are not crowded turns of its next fight.
                regs.end_round(i);
            }
            let me = self.blocks[i];
            // Locked in: a regiment keeps fighting the foe it is touching,
            // unless one of them is backing away from the other.
            let foe = regs.foe(i).filter(|&j| {
                regs.fights(stances, i, j)
                    && !regs.morale_state[j].broken()
                    && !parted(regs, &self.blocks, i, j)
                    && regs.meet(i, j)
            });
            let mut best = foe.filter(|&j| me.touches(&self.blocks[j], REACH));
            if best.is_none() {
                let mut nearest: Option<(u64, usize)> = None;
                let blocks = &self.blocks;
                let radius = &self.radius;
                self.near_enemies(me.centre, radius[i], regs.owner[i], |j| {
                    // Melee can't reach up a wall, nor down from one.
                    if !regs.fights(stances, i, j) || !regs.alive[j] || !regs.meet(i, j) {
                        return;
                    }
                    let them = &blocks[j];
                    // Cheap circle test before the rectangle one.
                    let d = (them.centre - me.centre).length_sq_raw();
                    let reach = (radius[i] + radius[j] + REACH).raw() as u64;
                    if d > reach * reach || !me.touches(them, REACH) || parted(regs, blocks, i, j) {
                        return;
                    }
                    if nearest.is_none_or(|(bd, bj)| (d, j) < (bd, bj)) {
                        nearest = Some((d, j));
                    }
                });
                best = nearest.map(|(_, j)| j);
            }
            if best.is_none() {
                // Drifted a little apart from its foe, with no other enemy in
                // reach: it stays locked while it closes up again (striking
                // only once back in reach, see `after_move`).
                best = foe.filter(|&j| me.touches(&self.blocks[j], LET_GO));
                self.drifted |= best.is_some();
            }
            let previous = regs.engaged[i];
            let was_engaged = previous.is_some();
            // Pushed or turned out of reach mid-fight: press back in, unless
            // given another order, standing braced, or the foe is falling
            // back or routing (it is let go: chasing is the hunters' work).
            if best.is_none()
                && !steered
                && regs.target[i].is_none()
                && regs.attack_target[i].is_none()
                && !regs.braced[i]
                && !regs.hold[i]
                && let Some(foe) = previous
                && regs
                    .resolve(foe)
                    .is_some_and(|j| regs.falling_back[j] == 0 && !regs.morale_state[j].broken())
            {
                // An attack, as `Regiments::attack` makes one: no longer
                // marching to a spot it was sent to stand at, so losing
                // sight of the foe later (which leaves it walking to where
                // the foe was seen) is not taken for coming up to its spot.
                regs.take_on(i, foe);
            }
            let engaged = best.map(|j| RegimentHandle {
                index: j as u32,
                generation: regs.generation[j],
            });
            if engaged != previous {
                // A new fight, or none: who is winning starts afresh.
                regs.pressing[i] = 0;
                regs.pressed[i] = 0;
                regs.giving[i] = 0;
                // A fight over, or one begun after none (however the last
                // one ended: falling back, swept off, its foe vanished),
                // leaves no crowded turns from before (`crowded_out`).
                // Turning straight from one foe to the next in the same
                // press keeps them: in a crush the nearest foe changes
                // often, and a block behind would never go round. (Going
                // round, it never comes here: see above.)
                if engaged.is_none() || previous.is_none() {
                    regs.crowded[i] = 0;
                }
            }
            regs.engaged[i] = engaged;
            if let Some(j) = best {
                if !was_engaged {
                    // Hitting home at speed after a run-up is a charge, but
                    // nobody charges out of a river or mud, or into either,
                    // from behind a shield wall, or while pushing through
                    // friends. A fight ends any march.
                    let charging = regs.target[i].is_some()
                        && regs.run_up[i] >= RUN_UP_TICKS
                        && regs.pace[i].raw() * 4 >= regs.speed[i].raw() * 3
                        && terrain.bears_charge(regs.position[i])
                        && terrain.bears_charge(regs.position[j])
                        && regs.formation[i].can_charge()
                        && regs.crowd[i] <= CROWDING;
                    let front = || self.blocks[j].side_facing(me.centre) == Side::Front;
                    // How hard it hits home: its speed over the last
                    // second against its marching speed.
                    let impact = impact_percent(regs, i);
                    if charging && regs.braced[j] && front() && head_on(regs, i, j) {
                        // Onto braced points: the charge is spent on them,
                        // its weight turned back on the charger, and the
                        // charger, stopped dead, loses its next blow and
                        // its ranks are thrown into disorder, the longer
                        // the faster it came. (The spears strike at once,
                        // as long weapons do when a foe comes at their
                        // points.)
                        let (mine, theirs) = (
                            terrain.charge_bonus(
                                regs.lore_of(i)
                                    .charge(units[regs.unit[i] as usize].charge_bonus),
                                regs.position[i],
                                regs.position[j],
                            ),
                            units[regs.unit[j] as usize].charge_bonus,
                        );
                        regs.charge[j] = CHARGE_TICKS;
                        regs.charge_bonus[j] = scaled(mine, impact).max(theirs);
                        regs.disorder_for(i, impact);
                        regs.strike[i] = Strike::Rest;
                        regs.momentum[i] = 0;
                    } else if charging {
                        regs.charge[i] = CHARGE_TICKS;
                        if units[regs.unit[i] as usize].has(tricks::TERROR) {
                            crate::morale::shake(
                                regs,
                                j,
                                tricks::TERROR_SHOCK,
                                crate::morale::WHY_TERROR,
                            );
                        }
                        // A wedge drives its point home harder, and speed
                        // harder still.
                        let bonus = terrain.charge_bonus(
                            regs.lore_of(i)
                                .charge(units[regs.unit[i] as usize].charge_bonus),
                            regs.position[i],
                            regs.position[j],
                        );
                        regs.charge_bonus[i] =
                            scaled(bonus, regs.formation[i].charge_percent() * impact / 100);
                        // Its men run on into the foe's at the speed they
                        // hit home at, as heavy as they came: heavy enough,
                        // they shove the ranks back off their slots and the
                        // regiment is driven back (see `crate::bodies`).
                        // (Routers are only run down.) Up onto high ground,
                        // it hits home too slowly to run in.
                        let uphill = terrain.downhill(regs.position[j], regs.position[i]);
                        if !regs.morale_state[j].broken() && !uphill && regs.models[i] > 1 {
                            regs.run_in[i] = crate::bodies::RUN_IN_TICKS;
                            regs.run_speed[i] = regs.momentum[i];
                            regs.run_weight[i] = run_weight(regs, units, i);
                            // Who runs into it: driven back only once its
                            // men are shoved (`ploughed`).
                            regs.ploughed_by[j] = Some(regs.handle(i));
                        }
                        // The charge is spent: to charge again at full
                        // weight it must pull out and run up again.
                        regs.momentum[i] = 0;
                    }
                    // Caught from the flank or rear while falling back.
                    regs.falling_back[i] = 0;
                    regs.target[i] = None;
                    // Long weapons hit first when lines meet, if the foe
                    // comes at their points.
                    if units[regs.unit[i] as usize].reach
                        && regs.strike[i] == Strike::Turn
                        && self.blocks[i].side_facing(self.blocks[j].centre) == Side::Front
                    {
                        regs.strike[i] = Strike::Early;
                    }
                }
                // A steered hero faces where its player turns it.
                if !steered {
                    regs.target_facing[i] =
                        Some(Angle::of_vec(regs.position[j] - regs.position[i]));
                }
            }
        }

        self.skirmish(regs, units, stances, vision, nav, conquest, tick);

        // Regiments ordered to attack close on their target (a skirmisher
        // stepping back first steps back).
        for i in 0..regs.alive.len() {
            if !regs.alive[i]
                || regs.engaged[i].is_some()
                || regs.morale_state[i].broken()
                || regs.backing[i] > 0
            {
                continue;
            }
            let Some(t) = regs.attack_target[i] else {
                continue;
            };
            let Some(j) = regs.resolve(t) else {
                regs.attack_target[i] = None;
                continue;
            };
            // Closing on a foe that friends already fight on the side it
            // would hit: it makes for a freer side at once (looking once a
            // second), rather than stack up behind them.
            if regs.round[i].is_none()
                && units[regs.unit[i] as usize].range.raw() == 0
                && !regs.on_wall[i]
                && (tick + i as u32).is_multiple_of(STRIKE_INTERVAL)
            {
                let near = self.radius[i] + self.radius[j] + APPROACH;
                if (regs.position[j] - regs.position[i]).length_sq_raw()
                    <= (near.raw() as u64).pow(2)
                {
                    regs.round[i] =
                        open_side(regs, nav, i, j, &self.blocks[i], &self.blocks[j], true)
                            .map(Round::pack);
                    regs.crowded[i] = 0;
                }
            }
            if regs.round[i].is_some() && regs.on_wall[j] {
                // Up on a wall: there is no side to go round to.
                regs.end_round(i);
            }
            if let Some(code) = regs.round[i] {
                // Going round: by the corner, then beside the side; there,
                // or long enough on the way, it takes the fight again.
                let mut round = Round::unpack(code);
                let (corner, side) = round.spots(&self.blocks[j], &self.blocks[i]);
                let near = |p: FxVec2, d: Fx| {
                    (p - regs.position[i]).length_sq_raw() <= (d.raw() as u64).pow(2)
                };
                round.corner &= !near(corner, Fx::ONE);
                regs.crowded[i] = regs.crowded[i].saturating_add(1);
                if (!round.corner && near(side, REACH)) || regs.crowded[i] >= ROUNDING_TICKS {
                    regs.end_round(i);
                } else {
                    regs.round[i] = Some(round.pack());
                    regs.target[i] = Some(if round.corner { corner } else { side });
                    regs.target_facing[i] = None;
                    continue;
                }
            }
            let range = terrain.range(
                vision.reach_at(units[regs.unit[i] as usize].range, j),
                regs.position[i],
                regs.position[j],
            );
            let to = regs.position[j] - regs.position[i];
            // At the front of a block falling back, it can't lock it, so it
            // waits there rather than walking into the block.
            let waits =
                parted(regs, &self.blocks, i, j) && self.blocks[i].touches(&self.blocks[j], REACH);
            if regs.on_wall[i] {
                // The wall holds it: it shoots what comes in range.
                continue;
            }
            if regs.on_wall[j] && range.raw() == 0 {
                // Melee from the ground can't reach a regiment on a wall.
                regs.attack_target[i] = None;
                continue;
            }
            // A target only heard in the dark is closed with until it is
            // seen, however far the bows reach.
            let shootable = range.raw() > 0
                && to.length() <= range
                && vision.sees(regs.owner[i], j, regs.owner[j]);
            if waits || shootable {
                regs.target[i] = None;
                regs.target_facing[i] = Some(Angle::of_vec(to));
            } else {
                regs.target[i] = Some(regs.position[j]);
                regs.target_facing[i] = None;
            }
        }
    }

    /// Skirmishers keep away from melee (see [`crate::Command::Skirmish`]):
    /// one that shoots, standing or closing to shoot, and isn't held, in a
    /// fight, at work or up on a wall, steps back [`SKIRMISH_STEP`] from
    /// the nearest enemy melee block it can see that is coming free (not
    /// fighting, routing or falling back) within [`SKIRMISH_GAP`] of it,
    /// straight away from it, or turned off that if the way is blocked,
    /// then turns to face it again. Cornered, it stands and fights.
    #[allow(clippy::too_many_arguments)]
    fn skirmish(
        &self,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
        vision: &Vision,
        nav: &Nav,
        conquest: Option<&Conquest>,
        tick: u32,
    ) {
        for i in 0..regs.alive.len() {
            if !regs.skirmish[i]
                || !regs.alive[i]
                || !(tick + i as u32).is_multiple_of(SKIRMISH_EVERY)
                || regs.hold[i]
                || regs.backing[i] > 0
                || regs.engaged[i].is_some()
                || regs.morale_state[i].broken()
                || regs.falling_back[i] > 0
                || regs.on_wall[i]
                || regs.held_fast(i)
                // Marching on its own orders: it goes where it was sent.
                || (regs.target[i].is_some() && regs.attack_target[i].is_none())
                || conquest.is_some_and(|c| c.has_job(regs, i))
            {
                continue;
            }
            let (me, owner) = (regs.position[i], regs.owner[i]);
            let mut nearest: Option<(Fx, usize)> = None;
            let radius = &self.radius;
            self.near_enemies(me, radius[i] + SKIRMISH_GAP, owner, |j| {
                if !regs.alive[j]
                    || !regs.fights(stances, i, j)
                    || units[regs.unit[j] as usize].range.raw() > 0
                    || regs.engaged[j].is_some()
                    || regs.falling_back[j] > 0
                    || regs.morale_state[j].broken()
                    || !regs.meet(i, j)
                    || !vision.sees(owner, j, regs.owner[j])
                {
                    return;
                }
                let gap = (regs.position[j] - me).length() - radius[i] - radius[j];
                if gap <= SKIRMISH_GAP && nearest.is_none_or(|(g, k)| (gap, j) < (g, k)) {
                    nearest = Some((gap, j));
                }
            });
            let Some((_, j)) = nearest else {
                continue;
            };
            let away = Angle::of_vec(me - regs.position[j]);
            let ways = core::iter::once(away).chain(SKIRMISH_TURNS.iter().flat_map(|&t| {
                [
                    away.wrapping_add(Angle(t)),
                    away.wrapping_add(Angle(t.wrapping_neg())),
                ]
            }));
            // Where the whole block fits, if it fits where it stands.
            let berth = regs.berth(units, i);
            let roomy = nav.fits(regs.tread(i), me, berth);
            let Some(to) = ways.map(|a| me + a.to_vec() * SKIRMISH_STEP).find(|&to| {
                nav.standable(regs.tread(i), to)
                    && (!roomy || nav.fits(regs.tread(i), to, berth))
                    && nav.clear_line(regs.tread(i), me, to)
            }) else {
                continue;
            };
            // The step back is not the order that sent it to its spot:
            // still seeking that place, the crowding look would turn it
            // round to the spot (or a place beside it), back towards the
            // enemy it is keeping away from. Nor is it a short drilled
            // move.
            regs.target[i] = Some(to);
            regs.set_seeks_place(i, false);
            regs.drill[i] = false;
            regs.target_facing[i] = Some(Angle::of_vec(regs.position[j] - to));
            regs.backing[i] = SKIRMISH_TICKS;
            regs.held[i] = 0;
            regs.clear[i] = 0;
        }
    }

    /// How deep each regiment overlaps friendly blocks (`crowd`, measured
    /// every [`CROWD_EVERY`] ticks), and the disorder that follows from it:
    /// full while overlapping by more than [`PUSHING`], fading over
    /// [`DISORDER_TICKS`] once clear. Routers neither crowd nor are
    /// crowded (they are past caring about order).
    #[allow(clippy::too_many_arguments)]
    fn crowding(
        &self,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
        nav: &Nav,
        brigades: &Brigades,
        conquest: Option<&Conquest>,
        tick: u32,
    ) {
        // The owner slots with a regiment marching: with none among its
        // friends, one at ease has nobody to make way for.
        let marching = (0..regs.alive.len())
            .filter(|&j| regs.alive[j] && regs.marching(j))
            .fold(0u32, |m, j| m | 1 << (regs.owner[j] as usize % OWNER_SLOTS));
        for i in 0..regs.alive.len() {
            if !regs.alive[i] {
                continue;
            }
            if regs.morale_state[i].broken() || self.civil(regs, i) {
                regs.crowd[i] = Fx::ZERO;
                regs.set_crowded(i, false);
                regs.disorder[i] = 0;
                continue;
            }
            if (tick + i as u32).is_multiple_of(CROWD_EVERY) {
                let me = self.blocks[i];
                let (mut deepest, mut into) = (Fx::ZERO, Fx::ZERO);
                self.each_friend_touching(regs, stances, i, |j| {
                    // Deeper than this changes nothing (see `SATURATED`).
                    if into < SATURATED
                        && !regs.morale_state[j].broken()
                        && !self.civil(regs, j)
                        && let Some(more) = me.overlap_over(&self.blocks[j], into)
                    {
                        deepest = deepest.max(more);
                        // Only pushing into a friend ahead slows it: the
                        // one in front marches on, so the two come apart.
                        if (regs.position[j] - regs.position[i]).dot(me.forward) > Fx::ZERO {
                            into = into.max(more);
                        }
                    }
                });
                regs.crowd[i] = into.min(SATURATED);
                regs.set_crowded(i, deepest > PUSHING);
                let made_way = (regs.home[i].is_some()
                    || marching & stances.friend_slots(regs.owner[i], OWNER_SLOTS) != 0)
                    && self.make_way(regs, units, stances, nav, brigades, conquest, i);
                if deepest > CROWDING && !made_way {
                    self.make_room(regs, units, stances, nav, conquest, i);
                }
                // Coming up to where it was sent, it looks whether a
                // friend has taken the place since.
                if regs.seeks_place(i)
                    && regs.attack_target[i].is_none()
                    && let Some(target) = regs.target[i].filter(|_| regs.marching(i))
                    && (target - regs.position[i]).length_sq_raw()
                        < (PLACE_NEAR.raw() as u64).pow(2)
                {
                    regs.target[i] = Some(self.own_place(regs, units, nav, i, target, true));
                }
            }
            if regs.crowded(i) {
                regs.disorder(i);
            } else {
                regs.disorder[i] = regs.disorder[i].saturating_sub(1);
            }
        }
    }

    /// Regiment `k`'s block as it will stand at `at` when it gets there:
    /// facing as it was told to, or the way it comes.
    fn arriving(regs: &Regiments, units: &[UnitStats], k: usize, at: FxVec2) -> Block {
        let mut block = Block::drawn_up(regs, units, k, at);
        let way = at - regs.position[k];
        let forward = match regs.target_facing[k] {
            Some(facing) => facing.to_vec(),
            None if way.length() > Fx::ONE => Angle::of_vec(way).to_vec(),
            None => block.forward,
        };
        block.forward = forward;
        block.right = FxVec2::new(-forward.y, forward.x);
        block
    }

    /// Where regiment `i`, whose order sent it to [`Regiments::spot`] and
    /// which is now going to `target` (the spot, or a place it was given
    /// beside it), should go so that it has a place of its own: `target`
    /// unless a friend of its own side is well into it (standing there,
    /// counted from `near` only, or on its way there), and then the free
    /// place nearest the spot among those up to [`PLACES`] blocks beside,
    /// before and behind it ([`PLACE_GAP`] apart), on ground where the
    /// block fits, not steep, and in plain sight of the spot. So regiments
    /// sent to one spot one after another (a rally point, an army all sent
    /// to the same place) draw up side by side and in ranks instead of on
    /// top of each other. `target` again when every place is taken;
    /// workers and caravans go where they are sent.
    pub(crate) fn own_place(
        &self,
        regs: &Regiments,
        units: &[UnitStats],
        nav: &Nav,
        i: usize,
        target: FxVec2,
        near: bool,
    ) -> FxVec2 {
        if self.civil(regs, i) {
            return target;
        }
        let spot = regs.spot[i];
        let owner = regs.owner[i];
        let from = regs.position[i];
        let mine = Combat::arriving(regs, units, i, target);
        // Far enough apart each way that neighbours can turn where they
        // stand.
        let step = mine.half_width.max(mine.half_depth) * 2 + PLACE_GAP;
        // The friends that could have any of the places, found once: all
        // of them when there are more than fit here.
        let counts = |j: usize| {
            j != i
                && regs.alive[j]
                && regs.owner[j] == owner
                && !regs.on_wall[j]
                && !regs.morale_state[j].broken()
                && !self.civil(regs, j)
        };
        // Where each stands: one stepped aside to make way stands where
        // it steps back to (see `Combat::make_way`).
        let place = |j: usize| regs.target[j].unwrap_or_else(|| regs.stands(j));
        let mut friends = [0usize; 256];
        let mut found = 0;
        {
            // Every place is within `out` of the spot, and its lane (from
            // near only) no longer than from here to the spot and on.
            let out = step * (2 * PLACES);
            let lane = if near {
                (spot - from).length() + out
            } else {
                Fx::ZERO
            };
            let reach = (mine.radius() + PLACE_REACH + lane + out + Fx::ONE).raw() as u64;
            for j in (0..regs.alive.len()).filter(|&j| counts(j)) {
                if (place(j) - spot).length_sq_raw() > reach * reach {
                    continue;
                }
                if found < friends.len() {
                    friends[found] = j;
                }
                found += 1;
            }
        }
        let taken = |at: FxVec2, fresh: bool| {
            let me = Block { centre: at, ..mine };
            // It keeps the place it has unless a friend is well into it
            // (it isn't sent off again for a friend that brushes it), and
            // takes a fresh one only where nobody touches it and it needn't
            // cross friends standing to get there.
            let deep = if fresh { Fx::ZERO } else { PUSHING };
            let way = at - from;
            let long = way.length();
            let lane = (fresh && near && long > Fx::ONE).then(|| {
                let forward = way.normalized();
                Block {
                    centre: from + way * Fx::HALF,
                    forward,
                    right: FxVec2::new(-forward.y, forward.x),
                    half_width: mine.half_width.min(mine.half_depth),
                    half_depth: long / 2,
                }
            });
            let reach = if lane.is_some() { long } else { Fx::ZERO };
            let reach = (me.radius() + PLACE_REACH + reach).raw() as u64;
            let has = |j: usize| {
                if (place(j) - at).length_sq_raw() > reach * reach {
                    return false;
                }
                match regs.target[j] {
                    // On its way to a place: it has it, unless this one
                    // is all but there and nearer its own (of two as near,
                    // the lower slot has it, so every pair agrees).
                    Some(goal) => {
                        (!near
                            || ((goal - regs.position[j]).length_sq_raw(), j)
                                < (way.length_sq_raw(), i))
                            && (me.overlap_over(&Combat::arriving(regs, units, j, goal), deep))
                                .is_some()
                    }
                    // Standing: counted only from near, as one sent off in
                    // the same breath has not got its order yet; one going
                    // for a foe has no place.
                    None if !near || regs.attack_target[j].is_some() => false,
                    None => {
                        let them = Block::drawn_up(regs, units, j, regs.stands(j));
                        me.overlap_over(&them, deep).is_some()
                            || lane.is_some_and(|l| l.overlap_over(&them, CROWDING).is_some())
                    }
                }
            };
            if found <= friends.len() {
                friends[..found].iter().any(|&j| has(j))
            } else {
                (0..regs.alive.len()).any(|j| counts(j) && has(j))
            }
        };
        // Moved aside for a friend that went elsewhere after all (one
        // given a new order in the same breath, say): back to the spot.
        if near && target != spot && !taken(spot, true) {
            return spot;
        }
        if !taken(target, false) {
            return target;
        }
        let berth = regs.berth(units, i);
        let mut best = (Fx::MAX, target);
        for rank in -PLACES..=PLACES {
            for file in -PLACES..=PLACES {
                let at = spot
                    + (mine.right * Fx::from_int(file) + mine.forward * Fx::from_int(rank)) * step;
                // The nearest to the spot, and of two as near the one on
                // its own side of it.
                let out = (at - spot).length();
                let far = out + (at - from).length() / 2;
                // The place it has is taken.
                if at != target
                    && far < best.0
                    && nav.fits(regs.tread(i), at, berth)
                    && !nav.steep(regs.tread(i), at)
                    && nav.clear_line(regs.tread(i), spot, at)
                    && !taken(at, true)
                {
                    best = (far, at);
                }
            }
        }
        best.1
    }

    /// Whether regiment `i` stands with nothing to do, free to shift
    /// where it stands: no order, no fight and no work (battering a
    /// building, say), in good order, not braced, held in a trap or
    /// re-forming, and not a worker or a caravan about its business.
    fn at_ease(&self, regs: &Regiments, conquest: Option<&Conquest>, i: usize) -> bool {
        regs.idle(i)
            && !self.steered[i]
            && regs.engaged[i].is_none()
            && !regs.morale_state[i].broken()
            && !regs.braced[i]
            && !regs.hold[i]
            && !regs.held_fast(i)
            && !regs.re_forming(i)
            && !self.civil(regs, i)
            && conquest.is_none_or(|c| !c.has_job(regs, i))
    }

    /// Regiment `i`, standing at ease with a friend marching at it, makes
    /// way: it sidesteps, facing as it faces, out of the marcher's lane
    /// (the side its middle is on), at three quarters of its pace (as
    /// [`crate::regiments`] sidesteps), never onto ground where its block
    /// doesn't fit. It looks for friends whose front is up to [`WAY_AHEAD`]
    /// off and that will still be marching when they get to it, and steps
    /// out of the lane of the one it is deepest in. Once none is coming it
    /// steps back to where it stood. So a brigade marches through an army
    /// at ease without pushing through it (and falling out of order with
    /// it). Whether it stepped, either way.
    #[allow(clippy::too_many_arguments)]
    fn make_way(
        &self,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
        nav: &Nav,
        brigades: &Brigades,
        conquest: Option<&Conquest>,
        i: usize,
    ) -> bool {
        if !self.at_ease(regs, conquest, i) {
            regs.home[i] = None;
            return false;
        }
        let me = self.blocks[i];
        let owner = regs.owner[i];
        let slots = stances.friend_slots(owner, OWNER_SLOTS);
        let pace = Self::way_pace(regs, i);
        let Lanes {
            deepest,
            out,
            edge,
            passing,
        } = self.lanes(regs, stances, nav, brigades, i, pace);
        let from = regs.position[i];
        // With a foe near it holds its ground: a line facing the enemy
        // doesn't open for friends going up, and one stepping aside could
        // step into the fight.
        let foe_near = || {
            let mut near = false;
            self.each_near(
                &placement!(regs, stances),
                from,
                WAY_FOE,
                Whose::Foes(owner, regs.band[i]),
                |_| near = true,
            );
            near
        };
        let stepping_out = deepest > Fx::ZERO && !(regs.home[i].is_none() && foe_near());
        let step = if stepping_out {
            // Not into a friend that won't give way (one holding its
            // ground, fighting, marching by): then it is pushed through,
            // as one standing its ground is.
            let step = out * deepest.min(pace);
            let gives_way = |j: usize| self.at_ease(regs, conquest, j);
            if !self.clear_to_step(regs, stances, i, step, |j| {
                (!gives_way(j)).then_some(CROWDING)
            }) {
                return false;
            }
            step
        } else if edge {
            // Not back until the march is by.
            return regs.home[i].is_some();
        } else if let Some(home) = regs.home[i] {
            regs.way_wait[i] = if passing {
                0
            } else {
                regs.way_wait[i].saturating_add(1)
            };
            if regs.way_wait[i] >= WAY_PATIENCE {
                // Wedged (two shoved past each other, say): it marches
                // back, as on any order, going round friends in the way and
                // drawing up beside the place if one has settled on it.
                let facing = Some(regs.facing[i]);
                let back = Order {
                    target: home,
                    facing,
                    files: 0,
                    pace: Fx::ZERO,
                };
                // (Still waiting for a way on, if it was.)
                let waits = regs.plan(i).waits;
                if regs.order(regs.handle(i), back) {
                    regs.set_wait(i, waits);
                    regs.spot[i] = home;
                    regs.set_seeks_place(i, true);
                }
                return false;
            }
            // A friend that has settled on the ground it stood on since
            // keeps it: it stands where it is now, as one with no ground
            // to step back to.
            let at_home = Block { centre: home, ..me };
            let mut lost = false;
            self.each_touching(regs, i, home, slots, |j| {
                lost = lost
                    || !regs.fights(stances, i, j)
                        && !regs.marching(j)
                        && regs.home[j].is_none()
                        && at_home.overlap_over(&self.blocks[j], CROWDING).is_some();
            });
            if lost {
                regs.home[i] = None;
                return false;
            }
            let whole = home - from;
            let length = whole.length();
            // Near enough is there.
            if length < ROOM_QUIET {
                regs.home[i] = None;
                return false;
            }
            let back = if length <= pace {
                whole
            } else {
                FxVec2::new(whole.x / length, whole.y / length) * pace
            };
            // Straight back, or where a friend is in the way of that, square
            // along its front or its flank only.
            // Failing that too, shouldering friends at ease aside (who
            // step back in turn), so a ring of friends that settled round
            // it since never keeps it out for good.
            let ways = [
                back,
                me.right * back.dot(me.right),
                me.forward * back.dot(me.forward),
            ];
            let Some(back) = [false, true]
                .into_iter()
                .flat_map(|shoulder| ways.map(|b| (b, shoulder)))
                .find(|&(b, shoulder)| {
                    b != FxVec2::ZERO
                        && self.clear_to_step(regs, stances, i, b, |j| {
                            // One standing aside itself with the higher
                            // slot (the lower goes back first, so two never
                            // wait on each other) is shoved out of the way
                            // and steps back in turn (see `make_room`); with
                            // `shoulder` so is any friend at ease.
                            let aside = regs.home[j].is_some();
                            let yields = (aside && j > i)
                                || (shoulder && !aside && self.at_ease(regs, conquest, j));
                            Some(if yields { PUSHING / 2 } else { CROWDING })
                        })
                })
                .map(|(b, _)| b)
            else {
                return false;
            };
            if back == whole {
                regs.home[i] = None;
            }
            back
        } else {
            return false;
        };
        let to = from + step;
        if may_step(nav, regs.tread(i), from, to, regs.berth(units, i)) {
            if stepping_out && regs.home[i].is_none() {
                regs.home[i] = Some(from);
                regs.way_wait[i] = 0;
            }
            regs.position[i] = to;
            return true;
        }
        // Nowhere to step back to: it stands where it is now.
        if deepest == Fx::ZERO {
            regs.home[i] = None;
        }
        false
    }

    /// The lanes of friends marching right through regiment `i` (see
    /// [`Combat::make_way`]), which sidesteps `pace` a look.
    fn lanes(
        &self,
        regs: &Regiments,
        stances: &Stances,
        nav: &Nav,
        brigades: &Brigades,
        i: usize,
        pace: Fx,
    ) -> Lanes {
        let me = &self.blocks[i];
        let owner = regs.owner[i];
        let slots = stances.friend_slots(owner, OWNER_SLOTS);
        let mut lanes = Lanes {
            deepest: Fx::ZERO,
            out: FxVec2::ZERO,
            edge: false,
            passing: false,
        };
        self.each_filed_once(
            me.centre,
            self.radius[i] + WAY_AHEAD,
            slots,
            &regs.alive,
            |j| {
                if j == i
                    || !regs.marching(j)
                    || regs.morale_state[j].broken()
                    || regs.on_wall[j]
                    || self.civil(regs, j)
                    || regs.fights(stances, i, j)
                {
                    return;
                }
                lanes.passing = true;
                let them = &self.blocks[j];
                // Its lane: from where it is the way it walks now (its
                // route's next leg, or the point its brigade steers it at),
                // as wide as it is across the way, as far as where it is
                // sent (a brigade's member: the end of its march). Only one
                // that goes right through and on past counts: one coming to
                // stand beside it, or where it stands, finds a place (see
                // `Combat::own_place`).
                let Some(target) = regs.target[j] else {
                    return;
                };
                let toward = nav.steer(j, target).map_or(target, |(point, _)| point);
                let ahead = (toward - them.centre).normalized();
                if ahead == FxVec2::ZERO {
                    return;
                }
                let its_length = them.extent_along(ahead);
                let to_me = me.centre - them.centre;
                let along = to_me.dot(ahead);
                let my_length = me.extent_along(ahead);
                if along - my_length >= its_length + WAY_AHEAD
                    || along + my_length <= Fx::ZERO - its_length
                {
                    return;
                }
                // Measured only for one coming its way, as most are not.
                let end = brigades.of(regs, j).map_or(target, |(_, end)| end);
                if along + my_length >= (end - them.centre).length() - its_length {
                    return;
                }
                let right = FxVec2::new(Fx::ZERO - ahead.y, ahead.x);
                let its_width = them.extent_along(right);
                let across = to_me.dot(right);
                let depth = its_width + me.extent_along(right) - across.abs();
                lanes.edge |= depth + pace + CROWDING > Fx::ZERO;
                if depth > lanes.deepest {
                    lanes.deepest = depth;
                    lanes.out = if across.raw() >= 0 {
                        right
                    } else {
                        FxVec2::ZERO - right
                    };
                }
            },
        );
        lanes
    }

    /// Whether regiment `i` may step `step` while it makes way or steps
    /// back after (see [`Combat::make_way`]): not if it would go deeper
    /// into a friend than `limit` gives for it (`None`: that friend is
    /// shoved, see [`Combat::make_room`]), unless no deeper than now.
    fn clear_to_step(
        &self,
        regs: &Regiments,
        stances: &Stances,
        i: usize,
        step: FxVec2,
        limit: impl Fn(usize) -> Option<Fx>,
    ) -> bool {
        let owner = regs.owner[i];
        let me = &self.blocks[i];
        let then = Block {
            centre: me.centre + step,
            ..*me
        };
        let mut clear = true;
        let slots = stances.friend_slots(owner, OWNER_SLOTS);
        self.each_touching(regs, i, then.centre, slots, |j| {
            if !clear || regs.fights(stances, i, j) {
                return;
            }
            let Some(limit) = limit(j) else {
                return;
            };
            let them = &self.blocks[j];
            clear = then
                .overlap_over(them, limit)
                .is_none_or(|deep| me.overlap(them) >= deep);
        });
        clear
    }

    /// How far regiment `i` sidesteps each time it looks (see
    /// [`CROWD_EVERY`]) while it makes way: as fast as it sidesteps into
    /// place ([`crate::regiments::SIDESTEP_PERCENT`] of its pace).
    fn way_pace(regs: &Regiments, i: usize) -> Fx {
        Fx::from_raw(
            (i64::from(regs.speed[i].raw())
                * i64::from(CROWD_EVERY)
                * crate::regiments::SIDESTEP_PERCENT
                / 100) as i32,
        )
    }

    /// Regiment `i`, standing at ease in friends that stand too, makes
    /// room: it steps out of every such friend it is more than
    /// [`CROWDING`] into, straight away from each (half of the way when
    /// the friend is at ease too and steps the other half), at most
    /// [`ROOM_STEP`] and never onto blocked ground. So regiments sent to
    /// one spot, or raised at one rally point, end up side by side instead
    /// of standing in each other out of order. One a friend is marching
    /// through stays where it is: the marcher is soon gone.
    fn make_room(
        &self,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
        nav: &Nav,
        conquest: Option<&Conquest>,
        i: usize,
    ) {
        if !self.at_ease(regs, conquest, i) {
            return;
        }
        let me = self.blocks[i];
        let mut push = FxVec2::ZERO;
        let mut shoved = false;
        self.each_friend_touching(regs, stances, i, |j| {
            // One marching through is soon gone, one still widening out
            // of its column soon takes less room, and one driven back in
            // a fight is given no ground: it is pinned against its friends
            // (see [`Combat::push_lines`]).
            if regs.marching(j)
                || regs.giving[j] > 0
                || regs.morale_state[j].broken()
                || regs.re_forming(j)
                || self.civil(regs, j)
            {
                return;
            }
            let them = &self.blocks[j];
            // Asked from the lower slot's side for both, so that the two
            // always step opposite ways, dead level and facing as they may.
            let out = if i < j {
                me.way_out(them, CROWDING)
            } else {
                them.way_out(&me, CROWDING)
                    .map(|(d, away)| (d, FxVec2::ZERO - away))
            };
            let Some((depth, away)) = out else {
                return;
            };
            let depth = depth - CROWDING;
            // One making way for a march (see [`Combat::make_way`]) gives
            // no ground back: this one steps the whole way, and steps back
            // with it afterwards.
            let making_way = regs.home[j].is_some();
            shoved |= making_way;
            push += away
                * if self.at_ease(regs, conquest, j) && !making_way {
                    depth / 2
                } else {
                    depth
                };
        });
        let length = push.length();
        if length < ROOM_QUIET {
            return;
        }
        // Shoved by one making way, it keeps up with it.
        let most = if shoved {
            Self::way_pace(regs, i).max(ROOM_STEP)
        } else {
            ROOM_STEP
        };
        let step = if length > most {
            push.normalized() * most
        } else {
            push
        };
        let from = regs.position[i];
        let to = from + step;
        if may_step(nav, regs.tread(i), from, to, regs.berth(units, i)) {
            if shoved && regs.home[i].is_none() {
                regs.home[i] = Some(from);
                regs.way_wait[i] = 0;
            }
            regs.position[i] = to;
        }
    }

    /// Lines that push, after contacts are found and before anyone
    /// marches: each regiment losing its melee exchange (as read at its
    /// last blow, see [`Combat::after_move`]) gives ground straight back
    /// from the side its foe is on, and the enemies fighting it follow, so
    /// the line bends where it is losing.
    /// One with nowhere to go (see [`ground_ends`] and
    /// [`Combat::backs_into`]) stands and is crushed instead: it falls into
    /// disorder and loses heart. Locked lines that have drifted apart close
    /// up (see [`Combat::close_up`]).
    pub(crate) fn push_lines(
        &mut self,
        regs: &mut Regiments,
        stances: &Stances,
        terrain: &Terrain,
        units: &[UnitStats],
        nav: &Nav,
        map_tiles: u32,
    ) {
        self.give.fill(FxVec2::ZERO);
        let mut anyone = false;
        for i in 0..regs.alive.len() {
            if !regs.alive[i] {
                continue;
            }
            let giving = regs.driven_pace(i);
            if giving == 0 {
                continue;
            }
            // Only a foe fighting it back, and not losing a fight of its own,
            // drives it (the charge that ploughed into it, while that lasts);
            // in a scrum of three or more it holds.
            let Some(j) = regs
                .plougher(i)
                .or_else(|| regs.foe(i))
                .filter(|&j| regs.foe(j) == Some(i) && regs.driven_pace(j) == 0)
            else {
                continue;
            };
            let me = self.blocks[i];
            // Lines drifted out of reach push nobody: they close up first.
            if regs.plougher(i).is_none() && !me.touches(&self.blocks[j], REACH) {
                continue;
            }
            let foe = self.blocks[j].centre;
            let (axis, across) = if me.side_facing(foe) == Side::Flank {
                (me.right, me.forward)
            } else {
                (me.forward, me.right)
            };
            let away = if (foe - me.centre).dot(axis) >= Fx::ZERO {
                axis * -Fx::ONE
            } else {
                axis
            };
            let pace = Fx::from_raw((GIVE_GROUND.raw() * i32::from(giving) / 100).max(1));
            let mass = units[regs.unit[i] as usize].mass;
            let give = away * self.air.march(terrain.going(pace, me.centre, away, mass));
            if nav.blocks(regs.tread(j), foe, foe + give) {
                // Its foe can't follow, so nobody is pushing.
                continue;
            }
            // The middle and both corners of its rear edge, after the step.
            let rear = me.centre + away * me.extent_along(away) + give;
            let wing = across * me.extent_along(across);
            if [rear, rear + wing, rear - wing]
                .iter()
                .any(|&p| ground_ends(terrain, nav, regs.tread(i), map_tiles, me.centre, p))
                || self.backs_into(regs, stances, i, me.centre + give)
            {
                regs.disorder(i);
                regs.shock[i] |= SHOCK_PINNED;
            } else {
                self.give[i] = give;
                anyone = true;
            }
        }
        if !anyone && !self.drifted {
            return;
        }
        for i in 0..regs.alive.len() {
            // One held fast (a trap, a cocoon) isn't driven, drawn along or
            // closed up: it stays where it is.
            if !regs.alive[i] || regs.held_fast(i) {
                self.steps[i] = None;
                continue;
            }
            self.steps[i] = if self.give[i] != FxVec2::ZERO {
                Some(self.give[i])
            } else if anyone {
                self.follow(regs, nav, i)
            } else {
                None
            }
            .or_else(|| {
                self.drifted
                    .then(|| self.close_up(regs, stances, terrain, units, nav, i))
                    .flatten()
            });
        }
        for (p, step) in regs.position.iter_mut().zip(&self.steps) {
            if let Some(step) = step {
                *p += *step;
            }
        }
    }

    /// The step regiment `i` takes after the foe it fights as that foe
    /// gives ground, if the foe draws away from it. One fighting a foe that
    /// is itself following its own foe follows too, and so on down the
    /// chain (up to [`FOLLOW_HOPS`] fights), so a fight several blocks deep
    /// moves as one; nobody in the chain follows if any of them would step
    /// onto blocked ground. Reads only where everyone stood at the start of
    /// the tick, so the order regiments move in changes nothing.
    fn follow(&self, regs: &Regiments, nav: &Nav, i: usize) -> Option<FxVec2> {
        if regs.driven_pace(i) > 0 {
            // Losing too, and not driven back: it stays where it is.
            return None;
        }
        let mut chain = [i; FOLLOW_HOPS + 1];
        for hop in 1..=FOLLOW_HOPS {
            let k = regs.foe(chain[hop - 1])?;
            if chain[..hop].contains(&k) {
                return None;
            }
            chain[hop] = k;
            let step = self.give[k];
            // A regiment a charge ploughed into is followed only by its
            // charger: the foe it was fighting doesn't slide along with it.
            if step != FxVec2::ZERO && regs.plougher(k).is_some_and(|p| p != chain[hop - 1]) {
                return None;
            }
            if step != FxVec2::ZERO {
                // Only if the step draws each foe down the chain away from
                // the one fighting it, and everyone following can take it.
                let draws_away = |w: &[usize]| {
                    step.dot(self.blocks[w[1]].centre - self.blocks[w[0]].centre) > Fx::ZERO
                };
                let can_step = |&k: &usize| {
                    let at = self.blocks[k].centre;
                    !nav.blocks(regs.tread(k), at, at + step)
                };
                return (chain[..=hop].windows(2).all(draws_away)
                    && chain[..hop].iter().all(can_step))
                .then_some(step);
            }
            if regs.driven_pace(k) > 0 {
                // Losing but not driven back: nobody behind it moves.
                return None;
            }
        }
        None
    }

    /// The step regiment `i` takes toward the foe it is locked with when
    /// their lines have drifted more than [`REACH`] apart (but less than
    /// [`LET_GO`]), unless a charge is ploughing either of them back (lines
    /// out of reach push nobody, see [`Combat::push_lines`]), the ground is
    /// blocked, or it would push into another block. Reads only where everyone stood at the start of
    /// the tick.
    fn close_up(
        &self,
        regs: &Regiments,
        stances: &Stances,
        terrain: &Terrain,
        units: &[UnitStats],
        nav: &Nav,
        i: usize,
    ) -> Option<FxVec2> {
        let j = regs.foe(i)?;
        let (me, them) = (self.blocks[i], self.blocks[j]);
        if regs.plougher(i).is_some()
            || regs.plougher(j).is_some()
            || regs.morale_state[i].broken()
            || me.touches(&them, REACH)
        {
            return None;
        }
        let mass = units[regs.unit[i] as usize].mass;
        let toward = (them.centre - me.centre).normalized();
        let step = toward
            * self
                .air
                .march(terrain.going(CLOSE_UP, me.centre, toward, mass));
        let next = me.centre + step;
        (!nav.blocks(regs.tread(i), me.centre, next) && !self.backs_into(regs, stances, i, next))
            .then_some(step)
    }

    /// Whether regiment `i` stepping to `next` would back (or close) into another
    /// block: a friend more than [`PUSHING`] deep or any enemy (unbroken
    /// either way), by more than it overlaps them now.
    fn backs_into(&self, regs: &Regiments, stances: &Stances, i: usize, next: FxVec2) -> bool {
        let now = self.blocks[i];
        let me = Block {
            centre: next,
            ..now
        };
        let mut pinned = false;
        self.each_touching(regs, i, next, ALL_SLOTS, |k| {
            if pinned || regs.morale_state[k].broken() {
                return;
            }
            let them = &self.blocks[k];
            let room = if regs.fights(stances, i, k) {
                Fx::ZERO
            } else {
                PUSHING
            };
            let after = me.overlap(them);
            pinned = after > room && after > now.overlap(them);
        });
        pinned
    }

    /// Blows, volleys and deaths, after everyone has moved this tick.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn after_move(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
        terrain: &Terrain,
        vision: &Vision,
        nav: &Nav,
        steering: &mut Steering,
        tick: u32,
        rng: &mut Pcg32,
    ) {
        self.loosed.clear();
        self.whiffs.clear();
        self.landed.clear();
        self.blows.clear();
        self.tower_hits.clear();
        // A regiment's sides have room again on its turn: each of its foes
        // has one turn in between (see `strikers`).
        for i in 0..regs.alive.len() {
            if (tick + i as u32).is_multiple_of(STRIKE_INTERVAL) {
                regs.room_taken[i] = [0; 4];
            }
        }
        // Melee.
        for i in 0..regs.alive.len() {
            if !regs.alive[i] {
                continue;
            }
            regs.charge[i] = regs.charge[i].saturating_sub(1);
            regs.ploughed[i] = regs.ploughed[i].saturating_sub(1);
            // A hasted regiment reloads faster and has extra turns (see
            // [`crate::powers`]).
            regs.reload[i] = regs.reload[i].saturating_sub(regs.steps(i));
            // Each regiment strikes on its turn, once a second. Spears and
            // pikes that have just met their foe strike at once instead, and
            // then sit out their next turn, so lines that touch and part
            // again don't earn them extra blows.
            let on_turn =
                (tick + i as u32).is_multiple_of(STRIKE_INTERVAL) || regs.extra_turn(i, tick);
            let rhythm = regs.strike[i];
            if on_turn || rhythm == Strike::Early {
                regs.strike[i] = Strike::Turn;
            }
            let Some(j) = regs.foe(i) else {
                continue;
            };
            // A steered hero's blows are the ones its player aims (below).
            if steering.aims(regs, i, tick) {
                continue;
            }
            let strikes = match rhythm {
                Strike::Turn => on_turn,
                Strike::Early => true,
                Strike::Rest => false,
            };
            // A cocoon takes blows and strikes none; nor does a regiment a
            // hero's ability has stunned.
            if !strikes || regs.models[i] == 0 || regs.cannot_act(i) {
                continue;
            }
            if !on_turn {
                regs.strike[i] = Strike::Rest;
            }
            let attacker = &units[regs.unit[i] as usize];
            let defender = &units[regs.unit[j] as usize];
            let me = Block::of(regs, units, i);
            let them = Block::of(regs, units, j);
            // A parting blow lands on a foe pulling out of a lock however
            // far apart the locked lines had drifted.
            let reach = if rhythm == Strike::Early && regs.falling_back[j] > 0 {
                LET_GO
            } else {
                REACH
            };
            if !me.touches(&them, reach) {
                // Locked but drifted apart: closing up, out of reach (and
                // if that gets it nowhere, going round, see `crowded_out`).
                crowded_out(regs, nav, i, j, &me, &them);
                continue;
            }
            // At the head of a ladder the fight is head on, and only a few
            // wide (see `crate::manning`).
            let ladder = regs.climber[i] || regs.climber[j];
            let (my_side, side) = if ladder {
                (Side::Front, Side::Front)
            } else {
                (me.side_facing(them.centre), them.side_facing(me.centre))
            };
            // Over a siege tower the head is wider (see `siege_kit`).
            let head =
                ladder.then(|| crate::siege_kit::head_front(regs.towered[i] || regs.towered[j]));
            let strikers = strikers(regs, units, nav, i, j, &them, my_side, side, head);
            // Hardly anyone can reach (its foe's side is full, or only a
            // corner meets it) for a few turns: it looks for a better side
            // (see `open_side`); nobody at all, it waits.
            if strikers.whole * 4 < regs.files[i].min(regs.models[i]) {
                crowded_out(regs, nav, i, j, &me, &them);
            } else {
                regs.crowded[i] = 0;
            }
            if strikers.count == 0 {
                continue;
            }
            // Soldiers who strike, in percent of a soldier.
            let fighters = strikers.fighters_percent();
            // Not marching: a disciplined regiment holds its ground (see
            // `UnitStats::melee_defence_in`).
            let defence =
                defender.melee_defence_in(regs.formation[j], side == Side::Front, regs.still(j))
                    + regs.defence_shift(j, defender);
            // A hero's ability may inspire it (see `abilities`).
            let attack = i32::from(attacker.melee_attack) + regs.attack_bonus(i);
            let hit = hit_percent(attack, defence) as u32;
            let charge = 100
                + u128::from(regs.charge_bonus[i]) * u128::from(regs.charge[i])
                    / u128::from(CHARGE_TICKS);
            let heart = u128::from(heart_percent(regs.morale_state[i]));
            let mut room = u128::from(attacker.weapon_room_percent(regs.formation[i]));
            if regs.stride[i].winded() {
                room = room * u128::from(crate::regiments::WINDED_BLOW_PERCENT) / 100;
            }
            let mut ground = terrain.melee_percent(regs.position[i], regs.position[j]);
            if side == Side::Front && terrain.sheltered(regs.owner[j], regs.position[j]) {
                ground = ground * crate::fieldworks::COVER_MELEE_PERCENT / 100;
            }
            let (shaken, exposed) = (
                100 - disorder_percent(regs.disorder[i]),
                100 + disorder_percent(regs.disorder[j]),
            );
            // What one soldier's blow that lands does, in 1/256 hit points.
            // In u128: the extra factors would overflow u64 for big blows.
            let mut landed = (u128::from(attacker.melee_damage)
                * u128::from(tricks::side_percent(defender, regs.lore_of(j), side))
                * charge
                * heart
                * room
                * 256
                / (100 * 100 * 100 * 100)) as u64
                * ground
                / 100
                * shaken
                / 100
                * exposed
                / 100;
            // Caught off guard by an ambush.
            if vision.off_guard(i) {
                landed = landed * OFF_GUARD_DAMAGE_PERCENT / 100;
            }
            // Undead driven on by their general (see `generals`; `led` is
            // from the tick before, as generals update after combat).
            if regs.led[i] && attacker.morale == 0 {
                landed = landed * crate::generals::DRIVEN_PERCENT / 100;
            }
            // Over a siege tower climbers fight at full strength, and
            // spears have no edge on them (see `siege_kit`).
            if regs.climber[i] && !regs.towered[i] {
                landed = landed * crate::manning::LADDER_DAMAGE_PERCENT / 100;
            } else if regs.climber[j] && !regs.towered[j] && attacker.reach {
                landed = landed * crate::manning::REACH_VS_LADDER_PERCENT / 100;
            }
            // What its blows are made for (see `tricks`).
            let (hero, broken) = (regs.hero_level[i] > 0, regs.morale_state[j].broken());
            landed = landed * tricks::blow_percent(attacker, hero, defender, broken) / 100;
            landed = landed * BATTLE_PACE_PERCENT / 100;
            // Even a blow that can't wound shoves, by the weight of all the
            // blows the regiment strikes.
            let expected = landed * fighters * u64::from(hit) / (100 * 100);
            let shove = expected
                .max(1)
                .saturating_mul(attacker.mass.heft())
                .min(u64::from(u32::MAX)) as u32;
            regs.pressing[i] = regs.pressing[i].saturating_add(shove);
            regs.pressed[j] = regs.pressed[j].saturating_add(shove);
            // A veteran's blows cut deeper (see [`veterancy`]); they push
            // no harder. A ram's or siege tower's wound no one, nor in a
            // Siege a wall-breaker's (see `siege_kit`), but another siege
            // weapon: two that meet would stand locked for good.
            let mut landed = landed * veterancy::damage_percent(regs, i) / 100;
            landed = landed * regs.lore_of(j).taken() / 100;
            let for_walls = attacker.has(tricks::ENGINE) && attacker.range == Fx::ZERO;
            if !defender.has(tricks::ENGINE) && (for_walls || self.engine(regs, i).is_some()) {
                landed = 0;
            }
            // A hero stands out in the press: more blows find it than its
            // one-man frontage lets through (they push it no harder).
            if regs.hero_level[j] > 0 {
                landed = landed * crate::heroes::HERO_EXPOSED_PERCENT / 100;
                // A raised guard turns half of what comes at its front.
                if steering.blocks(regs, j, tick, regs.position[i]) {
                    let blocked = landed - landed * steering::GUARD_MELEE_PERCENT / 100;
                    landed -= blocked;
                    steering.wear(
                        regs,
                        j,
                        tick,
                        blocked * fighters * u64::from(hit) / (100 * 100),
                    );
                }
            }
            let blows = (self.tell).then_some(&mut self.blows);
            duel(
                regs,
                units,
                nav,
                Fight {
                    i,
                    j,
                    side,
                    hit,
                    landed,
                },
                &strikers,
                rng,
                blows,
            );
        }

        // The blows the heroes a player steers have wound up, in slot order,
        // after everyone's own: the one place their rolls are drawn.
        self.aimed_blows(
            regs, units, stances, terrain, vision, nav, steering, tick, rng,
        );

        // Who is winning each melee, read once a second on each regiment's
        // turn, after its blow: then both sides have struck exactly once
        // since the last reading, so the side that struck last doesn't look
        // ahead. Only the last few seconds' blows count.
        for i in 0..regs.alive.len() {
            if !regs.alive[i] || !(tick + i as u32).is_multiple_of(STRIKE_INTERVAL) {
                continue;
            }
            regs.pressing[i] -= regs.pressing[i].div_ceil(8);
            regs.pressed[i] -= regs.pressed[i].div_ceil(8);
            regs.giving[i] = driven(regs, i);
        }

        // Ranged regiments standing still loose volleys at the nearest enemy
        // in range (or the one they were told to attack).
        for i in 0..regs.alive.len() {
            if !regs.alive[i] || regs.engaged[i].is_some() || regs.reload[i] > 0 {
                continue;
            }
            let stats = &units[regs.unit[i] as usize];
            if stats.range.raw() <= 0
                || regs.target[i].is_some()
                || regs.models[i] == 0
                || regs.morale_state[i].broken()
                || regs.cannot_act(i)
                // A steered hero on the move shoots nothing of its own accord,
                // nor while it winds up the shot it aims (a heavy one waits
                // 0.6 s: the automatic volley would spend the reload first).
                || steering.walking(regs, i, tick)
                || steering.winding(regs, i)
            {
                continue;
            }
            // Up on a wall it shoots further, and along the wall's whole
            // length without turning (not from the head of a ladder).
            let mut range = stats.range;
            if stats.has(tricks::ROOT) && regs.dug_in(i) {
                range += tricks::ROOT_RANGE;
            }
            if regs.on_wall[i] && !regs.climber[i] {
                range = range * crate::manning::WALL_RANGE_PERCENT / 100;
            }
            // A siege engine shoots only at buildings (see `siege_kit`).
            if self.engine(regs, i).is_some() {
                continue;
            }
            let Some(j) = self.pick_target(regs, units, stances, terrain, vision, i, range) else {
                continue;
            };
            let to = regs.position[j] - regs.position[i];
            let want = Angle::of_vec(to);
            if !regs.on_wall[i] && i32::from(regs.facing[i].delta_to(want)).abs() > 0x2000 {
                regs.target_facing[i] = Some(want);
                continue;
            }
            let shot = Shot {
                shooter: Shooter::Regiment(regs.handle(i)),
                owner: regs.owner[i],
                from: regs.position[i],
                shots: regs.models[i],
                damage: shot_damage(regs, stats, i),
                accuracy: steadied(
                    (u64::from(stats.accuracy)
                        * heart_percent(regs.morale_state[i])
                        * regs.spores_percent(i)
                        / (100 * 100)) as u8,
                    steering.crouching(regs, i, tick),
                ),
                kind: TowerShot::Arrows,
                tricks: tricks::of_shot(stats, regs.hero_level[i] > 0),
            };
            // A Split Beam's charged volley (see `abilities`), and what its
            // shot is made for (see `tricks`).
            let beam = regs.beam_percent(i)
                * tricks::volley_percent(stats, &units[regs.unit[j] as usize])
                / 100;
            let shot = Shot {
                damage: (u64::from(shot.damage) * beam / 100).min(SHOT_MOST) as u32,
                ..shot
            };
            if !self.loose(regs, j, shot, tick) {
                continue;
            }
            regs.volleys_up[i] = regs.volleys_up[i].saturating_sub(1);
            regs.reload[i] = Self::volley_reload(regs, stats, i);
        }

        // Volleys landing this tick.
        self.sacs.clear();
        for v in 0..MAX_VOLLEYS {
            let vs = &mut self.volleys;
            if !vs.alive[v] || vs.impact[v] > tick {
                continue;
            }
            vs.alive[v] = false;
            vs.free.push(v as u32);
            let landed = |lost| Event::Landed {
                volley: VolleyId {
                    slot: v as u32,
                    launch_tick: vs.launch[v],
                },
                target: vs.target[v],
                at: vs.aim[v],
                lost,
                kind: vs.kind[v],
            };
            // A sac hatches wherever it comes down, on someone or not.
            if vs.tricks[v] & tricks::LARVA_SAC != 0 && self.sacs.len() < tricks::SACS_MOST {
                self.sacs.push((vs.owner[v], vs.aim[v]));
            }
            let Some(j) = regs.resolve(vs.target[v]) else {
                if self.tell {
                    self.landed.push(landed(0));
                }
                continue;
            };
            let block = Block::of(regs, units, j);
            // The target walked out from under the arrows.
            if (block.centre - vs.aim[v]).length() > block.radius() + Fx::ONE {
                if self.tell {
                    self.landed.push(landed(0));
                }
                continue;
            }
            let tower = vs.shooter[v].tower();
            let (owner, at) = (vs.owner[v], vs.aim[v]);
            let fall = Fall {
                owner,
                from: vs.from[v],
                aim: at,
                shots: vs.shots[v],
                damage: vs.damage[v],
                accuracy: vs.accuracy[v],
                tower: tower.is_some(),
                kind: vs.kind[v],
                tricks: vs.tricks[v],
            };
            // It falls on the men under it: those who walked out from
            // under it, or ran apart, are missed.
            let under = men_under(regs, units, j, &block, at);
            if under == 0 {
                if self.tell {
                    self.landed.push(landed(0));
                }
                continue;
            }
            let (mut expected, side) = falls_on(regs, units, terrain, j, &block, &fall);
            expected = expected * u64::from(under) / u64::from(regs.models[j].max(1));
            // A raised guard turns some of what comes at its front.
            if steering.blocks(regs, j, tick, fall.from) {
                let kept = expected * steering::GUARD_MISSILE_PERCENT / 100;
                steering.wear(regs, j, tick, expected - kept);
                expected = kept;
            }
            let victim = regs.unit[j];
            let (lost, hp) = deal(regs, units, nav, j, expected, side, rng);
            if lost > 0
                && let Some(k) = vs.shooter[v].regiment().and_then(|h| regs.resolve(h))
            {
                veterancy::credit(regs, units, k, victim, lost, true);
            }
            if self.tell {
                self.landed.push(landed(lost));
            }
            // What it leaves behind, and who else it bursts on.
            if hp > 0 {
                tricks::hit_by(regs, j, fall.tricks);
            }
            if let Some(reach) = tricks::burst_reach(fall.tricks) {
                self.burst(regs, units, stances, terrain, nav, j, (&fall, reach), rng);
            }
            let Some(t) = tower else {
                continue;
            };
            let hit = |target, (lost, hp), aimed| TowerHit {
                tower: t,
                target,
                at,
                lost,
                hp,
                aimed,
            };
            self.push_hit(hit(regs.handle(j), (lost, hp), true));
            if fall.kind != TowerShot::Blast {
                continue;
            }
            // A blast splashes the enemy regiments beside its target, the
            // nearest first.
            let reach = block.radius() + BLAST_SPLASH + self.max_radius;
            let mut beside = [(u64::MAX, 0usize, block); MAX_SPLASHED];
            let mut n = 0;
            let place = placement!(regs, stances);
            // (Volleys are a party's: garrisons, the only bands, carry no bows.)
            self.each_near(&place, block.centre, reach, Whose::Foes(owner, 0), |k| {
                // (One at a wall's foot doesn't splash those up on it.)
                if k == j || regs.models[k] == 0 || regs.on_wall[k] != regs.on_wall[j] {
                    return;
                }
                let theirs = Block::of(regs, units, k);
                if !theirs.touches(&block, BLAST_SPLASH) {
                    return;
                }
                let d = (regs.position[k] - block.centre).length_sq_raw();
                let entry = (d, k, theirs);
                if n < MAX_SPLASHED {
                    beside[n] = entry;
                    n += 1;
                } else if let Some(far) = beside.iter_mut().max_by_key(|e| (e.0, e.1))
                    && (d, k) < (far.0, far.1)
                {
                    *far = entry;
                }
            });
            for &(_, k, ref block) in &beside[..n] {
                let (expected, side) = falls_on(regs, units, terrain, k, block, &fall);
                let dealt = deal(
                    regs,
                    units,
                    nav,
                    k,
                    expected * SPLASH_PERCENT / 100,
                    side,
                    rng,
                );
                self.push_hit(hit(regs.handle(k), dealt, false));
            }
        }

        // The fallen.
        for i in 0..regs.alive.len() {
            if regs.alive[i] && regs.models[i] == 0 {
                regs.despawn(RegimentHandle {
                    index: i as u32,
                    generation: regs.generation[i],
                });
            }
        }
    }

    /// A salvo that came down on regiment `j` bursts over everyone within
    /// `burst` of where it was aimed, friend or foe, for
    /// [`tricks::SALVO_PERCENT`] of what it would do aimed at them.
    #[allow(clippy::too_many_arguments)]
    fn burst(
        &self,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
        terrain: &Terrain,
        nav: &Nav,
        j: usize,
        (fall, burst): (&Fall, Fx),
        rng: &mut Pcg32,
    ) {
        let spot = Block::square(fall.aim, Fx::ONE / 2, Fx::ONE / 2);
        let mut beside = [0usize; tricks::BURST_MOST];
        let mut n = 0;
        let owner = fall.owner;
        for whose in [Whose::Foes(owner, 0), Whose::Friends(owner)] {
            let place = placement!(regs, stances);
            let reach = burst + spot.radius() + self.max_radius;
            self.each_near(&place, fall.aim, reach, whose, |k| {
                if n < tricks::BURST_MOST
                    && k != j
                    && regs.models[k] > 0
                    && Block::of(regs, units, k).touches(&spot, burst)
                {
                    beside[n] = k;
                    n += 1;
                }
            });
        }
        for &k in &beside[..n] {
            let block = Block::of(regs, units, k);
            let (expected, side) = falls_on(regs, units, terrain, k, &block, fall);
            let expected = expected * tricks::SALVO_PERCENT / 100;
            let (_, hp) = deal(regs, units, nav, k, expected, side, rng);
            if hp > 0 {
                tricks::hit_by(regs, k, fall.tricks);
            }
        }
    }

    /// Whether hero slot `i` is in melee contact: locked with a foe, or
    /// with an enemy block touching its own (see [`crate::Command::Strike`]).
    pub(crate) fn in_contact(
        regs: &Regiments,
        units: &[UnitStats],
        stances: &Stances,
        i: usize,
    ) -> bool {
        if regs.engaged[i].is_some() {
            return true;
        }
        let me = Block::of(regs, units, i);
        (0..regs.alive.len()).any(|j| {
            j != i
                && regs.alive[j]
                && regs.models[j] > 0
                && regs.fights(stances, i, j)
                && regs.meet(i, j)
                && me.touches(&Block::of(regs, units, j), REACH)
        })
    }

    /// Whether regiment `i`, stepping to `at`, would be out of touch with
    /// its foe `j`: further than [`REACH`] from its block. (Not [`LET_GO`]:
    /// a foe that is left behind within it presses back in and closes up
    /// at its own pace, so a hero walking away would never get out of
    /// reach; the break-out is what lets it go.)
    pub(crate) fn parts_from(
        &self,
        regs: &Regiments,
        units: &[UnitStats],
        i: usize,
        j: usize,
        at: FxVec2,
    ) -> bool {
        !Block::at(regs, units, i, at).touches(&self.blocks[j], REACH)
    }

    /// The blows the steered heroes wound up that land now, in slot order
    /// (see [`crate::steering`]).
    #[allow(clippy::too_many_arguments)]
    fn aimed_blows(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
        terrain: &Terrain,
        vision: &Vision,
        nav: &Nav,
        steering: &mut Steering,
        tick: u32,
        rng: &mut Pcg32,
    ) {
        // Each resolved blow is spent, so the next due one is next.
        while let Some((i, p)) = steering.next_due(regs, tick) {
            let crouch = steering.crouching(regs, i, tick);
            let hit = if !regs.alive[i]
                || regs.models[i] == 0
                || regs.cannot_act(i)
                || regs.breaking_out(i)
            {
                false
            } else if units[regs.unit[i] as usize].range.raw() > 0
                && !Self::in_contact(regs, units, stances, i)
            {
                // An aimed shot is from standing or crouching only: a hero
                // that has begun to walk, sprint or dodge loses the wound-up
                // shot (Mario, 2026-11-29: no shooting on the move).
                if steering.walking(regs, i, tick) {
                    self.whiff(regs, i, p.aim);
                    false
                } else {
                    self.aimed_volley(regs, units, stances, terrain, vision, i, p, crouch, tick)
                }
            } else if steering.guarding(regs, i, tick) {
                // Guard up: no blow, whatever was wound up before it.
                false
            } else {
                let found = Self::soldier_under(regs, units, stances, i, p.aim);
                match found {
                    Some((j, slot)) => self.aimed_blow(
                        regs, units, terrain, vision, nav, steering, tick, rng, i, j, slot, p.power,
                    ),
                    None => {
                        self.whiff(regs, i, p.aim);
                        false
                    }
                }
            };
            steering.spent(regs, i, tick, hit);
        }
    }

    fn whiff(&mut self, regs: &Regiments, i: usize, aim: Angle) {
        if self.tell {
            self.whiffs.push((regs.handle(i), aim));
        }
    }

    /// The enemy soldier hero slot `i`'s blow at `aim` finds: of the
    /// regiments in contact with it, the soldier whose place is nearest
    /// the aim line, within the hero's radius plus [`REACH`] plus half a
    /// tile ([`Fx::HALF`]) of its middle and 40 degrees of the aim. Ties go to the lower regiment slot, then soldier.
    pub(crate) fn soldier_under(
        regs: &Regiments,
        units: &[UnitStats],
        stances: &Stances,
        i: usize,
        aim: Angle,
    ) -> Option<(usize, u16)> {
        let me = Block::of(regs, units, i);
        let limit = (me.radius() + REACH + Fx::HALF).raw() as u64;
        let way = aim.to_vec();
        let mut best: Option<(u64, usize, u16)> = None;
        for j in 0..regs.alive.len() {
            if j == i
                || !regs.alive[j]
                || regs.models[j] == 0
                || !regs.fights(stances, i, j)
                || !regs.meet(i, j)
            {
                continue;
            }
            let them = Block::of(regs, units, j);
            let held = regs.foe(i) == Some(j) && me.touches(&them, LET_GO);
            if !held && !me.touches(&them, REACH) {
                continue;
            }
            for k in 0..regs.models[j] {
                let d = man_pos(regs, units, j, k) - me.centre;
                if d.length_sq_raw() > limit * limit {
                    continue;
                }
                let (dx, dy) = (i64::from(d.x.raw()), i64::from(d.y.raw()));
                let (wx, wy) = (i64::from(way.x.raw()), i64::from(way.y.raw()));
                let along = dx * wx + dy * wy;
                let across = (dx * wy - dy * wx).abs();
                // Within 40 degrees of the aim (tan 40 is 0.8391).
                if along <= 0 || across * 10_000 > along * 8_391 {
                    continue;
                }
                let key = (across as u64, j, k);
                if best.is_none_or(|b| key < b) {
                    best = Some(key);
                }
            }
        }
        best.map(|(_, j, k)| (j, k))
    }

    /// Hero slot `i`'s blow lands on soldier `slot` of regiment `j`: the
    /// regular melee blow's chance and damage (hit, the side struck, the
    /// level and rank bonuses, a hero's exposure, a winded swing), times
    /// the power, rolled on the combat stream. Whether it wounded.
    #[allow(clippy::too_many_arguments)]
    fn aimed_blow(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        terrain: &Terrain,
        vision: &Vision,
        nav: &Nav,
        steering: &mut Steering,
        tick: u32,
        rng: &mut Pcg32,
        i: usize,
        j: usize,
        slot: u16,
        power: Power,
    ) -> bool {
        let attacker = &units[regs.unit[i] as usize];
        let defender = &units[regs.unit[j] as usize];
        let (me, them) = (Block::of(regs, units, i), Block::of(regs, units, j));
        let side = them.side_facing(me.centre);
        let defence =
            defender.melee_defence_in(regs.formation[j], side == Side::Front, regs.still(j))
                + regs.defence_shift(j, defender);
        let attack = i32::from(attacker.melee_attack) + regs.attack_bonus(i);
        let hit = hit_percent(attack, defence) as u32;
        let charge = 100
            + u128::from(regs.charge_bonus[i]) * u128::from(regs.charge[i])
                / u128::from(CHARGE_TICKS);
        let heart = u128::from(heart_percent(regs.morale_state[i]));
        let mut room = u128::from(attacker.weapon_room_percent(regs.formation[i]));
        if regs.stride[i].winded() {
            room = room * u128::from(crate::regiments::WINDED_BLOW_PERCENT) / 100;
        }
        let mut ground = terrain.melee_percent(regs.position[i], regs.position[j]);
        if side == Side::Front && terrain.sheltered(regs.owner[j], regs.position[j]) {
            ground = ground * crate::fieldworks::COVER_MELEE_PERCENT / 100;
        }
        let (shaken, exposed) = (
            100 - disorder_percent(regs.disorder[i]),
            100 + disorder_percent(regs.disorder[j]),
        );
        let mut landed = (u128::from(attacker.melee_damage)
            * u128::from(tricks::side_percent(defender, regs.lore_of(j), side))
            * charge
            * heart
            * room
            * 256
            / (100 * 100 * 100 * 100)) as u64
            * ground
            / 100
            * shaken
            / 100
            * exposed
            / 100;
        if vision.off_guard(i) {
            landed = landed * OFF_GUARD_DAMAGE_PERCENT / 100;
        }
        if regs.led[i] && attacker.morale == 0 {
            landed = landed * crate::generals::DRIVEN_PERCENT / 100;
        }
        landed = landed * BATTLE_PACE_PERCENT / 100;
        landed = landed * veterancy::damage_percent(regs, i) / 100;
        landed = landed * regs.lore_of(j).taken() / 100;
        if regs.hero_level[j] > 0 {
            landed = landed * crate::heroes::HERO_EXPOSED_PERCENT / 100;
        }
        let heavy = power == Power::Heavy;
        if heavy {
            landed = landed * steering::HEAVY_PERCENT / 100;
        }
        // A raised guard, worn by the damage it turned (after the heavy
        // blow's extra: docs/46 6.4).
        if regs.hero_level[j] > 0 && steering.blocks(regs, j, tick, regs.position[i]) {
            let blocked = landed - landed * steering::GUARD_MELEE_PERCENT / 100;
            landed -= blocked;
            steering.wear(regs, j, tick, blocked * u64::from(hit) / 100);
        }
        struck_on(regs, j, side);
        let ranks_before = formation::ranks(regs.files[j], regs.models[j]);
        let outcome = if rng.below(100) >= hit {
            Outcome::Parried
        } else {
            let damage = carry(regs, j, roll(landed, rng));
            match regs.wound(j, slot, damage.min(u64::from(u16::MAX)) as u16) {
                0 if damage == 0 => Outcome::Parried,
                0 => Outcome::Wounded,
                men => {
                    veterancy::credit(regs, units, i, regs.unit[j], men, false);
                    // A hero's kills strike fear into the ranks it cuts,
                    // a heavy blow's twice over.
                    let shock = crate::heroes::HERO_SHOCK * if heavy { 2 } else { 1 };
                    crate::morale::shake(
                        regs,
                        j,
                        shock.saturating_mul(men as i16),
                        crate::morale::WHY_HERO,
                    );
                    Outcome::Killed { men: men as u8 }
                }
            }
        };
        step_up(regs, units, nav, j, ranks_before);
        if self.tell {
            self.blows.offer(Blow {
                striker: regs.handle(i),
                striker_slot: 0,
                target: regs.handle(j),
                target_slot: slot as u8,
                outcome,
            });
        }
        outcome != Outcome::Parried
    }

    /// The damage a shot of the newest volley in the air carries, for tests.
    #[cfg(test)]
    pub(crate) fn newest_volley_damage(&self) -> Option<u32> {
        let v = &self.volleys;
        (0..v.alive.len())
            .filter(|&k| v.alive[k])
            .max_by_key(|&k| v.launch[k])
            .map(|k| v.damage[k])
    }

    /// Ticks until regiment `i` looses its next volley: its unit's reload,
    /// quicker through a Castle Wall's loopholes and for the inspired.
    fn volley_reload(regs: &Regiments, stats: &UnitStats, i: usize) -> u16 {
        let reload = if regs.loophole[i] {
            // Shooting through a Castle Wall's loopholes.
            let percent = 100 + crate::twists::LOOPHOLE_PERCENT;
            (u32::from(stats.reload_ticks) * 100 / u32::from(percent)) as u16
        } else {
            stats.reload_ticks
        };
        let reload = regs.lore_of(i).reload(reload);
        regs.inspired_reload(i, reload).max(1)
    }

    /// A ranged hero's `Strike` out of melee: one volley at the visible
    /// enemy regiment under the aim in range (the one nearest along it),
    /// as its automatic volley is loosed, a heavy or crouched one truer.
    /// Whether it was loosed.
    #[allow(clippy::too_many_arguments)]
    fn aimed_volley(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
        terrain: &Terrain,
        vision: &Vision,
        i: usize,
        p: Aimed,
        crouch: bool,
        tick: u32,
    ) -> bool {
        let stats = &units[regs.unit[i] as usize];
        if regs.reload[i] > 0 {
            self.whiff(regs, i, p.aim);
            return false;
        }
        let (me, owner) = (regs.position[i], regs.owner[i]);
        let way = p.aim.to_vec();
        let (wx, wy) = (i64::from(way.x.raw()), i64::from(way.y.raw()));
        let mut best: Option<(i64, usize)> = None;
        for j in 0..regs.alive.len() {
            if j == i
                || !regs.alive[j]
                || regs.models[j] == 0
                || !regs.fights(stances, i, j)
                || !vision.sees(owner, j, regs.owner[j])
                || vision.holds_fire(regs.owner[j], i, owner)
                || !terrain.in_range(vision.reach_at(stats.range, j), me, regs.position[j])
            {
                continue;
            }
            let d = regs.position[j] - me;
            let (dx, dy) = (i64::from(d.x.raw()), i64::from(d.y.raw()));
            let along = (dx * wx + dy * wy) >> 16;
            let across = ((dx * wy - dy * wx) >> 16).abs();
            let radius = i64::from(Block::of(regs, units, j).radius().raw());
            if along > 0 && across <= radius && best.is_none_or(|b| (along, j) < b) {
                best = Some((along, j));
            }
        }
        let Some((_, j)) = best else {
            self.whiff(regs, i, p.aim);
            return false;
        };
        let base = (u64::from(stats.accuracy)
            * heart_percent(regs.morale_state[i])
            * regs.spores_percent(i)
            / (100 * 100)) as u8;
        let accuracy = if p.power == Power::Heavy {
            steadied(base, true)
        } else {
            steadied(base, crouch)
        };
        // A Split Beam's charged volley (see `abilities`), as the automatic
        // one's.
        let damage = u64::from(shot_damage(regs, stats, i)) * regs.beam_percent(i) / 100;
        let shot = Shot {
            shooter: Shooter::Regiment(regs.handle(i)),
            owner,
            from: me,
            shots: regs.models[i],
            damage: damage.min(SHOT_MOST) as u32,
            accuracy,
            kind: TowerShot::Arrows,
            tricks: tricks::of_shot(stats, regs.hero_level[i] > 0),
        };
        if !self.loose(regs, j, shot, tick) {
            return false;
        }
        regs.volleys_up[i] = regs.volleys_up[i].saturating_sub(1);
        regs.reload[i] = Self::volley_reload(regs, stats, i);
        true
    }

    /// The enemy a ranged regiment shoots: the one it was told to attack if
    /// in range, else the nearest in range (a creep only once it fights).
    /// Only enemies its side can see;
    /// and while hidden from an enemy, it holds its fire at that enemy
    /// unless ordered to shoot it (docs/20-ambushes.md).
    #[allow(clippy::too_many_arguments)]
    fn pick_target(
        &self,
        regs: &Regiments,
        units: &[UnitStats],
        stances: &Stances,
        terrain: &Terrain,
        vision: &Vision,
        i: usize,
        range: Fx,
    ) -> Option<usize> {
        let me = regs.position[i];
        let owner = regs.owner[i];
        // Further at a target in torchlight (see [`Vision::reach_at`]).
        let range_at = |j: usize| vision.reach_at(range, j);
        // Rockets can't be laid on what is close (see `tricks`).
        let salvo = units[regs.unit[i] as usize].has(tricks::SALVO);
        let too_close =
            |j: usize| salvo && Block::of(regs, units, j).distance_to(me) < tricks::SALVO_NEAREST;
        if let Some(j) = regs.attack_target[i].and_then(|t| regs.resolve(t))
            && !too_close(j)
            && (regs.position[j] - me).length() <= terrain.range(range_at(j), me, regs.position[j])
            && vision.sees(owner, j, regs.owner[j])
        {
            return Some(j);
        }
        // The nearest; but for rockets, which burst on friends too, first the
        // nearest nobody is locked with.
        let mut best: Option<(bool, u64, usize)> = None;
        // Look as far as high ground could carry, then check each.
        let reach = terrain.reach(vision.reach_any(range));
        self.near_enemies(me, reach, owner, |j| {
            if !regs.alive[j]
                || !regs.fights(stances, i, j)
                || !vision.sees(owner, j, regs.owner[j])
                // A hidden archer holds its fire at enemies who can't see it
                // for cover (being out of their sight in fog of war is not
                // hiding).
                || vision.holds_fire(regs.owner[j], i, owner)
                // The world's parties (creeps) are left be until they fight
                // or are ordered on: an army passing a sleeping camp
                // doesn't shoot it awake.
                || (stances.is_world(regs.owner[j])
                    && regs.engaged[j].is_none()
                    && regs.attack_target[j].is_none())
                || too_close(j)
            {
                return;
            }
            let d = (regs.position[j] - me).length_sq_raw();
            let key = (salvo && regs.engaged[j].is_some(), d, j);
            if terrain.in_range(range_at(j), me, regs.position[j]) && best.is_none_or(|b| key < b) {
                best = Some(key);
            }
        });
        best.map(|(.., j)| j)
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

/// `accuracy` with a steady aim's ten more points (to at most 95), if
/// `steady`.
fn steadied(accuracy: u8, steady: bool) -> u8 {
    if !steady {
        return accuracy;
    }
    let more = (u32::from(accuracy) + steering::STEADY_ACCURACY).min(steering::MAX_ACCURACY);
    u32::from(accuracy).max(more) as u8
}

/// How much worse, in percent, a regiment this far out of order fights:
/// [`DISORDER_PERCENT`] at full disorder, fading as it re-forms.
fn disorder_percent(disorder: u8) -> u64 {
    // A longer disorder (a fast charge stopped on braced points) lasts
    // longer, not harder.
    DISORDER_PERCENT * u64::from(disorder.min(DISORDER_TICKS)) / u64::from(DISORDER_TICKS)
}

/// Percent chance a melee blow with `attack` lands on a soldier with
/// `defence` (docs/05-combat.md).
pub fn hit_percent(attack: i32, defence: i32) -> i32 {
    (50 + attack - defence).clamp(10, 90)
}

/// Percent of its usual damage a regiment deals in this state of mind.
pub fn heart_percent(state: MoraleState) -> u64 {
    match state {
        MoraleState::Wavering => WAVERING_DAMAGE_PERCENT,
        _ => 100,
    }
}

/// What each shot of regiment `i`'s next volley does (see
/// [`Shot::damage`]), for its rank and its side's weapons.
fn shot_damage(regs: &Regiments, stats: &UnitStats, i: usize) -> u32 {
    let damage = u64::from(stats.missile_damage) * u64::from(SHOT_SCALE);
    (damage * veterancy::missile_percent(regs, i) / 100).min(SHOT_MOST) as u32
}

/// The damage `fall` does to regiment `j` (its block `block`), in 1/256
/// hit points before the roll, and the side it comes from. A regiment's
/// volley falls on the block, so a packed one takes more; a tower's
/// arrows and bolts are aimed one by one, and its blasts fall on packed
/// blocks harder still. Arrows from the front mostly glance off a shield
/// wall; a bolt or blast doesn't. Trees catch some of whatever is loosed
/// into or out of a wood. A bolt hits big soldiers harder and goes no
/// deeper than a file.
fn falls_on(
    regs: &Regiments,
    units: &[UnitStats],
    terrain: &Terrain,
    j: usize,
    block: &Block,
    fall: &Fall,
) -> (u64, Side) {
    let packed = || {
        let area = i64::from((block.half_width * block.half_depth).raw()) * 4;
        i64::from(regs.models[j]) * REFERENCE_AREA_PER_SOLDIER * 100 / area.max(1)
    };
    let density = match (fall.tower, fall.kind) {
        (true, TowerShot::Blast) => packed().clamp(25, BLAST_DENSITY_MAX) as u64,
        (true, _) => 100,
        (false, _) => packed().clamp(25, 125) as u64,
    };
    let side = block.side_facing(fall.from);
    let shields = match fall.kind {
        TowerShot::Arrows => regs.formation[j].arrow_percent(side == Side::Front),
        _ => 100,
    };
    // Judged where the shots were aimed, as the shots on screen are.
    let trees = terrain.through_trees(fall.from, fall.aim);
    let (stats, lore) = (&units[regs.unit[j] as usize], regs.lore_of(j));
    let big = big_to_bolt(stats);
    let bolt_percent = if fall.kind == TowerShot::Bolt && big {
        BOLT_BIG_PERCENT
    } else {
        100
    };
    let timber = match fall.kind {
        TowerShot::Arrows => tricks::arrow_percent(fall.tricks, stats),
        _ => 100,
    };
    let expected = u64::from(fall.shots)
        * u64::from(fall.accuracy)
        * density
        * u64::from(fall.damage)
        * tricks::side_percent(stats, lore, side)
        * lore.taken()
        / (100 * 100 * 100 * 100)
        * shields
        * trees
        / (100 * 100)
        * VOLLEY_PACE_PERCENT
        / 100
        * bolt_percent
        * timber
        / (100 * 100);
    // A bolt runs down one file and stops.
    let expected = if fall.kind == TowerShot::Bolt {
        let file = u64::from(formation::ranks(regs.files[j], regs.models[j]))
            * u64::from(stats.hp_per_model)
            * 256
            * bolt_percent
            / 100;
        expected.min(file)
    } else {
        expected
    };
    // A wall's parapet covers those on it, not those still on their
    // ladders; nor are those behind a barricade of their own side's.
    let expected = if regs.on_wall[j] && !regs.climber[j] {
        expected * u64::from(regs.wall_cover[j]) / 100
    } else if terrain.sheltered(regs.owner[j], regs.position[j]) {
        expected * crate::fieldworks::COVER_ARROW_PERCENT / 100
    } else {
        expected
    };
    (expected, side)
}

/// Apply `expected` damage (in 1/256 hit points) to regiment `j`, rolled
/// within ±25%, landing on its `side`; the soldiers lost, and the hit
/// points taken. When a rank empties the block steps forward half a rank,
/// so its front stays where it was (the rear thins; the front rank holds),
/// unless that would step it onto blocked ground.
fn deal(
    regs: &mut Regiments,
    units: &[UnitStats],
    nav: &Nav,
    j: usize,
    expected: u64,
    side: Side,
    rng: &mut Pcg32,
) -> (u16, u32) {
    struck_on(regs, j, side);
    let whole = carry(regs, j, roll(expected, rng));
    let ranks_before = formation::ranks(regs.files[j], regs.models[j]);
    let taken = regs.take_damage_hp(j, whole.min(u64::from(u32::MAX)) as u32);
    step_up(regs, units, nav, j, ranks_before);
    taken
}

/// Regiment `j` takes `hp` of a hero ability's damage (see
/// [`crate::abilities`]): back ranks first, no dice and no armour, the
/// block stepping up as a rank empties. The soldiers lost.
pub(crate) fn hurt(regs: &mut Regiments, units: &[UnitStats], nav: &Nav, j: usize, hp: u32) -> u16 {
    let ranks_before = formation::ranks(regs.files[j], regs.models[j]);
    let (lost, _) = regs.take_damage_hp(j, hp);
    step_up(regs, units, nav, j, ranks_before);
    lost
}

/// Marks regiment `j` as struck on `side`, for its next morale check.
fn struck_on(regs: &mut Regiments, j: usize, side: Side) {
    regs.shock[j] |= match side {
        Side::Front => 0,
        Side::Flank => SHOCK_FLANK,
        Side::Rear => SHOCK_REAR,
    };
}

/// `expected` damage rolled ±25% on the combat random stream.
fn roll(expected: u64, rng: &mut Pcg32) -> u64 {
    expected * (192 + u64::from(rng.below(129))) / 256
}

/// Adds `rolled` (1/256 hit points) to regiment `j`'s carried fraction and
/// returns the whole hit points it makes, keeping the rest.
fn carry(regs: &mut Regiments, j: usize, rolled: u64) -> u64 {
    let total = rolled + u64::from(regs.damage_carry[j]);
    regs.damage_carry[j] = (total % 256) as u16;
    total / 256
}

/// One regiment's melee turn against its foe, as [`duel`] plays it.
struct Fight {
    /// The striking regiment and its foe.
    i: usize,
    j: usize,
    /// The foe's side that faces the striker.
    side: Side,
    /// The chance each blow lands, in percent.
    hit: u32,
    /// What one blow that lands does, in 1/256 hit points, before its roll.
    landed: u64,
}

/// The soldiers of a regiment who strike on its turn (see [`strikers`]):
/// their slots, and each one's share of a whole blow, in percent.
struct Strikers {
    slots: [(u16, u8); 2 * formation::MAX_MODELS as usize],
    count: usize,
    /// Those striking whole blows (not a spear's second rank).
    whole: u16,
    /// For a flank of the foe: whether it is the one by its last file.
    theirs_last_file: bool,
}

impl Strikers {
    fn push(&mut self, slot: u16, share: u8) {
        self.slots[self.count] = (slot, share);
        self.count += 1;
        self.whole += u16::from(share == 100);
    }

    fn fighters_percent(&self) -> u64 {
        self.slots[..self.count]
            .iter()
            .map(|&(_, share)| u64::from(share))
            .sum()
    }
}

/// Who of regiment `i` strikes its foe `j` (whose block is `them`) on this
/// turn: only soldiers who touch it (frontage, docs/29-restart-plan.md).
/// Its men along `my_side` whose spot is across from `side` of the foe's
/// block, or within [`REACH`] of its ends, strike (and for spears and pikes on the front, the man behind each
/// at [`crate::SECOND_RANK_PERCENT`]); from the rear, no more than half its
/// front, as men have to turn round. Every striker takes his own width of
/// the foe's side, until the side is full: other regiments striking the
/// same side since the foe's last turn have taken their share already. At
/// a ladder head only `head` strike, head on ([`crate::manning::LADDER_FRONT`],
/// or over a siege tower [`crate::siege_kit::TOWER_FRONT`]).
#[allow(clippy::too_many_arguments)]
fn strikers(
    regs: &mut Regiments,
    units: &[UnitStats],
    nav: &Nav,
    i: usize,
    j: usize,
    them: &Block,
    my_side: Side,
    side: Side,
    head: Option<u16>,
) -> Strikers {
    let models = regs.models[i];
    let attacker = &units[regs.unit[i] as usize];
    // A wedge's charge drives the riders behind the point home too, a file
    // each behind every man at the point (docs/05, "Wedge"); the second
    // rank then strikes in full, not at a spear's half.
    let driving =
        my_side == Side::Front && regs.formation[i] == Formation::Wedge && regs.charge[i] > 0;
    let second_rank = my_side == Side::Front && attacker.reach && !driving;
    let theirs_last_file = last_file_nearer(regs, units, j, regs.position[i]);
    let mut out = Strikers {
        slots: [(0, 0); 2 * formation::MAX_MODELS as usize],
        count: 0,
        whole: 0,
        theirs_last_file,
    };
    let mine = Edge::of(
        regs,
        i,
        my_side,
        last_file_nearer(regs, units, i, regs.position[j]),
    );
    let front = mine.files.min(models);
    if let Some(head) = head {
        for k in 0..front.min(head) {
            out.push(k, 100);
        }
        return out;
    }
    // The side, and the corners at its ends: a man just past an end still
    // reaches the end man of it, unless a wall stands between.
    let (axis, extent) = match side {
        Side::Flank => (them.forward, them.half_depth),
        _ => (them.right, them.half_width),
    };
    let room = usize::from(Round::side_of(them, regs.position[i]));
    let (fs, rs) = attacker.spacing(regs.formation[i]);
    let width = if my_side == Side::Flank { rs } else { fs };
    let full = (extent + REACH) * 2;
    let most = if my_side == Side::Rear {
        front.div_ceil(2)
    } else {
        u16::MAX
    };
    let mut taken = Fx::from_raw(i32::from(regs.room_taken[j][room]) << 14);
    let mut strikers = 0;
    // Room for men round the ends: the depth of the sides there.
    let round_extent = match side {
        Side::Flank => them.half_width,
        _ => them.half_depth,
    };
    let round_room = (round_extent * 4 / width.max(Fx::from_ratio(1, 4)))
        .floor_int()
        .max(0);
    let mut round_used = 0;
    // Men fill the room from the one facing the middle of the side outwards,
    // in turn to either hand, so both ends of an overlapping line close in.
    let len = mine.len();
    let along_of =
        |regs: &Regiments, n: u16| (slot_pos(regs, units, i, mine.slot(n)) - them.centre).dot(axis);
    let mid = (0..len)
        .min_by_key(|&n| along_of(regs, n).abs())
        .unwrap_or(0);
    let short = mid.min(len.saturating_sub(1 + mid));
    for m in 0..len {
        if strikers == most || taken + Fx::from_raw(width.raw() / 2) > full {
            break;
        }
        // mid, mid+1, mid-1, mid+2, ... until the shorter hand runs out,
        // then on along the longer one.
        let n = if m <= 2 * short {
            if m % 2 == 1 {
                mid + m.div_ceil(2)
            } else {
                mid - m / 2
            }
        } else if mid + short < len - 1 {
            mid + (m - short)
        } else {
            mid - (m - short)
        };
        let k = mine.slot(n);
        let p = man_pos(regs, units, i, k);
        let along = (p - them.centre).dot(axis);
        if along.abs() > extent + REACH {
            // Stepped round the end (see `bodies`): he strikes the side
            // round it while he is within reach of the block, as many as
            // that side has room for.
            if round_used >= round_room || them.distance_to(p) > REACH {
                continue;
            }
            let corner = them.nearest(p);
            if nav.blocks(regs.tread(i), p, corner) {
                continue;
            }
            round_used += 1;
            strikers += 1;
            out.push(k, 100);
            continue;
        }
        if along.abs() > extent {
            let end = them.centre + axis * if along > Fx::ZERO { extent } else { -extent };
            if nav.blocks(regs.tread(i), p, end) {
                continue;
            }
        }
        taken += width;
        strikers += 1;
        out.push(k, 100);
        if second_rank && k + mine.files < models {
            out.push(k + mine.files, crate::SECOND_RANK_PERCENT as u8);
        }
        if driving {
            let mut behind = k + mine.files;
            while behind < models && out.count < out.slots.len() {
                out.push(behind, 100);
                behind += mine.files;
            }
        }
    }
    // Kept in quarters of a tile, rounded up so the room never grows.
    regs.room_taken[j][room] = u8::try_from((taken.raw() + 16383) >> 14).unwrap_or(u8::MAX);
    // They strike in their order along the line, as before frontage.
    let files = mine.files.max(1);
    out.slots[..out.count].sort_unstable_by_key(|&(k, _)| (k % files, k));
    out
}

/// Regiment `i`, locked with `j`, had hardly anyone able to strike on this
/// turn. After [`CROWDED_TURNS`] of it in a row, free to go round, it
/// looks for a better side to go round to (see [`open_side`]); with none,
/// it counts its turns afresh. A turn braced, holding, on a wall or
/// falling back is not counted and starts the count again, so one let go
/// from those still waits its turns before it leaves its line.
fn crowded_out(regs: &mut Regiments, nav: &Nav, i: usize, j: usize, me: &Block, them: &Block) {
    if regs.braced[i] || regs.hold[i] || regs.on_wall[i] || regs.falling_back[i] > 0 {
        regs.crowded[i] = 0;
        return;
    }
    regs.crowded[i] = regs.crowded[i].saturating_add(1);
    if regs.crowded[i] < CROWDED_TURNS {
        return;
    }
    // From here it counts ticks on the way round.
    regs.crowded[i] = 0;
    regs.round[i] = open_side(regs, nav, i, j, me, them, false).map(Round::pack);
    if regs.round[i].is_some() {
        // Going round means taking this fight on, as an attack order
        // would: it no longer seeks the spot it was once sent to, which
        // the crowding look would otherwise turn it back to should it
        // lose sight of the foe near there (see `Vision`).
        regs.take_on(i, regs.handle(j));
    }
}

/// A regiment crowded out of its fight going round its foe (see
/// [`open_side`]): from the side of the foe's block it was on to one next
/// to it (sides by [`Round::normal`]), first to the corner between them,
/// so it never walks through the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Round {
    from: u8,
    to: u8,
    corner: bool,
}

impl Round {
    /// Packed into a byte that is never zero, so `Option` of it is one byte.
    fn pack(self) -> NonZeroU8 {
        NonZeroU8::new(self.from | self.to << 2 | u8::from(self.corner) << 4 | 32)
            .unwrap_or(NonZeroU8::MAX)
    }

    fn unpack(code: NonZeroU8) -> Round {
        let code = code.get();
        Round {
            from: code & 3,
            to: code >> 2 & 3,
            corner: code & 16 != 0,
        }
    }

    /// Side `s` of `block` (front, right flank, left flank, rear): the way
    /// out of it, and how far its edge is from the centre.
    fn normal(block: &Block, s: u8) -> (FxVec2, Fx) {
        match s {
            0 => (block.forward, block.half_depth),
            1 => (block.right, block.half_width),
            2 => (block.right * -Fx::ONE, block.half_width),
            _ => (block.forward * -Fx::ONE, block.half_depth),
        }
    }

    /// Which side of `block` the point `p` is beyond, numbered as
    /// [`Round::normal`] (and `Regiments::room_taken`).
    fn side_of(block: &Block, p: FxVec2) -> u8 {
        match block.side_facing(p) {
            Side::Front => 0,
            Side::Flank if (p - block.centre).dot(block.right) >= Fx::ZERO => 1,
            Side::Flank => 2,
            Side::Rear => 3,
        }
    }

    /// Where a regiment with block `me` heads for, round the foe's `them`:
    /// the corner, then the middle of the side, a little off its edge.
    fn spots(self, them: &Block, me: &Block) -> (FxVec2, FxVec2) {
        let gap = me.half_depth + REACH / 2;
        let (to, edge) = Round::normal(them, self.to);
        let side = them.centre + to * (edge + gap);
        let (from, edge) = Round::normal(them, self.from);
        (side + from * (edge + gap), side)
    }
}

/// Where regiment `i`, crowded out of its fight with `j`, should go round
/// to: a side of `j` next to the one `i` is on, with fewer foes on it than
/// that one, and an open way there by the corner between them. The side
/// with the fewest wins, then the nearer. With none, but nobody else on its
/// own side, it steps square in front of that side. `approaching`: not in
/// the fight yet, it goes round only if friends already fight on its side.
fn open_side(
    regs: &Regiments,
    nav: &Nav,
    i: usize,
    j: usize,
    me: &Block,
    them: &Block,
    approaching: bool,
) -> Option<Round> {
    let mine = Round::side_of(them, me.centre);
    let foe = Some(regs.handle(j));
    let mut on = [0u16; 4];
    on[mine as usize] = 1;
    for k in 0..regs.alive.len() {
        if k != i && regs.alive[k] && regs.engaged[k] == foe {
            on[Round::side_of(them, regs.position[k]) as usize] += 1;
        }
    }
    if approaching && on[mine as usize] < 2 {
        // Its own side is free: straight in.
        return None;
    }
    (0..4u8)
        // Next to it: not the same side, nor the one across. Only off a
        // side shared with friends, and only to one that stays emptier
        // once it is there, so nobody swaps back and forth (alone, a short
        // side is as good as any).
        .filter(|&s| {
            s != mine
                && s != 3 - mine
                && on[mine as usize] >= 2
                && on[s as usize] + 2 <= on[mine as usize]
        })
        .filter_map(|s| {
            let round = Round {
                from: mine,
                to: s,
                corner: true,
            };
            let (corner, spot) = round.spots(them, me);
            let open = !nav.blocks(regs.tread(i), me.centre, corner)
                && !nav.blocks(regs.tread(i), corner, spot)
                && room_for(nav, regs.tread(i), me, &[corner, spot]);
            open.then(|| (on[s as usize], (spot - me.centre).length_sq_raw(), round))
        })
        .min_by_key(|&(n, d, _)| (n, d))
        .map(|(.., round)| round)
        .or_else(|| {
            // Alone on its side and still out of it (only a corner meets
            // it): it steps across to face the side square.
            let square = Round {
                from: mine,
                to: mine,
                corner: false,
            };
            let (_, spot) = square.spots(them, me);
            (!approaching
                && on[mine as usize] == 1
                && !nav.blocks(regs.tread(i), me.centre, spot)
                && room_for(nav, regs.tread(i), me, &[spot]))
            .then_some(square)
        })
}

/// Whether regiment `i`'s block (`me`) fits on the ground at each of
/// `spots`: the way round must be wide enough for the block, not just its
/// centre (a narrow pass has no room beside a fight).
fn room_for(nav: &Nav, owner: PlayerId, me: &Block, spots: &[FxVec2]) -> bool {
    let tiles = me
        .half_width
        .min(me.half_depth)
        .floor_int()
        .clamp(1, OPEN_GROUND);
    spots.iter().all(|&p| nav.open_around(owner, p, tiles))
}

/// The soldiers of a regiment along one side of its block, in order from
/// one end to the other.
#[derive(Clone, Copy)]
struct Edge {
    side: Side,
    /// For a flank, which: the end of each rank with the last file, or the
    /// first.
    last_file: bool,
    files: u16,
    models: u16,
}

impl Edge {
    fn of(regs: &Regiments, i: usize, side: Side, last_file: bool) -> Edge {
        let models = regs.models[i];
        Edge {
            side,
            last_file,
            files: regs.files[i].clamp(1, models.max(1)),
            models,
        }
    }

    fn ranks(&self) -> u16 {
        formation::ranks(self.files, self.models)
    }

    /// How many soldiers stand along it.
    fn len(&self) -> u16 {
        match self.side {
            Side::Front => self.files.min(self.models),
            Side::Rear => self.models - (self.ranks() - 1) * self.files,
            Side::Flank => self.ranks(),
        }
    }

    /// The slot of its `n`th soldier.
    fn slot(&self, n: u16) -> u16 {
        match self.side {
            Side::Front => n,
            Side::Rear => (self.ranks() - 1) * self.files + n,
            Side::Flank if self.last_file => (n * self.files + self.files - 1).min(self.models - 1),
            Side::Flank => n * self.files,
        }
    }
}

/// Where soldier `k` of regiment `i` stands.
pub(crate) fn slot_pos(regs: &Regiments, units: &[UnitStats], i: usize, k: u16) -> FxVec2 {
    let (fs, rs) = regs.spacing_now(units, i);
    let local = formation::slot_offset(k, regs.files[i], regs.models[i], fs, rs);
    formation::local_to_world(regs.position[i], regs.facing[i], local)
}

/// Where soldier `k` of regiment `i` really stands: his slot, or where his
/// body has been pushed to off it (see [`crate::bodies`]).
pub(crate) fn man_pos(regs: &Regiments, units: &[UnitStats], i: usize, k: u16) -> FxVec2 {
    slot_pos(regs, units, i, k) + regs.off_slot(i, k)
}

/// The soldier of regiment `j` whose body stands nearest `p` (the first
/// in slot order of any as near).
fn nearest_man(regs: &Regiments, units: &[UnitStats], j: usize, p: FxVec2) -> u16 {
    (0..regs.models[j])
        .min_by_key(|&t| ((man_pos(regs, units, j, t) - p).length_sq_raw(), t))
        .unwrap_or(0)
}

/// How many of regiment `j`'s soldiers stand under a volley aimed at `at`
/// (its block `block`, as it would stand there, a tile wider each way).
fn men_under(regs: &Regiments, units: &[UnitStats], j: usize, block: &Block, at: FxVec2) -> u16 {
    let models = regs.models[j];
    if regs.awake[j] == 0 && block.centre == at {
        return models;
    }
    let (wide, deep) = (block.half_width + Fx::ONE, block.half_depth + Fx::ONE);
    (0..models)
        .filter(|&k| {
            let d = man_pos(regs, units, j, k) - at;
            d.dot(block.right).abs() <= wide && d.dot(block.forward).abs() <= deep
        })
        .count() as u16
}

/// Whether regiment `i`'s flank by its last file is nearer `point` than
/// the one by its first.
fn last_file_nearer(regs: &Regiments, units: &[UnitStats], i: usize, point: FxVec2) -> bool {
    let files = regs.files[i].clamp(1, regs.models[i].max(1));
    let first = slot_pos(regs, units, i, 0);
    let last = slot_pos(regs, units, i, files - 1);
    (last - point).length_sq_raw() < (first - point).length_sq_raw()
}

/// The soldiers along one side of a regiment's block, laid out on the
/// ground, for finding who stands across from a point.
struct Line {
    edge: Edge,
    /// The first soldier's spot, and the way to the last one's.
    a: FxVec2,
    along: FxVec2,
}

impl Line {
    fn of(regs: &Regiments, units: &[UnitStats], j: usize, side: Side, last_file: bool) -> Line {
        let edge = Edge::of(regs, j, side, last_file);
        let a = slot_pos(regs, units, j, edge.slot(0));
        let b = slot_pos(regs, units, j, edge.slot(edge.len().max(1) - 1));
        Line {
            edge,
            a,
            along: b - a,
        }
    }

    /// The soldier across from the point `p`: the one nearest where `p`
    /// falls on the line through the side's ends.
    fn across_from(&self, p: FxVec2) -> u16 {
        let n = self.edge.len();
        if n <= 1 {
            return self.edge.slot(0);
        }
        let (along, from_a) = (self.along, p - self.a);
        let dot = i64::from(from_a.x.raw()) * i64::from(along.x.raw())
            + i64::from(from_a.y.raw()) * i64::from(along.y.raw());
        let num = dot * i64::from(n - 1);
        let den = (along.length_sq_raw() as i64).max(1);
        let at = ((2 * num + den) / (2 * den)).clamp(0, i64::from(n - 1));
        self.edge.slot(at as u16)
    }
}

/// Regiment `fight.i`'s turn in melee: each of its `strikers` strikes the
/// soldier across from him on the foe's side that faces it. A blow lands
/// with the chance to hit, and then takes its damage (times the striker's
/// share), rolled ±25%, off its man; he dies when his hit points run out,
/// and the soldier in the last slot steps up into his place and takes the
/// rest of the blow. Blows are told to `blows`, while it has room.
fn duel(
    regs: &mut Regiments,
    units: &[UnitStats],
    nav: &Nav,
    fight: Fight,
    strikers: &Strikers,
    rng: &mut Pcg32,
    mut blows: Option<&mut Room<Blow>>,
) {
    let Fight {
        i,
        j,
        side,
        hit,
        landed,
    } = fight;
    let theirs_last_file = strikers.theirs_last_file;
    struck_on(regs, j, side);
    let ranks_before = formation::ranks(regs.files[j], regs.models[j]);
    // The foe's side facing us, laid out again only when a man falls.
    let mut line = Line::of(regs, units, j, side, theirs_last_file);
    let striker = RegimentHandle {
        index: i as u32,
        generation: regs.generation[i],
    };
    let target = RegimentHandle {
        index: j as u32,
        generation: regs.generation[j],
    };
    // Men running away keep no line: each blow falls on the nearest of
    // them, a straggler first.
    let scattered = regs.morale_state[j].broken();
    for &(k, share) in &strikers.slots[..strikers.count] {
        if regs.models[j] == 0 {
            break;
        }
        let p = man_pos(regs, units, i, k);
        let t = if scattered {
            nearest_man(regs, units, j, p)
        } else {
            line.across_from(p)
        };
        let outcome = if rng.below(100) >= hit {
            Outcome::Parried
        } else {
            let damage = carry(regs, j, roll(landed * u64::from(share) / 100, rng));
            match regs.wound(j, t, damage.min(u64::from(u16::MAX)) as u16) {
                // Too light to cut him, this time: it glanced off.
                0 if damage == 0 => Outcome::Parried,
                0 => Outcome::Wounded,
                men => {
                    veterancy::credit(regs, units, i, regs.unit[j], men, false);
                    // A hero's kills strike fear into the ranks it cuts.
                    if regs.hero_level[i] > 0 {
                        let points = crate::heroes::HERO_SHOCK.saturating_mul(men as i16);
                        crate::morale::shake(regs, j, points, crate::morale::WHY_HERO);
                    }
                    if regs.models[j] > 0 {
                        line = Line::of(regs, units, j, side, theirs_last_file);
                    }
                    Outcome::Killed { men: men as u8 }
                }
            }
        };
        if let Some(list) = blows.as_deref_mut() {
            list.offer(Blow {
                striker,
                striker_slot: k as u8,
                target,
                target_slot: t as u8,
                outcome,
            });
        }
    }
    step_up(regs, units, nav, j, ranks_before);
}

/// A regiment that has lost whole ranks (it had `ranks_before`) steps
/// forward, so its front stays where it was (in melee, in contact). A
/// broken one, cut down as it runs, has no line to hold and stays put, and
/// so does one held fast (a trap, a cocoon).
fn step_up(regs: &mut Regiments, units: &[UnitStats], nav: &Nav, j: usize, ranks_before: u16) {
    let ranks_after = formation::ranks(regs.files[j], regs.models[j]);
    if regs.models[j] > 0
        && ranks_after < ranks_before
        && !regs.morale_state[j].broken()
        && !regs.on_wall[j]
        && !regs.held_fast(j)
    {
        let (_, spacing) = units[regs.unit[j] as usize].spacing(regs.formation[j]);
        let step = Fx::from_raw(spacing.raw() * i32::from(ranks_before - ranks_after) / 2);
        let to = regs.position[j] + regs.facing[j].to_vec() * step;
        if !nav.blocks(regs.tread(j), regs.position[j], to) {
            regs.position[j] = to;
        }
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU8;

    use gc_fixed::FxVec2;

    use super::{Block, CROWDED_TURNS, SKIRMISH_STEP, men_under, nearest_man};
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
            super::crowded_out(&mut w.regiments, &w.nav, i, j, &me, &them);
        }
        assert_eq!(w.regiments.crowded[i], 0);
        w.regiments.hold[i] = false;
        super::crowded_out(&mut w.regiments, &w.nav, i, j, &me, &them);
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
            super::crowded_out(&mut w.regiments, &w.nav, i, j, &me, &them);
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
        let at = super::man_pos(&w.regiments, &DRILL_UNITS, i, 5);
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
        use super::{MISSILE_SPEED, SHOT_SCALE, Shooter, Shot, TowerShot};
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
        use super::{Block, Fall, SHOT_MOST, TowerShot, falls_on, shot_damage};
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
        assert_eq!(side, super::Side::Rear);
        assert!(hurt > SHOT_MOST, "{hurt}");
    }
}
