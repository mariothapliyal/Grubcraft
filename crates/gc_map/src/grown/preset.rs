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

use serde::{Deserialize, Serialize};

use super::field::{Grid, ONE, fbm, hypot, lerp, mul, smoothstep};
use super::{Dials, WATER_LINE};
use crate::conquest::{SHARE, SharePiece, TOADS};
use crate::def::{Kind, Pos};
use crate::map::Placed;
use crate::wilds::Wildness;

/// The launch maps' presets of grown Conquest land (docs/47, stage 7):
/// the same generator, steered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub enum Preset {
    /// Grown land as the seed and wildness make it.
    #[default]
    Standard,
    /// Hollow Lung: a great bowl in the middle with the Heart in it and
    /// four Shrines on its rim, the starts on the outer slope.
    HollowLung,
    /// Marrowfen: low, wet ground, few Grub seeps and many Marrow veins,
    /// bogs, fords and more Bile Toad camps.
    Marrowfen,
}

impl Preset {
    /// The launch maps, in the order the lobby lists them last.
    pub const LAUNCH: [Preset; 2] = [Preset::HollowLung, Preset::Marrowfen];

    /// The lobby's name for the map.
    pub fn name(self) -> &'static str {
        match self {
            Preset::Standard => "Grown land",
            Preset::HollowLung => "Hollow Lung",
            Preset::Marrowfen => "Marrowfen",
        }
    }

    /// What the lobby says of the map under its name.
    pub fn blurb(self) -> &'static str {
        match self {
            Preset::Standard => "",
            Preset::HollowLung => {
                "Two to four players. A great bowl in the middle with the Titan's Heart in it, four Shrines on its rim and the starts on the slope outside."
            }
            Preset::Marrowfen => {
                "Two to four players. Low, wet ground: few Grub seeps, many Marrow veins, bogs, fords and more Bile Toad camps. Made for the Choir and the Concord."
            }
        }
    }

    /// Whether four Shrines stand on a rim (and the land has no standing
    /// stones of its own).
    pub fn rim_shrines(self) -> bool {
        self == Preset::HollowLung
    }

    /// Whether the land has its standing stones (a lone Shrine on high
    /// ground).
    pub fn wild_stones(self) -> bool {
        !self.rim_shrines()
    }

    /// The narrowest formation, tiles across, that must be able to march
    /// between every start, the Heart and every Shrine (none for plain
    /// grown land).
    pub fn min_formation_width(self) -> Option<i32> {
        (self != Preset::Standard).then_some(BIG_FORMATION_TILES)
    }
}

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
/// How far the bowl is bent out of round, as a share of the map's side.
const BENT_PERCENT: i32 = 7;
/// A gap's floor over the bowl's floor, so water leaves by it.
const GAP: i32 = ONE / 10;

impl Preset {
    /// The dials of grown land: the wildness's own for the standard land,
    /// gentler ground for Hollow Lung (the bowl is the feature, not crags)
    /// and wet low ground for Marrowfen.
    pub(super) fn dials(self, wildness: Wildness) -> Dials {
        match self {
            Preset::Standard => Dials::of(wildness),
            Preset::HollowLung => Dials {
                mountains: 60,
                peaks: 3 * ONE,
                crags: ONE * 12 / 10,
                river_per_mille: 26,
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

    /// The tiles that stay dry, where no rain falls: Hollow Lung's bowl is
    /// cut into `h` (see [`bowl`]); other land has none.
    pub(super) fn bowl(self, h: &mut Grid, seed: u32) -> Option<Vec<bool>> {
        self.rim_shrines().then(|| bowl(h, seed))
    }
}

/// Carve Hollow Lung's bowl into the land `h`: returns the tiles that stay
/// dry (inside the rim), where no rain falls.
///
/// The bowl is round the middle of the map: a flat floor, a rim a smooth
/// rise away, and a slope outside the rim down to the land. No ring in
/// nature is a circle: the whole of it is bent by noise. Only its four
/// corners stay true, where the Shrines stand on the crest
/// ([`rim_places`]).
fn bowl(h: &mut Grid, seed: u32) -> Vec<bool> {
    let n = h.n;
    let rim = i64::from(rim_radius(n));
    let floor = rim * FLOOR_PERCENT / 100;
    let outer = rim + rim * OUTER_PERCENT / 100;
    let detail = h.blur(4, 2);
    let bent = [0, 1].map(|k| fbm(n, seed.wrapping_add(k), n as i32 * ONE / 6, 3));
    let far = n as i32 * ONE * BENT_PERCENT / 100;
    let mut dry = vec![false; n * n];
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            // Half tiles from the middle of the map (n - 1) / 2.
            let from = |t: usize| (2 * t as i32 - (n as i32 - 1)) * (ONE / 2);
            let (dx, dy) = (from(x), from(y));
            // |sin 2a| is 2|xy| / r^2: 0 on the axes, 1 at the corners.
            let sin2 = |dx: i32, dy: i32| {
                let r = i64::from(hypot(dx, dy));
                let r2 = ((r * r) >> 16).max(1);
                (2 * i64::from(dx.abs()) * i64::from(dy.abs()) / r2) as i32
            };
            let loose = mul(far, smoothstep(ONE, ONE * 55 / 100, sin2(dx, dy).min(ONE)));
            let bend = |k: usize| mul(loose, 2 * bent[k].v[i] - ONE);
            let (dx, dy) = (dx + bend(0), dy + bend(1));
            let r = i64::from(hypot(dx, dy));
            if r >= outer * i64::from(ONE) {
                continue;
            }
            // How high the rim stands here: its full height away from the
            // four gaps (on the axes), the floor's in them.
            let up = smoothstep(ONE * 5 / 100, ONE * 45 / 100, sin2(dx, dy).min(ONE));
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

/// The pieces every share starts with: a start's base, natural
/// expansion, hamlet, Shrine, Bloodseep site and frontier slot, the first
/// of [`SHARE`].
const CORE_PIECES: usize = 9;

const fn contested(kind: Kind, at: Pos, label: &'static str) -> SharePiece {
    SharePiece {
        kind,
        at,
        owned: false,
        label,
    }
}

/// Marrowfen's contested ground: one seep, five veins in three groups, a
/// camp of Bile Toads at each group.
const MARROWFEN_FIELDS: [SharePiece; 10] = [
    contested(Kind::GrubSeep, (45, 55), ""),
    contested(Kind::CreepCamp, (50, 60), TOADS),
    contested(Kind::MarrowVein, (-30, 70), ""),
    contested(Kind::MarrowVein, (-20, 74), ""),
    contested(Kind::CreepCamp, (-25, 80), TOADS),
    contested(Kind::MarrowVein, (-65, 50), ""),
    contested(Kind::MarrowVein, (-72, 40), ""),
    contested(Kind::CreepCamp, (-70, 58), TOADS),
    contested(Kind::MarrowVein, (65, 5), ""),
    contested(Kind::CreepCamp, (70, 10), TOADS),
];

impl Preset {
    /// How many pieces a share has.
    pub(crate) fn share_len(self) -> usize {
        match self {
            Preset::Standard => SHARE.len(),
            Preset::HollowLung => SHARE.len() - 1,
            Preset::Marrowfen => CORE_PIECES + MARROWFEN_FIELDS.len(),
        }
    }

    /// The shares' pieces, in order: the standard [`SHARE`], less its
    /// Shrine for Hollow Lung (the Shrines stand on the rim), and for
    /// Marrowfen its contested seeps and vein traded for
    /// [`MARROWFEN_FIELDS`].
    pub(crate) fn share(self) -> Vec<SharePiece> {
        match self {
            Preset::Standard => SHARE.to_vec(),
            Preset::HollowLung => (SHARE.iter())
                .filter(|p| p.kind != Kind::Shrine)
                .copied()
                .collect(),
            Preset::Marrowfen => (SHARE[..CORE_PIECES].iter())
                .chain(&MARROWFEN_FIELDS)
                .copied()
                .collect(),
        }
    }
}

/// Where Hollow Lung's rim Shrines can stand: near the rim's crest at
/// each of its four corners, wherever there is room (`fits`).
pub(super) fn rim_places(n: usize, fits: &dyn Fn(Pos) -> bool) -> [Vec<Pos>; 4] {
    // The rim at 45 degrees: the radius over the root of two.
    let d = rim_radius(n) * 7071 / 10_000;
    let c = (n as i32 - 1) / 2;
    [(-1, -1), (1, -1), (1, 1), (-1, 1)].map(|(east, south)| {
        let want = (c + east * d, c + south * d);
        (-12..=12i32)
            .flat_map(|dy| (-12..=12i32).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| dx * dx + dy * dy <= 144)
            .map(|(dx, dy)| (want.0 + dx, want.1 + dy))
            .filter(|&p| fits(p))
            .collect()
    })
}

/// The widest formation [`Formations`] tells of: a radius of eight
/// tiles, seventeen across.
pub const MAX_FORMATION_RADIUS: i32 = 8;

/// A big army in column is this many tiles across: a launch map must let
/// one march between every start, the Heart and every Shrine.
pub const BIG_FORMATION_TILES: i32 = 9;

/// How near a target a formation must come, tiles beyond its radius (a
/// target stands against cliffs or water).
const NEAR_TARGET: i32 = 4;

/// The tiles a formation must be able to reach: `starts` (every start
/// object's, if `None`), the Heart and every Shrine.
pub fn formation_targets(objects: &[Placed], starts: Option<&[Pos]>) -> Vec<Pos> {
    let mut out: Vec<Pos> = match starts {
        Some(s) => s.to_vec(),
        None => objects
            .iter()
            .filter(|o| o.kind == Kind::Start)
            .map(|o| o.at)
            .collect(),
    };
    out.extend(
        (objects.iter())
            .filter(|o| matches!(o.kind, Kind::Heart | Kind::Shrine))
            .map(|o| o.at),
    );
    out
}

/// How wide a formation can march from one start over a map's walkable
/// ground: for each tile, the widest formation (as a radius, 0 for a single
/// file, up to [`MAX_FORMATION_RADIUS`]) that can come to it from the start,
/// the narrowest place on its best way. Worked out once (a distance
/// transform and a widest-path flood), then asked of any targets.
pub struct Formations {
    n: i32,
    /// One more than the radius that reaches the tile, 0 where none can.
    reach: Vec<u8>,
}

impl Formations {
    /// The formations that can march from `first` on an `n`-tile map whose
    /// walkable ground is `walk` (row by row).
    pub fn new(n: i32, walk: &[bool], first: Pos) -> Formations {
        let side = n as usize;
        let cap = (MAX_FORMATION_RADIUS + 1) as u8;
        // Clearance: the most tiles (up to the cap) in any direction a
        // square round the tile stays walkable, counting the tile; the map's
        // edge is not walkable (a chessboard distance transform).
        let at = |c: &[u8], x: i32, y: i32| -> u8 {
            if x < 0 || y < 0 || x >= n || y >= n {
                0
            } else {
                c[(y * n + x) as usize]
            }
        };
        let mut clear = vec![0u8; side * side];
        for y in 0..n {
            for x in 0..n {
                let i = (y * n + x) as usize;
                if walk[i] {
                    let d = at(&clear, x - 1, y)
                        .min(at(&clear, x - 1, y - 1))
                        .min(at(&clear, x, y - 1))
                        .min(at(&clear, x + 1, y - 1));
                    clear[i] = (d + 1).min(cap);
                }
            }
        }
        for y in (0..n).rev() {
            for x in (0..n).rev() {
                let i = (y * n + x) as usize;
                if clear[i] != 0 {
                    let d = at(&clear, x + 1, y)
                        .min(at(&clear, x + 1, y + 1))
                        .min(at(&clear, x, y + 1))
                        .min(at(&clear, x - 1, y + 1));
                    clear[i] = clear[i].min((d + 1).min(cap));
                }
            }
        }
        // The widest way from the start: a flood that always takes the
        // widest open tile next (levels are few, so one list a level).
        let mut reach = vec![0u8; side * side];
        let inside = |p: Pos| (0..n).contains(&p.0) && (0..n).contains(&p.1);
        if inside(first) && clear[(first.1 * n + first.0) as usize] != 0 {
            let mut levels: Vec<Vec<Pos>> = vec![Vec::new(); usize::from(cap) + 1];
            let start = clear[(first.1 * n + first.0) as usize];
            reach[(first.1 * n + first.0) as usize] = start;
            levels[usize::from(start)].push(first);
            for level in (1..=usize::from(cap)).rev() {
                while let Some((x, y)) = levels[level].pop() {
                    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let p = (x + dx, y + dy);
                        if !inside(p) {
                            continue;
                        }
                        let j = (p.1 * n + p.0) as usize;
                        let w = clear[j].min(level as u8);
                        if w > reach[j] {
                            reach[j] = w;
                            levels[usize::from(w)].push(p);
                        }
                    }
                }
            }
        }
        Formations { n, reach }
    }

    /// The widest formation, tiles across (odd), that comes within
    /// `NEAR_TARGET` tiles beyond its own radius of every one of `targets`;
    /// 0 if not even a single file does.
    pub fn width_to(&self, targets: &[Pos]) -> i32 {
        let n = self.n;
        let window = MAX_FORMATION_RADIUS + NEAR_TARGET;
        let radius = |t: Pos| -> Option<i32> {
            (-window..=window)
                .flat_map(|dy| (-window..=window).map(move |dx| (dx, dy)))
                .filter_map(|(dx, dy)| {
                    let p = (t.0 + dx, t.1 + dy);
                    if !(0..n).contains(&p.0) || !(0..n).contains(&p.1) {
                        return None;
                    }
                    let rad = i32::from(self.reach[(p.1 * n + p.0) as usize]) - 1;
                    // Reached at rad, within rad + NEAR_TARGET of it.
                    (rad >= 0 && dx.abs().max(dy.abs()) <= rad + NEAR_TARGET).then_some(rad)
                })
                .max()
        };
        let mut widest = MAX_FORMATION_RADIUS;
        for &t in targets {
            match radius(t) {
                Some(r) => widest = widest.min(r),
                None => return 0,
            }
        }
        2 * widest + 1
    }
}

/// The formations that can march from a map's first start over its walkable
/// ground ([`crate::Map::standable`]); `walk` and `ground` are as the map's
/// checks have them.
pub fn map_formations(map: &crate::Map, walk: &[bool]) -> Option<Formations> {
    let first = map.objects_of(Kind::Start).next()?.at;
    Some(Formations::new(map.tiles as i32, walk, first))
}

/// Whether a launch map's land is fit to play, reusing precomputed `ground`
/// and `walk` (`Map::standable`) slices: no site stands on a ford or cliff
/// (a camp, a frontier slot or a Bloodseep may be wet), and a big formation
/// can march between every start, the Heart and every Shrine.
pub(super) fn playable_with(
    tiles: u32,
    objects: &[Placed],
    ground: &[crate::Ground],
    walk: &[bool],
    min_width: i32,
) -> bool {
    let n = tiles as i32;
    let spots = objects.iter().all(|o| {
        let g = ground[(o.at.1 * n + o.at.0) as usize];
        let wet_ok = matches!(
            o.kind,
            Kind::CreepCamp | Kind::FrontierSlot | Kind::Bloodseep
        );
        g != crate::Ground::Blocked && (g != crate::Ground::Ford || wet_ok)
    });
    let first = objects.iter().find(|o| o.kind == Kind::Start).map(|o| o.at);
    spots
        && first.is_some_and(|first| {
            Formations::new(n, walk, first).width_to(&formation_targets(objects, None)) >= min_width
        })
}

/// Whether a launch map's land is fit to play: no site stands on a ford or
/// cliff (a camp, a frontier slot or a Bloodseep may be wet), and a big
/// formation can march between every start, the Heart and every Shrine.
/// (Trails don't change what can be walked, so the land before they are
/// worn will do.) A map that isn't is made again from the next seed.
#[cfg(test)]
pub(super) fn playable(map: &crate::Map, min_width: i32) -> bool {
    let ground = map.tile_ground(&map.nav_costs());
    let walk = map.standable(&ground);
    playable_with(map.tiles, &map.objects, &ground, &walk, min_width)
}
