//! Regiments carrying out their orders: marching, attack-moves that turn on
//! the foes they meet, and the steps queued behind them (see [`crate::orders`]).

use gc_fixed::{Fx, FxVec2};

use crate::combat::Combat;
use crate::nav::Nav;
use crate::{Order, RegimentHandle, Regiments, UnitStats, World, brigades, combat, nav, orders};

/// Slot `i` was just sent somewhere: if its block would hang over the
/// water there, it stands back from the edge instead (see [`Nav::settle`]),
/// and if a friend is going to that very spot already, it takes a place
/// beside it (see [`Combat::own_place`]), which it looks at again as it
/// arrives.
pub(super) fn stand_back(
    regs: &mut Regiments,
    units: &[UnitStats],
    nav: &Nav,
    combat: &Combat,
    i: usize,
) {
    if let Some(target) = regs.target[i] {
        let berth = regs.berth(units, i);
        let target = nav.settle(regs.tread(i), target, berth);
        regs.spot[i] = target;
        regs.target[i] = Some(combat.own_place(regs, units, nav, i, target, false));
        regs.set_seeks_place(i, true);
    }
}

impl World {
    /// Whether slot `i` waits at the water's edge to finish its march: its
    /// queued orders wait too. (One a wall or a cliff stopped goes on to
    /// the next.) It is the water that stops it if any lies shut between.
    pub(super) fn held_by_water(&self, i: usize) -> bool {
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
    pub(super) fn march(&mut self, h: RegimentHandle, step: orders::Step) -> bool {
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
    pub(super) fn charge_at(&mut self, h: RegimentHandle, target: RegimentHandle) -> bool {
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
    pub(super) fn start_step(&mut self, i: usize, step: orders::Step) -> bool {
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
    pub(super) fn advance_orders(&mut self) {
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
    pub(super) fn fall_back_point(&self, i: usize) -> FxVec2 {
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
}
