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
        if self.is_flat() && !self.has_cover() {
            return true;
        }
        // Looked at from the lesser end whoever asks, so both get the same
        // answer.
        let ((p, up), (q, uq)) = if (a.0.x, a.0.y) <= (b.0.x, b.0.y) {
            (a, b)
        } else {
            (b, a)
        };
        let d = q - p;
        let tiles = (isqrt_u64(d.length_sq_raw()) >> SHIFT) as i32;
        if tiles < 2 {
            return true;
        }
        let zp = self.rise_at(p.x.floor_int(), p.y.floor_int()) + up;
        let zq = self.rise_at(q.x.floor_int(), q.y.floor_int()) + uq;
        let along = |from: Fx, way: Fx, k: i32, n: i32| {
            let step = i64::from(way.raw()) * i64::from(k) / i64::from(n);
            ((i64::from(from.raw()) + step) >> SHIFT) as i32
        };
        // Heights fit 17 bits, and no map is 2^13 tiles across: nothing
        // below overflows.
        if tiles > LOOKS
            && (1..LOOKS).any(|k| {
                let (x, y) = (along(p.x, d.x, k, LOOKS), along(p.y, d.y, k, LOOKS));
                self.rise_at(x, y) * LOOKS > zp * (LOOKS - k) + zq * k
            })
        {
            return false;
        }
        let n = tiles;
        // Trees passed, and how many of the last looks in a row were trees.
        let (mut trees, mut run) = (0, 0);
        let mut leaving = self.cover_at(p.x.floor_int(), p.y.floor_int()) == Cover::Wood;
        let entering = self.cover_at(q.x.floor_int(), q.y.floor_int()) == Cover::Wood;
        for k in 1..n {
            let (x, y) = (along(p.x, d.x, k, n), along(p.y, d.y, k, n));
            let line = zp * (n - k) + zq * k;
            let ground = self.rise_at(x, y);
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
}
