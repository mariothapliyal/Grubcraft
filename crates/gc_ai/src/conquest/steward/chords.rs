//! Where a Resonator lets the ones the Choir has sing best together
//! (docs/18-ai.md, "Steward").
//!
//! Three buildings that link make a chord. A tuned seep inside one yields
//! 10 to 30 percent more, the more the larger the chord, and the first few
//! chords charge the Resonance its powers cost (docs/03-factions.md, "The
//! Choir"). The seeps lie too far apart for the Resonators that tune them
//! to link by themselves, so a corner is put up for it: the first as soon
//! as two could sing with it, the rest once every seep near is tuned.

use gc_sim::chords::{MAX_CHARGING_CHORDS, MAX_HARMONY, MIN_HARMONY};
use glam::Vec2;

use super::super::Sense;
use super::super::kit::KitBuilding;
use super::{Look, Steward};
use crate::perception::v2;

/// Tiles between the places it weighs.
const STEP: f32 = 2.0;
/// The least it asks of a corner, in percent of one seep's yield: less,
/// and the building is safer at home.
const WORTH: f32 = 12.0;
/// What a chord that charges Resonance is worth, in the same measure.
const CHARGES: f32 = 25.0;
/// What a tile further from home costs, in the same measure.
const FAR: f32 = 0.3;

impl Steward {
    /// Whether it has the chords it wants, or a building going up that may
    /// make one: one from the start, and as many as charge once it is of
    /// the tier that has more to spend Resonance on.
    pub(super) fn sings(s: &Sense, look: &Look) -> bool {
        let want = if look.tier < 2 {
            1
        } else {
            MAX_CHARGING_CHORDS
        };
        let have = (s.world.chords().iter()).filter(|c| c.owner == s.party);
        have.count() >= want as usize
            || (look.mine.iter()).any(|m| m.stats.links > 0 && !m.finished())
    }

    /// The corner for a linking building `b` that adds the most to what
    /// the seeps it tunes yield and its Resonance, if one is worth it.
    pub(super) fn chord_site(&self, s: &Sense, look: &Look, b: &KitBuilding) -> Option<Vec2> {
        let reach = f32::from(b.stats.links);
        if reach <= 0.0 {
            return None;
        }
        let home = self.home?;
        let tuned: Vec<Vec2> = (s.world.economy()?.nodes())
            .filter(|n| {
                (n.tuner).is_some_and(|t| look.mine.iter().any(|m| m.view.handle == t))
                    && n.left > super::LOW
            })
            .map(|n| v2(n.at))
            .collect();
        let linkers: Vec<(Vec2, f32)> = (look.mine.iter())
            .filter(|m| m.stats.links > 0)
            .map(|m| (m.at(), f32::from(m.stats.links)))
            .collect();
        if linkers.len() < 2 {
            return None;
        }
        // What each tuned seep gets now, with those going up finished, and
        // how many chords there are.
        let mut now = vec![0.0f32; tuned.len()];
        let mut chords = 0;
        for (i, &(a, ra)) in linkers.iter().enumerate() {
            for (j, &(b, rb)) in linkers.iter().enumerate().skip(i + 1) {
                for &(c, rc) in &linkers[j + 1..] {
                    chords += sing([a, b, c], ra.min(rb).min(rc), &tuned, &mut now);
                }
            }
        }
        // As many charge as two fewer than the buildings that link.
        let charging = |chords: u32, linkers: usize| {
            chords.min(linkers as u32 - 2).min(MAX_CHARGING_CHORDS) as f32
        };
        let charges = charging(chords, linkers.len());
        let gain = |p: Vec2| {
            let near: Vec<&(Vec2, f32)> = (linkers.iter())
                .filter(|(a, r)| a.distance(p) <= r.min(reach) - 1.0)
                .collect();
            let mut then = now.clone();
            let mut more = chords;
            for (i, &&(a, ra)) in near.iter().enumerate() {
                for &&(b, rb) in &near[i + 1..] {
                    more += sing([a, b, p], ra.min(rb).min(reach), &tuned, &mut then);
                }
            }
            then.iter().zip(&now).map(|(t, n)| t - n).sum::<f32>()
                + CHARGES * (charging(more, linkers.len() + 1) - charges)
        };
        let mut best: Option<(f32, Vec2)> = None;
        // Every place that links with two of them is this near one.
        let steps = (reach / STEP) as i32;
        for &(a, _) in &linkers {
            for y in -steps..=steps {
                for x in -steps..=steps {
                    let p = a + Vec2::new(x as f32, y as f32) * STEP;
                    if !s.terrain.inside(p, 2.0) || !s.terrain.walkable(p) {
                        continue;
                    }
                    let worth = gain(p);
                    if worth < WORTH {
                        continue;
                    }
                    let score = worth - FAR * p.distance(home);
                    if best.is_none_or(|(b, _)| score > b) {
                        best = Some((score, p));
                    }
                }
            }
        }
        best.map(|(_, p)| p)
    }
}

/// Raise `yields` to what a chord with corners `t`, its links at most
/// `reach`, gives each of `seeps` inside it (as `gc_sim::chords` does).
/// Returns how many chords that is: 1, or 0 if they don't make one.
fn sing(t: [Vec2; 3], reach: f32, seeps: &[Vec2], yields: &mut [f32]) -> u32 {
    let [a, b, c] = t;
    if a.distance(b) > reach || b.distance(c) > reach || c.distance(a) > reach {
        return 0;
    }
    let twice = (b - a).perp_dot(c - a).abs();
    if twice <= 0.0 {
        return 0;
    }
    let most = reach * reach * 0.866;
    let share = (twice / most).min(1.0);
    let harmony = f32::from(MIN_HARMONY) + share * f32::from(MAX_HARMONY - MIN_HARMONY);
    for (p, y) in seeps.iter().zip(yields) {
        let d = [
            (b - a).perp_dot(*p - a),
            (c - b).perp_dot(*p - b),
            (a - c).perp_dot(*p - c),
        ];
        if d.iter().all(|&v| v >= 0.0) || d.iter().all(|&v| v <= 0.0) {
            *y = y.max(harmony);
        }
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_chord_sings_louder_and_only_inside_it() {
        let seeps = [Vec2::new(6.0, 4.0), Vec2::new(-6.0, 4.0)];
        let mut y = [0.0; 2];
        let t = [Vec2::ZERO, Vec2::new(12.0, 0.0), Vec2::new(6.0, 10.4)];
        assert_eq!(sing(t, 14.0, &seeps, &mut y), 1);
        assert!(y[0] > 20.0 && y[0] < 30.0, "{y:?}");
        assert_eq!(y[1], 0.0);
        // Corners too far apart to link make none.
        let mut far = [0.0; 2];
        assert_eq!(sing(t.map(|p| p * 2.0), 14.0, &seeps, &mut far), 0);
        assert_eq!(far, [0.0; 2]);
    }
}
