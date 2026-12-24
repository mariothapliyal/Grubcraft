//! Workers run from raiders (docs/18-ai.md, "Steward").
//!
//! Workers with enemy fighters coming at them drop what they are doing and
//! make for the nearest tower or hall the enemy isn't at. The seep they
//! left is shut till it has been quiet a while, and nobody is sent to
//! build where the enemy stands: new workers would die where the last
//! ones did.

use gc_fixed::Fx;
use gc_sim::structures::Role;
use gc_sim::{Command, RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::super::{Sense, spymaster};
use super::{Clicks, Look, Steward};
use crate::perception::{Seen, to_fx_vec};

/// A seep is shut this long after enemies were last near it.
const SHUT_TICKS: u32 = 10 * TICKS_PER_SECOND;
/// One told to run isn't told again for this long.
const RUN_TICKS: u32 = 3 * TICKS_PER_SECOND;
/// How far it runs with no building to run to, in tiles.
const RUN: f32 = 20.0;
/// How far out from the middle of the building it runs to it stops, on
/// the side away from the enemy, in tiles.
const BEHIND: f32 = 6.0;

impl Steward {
    /// Send the workers enemy fighters are near to safety, and shut the
    /// seeps there.
    pub(super) fn shelter(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        self.shut.retain(|&(_, until)| s.now < until);
        self.ran.retain(|&(_, until)| s.now < until);
        self.raiders.clear();
        let reach = f32::from(s.plan.shelter_from);
        if reach <= 0.0 {
            return;
        }
        let foes: Vec<Vec2> = (s.view.regiments.iter())
            .filter(|r| spymaster::fights(s, r))
            .filter(|r| s.view.rival(s.party, r.owner) && !r.broken())
            .map(|r| r.pos)
            .collect();
        if foes.is_empty() {
            return;
        }
        let nearest =
            |p: Vec2| (foes.iter().copied()).min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)));
        let near = |p: Vec2| nearest(p).filter(|f| f.distance(p) <= reach);
        self.raiders.clone_from(&foes);
        for &(node, _, at, _) in &look.served {
            if near(at).is_some() {
                self.shut.retain(|&(n, _)| n != node);
                self.shut.push((node, s.now + SHUT_TICKS));
            }
        }
        let refuges: Vec<Vec2> = (look.mine.iter())
            .filter(|m| m.finished() && matches!(m.stats.role, Role::Main | Role::Defence))
            .map(super::Mine::at)
            .filter(|&at| near(at).is_none())
            .collect();
        // Where each worker in danger runs, those to one place in one click.
        let mut runs: Vec<(Vec2, Vec<&Seen>)> = Vec::new();
        for w in &look.workers {
            if self.runs(w.handle) || self.wallwork.stays(w.handle) {
                continue;
            }
            let Some(foe) = near(w.pos) else { continue };
            // Not past the enemy: a place he would be at first is no refuge.
            let to = (refuges.iter())
                .filter(|at| at.distance(w.pos) < at.distance(foe))
                .min_by(|a, b| a.distance(w.pos).total_cmp(&b.distance(w.pos)))
                .map_or_else(
                    || w.pos + (w.pos - foe).normalize_or(Vec2::Y) * RUN,
                    |&at| at + (at - foe).normalize_or(Vec2::Y) * BEHIND,
                );
            // Behind it already.
            if to.distance(w.pos) <= 2.0 {
                continue;
            }
            match runs.iter_mut().find(|(at, _)| at.distance(to) <= 4.0) {
                Some((_, ws)) => ws.push(w),
                None => runs.push((to, vec![w])),
            }
        }
        for (to, ws) in runs {
            if !clicks.free() {
                return;
            }
            let target = to_fx_vec((s.terrain.nearest_walkable(to, 8.0)).unwrap_or(to));
            for (k, w) in ws.iter().enumerate() {
                let order = Command::MoveTo {
                    regiment: w.handle,
                    target,
                    facing: None,
                    files: 0,
                    pace: Fx::ZERO,
                    brigade: 0,
                };
                if k == 0 {
                    clicks.give(s.now, order);
                } else {
                    clicks.push(s.now, order);
                }
                self.ran.push((w.handle, s.now + RUN_TICKS));
            }
        }
    }

    /// Whether worker `h` was told to run a moment ago.
    pub(super) fn runs(&self, h: RegimentHandle) -> bool {
        self.ran.iter().any(|r| r.0 == h)
    }

    /// Whether enemies stand so near `p` that a worker there would run.
    pub(super) fn raided(&self, s: &Sense, p: Vec2) -> bool {
        let reach = f32::from(s.plan.shelter_from);
        self.raiders.iter().any(|f| f.distance(p) <= reach)
    }

    /// Whether enemies were at seep `node` a moment ago.
    pub(super) fn is_shut(&self, node: u16) -> bool {
        self.shut.iter().any(|s| s.0 == node)
    }
}
