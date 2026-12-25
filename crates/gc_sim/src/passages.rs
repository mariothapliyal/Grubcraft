//! Passages (docs/42-armies-that-march.md, "Over a bridge in full"): the narrows
//! soldiers build and march through: a bridge's or a dam's deck, and the
//! way under a gate. Each has a middle line, a width and two mouths.
//!
//! Three things go by them, so an army files over a bridge as one would
//! instead of piling onto it from every side:
//!
//! - **The way.** A route that goes through a passage is laid along its
//!   middle ([`guide`]): to a point before the mouth, in at the mouth
//!   square on, and out the far side.
//! - **The width.** A regiment going through is as many files wide as the
//!   passage has room for, wherever it stands across it; where friends
//!   come the other way each keeps to its right-hand half.
//! - **The turn.** Regiments going the same way go one behind another,
//!   the one with least of the way left first ([`Filing::tell_off`]).
//!   One waits only for those before it on one way, so nobody can wait on
//!   each other round a ring.
//!
//! All of it is worked out from the walkable grid and the routes, so none
//! of it is state or hashed, but for how far a regiment's ranks have closed
//! up ([`close_up`]), which it keeps itself.

use alloc::vec::Vec;

use gc_fixed::{Fx, FxVec2};

use crate::UnitStats;
use crate::brigades::right_of;
use crate::formation;
use crate::nav::Nav;
use crate::regiments::Regiments;
use crate::stances::Stances;

/// How far before its mouth a way into a passage turns to go in square on,
/// in tiles, where there is open ground that far.
const APPROACH: i32 = 3;
/// How near the entry mouth regiments take their turns, in tiles.
const ZONE: Fx = Fx::from_int(12);
/// How near it they start to stand behind those already waiting.
const QUEUE: Fx = Fx::from_int(28);
/// How near it one coming the other way makes both keep to their side.
const MEET: Fx = Fx::from_int(8);
/// Those nearer the mouth than this go in whoever stands beside them, and
/// bend with a bridge that winds.
const STAND: Fx = Fx::from_int(6);
/// Clear ground between one regiment and the next in the file, in tiles.
const GAP: Fx = Fx::from_ratio(1, 4);
/// How far before the mouth the front rank is when the block has narrowed.
const NARROW: Fx = Fx::from_int(3);
/// How squarely one out of it faces away from it to be coming from it (as
/// a cosine).
const OUTWARD: Fx = Fx::from_ratio(4, 5);
/// Room kept between the outermost soldiers' middles and the edge of the
/// deck, and of a half of it.
const EDGE: Fx = Fx::from_ratio(1, 5);
const LANE_EDGE: Fx = Fx::from_ratio(3, 10);
/// The narrowest passage (half its width) two can pass on side by side.
const TWO_WAY: Fx = Fx::from_ratio(3, 2);
/// How many ticks a regiment takes to close its ranks up, and the share of
/// the room between them, in percent, that goes when it has.
pub(crate) const CLOSED: u8 = 8;
const CLOSER: i32 = 40;
/// How far past the deck's edge a way may cut its end and still go in.
const SLACK: Fx = Fx::from_ratio(3, 4);
/// The middle line's points, at the most, and those a way is laid through.
const WAY: usize = 48;

/// The room between ranks `closed` ([`CLOSED`] at most) of the way closed
/// up, `spacing` in open ground.
pub(crate) fn close_up(spacing: Fx, closed: u8) -> Fx {
    let full = i32::from(CLOSED) * 100;
    spacing * (full - i32::from(closed) * CLOSER) / full
}

/// One passage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Passage {
    /// The middle line, mouth to mouth, about a point a tile.
    line: Vec<FxVec2>,
    /// How far along the line each point is.
    cum: Vec<Fx>,
    /// Half the width.
    half: Fx,
    /// The point before each mouth.
    before: [FxVec2; 2],
    /// The points a way through it is laid on, mouth to mouth: the bends
    /// of the line.
    turns: Vec<FxVec2>,
}

impl Passage {
    /// The passage along `line`, `half` a width across. `open`: whether a
    /// straight walk between two points is open.
    fn along(line: Vec<FxVec2>, half: Fx, open: impl Fn(FxVec2, FxVec2) -> bool) -> Option<Self> {
        if line.len() < 2 {
            return None;
        }
        let mut cum = Vec::with_capacity(line.len());
        let mut run = Fx::ZERO;
        cum.push(run);
        for w in line.windows(2) {
            run += (w[1] - w[0]).length();
            cum.push(run);
        }
        let mut turns = Vec::new();
        turns.push(line[0]);
        let mut from = 0;
        for k in 1..line.len() - 1 {
            // Kept where the line on from the last one kept would pass a
            // point between by more than a little.
            let (a, b) = (line[from], line[k + 1]);
            let right = right_of((b - a).normalized());
            let off = |p: &FxVec2| (*p - a).dot(right).abs();
            if line[from + 1..=k]
                .iter()
                .any(|p| off(p) > Fx::from_ratio(1, 4))
            {
                turns.push(line[k]);
                from = k;
            }
        }
        turns.push(line[line.len() - 1]);
        let mut passage = Passage {
            line,
            cum,
            half,
            before: [FxVec2::ZERO; 2],
            turns,
        };
        for end in 0..2 {
            let (mouth, inward) = passage.mouth(end);
            let at = (1..=APPROACH)
                .rev()
                .map(|d| mouth - inward * Fx::from_int(d));
            passage.before[end] = at.into_iter().find(|&p| open(p, mouth))?;
        }
        Some(passage)
    }

    fn length(&self) -> Fx {
        self.cum[self.cum.len() - 1]
    }

    /// The mouth at `end` (0 or 1) and the way in there.
    fn mouth(&self, end: usize) -> (FxVec2, FxVec2) {
        let n = self.line.len();
        let (a, b) = if end == 0 {
            (self.line[0], self.line[1])
        } else {
            (self.line[n - 1], self.line[n - 2])
        };
        (a, (b - a).normalized())
    }

    /// How far along the line `p` is (past the ends, straight on), how far
    /// to its right (going from the first mouth to the second), and the
    /// way the line runs there.
    fn place(&self, p: FxVec2) -> (Fx, Fx, FxVec2) {
        let last = self.line.len() - 2;
        let mut best = (u64::MAX, Fx::ZERO, Fx::ZERO, FxVec2::ZERO);
        for k in 0..=last {
            let len = self.cum[k + 1] - self.cum[k];
            let dir = (self.line[k + 1] - self.line[k]).normalized();
            let mut t = (p - self.line[k]).dot(dir);
            if k > 0 {
                t = t.max(Fx::ZERO);
            }
            if k < last {
                t = t.min(len);
            }
            let d = p - (self.line[k] + dir * t);
            let off = d.length_sq_raw();
            if off < best.0 {
                best = (off, self.cum[k] + t, d.dot(right_of(dir)), dir);
            }
        }
        (best.1, best.2, best.3)
    }

    /// How far along it `p` is, if it is in it.
    fn inside(&self, p: FxVec2) -> Option<Fx> {
        let d = p - self.line[self.line.len() / 2];
        let reach = self.length() + self.half;
        if d.x.abs() > reach || d.y.abs() > reach {
            return None;
        }
        let (at, right, _) = self.place(p);
        (at > Fx::ZERO && at < self.length() && right.abs() < self.half + SLACK).then_some(at)
    }

    /// If `p` is straight out from a mouth: from which, and how far.
    fn just_out(&self, p: FxVec2) -> Option<(usize, Fx)> {
        (0..2).find_map(|end| {
            let (mouth, inward) = self.mouth(end);
            let d = p - mouth;
            if d.x.abs() > ZONE || d.y.abs() > ZONE {
                return None;
            }
            let past = -d.dot(inward);
            (past >= Fx::ZERO && d.dot(right_of(inward)).abs() < self.half + SLACK)
                .then_some((end, past))
        })
    }

    /// Whether the leg from `a` to `b` goes in (`true`) or out at `end`.
    fn passes(&self, end: usize, a: FxVec2, b: FxVec2) -> Option<bool> {
        self.crosses(self.mouth(end), a, b)
    }

    /// Whether the leg from `a` to `b` crosses the line across `at` = (a
    /// point of the middle line, the way there): onward (`true`) or back.
    fn crosses(&self, at: (FxVec2, FxVec2), a: FxVec2, b: FxVec2) -> Option<bool> {
        let (point, onward) = at;
        let (sa, sb) = ((a - point).dot(onward), (b - point).dot(onward));
        if (sa < Fx::ZERO) == (sb < Fx::ZERO) {
            return None;
        }
        let right = right_of(onward);
        let (la, lb) = ((a - point).dot(right), (b - point).dot(right));
        let off = la + (lb - la) * (sa.abs() / (sa.abs() + sb.abs()));
        (off.abs() <= self.half + SLACK).then_some(sa < Fx::ZERO)
    }

    /// Whether the leg from `a` to `b` crosses its middle, where there is
    /// no way round: towards its second mouth (`true`) or its first.
    fn halfway(&self, a: FxVec2, b: FxVec2) -> Option<bool> {
        let k = self.line.len() / 2;
        let run = (self.line[k] - self.line[k - 1]).normalized();
        self.crosses((self.line[k], run), a, b)
    }

    /// Whether a straight walk from `a` to `b` goes in or out of it.
    fn on_way(&self, a: FxVec2, b: FxVec2) -> bool {
        self.halfway(a, b).is_some() || (0..2).any(|end| self.passes(end, a, b).is_some())
    }

    /// Where the way `way` from `from` goes in and where it comes out: the
    /// leg and the end.
    fn ends_of(&self, from: FxVec2, way: &[FxVec2]) -> (Option<Leg>, Option<Leg>) {
        let start = |k: usize| if k == 0 { from } else { way[k - 1] };
        let inside = |p: FxVec2| self.inside(p).is_some();
        // Over its middle: from the last point before that isn't on it to
        // the first after, whatever side of the deck it goes on and off by
        // where that reaches up the bank.
        let over = (0..way.len()).find_map(|k| Some((k, self.halfway(start(k), way[k])?)));
        if let Some((k, onward)) = over {
            let into = (0..=k).rev().find(|&k| !inside(start(k)));
            let out = (k..way.len()).find(|&k| !inside(way[k]));
            let (e, x) = if onward { (0, 1) } else { (1, 0) };
            return (into.map(|k| (k, e)), out.map(|k| (k, x)));
        }
        // From well inside, it comes out at the end it is nearer.
        if let Some(at) = self.inside(from) {
            let left = self.length() - at;
            if at.min(left) > Fx::from_int(APPROACH) {
                let out = (0..way.len()).find(|&k| !inside(way[k]));
                return (None, out.map(|k| (k, usize::from(left < at))));
            }
        }
        let first = (0..way.len()).find_map(|k| {
            (0..2).find_map(|end| Some((k, end, self.passes(end, start(k), way[k])?)))
        });
        match first {
            Some((k, e, true)) => (Some((k, e)), None),
            Some((l, x, false)) => (None, Some((l, x))),
            None => (None, None),
        }
    }

    /// Which of the points a way through it is laid on `p` is, if any.
    fn point(&self, p: FxVec2) -> Option<Point> {
        let n = self.turns.len();
        if let Some(end) = self.before.iter().position(|&b| b == p) {
            return Some(Point::Before(end));
        }
        match self.turns.iter().position(|&t| t == p)? {
            0 => Some(Point::Mouth(0)),
            k if k == n - 1 => Some(Point::Mouth(1)),
            _ => Some(Point::Turn),
        }
    }
}

/// A leg of a way and the end of a passage it goes in or out at.
type Leg = (usize, usize);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Point {
    Before(usize),
    Mouth(usize),
    Turn,
}

/// Whether a straight walk from `a` to `b` goes in or out of a passage: it
/// needs a way laid through it.
pub(crate) fn on_way(passages: &[Passage], a: FxVec2, b: FxVec2) -> bool {
    passages.iter().any(|p| p.on_way(a, b))
}

/// The middle line of the passage `p` is in, or up to [`STAND`] straight
/// out from, if it bends; empty otherwise.
pub(crate) fn winding(passages: &[Passage], p: FxVec2) -> &[FxVec2] {
    let by = |q: &Passage| q.just_out(p).is_some_and(|(_, past)| past < STAND);
    (passages.iter())
        .find(|q| q.turns.len() > 2 && (q.inside(p).is_some() || by(q)))
        .map_or(&[], |q| &q.line)
}

/// Whether `p` is a mouth of one of `passages`.
pub(crate) fn is_mouth(passages: &[Passage], p: FxVec2) -> bool {
    (passages.iter()).any(|q| q.turns[0] == p || q.turns[q.turns.len() - 1] == p)
}

/// Lay the way `out[..n]` from `from` along the middle of every passage it
/// goes through: how many points it has now, and whether they stop short
/// of its end (there was no room for the rest). `open`: whether a straight
/// walk between two points is open.
pub(crate) fn guide(
    passages: &[Passage],
    from: FxVec2,
    out: &mut [FxVec2],
    n: usize,
    open: impl Fn(FxVec2, FxVec2) -> bool,
) -> (usize, bool) {
    let mut way = [FxVec2::ZERO; WAY];
    let mut len = n.min(WAY);
    way[..len].copy_from_slice(&out[..len]);
    let mut changed = false;
    for p in passages {
        let (enter, leave) = p.ends_of(from, &way[..len]);
        if enter.is_none() && leave.is_none() {
            continue;
        }
        let mut next = [FxVec2::ZERO; WAY];
        let mut m = 0;
        let mut push = |q: FxVec2| {
            if m < WAY {
                next[m] = q;
                m += 1;
            }
        };
        let near = Fx::from_int(APPROACH) + Fx::from_ratio(3, 2);
        if let Some((k, e)) = enter {
            let (mouth, inward) = p.mouth(e);
            let mut kept = k;
            while kept > 0 && (way[kept - 1] - mouth).length() < near {
                kept -= 1;
            }
            way[..kept].iter().for_each(|&q| push(q));
            let last = if kept > 0 { way[kept - 1] } else { from };
            // (One already nearer than that goes straight in.)
            let short = (last - mouth).dot(inward) > -Fx::from_int(APPROACH);
            if !short && open(last, p.before[e]) {
                push(p.before[e]);
            }
            push(mouth);
        }
        let turns = p.turns.len();
        if let Some((l, x)) = leave {
            // The turns still before it, on the way to `x`.
            let at = match enter {
                Some((_, e)) => p.cum[p.cum.len() - 1] * e as i32,
                None => p.place(from).0,
            };
            for k in 1..turns - 1 {
                let k = if x == 1 { k } else { turns - 1 - k };
                let arc = p.place(p.turns[k]).0;
                if if x == 1 {
                    arc > at + Fx::ONE
                } else {
                    arc < at - Fx::ONE
                } {
                    push(p.turns[k]);
                }
            }
            let (mouth, _) = p.mouth(x);
            push(mouth);
            let mut k = l;
            while k + 1 < len && (way[k] - mouth).length() < near {
                k += 1;
            }
            if (way[k] - mouth).length() >= near && open(p.before[x], way[k]) {
                push(p.before[x]);
            }
            way[k..len].iter().for_each(|&q| push(q));
        } else if let Some((k, _)) = enter {
            way[k..len].iter().for_each(|&q| push(q));
        }
        (way, len) = (next, m);
        changed = true;
    }
    if !changed {
        return (n, false);
    }
    let kept = len.min(out.len());
    out[..kept].copy_from_slice(&way[..kept]);
    (kept, len > kept)
}

/// What the passages are made of: the tiles of the decks and the
/// footprints of the gates (`[x, y, w, d]`), each in order.
#[derive(Clone, Default)]
pub(crate) struct Built {
    pub(crate) decks: Vec<(i32, i32)>,
    pub(crate) gates: Vec<[i32; 4]>,
}

/// What the ground is to a passage, at a point.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    /// Open, dry ground.
    Open,
    /// Water, a wall or a cliff.
    Shut,
    /// The deck itself.
    Deck,
}

/// The passages `built` makes. `side` tells what is at a point, and `open`
/// whether a straight walk between two points is open.
pub(crate) fn find(
    built: &Built,
    side: impl Fn(FxVec2) -> Side,
    open: impl Fn(FxVec2, FxVec2) -> bool,
) -> Vec<Passage> {
    let mut found = Vec::new();
    let mut left = built.decks.clone();
    let mut tiles = Vec::new();
    while let Some(t) = left.pop() {
        tiles.clear();
        tiles.push(t);
        let mut k = 0;
        while k < tiles.len() {
            let (x, y) = tiles[k];
            k += 1;
            left.retain(|&(a, b)| {
                let joins = (a - x).abs() <= 1 && (b - y).abs() <= 1;
                if joins {
                    tiles.push((a, b));
                }
                !joins
            });
        }
        let points: Vec<FxVec2> = tiles.iter().map(|&(x, y)| middle(x, y)).collect();
        found.extend(deck(&points, &side, &open));
    }
    for &[x, y, w, d] in &built.gates {
        // The way through runs across the wall: its sides are shut and its
        // ends open.
        let mid = FxVec2::new(Fx::from_ratio(2 * x + w, 2), Fx::from_ratio(2 * y + d, 2));
        let ways = [
            (FxVec2::new(Fx::ONE, Fx::ZERO), w, d),
            (FxVec2::new(Fx::ZERO, Fx::ONE), d, w),
        ];
        for (dir, long, wide) in ways {
            let (reach, half) = (Fx::from_ratio(long, 2), Fx::from_ratio(wide, 2));
            let right = right_of(dir);
            let shut = |s: i32| side(mid + right * ((half + Fx::HALF) * s)) == Side::Shut;
            if shut(1) && shut(-1) {
                let line = [mid - dir * reach, mid, mid + dir * reach].to_vec();
                found.extend(Passage::along(line, half, &open));
                break;
            }
        }
    }
    found
}

fn middle(x: i32, y: i32) -> FxVec2 {
    FxVec2::new(Fx::from_ratio(2 * x + 1, 2), Fx::from_ratio(2 * y + 1, 2))
}

/// The passage over the deck whose tiles' middles are `tiles`, along its
/// longer way or, for one wider than long, across it.
fn deck(
    tiles: &[FxVec2],
    side: &impl Fn(FxVec2) -> Side,
    open: &impl Fn(FxVec2, FxVec2) -> bool,
) -> Option<Passage> {
    let furthest = |from: FxVec2| {
        let far = |p: &&FxVec2| ((**p - from).length_sq_raw(), p.x.raw(), p.y.raw());
        tiles.iter().max_by_key(far).copied()
    };
    let a = furthest(tiles[0])?;
    let mut run = (furthest(a)? - a).normalized();
    let mut order: Vec<FxVec2> = tiles.to_vec();
    // From corner to corner first, then from the middle of one end's
    // quarter to the middle of the other's.
    let quarter = tiles.len().div_ceil(4);
    for _ in 0..4 {
        order.sort_unstable_by_key(|p| ((*p - a).dot(run).raw(), p.x.raw(), p.y.raw()));
        let rear = formation::middle_of(order[..quarter].iter().copied());
        let front = formation::middle_of(order[order.len() - quarter..].iter().copied());
        run = (front - rear).normalized();
    }
    let across = right_of(run);
    [run, across]
        .into_iter()
        .find_map(|run| deck_along(tiles, a, run, side, open))
}

fn deck_along(
    tiles: &[FxVec2],
    from: FxVec2,
    run: FxVec2,
    side: &impl Fn(FxVec2) -> Side,
    open: &impl Fn(FxVec2, FxVec2) -> bool,
) -> Option<Passage> {
    if run == FxVec2::ZERO {
        return None;
    }
    // The middle of the tiles in each tile of the way along.
    let along = |p: &FxVec2| (*p - from).dot(run);
    let start = tiles.iter().map(along).min()?;
    let end = tiles.iter().map(along).max()?;
    let steps = ((end - start).ceil_int() + 1).max(1) as usize;
    let mut sums = alloc::vec![(0i64, 0i64, 0i64); steps];
    for p in tiles {
        let k = (along(p) - start + Fx::from_ratio(1, 16)).floor_int() as usize;
        let s = &mut sums[k.min(steps - 1)];
        *s = (
            s.0 + i64::from(p.x.raw()),
            s.1 + i64::from(p.y.raw()),
            s.2 + 1,
        );
    }
    let most = sums.iter().map(|s| s.2).max()?;
    let mut line: Vec<FxVec2> = (sums.iter())
        .filter(|s| s.2 * 2 > most)
        .map(|s| {
            FxVec2::new(
                Fx::from_raw((s.0 / s.2) as i32),
                Fx::from_raw((s.1 / s.2) as i32),
            )
        })
        .collect();
    if line.len() < 2 {
        return None;
    }
    for _ in 0..3 {
        let was = line.clone();
        for k in 1..line.len() - 1 {
            let sum = was[k - 1] + was[k] + was[k] + was[k + 1];
            line[k] = FxVec2::new(sum.x / 4, sum.y / 4);
        }
    }
    let length: Fx = line
        .windows(2)
        .fold(Fx::ONE, |l, w| l + (w[1] - w[0]).length());
    let half = Fx::from_int(tiles.len() as i32) / length / 2;
    // Only as far as its sides are shut: a deck reaches some way up the
    // banks, where it is walked on from anywhere.
    let shut = |k: usize| {
        let (a, b) = (line[k.saturating_sub(1)], line[(k + 1).min(line.len() - 1)]);
        let right = right_of((b - a).normalized());
        let off = half + SLACK;
        [off, -off]
            .iter()
            .any(|&o| side(line[k] + right * o) == Side::Shut)
    };
    let first = (0..line.len()).find(|&k| shut(k))?.saturating_sub(1);
    let last = ((0..line.len()).rev().find(|&k| shut(k))? + 1).min(line.len() - 1);
    Passage::along(line[first..=last].to_vec(), half, open)
}

/// How a regiment goes through a passage this tick.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pass {
    /// Which of [`Nav::passages`], and the end it goes out at.
    which: u16,
    exit: u8,
    /// How far it has to go to the mouth it goes out at (past it when
    /// negative) and to the one it goes in at.
    left: Fx,
    to_mouth: Fx,
    /// Half its depth as it goes through.
    deep: Fx,
    /// How far it is from where it should be across the way: to its right
    /// when positive.
    pub(crate) aside: Fx,
    /// Where its way across is, from the middle: to its right.
    pub(crate) lane: Fx,
    /// Its way through runs along this.
    pub(crate) run: FxVec2,
    /// The most files it goes through in.
    pub(crate) files: u16,
    /// How far it may go before it comes up behind the one before it.
    pub(crate) room: Fx,
    /// About how far from its middle its men stand, and the way it goes
    /// next: for standing beside others on the bank.
    reach: Fx,
    toward: FxVec2,
    /// Whether others come behind it.
    pressed: bool,
}

impl Pass {
    /// Whether it is in the passage, or so near that it goes as it will go
    /// through.
    pub(crate) fn within(&self) -> bool {
        self.to_mouth < Fx::ONE && self.left > Fx::ZERO
    }

    /// Whether it narrows to [`Pass::files`] now.
    pub(crate) fn narrow(&self) -> bool {
        let from = if self.lane > Fx::ZERO { MEET } else { NARROW };
        self.to_mouth < self.deep + from && self.left > -self.deep
    }

    /// How near the turn into the passage it starts to wheel.
    pub(crate) fn wheel(&self) -> Fx {
        if self.to_mouth > Fx::ZERO {
            self.deep
        } else {
            Fx::ZERO
        }
    }

    /// Where it goes on to, from where it is, until its last rank is out
    /// too.
    pub(crate) fn straight_out(&self) -> Option<FxVec2> {
        (self.left <= Fx::ZERO && self.left > -self.deep).then(|| self.run * Fx::from_int(2))
    }

    /// Whether it is on the bank it sets out from, clear of the mouth.
    pub(crate) fn waits_outside(&self) -> bool {
        self.to_mouth > self.deep + Fx::ONE
    }

    /// How far to its right it has to step to leave the way free for those
    /// coming out.
    pub(crate) fn clear(&self) -> Fx {
        if self.lane > Fx::ZERO {
            self.aside.max(Fx::ZERO)
        } else {
            Fx::ZERO
        }
    }

    /// Whether it steps out so as not to hold up those behind it.
    pub(crate) fn hurries(&self) -> bool {
        self.pressed && self.narrow()
    }

    /// Whether it takes its turn with others: near the passage or in it.
    pub(crate) fn turns(&self) -> bool {
        self.to_mouth < QUEUE
    }

    /// Whether it is so near the passage that it minds only those going
    /// through with it.
    pub(crate) fn near(&self) -> bool {
        self.to_mouth < ZONE
    }

    /// Whether `other` goes through the same passage.
    pub(crate) fn shares(&self, other: &Pass) -> bool {
        self.which == other.which
    }
}

/// Each regiment's way through the passage it is at (see [`Pass`]): worked
/// out afresh each tick, not state.
#[derive(Clone, Default)]
pub(crate) struct Filing {
    of: Vec<Option<Pass>>,
    /// Those with a [`Pass`], in slot order.
    list: Vec<u32>,
    /// Those fighting in a passage, who hold up all behind them: which
    /// passage, how far along it, half their depth and their slot.
    fighting: Vec<(u16, Fx, Fx, u32)>,
}

impl Filing {
    pub(crate) fn of(&self, i: usize) -> Option<&Pass> {
        self.of.get(i)?.as_ref()
    }

    /// Work out who goes through which passage, and in what turn.
    pub(crate) fn tell_off(
        &mut self,
        regs: &Regiments,
        units: &[UnitStats],
        stances: &Stances,
        nav: &Nav,
    ) {
        for &i in &self.list {
            self.of[i as usize] = None;
        }
        self.list.clear();
        self.fighting.clear();
        let passages = nav.passages();
        if passages.is_empty() {
            return;
        }
        self.of.resize(regs.alive.len(), None);
        for i in 0..regs.alive.len() {
            if !regs.alive[i] || regs.on_wall[i] || regs.morale_state[i].broken() {
                continue;
            }
            if regs.engaged[i].is_some() {
                let here = regs.position[i];
                self.fighting
                    .extend(passages.iter().enumerate().filter_map(|(k, p)| {
                        let at = p.inside(here)?;
                        Some((
                            k as u16,
                            at,
                            half_depth(regs, units, i, regs.files[i]),
                            i as u32,
                        ))
                    }));
                continue;
            }
            if let Some(pass) = pass_of(regs, units, nav, passages, i).filter(Pass::turns) {
                self.of[i] = Some(pass);
                self.list.push(i as u32);
            }
        }
        for n in 0..self.list.len() {
            let i = self.list[n] as usize;
            let Some(mut me) = self.of[i] else { continue };
            let friend = |j: usize| !regs.fights(stances, i, j);
            for &(which, at, deep, j) in &self.fighting {
                let p = &passages[usize::from(which)];
                let left = if me.exit == 1 { p.length() - at } else { at };
                if which == me.which && me.near() && left < me.left && friend(j as usize) {
                    me.room = me.room.min(me.left - left - me.deep - deep - GAP);
                }
            }
            let mut met = false;
            for &j in &self.list {
                let j = j as usize;
                let Some(them) = self.of[j].filter(|t| j != i && t.which == me.which) else {
                    continue;
                };
                if !friend(j) {
                    continue;
                }
                if them.exit != me.exit {
                    met |= them.to_mouth < MEET && them.left > -them.deep;
                    continue;
                }
                let before = (them.left, j) < (me.left, i);
                me.pressed |= !before && them.near();
                if before && me.to_mouth > STAND && them.to_mouth > STAND {
                    // Both still on the bank: no nearer than beside it.
                    let d = regs.position[j] - regs.position[i];
                    let reach = (me.reach + them.reach).raw() as u64;
                    if d.length_sq_raw() < reach * reach && d.dot(me.toward) > Fx::ZERO {
                        me.room = me.room.min(Fx::ZERO);
                    }
                }
                if before && me.near() {
                    me.room = me.room.min(me.left - them.left - me.deep - them.deep - GAP);
                }
            }
            let p = &passages[usize::from(me.which)];
            if met && me.to_mouth < MEET && p.half >= TWO_WAY {
                me.lane = p.half / 2;
                me.aside += me.lane;
                me.files = files_in(regs, units, i, me.lane - LANE_EDGE);
            }
            self.of[i] = Some(me);
        }
    }
}

/// How many files of regiment `i` have their outermost men within `out` of
/// the middle.
fn files_in(regs: &Regiments, units: &[UnitStats], i: usize, out: Fx) -> u16 {
    let (fs, _) = units[usize::from(regs.unit[i])].spacing(regs.formation[i]);
    let most = regs.frontage[i].clamp(1, regs.models[i].max(1));
    let fit = (out * 2).max(Fx::ZERO).raw() / fs.raw().max(1) + 1;
    fit.clamp(1, i32::from(most)) as u16
}

/// Half the depth of regiment `i` in `files` files.
fn half_depth(regs: &Regiments, units: &[UnitStats], i: usize, files: u16) -> Fx {
    let stats = &units[usize::from(regs.unit[i])];
    stats
        .block_size_in(regs.formation[i], files, regs.models[i])
        .1
        / 2
}

fn pass_of(
    regs: &Regiments,
    units: &[UnitStats],
    nav: &Nav,
    passages: &[Passage],
    i: usize,
) -> Option<Pass> {
    let here = regs.position[i];
    let deep = |files: u16| half_depth(regs, units, i, files);
    let pass = |which: usize, exit: usize, left: Fx| {
        let p = &passages[which];
        let files = files_in(regs, units, i, p.half - EDGE);
        let (_, right, run) = p.place(here);
        let (right, run) = if exit == 1 {
            (right, run)
        } else {
            (-right, FxVec2::ZERO - run)
        };
        Pass {
            which: which as u16,
            exit: exit as u8,
            left,
            to_mouth: left - p.length(),
            deep: close_up(deep(files.min(regs.files[i])), CLOSED),
            aside: -right,
            lane: Fx::ZERO,
            run,
            files,
            room: Fx::MAX,
            reach: {
                let (w, d) = units[usize::from(regs.unit[i])].block_size_in(
                    regs.formation[i],
                    regs.files[i],
                    regs.models[i],
                );
                (w + d) / 4
            },
            toward: regs.facing[i].to_vec(),
            pressed: false,
        }
    };
    let target = regs.target[i]?;
    let way = nav.waypoints(i);
    // The next point of a passage on its way, and how far off it is.
    let mut from = (here, Fx::ZERO);
    let first = way.iter().enumerate().find_map(|(n, &q)| {
        from = (q, from.1 + (q - from.0).length());
        (passages.iter().enumerate()).find_map(|(k, p)| Some((n, k, p.point(q)?)))
    });
    if first.is_none_or(|(n, ..)| n > 0)
        // Its way through is behind it, but its last ranks may not be.
        && let Some((which, exit, past)) = (passages.iter().enumerate())
            .find_map(|(k, p)| p.just_out(here).map(|(exit, past)| (k, exit, past)))
    {
        let pass = pass(which, exit, -past);
        let on = |v: FxVec2| v.normalized().dot(pass.run) > OUTWARD;
        let far = (target - here).dot(pass.run) > Fx::ZERO || (target - here).length() > pass.deep;
        if past < pass.deep && far && on(regs.facing[i].to_vec()) {
            return Some(pass);
        }
    }
    let (n, which, first) = first?;
    let rest = &way[n + 1..];
    let p = &passages[which];
    let mut walked = from.1;
    let mut last = (from.0, first);
    let mut mouth = matches!(first, Point::Mouth(_)).then_some((first, walked));
    for &q in rest {
        let Some(point) = p.point(q) else { break };
        walked += (q - last.0).length();
        last = (q, point);
        if matches!(point, Point::Mouth(_)) {
            mouth = Some((point, walked));
        }
    }
    let (at, ..) = p.place(here);
    let inside = p.inside(here).is_some();
    match (mouth, last.1) {
        // Out already, or as good as.
        (None, Point::Before(x)) => {
            let past = if x == 1 { p.length() - at } else { at };
            Some(pass(which, x, past.min(Fx::ZERO)))
        }
        (Some((Point::Mouth(m), far)), end) => {
            // Bound for a place on the deck, it goes in at the last mouth
            // on its way.
            let stops = !inside
                && end == Point::Mouth(m)
                && first != Point::Mouth(1 - m)
                && !way.iter().any(|&q| p.point(q) == Some(Point::Mouth(1 - m)));
            if stops {
                Some(pass(which, 1 - m, far + p.length()))
            } else {
                Some(pass(which, m, far))
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i32, y: i32) -> FxVec2 {
        FxVec2::new(Fx::from_int(x), Fx::from_int(y))
    }

    /// A deck 4 wide across a river in columns 10 to 21, which bows out 3
    /// tiles to the south; from bank to bank.
    fn bent() -> Vec<Passage> {
        let bow = |x: i32| (12 * (x - 7) * (24 - x) + 144) / 289;
        let decks: Vec<(i32, i32)> = (7..=24)
            .flat_map(|x| (0..4).map(move |y| (x, 20 + bow(x) + y)))
            .collect();
        let built = Built {
            decks: decks.clone(),
            gates: Vec::new(),
        };
        let side = |p: FxVec2| {
            let tile = (p.x.floor_int(), p.y.floor_int());
            if decks.contains(&tile) {
                Side::Deck
            } else if (10..22).contains(&tile.0) {
                Side::Shut
            } else {
                Side::Open
            }
        };
        find(&built, side, |_, _| true)
    }

    fn laid(passages: &[Passage], from: FxVec2, way: &[FxVec2]) -> Vec<FxVec2> {
        let mut out = [FxVec2::ZERO; 24];
        out[..way.len()].copy_from_slice(way);
        let (n, cut) = guide(passages, from, &mut out, way.len(), |_, _| true);
        assert!(!cut);
        out[..n].to_vec()
    }

    #[test]
    fn a_way_over_a_bent_bridge_goes_in_and_out_at_its_mouths() {
        let passages = bent();
        let [p] = &passages[..] else {
            panic!("one bridge, {} passages", passages.len())
        };
        assert!(p.turns.len() > 2, "it bends");
        let mouths = [p.turns[0], p.turns[p.turns.len() - 1]];
        // Onto the deck and off it over its south side on the bank, as the
        // shortest way goes, and by a straight walk.
        let ways: [&[FxVec2]; 2] = [&[at(10, 23), at(22, 24), at(40, 40)], &[at(40, 23)]];
        for way in ways {
            let out = laid(&passages, at(0, 30), way);
            assert!(out.contains(&mouths[0]), "{out:?}");
            assert!(out.contains(&mouths[1]), "{out:?}");
            assert_eq!(out.last(), way.last());
        }
        // From the middle of it, out at the end it is going to.
        let out = laid(&passages, at(16, 25), &[at(30, 23)]);
        assert!(out.contains(&mouths[1]) && !out.contains(&mouths[0]));
    }

    #[test]
    fn a_way_along_the_bank_is_left_alone() {
        let passages = bent();
        let way = [at(4, 40)];
        assert_eq!(laid(&passages, at(4, 5), &way), way);
    }

    #[test]
    fn ranks_close_up_and_open_again() {
        let full = Fx::from_int(1);
        assert_eq!(close_up(full, 0), full);
        assert_eq!(close_up(full, CLOSED), Fx::from_ratio(3, 5));
    }
}
