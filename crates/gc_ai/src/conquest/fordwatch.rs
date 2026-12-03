//! The Marshal's ford watch (docs/39-water-engine.md, section 5; stage
//! 5): a regiment marching to a ford that a flood's crest will reach
//! before it is over is held [`HOLD_BACK`] tiles short of it, on its own
//! bank, until the water has fallen; then the wave goes on together.
//!
//! The wave's crossing time counts every regiment of it on the way to that
//! ford, so a big army waits where a raid would get over. A Warlord splits
//! the wave instead: the regiments nearest the ford go if they can be over
//! before the crest, one after another, and only the rest are held.

use gc_sim::RegimentHandle;
use glam::Vec2;

use super::Sense;
use crate::orders::{Act, Want};
use crate::perception::{Seen, v2};
use crate::river::{Crest, RiverUse, crossing_need};

/// How far short of a ford a held regiment stands, tiles.
pub const HOLD_BACK: f32 = 6.0;
/// A regiment this near a ford, or in the water, is committed: it goes on.
const COMMITTED: f32 = 2.5;
/// How far along its way it looks for a ford, tiles.
const LOOK_AHEAD: f32 = 120.0;

/// Who it holds back from a ford, and why.
#[derive(Clone, Debug, Default)]
pub struct Fordwatch {
    /// Regiments held.
    held: Vec<Held>,
    /// The crest it last told of holding a wave for (its arrival tick), so
    /// each is written once.
    told: Option<u32>,
}

/// A regiment held short of a ford.
#[derive(Clone, Copy, Debug)]
struct Held {
    regiment: RegimentHandle,
    /// Where it stands, and the ford's middle it faces.
    hold: Vec2,
    ford: Vec2,
    /// The tick the crest it waits for falls off the ford.
    clears: u32,
    /// Where the Marshal was sending it: it is held only while it still
    /// wants it there (a call home, say, lets it go).
    to: Vec2,
}

/// A regiment's way to a ford a crest is on: where it would stand
/// [`HOLD_BACK`] short of it, the tiles to the ford, and the crest.
struct OnWay<'c> {
    hold: Vec2,
    tiles: f32,
    crest: &'c Crest,
}

impl Fordwatch {
    /// Look over `wants` (every order the Marshal is about to give): one
    /// that takes a regiment into a ford a crest will cut becomes an order
    /// to stand short of it. What it decided, for the journal.
    pub fn watch(&mut self, s: &Sense, crests: &[Crest], wants: &mut [Want]) -> Vec<String> {
        let mut notes = Vec::new();
        let now = s.now;
        if s.river < RiverUse::Times {
            return notes;
        }
        let was_held = !self.held.is_empty();
        self.held.retain(|h| now < h.clears);
        if crests.is_empty() {
            self.held.clear();
        } else {
            self.hold_waves(s, crests, wants, &mut notes);
        }
        if was_held && self.held.is_empty() {
            notes.push("The flood has passed the ford: the wave goes on".to_string());
        }
        notes
    }

    /// Hold the regiments of `wants` on their way into a ford one of
    /// `crests` cuts before they are over (see [`Fordwatch::watch`]).
    fn hold_waves(
        &mut self,
        s: &Sense,
        crests: &[Crest],
        wants: &mut [Want],
        notes: &mut Vec<String>,
    ) {
        let now = s.now;
        // Eyes on the river count only for an unwarned flood, and only
        // for a General or Warlord (see `Crest::seen`).
        let eyes: Vec<Vec2> = if s.river >= RiverUse::Uses && crests.iter().any(|c| !c.warned) {
            s.eyes().collect()
        } else {
            Vec::new()
        };
        let seen: Vec<&Crest> = (crests.iter())
            .filter(|c| c.seen(s.river, eyes.iter().copied()))
            .collect();
        // Each wanted regiment's way, if it runs to a ford a crest is on.
        let mut going: Vec<(usize, &Seen, OnWay, Vec2)> = Vec::new();
        for (k, w) in wants.iter().enumerate() {
            let Some(r) = s.view.get(w.regiment) else {
                continue;
            };
            if self.holds(w.regiment) || s.terrain.water(r.pos) {
                continue;
            }
            // Its way now is the one its last order gave it: only a want
            // still going where that way leads, over the ford, is held.
            let Some(to) = target(s, w) else { continue };
            let leads =
                (s.world.route(r.handle).last()).is_some_and(|&e| v2(e).distance(to) <= SAME_GOAL);
            if leads && let Some(way) = on_way(s, r, &seen) {
                going.push((k, r, way, to));
            }
        }
        // Nearest the ford first: they cross first.
        going.sort_by(|a, b| a.2.tiles.total_cmp(&b.2.tiles));
        let mut sent_over = 0;
        for i in 0..going.len() {
            let (_, r, ref way, to) = going[i];
            let pace = s.view.pace(r).max(0.5);
            let eta = (way.tiles / pace) as u32;
            // Those on the way to the same ford, ahead of it and with it
            // (a Warlord), or the whole wave (the others).
            let ahead = if s.river >= RiverUse::Masters {
                &going[..=i]
            } else {
                &going[..]
            };
            let wave = (ahead.iter())
                .filter(|g| same_crest(g.2.crest, way.crest))
                .count();
            let need = eta + crossing_need(wave);
            if way.tiles <= COMMITTED || !way.crest.cuts(now, need) {
                sent_over += 1;
                continue;
            }
            self.held.push(Held {
                regiment: r.handle,
                hold: way.hold,
                ford: way.crest.at,
                clears: way.crest.clears,
                to,
            });
        }
        // The held stand short of the ford, facing it, while the Marshal
        // still wants them over it; one it now wants elsewhere (home, say,
        // or at an enemy on this bank) goes.
        for w in wants.iter_mut() {
            let Some(k) = self.held.iter().position(|e| e.regiment == w.regiment) else {
                continue;
            };
            let h = self.held[k];
            if target(s, w).is_some_and(|to| to.distance(h.to) <= SAME_GOAL) {
                hold_at(w, h.hold, h.ford - h.hold);
            } else {
                self.held.swap_remove(k);
            }
        }
        let newly = going.len() - sent_over;
        if let Some((_, _, way, _)) = going.iter().find(|g| self.holds(g.1.handle))
            && self.told != Some(way.crest.arrives)
        {
            self.told = Some(way.crest.arrives);
            let secs = way.crest.seconds_to(now);
            let when = if secs == 0 {
                "is over the ford".to_string()
            } else {
                format!("reaches the ford in {secs} s")
            };
            notes.push(if sent_over > 0 && s.river >= RiverUse::Masters {
                format!(
                    "Sending {sent_over} regiments over before the crest; holding {newly}: a flood {when}"
                )
            } else {
                format!("Holding the wave short of the ford: a flood {when}")
            });
        }
    }

    /// Whether regiment `h` is held.
    fn holds(&self, h: RegimentHandle) -> bool {
        self.held.iter().any(|e| e.regiment == h)
    }

    /// How many regiments it holds back now.
    pub fn holding(&self) -> usize {
        self.held.len()
    }
}

/// How near the end of a regiment's way the place a want sends it must be
/// for the want to be going the same way, tiles.
const SAME_GOAL: f32 = 12.0;

/// Where want `w` sends its regiment, if anywhere: none for a fall back.
fn target(s: &Sense, w: &Want) -> Option<Vec2> {
    let building = |h| {
        (s.world.structures().into_iter())
            .flat_map(gc_sim::Structures::iter)
            .find(|v| v.handle == h)
            .map(|v| v2(v.centre()))
    };
    match w.act {
        Act::Move { to, .. } => Some(to),
        Act::Attack(h) => s.view.get(h).map(|r| r.pos),
        Act::Siege(h) | Act::Climb(h) | Act::Man(h) => building(h),
        Act::FallBack => None,
    }
}

/// Whether `a` and `b` are the same flood on the same ford.
fn same_crest(a: &Crest, b: &Crest) -> bool {
    a.arrives == b.arrives && a.at == b.at
}

/// Turn want `w` into standing at `at`, facing `face` (if any).
fn hold_at(w: &mut Want, at: Vec2, face: Vec2) {
    w.act = Act::Move {
        to: at,
        facing: face.try_normalize(),
        pace: 0.0,
        hunt: false,
    };
}

/// Whether regiment `r`'s way ahead runs into a ford one of `crests` is
/// on, within [`LOOK_AHEAD`]: and if so where to hold it, how far it is.
fn on_way<'c>(s: &Sense, r: &Seen, crests: &[&'c Crest]) -> Option<OnWay<'c>> {
    let route = s.world.route(r.handle);
    if route.is_empty() {
        return None;
    }
    let mut from = r.pos;
    let mut walked = 0.0;
    // The last few places stood on, to step back to.
    let mut trail: Vec<(Vec2, f32)> = vec![(from, 0.0)];
    for p in route.iter().map(|&p| v2(p)) {
        let length = from.distance(p);
        let steps = length.ceil().max(1.0) as usize;
        for k in 1..=steps {
            let at = from.lerp(p, k as f32 / steps as f32);
            let here = walked + length * k as f32 / steps as f32;
            let tile = (at.x.floor() as i32, at.y.floor() as i32);
            if let Some(&c) = crests.iter().find(|c| c.ford.contains(&tile)) {
                let back = (trail.iter().rev())
                    .find(|(_, d)| here - d >= HOLD_BACK)
                    .map_or(trail[0].0, |t| t.0);
                let hold = s.terrain.nearest_walkable(back, 4.0).unwrap_or(back);
                return Some(OnWay {
                    hold,
                    tiles: here,
                    crest: c,
                });
            }
            trail.push((at, here));
            if here > LOOK_AHEAD {
                return None;
            }
        }
        walked += length;
        from = p;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wave_of_twenty_needs_a_minute_to_cross() {
        // What the ford watch weighs a whole wave against.
        assert!(crossing_need(20) > 60);
        assert!(crossing_need(3) < 20);
    }
}
