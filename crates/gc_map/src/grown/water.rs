//! Water: drainage, rivers, lakes and valleys (docs/27, "How a map grows",
//! step 4).
//!
//! Rain is let fall on the whole land and every drop finds its way down to
//! the map's edge:
//!
//! 1. **Flood.** A priority flood fills every basin that cannot drain, so
//!    each tile has a way downhill. The way round each start's clearing is
//!    found on a copy where the clearing stands well above the land, so
//!    the water goes round it and never into it.
//! 2. **Flow.** Each tile hands its water to its steepest downhill
//!    neighbour (eight directions); adding it all up says how many tiles
//!    drain through every tile.
//! 3. **Rivers.** Where enough gathers a river starts. The longest are
//!    traced down the drainage first, and each then wanders ([`course`]):
//!    its bends grow, double back and cut themselves off where the land is
//!    flat, and hardly move in a gorge. The rest join them where they meet.
//!    A big river may part round an island, and a loop it cut off on low
//!    ground may still hold a crescent of water. Each bank has its own line,
//!    so a river is never a strip of one width.
//! 4. **Lakes.** Basins the flood had to fill deeper than half a tile
//!    (tidied up, and big enough to matter) become lakes.
//! 5. **Valleys.** The ground eases down to a gentle bank beside every
//!    river and lake, over a reach that varies from place to place; the
//!    channels and lake floors are cut below the water line, deeper in the
//!    middle.
//! 6. **Fords.** Every long river gets shallows now and then, where it is
//!    narrowest, so armies can cross.
//!
//! Heights are fixed-point tiles. All of it is whole-number maths in a
//! fixed order, so the same land makes the same water on every machine.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use gc_fixed::Angle;

use super::course::{self, At};
use super::field::{
    self, Grid, N8, ONE, Seeds, distance, div, fbm, hypot, lerp, mul, nearest, patches, smoothstep,
    sqrt, value_noise, warp,
};
use super::levels::{Bodies, REACH};
use super::{Dials, WATER_LINE};

/// What the water layer leaves for the biomes.
pub(super) struct Water {
    /// How many tiles drain through each tile (1 for a tile nothing drains into).
    pub(super) acc: Vec<u32>,
    /// River channel tiles (the fords are still river tiles, just shallow).
    pub(super) river: Vec<bool>,
    /// Lake tiles.
    pub(super) lake: Vec<bool>,
    /// The body of high water each tile is part of (0: the map's line), and
    /// the bodies' levels (docs/27 stage 5, [`super::levels`]).
    pub(super) body: Vec<u16>,
    pub(super) bodies: Bodies,
    /// The water's level on each tile as the water left it, before it is
    /// settled on the finished land ([`super::levels::settle`]).
    pub(super) level: Vec<i32>,
    /// Which way and how fast the water runs on each tile, one
    /// `gc_sim::Flow` byte a tile (0 still: lakes and dry land).
    pub(super) flow: Vec<u8>,
    /// The middle tile of each ford (shallows across a river), for sites
    /// and trails to use.
    #[allow(dead_code)]
    pub(super) fords: Vec<(i32, i32)>,
}

/// How far (tiles) round a clearing the drainage keeps off it.
const AVOID: i32 = 6;
/// How high (tiles) the clearings are raised on the drainage copy.
const MOUND: i32 = 10;
/// Drained tiles of the thinnest river, as a width: a river is
/// `1.4 + 2 * sqrt(2 * flow / threshold)` tiles wide, at most
/// [`Dials::widest`].
const MIN_WIDTH: i32 = ONE * 14 / 10;
/// Half the least a river is ever wide, so its deep water has no gaps.
const LEAST_HALF: i32 = ONE * 74 / 100;
/// A river that joins another or leaves the map before this many tiles is
/// dropped.
const MIN_RIVER: usize = 36;
/// How far (tiles) from its outline a river's own line still shapes the
/// bank.
const SHORE: i32 = 3;
/// A river that comes this near (tiles) the map's edge runs off it.
const LEAVES: usize = 8;
/// The points of a course in a reach: it keeps one every two tiles.
const REACH_POINTS: usize = REACH / 2;
/// The most loops one river leaves behind as a lake.
const OXBOWS: usize = 1;
/// A river at least this wide (fixed-point tiles) may part round an island.
const PARTS: i32 = ONE * 38 / 10;
/// The smallest lake, in tiles.
const MIN_LAKE: usize = 300;
/// About how many tiles of river lie between fords.
const FORD_SPACING: i32 = 80;
/// A river at least this wide somewhere (fixed point) has fords a third
/// closer together.
const WIDE_RIVER: i32 = 6 * ONE;
/// How far (fixed-point tiles) a river's water runs below the lowest
/// drained land beside its channel (docs/27 stage 5).
const INCISE: i32 = ONE;
/// Banks this many tiles from water are never cut under its level.
const BANK_GUARD: usize = 2;
/// A river falling faster than this a tile runs fast.
const RAPIDS: i32 = ONE / 8;
/// A ford is laid no nearer than this many points of its line to where
/// the river falls from one reach to the next.
const FORD_CLEAR: usize = 6;

/// A river's smoothed line: points in fixed-point tiles, and how far the
/// water reaches to its left and right at each (looking down the river).
struct Line {
    pts: Vec<(i32, i32)>,
    banks: Vec<(i32, i32)>,
    /// The body of water at each point (0: the map's line), and its level
    /// (fixed-point tiles): the line on low land, a flat reach's own level
    /// in the hills (stage 5). It never rises downstream.
    body: Vec<u16>,
    level: Vec<i32>,
    /// A loop a river cut off: a still lake.
    still: bool,
    /// The turned copy of the line before it (mirrored land).
    twin: bool,
}

impl Line {
    fn width(&self, k: usize) -> i32 {
        self.banks[k].0 + self.banks[k].1
    }

    /// The same line on the land's turned half.
    fn turned(&self, n: usize) -> Line {
        let far = (n as i32 - 1) * ONE;
        Line {
            pts: self.pts.iter().map(|&(x, y)| (far - x, far - y)).collect(),
            banks: self.banks.clone(),
            body: self.body.clone(),
            level: self.level.clone(),
            still: self.still,
            twin: true,
        }
    }
}

/// The river line nearest a tile by its outline.
#[derive(Clone, Copy)]
struct Near {
    /// How far the tile's middle lies outside the water (fixed-point
    /// tiles; under 0 in it).
    out: i32,
    line: u32,
    seg: u32,
}

/// Cut rivers, lakes and their valleys into `h`, leaving `keep` alone.
/// `mirrored` land (its own turned copy, as `keep` must be) keeps being so.
pub(super) fn water(
    h: &mut Grid,
    seeds: &mut Seeds,
    dials: &Dials,
    keep: &[bool],
    dry: Option<&[bool]>,
    mirrored: bool,
) -> Water {
    let n = h.n;
    let nn = n * n;
    let last = nn - 1;
    // Round the clearings the drainage goes (they stand as mounds).
    let near_keep = distance(keep, n, AVOID + 4);
    let avoid: Vec<bool> = near_keep.v.iter().map(|&d| d <= AVOID * ONE).collect();
    let mut mounded = h.v.clone();
    for (m, &a) in mounded.iter_mut().zip(&avoid) {
        if a {
            *m += MOUND * ONE;
        }
    }

    // No rain falls on the clearings, or all of it would gather in a
    // moat round each.
    // (Nor on the ground a preset keeps dry.)
    let dry_land: Vec<bool> = (avoid.iter().enumerate())
        .map(|(i, &a)| !a && !dry.is_some_and(|d| d[i]))
        .collect();
    let filled = priority_flood(&mounded, n, mirrored);
    let (acc, rec) = flow(&filled.height, &filled.order, n, &dry_land, mirrored);
    let thresh = ((nn as i64 * i64::from(dials.river_per_mille)) / 1000).max(4) as u32;

    let meander = fbm(n, seeds.next(), n as i32 * ONE / 4, 3);
    let mut bodies = Bodies::new();
    let mut lines = Rivers {
        h,
        filled: &filled.height,
        acc: &acc,
        rec: &rec,
        thresh,
        meander: &meander,
        near_keep: &near_keep,
        dials,
        mirrored,
        seed: seeds.next(),
        traced: vec![false; nn],
        owner: vec![(0, 0); nn],
        lines: Vec::new(),
    }
    .trace(&mut bodies, seeds);
    let chan = outlines(&lines, n);
    let mut river = vec![false; nn];
    let mut oxbow = vec![false; nn];
    let mut body = vec![0u16; nn];
    for (i, c) in chan.iter().enumerate() {
        if c.out < 0 && !keep[i] {
            let line = &lines[c.line as usize];
            (if line.still { &mut oxbow } else { &mut river })[i] = true;
            body[i] = line.body[c.seg as usize];
        }
    }

    // Lakes: basins the flood filled deeper than half a tile, their shores
    // made ragged by a fine noise.
    let ragged = fbm(n, seeds.next(), 14 * ONE, 3);
    let ragged = if mirrored {
        ragged.turned_alike()
    } else {
        ragged
    };
    let depth: Vec<i32> = (0..nn)
        .map(|i| {
            if avoid[i] {
                0
            } else {
                filled.height[i] - mounded[i]
            }
        })
        .collect();
    let mut lake: Vec<bool> = (depth.iter().zip(&ragged.v))
        .map(|(&d, &r)| d > ONE * 3 / 10 + mul(ONE * 4 / 10, r))
        .collect();
    trim_lakes(&mut lake, &depth, n, nn / dials.lake_div.max(1));
    for _ in 0..2 {
        lake = erode_cross(&lake, n);
    }
    for _ in 0..2 {
        lake = dilate_cross(&lake, n);
    }
    // (Rounded: no shore is a staircase.)
    let round = softened(&lake, n);
    for (l, &r) in lake.iter_mut().zip(&round) {
        *l = r > ONE / 2;
    }
    keep_big(&mut lake, n, MIN_LAKE);
    for i in 0..nn {
        if keep[i] {
            lake[i] = false;
        }
        // (A preset's dry ground holds no lake: its bowl is no basin, however
        // the flood sees it.)
        if dry.is_some_and(|d| d[i]) {
            lake[i] = false;
        }
    }
    high_lakes(
        h,
        &filled.height,
        &avoid,
        keep,
        &mut lake,
        &mut body,
        &mut bodies,
        mirrored,
    );
    for i in 0..nn {
        lake[i] |= oxbow[i];
    }
    if mirrored {
        // (Rounding may differ by a hair between the halves.)
        for i in 0..nn / 2 {
            let j = last - i;
            river[j] = river[i];
            lake[j] = lake[i];
            body[j] = body[i];
        }
    }
    for i in 0..nn {
        if !(river[i] || lake[i]) {
            body[i] = 0;
        }
    }
    // Each river runs through the bodies its line crosses, lakes included,
    // and never up. (A turned copy's bodies are the line's own.)
    // A point counts where its tile is under water: river or lake.
    let near = |v: i32| ((v + ONE / 2) >> 16).clamp(0, n as i32 - 1) as usize;
    let tile = |&(x, y): &(i32, i32)| near(y) * n + near(x);
    for line in lines.iter().filter(|l| !l.twin && !l.still) {
        let wet_points = (line.pts.iter().map(tile)).filter(|&i| river[i] || lake[i]);
        bodies.chain(wet_points.map(|i| body[i]));
    }
    bodies.order();
    // The lines' own levels as the bodies have them now (ordering may have
    // lowered a reach), for the current and the fords.
    for line in &mut lines {
        for (l, &b) in line.level.iter_mut().zip(&line.body) {
            *l = bodies.level(b);
        }
    }
    let level = bodies.per_tile(&body);

    // The current, down each river line.
    let mut flow = vec![0u8; nn];
    for (i, c) in chan.iter().enumerate() {
        if river[i] && !lake[i] && c.out < ONE {
            flow[i] = run_of(&lines[c.line as usize], c.seg as usize);
        }
    }
    if mirrored {
        for i in 0..nn / 2 {
            flow[last - i] = gc_sim::Flow::turned(flow[i]);
        }
        // The middle tile of an odd map is its own turned copy: still.
        if nn % 2 == 1 {
            flow[nn / 2] = 0;
        }
    }

    let fords = Carve {
        keep,
        off_keep: &near_keep,
        river: &river,
        lake: &lake,
        body: &body,
        level: &level,
        lines: &lines,
        chan: &chan,
        mirrored,
    }
    .cut(h, seeds);
    Water {
        acc,
        river,
        lake,
        body,
        bodies,
        level,
        flow,
        fords,
    }
}

/// The land with its basins filled, and the order the flood reached the
/// tiles in (lowest first, so every tile comes after the ones it drains to).
struct Flooded {
    height: Vec<i32>,
    order: Vec<u32>,
}

/// Fill every basin that cannot drain to the map's edge: the flood starts
/// at the edge and climbs, always taking the lowest tile next. Ties go to
/// the lowest index, so it is the same on every machine. On `mirrored` land
/// (its own turned copy) a tile and its turned copy are flooded together, so
/// the filled land is its own turned copy too and a river may run anywhere,
/// the middle of the map included.
fn priority_flood(h: &[i32], n: usize, mirrored: bool) -> Flooded {
    let nn = n * n;
    let last = nn - 1;
    let mut height = h.to_vec();
    let mut seen = vec![false; nn];
    let mut order = Vec::with_capacity(nn);
    // Level tiles are taken in the order they were found (a wave spreading
    // from the outlet), not by index: indexes would sweep a filled flat
    // row by row and the drops' ways across it would zigzag.
    let mut seq = 0u32;
    let mut heap = BinaryHeap::with_capacity(nn / 4);
    // The one of a tile and its turned copy that stands for both.
    let one_of = |k: usize| if mirrored { k.min(last - k) } else { k };
    for i in 0..n {
        for (x, y) in [(i, 0), (i, n - 1), (0, i), (n - 1, i)] {
            let k = one_of(y * n + x);
            if !seen[k] {
                seen[k] = true;
                heap.push(Reverse((h[k], seq, k as u32)));
                seq += 1;
            }
        }
    }
    while let Some(Reverse((z, _, i))) = heap.pop() {
        order.push(i);
        if mirrored && last - i as usize != i as usize {
            order.push((last - i as usize) as u32);
        }
        let (x, y) = ((i as usize % n) as i32, (i as usize / n) as i32);
        for (ox, oy) in N8 {
            let (a, b) = (x + ox, y + oy);
            if a < 0 || b < 0 || a >= n as i32 || b >= n as i32 {
                continue;
            }
            let k = one_of(b as usize * n + a as usize);
            if !seen[k] {
                seen[k] = true;
                // A hair above the tile it drained from, so a filled
                // basin still slopes towards its outlet.
                let v = h[k].max(z + 1);
                height[k] = v;
                if mirrored {
                    height[last - k] = v;
                }
                heap.push(Reverse((v, seq, k as u32)));
                seq += 1;
            }
        }
    }
    Flooded { height, order }
}

/// Flow accumulation: each tile's steepest way down (`-1` for tiles on the
/// edge, where water leaves the map), and how many tiles drain through
/// each tile.
fn flow(
    filled: &[i32],
    order: &[u32],
    n: usize,
    rain: &[bool],
    mirrored: bool,
) -> (Vec<u32>, Vec<i32>) {
    let nn = n * n;
    let mut rec = vec![-1i32; nn];
    for y in 1..n - 1 {
        for x in 1..n - 1 {
            let i = y * n + x;
            if mirrored && i >= nn / 2 {
                // The turned way of its turned copy's. (The middle tile of
                // an odd map takes its own.)
                let k = rec[nn - 1 - i];
                if k >= 0 {
                    rec[i] = nn as i32 - 1 - k;
                    continue;
                }
            }
            let z = filled[i];
            let mut best = 0i64;
            for (ox, oy) in N8 {
                let k = ((y as i32 + oy) as usize) * n + (x as i32 + ox) as usize;
                if filled[k] < z {
                    let run = if ox != 0 && oy != 0 { 1414 } else { 1000 };
                    let slope = i64::from(z - filled[k]) * 1_000_000 / run;
                    if slope > best {
                        best = slope;
                        rec[i] = k as i32;
                    }
                }
            }
        }
    }
    let mut acc: Vec<u32> = rain.iter().map(|&r| u32::from(r)).collect();
    // (Every tile's way down is to lower filled ground, which the flood
    // reached before it.)
    for &i in order.iter().rev() {
        let r = rec[i as usize];
        if r >= 0 {
            acc[r as usize] += acc[i as usize];
        }
    }
    for a in &mut acc {
        *a = (*a).max(1);
    }
    (acc, rec)
}

/// The rivers being traced: the land they run over, and those laid so far.
struct Rivers<'a> {
    h: &'a Grid,
    filled: &'a [i32],
    acc: &'a [u32],
    rec: &'a [i32],
    thresh: u32,
    /// Where rivers wander more and less.
    meander: &'a Grid,
    near_keep: &'a Grid,
    dials: &'a Dials,
    mirrored: bool,
    /// The seed of the banks' own wandering.
    seed: u32,
    /// The drainage's tiles a river already runs down.
    traced: Vec<bool>,
    /// The line (from 1) and its point near each tile: 0 where none is.
    owner: Vec<(u32, u32)>,
    lines: Vec<Line>,
}

impl Rivers<'_> {
    /// Every river, longest first, so the rest are its tributaries. Their
    /// reaches in the hills are new `bodies`.
    fn trace(mut self, bodies: &mut Bodies, seeds: &mut Seeds) -> Vec<Line> {
        let nn = self.rec.len();
        let mut has_donor = vec![false; nn];
        for (i, &r) in self.rec.iter().enumerate() {
            if r >= 0 && self.acc[i] > self.thresh && self.acc[r as usize] > self.thresh {
                has_donor[r as usize] = true;
            }
        }
        // How far each head's water runs to leave the map.
        let run = |mut i: usize| {
            let mut far = 0u32;
            while self.rec[i] >= 0 {
                i = self.rec[i] as usize;
                far += 1;
            }
            far
        };
        let mut heads: Vec<(u32, usize)> = (0..nn)
            .filter(|&i| self.acc[i] > self.thresh && !has_donor[i])
            .map(|i| (run(i), i))
            .collect();
        heads.sort_by_key(|&(far, i)| (Reverse(far), i));
        for (_, head) in heads {
            self.river(head, bodies, seeds);
        }
        self.lines
    }

    /// Lay the river whose water rises at `head`, unless it is only a stub.
    fn river(&mut self, head: usize, bodies: &mut Bodies, seeds: &mut Seeds) {
        let n = self.h.n;
        let mut path = Vec::new();
        let mut i = head as i32;
        // Down the drainage until it leaves the map or meets a river.
        let mut join = None;
        while i >= 0 {
            let c = i as usize;
            if self.owner[c].0 != 0 {
                join = Some(self.owner[c]);
                break;
            }
            if self.traced[c] {
                break;
            }
            path.push(c);
            i = self.rec[c];
        }
        // Water that has come to the map's edge leaves it there: it does not
        // run along it.
        let from_edge = |c: usize| {
            let (x, y) = (c % n, c / n);
            x.min(y).min(n - 1 - x).min(n - 1 - y)
        };
        let out = (path.iter()).position(|&c| from_edge(c) <= LEAVES);
        if let Some(k) = out
            && (k >= MIN_RIVER || i < 0)
            && path.len() - k > 2 * LEAVES
        {
            path.truncate(k + 1);
            while let Some(&c) = path.last()
                && from_edge(c) > 0
            {
                let nearer = field::n4(c, n).min_by_key(|&t| from_edge(t));
                path.extend(nearer);
            }
            (i, join) = (-1, None);
        }
        let m = path.len();
        let to_edge = i < 0;
        if m < MIN_RIVER {
            return;
        }
        let at_tile = |c: usize| ((c % n) as i32 * ONE, (c / n) as i32 * ONE);
        let mut course: Vec<At> = (path.iter().enumerate())
            .map(|(k, &c)| {
                let (x, y) = at_tile(c);
                At {
                    x,
                    y,
                    u: k as i32 * ONE,
                }
            })
            .collect();
        if !to_edge {
            // The river it runs into has wandered off the way the drainage
            // took: go on to its nearest point.
            let from = course[m - 1];
            let (line, k) = *join.get_or_insert_with(|| self.nearest_point(from));
            let to = self.lines[line as usize - 1].pts[k as usize];
            let far = hypot(to.0 - from.x, to.1 - from.y);
            let steps = (far / (2 * ONE)).max(1);
            for s in 1..=steps {
                course.push(At {
                    x: from.x + (i64::from(to.0 - from.x) * i64::from(s) / i64::from(steps)) as i32,
                    y: from.y + (i64::from(to.1 - from.y) * i64::from(s) / i64::from(steps)) as i32,
                    u: from.u,
                });
            }
        }
        let mouth = join.map(|(line, k)| {
            let l = &self.lines[line as usize - 1];
            (l.level[k as usize], l.body[k as usize])
        });
        for &c in &path {
            self.traced[c] = true;
            if self.mirrored {
                self.traced[n * n - 1 - c] = true;
            }
        }
        // As wide as its flow.
        let widest = self.dials.widest;
        let mut most = 0;
        let width: Vec<i32> = (path.iter())
            .map(|&c| {
                most = self.acc[c].max(most);
                let ratio =
                    ((i64::from(most) << 17) / i64::from(self.thresh)).min(i64::from(64 * ONE));
                (MIN_WIDTH + 2 * sqrt(ratio as i32)).min(widest)
            })
            .collect();
        let step = |u: i32| ((u >> 16).max(0) as usize).min(m - 1);
        let width_at = |u: i32| width[step(u)];
        // The staircase a drop's way takes across flat ground, ironed out.
        smooth_course(&mut course);
        // On mirrored land, keep off the way its own turned copy takes.
        let mut twin_way = vec![false; if self.mirrored { n * n } else { 0 }];
        if self.mirrored {
            for &c in &path {
                let j = n * n - 1 - c;
                let (x, y) = ((j % n) as i32, (j / n) as i32);
                for yy in (y - 8).max(0)..(y + 9).min(n as i32) {
                    for xx in (x - 8).max(0)..(x + 9).min(n as i32) {
                        twin_way[yy as usize * n + xx as usize] = true;
                    }
                }
            }
        }
        let room = |p: At| {
            let (x, y) = ((p.x + ONE / 2) >> 16, (p.y + ONE / 2) >> 16);
            let side = n as i32;
            let off = x.min(y).min(side - 1 - x).min(side - 1 - y);
            if off < 5 {
                return 0;
            }
            // (A river that is not leaving the map keeps well off its edge.)
            let inland = smoothstep(4 * ONE, 20 * ONE, off * ONE);
            let c = y as usize * n + x as usize;
            if self.owner[c].0 != 0 || (self.mirrored && twin_way[c]) {
                return 0;
            }
            let clear = smoothstep((AVOID + 1) * ONE, (AVOID + 4) * ONE, self.near_keep.v[c]);
            // Low flat ground lets it go where it likes; it stays in its
            // valley where the sides stand over it.
            let over = self.h.v[c] - self.filled[path[step(p.u)]].max(WATER_LINE);
            let flat = smoothstep(ONE * 28 / 10, ONE / 2, over);
            mul(mul(clear, flat), inland)
        };
        let drained = course.clone();
        course::swing(&mut course, seeds.next(), &room);
        // Some reaches wind far more than others.
        let free = |p: At| {
            let room = room(p);
            if room == 0 {
                return 0;
            }
            let tile = |v: i32| ((v + ONE / 2) >> 16) as usize;
            let wild =
                ONE * 15 / 100 + mul(ONE * 85 / 100, self.meander.v[tile(p.y) * n + tile(p.x)]);
            mul(room, mul(wild, self.dials.bends)).min(ONE)
        };
        let mut loops = course::wander(&mut course, course::ROUNDS, &width_at, &free);
        // On mirrored land its turned copy wanders as it does: where the two
        // would run into each other it keeps nearer the way it drained, and
        // at last to it.
        let far = (n as i32 - 1) * ONE;
        let meets = |course: &[At]| {
            course.iter().any(|p| {
                let twin = At {
                    x: far - p.x,
                    y: far - p.y,
                    ..*p
                };
                let c = (((p.y + ONE / 2) >> 16) * n as i32 + ((p.x + ONE / 2) >> 16)) as usize;
                !twin_way[c] && !clear_of(course, twin, width_at(p.u) + 2 * ONE)
            })
        };
        if self.mirrored && meets(&course) {
            course = drained.clone();
            loops = course::wander(&mut course, course::ROUNDS / 3, &width_at, &free);
            if meets(&course) {
                (course, loops) = (drained, Vec::new());
            }
        }
        // The water's level down the river: the lowest drained land under
        // and beside the channel, less the channel's depth, never rising
        // downstream and never ending below the river it joins.
        let mut lv: Vec<i32> = (course.iter())
            .map(|p| {
                lowest_under(&self.h.v, self.filled, n, (p.x, p.y), width_at(p.u)).max(WATER_LINE)
            })
            .collect();
        for k in 1..lv.len() {
            lv[k] = lv[k].min(lv[k - 1]);
        }
        if let Some((level, _)) = mouth {
            for v in &mut lv {
                *v = (*v).max(level);
            }
        }
        // Flat reaches, each at the level it falls to by its end.
        let mut body = vec![0u16; lv.len()];
        for start in (0..lv.len()).step_by(REACH_POINTS) {
            let end = (start + REACH_POINTS).min(lv.len());
            let b = bodies.add(lv[end - 1]);
            for k in start..end {
                lv[k] = bodies.level(b);
                body[k] = b;
            }
        }
        if let (Some((level, b)), Some(l), Some(bd)) = (mouth, lv.last_mut(), body.last_mut()) {
            (*l, *bd) = (level, b);
        }
        // Loops it cut off on low ground still hold water.
        let mut left = Vec::new();
        for gone in loops.iter().rev() {
            if left.len() >= OXBOWS
                || !course
                    .iter()
                    .zip(&lv)
                    .any(|(p, &l)| l == WATER_LINE && (p.u - gone[0].u).abs() < 6 * ONE)
            {
                continue;
            }
            let w = width_at(gone[0].u);
            let ok = |p: &At| {
                let c = ((p.y >> 16) as usize) * n + (p.x >> 16) as usize;
                free(*p) > 0
                    && self.h.v[c] < WATER_LINE + 3 * ONE
                    && clear_of(&course, *p, w / 2 + ONE * 26 / 10)
            };
            // Its longest piece clear of the river as it now runs.
            let kept = (gone.split(|p| !ok(p))).max_by_key(|piece| piece.len());
            if let Some(piece) = kept
                && piece.len() >= 8
            {
                left.push((piece.to_vec(), w * 7 / 10));
            }
        }
        let arms = self.arms(&course, &width_at, &free, seeds);
        let mut added = vec![self.line(&course, &width_at, &lv, &body, false, seeds)];
        for (arm, from, to) in arms {
            // The arm's water is the river's beside it.
            let beside = |k: usize| from + k * (to - from) / (arm.len() - 1);
            let l: Vec<i32> = (0..arm.len()).map(|k| lv[beside(k)]).collect();
            let b: Vec<u16> = (0..arm.len()).map(|k| body[beside(k)]).collect();
            let narrow = |u: i32| (width_at(u) * 6 / 10).max(MIN_WIDTH);
            added.push(self.line(&arm, &narrow, &l, &b, false, seeds));
        }
        for (piece, w) in left {
            let zero = vec![WATER_LINE; piece.len()];
            let none = vec![0; piece.len()];
            added.push(self.line(&piece, &|_| w, &zero, &none, true, seeds));
        }
        for line in added {
            let twin = self.mirrored.then(|| line.turned(n));
            for l in std::iter::once(line).chain(twin) {
                self.own(&l);
                self.lines.push(l);
            }
        }
    }

    /// The point of the lines laid so far nearest `p`, as [`Rivers::owner`]
    /// has them.
    fn nearest_point(&self, p: At) -> (u32, u32) {
        let mut best = (i32::MAX, (1, 0));
        for (l, line) in (1u32..).zip(&self.lines).filter(|(_, l)| !l.still) {
            for (k, q) in (0u32..).zip(&line.pts) {
                let d = hypot(q.0 - p.x, q.1 - p.y);
                if d < best.0 {
                    best = (d, (l, k));
                }
            }
        }
        best.1
    }

    /// Mark the tiles near `line`, about to be laid, as its own.
    fn own(&mut self, line: &Line) {
        let n = self.h.n as i32;
        let id = self.lines.len() as u32 + 1;
        for (k, &(px, py)) in line.pts.iter().enumerate() {
            let r = (line.width(k) / 2 + 3 * ONE) >> 16;
            let (cx, cy) = (px >> 16, py >> 16);
            for y in (cy - r).max(0)..(cy + r + 1).min(n) {
                for x in (cx - r).max(0)..(cx + r + 1).min(n) {
                    let o = &mut self.owner[(y * n + x) as usize];
                    // (A still loop is nothing to flow into.)
                    if o.0 == 0 && !line.still {
                        *o = (id, k as u32);
                    }
                }
            }
        }
    }

    /// Where a big river parts: second arms round islands, each from one
    /// of the course's points to another.
    fn arms(
        &self,
        course: &[At],
        width: &dyn Fn(i32) -> i32,
        free: &dyn Fn(At) -> i32,
        seeds: &mut Seeds,
    ) -> Vec<(Vec<At>, usize, usize)> {
        let mut out = Vec::new();
        let mut from = 14 + (seeds.next() % 24) as usize;
        loop {
            let span = 15 + (seeds.next() % 18) as usize;
            let wide = 11 * ONE + mul(9 * ONE, seeds.unit());
            let chance = seeds.unit();
            let to = from + span;
            if to + 12 >= course.len() {
                return out;
            }
            let (a, b) = (course[from], course[to]);
            let w = width(a.u);
            if w < PARTS || chance > self.dials.parts {
                from += 12;
                continue;
            }
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len = hypot(dx, dy).max(ONE);
            let (nx, ny) = (-div(dy, len), div(dx, len));
            // How far the river itself swings off the straight way: the
            // arm takes the other side.
            let mid = course[from + span / 2];
            let swing = mul(mid.x - (a.x + dx / 2), nx) + mul(mid.y - (a.y + dy / 2), ny);
            let side = if swing > 0 { -1 } else { 1 };
            let off = side * (wide - swing.abs()).max(3 * ONE);
            let steps = span as i32;
            let lean = seeds.unit();
            let arm: Vec<At> = (0..=steps)
                .map(|k| {
                    let t = k * ONE / steps;
                    // A lopsided bow, with a wobble of its own.
                    let s = lerp(t, mul(t, t), lean);
                    let bow = Angle((s / 2) as u16).sin().raw();
                    let wob = Angle((t * 3 / 2 + lean) as u16).sin().raw();
                    let o = mul(off, bow) + mul(mul(2 * ONE, wob), bow);
                    At {
                        x: a.x + mul(dx, t) + mul(nx, o),
                        y: a.y + mul(dy, t) + mul(ny, o),
                        u: a.u,
                    }
                })
                .collect();
            let apart = w + ONE * 5 / 2;
            let clear = (len > 20 * ONE)
                && arm[4..arm.len() - 4]
                    .iter()
                    .all(|&p| free(p) > ONE / 5 && clear_of(course, p, apart));
            if clear {
                out.push((arm, from, to));
                from = to + 16;
            } else {
                from += 8;
            }
        }
    }

    /// A course rounded off as a line, each of its banks wandering on its
    /// own: wide slack pools, narrows, coves and spits.
    fn line(
        &self,
        course: &[At],
        width: &dyn Fn(i32) -> i32,
        level: &[i32],
        body: &[u16],
        still: bool,
        seeds: &mut Seeds,
    ) -> Line {
        // (Each course point carries its own index through the rounding.)
        let held: Vec<At> = (course.iter().enumerate())
            .map(|(k, p)| At {
                u: k as i32 * ONE,
                ..*p
            })
            .collect();
        let fine = course::smooth(&held, 2);
        let salt = seeds.next() ^ self.seed;
        let noise = |arc: i64, cell: i64, k: u32| {
            value_noise(
                salt.wrapping_add(k.wrapping_mul(0x9e37_79b9)),
                arc / cell,
                7 * 65536,
            ) - ONE / 2
        };
        let total = fine.len();
        let mut arc = 0i64;
        let mut line = Line {
            pts: Vec::with_capacity(total),
            banks: Vec::with_capacity(total),
            body: Vec::with_capacity(total),
            level: Vec::with_capacity(total),
            still,
            twin: false,
        };
        for (k, p) in fine.iter().enumerate() {
            if k > 0 {
                arc += i64::from(hypot(p.x - fine[k - 1].x, p.y - fine[k - 1].y));
            }
            let c = ((p.u + ONE / 2) >> 16) as usize;
            let c = c.min(course.len() - 1);
            let w = width(course[c].u);
            // Pools and narrows, both banks together.
            let pool = ONE + mul(ONE * 60 / 100, noise(arc, 19, 0));
            // It rises as a spring; a lake it left tapers at both ends.
            let ends = (k.min(if still { total - 1 - k } else { usize::MAX })).min(24) as i32;
            let w = mul(mul(w, pool), ONE * 45 / 100 + ONE * 55 / 100 * ends / 24);
            let bank = |side: u32| {
                let broad = mul(ONE * 70 / 100, noise(arc, 11, side));
                let rough = mul(ONE * 12 / 10, noise(arc, 4, side + 2));
                let rough = mul(rough, div(w, 5 * ONE).min(ONE));
                (mul(w / 2, ONE + broad) + rough).max(LEAST_HALF)
            };
            line.pts.push((p.x, p.y));
            line.banks.push((bank(1), bank(2)));
            line.body.push(body[c]);
            line.level.push(level[c]);
        }
        line
    }
}

/// Whether every point of `course` is further than `d` from `p`.
fn clear_of(course: &[At], p: At, d: i32) -> bool {
    course
        .iter()
        .all(|q| (q.x - p.x).abs() > d || (q.y - p.y).abs() > d || hypot(q.x - p.x, q.y - p.y) > d)
}

/// Iron out the staircase a drop's way takes across filled, flat ground:
/// each point the mean of those within twelve of it, fewer near the ends.
fn smooth_course(course: &mut [At]) {
    const SMOOTH: usize = 12;
    let was = course.to_vec();
    let m = was.len();
    for (k, p) in course.iter_mut().enumerate() {
        let r = SMOOTH.min(k).min(m - 1 - k);
        let (mut x, mut y) = (0i64, 0i64);
        for q in &was[k - r..=k + r] {
            x += i64::from(q.x);
            y += i64::from(q.y);
        }
        let count = 2 * r as i64 + 1;
        (p.x, p.y) = ((x / count) as i32, (y / count) as i32);
    }
}

/// Where a river's water would stand at `p` (fixed-point tiles), as wide
/// as `width`: [`INCISE`] under the lowest drained land `filled` within its
/// channel and a tile beside it, and never above the lowest ground `h`
/// there (so no river is perched over the land it runs through).
fn lowest_under(h: &[i32], filled: &[i32], n: usize, p: (i32, i32), width: i32) -> i32 {
    let r = width / 2 + ONE;
    let reach = (r >> 16) + 1;
    let (cx, cy) = (p.0 >> 16, p.1 >> 16);
    let mut low = i32::MAX;
    for y in (cy - reach).max(0)..(cy + reach + 1).min(n as i32) {
        for x in (cx - reach).max(0)..(cx + reach + 1).min(n as i32) {
            let (dx, dy) = (x * ONE - p.0, y * ONE - p.1);
            if i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy)
                <= i64::from(r) * i64::from(r)
            {
                let i = y as usize * n + x as usize;
                low = low.min((filled[i] - INCISE).min(h[i]));
            }
        }
    }
    if low == i32::MAX {
        let i = (cy.clamp(0, n as i32 - 1) as usize) * n + cx.clamp(0, n as i32 - 1) as usize;
        (filled[i] - INCISE).min(h[i])
    } else {
        low
    }
}

/// For each tile, the river whose outline it is deepest in or nearest to
/// (`out` is [`i32::MAX`] further than [`SHORE`] from any).
fn outlines(lines: &[Line], n: usize) -> Vec<Near> {
    let none = Near {
        out: i32::MAX,
        line: 0,
        seg: 0,
    };
    let mut out = vec![none; n * n];
    for (l, line) in lines.iter().enumerate() {
        for k in 0..line.pts.len().saturating_sub(1) {
            let ((ax, ay), (bx, by)) = (line.pts[k], line.pts[k + 1]);
            let ((la, ra), (lb, rb)) = (line.banks[k], line.banks[k + 1]);
            let (ex, ey) = (i64::from(bx - ax), i64::from(by - ay));
            let len2 = (ex * ex + ey * ey).max(1);
            let pad = la.max(ra).max(lb).max(rb) + SHORE * ONE;
            let lo = |a: i32, b: i32| ((a.min(b) - pad) >> 16).max(0);
            let hi = |a: i32, b: i32| (((a.max(b) + pad) >> 16) + 1).min(n as i32 - 1);
            for y in lo(ay, by)..=hi(ay, by) {
                for x in lo(ax, bx)..=hi(ax, bx) {
                    let (px, py) = (i64::from(x * ONE - ax), i64::from(y * ONE - ay));
                    let t = ((px * ex + py * ey) * i64::from(ONE) / len2).clamp(0, i64::from(ONE));
                    let (qx, qy) = (px - ((ex * t) >> 16), py - ((ey * t) >> 16));
                    let d = hypot(qx as i32, qy as i32);
                    // Which bank it is on, looking down the river.
                    let (a, b) = if ex * py - ey * px < 0 {
                        (la, lb)
                    } else {
                        (ra, rb)
                    };
                    let off = d - lerp(a, b, t as i32);
                    let i = y as usize * n + x as usize;
                    if off < out[i].out && off <= SHORE * ONE {
                        out[i] = Near {
                            out: off,
                            line: l as u32,
                            seg: k as u32,
                        };
                    }
                }
            }
        }
    }
    out
}

/// How fast a river `width` wide (fixed-point tiles) runs, as a
/// `gc_sim::Flow` speed: fast where it is narrow or falling fast (rapids,
/// the lip of a fall), slow where it is wide. Written rivers run by the
/// same rule.
pub(crate) fn current(width: i32, rapids: bool) -> u8 {
    if width < 3 * ONE || rapids {
        3
    } else if width < 6 * ONE {
        2
    } else {
        1
    }
}

/// How high a river's bank stands over its water `d` (fixed-point tiles)
/// out from the shore: a gentle bank a little above the water, steeper
/// right at the shore so the channel's edge is never a cliff. Written
/// rivers' banks follow it too.
pub(crate) fn bank_rise(d: i32) -> i32 {
    (ONE / 2 + mul(d, ONE * 6 / 100)).min(ONE * 12 / 100 + mul(d, ONE * 30 / 100))
}

/// The current on stretch `k` of a line: the way it runs (lines run from
/// source to mouth), fast where the river is narrow and slow where it is
/// wide, as a `gc_sim::Flow` byte.
fn run_of(line: &Line, k: usize) -> u8 {
    let k = k.min(line.pts.len() - 2);
    let (a, b) = (line.pts[k], line.pts[k + 1]);
    let way = gc_fixed::FxVec2::new(
        gc_fixed::Fx::from_raw(b.0 - a.0),
        gc_fixed::Fx::from_raw(b.1 - a.1),
    );
    if way == gc_fixed::FxVec2::ZERO {
        return 0;
    }
    // Falling fast (rapids, the lip of a fall): fast whatever its width.
    let fall = line.level[k] - line.level[k + 1];
    let run = hypot(b.0 - a.0, b.1 - a.1).max(1);
    let rapids = i64::from(fall) * i64::from(ONE) > i64::from(RAPIDS) * i64::from(run);
    gc_sim::Flow::byte(Angle::of_vec(way), current(line.width(k), rapids))
}

/// A mask's edge as a soft slope: 0 well outside, [`ONE`] well inside, half
/// at its rounded-off outline, about 0.4 a tile across it.
fn softened(m: &[bool], n: usize) -> Vec<i32> {
    let g = Grid {
        n,
        v: m.iter().map(|&b| if b { ONE } else { 0 }).collect(),
    };
    g.blur(1, 2).v
}

/// Shrink a mask by a tile (a tile stays only if it and its four
/// neighbours are in it; outside the map counts as out).
fn erode_cross(m: &[bool], n: usize) -> Vec<bool> {
    let mut out = vec![false; n * n];
    for y in 1..n.saturating_sub(1) {
        for x in 1..n - 1 {
            let i = y * n + x;
            out[i] = m[i] && m[i - 1] && m[i + 1] && m[i - n] && m[i + n];
        }
    }
    out
}

/// Grow a mask by a tile (a tile is in if it or a neighbour was).
fn dilate_cross(m: &[bool], n: usize) -> Vec<bool> {
    let mut out = m.to_vec();
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            if m[i] {
                continue;
            }
            out[i] = (x > 0 && m[i - 1])
                || (x + 1 < n && m[i + 1])
                || (y > 0 && m[i - n])
                || (y + 1 < n && m[i + n]);
        }
    }
    out
}

/// Clear every connected patch of the mask no bigger than `min` tiles.
fn keep_big(m: &mut [bool], n: usize, min: usize) {
    for patch in patches(m, n) {
        if patch.len() <= min {
            for i in patch {
                m[i] = false;
            }
        }
    }
}

/// A lake bigger than `max` tiles keeps only its deepest `max` tiles (a
/// big flat basin would otherwise drown a whole region).
fn trim_lakes(m: &mut [bool], depth: &[i32], n: usize, max: usize) {
    for patch in patches(m, n) {
        if patch.len() <= max {
            continue;
        }
        let mut d: Vec<i32> = patch.iter().map(|&i| depth[i]).collect();
        d.sort_unstable_by(|a, b| b.cmp(a));
        let floor = d[max];
        for i in patch {
            if depth[i] <= floor {
                m[i] = false;
            }
        }
    }
}

/// Give each lake its level: a basin whose water would stand at least
/// [`HIGH`] over the map's line is a high lake at its own level, as deep as
/// the land lets it be: [`INCISE`] under the basin's brim, and no higher
/// than the highest ground the lake covers (a big basin keeps only its
/// deepest part). Its water fills the basin under that level, and a basin
/// too shallow or small for that is no lake. Other lakes stay at the line.
#[allow(clippy::too_many_arguments)]
fn high_lakes(
    h: &Grid,
    filled: &[i32],
    avoid: &[bool],
    keep: &[bool],
    lake: &mut [bool],
    body: &mut [u16],
    bodies: &mut Bodies,
    mirrored: bool,
) {
    let n = h.n;
    let last = n * n - 1;
    for patch in patches(lake, n) {
        // (A lake's turned copy is done with it, at the same level.)
        let alone = !mirrored || patch.contains(&(last - patch[0]));
        if !alone && last - patch[patch.len() - 1] < patch[0] {
            continue;
        }
        let brim = patch.iter().map(|&i| filled[i]).min().unwrap_or(0);
        let top = patch.iter().map(|&i| h.v[i]).max().unwrap_or(0);
        let lv = (brim - INCISE).min(top);
        if lv < WATER_LINE + super::levels::HIGH {
            for &i in &patch {
                body[i] = 0;
                if !alone {
                    body[last - i] = 0;
                }
            }
            continue;
        }
        for &i in &patch {
            lake[i] = false;
            if !alone {
                lake[last - i] = false;
            }
        }
        // The basin under the level, from the patch's tiles that are under
        // it, four ways round.
        let mut basin: Vec<usize> = patch.iter().copied().filter(|&i| h.v[i] < lv).collect();
        let mut seen = vec![false; n * n];
        for &i in &basin {
            seen[i] = true;
        }
        let mut head = 0;
        while let Some(&i) = basin.get(head) {
            head += 1;
            for k in field::n4(i, n) {
                if !seen[k] && !keep[k] && !avoid[k] && h.v[k] < lv {
                    seen[k] = true;
                    basin.push(k);
                }
            }
        }
        if basin.len() < MIN_LAKE {
            continue;
        }
        let b = bodies.add(lv);
        for i in basin {
            lake[i] = true;
            body[i] = b;
            if mirrored {
                lake[last - i] = true;
                body[last - i] = b;
            }
        }
    }
}

/// How high (fixed-point tiles) a bank stands over the water `out` tiles
/// from it. Under a tile out it says just where the water ends: with the
/// channel's edge [`EDGE`] deep on the next tile's middle, the ground drawn
/// between the two comes up through the surface `out` from this one, so a
/// shore follows its line and not the tiles.
///
/// Past that the bank climbs as `lie` has it, 0 to [`ONE`]: a low meadow the
/// first flood covers, a hollow behind it, a dry rise. So a flood's edge
/// wanders over the ground as the ground does.
fn shore_rise(out: i32, lie: i32) -> i32 {
    let lip = if out < ONE * 9 / 10 {
        div(mul(EDGE, out.max(0)), ONE - out.max(0))
    } else {
        ONE
    };
    let away = smoothstep(0, 5 * ONE, out);
    let uneven = mul(ONE * 75 / 100, mul(lie, away));
    lip.min(ONE * 36 / 100 + mul(out, ONE * 35 / 1000) + uneven)
}

/// How deep a channel is at its edge, fixed-point tiles.
const EDGE: i32 = ONE * 62 / 100;

/// What the valleys, channels and lake floors are cut from.
struct Carve<'a> {
    keep: &'a [bool],
    off_keep: &'a Grid,
    river: &'a [bool],
    lake: &'a [bool],
    body: &'a [u16],
    /// The level of each tile's body.
    level: &'a [i32],
    lines: &'a [Line],
    chan: &'a [Near],
    mirrored: bool,
}

impl Carve<'_> {
    /// Cut the valleys, channels and lake floors into `h`, then lay
    /// shallows across the long rivers. Each eases down to its own water's
    /// level (the nearest water's, off it). Tiles to keep are never
    /// touched. Returns the middle of each ford.
    fn cut(&self, h: &mut Grid, seeds: &mut Seeds) -> Vec<(i32, i32)> {
        let n = h.n;
        let nn = n * n;
        let wet: Vec<bool> = (0..nn).map(|i| self.river[i] || self.lake[i]).collect();
        let level = self.level;
        let (dist, near) = nearest(&wet, level, n, 42, WATER_LINE);
        // Low water's own valleys reach in among the high water's, and a
        // lower reach's among a higher one's, but neither cuts a bank under
        // the level of any water beside it.
        let high = level.iter().any(|&l| l > WATER_LINE);
        let guard = high.then(|| highest_near(&wet, level, n, BANK_GUARD));
        let low_dist = high.then(|| {
            let low: Vec<bool> = (0..nn).map(|i| wet[i] && level[i] == WATER_LINE).collect();
            distance(&low, n, 42)
        });
        let dry: Vec<bool> = wet.iter().map(|&w| !w).collect();
        let inner = distance(&dry, n, 4);
        let shores = softened(self.lake, n);
        // How far a dry tile's middle is from the water's own outline.
        let out = |i: usize| {
            let shore = ((ONE / 2 - shores[i]) * 5 / 2).max(0);
            let line = self.chan[i].out.max(0);
            let close = shore.min(line);
            if dist.v[i] < 2 * ONE && close < ONE {
                close
            } else {
                (dist.v[i] - ONE / 2).max(ONE / 2)
            }
        };
        // How far the valley reaches varies from place to place: 8 to 42
        // tiles.
        // (No noise of its own may part mirrored land from its turned copy.)
        let alike = |g: Grid| if self.mirrored { g.turned_alike() } else { g };
        let reach = {
            let f = warp(
                &fbm(n, seeds.next(), n as i32 * ONE / 6, 4),
                seeds,
                30 * n as i32 * ONE / 512,
                n as i32 * ONE / 5,
            );
            alike(f.map(|v| 8 * ONE + mul(34 * ONE, v)))
        };
        let lie = alike(fbm(n, seeds.next(), 13 * ONE, 3));
        // (Mirrored land's second half is copied from the first below.)
        let own = if self.mirrored { nn.div_ceil(2) } else { nn };
        for i in 0..own {
            if self.keep[i] {
                continue;
            }
            let z = h.v[i];
            let keep_fade = smoothstep(0, AVOID * ONE, self.off_keep.v[i]);
            let valley = |d: i32| {
                let s = smoothstep(reach.v[i], 0, d);
                mul(mul(s, sqrt(s)), keep_fade)
            };
            // The least the bank may be cut to: the highest water beside it.
            let floor = guard.as_ref().map_or(i32::MIN, |g| z.min(g[i] + ONE / 16));
            let d = dist.v[i];
            let v = valley(d);
            if v > 0 && !wet[i] {
                h.v[i] = lerp(z, z.min(near[i] + shore_rise(out(i), lie.v[i])), v).max(floor);
            }
            if let Some(low) = &low_dist
                && near[i] > WATER_LINE
            {
                let d = low.v[i];
                let v = valley(d);
                if v > 0 {
                    let cut = lerp(z, z.min(WATER_LINE + bank_rise(d)), v);
                    h.v[i] = h.v[i].min(cut.max(floor));
                }
            }
            if wet[i] {
                let in_by = (inner.v[i] - ONE).clamp(0, 3 * ONE);
                let bed = level[i] - EDGE - mul(in_by, ONE * 32 / 100);
                h.v[i] = h.v[i].min(bed);
            }
        }
        if self.mirrored {
            for i in 0..nn / 2 {
                h.v[nn - 1 - i] = h.v[i];
            }
        }
        self.fords(h, seeds)
    }

    /// Shallows where each long river is narrowest: the bed is raised to just
    /// under its water's level, in a disc as wide as the river, fading out into
    /// the deep. Never where the river falls from one reach to the next, and on
    /// high water only its own body's tiles are raised. Returns the middle of
    /// each.
    fn fords(&self, h: &mut Grid, seeds: &mut Seeds) -> Vec<(i32, i32)> {
        let n = h.n as i32;
        let mut out = Vec::new();
        // (A turned copy's fords are laid with the line's own.)
        for line in self.lines.iter().filter(|l| !l.twin && !l.still) {
            let m = line.pts.len();
            // Length of the river in whole tiles.
            let mut cum = Vec::with_capacity(m);
            let mut total = 0i64;
            cum.push(0i64);
            for w in line.pts.windows(2) {
                total += i64::from(hypot(w[1].0 - w[0].0, w[1].1 - w[0].1));
                cum.push(total);
            }
            let tiles = (total >> 16) as i32;
            let widest = (0..m).map(|k| line.width(k)).max().unwrap_or(0);
            if tiles < 28 {
                continue;
            }
            // Wide rivers are crossed more often: they are the ones that cut
            // the land in two.
            let spacing = if widest >= WIDE_RIVER {
                FORD_SPACING * 2 / 3
            } else {
                FORD_SPACING
            };
            let count = (tiles / spacing).max(1);
            for j in 0..count {
                // The middle of its stretch (a river is narrowest at its
                // source, which is no place for a ford).
                let a = total * i64::from(j) / i64::from(count);
                let b = total * i64::from(j + 1) / i64::from(count);
                let lo = (a + (b - a) / 5).max(3 * i64::from(ONE));
                let hi = (b - (b - a) / 5).min(total - 3 * i64::from(ONE));
                let mut best: Option<(i32, usize)> = None;
                for k in (0..m).step_by(3) {
                    if cum[k] < lo || cum[k] >= hi {
                        continue;
                    }
                    let (x, y) = (line.pts[k].0 >> 16, line.pts[k].1 >> 16);
                    if x < 8 || y < 8 || x >= n - 8 || y >= n - 8 {
                        continue;
                    }
                    // (on one flat reach, clear of a fall)
                    let around = k.saturating_sub(FORD_CLEAR)..(k + FORD_CLEAR + 1).min(m);
                    if line.body[around].iter().any(|&b| b != line.body[k]) {
                        continue;
                    }
                    let score = line.width(k) + 2 * seeds.unit();
                    if best.is_none_or(|(s, _)| score < s) {
                        best = Some((score, k));
                    }
                }
                let Some((_, k)) = best else { continue };
                let (fx, fy) = line.pts[k];
                let b = line.body[k];
                // Wide enough to cross the whole river, fading out beyond.
                let inner = (3 * ONE).max(line.width(k) / 2 + ONE);
                let outer = inner + 3 * ONE;
                let reach = (outer >> 16) + 1;
                let (cx, cy) = (fx >> 16, fy >> 16);
                for y in (cy - reach).max(0)..(cy + reach + 2).min(n) {
                    for x in (cx - reach).max(0)..(cx + reach + 2).min(n) {
                        let i = (y * n + x) as usize;
                        if self.keep[i] || (b != 0 && self.body[i] != b) {
                            continue;
                        }
                        let d = hypot(x * ONE - fx, y * ONE - fy);
                        let f = smoothstep(outer, inner, d);
                        if f > 0 {
                            let shallow = line.level[k] - ONE / 5;
                            let v = h.v[i].max(lerp(h.v[i], shallow, f));
                            h.v[i] = v;
                            if self.mirrored {
                                let twin = (n * n) as usize - 1 - i;
                                h.v[twin] = v;
                            }
                        }
                    }
                }
                out.push((cx, cy));
                if self.mirrored {
                    out.push((n - 1 - cx, n - 1 - cy));
                }
            }
        }
        out
    }
}

/// The highest level of the water within `r` tiles (eight ways) of each
/// tile ([`WATER_LINE`] with none): what a bank there must stand over.
fn highest_near(wet: &[bool], level: &[i32], n: usize, r: usize) -> Vec<i32> {
    let mut rows = vec![WATER_LINE; n * n];
    for y in 0..n {
        for x in 0..n {
            let mut best = WATER_LINE;
            for xx in x.saturating_sub(r)..(x + r + 1).min(n) {
                let k = y * n + xx;
                if wet[k] {
                    best = best.max(level[k]);
                }
            }
            rows[y * n + x] = best;
        }
    }
    let mut out = vec![WATER_LINE; n * n];
    for y in 0..n {
        for x in 0..n {
            out[y * n + x] = (y.saturating_sub(r)..(y + r + 1).min(n))
                .map(|yy| rows[yy * n + x])
                .max()
                .unwrap_or(WATER_LINE);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    /// Water deeper than this below the line can't be waded (the nav
    /// rules' ford depth).
    const DEEP: i32 = ONE * 35 / 100;
    use super::super::{Dials, erode, shape};
    use super::*;
    use crate::generate::plateaus;
    use crate::wilds::Wildness;

    /// Land and clearings as `grow` makes them just before the water.
    fn land(n: usize, seed: u64, wild: Wildness) -> (Grid, Vec<bool>, Seeds, Dials) {
        let dials = Dials::of(wild);
        let mut seeds = Seeds::new(seed);
        let starts = plateaus(n as u32);
        let near = Grid::from_fn(n, |x, y| {
            starts
                .iter()
                .map(|&(sx, sy)| hypot((x as i32 - sx) * ONE, (y as i32 - sy) * ONE))
                .min()
                .unwrap()
        });
        let s = |t: i32| (i64::from(t) * n as i64 / 512) as i32;
        let calm = near.map(|d| smoothstep(s(95) * ONE, s(55) * ONE, d));
        let (raw, parts) = shape::raw_land(n, &mut seeds, &dials, &calm);
        let benched = shape::terrace(&raw, &mut seeds, &dials);
        let mut h = shape::massifs(&benched, &parts, &mut seeds, &dials);
        erode::erode(&mut h, seeds.next(), 70_000 * n * n / (512 * 512));
        erode::thermal(&mut h, ONE * 18 / 10, 4);
        for &st in &starts {
            let shape = super::super::clearing_shape(&mut seeds);
            super::super::flatten_clearing(&mut h, st, shape);
        }
        let open = s(40);
        let keep = near.v.iter().map(|&d| d <= open * ONE).collect();
        (h, keep, seeds, dials)
    }

    fn share(v: &[bool]) -> usize {
        v.iter().filter(|&&b| b).count() * 1000 / v.len()
    }

    #[test]
    fn deterministic_and_keeps_clearings() {
        for (seed, wild) in [
            (3, Wildness::Wild),
            (9, Wildness::Plains),
            (21, Wildness::Mixed),
        ] {
            let n = 320;
            let (h0, keep, mut s1, dials) = land(n, seed, wild);
            let mut a = h0.clone();
            let wa = water(&mut a, &mut s1, &dials, &keep, None, false);
            let (_, _, mut s2, _) = land(n, seed, wild);
            let mut b = h0.clone();
            let wb = water(&mut b, &mut s2, &dials, &keep, None, false);
            assert_eq!(a, b);
            assert_eq!(wa.river, wb.river);
            assert_eq!(wa.lake, wb.lake);
            assert_eq!(wa.acc, wb.acc);
            assert_eq!(wa.flow, wb.flow);
            // The rivers run, the lakes and land are still.
            for i in 0..n * n {
                if wa.flow[i] != 0 {
                    assert!(wa.river[i] && !wa.lake[i], "flow off a river at {i}");
                }
            }
            let rivers = (0..n * n).filter(|&i| wa.river[i] && !wa.lake[i]).count();
            let running = wa.flow.iter().filter(|&&f| f != 0).count();
            assert!(
                running * 10 >= rivers * 9,
                "{running} of {rivers} river tiles run"
            );
            for (i, &kept) in keep.iter().enumerate() {
                if kept {
                    assert_eq!(a.v[i], h0.v[i], "keep tile {i} changed");
                    assert!(!wa.river[i] && !wa.lake[i]);
                }
            }
            let shallow = (0..n * n)
                .filter(|&i| (wa.river[i] || wa.lake[i]) && a.v[i] > WATER_LINE - DEEP)
                .count();
            println!("shallow wet tiles {shallow}");
            let (r, l) = (share(&wa.river), share(&wa.lake));
            println!(
                "{wild:?} seed {seed} n {n}: river {r}/1000 lake {l}/1000 fords {}",
                wa.fords.len()
            );
            assert!(r < 130 && l < 60, "river {r} lake {l}");
        }
    }

    #[test]
    fn shares_at_512() {
        for (seed, wild) in [
            (3, Wildness::Wild),
            (5, Wildness::Mixed),
            (7, Wildness::Plains),
            (11, Wildness::Wild),
        ] {
            let (mut h, keep, mut seeds, dials) = land(512, seed, wild);
            let w = water(&mut h, &mut seeds, &dials, &keep, None, false);
            let (r, l) = (share(&w.river), share(&w.lake));
            println!(
                "{wild:?} seed {seed}: river {r}/1000 lake {l}/1000 fords {}",
                w.fords.len()
            );
            assert!(r < 100 && l < 60, "river {r} lake {l}");
        }
    }

    #[test]
    fn timing_at_768() {
        let (mut h, keep, mut seeds, dials) = land(768, 3, Wildness::Wild);
        let t = std::time::Instant::now();
        let w = water(&mut h, &mut seeds, &dials, &keep, None, false);
        println!(
            "water at 768: {:?}, river {}/1000, lake {}/1000, fords {}",
            t.elapsed(),
            share(&w.river),
            share(&w.lake),
            w.fords.len()
        );
    }
}
