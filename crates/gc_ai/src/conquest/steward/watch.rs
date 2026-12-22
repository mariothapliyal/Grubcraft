//! Its towers and gates in an attack (docs/18-ai.md, "Steward").
//!
//! - **Towers.** Left alone each shoots the nearest enemy, siege engines
//!   first (`gc_sim::towers`). Once a second it points those that can
//!   reach the same target at it: an engine, a party climbing the wall or
//!   a hero first, then the regiment with least left.
//! - **Gates.** With enemies at a gate and none of its own out beyond it,
//!   it locks it, so that no beaten regiment holds it open for them; once
//!   they have gone the gate opens by itself again.

use gc_sim::gates::GateMode;
use gc_sim::{Command, TICKS_PER_SECOND};
use glam::Vec2;

use super::super::{Sense, spymaster};
use super::{Clicks, Look, Steward};
use crate::perception::{Seen, fx};

/// How near a gate an enemy fighter locks it, and how far off the last of
/// them must be to let it open again, in tiles.
const AT_GATE: f32 = 16.0;
const GONE: f32 = 28.0;
/// How far out one of its own regiments still counts as coming home
/// through a gate, in tiles.
const COMING_HOME: f32 = 70.0;
/// Between looks.
const WATCH_TICKS: u32 = TICKS_PER_SECOND;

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
        point_towers(s, clicks, look, &foes);
        set_gates(s, clicks, look, &foes);
    }
}

/// Point each of its towers with something better to shoot at it: the
/// target that most of them reach among those worth most.
fn point_towers(s: &Sense, clicks: &mut Clicks, look: &Look, foes: &[&Seen]) {
    let Some(st) = s.world.structures() else {
        return;
    };
    let towers: Vec<_> = (look.mine.iter())
        .filter(|m| m.finished())
        .filter_map(|m| {
            let range = fx(s.view.air.sight(m.stats.attack?.range));
            Some((m.view.handle, m.at(), range))
        })
        .collect();
    if towers.is_empty() {
        return;
    }
    let reaches = |at: Vec2, range: f32, f: &Seen| at.distance(f.pos) <= range;
    let worth = |f: &Seen| {
        let engine = spymaster::unit_of(s, f).is_some_and(|u| u.engine.is_some());
        let climbing = s.world.regiments.get(f.handle).is_some_and(|r| r.climber);
        let hero = s.world.hero_of(f.handle).is_some();
        // What it is, then how little of it is left.
        f32::from(u8::from(engine) * 4 + u8::from(climbing) * 3 + u8::from(hero) * 2)
            + (1.0 - f.health)
    };
    // The best target first; each tower takes the first it reaches.
    let mut targets: Vec<(f32, &Seen)> = (foes.iter())
        .map(|&f| {
            let n = (towers.iter())
                .filter(|&&(_, at, r)| reaches(at, r, f))
                .count();
            (n, f)
        })
        .filter(|&(n, _)| n > 0)
        .map(|(n, f)| (worth(f) + 0.25 * n as f32, f))
        .collect();
    targets.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then(a.1.handle.index.cmp(&b.1.handle.index))
    });
    let mut given: Option<gc_sim::RegimentHandle> = None;
    for (tower, at, range) in towers {
        let Some(&(best, f)) = targets.iter().find(|(_, f)| reaches(at, range, f)) else {
            continue;
        };
        // It keeps to the one it has unless another is clearly better: a
        // volley shared between two fells neither.
        let kept = st
            .focus_of(tower)
            .and_then(|h| (targets.iter()).find(|(_, t)| t.handle == h && reaches(at, range, t)));
        if kept.is_some_and(|&(was, t)| t.handle == f.handle || best < was + 1.0) {
            continue;
        }
        let order = Command::FocusTower {
            structure: tower,
            target: Some(f.handle),
        };
        // Those given the same target go in one click.
        if given == Some(f.handle) {
            clicks.push(s.now, order);
        } else if clicks.give(s.now, order) {
            given = Some(f.handle);
        } else {
            return;
        }
    }
}

/// Lock the gates enemies stand at with none of its own to come home by
/// them, and let the others open by themselves.
fn set_gates(s: &Sense, clicks: &mut Clicks, look: &Look, foes: &[&Seen]) {
    let Some(home) = (look.mine.iter())
        .find(|m| m.stats.role == gc_sim::structures::Role::Main)
        .map(super::Mine::at)
    else {
        return;
    };
    let mut fighters: Vec<Vec2> = Vec::new();
    for f in foes.iter().filter(|f| spymaster::fights(s, f)) {
        fighters.push(f.pos);
    }
    for m in look.mine.iter().filter(|m| m.finished()) {
        let Some(mode) = m.view.gate else { continue };
        let at = m.at();
        let near = |reach: f32| fighters.iter().any(|f| f.distance(at) <= reach);
        // Beyond the gate, seen from home.
        let out = |p: Vec2| (p - at).dot(at - home) > 0.0;
        let coming = (s.view.regiments.iter())
            .filter(|r| r.owner == s.party && !r.broken())
            .any(|r| out(r.pos) && r.pos.distance(at) <= COMING_HOME);
        let want = match mode {
            GateMode::Auto if near(AT_GATE) && !coming => GateMode::Locked,
            GateMode::Locked if coming || !near(GONE) => GateMode::Auto,
            _ => continue,
        };
        let order = Command::SetGate {
            structure: m.view.handle,
            mode: want,
        };
        if !clicks.give(s.now, order) {
            return;
        }
    }
}
