//! The ground as a mind knows it: worked out once when the match loads,
//! from the same walkable-ground grid the simulation routes on, and the
//! map's heights when the game has them.
//!
//! It answers "can a regiment stand here?", "is this blocked?", "is this
//! water?", "how high is it?" and "is it wooded?". What a battle line makes
//! of those (flank anchors, high ground, fords) is worked out in
//! [`crate::ground`]; where to hide, in the Captain's ambush plans.

use gc_sim::nav::{BLOCKED, CELLS_PER_TILE, CLEARANCE, FORD, OPEN};
use gc_sim::{Cover, Growth};
use glam::Vec2;
use std::sync::OnceLock;

use crate::grounds::Grounds;
pub use crate::grounds::Piece;

/// The eight steps from a tile to its neighbours.
const STEPS: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

/// How high above the ground a man's eyes are, in tiles.
const EYES: f32 = gc_sim::lines::EYES as f32 / gc_sim::terrain::HEIGHT_UNITS as f32;

#[derive(Clone)]
pub struct Terrain {
    map_tiles: u32,
    /// Cells per side; zero on an open plane.
    side: i32,
    cost: Vec<u8>,
    /// Chessboard distance from each cell to blocked ground, as the sim
    /// measures it: a regiment's centre needs [`CLEARANCE`]. Only whether
    /// it reaches [`CLEARANCE`] is read, so near cleared thicket it is kept
    /// only that far (see [`Terrain::follow`]).
    clear: Vec<u8>,
    /// Ground height at each tile's centre, tiles, row by row; empty when
    /// the map has no heights (tests' open planes).
    height: Vec<f32>,
    /// See [`Terrain::hilly`].
    hilly: bool,
    /// Ground lower than this is under water: deep water is blocked, the
    /// rest is a ford.
    water_level: f32,
    /// The water's own level on each tile, in tiles, where the map has
    /// highland water (docs/27 stage 5); empty: `water_level` everywhere.
    water_levels: Vec<f32>,
    /// Woods and tall grass per tile, row by row, as `gc_sim::Ground::cover`;
    /// empty when the map has none.
    cover: Vec<u8>,
    /// What grows on each tile, row by row, as `gc_sim::Ground::growth`;
    /// empty when the map has none. Thicket is blocked in `cost`.
    growth: Vec<u8>,
    /// Number of tiles currently growing thicket (`Growth::Thicket`),
    /// so [`Terrain::thicket_on_way_with`] can skip empty maps in O(1).
    thicket_count: u32,
    /// The ground's costs as they are under the thicket, for when it is
    /// cleared; empty when the map has none.
    under: Vec<u8>,
    /// The simulation's ground digest when the minds last looked
    /// (`gc_sim::Terrain::changes`).
    seen: u64,
    /// Which tiles are soft underfoot, row by row: bog, mud the rain has
    /// soaked and rubble. Empty before the first look.
    soft: Vec<bool>,
    /// The tiles of rubble among them, as the minds last read them.
    rubble: Vec<usize>,
    /// The simulation's soaked count and rubble moves when the minds last
    /// read the soft tiles (`gc_sim::Terrain::soaked`, `rubble_moves`);
    /// `None` before the first look.
    soaked: Option<(u32, u32)>,
    /// The water is frozen over (`gc_sim::Terrain::frozen`): fords and
    /// shallows are dry ground till the thaw; deep water stays blocked.
    frozen: bool,
    /// The water as the minds last read it (see [`Terrain::read_water`]).
    water: Water,
    /// The tiles the water shuts and opens (fords and summer fords), with
    /// their cells' costs as the match began; empty till it first does.
    wet_tiles: Vec<WetTile>,
    /// The ford tiles the water has shut, as (column, row).
    shut: Vec<(i32, i32)>,
    /// Which ground is joined to which, once something asks and until
    /// `cost` changes.
    grounds: OnceLock<Grounds>,
}

/// What the rivers are doing, as far as where a mind may wade goes
/// (docs/38-living-waterways.md, stage 4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Water {
    /// Every ford is out: a flood or the spring melt has shut them, or
    /// the water is rising (or still high) towards it.
    pub keep_off: bool,
    /// The summer fords are open.
    pub summer: bool,
    /// Fords a flash flood is coming down on, or a river has shut: how
    /// many times that list has changed (see
    /// `gc_sim::rivers::Rivers::threats`), or `None` with none.
    pub wave: Option<u32>,
    /// Which deep river beds the low water below a dam has bared, to be
    /// waded (see `gc_sim::rivers::Rivers::bared_stamp`): 0 with none.
    pub bared: u64,
    /// The deep rivers' ice bears foot (docs/39, section 13), and which
    /// holes heavies have broken in it: 0 while it doesn't.
    pub ice: u64,
}

/// What thick `ice` looks like now, as a number that changes with its holes:
/// 0 while it bears nobody.
fn ice_stamp(ice: &gc_sim::ice::Ice) -> u64 {
    if !ice.thick() {
        return 0;
    }
    ice.holes().fold(1, |h: u64, (x, y)| {
        (h.wrapping_mul(0x100_0000_01b3)).wrapping_add((x as u64) << 32 | y as u64 | 1 << 63)
    })
}

impl Water {
    /// The rivers of `world` now (cheap: read every tick).
    pub fn of(world: &gc_sim::World) -> Water {
        let flood = world.flood();
        Water {
            keep_off: flood.closed() || world.terrain().rise() >= gc_sim::flood::FLOOD_RISE / 2,
            summer: flood.exposed(),
            wave: {
                let rivers = flood.rivers();
                (!rivers.threatened().is_empty()).then(|| rivers.threats())
            },
            bared: flood.rivers().bared_stamp(),
            ice: ice_stamp(flood.ice()),
        }
    }
}

/// Cells a tile has.
const TILE_CELLS: usize = (CELLS_PER_TILE * CELLS_PER_TILE) as usize;

/// A tile the water shuts and opens.
#[derive(Clone, Debug)]
struct WetTile {
    /// Row by row.
    t: usize,
    /// A ford (some of it walkable as the map began), a summer ford (some
    /// of it deep), or both. (Neither: deep river a dam or the frost has
    /// opened at least once.)
    ford: bool,
    shallow: bool,
    /// Deep river that foot can cross now: a dam above has bared its bed,
    /// or it is frozen thick.
    bare: bool,
    /// The water is shutting it, or about to.
    out: bool,
    /// Its cells' costs as the match began, row by row.
    base: [u8; TILE_CELLS],
}

/// Reusable workspace for [`Terrain::thicket_on_way_with`], so repeated
/// searches avoid allocating or filling full-map vectors.
#[derive(Clone, Debug, Default)]
pub struct ThicketScratch {
    stamp: u32,
    seen: Vec<u32>,
    best: Vec<u32>,
    came: Vec<u32>,
    todo: std::collections::BinaryHeap<std::cmp::Reverse<(u32, usize)>>,
    corridor_stamp: u32,
    corridor: Vec<u32>,
    coarse_cost_stamp: u32,
    coarse_seen: Vec<u32>,
    coarse_cost: Vec<u32>,
}

impl ThicketScratch {
    /// Prepare the A* tables for `len` nodes and return the new generation.
    fn prepare(&mut self, len: usize) -> u32 {
        if self.seen.len() < len {
            self.seen.resize(len, 0);
            self.best.resize(len, 0);
            self.came.resize(len, 0);
        }
        self.todo.clear();
        if self.stamp == u32::MAX {
            self.seen.fill(0);
            self.stamp = 1;
        } else {
            self.stamp += 1;
        }
        self.stamp
    }

    /// Prepare the coarse active-corridor mask for `len` blocks.
    fn prepare_corridor(&mut self, len: usize) -> u32 {
        if self.corridor.len() < len {
            self.corridor.resize(len, 0);
        }
        if self.corridor_stamp == u32::MAX {
            self.corridor.fill(0);
            self.corridor_stamp = 1;
        } else {
            self.corridor_stamp += 1;
        }
        self.corridor_stamp
    }

    /// Prepare the lazy coarse-block cost cache for `len` blocks.
    fn prepare_coarse_cost(&mut self, len: usize) -> u32 {
        if self.coarse_seen.len() < len {
            self.coarse_seen.resize(len, 0);
            self.coarse_cost.resize(len, 0);
        }
        if self.coarse_cost_stamp == u32::MAX {
            self.coarse_seen.fill(0);
            self.coarse_cost_stamp = 1;
        } else {
            self.coarse_cost_stamp += 1;
        }
        self.coarse_cost_stamp
    }
}

/// What changes which tiles are soft: the rain's soaking and rubble.
fn soft_stamp(ground: &gc_sim::Terrain) -> (u32, u32) {
    (ground.soaked(), ground.rubble_moves())
}

/// A tile no way crosses (see [`Terrain::cheapest`]).
const NO_WAY: u32 = u32::MAX;
/// How many tiles of open ground it goes round rather than cross one it
/// shuns (see [`Terrain::way_round`]).
const SHUNNED: u32 = 12;

impl Terrain {
    /// An open plane `map_tiles` across (zero: unbounded), as tests use.
    pub fn open(map_tiles: u32) -> Terrain {
        Terrain {
            map_tiles,
            side: 0,
            cost: Vec::new(),
            clear: Vec::new(),
            height: Vec::new(),
            hilly: false,
            water_level: f32::MIN,
            water_levels: Vec::new(),
            cover: Vec::new(),
            growth: Vec::new(),
            thicket_count: 0,
            under: Vec::new(),
            seen: 0,
            soft: Vec::new(),
            rubble: Vec::new(),
            soaked: None,
            frozen: false,
            water: Water::default(),
            wet_tiles: Vec::new(),
            shut: Vec::new(),
            grounds: OnceLock::new(),
        }
    }

    /// From the match's nav costs (`MatchSetup::nav`); empty means open.
    pub fn new(nav: &[u8], map_tiles: u32) -> Terrain {
        let side = map_tiles as i32 * CELLS_PER_TILE;
        if nav.is_empty() || nav.len() != (side * side) as usize {
            return Terrain::open(map_tiles);
        }
        let mut t = Terrain {
            map_tiles,
            side,
            cost: nav.to_vec(),
            clear: vec![0; nav.len()],
            height: Vec::new(),
            hilly: false,
            water_level: f32::MIN,
            water_levels: Vec::new(),
            cover: Vec::new(),
            growth: Vec::new(),
            thicket_count: 0,
            under: Vec::new(),
            seen: 0,
            soft: Vec::new(),
            rubble: Vec::new(),
            soaked: None,
            frozen: false,
            water: Water::default(),
            wet_tiles: Vec::new(),
            shut: Vec::new(),
            grounds: OnceLock::new(),
        };
        t.measure_clearance();
        t
    }

    /// Add the map's heights: `heights` has one per tile, row by row, taken
    /// at each tile's centre, in tiles; ground below `water_level` is water.
    /// Ignored if there isn't one per tile.
    pub fn with_heights(mut self, heights: Vec<f32>, water_level: f32) -> Terrain {
        let n = self.map_tiles as usize;
        if heights.len() == n * n && n > 0 {
            let (lo, hi) =
                (heights.iter()).fold((f32::MAX, f32::MIN), |(lo, hi), &h| (lo.min(h), hi.max(h)));
            self.hilly = hi - lo > 2.0 * EYES;
            self.height = heights;
            self.water_level = water_level;
        }
        self
    }

    /// Count the fords on `tiles` (x, y) shut, as rising water would (see
    /// [`Terrain::ford_shut_near`]).
    #[cfg(test)]
    pub(crate) fn with_shut(mut self, tiles: Vec<(i32, i32)>) -> Terrain {
        self.shut = tiles;
        self
    }

    /// Add the water's own level on each tile, in tiles, row by row (see
    /// `gc_sim::Ground::water_levels`): ground below a tile's level is
    /// water. Ignored if there isn't one per tile.
    pub fn with_water_levels(mut self, levels: Vec<f32>) -> Terrain {
        let n = self.map_tiles as usize;
        if levels.len() == n * n && n > 0 {
            self.water_levels = levels;
        }
        self
    }

    /// The water's level at `p`, in tiles: its tile's own, or the map's.
    pub fn water_level_at(&self, p: Vec2) -> f32 {
        let n = self.map_tiles as i32;
        let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
        if self.water_levels.is_empty() || !(0..n).contains(&x) || !(0..n).contains(&y) {
            return self.water_level;
        }
        self.water_levels[(y * n + x) as usize]
    }

    /// Add the map's woods and tall grass, one byte per tile as the
    /// simulation has them (`gc_sim::Ground::cover`). Ignored if there isn't
    /// one per tile.
    pub fn with_cover(mut self, cover: Vec<u8>) -> Terrain {
        let n = self.map_tiles as usize;
        if cover.len() == n * n && n > 0 {
            // Until told otherwise, woods grow where the cover is woods, as
            // the simulation has it (so clearing them is followed too).
            if self.growth.is_empty() {
                self.growth = (cover.iter())
                    .map(|&c| match Cover::from_u8(c) {
                        Cover::Wood => Growth::Woods as u8,
                        _ => Growth::Open as u8,
                    })
                    .collect();
            }
            self.cover = cover;
        }
        self
    }

    /// Add what grows on each tile, one byte per tile as the simulation has
    /// it (`gc_sim::Ground::growth`): thicket is blocked, as no regiment
    /// marches through it, until it is cleared (see [`Terrain::follow`]).
    /// Ignored if there isn't one per tile, or on an open plane.
    pub fn with_growth(mut self, growth: Vec<u8>) -> Terrain {
        let n = self.map_tiles as usize;
        if growth.len() != n * n || n == 0 || self.side == 0 {
            return self;
        }
        // Read as the simulation reads it: anything unknown grows nothing.
        let growth: Vec<u8> = growth.iter().map(|&g| Growth::from_u8(g) as u8).collect();
        let thicket = |g: &u8| *g == Growth::Thicket as u8;
        let mut count = 0u32;
        for (t, g) in growth.iter().enumerate() {
            if thicket(g) {
                if count == 0 {
                    self.under.clone_from(&self.cost);
                }
                self.set_tile(t, BLOCKED);
                count += 1;
            }
        }
        if count > 0 {
            self.remeasure();
        }
        self.thicket_count = count;
        self.growth = growth;
        self
    }

    /// Catch up with the simulation's ground, if it has changed since the
    /// last look: cleared tiles lose their cover, and cleared thicket can
    /// be walked again. Tiles gone soft or firm underfoot are read again
    /// too (see [`Terrain::read_soft`]).
    pub fn follow(&mut self, ground: &gc_sim::Terrain) {
        self.frozen = ground.frozen();
        self.read_soft(ground);
        if self.seen == ground.changes() {
            return;
        }
        self.seen = ground.changes();
        let n = self.map_tiles as i32;
        for t in 0..self.growth.len() {
            let was = self.growth[t];
            if was == Growth::Open as u8 {
                continue;
            }
            let now = ground.growth(t as i32 % n, t as i32 / n) as u8;
            if now == was {
                continue;
            }
            self.growth[t] = now;
            if let Some(c) = self.cover.get_mut(t) {
                *c = Cover::Open as u8;
            }
            if was == Growth::Thicket as u8 {
                self.thicket_count = self.thicket_count.saturating_sub(1);
                if !self.under.is_empty() {
                    self.restore_tile(t);
                    if let Some(i) = self.wet_tiles.iter().position(|w| w.t == t) {
                        self.wet_tile(i);
                    }
                }
            } else if now == Growth::Thicket as u8 {
                self.thicket_count += 1;
            }
        }
    }

    /// The rivers as the minds last read them.
    pub fn seen_water(&self) -> Water {
        self.water
    }

    /// Read the rivers of `world`, which are now `water`: fords out of
    /// the water's reach are blocked, and open summer fords can be waded,
    /// as the simulation routes. A mind then neither plans to wade nor
    /// waits for an enemy to wade where the water has shut, or is about to.
    pub fn read_water(&mut self, world: &gc_sim::World, water: Water) {
        let flood = world.flood();
        let fords: Vec<_> = flood.fords().collect();
        let shallows: Vec<_> = flood.shallows().collect();
        // The deep river foot can cross: beds bared below a dam, and thick
        // ice (both listed row by row).
        let row_first = |(x, y): (i32, i32)| (y, x);
        let mut bare: Vec<_> = flood.rivers().bared_tiles().map(row_first).collect();
        if flood.ice().thick() {
            let ice = flood.ice();
            bare.extend(ice.tiles().filter(|&(x, y)| ice.bears(x, y)).map(row_first));
            bare.sort_unstable();
            bare.dedup();
        }
        let wave = flood.rivers().threatened();
        self.set_water(water, &fords, &shallows, wave, &bare);
    }

    /// The water now `water`, over the `fords` and summer fords
    /// (`shallows`), as (column, row), with a flash flood shutting the
    /// `wave` tiles, and the deep river on the `bare` tiles crossed on foot
    /// (both as (row, column), sorted).
    fn set_water(
        &mut self,
        water: Water,
        fords: &[(i32, i32)],
        shallows: &[(i32, i32)],
        wave: &[(i32, i32)],
        bare: &[(i32, i32)],
    ) {
        let was = core::mem::replace(&mut self.water, water);
        if was == water || self.side == 0 {
            return;
        }
        let n = self.map_tiles as i32;
        if self.wet_tiles.is_empty() {
            self.find_wet_tiles(fords, shallows);
        }
        self.add_bare_tiles(bare);
        self.shut.clear();
        for i in 0..self.wet_tiles.len() {
            let w = &mut self.wet_tiles[i];
            let (x, y) = (w.t as i32 % n, w.t as i32 / n);
            w.out = water.keep_off || wave.binary_search(&(y, x)).is_ok();
            // A summer ford going deep again shuts as surely as a flood.
            let ends = w.shallow && was.summer && !water.summer;
            // So does a bared bed the water comes back over, and ice that
            // breaks.
            let bared = core::mem::replace(&mut w.bare, bare.binary_search(&(y, x)).is_ok());
            if (w.out && (w.ford || water.summer)) || ends || (bared && !w.bare) {
                self.shut.push((x, y));
            }
            self.wet_tile(i);
        }
    }

    /// The fords and summer fords, with their cells as the match began
    /// (under any thicket).
    fn find_wet_tiles(&mut self, fords: &[(i32, i32)], shallows: &[(i32, i32)]) {
        let n = self.map_tiles as i32;
        let mut tiles: Vec<(usize, bool)> = fords
            .iter()
            .map(|&(x, y)| ((y * n + x) as usize, true))
            .collect();
        tiles.extend(shallows.iter().map(|&(x, y)| ((y * n + x) as usize, false)));
        tiles.sort_unstable();
        let begun = if self.under.is_empty() {
            &self.cost
        } else {
            &self.under
        };
        let mut wet: Vec<WetTile> = Vec::new();
        for (t, ford) in tiles {
            if let Some(w) = wet.last_mut().filter(|w| w.t == t) {
                w.ford |= ford;
                w.shallow |= !ford;
                continue;
            }
            wet.push(WetTile {
                t,
                ford,
                shallow: !ford,
                bare: false,
                out: false,
                base: self.tile_costs(begun, t),
            });
        }
        self.wet_tiles = wet;
    }

    /// The costs `cells` (one a cell of the map) has on tile `t`.
    fn tile_costs(&self, cells: &[u8], t: usize) -> [u8; TILE_CELLS] {
        let ((x, y), side) = (self.tile_cell(t), self.side);
        core::array::from_fn(|k| {
            let (cx, cy) = (x + k as i32 % CELLS_PER_TILE, y + k as i32 / CELLS_PER_TILE);
            cells[(cy * side + cx) as usize]
        })
    }

    /// Put the deep river tiles `bare` (as (row, column)) among the wet
    /// ones, those not there yet: their cells are still as the match began,
    /// for nothing else changes deep water.
    fn add_bare_tiles(&mut self, bare: &[(i32, i32)]) {
        let n = self.map_tiles as i32;
        let new: Vec<usize> = (bare.iter())
            .map(|&(y, x)| (y * n + x) as usize)
            .filter(|&t| self.wet_tiles.binary_search_by_key(&t, |w| w.t).is_err())
            .collect();
        for t in new {
            self.wet_tiles.push(WetTile {
                t,
                ford: false,
                shallow: false,
                bare: false,
                out: false,
                base: self.tile_costs(&self.cost, t),
            });
        }
        self.wet_tiles.sort_by_key(|w| w.t);
    }

    /// Wet tile `i`'s cells as the water has them, and the clearance round
    /// it if any changed: walkable cells of a ford out of the water's reach
    /// are blocked, and deep cells of an open summer ford, of a bed a dam
    /// has bared or under thick ice can be crossed.
    /// Thicket still standing is left blocked.
    fn wet_tile(&mut self, i: usize) {
        let w = &self.wet_tiles[i];
        if self.growth.get(w.t) == Some(&(Growth::Thicket as u8)) {
            return;
        }
        // (A bared bed the river comes back over is no longer listed bare.)
        let open_deep = w.bare || w.shallow && self.water.summer && !w.out;
        let ((x, y), side) = (self.tile_cell(w.t), self.side);
        let mut changed = false;
        for (k, &b) in w.base.iter().enumerate() {
            let cost = match b {
                BLOCKED if open_deep => FORD,
                BLOCKED => BLOCKED,
                _ if w.ford && w.out => BLOCKED,
                b => b,
            };
            let (cx, cy) = (x + k as i32 % CELLS_PER_TILE, y + k as i32 / CELLS_PER_TILE);
            let c = &mut self.cost[(cy * side + cx) as usize];
            changed |= *c != cost;
            *c = cost;
        }
        if changed {
            self.grounds.take();
            self.reclear(w.t);
        }
    }

    /// Whether the water has shut a ford within `reach` tiles of `p`.
    pub fn ford_shut_near(&self, p: Vec2, reach: f32) -> bool {
        let r2 = reach * reach;
        self.shut
            .iter()
            .any(|&(x, y)| Vec2::new(x as f32 + 0.5, y as f32 + 0.5).distance_squared(p) <= r2)
    }

    /// Whether the minds' ground lags the simulation's.
    pub fn stale(&self, ground: &gc_sim::Terrain) -> bool {
        (!self.growth.is_empty() && self.seen != ground.changes())
            || self.soaked != Some(soft_stamp(ground))
            || self.frozen != ground.frozen()
    }

    /// Read which tiles are soft from the simulation's ground: all of them
    /// at first (some 5 ms on a Large map), then only those the rain has
    /// soaked, or let dry, since the last look, and those that were rubble
    /// then or are now.
    fn read_soft(&mut self, ground: &gc_sim::Terrain) {
        let now = soft_stamp(ground);
        let n = self.map_tiles as i32;
        let soft = |t: usize| {
            let (x, y) = (t as i32 % n, t as i32 / n);
            ground.soft(crate::perception::to_fx_vec(Vec2::new(
                x as f32 + 0.5,
                y as f32 + 0.5,
            )))
        };
        let rubble = || ground.rubble().iter().map(|&(t, _)| t as usize).collect();
        let Some((before, moves)) = self.soaked.replace(now) else {
            self.rubble = rubble();
            self.soft = (0..(n * n) as usize).map(soft).collect();
            return;
        };
        let (from, to) = (before.min(now.0) as usize, before.max(now.0) as usize);
        let mut moved: Vec<usize> = (ground.soak_order().take(to).skip(from))
            .map(|(x, y)| (y * n + x) as usize)
            .collect();
        if moves != now.1 {
            moved.append(&mut self.rubble);
            self.rubble = rubble();
            moved.extend(&self.rubble);
        }
        for t in moved {
            self.soft[t] = soft(t);
        }
    }

    /// The first cell of tile `t`, as (column, row).
    fn tile_cell(&self, t: usize) -> (i32, i32) {
        let n = self.map_tiles as usize;
        (
            (t % n) as i32 * CELLS_PER_TILE,
            (t / n) as i32 * CELLS_PER_TILE,
        )
    }

    fn set_tile(&mut self, t: usize, cost: u8) {
        self.grounds.take();
        let ((x, y), side) = (self.tile_cell(t), self.side);
        for cy in y..y + CELLS_PER_TILE {
            let row = (cy * side + x) as usize;
            self.cost[row..row + CELLS_PER_TILE as usize].fill(cost);
        }
    }

    /// Tile `t`'s ground as it is under the thicket, and the clearance
    /// [`CLEARANCE`] cells round it, which is all that can change.
    fn restore_tile(&mut self, t: usize) {
        self.grounds.take();
        let ((x, y), side) = (self.tile_cell(t), self.side);
        for cy in y..y + CELLS_PER_TILE {
            let row = (cy * side + x) as usize..(cy * side + x + CELLS_PER_TILE) as usize;
            self.cost[row.clone()].copy_from_slice(&self.under[row]);
        }
        self.reclear(t);
    }

    /// The clearance of the cells within [`CLEARANCE`] of tile `t`, which
    /// is all a change to its ground can change.
    fn reclear(&mut self, t: usize) {
        let ((x, y), side) = (self.tile_cell(t), self.side);
        let reach = i32::from(CLEARANCE);
        for cy in (y - reach).max(0)..(y + CELLS_PER_TILE + reach).min(side) {
            for cx in (x - reach).max(0)..(x + CELLS_PER_TILE + reach).min(side) {
                self.clear[(cy * side + cx) as usize] = self.clearance_at(cx, cy);
            }
        }
    }

    /// The clearance of cell `(x, y)`, up to [`CLEARANCE`]: 0 on blocked
    /// ground, else how far blocked ground or the map's edge is.
    fn clearance_at(&self, x: i32, y: i32) -> u8 {
        let side = self.side;
        let blocked = |cx: i32, cy: i32| {
            cx < 0
                || cy < 0
                || cx >= side
                || cy >= side
                || self.cost[(cy * side + cx) as usize] == BLOCKED
        };
        if blocked(x, y) {
            return 0;
        }
        (1..=i32::from(CLEARANCE))
            .find(|&r| {
                (-r..=r).any(|d| {
                    blocked(x + d, y - r)
                        || blocked(x + d, y + r)
                        || blocked(x - r, y + d)
                        || blocked(x + r, y + d)
                })
            })
            .map_or(CLEARANCE, |r| r as u8)
    }

    /// Measure every cell's clearance afresh.
    fn remeasure(&mut self) {
        self.clear.fill(0);
        self.measure_clearance();
    }

    /// Whether the map has woods or tall grass anywhere.
    pub fn has_cover(&self) -> bool {
        !self.cover.is_empty()
    }

    /// The cover at `p`: open off the map and where the map has none.
    pub fn cover(&self, p: Vec2) -> Cover {
        let n = self.map_tiles as i32;
        if self.cover.is_empty() || p.x < 0.0 || p.y < 0.0 {
            return Cover::Open;
        }
        let (x, y) = (p.x as i32, p.y as i32);
        if x >= n || y >= n {
            return Cover::Open;
        }
        Cover::from_u8(self.cover[(y * n + x) as usize])
    }

    /// Ground height at `p`, tiles (0 where the map has none).
    pub fn height(&self, p: Vec2) -> f32 {
        if self.height.is_empty() {
            return 0.0;
        }
        let n = self.map_tiles as i32;
        let x = (p.x.floor() as i32).clamp(0, n - 1);
        let y = (p.y.floor() as i32).clamp(0, n - 1);
        self.height[(y * n + x) as usize]
    }

    /// Whether the ground rises and falls enough to hide anyone.
    pub fn hilly(&self) -> bool {
        self.hilly
    }

    /// Whether a hill stands between those at `a` and `b`, each with its
    /// eyes so high above the ground (height units), so that neither sees
    /// the other: the simulation's rule (`gc_sim::lines`), by the
    /// minds' heights and without its trees.
    pub fn hill_between(&self, (a, ea): (Vec2, i32), (b, eb): (Vec2, i32)) -> bool {
        if self.height.is_empty() {
            return false;
        }
        let rise = |p: Vec2| self.height(p).max(self.water_level_at(p));
        let eyes = |e: i32| e as f32 / gc_sim::terrain::HEIGHT_UNITS as f32;
        let (za, zb) = (rise(a) + eyes(ea), rise(b) + eyes(eb));
        let n = a.distance(b).min(64.0) as i32;
        (1..n).any(|k| {
            let t = k as f32 / n as f32;
            rise(a.lerp(b, t)) > za + (zb - za) * t
        })
    }

    /// Whether `p` is off the map or on ground no regiment crosses (a cliff
    /// or deep water).
    pub fn blocked(&self, p: Vec2) -> bool {
        !self.inside(p, 0.0) || self.cell(p).is_some_and(|c| self.cost[c] == BLOCKED)
    }

    /// Whether `p` is under water, deep or not; frozen over, only deep
    /// water counts (the ice on the fords is walked as dry ground).
    pub fn water(&self, p: Vec2) -> bool {
        !self.height.is_empty()
            && self.height(p) < self.water_level_at(p)
            && !(self.frozen && !self.blocked(p))
    }

    /// Whether `p` is soft underfoot: bog, or mud the rain has soaked (slow
    /// going, and no charges out of it or into it).
    pub fn soft(&self, p: Vec2) -> bool {
        let n = self.map_tiles as i32;
        let (x, y) = (p.x.floor() as i32, p.y.floor() as i32);
        !self.soft.is_empty()
            && (0..n).contains(&x)
            && (0..n).contains(&y)
            && self.soft[(y * n + x) as usize]
    }

    /// Whether `p` is water a regiment can wade: a ford or shallows.
    pub fn wet(&self, p: Vec2) -> bool {
        self.water(p) && !self.blocked(p)
    }

    pub fn map_tiles(&self) -> u32 {
        self.map_tiles
    }

    fn cell(&self, p: Vec2) -> Option<usize> {
        if self.side == 0 {
            return None;
        }
        let x = (p.x * CELLS_PER_TILE as f32).floor() as i32;
        let y = (p.y * CELLS_PER_TILE as f32).floor() as i32;
        let (x, y) = (x.clamp(0, self.side - 1), y.clamp(0, self.side - 1));
        Some((y * self.side + x) as usize)
    }

    /// Whether water (or cliffs) cut the open ground nearest `home` off
    /// from that nearest every one of `others` (each within a few tiles),
    /// the ground's own way (buildings aside): reaching any of them needs
    /// a bridge. Never on an open plane.
    pub fn cut_off(&self, home: Vec2, others: impl IntoIterator<Item = Vec2>) -> bool {
        let Some(ours) = self.ground_near(home) else {
            return false;
        };
        others
            .into_iter()
            .all(|p| self.ground_near(p) != Some(ours))
    }

    /// The piece of ground the open cell nearest `p` is on, as the ground's
    /// own way goes (see [`Terrain::cut_off`]); `None` on an open plane or
    /// with no open ground near `p`.
    pub fn ground_near(&self, p: Vec2) -> Option<Piece> {
        let c = self.open_near(p)?;
        self.grounds().at(c)
    }

    /// Whether `p` itself is on `ground` (anywhere is, on an open plane).
    pub fn is_on(&self, ground: Piece, p: Vec2) -> bool {
        (self.cell(p)).is_none_or(|c| self.grounds().at(c) == Some(ground))
    }

    /// How many cells `ground` has.
    pub fn ground_size(&self, ground: Piece) -> u32 {
        self.grounds().cells(ground)
    }

    fn grounds(&self) -> &Grounds {
        (self.grounds).get_or_init(|| Grounds::of(&self.cost, self.side as usize))
    }

    /// The open cell nearest `p` within 4 tiles, if any (any cell on an
    /// open plane).
    fn open_near(&self, p: Vec2) -> Option<usize> {
        let c = self.cell(p)?;
        if self.cost[c] != BLOCKED {
            return Some(c);
        }
        let side = self.side;
        let (x, y) = (c as i32 % side, c as i32 / side);
        let reach = 4 * CELLS_PER_TILE;
        (1..=reach).find_map(|r| {
            (-r..=r)
                .flat_map(|d| {
                    [
                        (x + d, y - r),
                        (x + d, y + r),
                        (x - r, y + d),
                        (x + r, y + d),
                    ]
                })
                .filter(|&(cx, cy)| cx >= 0 && cy >= 0 && cx < side && cy < side)
                .map(|(cx, cy)| (cy * side + cx) as usize)
                .find(|&n| self.cost[n] != BLOCKED)
        })
    }

    /// The thicket tiles, in order from `from`, on the cheapest way to `to`
    /// when each tile of thicket costs `per_thicket` tiles of open ground
    /// to cross (the time a worker takes to grub it out, say): where
    /// clearing a path saves a longer way round. Empty when the cheapest
    /// way goes round, or there is no thicket or no way at all.
    pub fn thicket_on_way(&self, from: Vec2, to: Vec2, per_thicket: u32) -> Vec<(i32, i32)> {
        let mut scratch = ThicketScratch::default();
        self.thicket_on_way_with(from, to, per_thicket, &mut scratch)
    }

    /// [`Terrain::thicket_on_way`], reusing `scratch` across calls to avoid
    /// allocating and filling full-map buffers.
    pub fn thicket_on_way_with(
        &self,
        from: Vec2,
        to: Vec2,
        per_thicket: u32,
        scratch: &mut ThicketScratch,
    ) -> Vec<(i32, i32)> {
        let n = self.map_tiles as i32;
        if self.side == 0 || self.under.is_empty() || self.thicket_count == 0 {
            return Vec::new();
        }
        let sx = (from.x.floor() as i32).clamp(0, n - 1);
        let sy = (from.y.floor() as i32).clamp(0, n - 1);
        let gx = (to.x.floor() as i32).clamp(0, n - 1);
        let gy = (to.y.floor() as i32).clamp(0, n - 1);
        if (sx, sy) == (gx, gy) {
            return Vec::new();
        }
        if self.thicket_step((gy * n + gx) as usize, per_thicket) == NO_WAY {
            return Vec::new();
        }
        // Small maps run tile-level A* directly without coarse pre-pass overhead.
        if n <= 64 {
            return self
                .thicket_astar_box(
                    (sx, sy),
                    (gx, gy),
                    per_thicket,
                    (0, 0, n - 1, n - 1),
                    None,
                    scratch,
                )
                .unwrap_or_default();
        }
        // Coarse 4x4 block pre-pass to find the active corridor on large maps.
        const BLOCK: i32 = 4;
        const CORRIDOR_PAD: i32 = 4;
        let cn = (n + BLOCK - 1) / BLOCK;
        let Some(bounds) = self.thicket_coarse_corridor(
            (sx / BLOCK, sy / BLOCK),
            (gx / BLOCK, gy / BLOCK),
            cn,
            per_thicket,
            CORRIDOR_PAD,
            scratch,
        ) else {
            // If no coarse block path exists, no tile path can exist either.
            return Vec::new();
        };
        let mask = Some((cn, scratch.corridor_stamp));
        if let Some(way) =
            self.thicket_astar_box((sx, sy), (gx, gy), per_thicket, bounds, mask, scratch)
        {
            return way;
        }
        // Fallback: thin obstacles inside a coarse block may have blocked the
        // coarse corridor; try a wider padded bounding box, then the full map.
        let dist = (sx - gx).abs().max((sy - gy).abs());
        let pad = 64.max(dist / 2);
        let wide = (
            (sx.min(gx) - pad).max(0),
            (sy.min(gy) - pad).max(0),
            (sx.max(gx) + pad).min(n - 1),
            (sy.max(gy) + pad).min(n - 1),
        );
        if let Some(way) =
            self.thicket_astar_box((sx, sy), (gx, gy), per_thicket, wide, None, scratch)
        {
            return way;
        }
        if wide != (0, 0, n - 1, n - 1) {
            return self
                .thicket_astar_box(
                    (sx, sy),
                    (gx, gy),
                    per_thicket,
                    (0, 0, n - 1, n - 1),
                    None,
                    scratch,
                )
                .unwrap_or_default();
        }
        Vec::new()
    }

    /// Cost to step onto tile `t`, in tenths of an open tile (`u32::MAX` when
    /// impassable), with thicket priced at `per_thicket` open tiles.
    #[inline]
    fn thicket_step(&self, t: usize, per_thicket: u32) -> u32 {
        let (x, y) = self.tile_cell(t);
        let c = (y * self.side + x) as usize;
        if self.growth[t] == Growth::Thicket as u8 {
            match self.under[c] {
                // Rock or deep water under it: clearing opens no way.
                BLOCKED => NO_WAY,
                u => 10 * per_thicket + 10 * u32::from(u.max(OPEN)),
            }
        } else {
            match self.cost[c] {
                BLOCKED => NO_WAY,
                FORD if self.frozen => 10,
                c => 10 * u32::from(c),
            }
        }
    }

    /// Coarse 4x4 block A* pre-pass. Marks blocks within `pad` of the coarse
    /// path in `scratch.corridor` and returns the tight tile bounding box
    /// `(x0, y0, x1, y1)`, or `None` if no coarse path exists.
    fn thicket_coarse_corridor(
        &self,
        start: (i32, i32),
        goal: (i32, i32),
        cn: i32,
        per_thicket: u32,
        pad: i32,
        scratch: &mut ThicketScratch,
    ) -> Option<(i32, i32, i32, i32)> {
        use std::cmp::Reverse;
        const BLOCK: i32 = 4;
        let n = self.map_tiles as i32;
        let total = (cn * cn) as usize;
        let stamp = scratch.prepare(total);
        let cost_stamp = scratch.prepare_coarse_cost(total);

        let block_cost = |bx: i32, by: i32, scratch: &mut ThicketScratch| -> u32 {
            let bi = (by * cn + bx) as usize;
            if scratch.coarse_seen[bi] == cost_stamp {
                return scratch.coarse_cost[bi];
            }
            let x0 = bx * BLOCK;
            let y0 = by * BLOCK;
            let x1 = (x0 + BLOCK).min(n);
            let y1 = (y0 + BLOCK).min(n);
            let mut open_min = NO_WAY;
            let mut thicket_min = NO_WAY;
            let mut open_n = 0u32;
            let mut thicket_n = 0u32;
            for y in y0..y1 {
                let row = (y * n) as usize;
                for x in x0..x1 {
                    let t = row + x as usize;
                    let c = self.thicket_step(t, per_thicket);
                    if c == NO_WAY {
                        continue;
                    }
                    if self.growth[t] == Growth::Thicket as u8 {
                        thicket_min = thicket_min.min(c);
                        thicket_n += 1;
                    } else {
                        open_min = open_min.min(c);
                        open_n += 1;
                    }
                }
            }
            let cost = if open_n == 0 && thicket_n == 0 {
                NO_WAY
            } else if open_n == 0 {
                thicket_min.saturating_mul(BLOCK as u32)
            } else if thicket_n == 0 {
                open_min.saturating_mul(BLOCK as u32)
            } else {
                let num = u64::from(open_n) * u64::from(open_min)
                    + u64::from(thicket_n) * u64::from(thicket_min);
                let avg = num * BLOCK as u64 / u64::from(open_n + thicket_n);
                avg.min(u64::from(u32::MAX - 1)) as u32
            };
            scratch.coarse_seen[bi] = cost_stamp;
            scratch.coarse_cost[bi] = cost;
            cost
        };
        let (sx, sy) = start;
        let (gx, gy) = goal;
        let s_idx = (sy * cn + sx) as usize;
        let g_idx = (gy * cn + gx) as usize;
        let guess = |x: i32, y: i32| -> u32 {
            let (dx, dy) = ((x - gx).unsigned_abs(), (y - gy).unsigned_abs());
            40 * dx.max(dy) + 16 * dx.min(dy)
        };
        scratch.seen[s_idx] = stamp;
        scratch.best[s_idx] = 0;
        scratch.came[s_idx] = s_idx as u32;
        scratch.todo.push(Reverse((guess(sx, sy), s_idx)));

        let mut found = false;
        while let Some(Reverse((f, b))) = scratch.todo.pop() {
            if b == g_idx {
                found = true;
                break;
            }
            let d = scratch.best[b];
            let (x, y) = (b as i32 % cn, b as i32 / cn);
            if f > d.saturating_add(guess(x, y)) {
                continue;
            }
            let mut card_ok = [false; 4];
            for (ci, &(dx, dy)) in STEPS[..4].iter().enumerate() {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= cn || ny >= cn {
                    continue;
                }
                let c = block_cost(nx, ny, scratch);
                if c == NO_WAY {
                    continue;
                }
                card_ok[ci] = true;
                let u = (ny * cn + nx) as usize;
                let nd = d.saturating_add(c);
                if scratch.seen[u] != stamp || nd < scratch.best[u] {
                    scratch.seen[u] = stamp;
                    scratch.best[u] = nd;
                    scratch.came[u] = b as u32;
                    scratch
                        .todo
                        .push(Reverse((nd.saturating_add(guess(nx, ny)), u)));
                }
            }
            // Diagonals: STEPS[4..8] = [(1,1), (1,-1), (-1,1), (-1,-1)]
            // Cardinal indices: 0:(1,0), 1:(-1,0), 2:(0,1), 3:(0,-1)
            const DIAG_CARD: [(usize, usize); 4] = [(0, 2), (0, 3), (1, 2), (1, 3)];
            for (di, &(dx, dy)) in STEPS[4..].iter().enumerate() {
                let (c1, c2) = DIAG_CARD[di];
                if !card_ok[c1] || !card_ok[c2] {
                    continue;
                }
                let (nx, ny) = (x + dx, y + dy);
                let c = block_cost(nx, ny, scratch);
                if c == NO_WAY {
                    continue;
                }
                let c = c.saturating_mul(14) / 10;
                let u = (ny * cn + nx) as usize;
                let nd = d.saturating_add(c);
                if scratch.seen[u] != stamp || nd < scratch.best[u] {
                    scratch.seen[u] = stamp;
                    scratch.best[u] = nd;
                    scratch.came[u] = b as u32;
                    scratch
                        .todo
                        .push(Reverse((nd.saturating_add(guess(nx, ny)), u)));
                }
            }
        }
        if !found {
            return None;
        }
        let cgen = scratch.prepare_corridor(total);
        let (mut min_bx, mut min_by) = (cn - 1, cn - 1);
        let (mut max_bx, mut max_by) = (0, 0);
        let mut b = g_idx;
        loop {
            let (bx, by) = (b as i32 % cn, b as i32 / cn);
            let x0 = (bx - pad).max(0);
            let y0 = (by - pad).max(0);
            let x1 = (bx + pad).min(cn - 1);
            let y1 = (by + pad).min(cn - 1);
            min_bx = min_bx.min(x0);
            min_by = min_by.min(y0);
            max_bx = max_bx.max(x1);
            max_by = max_by.max(y1);
            for py in y0..=y1 {
                let row = (py * cn) as usize;
                for px in x0..=x1 {
                    scratch.corridor[row + px as usize] = cgen;
                }
            }
            if b == s_idx {
                break;
            }
            b = scratch.came[b] as usize;
        }
        Some((
            min_bx * BLOCK,
            min_by * BLOCK,
            ((max_bx + 1) * BLOCK - 1).min(n - 1),
            ((max_by + 1) * BLOCK - 1).min(n - 1),
        ))
    }

    /// Tile-level A* restricted to `bounds` `(x0, y0, x1, y1)` and optionally
    /// to active coarse 4x4 blocks `(cn, corridor_gen)`. Returns `None` if no
    /// path reaches `goal` within the restriction.
    fn thicket_astar_box(
        &self,
        start: (i32, i32),
        goal: (i32, i32),
        per_thicket: u32,
        bounds: (i32, i32, i32, i32),
        corridor: Option<(i32, u32)>,
        scratch: &mut ThicketScratch,
    ) -> Option<Vec<(i32, i32)>> {
        use std::cmp::Reverse;
        let n = self.map_tiles as i32;
        let (x0, y0, x1, y1) = bounds;
        let bw = x1 - x0 + 1;
        let bh = y1 - y0 + 1;
        let stamp = scratch.prepare((bw * bh) as usize);

        let local = |x: i32, y: i32| ((y - y0) * bw + (x - x0)) as usize;
        let (sx, sy) = start;
        let (gx, gy) = goal;
        let s_loc = local(sx, sy);
        let g_loc = local(gx, gy);
        let guess = |x: i32, y: i32| -> u32 {
            let (dx, dy) = ((x - gx).unsigned_abs(), (y - gy).unsigned_abs());
            10 * dx.max(dy) + 4 * dx.min(dy)
        };

        scratch.seen[s_loc] = stamp;
        scratch.best[s_loc] = 0;
        scratch.came[s_loc] = s_loc as u32;
        scratch.todo.push(Reverse((guess(sx, sy), s_loc)));

        let mut found = false;
        while let Some(Reverse((f, loc))) = scratch.todo.pop() {
            if loc == g_loc {
                found = true;
                break;
            }
            let d = scratch.best[loc];
            let x = x0 + (loc as i32 % bw);
            let y = y0 + (loc as i32 / bw);
            if f > d + guess(x, y) {
                continue;
            }
            let mut card_ok = [false; 4];
            for (ci, &(dx, dy)) in STEPS[..4].iter().enumerate() {
                let (nx, ny) = (x + dx, y + dy);
                if nx < x0 || ny < y0 || nx > x1 || ny > y1 {
                    continue;
                }
                if let Some((cn, cgen)) = corridor
                    && scratch.corridor[((ny / 4) * cn + (nx / 4)) as usize] != cgen
                {
                    continue;
                }
                let u_tile = (ny * n + nx) as usize;
                let c = self.thicket_step(u_tile, per_thicket);
                if c == NO_WAY {
                    continue;
                }
                card_ok[ci] = true;
                let u_loc = local(nx, ny);
                let nd = d + c;
                if scratch.seen[u_loc] != stamp || nd < scratch.best[u_loc] {
                    scratch.seen[u_loc] = stamp;
                    scratch.best[u_loc] = nd;
                    scratch.came[u_loc] = loc as u32;
                    scratch.todo.push(Reverse((nd + guess(nx, ny), u_loc)));
                }
            }
            const DIAG_CARD: [(usize, usize); 4] = [(0, 2), (0, 3), (1, 2), (1, 3)];
            for (di, &(dx, dy)) in STEPS[4..].iter().enumerate() {
                let (c1, c2) = DIAG_CARD[di];
                if !card_ok[c1] || !card_ok[c2] {
                    continue;
                }
                let (nx, ny) = (x + dx, y + dy);
                if let Some((cn, cgen)) = corridor
                    && scratch.corridor[((ny / 4) * cn + (nx / 4)) as usize] != cgen
                {
                    continue;
                }
                let u_tile = (ny * n + nx) as usize;
                let c = self.thicket_step(u_tile, per_thicket);
                if c == NO_WAY {
                    continue;
                }
                let c = c * 14 / 10;
                let u_loc = local(nx, ny);
                let nd = d + c;
                if scratch.seen[u_loc] != stamp || nd < scratch.best[u_loc] {
                    scratch.seen[u_loc] = stamp;
                    scratch.best[u_loc] = nd;
                    scratch.came[u_loc] = loc as u32;
                    scratch.todo.push(Reverse((nd + guess(nx, ny), u_loc)));
                }
            }
        }
        if !found {
            return None;
        }
        let mut way = Vec::new();
        let mut loc = g_loc;
        while loc != s_loc {
            let x = x0 + (loc as i32 % bw);
            let y = y0 + (loc as i32 / bw);
            let t = (y * n + x) as usize;
            if self.growth[t] == Growth::Thicket as u8 {
                way.push((x, y));
            }
            loc = scratch.came[loc] as usize;
        }
        way.reverse();
        Some(way)
    }

    /// The cheapest way from `from` to `to` where ground within so many
    /// tiles of each of `shun` costs [`SHUNNED`] times as much: round them
    /// where there is a way round, past them where there is none. Tile by
    /// tile, the first after `from`; empty with no way at all.
    pub fn way_round(&self, from: Vec2, to: Vec2, shun: &[(Vec2, f32)]) -> Vec<Vec2> {
        let n = self.map_tiles as i32;
        if self.side == 0 {
            return Vec::new();
        }
        let tile = |p: Vec2| {
            ((p.x.floor() as i32).clamp(0, n - 1) + (p.y.floor() as i32).clamp(0, n - 1) * n)
                as usize
        };
        let mid = |t: usize| Vec2::new((t as i32 % n) as f32 + 0.5, (t as i32 / n) as f32 + 0.5);
        let mut shunned = vec![false; (n * n) as usize];
        for &(s, reach) in shun {
            let r = reach.ceil() as i32;
            for y in -r..=r {
                for x in -r..=r {
                    let p = s + Vec2::new(x as f32, y as f32);
                    let t = tile(p);
                    if self.inside(p, 0.5) && mid(t).distance(s) <= reach {
                        shunned[t] = true;
                    }
                }
            }
        }
        // (Where it stands and where it is going may be tight ground.)
        let ends = [tile(from), tile(to)];
        let step = |t: usize| {
            if !ends.contains(&t) && !self.walkable(mid(t)) {
                return NO_WAY;
            }
            let c = match self.cost(mid(t)) {
                BLOCKED => OPEN,
                c => c,
            };
            10 * u32::from(c) * if shunned[t] { SHUNNED } else { 1 }
        };
        let way = self.cheapest(ends[0], ends[1], step);
        way.into_iter().map(mid).collect()
    }

    /// The cheapest way over tiles from `start` to `goal`, where `step` is
    /// what stepping onto a tile costs, in tenths of an open tile (never
    /// less than 10), [`NO_WAY`] where it can't be: `start` left out, and
    /// empty with no way.
    fn cheapest(&self, start: usize, goal: usize, step: impl Fn(usize) -> u32) -> Vec<usize> {
        use std::cmp::Reverse;
        use std::collections::BinaryHeap;
        let n = self.map_tiles as i32;
        // (Each is asked for up to a dozen times. None costs nothing.)
        let mut costs = vec![0u32; (n * n) as usize];
        let mut step = |t: usize| {
            if costs[t] == 0 {
                costs[t] = step(t);
            }
            costs[t]
        };
        // A*, guessing what is left as open ground the shortest way (no
        // step costs less).
        let (gx, gy) = (goal as i32 % n, goal as i32 / n);
        let guess = |x: i32, y: i32| {
            let (dx, dy) = ((x - gx).unsigned_abs(), (y - gy).unsigned_abs());
            10 * dx.max(dy) + 4 * dx.min(dy)
        };
        let mut best = vec![u32::MAX; (n * n) as usize];
        let mut came = vec![u32::MAX; (n * n) as usize];
        let mut todo = BinaryHeap::new();
        best[start] = 0;
        todo.push(Reverse((0u32, start)));
        while let Some(Reverse((f, t))) = todo.pop() {
            if t == goal {
                break;
            }
            let (d, x, y) = (best[t], t as i32 % n, t as i32 / n);
            if f > d + guess(x, y) {
                continue;
            }
            for (dx, dy) in STEPS {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= n || ny >= n {
                    continue;
                }
                let u = (ny * n + nx) as usize;
                let c = step(u);
                if c == NO_WAY {
                    continue;
                }
                // Diagonals cost 1.4 times, and don't squeeze between two
                // tiles that can't be stepped on.
                let c = if dx != 0 && dy != 0 {
                    if step((y * n + nx) as usize) == NO_WAY
                        || step((ny * n + x) as usize) == NO_WAY
                    {
                        continue;
                    }
                    c * 14 / 10
                } else {
                    c
                };
                if d + c < best[u] {
                    best[u] = d + c;
                    came[u] = t as u32;
                    todo.push(Reverse((d + c + guess(nx, ny), u)));
                }
            }
        }
        if best[goal] == u32::MAX {
            return Vec::new();
        }
        let mut way = Vec::new();
        let mut t = goal;
        while t != start {
            way.push(t);
            t = came[t] as usize;
        }
        way.reverse();
        way
    }

    /// Whether a regiment's centre can stand at `p`.
    pub fn walkable(&self, p: Vec2) -> bool {
        if !self.inside(p, 0.0) {
            return false;
        }
        self.cell(p).is_none_or(|c| self.clear[c] >= CLEARANCE)
    }

    /// Ground cost at `p`: 1 open, higher slow, 0 blocked.
    pub fn cost(&self, p: Vec2) -> u8 {
        match self.cell(p).map_or(OPEN, |c| self.cost[c]) {
            FORD if self.frozen => OPEN,
            c => c,
        }
    }

    /// Whether `p` is on the map with `margin` tiles to spare.
    pub fn inside(&self, p: Vec2, margin: f32) -> bool {
        if self.map_tiles == 0 {
            return true;
        }
        let hi = self.map_tiles as f32 - margin;
        p.x >= margin && p.y >= margin && p.x <= hi && p.y <= hi
    }

    /// `p` moved onto the map, `margin` tiles in from the edge.
    pub fn clamp(&self, p: Vec2, margin: f32) -> Vec2 {
        if self.map_tiles == 0 {
            return p;
        }
        let hi = self.map_tiles as f32 - margin;
        Vec2::new(p.x.clamp(margin, hi), p.y.clamp(margin, hi))
    }

    /// The nearest place within `reach` tiles of `p` where a regiment can
    /// stand, searching outward in rings half a tile apart.
    pub fn nearest_walkable(&self, p: Vec2, reach: f32) -> Option<Vec2> {
        self.nearest_where(p, reach, |_| true)
    }

    /// [`Terrain::nearest_walkable`], of the places that `fits` says will
    /// do.
    pub fn nearest_where(&self, p: Vec2, reach: f32, fits: impl Fn(Vec2) -> bool) -> Option<Vec2> {
        let p = self.clamp(p, 2.0);
        if self.walkable(p) && fits(p) {
            return Some(p);
        }
        let rings = (reach * 2.0) as i32;
        for ring in 1..=rings {
            let r = ring as f32 * 0.5;
            // Points around the ring about half a tile apart.
            let steps = (r * 12.0) as i32;
            for k in 0..steps {
                let a = k as f32 / steps as f32;
                // A square ring, walked without trigonometry so every
                // platform finds the same point.
                let q = Vec2::from(square_ring(a)) * r;
                let c = p + q;
                if self.walkable(c) && fits(c) {
                    return Some(c);
                }
            }
        }
        None
    }

    fn measure_clearance(&mut self) {
        let side = self.side;
        let at = |clear: &[u8], x: i32, y: i32| -> u16 {
            if x < 0 || y < 0 || x >= side || y >= side {
                0
            } else {
                u16::from(clear[(y * side + x) as usize])
            }
        };
        for y in 0..side {
            for x in 0..side {
                let i = (y * side + x) as usize;
                if self.cost[i] == BLOCKED {
                    continue;
                }
                let c = &self.clear;
                let d = at(c, x - 1, y)
                    .min(at(c, x - 1, y - 1))
                    .min(at(c, x, y - 1))
                    .min(at(c, x + 1, y - 1));
                self.clear[i] = (d + 1).min(255) as u8;
            }
        }
        for y in (0..side).rev() {
            for x in (0..side).rev() {
                let i = (y * side + x) as usize;
                if self.clear[i] == 0 {
                    continue;
                }
                let c = &self.clear;
                let d = at(c, x + 1, y)
                    .min(at(c, x + 1, y + 1))
                    .min(at(c, x, y + 1))
                    .min(at(c, x - 1, y + 1));
                self.clear[i] = self.clear[i].min((d + 1).min(255) as u8);
            }
        }
    }
}

/// A point on the unit square's outline (corners at ±1), `a` of the way round.
fn square_ring(a: f32) -> [f32; 2] {
    let t = a * 8.0;
    match t as i32 {
        0 | 7 => [1.0, if t < 1.0 { t } else { t - 8.0 }],
        1 | 2 => [1.0 - (t - 1.0), 1.0],
        3 | 4 => [-1.0, 1.0 - (t - 3.0)],
        _ => [-1.0 + (t - 5.0), -1.0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `n`-tile open map with a band of thicket down columns `band`,
    /// broken only on the rows `gap`.
    fn hedge_sized(n: u32, band: std::ops::Range<u32>, gap: std::ops::Range<u32>) -> Terrain {
        let side = (n as i32 * CELLS_PER_TILE) as usize;
        let growth: Vec<u8> = (0..n * n)
            .map(|t| {
                let (x, y) = (t % n, t / n);
                if band.contains(&x) && !gap.contains(&y) {
                    Growth::Thicket as u8
                } else {
                    Growth::Open as u8
                }
            })
            .collect();
        Terrain::new(&vec![OPEN; side * side], n).with_growth(growth)
    }

    /// A 32-tile open map with a band of thicket down columns 15 to 17,
    /// broken only on the rows `gap`.
    fn hedge(gap: std::ops::Range<u32>) -> Terrain {
        hedge_sized(32, 15..18, gap)
    }

    #[test]
    fn a_path_is_cut_where_the_way_round_is_long_and_not_where_it_is_short() {
        let (from, to) = (Vec2::new(5.5, 16.5), Vec2::new(28.5, 16.5));
        // No way round: straight through the three tiles of the band.
        let through = hedge(0..0).thicket_on_way(from, to, 12);
        assert_eq!(through, vec![(15, 16), (16, 16), (17, 16)]);
        // A gap two rows off the way: round it.
        assert!(hedge(14..16).thicket_on_way(from, to, 12).is_empty());
        // A gap at the map's edge, some 16 tiles further round: round it
        // when the band costs more than that, through when it costs less.
        assert!(hedge(0..2).thicket_on_way(from, to, 12).is_empty());
        assert_eq!(hedge(0..2).thicket_on_way(from, to, 4).len(), 3);
        // No thicket, no way: nothing.
        assert!(hedge(0..32).thicket_on_way(from, to, 12).is_empty());

        // Repeated calls sharing one ThicketScratch produce identical results,
        // including across generation wraparound.
        let mut scratch = ThicketScratch::default();
        let solid = hedge(0..0);
        let near_gap = hedge(14..16);
        let edge_gap = hedge(0..2);
        let open = hedge(0..32);
        assert_eq!(open.thicket_count, 0);
        assert_eq!(
            solid.thicket_on_way_with(from, to, 12, &mut scratch),
            through
        );
        assert!(
            near_gap
                .thicket_on_way_with(from, to, 12, &mut scratch)
                .is_empty()
        );
        assert!(
            edge_gap
                .thicket_on_way_with(from, to, 12, &mut scratch)
                .is_empty()
        );
        assert_eq!(
            edge_gap
                .thicket_on_way_with(from, to, 4, &mut scratch)
                .len(),
            3
        );
        assert!(
            open.thicket_on_way_with(from, to, 12, &mut scratch)
                .is_empty()
        );

        // Force generation wraparound on all stamp counters.
        scratch.stamp = u32::MAX;
        scratch.corridor_stamp = u32::MAX;
        scratch.coarse_cost_stamp = u32::MAX;
        assert_eq!(
            solid.thicket_on_way_with(from, to, 12, &mut scratch),
            through
        );
        assert_eq!(scratch.stamp, 1);
        assert!(
            near_gap
                .thicket_on_way_with(from, to, 12, &mut scratch)
                .is_empty()
        );

        // Large-map equivalence (exercises the 4x4 coarse pre-pass and corridor):
        // compare coarse-to-fine against unbounded full-map A*.
        let (lfrom, lto) = (Vec2::new(10.5, 48.5), Vec2::new(86.5, 48.5));
        let large_solid = hedge_sized(96, 46..49, 0..0);
        let large_gap = hedge_sized(96, 46..49, 32..36);
        let mut ref_scratch = ThicketScratch::default();
        let ref_solid = large_solid
            .thicket_astar_box(
                (10, 48),
                (86, 48),
                12,
                (0, 0, 95, 95),
                None,
                &mut ref_scratch,
            )
            .unwrap_or_default();
        let ref_gap = large_gap
            .thicket_astar_box(
                (10, 48),
                (86, 48),
                12,
                (0, 0, 95, 95),
                None,
                &mut ref_scratch,
            )
            .unwrap_or_default();
        let ref_gap_cheap = large_gap
            .thicket_astar_box(
                (10, 48),
                (86, 48),
                2,
                (0, 0, 95, 95),
                None,
                &mut ref_scratch,
            )
            .unwrap_or_default();
        assert_eq!(
            large_solid
                .thicket_on_way_with(lfrom, lto, 12, &mut scratch)
                .len(),
            ref_solid.len()
        );
        assert_eq!(
            large_gap.thicket_on_way_with(lfrom, lto, 12, &mut scratch),
            ref_gap
        );
        assert_eq!(
            large_gap
                .thicket_on_way_with(lfrom, lto, 2, &mut scratch)
                .len(),
            ref_gap_cheap.len()
        );
        // Wraparound on the large-map coarse pass too.
        scratch.stamp = u32::MAX;
        scratch.corridor_stamp = u32::MAX;
        scratch.coarse_cost_stamp = u32::MAX;
        assert_eq!(
            large_solid
                .thicket_on_way_with(lfrom, lto, 12, &mut scratch)
                .len(),
            ref_solid.len()
        );
        assert_eq!(
            large_gap.thicket_on_way_with(lfrom, lto, 12, &mut scratch),
            ref_gap
        );
    }

    #[test]
    fn a_way_goes_round_what_it_shuns_and_past_it_where_it_must() {
        let side = 64 * CELLS_PER_TILE as usize;
        let ground = Terrain::new(&vec![OPEN; side * side], 64);
        let (from, to) = (Vec2::new(5.5, 32.5), Vec2::new(58.5, 32.5));
        let camp = Vec2::new(32.0, 32.0);
        let near = |way: &[Vec2]| {
            (way.iter())
                .map(|p| p.distance(camp))
                .fold(f32::MAX, f32::min)
        };
        let round = ground.way_round(from, to, &[(camp, 10.0)]);
        assert!(near(&round) > 10.0, "{}", near(&round));
        assert_eq!(round.last(), Some(&to));
        // Shunned from edge to edge, it still gets there.
        let past = ground.way_round(from, to, &[(camp, 40.0)]);
        assert_eq!(past.last(), Some(&to));
        // Nothing to shun: straight.
        assert!(near(&ground.way_round(from, to, &[])) < 1.0);
    }

    /// A 16-tile map: tile (5, 5) half ford and half deep, tile (6, 5)
    /// wholly deep, the rest open.
    fn river() -> Terrain {
        let side = 16 * CELLS_PER_TILE;
        let nav: Vec<u8> = (0..side * side)
            .map(|c| {
                let (cx, cy) = (c % side, c / side);
                let (x, y) = (cx / CELLS_PER_TILE, cy / CELLS_PER_TILE);
                match (x, y) {
                    (5, 5) if cx % CELLS_PER_TILE == 0 => BLOCKED,
                    (5, 5) => FORD,
                    (6, 5) => BLOCKED,
                    _ => OPEN,
                }
            })
            .collect();
        Terrain::new(&nav, 16)
    }

    #[test]
    fn the_water_shuts_and_opens_fords_cell_by_cell() {
        let mut t = river();
        let (ford, deep, bar) = (
            Vec2::new(5.9, 5.5),
            Vec2::new(5.05, 5.5),
            Vec2::new(6.5, 5.5),
        );
        let (fords, shallows) = ([(5, 5)], [(5, 5), (6, 5)]);
        let flood = Water {
            keep_off: true,
            ..Water::default()
        };
        t.set_water(flood, &fords, &shallows, &[], &[]);
        assert_eq!(t.cost(ford), BLOCKED);
        assert!(t.ford_shut_near(ford, 1.0));
        t.set_water(Water::default(), &fords, &shallows, &[], &[]);
        assert_eq!(
            (t.cost(ford), t.cost(deep)),
            (FORD, BLOCKED),
            "deep cells stay deep"
        );
        let summer = Water {
            summer: true,
            ..Water::default()
        };
        t.set_water(summer, &fords, &shallows, &[], &[]);
        assert_eq!(
            (t.cost(deep), t.cost(bar)),
            (FORD, FORD),
            "summer fords open"
        );
        t.set_water(Water::default(), &fords, &shallows, &[], &[]);
        assert_eq!(
            (t.cost(ford), t.cost(deep), t.cost(bar)),
            (FORD, BLOCKED, BLOCKED)
        );
        assert!(
            t.ford_shut_near(bar, 1.0),
            "a summer ford going deep is shut"
        );
        let wave = Water {
            wave: Some(1),
            summer: true,
            ..Water::default()
        };
        t.set_water(wave, &fords, &shallows, &[(5, 6)], &[]);
        assert_eq!(
            (t.cost(ford), t.cost(bar)),
            (FORD, BLOCKED),
            "only the wave's tiles"
        );
    }

    #[test]
    fn a_bared_bed_and_thick_ice_are_ways_over_till_the_water_is_back() {
        let mut t = river();
        let (bed, ford) = (Vec2::new(6.5, 5.5), Vec2::new(5.9, 5.5));
        let bared = Water {
            bared: 7,
            ..Water::default()
        };
        t.set_water(bared, &[(5, 5)], &[], &[], &[(5, 6)]);
        assert_eq!(t.cost(bed), FORD, "waded");
        assert!(t.walkable(bed));
        assert!(!t.ford_shut_near(bed, 1.0));
        t.set_water(Water::default(), &[(5, 5)], &[], &[], &[]);
        assert_eq!((t.cost(bed), t.cost(ford)), (BLOCKED, FORD), "deep again");
        assert!(t.ford_shut_near(bed, 1.0), "a way over has shut");
        // Under thick ice it is dry ground, but for the holes.
        t.frozen = true;
        let ice = Water {
            ice: 1,
            ..Water::default()
        };
        t.set_water(ice, &[(5, 5)], &[], &[], &[(5, 5), (5, 6)]);
        assert_eq!(t.cost(bed), OPEN);
        let hole = Water { ice: 2, ..ice };
        t.set_water(hole, &[(5, 5)], &[], &[], &[(5, 5)]);
        assert!(t.blocked(bed), "a hole");
    }

    #[test]
    fn water_cuts_the_land_till_a_ford_joins_it() {
        // 32 tiles across, a deep river across rows 30 to 33 (cells).
        let side = 64usize;
        let mut nav = vec![1u8; side * side];
        for cy in 30..34 {
            nav[cy * side..(cy + 1) * side].fill(BLOCKED);
        }
        let (north, south) = (Vec2::new(5.0, 5.0), Vec2::new(25.0, 25.0));
        assert!(Terrain::new(&nav, 32).cut_off(north, [south]));
        for cy in 30..34 {
            nav[cy * side + 40] = FORD;
        }
        let t = Terrain::new(&nav, 32);
        assert!(!t.cut_off(north, [south]));
        // Frozen over, the ford costs as open ground.
        let ford = Vec2::new(20.25, 15.25);
        assert_eq!(t.cost(ford), FORD);
        let mut iced = t.clone();
        iced.frozen = true;
        assert_eq!(iced.cost(ford), OPEN);
    }

    #[test]
    fn matches_the_sims_idea_of_walkable() {
        use gc_fixed::FxVec2;
        use gc_sim::scenario::{DRILL_UNITS, ribs_map};
        use gc_sim::{Capacities, MatchSetup, World};
        let nav = ribs_map(256);
        let world = World::new(&MatchSetup {
            seed: 1,
            capacities: Capacities { regiments: 8 },
            units: &DRILL_UNITS,
            map_tiles: 256,
            nav: &nav,
            teams: &[],
            ground: gc_sim::Ground::FLAT,
            champions: false,
            sky: gc_sim::Sky::STILL,
            generals: true,
        });
        let t = Terrain::new(&nav, 256);
        for y in (3..253).step_by(3) {
            for x in (3..253).step_by(3) {
                let p = Vec2::new(x as f32 + 0.25, y as f32 + 0.25);
                let sim = world.nav().walkable(
                    0,
                    FxVec2::new(
                        gc_fixed::Fx::from_raw((p.x * 65536.0) as i32),
                        gc_fixed::Fx::from_raw((p.y * 65536.0) as i32),
                    ),
                );
                assert_eq!(t.walkable(p), sim, "at {p}");
            }
        }
        // The lake in the middle is not; somewhere near its shore is.
        let centre = Vec2::splat(128.0);
        assert!(!t.walkable(centre));
        let shore = t.nearest_walkable(centre, 30.0).unwrap();
        assert!(t.walkable(shore));
        assert!(shore.distance(centre) > 10.0);
    }

    #[test]
    fn square_ring_goes_all_the_way_round() {
        let pts: Vec<[f32; 2]> = (0..16).map(|k| square_ring(k as f32 / 16.0)).collect();
        assert!(
            pts.iter().all(|p| p[0].abs().max(p[1].abs()) == 1.0),
            "{pts:?}"
        );
        assert!(pts.iter().any(|p| p[0] < 0.0) && pts.iter().any(|p| p[1] < 0.0));
    }
}
