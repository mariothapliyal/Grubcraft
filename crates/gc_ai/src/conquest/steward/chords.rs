//! Where a Resonator lets the ones the Choir has sing best together
//! (docs/18-ai.md, "Steward").
//!
//! Three buildings that link make a chord. A tuned seep inside one yields
//! 10 to 30 percent more, the more the larger the chord, and the first few
//! chords charge the Resonance its powers cost (docs/03-factions.md, "The
//! Choir"). The seeps lie too far apart for the Resonators that tune them
//! to link by themselves, so a corner is put up for it: the first as soon
//! as two could sing with it, the rest once every seep near is tuned.

use gc_sim::TICKS_PER_SECOND;
use gc_sim::chords::{MAX_CHARGING_CHORDS, MAX_HARMONY, MIN_HARMONY};
use glam::Vec2;

use super::super::Sense;
use super::super::kit::KitBuilding;
use super::super::placing::REACH;
use super::{GUARDED, LOW, Look, Steward, guarded_posts};
use crate::perception::v2;

/// Tiles between the places it weighs.
const STEP: f32 = 2.0;
/// How much nearer than its links reach it looks: the building may not fit
/// just there.
const SPARE: f32 = 1.0;
/// The least it asks of a corner, in percent of one seep's yield: less,
/// and the building is safer at home.
const WORTH: f32 = 12.0;
/// What a chord that charges Resonance is worth, in the same measure.
const CHARGES: f32 = 25.0;
/// What a tile further from home costs, in the same measure.
const FAR: f32 = 0.3;

/// Between looks for a corner.
const LOOK_TICKS: u32 = 2 * TICKS_PER_SECOND;
/// It keeps off ground nothing fits on this long before it tries it again.
const GIVE_UP_TICKS: u32 = 30 * TICKS_PER_SECOND;

/// Ground nothing fits on: every corner nearer than this many tiles, along
/// either axis, to the place, till a tick.
pub(super) type Misfit = (Vec2, f32, u32);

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
        let chords = (s.world.chords().iter()).filter(|c| c.owner == s.party);
        let mut linkers = look.mine.iter().filter(|m| m.stats.links > 0);
        charging(chords.count(), linkers.clone().count()) >= want || linkers.any(|m| !m.finished())
    }

    /// Look, when it is time to, for the corner for a linking building `b`
    /// that adds the most to what the seeps it tunes yield and its
    /// Resonance, if one is worth it: [`Steward::corner`].
    pub(super) fn find_corner(&mut self, s: &Sense, look: &Look, b: &KitBuilding) {
        if !s.plan.chords || s.now < self.next_corner {
            return;
        }
        self.next_corner = s.now + LOOK_TICKS;
        self.misfits.retain(|m| s.now < m.2);
        self.corner = (self.home)
            .zip(Song::of(s, look, b))
            .and_then(|(home, song)| {
                let guarded = guarded_posts(s);
                song.best(home, |p| {
                    !misfit(&self.misfits, p)
                        && s.terrain.inside(p, 2.0)
                        && s.terrain.walkable(p)
                        && guarded.iter().all(|g| g.distance(p) > GUARDED)
                })
            });
    }

    /// Whether `b` standing at `at`, the spot nearest its corner where it
    /// fits (none if nothing does), still makes the chord it is for. If
    /// not, it looks for a corner further off than that.
    pub(super) fn corner_holds(
        &mut self,
        s: &Sense,
        look: &Look,
        b: &KitBuilding,
        at: Option<Vec2>,
    ) -> bool {
        let holds = at
            .is_some_and(|at| Song::of(s, look, b).is_some_and(|song| song.gain(at, 0.0) >= WORTH));
        if !holds && let Some(corner) = self.corner.take() {
            let off = at.map_or(REACH as f32, |at| (at - corner).abs().max_element());
            self.misfits.push((corner, off, s.now + GIVE_UP_TICKS));
        }
        holds
    }
}

/// Whether `p` is on ground nothing fits on.
fn misfit(misfits: &[Misfit], p: Vec2) -> bool {
    (misfits.iter()).any(|&(at, off, _)| (p - at).abs().max_element() < off)
}

/// How many of `chords` charge Resonance with `linkers` buildings that link.
fn charging(chords: usize, linkers: usize) -> u32 {
    (chords.min(linkers.saturating_sub(2)) as u32).min(MAX_CHARGING_CHORDS)
}

/// The chords it has, with those going up finished, for weighing one more
/// building that links as far as `reach`.
struct Song {
    /// The seeps it tunes, and the percent more each yields now.
    tuned: Vec<Vec2>,
    yields: Vec<f32>,
    /// Its buildings that link, and how far each does.
    linkers: Vec<(Vec2, f32)>,
    chords: usize,
    reach: f32,
}

impl Song {
    /// Its chords now and `b`'s reach, if `b` could make one with what
    /// links already.
    fn of(s: &Sense, look: &Look, b: &KitBuilding) -> Option<Song> {
        let tuned = (s.world.economy()?.nodes())
            .filter(|n| {
                (n.tuner).is_some_and(|t| look.mine.iter().any(|m| m.view.handle == t))
                    && n.left > LOW
            })
            .map(|n| v2(n.at))
            .collect();
        let linkers = (look.mine.iter())
            .filter(|m| m.stats.links > 0)
            .map(|m| (m.at(), f32::from(m.stats.links)))
            .collect();
        Song::new(tuned, linkers, f32::from(b.stats.links))
    }

    fn new(tuned: Vec<Vec2>, linkers: Vec<(Vec2, f32)>, reach: f32) -> Option<Song> {
        if reach <= 0.0 || linkers.len() < 2 {
            return None;
        }
        let mut yields = vec![0.0f32; tuned.len()];
        let mut chords = 0;
        for (i, &(a, ra)) in linkers.iter().enumerate() {
            for (j, &(b, rb)) in linkers.iter().enumerate().skip(i + 1) {
                for &(c, rc) in &linkers[j + 1..] {
                    chords += sing([a, b, c], ra.min(rb).min(rc), &tuned, &mut yields);
                }
            }
        }
        Some(Song {
            tuned,
            yields,
            linkers,
            chords,
            reach,
        })
    }

    /// What a building at `p` adds, in percent of one seep's yield, by the
    /// links it makes with `spare` tiles to spare.
    fn gain(&self, p: Vec2, spare: f32) -> f32 {
        let near: Vec<&(Vec2, f32)> = (self.linkers.iter())
            .filter(|(a, r)| a.distance(p) <= r.min(self.reach) - spare)
            .collect();
        if near.len() < 2 {
            return 0.0;
        }
        let mut then = self.yields.clone();
        let mut chords = self.chords;
        for (i, &&(a, ra)) in near.iter().enumerate() {
            for &&(b, rb) in &near[i + 1..] {
                chords += sing(
                    [a, b, p],
                    ra.min(rb).min(self.reach),
                    &self.tuned,
                    &mut then,
                );
            }
        }
        let n = self.linkers.len();
        let charges = charging(chords, n + 1) - charging(self.chords, n);
        (then.iter().zip(&self.yields).map(|(t, y)| t - y)).sum::<f32>() + CHARGES * charges as f32
    }

    /// The place among those `fits` allows that adds the most for its
    /// distance from `home`, if one is worth it.
    fn best(&self, home: Vec2, fits: impl Fn(Vec2) -> bool) -> Option<Vec2> {
        let mut best: Option<(f32, Vec2)> = None;
        // Every place that links with two of them is this near one.
        let steps = ((self.reach - SPARE) / STEP) as i32;
        for &(a, _) in &self.linkers {
            for y in -steps..=steps {
                for x in -steps..=steps {
                    let p = a + Vec2::new(x as f32, y as f32) * STEP;
                    if !fits(p) {
                        continue;
                    }
                    let worth = self.gain(p, SPARE);
                    let score = worth - FAR * p.distance(home);
                    if worth >= WORTH && best.is_none_or(|(b, _)| score > b) {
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
fn sing(t: [Vec2; 3], reach: f32, seeps: &[Vec2], yields: &mut [f32]) -> usize {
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

    /// Two that link get a third where all three sing round the seep, and
    /// none where it doesn't fit; four in a square already charge as much
    /// as four can, so the fifth makes it more.
    #[test]
    fn a_corner_completes_a_chord() {
        let seep = Vec2::new(6.0, 4.0);
        let two = vec![(Vec2::ZERO, 14.0), (Vec2::new(12.0, 0.0), 14.0)];
        let song = Song::new(vec![seep], two, 14.0).unwrap();
        let home = Vec2::new(6.0, -5.0);
        let at = song.best(home, |_| true).unwrap();
        assert!(
            at.y > seep.y && song.gain(at, 0.0) > CHARGES + WORTH,
            "{at}"
        );
        assert_eq!(song.best(home, |p| p.y == 0.0), None);
        // Where the best doesn't fit, the next is off that ground.
        let next = song.best(home, |p| !misfit(&[(at, 3.0, 0)], p)).unwrap();
        assert!((next - at).abs().max_element() >= 3.0, "{at} {next}");
        assert!(song.gain(next, 0.0) > CHARGES);
        // Too far to link with both.
        assert_eq!(song.gain(Vec2::new(6.0, 14.0), 0.0), 0.0);
        let square = [(0.0, 0.0), (9.0, 0.0), (9.0, 9.0), (0.0, 9.0)];
        let linkers = square.map(|(x, y)| (Vec2::new(x, y), 14.0)).to_vec();
        let song = Song::new(Vec::new(), linkers, 14.0).unwrap();
        assert_eq!((song.chords, charging(song.chords, 4)), (4, 2));
        assert_eq!(song.gain(Vec2::new(4.0, -6.0), 0.0), CHARGES);
    }
}
