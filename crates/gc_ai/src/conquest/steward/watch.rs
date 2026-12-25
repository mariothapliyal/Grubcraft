//! Its towers and gates in an attack (docs/18-ai.md, "Steward").
//!
//! - **Towers.** Left alone an arrow tower shoots the nearest enemy, siege
//!   engines first (`gc_sim::towers`). Once a second it points those that
//!   can reach the same target at it: an engine, a party climbing the wall
//!   or a hero first, then the regiment with least left. Bolt and blast
//!   towers pick better by themselves: what each hits hardest.
//! - **Gates.** With enemies at a gate its army can't see off, and none of
//!   its side's out beyond it, it locks it, so that no beaten regiment
//!   holds it open for them; it lets the gate open by itself again once
//!   they have gone, it is strong enough to go out to them, or one of its
//!   side's comes home.
//!
//! What its player set themselves, before the computer took their side for
//! them, it leaves alone.

use gc_sim::gates::GateMode;
use gc_sim::structures::TowerShot;
use gc_sim::{Command, PlayerCommand, PlayerId, RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::super::Sense;
use super::super::spymaster::{self, fights};
use super::{Clicks, Look, Steward};
use crate::perception::{Seen, fx};

/// How near a gate an enemy fighter locks it, and how far off the last of
/// them must be to let it open again, in tiles.
const AT_GATE: f32 = 16.0;
const GONE: f32 = 28.0;
/// How far from a gate a regiment of its own side still counts as coming
/// home by it, and one of its own as inside and able to go out by it, in
/// tiles.
const COMING_HOME: f32 = 70.0;
/// It goes out to enemies at a locked gate at this many times their
/// supply; it locks one at less than their own.
const GO_OUT: f32 = 1.25;
/// Between looks.
const WATCH_TICKS: u32 = TICKS_PER_SECOND;
/// How much more another target must be worth for a tower to leave the one
/// it has: a volley shared between two fells neither.
const CLEARLY: f32 = 1.0;

impl Steward {
    /// Point its towers and set its gates.
    pub(super) fn watch(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        if !s.plan.keeps_watch || s.now < self.next_watch {
            return;
        }
        self.next_watch = s.now + WATCH_TICKS;
        let foes: Vec<&Seen> = (s.view.regiments.iter())
            .filter(|r| s.view.rival(s.party, r.owner) && !r.broken())
            .collect();
        self.point_towers(s, clicks, look, &foes);
        self.set_gates(s, clicks, look, &foes);
    }

    /// Point each of its arrow towers with something better to shoot at it:
    /// the target that most of them reach among those worth most.
    fn point_towers(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look, foes: &[&Seen]) {
        let Some(st) = s.world.structures() else {
            return;
        };
        self.aimed.retain(|a| s.world.regiments.get(a.1).is_some());
        // (One with a target its player gave it is theirs to point.)
        let towers: Vec<Aim> = (look.mine.iter())
            .filter(|m| m.finished())
            .filter_map(|m| {
                let attack = (m.stats.attack).filter(|a| a.shot == TowerShot::Arrows)?;
                let on = st.focus_of(m.view.handle);
                let ours = |t| self.aimed.contains(&(m.view.handle, t));
                on.is_none_or(ours).then(|| Aim {
                    tower: m.view.handle,
                    at: m.at(),
                    range: fx(s.view.air.sight(attack.range)),
                    on,
                })
            })
            .collect();
        if towers.is_empty() {
            return;
        }
        let worth = |f: &Seen| {
            let engine = spymaster::unit_of(s, f).is_some_and(|u| u.engine.is_some());
            let climbing = s.world.regiments.get(f.handle).is_some_and(|r| r.climber);
            let hero = s.world.hero_of(f.handle).is_some();
            // What it is, then how little of it is left.
            f32::from(u8::from(engine) * 4 + u8::from(climbing) * 3 + u8::from(hero) * 2)
                + (1.0 - f.health)
        };
        // The best target first. (One only heard in the dark can't be shot.)
        let mut targets: Vec<Target> = (foes.iter())
            .filter(|f| s.world.sees(s.party, f.handle))
            .map(|f| Target {
                who: f.handle,
                pos: f.pos,
                worth: worth(f) + 0.25 * towers.iter().filter(|t| t.reaches(f.pos)).count() as f32,
            })
            .collect();
        targets.sort_by(|a, b| (b.worth.total_cmp(&a.worth)).then(a.who.index.cmp(&b.who.index)));
        let mut given: Option<RegimentHandle> = None;
        for t in towers {
            let Some(target) = t.next(&targets) else {
                continue;
            };
            let order = Command::FocusTower {
                structure: t.tower,
                target: Some(target),
            };
            // Those given the same target go in one click.
            if given == Some(target) {
                clicks.push(s.now, order);
            } else if clicks.give(s.now, order) {
                given = Some(target);
            } else {
                return;
            }
            if !self.aimed.contains(&(t.tower, target)) {
                self.aimed.push((t.tower, target));
            }
        }
    }

    /// Lock the gates enemies stand at with none of its side's to come home
    /// by them, and let those open by themselves again.
    pub(super) fn set_gates(
        &mut self,
        s: &Sense,
        clicks: &mut Clicks,
        look: &Look,
        foes: &[&Seen],
    ) {
        let Some(home) = self.home else { return };
        let foes: Vec<&Seen> = (foes.iter().copied()).filter(|f| fights(s, f)).collect();
        for m in look.mine.iter().filter(|m| m.finished()) {
            let (Some(mode), gate) = (m.view.gate, m.view.handle) else {
                continue;
            };
            // One it left unlocked and finds Locked shut behind men falling
            // back from its wall (see [`Command::LeaveWall`]): its to open.
            if mode != GateMode::Locked {
                if !self.unlocked.contains(&gate) {
                    self.unlocked.push(gate);
                }
            } else if let Some(k) = self.unlocked.iter().position(|&g| g == gate) {
                self.unlocked.swap_remove(k);
                if !self.locked.contains(&gate) {
                    self.locked.push(gate);
                }
            }
            let at = m.at();
            let near = |reach: f32| foes.iter().any(|f| f.pos.distance(at) <= reach);
            let want = match mode {
                GateMode::Auto if near(AT_GATE) => GateMode::Locked,
                GateMode::Locked if self.locked.contains(&gate) => GateMode::Auto,
                _ => continue,
            };
            // Beyond the gate, seen from home.
            let out = |p: Vec2| (p - at).dot(at - home) > 0.0;
            let about = |r: &&Seen| !r.broken() && r.pos.distance(at) <= COMING_HOME;
            let coming = (s.view.regiments.iter())
                .filter(|r| !s.view.hostile(s.party, r.owner))
                .filter(about)
                .any(|r| out(r.pos));
            let ours = (look.army.iter().copied())
                .filter(about)
                .filter(|r| !out(r.pos));
            let theirs = (foes.iter().copied()).filter(|f| f.pos.distance(at) <= GONE);
            let (ours, theirs) = (s.kit.supply_of(ours), s.kit.supply_of(theirs));
            let change = match want {
                GateMode::Locked => !coming && ours < theirs,
                _ => coming || !near(GONE) || ours >= GO_OUT * theirs,
            };
            if !change {
                continue;
            }
            let order = Command::SetGate {
                structure: gate,
                mode: want,
            };
            if !clicks.give(s.now, order) {
                return;
            }
            if want == GateMode::Locked && !self.locked.contains(&gate) {
                self.locked.push(gate);
            }
        }
    }

    /// The gates it locked open by themselves again: `party`'s player is
    /// back and knows nothing of them.
    pub(in crate::conquest) fn unlock(&self, party: PlayerId, out: &mut Vec<PlayerCommand>) {
        out.extend(self.locked.iter().map(|&structure| PlayerCommand {
            player: party,
            command: Command::SetGate {
                structure,
                mode: GateMode::Auto,
            },
        }));
    }
}

/// An enemy a tower could be pointed at.
#[derive(Clone, Copy, Debug)]
struct Target {
    who: RegimentHandle,
    pos: Vec2,
    worth: f32,
}

/// A tower to point, and what it is pointed at.
#[derive(Clone, Copy, Debug)]
struct Aim {
    tower: gc_sim::structures::StructureHandle,
    at: Vec2,
    range: f32,
    on: Option<RegimentHandle>,
}

impl Aim {
    fn reaches(&self, p: Vec2) -> bool {
        self.at.distance(p) <= self.range
    }

    /// Which of `targets` (the best first) to point it at now, unless it
    /// keeps the one it has.
    fn next(&self, targets: &[Target]) -> Option<RegimentHandle> {
        let mut reached = targets.iter().filter(|t| self.reaches(t.pos));
        let best = reached.clone().next()?;
        let on = reached.find(|t| Some(t.who) == self.on);
        on.is_none_or(|on| on.who != best.who && best.worth >= on.worth + CLEARLY)
            .then_some(best.who)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_sim::structures::StructureHandle;

    /// Two hurt regiments near each other in worth: a tower keeps to the
    /// one it has, leaves it for an engine, and takes another once its own
    /// is out of reach.
    #[test]
    fn a_tower_keeps_its_target() {
        let handle = |index| RegimentHandle {
            index,
            generation: 0,
        };
        let target = |index, x, worth| Target {
            who: handle(index),
            pos: Vec2::new(x, 0.0),
            worth,
        };
        let aim = |on: Option<u32>| Aim {
            tower: StructureHandle {
                index: 0,
                generation: 0,
            },
            at: Vec2::ZERO,
            range: 20.0,
            on: on.map(handle),
        };
        let mut seen = vec![target(1, 10.0, 0.9), target(2, 5.0, 0.4)];
        assert_eq!(aim(None).next(&seen), Some(handle(1)));
        assert_eq!(aim(Some(1)).next(&seen), None);
        assert_eq!(aim(Some(2)).next(&seen), None);
        seen.insert(0, target(3, 15.0, 4.0));
        assert_eq!(aim(Some(2)).next(&seen), Some(handle(3)));
        seen[0].pos.x = 30.0;
        assert_eq!(aim(Some(2)).next(&seen), None);
        assert_eq!(aim(Some(3)).next(&seen), Some(handle(1)));
        assert_eq!(aim(None).next(&[]), None);
    }
}
