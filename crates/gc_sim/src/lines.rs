//! Lines of sight over the ground (docs/20-ambushes.md, "Line of sight and
//! dead ground").
//!
//! Someone standing at one place sees something standing at another unless
//! the land between rises over the straight line from eye to eye, or the
//! line runs through [`WOOD_DEPTH`] tiles or more of trees. So a regiment
//! behind a ridge, down a reverse slope or beyond a wood stands in **dead
//! ground**, and whoever holds the crest sees it. Eyes are at the height of
//! what stands there: a man's ([`EYES`]), a rider's or a monster's
//! ([`TALL_EYES`]), a flyer's ([`HIGH_EYES`]) or a building's
//! ([`tower_eyes`]). Both ends are looked at the same way, so if one sees
//! the other, the other sees it back.
//!
//! The trees of a wood somebody stands in don't stop his own view: from as
//! deep as [`WOOD_EDGE`] he looks out between them, and is looked in at
//! (whether he is spotted there is for [`crate::vision`] to say).
//!
//! All of it is integers over the tile heights, so every machine agrees.
//! [`Terrain::clear_line`] answers for two points; [`Terrain::survey`] for
//! all the ground round one, for drawing the fog.

use alloc::vec::Vec;

use gc_fixed::{Fx, FxVec2, isqrt_u64};

use crate::UnitStats;
use crate::structures::Role;
use crate::terrain::{CHUNK_SHIFT, CHUNK_SIZE, Cover, HEIGHT_UNITS, Terrain};
use crate::tricks;

/// How high above the ground a man's eyes are, and how high he is seen, in
/// [`HEIGHT_UNITS`]: nine tenths of a tile.
pub const EYES: i32 = HEIGHT_UNITS as i32 * 9 / 10;
/// ... a rider's, a monster's or a siege weapon's.
pub const TALL_EYES: i32 = HEIGHT_UNITS as i32 * 8 / 5;
/// ... and a regiment's in the air, or one that keeps a high watch.
pub const HIGH_EYES: i32 = HEIGHT_UNITS as i32 * 6;
/// How high trees stand.
pub const TREES: i32 = HEIGHT_UNITS as i32 * 3;
/// How many tiles of trees a line of sight goes through at most.
pub const WOOD_DEPTH: i32 = 6;
/// How deep in a wood someone still looks out of it, in tiles.
pub const WOOD_EDGE: i32 = 10;
/// A line longer than this many tiles is first looked along in this many
/// steps, as a hill in its way mostly shows at once, before it is walked
/// tile by tile.
const LOOKS: i32 = 64;
/// How many of those looks apart it is looked along first: shares no factor
/// with one less than [`LOOKS`], so that going round takes in all of them.
const STRIDE: i32 = 5;
/// The fraction bits of an [`Fx`].
const SHIFT: u32 = Fx::ONE.raw().trailing_zeros();

/// How high above the ground regiments of `unit` see from and are seen at.
pub fn eyes_of(unit: &UnitStats) -> i32 {
    if unit.has(tricks::AIR | tricks::HIGH_WATCH) {
        HIGH_EYES
    } else if unit.has(tricks::TALL | tricks::MONSTER) {
        TALL_EYES
    } else {
        EYES
    }
}

/// How high above the ground a building of `role` sees from and is seen at.
pub fn tower_eyes(role: Role) -> i32 {
    let tiles = match role {
        Role::Defence => 5,
        Role::Main | Role::Outpost => 4,
        Role::Stakes | Role::Barricade | Role::Ramp | Role::Bank | Role::Channel => return EYES,
        _ => 2,
    };
    tiles * HEIGHT_UNITS as i32
}

/// Where a side's regiment, building or rumour looks round from in fog of
/// war (see [`crate::World::looks`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub at: FxVec2,
    /// How far it sees, in tiles.
    pub reach: Fx,
    /// How high above the ground its eyes are; `None` for a watch that no
    /// hill stops (a rumour, a held Shrine).
    pub eyes: Option<i32>,
}

impl Look {
    /// Whether a man standing at `p` would be seen from here.
    pub fn sees(&self, ground: &Terrain, p: FxVec2) -> bool {
        let reach = self.reach.raw().unsigned_abs();
        (p - self.at).length_sq_raw() <= u64::from(reach) * u64::from(reach)
            && self.clear(ground, p)
    }

    /// [`Look::sees`] however far off: a match without fog knows no reach.
    pub fn clear(&self, ground: &Terrain, p: FxVec2) -> bool {
        self.eyes
            .is_none_or(|eyes| ground.clear_line((self.at, eyes), (p, EYES)))
    }
}

/// How far along the last long line of sight found blocked the hill stood,
/// in [`LOOKS`]ths from the end asked from (see [`Terrain::clear_line_by`]).
#[derive(Clone, Copy)]
pub(crate) struct Hill(i32);

impl Default for Hill {
    fn default() -> Hill {
        Hill(LOOKS / 2)
    }
}

/// The tiles passed along one axis in `n` even steps: after `k` of them, the
/// tile `from + way * k / n` is on (rounded toward `from`), without dividing
/// at each. (`way` is less than 2^15 tiles, as on any map.)
struct Steps {
    at: i32,
    /// What is left over of the division so far, in `n`ths.
    over: i32,
    whole: i32,
    part: i32,
    n: i32,
}

impl Steps {
    fn new(from: Fx, way: Fx, n: i32) -> Steps {
        Steps {
            at: from.raw(),
            over: 0,
            whole: way.raw() / n,
            part: way.raw() % n,
            n,
        }
    }

    fn next(&mut self) -> i32 {
        self.at += self.whole;
        self.over += self.part;
        if self.over.abs() >= self.n {
            self.at += self.part.signum();
            self.over -= self.part.signum() * self.n;
        }
        self.at >> SHIFT
    }

    #[inline(always)]
    fn tile(&self) -> i32 {
        self.at >> SHIFT
    }

    #[inline(always)]
    fn jump_to(&mut self, from: Fx, way: Fx, k: i32) {
        let num = i64::from(way.raw()) * i64::from(k);
        let n = i64::from(self.n);
        self.at = from.raw() + (num / n) as i32;
        self.over = (num % n) as i32;
    }
}

/// Exact zero-division stepper tracking which 8-tile chunk `c` along one axis
/// holds sample `k`, and the largest `k_last` still inside chunk `c`.
struct ChunkAxis {
    c: i32,
    step_c: i32,
    k_last: u64,
    rem: u64,
    dk_whole: u64,
    dk_part: u64,
    abs_w: u64,
}

impl ChunkAxis {
    #[inline(always)]
    fn new(from: Fx, way: Fx, n: i32, c0: i32) -> ChunkAxis {
        let w = i64::from(way.raw());
        let p = i64::from(from.raw());
        let n64 = n as u64;
        let chunk_span = (u64::from(CHUNK_SIZE as u32) << SHIFT) * n64;
        if w > 0 {
            let abs_w = w as u64;
            let hi = i64::from(c0 + 1) << (CHUNK_SHIFT + SHIFT);
            let num = ((hi - p) as u64) * n64 - 1;
            ChunkAxis {
                c: c0,
                step_c: 1,
                k_last: num / abs_w,
                rem: num % abs_w,
                dk_whole: chunk_span / abs_w,
                dk_part: chunk_span % abs_w,
                abs_w,
            }
        } else if w < 0 {
            let abs_w = (-w) as u64;
            let lo = i64::from(c0) << (CHUNK_SHIFT + SHIFT);
            let num = ((p - lo + 1) as u64) * n64 - 1;
            ChunkAxis {
                c: c0,
                step_c: -1,
                k_last: num / abs_w,
                rem: num % abs_w,
                dk_whole: chunk_span / abs_w,
                dk_part: chunk_span % abs_w,
                abs_w,
            }
        } else {
            ChunkAxis {
                c: c0,
                step_c: 0,
                k_last: n64 - 1,
                rem: 0,
                dk_whole: 0,
                dk_part: 0,
                abs_w: 1,
            }
        }
    }

    #[inline(always)]
    fn advance(&mut self) {
        self.c += self.step_c;
        self.k_last += self.dk_whole;
        self.rem += self.dk_part;
        if self.rem >= self.abs_w {
            self.k_last += 1;
            self.rem -= self.abs_w;
        }
    }
}

impl Terrain {
    /// The ground's height at tile (`x`, `y`), the water's where it is
    /// under it: what a line of sight must clear.
    fn rise_at(&self, x: i32, y: i32) -> i32 {
        self.tile_height(x, y).max(self.water_line_on(x, y))
    }

    /// Whether someone with eyes `a.1` above the ground at `a.0` and
    /// someone with eyes `b.1` above it at `b.0` see each other: no ground
    /// between them stands over the line from eye to eye, and it runs
    /// through less than [`WOOD_DEPTH`] tiles of trees, not counting those
    /// within [`WOOD_EDGE`] of someone standing among them.
    pub fn clear_line(&self, a: (FxVec2, i32), b: (FxVec2, i32)) -> bool {
        self.clear_line_by(a, b, &mut Hill::default())
    }

    /// [`Terrain::clear_line`], looking first where the last line asked
    /// about ran into a hill: `hill` only saves time, and never changes the
    /// answer. For asking about many lines from one place `a`.
    pub(crate) fn clear_line_by(
        &self,
        a: (FxVec2, i32),
        b: (FxVec2, i32),
        hill: &mut Hill,
    ) -> bool {
        if self.is_flat() && !self.has_cover() {
            return true;
        }
        // Looked at from the lesser end whoever asks, so both get the same
        // answer.
        let turned = (a.0.x, a.0.y) > (b.0.x, b.0.y);
        let ((p, up), (q, uq)) = if turned { (b, a) } else { (a, b) };
        // With both ends on the map, so is all between them.
        let ends = [p.x, p.y, q.x, q.y].map(Fx::floor_int);
        if ends.iter().all(|&v| (0..self.edge()).contains(&v)) {
            let rise = self.rises();
            self.line_on_map(p, q, ends, (up, uq), turned, hill, rise)
        } else {
            let rise = |x, y| self.rise_at(x, y);
            self.line(p, q, ends, (up, uq), turned, hill, rise)
        }
    }

    /// [`Terrain::clear_line_by`] for endpoints on a non-flat map, stepping
    /// across 8x8 coarse terrain chunks with exact integer bounds.
    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn line_on_map(
        &self,
        p: FxVec2,
        q: FxVec2,
        [px, py, qx, qy]: [i32; 4],
        (up, uq): (i32, i32),
        turned: bool,
        hill: &mut Hill,
        rise: impl Fn(i32, i32) -> i32,
    ) -> bool {
        let d = q - p;
        let (zp, zq) = (rise(px, py) + up, rise(qx, qy) + uq);
        let len_sq = d.length_sq_raw();
        let far = u64::from(Fx::from_int(LOOKS + 1).raw().unsigned_abs());
        if len_sq >= far * far {
            let blocked = |k: i32| {
                let along = |from: Fx, way: Fx| {
                    let step = i64::from(way.raw()) * i64::from(k) / i64::from(LOOKS);
                    ((i64::from(from.raw()) + step) >> SHIFT) as i32
                };
                rise(along(p.x, d.x), along(p.y, d.y)) * LOOKS > zp * (LOOKS - k) + zq * k
            };
            let first = if turned { LOOKS - hill.0 } else { hill.0 };
            let found = (0..LOOKS - 1)
                .map(|m| 1 + (first - 1 + m * STRIDE) % (LOOKS - 1))
                .find(|&k| blocked(k));
            if let Some(k) = found {
                hill.0 = if turned { LOOKS - k } else { k };
                return false;
            }
        }
        let n = (isqrt_u64(len_sq) >> SHIFT) as i32;
        if n < 2 {
            return true;
        }
        let cover = self.cover_slice();
        let side = self.edge();
        let has_cover = !cover.is_empty();
        let (mut trees, mut run) = (0, 0);
        let mut leaving = has_cover && cover[(py * side + px) as usize] == Cover::Wood as u8;
        let entering = has_cover && cover[(qy * side + qx) as usize] == Cover::Wood as u8;
        let max_trees = WOOD_DEPTH + if entering { WOOD_EDGE } else { 0 };
        let zp_n = zp * n;
        let dz = zq - zp;
        // Short lines cross at most 1-2 chunks; walk directly without chunk setup.
        if n <= 16 {
            let (mut xs, mut ys) = (Steps::new(p.x, d.x, n), Steps::new(p.y, d.y, n));
            for j in 1..n {
                let (x, y) = (xs.next(), ys.next());
                let line = zp_n + dz * j;
                let ground = rise(x, y);
                if ground * n > line {
                    return false;
                }
                if has_cover
                    && (ground + TREES) * n > line
                    && cover[(y * side + x) as usize] == Cover::Wood as u8
                {
                    if !(leaving && j <= WOOD_EDGE) {
                        leaving = false;
                        trees += 1;
                        run += 1;
                        if trees >= max_trees {
                            return false;
                        }
                    }
                } else {
                    (leaving, run) = (false, 0);
                }
            }
            let among = if entering { run.min(WOOD_EDGE) } else { 0 };
            return trees - among < WOOD_DEPTH;
        }

        let chunks_side = self.chunks_side();
        let min_h = self.chunk_min_height();
        let max_h = self.chunk_max_height();
        let max_w = self.chunk_max_water();
        let woods = self.chunk_wood_count();
        let has_own = !max_w.is_empty();
        let water_up = self.water_offset();
        let base_water = i32::from(self.water_level()) + water_up;

        let mut ax = ChunkAxis::new(p.x, d.x, n, px >> CHUNK_SHIFT);
        if ax.k_last == 0 {
            ax.advance();
        }
        let mut ay = ChunkAxis::new(p.y, d.y, n, py >> CHUNK_SHIFT);
        if ay.k_last == 0 {
            ay.advance();
        }
        let mut steps: Option<(Steps, Steps, i32)> = None;
        let n_last = (n - 1) as u64;
        let mut k = 1i32;
        loop {
            let k_end = ax.k_last.min(ay.k_last).min(n_last) as i32;
            let c = (ay.c * chunks_side + ax.c) as usize;
            let line_start = zp_n + dz * k;
            let line_end = zp_n + dz * k_end;
            let (min_line, max_line) = if line_start <= line_end {
                (line_start, line_end)
            } else {
                (line_end, line_start)
            };
            let ch_min_h = i32::from(min_h[c]);
            let ch_max_h = i32::from(max_h[c]);
            let min_rise = if has_own {
                ch_min_h
            } else {
                ch_min_h.max(base_water)
            };
            if min_rise * n > max_line {
                return false;
            }
            let max_rise = if has_own {
                ch_max_h.max(i32::from(max_w[c]) + water_up)
            } else {
                ch_max_h.max(base_water)
            };
            let has_wood = !woods.is_empty() && woods[c] != 0;
            if max_rise * n <= min_line && (!has_wood || (max_rise + TREES) * n <= min_line) {
                (leaving, run) = (false, 0);
            } else {
                let (xs, ys, stepped) = steps
                    .get_or_insert_with(|| (Steps::new(p.x, d.x, n), Steps::new(p.y, d.y, n), 0));
                let (mut x, mut y) = if *stepped == k - 1 {
                    (xs.next(), ys.next())
                } else {
                    xs.jump_to(p.x, d.x, k);
                    ys.jump_to(p.y, d.y, k);
                    (xs.tile(), ys.tile())
                };
                let mut j = k;
                if !has_wood {
                    loop {
                        let line = zp_n + dz * j;
                        if rise(x, y) * n > line {
                            return false;
                        }
                        if j == k_end {
                            break;
                        }
                        j += 1;
                        x = xs.next();
                        y = ys.next();
                    }
                    (leaving, run) = (false, 0);
                } else {
                    loop {
                        let line = zp_n + dz * j;
                        let ground = rise(x, y);
                        if ground * n > line {
                            return false;
                        }
                        if (ground + TREES) * n > line
                            && cover[(y * side + x) as usize] == Cover::Wood as u8
                        {
                            if !(leaving && j <= WOOD_EDGE) {
                                leaving = false;
                                trees += 1;
                                run += 1;
                                if trees >= max_trees {
                                    return false;
                                }
                            }
                        } else {
                            (leaving, run) = (false, 0);
                        }
                        if j == k_end {
                            break;
                        }
                        j += 1;
                        x = xs.next();
                        y = ys.next();
                    }
                }
                *stepped = k_end;
            }
            if k_end == n - 1 {
                break;
            }
            let k_end64 = k_end as u64;
            if ax.k_last == k_end64 {
                ax.advance();
            }
            if ay.k_last == k_end64 {
                ay.advance();
            }
            k = k_end + 1;
        }
        let among = if entering { run.min(WOOD_EDGE) } else { 0 };
        trees - among < WOOD_DEPTH
    }

    /// [`Terrain::clear_line_by`] from `p` to `q`, on tiles `ends`, with
    /// `rise` telling how high the ground stands.
    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn line(
        &self,
        p: FxVec2,
        q: FxVec2,
        [px, py, qx, qy]: [i32; 4],
        (up, uq): (i32, i32),
        turned: bool,
        hill: &mut Hill,
        rise: impl Fn(i32, i32) -> i32,
    ) -> bool {
        let d = q - p;
        let (zp, zq) = (rise(px, py) + up, rise(qx, qy) + uq);
        // Heights fit 17 bits, and no map is 2^13 tiles across: nothing
        // below overflows.
        // (Longer than `LOOKS` tiles, rounded down.)
        let far = u64::from(Fx::from_int(LOOKS + 1).raw().unsigned_abs());
        if d.length_sq_raw() >= far * far {
            let blocked = |k: i32| {
                let along = |from: Fx, way: Fx| {
                    let step = i64::from(way.raw()) * i64::from(k) / i64::from(LOOKS);
                    ((i64::from(from.raw()) + step) >> SHIFT) as i32
                };
                rise(along(p.x, d.x), along(p.y, d.y)) * LOOKS > zp * (LOOKS - k) + zq * k
            };
            // From the last hill on, a few looks at a time, as a hill is
            // mostly wider than that: each of them once.
            let first = if turned { LOOKS - hill.0 } else { hill.0 };
            let found = (0..LOOKS - 1)
                .map(|m| 1 + (first - 1 + m * STRIDE) % (LOOKS - 1))
                .find(|&k| blocked(k));
            if let Some(k) = found {
                hill.0 = if turned { LOOKS - k } else { k };
                return false;
            }
        }
        let n = (isqrt_u64(d.length_sq_raw()) >> SHIFT) as i32;
        if n < 2 {
            return true;
        }
        // Trees passed, and how many of the last looks in a row were trees.
        let (mut trees, mut run) = (0, 0);
        let mut leaving = self.cover_at(px, py) == Cover::Wood;
        let entering = self.cover_at(qx, qy) == Cover::Wood;
        let (mut xs, mut ys) = (Steps::new(p.x, d.x, n), Steps::new(p.y, d.y, n));
        for k in 1..n {
            let (x, y) = (xs.next(), ys.next());
            let line = zp * (n - k) + zq * k;
            let ground = rise(x, y);
            if ground * n > line {
                return false;
            }
            if (ground + TREES) * n > line && self.cover_at(x, y) == Cover::Wood {
                if leaving && k <= WOOD_EDGE {
                    continue;
                }
                leaving = false;
                trees += 1;
                run += 1;
                // Even were the last of them those `q` stands among.
                if trees >= WOOD_DEPTH + if entering { WOOD_EDGE } else { 0 } {
                    return false;
                }
            } else {
                (leaving, run) = (false, 0);
            }
        }
        let among = if entering { run.min(WOOD_EDGE) } else { 0 };
        trees - among < WOOD_DEPTH
    }

    /// Call `lit` with each tile of a map `side` tiles across where a man
    /// would be seen from `look`, some of them more than once: the ground
    /// as [`Look::sees`] has it, worked out for all of it together.
    /// `ray` is room it needs, kept between calls to save allocating.
    pub fn survey(
        &self,
        look: &Look,
        side: i32,
        ray: &mut Vec<(i32, i32)>,
        mut lit: impl FnMut(i32, i32),
    ) {
        let on_map = |x: i32, y: i32| (0..side).contains(&x) && (0..side).contains(&y);
        let reach = i64::from(look.reach.raw());
        let within = |x: i32, y: i32| {
            let off = |t: i32, c: Fx| {
                (i64::from(t) << SHIFT) + i64::from(Fx::HALF.raw()) - i64::from(c.raw())
            };
            let (dx, dy) = (off(x, look.at.x), off(y, look.at.y));
            dx * dx + dy * dy <= reach * reach
        };
        let (cx, cy) = (look.at.x.floor_int(), look.at.y.floor_int());
        let r = look.reach.ceil_int() + 1;
        let eyes = look.eyes.filter(|_| !self.is_flat() || self.has_cover());
        let Some(eyes) = eyes else {
            for y in cy - r..=cy + r {
                for x in cx - r..=cx + r {
                    if on_map(x, y) && within(x, y) {
                        lit(x, y);
                    }
                }
            }
            return;
        };
        if on_map(cx, cy) {
            lit(cx, cy);
        }
        let from = self.rise_at(cx, cy) + eyes;
        // A ray to each tile round the edge of the square, a tile a step.
        // Along it, the steepest ground so far says how high the next must
        // be to show; `ray` keeps the treetops passed, as rise over steps.
        for turn in 0..8 * r {
            let (quarter, along) = (turn / (2 * r), turn % (2 * r) - r);
            let (dx, dy) = match quarter {
                0 => (along, -r),
                1 => (r, along),
                2 => (-along, r),
                _ => (-r, -along),
            };
            ray.clear();
            let (mut top, mut steps) = (i32::MIN / 256, 1);
            // A step slantwise is longer than a tile: how many sixteenths
            // of one times `r`.
            let long = isqrt_u64(((dx * dx + dy * dy) as u64) << 8) as i32;
            let (depth, edge) = (WOOD_DEPTH * r * 16, WOOD_EDGE * r * 16);
            let (mut leaving, mut run) = (self.cover_at(cx, cy) == Cover::Wood, 0);
            for k in 1..=r {
                // To the nearest tile.
                let step = |d: i32| (2 * d * k + r).div_euclid(2 * r);
                let (x, y) = (cx + step(dx), cy + step(dy));
                if !on_map(x, y) || !within(x, y) {
                    break;
                }
                let ground = self.rise_at(x, y) - from;
                let man = ground + EYES;
                // How many tiles of trees the line to him runs through.
                let trees = || {
                    let under = |&&(t, j): &&(i32, i32)| t * k > man * j;
                    ray.iter().filter(under).count() as i32
                };
                let wood = self.cover_at(x, y) == Cover::Wood;
                let among = if wood { (run * long).min(edge) } else { 0 };
                let shown = i64::from(top) * i64::from(k) <= i64::from(man) * i64::from(steps)
                    && (ray.len() as i32 * long - among < depth || trees() * long - among < depth);
                if shown {
                    lit(x, y);
                }
                if i64::from(ground) * i64::from(steps) > i64::from(top) * i64::from(k) {
                    (top, steps) = (ground, k);
                }
                if !wood {
                    (leaving, run) = (false, 0);
                } else if !leaving || k * long > edge {
                    leaving = false;
                    run += 1;
                    ray.push((ground + TREES, k));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;
    use crate::Ground;

    const SIDE: i32 = 64;

    fn at(x: i32, y: i32) -> FxVec2 {
        FxVec2::new(Fx::from_int(x) + Fx::HALF, Fx::from_int(y) + Fx::HALF)
    }

    /// Land 64 tiles across, `rise` tiles high along a ridge at x 30 to 33,
    /// and wooded where `wood` says.
    fn land(rise: u16, wood: impl Fn(i32, i32) -> bool) -> Terrain {
        let tile = |i: usize| (i as i32 % SIDE, i as i32 / SIDE);
        let n = (SIDE * SIDE) as usize;
        let heights: Vec<u16> = (0..n)
            .map(|i| match tile(i).0 {
                30..=33 => 256 + rise,
                _ => 256,
            })
            .collect();
        let cover: Vec<u8> = (0..n)
            .map(|i| {
                let (x, y) = tile(i);
                if wood(x, y) { Cover::Wood as u8 } else { 0 }
            })
            .collect();
        Terrain::new(
            &Ground {
                heights: &heights,
                cover: &cover,
                ..Ground::FLAT
            },
            SIDE as u32,
        )
    }

    #[test]
    fn a_ridge_hides_what_stands_behind_it_until_someone_crests_it() {
        let g = land(512, |_, _| false);
        let sees = |a, b| g.clear_line((a, EYES), (b, EYES));
        assert!(!sees(at(20, 20), at(40, 20)), "two tiles of ridge between");
        assert!(sees(at(20, 20), at(28, 40)), "the same side");
        assert!(sees(at(33, 20), at(40, 20)), "from the crest");
        assert!(sees(at(20, 20), at(30, 20)), "someone on the crest");
        // A flyer looks over it, a rider over a lower rise a man doesn't.
        assert!(g.clear_line((at(20, 20), HIGH_EYES), (at(44, 20), EYES)));
        let low = land(300, |_, _| false);
        assert!(!low.clear_line((at(20, 20), EYES), (at(40, 20), EYES)));
        assert!(low.clear_line((at(20, 20), TALL_EYES), (at(40, 20), TALL_EYES)));
    }

    #[test]
    fn a_narrow_ridge_hides_what_is_far_beyond_it() {
        let side = 640i32;
        let heights: Vec<u16> = (0..side * side)
            .map(|i| {
                if (300..303).contains(&(i % side)) {
                    768
                } else {
                    256
                }
            })
            .collect();
        let g = Terrain::new(
            &Ground {
                heights: &heights,
                ..Ground::FLAT
            },
            side as u32,
        );
        for (from, to) in (0..200).zip((400..600).rev()) {
            assert!(
                !g.clear_line((at(from, 20), EYES), (at(to, from + 30), EYES)),
                "{from} to {to}"
            );
        }
        assert!(g.clear_line((at(5, 20), EYES), (at(290, 500), EYES)));
    }

    #[test]
    fn a_wood_is_seen_through_only_where_it_is_thin() {
        let g = land(0, |x, y| (20..30).contains(&x) && y < 30 || x == 40);
        let sees = |a, b| g.clear_line((a, EYES), (b, EYES));
        assert!(!sees(at(15, 10), at(35, 10)), "ten tiles of trees");
        assert!(sees(at(15, 10), at(23, 10)), "at its edge");
        assert!(sees(at(25, 10), at(35, 10)), "out from among them");
        assert!(sees(at(35, 10), at(45, 10)), "a row of trees");
        assert!(sees(at(15, 40), at(35, 40)), "past its end");
        assert!(
            g.clear_line((at(24, 10), 9 * 256), (at(35, 10), 9 * 256)),
            "over the trees"
        );
    }

    /// Looking first where the last hill stood never changes the answer, and
    /// stepping along the line passes the tiles that dividing gives.
    #[test]
    fn a_hint_never_changes_the_answer() {
        let side = 300i32;
        let heights: Vec<u16> = (0..side * side)
            .map(|i| {
                let (x, y) = (i % side, i / side);
                (256 + (x * 31 % 97) * (y * 17 % 89) / 12) as u16
            })
            .collect();
        let g = Terrain::new(
            &Ground {
                heights: &heights,
                ..Ground::FLAT
            },
            side as u32,
        );
        let mut hill = Hill::default();
        let (mut clear, mut long) = (0, 0);
        for k in 0..20_000 {
            let place = |a: i32, b: i32| {
                FxVec2::new(
                    Fx::from_ratio(k * a % (side * 7), 7),
                    Fx::from_ratio(k * b % (side * 7), 7),
                )
            };
            let (a, b) = ((place(37, 11), EYES * 4), (place(5, 23), HIGH_EYES));
            let sees = g.clear_line_by(a, b, &mut hill);
            assert_eq!(sees, g.clear_line_by(a, b, &mut Hill(1 + k % (LOOKS - 1))));
            assert_eq!(sees, g.clear_line(b, a));
            clear += i32::from(sees);
            long += i32::from(sees && (a.0 - b.0).length() > Fx::from_int(LOOKS));
            let d = b.0 - a.0;
            let n = (d.length().floor_int()).max(1);
            let mut xs = Steps::new(a.0.x, d.x, n);
            for j in 1..n {
                let step = i64::from(d.x.raw()) * i64::from(j) / i64::from(n);
                let x = (i64::from(a.0.x.raw()) + step) >> SHIFT;
                assert_eq!(i64::from(xs.next()), x);
            }
        }
        assert!(
            clear > 1000 && long > 100,
            "{clear} clear, {long} of them long"
        );
    }

    /// The quick way to a tile's height is the usual one, in flood and in
    /// low water, where water has its own level and where it hasn't.
    #[test]
    fn rises_are_what_a_line_must_clear() {
        let n = (SIDE * SIDE) as usize;
        let heights: Vec<u16> = (0..n).map(|i| 100 + (i * 37 % 900) as u16).collect();
        let own: Vec<u16> = (0..n).map(|i| [0, 0, 700][i % 3]).collect();
        for levels in [&own[..], &[]] {
            let ground = Ground {
                heights: &heights,
                water_level: 400,
                water_levels: levels,
                ..Ground::FLAT
            };
            let mut g = Terrain::new(&ground, SIDE as u32);
            for (rise, low) in [(0, 0), (90, 0), (0, 60)] {
                g.set_rise(rise);
                g.set_low(low);
                let rises = g.rises();
                for i in 0..SIDE * SIDE {
                    let (x, y) = (i % SIDE, i / SIDE);
                    assert_eq!(rises(x, y), g.rise_at(x, y), "({x}, {y})");
                }
            }
        }
    }

    #[test]
    fn whoever_sees_is_seen_back() {
        let g = land(400, |x, y| (x * 7 + y * 13) % 5 == 0);
        for k in 0..2000 {
            let (a, b) = (at(k * 37 % 64, k * 11 % 64), at(k * 5 % 64, k * 23 % 64));
            assert_eq!(
                g.clear_line((a, EYES), (b, TALL_EYES)),
                g.clear_line((b, TALL_EYES), (a, EYES)),
            );
        }
    }

    /// The ground drawn as seen is the ground a man is seen on, but for a
    /// few tiles along the edge of the shadow.
    #[test]
    fn the_ground_surveyed_is_the_ground_seen() {
        for g in [
            land(400, |_, _| false),
            land(0, |x, y| (18..28).contains(&x) && y % 20 < 12),
            land(400, |x, y| (x * 7 + y * 13) % 5 == 0 && y > 30),
        ] {
            for eyes in [Some(EYES), Some(HIGH_EYES), None] {
                let look = Look {
                    at: at(24, 34),
                    reach: Fx::from_int(28),
                    eyes,
                };
                let mut drawn = vec![false; (SIDE * SIDE) as usize];
                g.survey(&look, SIDE, &mut Vec::new(), |x, y| {
                    drawn[(y * SIDE + x) as usize] = true;
                });
                let (mut seen, mut wrong) = (0, 0);
                for y in 0..SIDE {
                    for x in 0..SIDE {
                        let sees = look.sees(&g, at(x, y));
                        seen += i32::from(sees);
                        wrong += i32::from(sees != drawn[(y * SIDE + x) as usize]);
                    }
                }
                assert!(seen > 300 && wrong * 12 <= seen, "{wrong} wrong of {seen}");
            }
        }
    }

    /// Direct tile-by-tile reference matching the exact semantics of
    /// `Terrain::clear_line_by` (including the `LOOKS` coarse probe, without
    /// any 8x8 chunk skipping).
    fn clear_line_reference(g: &Terrain, a: (FxVec2, i32), b: (FxVec2, i32)) -> bool {
        if g.is_flat() && !g.has_cover() {
            return true;
        }
        let turned = (a.0.x, a.0.y) > (b.0.x, b.0.y);
        let ((p, up), (q, uq)) = if turned { (b, a) } else { (a, b) };
        let ends = [p.x, p.y, q.x, q.y].map(Fx::floor_int);
        g.line(
            p,
            q,
            ends,
            (up, uq),
            turned,
            &mut Hill::default(),
            |x, y| g.rise_at(x, y),
        )
    }

    #[test]
    fn chunked_clear_line_matches_tile_reference_across_ridges_woods_floods_and_clearing() {
        // Use a non-multiple-of-8 map size (100) to exercise partial edge chunks too.
        let side = 100i32;
        let n = (side * side) as usize;
        let heights: Vec<u16> = (0..n)
            .map(|i| {
                let (x, y) = (i as i32 % side, i as i32 / side);
                if (46..=49).contains(&x) && (20..80).contains(&y) {
                    900
                } else {
                    200 + ((x * 29 + y * 13) % 450) as u16
                }
            })
            .collect();
        let cover: Vec<u8> = (0..n)
            .map(|i| {
                let (x, y) = (i as i32 % side, i as i32 / side);
                if (12..26).contains(&x) && (10..90).contains(&y)
                    || (60..78).contains(&x) && (15..75).contains(&y)
                    || (x * 7 + y * 11) % 13 == 0
                {
                    Cover::Wood as u8
                } else {
                    Cover::Open as u8
                }
            })
            .collect();
        let own_levels: Vec<u16> = (0..n)
            .map(|i| {
                let (x, y) = (i as i32 % side, i as i32 / side);
                if (30..45).contains(&x) && y > 40 {
                    620
                } else {
                    0
                }
            })
            .collect();

        for levels in [&[][..], &own_levels[..]] {
            let mut g = Terrain::new(
                &Ground {
                    heights: &heights,
                    water_level: 360,
                    water_levels: levels,
                    cover: &cover,
                    ..Ground::FLAT
                },
                side as u32,
            );
            for phase in 0..4 {
                match phase {
                    0 => {
                        g.set_rise(0);
                        g.set_low(0);
                    }
                    1 => {
                        g.set_rise(180);
                        g.set_low(0);
                    }
                    2 => {
                        g.set_rise(0);
                        g.set_low(120);
                    }
                    _ => {
                        g.set_rise(0);
                        g.set_low(0);
                        // Clear a swath of woods mid-match to verify wood_count updates.
                        for y in 20..55 {
                            for x in 14..24 {
                                g.clear(x, y);
                            }
                        }
                        for y in 30..45 {
                            for x in 60..78 {
                                g.clear(x, y);
                            }
                        }
                    }
                }
                let mut hill = Hill::default();
                let mut seen_clear = 0;
                let mut seen_blocked = 0;
                for k in 0..4_000 {
                    let pt = |a: i32, b: i32| {
                        FxVec2::new(
                            Fx::from_ratio((k * a + 3) % (side * 5), 5),
                            Fx::from_ratio((k * b + 7) % (side * 5), 5),
                        )
                    };
                    let up = [EYES, TALL_EYES, HIGH_EYES][(k as usize) % 3];
                    let uq = [EYES, TALL_EYES, HIGH_EYES][((k + 1) as usize) % 3];
                    let a = (pt(37, 11), up);
                    let b = (pt(13, 29), uq);
                    let got = g.clear_line_by(a, b, &mut hill);
                    let expected = clear_line_reference(&g, a, b);
                    assert_eq!(
                        got,
                        expected,
                        "mismatch phase={phase} own_levels={} k={k} a={a:?} b={b:?}",
                        !levels.is_empty()
                    );
                    if got {
                        seen_clear += 1;
                    } else {
                        seen_blocked += 1;
                    }
                }
                assert!(
                    seen_clear > 100 && seen_blocked > 100,
                    "phase={phase}: clear={seen_clear}, blocked={seen_blocked}"
                );
            }
        }
    }
}
