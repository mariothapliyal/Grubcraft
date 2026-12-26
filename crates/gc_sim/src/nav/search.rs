//! Searching the portals for a way, sector by sector.

use alloc::collections::BinaryHeap;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Reverse;

use gc_fixed::FxVec2;

use crate::nav::grid::Grid;
use crate::nav::sector::SectorSearch;
use crate::nav::smoothing::{smooth, tighten};
use crate::nav::{
    BLOCKED, CELLS_PER_TILE, DIRS, NONE, PORTAL_SPAN, SECTOR, SECTOR_CELLS, SNAP_GOAL, SNAP_START,
    reblock,
};
use crate::room::Room;

/// Work one search step counts as (see [`super::WORK_PER_TICK`]).
const POP_WORK: u32 = 4;

/// Portals a route is filled in through, cell by cell (about eight
/// sectors, 128 tiles): more than its waypoints usually reach, and a long
/// route's search costs a part of the work and spreads the rest over the
/// march instead of spending it all on the tick it was ordered.
const FILL_PORTALS: usize = 16;

/// Most cells a search inside one sector may have waiting (eight for each
/// cell of the sector, and a few): what comes beyond that is left out.
const SECTOR_HEAP: usize = SECTOR_CELLS * 8 + 8;

/// Upper bound on cells in one route before smoothing.
const CHAIN_CAPACITY: usize = 32_768;

/// Scratch space for searches, reserved up front so ticks never allocate.
#[derive(Clone)]
pub(super) struct Search {
    /// Search within one sector, indexed by cell within the sector.
    g: Vec<u32>,
    parent: Vec<u32>,
    seen: Vec<u32>,
    stamp: u32,
    /// [`SECTOR_HEAP`] entries at most.
    heap: BinaryHeap<Reverse<(u32, u32)>>,
    /// Search over the portal graph (two extra nodes: start and goal).
    node_g: Vec<u32>,
    node_parent: Vec<u32>,
    node_seen: Vec<u32>,
    /// Cost from each node to the goal, for nodes in the goal's sector.
    to_goal: Vec<u32>,
    node_stamp: u32,
    node_heap: BinaryHeap<Reverse<(u32, u32)>>,
    links: Vec<(u32, u32)>,
    /// Cells of the portal route: start, portals, goal.
    coarse: Vec<u32>,
    /// Cells of the route being built, before smoothing.
    pub(super) chain: Room<u32>,
    pub(super) work: u32,
    /// What a change made on several grids has found so far, kept while it
    /// lasts; `None` at any other time.
    pub(super) shared: Option<Shared>,
    /// Room for [`Grid::sector_costs`].
    pub(super) within: SectorSearch,
}

/// What a change made on several grids found on those it was made on
/// already, to spare the rest finding it again.
#[derive(Clone, Default)]
pub(super) struct Shared {
    /// The sectors linked (see [`Search::linked`]).
    linked: Vec<Linked>,
    /// The first grid's change (see [`Grid::follow`]).
    pub(super) first: Option<reblock::First>,
}

/// A sector's links within it as [`Grid::sector_costs`] found them, and
/// all they were found from: the sector's ground and its nodes' cells.
#[derive(Clone)]
struct Linked {
    sec: u32,
    ground: SectorGround,
    cells: Vec<u32>,
    costs: Vec<u32>,
}

/// All that links in a sector read of its cells, row by row: what each
/// costs, and its clearance up to [`super::GRAPH_BERTH`] (0 past the map's edge).
#[derive(Clone, PartialEq)]
pub(super) struct SectorGround {
    pub(super) cost: [u8; SECTOR_CELLS],
    pub(super) clear: [u8; SECTOR_CELLS],
}

impl Search {
    /// Room for searches over `grid`'s portal graph.
    #[cfg(test)]
    pub(super) fn for_grid(grid: &Grid) -> Search {
        let mut search = Search::new();
        search.fit(grid);
        search
    }

    /// Room for searches over each of `grids`' portal graphs.
    pub(super) fn for_grids(grids: &[Arc<Grid>]) -> Search {
        let mut search = Search::new();
        for g in grids {
            search.fit(g);
        }
        search
    }

    /// Nodes, links and the most nodes in one sector, in `grid`'s graph.
    pub(super) fn room(grid: &Grid) -> (usize, usize, usize) {
        let most = grid
            .sector_first
            .windows(2)
            .map(|w| (w[1] - w[0]) as usize)
            .max()
            .unwrap_or(0);
        (grid.node_cell.len(), grid.edge_to.len(), most)
    }

    /// Make room for searches over `grid`'s portal graph (a new one, or
    /// one that changed, see `Grid::link_changed`), keeping what is already
    /// reserved: one search serves every side's grid (see [`super::Nav`]).
    pub(super) fn fit(&mut self, grid: &Grid) {
        let (nodes, _, most) = Search::room(grid);
        if self.node_g.len() < nodes + 2 {
            self.node_g.resize(nodes + 2, 0);
            self.node_parent.resize(nodes + 2, NONE);
            self.node_seen.resize(nodes + 2, 0);
            self.to_goal.resize(nodes + 2, 0);
        }
        // `reserve` makes room beyond what is there, so at least this much.
        self.node_heap.reserve(grid.node_room);
        self.links.reserve(most);
        self.coarse.reserve(nodes + 2);
    }

    /// Room for searches inside a sector; [`Search::fit`] makes room for a
    /// grid's portal graph.
    pub(super) fn new() -> Search {
        let cells = SECTOR_CELLS;
        Search {
            g: vec![0; cells],
            parent: vec![NONE; cells],
            seen: vec![0; cells],
            stamp: 0,
            heap: BinaryHeap::with_capacity(SECTOR_HEAP),
            node_g: vec![0; 2],
            node_parent: vec![NONE; 2],
            node_seen: vec![0; 2],
            to_goal: vec![0; 2],
            node_stamp: 0,
            node_heap: BinaryHeap::with_capacity(8),
            links: Vec::new(),
            coarse: Vec::with_capacity(2),
            chain: Room::of(CHAIN_CAPACITY),
            work: 0,
            shared: None,
            within: SectorSearch::new(),
        }
    }

    /// The links of sector `sec`, with nodes at `cells`, found earlier in
    /// this change on a grid whose sector's ground is the same: a sector's
    /// links depend on nothing else. (Which of its nodes share an area only
    /// spares searches for nodes that can't be reached.) A gate swinging
    /// changes the same sectors alike on every grid that sees it shut, so
    /// each is searched once, not once a side.
    pub(super) fn linked(&self, sec: u32, cells: &[u32], ground: &SectorGround) -> Option<&[u32]> {
        (self.shared.as_ref()?.linked.iter())
            .find(|l| l.sec == sec && l.cells == cells && l.ground == *ground)
            .map(|l| l.costs.as_slice())
    }

    /// Keep sector `sec`'s links for [`Search::linked`], while a change on
    /// several grids lasts.
    pub(super) fn remember(
        &mut self,
        sec: u32,
        cells: Vec<u32>,
        ground: SectorGround,
        costs: &[u32],
    ) {
        if let Some(shared) = &mut self.shared {
            shared.linked.push(Linked {
                sec,
                ground,
                cells,
                costs: costs.to_vec(),
            });
        }
    }

    /// Search inside sector `sec` from cell `from`. With a goal, A* until it
    /// is reached; without one, every reachable cell of the sector. Returns
    /// whether the goal was reached (true without a goal). Afterwards
    /// [`Search::cost_to`] gives the cost to each cell reached.
    fn sector(&mut self, grid: &Grid, sec: u32, from: u32, to: Option<u32>, berth: u8) -> bool {
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            self.seen.fill(0);
            self.stamp = 1;
        }
        let (x0, y0, x1, y1) = grid.sector_bounds(sec);
        let local = |c: u32| {
            let (x, y) = grid.xy(c);
            ((y - y0) * SECTOR + (x - x0)) as usize
        };
        let h = |c: u32| to.map_or(0, |t| grid.estimate(c, t));
        self.heap.clear();
        let l0 = local(from);
        self.seen[l0] = self.stamp;
        self.g[l0] = 0;
        self.parent[l0] = NONE;
        self.heap.push(Reverse((h(from), l0 as u32)));
        while let Some(Reverse((f, l))) = self.heap.pop() {
            self.work += POP_WORK;
            let l = l as usize;
            let (x, y) = (x0 + l as i32 % SECTOR, y0 + l as i32 / SECTOR);
            let c = grid.idx(x, y);
            let g = self.g[l];
            if f != g + h(c) {
                continue; // a stale entry; the cell was reached more cheaply since
            }
            if Some(c) == to {
                return true;
            }
            let here = grid.weight(c, berth);
            for (k, &(dx, dy)) in DIRS.iter().enumerate() {
                let (nx, ny) = (x + dx, y + dy);
                if nx < x0 || ny < y0 || nx >= x1 || ny >= y1 || !grid.open(nx, ny) {
                    continue;
                }
                let diagonal = k >= 4;
                if diagonal && !(grid.open(x + dx, y) && grid.open(x, y + dy)) {
                    continue;
                }
                let n = grid.idx(nx, ny);
                let nl = ((ny - y0) * SECTOR + (nx - x0)) as usize;
                // As `grid.step_cost`, with this cell's weight found once.
                let ng = g + if diagonal { 7 } else { 5 } * (here + grid.weight(n, berth));
                if (self.seen[nl] != self.stamp || ng < self.g[nl]) && self.heap.len() < SECTOR_HEAP
                {
                    self.seen[nl] = self.stamp;
                    self.g[nl] = ng;
                    self.parent[nl] = l as u32;
                    self.heap.push(Reverse((ng + h(n), nl as u32)));
                }
            }
        }
        to.is_none()
    }

    /// Cost to `c` found by the last [`Search::sector`] in sector `sec`.
    fn cost_to(&self, grid: &Grid, sec: u32, c: u32) -> Option<u32> {
        let (x0, y0, _, _) = grid.sector_bounds(sec);
        let (x, y) = grid.xy(c);
        let l = ((y - y0) * SECTOR + (x - x0)) as usize;
        (self.seen[l] == self.stamp).then_some(self.g[l])
    }

    /// Append the cells of the last sector search's route to `to` (after
    /// its first cell) to the chain. Returns false if the chain is full.
    fn append_sector_route(&mut self, grid: &Grid, sec: u32, to: u32) -> bool {
        let (x0, y0, _, _) = grid.sector_bounds(sec);
        let start = self.chain.len();
        let (x, y) = grid.xy(to);
        let mut l = ((y - y0) * SECTOR + (x - x0)) as u32;
        while self.parent[l as usize] != NONE {
            if self.chain.is_full() {
                self.chain.truncate(start);
                return false;
            }
            self.chain
                .push(grid.idx(x0 + l as i32 % SECTOR, y0 + l as i32 / SECTOR));
            l = self.parent[l as usize];
        }
        self.chain[start..].reverse();
        true
    }

    /// Portal nodes of `sec` reachable from cell `c`, with their costs, into
    /// `self.links`. Nodes in plain sight are linked by distance. That is
    /// enough: every node reachable inside the sector is linked to the ones
    /// in sight by the graph's own edges. Only when none is in sight is the
    /// sector searched.
    fn link(&mut self, grid: &Grid, sec: u32, c: u32, berth: u8) {
        self.links.clear();
        let nodes = &grid.sector_nodes[grid.sector_first[sec as usize] as usize
            ..grid.sector_first[sec as usize + 1] as usize];
        for &n in nodes {
            let cell = grid.node_cell[n as usize];
            if grid.line_open(c, cell, &mut self.work) {
                self.links.push((n, grid.estimate(c, cell)));
            }
        }
        if !self.links.is_empty() {
            return;
        }
        self.sector(grid, sec, c, None, berth);
        for &n in nodes {
            if let Some(cost) = self.cost_to(grid, sec, grid.node_cell[n as usize]) {
                self.links.push((n, cost));
            }
        }
    }

    /// A* over the portal graph from cell `from` to cell `to`. On success the
    /// coarse route holds `from`, the portal cells in order, and `to`.
    fn portals(&mut self, grid: &Grid, from: u32, to: u32, berth: u8) -> bool {
        let nodes = grid.node_cell.len() as u32;
        let (start, goal) = (nodes, nodes + 1);
        self.node_stamp = self.node_stamp.wrapping_add(1);
        if self.node_stamp == 0 {
            self.node_seen.fill(0);
            self.node_stamp = 1;
        }
        let stamp = self.node_stamp;
        // Links into the goal (costs are the same both ways); NONE: no link.
        let goal_sector = grid.sector_of(to);
        self.link(grid, goal_sector, to, berth);
        for &n in &grid.sector_nodes[grid.sector_first[goal_sector as usize] as usize
            ..grid.sector_first[goal_sector as usize + 1] as usize]
        {
            self.to_goal[n as usize] = NONE;
        }
        for &(n, cost) in &self.links {
            self.to_goal[n as usize] = cost;
        }
        let in_goal_sector =
            |n: u32| n < nodes && grid.sector_of(grid.node_cell[n as usize]) == goal_sector;
        let cell_of = |n: u32| {
            if n == start {
                from
            } else if n == goal {
                to
            } else {
                grid.node_cell[n as usize]
            }
        };
        // Plain A*, which finds the cheapest route: with ground priced by pace,
        // a greedier search walked straight into woods it should have gone
        // round.
        let h = |n: u32| grid.estimate(cell_of(n), to);

        self.link(grid, grid.sector_of(from), from, berth);
        self.node_heap.clear();
        self.node_seen[start as usize] = stamp;
        self.node_g[start as usize] = 0;
        self.node_parent[start as usize] = NONE;
        self.node_heap.push(Reverse((h(start), start)));
        let mut found = false;
        while let Some(Reverse((f, n))) = self.node_heap.pop() {
            self.work += POP_WORK;
            let g = self.node_g[n as usize];
            if f != g + h(n) {
                continue;
            }
            if n == goal {
                found = true;
                break;
            }
            let relax = |m: u32, cost: u32, s: &mut Search| {
                let ng = g + cost;
                if (s.node_seen[m as usize] != stamp || ng < s.node_g[m as usize])
                    && s.node_heap.len() < grid.node_room
                {
                    s.node_seen[m as usize] = stamp;
                    s.node_g[m as usize] = ng;
                    s.node_parent[m as usize] = n;
                    s.node_heap.push(Reverse((ng + h(m), m)));
                }
            };
            if n == start {
                for k in 0..self.links.len() {
                    let (m, cost) = self.links[k];
                    relax(m, cost, self);
                }
                continue;
            }
            for e in grid.edge_first[n as usize]..grid.edge_first[n as usize + 1] {
                relax(grid.edge_to[e as usize], grid.edge_cost[e as usize], self);
            }
            if in_goal_sector(n) && self.to_goal[n as usize] != NONE {
                let cost = self.to_goal[n as usize];
                relax(goal, cost, self);
            }
        }
        if !found {
            return false;
        }
        self.coarse.clear();
        let mut n = goal;
        while n != NONE {
            self.coarse.push(cell_of(n));
            n = self.node_parent[n as usize];
        }
        self.coarse.reverse();
        true
    }
}

/// Find a route from `from` to `to` for a regiment wanting `berth` (cells
/// kept between its centre and blocked ground, where there is room),
/// writing waypoints into `out`. Returns how many, and whether they stop
/// short of the goal (more to search for later); `None` when there is no
/// way there.
pub(super) fn find(
    grid: &Grid,
    s: &mut Search,
    from: FxVec2,
    to: FxVec2,
    berth: u8,
    out: &mut [FxVec2],
) -> Option<(usize, bool)> {
    // Too close to blocked ground to start: first step out to open ground.
    let mut start = grid.cell_at(from);
    let mut lead = false;
    if !grid.open_cell(start) {
        // Out of a flood, or deep water come back over a summer ford (on
        // a grid that has had low water), as far as a goal is looked for:
        // a wide ford's middle is further from its banks than ground is
        // from a wall.
        let deep = !grid.exposed.is_empty() && grid.ground[start as usize] == BLOCKED;
        let snap = if grid.is_flooded(start as usize) || deep {
            SNAP_GOAL
        } else {
            SNAP_START
        };
        start = grid.nearest_open(start, None, snap, &mut s.work)?;
        lead = true;
    }
    // A goal on blocked ground or cut off from the start: go as near as we can.
    let area = grid.area.get(start as usize);
    let mut goal = grid.cell_at(to);
    let mut goal_point = to;
    if !grid.open_cell(goal) || grid.area.get(goal as usize) != area {
        goal = grid.nearest_open(goal, Some(area), SNAP_GOAL, &mut s.work)?;
        goal_point = grid.centre(goal);
    }

    s.chain.clear();
    s.chain.push(start);
    let mut truncated = false;
    let mut via_portals = false;
    let (start_sector, goal_sector) = (grid.sector_of(start), grid.sector_of(goal));
    // A straight leg is only taken unsearched over ground no slower than
    // its quicker end (not across a wood or a ford between two open
    // fields): whether to go through or round is the search's to weigh,
    // and smoothing's (see `smooth`).
    let worst = |a: u32, b: u32| grid.cost[a as usize].min(grid.cost[b as usize]);
    let straight = |s: &mut Search, a: u32, b: u32| {
        grid.line_within(a, b, grid.need(a, b, berth), worst(a, b), &mut s.work)
    };
    // Where the march starts: here, or the open cell stepped out to.
    let start_point = if lead { grid.centre(start) } else { from };
    let need = grid.need(start, goal, berth);
    if grid.segment_within(
        start_point,
        goal_point,
        need,
        worst(start, goal),
        &mut s.work,
    ) {
        s.chain.push(goal);
    } else if start_sector == goal_sector && s.sector(grid, start_sector, start, Some(goal), berth)
    {
        truncated = !s.append_sector_route(grid, start_sector, goal);
    } else {
        if !s.portals(grid, start, goal, berth) {
            return None;
        }
        via_portals = true;
        // Fill in the legs between portals that aren't straight lines, as
        // far as [`FILL_PORTALS`]: the rest is searched again while the
        // regiment walks the last stretch of this part (see `Nav::reached`).
        let mut prev = start;
        for k in 1..s.coarse.len() {
            if k > FILL_PORTALS {
                truncated = true;
                break;
            }
            let c = s.coarse[k];
            if c == prev {
                continue;
            }
            let sec = grid.sector_of(prev);
            let filled = sec == grid.sector_of(c)
                && !straight(s, prev, c)
                && s.sector(grid, sec, prev, Some(c), berth)
                && s.append_sector_route(grid, sec, c);
            if !filled {
                if s.chain.is_full() {
                    truncated = true;
                    break;
                }
                s.chain.push(c);
            }
            prev = c;
        }
    }
    let (n, partial) = smooth(
        grid,
        s,
        lead,
        start_point,
        goal_point,
        truncated,
        berth,
        out,
    );
    if via_portals {
        spread_through_portals(grid, s, usize::from(lead), from, n, berth, out);
    }
    tighten(grid, s, usize::from(lead), from, n, berth, out);
    Some((n, partial))
}

/// Waypoints at portals sit where the portal is, the middle of its stretch
/// of sector edge, so regiments marching side by side would all funnel
/// through the same spot and pile into each other. Slide each portal
/// waypoint along its edge toward where the straight line from the
/// waypoint before to the next one that isn't a portal (a turn round
/// something, or the route's end) crosses it, by up to [`PORTAL_SPAN`]
/// cells, as long as the legs either side stay on open, plain (cost 1)
/// ground, as far from blocked ground as the route went (up to `berth`):
/// neighbours keep their spacing across open country, and the route still
/// bends where the search said. Waypoints before `skip` stay
/// put, as does the last. Only for routes that went through portals (the
/// search's coarse route lists them).
fn spread_through_portals(
    grid: &Grid,
    s: &mut Search,
    skip: usize,
    from: FxVec2,
    n: usize,
    berth: u8,
    out: &mut [FxVec2],
) {
    let portals = s.coarse.len().saturating_sub(1);
    let is_portal = |s: &Search, p: FxVec2| s.coarse[1..portals].contains(&grid.cell_at(p));
    let mut prev = if skip > 0 { out[skip - 1] } else { from };
    for i in skip..n.saturating_sub(1) {
        if !is_portal(s, out[i]) {
            prev = out[i];
            continue;
        }
        let c = grid.cell_at(out[i]);
        let (cx, cy) = grid.xy(c);
        // Portals sit on the cells either side of a sector edge: slide
        // along x on an edge between sectors above and below, along y on
        // one between sectors side by side.
        let on_edge = |v: i32| v % SECTOR == 0 || v % SECTOR == SECTOR - 1;
        let along_x = on_edge(cy) && !on_edge(cx);
        let aim = out[i + 1..n]
            .iter()
            .copied()
            .find(|&w| !is_portal(s, w))
            .unwrap_or(out[n - 1]);
        let (p, e, here) = if along_x {
            ((prev.y, prev.x), (aim.y, aim.x), (out[i].y, cx))
        } else {
            ((prev.x, prev.y), (aim.x, aim.y), (out[i].x, cy))
        };
        // Where the line from `prev` to `aim` crosses the edge, if it does.
        let (across, run) = (i64::from((e.0 - p.0).raw()), i64::from((e.1 - p.1).raw()));
        let to_edge = i64::from((here.0 - p.0).raw());
        if across == 0 || to_edge.signum() != across.signum() || to_edge.abs() > across.abs() {
            prev = out[i];
            continue;
        }
        let cross = i64::from(p.1.raw()) + run * to_edge / across;
        let target = ((cross * i64::from(CELLS_PER_TILE)) >> 16) as i32;
        let shift = (target - here.1).clamp(-PORTAL_SPAN, PORTAL_SPAN);
        let next = out[i + 1];
        let (from_cell, to_cell) = (grid.cell_at(prev), grid.cell_at(next));
        let need = grid.need3(from_cell, c, to_cell, berth);
        // Across plain ground only, unless the portal itself is in a ford
        // or on a slope: then across ground no worse than it, so blocks
        // wade a ford side by side instead of in one file.
        let max_cost = grid.cost[c as usize].max(1);
        for shift in [shift, shift * 3 / 4, shift / 2, shift / 4] {
            let (x, y) = if along_x {
                (cx + shift, cy)
            } else {
                (cx, cy + shift)
            };
            if shift == 0 || !grid.inside(x, y) {
                break;
            }
            let moved = grid.centre(grid.idx(x, y));
            if grid.legs_keep([prev, moved, next], need, max_cost, &mut s.work) {
                out[i] = moved;
                break;
            }
        }
        prev = out[i];
    }
}
