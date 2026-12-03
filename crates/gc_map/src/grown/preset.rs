//! The launch maps' presets (docs/47, stage 7): grown Conquest land
//! steered by a few numbers, not a new generator.
//!
//! **Hollow Lung** carves a great bowl round the middle of the map, with
//! its rim a long gentle ridge and four wide gaps in it (north, east,
//! south and west) at the floor's own height, so the bowl drains and
//! nobody has to climb. Its Heart stands on the floor, four Shrines
//! stand on the rim between the gaps, and the starts are out on the
//! slope below. **Marrowfen** sinks the land toward the water, makes
//! more of it fen and lets more rivers form, so the ground is low, wet
//! and boggy, cut by fords; its share trades Grub for Marrow (see
//! [`share_of`]).

use super::field::{Grid, ONE, hypot, lerp, mul, smoothstep};
use super::{Dials, Preset, WATER_LINE};
use crate::conquest::{GOLEMS, SHARE, SharePiece, TOADS};
use crate::def::{Kind, Pos};
use crate::stamp::dist2;
use crate::wilds::Wildness;

/// The rim's radius from the map's middle, in tiles on an `n`-tile map.
pub fn rim_radius(n: usize) -> i32 {
    n as i32 * 19 / 100
}

/// The bowl's floor reaches this share of the rim's radius.
const FLOOR_PERCENT: i64 = 58;
/// The slope outside the rim runs down to the land over this many times
/// the rim's radius more.
const OUTER_PERCENT: i64 = 140;
/// The floor stands this high over the water line, and the rim this much
/// higher still (fixed-point tiles).
const FLOOR: i32 = ONE * 24 / 10;
const RISE: i32 = ONE * 42 / 10;
/// A gap's floor over the bowl's floor, so water leaves by it.
const GAP: i32 = ONE / 10;

/// The dials of grown land for a preset: the wildness's own for the
/// standard land, gentler ground for Hollow Lung (the bowl is the
/// feature, not crags) and wet low ground for Marrowfen.
pub(super) fn dials(preset: Preset, wildness: Wildness) -> Dials {
    match preset {
        Preset::Standard => Dials::of(wildness),
        Preset::HollowLung => Dials {
            mountains: 60,
            peaks: 3 * ONE,
            crags: ONE * 12 / 10,
            ..Dials::of(Wildness::Plains)
        },
        Preset::Marrowfen => Dials {
            mountains: 0,
            peaks: 2 * ONE,
            crags: ONE,
            forest: ONE * 3 / 10,
            river_per_mille: 6,
            sink: ONE * 7 / 10,
            fen_moist: ONE * 38 / 100,
            fen_height: ONE * 3,
            ..Dials::of(Wildness::Plains)
        },
    }
}

/// Carve Hollow Lung's bowl into the land `h`: returns the tiles that stay
/// dry (inside the rim), where no rain falls.
///
/// The bowl is round the middle of the map's turned copy (so the south
/// half stays the north's turned copy): a flat floor, a rim a smooth rise
/// away, and a slope outside the rim down to the land.
pub(super) fn bowl(h: &mut Grid) -> Vec<bool> {
    let n = h.n;
    let rim = i64::from(rim_radius(n));
    let floor = rim * FLOOR_PERCENT / 100;
    let outer = rim + rim * OUTER_PERCENT / 100;
    let detail = h.blur(4, 2);
    let mut dry = vec![false; n * n];
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            // Half tiles from the middle of the map (n - 1) / 2.
            let (dx2, dy2) = (2 * x as i64 - (n as i64 - 1), 2 * y as i64 - (n as i64 - 1));
            let r = i64::from(hypot(
                (dx2 * i64::from(ONE) / 2) as i32,
                (dy2 * i64::from(ONE) / 2) as i32,
            ));
            if r >= outer * i64::from(ONE) {
                continue;
            }
            // How high the rim stands here: its full height away from the
            // four gaps (on the axes), the floor's in them. |sin 2a| is
            // 2|xy| / r^2.
            let r2 = (dx2 * dx2 + dy2 * dy2).max(1);
            let sin2 = (4 * dx2.abs() * dy2.abs() * i64::from(ONE) / (2 * r2)) as i32;
            let up = smoothstep(ONE * 5 / 100, ONE * 45 / 100, sin2.clamp(0, ONE));
            let crest = FLOOR + GAP + mul(RISE, up);
            let h0 = WATER_LINE;
            let ri = r as i32;
            let (rf, rr, ro) = (
                (floor * i64::from(ONE)) as i32,
                (rim * i64::from(ONE)) as i32,
                (outer * i64::from(ONE)) as i32,
            );
            // Inside the rim: the floor rising to the crest, a little of
            // the land's own detail kept.
            let rise = smoothstep(rf, rr, ri);
            let keep_detail = mul(ONE * 35 / 100, h.v[i] - detail.v[i]);
            if ri <= rr {
                h.v[i] = h0 + FLOOR + mul(crest - FLOOR, rise) + mul(keep_detail, ONE - rise);
                dry[i] = true;
            } else {
                // Outside: the crest sinks into the land.
                let w = smoothstep(ro, rr, ri);
                h.v[i] = lerp(h.v[i], h0 + crest + keep_detail, w);
            }
        }
    }
    dry
}

/// The shares' pieces for a preset, in order: the standard
/// [`SHARE`](crate::conquest::SHARE), less its Shrine for Hollow Lung
/// (the Shrines stand on the rim), and for Marrowfen with its contested
/// seeps traded for Marrow veins and a camp of Bile Toads at each.
pub(crate) fn share_of(preset: Preset) -> Vec<SharePiece> {
    let mut out: Vec<SharePiece> = Vec::new();
    let copy = |p: &SharePiece| SharePiece {
        kind: p.kind,
        at: p.at,
        owned: p.owned,
        label: p.label,
    };
    match preset {
        Preset::Standard => out.extend(SHARE.iter().map(copy)),
        Preset::HollowLung => out.extend(SHARE.iter().filter(|p| p.kind != Kind::Shrine).map(copy)),
        Preset::Marrowfen => {
            // The base, the natural expansion, a hamlet, a Shrine, a
            // Bloodseep site and a frontier slot as always.
            out.extend(SHARE.iter().take(9).map(copy));
            let piece = |kind, at, label| SharePiece {
                kind,
                at,
                owned: false,
                label,
            };
            let _ = GOLEMS;
            out.extend([
                // One contested seep, five veins in three groups, and a
                // camp of Bile Toads at each group.
                piece(Kind::GrubSeep, (45, 55), ""),
                piece(Kind::CreepCamp, (50, 60), TOADS),
                piece(Kind::MarrowVein, (-30, 70), ""),
                piece(Kind::MarrowVein, (-20, 74), ""),
                piece(Kind::CreepCamp, (-25, 80), TOADS),
                piece(Kind::MarrowVein, (-65, 50), ""),
                piece(Kind::MarrowVein, (-72, 40), ""),
                piece(Kind::CreepCamp, (-70, 58), TOADS),
                piece(Kind::MarrowVein, (65, 5), ""),
                piece(Kind::CreepCamp, (70, 10), TOADS),
            ]);
        }
    }
    out
}

/// Hollow Lung's rim Shrines in the north half: on the rim's crest at its
/// north-west and north-east, or the nearest place with room (`fits`).
pub(crate) fn rim_shrines(n: usize, fits: &dyn Fn(Pos) -> bool) -> Option<Vec<Pos>> {
    // The rim at 45 degrees: the radius over the root of two.
    let d = i64::from(rim_radius(n)) * 7071 / 10_000;
    let c = (n as i64 - 1) / 2;
    [-1i64, 1]
        .into_iter()
        .map(|side| {
            let want = ((c + side * d) as i32, (c - d) as i32);
            (-12..=12i32)
                .flat_map(|dy| (-12..=12i32).map(move |dx| (dx, dy)))
                .filter(|&(dx, dy)| dx * dx + dy * dy <= 144)
                .map(|(dx, dy)| (want.0 + dx, want.1 + dy))
                .filter(|&p| fits(p))
                .min_by_key(|&p| (dist2(p, want), p.1, p.0))
        })
        .collect()
}

/// The widest formation [`formation_width`] tries: a radius of eight
/// tiles, seventeen across.
pub const MAX_FORMATION_RADIUS: i32 = 8;

/// A big army in column is this many tiles across: a launch map must let
/// one march between every start, the Heart and every Shrine.
pub const BIG_FORMATION_TILES: i32 = 9;

/// How wide a formation can march from `first` to every one of `targets`
/// on an `n`-tile map whose walkable ground is `walk` (row by row): the
/// most tiles across (odd: a tile and `r` more each side, up to
/// [`MAX_FORMATION_RADIUS`]) for which a flood from `first` over the ground
/// that wide (a tile counts if the square of `r` tiles round it is
/// walkable) comes within `r + 4` tiles of every target (a target stands
/// against cliffs or water, so the formation need only come near it).
/// 0 if not even a single file can.
pub fn formation_width(n: i32, walk: &[bool], first: Pos, targets: &[Pos]) -> i32 {
    let at = |p: Pos| (p.1 * n + p.0) as usize;
    let inside = |p: Pos| (0..n).contains(&p.0) && (0..n).contains(&p.1);
    let mut widest = 0;
    let mut open = walk.to_vec();
    for rad in 0..=MAX_FORMATION_RADIUS {
        if rad > 0 {
            // One more tile each way: erode by a 3 by 3 square.
            let src = open.clone();
            for y in 0..n {
                for x in 0..n {
                    open[at((x, y))] = src[at((x, y))]
                        && (-1..=1).all(|dy| {
                            (-1..=1).all(|dx| {
                                let p = (x + dx, y + dy);
                                inside(p) && src[at(p)]
                            })
                        });
                }
            }
        }
        // Flood from the nearest eroded tile to the first start.
        let Some(from) = (0..=10i32)
            .flat_map(|d| {
                (-d..=d).flat_map(move |dy| {
                    (-d..=d)
                        .filter(move |&dx: &i32| dx.abs().max(dy.abs()) == d)
                        .map(move |dx| (first.0 + dx, first.1 + dy))
                })
            })
            .find(|&q| inside(q) && open[at(q)])
        else {
            break;
        };
        let mut seen = vec![false; open.len()];
        let mut todo = std::collections::VecDeque::from([from]);
        seen[at(from)] = true;
        while let Some((x, y)) = todo.pop_front() {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let p = (x + dx, y + dy);
                if inside(p) && open[at(p)] && !seen[at(p)] {
                    seen[at(p)] = true;
                    todo.push_back(p);
                }
            }
        }
        let reach = rad + 4;
        let all = targets.iter().all(|&t| {
            (-reach..=reach).any(|dy| {
                (-reach..=reach).any(|dx| {
                    let p = (t.0 + dx, t.1 + dy);
                    inside(p) && seen[at(p)]
                })
            })
        });
        if !all {
            break;
        }
        widest = 2 * rad + 1;
    }
    widest
}

/// Whether a launch map's finished land (trails and all) is fit to play:
/// no site stands on a ford or cliff (a camp, a frontier slot or a
/// Bloodseep may be wet), and a big formation can march between every
/// start, the Heart and every Shrine. A map that isn't is made again
/// from the next seed.
pub(super) fn playable(def: &crate::def::MapDef) -> bool {
    let map = crate::Map::from_def(def);
    let n = map.tiles as i32;
    let ground = map.tile_ground(&map.nav_costs());
    let walk = map.standable(&ground);
    let spots = map.objects.iter().all(|o| {
        let g = ground[(o.at.1 * n + o.at.0) as usize];
        let wet_ok = matches!(
            o.kind,
            Kind::CreepCamp | Kind::FrontierSlot | Kind::Bloodseep
        );
        g != crate::Ground::Blocked && (g != crate::Ground::Ford || wet_ok)
    });
    let targets: Vec<Pos> = (map.objects.iter())
        .filter(|o| matches!(o.kind, Kind::Start | Kind::Heart | Kind::Shrine))
        .map(|o| o.at)
        .collect();
    let Some(first) = map.objects_of(Kind::Start).next().map(|o| o.at) else {
        return false;
    };
    spots && formation_width(n, &walk, first, &targets) >= BIG_FORMATION_TILES
}
