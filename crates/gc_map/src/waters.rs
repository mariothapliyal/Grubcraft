//! Rivers and lakes written into a map description (docs/48, stage 2):
//! cutting them into the height samples, and the flow and water levels
//! the simulation's water engine reads from them.
//!
//! Grown land makes its water from rain falling on the land
//! ([`crate::grown`]); a written map says where its water is instead, as
//! [`crate::def::RiverDef`] lines and [`crate::def::LakeDef`] shapes, and
//! gets the same layers:
//!
//! - **Channels and banks.** A river's bed is cut at least half a tile
//!   under its water (deeper toward the middle of a wide one), and the
//!   ground beside it eases down to grown land's gentle bank a little
//!   above the water over its valley, never raised. A lake's floor is cut
//!   to its depth inside its shape and rises to the shore over its edge.
//! - **Fords.** Each ford raises the bed to a fifth of a tile under the
//!   water, in a disc across the river, so it can be waded until a flood
//!   shuts it.
//! - **Flow.** Every river tile under its water runs the way the nearest
//!   stretch of its line runs, by grown land's rule for the current (fast
//!   where narrow or falling). Lake tiles are still, so a river ends where
//!   it reaches a lake.
//! - **Levels.** A river in the hills (or a lake above the map's water
//!   line) has its own level, as grown land's highland water does. The
//!   two rules grown land keeps hold here too: the water stays in its
//!   banks (a reach whose banks are lower than its level drops to them,
//!   before anything is cut) and runs downhill (no reach stands higher
//!   than the one above it). Dry ground near high water, no lower than
//!   it all round, takes its level ([`shore`]), so a flood rises over the
//!   banks.
//!
//! Everything is integer maths in a fixed order over the samples, so
//! every machine cuts the same bytes from the same file.

use gc_fixed::{Angle, Fx, FxVec2, isqrt_u64};
use gc_sim::terrain::HEIGHT_UNITS;

use crate::def::{LAKE_DEPTH, MapDef, Pos, RIVER_VALLEY, RiverDef, Shape, Symmetry};
use crate::grown::field::{N8, ONE, nearest, smoothstep};
use crate::grown::{bank_rise, current};
use crate::map::Map;
use crate::stamp::{SIXTEENTH, UNIT, images, step_turns, turn_point, weight};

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
/// Dry tiles this many tiles from high water take its level (as grown
/// land's shores).
const SHORE_BAND: i32 = 6;
/// Falls this close (tiles) make the water fast.
const RAPIDS: i64 = 3;

/// The water cut into a written map, per tile, row by row.
pub(crate) struct Written {
    /// `gc_sim::Flow` bytes: running water on river tiles, 0 elsewhere;
    /// empty with no running water.
    pub(crate) flow: Vec<u8>,
    /// The water's own level on river and lake tiles above the map's
    /// line, in simulation units; 0 elsewhere (the map's line). Empty
    /// when all of it stands at the line.
    pub(crate) levels: Vec<u16>,
    /// Each river's levels as cut (after the banks and the downhill rule
    /// had their say), one per point in sixteenths, for its first copy.
    pub(crate) river_levels: Vec<Vec<i32>>,
    /// Each lake's level as cut, in sixteenths, for its first copy.
    pub(crate) lake_levels: Vec<i32>,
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
    /// Each stretch's box: the samples within [`Line::pad`] of it, as
    /// (x0, x1, y0, y1).
    boxes: Vec<(i64, i64, i64, i64)>,
    /// The samples it can touch: all its stretches' boxes, clamped to the map.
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
    /// The river turned `turns` quarter circles on a `tiles`-wide map whose
    /// water line is `water` and last sample `last`.
    fn new(river: &RiverDef, turns: u32, tiles: i32, water: i64, last: i64) -> Line {
        let sample = |p: Pos| {
            let (x, y) = turn_point(p, tiles, turns);
            (UNIT * i64::from(x), UNIT * i64::from(y))
        };
        let pts: Vec<(i64, i64)> = river.points.iter().map(|&p| sample(p)).collect();
        // Widths widen evenly with the length run from the source.
        let mut run = vec![0i64; pts.len()];
        for k in 1..pts.len() {
            let (dx, dy) = (pts[k].0 - pts[k - 1].0, pts[k].1 - pts[k - 1].1);
            run[k] = run[k - 1] + isqrt_u64((dx * dx + dy * dy) as u64) as i64;
        }
        let total = run.last().copied().unwrap_or(0).max(1);
        let source = i64::from(river.width.max(1));
        let mouth = i64::from(river.mouth.unwrap_or(river.width).max(1));
        let half: Vec<i64> = (run.iter())
            .map(|&r| UNIT * (source * (total - r) + mouth * r) / total / 2)
            .collect();
        // The levels, never climbing down the river.
        let mut level: Vec<i64> = (0..pts.len())
            .map(|k| {
                (river.levels.get(k))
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
        // Far enough out for the channel, the banks and the banks' weighing.
        let pad = half.iter().copied().max().unwrap_or(0) + valley.max(BANK_BAND) + UNIT;
        let boxes: Vec<_> = (pts.windows(2))
            .map(|w| {
                let ((ax, ay), (bx, by)) = (w[0], w[1]);
                (
                    ax.min(bx) - pad,
                    ax.max(bx) + pad,
                    ay.min(by) - pad,
                    ay.max(by) + pad,
                )
            })
            .collect();
        let fold = |f: fn(&(i64, i64, i64, i64)) -> i64, min: bool| {
            let it = boxes.iter().map(f);
            if min { it.min() } else { it.max() }
                .unwrap_or(0)
                .clamp(0, last)
        };
        let reach = (
            fold(|b| b.0, true),
            fold(|b| b.1, false),
            fold(|b| b.2, true),
            fold(|b| b.3, false),
        );
        let fords = (river.fords.iter())
            .map(|f| (sample(f.at), UNIT * i64::from(f.r.max(0))))
            .collect();
        Line {
            pts,
            half,
            level,
            valley,
            speed: river.speed.min(3),
            fords,
            boxes,
            reach,
        }
    }

    fn contains(&self, x: i64, y: i64) -> bool {
        let (x0, x1, y0, y1) = self.reach;
        (x0..=x1).contains(&x) && (y0..=y1).contains(&y)
    }

    /// The nearest point of the line to sample `(px, py)`, if it is within
    /// the line's padding (a stretch whose box misses the sample is further
    /// than that, so the nearest of those whose box holds it is the nearest
    /// of all).
    fn near(&self, px: i64, py: i64) -> Option<Near> {
        let mut best: Option<(i64, usize, i64)> = None;
        for (k, &(x0, x1, y0, y1)) in self.boxes.iter().enumerate() {
            if px < x0 || px > x1 || py < y0 || py > y1 {
                continue;
            }
            let ((ax, ay), (bx, by)) = (self.pts[k], self.pts[k + 1]);
            let (ex, ey) = (bx - ax, by - ay);
            let len2 = ex * ex + ey * ey;
            // (A point written twice is no stretch: it has no way to run.)
            if len2 == 0 {
                continue;
            }
            let t = (((px - ax) * ex + (py - ay) * ey) * 256 / len2).clamp(0, 256);
            let (cx, cy) = (ax + ex * t / 256, ay + ey * t / 256);
            let d2 = (px - cx).pow(2) + (py - cy).pow(2);
            if best.is_none_or(|(b, _, _)| d2 < b) {
                best = Some((d2, k, t));
            }
        }
        best.map(|(d2, k, t)| Near {
            d: isqrt_u64(d2 as u64) as i64,
            k,
            half: self.half[k] + (self.half[k + 1] - self.half[k]) * t / 256,
        })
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
            // A fall just below, or just above: rapids.
            let close = |k: usize| {
                let (fx, fy) = self.pts[k];
                (px - fx).pow(2) + (py - fy).pow(2) <= (RAPIDS * UNIT).pow(2)
            };
            let falls_below = self.level[n.k + 1] < self.level[n.k] && close(n.k + 1);
            let fell_above = n.k > 0 && self.level[n.k] < self.level[n.k - 1] && close(n.k);
            let width = (2 * n.half * i64::from(ONE) / UNIT) as i32;
            current(width, falls_below || fell_above)
        };
        gc_sim::Flow::byte(Angle::of_vec(way), speed)
    }
}

/// A lake (or a turned copy) in simulation units.
struct Lake {
    shape: Shape,
    level: i64,
    depth: i64,
    edge: i32,
    /// The samples it can touch.
    reach: (i64, i64, i64, i64),
}

impl Lake {
    /// How strongly the lake's floor takes hold at a sample (0 to 256).
    fn weight(&self, px: i64, py: i64) -> i64 {
        let (x0, x1, y0, y1) = self.reach;
        if px < x0 || px > x1 || py < y0 || py > y1 {
            return 0;
        }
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
    let copies = def.symmetry.copies() as u32;
    let turns = || (0..copies).map(|k| k * step_turns(def.symmetry));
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
                    reach: crate::stamp::reach(shape, l.edge.max(0), last),
                })
        })
        .collect();
    // Each river's copies, one after another.
    let mut lines: Vec<Line> = (def.rivers.iter())
        .filter(|r| r.points.len() >= 2)
        .flat_map(|river| turns().map(move |t| Line::new(river, t, tiles, water, last)))
        .collect();
    // A lake above the line stands under the lowest ground of its rim
    // (two tiles round its edge), so it stays in its banks too.
    let mut lakes = lakes;
    for lake in lakes.iter_mut().filter(|l| l.level > water) {
        let (x0, x1, y0, y1) = crate::stamp::reach(lake.shape, lake.edge + 2, last);
        let mut rim = i64::MAX;
        for y in y0..=y1 {
            for x in x0..=x1 {
                if lake.weight(x, y) == 0 && weight(lake.shape, lake.edge + 2, x, y) > 0 {
                    rim = rim.min(i64::from(field[at(x, y)]));
                }
            }
        }
        if rim != i64::MAX {
            lake.level = lake.level.min(rim - MARGIN).max(water);
        }
    }
    let lakes = lakes;
    // The lakes' floors.
    for lake in &lakes {
        let (x0, x1, y0, y1) = lake.reach;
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
                    let Some(n) = line.near(x, y) else { continue };
                    if n.d <= n.half || n.d > n.half + BANK_BAND || line.level[n.k] <= water {
                        continue;
                    }
                    let wet = in_lake(x, y)
                        || (lines.iter().enumerate()).any(|(o, other)| {
                            o != li && other.near(x, y).is_some_and(|m| m.d <= m.half)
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
                let Some(n) = line.near(x, y) else { continue };
                let lv = line.level[n.k];
                let h = &mut field[at(x, y)];
                let z = i64::from(*h);
                if n.d <= n.half {
                    let middle = (n.half - n.d).min(2 * UNIT);
                    let bed = lv - BED - DEEPER * middle / (2 * UNIT);
                    *h = z.min(bed) as i32;
                } else if n.d < n.half + line.valley {
                    // Never under the water of another river beside it
                    // (a high tributary over a low river's valley).
                    let floor = (lines.iter())
                        .filter(|o| !core::ptr::eq(*o, line))
                        .filter_map(|o| {
                            let m = o.near(x, y)?;
                            let lv = o.level[m.k];
                            (lv > water && m.d <= m.half + BANK_BAND).then_some(lv + MARGIN)
                        })
                        .max()
                        .unwrap_or(i64::MIN)
                        .min(z);
                    let dd = n.d - n.half;
                    let rise = i64::from(bank_rise((dd * i64::from(ONE) / UNIT) as i32)) * TILE
                        / i64::from(ONE);
                    let target = lv + rise;
                    if target < z {
                        let v = i64::from(smoothstep(line.valley as i32, 0, dd as i32));
                        *h = (z + (target - z) * v / i64::from(ONE)).max(floor) as i32;
                    }
                }
            }
        }
    }
    // The fords: the bed raised to the shallows, only in the river's own
    // water (raising never touches a bank, which stands over them).
    for line in &lines {
        for &((fx, fy), r) in &line.fords {
            let Some(n) = line.near(fx, fy) else { continue };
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
                    let Some(m) = line.near(x, y).filter(|m| m.d <= m.half + UNIT / 2) else {
                        continue;
                    };
                    if dc >= outer {
                        continue;
                    }
                    // (Its own stretch's water, so a ford by a fall never
                    // raises the lower reach over its water.)
                    let shallow = line.level[m.k] - FORD_UNDER;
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
            let mut best: Option<(usize, Near)> = None;
            for (li, line) in lines.iter().enumerate() {
                if !line.contains(px, py) {
                    continue;
                }
                if let Some(m) = line.near(px, py)
                    && m.d <= m.half + UNIT / 2
                    && z < line.level[m.k]
                    && best.is_none_or(|(_, b)| m.d < b.d)
                {
                    best = Some((li, m));
                }
            }
            if let Some((li, m)) = best {
                flow[i] = lines[li].flow(m, px, py);
                levels[i] = level_of(lines[li].level[m.k]);
            }
        }
    }
    // Still everywhere is no layer, as on a map with no water written.
    if flow.iter().all(|&f| f == 0) {
        flow.clear();
    }
    if levels.iter().all(|&l| l == 0) {
        levels.clear();
    }
    // Each river's and lake's first copy is its own; the rest are turned
    // copies. A river with too few points to cut has no levels.
    let sixteenths = |v: i64| (v / i64::from(SIXTEENTH)) as i32;
    let mut cut = lines.iter().step_by(copies as usize);
    let river_levels = (def.rivers.iter())
        .map(|r| match r.points.len() >= 2 {
            true => cut
                .next()
                .map(|l| l.level.iter().map(|&v| sixteenths(v)).collect())
                .unwrap_or_default(),
            false => Vec::new(),
        })
        .collect();
    let lake_levels = (lakes.iter().step_by(copies as usize))
        .map(|l| sixteenths(l.level))
        .collect();
    Some(Written {
        flow,
        levels,
        river_levels,
        lake_levels,
    })
}

/// Dry ground near high water takes its level out to [`SHORE_BAND`]
/// tiles where it, and all round it, stands no lower (grown land's rule
/// for its shores): the water's surface stays flat out to its shore, a
/// flood raises it over its own banks, and the last tile before land
/// falls away keeps the line, so no ground below the level reads as
/// water. The nearest high water's level wins.
///
/// On a turned map the first copy's tiles decide, and each turned copy
/// takes the same level where it passes the same test, so the shores stay
/// exactly as symmetric as the land (grown land's rule).
pub(crate) fn shore(map: &mut Map, symmetry: Symmetry) {
    let n = map.tiles as usize;
    if map.levels.len() != n * n {
        return;
    }
    let level: Vec<i32> = map.levels.iter().map(|&l| i32::from(l)).collect();
    let height = |i: usize| i32::from(map.heights[i]);
    let high: Vec<bool> = (0..n * n)
        .map(|i| level[i] != 0 && height(i) < level[i])
        .collect();
    let (d, near) = nearest(&high, &level, n, SHORE_BAND, 0);
    let shore = |i: usize, lv: i32| {
        let (x, y) = ((i % n) as i32, (i / n) as i32);
        level[i] == 0
            && height(i) >= lv
            && N8.iter().all(|&(dx, dy)| {
                let (px, py) = (x + dx, y + dy);
                if !(0..n as i32).contains(&px) || !(0..n as i32).contains(&py) {
                    return true;
                }
                let k = py as usize * n + px as usize;
                height(k) >= lv || (high[k] && level[k] == lv)
            })
    };
    let half = n.div_ceil(2) as i32;
    let first = |x: i32, y: i32| match symmetry {
        Symmetry::None => true,
        Symmetry::Rot2 => y < half - i32::from(n % 2 == 1) || (y == half - 1 && x < half),
        Symmetry::Rot4 => x < half && y < half,
    };
    let mut sets: Vec<(usize, u16)> = Vec::new();
    for (i, (&lv, &dist)) in near.iter().zip(&d.v).enumerate() {
        let (x, y) = ((i % n) as i32, (i / n) as i32);
        if !first(x, y) || lv <= 0 || dist > SHORE_BAND * ONE {
            continue;
        }
        for (cx, cy) in symmetry.tile_copies((x, y), n as i32) {
            let k = cy as usize * n + cx as usize;
            if shore(k, lv) && !sets.iter().any(|&(j, _)| j == k) {
                sets.push((k, lv as u16));
            }
        }
    }
    for (i, lv) in sets {
        map.levels[i] = lv;
    }
}

impl Map {
    /// The tiles of running water whose river runs nowhere, row by row:
    /// no way down its flow reaches the map's edge or still water, so the
    /// simulation's water engine leaves it out (by its own rule,
    /// `gc_sim::rivers::river_reach`). Empty when every river ends.
    pub fn stranded_water(&self) -> Vec<usize> {
        let n = self.tiles as i32;
        if self.flow.len() != (n * n) as usize {
            return Vec::new();
        }
        let reach = gc_sim::rivers::river_reach(&self.flow, n, |x, y| {
            let i = (y * n + x) as usize;
            self.heights[i] < self.level_of(i)
        });
        (0..self.flow.len())
            .filter(|&i| self.flow[i] != 0 && reach[i] == gc_sim::rivers::NO_REACH)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::def::MapDef;
    use crate::map::{Ground, Map};
    use gc_sim::Flow;

    const SIXTEENTH: u16 = crate::stamp::SIXTEENTH as u16;

    /// The shared test river: see the fixture.
    const RIVER: &str = include_str!("../tests/fixtures/river.ron");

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
        // Every level, shores and all, is exactly as symmetric as the land.
        for i in 0..n * n {
            assert_eq!(map.levels[i], map.levels[n * n - 1 - i], "tile {i}");
        }
        assert!(map.levels[tile(&map, 10, 30)] > 0);
    }
}
