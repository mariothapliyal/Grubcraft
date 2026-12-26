//! Regiments moving a tick: marching along their routes, squeezing through
//! narrow ground, and the steps of a hero steered by hand.

use gc_fixed::{Angle, Fx, FxVec2};

use crate::brigades::right_of;
use crate::combat::{Combat, OPEN_GROUND, PATIENCE};
use crate::nav::Nav;
use crate::passages::{CLOSED, Filing, Pass};
use crate::regiments::{
    HOLD_DRIVEN_PERCENT, KEEP_STEPPED, Regiments, SHUFFLE_DISTANCE, SIDESTEP_PERCENT, Strike,
    Stuck, hundredths_per_second,
};
use crate::steering::{Drive, Steering, percent_of};
use crate::terrain::Terrain;
use crate::{Stances, UnitStats, formation, nav};

/// Beyond this angle off its way (90 degrees), a regiment turns on the
/// spot before marching (see [`wheeling_pace`]).
const TURN_BEFORE_MARCH: i32 = 0x4000;

/// Within this angle off its way (45 degrees), it marches at full pace.
const WHEEL_FULL_PACE: i32 = 0x2000;

/// Beyond this angle off its way (135 degrees), a block of several men
/// faces about instead of turning: every man turns where he stands and the
/// rear rank becomes the front (see [`Regiments::face_about`]).
const ABOUT_FACE: i32 = 0x6000;

/// The pace of a block marching `off` (raw angle units) away from where it
/// faces: it wheels as it marches, at full pace within [`WHEEL_FULL_PACE`],
/// easing to half pace at [`TURN_BEFORE_MARCH`]; further off it stands and
/// turns (`None`). So an order to the side gets it moving at once. In tight
/// ground, and for a run-up, only the first 45 degrees count (see
/// `step_movement`).
fn wheeling_pace(pace: Fx, off: i32) -> Option<Fx> {
    let off = off.abs();
    if off <= WHEEL_FULL_PACE {
        return Some(pace);
    }
    if off > TURN_BEFORE_MARCH {
        return None;
    }
    let span = TURN_BEFORE_MARCH - WHEEL_FULL_PACE;
    let cut = i64::from(pace.raw()) * i64::from(off - WHEEL_FULL_PACE) / i64::from(2 * span);
    Some(Fx::from_raw(pace.raw() - cut as i32).max(Fx::from_raw(1)))
}

/// How fast a block steps without turning toward the way it goes, out of
/// `pace`, for the step `delta` (`dist` long) while it faces `facing`: at
/// full pace ahead (within 45 degrees of its front), three quarters
/// sidestepping and half backing (within 45 degrees of its rear).
fn drilled_pace(pace: Fx, facing: Angle, delta: FxVec2, dist: Fx) -> Fx {
    if dist.raw() <= 0 {
        return Fx::from_raw(pace.raw() / 2);
    }
    // Cosine of 45 degrees, times the step's length.
    let diagonal = dist * Fx::from_ratio(181, 256);
    let ahead = facing.to_vec().dot(delta);
    let percent = if ahead >= diagonal {
        100
    } else if ahead <= Fx::ZERO - diagonal {
        50
    } else {
        SIDESTEP_PERCENT
    };
    Fx::from_raw((i64::from(pace.raw()) * percent / 100) as i32)
}

/// A waypoint short of the end of a route counts as reached within this
/// many tiles.
const WAYPOINT_NEAR: Fx = Fx::ONE;

/// It looks for friends to keep its spacing from at most every this
/// many ticks, keeping up its last step aside in between.
const KEEP_EVERY: u8 = 4;

/// Ticks between looks at whether the way ahead has cleared, while queuing.
const RECHECK: u8 = 4;

/// The most ticks a regiment marches without looking for friends in its
/// way (see `clear`).
const CLEAR_TICKS: u8 = 8;

/// Ticks between steps of narrowing (see [`Regiments::squeeze`]), and
/// between widening by a file once there is room again.
const SQUEEZE_TICKS: u8 = 2;

/// `grow` counts in sixteenths of a tile (raw fixed point).
const GROW_UNIT: i32 = Fx::ONE.raw() / 16;

const WIDEN_TICKS: u8 = 6;

/// Room kept between a squeezed block's outermost soldiers and blocked
/// ground, in tiles.
const SQUEEZE_MARGIN: Fx = Fx::from_ratio(1, 2);

/// Room to spare, beyond that, before a squeezed block widens by a file.
const WIDEN_SPARE: Fx = Fx::from_ratio(1, 2);

/// How far beyond its front rank a marching block looks for narrowing
/// ground, in tiles.
const SQUEEZE_LOOK: Fx = Fx::from_int(2);

/// How near (tiles, along each axis) the next waypoint of a block's route
/// is looked at for a narrows to narrow to fit beforehand (see `squeeze`).
const NARROWS_AHEAD: Fx = Fx::from_int(8);

/// How a regiment's momentum follows its speed: it eases a
/// [`MOMENTUM_EASE`]th of the way there each tick, so it is about two
/// thirds there after two seconds and all but there after six.
const MOMENTUM_EASE: u32 = 2 * crate::TICKS_PER_SECOND;

/// Momentum `was`, eased a step toward `now` (both hundredths of a tile a
/// second), rounding toward `now` so it settles on a steady speed exactly.
fn ease_momentum(was: u16, now: u32) -> u16 {
    let toward = if now > u32::from(was) {
        MOMENTUM_EASE - 1
    } else {
        0
    };
    let eased = (u32::from(was) * (MOMENTUM_EASE - 1) + now + toward) / MOMENTUM_EASE;
    eased.min(u32::from(u16::MAX)) as u16
}

impl Regiments {
    /// Slot `i` narrows into a deeper column where the ground beside it
    /// is too tight for its block (a ford, a pass, a gap between woods on
    /// the edge of the water), a file at a time, looking a little ahead
    /// while it marches; once there is room again it widens back to its
    /// frontage, more slowly, so it doesn't flicker. Only while it marches
    /// or is still narrowed, never in melee or braced.
    fn squeeze(
        &mut self,
        i: usize,
        nav: &Nav,
        terrain: &Terrain,
        units: &[UnitStats],
        pass: Option<&Pass>,
    ) {
        let models = self.models[i].max(1);
        let frontage = self.frontage[i].clamp(1, models);
        let marching = self.target[i].is_some();
        let tread = self.tread(i);
        if !nav.has_map()
            || (!marching && self.files[i] == frontage && !nav.on_bridge(tread, self.position[i]))
        {
            return;
        }
        if self.reform[i] > 0 {
            self.reform[i] -= 1;
            return;
        }
        let stats = &units[self.unit[i] as usize];
        let (fs, rs) = stats.spacing(self.formation[i]);
        // Going over a bridge or through a gate, it is as wide as that is,
        // wherever across it the block is just now.
        let through = (pass.filter(|p| p.narrow())).map(|p| p.files.min(frontage));
        let look = if marching { SQUEEZE_LOOK } else { Fx::ZERO };
        // Open all round for the whole block at full frontage: no need to
        // measure.
        let (w, d) = formation::block_size(frontage, models, fs, rs);
        let reach = (w + d) / 2 + look + SQUEEZE_MARGIN + WIDEN_SPARE;
        let reach_tiles = reach
            .ceil_int()
            .min(i32::from(nav::CLEAR_CAP) / nav::CELLS_PER_TILE);
        let files = self.files[i];
        // The outermost soldiers stand half a spacing in from the block's
        // edge.
        let outer = |f: u16| Fx::from_raw(fs.raw() * i32::from(f - 1) / 2) + SQUEEZE_MARGIN;
        // Room either side of the centre, unless open all round (then the
        // whole frontage fits, however wide: the measure stops at
        // `CLEAR_CAP`).
        // On a bridge (any of the lines across the block, so the front
        // narrows as it steps on), the deck's edges over a ford count too
        // (see `Nav::room_across`).
        let half = formation::block_size(files, models, fs, rs).1 / 2;
        let lines = [half + look, half, Fx::ZERO, -half];
        let (at, ahead) = (self.position[i], self.facing[i].to_vec());
        let tight = through.is_none()
            && (!nav.open_around(tread, at, reach_tiles)
                || lines.iter().any(|&a| nav.on_bridge(tread, at + ahead * a)));
        let reach = Fx::from_int(reach_tiles);
        let room = tight.then(|| {
            let here =
                nav.room_across(tread, at, self.facing[i], reach, &lines, |p| terrain.wet(p));
            // A narrows its route turns into just ahead (a gate, a
            // bridge's deck): it narrows to fit on the way up to it, so it
            // files in as a column instead of jamming the mouth broadside.
            // (Open all round there, it is no narrows.)
            // (Not a regiment a brigade steers: what it walks at is a
            // point just ahead of it, not a turn of its route.)
            let ahead = (self.target[i])
                .filter(|_| self.step_with[i] == 0)
                .and_then(|t| nav.steer(i, t))
                .and_then(|(w, _)| {
                    let d = w - at;
                    // (On it, there is no telling which way is across.)
                    let near =
                        d != FxVec2::ZERO && d.x.abs() < NARROWS_AHEAD && d.y.abs() < NARROWS_AHEAD;
                    let narrows = near && !nav.open_around(tread, w, reach_tiles);
                    narrows.then(|| {
                        nav.half_width_across(tread, w, Angle::of_vec(d), reach, |p| terrain.wet(p))
                    })
                });
            ahead.map_or(here, |width| here.min(width))
        });
        let fits = |f: u16, spare: Fx| room.is_none_or(|room| outer(f) + spare <= room);
        let fit = (1..=frontage)
            .rev()
            .find(|&f| fits(f, Fx::ZERO))
            .unwrap_or(1)
            .max(self.files_floor[i].min(frontage));
        // (Waiting its turn, no narrower than that, whatever is beside it.)
        let waiting = (pass.filter(|p| !p.gone())).map_or(1, |p| p.files.min(frontage));
        let fit = through.unwrap_or(fit.max(waiting));
        if fit < files {
            // Halve the gap each step: a sudden narrows closes quickly.
            let narrower = files - (files - fit).div_ceil(2);
            // The column grows forward, not back into whoever follows: its
            // next steps take it on by half the added depth (but not an
            // attack column's, into the foe, nor a block turning to its
            // way, whose depth lies across it, nor one whose head would
            // grow into a ford, which it comes out of a block at a time).
            let deeper = formation::block_size(narrower, models, fs, rs).1 - half * 2;
            let head = at + ahead * (half + deeper);
            let along = |t| {
                nav.steer(i, t).is_some_and(|(w, _)| {
                    let d = w - at;
                    d != FxVec2::ZERO
                        && i32::from(self.facing[i].delta_to(Angle::of_vec(d))).abs()
                            <= WHEEL_FULL_PACE
                })
            };
            if self.attack_target[i].is_none()
                && !terrain.wet(at)
                && !terrain.wet(head)
                && self.target[i].is_some_and(along)
            {
                let owed = i32::from(self.grow[i]) + (deeper / 2).raw() / GROW_UNIT;
                self.grow[i] = owed.clamp(0, i32::from(u8::MAX)) as u8;
            }
            self.files[i] = narrower;
            self.reform[i] = SQUEEZE_TICKS;
        } else if fit > files && fits(files + 1, WIDEN_SPARE) {
            self.files[i] = files + 1;
            self.reform[i] = WIDEN_TICKS;
        }
    }

    /// Whether marching slot `j` goes before marching slot `i` where the
    /// two can't pass side by side (a ford, a gap): the one nearer its
    /// goal, and between two as near, the lower slot. Every pair agrees
    /// and nobody can wait on itself round a ring, so a crowd at a gap
    /// always has one going through (see `Combat::friend_in_the_way`).
    pub(crate) fn goes_first(&self, j: usize, i: usize) -> bool {
        let (Some(gj), Some(gi)) = (self.target[j], self.target[i]) else {
            return false;
        };
        let left = |g: FxVec2, k: usize| (g - self.position[k]).length_sq_raw();
        (left(gj, j), j) < (left(gi, i), i)
    }

    /// The charger driving slot `i` back after ploughing into it: only
    /// while that lasts, `i` is in a fight and holding together, and the
    /// charger is still fighting it.
    pub(crate) fn plougher(&self, i: usize) -> Option<usize> {
        if self.ploughed[i] == 0 || self.engaged[i].is_none() || self.morale_state[i].broken() {
            return None;
        }
        self.ploughed_by[i]
            .and_then(|h| self.resolve(h))
            .filter(|&k| self.foe(k) == Some(i))
    }

    /// How fast slot `i` is being driven back, in percent of
    /// [`GIVE_GROUND`](crate::combat::GIVE_GROUND): at full pace while a
    /// charge that ploughed into it lasts, else as the exchange says.
    pub(crate) fn driven_pace(&self, i: usize) -> u8 {
        if self.plougher(i).is_some() {
            100
        } else if self.hold[i] {
            // Standing fast, it gives ground grudgingly.
            (u16::from(self.giving[i]) * u16::from(HOLD_DRIVEN_PERCENT) / 100) as u8
        } else {
            self.giving[i]
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step_movement(
        &mut self,
        nav: &mut Nav,
        terrain: &Terrain,
        combat: &Combat,
        units: &[UnitStats],
        stances: &Stances,
        steering: &Steering,
        filing: &Filing,
        tick: u32,
    ) {
        for i in 0..self.alive.len() {
            let pass = filing.of(i);
            // Its ranks close up to go through, and open out again after. If
            // it has to fight there they stay as they are: opened out, they
            // would stand among the men close behind.
            // (One in a fight has no [`Pass`].)
            if pass.is_some_and(Pass::narrow) {
                self.closed[i] = (self.closed[i] + 1).min(CLOSED);
            } else if self.closed[i] > 0 && !filing.holds(i) {
                self.closed[i] -= 1;
            }
            // On a wall, the wall holds it where it stands.
            if !self.alive[i] || self.on_wall[i] {
                continue;
            }
            let was = self.position[i];
            self.set_keep(i, KEEP_STEPPED, false);
            // Its speed eases toward nothing unless it steps forward below.
            let coasting = self.momentum[i];
            if coasting != 0 {
                self.momentum[i] = ease_momentum(coasting, 0);
            }
            // Falling back ends when time runs out, wherever it got to.
            if self.falling_back[i] > 0 {
                self.falling_back[i] -= 1;
                if self.falling_back[i] == 0 {
                    self.target[i] = None;
                    self.target_facing[i] = None;
                    self.drill[i] = false;
                }
            }
            // Halting, fighting or backing away ends a run-up.
            // So does facing about: it takes up no later order.
            if self.target[i].is_none() || self.engaged[i].is_some() || self.falling_back[i] > 0 {
                self.run_up[i] = 0;
                self.about_left[i] = 0;
            }
            if self.target[i].is_none() {
                self.held[i] = 0;
                self.clear[i] = 0;
                self.stuck[i] = Stuck::Free;
                // Staggered, so a whole army ordered at once doesn't all
                // look on the same ticks.
                self.set_apart(i, i as u8 % KEEP_EVERY);
                self.aside[i] = 0;
            }
            if self.engaged[i].is_none() && !self.braced[i] {
                self.squeeze(i, nav, terrain, units, pass);
            }
            let turn = self.turn[i];
            // A hero a player steers goes where it is pointed, in melee too
            // (see [`crate::steering`]): before the lock below, which would
            // hold it.
            if let Some(drive) = steering.drive_of(self, i, tick) {
                self.step_steered(i, drive, coasting, nav, terrain, combat, units);
                continue;
            }
            if self.engaged[i].is_some() {
                // Locked in melee: only turn toward the enemy (set by combat).
                if let Some(want) = self.target_facing[i] {
                    self.facing[i] = self.facing[i].turn_toward(want, turn / 2);
                }
                continue;
            }
            // Held fast by a trap: it may turn where it stands, and goes
            // on where it was going after. A cocoon sits as it is.
            if self.cocoon_left[i] > 0 {
                self.run_up[i] = 0;
                continue;
            }
            if self.trapped_left[i] > 0 {
                self.run_up[i] = 0;
                if let Some(want) = self.target_facing[i] {
                    self.facing[i] = self.facing[i].turn_toward(want, turn);
                }
                continue;
            }
            if let Some(target) = self.target[i] {
                // Facing about: it stands until every man has turned.
                if self.about_left[i] > 0 {
                    self.about_left[i] -= 1;
                    continue;
                }
                // The next waypoint on the way to the target; none while the
                // route is being searched for.
                let Some((mut point, mut last)) = nav.steer(i, target) else {
                    continue;
                };
                // A turn on the way counts as reached once the block is
                // near it and can see the next (stepping aside for friends
                // may never let it stand on the very point).
                let turns = pass.filter(|_| self.falling_back[i] == 0);
                // Through a passage it goes in and out straight, on its own
                // side when friends come the other way.
                // (Once it is out, its own side may be shut by a building
                // beside the mouth.)
                let lane = |nav: &Nav, point: FxVec2, last: bool| match turns {
                    Some(p) if !last => {
                        let own = p.in_lane(point);
                        if own == point || nav.walkable(self.tread(i), own) {
                            own
                        } else {
                            point
                        }
                    }
                    _ => point,
                };
                let wheel = (turns.filter(|_| !last)).map_or(Fx::ZERO, |p| p.wheel(point));
                point = lane(nav, point, last);
                let near = WAYPOINT_NEAR.max(wheel);
                let near = u64::from(near.raw().unsigned_abs()) + 1;
                if (point - self.position[i]).length_sq_raw() < near * near
                    && nav
                        .after_next(i)
                        .is_some_and(|p| !nav.blocks(self.tread(i), self.position[i], p))
                {
                    nav.reached(i);
                    let Some(next) = nav.steer(i, target) else {
                        continue;
                    };
                    (point, last) = (lane(nav, next.0, next.1), next.1);
                }
                // Straight on until its last rank is out too, so it doesn't
                // swing its tail over the edge or through who comes next.
                if let Some(ahead) = turns.and_then(Pass::straight_out)
                    && !nav.blocks(self.tread(i), self.position[i], self.position[i] + ahead)
                {
                    (point, last) = (self.position[i] + ahead, false);
                }
                let delta = point - self.position[i];
                let dist = delta.length();
                // A shield wall shuffles along at half its speed.
                let pace = match self.formation[i].pace_percent() {
                    100 => self.pace[i],
                    p => self.pace[i].min(Fx::from_raw((self.speed[i].raw() * p / 100).max(1))),
                };
                // On a march (see [`crate::powers`]), further.
                let pace = self.marched(i, pace);
                // Falling back, it backs away all the way, facing its foe.
                // A skirmisher stepping back marches all the way and faces
                // about only on the spot.
                let near = if self.backing[i] > 0 {
                    Fx::HALF
                } else {
                    SHUFFLE_DISTANCE
                };
                let shuffle = ((last && dist <= near) || self.falling_back[i] > 0)
                    && self.target_facing[i].is_some();
                let mut wheeling = false;
                let step = if shuffle {
                    let want = self.target_facing[i].unwrap();
                    // Told to face back the way it came: it faces about.
                    if i32::from(self.facing[i].delta_to(want)).abs() > ABOUT_FACE
                        && self.is_block(i)
                        && self.falling_back[i] == 0
                        && !self.morale_state[i].broken()
                    {
                        self.face_about(i);
                        continue;
                    }
                    self.facing[i] = self.facing[i].turn_toward(want, turn);
                    // Into place at the end of a march, or a lone body (a
                    // worker, a beast): at half pace.
                    let drilled = if self.drill[i] {
                        drilled_pace(pace, self.facing[i], delta, dist)
                    } else {
                        Fx::from_raw(pace.raw() / 2)
                    };
                    drilled.max(Fx::from_raw(1))
                } else {
                    let travel = Angle::of_vec(delta);
                    // Its way lies behind it: it faces about (in good order;
                    // a routing block just turns and runs).
                    if i32::from(self.facing[i].delta_to(travel)).abs() > ABOUT_FACE
                        && self.is_block(i)
                        && !self.morale_state[i].broken()
                    {
                        self.face_about(i);
                        continue;
                    }
                    self.facing[i] = self.facing[i].turn_toward(travel, turn);
                    // How far off it still faces after this tick's turn.
                    let off = i32::from(self.facing[i].delta_to(travel));
                    wheeling = off.abs() > WHEEL_FULL_PACE;
                    // In tight ground (a ford, a gate, a pass) it squares up
                    // first, so it narrows into a column across its way
                    // rather than going in broadside (see `squeeze`).
                    // (With a passage before it, it has: see `Pass::files`.)
                    if wheeling
                        && turns.is_none()
                        && !nav.open_around(self.tread(i), self.position[i], OPEN_GROUND)
                    {
                        continue;
                    }
                    let Some(slower) = wheeling_pace(pace, off) else {
                        continue;
                    };
                    // (Those behind it wait on its turn into a passage.)
                    if turns.is_some_and(|p| p.narrow() && p.hurries()) {
                        pace
                    } else {
                        slower
                    }
                };
                let dir = if dist.raw() > 0 {
                    FxVec2::new(delta.x / dist, delta.y / dist)
                } else {
                    FxVec2::ZERO
                };
                let stats = &units[self.unit[i] as usize];
                let size = stats.block_size_in(self.formation[i], self.files[i], self.models[i]);
                let step = combat.air().march(terrain.block_going(
                    step,
                    self.position[i],
                    dir,
                    stats.mass,
                    self.facing[i],
                    size,
                ));
                let ghost = self.stuck[i].through();
                let full = step;
                // (Those waiting by the way let one whose turn it is by.)
                let step = if ghost || turns.is_some_and(Pass::through) {
                    step
                } else {
                    crate::combat::pushing(step, self.crowd[i])
                };
                // A column still growing forward after narrowing steps on
                // further: half as far again at most (so it stays as slow as
                // whatever slows it), and as far as the crowd check allows.
                let step = if self.grow[i] > 0 && !shuffle {
                    let owed = Fx::from_raw(i32::from(self.grow[i]) * GROW_UNIT);
                    let more = owed
                        .min(step / 2)
                        .min(combat.max_step() - step)
                        .max(Fx::ZERO);
                    let used = (more.raw() + GROW_UNIT - 1) / GROW_UNIT;
                    self.grow[i] = (i32::from(self.grow[i]) - used).max(0) as u8;
                    step + more
                } else {
                    step
                };
                let unhurried = step.min(full);
                // Its turn over a bridge or through a gate: no further than
                // comes up behind the one before it.
                let step = match turns {
                    Some(p) if p.room <= Fx::ZERO => {
                        // Waiting on the bank, it makes room for those
                        // waiting beside it.
                        if p.waits_outside() {
                            let most = step / 2;
                            let (apart, _) =
                                combat.keep_apart(self, units, stances, i, dir, None, most, 0);
                            let run = p.run;
                            let clear = right_of(run) * p.clear().min(most);
                            let here = self.position[i];
                            let to = here + right_of(dir) * apart + clear;
                            if to != here
                                && let Some(to) = nav.slide(self.tread(i), here, to)
                            {
                                self.position[i] = to;
                            }
                        }
                        continue;
                    }
                    Some(p) if p.hurries() => {
                        (step * 3 / 2).min(combat.max_step()).max(step).min(p.room)
                    }
                    Some(p) => step.min(p.room),
                    None => step,
                };
                // Keeping its spacing from friends (docs/29): a step aside
                // from any it comes too near.
                let goal = last.then_some(point);
                // In cramped ground (a gateway, a street, and any ford,
                // wide as it may be: blocks wading side by side pile up
                // there) it queues instead (below), where a step aside
                // would only push it into the wall or the water; in a fight
                // it keeps to its foe, friends beside it or not.
                let tight = !nav.open_around(self.tread(i), self.position[i], OPEN_GROUND);
                let cramped = tight
                    && (terrain.wet(self.position[i])
                        || !nav.open_around(
                            self.tread(i),
                            self.position[i],
                            crate::combat::ELBOW_ROOM,
                        ));
                let aside = if let Some(p) = turns.filter(|p| p.near()) {
                    // (To the middle of its way over, nobody else's.)
                    if p.within() {
                        p.aside.clamp(-step / 2, step / 2)
                    } else {
                        Fx::ZERO
                    }
                } else if ghost || cramped || self.engaged[i].is_some() {
                    Fx::ZERO
                } else if self.apart(i) > 0 {
                    self.set_apart(i, self.apart(i) - 1);
                    Fx::from_raw(i32::from(self.aside[i])).clamp(-step, step)
                } else {
                    let (aside, wait) =
                        combat.keep_apart(self, units, stances, i, dir, goal, step, KEEP_EVERY - 1);
                    // (A fast rider's step on good ground can be over half
                    // a tile: it is remembered as that much.)
                    self.aside[i] = aside.raw().clamp(i16::MIN.into(), i16::MAX.into()) as i16;
                    self.set_apart(i, wait);
                    aside
                };
                debug_assert!(step <= combat.max_step(), "a step outruns the crowd check");
                let here = self.position[i];
                let advance = |s: Fx| {
                    let arriving = dist <= s;
                    (arriving, if arriving { point } else { here + dir * s })
                };
                let (mut arriving, mut next) = advance(step);
                // A friendly block holding its ground in the way, where the
                // ground leaves no room beside it (a ford, a pass): wait
                // behind it. In the open, blocks still pass through.
                // Marching, it looks at most every other tick (`clear`);
                // waiting, every RECHECK ticks, standing in between.
                if ghost {
                    // Marching through: friends neither hold nor queue it,
                    // but a fight is never walked into.
                    if tight
                        && combat
                            .friend_in_the_way(self, units, stances, i, next, dir)
                            .is_ok_and(|j| self.engaged[j].is_some())
                    {
                        continue;
                    }
                } else if self.clear[i] > 0 {
                    self.clear[i] -= 1;
                    if (1..PATIENCE).contains(&self.held[i]) {
                        continue;
                    }
                } else if tight {
                    let found = combat
                        .friend_in_the_way(self, units, stances, i, next, dir)
                        .and_then(|j| match (turns, filing.of(j)) {
                            // (Those going through with it take turns.)
                            (Some(a), Some(b)) if a.shares(b) && !a.gone() => Err(Fx::ZERO),
                            _ => Ok(j),
                        });
                    // Following a friend marching on ahead (its route goes
                    // where this one's does, room beside it or not) uses
                    // up no patience: the queue is moving.
                    let following = |j: usize| {
                        self.marching(j)
                            && !(1..PATIENCE).contains(&self.held[j])
                            && self.stepped(j)
                    };
                    match found {
                        Ok(j)
                            if following(j)
                                && (self.attack_target[i].is_some()
                                    || [here, next, self.position[j]]
                                        .into_iter()
                                        .any(|p| terrain.wet(p))) =>
                        {
                            // Waiting its turn: in or into a ford's wading queue
                            // (where a block pressing on would be pushed
                            // off into deep water), and in a column going
                            // in to attack, which comes on to the fight a
                            // block at a time.
                            self.held[i] = self.held[i].max(1);
                            self.clear[i] = RECHECK - 1;
                            continue;
                        }
                        Ok(j) if following(j) => {
                            // Marching on behind it: trailing at half pace
                            // this tick and full the next (when it doesn't
                            // look), so the column keeps moving instead of
                            // standing and starting, and falls back off its
                            // heels.
                            (arriving, next) = advance(step / 2);
                            self.clear[i] = 1;
                        }
                        Ok(j) if !combat.room_beside(self, units, nav, i, j, dir) => {
                            // Patience runs for the ticks until it looks
                            // again; once it has run out it looks every
                            // tick, standing only while it must.
                            self.held[i] = self.held[i].saturating_add(u16::from(RECHECK));
                            if self.held[i] < PATIENCE {
                                self.clear[i] = RECHECK - 1;
                            }
                            continue;
                        }
                        Ok(_) => self.clear[i] = 1,
                        Err(gap) => {
                            let ticks = gap.raw() / step.raw().max(1);
                            self.clear[i] = ticks.clamp(1, i32::from(CLEAR_TICKS)) as u8;
                        }
                    }
                }
                // Marching freely again. Once its patience ran out it stays
                // out until this order is done, so it can finish slipping
                // past whoever was in the way.
                if self.held[i] < PATIENCE {
                    self.held[i] = 0;
                }
                if arriving {
                    self.position[i] = point;
                    if last {
                        self.target[i] = None;
                        self.falling_back[i] = 0;
                        self.grow[i] = 0;
                    } else {
                        nav.reached(i);
                    }
                } else if let Some(next) = {
                    // The step aside goes with the step, as far as the
                    // ground lets it; where it can't, the step alone.
                    let aside = FxVec2::new(-dir.y, dir.x) * aside;
                    nav.slide(self.tread(i), here, next + aside).or_else(|| {
                        if aside == FxVec2::ZERO {
                            None
                        } else {
                            nav.slide(self.tread(i), here, next)
                        }
                    })
                } {
                    self.position[i] = next;
                    // Wading across a river, the current carries it down a
                    // little (it steers back onto its way each tick), unless
                    // that would take it onto blocked ground.
                    let drift = terrain.drift(next, dir, step);
                    if drift != FxVec2::ZERO && !nav.blocks(self.tread(i), next, next + drift) {
                        self.position[i] = next + drift;
                    }
                } else {
                    nav.lost(i);
                    continue;
                }
                let stepped = (self.position[i] - was).dot(dir).max(Fx::ZERO);
                self.set_keep(i, KEEP_STEPPED, stepped > Fx::ZERO);
                // (Hurrying out of the way of those behind is no charge.)
                let run = match turns {
                    Some(p) if p.hurries() => stepped.min(unhurried),
                    _ => stepped,
                };
                self.momentum[i] = ease_momentum(coasting, hundredths_per_second(run));
                if ghost {
                    self.stuck[i].step_through();
                } else if stepped * 4 < full
                    && (self.crowd[i] > Fx::ZERO || self.held[i] > 0 || aside != Fx::ZERO)
                {
                    // Kept back by friends (not just by the ground): once
                    // for UNSTICK_TICKS, it marches through them for as
                    // long.
                    self.stuck[i].kept_back();
                } else {
                    self.stuck[i] = Stuck::Free;
                }
                // A run-up is made on ground that bears a charge: wading or
                // slogging through mud starts it again.
                // Wheeling, its side leads: no run-up either.
                if wheeling || !terrain.bears_charge(self.position[i]) {
                    self.run_up[i] = 0;
                } else if self.falling_back[i] == 0 {
                    self.run_up[i] = (self.run_up[i] + 1).min(crate::combat::RUN_UP_TICKS);
                }
            } else if let Some(want) = self.target_facing[i] {
                self.facing[i] = self.facing[i].turn_toward(want, turn);
                if self.facing[i] == want {
                    self.target_facing[i] = None;
                    self.drill[i] = false;
                }
            }
        }
    }

    /// One tick of a hero a player steers (see [`crate::steering`]): it
    /// turns to the face it was given, and steps along its heading at its
    /// gait's pace through the same going, crowd, water and walls as a
    /// marching regiment, but with no route, no spacing from friends (it
    /// shoulders through them at half pace) and no lock: walking out of touch with the
    /// foe it fights is a break-out, and costs one (see
    /// [`Regiments::steered_break_out`]). `coasting` is the momentum it
    /// had at the start of the tick.
    #[allow(clippy::too_many_arguments)]
    fn step_steered(
        &mut self,
        i: usize,
        drive: Drive,
        coasting: u16,
        nav: &mut Nav,
        terrain: &Terrain,
        combat: &Combat,
        units: &[UnitStats],
    ) {
        // It marches to nothing and hunts nothing on its own.
        self.target[i] = None;
        self.target_facing[i] = None;
        self.attack_target[i] = None;
        self.home[i] = None;
        self.run_up[i] = 0;
        // A cocoon sits as it is; a trap or a stun holds it but for the turn.
        if self.cocoon_left[i] > 0 {
            return;
        }
        self.facing[i] = self.facing[i].turn_toward(drive.face, self.turn[i]);
        if self.trapped_left[i] > 0 || drive.held {
            return;
        }
        let stats = &units[self.unit[i] as usize];
        let here = self.position[i];
        let (heading, step) = if let Some(way) = drive.dodge {
            (way, crate::steering::dodge_step())
        } else if drive.percent > 0 {
            let dir = drive.heading.to_vec();
            let pace = self.marched(i, self.speed[i]);
            let size = stats.block_size_in(self.formation[i], self.files[i], self.models[i]);
            let step = percent_of(pace, drive.percent);
            let step = combat.air().march(terrain.block_going(
                step,
                here,
                dir,
                stats.mass,
                self.facing[i],
                size,
            ));
            (
                drive.heading,
                crate::combat::shouldering(step, self.crowd[i]),
            )
        } else {
            return;
        };
        debug_assert!(step <= combat.max_step(), "a step outruns the crowd check");
        let dir = heading.to_vec();
        let next = here + dir * step;
        // Out of a lock beyond what its foe lets go: a break-out, if it may.
        // A dodge that carries it out of touch pays the same: it is no
        // way to leave a lock for nothing.
        if let Some(j) = self.foe(i)
            && combat.parts_from(self, units, i, j, next)
        {
            if drive.locked {
                return;
            }
            self.steered_break_out(i);
        }
        let to = if drive.dodge.is_some() {
            // It cannot cross blocked ground (nor slide along it).
            (!nav.blocks(self.tread(i), here, next)).then_some(next)
        } else {
            nav.slide(self.tread(i), here, next)
        };
        if let Some(to) = to {
            self.position[i] = to;
            if drive.dodge.is_none() {
                // Wading, the current carries it down a little.
                let drift = terrain.drift(to, dir, step);
                if drift != FxVec2::ZERO && !nav.blocks(self.tread(i), to, to + drift) {
                    self.position[i] = to + drift;
                }
            }
        }
        let stepped = (self.position[i] - here).dot(dir).max(Fx::ZERO);
        self.set_keep(i, KEEP_STEPPED, stepped > Fx::ZERO);
        self.momentum[i] = ease_momentum(coasting, hundredths_per_second(stepped));
    }

    /// A steered hero walks out of its lock: as a hero cut its way out
    /// (see [`Regiments::break_out`]) each foe gets its parting blow and
    /// nobody can lock it for a while, from any side, but with no march
    /// to take over: its steer carries it on.
    pub(crate) fn steered_break_out(&mut self, i: usize) {
        if self.falling_back[i] > 0 {
            return;
        }
        let h = self.handle(i);
        for k in 0..self.alive.len() {
            if self.alive[k] && self.engaged[k] == Some(h) {
                self.strike[k] = Strike::Early;
            }
        }
        self.leave_fight(i);
        self.end_run(i);
        self.falling_back[i] = crate::combat::FALL_BACK_TICKS;
        self.breaking_out[i] = true;
    }
}
