//! Rivers and lakes written into a map description (docs/48, stage 2):
//! cutting them into the height samples, and the flow and water levels
//! the simulation's water engine reads from them.
//!
//! Grown land makes its water from rain falling on the land
//! ([`crate::grown`]); a written map says where its water is instead, as
//! [`RiverDef`] lines and [`LakeDef`] shapes, and gets the same layers:
//!
//! - **Channels and banks.** A river's bed is cut at least half a tile
//!   under its water (deeper toward the middle of a wide one), and the
//!   ground beside it eases down to a gentle bank a little above the
//!   water over its valley, never raised. A lake's floor is cut to its
//!   depth inside its shape and rises to the shore over its edge.
//! - **Fords.** Each ford raises the bed to a fifth of a tile under the
//!   water, in a disc across the river, so it can be waded until a flood
//!   shuts it.
//! - **Flow.** Every river tile under its water runs the way the nearest
//!   stretch of its line runs, fast where the river is narrow or falls.
//!   Lake tiles are still, so a river ends where it reaches a lake.
//! - **Levels.** A river in the hills (or a lake above the map's water
//!   line) has its own level, as grown land's highland water does. The
//!   two rules grown land keeps hold here too: the water stays in its
//!   banks (a reach whose banks are lower than its level drops to them,
//!   before anything is cut) and runs downhill (no reach stands higher
//!   than the one above it). Dry ground near high water, no lower than
//!   its level, takes it ([`shore`]), so a flood rises over the banks.
//!
//! Everything is integer maths in a fixed order over the samples, so
//! every machine cuts the same bytes from the same file.

use gc_fixed::{Angle, Fx, FxVec2, isqrt_u64};
use gc_sim::terrain::HEIGHT_UNITS;

use crate::def::{LAKE_DEPTH, MapDef, Pos, RIVER_VALLEY, RiverDef, Shape, Symmetry};
use crate::map::Map;
use crate::stamp::{SIXTEENTH, UNIT, images, turn_point, weight};

/// A tile of height in simulation units.
const TILE: i64 = HEIGHT_UNITS as i64;
/// How far under its water a river's bed is cut at its edge, and how much
/// deeper it gets toward the middle of a wide river.
const BED: i64 = TILE / 2;
const DEEPER: i64 = TILE * 4 / 10;
/// How far under the water a ford's bed lies: a fifth of a tile, well
/// within the nav rules' wading depth (0.35 of a tile).
const FORD_UNDER: i64 = TILE / 5;
/// How far a ford's shallows fade into the deep beyond their disc, tiles.
const FORD_FADE: i64 = 2;
/// How far under the lowest bank beside it a reach's water stands.
const MARGIN: i64 = TILE / 16;
/// How far out from the water the banks are weighed, in samples.
const BANK_BAND: i64 = UNIT * 3 / 2;
/// How high a lake's shore stands over its water where its edge ends.
const SHORE_RISE: i64 = TILE / 4;
/// Dry tiles this many tiles from high water, and no lower than its
/// level, take its level (as grown land's `SHORE_BAND`).
const SHORE_BAND: u8 = 6;
/// Falls this close (tiles) make the water fast.
const RAPIDS: i64 = 3;

/// The water cut into a written map, per tile, row by row.
pub(crate) struct Written {
    /// `gc_sim::Flow` bytes: running water on river tiles, 0 elsewhere.
    pub(crate) flow: Vec<u8>,
    /// The water's own level on river and lake tiles above the map's
    /// line, in simulation units; 0 elsewhere (the map's line).
    pub(crate) levels: Vec<u16>,
}

/// One river (or one turned copy of it) in samples.
struct Line {
    pts: Vec<(i64, i64)>,
    /// Half the water's width at each point, samples.
    half: Vec<i64>,
    /// The water's level from each point down to the next, simulation units.
    level: Vec<i64>,
    valley: i64,
    speed: u8,
    /// Each ford's middle and its disc's radius (0: as wide as needed), samples.
    fords: Vec<((i64, i64), i64)>,
    /// The samples it can touch: (x0, x1, y0, y1), inclusive.
    reach: (i64, i64, i64, i64),
}

/// Where a sample lies against a line: how far from it, on which
/// stretch, and the water's half width there.
#[derive(Clone, Copy)]
struct Near {
    d: i64,
    k: usize,
    half: i64,
}

impl Line {
    fn new(river: &RiverDef, pts: Vec<Pos>, water: i64, last: i64) -> Line {
        let pts: Vec<(i64, i64)> = (pts.iter())
            .map(|&(x, y)| (UNIT * i64::from(x), UNIT * i64::from(y)))
            .collect();
        // Widths widen evenly with the length run from the source.
        let mut run = vec![0i64; pts.len()];
        for k in 1..pts.len() {
            let (dx, dy) = (pts[k].0 - pts[k - 1].0, pts[k].1 - pts[k - 1].1);
            run[k] = run[k - 1] + isqrt_u64((dx * dx + dy * dy) as u64) as i64;
        }
        let total = run.last().copied().unwrap_or(0).max(1);
        let (source, mouth) = (
            i64::from(river.width.max(1)),
            i64::from(river.mouth.unwrap_or(river.width).max(1)),
        );
        let half: Vec<i64> = (run.iter())
            .map(|&r| UNIT * (source * (total - r) + mouth * r) / total / 2)
            .collect();
        // The levels, never climbing down the river.
        let mut level: Vec<i64> = (0..pts.len())
            .map(|k| {
                river
                    .levels
                    .get(k)
                    .map_or(water, |&l| (i64::from(l) * i64::from(SIXTEENTH)).max(water))
            })
            .collect();
        for k in 1..level.len() {
            level[k] = level[k].min(level[k - 1]);
        }
        let valley = UNIT
            * i64::from(if river.valley > 0 {
                river.valley
            } else {
                RIVER_VALLEY
            });
        let widest = half_max(&half);
        let pad = widest + valley + FORD_FADE * UNIT + UNIT * 4;
        let (mut x0, mut x1, mut y0, mut y1) = (i64::MAX, i64::MIN, i64::MAX, i64::MIN);
        for &(x, y) in &pts {
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
        }
        Line {
            pts,
            half,
            level,
            valley,
            speed: river.speed.min(3),
            fords: Vec::new(),
            reach: (
                (x0 - pad).clamp(0, last),
                (x1 + pad).clamp(0, last),
                (y0 - pad).clamp(0, last),
                (y1 + pad).clamp(0, last),
            ),
        }
    }

    fn contains(&self, x: i64, y: i64) -> bool {
        let (x0, x1, y0, y1) = self.reach;
        (x0..=x1).contains(&x) && (y0..=y1).contains(&y)
    }

    /// The nearest point of the line to sample `(px, py)`.
    fn near(&self, px: i64, py: i64) -> Near {
        let mut best = Near {
            d: i64::MAX,
            k: 0,
            half: self.half[0],
        };
        let mut best2 = i64::MAX;
        for k in 0..self.pts.len() - 1 {
            let ((ax, ay), (bx, by)) = (self.pts[k], self.pts[k + 1]);
            let (ex, ey) = (bx - ax, by - ay);
            let (dx, dy) = (px - ax, py - ay);
            let len2 = ex * ex + ey * ey;
            let dot = dx * ex + dy * ey;
            let t = if len2 == 0 {
                0
            } else {
                (dot * 256 / len2).clamp(0, 256)
            };
            let (cx, cy) = (ax + ex * t / 256, ay + ey * t / 256);
            let d2 = (px - cx) * (px - cx) + (py - cy) * (py - cy);
            if d2 < best2 {
                best2 = d2;
                best = Near {
                    d: 0,
                    k,
                    half: self.half[k] + (self.half[k + 1] - self.half[k]) * t / 256,
                };
            }
        }
        best.d = isqrt_u64(best2 as u64) as i64;
        best
    }

    /// The `gc_sim::Flow` byte for water at `n` on the line, at sample
    /// `(px, py)`.
    fn flow(&self, n: Near, px: i64, py: i64) -> u8 {
        let ((ax, ay), (bx, by)) = (self.pts[n.k], self.pts[n.k + 1]);
        let way = FxVec2::new(
            Fx::from_raw(((bx - ax) << 8) as i32),
            Fx::from_raw(((by - ay) << 8) as i32),
        );
        let speed = if self.speed > 0 {
            self.speed
        } else {
            // A fall just below, or just above: fast whatever the width.
            let close = |k: usize| {
                let (fx, fy) = self.pts[k];
                (px - fx).pow(2) + (py - fy).pow(2) <= (RAPIDS * UNIT).pow(2)
            };
            let falls_below = self.level[n.k + 1] < self.level[n.k] && close(n.k + 1);
            let fell_above = n.k > 0 && self.level[n.k] < self.level[n.k - 1] && close(n.k);
            let width = 2 * n.half;
            if falls_below || fell_above || width < 3 * UNIT {
                3
            } else if width < 6 * UNIT {
                2
            } else {
                1
            }
        };
        gc_sim::Flow::byte(Angle::of_vec(way), speed)
    }
}

fn half_max(half: &[i64]) -> i64 {
    half.iter().copied().max().unwrap_or(0)
}

/// A lake (or a turned copy) in simulation units.
struct Lake {
    shape: Shape,
    level: i64,
    depth: i64,
    edge: i32,
}

impl Lake {
    /// How strongly the lake's floor takes hold at a sample (0 to 256).
    fn weight(&self, px: i64, py: i64) -> i64 {
        weight(self.shape, self.edge, px, py)
    }
}

/// Cut the map's lakes and rivers into `field` (heights in simulation
/// units, `side` samples a row) and work out the flow and levels on each
/// tile. `None` for a map with neither.
pub(crate) fn carve(def: &MapDef, field: &mut [i32], side: i64) -> Option<Written> {
    if def.rivers.is_empty() && def.lakes.is_empty() {
        return None;
    }
    let tiles = def.size.tiles();
    let last = side - 1;
    let water = i64::from(def.water * SIXTEENTH);
    let at = |x: i64, y: i64| (y * side + x) as usize;
    let lakes: Vec<Lake> = (def.lakes.iter())
        .flat_map(|l| {
            images(l.shape, def.symmetry, tiles)
                .into_iter()
                .map(move |shape| Lake {
                    shape,
                    level: l
                        .level
                        .map_or(water, |v| i64::from(v * SIXTEENTH).max(water)),
                    depth: i64::from(if l.depth > 0 { l.depth } else { LAKE_DEPTH })
                        * i64::from(SIXTEENTH),
                    edge: l.edge.max(0),
                })
        })
        .collect();
    let mut lines: Vec<Line> = Vec::new();
    for river in def.rivers.iter().filter(|r| r.points.len() >= 2) {
        for turns in quarter_turns(def.symmetry) {
            let turn = |p: Pos| turn_point(p, tiles, turns);
            let mut line = Line::new(
                river,
                river.points.iter().map(|&p| turn(p)).collect(),
                water,
                last,
            );
            line.fords = (river.fords.iter())
                .map(|f| {
                    let p = turn(f.at);
                    (
                        (UNIT * i64::from(p.0), UNIT * i64::from(p.1)),
                        UNIT * i64::from(f.r.max(0)),
                    )
                })
                .collect();
            lines.push(line);
        }
    }
    // The lakes' floors.
    for lake in &lakes {
        let (x0, x1, y0, y1) = crate::stamp::reach(lake.shape, lake.edge, last);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let w = lake.weight(x, y);
                if w == 0 {
                    continue;
                }
                let shore = lake.level + SHORE_RISE;
                let floor = shore + (lake.level - lake.depth - shore) * w / 256;
                let h = &mut field[at(x, y)];
                *h = (*h).min(floor as i32);
            }
        }
    }
    // The water stays in its banks: each high reach stands under the
    // lowest ground along its banks (not counting lakes and other rivers'
    // water), then no reach stands higher than the one above.
    let in_lake = |x: i64, y: i64| lakes.iter().any(|l| l.weight(x, y) > 0);
    let banks: Vec<Vec<i64>> = (0..lines.len())
        .map(|li| {
            let line = &lines[li];
            let mut low = vec![i64::MAX; line.pts.len()];
            if line.level.iter().all(|&l| l <= water) {
                return low;
            }
            let (x0, x1, y0, y1) = line.reach;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let n = line.near(x, y);
                    if n.d <= n.half || n.d > n.half + BANK_BAND || line.level[n.k] <= water {
                        continue;
                    }
                    let wet = in_lake(x, y)
                        || (lines.iter().enumerate()).any(|(o, other)| {
                            o != li && other.contains(x, y) && {
                                let m = other.near(x, y);
                                m.d <= m.half
                            }
                        });
                    if !wet {
                        low[n.k] = low[n.k].min(i64::from(field[at(x, y)]));
                    }
                }
            }
            low
        })
        .collect();
    for (line, low) in lines.iter_mut().zip(&banks) {
        let mut above = i64::MAX;
        for (level, &bank) in line.level.iter_mut().zip(low) {
            if bank != i64::MAX {
                *level = (*level).min(bank - MARGIN).max(water);
            }
            *level = (*level).min(above);
            above = *level;
        }
    }
    // The channels and their banks.
    for line in &lines {
        let (x0, x1, y0, y1) = line.reach;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let n = line.near(x, y);
                let lv = line.level[n.k];
                let h = &mut field[at(x, y)];
                let z = i64::from(*h);
                if n.d <= n.half {
                    let middle = (n.half - n.d).min(2 * UNIT);
                    let bed = lv - BED - DEEPER * middle / (2 * UNIT);
                    *h = z.min(bed) as i32;
                } else if n.d < n.half + line.valley {
                    // A gentle bank a little above the water, steeper
                    // right at the shore so the channel's edge is never a
                    // cliff (grown land's bank).
                    let dd = n.d - n.half;
                    let rise = (TILE / 2 + TILE * 6 / 100 * dd / UNIT)
                        .min(TILE * 12 / 100 + TILE * 30 / 100 * dd / UNIT);
                    let target = lv + rise;
                    if target < z {
                        let s = 256 * (line.valley - dd) / line.valley;
                        let v = s * s * (768 - 2 * s) / 65_536;
                        *h = (z + (target - z) * v / 256) as i32;
                    }
                }
            }
        }
    }
    // The fords: the bed raised to the shallows, only in the river's own
    // water (raising never touches a bank, which stands over them).
    for line in &lines {
        for &((fx, fy), r) in &line.fords {
            let n = line.near(fx, fy);
            let shallow = line.level[n.k] - FORD_UNDER;
            let inner = if r > 0 {
                r
            } else {
                (3 * UNIT).max(n.half + UNIT)
            };
            let outer = inner + FORD_FADE * UNIT;
            let span = |v: i64| (v - outer - 1).clamp(0, last)..=(v + outer + 1).clamp(0, last);
            for y in span(fy) {
                for x in span(fx) {
                    let dc = isqrt_u64(((x - fx).pow(2) + (y - fy).pow(2)) as u64) as i64;
                    if dc >= outer {
                        continue;
                    }
                    let m = line.near(x, y);
                    if m.d > m.half + UNIT / 2 {
                        continue;
                    }
                    let f = if dc <= inner {
                        256
                    } else {
                        256 * (outer - dc) / (outer - inner)
                    };
                    let h = &mut field[at(x, y)];
                    let z = i64::from(*h);
                    if z < shallow {
                        *h = (z + (shallow - z) * f / 256) as i32;
                    }
                }
            }
        }
    }
    // Each tile's flow and level, from the sample at its centre: lakes
    // first (still), then the nearest river whose water covers it.
    let n = tiles as usize;
    let mut flow = vec![0u8; n * n];
    let mut levels = vec![0u16; n * n];
    let level_of = |lv: i64| {
        if lv > water {
            lv.min(i64::from(u16::MAX)) as u16
        } else {
            0
        }
    };
    for ty in 0..i64::from(tiles) {
        for tx in 0..i64::from(tiles) {
            let (px, py) = (tx * UNIT + UNIT / 2, ty * UNIT + UNIT / 2);
            let z = i64::from(field[at(px, py)]);
            let i = (ty * i64::from(tiles) + tx) as usize;
            if let Some(lake) = lakes.iter().find(|l| l.weight(px, py) > 0 && z < l.level) {
                levels[i] = level_of(lake.level);
                continue;
            }
            let mut best: Option<(i64, usize, Near)> = None;
            for (li, line) in lines.iter().enumerate() {
                if !line.contains(px, py) {
                    continue;
                }
                let m = line.near(px, py);
                if m.d <= m.half + UNIT / 2
                    && z < line.level[m.k]
                    && best.is_none_or(|(d, _, _)| m.d < d)
                {
                    best = Some((m.d, li, m));
                }
            }
            if let Some((_, li, m)) = best {
                flow[i] = lines[li].flow(m, px, py);
                levels[i] = level_of(lines[li].level[m.k]);
            }
        }
    }
    if levels.iter().all(|&l| l == 0) {
        levels.clear();
    }
    Some(Written { flow, levels })
}

/// The quarter turns from a river to each of its copies under the symmetry.
fn quarter_turns(symmetry: Symmetry) -> impl Iterator<Item = u32> {
    let copies = symmetry.copies() as u32;
    (0..copies).map(move |k| k * 4 / copies)
}

/// Dry ground near high water, no lower than its level, takes its level
/// (as grown land's shores): the water's surface stays flat out to its
/// shore, and a flood raises it over its own banks. Grown out from the
/// high water a ring at a time, up to [`SHORE_BAND`] tiles; the nearest
/// water's level wins, the first in row order on a tie.
pub(crate) fn shore(map: &mut Map) {
    let n = map.tiles as usize;
    if map.levels.len() != n * n {
        return;
    }
    let mut ring: Vec<usize> = (0..n * n)
        .filter(|&i| map.levels[i] != 0 && map.heights[i] < map.levels[i])
        .collect();
    let mut seen: Vec<bool> = (0..n * n).map(|i| map.levels[i] != 0).collect();
    for _ in 0..SHORE_BAND {
        let mut next = Vec::new();
        for &i in &ring {
            let (x, y) = ((i % n) as i64, (i / n) as i64);
            for (dx, dy) in [
                (-1, -1),
                (0, -1),
                (1, -1),
                (-1, 0),
                (1, 0),
                (-1, 1),
                (0, 1),
                (1, 1),
            ] {
                let (nx, ny) = (x + dx, y + dy);
                if !(0..n as i64).contains(&nx) || !(0..n as i64).contains(&ny) {
                    continue;
                }
                let j = ny as usize * n + nx as usize;
                if seen[j] {
                    continue;
                }
                seen[j] = true;
                if map.heights[j] >= map.levels[i] {
                    map.levels[j] = map.levels[i];
                    next.push(j);
                }
            }
        }
        ring = next;
    }
}

impl Map {
    /// The tiles of running water whose river runs nowhere, row by row:
    /// no way down its flow reaches the map's edge or still water, so the
    /// simulation's water engine leaves it out (its rule in
    /// `gc_sim::rivers`: a river ends where its flow runs off the map or
    /// into still water under its level, and every tile of running water
    /// joined to that end belongs to it). Empty when every river ends.
    pub fn stranded_water(&self) -> Vec<usize> {
        let n = self.tiles as usize;
        if self.flow.len() != n * n {
            return Vec::new();
        }
        const STEPS: [(i64, i64); 8] = [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
        ];
        let at = |x: i64, y: i64| {
            ((0..n as i64).contains(&x) && (0..n as i64).contains(&y))
                .then(|| y as usize * n + x as usize)
        };
        let mut reached = vec![false; n * n];
        let mut queue: Vec<usize> = Vec::new();
        for i in 0..n * n {
            if gc_sim::Flow::of(self.flow[i]).is_none() {
                continue;
            }
            let (dx, dy) = STEPS[usize::from(self.flow[i] & 7)];
            let (x, y) = ((i % n) as i64, (i / n) as i64);
            let ends = match at(x + dx, y + dy) {
                None => true,
                Some(j) => self.flow[j] == 0 && self.heights[j] < self.level_of(j),
            };
            if ends {
                reached[i] = true;
                queue.push(i);
            }
        }
        while let Some(i) = queue.pop() {
            let (x, y) = ((i % n) as i64, (i / n) as i64);
            for (dx, dy) in STEPS {
                if let Some(j) = at(x + dx, y + dy)
                    && self.flow[j] != 0
                    && !reached[j]
                {
                    reached[j] = true;
                    queue.push(j);
                }
            }
        }
        (0..n * n)
            .filter(|&i| self.flow[i] != 0 && !reached[i])
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::def::MapDef;
    use crate::map::{Ground, Map};
    use gc_sim::Flow;
    use gc_sim::terrain::HEIGHT_UNITS;

    const SIXTEENTH: u16 = (HEIGHT_UNITS / 16) as u16;

    /// A river that springs on a plateau in the west at 6 tiles, falls a
    /// tile, falls again to the map's line where the plateau slopes down,
    /// and runs off the east edge; a ford on the high reach and one on
    /// the low one.
    pub(crate) const RIVER: &str =
        "MapDef(name: \"River\", size: Duel, symmetry: None, players: 2, base: 64, water: 24,
        terrain: [(shape: Rect(min: (0, 0), max: (40, 128)), mode: Raise, height: 112, edge: 16)],
        objects: [],
        rivers: [(points: [(0, 64), (36, 64), (46, 64), (128, 64)], width: 4, mouth: Some(8),
                  levels: [96, 80, 24, 24],
                  fords: [(at: (20, 64)), (at: (90, 64), label: \"The Low Ford\")])])";

    fn river() -> Map {
        Map::from_def(&MapDef::parse(RIVER).unwrap())
    }

    fn tile(map: &Map, x: usize, y: usize) -> usize {
        y * map.tiles as usize + x
    }

    #[test]
    fn a_written_river_runs_with_its_levels_and_fords() {
        let map = river();
        let ground = map.tile_ground(&map.nav_costs());
        let n = map.tiles as usize;
        assert_eq!(map.flow.len(), n * n);
        assert_eq!(map.levels.len(), n * n);
        // The low reach: deep, running east at the map's line.
        let low = tile(&map, 110, 64);
        assert_eq!(ground[low], Ground::Blocked);
        assert_eq!(map.levels[low], 0);
        let (way, _) = Flow::of(map.flow[low]).expect("running");
        assert_eq!(way.0 >> 13, 0, "east");
        // The high reach stands at its own level, deep but for its ford.
        let high = tile(&map, 10, 64);
        assert_eq!(map.levels[high], 96 * SIXTEENTH);
        assert_eq!(ground[high], Ground::Blocked);
        assert_eq!(ground[tile(&map, 20, 64)], Ground::Ford);
        assert_eq!(ground[tile(&map, 90, 64)], Ground::Ford);
        assert_eq!(ground[tile(&map, 40, 64)], Ground::Blocked);
        // Fast just above a fall, slower on the wide low reach.
        assert_eq!(Flow::of(map.flow[tile(&map, 35, 64)]).unwrap().1, 3);
        assert_eq!(Flow::of(map.flow[tile(&map, 110, 64)]).unwrap().1, 1);
        // Dry banks, open ground beside the water.
        for x in [10, 30, 70, 110] {
            assert_eq!(map.flow[tile(&map, x, 56)], 0);
            assert_eq!(ground[tile(&map, x, 56)], Ground::Open, "({x}, 56)");
        }
        // The plateau's shore takes the high water's level; the plain's doesn't.
        assert_eq!(map.levels[tile(&map, 10, 60)], 96 * SIXTEENTH);
        assert_eq!(map.levels[tile(&map, 110, 60)], 0);
        assert!(map.stranded_water().is_empty());
    }

    /// The water stays in its banks: no dry tile beside high water lies
    /// under its level.
    #[test]
    fn high_water_stays_in_its_banks() {
        let map = river();
        let n = i64::from(map.tiles);
        for y in 0..n {
            for x in 0..n {
                let i = (y * n + x) as usize;
                let level = map.levels[i];
                if level == 0 || map.heights[i] >= level {
                    continue;
                }
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (nx, ny) = (x + dx, y + dy);
                    if !(0..n).contains(&nx) || !(0..n).contains(&ny) {
                        continue;
                    }
                    let j = (ny * n + nx) as usize;
                    let wet = map.heights[j] < map.level_of(j);
                    assert!(
                        wet || map.heights[j] >= level,
                        "({nx}, {ny}) lies under the water at ({x}, {y})"
                    );
                }
            }
        }
    }

    /// A reach whose banks are lower than the level it was written at
    /// drops to them.
    #[test]
    fn a_reach_over_its_banks_drops_to_them() {
        let def =
            MapDef::parse(&RIVER.replace("levels: [96, 80, 24, 24]", "levels: [200, 80, 24, 24]"))
                .unwrap();
        let map = Map::from_def(&def);
        let level = map.levels[tile(&map, 10, 64)];
        assert!(level < 112 * SIXTEENTH && level > 96 * SIXTEENTH, "{level}");
    }

    #[test]
    fn a_river_into_nothing_is_stranded_and_one_into_a_lake_is_not() {
        let dry = RIVER.replace("(128, 64)]", "(100, 64)]");
        let map = Map::from_def(&MapDef::parse(&dry).unwrap());
        assert!(!map.stranded_water().is_empty());
        let lake = dry.replace(
            "objects: [],",
            "objects: [], lakes: [(shape: Disc(at: (108, 64), r: 10), edge: 4)],",
        );
        let map = Map::from_def(&MapDef::parse(&lake).unwrap());
        assert!(map.stranded_water().is_empty());
        // The lake is still and at the map's line.
        let i = tile(&map, 108, 64);
        assert_eq!(map.flow[i], 0);
        assert!(map.heights[i] < map.water);
    }

    /// Shallows: a lake no deeper than wading depth is a ford all across.
    #[test]
    fn shallows_are_waded() {
        let def = MapDef::parse(
            "MapDef(name: \"Mere\", size: Duel, symmetry: None, players: 2, base: 48, water: 24, objects: [],
              lakes: [(shape: Rect(min: (40, 40), max: (90, 60)), depth: 4, edge: 3)])",
        )
        .unwrap();
        let map = Map::from_def(&def);
        let ground = map.tile_ground(&map.nav_costs());
        for x in 42..88 {
            assert_eq!(ground[tile(&map, x, 50)], Ground::Ford, "({x}, 50)");
        }
        assert!(map.flow.is_empty() && map.levels.is_empty());
    }

    /// Under Rot2 the river's turned copy runs the other way, from its
    /// own source to its own mouth.
    #[test]
    fn a_turned_river_runs_the_turned_way() {
        let def = MapDef::parse(&RIVER.replace("symmetry: None", "symmetry: Rot2").replace(
            "(0, 64), (36, 64), (46, 64), (128, 64)",
            "(0, 30), (36, 30), (46, 30), (128, 30)",
        ))
        .unwrap();
        let map = Map::from_def(&def);
        let n = map.tiles as usize;
        let a = map.flow[tile(&map, 110, 30)];
        let b = map.flow[tile(&map, n - 1 - 110, n - 1 - 30)];
        assert_eq!(b, Flow::turned(a));
        assert_eq!(
            map.levels[tile(&map, 10, 30)],
            map.levels[tile(&map, n - 1 - 10, n - 1 - 30)]
        );
    }
}
