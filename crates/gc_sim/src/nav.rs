//! Pathfinding: where regiments can walk, and the routes they take.
//!
//! The map is a grid of half-tile cells, each with a cost: 0 is ground no
//! regiment can cross (cliffs, deep water), 1 is open, and higher costs are
//! slow going that routes avoid when they can. A regiment's centre may
//! stand on any cell that isn't blocked ([`CLEARANCE`]), so the walkable
//! ground is the ground drawn: a gap a tile wide between two buildings, or
//! between a cliff and the water, is a way through. "Open" below means a
//! cell a regiment's centre may stand on.
//!
//! The grid is cut into sectors of [`SECTOR`] x [`SECTOR`] cells. Where open
//! cells face each other across a sector edge there is a portal, and at load
//! every portal is linked to the others in its sector with the true walking
//! cost between them. A route is found in up to three steps:
//! 1. **Straight line:** if the goal is in plain sight, walk straight to it.
//! 2. **Portal search:** A* over the small portal graph, from the start's
//!    sector to the goal's.
//! 3. **Smoothing:** legs between portals that aren't straight lines are
//!    filled in cell by cell inside their sector, then the whole chain is
//!    pulled tight into a few waypoints the block marches between.
//!
//! A regiment's centre may go anywhere open, but its block is wider than
//! that: every route keeps a *berth* for it, the cells from its centre to
//! the edge of its block and a tile more (see [`Nav::plan`]). Cells closer
//! than the berth to blocked ground cost more to cross, so searches run
//! down the middle of a ford or a pass and swing wide round corners, and
//! the chain is never pulled tighter than the berth (or than the chain
//! itself went, through ground too narrow for it). Ground too narrow for
//! the whole block is where it narrows into a column (`Regiments::squeeze`).
//!
//! Searches are budgeted: requests queue up and each tick serves them in
//! order until [`WORK_PER_TICK`] units of work are spent (at least one request
//! a tick; more on a big map), so a hundred regiments ordered at
//! once can't stall a tick. Meanwhile a route just found is lent to those
//! still waiting that stand near it and go near where it goes (a group
//! ordered together), so they set off behind it at once (see
//! [`Nav::lend`]).
//! Regiments standing still for their route are served before those that
//! keep walking the way they have meanwhile (the rest of a long route, or
//! one near ground that changed), so nobody stops for a search it needn't.

use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use gc_fixed::{Fx, FxVec2};

use crate::orders::Wait;
use crate::passages::{self, Passage};
use crate::regiments::Regiments;
use crate::{MAX_PARTIES, PlayerId, StateHasher, UnitStats};

/// Grid cells along one tile.
pub const CELLS_PER_TILE: i32 = 2;
/// Sector edge, in cells (16 tiles).
pub const SECTOR: i32 = 32;
/// Cells a regiment's centre keeps from blocked ground: a cell is open when
/// the nearest blocked cell is at least this many steps away. One is any
/// cell that isn't blocked itself, so the narrowest way through is a tile
/// wide (two cells, each next to blocked ground), as wide as it looks. How
/// much room a block wants beyond that is its berth (see [`Nav::plan`]):
/// routes keep it where they can and narrow the block where they can't.
pub const CLEARANCE: u8 = 1;
/// Clearances are measured up to this many cells (16 tiles) and no further:
/// nothing asks about open ground wider than that, and it keeps a change of
/// ground (a building going up) from reaching across the map.
pub const CLEAR_CAP: u8 = 32;
/// Cost of a cell no regiment can enter.
pub const BLOCKED: u8 = 0;
/// Cost of a cell on a bridge's deck: open ground.
pub const DECK: u8 = 1;
/// Cost of deep water that low water has made wadeable (see
/// [`crate::flood`], "summer fords"): as a ford.
pub const SHALLOWS: u8 = FORD;
/// The map's cost of a ford or shallows cell (see `gc_map`), and of open
/// ground, which a frozen ford costs (see [`Nav::set_frozen`]).
pub const FORD: u8 = 3;
pub const OPEN: u8 = 1;
/// The map's cost of a cell on a steep slope.
pub const STEEP: u8 = 2;
/// The map gives each cell's cost in steps of open ground ([`OPEN`] 1,
/// [`FORD`] 3); the grid prices it in tenths of one, so that slow going
/// (woods, soft ground) can cost a little more than open ground: a cell
/// costs the map's cost times this, over the share of its pace the
/// ground lets a regiment keep (see [`price`]).
pub const OPEN_COST: u32 = 10;
/// The widest berth (cells from a block's centre that routes keep clear of
/// blocked ground) any regiment asks for: 8 tiles.
pub const MAX_BERTH: u8 = 16;
/// The berth the portal graph's links are costed for (a regiment of eight
/// files, four tiles across, wants about this much).
const GRAPH_BERTH: u8 = 8;
/// How far from a cell, in cells, the going is read for what crossing it
/// costs a block (see [`Grid::block_going_at`]): two tiles, about where
/// the outer files of a regiment in line stand, as the march looks at a
/// block's corners three eighths of its width out
/// ([`crate::Terrain::block_going`]).
pub(crate) const BODY_REACH: i32 = 2 * CELLS_PER_TILE;
/// Most a cell's cost is raised by being close to blocked ground: on the
/// very edge of open ground a step costs this much more than in the open.
const WALL_COST: u32 = 4 * OPEN_COST;
/// Waypoints stored per regiment. A longer route is followed in parts: when
/// the last leg of the stored waypoints starts, the rest is searched for.
pub const MAX_WAYPOINTS: usize = 16;
/// Search work allowed per tick, in `POP_WORK` (`nav/search.rs`) per search step and 1 per
/// cell checked along a line (route smoothing included), on a 256-tile map.
/// About 0.4 ms of searching, the pathfinding share of a tick in
/// docs/12-performance.md (estimated from instruction counts); at 32,000
/// it took about 0.65 ms in the ticks a whole army was ordered in, and set
/// the drill's slowest ticks.
pub const WORK_PER_TICK: u32 = 20_000;
/// The map side [`WORK_PER_TICK`] is for (256 tiles); a wider map short of
/// [`BIG_MAP_CELLS`] gets as much more as it is wider.
pub const WORK_MAP_CELLS: i32 = 256 * CELLS_PER_TILE;
/// More on a big map (at least [`BIG_MAP_CELLS`] across), whose routes
/// are longer and whose ticks have the big-map budget (5 ms against 2 ms,
/// docs/12-performance.md).
pub const BIG_MAP_WORK_PER_TICK: u32 = 64_000;
pub const BIG_MAP_CELLS: i32 = 512 * CELLS_PER_TILE;
/// Longest run of open sector edge one portal serves; longer runs get several.
const PORTAL_SPAN: i32 = 16;
/// How far (cells) to look for open ground when a regiment stands too close
/// to blocked ground to start a route, and when its goal is blocked or cut off.
const SNAP_START: i32 = 16;
const SNAP_GOAL: i32 = 64;
/// A target that jumps further than this in a tick is a new one: its route
/// is searched for afresh. One that drifts further than this in all from
/// where the route was found for (a chased enemy moving) has its route
/// looked at again (see [`Nav::follow`]), and less than this keeps it.
const RETARGET: Fx = Fx::from_int(3);
/// Ticks between looks at whether a target has drifted (half a second),
/// staggered by slot.
const FOLLOW_EVERY: u32 = 10;
/// How far (cells) from a regiment on blocked ground (pushed onto the edge
/// of a building or of deep water) another may stand to fight it (see
/// [`Nav::joined`]).
const BESIDE: i32 = 3;
/// How near (tiles, along each axis) a regiment waiting for a route must
/// stand to one just given its route, and its target be to that one's,
/// to be lent the route meanwhile (see [`Nav::lend`]).
const LEND_REACH: Fx = Fx::from_int(24);
/// Cells in a sector.
const SECTOR_CELLS: usize = (SECTOR * SECTOR) as usize;
const NONE: u32 = u32::MAX;

/// The eight neighbours; the last four are diagonals.
pub(crate) const DIRS: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (-1, 1),
    (1, -1),
    (-1, -1),
];

mod cells;
mod grid;
mod reblock;
mod room;
mod search;
mod sector;
mod smoothing;
pub(crate) use reblock::Door;

use grid::Grid;
use search::{Search, Shared, find};

/// A route: where the regiment is heading and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Route {
    /// No target.
    Idle,
    /// The target is in plain sight: walk straight to it.
    Direct,
    /// Following stored waypoints.
    Waypoints,
    /// Queued for a search.
    Waiting,
    /// No way there; stands still until the target moves.
    Failed,
    /// Queued for a search, but still walking the stored waypoints until
    /// it is served (the rest of a long route, or ground changed near the
    /// way ahead): it only stands if they end short of the target and it
    /// reaches their end first.
    Rerouting,
}

/// How a regiment weighs on the ground it walks: some ground bears the
/// lighter ones only (thick ice, a ford running high).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Load {
    /// Foot and light horse: they go wherever the ground is open.
    #[default]
    Foot = 0,
    /// Heavy cavalry and monsters: ice won't bear them.
    Heavy = 1,
    /// Siege engines: nor will they go into a ford that runs high.
    Engine = 2,
}

/// How many [`Load`]s there are.
const LOADS: usize = 3;
const VIEWS: usize = LOADS * MAX_PARTIES;
type Views = [u8; VIEWS];

/// What a regiment of `owner`'s that weighs `load` walks the map as: the
/// party every question asked of [`Nav`] takes. The owner alone asks as
/// foot.
#[inline]
pub fn tread(owner: PlayerId, load: Load) -> PlayerId {
    load as u8 * MAX_PARTIES as u8 + owner
}

/// The map's walkable ground and every regiment's route.
///
/// Every side walks the same grid until a gate goes up. A gate is a door:
/// open ground to some sides and wall to the rest (see [`Nav::set_door`]),
/// so from the first gate a side whose own gates let it through where they
/// stop others walks a grid of its own, a copy of the shared one kept up
/// to date alongside it. A side is a party and its allies. Searches on
/// each grid run just as on the one, at no extra cost; the price is
/// bringing each up to date when the ground changes, and the cells round
/// its own gates: the rest it shares with the shared grid (see
/// [`cells`]).
#[derive(Clone)]
pub struct Nav {
    /// The decks and gates standing, and the passages they make (see
    /// [`crate::passages`]): worked out from them, not state.
    built: passages::Built,
    passages: Arc<Vec<Passage>>,
    /// The grid each side may walk; empty on an open plane with no map
    /// (tests), where everyone walks straight. The first is shared by every
    /// side without one of its own.
    grids: Vec<Arc<Grid>>,
    /// Which of `grids` each party walks, for each load (see [`tread`]).
    view: Views,
    /// Each party's side, as a mask of parties: itself and its allies.
    side: [u8; MAX_PARTIES],
    /// The parties in the match, as a mask.
    parties: u8,
    /// Tiles barred to each load past [`Load::Foot`] (see
    /// [`Nav::set_barred_all`]): the load walks grids of its own while there
    /// are any.
    barred: [u32; LOADS],
    search: Search,
    route: Vec<Route>,
    /// The target, as it is now.
    goal: Vec<FxVec2>,
    /// The target the route was found for: `goal` drifts from it while a
    /// chased enemy moves.
    found: Vec<FxVec2>,
    /// `MAX_WAYPOINTS` per regiment.
    way: Vec<FxVec2>,
    way_len: Vec<u8>,
    way_next: Vec<u8>,
    /// The stored waypoints stop short of the goal.
    partial: Vec<bool>,
    /// Regiments standing still until their search is served, served
    /// first...
    queue: Queue,
    /// ...then those still walking meanwhile ([`Route::Rerouting`]).
    later: Queue,
    /// Work done this tick before the routes are planned (see
    /// [`Nav::track`]), taken out of their budget.
    owed: u32,
    /// Ground freed since [`Nav::take_freed`] was last asked.
    freed: Freed,
}

/// Whether ways may have opened that were shut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Freed {
    /// Over water: it fell, froze or was bridged.
    pub(crate) water: bool,
    /// Through what was built: a gate opened, a wall or building fell.
    pub(crate) built: bool,
}

/// Regiments waiting for a search, oldest first: a ring buffer with room
/// for every regiment, which each appear in it at most once.
#[derive(Clone)]
struct Queue {
    slots: Vec<u32>,
    head: usize,
    len: usize,
    queued: Vec<bool>,
}

impl Queue {
    fn new(regiments: usize) -> Queue {
        Queue {
            slots: vec![0; regiments],
            head: 0,
            len: 0,
            queued: vec![false; regiments],
        }
    }

    fn push(&mut self, i: usize) {
        if self.queued[i] {
            return;
        }
        let cap = self.slots.len();
        self.slots[(self.head + self.len) % cap] = i as u32;
        self.len += 1;
        self.queued[i] = true;
    }

    fn pop(&mut self) -> Option<usize> {
        if self.len == 0 {
            return None;
        }
        let i = self.slots[self.head] as usize;
        self.head = (self.head + 1) % self.slots.len();
        self.len -= 1;
        self.queued[i] = false;
        Some(i)
    }

    fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        (0..self.len).map(|k| self.slots[(self.head + k) % self.slots.len()])
    }

    /// Take `i` out of the queue, keeping the others' order.
    fn remove(&mut self, i: usize) {
        if self.queued[i] {
            self.retain(|j| j != i);
        }
    }

    /// Keep only those `keep` says to, oldest first, in their order.
    fn retain(&mut self, mut keep: impl FnMut(usize) -> bool) {
        let cap = self.slots.len();
        let mut kept = 0;
        for k in 0..self.len {
            let j = self.slots[(self.head + k) % cap];
            if keep(j as usize) {
                self.slots[(self.head + kept) % cap] = j;
                kept += 1;
            } else {
                self.queued[j as usize] = false;
            }
        }
        self.len = kept;
    }
}

impl Nav {
    /// `costs` holds one cost per cell, row by row, for a map `map_tiles`
    /// tiles across ([`CELLS_PER_TILE`] cells per tile). Empty means an open
    /// plane with no obstacles. Something already stands on each of
    /// `standing`'s tiles (`[x, y, w, d]`, those on the map), as a building
    /// would ([`Nav::set_built`]): thicket, which clearing takes away. `going`
    /// is the tiles' going (see [`going_of`]; empty for all open going).
    pub(crate) fn standing(
        costs: &[u8],
        map_tiles: u32,
        regiments: usize,
        standing: impl Iterator<Item = [i32; 4]>,
        going: Vec<u8>,
    ) -> Nav {
        let grid = (!costs.is_empty()).then(|| {
            let side = map_tiles as i32 * CELLS_PER_TILE;
            assert_eq!(
                costs.len(),
                (side * side) as usize,
                "the nav grid must have {side} x {side} cells"
            );
            Arc::new(Grid::build_standing(costs, side, standing, going))
        });
        Nav::on(grid.into_iter().collect(), regiments)
    }

    /// Routes for `regiments` regiments on the same map as this one, sharing
    /// its grids and portal graphs rather than building them again (scratch
    /// worlds, see `World::scratch`).
    pub fn sharing(&self, regiments: usize) -> Nav {
        let mut nav = Nav::on(self.grids.clone(), regiments);
        nav.built = self.built.clone();
        nav.passages = self.passages.clone();
        nav.view = self.view;
        nav.side = self.side;
        nav.parties = self.parties;
        nav.barred = self.barred;
        nav
    }

    fn on(grids: Vec<Arc<Grid>>, regiments: usize) -> Nav {
        let search = Search::for_grids(&grids);
        Nav {
            built: passages::Built::default(),
            passages: Arc::new(Vec::new()),
            grids,
            view: [0; VIEWS],
            barred: [0; LOADS],
            side: core::array::from_fn(|p| 1 << p),
            parties: u8::MAX,
            search,
            route: vec![Route::Idle; regiments],
            goal: vec![FxVec2::ZERO; regiments],
            found: vec![FxVec2::ZERO; regiments],
            way: vec![FxVec2::ZERO; regiments * MAX_WAYPOINTS],
            way_len: vec![0; regiments],
            way_next: vec![0; regiments],
            partial: vec![false; regiments],
            queue: Queue::new(regiments),
            later: Queue::new(regiments),
            owed: 0,
            freed: Freed::default(),
        }
    }

    /// Whether there is a map (a walkable grid) at all.
    pub fn has_map(&self) -> bool {
        !self.grids.is_empty()
    }

    /// The parties on each side, of the first `parties` (all there can be
    /// when 0): `allied(a, b)` says whether `a` and `b` are on the same
    /// side (their own gates let both through). Set once, before the first
    /// gate goes up.
    pub(crate) fn set_sides(
        &mut self,
        parties: usize,
        allied: impl Fn(PlayerId, PlayerId) -> bool,
    ) {
        if (1..MAX_PARTIES).contains(&parties) {
            self.parties = (1u8 << parties) - 1;
        }
        for a in 0..MAX_PARTIES {
            self.side[a] = (0..MAX_PARTIES)
                .filter(|&b| a == b || allied(a as PlayerId, b as PlayerId))
                .fold(0, |m, b| m | 1 << b);
        }
    }

    /// The grid `party`'s regiments walk (`None` with no map).
    fn grid_of(&self, party: PlayerId) -> Option<&Grid> {
        grid_for(&self.grids, &self.view, party)
    }

    /// The first grid, for what is the same on every grid: the ground and
    /// where buildings stand, not doors (`None` with no map).
    fn base(&self) -> Option<&Grid> {
        self.grids.first().map(|g| &**g)
    }

    /// A way from `from` to `to` for a body of `party`'s wanting `berth`,
    /// searched now (as [`find`]): for a brigade's track (see
    /// [`crate::brigades`]), once for all its regiments. The work comes
    /// out of this tick's budget for routes. `None` with no map or no way.
    pub(crate) fn track(
        &mut self,
        party: PlayerId,
        from: FxVec2,
        to: FxVec2,
        berth: u8,
        out: &mut [FxVec2],
    ) -> Option<(usize, bool)> {
        let grid = grid_for(&self.grids, &self.view, party)?;
        let before = core::mem::take(&mut self.search.work);
        let found = find(grid, &mut self.search, from, to, berth, out)
            .map(|f| through(grid, &self.passages, from, out, f));
        self.owed += core::mem::replace(&mut self.search.work, before);
        found
    }

    /// Put up (`on`) or pull down a building on the tiles `x..x + w` ×
    /// `y..y + d`, all on the map: while one stands there no regiment may
    /// walk on them. Routes that might cross the changed ground are searched
    /// again. No effect with no map. See [`Nav::set_built_all`].
    pub(crate) fn set_built(&mut self, tiles: [i32; 4], on: bool, regs: &Regiments) {
        self.set_built_all(&[tiles], on, regs);
    }

    /// Portal nodes in the graph (for the dev overlay and tests).
    pub fn portal_count(&self) -> usize {
        self.base().map_or(0, |g| g.node_cell.len())
    }

    /// Regiments waiting for a route (some still walking the old one).
    pub fn queued(&self) -> usize {
        self.queue.len + self.later.len
    }

    /// Regiments standing still until a route is found for them.
    pub fn standing_for_routes(&self) -> usize {
        self.queue.len
    }

    /// The rest of regiment slot `i`'s route, for drawing: the waypoints
    /// still ahead, ending at the target.
    pub(crate) fn route_ahead(&self, i: usize, target: Option<FxVec2>) -> &[FxVec2] {
        match (self.has_map(), self.route[i]) {
            (true, Route::Waypoints | Route::Rerouting) => self.ahead(i),
            (false, _) | (true, Route::Direct) if target.is_some() => {
                core::slice::from_ref(&self.goal[i])
            }
            _ => &[],
        }
    }

    /// Bring every regiment's route up to date with its target, then run the
    /// queued searches this tick's budget allows.
    ///
    /// Each route keeps the regiment's berth ([`Regiments::berth`]) from
    /// blocked ground where the ground allows: a target in plain sight is
    /// walked to straight only if the line keeps it (or as much as the
    /// regiment has where it stands and the target has).
    ///
    /// `tick` staggers the looks at targets that move ([`Nav::follow`]).
    pub(crate) fn plan(&mut self, regs: &mut Regiments, units: &[UnitStats], tick: u32) {
        if self.grids.is_empty() {
            // Open plane: remember targets so the game can draw them.
            for i in 0..regs.alive.len() {
                if let Some(t) = regs.target[i] {
                    self.goal[i] = t;
                }
            }
            return;
        }
        self.search.work = core::mem::take(&mut self.owed);
        for i in 0..regs.alive.len() {
            // A regiment on a wall walks nowhere until it comes down (see
            // [`crate::manning`]), and then plans from where it lands.
            let (true, Some(t), false) = (regs.alive[i], regs.target[i], regs.on_wall[i]) else {
                self.route[i] = Route::Idle;
                self.later.remove(i);
                continue;
            };
            let d = t - self.goal[i];
            let near = self.route[i] != Route::Idle && d.x.abs() < RETARGET && d.y.abs() < RETARGET;
            if near {
                match self.route[i] {
                    // Keep aiming at the target unless the route ends
                    // short of it (the target was on blocked ground).
                    Route::Waypoints if !self.partial[i] && !self.ends_short(i) => {
                        self.way[i * MAX_WAYPOINTS + usize::from(self.way_len[i]) - 1] = t;
                    }
                    // Tried again once the target is somewhere else.
                    Route::Failed => continue,
                    _ => {}
                }
                self.goal[i] = t;
                if (tick + i as u32).is_multiple_of(FOLLOW_EVERY) {
                    self.follow(i, regs, units);
                }
                continue;
            }
            self.goal[i] = t;
            self.found[i] = t;
            self.later.remove(i);
            if self.in_sight(i, t, regs, units) {
                self.route[i] = Route::Direct;
            } else {
                // Nothing to walk meanwhile: served ahead of those that
                // have.
                self.route[i] = Route::Waiting;
                self.queue.push(i);
            }
        }

        let mut served = 0;
        let budget = match self.base().map(|g| g.side) {
            Some(side) if side >= BIG_MAP_CELLS => BIG_MAP_WORK_PER_TICK,
            // Routes are longer on a wider map: as much more search work.
            Some(side) if side > WORK_MAP_CELLS => {
                (u64::from(WORK_PER_TICK) * side as u64 / WORK_MAP_CELLS as u64) as u32
            }
            _ => WORK_PER_TICK,
        };
        while served == 0 || self.search.work < budget {
            let Some(i) = self.queue.pop().or_else(|| self.later.pop()) else {
                break;
            };
            let Some(t) = regs.target[i] else {
                continue;
            };
            if !regs.alive[i] || !matches!(self.route[i], Route::Waiting | Route::Rerouting) {
                continue;
            }
            served += 1;
            self.wait_or_not(i, t, regs);
            let way = &mut self.way[i * MAX_WAYPOINTS..][..MAX_WAYPOINTS];
            let berth = regs.berth(units, i);
            let grid = grid_for(&self.grids, &self.view, regs.tread(i)).expect("a map");
            let from = regs.position[i];
            let found = find(grid, &mut self.search, from, t, berth, way);
            match found.map(|f| through(grid, &self.passages, from, way, f)) {
                Some((len, partial)) => {
                    self.route[i] = Route::Waypoints;
                    self.way_len[i] = len as u8;
                    self.way_next[i] = 0;
                    self.partial[i] = partial;
                    self.goal[i] = t;
                    self.found[i] = t;
                    self.lend(i, regs, units);
                }
                None => {
                    self.route[i] = Route::Failed;
                    // A plain move order is dropped; a chase waits for its
                    // quarry to move somewhere reachable.
                    if regs.attack_target[i].is_none() {
                        regs.target[i] = None;
                    }
                }
            }
        }
    }

    /// Slot `i` is about to look for its way to `t`: if every way there is
    /// shut, it keeps the march to take up again (see `World::ways_open`),
    /// going meanwhile as near as it can.
    fn wait_or_not(&self, i: usize, t: FxVec2, regs: &mut Regiments) {
        // (One that waits already may only be walking back to its place.)
        let Some(march) = regs.march(i).filter(|_| regs.plan(i).waits.is_none()) else {
            return;
        };
        let grid = grid_for(&self.grids, &self.view, regs.tread(i)).expect("a map");
        let goal = grid.cell_at(t);
        // (Sent onto a wall or into a river, it is there once beside it.)
        let ground = grid.open_cell(goal) || grid.is_flooded(goal as usize);
        if ground && !self.way_to(regs.tread(i), regs.position[i], t) {
            regs.set_wait(i, Some(Wait { march, open: false }));
        }
    }

    /// Whether `party`'s regiments can walk from `from` to `to` itself (or
    /// to it from the open ground nearest `from`), at no cost of a search.
    pub(crate) fn way_to(&self, party: PlayerId, from: FxVec2, to: FxVec2) -> bool {
        let Some(grid) = self.grid_of(party) else {
            return true;
        };
        let goal = grid.cell_at(to);
        if !grid.open_cell(goal) {
            return false;
        }
        let start = grid.cell_at(from);
        let start = if grid.open_cell(start) {
            Some(start)
        } else {
            grid.nearest_open(start, None, SNAP_GOAL, &mut 0)
        };
        start.is_some_and(|c| grid.area.get(c as usize) == grid.area.get(goal as usize))
    }

    /// Whether slot `i`'s way ends as near as it could get to its goal.
    pub(crate) fn ends_short(&self, i: usize) -> bool {
        self.route[i] == Route::Waypoints
            && !self.partial[i]
            && self.way[i * MAX_WAYPOINTS + usize::from(self.way_len[i]) - 1] != self.goal[i]
    }

    /// The search work done this tick.
    #[cfg(test)]
    pub(crate) fn worked(&self) -> u32 {
        self.search.work
    }

    /// Make changes with `f`, whatever ground they free counted as freed
    /// by `water`, or else by what was built.
    pub(crate) fn freeing(&mut self, water: bool, f: impl FnOnce(&mut Nav)) {
        let was = self.take_freed();
        f(self);
        let any = self.freed != Freed::default();
        self.freed = Freed {
            water: was.water || any && water,
            built: was.built || any && !water,
        };
    }

    /// What was freed since this was last asked.
    pub(crate) fn take_freed(&mut self) -> Freed {
        core::mem::take(&mut self.freed)
    }

    /// Whether slot `i`'s regiment can walk straight at `t`, keeping its
    /// berth from blocked ground (or as much of it as it has where it
    /// stands and `t` has).
    fn in_sight(&mut self, i: usize, t: FxVec2, regs: &Regiments, units: &[UnitStats]) -> bool {
        let grid = grid_for(&self.grids, &self.view, regs.tread(i)).expect("a map");
        let here = regs.position[i];
        let (from, to) = (grid.cell_at(here), grid.cell_at(t));
        let need = grid.need(from, to, regs.berth(units, i));
        grid.open_cell(from)
            && grid.open_cell(to)
            && !passages::on_way(&self.passages, here, t)
            && grid.segment_within(here, t, need, u8::MAX, &mut self.search.work)
    }

    /// Slot `i`'s target moves (it is a chased enemy, say): once it has
    /// drifted [`RETARGET`] from where the route was found for, or a
    /// quarter of the way there if that is further, walk straight at it if
    /// it is in plain sight, and else search again while walking on the way
    /// it has (to where it was last in plain sight, for one that walked
    /// straight at it).
    fn follow(&mut self, i: usize, regs: &Regiments, units: &[UnitStats]) {
        if !matches!(self.route[i], Route::Direct | Route::Waypoints) {
            return;
        }
        let (t, was) = (self.goal[i], self.found[i]);
        let far = |d: FxVec2| d.x.abs().max(d.y.abs());
        if far(t - was) < RETARGET.max(far(t - regs.position[i]) / 4) {
            return;
        }
        self.found[i] = t;
        if self.in_sight(i, t, regs, units) {
            self.route[i] = Route::Direct;
            return;
        }
        if self.route[i] == Route::Direct {
            self.way[i * MAX_WAYPOINTS] = was;
            self.way_len[i] = 1;
            self.way_next[i] = 0;
        }
        // Its end is not where the target is any more.
        self.partial[i] = true;
        self.reroute_now(i);
    }

    /// Whether `party`'s regiments can walk from `from` to one that stands
    /// at `to` (or, if it stands on blocked ground, to beside it). True
    /// where that can't be told (no map, or no open ground near `from`).
    pub fn joined(&self, party: PlayerId, from: FxVec2, to: FxVec2) -> bool {
        let Some(grid) = self.grid_of(party) else {
            return true;
        };
        // The open cell at `p`, or else the nearest to it within `reach`.
        let open = |p: FxVec2, area: Option<u32>, reach: i32| {
            let c = grid.cell_at(p);
            if grid.open_cell(c) {
                return Some(c);
            }
            grid.nearest_open(c, area, reach, &mut 0)
        };
        let area = |c: u32| grid.area.get(c as usize);
        open(from, None, SNAP_START).is_none_or(|c| {
            open(to, Some(area(c)), BESIDE).is_some_and(|beside| area(beside) == area(c))
        })
    }

    /// Regiment slot `i` has just been given a route: lend it to those of
    /// its side still standing for a search of their own, ordered from
    /// near where it stands to near where it is going (within
    /// [`LEND_REACH`] and a quarter of the route's length: a group given
    /// its orders at once), so they set off at once behind it instead of
    /// waiting their turn. Each walks the lent waypoints while its own
    /// search waits ([`Route::Rerouting`]), behind those still standing:
    /// a hundred regiments ordered across the map all march on the next
    /// tick, and the search budget only puts their own routes right. Only
    /// to the same player's, whose way to the route's first waypoint is clear,
    /// with no wider a berth than the route keeps.
    fn lend(&mut self, i: usize, regs: &Regiments, units: &[UnitStats]) {
        if self.queue.len == 0 {
            return;
        }
        let Some(grid) = grid_for(&self.grids, &self.view, regs.tread(i)) else {
            return;
        };
        let (from, to) = (regs.position[i], self.goal[i]);
        // Near, against how far the route goes: a quarter of the way at
        // most, so a short walk is never sent off along a route that
        // starts or ends somewhere else.
        let trip = to - from;
        let reach = LEND_REACH.min(trip.x.abs().max(trip.y.abs()) / 4);
        let near = |a: FxVec2, b: FxVec2| {
            let d = a - b;
            d.x.abs() < reach && d.y.abs() < reach
        };
        let berth = regs.berth(units, i);
        let first = self.way[i * MAX_WAYPOINTS];
        let len = usize::from(self.way_len[i]);
        // (Heavier loads walk the same grid as foot while nothing bars them.)
        let walks = |j: usize| (regs.owner[j], self.view[usize::from(regs.tread(j))]);
        // Those lent the route wait for their own behind the rest, in the
        // order they were queued.
        self.queue.retain(|j| {
            let Some(t) = regs.target[j].filter(|_| self.route[j] == Route::Waiting) else {
                return true;
            };
            if walks(j) != walks(i)
                || !near(regs.position[j], from)
                || !near(t, to)
                || regs.berth(units, j) > berth
                || !grid.segment_within(
                    regs.position[j],
                    first,
                    CLEARANCE,
                    u8::MAX,
                    &mut self.search.work,
                )
            {
                return true;
            }
            self.way.copy_within(
                i * MAX_WAYPOINTS..i * MAX_WAYPOINTS + len,
                j * MAX_WAYPOINTS,
            );
            self.way_len[j] = len as u8;
            self.way_next[j] = 0;
            // Never its end: its own search puts it right first.
            self.partial[j] = true;
            self.goal[j] = t;
            self.found[j] = t;
            self.route[j] = Route::Rerouting;
            self.later.push(j);
            false
        });
    }

    /// Where regiment slot `i` should walk now on its way to `target`, and
    /// whether that is the end of the route. `None`: stand and wait.
    pub(crate) fn steer(&self, i: usize, target: FxVec2) -> Option<(FxVec2, bool)> {
        if !self.has_map() {
            return Some((target, true));
        }
        match self.route[i] {
            Route::Direct => Some((target, true)),
            // A rerouting regiment walks on until its search is served; its
            // route is partial, so never at its end.
            Route::Waypoints | Route::Rerouting => {
                let n = self.way_next[i] as usize;
                let last = n + 1 == self.way_len[i] as usize && !self.partial[i];
                Some((self.way[i * MAX_WAYPOINTS + n], last))
            }
            Route::Idle | Route::Waiting | Route::Failed => None,
        }
    }

    /// The waypoint stored beyond the one [`Nav::steer`] gives slot `i`,
    /// if there is one.
    pub(crate) fn after_next(&self, i: usize) -> Option<FxVec2> {
        let n = usize::from(self.way_next[i]) + 1;
        (matches!(self.route[i], Route::Waypoints | Route::Rerouting)
            && n < usize::from(self.way_len[i]))
        .then(|| self.way[i * MAX_WAYPOINTS + n])
    }

    /// Regiment slot `i` reached the waypoint [`Nav::steer`] gave it. The
    /// rest of a route that stops short of its goal is searched for while
    /// the regiment walks its last stretch, so it doesn't stop for it.
    pub(crate) fn reached(&mut self, i: usize) {
        self.way_next[i] += 1;
        let left = self.way_len[i] - self.way_next[i];
        match (self.route[i], left) {
            (Route::Waypoints, 1) if self.partial[i] => self.reroute_now(i),
            (Route::Waypoints | Route::Rerouting, 0) if self.partial[i] => {
                // Nothing left to walk: served ahead of those still walking.
                self.later.remove(i);
                self.route[i] = Route::Waiting;
                self.queue.push(i);
            }
            (Route::Waypoints | Route::Rerouting, 0) => self.stop(i),
            _ => {}
        }
    }

    /// The waypoints slot `i` has still to walk; none on a straight walk.
    pub(crate) fn waypoints(&self, i: usize) -> &[FxVec2] {
        match self.route.get(i) {
            Some(Route::Waypoints | Route::Rerouting) => self.ahead(i),
            _ => &[],
        }
    }

    /// The passages there are (see [`crate::passages`]).
    pub(crate) fn passages(&self) -> &[Passage] {
        &self.passages
    }

    /// The waypoints slot `i` has still to walk.
    fn ahead(&self, i: usize) -> &[FxVec2] {
        &self.way[i * MAX_WAYPOINTS..][self.way_next[i] as usize..self.way_len[i] as usize]
    }

    /// Queue a search for regiment slot `i` while it keeps walking the way
    /// it has ([`Route::Rerouting`]): a straight walk becomes a waypoint at
    /// its old goal. Changes nothing when it has no way to walk.
    pub(crate) fn reroute(&mut self, i: usize) {
        match self.route[i] {
            Route::Direct => {
                self.way[i * MAX_WAYPOINTS] = self.goal[i];
                self.way_len[i] = 1;
                self.way_next[i] = 0;
                self.partial[i] = false;
            }
            Route::Waypoints | Route::Rerouting if !self.ahead(i).is_empty() => {}
            _ => return,
        }
        self.reroute_now(i);
    }

    fn reroute_now(&mut self, i: usize) {
        self.route[i] = Route::Rerouting;
        self.later.push(i);
    }

    /// Regiment slot `i` has no route, nor a search queued while it walks.
    fn stop(&mut self, i: usize) {
        self.route[i] = Route::Idle;
        self.later.remove(i);
    }

    /// Whether a step from `from` to `to` by a regiment of `party`'s would
    /// walk onto or across blocked ground (a step of several cells can't
    /// jump a thin wall). Regiments already standing on blocked ground may
    /// step anywhere, so they can walk off it.
    pub(crate) fn blocks(&self, party: PlayerId, from: FxVec2, to: FxVec2) -> bool {
        self.grid_of(party).is_some_and(|g| {
            g.cost[g.cell_at(from) as usize] != BLOCKED
                && (g.cost[g.cell_at(to) as usize] == BLOCKED
                    || g.on_map(from)
                        && g.on_map(to)
                        && !g.segment_within(from, to, CLEARANCE, u8::MAX, &mut 0))
        })
    }

    /// Where a step from `from` toward `to` ends: `to`, unless that is
    /// blocked ground (see [`Nav::blocks`]); then the step slides along the
    /// edge, keeping only its part along x or along y (the longer first)
    /// if that stays off it and is at least half the longer part. `None`
    /// otherwise: the way is shut (a regiment heading into a wall, not
    /// glancing off it, finds a new route rather than creep along it).
    pub(crate) fn slide(&self, party: PlayerId, from: FxVec2, to: FxVec2) -> Option<FxVec2> {
        if !self.blocks(party, from, to) {
            return Some(to);
        }
        let d = to - from;
        let (ax, ay) = (d.x.abs(), d.y.abs());
        let longer = ax.max(ay);
        let along_x = (ax * 2 >= longer).then(|| FxVec2::new(to.x, from.y));
        let along_y = (ay * 2 >= longer).then(|| FxVec2::new(from.x, to.y));
        let tries = if ax >= ay {
            [along_x, along_y]
        } else {
            [along_y, along_x]
        };
        tries
            .into_iter()
            .flatten()
            .find(|&p| p != from && !self.blocks(party, from, p))
    }

    /// Whether `p` is on ground blocked to `party` (never with no map).
    pub(crate) fn blocked(&self, party: PlayerId, p: FxVec2) -> bool {
        self.grid_of(party)
            .is_some_and(|g| g.cost[g.cell_at(p) as usize] == BLOCKED)
    }

    /// Whether a flood has shut the ground at `p` (never with no map).
    pub(crate) fn flooded(&self, p: FxVec2) -> bool {
        (self.grids.first()).is_some_and(|g| g.is_flooded(g.cell_at(p) as usize))
    }

    /// Regiment slot `i` was stopped by blocked ground: find a new route.
    pub(crate) fn lost(&mut self, i: usize) {
        self.stop(i);
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        if !self.has_map() {
            return;
        }
        for i in 0..self.route.len() {
            h.u8(self.route[i] as u8);
            if self.route[i] == Route::Idle {
                continue;
            }
            h.i32(self.goal[i].x.raw());
            h.i32(self.goal[i].y.raw());
            h.i32(self.found[i].x.raw());
            h.i32(self.found[i].y.raw());
            h.u8(self.way_len[i]);
            h.u8(self.way_next[i]);
            h.u8(u8::from(self.partial[i]));
            for p in &self.way[i * MAX_WAYPOINTS..][..self.way_len[i] as usize] {
                h.i32(p.x.raw());
                h.i32(p.y.raw());
            }
        }
        if self.freed != Freed::default() {
            h.u8(u8::from(self.freed.water) | u8::from(self.freed.built) << 1);
        }
        for queue in [&self.queue, &self.later] {
            h.u32(queue.len as u32);
            for i in queue.iter() {
                h.u32(i);
            }
        }
    }
}

/// What a cell costs to cross, in [`OPEN_COST`]s: the map's cost
/// `ground` ([`BLOCKED`] stays blocked) over the share of its pace
/// (`going`, percent) the ground lets a regiment keep there.
fn price(ground: u8, going: u8) -> u8 {
    if ground == BLOCKED {
        return BLOCKED;
    }
    let going = u32::from(going.max(1));
    // Steep ground and fords cost about what they slow a regiment, and a
    // little more: climbing takes up to 40% of its pace, wading 40% and
    // leaves it fighting in the water.
    let base = match ground {
        STEEP => OPEN_COST * 3 / 2,
        FORD => OPEN_COST * 2,
        g => u32::from(g) * OPEN_COST,
    };
    // Rounded to the nearest whole cost.
    ((base * 100 + going / 2) / going).clamp(1, u32::from(u8::MAX)) as u8
}

/// The share of its pace (percent) a regiment keeps on each of a
/// `map_tiles`-wide map's tiles, row by row, for what grows there (see
/// [`Terrain::going_percent`]); empty when it keeps all of it everywhere.
pub(crate) fn going_of(terrain: &crate::Terrain, map_tiles: u32) -> Vec<u8> {
    let t = map_tiles as i32;
    let going: Vec<u8> = (0..t * t)
        .map(|i| terrain.going_percent(i % t, i / t))
        .collect();
    if going.iter().all(|&g| g == 100) {
        return Vec::new();
    }
    going
}

/// The grid of `grids` that `party`'s regiments walk, as `view` says.
fn grid_for<'a>(grids: &'a [Arc<Grid>], view: &Views, party: PlayerId) -> Option<&'a Grid> {
    let v = view.get(usize::from(party)).copied().unwrap_or(0);
    grids.get(usize::from(v)).map(|g| &**g)
}

/// The way [`find`] found, laid through the middle of the passages it goes
/// through (see [`crate::passages`]).
fn through(
    grid: &Grid,
    passages: &[Passage],
    from: FxVec2,
    way: &mut [FxVec2],
    (n, partial): (usize, bool),
) -> (usize, bool) {
    if passages.is_empty() {
        return (n, partial);
    }
    let open = |a, b| grid.segment_within(a, b, CLEARANCE, u8::MAX, &mut 0);
    let (n, cut) = passages::guide(passages, from, way, n, open);
    (n, partial || cut)
}
