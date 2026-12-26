//! Friends sharing the ground: keeping apart, stepping aside, lanes past one
//! another, and a place to stand at the end of the march.

use gc_fixed::{Angle, Fx, FxVec2};

use crate::brigades::Brigades;
use crate::combat::block::Block;
use crate::combat::{
    CROWDING, Combat, OWNER_SLOTS, PATIENCE, PUSH_RAMP, PUSHING, REACH, Whose, placement,
};
use crate::conquest::Conquest;
use crate::nav::Nav;
use crate::regiments::{Order, Regiments};
use crate::{Stances, UnitStats};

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

/// Overlap past which neither the slowdown nor the disorder grows: the
/// crowd check stops looking once it finds this much, and stores no more.
const SATURATED: Fx = Fx::from_raw(CROWDING.raw() + PUSH_RAMP.raw());

/// How far past touching distance the crowd check looks, so a regiment
/// with no friend that near can march a few ticks without looking again.
const LOOK_AHEAD: Fx = Fx::from_int(2);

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
    /// called in tight ground (see [`super::OPEN_GROUND`]); in the open, friends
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

    /// How deep each regiment overlaps friendly blocks (`crowd`, measured
    /// every [`CROWD_EVERY`] ticks), and the disorder that follows from it:
    /// full while overlapping by more than [`PUSHING`], fading over
    /// [`super::DISORDER_TICKS`] once clear. Routers neither crowd nor are
    /// crowded (they are past caring about order).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn crowding(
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
}
