//! Regiments drawn off to fill their ranks.

use gc_sim::MoraleState;
use glam::Vec2;

use crate::conquest::Sense;
use crate::conquest::marshal::heart::last_stand;
use crate::conquest::marshal::{Goal, MEND_OUT_BELOW, Marshal, PRESSING};
use crate::conquest::spymaster::{Sighted, enemy_buildings};
use crate::orders::{Act, Want};
use crate::perception::{Seen, to_fx_vec, v2};

/// The groups of those sent back to refill, one for each reinforcement
/// point: spots this near each other, in tiles, are by the same one.
const REFILLING: u32 = 0x1000_0000;

const SAME_POINT: f32 = 24.0;

/// Buildings this near one it gave up on are left be with it.
const GIVEN_UP_REACH: f32 = 12.0;

/// A regiment at home below this share of its soldiers goes to reinforce.
const MEND_BELOW: f32 = 0.85;

impl Marshal {
    /// The regiments at home (not out) short of soldiers that go to stand
    /// by a reinforcement point until they are full again: from below
    /// [`MEND_BELOW`] of their strength, so one soldier short isn't worth
    /// the walk. A threat at home sends them out with the rest.
    pub(super) fn pick_mending(&mut self, s: &Sense, army: &[&Seen]) {
        let was = core::mem::take(&mut self.mending);
        // With nowhere to refill, or no time to (see `last_stand`), they
        // stay with the army.
        if last_stand(s).is_some() {
            return;
        }
        if (self.rally).is_none_or(|at| s.world.reinforce_spot(s.party, to_fx_vec(at)).is_none()) {
            return;
        }
        // A badly cut-up regiment out on an attack, out of the fight and
        // steady (rallied, say), leaves it to refill: it would only be lost.
        // Its men no longer count for the attack, gone or set out with.
        if !matches!(self.goal, Goal::Defend(_) | Goal::Withdraw(_)) {
            for r in army {
                let spent = r.strength() < MEND_OUT_BELOW
                    && !r.engaged
                    && r.morale == MoraleState::Steady
                    && self.out.contains(&r.handle)
                    && s.world.can_reinforce(r.handle)
                    && s.world.refill_spot(r.handle).is_some();
                if spent {
                    self.out.retain(|h| *h != r.handle);
                    self.set_out_with = self.set_out_with.saturating_sub(u32::from(r.full));
                }
            }
        }
        self.mending.extend(
            army.iter()
                .filter(|r| !self.out.contains(&r.handle) && !self.guard.contains(&r.handle))
                .filter(|r| was.contains(&r.handle) || r.strength() < MEND_BELOW)
                // (Not out of a hole in the wall it holds.)
                .filter(|r| !self.wallwatch.holds(r.handle))
                // Somewhere this one can refill: the undead only by a
                // finished Reliquary.
                .filter(|r| s.world.can_reinforce(r.handle))
                .filter(|r| s.world.refill_spot(r.handle).is_some())
                .map(|r| r.handle),
        );
    }

    /// Each regiment refilling that isn't in reach of a reinforcement
    /// point yet marches to the nearest one. Those bound for the same one go
    /// on one order, as a player boxes the cut-up ones and sends them back
    /// together, and it doesn't wait on the attention routine orders leave
    /// in hand. (An order apiece, and routine, they never got one while a
    /// battle went on: twenty beaten regiments stood where they had stopped
    /// running for the rest of a Siege, holding a third of its supply.)
    pub(super) fn send_to_reinforce(&mut self, s: &Sense, army: &[&Seen]) {
        let mut points: Vec<Vec2> = Vec::new();
        for r in army.iter().filter(|r| self.mending.contains(&r.handle)) {
            // The undead refill by a Reliquary (see `gc_sim::tithe`).
            if s.world.refills_here(r.handle) {
                continue;
            }
            let Some(spot) = s.world.refill_spot(r.handle) else {
                continue;
            };
            let to = s.terrain.clamp(v2(spot), 2.0);
            let point =
                (points.iter().position(|p| p.distance(to) <= SAME_POINT)).unwrap_or_else(|| {
                    points.push(to);
                    points.len() - 1
                });
            self.wants.push(Want {
                regiment: r.handle,
                act: Act::Move {
                    to,
                    facing: None,
                    pace: s.view.pace(r),
                    hunt: false,
                },
                priority: PRESSING,
                group: REFILLING + point as u32,
            });
        }
    }

    /// The enemy buildings it has seen standing, but those it gave up on
    /// for now (see [`super::STUCK_TICKS`]).
    pub(super) fn open_buildings(&self, s: &Sense) -> Vec<Sighted> {
        let mut all = enemy_buildings(s);
        all.retain(|b| {
            !(self.given_up.iter())
                .any(|&(at, until)| s.now < until && at.distance(b.at) <= GIVEN_UP_REACH)
        });
        all
    }
}
