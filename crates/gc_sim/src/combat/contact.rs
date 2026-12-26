//! Who fights whom: regiments touching, locking in melee, charging, chasing
//! and skirmishing, before anyone moves.

use gc_fixed::{Angle, Fx, FxVec2};

use crate::brigades::Brigades;
use crate::combat::block::{Side, parted};
use crate::combat::round::{Round, open_side};
use crate::combat::{
    CHARGE_TICKS, CROWDING, Combat, LET_GO, REACH, RUN_UP_TICKS, SKIRMISH_GAP, SKIRMISH_STEP,
    STRIKE_INTERVAL, impact_percent, run_weight,
};
use crate::conquest::Conquest;
use crate::nav::Nav;
use crate::regiments::{RegimentHandle, Regiments, Strike};
use crate::steering::Steering;
use crate::terrain::Terrain;
use crate::vision::Vision;
use crate::{Stances, TICKS_PER_SECOND, UnitStats, tricks};

/// A regiment closing on its target this near (beyond both blocks' sizes)
/// looks for a freer side of it, if friends already fight on its own.
const APPROACH: Fx = Fx::from_int(6);

/// Going round gives up after this long and takes whatever fight it finds.
const ROUNDING_TICKS: u8 = 8 * TICKS_PER_SECOND as u8;

/// A braced regiment stops a charge that comes at its points within this
/// angle of head-on (45 degrees); one that comes in more slantwise glances
/// off them into the ranks, as onto any other front.
const BRACED_ARC: u16 = 0x2000;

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

const SKIRMISH_EVERY: u32 = 5;

const SKIRMISH_TICKS: u8 = 5 * TICKS_PER_SECOND as u8;

/// Turns tried, either way, off straight back from the foe when that way
/// is blocked: about 30 and 60 degrees.
const SKIRMISH_TURNS: [u16; 2] = [0x1555, 0x2AAA];

impl Combat {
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
}
