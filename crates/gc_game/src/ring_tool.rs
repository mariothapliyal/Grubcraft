//! The ring tool's plain logic (docs/26-fortifications.md, "Drawn walls";
//! `wall_tool` has the clicks and the ghost). A ring is a closed loop of
//! corners; each side of it is a straight wall, cut into orders the
//! simulation takes (at most `MAX_WALL_TILES` tiles each), and cut around
//! rough ground, so a ring leans on a cliff instead of failing at it. None of
//! this knows the world: the check of a line is passed in. It also picks
//! where gates and towers would suit a ring ([`gate_spots`], [`tower_spots`]).

use std::collections::HashSet;

use gc_sim::walls::{MAX_WALL_TILES, WallTile};
use gc_sim::{BuildingId, Command, Refusal, RegimentHandle};
use glam::Vec2;

pub type Tile = (i32, i32);

/// The straight sides of the ring through `points`, the last back to the
/// first. A side whose ends are the same tile is left out; a lone corner is
/// one tile.
pub fn ring_segments(points: &[Tile]) -> Vec<(Tile, Tile)> {
    let n = points.len();
    let mut sides: Vec<(Tile, Tile)> = match n {
        0 => Vec::new(),
        1 | 2 => points.windows(2).map(|w| (w[0], w[1])).collect(),
        _ => (0..n).map(|i| (points[i], points[(i + 1) % n])).collect(),
    };
    sides.retain(|(a, b)| a != b);
    if sides.is_empty()
        && let Some(&p) = points.first()
    {
        sides.push((p, p));
    }
    sides
}

/// The pieces a straight side from `a` to `b` is cut into so no order
/// covers more than `MAX_WALL_TILES` tiles. Pieces share the tile they meet
/// on, and the first starts on `a` and the last ends on `b`.
pub fn split_segment(a: Tile, b: Tile) -> Vec<(Tile, Tile)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let steps = dx.abs().max(dy.abs());
    let most = MAX_WALL_TILES as i32 - 1;
    if steps <= most {
        return vec![(a, b)];
    }
    let n = (steps + most - 1) / most;
    let at = |k: i32| -> Tile {
        let part = |d: i32| (d as f32 * k as f32 / n as f32).round() as i32;
        (a.0 + part(dx), a.1 + part(dy))
    };
    (0..n).map(|k| (at(k), at(k + 1))).collect()
}

/// The pieces of a line's `tiles` (with whether each is refused for rough
/// ground) that are left once the rough tiles are cut out: the first and
/// last tile of each unbroken run.
pub fn cut_around(tiles: &[(Tile, bool)]) -> Vec<(Tile, Tile)> {
    let mut out = Vec::new();
    let mut run: Option<(Tile, Tile)> = None;
    for &(tile, rough) in tiles {
        match (rough, run) {
            (false, None) => run = Some((tile, tile)),
            (false, Some((first, _))) => run = Some((first, tile)),
            (true, Some(done)) => {
                out.push(done);
                run = None;
            }
            (true, None) => {}
        }
    }
    out.extend(run);
    out
}

/// One order's worth of a ring: a straight line and what the check made of
/// it.
#[derive(Clone, Debug)]
pub struct Piece {
    pub line: [i32; 4],
    pub plan: Result<Vec<WallTile>, Refusal>,
    /// Whether its tiles under trees or soldiers wait for their ground: a
    /// worker's wall or a blueprint (a grown wall's are left out).
    pub waits: bool,
}

impl Piece {
    /// Whether tile `t` of it goes up, now or once its ground is free
    /// (see [`gc_sim::walls::passing`]).
    fn goes(&self, t: &WallTile) -> bool {
        t.fits.is_ok() || (self.waits && t.fits.is_err_and(gc_sim::walls::passing))
    }

    /// Whether the order for it would go through: some tile of it goes
    /// up; the rest of it is left out, as of any drawn line.
    pub fn sendable(&self) -> bool {
        matches!(&self.plan, Ok(p) if p.iter().any(|t| self.goes(t)))
    }

    /// Whether it is left out for a reason (it shows red).
    pub fn red(&self) -> bool {
        !self.sendable() && self.why().is_some()
    }

    /// The first reason it can't go, if it can't.
    pub fn why(&self) -> Option<Refusal> {
        match &self.plan {
            Ok(p) => p.iter().find_map(|t| t.fits.err()),
            Err(why) => Some(*why),
        }
    }
}

/// Whether tile `t` of a checked line was refused only for rough ground.
fn rough(t: &WallTile) -> bool {
    t.fits == Err(Refusal::Rough)
}

/// All the pieces of the ring through `points`: each side cut to the most
/// tiles an order takes, and cut around the tiles `check` finds rough. A
/// piece that `check` refuses for another reason is kept (it shows red, and
/// is not sent).
pub fn ring_pieces(
    points: &[Tile],
    check: &dyn Fn(Tile, Tile) -> Result<Vec<WallTile>, Refusal>,
    waits: bool,
) -> Vec<Piece> {
    let mut out = Vec::new();
    for (a, b) in ring_segments(points) {
        for (from, to) in split_segment(a, b) {
            let probe = check(from, to);
            let cuts = match &probe {
                Ok(tiles) if tiles.iter().any(rough) => {
                    let marked: Vec<_> = tiles.iter().map(|t| (t.tile, rough(t))).collect();
                    cut_around(&marked)
                }
                _ => vec![(from, to)],
            };
            for (f, t) in cuts {
                let plan = if (f, t) == (from, to) {
                    probe.clone()
                } else {
                    check(f, t)
                };
                out.push(Piece {
                    line: [f.0, f.1, t.0, t.1],
                    plan,
                    waits,
                });
            }
        }
    }
    out
}

/// The tiles the pieces would lay at once, each once (pieces share their
/// corners); with `waiting`, those that wait for their ground too.
pub fn laid_tiles(pieces: &[Piece], waiting: bool) -> HashSet<Tile> {
    let mut out = HashSet::new();
    for p in pieces {
        for t in p.plan.iter().flatten() {
            if t.fits.is_ok() || (waiting && p.goes(t)) {
                out.insert(t.tile);
            }
        }
    }
    out
}

/// The orders for a ring: one per sendable piece, in order. A drawn wall
/// names `worker` (every order the same one); a blueprint names none.
pub fn ring_commands(
    pieces: &[Piece],
    building: BuildingId,
    blueprint: bool,
    worker: Option<RegimentHandle>,
) -> Vec<Command> {
    pieces
        .iter()
        .filter(|p| p.sendable())
        .map(|p| {
            let [x0, y0, x1, y1] = p.line.map(|v| v as i16);
            let (from, to) = ((x0, y0), (x1, y1));
            if blueprint {
                Command::PlanWall { building, from, to }
            } else {
                Command::BuildWall {
                    regiment: worker,
                    building,
                    from,
                    to,
                }
            }
        })
        .collect()
}

/// Where the straight run from `a` to `b` meets the one from `c` to `d`.
pub fn crossing(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> Option<Vec2> {
    let (r, s) = (b - a, d - c);
    let denom = r.perp_dot(s);
    if denom.abs() < 1e-6 {
        return None;
    }
    let t = (c - a).perp_dot(s) / denom;
    let u = (c - a).perp_dot(r) / denom;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then(|| a + r * t)
}

/// A gate the ring suggests: the wall tile it is centred on, and the turn
/// that runs it along the wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GateSpot {
    pub tile: Tile,
    pub turn: u8,
}

fn centre(t: Tile) -> Vec2 {
    Vec2::new(t.0 as f32 + 0.5, t.1 as f32 + 0.5)
}

/// The tiles of the ring through `corners`, in order round it, each once
/// where its sides meet.
pub fn ring_loop(corners: &[Tile]) -> Vec<Tile> {
    let mut out: Vec<Tile> = Vec::new();
    for (a, b) in ring_segments(corners) {
        for (from, to) in split_segment(a, b) {
            let mut tiles = gc_sim::walls::wall_tiles(from, to).unwrap_or_default();
            if tiles.first() != Some(&from) {
                tiles.reverse();
            }
            for t in tiles {
                if out.last() != Some(&t) {
                    out.push(t);
                }
            }
        }
    }
    if out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    out
}

/// The straight stretches of the closed loop `ring` along a row or column
/// (`true` for a row), of tiles that are in `walls` and are no corner.
pub fn straight_runs(
    ring: &[Tile],
    corners: &[Tile],
    walls: &HashSet<Tile>,
) -> Vec<(Vec<Tile>, bool)> {
    let n = ring.len();
    if n < 2 {
        return Vec::new();
    }
    // Which way the step from tile `i` goes: along a row, a column, or
    // neither.
    let step = |i: usize| {
        let (a, b) = (ring[i % n], ring[(i + 1) % n]);
        match (b.0 - a.0, b.1 - a.1) {
            (-1 | 1, 0) => Some(true),
            (0, -1 | 1) => Some(false),
            _ => None,
        }
    };
    // Begin where the way changes, so no stretch is cut at the loop's seam.
    let start = (0..n).find(|&i| step(i + n - 1) != step(i)).unwrap_or(0);
    let mut out = Vec::new();
    let mut k = 0;
    while k < n {
        let way = step(start + k);
        let mut end = k + 1;
        while end < n && step(start + end) == way {
            end += 1;
        }
        if let Some(along_x) = way {
            let mut run = Vec::new();
            for i in k..=end {
                let t = ring[(start + i) % n];
                if walls.contains(&t) && !corners.contains(&t) {
                    run.push(t);
                } else if !run.is_empty() {
                    out.push((std::mem::take(&mut run), along_x));
                }
            }
            if !run.is_empty() {
                out.push((run, along_x));
            }
        }
        k = end;
    }
    out
}

/// Where the straight run from `from` to `to` first crosses the loop.
fn crosses(ring: &[Tile], from: Vec2, to: Vec2) -> Option<Vec2> {
    let n = ring.len();
    (0..n)
        .filter_map(|i| crossing(from, to, centre(ring[i]), centre(ring[(i + 1) % n])))
        .min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))
}

/// Gates for a ring are this far apart at least, in tiles.
const GATES_APART: f32 = 8.0;

/// What a ring's gates are picked from.
pub struct GateAsk<'a> {
    /// The loop's tiles in order, and its corners.
    pub ring: &'a [Tile],
    pub corners: &'a [Tile],
    /// The tiles the wall will lay.
    pub walls: &'a HashSet<Tile>,
    /// The straight runs from a hall to what its workers work, the nearest
    /// first.
    pub routes: &'a [(Vec2, Vec2)],
    /// The nearest bridge or ford, else the middle of the map: the side
    /// facing it gets a gate when no route crosses the ring.
    pub facing: Vec2,
    /// The gate's long side, in tiles, and whether it runs along x when not
    /// turned.
    pub long: usize,
    pub long_along_x: bool,
}

/// One or two places for a gate on a ring, each on a straight stretch long
/// enough for it: where the workers' routes cross, else on the side facing
/// [`GateAsk::facing`]. None only if no stretch is long enough.
pub fn gate_spots(ask: &GateAsk) -> Vec<GateSpot> {
    let long = ask.long.max(1);
    // Every place a gate fits: its middle tile, its stretch and its turn.
    let mut fits: Vec<(Tile, usize, u8)> = Vec::new();
    for (k, (run, along_x)) in straight_runs(ask.ring, ask.corners, ask.walls)
        .iter()
        .enumerate()
    {
        let turn = u8::from(*along_x != ask.long_along_x);
        fits.extend(run.windows(long).map(|w| (w[long / 2], k, turn)));
    }
    let nearest = |at: Vec2, taken: &[(Tile, usize, u8)]| {
        (fits.iter())
            .filter(|f| {
                taken
                    .iter()
                    .all(|g| g.1 != f.1 && centre(g.0).distance(centre(f.0)) >= GATES_APART)
            })
            .min_by(|a, b| {
                (centre(a.0).distance(at))
                    .total_cmp(&centre(b.0).distance(at))
                    .then(a.0.cmp(&b.0))
            })
            .copied()
    };
    let mut out: Vec<(Tile, usize, u8)> = Vec::new();
    for &(from, to) in ask.routes {
        if out.len() == 2 {
            break;
        }
        let Some(at) = crosses(ask.ring, from, to) else {
            continue;
        };
        // A second route through a side that has a gate takes that gate.
        let served = out.iter().any(|g| centre(g.0).distance(at) < GATES_APART);
        if !served && let Some(spot) = nearest(at, &out) {
            out.push(spot);
        }
    }
    if out.is_empty() && !ask.ring.is_empty() {
        let middle = ask.ring.iter().map(|&t| centre(t)).sum::<Vec2>() / ask.ring.len() as f32;
        let far = middle + (ask.facing - middle).normalize_or(Vec2::Y) * 10_000.0;
        let at = crosses(ask.ring, middle, far).unwrap_or(ask.facing);
        out.extend(nearest(at, &[]));
    }
    out.into_iter()
        .map(|(tile, _, turn)| GateSpot { tile, turn })
        .collect()
}

/// Whether the point `p` is inside the loop through the tiles of `ring`.
fn inside(ring: &[Tile], p: Vec2) -> bool {
    let n = ring.len();
    let mut odd = false;
    for i in 0..n {
        let (a, b) = (centre(ring[i]), centre(ring[(i + 1) % n]));
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            odd = !odd;
        }
    }
    odd
}

/// What a ring's towers are picked from.
pub struct TowerAsk<'a> {
    pub ring: &'a [Tile],
    pub corners: &'a [Tile],
    /// The wall tiles that still need a tower in range.
    pub bare: &'a [Tile],
    /// The gates suggested, as their tiles: towers keep a tile clear.
    pub gates: &'a [Tile],
    pub range: f32,
    /// The tower's footprint, tiles across and deep.
    pub size: (i32, i32),
}

/// The north-west tiles of towers just inside a ring, so every tile of
/// [`TowerAsk::bare`] is in range of one: at corners first, each the one
/// that covers the most that is still bare. `fits` says whether a footprint
/// `[x, y, w, d]` can be built.
pub fn tower_spots(ask: &TowerAsk, fits: &dyn Fn([i32; 4]) -> bool) -> Vec<Tile> {
    let (w, d) = ask.size;
    let walls: HashSet<Tile> = ask.ring.iter().copied().collect();
    let middle = |t: Tile| Vec2::new(t.0 as f32 + w as f32 / 2.0, t.1 as f32 + d as f32 / 2.0);
    let holds =
        |[x, y, w, d]: [i32; 4], t: &Tile| (x..x + w).contains(&t.0) && (y..y + d).contains(&t.1);
    // The places touching the wall from inside, round `at`.
    let places = |at: &[Tile]| {
        let mut seen = HashSet::new();
        let mut out: Vec<(Tile, f32)> = Vec::new();
        for &t in at {
            for y in t.1 - d..=t.1 + 1 {
                for x in t.0 - w..=t.0 + 1 {
                    let clear = |r: [i32; 4], tiles: &HashSet<Tile>| {
                        (r[1]..r[1] + r[3])
                            .all(|y| (r[0]..r[0] + r[2]).all(|x| !tiles.contains(&(x, y))))
                    };
                    if seen.insert((x, y))
                        && clear([x, y, w, d], &walls)
                        && inside(ask.ring, middle((x, y)))
                        && !ask
                            .gates
                            .iter()
                            .any(|g| holds([x - 1, y - 1, w + 2, d + 2], g))
                    {
                        out.push(((x, y), middle((x, y)).distance(centre(t))));
                    }
                }
            }
        }
        out
    };
    let reaches = |p: Tile, t: Tile| middle(p).distance(centre(t)) <= ask.range;
    let apart = |a: Tile, b: Tile| (a.0 - b.0).abs() >= w || (a.1 - b.1).abs() >= d;
    let mut bare: Vec<Tile> = ask.bare.to_vec();
    let mut out: Vec<Tile> = Vec::new();
    for places in [places(ask.corners), places(ask.ring)] {
        while !bare.is_empty() {
            let mut best: Option<(usize, f32, Tile)> = None;
            for &(p, off) in &places {
                if out.iter().any(|&o| !apart(o, p)) {
                    continue;
                }
                let n = bare.iter().filter(|&&t| reaches(p, t)).count();
                let better = best.is_none_or(|(m, far, _)| n > m || (n == m && off < far));
                if n > 0 && better && fits([p.0, p.1, w, d]) {
                    best = Some((n, off, p));
                }
            }
            let Some((_, _, p)) = best else {
                break;
            };
            bare.retain(|&t| !reaches(p, t));
            out.push(p);
        }
    }
    // Drop any tower the others make needless, the last picked first.
    for k in (0..out.len()).rev() {
        let needless = (ask.bare.iter())
            .filter(|&&t| reaches(out[k], t))
            .all(|&t| (0..out.len()).any(|j| j != k && reaches(out[j], t)));
        if needless {
            out.remove(k);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_sim::walls::wall_tiles;

    /// A check that finds every tile open, except those `bad` marks with
    /// the refusal given.
    fn check_with(
        bad: Vec<(Tile, Refusal)>,
    ) -> impl Fn(Tile, Tile) -> Result<Vec<WallTile>, Refusal> {
        move |a, b| {
            let tiles = wall_tiles(a, b).ok_or(Refusal::Unknown)?;
            Ok(tiles
                .into_iter()
                .map(|tile| WallTile {
                    tile,
                    fits: match bad.iter().find(|(t, _)| *t == tile) {
                        Some(&(_, why)) => Err(why),
                        None => Ok(()),
                    },
                })
                .collect())
        }
    }

    #[test]
    fn a_ring_closes_from_the_last_corner_to_the_first() {
        let sides = ring_segments(&[(0, 0), (10, 0), (10, 10), (0, 10)]);
        assert_eq!(
            sides,
            [
                ((0, 0), (10, 0)),
                ((10, 0), (10, 10)),
                ((10, 10), (0, 10)),
                ((0, 10), (0, 0)),
            ]
        );
        // Three corners are a triangle.
        let tri = ring_segments(&[(0, 0), (8, 0), (4, 6)]);
        assert_eq!(tri.len(), 3);
        assert_eq!(tri[2], ((4, 6), (0, 0)));
    }

    #[test]
    fn a_line_or_a_lone_corner_is_not_doubled_back() {
        assert!(ring_segments(&[]).is_empty());
        assert_eq!(ring_segments(&[(3, 4)]), [((3, 4), (3, 4))]);
        assert_eq!(ring_segments(&[(3, 4), (9, 4)]), [((3, 4), (9, 4))]);
        // A corner clicked twice adds no side.
        assert_eq!(
            ring_segments(&[(0, 0), (5, 0), (5, 0), (5, 5)]),
            [((0, 0), (5, 0)), ((5, 0), (5, 5)), ((5, 5), (0, 0))]
        );
    }

    #[test]
    fn a_short_side_is_one_piece() {
        assert_eq!(split_segment((2, 2), (33, 2)), [((2, 2), (33, 2))]);
        assert_eq!(split_segment((2, 2), (2, 2)), [((2, 2), (2, 2))]);
    }

    #[test]
    fn a_long_side_is_cut_into_pieces_of_at_most_the_most_tiles() {
        for (a, b) in [
            ((0, 0), (32, 0)),
            ((0, 0), (100, 0)),
            ((50, 50), (50, -40)),
            ((10, 10), (170, 90)),
            ((100, 100), (3, 61)),
            ((0, 0), (500, 499)),
        ] {
            let pieces = split_segment(a, b);
            assert_eq!(pieces.first().unwrap().0, a, "{a:?} {b:?}");
            assert_eq!(pieces.last().unwrap().1, b, "{a:?} {b:?}");
            for w in pieces.windows(2) {
                assert_eq!(w[0].1, w[1].0, "pieces meet on a tile");
            }
            for &(f, t) in &pieces {
                let tiles = wall_tiles(f, t).expect("within the most tiles");
                assert!(tiles.len() <= MAX_WALL_TILES, "{f:?} {t:?}");
            }
        }
        // 100 tiles across: four pieces, none over 32 tiles.
        assert_eq!(split_segment((0, 0), (99, 0)).len(), 4);
    }

    #[test]
    fn a_ring_of_long_sides_orders_only_pieces_the_sim_takes() {
        let ring = [(0, 0), (90, 0), (90, 70)];
        let pieces = ring_pieces(&ring, &check_with(vec![]), true);
        assert!(pieces.iter().all(Piece::sendable));
        let cmds = ring_commands(&pieces, 7, true, None);
        assert_eq!(cmds.len(), pieces.len());
        for c in &cmds {
            let Command::PlanWall { from, to, .. } = *c else {
                panic!("{c:?}");
            };
            let tiles = wall_tiles(
                (i32::from(from.0), i32::from(from.1)),
                (i32::from(to.0), i32::from(to.1)),
            );
            assert!(tiles.is_some());
        }
        // The last piece comes back to the first corner.
        let Command::PlanWall { to, .. } = *cmds.last().unwrap() else {
            panic!()
        };
        assert_eq!(to, (0, 0));
    }

    #[test]
    fn rough_ground_is_cut_out_and_the_rest_kept() {
        // A flat side from 0 to 20 with rough ground at 8..=11.
        let bad: Vec<_> = (8..=11).map(|x| ((x, 0), Refusal::Rough)).collect();
        let pieces = ring_pieces(&[(0, 0), (20, 0)], &check_with(bad), true);
        let lines: Vec<_> = pieces.iter().map(|p| p.line).collect();
        assert_eq!(lines, [[0, 0, 7, 0], [12, 0, 20, 0]]);
        assert!(pieces.iter().all(Piece::sendable));
        // None of the cut tiles is laid.
        let laid = laid_tiles(&pieces, false);
        assert!(!laid.contains(&(9, 0)));
        assert!(laid.contains(&(7, 0)) && laid.contains(&(12, 0)));
    }

    #[test]
    fn rough_ground_at_the_end_of_a_side_leaves_a_shorter_piece() {
        let bad: Vec<_> = (0..=3).map(|x| ((x, 5), Refusal::Rough)).collect();
        let pieces = ring_pieces(&[(0, 5), (10, 5)], &check_with(bad), true);
        let lines: Vec<_> = pieces.iter().map(|p| p.line).collect();
        assert_eq!(lines, [[4, 5, 10, 5]]);
    }

    #[test]
    fn a_side_that_is_all_rough_gives_no_piece() {
        let bad: Vec<_> = (0..=10).map(|x| ((x, 0), Refusal::Rough)).collect();
        assert!(ring_pieces(&[(0, 0), (10, 0)], &check_with(bad), true).is_empty());
    }

    #[test]
    fn rough_ground_in_a_long_side_is_cut_in_its_piece() {
        // 100 across, rough at 40..=44, which falls in the second piece.
        let bad: Vec<_> = (40..=44).map(|x| ((x, 0), Refusal::Rough)).collect();
        let pieces = ring_pieces(&[(0, 0), (99, 0)], &check_with(bad), true);
        assert!(pieces.iter().all(Piece::sendable));
        let laid = laid_tiles(&pieces, false);
        for x in 0..=99 {
            assert_eq!(laid.contains(&(x, 0)), !(40..=44).contains(&x), "{x}");
        }
        assert!(
            pieces
                .iter()
                .all(|p| { wall_tiles((p.line[0], p.line[1]), (p.line[2], p.line[3])).is_some() })
        );
    }

    #[test]
    fn a_piece_goes_but_for_the_tiles_that_never_fit() {
        let bad = vec![((5, 0), Refusal::Built), ((15, 0), Refusal::Rough)];
        let pieces = ring_pieces(&[(0, 0), (20, 0)], &check_with(bad), true);
        // The rough tile is cut round; the built one stays in its piece,
        // which goes up without it, as any drawn line does.
        assert_eq!(pieces.len(), 2);
        assert!(pieces.iter().all(Piece::sendable));
        assert_eq!(pieces[0].why(), Some(Refusal::Built));
        let laid = laid_tiles(&pieces, false);
        assert!(laid.contains(&(4, 0)) && !laid.contains(&(5, 0)));
        assert_eq!(ring_commands(&pieces, 3, false, None).len(), 2);
    }

    #[test]
    fn a_piece_under_trees_goes_only_if_its_wall_waits_for_them() {
        let bad: Vec<_> = (0..=10).map(|x| ((x, 0), Refusal::Overgrown)).collect();
        let waits = ring_pieces(&[(0, 0), (10, 0)], &check_with(bad.clone()), true);
        assert!(waits[0].sendable());
        assert!(laid_tiles(&waits, false).is_empty());
        assert_eq!(laid_tiles(&waits, true).len(), 11);
        // A wall that grows on its own leaves them out: red, and not sent.
        let grown = ring_pieces(&[(0, 0), (10, 0)], &check_with(bad), false);
        assert!(!grown[0].sendable() && grown[0].red());
        assert!(ring_commands(&grown, 3, false, None).is_empty());
    }

    #[test]
    fn a_side_the_check_refuses_whole_is_not_sent() {
        let refuse = |_: Tile, _: Tile| Err(Refusal::Tier);
        let pieces = ring_pieces(&[(0, 0), (10, 0), (10, 10)], &refuse, true);
        assert_eq!(pieces.len(), 3);
        assert!(pieces.iter().all(|p| p.why() == Some(Refusal::Tier)));
        assert!(ring_commands(&pieces, 1, true, None).is_empty());
    }

    #[test]
    fn tiles_already_walled_make_no_order() {
        let none = |_: Tile, _: Tile| Ok(Vec::new());
        let pieces = ring_pieces(&[(0, 0), (10, 0), (10, 10)], &none, true);
        assert!(ring_commands(&pieces, 1, true, None).is_empty());
    }

    #[test]
    fn corners_and_joins_are_counted_once() {
        let pieces = ring_pieces(&[(0, 0), (5, 0), (5, 5)], &check_with(vec![]), true);
        let laid = laid_tiles(&pieces, false);
        // A 5-by-5 triangle: 6 + 5 along the legs sharing (5,0), and the
        // diagonal sharing both its ends.
        let sum: usize = pieces
            .iter()
            .map(|p| p.plan.as_ref().map_or(0, Vec::len))
            .sum();
        assert!(sum > laid.len());
        assert!(laid.contains(&(5, 0)) && laid.contains(&(0, 0)));
    }

    #[test]
    fn two_runs_cross_where_they_meet() {
        let at = crossing(
            Vec2::new(0.0, 0.0),
            Vec2::new(10.0, 10.0),
            Vec2::new(0.0, 10.0),
            Vec2::new(10.0, 0.0),
        );
        assert!(at.is_some_and(|p| p.distance(Vec2::new(5.0, 5.0)) < 1e-4));
        // Parallel, or short of each other, never.
        let flat = |y| (Vec2::new(0.0, y), Vec2::new(10.0, y));
        assert!(crossing(flat(0.0).0, flat(0.0).1, flat(1.0).0, flat(1.0).1).is_none());
        assert!(
            crossing(
                Vec2::new(0.0, 0.0),
                Vec2::new(4.0, 4.0),
                Vec2::new(0.0, 10.0),
                Vec2::new(10.0, 0.0)
            )
            .is_none()
        );
    }

    fn square(side: i32) -> (Vec<Tile>, Vec<Tile>, HashSet<Tile>) {
        let (a, b) = (10, 10 + side);
        let corners = vec![(a, a), (b, a), (b, b), (a, b)];
        let ring = ring_loop(&corners);
        let walls = ring.iter().copied().collect();
        (corners, ring, walls)
    }

    fn gates(
        side: i32,
        routes: &[(Vec2, Vec2)],
        facing: Vec2,
        long_along_x: bool,
    ) -> Vec<GateSpot> {
        let (corners, ring, walls) = square(side);
        gate_spots(&GateAsk {
            ring: &ring,
            corners: &corners,
            walls: &walls,
            routes,
            facing,
            long: 3,
            long_along_x,
        })
    }

    #[test]
    fn the_ring_loop_has_each_tile_once() {
        let (_, ring, walls) = square(20);
        assert_eq!(ring.len(), 80);
        assert_eq!(walls.len(), 80);
        // A long side, cut into pieces, is still one walk.
        let (_, big, set) = square(60);
        assert_eq!(big.len(), set.len());
        assert!(big.windows(2).all(|w| (w[1].0 - w[0].0).abs() <= 1));
    }

    #[test]
    fn a_route_out_of_the_ring_gets_a_gate_where_it_crosses() {
        // From the middle of the ring to a seep to the east.
        let route = (Vec2::new(20.5, 20.5), Vec2::new(45.5, 22.5));
        let got = gates(20, &[route], Vec2::ZERO, false);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].tile.0, 30);
        assert!((21..=22).contains(&got[0].tile.1), "{got:?}");
        // The east side runs along y: a gate long along y (the Ember Gate,
        // 1 by 3) already runs along it; one long along x turns once.
        assert_eq!(got[0].turn, 0);
        assert_eq!(gates(20, &[route], Vec2::ZERO, true)[0].turn, 1);
    }

    #[test]
    fn a_ring_gets_at_most_two_gates_on_different_sides() {
        let from = Vec2::new(20.5, 20.5);
        let routes = [
            (from, Vec2::new(45.5, 20.5)),
            (from, Vec2::new(45.5, 23.5)),
            (from, Vec2::new(20.5, 45.5)),
            (from, Vec2::new(0.5, 20.5)),
        ];
        let got = gates(20, &routes, Vec2::ZERO, false);
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].tile.0, got[1].tile.1), (30, 30), "{got:?}");
    }

    #[test]
    fn with_no_route_the_gate_faces_the_ford_or_the_map_centre() {
        let north = gates(20, &[], Vec2::new(20.0, -50.0), false);
        assert_eq!(north.len(), 1);
        assert_eq!(north[0].tile.1, 10, "{north:?}");
        let west = gates(20, &[], Vec2::new(-80.0, 20.0), false);
        assert_eq!(west[0].tile.0, 10, "{west:?}");
    }

    #[test]
    fn a_gate_needs_a_straight_stretch_clear_of_the_corners() {
        // Sides of 5 tiles leave 3 between the corners: just enough.
        let got = gates(4, &[], Vec2::new(100.0, 12.0), false);
        assert_eq!(
            got,
            [GateSpot {
                tile: (14, 12),
                turn: 0
            }]
        );
        // Sides of 4 leave too few.
        assert!(gates(3, &[], Vec2::new(100.0, 12.0), false).is_empty());
        // A wall that lays only part of a side moves the gate along it.
        let (corners, ring, mut walls) = square(20);
        for y in 17..=23 {
            walls.remove(&(30, y));
        }
        let got = gate_spots(&GateAsk {
            ring: &ring,
            corners: &corners,
            walls: &walls,
            routes: &[],
            facing: Vec2::new(100.0, 21.0),
            long: 3,
            long_along_x: false,
        });
        for y in got[0].tile.1 - 1..=got[0].tile.1 + 1 {
            assert!(walls.contains(&(got[0].tile.0, y)), "{got:?}");
        }
    }

    fn towers(side: i32, range: f32, fits: &dyn Fn([i32; 4]) -> bool) -> (Vec<Tile>, Vec<Tile>) {
        let (corners, ring, _) = square(side);
        let got = tower_spots(
            &TowerAsk {
                ring: &ring,
                corners: &corners,
                bare: &ring,
                gates: &[],
                range,
                size: (2, 2),
            },
            fits,
        );
        (got, ring)
    }

    fn all_covered(got: &[Tile], ring: &[Tile], range: f32) -> bool {
        ring.iter().all(|&t| {
            (got.iter()).any(|&(x, y)| {
                centre(t).distance(Vec2::new(x as f32 + 1.0, y as f32 + 1.0)) <= range
            })
        })
    }

    #[test]
    fn a_small_ring_needs_one_tower_at_a_corner() {
        let (got, ring) = towers(16, 32.0, &|_| true);
        assert_eq!(got, [(11, 11)]);
        assert!(all_covered(&got, &ring, 32.0));
    }

    #[test]
    fn towers_cover_every_stretch_of_a_big_ring_from_inside() {
        for (side, range) in [(60, 32.0), (80, 24.0), (40, 12.0)] {
            let (got, ring) = towers(side, range, &|_| true);
            assert!(all_covered(&got, &ring, range), "{side} {range}: {got:?}");
            assert!(got.len() <= 16, "{side} {range}: {}", got.len());
            for &(x, y) in &got {
                assert!(x > 10 && y > 10 && x + 2 <= 10 + side && y + 2 <= 10 + side);
            }
        }
    }

    #[test]
    fn a_tower_keeps_off_ground_it_cannot_stand_on() {
        // Nothing west of column 20: the towers go elsewhere.
        let (got, _) = towers(30, 32.0, &|r| r[0] >= 20);
        assert!(!got.is_empty() && got.iter().all(|t| t.0 >= 20), "{got:?}");
        assert!(towers(30, 32.0, &|_| false).0.is_empty());
    }
}
