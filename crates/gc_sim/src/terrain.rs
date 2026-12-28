//! What the ground does in a fight (docs/05-combat.md, "Terrain"): high
//! ground and fords, and the woods and tall grass regiments hide in
//! (docs/20-ambushes.md; the hiding itself is [`crate::vision`]).
//!
//! The match hands the simulation one height per tile, taken at the tile's
//! centre, and the water line. From those:
//! - **High ground:** a regiment standing at least [`HIGH_GROUND`] above its
//!   foe deals [`DOWNHILL_MELEE_PERCENT`] melee damage, and an archer that
//!   far above its target shoots [`DOWNHILL_RANGE_PERCENT`] as far.
//! - **Fords:** a regiment whose centre is in water wades at
//!   [`WADING_SPEED_PERCENT`] of its pace, takes [`WADING_DAMAGE_PERCENT`]
//!   melee damage, and can't charge or be charged. Where a river is up
//!   ([`crate::rivers::DEEP_RISE`] or more over it), the water is deeper and
//!   it wades at [`DEEP_WADING_PERCENT`] of that again.
//!
//! - **Cover:** each tile is open, tall grass or wood ([`Cover`]).
//! - **Woods:** a regiment whose centre is in a wood marches at
//!   [`WOODS_SPEED_PERCENT`] of its pace ([`WOODS_HEAVY_SPEED_PERCENT`] for
//!   heavy troops: cavalry and monsters), and the trees catch
//!   [`TREES_CATCH_PERCENT`] of the arrows shot out of a wood, and as many
//!   again of those shot at a regiment standing in one.
//!
//! - **Slopes** (docs/32-changing-land.md, "Reading the ground"): a
//!   regiment climbing marches slower, by [`CLIMB_SLOW_PERCENT`] of its pace
//!   per tile of height it climbs per tile, at most [`CLIMB_SLOW_MAX`]; a
//!   charge hitting home from high ground lands [`CHARGE_DOWNHILL_PERCENT`]
//!   as hard, and one up onto high ground [`CHARGE_UPHILL_PERCENT`].
//! - **Footing:** each tile is firm or soft ([`Footing`]): bog and wet
//!   woodland. A regiment in soft ground marches at [`SOFT_SPEED_PERCENT`]
//!   ([`SOFT_HEAVY_SPEED_PERCENT`] for heavy troops), and nobody charges out
//!   of it or into it ([`Terrain::bears_charge`]).
//!
//! - **Soaking** (docs/32-changing-land.md, "Rain soaks the ground"):
//!   low, flat, open ground near water turns soft in long rain and firms
//!   up again in a dry spell ([`Terrain::soak`]), nearest the water first.
//!
//! - **Growth:** what grows on each tile, for building and clearing
//!   ([`Growth`], docs/32-changing-land.md): scrub, woods and thicket must
//!   be cleared before a building can rise there. Clearing changes the
//!   tile at runtime ([`Terrain::clear`]); its cover becomes open.
//!
//! Heights are integers ([`HEIGHT_UNITS`] per tile), so every machine
//! agrees. A match with no heights is flat, dry ground; one with no cover
//! has nowhere to hide.

use alloc::sync::Arc;
use alloc::vec::Vec;

use gc_fixed::{Angle, Fx, FxVec2};

use crate::sky::WET_FULL;
use crate::{Mass, PlayerId};

/// Height units per tile of height.
pub const HEIGHT_UNITS: u32 = 256;
/// How much higher a regiment must stand than its foe to fight downhill:
/// half a tile.
pub const HIGH_GROUND: i32 = HEIGHT_UNITS as i32 / 2;
/// Melee damage dealt fighting downhill, percent.
pub const DOWNHILL_MELEE_PERCENT: u64 = 110;
/// Shooting range from high ground, percent.
pub const DOWNHILL_RANGE_PERCENT: i32 = 115;
/// Marching pace in water, percent.
pub const WADING_SPEED_PERCENT: i32 = 60;
/// Marching pace in a river that is up (a minor flood or more), percent
/// of [`WADING_SPEED_PERCENT`] (docs/39-water-engine.md, section 2).
pub const DEEP_WADING_PERCENT: i32 = 75;
/// Melee damage taken standing in water, percent.
pub const WADING_DAMAGE_PERCENT: u64 = 120;
/// Marching pace in woods, percent, for soldiers on foot and swarms.
pub const WOODS_SPEED_PERCENT: i32 = 85;
/// Marching pace in woods, percent, for heavy troops (cavalry and
/// monsters), who have to pick their way between the trunks.
pub const WOODS_HEAVY_SPEED_PERCENT: i32 = 70;

/// How many points of a block [`Terrain::block_going`] looks at for
/// trees and soft ground: its middle and its four corners.
pub const BLOCK_POINTS: i32 = 5;

/// The points of a block `size` (width, depth) facing `facing` round `p`
/// that [`Terrain::block_going`] looks at: its middle, then its corners
/// drawn in to where the outermost soldiers stand (three eighths of the
/// way out each way, not the block's very edge).
fn block_points(p: FxVec2, facing: Angle, (w, d): (Fx, Fx)) -> [FxVec2; BLOCK_POINTS as usize] {
    let ahead = facing.to_vec();
    let right = FxVec2::new(-ahead.y, ahead.x);
    let (side, back) = (right * (w * 3 / 8), ahead * (d * 3 / 8));
    [
        p,
        p + side + back,
        p - side + back,
        p + side - back,
        p - side - back,
    ]
}
/// Arrows the trees catch, percent, at each end of a volley's flight that
/// lies in a wood (both ends: about half the volley).
pub const TREES_CATCH_PERCENT: u64 = 30;

/// Pace lost climbing, percent, per tile of height climbed per tile.
pub const CLIMB_SLOW_PERCENT: i32 = 50;
/// The most pace a climb can take, percent.
pub const CLIMB_SLOW_MAX: i32 = 40;
/// Charge bonus hitting home from high ground (see [`Terrain::downhill`]),
/// percent of the regiment's own.
pub const CHARGE_DOWNHILL_PERCENT: u32 = 150;
/// Charge bonus hitting home up onto high ground, percent.
pub const CHARGE_UPHILL_PERCENT: u32 = 50;
/// Marching pace in soft ground, percent, for soldiers on foot and swarms.
pub const SOFT_SPEED_PERCENT: i32 = 75;
/// Marching pace in soft ground, percent, for heavy troops.
pub const SOFT_HEAVY_SPEED_PERCENT: i32 = 60;

/// Ground soaks only this far above the water line: half a tile.
pub const SOAK_RISE: i32 = HEIGHT_UNITS as i32 / 2;
/// ... only where it is flat: no neighbour on land this much higher or
/// lower.
pub const SOAK_SLOPE: i32 = HEIGHT_UNITS as i32 / 2;
/// ... and only this many tiles from water.
pub const SOAK_REACH: u8 = 5;
/// How wet the ground must be before a tile goes soft: `SOAK_FROM`, and
/// `SOAK_PER_TILE` more for each tile from water, and up to `SOAK_HIGH`
/// more for its height above it (at [`SOAK_RISE`]).
const SOAK_FROM: u32 = 150;
const SOAK_PER_TILE: u32 = 150;
const SOAK_HIGH: u32 = 300;
/// How long the rubble of a fallen building stays soft underfoot, in ticks:
/// three minutes.
pub const RUBBLE_TICKS: u16 = 180 * crate::TICKS_PER_SECOND as u16;
/// A soaked tile firms up again once the ground is this much drier than
/// it took to soak it, so tiles don't flicker as the rain eases.
pub const SOAK_DRY_MARGIN: u16 = 100;

/// Hundredths of a tile a second the current carries a wading regiment,
/// by the river's speed (still, slow, steady, fast; see
/// [`Terrain::current`]).
pub const DRIFT_PERCENT: [u8; 4] = [0, 10, 25, 40];
/// Percent of pace a regiment wading up a river loses (and one going down
/// it gains) for each step of the river's speed: a quarter against a
/// fast river.
pub const CURRENT_PACE_PERCENT: u8 = 8;

/// How a tile holds a soldier's feet (see [`Terrain::soft`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Footing {
    /// Ground that bears a charge.
    Firm = 0,
    /// Bog and wet woodland (mud): slow going, and no charges.
    Soft = 1,
}

impl Footing {
    /// `footing` as a layer for a map `tiles` a side: itself when it has one
    /// byte per tile and any soft ground, else empty (firm everywhere).
    /// The sim, the replay and the map all keep the layer by this rule.
    pub fn layer(footing: &[u8], tiles: u32) -> &[u8] {
        let n = tiles as usize * tiles as usize;
        if n > 0
            && footing.len() == n
            && footing
                .iter()
                .any(|&f| Footing::from_u8(f) != Footing::Firm)
        {
            footing
        } else {
            &[]
        }
    }

    /// The footing a byte stands for (anything unknown is firm).
    pub fn from_u8(v: u8) -> Footing {
        match v {
            1 => Footing::Soft,
            _ => Footing::Firm,
        }
    }
}

/// Which way and how fast water runs on a tile, as one byte: 0 is still
/// water; otherwise the low three bits are one of eight ways (each an
/// eighth of a turn from east, as [`Angle`] counts) and the next two the
/// speed, 1 slow to 3 fast (docs/38-living-waterways.md, stage 2).
pub struct Flow;

impl Flow {
    /// The byte for water running along `way` at `speed` (1 to 3; 0 is
    /// still).
    pub fn byte(way: Angle, speed: u8) -> u8 {
        if speed == 0 {
            return 0;
        }
        let k = (way.0.wrapping_add(0x1000) >> 13) as u8;
        (speed.min(3) << 3) | k
    }

    /// `flow` turned half round with the land (for a map's turned half).
    pub fn turned(flow: u8) -> u8 {
        if flow == 0 {
            0
        } else {
            (flow & !7) | ((flow + 4) & 7)
        }
    }

    /// The way and speed of `flow` (`None` for still water).
    pub fn of(flow: u8) -> Option<(Angle, u8)> {
        let speed = (flow >> 3) & 3;
        (speed > 0).then(|| (Angle(u16::from(flow & 7) << 13), speed))
    }

    /// `flow` as a layer for a map `tiles` a side: itself when it has one
    /// byte per tile and any running water, else empty (still everywhere).
    pub fn layer(flow: &[u8], tiles: u32) -> &[u8] {
        let n = tiles as usize * tiles as usize;
        if n > 0 && flow.len() == n && flow.iter().any(|&f| Flow::of(f).is_some()) {
            flow
        } else {
            &[]
        }
    }
}

/// What covers a tile, for hiding (see [`crate::vision`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Cover {
    Open = 0,
    /// Hides regiments standing still.
    Grass = 1,
    /// Hides regiments standing or marching.
    Wood = 2,
}

impl Cover {
    /// The cover a map byte stands for; anything unknown is open ground.
    pub fn from_u8(v: u8) -> Cover {
        match v {
            1 => Cover::Grass,
            2 => Cover::Wood,
            _ => Cover::Open,
        }
    }
}

/// What grows on a tile, for building on it and clearing it
/// (docs/32-changing-land.md).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Growth {
    /// Nothing to clear: buildings can go up here.
    Open = 0,
    /// Brush and young growth: quick to clear (what clearing it pays is the
    /// worker's `ClearStyle`).
    Scrub = 1,
    /// Trees: slower, and most workers get a little timber from them.
    Woods = 2,
    /// Woods no one marches through: slowest, and once cleared, open to
    /// walking (it stands on the walkable grid like a building).
    Thicket = 3,
}

impl Growth {
    /// The growth a map byte stands for; anything unknown is open ground.
    pub fn from_u8(v: u8) -> Growth {
        match v {
            1 => Growth::Scrub,
            2 => Growth::Woods,
            3 => Growth::Thicket,
            _ => Growth::Open,
        }
    }
}

/// The map's heights, water and cover, as the match setup gives them.
#[derive(Clone, Copy, Debug)]
pub struct Ground<'a> {
    /// Ground height at each tile's centre, row by row, in
    /// [`HEIGHT_UNITS`] per tile. Empty means flat; otherwise there must be
    /// one per tile of the map, or the ground is taken as flat.
    pub heights: &'a [u16],
    /// Ground lower than this is water (deep water is also blocked in
    /// the nav grid; the rest is fords and shallows).
    pub water_level: u16,
    /// What covers each tile, row by row, as [`Cover`] bytes. Empty means
    /// open ground everywhere; otherwise there must be one per tile of the
    /// map, or the map is taken as having no cover.
    pub cover: &'a [u8],
    /// What grows on each tile, row by row, as [`Growth`] bytes. Empty
    /// means it follows the cover: woods where there are woods, open
    /// elsewhere. Otherwise there must be one per tile of the map (as for
    /// `cover`), or the map is taken as having none.
    pub growth: &'a [u8],
    /// How each tile holds a soldier's feet, row by row, as [`Footing`]
    /// bytes. Empty means firm everywhere; otherwise there must be one per
    /// tile of the map, or the map is taken as firm.
    pub footing: &'a [u8],
    /// Which way the rivers run on each tile, row by row, as [`Flow`]
    /// bytes. Empty means still water everywhere; otherwise there must be
    /// one per tile of the map, or the water is taken as still.
    pub flow: &'a [u8],
    /// The water's own level on each tile, row by row, in
    /// [`HEIGHT_UNITS`]: 0 where it is `water_level`, higher on highland
    /// lakes and rivers (docs/27 stage 5). Empty means `water_level`
    /// everywhere; otherwise there must be one per tile of the map, or it
    /// is taken as empty.
    pub water_levels: &'a [u16],
}

impl Ground<'static> {
    /// Flat, dry, open ground: no terrain effects.
    pub const FLAT: Ground<'static> = Ground {
        heights: &[],
        water_level: 0,
        cover: &[],
        growth: &[],
        footing: &[],
        flow: &[],
        water_levels: &[],
    };
}

/// How many recently cleared tiles `Terrain` keeps in its copy-on-write ring
/// buffer for selective fog-cache eviction before falling back to a full clear.
const CLEARED_LOG_CAP: usize = 256;

/// Recently cleared tile coordinates, stored behind an `Arc` so cloning
/// `Terrain` stays O(1) and mutating one snapshot never affects another.
#[derive(Clone, Default)]
struct ClearedLog {
    /// `(changes_before, x, y)` ring buffer indexed by `seq % CLEARED_LOG_CAP`.
    entries: Vec<(u64, i32, i32)>,
    /// Total number of tiles cleared on this terrain timeline.
    seq: u64,
}

/// The ground during a match. Built when the match starts; clearing
/// changes its growth and cover ([`Terrain::clear`]), and rain soaks its
/// footing ([`Terrain::soak`]).
///
/// The layers are shared (a scratch world shares its match's), so cloning
/// one is cheap; only clearing copies the cover and growth, and soaking
/// changes nothing but a count.
#[derive(Clone)]
pub struct Terrain {
    tiles: i32,
    height: Arc<[u16]>,
    water_level: u16,
    /// Map edge in tiles when the map has cover, else 0.
    cover_tiles: i32,
    cover: Arc<Vec<u8>>,
    /// One [`Growth`] byte per tile when the map has cover, else empty.
    growth: Arc<Vec<u8>>,
    /// One [`Footing`] byte per tile of `footing_tiles` a side, or empty:
    /// firm everywhere. The ground as the map made it: soaking is apart.
    footing: Arc<[u8]>,
    footing_tiles: i32,
    /// One [`Flow`] byte per tile of the map (`tiles` a side), or empty:
    /// still water everywhere.
    flow: Arc<[u8]>,
    /// The water's own level per tile of the map (`tiles` a side), 0 for
    /// `water_level`, or empty: `water_level` everywhere.
    levels: Arc<[u16]>,
    /// The tiles rain can soak, as (index, how wet the ground must be),
    /// the soonest first; the first `soaked` of them are soft now.
    soak: Arc<[(u32, u16)]>,
    /// How wet each tile of the map must be to soak, or 0 if it never
    /// does (empty when none does): where a tile is in `soak`.
    soak_need: Arc<[u16]>,
    soaked: u32,
    /// The rubble of buildings brought down: tile index and ticks left,
    /// sorted by index. Soft ground until it settles.
    rubble: Vec<(u32, u16)>,
    /// Tiles a finished bridge spans, by index, sorted: nobody wades there.
    decks: Vec<u32>,
    /// Tiles of finished stakes, by index, sorted (see
    /// [`crate::fieldworks`]).
    stakes: Vec<u32>,
    /// Tiles of finished barricades, as index times 8 plus owner, sorted.
    barricades: Vec<u32>,
    /// How many times a tile has come to be rubble or stopped being, so
    /// readers of the soft ground know when to look again.
    rubble_moves: u32,
    /// Map edge in tiles, which the rubble is indexed by (`tiles` is 0 on
    /// flat ground).
    side: i32,
    /// Height units a flood has raised the water above `water_level`
    /// (see [`crate::flood`]).
    rise: u16,
    /// Height units summer low water has dropped the water below its line
    /// (see [`crate::flood`]); never with a flood up.
    low: u16,
    /// Whether the water is frozen (a winter with no flood, see
    /// [`crate::sky::Season`]): troops cross it as dry ground.
    frozen: bool,
    /// The water the rivers raise above the line (see [`crate::rivers`]);
    /// `None` on a map without rivers.
    rivers: Option<crate::rivers::RiverWater>,
    /// A running digest of every change made to the ground mid-match, for
    /// the state hash (the ground as the match started is the setup's).
    changes: u64,
    /// Copy-on-write ring buffer of recently cleared tiles for selective
    /// visibility-cache eviction.
    cleared: Arc<ClearedLog>,
}

/// The index of tile `(x, y)` in a layer `side` tiles a side, row by row;
/// `None` off it or for an empty layer (`side` 0).
pub(crate) fn index_in(side: i32, x: i32, y: i32) -> Option<usize> {
    ((0..side).contains(&x) && (0..side).contains(&y)).then(|| (y * side + x) as usize)
}

impl Terrain {
    pub fn new(ground: &Ground, map_tiles: u32) -> Terrain {
        let n = map_tiles as usize;
        let (cover_tiles, cover) = if n > 0 && ground.cover.len() == n * n {
            (map_tiles as i32, ground.cover.to_vec())
        } else {
            (0, Vec::new())
        };
        let growth = if cover.is_empty() {
            Vec::new()
        } else if ground.growth.len() == n * n {
            ground
                .growth
                .iter()
                .map(|&g| Growth::from_u8(g) as u8)
                .collect()
        } else {
            let woods = |&c: &u8| Cover::from_u8(c) == Cover::Wood;
            cover
                .iter()
                .map(|c| if woods(c) { Growth::Woods as u8 } else { 0 })
                .collect()
        };
        let footing: Vec<u8> = (Footing::layer(ground.footing, map_tiles).iter())
            .map(|&f| Footing::from_u8(f) as u8)
            .collect();
        let footing_tiles = if footing.is_empty() {
            0
        } else {
            map_tiles as i32
        };
        let flat = n == 0 || ground.heights.len() != n * n;
        let mut terrain = Terrain {
            tiles: if flat { 0 } else { map_tiles as i32 },
            height: if flat {
                Arc::from([])
            } else {
                ground.heights.into()
            },
            water_level: if flat { 0 } else { ground.water_level },
            cover_tiles,
            cover: Arc::new(cover),
            growth: Arc::new(growth),
            footing: footing.into(),
            footing_tiles,
            flow: Flow::layer(ground.flow, map_tiles).into(),
            levels: if !flat && ground.water_levels.len() == n * n {
                ground.water_levels.into()
            } else {
                Arc::from([])
            },
            soak: Arc::from([]),
            soak_need: Arc::from([]),
            soaked: 0,
            rubble: Vec::with_capacity(64),
            decks: Vec::new(),
            stakes: Vec::new(),
            barricades: Vec::new(),
            rubble_moves: 0,
            side: map_tiles as i32,
            rise: 0,
            low: 0,
            frozen: false,
            rivers: None,
            changes: 0,
            cleared: Arc::new(ClearedLog::default()),
        };
        let soak = terrain.soakable();
        if !soak.is_empty() {
            let mut need = alloc::vec![0; n * n];
            for &(i, wet) in &soak {
                need[i as usize] = wet;
            }
            terrain.soak = soak.into();
            terrain.soak_need = need.into();
        }
        terrain
    }

    /// The tiles rain can soak, the soonest first: firm, open (or grassy)
    /// ground with nothing growing that needs clearing, flat, at most
    /// [`SOAK_RISE`] above the water and [`SOAK_REACH`] tiles from it.
    fn soakable(&self) -> Vec<(u32, u16)> {
        let n = self.tiles;
        if n == 0 || self.water_level == 0 {
            return Vec::new();
        }
        let h = |x: i32, y: i32| i32::from(self.height[(y * n + x) as usize]);
        let wet = |x: i32, y: i32| h(x, y) < i32::from(self.level_of((y * n + x) as usize));
        // Tiles from the nearest water, counting diagonal steps as one, out
        // to the reach, spreading from the water's edge, and that water's
        // level (each tile's own, highland water's included).
        let mut from_water = alloc::vec![u8::MAX; (n * n) as usize];
        let mut water_of: Vec<u16> = (0..(n * n) as usize).map(|i| self.level_of(i)).collect();
        let mut edge: Vec<(i32, i32)> = Vec::new();
        for y in 0..n {
            for x in 0..n {
                if wet(x, y) {
                    from_water[(y * n + x) as usize] = 0;
                    let shore = crate::nav::DIRS.iter().any(|(dx, dy)| {
                        index_in(n, x + dx, y + dy).is_some_and(|_| !wet(x + dx, y + dy))
                    });
                    if shore {
                        edge.push((x, y));
                    }
                }
            }
        }
        let mut next = Vec::new();
        for step in 1..=SOAK_REACH {
            for &(x, y) in &edge {
                for (dx, dy) in crate::nav::DIRS {
                    let (nx, ny) = (x + dx, y + dy);
                    if let Some(i) = index_in(n, nx, ny).filter(|&i| from_water[i] == u8::MAX) {
                        from_water[i] = step;
                        water_of[i] = water_of[(y * n + x) as usize];
                        next.push((nx, ny));
                    }
                }
            }
            core::mem::swap(&mut edge, &mut next);
            next.clear();
        }
        let mut soak = Vec::new();
        for y in 0..n {
            for x in 0..n {
                let i = (y * n + x) as usize;
                let rise = h(x, y) - i32::from(water_of[i]);
                let near = from_water[i];
                if !(0..=SOAK_RISE).contains(&rise) || !(1..=SOAK_REACH).contains(&near) {
                    continue;
                }
                let open = self
                    .tile_of(x, y)
                    .is_none_or(|t| Cover::from_u8(self.cover[t]) != Cover::Wood)
                    && matches!(self.growth(x, y), Growth::Open | Growth::Scrub);
                let firm = index_in(self.footing_tiles, x, y)
                    .is_none_or(|t| Footing::from_u8(self.footing[t]) == Footing::Firm);
                // Flat towards the land around it (the bank may drop into
                // the water).
                let flat = [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().all(|(dx, dy)| {
                    let (nx, ny) = ((x + dx).clamp(0, n - 1), (y + dy).clamp(0, n - 1));
                    wet(nx, ny) || (h(nx, ny) - h(x, y)).abs() <= SOAK_SLOPE
                });
                if open && firm && flat {
                    let wet = SOAK_FROM
                        + SOAK_PER_TILE * u32::from(near)
                        + SOAK_HIGH * rise as u32 / SOAK_RISE as u32;
                    soak.push((i as u32, wet.min(u32::from(WET_FULL)) as u16));
                }
            }
        }
        soak.sort_unstable_by_key(|&(i, wet)| (wet, i));
        soak
    }

    /// Whether ground `wet` soaks the next tile in line.
    fn wets_next(&self, wet: u16) -> bool {
        (self.soak.get(self.soaked as usize)).is_some_and(|&(_, need)| need <= wet)
    }

    /// Whether ground `wet` has dried the last soaked tile
    /// [`SOAK_DRY_MARGIN`] below its need.
    fn dries_last(&self, wet: u16) -> bool {
        (self.soaked as usize)
            .checked_sub(1)
            .is_some_and(|k| self.soak[k].1 > wet.saturating_add(SOAK_DRY_MARGIN))
    }

    /// Soak the ground to `wet` (see [`WET_FULL`]): tiles that need no
    /// more than that go soft, the nearest the water first, and soaked
    /// ones the ground has dried [`SOAK_DRY_MARGIN`] below their need firm
    /// up again, the furthest first. Only a count changes: cheap enough
    /// for every tick.
    pub(crate) fn soak(&mut self, wet: u16) {
        while self.wets_next(wet) {
            self.soaked += 1;
        }
        while self.dries_last(wet) {
            self.soaked -= 1;
        }
    }

    /// How many tiles rain has soaked soft (0 when dry): it changes
    /// whenever the soaked ground does.
    pub fn soaked(&self) -> u32 {
        self.soaked
    }

    /// The tiles rain soaks, as (column, row), in the order it soaks them:
    /// the first [`Terrain::soaked`] of them are soft now.
    pub fn soak_order(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        let n = self.tiles;
        (self.soak.iter()).map(move |&(i, _)| (i as i32 % n, i as i32 / n))
    }

    /// A building stood on `[x, y, w, d]` and is brought down: its ground is
    /// rubble for [`RUBBLE_TICKS`] (again, from now, where it still lay).
    pub(crate) fn spread_rubble(&mut self, [x0, y0, w, d]: [i32; 4]) {
        for y in y0..y0 + d {
            for x in x0..x0 + w {
                let Some(i) = index_in(self.side, x, y) else {
                    continue;
                };
                let i = i as u32;
                match self.rubble.binary_search_by_key(&i, |&(t, _)| t) {
                    Ok(at) => self.rubble[at].1 = RUBBLE_TICKS,
                    Err(at) => {
                        self.rubble.insert(at, (i, RUBBLE_TICKS));
                        self.rubble_moves = self.rubble_moves.wrapping_add(1);
                    }
                }
            }
        }
    }

    /// One tick on: rubble settles, and firm ground it was.
    pub(crate) fn settle_rubble(&mut self) {
        let before = self.rubble.len();
        self.rubble.retain_mut(|(_, left)| {
            *left -= 1;
            *left > 0
        });
        if self.rubble.len() != before {
            self.rubble_moves = self.rubble_moves.wrapping_add(1);
        }
    }

    /// The rubble lying now: tile index and ticks left, by index. Empty
    /// until a building falls.
    pub fn rubble(&self) -> &[(u32, u16)] {
        &self.rubble
    }

    /// A count that changes whenever a tile comes to be rubble or stops
    /// being (with [`Terrain::soaked`], what changes the soft ground).
    pub fn rubble_moves(&self) -> u32 {
        self.rubble_moves
    }

    /// Whether the tile `p` is on is rubble (see [`Terrain::rubble`]).
    pub fn rubbled(&self, p: FxVec2) -> bool {
        self.rubbled_at(p.x.floor_int(), p.y.floor_int())
    }

    fn rubbled_at(&self, x: i32, y: i32) -> bool {
        index_in(self.side, x, y).is_some_and(|i| {
            self.rubble
                .binary_search_by_key(&(i as u32), |&(t, _)| t)
                .is_ok()
        })
    }

    /// The tiles rain has soaked soft, as (column, row).
    pub fn soaked_tiles(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.soak_order().take(self.soaked as usize)
    }

    /// The tile `p` is on, as an index into the cover and growth layers;
    /// `None` off the map or with no cover.
    fn tile_of(&self, x: i32, y: i32) -> Option<usize> {
        index_in(self.cover_tiles, x, y)
    }

    /// What grows on the tile `(x, y)` (open off the map or with no cover).
    pub fn growth(&self, x: i32, y: i32) -> Growth {
        self.tile_of(x, y)
            .map_or(Growth::Open, |i| Growth::from_u8(self.growth[i]))
    }

    /// Tiles per side of the growth layer (0 with no cover).
    pub fn growth_side(&self) -> u32 {
        self.cover_tiles as u32
    }

    /// Every tile of thicket, row by row (empty with no cover), for the
    /// walkable grid it stands on.
    pub(crate) fn thicket(&self) -> impl Iterator<Item = [i32; 4]> + '_ {
        let side = self.cover_tiles.max(1);
        (self.growth.iter().enumerate())
            .filter(|(_, g)| **g == Growth::Thicket as u8)
            .map(move |(i, _)| [i as i32 % side, i as i32 / side, 1, 1])
    }

    /// Clear the tile `(x, y)`: nothing grows there and nothing covers it
    /// any more. Returns what grew there, or `None` (and no change) if
    /// nothing did. The one place growth and cover change mid-match (see
    /// `World::change_ground`); rain soaking footing is [`Terrain::soak`].
    pub(crate) fn clear(&mut self, x: i32, y: i32) -> Option<Growth> {
        let i = self.tile_of(x, y)?;
        let was = Growth::from_u8(self.growth[i]);
        if was == Growth::Open {
            return None;
        }
        Arc::make_mut(&mut self.growth)[i] = Growth::Open as u8;
        Arc::make_mut(&mut self.cover)[i] = Cover::Open as u8;
        // Folded in order, so the same changes in the same order give the
        // same digest everywhere.
        let before = self.changes;
        self.changes = (self.changes ^ (i as u64) << 2 ^ was as u64)
            .wrapping_mul(0x0000_0100_0000_01B3)
            .rotate_left(5);
        let log = Arc::make_mut(&mut self.cleared);
        let idx = (log.seq as usize) % CLEARED_LOG_CAP;
        if log.entries.len() < CLEARED_LOG_CAP {
            log.entries.push((before, x, y));
        } else {
            log.entries[idx] = (before, x, y);
        }
        log.seq += 1;
        Some(was)
    }

    /// The digest of every change made to the ground so far: it differs
    /// whenever the ground has changed since it was last read.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// How many tiles have been cleared on this ground so far.
    pub fn cleared_count(&self) -> u64 {
        self.cleared.seq
    }

    /// Collects the tile coordinates cleared since `(since_changes, since_seq)`
    /// into `out` and returns the current cleared count, or `None` if the
    /// bounded log overflowed, reset, or diverged from `since_changes`.
    pub fn cleared_since(
        &self,
        since_changes: u64,
        since_seq: u64,
        out: &mut Vec<(i32, i32)>,
    ) -> Option<u64> {
        out.clear();
        let log = &self.cleared;
        if self.changes == since_changes && log.seq == since_seq {
            return Some(log.seq);
        }
        if log.seq <= since_seq {
            return None;
        }
        let count = log.seq - since_seq;
        if count > log.entries.len() as u64 {
            return None;
        }
        let first_idx = (since_seq as usize) % CLEARED_LOG_CAP;
        if log.entries[first_idx].0 != since_changes {
            return None;
        }
        out.reserve(count as usize);
        for s in since_seq..log.seq {
            let (_, x, y) = log.entries[(s as usize) % CLEARED_LOG_CAP];
            out.push((x, y));
        }
        Some(log.seq)
    }

    /// Whether the map has any cover to hide in.
    pub fn has_cover(&self) -> bool {
        self.cover_tiles != 0
    }

    /// Direct access to the cover layer and its edge length in tiles (0 when
    /// the map has no cover).
    pub(crate) fn cover_slice(&self) -> (&[u8], i32) {
        (&self.cover[..], self.cover_tiles)
    }

    /// What covers the tile `p` is on (open off the map or with no cover).
    pub fn cover(&self, p: FxVec2) -> Cover {
        self.cover_at(p.x.floor_int(), p.y.floor_int())
    }

    /// What covers tile `(x, y)` (open off the map or with no cover).
    pub(crate) fn cover_at(&self, x: i32, y: i32) -> Cover {
        self.tile_of(x, y)
            .map_or(Cover::Open, |i| Cover::from_u8(self.cover[i]))
    }

    /// Whether the match has heights at all.
    pub fn is_flat(&self) -> bool {
        self.tiles == 0
    }

    /// Ground height at `p`, in [`HEIGHT_UNITS`] per tile: the height of the
    /// tile `p` is on (0 on flat ground).
    pub fn height(&self, p: FxVec2) -> i32 {
        self.tile_height(p.x.floor_int(), p.y.floor_int())
    }

    /// Ground height of tile `(x, y)`, or of the nearest on the map.
    pub(crate) fn tile_height(&self, x: i32, y: i32) -> i32 {
        if self.tiles == 0 {
            return 0;
        }
        let (x, y) = (x.clamp(0, self.tiles - 1), y.clamp(0, self.tiles - 1));
        i32::from(self.height[(y * self.tiles + x) as usize])
    }

    /// How the tile `p` is on holds a soldier's feet.
    /// (Firm off the map, as cover is open there.)
    pub fn footing(&self, p: FxVec2) -> Footing {
        let (x, y) = (p.x.floor_int(), p.y.floor_int());
        let made = index_in(self.footing_tiles, x, y)
            .map_or(Footing::Firm, |i| Footing::from_u8(self.footing[i]));
        if made == Footing::Firm && (self.soaked_at(x, y) || self.rubbled_at(x, y)) {
            Footing::Soft
        } else {
            made
        }
    }

    /// Whether rain has soaked the tile `(x, y)`: it is in line no later
    /// than the last tile soaked.
    fn soaked_at(&self, x: i32, y: i32) -> bool {
        let Some(last) = (self.soaked as usize).checked_sub(1).map(|k| self.soak[k]) else {
            return false;
        };
        let Some(i) = index_in(self.tiles, x, y).filter(|_| !self.soak_need.is_empty()) else {
            return false;
        };
        let need = self.soak_need[i];
        need != 0 && (need, i as u32) <= (last.1, last.0)
    }

    /// The share of its pace (percent) soldiers on foot keep on tile
    /// `(x, y)` for what grows there and how the ground holds their feet,
    /// as the map made it (rain and rubble come and go): what routes price
    /// the tile at (see [`crate::nav`]). Water and slopes the map's own
    /// costs price.
    pub(crate) fn going_percent(&self, x: i32, y: i32) -> u8 {
        let woods = self
            .tile_of(x, y)
            .is_some_and(|i| Cover::from_u8(self.cover[i]) == Cover::Wood);
        let soft = index_in(self.footing_tiles, x, y)
            .is_some_and(|i| Footing::from_u8(self.footing[i]) == Footing::Soft);
        let mut pace = 100;
        if woods {
            pace = pace * WOODS_SPEED_PERCENT / 100;
        }
        if soft {
            pace = pace * SOFT_SPEED_PERCENT / 100;
        }
        pace as u8
    }

    /// Whether `p` is in soft ground (see [`Footing::Soft`]).
    pub fn soft(&self, p: FxVec2) -> bool {
        self.footing(p) == Footing::Soft
    }

    /// Whether any ground can be soft: the map made some, rain has soaked
    /// some or rubble lies somewhere.
    fn may_be_soft(&self) -> bool {
        self.footing_tiles != 0 || self.soaked > 0 || !self.rubble.is_empty()
    }

    /// Whether a charge can start from `p`, or be made onto a regiment at
    /// `p`: not in water and not in soft ground.
    pub fn bears_charge(&self, p: FxVec2) -> bool {
        !self.wet(p) && !self.soft(p) && !self.staked(p)
    }

    /// Pace kept climbing from `p` a tile along `heading`, percent (100 on
    /// the level or going down).
    pub fn climb_percent(&self, p: FxVec2, heading: FxVec2) -> i32 {
        // A step along the heading long enough to reach the next tile along
        // its main axis, so a diagonal climb is seen as a straight one is.
        let most = heading.x.abs().max(heading.y.abs());
        if self.tiles == 0 || most == Fx::ZERO {
            return 100;
        }
        let ahead = FxVec2::new(heading.x / most, heading.y / most);
        let rise = self.height(p + ahead) - self.height(p);
        let slow = rise.max(0) * CLIMB_SLOW_PERCENT / HEIGHT_UNITS as i32;
        100 - slow.min(CLIMB_SLOW_MAX)
    }

    /// Whether `p` is on a slope that slows a climb: one that rises a
    /// quarter of a tile or more to a neighbouring tile.
    pub fn on_slope(&self, p: FxVec2) -> bool {
        let here = self.height(p);
        self.tiles != 0
            && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(x, y)| {
                self.height(p + FxVec2::from_ints(x, y)) - here >= HEIGHT_UNITS as i32 / 4
            })
    }

    /// The charge bonus `bonus` of a regiment at `from` hitting home on one
    /// at `to`: more from high ground, less up onto it.
    pub fn charge_bonus(&self, bonus: u8, from: FxVec2, to: FxVec2) -> u8 {
        let percent = if self.downhill(from, to) {
            CHARGE_DOWNHILL_PERCENT
        } else if self.downhill(to, from) {
            CHARGE_UPHILL_PERCENT
        } else {
            return bonus;
        };
        (u32::from(bonus) * percent / 100).min(255) as u8
    }

    /// Whether `p` is in water: under the water line, raised by any flood,
    /// and not on a bridge.
    pub fn wet(&self, p: FxVec2) -> bool {
        self.water_at(p).is_some()
    }

    /// If `p` is in water ([`Terrain::wet`]), how far the rivers raise it
    /// there (see [`Terrain::river_rise`]), asked after only once: on land
    /// they have risen over, no more than the water stands over it.
    fn water_at(&self, p: FxVec2) -> Option<u16> {
        if self.tiles == 0 || self.frozen {
            return None;
        }
        let (h, line) = (self.height(p), self.water_line_at(p));
        // Only ground a river could reach asks after its water.
        let rise = match &self.rivers {
            Some(w) if w.moves() && h < line + i32::from(w.most()) => {
                // (Not on land walls or banks keep dry.)
                w.rise_at(p.x.floor_int(), p.y.floor_int())?
            }
            _ => 0,
        };
        // Over land a river has risen over, as far as the water stands
        // over it, not above the line.
        let up = (line + rise - h).clamp(0, rise.max(0)) as u16;
        (h < line + rise && !self.on_deck(p)).then_some(up)
    }

    /// The flow layer, one [`Flow`] byte a tile (empty: still water).
    pub(crate) fn flow_layer(&self) -> &[u8] {
        &self.flow
    }

    /// Set the water the rivers raise (once, as the match begins).
    pub(crate) fn set_rivers(&mut self, water: Option<crate::rivers::RiverWater>) {
        self.rivers = water;
    }

    /// The water the rivers raise, to bring up to date.
    pub(crate) fn rivers_mut(&mut self) -> Option<&mut crate::rivers::RiverWater> {
        self.rivers.as_mut()
    }

    /// Whether the rivers raise the water anywhere (it is in
    /// [`Terrain::wet`]): a front running or a river swollen.
    pub fn river_up(&self) -> bool {
        self.rivers.as_ref().is_some_and(|w| w.most() > 0)
    }

    /// How far the rivers raise the water above the line on the tile at
    /// `p` (0 off them).
    pub fn river_rise(&self, p: FxVec2) -> u16 {
        if self.river_up() {
            self.river_level(p).max(0) as u16
        } else {
            0
        }
    }

    /// Whether the rivers stand anywhere but at the line, up or down.
    pub fn rivers_moved(&self) -> bool {
        self.rivers
            .as_ref()
            .is_some_and(crate::rivers::RiverWater::moves)
    }

    /// How far the river on the tile at `p` stands above the line, or,
    /// negative, below it (0 off the rivers).
    pub fn river_level(&self, p: FxVec2) -> i32 {
        (self.rivers.as_ref())
            .filter(|w| w.moves())
            .and_then(|w| w.rise_at(p.x.floor_int(), p.y.floor_int()))
            .unwrap_or(0)
    }

    /// Whether `p` is in a river that is up ([`crate::rivers::DEEP_RISE`]
    /// or more over its line), or on a ford snagged with debris (see
    /// [`crate::rivers::debris`]): wading there is slower still.
    pub fn deep(&self, p: FxVec2) -> bool {
        self.water_at(p).is_some_and(|rise| self.deep_at(p, rise))
    }

    /// [`Self::deep`] for `p` in water `rise` over its line.
    fn deep_at(&self, p: FxVec2, rise: u16) -> bool {
        rise >= crate::rivers::DEEP_RISE || self.snagged(p)
    }

    /// Whether `p` is on a ford snagged with debris grounded on it (see
    /// [`crate::rivers::debris`]).
    pub fn snagged(&self, p: FxVec2) -> bool {
        (self.rivers.as_ref()).is_some_and(|w| w.snagged(p.x.floor_int(), p.y.floor_int()))
    }

    /// Which way and how fast the water runs at `p`, if it runs there and
    /// `p` is in it (see [`Flow`]).
    pub fn flow(&self, p: FxVec2) -> Option<(Angle, u8)> {
        let flow = self.flow_byte(p)?;
        self.wet(p).then_some(flow)
    }

    /// The [`Flow`] of the tile at `p`, in the water or not.
    fn flow_byte(&self, p: FxVec2) -> Option<(Angle, u8)> {
        let i = index_in(self.tiles, p.x.floor_int(), p.y.floor_int())?;
        Flow::of(*self.flow.get(i)?)
    }

    /// How far the current carries a regiment wading at `p` in one tick
    /// (zero out of running water): [`DRIFT_PERCENT`] of a tile a second
    /// by the river's speed, doubled while the water is up there.
    pub fn current(&self, p: FxVec2) -> FxVec2 {
        let Some((way, speed)) = self.flow(p) else {
            return FxVec2::ZERO;
        };
        let flood = if self.rise > 0 || self.river_rise(p) > 0 {
            2
        } else {
            1
        };
        let per_tick = Fx::from_ratio(
            i32::from(DRIFT_PERCENT[usize::from(speed)]) * flood,
            100 * crate::TICKS_PER_SECOND as i32,
        );
        way.to_vec() * per_tick
    }

    /// The part of the [`Terrain::current`] at `p` across `heading` (a
    /// unit vector) that carries a regiment off its way in a tick of
    /// `step`: along its way the current changes its pace instead (see
    /// [`Terrain::going`]). Never more than half the step, so the slowest
    /// regiment still gets across.
    pub fn drift(&self, p: FxVec2, heading: FxVec2, step: Fx) -> FxVec2 {
        let current = self.current(p);
        if current == FxVec2::ZERO {
            return current;
        }
        let across = current - heading * current.dot(heading);
        let (size, most) = (
            across.x.abs() + across.y.abs(),
            Fx::from_raw(step.raw() / 2),
        );
        if size > most && size.raw() > 0 {
            let scale =
                Fx::from_raw((i64::from(most.raw()) * 65536 / i64::from(size.raw())) as i32);
            across * scale
        } else {
            across
        }
    }

    /// Percent of its pace a regiment wading at `p` along `heading` (a
    /// unit vector) keeps against the current, or gains with it: from
    /// [`CURRENT_PACE_PERCENT`] a speed (100 across it or in still water).
    fn current_percent(&self, p: FxVec2, heading: FxVec2) -> i32 {
        let Some((way, speed)) = self.flow_byte(p) else {
            return 100;
        };
        let along = heading.dot(way.to_vec());
        let shift = i32::from(CURRENT_PACE_PERCENT) * i32::from(speed);
        if along > Fx::HALF {
            100 + shift
        } else if along < -Fx::HALF {
            100 - shift
        } else {
            100
        }
    }

    /// Whether the water is frozen over: walked as dry ground.
    pub fn frozen(&self) -> bool {
        self.frozen
    }

    /// Freeze the water over, or thaw it.
    pub(crate) fn set_frozen(&mut self, frozen: bool) {
        self.frozen = frozen;
    }

    /// Whether `p` is on a finished bridge's tile.
    pub fn on_deck(&self, p: FxVec2) -> bool {
        !self.decks.is_empty()
            && index_in(self.side, p.x.floor_int(), p.y.floor_int())
                .is_some_and(|i| self.decks.binary_search(&(i as u32)).is_ok())
    }

    /// A bridge tile at `(x, y)` was finished (`on`) or fell.
    pub(crate) fn set_deck(&mut self, x: i32, y: i32, on: bool) {
        if let Some(i) = index_in(self.side, x, y) {
            set_member(&mut self.decks, i as u32, on);
        }
    }

    /// Whether there are finished stakes anywhere.
    pub fn any_stakes(&self) -> bool {
        !self.stakes.is_empty()
    }

    /// Whether `p` is on a tile of finished stakes.
    pub fn staked(&self, p: FxVec2) -> bool {
        !self.stakes.is_empty()
            && index_in(self.side, p.x.floor_int(), p.y.floor_int())
                .is_some_and(|i| self.stakes.binary_search(&(i as u32)).is_ok())
    }

    /// A stake tile at `(x, y)` was finished (`on`) or fell.
    pub(crate) fn set_stakes(&mut self, x: i32, y: i32, on: bool) {
        if let Some(i) = index_in(self.side, x, y) {
            set_member(&mut self.stakes, i as u32, on);
        }
    }

    /// `owner`'s barricade tile at `(x, y)` was finished (`on`) or fell.
    pub(crate) fn set_cover(&mut self, x: i32, y: i32, owner: PlayerId, on: bool) {
        if let Some(i) = index_in(self.side, x, y) {
            set_member(&mut self.barricades, i as u32 * 8 + u32::from(owner), on);
        }
    }

    /// Whether `owner`'s regiment centred at `p` is behind cover: one of
    /// `owner`'s finished barricades within
    /// [`crate::fieldworks::COVER_TILES`] of its tile.
    pub fn sheltered(&self, owner: PlayerId, p: FxVec2) -> bool {
        if self.barricades.is_empty() {
            return false;
        }
        let reach = crate::fieldworks::COVER_TILES;
        let (x, y) = (p.x.floor_int(), p.y.floor_int());
        let (x0, x1) = ((x - reach).max(0), (x + reach).min(self.side - 1));
        (y - reach..=y + reach)
            .filter(|&row| row >= 0 && row < self.side)
            .any(|row| {
                let first = (row * self.side + x0) as u32 * 8;
                let last = (row * self.side + x1) as u32 * 8 + 7;
                let from = self.barricades.partition_point(|&k| k < first);
                self.barricades[from..]
                    .iter()
                    .take_while(|&&k| k <= last)
                    .any(|&k| k % 8 == u32::from(owner))
            })
    }

    /// The map's water line, in height units (0 with no water), before
    /// any flood.
    pub fn water_level(&self) -> u16 {
        self.water_level
    }

    /// Height units a flood has raised the water (0 with none).
    pub fn rise(&self) -> u16 {
        self.rise
    }

    /// Raise the water to `rise` height units above its line.
    pub(crate) fn set_rise(&mut self, rise: u16) {
        self.rise = rise;
    }

    /// Height units low water has dropped the water below its line (0
    /// with none).
    pub fn low(&self) -> u16 {
        self.low
    }

    /// Drop the water to `low` height units below its line.
    pub(crate) fn set_low(&mut self, low: u16) {
        self.low = low;
    }

    /// Where the water stands now, in height units: the map's line, raised
    /// by a flood or dropped by low water.
    pub fn water_line(&self) -> i32 {
        i32::from(self.water_level) + i32::from(self.rise) - i32::from(self.low)
    }

    /// The water's own level on map tile `i` (row by row), in height units,
    /// before any flood: the map's line, or the tile's own on highland
    /// water and its shores (docs/27 stage 5).
    pub fn level_of(&self, i: usize) -> u16 {
        match self.levels.get(i) {
            Some(&l) if l != 0 => l,
            _ => self.water_level,
        }
    }

    /// [`Terrain::level_of`] the tile `(x, y)`; the map's line off the map.
    pub fn tile_level(&self, x: i32, y: i32) -> u16 {
        index_in(self.tiles, x, y).map_or(self.water_level, |i| self.level_of(i))
    }

    /// Where the water stands now at `p`, in height units: its tile's own
    /// level, raised by a flood or dropped by low water as the map's line
    /// is.
    pub fn water_line_at(&self, p: FxVec2) -> i32 {
        self.water_line_on(p.x.floor_int(), p.y.floor_int())
    }

    /// [`Terrain::water_line_at`] tile (`x`, `y`).
    pub fn water_line_on(&self, x: i32, y: i32) -> i32 {
        i32::from(self.tile_level(x, y)) + i32::from(self.rise) - i32::from(self.low)
    }

    /// The map's edge in tiles, 0 on flat ground.
    pub(crate) fn edge(&self) -> i32 {
        self.tiles
    }

    /// How high the ground of a tile on the map stands, or its water where
    /// that is higher: `rise_at` of [`crate::lines`], for many tiles.
    pub(crate) fn rises(&self) -> impl Fn(i32, i32) -> i32 + '_ {
        let (height, levels, side) = (&self.height[..], &self.levels[..], self.tiles);
        let (own, up) = (
            !levels.is_empty(),
            i32::from(self.rise) - i32::from(self.low),
        );
        let line = i32::from(self.water_level);
        move |x, y| {
            let i = (y * side + x) as usize;
            let level = match own {
                true if levels[i] != 0 => i32::from(levels[i]),
                _ => line,
            };
            i32::from(height[i]).max(level + up)
        }
    }

    /// Whether any tile has water at its own level rather than the map's
    /// line.
    pub fn has_own_levels(&self) -> bool {
        !self.levels.is_empty()
    }

    /// Whether the tile `(x, y)`'s middle lies under its water's level
    /// but no deeper than `depth` height units below it.
    pub(crate) fn tile_within(&self, x: i32, y: i32, depth: u16) -> bool {
        self.tile_under_water(x, y)
            && index_in(self.tiles, x, y).is_some_and(|i| {
                u32::from(self.height[i]) + u32::from(depth) >= u32::from(self.level_of(i))
            })
    }

    /// How deep the tile `(x, y)`'s middle lies under its water's level,
    /// height units (0 on dry land).
    pub(crate) fn tile_depth(&self, x: i32, y: i32) -> u16 {
        index_in(self.tiles, x, y).map_or(0, |i| self.level_of(i).saturating_sub(self.height[i]))
    }

    /// Whether no tile beside `(x, y)` (side by side, on the map) is a
    /// cliff's rise from it: as the map has it, more than 1.2 tiles of
    /// height a tile.
    pub(crate) fn tile_gentle(&self, x: i32, y: i32) -> bool {
        const CLIFF: i32 = (HEIGHT_UNITS * 120 / 100) as i32;
        let Some(i) = index_in(self.tiles, x, y) else {
            return false;
        };
        let h = i32::from(self.height[i]);
        [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|&(dx, dy)| {
            index_in(self.tiles, x + dx, y + dy)
                .is_none_or(|n| (i32::from(self.height[n]) - h).abs() <= CLIFF)
        })
    }

    /// Whether the tile `(x, y)` lies under its water's level (before any
    /// flood); never off the map.
    pub(crate) fn tile_under_water(&self, x: i32, y: i32) -> bool {
        index_in(self.tiles, x, y).is_some_and(|i| self.height[i] < self.level_of(i))
    }

    /// How far tile `at` lies over the level of the water of tile `water`,
    /// height units; `None` off the map.
    pub(crate) fn over_water(&self, at: (i32, i32), water: (i32, i32)) -> Option<i32> {
        let i = index_in(self.tiles, at.0, at.1)?;
        let j = index_in(self.tiles, water.0, water.1)?;
        Some(i32::from(self.height[i]) - i32::from(self.level_of(j)))
    }

    /// Whether something at `from` fights downhill against something at `to`.
    pub fn downhill(&self, from: FxVec2, to: FxVec2) -> bool {
        self.tiles != 0 && self.height(from) - self.height(to) >= HIGH_GROUND
    }

    /// How far a regiment with `range` at `from` shoots at `to`.
    pub fn range(&self, range: Fx, from: FxVec2, to: FxVec2) -> Fx {
        if self.downhill(from, to) {
            Self::range_from_high_ground(range)
        } else {
            range
        }
    }

    /// Whether `to` is within `range` of a shooter at `from`, further
    /// downhill (see [`Terrain::range`]).
    pub fn in_range(&self, range: Fx, from: FxVec2, to: FxVec2) -> bool {
        let r = i64::from(self.range(range, from, to).raw());
        (to - from).length_sq_raw() <= (r * r) as u64
    }

    /// How far round a shooter with `range` a target could be on this
    /// ground: as far as high ground could carry, on a map with any.
    pub fn reach(&self, range: Fx) -> Fx {
        if self.is_flat() {
            range
        } else {
            Self::range_from_high_ground(range)
        }
    }

    /// The longest `range` can reach, from high ground.
    pub fn range_from_high_ground(range: Fx) -> Fx {
        Fx::from_raw((i64::from(range.raw()) * i64::from(DOWNHILL_RANGE_PERCENT) / 100) as i32)
    }

    /// Melee damage percent for a blow from `from` landing on `to`.
    pub fn melee_percent(&self, from: FxVec2, to: FxVec2) -> u64 {
        let mut percent = 100;
        if self.downhill(from, to) {
            percent = percent * DOWNHILL_MELEE_PERCENT / 100;
        }
        if self.wet(to) {
            percent = percent * WADING_DAMAGE_PERCENT / 100;
        }
        percent
    }

    /// `step` slowed by the ground at `p` for troops of `mass` going along
    /// `heading` (a unit vector, or zero): water, woods, soft ground and
    /// the climb.
    pub fn going(&self, step: Fx, p: FxVec2, heading: FxVec2, mass: Mass) -> Fx {
        let all = |on: bool| if on { BLOCK_POINTS } else { 0 };
        let woods = all(self.cover(p) == Cover::Wood);
        self.going_under(step, p, heading, mass, woods, all(self.soft(p)))
    }

    /// [`Terrain::going`] for a block of soldiers `size` (width, depth)
    /// facing `facing` round `p`: trees and soft ground slow it by the
    /// share of the block on them (its middle and four corners), not by
    /// its middle alone, so a block marching along a wood's edge with a
    /// flank in the trees is slowed for that flank, and one entering a
    /// wood slows as its ranks go in. Water, the climb and stakes are the
    /// ground at its middle.
    pub fn block_going(
        &self,
        step: Fx,
        p: FxVec2,
        heading: FxVec2,
        mass: Mass,
        facing: Angle,
        size: (Fx, Fx),
    ) -> Fx {
        let (wooded, soft) = (self.has_cover(), self.may_be_soft());
        if !wooded && !soft {
            return self.going_under(step, p, heading, mass, 0, 0);
        }
        let mut under = [0; 2];
        let mut last = None;
        let mut here = [false; 2];
        for q in block_points(p, facing, size) {
            // Points on the same tile as the one before are that tile.
            let tile = (q.x.floor_int(), q.y.floor_int());
            if last != Some(tile) {
                last = Some(tile);
                here = [wooded && self.cover(q) == Cover::Wood, soft && self.soft(q)];
            }
            for k in 0..2 {
                under[k] += i32::from(here[k]);
            }
        }
        self.going_under(step, p, heading, mass, under[0], under[1])
    }

    /// How many of [`BLOCK_POINTS`] points of a block `size` (width,
    /// depth) facing `facing` round `p` stand in woods (see
    /// [`Terrain::block_going`]): what slows it there, and how far its
    /// ranks loosen on screen.
    pub fn under_trees(&self, p: FxVec2, facing: Angle, size: (Fx, Fx)) -> i32 {
        if !self.has_cover() {
            return 0;
        }
        block_points(p, facing, size)
            .iter()
            .filter(|&&q| self.cover(q) == Cover::Wood)
            .count() as i32
    }

    /// [`Terrain::going`] with `woods` of a block's [`BLOCK_POINTS`]
    /// points in woods and `soft` on soft ground.
    fn going_under(
        &self,
        step: Fx,
        p: FxVec2,
        heading: FxVec2,
        mass: Mass,
        woods: i32,
        soft: i32,
    ) -> Fx {
        let heavy = mass == Mass::Heavy;
        let water = self.water_at(p);
        let wet = water.is_some();
        let wading = match water {
            Some(rise) if self.deep_at(p, rise) => WADING_SPEED_PERCENT * DEEP_WADING_PERCENT / 100,
            Some(_) => WADING_SPEED_PERCENT,
            None => 100,
        };
        // A share of the block at `slow`, the rest at full pace, rounded
        // to the nearest percent.
        let share = |slow: i32, on: i32| {
            (slow * on + 100 * (BLOCK_POINTS - on) + BLOCK_POINTS / 2) / BLOCK_POINTS
        };
        let woods = if heavy {
            share(WOODS_HEAVY_SPEED_PERCENT, woods)
        } else {
            share(WOODS_SPEED_PERCENT, woods)
        };
        let soft = if heavy {
            share(SOFT_HEAVY_SPEED_PERCENT, soft)
        } else {
            share(SOFT_SPEED_PERCENT, soft)
        };
        let climb = self.climb_percent(p, heading);
        let stakes = if self.staked(p) {
            crate::fieldworks::STAKE_PACE_PERCENT
        } else {
            100
        };
        let current = if wet {
            self.current_percent(p, heading)
        } else {
            100
        };
        let percents = [wading, woods, soft, climb, stakes, current];
        if percents == [100; 6] {
            return step;
        }
        let raw =
            (percents.iter()).fold(i64::from(step.raw()), |raw, &pc| raw * i64::from(pc) / 100);
        Fx::from_raw((raw as i32).max(1))
    }

    /// Percent of a volley's arrows that get through the trees, loosed from
    /// `from` at `aim`.
    pub fn through_trees(&self, from: FxVec2, aim: FxVec2) -> u64 {
        let through = |p| {
            if self.cover(p) == Cover::Wood {
                100 - TREES_CATCH_PERCENT
            } else {
                100
            }
        };
        through(from) * through(aim) / 100
    }
}

/// Put `key` in the sorted set `set` (`on`) or take it out.
pub(crate) fn set_member<T: Ord>(set: &mut Vec<T>, key: T, on: bool) {
    match (set.binary_search(&key), on) {
        (Err(at), true) => set.insert(at, key),
        (Ok(at), false) => {
            set.remove(at);
        }
        _ => {}
    }
}

#[cfg(test)]
mod cleared_log_tests {
    use alloc::vec;

    use super::*;

    #[test]
    fn cleared_since_tracks_tiles_isolates_clones_and_handles_overflow() {
        let side = 32u32;
        let cover = vec![Cover::Wood as u8; (side * side) as usize];
        let mut t = Terrain::new(
            &Ground {
                cover: &cover,
                ..Ground::FLAT
            },
            side,
        );
        let mut out = Vec::new();
        let c0 = t.changes();
        let s0 = t.cleared_count();
        assert_eq!(t.cleared_since(c0, s0, &mut out), Some(0));
        assert!(out.is_empty());

        // Clone before clearing: mutating one snapshot must not affect the other.
        let mut clone = t.clone();
        assert_eq!(t.clear(3, 4), Some(Growth::Woods));
        assert_eq!(t.clear(10, 12), Some(Growth::Woods));
        assert_eq!(clone.cleared_count(), 0);
        assert_eq!(clone.changes(), c0);

        let s1 = t.cleared_since(c0, s0, &mut out).expect("in ring");
        assert_eq!(s1, 2);
        assert_eq!(out, vec![(3, 4), (10, 12)]);

        // Diverged clone clears a different tile: its (changes, seq) must not
        // match `t`'s timeline.
        assert_eq!(clone.clear(1, 1), Some(Growth::Woods));
        assert_eq!(
            t.cleared_since(clone.changes(), clone.cleared_count(), &mut out),
            None
        );

        // Overflowing the bounded ring buffer safely returns None.
        let c_before = t.changes();
        let s_before = t.cleared_count();
        let mut cleared = 0usize;
        for y in 0..side as i32 {
            for x in 0..side as i32 {
                if cleared > CLEARED_LOG_CAP {
                    break;
                }
                if t.clear(x, y).is_some() {
                    cleared += 1;
                }
            }
        }
        assert!(cleared > CLEARED_LOG_CAP);
        assert_eq!(t.cleared_since(c_before, s_before, &mut out), None);

        // Recent clears after wrap-around still work.
        let c_recent = t.changes();
        let s_recent = t.cleared_count();
        assert_eq!(t.clear(31, 31), Some(Growth::Woods));
        let s_after = t
            .cleared_since(c_recent, s_recent, &mut out)
            .expect("recent after wrap");
        assert_eq!(s_after, s_recent + 1);
        assert_eq!(out, vec![(31, 31)]);
    }
}
