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
use crate::terrain::{Cover, HEIGHT_UNITS, Terrain};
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
            self.line(p, q, ends, (up, uq), turned, hill, rise)
        } else {
            let rise = |x, y| self.rise_at(x, y);
            self.line(p, q, ends, (up, uq), turned, hill, rise)
        }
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
        if side <= 0 {
            return;
        }
        let on_map = |x: i32, y: i32| (0..side).contains(&x) && (0..side).contains(&y);
        let reach = i64::from(look.reach.raw());
        let reach_sq = reach * reach;
        let off_x0 = i64::from(Fx::HALF.raw()) - i64::from(look.at.x.raw());
        let off_y0 = i64::from(Fx::HALF.raw()) - i64::from(look.at.y.raw());
        let within = |x: i32, y: i32| {
            let dx = (i64::from(x) << SHIFT) + off_x0;
            let dy = (i64::from(y) << SHIFT) + off_y0;
            dx * dx + dy * dy <= reach_sq
        };
        let (cx, cy) = (look.at.x.floor_int(), look.at.y.floor_int());
        let r = look.reach.ceil_int() + 1;
        let has_cover = self.has_cover();
        let eyes = look.eyes.filter(|_| !self.is_flat() || has_cover);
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
        if r <= 0 {
            return;
        }
        let from = self.rise_at(cx, cy) + eyes;
        let (cover, cover_tiles) = self.cover_slice();
        let fast_rise = !self.is_flat() && side <= self.edge();
        let fast_cover = has_cover && side <= cover_tiles;
        match (fast_rise, has_cover, fast_cover) {
            (true, false, _) => self.survey_rays(
                (cx, cy),
                r,
                side,
                from,
                ray,
                false,
                within,
                self.rises(),
                |_, _| false,
                lit,
            ),
            (true, true, true) => self.survey_rays(
                (cx, cy),
                r,
                side,
                from,
                ray,
                true,
                within,
                self.rises(),
                |x, y| cover[(y * cover_tiles + x) as usize] == Cover::Wood as u8,
                lit,
            ),
            (true, true, false) => self.survey_rays(
                (cx, cy),
                r,
                side,
                from,
                ray,
                true,
                within,
                self.rises(),
                |x, y| self.cover_at(x, y) == Cover::Wood,
                lit,
            ),
            (false, false, _) => {
                let flat_rise = self.rise_at(0, 0);
                if self.is_flat() {
                    self.survey_rays(
                        (cx, cy),
                        r,
                        side,
                        from,
                        ray,
                        false,
                        within,
                        move |_, _| flat_rise,
                        |_, _| false,
                        lit,
                    );
                } else {
                    self.survey_rays(
                        (cx, cy),
                        r,
                        side,
                        from,
                        ray,
                        false,
                        within,
                        |x, y| self.rise_at(x, y),
                        |_, _| false,
                        lit,
                    );
                }
            }
            (false, true, true) => {
                let flat_rise = self.rise_at(0, 0);
                if self.is_flat() {
                    self.survey_rays(
                        (cx, cy),
                        r,
                        side,
                        from,
                        ray,
                        true,
                        within,
                        move |_, _| flat_rise,
                        |x, y| cover[(y * cover_tiles + x) as usize] == Cover::Wood as u8,
                        lit,
                    );
                } else {
                    self.survey_rays(
                        (cx, cy),
                        r,
                        side,
                        from,
                        ray,
                        true,
                        within,
                        |x, y| self.rise_at(x, y),
                        |x, y| cover[(y * cover_tiles + x) as usize] == Cover::Wood as u8,
                        lit,
                    );
                }
            }
            (false, true, false) => self.survey_rays(
                (cx, cy),
                r,
                side,
                from,
                ray,
                true,
                within,
                |x, y| self.rise_at(x, y),
                |x, y| self.cover_at(x, y) == Cover::Wood,
                lit,
            ),
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn survey_rays(
        &self,
        (cx, cy): (i32, i32),
        r: i32,
        side: i32,
        from: i32,
        ray: &mut Vec<(i32, i32)>,
        has_cover: bool,
        within: impl Fn(i32, i32) -> bool,
        rise: impl Fn(i32, i32) -> i32,
        is_wood: impl Fn(i32, i32) -> bool,
        mut lit: impl FnMut(i32, i32),
    ) {
        let on_map = |x: i32, y: i32| (0..side).contains(&x) && (0..side).contains(&y);
        let center_on_map = on_map(cx, cy);
        let start_wood = has_cover && self.cover_at(cx, cy) == Cover::Wood;
        let (depth, edge) = (WOOD_DEPTH * r * 16, WOOD_EDGE * r * 16);
        let den = 2 * r;
        let r64 = i64::from(r);
        let max_k_axis = |c: i32, d: i32| -> i32 {
            if d > 0 {
                let lim = 2 * r64 * i64::from(side - c) - r64 - 1;
                if lim < 0 {
                    0
                } else {
                    (lim / (2 * i64::from(d))).min(r64) as i32
                }
            } else if d < 0 {
                let lim = 2 * r64 * i64::from(c) + r64;
                if lim < 0 {
                    0
                } else {
                    (lim / (2 * i64::from(-d))).min(r64) as i32
                }
            } else {
                r
            }
        };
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
            let k_max = if center_on_map {
                max_k_axis(cx, dx).min(max_k_axis(cy, dy))
            } else {
                r
            };
            if k_max == 0 {
                continue;
            }
            let (mut top, mut steps) = (i32::MIN / 256, 1);
            let (mut x, mut rx) = (cx, r);
            let (mut y, mut ry) = (cy, r);
            let (step_x, step_y) = (2 * dx, 2 * dy);
            if !has_cover {
                for k in 1..=k_max {
                    rx += step_x;
                    if rx >= den {
                        rx -= den;
                        x += 1;
                    } else if rx < 0 {
                        rx += den;
                        x -= 1;
                    }
                    ry += step_y;
                    if ry >= den {
                        ry -= den;
                        y += 1;
                    } else if ry < 0 {
                        ry += den;
                        y -= 1;
                    }
                    if (!center_on_map && !on_map(x, y)) || !within(x, y) {
                        break;
                    }
                    let ground = rise(x, y) - from;
                    let man = ground + EYES;
                    if i64::from(top) * i64::from(k) <= i64::from(man) * i64::from(steps) {
                        lit(x, y);
                    }
                    if i64::from(ground) * i64::from(steps) > i64::from(top) * i64::from(k) {
                        (top, steps) = (ground, k);
                    }
                }
            } else {
                ray.clear();
                // A step slantwise is longer than a tile: how many sixteenths
                // of one times `r`.
                let long = isqrt_u64(((dx * dx + dy * dy) as u64) << 8) as i32;
                let (mut leaving, mut run) = (start_wood, 0);
                for k in 1..=k_max {
                    rx += step_x;
                    if rx >= den {
                        rx -= den;
                        x += 1;
                    } else if rx < 0 {
                        rx += den;
                        x -= 1;
                    }
                    ry += step_y;
                    if ry >= den {
                        ry -= den;
                        y += 1;
                    } else if ry < 0 {
                        ry += den;
                        y -= 1;
                    }
                    if (!center_on_map && !on_map(x, y)) || !within(x, y) {
                        break;
                    }
                    let ground = rise(x, y) - from;
                    let man = ground + EYES;
                    let wood = is_wood(x, y);
                    if i64::from(top) * i64::from(k) <= i64::from(man) * i64::from(steps) {
                        let among = if wood { (run * long).min(edge) } else { 0 };
                        let mut shown = (ray.len() as i32) * long - among < depth;
                        if !shown {
                            // Stop counting as soon as blocking trees reach the threshold.
                            let limit = (depth + among + long - 1) / long;
                            let mut blocking = 0;
                            shown = true;
                            for &(t, j) in ray.iter() {
                                if t * k > man * j {
                                    blocking += 1;
                                    if blocking >= limit {
                                        shown = false;
                                        break;
                                    }
                                }
                            }
                        }
                        if shown {
                            lit(x, y);
                        }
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

    /// Reference implementation of the original `Terrain::survey` algorithm
    /// to verify bit-exact equivalence after hoisting and stepping optimizations.
    fn survey_reference(g: &Terrain, look: &Look, side: i32, mut lit: impl FnMut(i32, i32)) {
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
        let eyes = look.eyes.filter(|_| !g.is_flat() || g.has_cover());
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
        let from = g.rise_at(cx, cy) + eyes;
        let mut ray = Vec::new();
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
            let long = isqrt_u64(((dx * dx + dy * dy) as u64) << 8) as i32;
            let (depth, edge) = (WOOD_DEPTH * r * 16, WOOD_EDGE * r * 16);
            let (mut leaving, mut run) = (g.cover_at(cx, cy) == Cover::Wood, 0);
            for k in 1..=r {
                let step = |d: i32| (2 * d * k + r).div_euclid(2 * r);
                let (x, y) = (cx + step(dx), cy + step(dy));
                if !on_map(x, y) || !within(x, y) {
                    break;
                }
                let ground = g.rise_at(x, y) - from;
                let man = ground + EYES;
                let trees = || {
                    let under = |&&(t, j): &&(i32, i32)| t * k > man * j;
                    ray.iter().filter(under).count() as i32
                };
                let wood = g.cover_at(x, y) == Cover::Wood;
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

    #[test]
    fn optimized_survey_matches_reference_bit_for_bit() {
        let n = (SIDE * SIDE) as usize;
        let heights: Vec<u16> = (0..n)
            .map(|i| {
                let (x, y) = (i as i32 % SIDE, i as i32 / SIDE);
                (256 + ((x * 29 + y * 17) % 113) * 6) as u16
            })
            .collect();
        let cover_woods: Vec<u8> = (0..n)
            .map(|i| {
                let (x, y) = (i as i32 % SIDE, i as i32 / SIDE);
                if (12..48).contains(&x) && (x + y * 3) % 4 != 0 {
                    Cover::Wood as u8
                } else {
                    0
                }
            })
            .collect();
        let own_levels: Vec<u16> = (0..n).map(|i| if i % 7 == 0 { 520 } else { 0 }).collect();

        let hilly_no_cover = Terrain::new(
            &Ground {
                heights: &heights,
                ..Ground::FLAT
            },
            SIDE as u32,
        );
        let hilly_wooded = Terrain::new(
            &Ground {
                heights: &heights,
                cover: &cover_woods,
                water_level: 400,
                water_levels: &own_levels,
                ..Ground::FLAT
            },
            SIDE as u32,
        );
        let flat_wooded = Terrain::new(
            &Ground {
                cover: &cover_woods,
                ..Ground::FLAT
            },
            SIDE as u32,
        );

        let looks = [
            Look {
                at: at(24, 34),
                reach: Fx::from_int(34),
                eyes: Some(EYES),
            },
            Look {
                at: at(0, 0),
                reach: Fx::from_int(20),
                eyes: Some(TALL_EYES),
            },
            Look {
                at: at(SIDE - 1, SIDE - 1),
                reach: Fx::from_int(25),
                eyes: Some(HIGH_EYES),
            },
            Look {
                at: at(18, 22),
                reach: Fx::from_ratio(35, 2),
                eyes: Some(EYES),
            },
            Look {
                at: at(-1, 10),
                reach: Fx::from_int(12),
                eyes: Some(EYES),
            },
            Look {
                at: at(SIDE, 30),
                reach: Fx::from_int(12),
                eyes: Some(EYES),
            },
            Look {
                at: at(30, 30),
                reach: Fx::from_int(18),
                eyes: None,
            },
        ];

        let mut ray = Vec::new();
        for g in [&hilly_no_cover, &hilly_wooded, &flat_wooded] {
            for look in &looks {
                let mut got = vec![false; n];
                let mut want = vec![false; n];
                g.survey(look, SIDE, &mut ray, |x, y| {
                    got[(y * SIDE + x) as usize] = true;
                });
                survey_reference(g, look, SIDE, |x, y| {
                    want[(y * SIDE + x) as usize] = true;
                });
                assert_eq!(got, want, "mismatch for look {look:?}");
            }
        }
    }
}
