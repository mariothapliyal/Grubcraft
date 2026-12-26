//! Regiments taking an order: march, attack, fall back, hold, run, and what
//! an order lifts when another comes.

use gc_fixed::{Angle, Fx, FxVec2};

use crate::orders::{NO_PLAN, Plan, Queue, Step, Wait};
use crate::regiments::{Order, RegimentHandle, Regiments, SHUFFLE_DISTANCE, Stride, Strike};
use crate::{Formation, TICKS_PER_SECOND, UnitStats};

impl Regiments {
    /// Change regiment `i`'s formation. Routing regiments don't listen, and
    /// only shielded ones can form a shield wall.
    pub(crate) fn set_formation(
        &mut self,
        h: RegimentHandle,
        formation: Formation,
        units: &[UnitStats],
    ) -> bool {
        let Some(i) = self.resolve(h) else {
            return false;
        };
        // Ranks re-form out of the fight: locked in melee, or running, a
        // regiment can't change them.
        if self.morale_state[i].broken()
            || self.engaged[i].is_some()
            || !units[self.unit[i] as usize].can_form(formation)
        {
            return false;
        }
        let was = core::mem::replace(&mut self.formation[i], formation);
        // A column or a wedge has a frontage of its own; leaving one, the
        // regiment forms up as wide as when raised.
        if was != formation && formation.own_frontage() {
            // Out of the other shape with a frontage of its own (a column
            // into a wedge, say), the width to widen out to is the one
            // that shape kept, not its own narrowed frontage.
            let asked = if was.own_frontage() {
                self.kept_or(i, self.frontage[i])
            } else {
                self.frontage[i]
            };
            self.set_frontage(i, asked);
        } else if was != formation && was.own_frontage() {
            self.leave_own(i, units[self.unit[i] as usize].files);
        }
        true
    }

    /// Slot `i` drops into Line without an order (routing, retuned):
    /// out of a column or a wedge it takes back the frontage it kept, or
    /// the one it was raised with, `files`.
    pub(crate) fn break_formation(&mut self, i: usize, files: u16) {
        let was = core::mem::replace(&mut self.formation[i], Formation::Line);
        if was.own_frontage() {
            self.leave_own(i, files);
        }
    }

    /// Give a move order. Routing regiments don't listen.
    pub(crate) fn order(&mut self, h: RegimentHandle, order: Order) -> bool {
        let Some(i) = self.resolve(h) else {
            return false;
        };
        if self.morale_state[i].broken() {
            return false;
        }
        // A block standing a few tiles from where it is sent, with no
        // facing given, steps there as drilled men do: facing the way it
        // faces, sidestepping or backing, not turning round to walk and
        // turning back (see `SHUFFLE_DISTANCE`).
        // (A lone body, a worker or a beast, just turns and walks.)
        // (Standing, or already that near where it was sent: the same
        // short order given again is still one.)
        let near = |p: FxVec2| {
            (p - self.position[i]).length_sq_raw() <= (SHUFFLE_DISTANCE.raw() as u64).pow(2)
        };
        let short = self.is_block(i)
            && self.target[i].is_none_or(near)
            && self.attack_target[i].is_none()
            && near(order.target);
        self.set_wait(i, None);
        self.target[i] = Some(order.target);
        self.target_facing[i] = order.facing.or(short.then_some(self.facing[i]));
        self.drill[i] = short;
        self.set_seeks_place(i, false);
        self.home[i] = None;
        self.way_wait[i] = 0;
        self.attack_target[i] = None;
        self.braced[i] = false;
        self.hold[i] = false;
        self.backing[i] = 0;
        self.falling_back[i] = 0;
        self.held[i] = 0;
        self.clear[i] = 0;
        // Growth owed on the last march (see `squeeze`) is not this one's.
        self.grow[i] = 0;
        if order.files != 0 {
            // Up on a wall it stands in Line for the wall's sake, and
            // takes back the shape it had when it comes down (see
            // `Conquest::come_down`): the width drawn for it is kept for
            // then, or it would be lost.
            if self.on_wall[i] {
                self.width_kept[i] = order.files;
            }
            self.set_frontage(i, order.files);
        }
        self.pace[i] = self.pace_for(i, order.pace);
        self.step_with[i] = 0;
        true
    }

    /// The pace slot `i` marches at, in tiles a tick, on an order to
    /// march at `pace` tiles a second (its own when zero or more than
    /// it can do).
    pub(crate) fn pace_for(&self, i: usize, pace: Fx) -> Fx {
        let pace = Fx::from_raw(pace.raw() / TICKS_PER_SECOND as i32);
        if pace.raw() <= 0 {
            self.speed[i]
        } else {
            pace.min(self.speed[i])
        }
    }

    /// Slot `i` has nothing to carry out: no march, no enemy to attack.
    pub(crate) fn idle(&self, i: usize) -> bool {
        self.target[i].is_none() && self.attack_target[i].is_none()
    }

    /// Regiment `h` forgets its queued orders and any attack-move: a
    /// player's order given without Shift has taken their place (`hunt`:
    /// the attack-move it now is).
    pub(crate) fn fresh(&mut self, h: RegimentHandle, hunt: Option<Step>) {
        if let Some(i) = self.resolve(h) {
            self.set_plan(i, Plan { hunt, ..Plan::NONE });
        }
    }

    /// Slot `i` is on the attack-move `hunt` from now, or on none (and
    /// marches plainly if no plan is free to keep it in).
    pub(crate) fn on_hunt(&mut self, i: usize, hunt: Option<Step>) {
        let plan = Plan {
            hunt,
            diverted: false,
            ..self.plan(i)
        };
        self.set_plan(i, plan);
    }

    /// Slot `i` waits for a way to where `wait` was taking it, or for
    /// nothing. (With no plan free to keep it in, it gives up the march.)
    pub(crate) fn set_wait(&mut self, i: usize, wait: Option<Wait>) {
        let plan = self.plan(i);
        if plan.waits != wait {
            self.set_plan(
                i,
                Plan {
                    waits: wait,
                    ..plan
                },
            );
        }
    }

    /// Slot `i` waits no more, and drops the orders queued behind its wait:
    /// it stands where it is.
    pub(crate) fn give_up_wait(&mut self, i: usize) {
        if self.plan(i).waits.is_some() {
            self.set_plan(i, Plan::NONE);
        }
    }

    /// What slot `i`, in the water, is to do once it is ashore: take up the
    /// march it is on again.
    pub(crate) fn wait_ashore(&self, i: usize) -> Option<Wait> {
        // (One waiting already may only be on its way back to its place.)
        let waits = self.plan(i).waits.map(|w| w.march);
        let march = waits.or_else(|| self.march(i))?;
        Some(Wait { march, open: true })
    }

    /// The march slot `i` is on, to take up again: none for one on no
    /// order of its player's, or after an enemy.
    pub(crate) fn march(&self, i: usize) -> Option<Step> {
        let target = self.target[i].filter(|_| self.seeks_place(i))?;
        if self.attack_target[i].is_some() {
            return None;
        }
        let plan = self.plan(i);
        let (pace, hunt, brigade) = match plan.hunt {
            Some(Step::Move { pace, brigade, .. }) if !plan.diverted => (pace, true, brigade),
            _ if self.pace[i] < self.speed[i] => (self.pace[i] * TICKS_PER_SECOND as i32, false, 0),
            _ => (Fx::ZERO, false, 0),
        };
        Some(Step::Move {
            target,
            facing: self.target_facing[i],
            files: 0,
            pace,
            hunt,
            brigade,
        })
    }

    /// Whether slot `i` has anything queued or is on an attack-move.
    pub(crate) fn planned(&self, i: usize) -> bool {
        self.plan[i] != NO_PLAN
    }

    /// Regiment `h`'s queued orders, first first.
    pub fn queued(&self, h: RegimentHandle) -> Option<Queue> {
        self.resolve(h).map(|i| self.plan(i).queue)
    }

    /// Put a regiment straight down at `position` (deployment): no march,
    /// no order left over. `files` 0 keeps its frontage. Returns its slot.
    pub(crate) fn place(
        &mut self,
        h: RegimentHandle,
        position: FxVec2,
        facing: Angle,
        files: u16,
    ) -> Option<usize> {
        let i = self.resolve(h)?;
        self.jump_to(i, position);
        self.facing[i] = facing;
        if files != 0 {
            self.set_frontage(i, files);
        }
        self.halt(i);
        Some(i)
    }

    /// Slot `i` forms up `files` soldiers wide (it narrows again at once
    /// if the ground is too tight for that).
    pub(crate) fn set_frontage(&mut self, i: usize, files: u16) {
        if self.formation[i].own_frontage() {
            self.width_kept[i] = files;
        }
        let files = self.formation[i].files(files, self.models[i]);
        self.files[i] = files;
        self.frontage[i] = files;
        self.reform[i] = 0;
    }

    /// Slot `i` drops its orders: no move, no facing to turn to, no enemy.
    pub(crate) fn halt(&mut self, i: usize) {
        self.set_wait(i, None);
        self.target[i] = None;
        self.set_seeks_place(i, false);
        self.target_facing[i] = None;
        self.drill[i] = false;
        self.attack_target[i] = None;
    }

    /// Slot `i` is out of its fight: no foe, and who was winning forgotten.
    pub(crate) fn leave_fight(&mut self, i: usize) {
        self.engaged[i] = None;
        self.pressing[i] = 0;
        self.pressed[i] = 0;
        self.giving[i] = 0;
        self.ploughed[i] = 0;
        self.ploughed_by[i] = None;
        self.run_in[i] = 0;
    }

    /// Order a regiment to attack an enemy regiment: melee regiments close
    /// in and fight, ranged ones move into range and shoot.
    pub(crate) fn attack(&mut self, h: RegimentHandle, target: RegimentHandle) -> bool {
        let (Some(i), Some(t)) = (self.resolve(h), self.resolve(target)) else {
            return false;
        };
        if self.owner[i] == self.owner[t] || self.morale_state[i].broken() {
            return false;
        }
        if self.attack_target[i] != Some(target) && self.round[i].is_some() {
            // Going round only the foe it was going round (see
            // `combat::Round`): an order repeated keeps it on its way. Not
            // going round, its crowded turns are those of the fight it is
            // locked in, whatever it is ordered onto (`Combat::before_move`
            // resets them when that fight is over).
            self.end_round(i);
        }
        self.set_wait(i, None);
        self.take_on(i, target);
        self.target_facing[i] = None;
        self.drill[i] = false;
        self.braced[i] = false;
        self.hold[i] = false;
        self.backing[i] = 0;
        self.falling_back[i] = 0;
        self.held[i] = 0;
        self.clear[i] = 0;
        self.pace[i] = self.speed[i];
        self.step_with[i] = 0;
        true
    }

    /// Order a regiment to pull out of its fight in good order: it backs
    /// away to `to` facing the way it faces now, at half pace, and the
    /// enemies it was fighting each get one parting blow (they strike at
    /// once) but don't follow it. While it falls back nobody in front of it
    /// can lock it in melee; an enemy reaching its flank or rear catches it
    /// (see [`crate::combat::Combat::before_move`]). Routing regiments don't
    /// listen, and one already falling back carries on as it was.
    pub(crate) fn fall_back(&mut self, h: RegimentHandle, to: FxVec2) -> bool {
        let Some(i) = self.resolve(h) else {
            return false;
        };
        if self.morale_state[i].broken() || self.falling_back[i] > 0 {
            return false;
        }
        for k in 0..self.alive.len() {
            if self.alive[k] && self.engaged[k] == Some(h) {
                self.strike[k] = Strike::Early;
            }
        }
        self.leave_fight(i);
        self.target[i] = Some(to);
        self.set_seeks_place(i, false);
        self.target_facing[i] = Some(self.facing[i]);
        // Backing away is at half pace (see `step_movement`), not the
        // drilled pace of a short move it may have been on: a drilled
        // step sideways or off straight back would go faster.
        self.drill[i] = false;
        self.attack_target[i] = None;
        self.braced[i] = false;
        self.hold[i] = false;
        self.backing[i] = 0;
        self.end_run(i);
        self.falling_back[i] = crate::combat::FALL_BACK_TICKS;
        self.held[i] = 0;
        self.clear[i] = 0;
        // Backing steps are half steps (see `step_movement`).
        self.pace[i] = self.speed[i];
        self.step_with[i] = 0;
        true
    }

    /// A hero cuts its way out of its fight towards `to` (see
    /// [`crate::heroes`]): as [`Regiments::fall_back`], each foe gets its
    /// parting blow and nobody can lock it in melee for a while, from any
    /// side, but it turns and goes at its full pace. `false` for one that
    /// isn't fighting, or is routing or already pulling out.
    ///
    /// Called after the move order is given, it keeps the way and pace that
    /// order set (a settled point, a brigade's slot); only the hold of the
    /// fight is undone. A second move while breaking out breaks out again.
    pub(crate) fn break_out(&mut self, h: RegimentHandle) -> bool {
        let Some(i) = self.resolve(h) else {
            return false;
        };
        let (target, pace) = (self.target[i], self.pace[i]);
        let Some(to) = target else {
            return false;
        };
        let again = self.breaking_out[i];
        if (self.engaged[i].is_none() && !again) || !self.fall_back(h, to) {
            return false;
        }
        (self.target[i], self.pace[i]) = (target, pace);
        self.target_facing[i] = None;
        self.breaking_out[i] = true;
        true
    }

    /// Whether slot `i` is a hero cutting its way out (see
    /// [`Regiments::break_out`]).
    pub(crate) fn breaking_out(&self, i: usize) -> bool {
        self.breaking_out[i] && self.falling_back[i] > 0
    }

    /// Slot `i`'s break-out is over: it marches on to where it was sent as
    /// any march does, and can be caught in melee again.
    pub(crate) fn end_break_out(&mut self, i: usize) {
        if self.breaking_out[i] && self.falling_back[i] > 0 {
            self.falling_back[i] = 0;
        }
        self.breaking_out[i] = false;
    }

    /// Set (or lift) a regiment's spears against a charge: it halts where
    /// it stands, and a charge into its front loses its bonus and runs
    /// onto the points instead (see [`crate::combat::Combat::before_move`]).
    /// Only regiments with long weapons ([`UnitStats::reach`]) can brace,
    /// and not while locked in melee, falling back or routing. Any move or
    /// attack order lifts it.
    pub(crate) fn brace(&mut self, h: RegimentHandle, on: bool, units: &[UnitStats]) -> bool {
        let Some(i) = self.resolve(h) else {
            return false;
        };
        if !on {
            return core::mem::take(&mut self.braced[i]);
        }
        if self.morale_state[i].broken()
            || self.engaged[i].is_some()
            || self.falling_back[i] > 0
            || !units[self.unit[i] as usize].reach
        {
            return false;
        }
        self.braced[i] = true;
        self.give_up_wait(i);
        self.target[i] = None;
        self.target_facing[i] = None;
        self.drill[i] = false;
        self.attack_target[i] = None;
        self.held[i] = 0;
        true
    }

    /// Set regiment `h` to stand fast, or stop (`on` false): it halts
    /// where it stands, fights only what reaches it (turning to face it),
    /// never presses after a foe or steps aside for friends, and a foe that
    /// outfights it drives it back at [`super::HOLD_DRIVEN_PERCENT`] of the pace
    /// (see [`Regiments::driven_pace`]). Routing regiments don't listen.
    /// Any move, attack, fall back or run lifts it. Returns whether that
    /// changed anything.
    pub(crate) fn hold(&mut self, h: RegimentHandle, on: bool) -> bool {
        let Some(i) = self.resolve(h) else {
            return false;
        };
        if !on {
            return core::mem::take(&mut self.hold[i]);
        }
        if self.morale_state[i].broken() || self.falling_back[i] > 0 {
            return false;
        }
        self.hold[i] = true;
        self.target[i] = None;
        self.target_facing[i] = None;
        self.drill[i] = false;
        self.attack_target[i] = None;
        self.backing[i] = 0;
        self.held[i] = 0;
        self.end_run(i);
        true
    }

    /// Set regiment `h` to keep away from melee, or stop (`on` false); see
    /// [`crate::combat::Combat::skirmish`]. Only regiments that shoot.
    /// Returns whether that changed anything.
    pub(crate) fn set_skirmish(
        &mut self,
        h: RegimentHandle,
        on: bool,
        units: &[UnitStats],
    ) -> bool {
        let Some(i) = self.resolve(h) else {
            return false;
        };
        if on && !units[self.unit[i] as usize].can_skirmish() {
            return false;
        }
        if !on {
            self.backing[i] = 0;
        }
        core::mem::replace(&mut self.skirmish[i], on) != on
    }

    /// Regiment `h` runs where it is going (see [`super::RUN_PERCENT`]), for up
    /// to [`super::RUN_TICKS`]. Refused with nowhere to go, in a fight, falling
    /// back, routing, winded, running already, in a shield wall (which
    /// can't run) or in a column (already at its quick march).
    pub(crate) fn run(&mut self, h: RegimentHandle) -> bool {
        let Some(i) = self.resolve(h) else {
            return false;
        };
        if self.idle(i)
            || self.engaged[i].is_some()
            || self.falling_back[i] > 0
            || self.morale_state[i].broken()
            || self.stride[i] != Stride::Fresh
            || matches!(self.formation[i], Formation::ShieldWall | Formation::Column)
        {
            return false;
        }
        self.stride[i].start();
        self.hold[i] = false;
        true
    }

    /// Slot `i`'s run ends, if it is running: it is winded from now.
    pub(crate) fn end_run(&mut self, i: usize) {
        self.stride[i].end();
    }

    /// A tick of every run, winding and skirmisher's step back goes by: a
    /// run ends once the regiment arrives, meets a foe, is routing or runs
    /// out of breath; a step back once it arrives.
    pub(crate) fn wear_orders(&mut self) {
        for i in 0..self.alive.len() {
            if !self.alive[i] {
                continue;
            }
            let mut stride = self.stride[i];
            stride.wear(|| {
                self.idle(i) || self.engaged[i].is_some() || self.morale_state[i].broken()
            });
            self.stride[i] = stride;
            if self.backing[i] > 0 {
                self.backing[i] -= 1;
                if self.target[i].is_none() || self.engaged[i].is_some() {
                    self.backing[i] = 0;
                } else if self.backing[i] == 0 {
                    // Out of time short of the spot: it stops there, free
                    // to step back again.
                    self.target[i] = None;
                    self.target_facing[i] = None;
                    self.drill[i] = false;
                }
            }
        }
    }
}
