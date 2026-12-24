//! The course a river takes over the land (docs/27, "Rivers that wander").
//!
//! The drainage only says which way the water goes. A real river then
//! spends thousands of years moving sideways: the current is thrown against
//! the outside of every bend and eats it away, so bends grow, lean down the
//! valley, double back and at last cut themselves off, leaving a crescent
//! lake behind. [`wander`] runs that (Howard and Knutson's bend model: a
//! bank is eaten as fast as the bend there, and the bends just above it,
//! are tight), with the land saying how freely the river may move at each
//! point: far on a flat plain, hardly at all in a gorge.
//!
//! Whole-number maths in a fixed order, so every machine gets the same
//! bends.

use super::field::{ONE, div, hypot, mul, value_noise};

/// A point of a river's course (fixed-point tiles).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct At {
    pub(super) x: i32,
    pub(super) y: i32,
    /// Where it was on the way the drainage took: a step of that way, in
    /// fixed point.
    pub(super) u: i32,
}

impl At {
    fn to(self, o: At) -> i32 {
        hypot(o.x - self.x, o.y - self.y)
    }

    fn mid(self, o: At) -> At {
        let half = |a: i32, b: i32| ((i64::from(a) + i64::from(b)) / 2) as i32;
        At {
            x: half(self.x, o.x),
            y: half(self.y, o.y),
            u: half(self.u, o.u),
        }
    }
}

/// How far apart a course's points are kept while it wanders, fixed-point
/// tiles.
const STEP: i32 = 2 * ONE;
/// Rounds the bends grow for.
pub(super) const ROUNDS: usize = 120;
/// The furthest a point moves in a round, fixed-point tiles.
const MOST: i32 = ONE * 35 / 100;
/// Bends are sized as if the river were at least this wide, so even a brook
/// winds in loops an army can see and use (fixed-point tiles).
const BROOK: i32 = ONE * 52 / 10;
/// How far a course is swung off the drainage's way before its bends grow:
/// broad swings and small ones (fixed-point tiles), and their lengths.
const SWINGS: [(i32, i64); 2] = [(26 * ONE, 58), (11 * ONE, 23)];
/// The points at each end over which a river is less and less free, so it
/// still leaves its source and comes to its mouth.
const HELD: usize = 9;
/// A loop cut off that is shorter than this leaves no lake.
const OXBOW: i32 = 26 * ONE;

/// Swing the course `at` off the straightest way down, as the lie of the
/// land under any plain does: a little at a time, so it bends round what it
/// may not cross (`free` as in [`wander`]).
pub(super) fn swing(at: &mut Vec<At>, seed: u32, free: &dyn Fn(At) -> i32) {
    const STEPS: i32 = 8;
    space(at);
    for _ in 0..STEPS {
        let m = at.len();
        for (i, p) in at.iter_mut().enumerate() {
            // (A spring may rise anywhere near; the mouth stays.)
            let ends = (m - 1 - i).min(HELD) as i32;
            let loose = free(*p) / HELD as i32 * ends / STEPS;
            let (x, y) = (i64::from(p.x), i64::from(p.y));
            let (mut dx, mut dy) = (0, 0);
            for (k, (far, cell)) in (0u32..).zip(SWINGS) {
                let push = |salt: u32| {
                    let s = seed.wrapping_add((2 * k + salt).wrapping_mul(0x9e37_79b9));
                    mul(2 * value_noise(s, x / cell, y / cell) - ONE, far)
                };
                dx += push(0);
                dy += push(1);
            }
            p.x += mul(dx, loose);
            p.y += mul(dy, loose);
        }
        space(at);
    }
}

/// Let the course `at` wander for `rounds`. `width(u)` is the river's width
/// at a point of its way and `free` how freely it may move at a point, 0 to
/// [`ONE`]. Returns the loops it cut off.
pub(super) fn wander(
    at: &mut Vec<At>,
    rounds: usize,
    width: &dyn Fn(i32) -> i32,
    free: &dyn Fn(At) -> i32,
) -> Vec<Vec<At>> {
    let mut loops = Vec::new();
    space(at);
    let mut push: Vec<(i32, i32)> = Vec::new();
    for round in 0..rounds {
        let m = at.len();
        if m < 8 {
            break;
        }
        push.clear();
        push.resize(m, (0, 0));
        // The bends above a point, fading with the way down from them.
        let mut above = 0i32;
        for i in 1..m - 1 {
            let (a, b, c) = (at[i - 1], at[i], at[i + 1]);
            let w = width(b.u).max(BROOK);
            let (ux, uy) = (b.x - a.x, b.y - a.y);
            let (vx, vy) = (c.x - b.x, c.y - b.y);
            let (la, lb) = (hypot(ux, uy).max(1), hypot(vx, vy).max(1));
            let cross = (i64::from(ux) * i64::from(vy) - i64::from(uy) * i64::from(vx)) >> 16;
            let bend = div(div(cross as i32, la), lb);
            // How tight the bend is for the river's width.
            let tight = mul(div(bend, (la + lb) / 2), w).clamp(-ONE, ONE);
            let reach = w * 7 / 10;
            let fade = div(reach, reach + la);
            above = mul(above, fade) + mul(tight, ONE - fade);
            let eaten = (above * 5 / 2 - tight).clamp(-ONE, ONE);
            let ends = (i.min(m - 1 - i)).min(HELD) as i32;
            let loose = free(b) / HELD as i32 * ends;
            let by = mul(mul(eaten, loose), mul(w, ONE * 28 / 100)).clamp(-MOST, MOST);
            let (tx, ty) = (c.x - a.x, c.y - a.y);
            let len = hypot(tx, ty).max(1);
            // Outwards: away from the side it turns to.
            push[i] = (mul(div(ty, len), by), -mul(div(tx, len), by));
        }
        for (p, d) in at.iter_mut().zip(&push) {
            p.x += d.0;
            p.y += d.1;
        }
        space(at);
        if round % 4 == 3 || round + 1 == rounds {
            cut_off(at, width, &mut loops);
        }
    }
    loops
}

/// Keep a course's points about [`STEP`] apart.
fn space(at: &mut Vec<At>) {
    let mut out: Vec<At> = Vec::with_capacity(at.len() + 8);
    let last = at.len().saturating_sub(1);
    for (i, &p) in at.iter().enumerate() {
        let Some(&q) = out.last() else {
            out.push(p);
            continue;
        };
        let d = q.to(p);
        if i != last && d < STEP * 6 / 10 {
            continue;
        }
        if d > STEP * 15 / 10 {
            let mid = q.mid(p);
            if d > 3 * STEP {
                out.push(q.mid(mid));
                out.push(mid);
                out.push(mid.mid(p));
            } else {
                out.push(mid);
            }
        }
        out.push(p);
    }
    *at = out;
}

/// Where a course has come back on itself the river breaks through the
/// neck: the loop is cut off, and kept if it is long enough to leave a lake.
fn cut_off(at: &mut Vec<At>, width: &dyn Fn(i32) -> i32, loops: &mut Vec<Vec<At>>) {
    let mut i = 0;
    while i + 4 < at.len() {
        let near = width(at[i].u).max(ONE * 4) + 2 * ONE;
        // (The way round must be well longer than the neck.)
        let skip = (4 * near / STEP) as usize;
        let back = (i + skip..at.len())
            .rev()
            .find(|&j| (at[j].x - at[i].x).abs() < near && at[i].to(at[j]) < near);
        if let Some(j) = back {
            let gone: Vec<At> = at.drain(i + 1..j).collect();
            if gone.len() as i32 * STEP > OXBOW {
                loops.push(gone);
            }
        }
        i += 1;
    }
}

/// Round off a course's corners: each round replaces every corner with two
/// points a quarter of the way in (the ends stay put).
pub(super) fn smooth(at: &[At], rounds: usize) -> Vec<At> {
    let mut at = at.to_vec();
    for _ in 0..rounds {
        if at.len() < 3 {
            return at;
        }
        let last = at.len() - 1;
        let mut out = Vec::with_capacity(at.len() * 2);
        out.push(at[0]);
        for (k, w) in at.windows(2).enumerate() {
            let mid = w[0].mid(w[1]);
            if k > 0 {
                out.push(w[0].mid(mid));
            }
            if k + 1 < last {
                out.push(mid.mid(w[1]));
            }
        }
        out.push(at[last]);
        at = out;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    fn straight(m: i32) -> Vec<At> {
        // A straight way with the least wobble to grow from.
        (0..m)
            .map(|k| At {
                x: 20 * ONE + k * ONE,
                y: 100 * ONE + [0, 3, 1, -2, -3, 1, 2][(k / 9 % 7) as usize] * ONE / 4,
                u: k * ONE,
            })
            .collect()
    }

    fn length(at: &[At]) -> i32 {
        at.windows(2).map(|w| w[0].to(w[1]) >> 8).sum::<i32>() >> 8
    }

    #[test]
    fn a_free_river_winds_and_a_held_one_does_not() {
        let mut free = straight(200);
        let mut held = free.clone();
        wander(&mut free, ROUNDS, &|_| 5 * ONE, &|_| ONE);
        wander(&mut held, ROUNDS, &|_| 5 * ONE, &|_| 0);
        assert!(length(&free) > 260, "{}", length(&free));
        assert!(length(&held) < 210, "{}", length(&held));
        // Its ends stay where the drainage put them.
        assert_eq!((free[0].x, free[0].y), (held[0].x, held[0].y));
        let ends = (free.last().unwrap(), held.last().unwrap());
        assert_eq!((ends.0.x, ends.0.y), (ends.1.x, ends.1.y));
    }

    #[test]
    fn a_river_never_crosses_itself() {
        let mut at = straight(300);
        wander(&mut at, 2 * ROUNDS, &|_| 5 * ONE, &|_| ONE);
        for i in 0..at.len() {
            for j in i + 14..at.len() {
                assert!(at[i].to(at[j]) > 3 * ONE, "{i} and {j}");
            }
        }
    }
}
