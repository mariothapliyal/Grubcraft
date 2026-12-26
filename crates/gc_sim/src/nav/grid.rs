//! The map in cells: how much room each has, what it costs to cross, and the
//! portals between its sectors.

use alloc::vec;
use alloc::vec::Vec;

use gc_fixed::{Fx, FxVec2};

use crate::nav::cells::Cells;
use crate::nav::reblock::Areas;
use crate::nav::search::{Search, SectorGround};
use crate::nav::{
    BLOCKED, BODY_REACH, CELLS_PER_TILE, CLEARANCE, GRAPH_BERTH, MAX_BERTH, NONE, OPEN_COST,
    PORTAL_SPAN, SECTOR, SECTOR_CELLS, WALL_COST, price, reblock,
};

/// [`WALL_COST`] shared out over a berth: `WALL_PENALTY[berth][short]` is
/// what a cell `short` cells closer to blocked ground than `berth` adds to
/// a step's cost (worked out once, as searches ask for it constantly).
const WALL_PENALTY: [[u8; MAX_BERTH as usize + 1]; MAX_BERTH as usize + 1] = {
    let mut table = [[0; MAX_BERTH as usize + 1]; MAX_BERTH as usize + 1];
    let mut berth = 1;
    while berth <= MAX_BERTH as usize {
        let mut short = 0;
        while short <= berth {
            table[berth][short] = (short as u32 * WALL_COST).div_ceil(berth as u32) as u8;
            short += 1;
        }
        berth += 1;
    }
    table
};

/// The walkable map and its portal graph. Built when the match starts, and
/// shared with any scratch world on the same map (see [`super::Nav::sharing`]);
/// brought up to date when buildings change the ground (see `reblock`).
#[derive(Clone)]
pub(super) struct Grid {
    /// Cells per side.
    pub(super) side: i32,
    /// Each cell's cost: the ground's own ([`Grid::ground`]), or
    /// [`BLOCKED`] under a building (but for an open door).
    pub(super) cost: Cells<u8>,
    /// The ground's own cost of each cell, as the map gave it.
    pub(super) ground: Cells<u8>,
    /// The share of its pace (percent) a regiment keeps on each tile, row
    /// by row, for what grows there and how it holds the feet (see
    /// [`super::going_of`]); empty while every tile keeps it all. Prices the
    /// cells with [`price`].
    pub(super) going: Cells<u8>,
    /// Buildings standing on each cell (see [`super::Nav::set_built`]).
    pub(super) built: Cells<u8>,
    /// Doors open on each cell, to the sides walking this grid (see
    /// [`super::Nav::set_door`]): a cell is blocked while more buildings stand on
    /// it than doors are open there. Empty until the first door opens.
    pub(super) opened: Cells<u8>,
    /// Cells a flood has shut (see [`super::Nav::set_flooded_all`]): blocked
    /// whatever stands there. Empty until the first flood.
    pub(super) flooded: Cells<bool>,
    /// Deep-water cells low water has made wadeable (see
    /// [`super::Nav::set_exposed_all`]). Empty until the first low water.
    pub(super) exposed: Cells<bool>,
    /// How many things bar each cell to those who walk this grid (ice, a
    /// high ford: see [`super::Nav::set_barred_all`]). Empty but on a grid of heavy
    /// loads.
    pub(super) barred: Cells<u8>,
    /// Finished bridge tiles on each cell (see [`super::Nav::set_bridged_all`]):
    /// open at [`super::DECK`] cost over deep water or a flood, unless a building
    /// stands there too. Empty until the first bridge.
    pub(super) bridged: Cells<u8>,
    /// The fords are frozen over (see [`super::Nav::set_frozen`]): costed as open
    /// ground. Every ford freezes and thaws at once.
    pub(super) frozen: bool,
    /// Steps (8-way) to the nearest blocked cell or the map edge, capped at
    /// [`super::CLEAR_CAP`].
    pub(super) clear: Cells<u8>,
    /// Connected area of each open cell (1, 2, ...); 0 for cells not open.
    pub(super) area: Areas,
    /// The highest area number given out so far (areas brought up to date
    /// near a change take numbers above it).
    pub(super) areas: u32,
    /// Sectors per side.
    pub(super) sectors: i32,
    /// Portal graph: each node is an open cell on a sector edge, in pairs
    /// facing each other across it (nodes `2k` and `2k + 1`).
    pub(super) node_cell: Vec<u32>,
    /// The pairs on each sector edge, the east edge then the south edge of
    /// each sector in turn: edge `e`'s are `pair_first[e]..pair_first[e + 1]`.
    pub(super) pair_first: Vec<u32>,
    /// Nodes of sector `s` are `sector_nodes[sector_first[s]..sector_first[s + 1]]`.
    pub(super) sector_first: Vec<u32>,
    pub(super) sector_nodes: Vec<u32>,
    /// Edges of node `n` are `edge_first[n]..edge_first[n + 1]`.
    pub(super) edge_first: Vec<u32>,
    pub(super) edge_to: Vec<u32>,
    pub(super) edge_cost: Vec<u32>,
    /// The most the portal search's heap may hold over this graph (see
    /// [`Grid::node_room`]), so every world searching it searches alike.
    pub(super) node_room: usize,
}

/// What crossing a cell costs that costs `cost` itself and lies `clear`
/// from blocked ground (see [`Grid::weight`]).
pub(super) fn weigh(cost: u8, clear: u8, berth: u8) -> u32 {
    let berth = berth.min(MAX_BERTH);
    let short = berth.saturating_sub(clear);
    u32::from(cost) + u32::from(WALL_PENALTY[usize::from(berth)][usize::from(short)])
}

impl Grid {
    pub(super) fn idx(&self, x: i32, y: i32) -> u32 {
        (y * self.side + x) as u32
    }

    pub(super) fn xy(&self, c: u32) -> (i32, i32) {
        (c as i32 % self.side, c as i32 / self.side)
    }

    pub(super) fn inside(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.side && y < self.side
    }

    pub(super) fn open(&self, x: i32, y: i32) -> bool {
        self.inside(x, y) && self.clear[self.idx(x, y) as usize] >= CLEARANCE
    }

    /// Whether a flood has shut cell `c` (an index into the grid).
    pub(super) fn is_flooded(&self, c: usize) -> bool {
        self.flooded.get(c).copied().unwrap_or(false)
    }

    /// Whether cell `c` is barred to those who walk this grid.
    pub(super) fn is_barred(&self, c: usize) -> bool {
        self.barred.get(c).is_some_and(|&n| n > 0)
    }

    /// Whether low water or ice has made cell `c` passable.
    pub(super) fn is_exposed(&self, c: usize) -> bool {
        self.exposed.get(c).copied().unwrap_or(false)
    }

    /// Whether a finished bridge spans cell `c` (an index into the grid).
    pub(super) fn is_bridged(&self, c: usize) -> bool {
        self.bridged.get(c).is_some_and(|&n| n > 0)
    }

    /// The share of its pace (percent) a regiment keeps on tile `(x, y)`
    /// of cells (see [`Grid::going`]).
    fn going_xy(&self, x: i32, y: i32) -> u8 {
        if self.going.is_empty() {
            return 100;
        }
        let tiles = self.side / CELLS_PER_TILE;
        self.going[((y / CELLS_PER_TILE) * tiles + x / CELLS_PER_TILE) as usize]
    }

    /// The share of its pace (percent) a block centred on cell `c` keeps:
    /// the going at `c` and at four cells [`BODY_REACH`] away (about
    /// where a block's flanks and its front and rear ranks stand) shared
    /// out, as the march slows a block by the share of it under trees or
    /// on soft ground (see [`crate::Terrain::block_going`]). Off the map
    /// a point counts as open ground, as the march counts it.
    fn block_going_at(&self, c: usize) -> u8 {
        if self.going.is_empty() {
            return 100;
        }
        let (x, y) = self.xy(c as u32);
        let r = BODY_REACH;
        let mut sum = u32::from(self.going_xy(x, y));
        for (dx, dy) in [(r, 0), (-r, 0), (0, r), (0, -r)] {
            let (sx, sy) = (x + dx, y + dy);
            sum += if self.inside(sx, sy) {
                u32::from(self.going_xy(sx, sy))
            } else {
                100
            };
        }
        // Rounded to the nearest percent.
        ((sum + 2) / 5) as u8
    }

    /// What cell `c` costs to cross on ground the map costs `ground` (see
    /// [`price`]), for a block standing on it ([`Grid::block_going_at`]).
    /// Only the going is read round the cell, never whether those cells
    /// are blocked, so the cost changes only with the going within
    /// [`BODY_REACH`] of it.
    pub(super) fn priced(&self, c: usize, ground: u8) -> u8 {
        price(ground, self.block_going_at(c))
    }

    pub(super) fn open_cell(&self, c: u32) -> bool {
        self.clear[c as usize] >= CLEARANCE
    }

    /// The berth a line or a stretch of route between cells `a` and `b`
    /// can keep: `berth`, or less where either end is closer than that to
    /// blocked ground.
    pub(super) fn need(&self, a: u32, b: u32, berth: u8) -> u8 {
        berth
            .min(self.clear[a as usize])
            .min(self.clear[b as usize])
            .max(CLEARANCE)
    }

    /// The berth a turn at `c` between `a` and `b` can keep: [`Grid::need`]
    /// at all three cells.
    pub(super) fn need3(&self, a: u32, c: u32, b: u32, berth: u8) -> u8 {
        self.need(a, b, berth).min(self.need(c, c, berth))
    }

    /// Whether a route can go from `a` to `b` by way of `m` keeping `need`
    /// from blocked ground on ground costing no more than `max_cost`.
    pub(super) fn legs_keep(
        &self,
        [a, m, b]: [FxVec2; 3],
        need: u8,
        max_cost: u8,
        work: &mut u32,
    ) -> bool {
        self.segment_within(a, m, need, max_cost, work)
            && self.segment_within(m, b, need, max_cost, work)
    }

    /// What crossing cell `c` costs a regiment wanting `berth`: the
    /// ground's cost, plus up to [`WALL_COST`] the closer it is to
    /// blocked ground than the berth.
    pub(super) fn weight(&self, c: u32, berth: u8) -> u32 {
        weigh(self.cost[c as usize], self.clear[c as usize], berth)
    }

    pub(super) fn sector_of(&self, c: u32) -> u32 {
        let (x, y) = self.xy(c);
        ((y / SECTOR) * self.sectors + x / SECTOR) as u32
    }

    /// Cell bounds of a sector: x0, y0 inclusive, x1, y1 exclusive.
    pub(super) fn sector_bounds(&self, s: u32) -> (i32, i32, i32, i32) {
        let (sx, sy) = (s as i32 % self.sectors, s as i32 / self.sectors);
        let (x0, y0) = (sx * SECTOR, sy * SECTOR);
        (
            x0,
            y0,
            (x0 + SECTOR).min(self.side),
            (y0 + SECTOR).min(self.side),
        )
    }

    /// Whether a map position is on the map.
    pub(super) fn on_map(&self, p: FxVec2) -> bool {
        let inside = |v: Fx| {
            v.raw() >= 0
                && (i64::from(v.raw()) * i64::from(CELLS_PER_TILE)) >> 16 < i64::from(self.side)
        };
        inside(p.x) && inside(p.y)
    }

    /// Whether a finished bridge spans the ground under a map position.
    pub(super) fn bridged_at(&self, p: FxVec2) -> bool {
        self.on_map(p) && self.is_bridged(self.cell_at(p) as usize)
    }

    /// The cell under a map position (clamped onto the map).
    pub(super) fn cell_at(&self, p: FxVec2) -> u32 {
        let to_cell = |v: Fx| {
            ((i64::from(v.raw()) * i64::from(CELLS_PER_TILE)) >> 16)
                .clamp(0, i64::from(self.side) - 1) as i32
        };
        self.idx(to_cell(p.x), to_cell(p.y))
    }

    pub(super) fn centre(&self, c: u32) -> FxVec2 {
        let (x, y) = self.xy(c);
        // (x + 1/2) / 2 tiles.
        FxVec2::new(
            Fx::from_raw((2 * x + 1) << 14),
            Fx::from_raw((2 * y + 1) << 14),
        )
    }

    /// Cost of one step between neighbouring cells: 10 straight and 14
    /// diagonal times [`OPEN_COST`] on open ground, scaled by the cells'
    /// weights for `berth`.
    pub(super) fn step_cost(&self, a: u32, b: u32, diagonal: bool, berth: u8) -> u32 {
        let base = if diagonal { 7 } else { 5 };
        base * (self.weight(a, berth) + self.weight(b, berth))
    }

    /// Steps between two cells, diagonals counting as one.
    pub(super) fn span(&self, a: u32, b: u32) -> i32 {
        let (ax, ay) = self.xy(a);
        let (bx, by) = self.xy(b);
        (ax - bx).abs().max((ay - by).abs())
    }

    /// Cheapest possible cost between two cells (open ground all the way).
    pub(super) fn estimate(&self, a: u32, b: u32) -> u32 {
        let (ax, ay) = self.xy(a);
        let (bx, by) = self.xy(b);
        let (dx, dy) = ((ax - bx).unsigned_abs(), (ay - by).unsigned_abs());
        OPEN_COST * (10 * dx.max(dy) + 4 * dx.min(dy))
    }

    /// Whether cell (x, y) is on the map, at least `need` from blocked
    /// ground and costing no more than `max_cost`.
    fn fits(&self, x: i32, y: i32, need: u8, max_cost: u8) -> bool {
        self.inside(x, y) && {
            let i = self.idx(x, y) as usize;
            self.clear[i] >= need && self.cost[i] <= max_cost
        }
    }

    /// Whether the straight line between two cell centres stays on open
    /// cells. A line through a cell corner needs both cells beside the corner
    /// open. Adds the cells checked to `work`.
    pub(super) fn line_open(&self, a: u32, b: u32, work: &mut u32) -> bool {
        self.line_within(a, b, CLEARANCE, u8::MAX, work)
    }

    /// [`Grid::line_open`], on cells at least `need` from blocked ground
    /// and costing no more than `max_cost`.
    pub(super) fn line_within(
        &self,
        a: u32,
        b: u32,
        need: u8,
        max_cost: u8,
        work: &mut u32,
    ) -> bool {
        let open = |x: i32, y: i32| self.fits(x, y, need, max_cost);
        let (mut x, mut y) = self.xy(a);
        let (x1, y1) = self.xy(b);
        let (nx, ny) = ((x1 - x).abs(), (y1 - y).abs());
        let (sx, sy) = ((x1 - x).signum(), (y1 - y).signum());
        if !open(x, y) {
            return false;
        }
        let (mut ix, mut iy) = (0, 0);
        while ix < nx || iy < ny {
            *work += 1;
            let decision = (1 + 2 * ix) * ny - (1 + 2 * iy) * nx;
            if decision == 0 {
                if !open(x + sx, y) || !open(x, y + sy) {
                    return false;
                }
                x += sx;
                y += sy;
                ix += 1;
                iy += 1;
            } else if decision < 0 {
                x += sx;
                ix += 1;
            } else {
                y += sy;
                iy += 1;
            }
            if !open(x, y) {
                return false;
            }
        }
        true
    }

    /// Whether the straight walk from `p` to `q` (map positions) stays on
    /// cells at least `need` from blocked ground and costing no more than
    /// `max_cost`: every cell the line passes through, and both cells
    /// beside a corner it passes exactly through. What a regiment marching
    /// from `p` to `q` touches, wherever in their cells the two lie (a line
    /// between cell centres, as [`Grid::line_within`] checks, can miss the
    /// corner of a cell a regiment starting off-centre clips). Adds the
    /// cells checked to `work`.
    pub(super) fn segment_within(
        &self,
        p: FxVec2,
        q: FxVec2,
        need: u8,
        max_cost: u8,
        work: &mut u32,
    ) -> bool {
        let ok = |x: i32, y: i32| self.fits(x, y, need, max_cost);
        // In cells, 16 bits of fraction.
        const ONE: i64 = 1 << 16;
        let cells = |v: Fx| i64::from(v.raw()) * i64::from(CELLS_PER_TILE);
        let (x0, y0, x1, y1) = (cells(p.x), cells(p.y), cells(q.x), cells(q.y));
        let (mut x, mut y) = ((x0 >> 16) as i32, (y0 >> 16) as i32);
        let (ex, ey) = ((x1 >> 16) as i32, (y1 >> 16) as i32);
        if !ok(x, y) {
            return false;
        }
        let (sx, sy) = ((x1 - x0).signum() as i32, (y1 - y0).signum() as i32);
        let (adx, ady) = ((x1 - x0).abs(), (y1 - y0).abs());
        // Distance along each axis from the start to the next cell edge
        // the line crosses on it; the line reaches the x edge first when
        // `bx / adx < by / ady`.
        let edge = |v: i64, s: i32| match s {
            1 => ONE - (v & (ONE - 1)),
            -1 => v & (ONE - 1),
            _ => 0,
        };
        let (mut bx, mut by) = (edge(x0, sx), edge(y0, sy));
        // A start exactly on a cell's low edge, heading back across it: the
        // walk is in the cell beyond at once (both beside a corner).
        let (back_x, back_y) = (sx < 0 && bx == 0, sy < 0 && by == 0);
        if back_x && back_y && !(ok(x - 1, y) && ok(x, y - 1)) {
            return false;
        }
        if back_x {
            x -= 1;
            bx = ONE;
        }
        if back_y {
            y -= 1;
            by = ONE;
        }
        if (back_x || back_y) && !ok(x, y) {
            return false;
        }
        while x != ex || y != ey {
            *work += 1;
            // Each factor is under 2^31 on any side under 2^15 cells.
            let (tx, ty) = (bx * ady, by * adx);
            let step_x = sx != 0 && x != ex && (sy == 0 || y == ey || tx <= ty);
            let step_y = sy != 0 && y != ey && (sx == 0 || x == ex || ty <= tx);
            if step_x && step_y {
                // Exactly through a corner: both cells beside it.
                if !ok(x + sx, y) || !ok(x, y + sy) {
                    return false;
                }
            }
            if step_x {
                x += sx;
                bx += ONE;
            }
            if step_y {
                y += sy;
                by += ONE;
            }
            if !(step_x || step_y) {
                break; // can't happen: one axis always has a cell to go
            }
            if !ok(x, y) {
                return false;
            }
        }
        true
    }

    /// What walking straight from `p` to `q` costs a regiment wanting
    /// `berth`, in the units of [`Grid::step_cost`]: the weights of the
    /// cells under it, sampled every cell along its longer axis. Adds the
    /// cells sampled to `work`.
    pub(super) fn segment_cost(&self, p: FxVec2, q: FxVec2, berth: u8, work: &mut u32) -> u32 {
        let cells = |v: Fx| i64::from(v.raw()) * i64::from(CELLS_PER_TILE);
        let (dx, dy) = (cells(q.x - p.x), cells(q.y - p.y));
        // Samples: one a cell along the longer axis, and both ends.
        let n = (dx.abs().max(dy.abs()) >> 16).max(1);
        *work += n as u32 + 1;
        let mut sum = 0u64;
        for k in 0..=n {
            let at = FxVec2::new(
                Fx::from_raw((i64::from(p.x.raw()) + i64::from((q.x - p.x).raw()) * k / n) as i32),
                Fx::from_raw((i64::from(p.y.raw()) + i64::from((q.y - p.y).raw()) * k / n) as i32),
            );
            let w = u64::from(self.weight(self.cell_at(at), berth));
            // The ends count half, as a step's two cells do.
            sum += if k == 0 || k == n { w } else { 2 * w };
        }
        // A step of one cell costs 5 x (its two weights); the walk is
        // `length` cells long over `n` steps.
        let length = (q - p).length();
        let length_cells = i64::from(length.raw()) * i64::from(CELLS_PER_TILE);
        (sum as i64 * 5 * length_cells / (n << 16)).clamp(0, i64::from(u32::MAX)) as u32
    }

    /// The nearest open cell to `c` within `radius` cells (in the given
    /// area, if any), nearest by straight-line distance.
    pub(super) fn nearest_open(
        &self,
        c: u32,
        area: Option<u32>,
        radius: i32,
        work: &mut u32,
    ) -> Option<u32> {
        self.nearest_open_where(c, area, radius, work, |_| true)
    }

    /// [`Grid::nearest_open`], of the cells `ok` takes.
    pub(super) fn nearest_open_where(
        &self,
        c: u32,
        area: Option<u32>,
        radius: i32,
        work: &mut u32,
        ok: impl Fn(u32) -> bool,
    ) -> Option<u32> {
        let (cx, cy) = self.xy(c);
        let mut best: Option<(i32, u32)> = None;
        let consider = |x: i32, y: i32, best: &mut Option<(i32, u32)>| {
            if !self.open(x, y) {
                return;
            }
            let cell = self.idx(x, y);
            if area.is_some_and(|a| self.area.get(cell as usize) != a) || !ok(cell) {
                return;
            }
            let d = (x - cx) * (x - cx) + (y - cy) * (y - cy);
            if best.is_none_or(|(bd, _)| d < bd) {
                *best = Some((d, cell));
            }
        };
        for r in 1..=radius {
            if best.is_some_and(|(d, _)| r * r > d) {
                break;
            }
            *work += 8 * r as u32;
            for dx in -r..=r {
                consider(cx + dx, cy - r, &mut best);
                consider(cx + dx, cy + r, &mut best);
            }
            for dy in 1 - r..r {
                consider(cx - r, cy + dy, &mut best);
                consider(cx + r, cy + dy, &mut best);
            }
        }
        best.map(|(_, cell)| cell)
    }

    /// The nearest cell at least `berth` from blocked ground within as
    /// many cells of `c` as `c` falls short of that, in `c`'s area and in
    /// plain sight of it: `c` itself if it has the berth already.
    pub(super) fn fitting(&self, c: u32, berth: u8, work: &mut u32) -> Option<u32> {
        let have = self.clear[c as usize];
        if have >= berth {
            return Some(c);
        }
        let r = i32::from(berth - have);
        let (cx, cy) = self.xy(c);
        let area = self.area.get(c as usize);
        // (distance squared, cell) of the nearest so far.
        let mut best: Option<(i32, u32)> = None;
        for y in cy - r..=cy + r {
            for x in cx - r..=cx + r {
                *work += 1;
                if !self.open(x, y) {
                    continue;
                }
                let m = self.idx(x, y);
                let d = (x - cx) * (x - cx) + (y - cy) * (y - cy);
                if self.clear[m as usize] >= berth
                    && best.is_none_or(|(near, _)| d < near)
                    && self.area.get(m as usize) == area
                    && self.line_open(c, m, work)
                {
                    best = Some((d, m));
                }
            }
        }
        best.map(|(_, m)| m)
    }
}

impl Grid {
    /// The grid of the cells' `costs`, `side` cells across, with nothing
    /// standing on it.
    #[cfg(test)]
    pub(super) fn build(costs: &[u8], side: i32) -> Grid {
        Grid::build_standing(costs, side, core::iter::empty(), Vec::new())
    }

    /// The grid of the cells' `costs` with something standing on each of
    /// `standing`'s tiles, as a building would, and the tiles' `going`
    /// (see [`super::Nav::standing`]).
    pub(super) fn build_standing(
        costs: &[u8],
        side: i32,
        standing: impl Iterator<Item = [i32; 4]>,
        going: Vec<u8>,
    ) -> Grid {
        let n = (side * side) as usize;
        let mut grid = Grid {
            side,
            cost: Cells::none(),
            ground: Cells::from_slice(costs),
            going: Cells::from_slice(&going),
            built: Cells::new(n, 0),
            opened: Cells::none(),
            flooded: Cells::none(),
            exposed: Cells::none(),
            barred: Cells::none(),
            bridged: Cells::none(),
            frozen: false,
            clear: Cells::new(n, 0),
            area: Areas::new(n),
            areas: 0,
            sectors: (side + SECTOR - 1) / SECTOR,
            node_cell: Vec::new(),
            pair_first: Vec::new(),
            sector_first: Vec::new(),
            sector_nodes: Vec::new(),
            edge_first: Vec::new(),
            edge_to: Vec::new(),
            edge_cost: Vec::new(),
            node_room: 0,
        };
        let cost: Vec<u8> = (0..n).map(|i| grid.priced(i, grid.ground[i])).collect();
        grid.cost = Cells::from_slice(&cost);
        for t in standing {
            let Some([x0, y0, x1, y1]) = grid.cells(t) else {
                continue;
            };
            for cy in y0..y1 {
                for cx in x0..x1 {
                    let i = grid.idx(cx, cy) as usize;
                    grid.built[i] = grid.built[i].saturating_add(1);
                    grid.cost[i] = BLOCKED;
                }
            }
        }
        grid.measure_clearance_in([0, 0, side, side]);
        grid.number_areas();
        grid.place_portals(None);
        grid.link_portals(&mut Search::new());
        grid.node_room = grid.node_room();
        grid
    }

    /// The most the portal search's heap may hold over this grid's graph:
    /// every link, and each end's links into its sector, with room to
    /// spare.
    pub(super) fn node_room(&self) -> usize {
        let (_, edges, most) = Search::room(self);
        edges + 2 * most + 8
    }

    /// The cells of the tiles `x..x + w` × `y..y + d`: `[x0, y0, x1, y1]`,
    /// ends exclusive. `None` unless there are some and all are on the map.
    pub(super) fn cells(&self, [x, y, w, d]: [i32; 4]) -> Option<[i32; 4]> {
        let c = [x, y, x + w, y + d].map(|v| v * CELLS_PER_TILE);
        let on = |v: i32| (0..=self.side).contains(&v);
        (c.iter().all(|&v| on(v)) && c[0] < c[2] && c[1] < c[3]).then_some(c)
    }

    /// The portals on a sector's east edge (or its south one), onto the end
    /// of `pairs`, as (cell on this side, cell on the other): in each
    /// stretch where open cells face each other across it, on the pair of
    /// cells furthest from blocked ground (the middlemost of those), so
    /// routes cross where there is most room.
    pub(super) fn edge_portals(&self, s: u32, east: bool, pairs: &mut Vec<(u32, u32)>) {
        let (x0, y0, x1, y1) = self.sector_bounds(s);
        let (span, outer) = if east { (y0..y1, x1) } else { (x0..x1, y1) };
        if outer >= self.side {
            return; // the map's edge
        }
        let cells = |t: i32| {
            if east {
                (self.idx(outer - 1, t), self.idx(outer, t))
            } else {
                (self.idx(t, outer - 1), self.idx(t, outer))
            }
        };
        let clear = &self.clear;
        let add_run = |pairs: &mut Vec<(u32, u32)>, a: i32, b: i32| {
            let len = b - a;
            let pieces = (len + PORTAL_SPAN - 1) / PORTAL_SPAN;
            for j in 0..pieces {
                let (pa, pb) = (a + j * len / pieces, a + (j + 1) * len / pieces);
                let middle = (pa + pb - 1) / 2;
                let room = |t: i32| {
                    let (u, v) = cells(t);
                    clear[u as usize].min(clear[v as usize])
                };
                let best = (pa..pb)
                    .max_by_key(|&t| (room(t), -(t - middle).abs(), -t))
                    .unwrap_or(middle);
                pairs.push(cells(best));
            }
        };
        let mut run = None;
        for t in span.start..=span.end {
            let both = t < span.end && {
                let (a, b) = cells(t);
                self.open_cell(a) && self.open_cell(b)
            };
            match (both, run) {
                (true, None) => run = Some(t),
                (false, Some(a)) => {
                    add_run(pairs, a, t);
                    run = None;
                }
                _ => {}
            }
        }
    }

    /// Put portals on every sector's edges (see [`Grid::edge_portals`]).
    /// With `old`, the graph before a change and the portals now on the
    /// edges it may have moved any on, every other edge keeps its old ones.
    pub(super) fn place_portals(&mut self, old: Option<(&reblock::OldGraph, &reblock::Moving)>) {
        // (cell on one side, cell on the other) for each portal.
        let mut pairs: Vec<(u32, u32)> = Vec::new();
        let edges = 2 * (self.sectors * self.sectors) as usize;
        let mut pair_first = Vec::with_capacity(edges + 1);
        pair_first.push(0);
        for e in 0..edges {
            match old {
                Some((old, moving)) => match moving.on(e) {
                    Some(now) => pairs.extend_from_slice(now),
                    None => {
                        for k in old.pair_first[e]..old.pair_first[e + 1] {
                            let k = 2 * k as usize;
                            pairs.push((old.node_cell[k], old.node_cell[k + 1]));
                        }
                    }
                },
                None => self.edge_portals(e as u32 / 2, e % 2 == 0, &mut pairs),
            }
            pair_first.push(pairs.len() as u32);
        }
        self.pair_first = pair_first;
        self.node_cell = pairs.into_iter().flat_map(|(a, b)| [a, b]).collect();
        // Group the nodes by sector.
        let sectors = (self.sectors * self.sectors) as usize;
        self.sector_first = vec![0; sectors + 1];
        for &c in &self.node_cell {
            let s = self.sector_of(c) as usize;
            self.sector_first[s + 1] += 1;
        }
        for s in 0..sectors {
            self.sector_first[s + 1] += self.sector_first[s];
        }
        let mut fill = self.sector_first.clone();
        self.sector_nodes = vec![0; self.node_cell.len()];
        for (n, &c) in self.node_cell.iter().enumerate() {
            let s = self.sector_of(c) as usize;
            self.sector_nodes[fill[s] as usize] = n as u32;
            fill[s] += 1;
        }
    }

    /// Link each portal node to its partner across the edge and to every
    /// node it can reach inside its own sector, with the walking cost.
    fn link_portals(&mut self, search: &mut Search) {
        let nodes = self.node_cell.len();
        let costs: Vec<Vec<u32>> = (0..self.sector_first.len() - 1)
            .map(|sec| self.sector_costs(search, sec))
            .collect();
        let place = reblock::places(&self.sector_first, &self.sector_nodes, nodes);
        let (mut first, mut to, mut cost) = (Vec::with_capacity(nodes + 1), Vec::new(), Vec::new());
        first.push(0);
        for (u, &at) in place.iter().enumerate() {
            self.link_across(u, reblock::partner(u), &mut to, &mut cost);
            let sec = self.sector_of(self.node_cell[u]) as usize;
            self.link_within(u, at, &costs[sec], &mut to, &mut cost);
            first.push(to.len() as u32);
        }
        self.edge_first = first;
        self.edge_to = to;
        self.edge_cost = cost;
    }

    /// Node `u`'s first link: to its partner `p` across the sector edge.
    pub(super) fn link_across(&self, u: usize, p: u32, to: &mut Vec<u32>, cost: &mut Vec<u32>) {
        to.push(p);
        cost.push(self.step_cost(
            self.node_cell[u],
            self.node_cell[p as usize],
            false,
            GRAPH_BERTH,
        ));
    }

    /// Node `u`'s links to the other nodes it can reach inside its sector,
    /// in their order there, from the sector's [`Grid::sector_costs`];
    /// `place` is `u`'s own place in that order.
    pub(super) fn link_within(
        &self,
        u: usize,
        place: u32,
        costs: &[u32],
        to: &mut Vec<u32>,
        cost: &mut Vec<u32>,
    ) {
        let nodes = self.nodes_in(self.sector_of(self.node_cell[u]) as usize);
        let row = &costs[place as usize * nodes.len()..][..nodes.len()];
        for (k, (&v, &c)) in nodes.iter().zip(row).enumerate() {
            if k != place as usize && c != NONE {
                to.push(v);
                cost.push(c);
            }
        }
    }

    /// The walking cost between every two portal nodes of sector `sec`
    /// inside it (row by row, in the sector's order; [`NONE`] where there
    /// is no way). A way costs the same both ways, so each node's search
    /// only looks for the nodes after it, in its own area.
    pub(super) fn sector_costs(&self, search: &mut Search, sec: usize) -> Vec<u32> {
        let nodes = self.nodes_in(sec);
        let n = nodes.len();
        let mut costs = vec![NONE; n * n];
        if n < 2 {
            return costs;
        }
        let (x0, y0, x1, y1) = self.sector_bounds(sec as u32);
        let ground = self.sector_ground(sec);
        let cells: Vec<u32> = nodes.iter().map(|&u| self.node_cell[u as usize]).collect();
        if let Some(found) = search.linked(sec as u32, &cells, &ground) {
            return found.to_vec();
        }
        search.within.weigh(x1 - x0, y1 - y0, |x, y| {
            let c = (y * SECTOR + x) as usize;
            if ground.clear[c] >= CLEARANCE {
                weigh(ground.cost[c], ground.clear[c], GRAPH_BERTH)
            } else {
                0
            }
        });
        let place = |c: u32| {
            let (x, y) = self.xy(c);
            (x - x0, y - y0)
        };
        let area = |c: u32| self.area.get(c as usize);
        let (mut after, mut to, mut found) = (Vec::new(), Vec::new(), Vec::new());
        for (a, &from) in cells.iter().enumerate() {
            after.clear();
            after.extend((a + 1..n).filter(|&b| area(cells[b]) == area(from)));
            to.clear();
            to.extend(after.iter().map(|&b| place(cells[b])));
            search.within.costs(place(from), &to, &mut found);
            for (&b, &cost) in after.iter().zip(&found) {
                costs[a * n + b] = cost;
                costs[b * n + a] = cost;
            }
        }
        search.remember(sec as u32, cells, ground, &costs);
        costs
    }

    /// What sector `sec`'s links read of its cells.
    fn sector_ground(&self, sec: usize) -> SectorGround {
        let (x0, y0, x1, y1) = self.sector_bounds(sec as u32);
        let mut ground = SectorGround {
            cost: [0; SECTOR_CELLS],
            clear: [0; SECTOR_CELLS],
        };
        for y in y0..y1 {
            let at = self.idx(x0, y) as usize;
            let row = ((y - y0) * SECTOR) as usize..((y - y0) * SECTOR + x1 - x0) as usize;
            self.cost.read(at, &mut ground.cost[row.clone()]);
            self.clear.read(at, &mut ground.clear[row]);
        }
        for clear in &mut ground.clear {
            *clear = (*clear).min(GRAPH_BERTH);
        }
        ground
    }

    /// The portal nodes of sector `s`, in order.
    pub(super) fn nodes_in(&self, s: usize) -> &[u32] {
        &self.sector_nodes[self.sector_first[s] as usize..self.sector_first[s + 1] as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_fixed::Pcg32;

    #[test]
    fn a_straight_walk_is_checked_through_every_cell_it_crosses() {
        // Random blocked cells and random walks, many starting or ending on
        // cell edges: a walk passed as clear never touches a blocked cell
        // anywhere along it.
        let side = 24;
        let mut rng = Pcg32::new(5, 3);
        let mut costs = vec![1u8; (side * side) as usize];
        for c in &mut costs {
            if rng.below(6) == 0 {
                *c = BLOCKED;
            }
        }
        let g = Grid::build(&costs, side);
        // A position in cells, in halves or in finer steps, as tiles.
        let at = |rng: &mut Pcg32| {
            let raw = if rng.below(2) == 0 {
                rng.below(2 * side as u32) as i32 * (1 << 15)
            } else {
                rng.below((side as u32) << 16) as i32
            };
            Fx::from_raw(raw / CELLS_PER_TILE)
        };
        let mut passed = 0;
        for _ in 0..4000 {
            let (p, q) = (
                FxVec2::new(at(&mut rng), at(&mut rng)),
                FxVec2::new(at(&mut rng), at(&mut rng)),
            );
            if !g.segment_within(p, q, CLEARANCE, u8::MAX, &mut 0) {
                continue;
            }
            passed += 1;
            for k in 0..=512i64 {
                let along = |a: Fx, b: Fx| {
                    Fx::from_raw(
                        (i64::from(a.raw()) + (i64::from(b.raw()) - i64::from(a.raw())) * k / 512)
                            as i32,
                    )
                };
                let m = FxVec2::new(along(p.x, q.x), along(p.y, q.y));
                assert!(
                    g.cost[g.cell_at(m) as usize] != BLOCKED,
                    "{p:?} to {q:?} crosses blocked ground at {m:?}"
                );
            }
        }
        assert!(passed > 200, "{passed}");
        // The case that slipped through: a start on a cell's west edge,
        // heading west.
        let mut costs = vec![1u8; (side * side) as usize];
        costs[(side + 2) as usize] = BLOCKED; // cell (2, 1)
        let g = Grid::build(&costs, side);
        let tiles = |x: i32, y: i32| FxVec2::new(Fx::from_raw(x << 14), Fx::from_raw(y << 14));
        // Cells (4.0, 0.5) to (1.5, 3.5), in quarter tiles.
        assert!(!g.segment_within(tiles(8, 1), tiles(3, 7), CLEARANCE, u8::MAX, &mut 0));
    }
}
