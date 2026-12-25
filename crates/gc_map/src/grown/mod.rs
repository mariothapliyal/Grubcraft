//! Living Land: grown land (docs/27-living-land.md, stage 1). Instead of
//! stamping lines and discs, the land grows from fields of numbers, each
//! layer reading what the ones before it left:
//!
//! 1. **Shape** ([`shape`]): warped fractal noise for the broad land,
//!    ridged noise for branching crests inside a wandering outline of
//!    mountain country.
//! 2. **Rock** ([`shape`]): strata benches whose edges are cliffs where a
//!    noise field says sharp and ramps where it says soft, and crags on the
//!    highest cores.
//! 3. **Weather** ([`erode`]): simulated raindrops cut gullies and lay
//!    fans, then steep slopes crumble a little.
//! 4. **Water** ([`water`]): every drop's way down to the edge, rivers
//!    where enough gathers (as wide as their flow, bending more on flat
//!    land), lakes in basins that can't drain, valleys easing down to them.
//! 5. **Biomes and habitats** ([`biome`]): wetness, height, which way a
//!    slope faces and the age of a wood choose a [`Habitat`] for every
//!    tile, and each habitat its woods, tall grass and thicket.
//!
//! Fairness comes two ways ([`Fairness`]). **Mirrored**: the land is grown
//! whole, then the south half is made a turned copy of the north along a
//! wandering seam, so every start has the same land round it, and the
//! starts are the seeded map's plateaus. **Measured** (stage 3): the land
//! is grown whole and left so, and a search ([`starts`]) places each start
//! near its plateau where the walks to the enemy come out equal. Either
//! way each start stands in a flat open clearing the mountains keep away
//! from (under Measured, the same clearing for every start).
//!
//! The map's description ([`describe`]) holds only the seed, the
//! wildness, the starts and the sites; the loader grows the land again
//! from them ([`grow`], cached), so a map is the same bytes on every
//! machine. All of it is whole-number maths.

mod biome;
mod course;
mod erode;
pub(crate) mod field;
mod levels;
pub mod preset;
pub use preset::Preset;
mod room;
mod shape;
mod starts;
pub(crate) mod trails;
mod water;
pub(crate) use water::{bank_rise, current};
mod ways;

use std::sync::{Arc, Mutex};

use gc_fixed::{Angle, Fx, FxVec2};
use serde::{Deserialize, Serialize};

use crate::def::{
    CoverKind, CoverOp, Kind, Land, MapDef, Mode, Object, Pos, SetPiece, SetPieceKind, Shape,
    SizeClass, Symmetry, TerrainOp,
};
use crate::generate::{START_PLATEAUS, plateaus};
use crate::recipe::{BASE, WATER, start_objects};
use crate::stamp::dist2;
use crate::wilds::Wildness;
use field::{Grid, ONE, Seeds, fbm, hypot, mul, smoothstep};

/// The water line, in fixed-point tiles: the Wilds' water line (24
/// sixteenths of a tile).
pub(crate) const WATER_LINE: i32 = WATER * ONE / 16;
/// Ground rising faster than this per tile is a cliff (the nav rules').
pub(crate) const CLIFF: i32 = ONE * 12 / 10;
/// The highest grown ground, in fixed-point tiles, a little under the
/// highest the map can hold.
const TOP: i32 = 13 * ONE + ONE / 2;

/// The smallest grown map, in tiles a side (as the Wilds).
pub const MIN_TILES: i32 = crate::wilds::MIN_TILES;

/// What grows on a tile: each biome split by height, wetness, which way a
/// slope faces, rock and the age of the woods (docs/27, "Biome depth").
/// Drawn, and the choice of woods, grass and thicket; the simulation reads
/// the cover, and scrub edge as scrub to clear (`Map::settle_growth`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[repr(u8)]
pub enum Habitat {
    FlowerMeadow,
    #[default]
    Grassland,
    /// Bushes and young trees where meadow meets forest, and on rough
    /// slopes: scrub, which a growing base clears first (idea 22).
    ScrubEdge,
    WetMeadow,
    OldGrowth,
    BirchFringe,
    FernHollow,
    Glade,
    SedgeTussock,
    AlderCarr,
    PeatBog,
    HeatherMoor,
    Scree,
    TreeLine,
    BareRock,
    CrackedFlat,
    BoneDrift,
    RibField,
    DyingGrass,
    /// Shingle on the inside of a river's bend, just above the water
    /// (docs/41 step 3).
    GravelBar,
    /// Reeds standing in the slack shallows of a lake shore: tall grass.
    ReedBed,
    /// Sand on a gently sloping lake shore.
    Beach,
    /// Ground worn bare by feet, on the trails between the starts, the
    /// villages and the other sites.
    Trail,
}

impl Habitat {
    pub const ALL: [Habitat; 23] = [
        Habitat::FlowerMeadow,
        Habitat::Grassland,
        Habitat::ScrubEdge,
        Habitat::WetMeadow,
        Habitat::OldGrowth,
        Habitat::BirchFringe,
        Habitat::FernHollow,
        Habitat::Glade,
        Habitat::SedgeTussock,
        Habitat::AlderCarr,
        Habitat::PeatBog,
        Habitat::HeatherMoor,
        Habitat::Scree,
        Habitat::TreeLine,
        Habitat::BareRock,
        Habitat::CrackedFlat,
        Habitat::BoneDrift,
        Habitat::RibField,
        Habitat::DyingGrass,
        Habitat::GravelBar,
        Habitat::ReedBed,
        Habitat::Beach,
        Habitat::Trail,
    ];

    /// The habitat a tile's byte stands for (grassland for anything unknown).
    pub fn from_u8(b: u8) -> Habitat {
        Habitat::ALL
            .get(usize::from(b))
            .copied()
            .unwrap_or_default()
    }

    /// What is left of it once its trees, scrub and bog are cleared: the
    /// open ground round a start.
    pub(crate) fn cleared(self) -> Habitat {
        use Habitat::*;
        match self {
            OldGrowth | BirchFringe | FernHollow => Glade,
            AlderCarr | PeatBog | ReedBed => SedgeTussock,
            ScrubEdge => Grassland,
            TreeLine => HeatherMoor,
            other => other,
        }
    }

    /// The biome it belongs to.
    pub fn land(self) -> Land {
        use Habitat::*;
        match self {
            FlowerMeadow | Grassland | ScrubEdge | WetMeadow | GravelBar | Beach | Trail => {
                Land::Meadow
            }
            OldGrowth | BirchFringe | FernHollow | Glade => Land::Forest,
            SedgeTussock | AlderCarr | PeatBog | ReedBed => Land::Fen,
            HeatherMoor | Scree | TreeLine | BareRock => Land::Highland,
            CrackedFlat | BoneDrift | RibField | DyingGrass => Land::Waste,
        }
    }
}

/// How wild a grown map is, as numbers for the layers.
#[derive(Default)]
pub(crate) struct Dials {
    /// Thousandths of the map that are mountain country.
    pub(crate) mountains: i32,
    /// How high the crests rise over mountain country, fixed-point tiles.
    pub(crate) peaks: i32,
    /// How much sharper than a plain slope the strata edges can be.
    pub(crate) sharpness: i32,
    /// The per-mille height in mountain country above which crags stand.
    pub(crate) crag_line: i32,
    /// How tall the crags are, fixed-point tiles.
    pub(crate) crags: i32,
    /// How wooded the land is: 0 to [`ONE`], about 0.5 for a mixed map.
    pub(crate) forest: i32,
    /// How readily water gathers into rivers: thousandths of the map that
    /// must drain through a tile for a river to start there.
    pub(crate) river_per_mille: i32,
    /// How far the broad land is sunk toward the water line, fixed-point
    /// tiles (0 for most maps: a fen's low ground).
    pub(crate) sink: i32,
    /// The moisture (0 to [`ONE`]) over which low ground is fen, and the
    /// height over the water line (fixed-point tiles) under which it is.
    pub(crate) fen_moist: i32,
    pub(crate) fen_height: i32,
    /// How freely its rivers wander, 0 to a little over [`ONE`].
    pub(crate) bends: i32,
    /// How often a big river parts round an island, 0 to [`ONE`].
    pub(crate) parts: i32,
    /// The widest a river grows, fixed-point tiles.
    pub(crate) widest: i32,
    /// Land without a great vale, spine or fall of its own (launch maps).
    pub(crate) steady: bool,
    /// The biggest a lake may be, as one over this of the map.
    pub(crate) lake_div: usize,
}

impl Dials {
    pub(crate) fn of(wildness: Wildness) -> Dials {
        let plain = Dials {
            sink: 0,
            fen_moist: ONE * 72 / 100,
            fen_height: ONE * 140 / 100,
            bends: ONE,
            parts: ONE / 2,
            widest: 9 * ONE,
            steady: false,
            lake_div: 120,
            ..Dials::default()
        };
        match wildness {
            Wildness::Plains => Dials {
                mountains: 110,
                peaks: 4 * ONE,
                sharpness: 4 * ONE,
                crag_line: 680,
                crags: ONE * 16 / 10,
                forest: ONE * 4 / 10,
                river_per_mille: 9,
                ..plain
            },
            Wildness::Mixed => Dials {
                mountains: 300,
                peaks: 6 * ONE,
                sharpness: 7 * ONE,
                crag_line: 560,
                crags: ONE * 28 / 10,
                forest: ONE / 2,
                river_per_mille: 11,
                ..plain
            },
            Wildness::Wild => Dials {
                mountains: 440,
                peaks: 7 * ONE,
                sharpness: 8 * ONE + ONE / 2,
                crag_line: 520,
                crags: ONE * 32 / 10,
                forest: ONE * 6 / 10,
                river_per_mille: 11,
                ..plain
            },
        }
    }

    /// The dials moved a good way by the seed, so two lands as wild as each
    /// other are still different countries: one of lakes, one of a single
    /// river, one of bare moors. Most are dry land with a river or two to
    /// cross; about one in six has next to no water, and one in six is wet.
    /// A launch map's own are its character and stay; its rivers differ, and
    /// the lie of its land a little.
    fn varied(mut self, seeds: &mut Seeds, preset: Preset) -> Dials {
        let mut between = |lo: i32, hi: i32| field::lerp(lo, hi, seeds.unit());
        let mut part = |lo: i32, hi: i32| between(lo * ONE / 100, hi * ONE / 100);
        self.bends = part(50, 130);
        self.widest = part(600, 900);
        let (hills, high, sharp) = (part(55, 145), part(80, 120), part(60, 120));
        let woods = part(-12, 12);
        // How much must drain to start a river, how small the lakes are
        // kept, and how often a river parts, on dry, usual and wet land.
        let (rivers, lakes, parts) = match part(0, 100) {
            w if w < ONE / 6 => (part(900, 1600), 20 * ONE, 0),
            w if w < ONE * 5 / 6 => (part(280, 480), part(150, 600), part(0, 30)),
            _ => (part(110, 190), part(60, 150), part(20, 70)),
        };
        self.parts = parts;
        self.steady = preset != Preset::Standard;
        if !self.steady {
            self.mountains = mul(self.mountains, hills);
            self.peaks = mul(self.peaks, high);
            self.sharpness = mul(self.sharpness, sharp);
            self.river_per_mille = mul(self.river_per_mille, rivers).max(5);
            self.lake_div = mul(self.lake_div as i32, lakes) as usize;
            self.forest += woods;
        }
        self
    }
}

/// How a grown map is made fair (docs/27-living-land.md, Fairness).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum Fairness {
    /// The south half a turned copy of the north: twins are exact, and the
    /// copy shows at map scale.
    #[default]
    Mirrored,
    /// Land unique all over, the starts placed where the walks to the
    /// enemy come out equal.
    Measured,
}

impl Fairness {
    pub const ALL: [Fairness; 2] = [Fairness::Measured, Fairness::Mirrored];

    pub fn name(self) -> &'static str {
        match self {
            Fairness::Measured => "Measured",
            Fairness::Mirrored => "Mirrored",
        }
    }
}

/// What a description says to grow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Grown {
    pub seed: u64,
    pub wildness: Wildness,
    /// (Descriptions from before stage 3 have none: they were mirrored.)
    #[serde(default)]
    pub fairness: Fairness,
    /// A Conquest map's: the middle is a flat open clearing for the Heart,
    /// as each start is (docs/41, step 1).
    #[serde(default)]
    pub heart: bool,
    /// Three or five on [`Fairness::Measured`] land made for that many
    /// players: their starts stand evenly round a ring instead of in the
    /// six slots (docs/27, 3 and 5 players). 0 (or anything else) for the
    /// six slots.
    #[serde(default)]
    pub ring: u8,
    /// A launch map's preset (docs/47, stage 7); (descriptions from before
    /// it have none: plain grown land).
    #[serde(default)]
    pub preset: Preset,
}

/// The [`Grown::ring`] for land of `fairness` made for `players`: three
/// or five on Measured land stand round a ring, anything else in the six
/// slots.
pub fn ring_for(players: usize, fairness: Fairness) -> u8 {
    match players {
        3 | 5 if fairness == Fairness::Measured => players as u8,
        _ => 0,
    }
}

/// How many of the starts are in play: a small Conquest map's four
/// corners (of `count`), else all of them.
fn starts_in_play(n: usize, heart: bool, count: usize) -> usize {
    if heart && n < crate::def::BIG_MAP_TILES as usize {
        4
    } else {
        count
    }
}

impl Grown {
    /// Where the starts are first put: round a ring for three or five
    /// players on Measured land, else the six slots.
    fn slots(&self, n: usize) -> Vec<Pos> {
        match self.ring {
            3 | 5 if self.fairness == Fairness::Measured => {
                starts::ring(n, usize::from(self.ring), self.seed)
            }
            _ => plateaus(n as u32).to_vec(),
        }
    }
}

/// Grown land, one value per tile, row by row: what the loader starts a
/// grown map from.
#[derive(Clone, Debug)]
pub(crate) struct Raster {
    /// Heights at tile centres, fixed-point tiles.
    pub(crate) height: Grid,
    /// One `gc_sim::Cover` byte per tile.
    pub(crate) cover: Vec<u8>,
    pub(crate) thicket: Vec<bool>,
    /// One [`Land`] byte per tile.
    pub(crate) land: Vec<u8>,
    /// One [`Habitat`] byte per tile.
    pub(crate) habitat: Vec<u8>,
    /// One `gc_sim::Flow` byte per tile: the rivers' current.
    pub(crate) flow: Vec<u8>,
    /// The water's level on each tile, fixed-point tiles: [`WATER_LINE`]
    /// where it is the map's line (docs/27 stage 5), settled on the land as
    /// it stands ([`Raster::settle_water`]).
    pub(crate) level: Vec<i32>,
    /// The body of high water each tile belongs to, and the bodies.
    body: Vec<u16>,
    bodies: levels::Bodies,
    /// The ground kept for the starts, which no water takes.
    keep: Vec<bool>,
    /// Where the starts stand, in lobby order (six, or a ring's three or
    /// five).
    pub(crate) starts: Vec<Pos>,
    /// Whether the land is its own turned copy (so every change to it must
    /// be made to a tile and its turned copy alike).
    pub(crate) mirrored: bool,
}

impl Raster {
    /// Keep the water in its banks and running downhill on the land as it
    /// stands, and give every tile its level (see [`levels`]): after
    /// anything that changes the land.
    pub(crate) fn settle_water(&mut self) {
        self.level = levels::settle(&mut self.height, &self.body, &mut self.bodies, &self.keep);
    }

    /// The water's own levels as the map keeps them ([`crate::Map::levels`]):
    /// one per tile in simulation height units, 0 where it is the map's
    /// line, or none at all when every tile's is.
    pub(crate) fn sim_levels(&self) -> Vec<u16> {
        if self.level.iter().all(|&l| l <= WATER_LINE) {
            return Vec::new();
        }
        let units = i64::from(gc_sim::terrain::HEIGHT_UNITS);
        (self.level.iter())
            .map(|&l| {
                if l <= WATER_LINE {
                    0
                } else {
                    (i64::from(l) * units / i64::from(ONE)).clamp(1, i64::from(u16::MAX)) as u16
                }
            })
            .collect()
    }

    /// The heights in simulation units at each height sample of a map
    /// `side` samples across ([`crate::SAMPLES_PER_TILE`] to a tile),
    /// bilinear between the tile centres.
    pub(crate) fn sample_heights(&self, side: usize) -> Vec<i32> {
        let per = i64::from(crate::SAMPLES_PER_TILE);
        let one = i64::from(ONE);
        let units = i64::from(gc_sim::terrain::HEIGHT_UNITS);
        let g = &self.height;
        let last = g.n as i64 - 1;
        // Bilinear, as `Grid::sample`, with each column's and row's
        // tiles and weights worked out once.
        let axis: Vec<(usize, usize, i64)> = (0..side)
            .map(|s| {
                let at = s as i64 * one / per - one / 2;
                let (i, f) = (at.div_euclid(one), at.rem_euclid(one));
                (
                    i.clamp(0, last) as usize,
                    (i + 1).clamp(0, last) as usize,
                    f,
                )
            })
            .collect();
        let mut out = Vec::with_capacity(side * side);
        for &(y0, y1, fy) in &axis {
            let (r0, r1) = (
                &g.v[y0 * g.n..(y0 + 1) * g.n],
                &g.v[y1 * g.n..(y1 + 1) * g.n],
            );
            for &(x0, x1, fx) in &axis {
                let top = i64::from(r0[x0]) * (one - fx) + i64::from(r0[x1]) * fx;
                let bottom = i64::from(r1[x0]) * (one - fx) + i64::from(r1[x1]) * fx;
                let h = (top * (one - fy) + bottom * fy) >> 32;
                out.push((h * units / one) as i32);
            }
        }
        out
    }
}

/// The grown maps made most recently, so describing a map and then
/// loading it (or loading it twice) grows it once.
type Cached = ((u32, Grown), Arc<Raster>);
static RECENT: Mutex<Vec<Cached>> = Mutex::new(Vec::new());
const CACHED: usize = 2;

/// The land a seed grows, `tiles` on a side.
pub(crate) fn grow(tiles: u32, what: Grown) -> Arc<Raster> {
    let key = (tiles, what);
    if let Ok(cache) = RECENT.lock()
        && let Some((_, r)) = cache.iter().find(|(k, _)| *k == key)
    {
        return Arc::clone(r);
    }
    let raster = Arc::new(grow_fair(tiles as usize, what));
    if let Ok(mut cache) = RECENT.lock() {
        cache.retain(|(k, _)| *k != key);
        cache.insert(0, (key, Arc::clone(&raster)));
        cache.truncate(CACHED);
    }
    raster
}

/// The land grown, and under [`Fairness::Measured`] grown again from
/// other seeds while its starts' walks are more unequal than
/// [`MEASURED_LIMIT`], keeping the fairer. Mirrored land is fair by construction.
fn grow_fair(n: usize, what: Grown) -> Raster {
    // How unequal a Measured map's walks are, measured unless its
    // settling already did.
    let grown = |what: Grown| {
        let (r, spread) = grow_uncached(n, what);
        let spread = spread.unwrap_or_else(|| true_unfairness(&r, &standable(&r)));
        (r, spread)
    };
    if what.fairness != Fairness::Measured {
        return grow_uncached(n, what).0;
    }
    let (mut best, mut spread) = grown(what);
    for k in 1..MEASURED_TRIES {
        if spread <= MEASURED_LIMIT {
            break;
        }
        let seed = what.seed ^ k.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let (again, s) = grown(Grown { seed, ..what });
        if s < spread {
            (best, spread) = (again, s);
        }
    }
    best
}

/// How unequal Measured starts' walks may be (thousandths, as
/// [`starts::unfairness`]: the worst over every way the lobby hands starts
/// out) before the land is grown again from another seed.
pub(crate) const MEASURED_LIMIT: u32 = 100;
/// How many seeds' land [`grow_fair`] grows at most (one in about sixty
/// needs a second).
const MEASURED_TRIES: u64 = 3;

/// `t` tiles on a 512-tile map, scaled to one `n` across (whole tiles).
fn scaled(n: usize, t: i32) -> i32 {
    (i64::from(t) * n as i64 / 512) as i32
}

/// How many places with room a site weighs before it picks the one its
/// kind likes best.
const SITE_CHOICES: usize = 12;

/// How far round each start the land is kept a flat open clearing, in
/// whole tiles on an `n`-tile map.
fn clear_radius(n: usize) -> i32 {
    scaled(n, 22)
}

/// How far a start's open ground reaches, in whole tiles on an `n`-tile map.
fn open_reach(n: usize) -> i32 {
    scaled(n, 40)
}

/// The least of [`open_reach`], in hundredths, that a start's ragged open
/// ground reaches.
const OPEN_LEAST: i32 = 66;

/// Each tile's distance to the nearest of `starts`, whole tiles.
fn near_starts(n: usize, starts: &[Pos]) -> Grid {
    Grid::from_fn(n, |x, y| {
        starts
            .iter()
            .map(|&(sx, sy)| {
                let (dx, dy) = (i64::from(x as i32 - sx), i64::from(y as i32 - sy));
                dx * dx + dy * dy
            })
            .min()
            // One root for the nearest: the root keeps the order.
            .map_or(i32::MAX, |d2| gc_fixed::isqrt_u64((d2 as u64) << 32) as i32)
    })
}

fn grow_uncached(n: usize, what: Grown) -> (Raster, Option<u32>) {
    let mut seeds = Seeds::new(what.seed);
    let dials = (what.preset.dials(what.wildness)).varied(&mut seeds, what.preset);
    let mirrored = what.fairness == Fairness::Mirrored;
    let slots = what.slots(n);
    let near_slot = near_starts(n, &slots);
    let calm = near_slot.map(|d| smoothstep(scaled(n, 95) * ONE, scaled(n, 55) * ONE, d));
    let (raw, parts) = shape::raw_land(n, &mut seeds, &dials, &calm);
    // (A fen's broad land sinks toward the water.)
    let raw = raw.map(|v| v - dials.sink);
    let benched = shape::terrace(&raw, &mut seeds, &dials);
    let mut h = shape::massifs(&benched, &parts, &mut seeds, &dials).map(soft_top);
    let droplets = 70_000 * n * n / (512 * 512);
    erode::erode(&mut h, seeds.next(), droplets);
    erode::thermal(&mut h, ONE * 18 / 10, 4);
    // Hollow Lung's bowl, once the land has weathered: no rain falls in it,
    // so it holds no lake.
    let dry = what.preset.bowl(&mut h, seeds.next());
    let (starts, near_start, shape) = if mirrored {
        for &s in &slots {
            let shape = clearing_shape(&mut seeds);
            flatten_clearing(&mut h, s, shape);
        }
        (slots, near_slot, [0; 3])
    } else {
        // Every start gets the same clearing, so building room is equal
        // by construction.
        let starts = starts::place(&h, &slots);
        let shape = clearing_shape(&mut seeds);
        for &s in &starts {
            flatten_clearing(&mut h, s, shape);
        }
        let near = near_starts(n, &starts);
        (starts, near, shape)
    };
    // A Conquest map's Heart stands in a clearing of its own, kept open
    // as a start's is.
    let mut near_start = near_start;
    if what.heart {
        let centre = heart_tile(n);
        flatten_clearing(&mut h, centre, clearing_shape(&mut seeds));
        let near_centre = near_starts(n, &[centre]);
        for (d, &c) in near_start.v.iter_mut().zip(&near_centre.v) {
            *d = (*d).min(c);
        }
    }
    let open_r = open_reach(n);
    // The open ground round each start, with a ragged edge: its reach
    // wanders from two thirds to nearly one and a half of `open_r`.
    let ragged = fbm(n, seeds.next(), scaled(n, 24).max(8) * ONE, 3);
    let mut keep: Vec<bool> = (near_start.v.iter().zip(&ragged.v))
        .map(|(&d, &r)| {
            d <= mul(
                open_r * ONE,
                ONE * OPEN_LEAST / 100 + mul(ONE * 75 / 100, r),
            )
        })
        .collect();

    let wet = |h: &mut Grid, seeds: &mut Seeds, keep: &[bool]| {
        let wet = water::water(h, seeds, &dials, keep, dry.as_deref(), mirrored);
        for v in &mut h.v {
            *v = soft_top(*v).max(0);
        }
        wet
    };
    let (d, flow, body, mut bodies) = if mirrored {
        // The south half from the north: blend along a wandering seam, so
        // the water finds the same land on both sides.
        let seam = Seam::new(n, &mut seeds);
        seam.blend(&mut h);
        seam.select(&mut keep);
        let wet = wet(&mut h, &mut seeds, &keep);
        // The biomes read only fields that are their own turned copies, so
        // the woods and lands match across the halves without a seam.
        let sym = |mut g: Grid| {
            seam.blend(&mut g);
            g
        };
        let mut d = biome::dress(&h, &wet, &mut seeds, &dials, &keep, &sym);
        seam.select(&mut d.cover);
        seam.select(&mut d.thicket);
        // Knots that meet across the seam can join into one too long.
        biome::drop_long_thicket(&mut d.thicket, n);
        seam.select(&mut d.land);
        seam.select(&mut d.habitat);
        (d, wet.flow, wet.body, wet.bodies)
    } else {
        let wet = wet(&mut h, &mut seeds, &keep);
        let d = biome::dress(&h, &wet, &mut seeds, &dials, &keep, &|g| g);
        (d, wet.flow, wet.body, wet.bodies)
    };
    // The heights were eased under the top: the water with them, so it
    // stands over the same ground.
    bodies.map(soft_top);
    let mut raster = Raster {
        height: h,
        cover: d.cover,
        thicket: d.thicket,
        land: d.land,
        habitat: d.habitat,
        flow,
        level: Vec::new(),
        body,
        bodies,
        keep,
        starts,
        mirrored,
    };
    raster.settle_water();
    let step = standable(&raster);
    let mut step = open_and_settle(&mut raster, step, &mut seeds);
    let spread = (!mirrored)
        .then(|| refine_starts(&mut raster, &mut step, shape, &mut seeds))
        .flatten();
    // The same room round every start in play.
    let in_play = starts_in_play(n, what.heart, raster.starts.len());
    room::even(&mut raster, &step, in_play, seeds.next());
    (raster, spread)
}

/// Cut the ways through the land and settle its water on them, and again
/// while the settling (a reach that drops takes its fords' ground with it)
/// has cut anything off. `step` is the ground ([`standable`]) before; the
/// ground after is returned.
fn open_and_settle(r: &mut Raster, mut step: Vec<u8>, seeds: &mut Seeds) -> Vec<u8> {
    for _ in 0..3 {
        ways::open_ways(r, step, seeds);
        r.settle_water();
        step = standable(r);
        if ways::all_joined(r, &step) {
            break;
        }
    }
    step
}

/// Measured fairness's second look: on the finished land, move the starts
/// a few tiles where the walks come out more equal, clear and flatten the
/// same clearing at each that moved, and cut the ways again. `step` is the
/// ground ([`standable`]), kept up with the land.
fn refine_starts(
    r: &mut Raster,
    step: &mut Vec<u8>,
    shape: [u16; 3],
    seeds: &mut Seeds,
) -> Option<u32> {
    let mut now = None;
    for round in 0..SETTLE_ROUNDS {
        if now.is_some_and(|u| u <= SETTLED) {
            break;
        }
        let (mut trial, mut s) = (r.clone(), seeds.clone());
        let reach = scaled(r.height.n, if round == 0 { 24 } else { 8 });
        let (before, moved) = move_starts(&mut trial, step, shape, &mut s, reach);
        let was = *now.get_or_insert(before);
        let Some(ground) = moved else { break };
        let after = true_unfairness(&trial, &ground);
        if after >= was {
            break;
        }
        (*r, *step, *seeds, now) = (trial, ground, s, Some(after));
    }
    now
}

/// Measured's settling stops once the starts' walks are this unequal or
/// less (thousandths, as [`starts::unfairness`]), or after this many
/// rounds of moving them.
const SETTLED: u32 = 50;
const SETTLE_ROUNDS: usize = 2;

/// How unequal the walks between the starts are on the land as it
/// stands (`step` from [`standable`]), in thousandths.
fn true_unfairness(r: &Raster, step: &[u8]) -> u32 {
    let n = r.height.n;
    let mut walk: starts::Walks = Default::default();
    let from: Vec<usize> = r.starts.iter().map(|&s| tile_index(n, s)).collect();
    for (j, d) in ways::walks(step, n, &from, &[]).iter().enumerate() {
        for (row, &k) in walk.iter_mut().zip(&r.starts) {
            row[j] = walk_to(d, n, k).map_or(u32::MAX, |(d, _)| d);
        }
    }
    starts::unfairness(&walk, r.starts.len())
}

/// One round of [`refine_starts`]: move the starts up to `reach` tiles by
/// their true walks, clear and flatten their clearings and cut the ways
/// again. How unequal the walks were before (as [`starts::unfairness`]),
/// and the ground after, if any start moved.
fn move_starts(
    r: &mut Raster,
    step: &[u8],
    shape: [u16; 3],
    seeds: &mut Seeds,
    reach: i32,
) -> (u32, Option<Vec<u8>>) {
    let n = r.height.n as i32;
    let half = clear_radius(n as usize) / 2;
    // A clearing goes where its middle is standable and none of it is
    // under water.
    let fits = |p: Pos| {
        let at = |x: i32, y: i32| (y * n + x) as usize;
        (half..n - half).contains(&p.0)
            && (half..n - half).contains(&p.1)
            && step[at(p.0, p.1)] != 0
            && (-half..=half).all(|dy| {
                (-half..=half).all(|dx| {
                    let i = at(p.0 + dx, p.1 + dy);
                    r.height.v[i] > r.level.get(i).copied().unwrap_or(WATER_LINE) + ONE / 4
                })
            })
    };
    let (moved, before) = starts::settle(step, n as usize, &r.starts, reach, &fits);
    if moved == r.starts {
        return (before, None);
    }
    // The least open ground a start's ragged edge gives.
    let open = open_reach(n as usize) * OPEN_LEAST / 100;
    for (k, &at) in moved.iter().enumerate() {
        if at == r.starts[k] {
            continue;
        }
        flatten_clearing(&mut r.height, at, shape);
        for y in (at.1 - open).max(0)..(at.1 + open + 1).min(n) {
            for x in (at.0 - open).max(0)..(at.0 + open + 1).min(n) {
                let i = (y * n + x) as usize;
                let d2 = dist2((x, y), at);
                if d2 > open * open {
                    continue;
                }
                // (Kept for the start: no highland shore's level on it.)
                r.keep[i] = true;
                if r.height.v[i] <= WATER_LINE {
                    continue;
                }
                r.cover[i] = gc_sim::Cover::Open as u8;
                r.thicket[i] = false;
                // (The country it lies in, less its woods and bog.)
                let open = Habitat::from_u8(r.habitat[i]).cleared();
                r.habitat[i] = open as u8;
                r.land[i] = open.land() as u8;
            }
        }
    }
    r.starts = moved;
    let step = standable(r);
    (before, Some(open_and_settle(r, step, seeds)))
}

/// What it costs to step onto each tile ([`crate::Ground::cost`], ten on
/// open ground) where a regiment's centre can stand
/// ([`crate::Map::standable`]) on the land as it stands, and 0 where it
/// can't.
fn standable(r: &Raster) -> Vec<u8> {
    let n = r.height.n;
    let side = n * crate::SAMPLES_PER_TILE as usize + 1;
    let samples = r
        .sample_heights(side)
        .iter()
        .map(|&h| crate::map::sample_of_sim(i64::from(h)))
        .collect();
    let water =
        crate::map::sample_of_sim(i64::from(WATER) * i64::from(gc_sim::terrain::HEIGHT_UNITS) / 16);
    let mut map = crate::Map::from_samples(n as u32, samples, water);
    map.thicket.clone_from(&r.thicket);
    map.levels = r.sim_levels();
    let ground = map.tile_ground(&map.nav_costs());
    map.standable(&ground)
        .iter()
        .zip(&ground)
        .map(|(&ok, g)| if ok { g.cost() as u8 } else { 0 })
        .collect()
}

/// Heights eased under [`TOP`]: the same below the snow line and ever
/// flatter above it, so the highest crests stay peaks instead of being cut
/// off into flat tops.
fn soft_top(h: i32) -> i32 {
    const SNOW: i32 = 9 * ONE + ONE / 2;
    const ROOM: i32 = TOP - SNOW;
    if h <= SNOW {
        return h;
    }
    let over = i64::from(h - SNOW);
    SNOW + (over * i64::from(ROOM) / (over + i64::from(ROOM))) as i32
}

/// The wobble of a clearing's edge: three phases.
fn clearing_shape(seeds: &mut Seeds) -> [u16; 3] {
    [
        seeds.next() as u16,
        seeds.next() as u16,
        seeds.next() as u16,
    ]
}

/// Flatten an irregular clearing (its edge's wobble `k`) round a start, to
/// the ground's middle height there (and well clear of the water), fading
/// out over the clearing's edge.
fn flatten_clearing(h: &mut Grid, at: Pos, k: [u16; 3]) {
    let n = h.n;
    let r = clear_radius(n);
    let fade = scaled(n, 16).max(6);
    let near: Vec<i32> = (-6..=6)
        .flat_map(|dy| (-6..=6).map(move |dx| (dx, dy)))
        .map(|(dx, dy)| h.get(i64::from(at.0 + dx), i64::from(at.1 + dy)))
        .collect();
    let level = field::percentile(near, 500).max(WATER_LINE + ONE * 8 / 10);
    let reach = (r * 13 / 10 + fade + 1).max(1);
    for y in (at.1 - reach).max(0)..(at.1 + reach + 1).min(n as i32) {
        for x in (at.0 - reach).max(0)..(at.0 + reach + 1).min(n as i32) {
            let (dx, dy) = (x - at.0, y - at.1);
            let d = hypot(dx * ONE, dy * ONE);
            let angle = Angle::of_vec(FxVec2::new(Fx::from_int(dx), Fx::from_int(dy))).0;
            let wave = |m: u16, phase: u16, amp: i32| {
                mul(
                    amp,
                    Angle(angle.wrapping_mul(m).wrapping_add(phase)).sin().raw(),
                )
            };
            let wobble = ONE
                + wave(3, k[0], ONE * 18 / 100)
                + wave(5, k[1], ONE * 12 / 100)
                + wave(2, k[2], ONE * 8 / 100);
            let rad = r * wobble;
            let w = smoothstep(rad + fade * ONE, rad, d);
            let i = y as usize * n + x as usize;
            h.v[i] += mul(level - h.v[i], w);
        }
    }
}

/// The seam the south half is copied along: for each tile, how much of it
/// is its own (north) land and how much its turned copy's, from 0 to
/// [`ONE`], with a tile's and its turned copy's shares adding to one.
struct Seam {
    n: usize,
    weight: Vec<i32>,
}

impl Seam {
    fn new(n: usize, seeds: &mut Seeds) -> Seam {
        // A wandering line near the middle: the middle row bent by noise.
        let wander = fbm(n, seeds.next(), (n as i32) * ONE / 5, 4);
        let band = 30 * ONE;
        let amp = 36 * ONE;
        let mut weight = vec![ONE / 2; n * n];
        for i in 0..n * n {
            let j = n * n - 1 - i;
            if i >= j {
                continue;
            }
            let y = (i / n) as i32;
            // (n/2 - 0.5 - y) in fixed point, moved by the noise's
            // difference from its turned copy's.
            let t = (n as i32) * ONE / 2 - ONE / 2 - y * ONE + mul(amp, wander.v[i] - wander.v[j]);
            let w = smoothstep(-band, band, t);
            weight[i] = w;
            weight[j] = ONE - w;
        }
        Seam { n, weight }
    }

    /// Each tile and its turned copy (j = last - i) as the same blend of
    /// the two.
    fn blend(&self, h: &mut Grid) {
        let last = self.n * self.n - 1;
        for i in 0..=last / 2 {
            let j = last - i;
            let v = field::lerp(h.v[j], h.v[i], self.weight[i]);
            h.v[i] = v;
            h.v[j] = v;
        }
    }

    /// Each tile and its turned copy as whichever of the two has the
    /// bigger share.
    fn select<T: Copy>(&self, v: &mut [T]) {
        let last = self.n * self.n - 1;
        for i in 0..=last / 2 {
            let j = last - i;
            if self.weight[i] >= ONE / 2 {
                v[j] = v[i];
            } else {
                v[i] = v[j];
            }
        }
    }
}

/// The Field Battle map a seed grows, `tiles` on a side, as wild as
/// `wildness`: the land itself is grown by the loader from the seed; this
/// holds the starts and the sites out in the land (Grubfolk villages,
/// outposts, lairs and standing stones), each on open ground with room
/// round it.
///
/// Under [`Fairness::Measured`] nothing is turned for the south: each site
/// in the north gets a partner of its own in the south, as near the turned
/// spot as the land has room.
///
/// `players` is how many play: three or five on Measured land stand
/// round a ring (see [`Grown::ring`]); anything else gets the six slots.
pub fn describe(
    tiles: i32,
    seed: u64,
    wildness: Wildness,
    fairness: Fairness,
    players: usize,
) -> MapDef {
    let what = Grown {
        seed,
        wildness,
        fairness,
        heart: false,
        ring: ring_for(players, fairness),
        preset: Preset::Standard,
    };
    lay(tiles, what).expect("a Field Battle map always has room for its starts")
}

/// The Conquest map a seed grows on Living Land (docs/41, step 1), `tiles`
/// on a side (one of [`crate::conquest::WILDS_TILES`]), as wild as
/// `wildness`: the Classic Conquest layout
/// ([`crate::conquest::describe_wilds`]) on grown land. Four starts (the
/// corners) under [`crate::def::BIG_MAP_TILES`] and six from it, players
/// round the north starts west to east and their turned copies the rest;
/// each north start's share is placed on the land at the same walk from
/// it as every other start's (see [`shares`]), the Heart stands in a
/// clearing in the middle, and each lair guards a rich field. A seed whose
/// land has no room for a share (or no counter-route) grows another seed's
/// land instead, and after [`CONQUEST_TRIES`] the Classic map of the seed
/// is made; `None` only for a size the Conquest maps don't come in.
pub fn describe_conquest(tiles: i32, seed: u64, wildness: Wildness) -> Option<MapDef> {
    describe_conquest_preset(tiles, seed, wildness, Preset::Standard)
}

/// [`describe_conquest`] for a launch map's `preset` (docs/47, stage 7):
/// Hollow Lung and Marrowfen make their own land whatever `wildness` is.
pub fn describe_conquest_preset(
    tiles: i32,
    seed: u64,
    wildness: Wildness,
    preset: Preset,
) -> Option<MapDef> {
    if !crate::conquest::WILDS_TILES.contains(&tiles) {
        return None;
    }
    (0..CONQUEST_TRIES)
        .find_map(|k| lay(tiles, conquest_land(seed, k, wildness, preset)))
        // (Land that never has room: the Classic map of the same seed; a
        // launch map's caller can tell by [`fell_back`].)
        .or_else(|| crate::conquest::describe_wilds(tiles, seed, wildness))
}

/// Whether `def`, made for a launch map's `preset` by
/// [`describe_conquest_preset`], is the Classic map it falls back on when
/// no grown land has room (the caller may say so: the player asked for
/// Hollow Lung and did not get it).
pub fn fell_back(def: &MapDef, preset: Preset) -> bool {
    preset != Preset::Standard && def.grown.is_none()
}

/// What try `k` of seed `seed` grows (next seeds far apart, so a lobby
/// seed and the next don't fall back on the same land).
fn conquest_land(seed: u64, k: u64, wildness: Wildness, preset: Preset) -> Grown {
    Grown {
        seed: seed ^ k.wrapping_mul(0x9E37_79B9_7F4A_7C15),
        wildness,
        fairness: Fairness::Mirrored,
        heart: true,
        ring: 0,
        preset,
    }
}

/// How many seeds [`describe_conquest_preset`] had to pass over before
/// the land in `def` (made from `seed`), `None` if `def` is not grown land
/// of the seed (the Classic map it falls back on).
pub fn conquest_rerolls(def: &MapDef, seed: u64) -> Option<u64> {
    let grown = def.grown?;
    (0..CONQUEST_TRIES)
        .find(|&k| conquest_land(seed, k, grown.wildness, grown.preset).seed == grown.seed)
}

/// The side of the Medium Conquest map the lobby offers: from here up
/// the grown land has Towns and a Bazaar (Small, 320, has Villages only).
const MEDIUM_TILES: i32 = 448;

/// How many seeds in a row [`describe_conquest`] tries.
const CONQUEST_TRIES: u64 = 16;

/// The tile a Conquest map's Heart stands on.
fn heart_tile(n: usize) -> Pos {
    (n as i32 / 2, n as i32 / 2)
}

/// A grown map's description (see [`describe`]); for Conquest (a map
/// with a Heart) the shares and the Heart too, or `None` if the land has
/// no room for a share or a start has no counter-route.
fn lay(tiles: i32, what: Grown) -> Option<MapDef> {
    let seed = what.seed;
    let n = tiles as usize;
    let measured = what.fairness == Fairness::Measured;
    let conquest = what.heart;
    // Four starts (the corners) on a small Conquest map, else six.
    let six = starts_in_play(n, conquest, START_PLATEAUS) == START_PLATEAUS;
    let starts: Vec<Pos> = if measured {
        grow(tiles as u32, what).starts.clone()
    } else {
        plateaus(tiles as u32)[..if six { 6 } else { 4 }].to_vec()
    };
    let mut def = MapDef {
        name: if conquest {
            format!("Conquest Land {seed}")
        } else {
            format!("Land {seed}")
        },
        size: SizeClass::Field(tiles),
        symmetry: if measured {
            Symmetry::None
        } else {
            Symmetry::Rot2
        },
        players: starts.len() as u8,
        base: BASE,
        water: WATER,
        noise: None,
        grown: Some(what),
        terrain: Vec::new(),
        cover: Vec::new(),
        land: Vec::new(),
        objects: start_objects(&starts),
        set_pieces: Vec::new(),
        rivers: Vec::new(),
        lakes: Vec::new(),
        siege: None,
    };
    // Where a site can stand: open, walkable ground with a regiment's room
    // round it, from the land as the loader builds it (before the trails
    // are worn between the sites).
    let map = crate::Map::from_def_untrodden(&def);
    let ground = map.tile_ground(&map.nav_costs());
    let standable = map.standable(&ground);
    let room = |at: Pos, r: i32| {
        (-r..=r).all(|dy| {
            (-r..=r).all(|dx| {
                let (x, y) = (at.0 + dx, at.1 + dy);
                (0..tiles).contains(&x)
                    && (0..tiles).contains(&y)
                    && standable[(y * tiles + x) as usize]
                    && !map.is_thicket((y * tiles + x) as usize)
            })
        })
    };
    // Where a Conquest map's piece has room: standable, no thicket, no ford
    // under or beside it.
    let fits = |p: Pos| {
        room(p, 1)
            && (-1..=1).all(|dy| {
                (-1..=1).all(|dx| {
                    ground[((p.1 + dy) * tiles + p.0 + dx) as usize] != crate::Ground::Ford
                })
            })
    };
    // A Conquest map's north starts, west to east: the corners, and the
    // middle between them with six (none on a Field Battle map, whose
    // starts may be a ring's).
    let north = match (conquest, six) {
        (false, _) => Vec::new(),
        (true, true) => vec![starts[0], starts[4], starts[1]],
        (true, false) => vec![starts[0], starts[1]],
    };
    // A Conquest map's shares and Heart, in place of the starts.
    if conquest {
        let (cost, walks) = walks_from(&map, &north);
        if !counter_routes(n, &cost, &starts, &north, &walks) {
            return None;
        }
        def.objects = shares(n, &north, &walks, &fits, what.preset)?;
        def.objects.push(Object {
            kind: Kind::Heart,
            at: heart_tile(n),
            owner: None,
            label: String::new(),
            once: true,
        });
        // Hollow Lung's rim Shrines (two in the north, the south's their
        // turned copies).
        if what.preset.rim_shrines() {
            // (Clear of the shares' things as they are of each other.)
            let spaced = |p: Pos| {
                fits(p)
                    && def
                        .objects
                        .iter()
                        .all(|o| (o.at.0 - p.0).abs().max((o.at.1 - p.1).abs()) >= APART)
            };
            for at in preset::rim_shrines(n, &spaced)? {
                def.objects.push(Object {
                    kind: Kind::Shrine,
                    at,
                    owner: None,
                    label: "The rim stones".into(),
                    once: false,
                });
                def.cover.push(CoverOp {
                    shape: Shape::Disc { at, r: 3 },
                    kind: CoverKind::Open,
                });
            }
        }
    }
    def.set_pieces = set_pieces(&map, &ground, &standable, &starts, measured);
    let mut rng = gc_fixed::Pcg32::new(seed, 0x0073_6974);
    // The nearest spot to the turned copy of `at` that passes `fits`,
    // within `r` tiles of it.
    let partner = |at: Pos, r: i32, fits: &dyn Fn(Pos) -> bool| {
        nearest((tiles - 1 - at.0, tiles - 1 - at.1), r, fits)
    };
    let partner_reach = (tiles / 12).max(8);
    // (Under Measured both halves' pieces are listed.)
    let enough = if measured { 4 } else { 2 };
    // Too few places to fight over: raise a knoll or two on open ground
    // where the land has none.
    for label in ["The knoll", "The far knoll"] {
        if def.set_pieces.len() >= enough {
            break;
        }
        let far = |p: Pos, d: &MapDef| {
            d.set_pieces
                .iter()
                .all(|s| dist2(s.at, p) > (tiles / 5) * (tiles / 5))
                && starts
                    .iter()
                    .all(|&s| dist2(s, p) > (open_reach(n) + 12).pow(2))
                && d.objects.iter().all(|o| {
                    // (A Conquest map's Heart keeps its clearing flat.)
                    let keep = if o.kind == Kind::Heart {
                        open_reach(n) + 12
                    } else {
                        16
                    };
                    dist2(o.at, p) > keep * keep
                })
        };
        let spot = (0..64).find_map(|_| {
            let at = (
                16 + rng.below((tiles - 32) as u32) as i32,
                16 + rng.below((tiles / 2 - 28) as u32) as i32,
            );
            (far(at, &def) && room(at, 8)).then_some(at)
        });
        let Some(at) = spot else { break };
        let mut knolls = vec![at];
        if measured {
            let inside = |q: Pos| (8..tiles - 8).contains(&q.0) && (8..tiles - 8).contains(&q.1);
            let Some(other) = partner(at, partner_reach, &|q| {
                inside(q) && far(q, &def) && room(q, 8)
            }) else {
                break;
            };
            knolls.push(other);
        }
        for at in knolls {
            let here = i32::from(map.heights[(at.1 * tiles + at.0) as usize]) / 16;
            def.terrain.push(TerrainOp {
                shape: Shape::Disc { at, r: 4 },
                mode: Mode::Raise,
                height: here + 48,
                edge: 12,
                to: None,
            });
            def.set_pieces.push(SetPiece {
                kind: SetPieceKind::High,
                at,
                label: label.into(),
            });
        }
    }
    let reach = scaled(n, 12).max(6);
    let open = open_reach(n);
    let mut taken: Vec<(Pos, i32)> = starts.iter().map(|&s| (s, open + reach)).collect();
    // (A Conquest map's shares and Heart too.)
    if conquest {
        taken.extend(def.objects.iter().map(|o| match o.kind {
            Kind::Heart => (o.at, open),
            _ => (o.at, 4),
        }));
    }
    let per_area = |rng: &mut gc_fixed::Pcg32, lo: i32, hi: i32| {
        let k = lo + rng.below((hi - lo + 1) as u32) as i32;
        (k * tiles * tiles + 256 * 256) / (512 * 512)
    };
    let lairs = per_area(&mut rng, 1, 2);
    // Medium Conquest maps and up (docs/47 stage 2) have Towns too, one
    // turned pair for each four starts (at least one), and a Bazaar. They
    // come last so the other sites stand where they always stood.
    let towns = if conquest && tiles >= MEDIUM_TILES {
        (starts.len() as i32 / 4).max(1)
    } else {
        0
    };
    let sites = [
        (Kind::Village, "Grubfolk village", per_area(&mut rng, 1, 2)),
        (
            Kind::CreepCamp,
            "The company camp",
            per_area(&mut rng, 0, 1),
        ),
        (Kind::CreepCamp, "The old fort", per_area(&mut rng, 1, 1)),
        (Kind::CreepCamp, "The lair", lairs),
        // (Hollow Lung's Shrines stand on its rim.)
        (
            Kind::Shrine,
            "The standing stones",
            i32::from(what.preset.wild_stones()),
        ),
        (Kind::Town, "Grubfolk town", towns),
    ];
    // How much a site of each kind likes a spot: villages water (a lake
    // shore, where rivers meet), the old fort the ground standing over its
    // surroundings, lairs deep woods far from any start, the standing
    // stones the highest ground. The company camp takes the first place
    // with room.
    let height = |p: Pos| i32::from(map.heights[(p.1 * tiles + p.0) as usize]);
    let count = |p: Pos, r: i32, f: &dyn Fn(usize) -> bool| {
        (-r..=r)
            .flat_map(|dy| (-r..=r).map(move |dx| (p.0 + dx, p.1 + dy)))
            .filter(|&q| (0..tiles).contains(&q.0) && (0..tiles).contains(&q.1))
            .filter(|&q| dist2(q, p) <= r * r && f((q.1 * tiles + q.0) as usize))
            .count() as i32
    };
    let reason = |label: &str, p: Pos| match label {
        "Grubfolk village" => count(p, 10, &|i| map.heights[i] < map.level_of(i)),
        "The old fort" => {
            let ring: i32 = [
                (10, 0),
                (-10, 0),
                (0, 10),
                (0, -10),
                (7, 7),
                (-7, 7),
                (7, -7),
                (-7, -7),
            ]
            .iter()
            .map(|&(dx, dy)| {
                height((
                    (p.0 + dx).clamp(0, tiles - 1),
                    (p.1 + dy).clamp(0, tiles - 1),
                ))
            })
            .sum();
            height(p) - ring / 8
        }
        "The lair" => {
            let woods = count(p, 10, &|i| {
                map.cover.get(i) == Some(&(gc_sim::Cover::Wood as u8))
            });
            let far = starts.iter().map(|&s| dist2(s, p)).min().unwrap_or(0);
            woods + gc_fixed::isqrt_u64(far as u64) as i32 / 2
        }
        "The standing stones" => height(p),
        // A town stands where the starts are as near equally far as the
        // land allows.
        "Grubfolk town" => {
            let d = starts.iter().map(|&s| dist2(s, p));
            let (lo, hi) = (d.clone().min().unwrap_or(0), d.max().unwrap_or(0));
            -(gc_fixed::isqrt_u64(hi as u64) as i32 - gc_fixed::isqrt_u64(lo as u64) as i32)
        }
        _ => 0,
    };
    'kinds: for (kind, label, count) in sites {
        for _ in 0..count {
            let ok = |at: Pos, taken: &[(Pos, i32)]| {
                let copy = (tiles - 1 - at.0, tiles - 1 - at.1);
                dist2(at, copy) >= 4 * reach * reach
                    && taken.iter().all(|&(p, r)| {
                        let d = (r + reach) * (r + reach);
                        dist2(p, at) >= d && (measured || dist2(p, copy) >= d)
                    })
                    && room(at, 3)
                    // (A launch map's sites stand clear of fords too.)
                    && (what.preset == Preset::Standard || fits(at))
                    // (A Conquest lair's rich field has room too.)
                    && (!(conquest && label == "The lair")
                        || [(-3, 3), (3, 3)].iter().all(|&(dx, dy)| fits((at.0 + dx, at.1 + dy))))
            };
            // Sites go where the land gives a reason (docs/27, Settlers):
            // of the places with room, the one its kind likes best.
            let mut choices: Vec<(i32, Pos)> = Vec::new();
            for _ in 0..96 {
                let at = (
                    8 + rng.below((tiles - 16) as u32) as i32,
                    8 + rng.below((tiles / 2 - 12) as u32) as i32,
                );
                if ok(at, &taken) {
                    choices.push((reason(label, at), at));
                    if choices.len() == SITE_CHOICES {
                        break;
                    }
                }
            }
            // Best first (of equals, the first found); under Measured the
            // best that has a partner in the south.
            choices.sort_by_key(|&(score, _)| std::cmp::Reverse(score));
            let inside = |q: Pos| (8..tiles - 8).contains(&q.0) && (8..tiles - 8).contains(&q.1);
            let spots = choices.iter().find_map(|&(_, at)| {
                if !measured {
                    return Some(vec![at]);
                }
                let mut with = taken.clone();
                with.push((at, reach));
                partner(at, partner_reach, &|q| inside(q) && ok(q, &with)).map(|o| vec![at, o])
            });
            // (No room for one is no room for the rest.)
            // (A launch map must have every site: another seed's land.)
            let Some(spots) = spots else {
                if what.preset != Preset::Standard {
                    return None;
                }
                break 'kinds;
            };
            for at in spots {
                taken.push((at, reach));
                def.objects.push(Object {
                    kind,
                    at,
                    owner: None,
                    label: label.into(),
                    once: false,
                });
                def.cover.push(CoverOp {
                    shape: Shape::Disc { at, r: reach / 2 },
                    kind: CoverKind::Open,
                });
                // On a Conquest map a lair guards a rich field (on the
                // room the site keeps round it).
                if conquest && label == "The lair" {
                    for (kind, dx) in [(Kind::GrubSeep, -3), (Kind::MarrowVein, 3)] {
                        def.objects.push(Object {
                            kind,
                            at: (at.0 + dx, at.1 + 3),
                            owner: None,
                            label: String::new(),
                            once: false,
                        });
                    }
                }
            }
        }
    }
    // The Bazaar: one, nearest the middle with room and clear of the
    // starts as the sites are (and a little clear of the Heart).
    if towns > 0 {
        let middle = heart_tile(n);
        let clear = |q: Pos| {
            room(q, 3)
                && taken.iter().all(|&(p, r)| {
                    let r = if p == middle { 12 } else { r };
                    dist2(p, q) >= (r + reach) * (r + reach)
                })
        };
        let spot = nearest(middle, tiles / 5, &clear);
        if spot.is_none() && what.preset != Preset::Standard {
            return None;
        }
        if let Some(at) = spot {
            def.objects.push(Object {
                kind: Kind::Bazaar,
                at,
                owner: None,
                label: "The Bazaar".into(),
                once: true,
            });
            def.cover.push(CoverOp {
                shape: Shape::Disc { at, r: reach / 2 },
                kind: CoverKind::Open,
            });
        }
    }
    // The sites' open ground and the knolls change the land a little: the
    // shares must still be fair on the land as it ships.
    if conquest && !still_fair(&def, &starts, &north, what.preset) {
        return None;
    }
    Some(def)
}

/// The cost of stepping onto each tile of `map` (as [`ways::walk`] takes
/// it, 0 where a regiment can't stand) and the walks from each of `from`.
fn walks_from(map: &crate::Map, from: &[Pos]) -> (Vec<u8>, Vec<Vec<u32>>) {
    let n = map.tiles as usize;
    let ground = map.tile_ground(&map.nav_costs());
    let cost: Vec<u8> = (map.standable(&ground).iter().zip(&ground))
        .map(|(&ok, g)| if ok { g.cost() as u8 } else { 0 })
        .collect();
    let from: Vec<usize> = from.iter().map(|&s| tile_index(n, s)).collect();
    let walks = ways::walks(&cost, n, &from, &[]);
    (cost, walks)
}

/// Whether a Conquest map's shares are still fair on the land its
/// description makes (sites and knolls included): every start's walk to
/// each piece of its share within two of [`shares`]' slacks of every
/// other's, and every start still with a counter-route.
fn still_fair(def: &MapDef, starts: &[Pos], north: &[Pos], preset: Preset) -> bool {
    let map = crate::Map::from_def_untrodden(def);
    let n = map.tiles as usize;
    // A launch map must also be playable on this land (trails don't change
    // what can be walked).
    if let Some(wide) = preset.min_formation_width()
        && !preset::playable(&map, wide)
    {
        return false;
    }
    let (cost, walks) = walks_from(&map, north);
    if !counter_routes(n, &cost, starts, north, &walks) {
        return false;
    }
    // The shares come first, piece by piece, one per north start.
    let k = north.len();
    def.objects[k..k * (1 + preset.share_len())]
        .chunks(k)
        .filter(|piece| piece[0].kind != Kind::CreepCamp)
        .all(|piece| {
            let d: Vec<u32> = (piece.iter().zip(&walks))
                .map(|(o, w)| walk_to(w, n, o.at).map_or(u32::MAX, |(d, _)| d))
                .collect();
            let (lo, hi) = (d.iter().min().unwrap_or(&0), d.iter().max().unwrap_or(&0));
            *hi != u32::MAX && hi - lo <= 2 * (hi / 100).max(2)
        })
        && rim_shrines_fair(def, n, &walks, preset)
}

/// How far apart, in percent of the longer, two starts' walks to their
/// nearest rim Shrine may be: the map checker's limit, which
/// compares every start's nearest Shrine when there are as many Shrines
/// as players.
const SHRINE_SPREAD_PERCENT: u32 = 3;

/// Whether every north start (`walks`, one per start) has about the same
/// walk to its nearest Shrine, the turned copies of the north's too.
/// The rim Shrines are placed one by one where they fit, not mirrored, so
/// one start may be nearer than another. Always so for land without rim
/// Shrines.
fn rim_shrines_fair(def: &MapDef, n: usize, walks: &[Vec<u32>], preset: Preset) -> bool {
    if !preset.rim_shrines() {
        return true;
    }
    let last = n as i32 - 1;
    let north: Vec<Pos> = (def.objects.iter())
        .filter(|o| o.kind == Kind::Shrine)
        .map(|o| o.at)
        .collect();
    // (With fewer Shrines than starts, as on the six-start map, the checker
    // compares only the starts alike under the turn, which are as near by
    // the land's symmetry.)
    if north.len() < walks.len() {
        return true;
    }
    let shrines: Vec<Pos> = (north.iter())
        .flat_map(|&p| [p, (last - p.0, last - p.1)])
        .collect();
    let nearest: Vec<u32> = walks
        .iter()
        .map(|w| {
            let near = shrines.iter().filter_map(|&p| walk_to(w, n, p));
            near.map(|(d, _)| d).min().unwrap_or(u32::MAX)
        })
        .collect();
    let (lo, hi) = (
        u64::from(nearest.iter().min().copied().unwrap_or(0)),
        u64::from(nearest.iter().max().copied().unwrap_or(0)),
    );
    // (Whole percents, as the checker has them.)
    hi != u64::from(u32::MAX) && (hi - lo) * 100 / hi.max(1) <= u64::from(SHRINE_SPREAD_PERCENT)
}

/// The tile `p` as an index, row by row, on an `n`-tile map.
fn tile_index(n: usize, p: Pos) -> usize {
    p.1 as usize * n + p.0 as usize
}

/// The walk (as [`ways::walk`] gives them) to a thing on tile `p`: to the
/// tile or one beside it, as the map checker measures it, and that tile.
fn walk_to(dist: &[u32], n: usize, p: Pos) -> Option<(u32, Pos)> {
    let tiles = n as i32;
    (-1..=1)
        .flat_map(|dy| (-1..=1).map(move |dx| (p.0 + dx, p.1 + dy)))
        .filter(|&(x, y)| (0..tiles).contains(&x) && (0..tiles).contains(&y))
        .map(|q| (dist[tile_index(n, q)], q))
        .filter(|&(d, _)| d != u32::MAX)
        .min()
}

/// Things on a Conquest map's shares stand at least this many tiles apart.
const APART: i32 = 4;

/// The shares round the north starts of a Conquest map (west to east,
/// players 0 up; the loader turns them for the south): the Classic
/// Conquest share ([`crate::conquest::SHARE`]). Grown land isn't flat, so
/// each piece stands where the walk to it from its start (`walks`, one per
/// north start) is what it would be on open ground, as near its place on
/// open ground as the land allows: every start has the same walks to the
/// same things. Where the land makes every start go round, all get the
/// same longer walk. A creep camp stands by the field it guards. `fits`
/// says where a piece has room. `None` if one has nowhere to go.
fn shares(
    n: usize,
    north: &[Pos],
    walks: &[Vec<u32>],
    fits: &dyn Fn(Pos) -> bool,
    preset: Preset,
) -> Option<Vec<Object>> {
    use crate::def::{BASE_AREA, EXPANSION_AREA};
    let tiles = n as i32;
    // The share's reach, as the Classic maps' clearing.
    let z = scaled(n, 60);
    // Things stand at least [`APART`] apart, and in the north half.
    let free = |p: Pos, out: &[Object]| {
        (8..tiles - 8).contains(&p.0)
            && (8..tiles / 2 - 8).contains(&p.1)
            && fits(p)
            && out
                .iter()
                .all(|o| (o.at.0 - p.0).abs().max((o.at.1 - p.1).abs()) >= APART)
    };
    let mut out: Vec<Object> = (north.iter().zip(0u8..))
        .map(|(&at, player)| Object {
            kind: Kind::Start,
            at,
            owner: Some(player),
            label: String::new(),
            once: false,
        })
        .collect();
    // Where each start's last piece went, and where it would have on open
    // ground.
    let mut last: Vec<(Pos, Pos)> = north.iter().map(|&s| (s, (0, 0))).collect();
    for piece in preset.share() {
        let off = if piece.owned {
            piece.at
        } else {
            (z * piece.at.0 / 100, z * piece.at.1 / 100)
        };
        let guard = piece.kind == Kind::CreepCamp;
        let (ax, ay) = (off.0.abs(), off.1.abs());
        // The walk on open ground: ten a step, fourteen a diagonal one,
        // less the step onto it.
        let open = (10 * ax.max(ay) + 4 * ax.min(ay) - 10).max(0) as u32;
        let base = ax * ax + ay * ay <= BASE_AREA * BASE_AREA;
        let reach = (ax.max(ay) / 2).max(10);
        let kept = out.len();
        // Every start's piece at the same walk: the open ground's, or a
        // little longer where the land makes every start go round.
        let spots = (0..=6).find_map(|stretch| {
            let target = open + open * stretch / 20;
            let slack = (target / 100).max(2);
            out.truncate(kept);
            let mut spots = Vec::new();
            for (k, &s) in north.iter().enumerate() {
                let spot = if guard {
                    // Beside the field it guards, as on open ground.
                    let (field, field_off) = last[k];
                    let want = (field.0 + off.0 - field_off.0, field.1 + off.1 - field_off.1);
                    nearest(want, 8, &|p| free(p, &out))
                } else {
                    // A start's own seeps and vein stay in its base area,
                    // its natural expansion out past it.
                    let area = |p: Pos| {
                        let d = dist2(p, s);
                        !piece.owned
                            || if base {
                                d <= BASE_AREA * BASE_AREA
                            } else {
                                d > BASE_AREA * BASE_AREA && d <= EXPANSION_AREA * EXPANSION_AREA
                            }
                    };
                    let want = (s.0 + off.0, s.1 + off.1);
                    (-reach..=reach)
                        .flat_map(|dy| (-reach..=reach).map(move |dx| (want.0 + dx, want.1 + dy)))
                        .filter(|&p| area(p) && free(p, &out))
                        .filter_map(|p| {
                            let (d, _) = walk_to(&walks[k], n, p)?;
                            let miss = d.abs_diff(target);
                            (miss <= slack).then_some((miss, dist2(p, want), p))
                        })
                        .min()
                        .map(|(_, _, p)| p)
                }?;
                out.push(Object {
                    kind: piece.kind,
                    at: spot,
                    owner: piece.owned.then_some(k as u8),
                    label: piece.label.into(),
                    once: false,
                });
                spots.push(spot);
            }
            Some(spots)
        })?;
        for (k, spot) in spots.into_iter().enumerate() {
            last[k] = (spot, off);
        }
    }
    Some(out)
}

/// Whether every start's way to its nearest enemy has a counter-route:
/// with the way walled off (six tiles round it, but near either start),
/// the walk round is at most twice as long. The map checker
/// (`gc_mapcheck`'s `routes`) holds a Conquest map to 2.2 times; the
/// margin covers its picking another of two equal ways. Only the north
/// starts are walked (`walks`, from each of `north`): on mirrored land
/// the south's are their turned copies.
fn counter_routes(
    n: usize,
    cost: &[u8],
    starts: &[Pos],
    north: &[Pos],
    walks: &[Vec<u32>],
) -> bool {
    const BLOCK: i32 = 6;
    let tiles = n as i32;
    let ok = |q: Pos| {
        (0..tiles).contains(&q.0) && (0..tiles).contains(&q.1) && cost[tile_index(n, q)] != 0
    };
    let mut walled = cost.to_vec();
    north.iter().zip(walks).all(|(&s, dist)| {
        let Some((rush, foe, end)) = starts
            .iter()
            .filter(|&&f| f != s)
            .filter_map(|&f| walk_to(dist, n, f).map(|(d, q)| (d, f, q)))
            .min()
        else {
            return true;
        };
        // The way back from the foe: each step to a tile the walk reached
        // that much sooner.
        let mut way = vec![end];
        let mut at = end;
        while at != s {
            let d = dist[tile_index(n, at)];
            let back = (-1..=1)
                .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
                .filter(|&d| d != (0, 0))
                .map(|(dx, dy)| ((at.0 + dx, at.1 + dy), dx != 0 && dy != 0))
                .find(|&(q, diagonal)| {
                    let step =
                        if diagonal { 14 } else { 10 } * u32::from(cost[tile_index(n, at)]) / 10;
                    ok(q)
                        && (!diagonal || (ok((q.0, at.1)) && ok((at.0, q.1))))
                        && dist[tile_index(n, q)].checked_add(step) == Some(d)
                });
            let Some((q, _)) = back else { return false };
            way.push(q);
            at = q;
        }
        let mut shut = Vec::new();
        for &t in &way {
            if dist2(t, s) <= 16 * 16 || dist2(t, foe) <= 16 * 16 {
                continue;
            }
            for y in (t.1 - BLOCK).max(0)..=(t.1 + BLOCK).min(tiles - 1) {
                for x in (t.0 - BLOCK).max(0)..=(t.0 + BLOCK).min(tiles - 1) {
                    let i = tile_index(n, (x, y));
                    if walled[i] != 0 {
                        walled[i] = 0;
                        shut.push(i);
                    }
                }
            }
        }
        // (The walk round stops once the tiles by the foe are final.)
        let by_foe: Vec<usize> = (-1..=1)
            .flat_map(|dy| (-1..=1).map(move |dx| (foe.0 + dx, foe.1 + dy)))
            .filter(|&q| ok(q))
            .map(|q| tile_index(n, q))
            .collect();
        let round = ways::walk(&walled, n, tile_index(n, s), &by_foe);
        for i in shut {
            walled[i] = cost[i];
        }
        walk_to(&round, n, foe).is_some_and(|(d, _)| d <= rush * 2)
    })
}

/// The nearest tile to `at` within `r` that passes `ok` (of equals, the
/// northmost, then westmost).
fn nearest(at: Pos, r: i32, ok: &dyn Fn(Pos) -> bool) -> Option<Pos> {
    let mut near: Vec<Pos> = (-r..=r)
        .flat_map(|dy| (-r..=r).map(move |dx| (at.0 + dx, at.1 + dy)))
        .filter(|&q| dist2(q, at) <= r * r)
        .collect();
    near.sort_by_key(|&q| (dist2(q, at), q.1, q.0));
    near.into_iter().find(|&q| ok(q))
}

/// The places a Field Battle is best fought over, in the north half (the
/// loader turns them for the south): the most commanding heights, two far
/// apart, and the ford with the most wadeable ground round it, all on
/// standable ground away from the starts. When `measured`, the south gets
/// its own: for each, the best of its kind near the turned spot (or
/// neither, if the south has none).
fn set_pieces(
    map: &crate::Map,
    ground: &[crate::Ground],
    standable: &[bool],
    starts: &[Pos],
    measured: bool,
) -> Vec<SetPiece> {
    let n = map.tiles as i32;
    let at = |p: Pos| (p.1 * n + p.0) as usize;
    let open = open_reach(n as usize);
    let clear_of_starts = |p: Pos| starts.iter().all(|&s| dist2(p, s) > open * open);
    let spots: Vec<Pos> = (16..n / 2 - 8)
        .step_by(4)
        .flat_map(|y| (16..n - 16).step_by(4).map(move |x| (x, y)))
        .filter(|&p| standable[at(p)] && clear_of_starts(p))
        .collect();
    let south: Vec<Pos> = if measured {
        (n / 2 + 8..n - 16)
            .step_by(4)
            .flat_map(|y| (16..n - 16).step_by(4).map(move |x| (x, y)))
            .filter(|&p| standable[at(p)] && clear_of_starts(p))
            .collect()
    } else {
        Vec::new()
    };
    let reach = (n / 10).max(12);
    // The south spots near the turned copy of `p`.
    let across = |p: Pos| {
        let copy = (n - 1 - p.0, n - 1 - p.1);
        south
            .iter()
            .copied()
            .filter(move |&q| dist2(q, copy) <= reach * reach)
    };
    // How far a spot stands over the ring of ground ten tiles out
    // (sixteen points round it), in simulation height units.
    let near = |v: i32| (v + ONE / 2).div_euclid(ONE);
    let rise = |p: Pos| {
        let ring: Vec<i32> = (0..16u16)
            .map(|k| {
                let v = Angle(k * 4096).to_vec();
                let (dx, dy) = (v.x.raw() * 10, v.y.raw() * 10);
                let q = (p.0 + near(dx), p.1 + near(dy));
                i32::from(map.heights[at((q.0.clamp(0, n - 1), q.1.clamp(0, n - 1)))])
            })
            .collect();
        i32::from(map.heights[at(p)]) - ring.iter().sum::<i32>() / 16
    };
    let mut highs: Vec<(i32, Pos)> = spots.iter().map(|&p| (rise(p), p)).collect();
    highs.sort_by_key(|&(r, p)| (-r, p.1, p.0));
    let enough = gc_sim::terrain::HIGH_GROUND + gc_sim::terrain::HIGH_GROUND / 4;
    let mut out: Vec<SetPiece> = Vec::new();
    let mut north_highs = 0;
    for (r, p) in highs {
        if r < enough || north_highs == 2 {
            break;
        }
        if out.iter().all(|s| dist2(s.at, p) > (n / 5) * (n / 5)) {
            let label = if north_highs == 0 {
                "The heights"
            } else {
                "The far heights"
            };
            let other = measured.then(|| {
                across(p)
                    .map(|q| (rise(q), q))
                    .filter(|&(r, _)| r >= enough)
                    .max_by_key(|&(r, q)| (r, -q.1, -q.0))
            });
            if other == Some(None) {
                continue;
            }
            north_highs += 1;
            for q in std::iter::once(p).chain(other.flatten().map(|(_, q)| q)) {
                out.push(SetPiece {
                    kind: SetPieceKind::High,
                    at: q,
                    label: label.into(),
                });
            }
        }
    }
    let fords = |p: Pos| {
        (-4..=4)
            .flat_map(|dy| (-4..=4).map(move |dx| (p.0 + dx, p.1 + dy)))
            .filter(|&q| (0..n).contains(&q.0) && (0..n).contains(&q.1))
            .filter(|&q| ground[at(q)] == crate::Ground::Ford)
            .count()
    };
    let ford = spots
        .iter()
        .copied()
        .map(|p| (fords(p), p))
        .filter(|&(k, _)| k >= 16)
        .max_by_key(|&(k, p)| (k, -p.1, -p.0));
    if let Some((_, p)) = ford {
        let other = measured.then(|| {
            across(p)
                .map(|q| (fords(q), q))
                .filter(|&(k, _)| k >= 16)
                .max_by_key(|&(k, q)| (k, -q.1, -q.0))
        });
        if other != Some(None) {
            for q in std::iter::once(p).chain(other.flatten().map(|(_, q)| q)) {
                out.push(SetPiece {
                    kind: SetPieceKind::Ford,
                    at: q,
                    label: "The ford".into(),
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn habitats_round_trip_through_bytes() {
        for h in Habitat::ALL {
            assert_eq!(Habitat::from_u8(h as u8), h);
        }
        assert_eq!(Habitat::from_u8(200), Habitat::Grassland);
    }

    /// The south half is the north turned: heights, cover and land.
    #[test]
    fn grown_land_is_its_own_turned_copy() {
        let r = grow(
            256,
            Grown {
                seed: 5,
                wildness: Wildness::Wild,
                fairness: Fairness::Mirrored,
                heart: false,
                ring: 0,
                preset: Preset::Standard,
            },
        );
        let n = 256;
        let last = n * n - 1;
        for i in 0..n * n {
            assert_eq!(r.height.v[i], r.height.v[last - i], "height {i}");
            assert_eq!(r.cover[i], r.cover[last - i], "cover {i}");
            assert_eq!(r.land[i], r.land[last - i], "land {i}");
            assert_eq!(r.habitat[i], r.habitat[last - i], "habitat {i}");
        }
    }
}

#[cfg(test)]
mod high_water {
    use super::*;

    /// High water (docs/27 stage 5) stays in its banks: no dry tile beside
    /// water lies under that water's level. Mirrored land's levels are
    /// their own turned copy, and some maps have high water at all.
    #[test]
    fn high_water_stays_in_its_banks() {
        let n = 384;
        let mut high_maps = 0;
        for (seed, wildness, fairness) in [
            (1, Wildness::Wild, Fairness::Mirrored),
            (2, Wildness::Mixed, Fairness::Measured),
            (3, Wildness::Wild, Fairness::Measured),
            (4, Wildness::Plains, Fairness::Mirrored),
            (7, Wildness::Mixed, Fairness::Mirrored),
        ] {
            let r = grow(
                n as u32,
                Grown {
                    seed,
                    wildness,
                    fairness,
                    heart: false,
                    ring: 0,
                    preset: Preset::Standard,
                },
            );
            let (h, level) = (&r.height.v, &r.level);
            let wet = |i: usize| h[i] < level[i];
            let mut high = 0;
            for y in 1..n - 1 {
                for x in 1..n - 1 {
                    let i = y * n + x;
                    if !wet(i) || level[i] <= WATER_LINE {
                        continue;
                    }
                    high += 1;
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
                        let k = ((y as i32 + dy) as usize) * n + (x as i32 + dx) as usize;
                        assert!(
                            wet(k) || h[k] >= level[i],
                            "seed {seed}: dry tile {k} under the water beside it at {i}"
                        );
                    }
                }
            }
            if fairness == Fairness::Mirrored {
                let last = n * n - 1;
                for i in 0..n * n {
                    assert_eq!(
                        level[i],
                        level[last - i],
                        "seed {seed}: level {i}, bodies {} {}, h {} {}",
                        r.body[i],
                        r.body[last - i],
                        h[i],
                        h[last - i]
                    );
                }
            }
            let lakes = r.bodies.lakes_and_reaches();
            println!(
                "{wildness:?} {fairness:?} seed {seed}: high water {high} tiles ({}/1000), bodies {lakes:?}",
                high * 1000 / (n * n)
            );
            high_maps += usize::from(high > 0);
        }
        assert!(high_maps >= 2, "high water on {high_maps} maps");
    }
}

#[cfg(test)]
mod load_time {
    use super::Preset;
    /// The loader's samples are the land's bilinear heights, as
    /// `Grid::sample` gives them.
    #[test]
    fn samples_are_the_grids_heights() {
        use crate::grown::{Grown, field::ONE, grow};
        use crate::wilds::Wildness;
        let r = grow(
            64,
            Grown {
                seed: 2,
                wildness: Wildness::Wild,
                fairness: crate::grown::Fairness::Measured,
                heart: false,
                ring: 0,
                preset: Preset::Standard,
            },
        );
        let side = 64 * crate::SAMPLES_PER_TILE as usize + 1;
        let samples = r.sample_heights(side);
        let per = i64::from(crate::SAMPLES_PER_TILE);
        let one = i64::from(ONE);
        let at = |s: usize| s as i64 * one / per - one / 2;
        let units = i64::from(gc_sim::terrain::HEIGHT_UNITS);
        for sy in 0..side {
            for sx in 0..side {
                let h = i64::from(r.height.sample(at(sx), at(sy)));
                assert_eq!(samples[sy * side + sx], (h * units / one) as i32);
            }
        }
    }

    /// A map file may ask for an odd side: the land still fits it.
    #[test]
    fn an_odd_side_grows() {
        let def = crate::grown::describe(
            257,
            3,
            crate::wilds::Wildness::Mixed,
            crate::grown::Fairness::Measured,
            0,
        );
        let map = crate::Map::from_def(&def);
        assert_eq!(map.tiles, 257);
        assert_eq!(map.habitat.len(), 257 * 257);
        // Its rivers run, and the simulation gets the current with it.
        assert_eq!(map.flow.len(), 257 * 257);
        assert!(!gc_sim::Flow::layer(map.ground().flow, 257).is_empty());
    }

    /// The doc 27 target: a 768 map is made in under 3 seconds (release,
    /// one core). `cargo test -p gc_map --release --lib grown_load_time -- --ignored --nocapture`
    #[test]
    #[ignore = "a timing, run by hand in release"]
    fn grown_load_time() {
        for (wild, choice) in [
            ("Plains", crate::GROWN + 1),
            ("Mixed", crate::GROWN + 2),
            ("Wild", crate::GROWN + 3),
            ("Measured Plains", crate::MEASURED + 1),
            ("Measured Mixed", crate::MEASURED + 2),
            ("Measured Wild", crate::MEASURED + 3),
        ] {
            let t = std::time::Instant::now();
            let map = crate::FieldMap {
                choice,
                tiles: 768,
                seed: 9,
                ring: 0,
            }
            .make();
            let made = t.elapsed();
            let _nav = map.nav_costs();
            println!(
                "{wild} 768: made {made:?}, with the nav grid {:?}",
                t.elapsed()
            );
        }
    }
}

#[cfg(test)]
mod fairness_probe {
    use super::*;

    /// Three and five players round a ring are as fair (at the sizes the
    /// lobby makes them for those players on Small).
    #[test]
    fn rings_of_starts_are_within_the_limit() {
        for (tiles, ring) in [(256u32, 3), (320, 5)] {
            for w in Wildness::ALL {
                let what = Grown {
                    seed: 1,
                    wildness: w,
                    fairness: Fairness::Measured,
                    heart: false,
                    ring,
                    preset: Preset::Standard,
                };
                let r = grow(tiles, what);
                assert_eq!(r.starts.len(), usize::from(ring));
                let spread = true_unfairness(&r, &standable(&r));
                assert!(
                    spread <= MEASURED_LIMIT,
                    "{w:?} {tiles} ring {ring}: walks {spread} thousandths apart"
                );
            }
        }
    }

    /// On these seeds, Measured land's starts walk to their nearest enemies
    /// within 10% of each other, for every way the lobby hands them out, on
    /// the finished land as the nav rules walk it. The limit is a target,
    /// not a promise (the reroll keeps the fairer of two maps), so a seed
    /// that drifts over it after a generator change is a reason to look,
    /// not proof of a bug.
    #[test]
    fn measured_starts_are_within_the_limit() {
        for tiles in [256u32, 320] {
            for w in Wildness::ALL {
                for seed in 1..=2 {
                    let what = Grown {
                        seed,
                        wildness: w,
                        fairness: Fairness::Measured,
                        heart: false,
                        ring: 0,
                        preset: Preset::Standard,
                    };
                    let r = grow(tiles, what);
                    let spread = true_unfairness(&r, &standable(&r));
                    assert!(
                        spread <= MEASURED_LIMIT,
                        "{w:?} {tiles} seed {seed}: walks {spread} thousandths apart"
                    );
                }
            }
        }
    }

    /// How unequal Measured maps come out, and how long they take: the
    /// numbers in docs/41.
    #[test]
    #[ignore = "a probe: PROBE=N cargo test --release -p gc_map fairness_probe -- --ignored --nocapture"]
    fn probe() {
        let seeds: u64 = std::env::var("PROBE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(4);
        // (RING=3 or 5 for land made for three or five players; SIZES=a,b.)
        let ring = std::env::var("RING")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let sizes: Vec<u32> = std::env::var("SIZES").map_or(vec![320, 512, 768], |v| {
            v.split(',').filter_map(|s| s.parse().ok()).collect()
        });
        for tiles in sizes {
            for w in Wildness::ALL {
                let mut v = Vec::new();
                for seed in 0..seeds {
                    let t = std::time::Instant::now();
                    let r = grow(
                        tiles,
                        Grown {
                            seed: 100 + seed,
                            wildness: w,
                            fairness: Fairness::Measured,
                            heart: false,
                            ring,
                            preset: Preset::Standard,
                        },
                    );
                    v.push((true_unfairness(&r, &standable(&r)), t.elapsed().as_millis()));
                }
                println!("{tiles} {w:?}: {v:?}");
            }
        }
    }
}

#[cfg(test)]
mod hamlets {
    use super::*;

    fn count(def: &MapDef, kind: Kind) -> usize {
        def.objects.iter().filter(|o| o.kind == kind).count()
    }

    /// Small grown Conquest maps have Villages only; Medium and Large have
    /// Towns and exactly one Bazaar, all clear of the starts as the other
    /// sites are, and the Bazaar near the middle.
    #[test]
    fn towns_and_a_bazaar_from_medium_up() {
        let mut built = 0;
        for (tiles, big) in [(320, false), (448, true), (640, true)] {
            for w in Wildness::ALL {
                for seed in 1..=3 {
                    let what = format!("{w:?} {tiles} seed {seed}");
                    let Some(def) = describe_conquest(tiles, seed, w) else {
                        continue;
                    };
                    built += 1;
                    let (towns, bazaars) = (count(&def, Kind::Town), count(&def, Kind::Bazaar));
                    if !big {
                        assert_eq!((towns, bazaars), (0, 0), "{what}");
                        continue;
                    }
                    assert!(towns >= 1, "{what}: {towns} towns");
                    assert_eq!(bazaars, 1, "{what}");
                    let n = tiles as usize;
                    let clear = open_reach(n) + 2 * scaled(n, 12).max(6);
                    let starts: Vec<Pos> = def
                        .objects
                        .iter()
                        .filter(|o| o.kind == Kind::Start)
                        .map(|o| o.at)
                        .collect();
                    for o in &def.objects {
                        if matches!(o.kind, Kind::Town | Kind::Bazaar) {
                            for &s in &starts {
                                assert!(dist2(o.at, s) >= clear * clear, "{what}: {:?}", o.kind);
                            }
                        }
                        if o.kind == Kind::Bazaar {
                            let to_middle = dist2(o.at, heart_tile(n));
                            assert!(to_middle <= (tiles / 5).pow(2), "{what}: far from middle");
                        }
                    }
                }
            }
        }
        assert!(built >= 12, "only {built} maps built");
    }
}
