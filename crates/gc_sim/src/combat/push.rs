//! Lines pushing and giving ground in a melee.

use gc_fixed::{Fx, FxVec2};

use crate::combat::block::{Block, Side, ground_ends};
use crate::combat::{Combat, GIVE_GROUND, OWNER_SLOTS, PUSHING, REACH};
use crate::morale::SHOCK_PINNED;
use crate::nav::Nav;
use crate::regiments::Regiments;
use crate::terrain::Terrain;
use crate::{Stances, UnitStats};

/// Locked lines that have drifted more than [`REACH`] apart close up again
/// at this many tiles a tick (a tile a second, slower than a walk).
const CLOSE_UP: Fx = Fx::from_ratio(1, 20);

/// How many regiments down a chain of fights a regiment looks for one
/// giving ground to follow (see [`Combat::follow`]).
const FOLLOW_HOPS: usize = 4;

/// Every owner slot, for searches that look at friends and enemies alike.
const ALL_SLOTS: u32 = (1 << OWNER_SLOTS) - 1;

impl Combat {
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
    /// [`super::LET_GO`]), unless a charge is ploughing either of them back (lines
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
}
