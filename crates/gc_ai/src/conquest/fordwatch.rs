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
use crate::river::{Crest, RiverUse, crossing_seconds};

/// How far short of a ford a held regiment stands, tiles.
pub const HOLD_BACK: f32 = 6.0;
/// The width of ford it reckons crossing times on, tiles.
const FORD_WIDTH: u32 = 4;
/// Seconds to spare between the last regiment out and the crest.
const MARGIN: u32 = 5;
/// A regiment this near a ford, or in the water, is committed: it goes on.
const COMMITTED: f32 = 2.5;
/// How far along its way it looks for a ford, tiles.
const LOOK_AHEAD: f32 = 120.0;

/// Who it holds back from a ford, and why.
#[derive(Clone, Debug, Default)]
pub struct Fordwatch {
    /// Regiments held, where, the ford's middle they face, and the tick
    /// the crest they wait for falls off the ford.
    held: Vec<(RegimentHandle, Vec2, Vec2, u32)>,
    /// The crest it last told of holding a wave for (its arrival tick), so
    /// each is written once.
    told: Option<u32>,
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
        self.held.retain(|&(.., clears)| now < clears);
        if crests.is_empty() {
            if was_held {
                self.held.clear();
                notes.push("The flood has passed the ford: the wave goes on".to_string());
            }
            return notes;
        }
        let eyes: Vec<Vec2> = (s.view.regiments.iter())
            .filter(|r| r.owner == s.party)
            .map(|r| r.pos)
            .chain(own_buildings(s))
            .collect();
        let seen: Vec<&Crest> = (crests.iter())
            .filter(|c| c.seen(s.river, eyes.iter().copied()))
            .collect();
        // Each wanted regiment's way, if it runs to a ford a crest is on.
        let mut going: Vec<(usize, &Seen, OnWay)> = Vec::new();
        for (k, w) in wants.iter().enumerate() {
            let Some(r) = s.view.get(w.regiment) else {
                continue;
            };
            if self.holds(w.regiment).is_some() || s.terrain.water(r.pos) {
                continue;
            }
            if let Some(way) = on_way(s, r, &seen) {
                going.push((k, r, way));
            }
        }
        // Nearest the ford first: they cross first.
        going.sort_by(|a, b| a.2.tiles.total_cmp(&b.2.tiles));
        let mut sent_over = 0;
        for i in 0..going.len() {
            let (_, r, ref way) = going[i];
            let pace = s.view.pace(r).max(0.5);
            let eta = (way.tiles / pace) as u32;
            // Those on the way to the same ford, ahead of it and with it
            // (a Warlord), or the whole wave (the others).
            let wave = if s.river >= RiverUse::Masters {
                i + 1
            } else {
                (going.iter())
                    .filter(|g| g.2.crest.arrives == way.crest.arrives)
                    .count()
            };
            let need = eta + crossing_seconds(wave, FORD_WIDTH) + MARGIN;
            if way.tiles <= COMMITTED || !way.crest.cuts(now, need) {
                sent_over += 1;
                continue;
            }
            self.held
                .push((r.handle, way.hold, way.crest.at, way.crest.clears));
        }
        // The held stand short of the ford, facing it.
        for w in wants.iter_mut() {
            if let Some(&(_, hold, ford, _)) = self.held.iter().find(|e| e.0 == w.regiment) {
                hold_at(w, hold, ford - hold);
            }
        }
        let newly = going.len() - sent_over;
        if let Some((_, _, way)) = going.iter().find(|g| self.holds(g.1.handle).is_some())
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
        if was_held && self.held.is_empty() {
            notes.push("The flood has passed the ford: the wave goes on".to_string());
        }
        notes
    }

    /// Where regiment `h` is held, if it is.
    fn holds(&self, h: RegimentHandle) -> Option<Vec2> {
        (self.held.iter()).find(|e| e.0 == h).map(|e| e.1)
    }

    /// How many regiments it holds back now.
    pub fn holding(&self) -> usize {
        self.held.len()
    }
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

/// The middles of its own buildings: they see the river too.
fn own_buildings<'a>(s: &'a Sense) -> impl Iterator<Item = Vec2> + 'a {
    (s.world.structures().into_iter())
        .flat_map(gc_sim::Structures::iter)
        .filter(move |v| v.owner == s.party)
        .map(|v| v2(v.centre()))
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
        assert!(crossing_seconds(20, FORD_WIDTH) + MARGIN > 60);
        assert!(crossing_seconds(3, FORD_WIDTH) + MARGIN < 20);
    }
}
