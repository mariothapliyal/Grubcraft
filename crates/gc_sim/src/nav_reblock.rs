//! Ground that changes mid-match: buildings put up and pulled down, and
//! gates opening and shutting (see [`crate::structures`]). A change blocks
//! or frees a rectangle of cells;
//! the walkable grid is brought up to date around it instead of being
//! built again, so a building going up costs a few milliseconds, not the
//! whole map's worth of searches:
//!
//! - **Clearance** is measured again only within [`CLEAR_CAP`] cells of the
//!   change: past that, clearances are capped and can't have moved.
//! - **Areas** are numbered again only in a box a sector wider than the
//!   change, when that box can tell (a new piece of ground, or an area cut
//!   in two where at most one side runs on out of the box). Otherwise
//!   (two areas joined, or a wall cut an area right across, as a gate in
//!   a town wall does each time it swings) floods race out of the box,
//!   one cell each a turn, until all but one have run out of ground (see
//!   [`Grid::renumber_far`]): that costs about the second biggest area's
//!   cells, the town's rather than the map's. Only ground that both
//!   opened and shut in one change, or numbers past 16 bits, number the
//!   whole map again, in two passes (see [`Grid::number_areas`]).
//! - **Portals** are placed again only on sector edges within
//!   [`CLEAR_CAP`] of the change (a portal sits where clearance is
//!   greatest, so no other edge's can move), and linked again only in the
//!   sectors where a cell may have opened or shut (within [`CLEARANCE`] of
//!   the change), or whose portals moved because a neighbour's did: every
//!   other edge's portals and sector's links are copied across. A sector
//!   linked on one side's grid in a change is not searched again on
//!   another's whose sector came out the same (see `Search::linked`).
//! - **Each side's grid** (see [`Nav`]) shares every run of cells it holds
//!   alike with the shared grid (see [`super::cells`]): after a change,
//!   runs that came out the same are shared again, and every grid gives
//!   out new area numbers from the same one so that they can.
//!
//! The result has the same areas, portals and links as building the grid
//! from scratch (tests check), though an area's number may differ, as
//! areas are only ever compared. So a match's paths never depend on the
//! order its buildings went up in. This runs inside a tick but only when
//! the ground changes, and it may allocate (the portal graph can grow).

use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use alloc::sync::Arc;
use gc_fixed::{Fx, FxVec2};

use super::cells::Cells;
use super::{
    BLOCKED, CELLS_PER_TILE, CLEAR_CAP, CLEARANCE, DECK, FORD, GRAPH_BERTH, Grid, LinkedCache,
    Load, Nav, OPEN, Route, SECTOR, Search,
};
use crate::passages::{self, Side};
use crate::regiments::Regiments;
use crate::{MAX_PARTIES, PlayerId};

/// Buildings put up or pulled down together whose footprints fit in a box
/// this many cells across are brought up to date as one change: a whole
/// base razed at once costs about one building's work, not one per
/// building (most of a change's cost is the same whatever its size).
const GROUP: i32 = 4 * SECTOR;

/// Whether a gate lets its owner's side through, and everyone else (see
/// [`Nav::set_door`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Door {
    pub(crate) own: bool,
    pub(crate) others: bool,
}

/// Living-world navigation mutations collected during one `World::tick`,
/// applied in a single pass per grid (see [`Nav::apply_living_batch`]).
#[derive(Default)]
pub(crate) struct LivingBatch<'a> {
    /// Summer fords made wadeable (`true`) or deep again (`false`).
    pub(crate) exposed: Option<(&'a [[i32; 4]], bool)>,
    /// Fords frozen (`true`) or thawed (`false`).
    pub(crate) frozen: Option<bool>,
    /// Tile runs shut by a flood or flash flood (fords, floodplain).
    pub(crate) flooded_on: [&'a [[i32; 4]]; 2],
    /// Tile runs opened as a flood or flash flood recedes (fords, floodplain).
    pub(crate) flooded_off: [&'a [[i32; 4]]; 2],
}

impl LivingBatch<'_> {
    pub(crate) fn is_empty(&self) -> bool {
        self.exposed.is_none_or(|(r, _)| r.is_empty())
            && self.frozen.is_none()
            && self.flooded_on.iter().all(|r| r.is_empty())
            && self.flooded_off.iter().all(|r| r.is_empty())
    }
}

/// Grid `v` for mutation alongside a read-only reference to grid 0 (when
/// `v > 0`) so gated grids can copy unchanged shared sectors directly.
fn grid_and_base(grids: &mut [Arc<Grid>], v: usize) -> (Option<&Grid>, &mut Grid) {
    if v == 0 {
        (None, Arc::make_mut(&mut grids[0]))
    } else {
        let (first, rest) = grids.split_first_mut().expect("grid 0");
        (Some(&**first), Arc::make_mut(&mut rest[v - 1]))
    }
}

/// Each cell's area, as [`Grid::area`] holds it: in 16 bits while every
/// number fits, as on any real map (the 384-tile grand battle's has a few
/// hundred areas), and in 32 on ground cut into more pieces than that. The
/// grid's cells are the biggest part of the simulation's memory, and these
/// were half of them. Numbers are only ever compared, so which way they
/// are held never changes a route. They stay narrow because numbering
/// near a change refuses to give out a number past 16 bits (the whole map
/// is numbered again from 1 instead), and a full numbering narrows them
/// back when it can.
#[derive(Clone)]
pub(super) enum Areas {
    Narrow(Cells<u16>),
    Wide(Cells<u32>),
}

impl Areas {
    /// `cells` cells, none in an area yet.
    pub(super) fn new(cells: usize) -> Areas {
        Areas::Narrow(Cells::new(cells, 0))
    }

    #[inline]
    pub(super) fn get(&self, c: usize) -> u32 {
        match self {
            Areas::Narrow(a) => u32::from(a[c]),
            Areas::Wide(a) => a[c],
        }
    }

    /// Put cell `c` in area `n`, widening the cells if `n` doesn't fit.
    #[inline]
    pub(super) fn set(&mut self, c: usize, n: u32) {
        match self {
            Areas::Narrow(a) => match u16::try_from(n) {
                Ok(n) => a.set(c, n),
                Err(_) => self.widen_to_set(c, n),
            },
            Areas::Wide(a) => a.set(c, n),
        }
    }

    /// Hold the cells in 32 bits and put cell `c` in area `n`. This
    /// allocates, but no caller gives out such a number: numbering near a
    /// change checks [`Areas::holds`] first, and [`Grid::number_areas`]
    /// picks the width itself.
    #[cold]
    #[inline(never)]
    fn widen_to_set(&mut self, c: usize, n: u32) {
        if let Areas::Narrow(a) = self {
            let mut wide: Vec<u32> = a.iter().map(|&x| u32::from(x)).collect();
            wide[c] = n;
            *self = Areas::Wide(Cells::from_slice(&wide));
        }
    }

    /// Whether numbers up to `n` fit without widening.
    pub(super) fn holds(&self, n: u32) -> bool {
        matches!(self, Areas::Wide(_)) || n <= u32::from(u16::MAX)
    }

    /// Share with `other` the runs of cells that came out alike (see
    /// [`Cells::share_from`]).
    pub(super) fn share_from(&mut self, other: &Areas) {
        match (self, other) {
            (Areas::Narrow(a), Areas::Narrow(b)) => a.share_from(b),
            (Areas::Wide(a), Areas::Wide(b)) => a.share_from(b),
            _ => {}
        }
    }

    /// Whether [`Areas::share_from`] would share a run it doesn't yet.
    pub(super) fn shares_more_with(&self, other: &Areas) -> bool {
        match (self, other) {
            (Areas::Narrow(a), Areas::Narrow(b)) => a.shares_more_with(b),
            (Areas::Wide(a), Areas::Wide(b)) => a.shares_more_with(b),
            _ => false,
        }
    }

    pub(super) fn settle(&mut self) {
        match self {
            Areas::Narrow(a) => a.settle(),
            Areas::Wide(a) => a.settle(),
        }
    }

    pub(super) fn written(&self) -> bool {
        match self {
            Areas::Narrow(a) => a.written(),
            Areas::Wide(a) => a.written(),
        }
    }

    /// Every cell's area, in order.
    #[cfg(test)]
    pub(super) fn all(&self) -> Vec<u32> {
        match self {
            Areas::Narrow(a) => a.iter().map(|&x| u32::from(x)).collect(),
            Areas::Wide(a) => a.iter().copied().collect(),
        }
    }
}

/// [`Grid::number_areas`]'s two passes over cells `area`, `side` across,
/// whose clearances are `clear`: the number of areas, or `None` if the
/// first pass's labels outgrew `T` (the cells are then left half done).
fn number_cells<T>(clear: &Cells<u8>, area: &mut [T], side: usize) -> Option<u32>
where
    T: Copy + Into<u32> + TryFrom<u32>,
{
    let zero = T::try_from(0).ok()?;
    // Each label's parent, never above the label: a root is its own.
    let mut parent: Vec<u32> = vec![0];
    let root = |parent: &mut [u32], mut l: u32| {
        while parent[l as usize] != l {
            let up = parent[parent[l as usize] as usize];
            parent[l as usize] = up;
            l = up;
        }
        l
    };
    for y in 0..side {
        let row = y * side;
        for x in 0..side {
            let i = row + x;
            if clear[i] < CLEARANCE {
                area[i] = zero;
                continue;
            }
            let behind = if x > 0 { area[i - 1].into() } else { 0 };
            let above = if y > 0 { area[i - side].into() } else { 0 };
            let label = match (behind, above) {
                (0, 0) => {
                    parent.push(parent.len() as u32);
                    parent.len() as u32 - 1
                }
                (l, 0) | (0, l) => l,
                (a, b) if a == b => a,
                (a, b) => {
                    // Labels the root, so the cells after it in the run
                    // meet the same label above them and skip this.
                    let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
                    parent[ra.max(rb) as usize] = ra.min(rb);
                    ra.min(rb)
                }
            };
            area[i] = T::try_from(label).ok()?;
        }
    }
    // Flatten (a parent is never above its label), then number roots in
    // the order the map first meets them (no number is above its label,
    // so each fits where the label did).
    for l in 1..parent.len() {
        parent[l] = parent[parent[l] as usize];
    }
    let mut number = vec![0u32; parent.len()];
    let mut next = 0;
    for a in area.iter_mut() {
        let l: u32 = (*a).into();
        if l == 0 {
            continue;
        }
        let r = parent[l as usize] as usize;
        if number[r] == 0 {
            next += 1;
            number[r] = next;
        }
        *a = T::try_from(number[r]).ok()?;
    }
    Some(next)
}

/// Numbers a grid keeps free above those it gives out from, when the
/// grids give them out from the same one (see [`Nav::on_every_grid`]).
const ROOM: u32 = 4096;

/// The set `k` is in, as its first member (halving the way up as it goes):
/// each member of `set` holds one nearer the set's first, itself for that.
fn root(set: &mut [usize], mut k: usize) -> usize {
    while set[k] != k {
        set[k] = set[set[k]];
        k = set[k];
    }
    k
}

/// A change to a rectangle of cells.
#[derive(Clone, Copy)]
enum Change {
    /// A building put up (`true`) or pulled down.
    Built(bool),
    /// A door opened (`true`) or shut, on a building already standing.
    Opened(bool),
    /// Deep water made wadeable by low water (`true`), or deep again.
    Exposed(bool),
    /// Ground that won't bear the heavy loads on this grid (`true`), or
    /// will again.
    Barred(bool),
    /// A bridge tile finished over it (`true`), or fallen.
    Bridged(bool),
}

impl Nav {
    /// Put up (`on`) or pull down a building on each of `all`'s tiles
    /// (`[x, y, w, d]`, all on the map), on every side's grid, bringing
    /// each up to date once for each group of them close together. Routes
    /// that might cross the changed ground are searched again. No effect
    /// with no map.
    pub(crate) fn set_built_all(&mut self, all: &[[i32; 4]], on: bool, regs: &Regiments) {
        self.on_every_grid(|nav, v, from| nav.change(v, all, Change::Built(on), from, regs));
        // (A wall beside a gate makes its sides, and one before a mouth
        // shuts it.)
        if all.iter().any(|&r| self.built.near(r)) {
            self.find_passages();
        }
    }

    /// Work out the passages afresh from what stands now.
    fn find_passages(&mut self) {
        let Some(g) = self.base() else { return };
        let side = |p: FxVec2| {
            if !g.on_map(p) {
                return Side::Shut;
            }
            let c = g.cell_at(p) as usize;
            match g.ground[c] {
                _ if g.is_bridged(c) => Side::Deck,
                BLOCKED | FORD => Side::Shut,
                _ if g.built[c] > 0 => Side::Shut,
                _ => Side::Open,
            }
        };
        // Walked on by somebody: a gate shut on this grid may let others
        // through.
        let open = |a: FxVec2, b: FxVec2| {
            let steps = (b - a).length().ceil_int() * 2;
            (0..steps).all(|k| side(a + (b - a) * Fx::from_ratio(k, steps)) != Side::Shut)
        };
        self.passages = Arc::new(passages::find(&self.built, side, open));
    }

    /// Apply all living-world navigation mutations collected during a tick
    /// (summer fords, floods, flash floods, and seasonal freezes) in one
    /// pass per grid, rerouting near changed cells and re-sharing cell runs
    /// once per grid.
    pub(crate) fn apply_living_batch(&mut self, batch: &LivingBatch<'_>, regs: &Regiments) {
        if batch.is_empty() || self.grids.is_empty() {
            return;
        }
        self.on_every_grid(|nav, v, from| {
            let work = nav.search.work;
            let (grid0, grid) = grid_and_base(&mut nav.grids, v);
            if grid.area.holds(from.saturating_add(ROOM)) {
                grid.areas = grid.areas.max(from);
            }
            let (walk_boxes, cost_boxes, freed_moved) =
                grid.apply_living_batch(batch, grid0, &mut nav.search);
            nav.search.work = work;
            if freed_moved {
                nav.freed.water = true;
            }
            nav.reroute_near_boxes(v, &walk_boxes, &cost_boxes, freed_moved, regs, |_| true);
        });
    }

    /// Bar (`on`) the ground on each of `all`'s tiles to regiments that
    /// weigh `load`, whichever side they are on (ice that won't bear them, a
    /// ford too high for wheels), or let them on it again. While any is
    /// barred the load walks grids of its own, copies of the others' kept up
    /// to date alongside them; once none is, it walks theirs again.
    pub(crate) fn set_barred_all(
        &mut self,
        load: Load,
        all: &[[i32; 4]],
        on: bool,
        regs: &Regiments,
    ) {
        let l = load as usize;
        if self.grids.is_empty() || all.is_empty() || load == Load::Foot || !regs.weighs(load) {
            return;
        }
        let tiles: u32 = all.iter().map(|r| (r[2] * r[3]) as u32).sum();
        let first = l * MAX_PARTIES;
        let mine = first..first + MAX_PARTIES;
        if on && self.barred[l] == 0 {
            for p in 0..MAX_PARTIES {
                // (A side's parties share theirs.)
                let v = self.view[p];
                self.view[first + p] = match self.view[..p].iter().position(|&u| u == v) {
                    Some(q) => self.view[first + q],
                    None => self.own_copy(v),
                };
            }
        }
        self.barred[l] = if on {
            self.barred[l] + tiles
        } else {
            self.barred[l].saturating_sub(tiles)
        };
        if self.barred[l] == 0 {
            // Alike again: back on the others' grids, its own not brought up
            // to date first.
            self.view.copy_within(..MAX_PARTIES, first);
            self.freed.water = true;
            self.drop_unwalked();
            let boxes = self.grids[0].groups(all);
            let boxes: Vec<[i32; 4]> = boxes.into_iter().map(|(g, _)| g).collect();
            for v in 0..self.grids.len() {
                self.reroute_near(v, &boxes, i32::from(CLEAR_CAP), true, regs, |i| {
                    regs.load(i) == load
                });
            }
            return;
        }
        let view = self.view;
        self.on_every_grid(|nav, v, from| {
            if view[mine.clone()].contains(&(v as u8)) {
                nav.change(v, all, Change::Barred(on), from, regs);
            }
        });
    }

    /// Whether any ground is barred to some load (see
    /// [`Nav::set_barred_all`]).
    pub(crate) fn bars_any(&self) -> bool {
        self.barred.iter().any(|&n| n > 0)
    }

    /// A copy of grid `v` of its own for someone who walks it: its number.
    fn own_copy(&mut self, v: u8) -> u8 {
        let own = Arc::new(Grid::clone(&self.grids[usize::from(v)]));
        self.grids.push(own);
        debug_assert!(self.grids.len() <= usize::from(u8::MAX));
        (self.grids.len() - 1) as u8
    }

    /// Drop the grids nobody walks (all but the first).
    fn drop_unwalked(&mut self) {
        let mut to = vec![0u8; self.grids.len()];
        let mut kept = Vec::with_capacity(self.grids.len());
        for (v, g) in self.grids.drain(..).enumerate() {
            if v == 0 || self.view.contains(&(v as u8)) {
                to[v] = kept.len() as u8;
                kept.push(g);
            }
        }
        self.grids = kept;
        for v in &mut self.view {
            *v = to[usize::from(*v)];
        }
    }

    /// Open (`on`) each of `all`'s tiles as a finished bridge's deck, over
    /// water or a flood, on every side's grid, or shut it again as the
    /// bridge falls (see [`crate::bridges`]).
    pub(crate) fn set_bridged_all(&mut self, all: &[[i32; 4]], on: bool, regs: &Regiments) {
        let decks = &mut self.built.decks;
        for &[x, y, w, d] in all {
            for t in (y..y + d).flat_map(|y| (x..x + w).map(move |x| (x, y))) {
                crate::terrain::set_member(decks, t, on);
            }
        }
        self.on_every_grid(|nav, v, from| nav.change(v, all, Change::Bridged(on), from, regs));
        self.find_passages();
    }

    /// Make deep water on each of `all`'s tiles wadeable (`on`, low water,
    /// dam-bared bed, or thick ice) or deep again, on every side's grid.
    pub(crate) fn set_exposed_all(&mut self, all: &[[i32; 4]], on: bool, regs: &Regiments) {
        self.on_every_grid(|nav, v, from| nav.change(v, all, Change::Exposed(on), from, regs));
    }
    /// The going on each of `tiles` (`(x, y, percent)`, those on the map)
    /// is now as given (see [`super::going_of`]): woods cleared or burnt
    /// out. Only costs change, so the portals stay put and only routes
    /// passing near the changed tiles are found again.
    pub(crate) fn set_going(&mut self, tiles: &[(i32, i32, u8)], regs: &Regiments) {
        self.on_every_grid(|nav, v, _| {
            let work = nav.search.work;
            let (grid0, grid) = grid_and_base(&mut nav.grids, v);
            let changed = grid.regoing(tiles, grid0, &mut nav.search);
            nav.search.work = work;
            nav.reroute_near(v, &changed, 0, false, regs, |_| true);
        });
    }

    /// The gate standing on `tiles` (put up with [`Nav::set_built`], so a
    /// wall to everyone until now), owned by `owner`, goes from letting
    /// through as `was` says to as `now` does. From the first gate that
    /// lets its owner's side through but not everyone, that side walks a
    /// grid of its own (see [`Nav`]).
    pub(crate) fn set_door(
        &mut self,
        tiles: [i32; 4],
        owner: PlayerId,
        was: Door,
        now: Door,
        regs: &Regiments,
    ) {
        let Some(&side) = self.side.get(usize::from(owner)) else {
            return;
        };
        if self.grids.is_empty() || was == now {
            return;
        }
        let (opens, opened) = (now.own || now.others, was.own || was.others);
        if opens != opened {
            crate::terrain::set_member(&mut self.built.gates, tiles, opens);
            self.find_passages();
        }
        let parties = self.parties;
        let walks = |view: &super::Views, v: u8| {
            (0..super::VIEWS).any(|k| {
                let p = k % MAX_PARTIES;
                view[k] == v && parties & !side & 1 << p != 0
            })
        };
        if now.own != now.others {
            // A copy of each grid the side shares, where the owner's side's
            // gates stand as for everyone (this is its first that doesn't).
            // The last side left on a shared grid keeps it as its own.
            for load in 0..super::LOADS {
                let v = self.view[load * MAX_PARTIES + usize::from(owner)];
                if !walks(&self.view, v) {
                    continue;
                }
                let new = self.own_copy(v);
                for k in 0..super::VIEWS {
                    if side & 1 << (k % MAX_PARTIES) != 0 && self.view[k] == v {
                        self.view[k] = new;
                    }
                }
            }
        }
        let own: [usize; super::LOADS] = core::array::from_fn(|load| {
            usize::from(self.view[load * MAX_PARTIES + usize::from(owner)])
        });
        self.on_every_grid(|nav, v, from| {
            let pick = |d: Door| if own.contains(&v) { d.own } else { d.others };
            if pick(was) != pick(now) {
                nav.change(v, &[tiles], Change::Opened(pick(now)), from, regs);
            }
        });
    }

    /// Make a change on every grid, `each` making it on grid `v` (and
    /// given the area number the grids give out new ones from). Every
    /// grid gives them out from the same one, so ground that changes alike
    /// on two grids is numbered alike; and the search keeps each sector it
    /// links meanwhile, so the grids that change alike link it once (see
    /// `Search::linked`). After, each side's grid shares again with the
    /// first every run of cells that came out alike on both (see
    /// [`super::cells`]), so a side's own grid keeps only the cells round
    /// its own gates.
    fn on_every_grid(&mut self, mut each: impl FnMut(&mut Nav, usize, u32)) {
        let from = self.grids.iter().map(|g| g.areas).max().unwrap_or(0);
        let cache_sectors = (self.grids.len() > 2)
            .then(|| (self.grids[0].sectors * self.grids[0].sectors) as usize);
        for v in 0..self.grids.len() {
            // Grid 0 is copied directly by gated grids on identical sectors,
            // so only grids 1..n-1 need `Search::linked` to share sectors that
            // differ from grid 0 (e.g. sectors holding grid 0's own gates).
            if v == 1
                && let Some(sectors) = cache_sectors
            {
                self.search.linked = Some(LinkedCache::new(sectors));
            }
            each(self, v, from);
        }
        self.search.linked = None;
        for v in 1..self.grids.len() {
            // With the first, then (ground barred to a load is barred to it
            // on every side's grid) with the first its load walks.
            let lead = (0..super::VIEWS).find(|&k| usize::from(self.view[k]) == v);
            let lead = lead.map(|k| usize::from(self.view[k / MAX_PARTIES * MAX_PARTIES]));
            for u in core::iter::once(0).chain(lead.filter(|&u| u != 0 && u != v)) {
                let other = self.grids[u].clone();
                if self.grids[v].shares_more_with(&other) {
                    Arc::make_mut(&mut self.grids[v]).share_from(&other);
                }
            }
        }
        for g in &mut self.grids {
            if g.written() {
                Arc::make_mut(g).settle();
            }
        }
    }

    /// Make `change` on each of `all`'s tiles on grid `v`, rerouting the
    /// regiments walking it whose routes pass near. New areas are numbered
    /// on from `from`.
    fn change(&mut self, v: usize, all: &[[i32; 4]], change: Change, from: u32, regs: &Regiments) {
        // Linking the grid again isn't the routes' search work this tick.
        let work = self.search.work;
        let (grid0, grid) = grid_and_base(&mut self.grids, v);
        // Not so near the most its cells hold that it would have to number
        // the whole map for want of new numbers (and so again each time).
        if grid.area.holds(from.saturating_add(ROOM)) {
            grid.areas = grid.areas.max(from);
        }
        let changed = grid.change_all(all, change, grid0, &mut self.search);
        self.search.work = work;
        let freed = match change {
            Change::Built(on) | Change::Barred(on) => !on,
            Change::Bridged(on) | Change::Exposed(on) => on,
            Change::Opened(open) => open,
        };
        match change {
            _ if !freed || changed.is_empty() => {}
            Change::Built(_) | Change::Opened(_) => self.freed.built = true,
            _ => self.freed.water = true,
        }
        // Any route passing near a change is found again (walking the old
        // way meanwhile: if the change blocks it, the regiment stops at
        // the edge and looks again then), and, once ground is freed, any
        // that found no way may find one now. Clearance may have changed
        // this far round it.
        self.reroute_near(v, &changed, i32::from(CLEAR_CAP), freed, regs, |_| true);
    }

    /// Find again the routes on grid `v`, of the regiment slots `whose`
    /// picks, passing within `reach` cells of any of the boxes of cells
    /// `changed`, and, if ground was `freed`, look again for those that
    /// found no way.
    fn reroute_near(
        &mut self,
        v: usize,
        changed: &[[i32; 4]],
        reach: i32,
        freed: bool,
        regs: &Regiments,
        whose: impl Fn(usize) -> bool,
    ) {
        if reach == 0 {
            self.reroute_near_boxes(v, &[], changed, freed, regs, whose);
        } else {
            self.reroute_near_boxes(v, changed, &[], freed, regs, whose);
        }
    }

    /// Find again the routes on grid `v`, of the regiment slots `whose`
    /// picks, passing within [`CLEAR_CAP`] cells of any box in
    /// `walk_changed` or intersecting any box in `cost_changed`, and, if
    /// ground was `freed`, look again for those that found no way.
    fn reroute_near_boxes(
        &mut self,
        v: usize,
        walk_changed: &[[i32; 4]],
        cost_changed: &[[i32; 4]],
        freed: bool,
        regs: &Regiments,
        whose: impl Fn(usize) -> bool,
    ) {
        if walk_changed.is_empty() && cost_changed.is_empty() {
            return;
        }
        let tile = |c: i32| Fx::from_ratio(c, CELLS_PER_TILE);
        let reach = i32::from(CLEAR_CAP);
        let mut near: Vec<(FxVec2, FxVec2)> =
            Vec::with_capacity(walk_changed.len() + cost_changed.len());
        for &[x0, y0, x1, y1] in walk_changed {
            near.push((
                FxVec2::new(tile(x0 - reach), tile(y0 - reach)),
                FxVec2::new(tile(x1 + reach), tile(y1 + reach)),
            ));
        }
        for &[x0, y0, x1, y1] in cost_changed {
            near.push((
                FxVec2::new(tile(x0), tile(y0)),
                FxVec2::new(tile(x1), tile(y1)),
            ));
        }
        for i in 0..self.route.len() {
            let walks = |i: usize| usize::from(self.view[usize::from(regs.tread(i))]) == v;
            if !regs.alive[i] || !walks(i) || !whose(i) {
                continue;
            }
            let ahead = match self.route[i] {
                Route::Direct => core::slice::from_ref(&self.goal[i]),
                Route::Waypoints => self.ahead(i),
                Route::Failed if freed => {
                    self.lost(i);
                    continue;
                }
                Route::Failed | Route::Idle | Route::Waiting | Route::Rerouting => continue,
            };
            let (mut a, mut b) = (regs.position[i], regs.position[i]);
            for p in ahead {
                a = FxVec2::new(a.x.min(p.x), a.y.min(p.y));
                b = FxVec2::new(b.x.max(p.x), b.y.max(p.y));
            }
            if near
                .iter()
                .any(|(lo, hi)| a.x <= hi.x && a.y <= hi.y && b.x >= lo.x && b.y >= lo.y)
            {
                self.reroute(i);
            }
        }
    }
}

/// Calls macro `$m` with the names of every layer of a grid's cells, so
/// what is done to each (sharing, settling) can't leave one out.
macro_rules! layers {
    ($m:ident) => {
        $m!(cost ground going built opened flooded exposed barred bridged clear area)
    };
}

/// `boxes` (cells, `[x0, y0, x1, y1]`, end exclusive) with every two that
/// overlap or touch joined into the box round both, until none do: the
/// grown boxes round a patch of tiles come out as one, so no cell in it
/// is visited twice.
fn merged(mut boxes: Vec<[i32; 4]>) -> Vec<[i32; 4]> {
    let mut joined = true;
    while joined {
        joined = false;
        let mut k = 0;
        while k < boxes.len() {
            let a = boxes[k];
            let touching = (k + 1..boxes.len()).find(|&j| {
                let b = boxes[j];
                a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
            });
            if let Some(j) = touching {
                let b = boxes.swap_remove(j);
                boxes[k] = [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ];
                joined = true;
            } else {
                k += 1;
            }
        }
    }
    boxes
}

impl Grid {
    /// Put up or pull down a building on the tiles `x..x + w` × `y..y + d`
    /// and bring the grid up to date, searching in `search`'s room.
    #[cfg(test)]
    pub(super) fn set_built(&mut self, tiles: [i32; 4], on: bool, search: &mut Search) {
        self.set_built_all(&[tiles], on, search);
    }

    /// [`Grid::set_built`] for each of `all`'s tiles (those on the map),
    /// bringing the grid up to date once for each group of them that fits
    /// in a [`GROUP`]-wide box. Returns each group's box of changed cells.
    #[cfg(test)]
    pub(super) fn set_built_all(
        &mut self,
        all: &[[i32; 4]],
        on: bool,
        search: &mut Search,
    ) -> Vec<[i32; 4]> {
        self.change_all(all, Change::Built(on), None, search)
    }

    /// `all`'s tiles (those on the map) in groups that fit a
    /// [`GROUP`]-wide box: each footprint's cells join the first group they
    /// fit in. Each group's box of cells, and its footprints' cells.
    fn groups(&self, all: &[[i32; 4]]) -> Vec<([i32; 4], Vec<[i32; 4]>)> {
        let mut groups: Vec<([i32; 4], Vec<[i32; 4]>)> = Vec::new();
        for c in all.iter().filter_map(|&tiles| self.cells(tiles)) {
            let joined = |g: [i32; 4]| {
                [
                    g[0].min(c[0]),
                    g[1].min(c[1]),
                    g[2].max(c[2]),
                    g[3].max(c[3]),
                ]
            };
            let fits = |u: [i32; 4]| u[2] - u[0] <= GROUP && u[3] - u[1] <= GROUP;
            match groups.iter_mut().find(|(g, _)| fits(joined(*g))) {
                Some((g, feet)) => {
                    *g = joined(*g);
                    feet.push(c);
                }
                None => groups.push((c, vec![c])),
            }
        }
        groups
    }

    /// Make `change` on each of `all`'s tiles (those on the map), applying
    /// all footprint mutations first and then running one merged clearance,
    /// area, portal, and relink pass. A group where no cell's cost came out
    /// different (one shut two ways) needs nothing more, and isn't among the
    /// boxes returned.
    fn change_all(
        &mut self,
        all: &[[i32; 4]],
        change: Change,
        grid0: Option<&Grid>,
        search: &mut Search,
    ) -> Vec<[i32; 4]> {
        let mut groups = self.groups(all);
        if groups.is_empty() {
            return Vec::new();
        }
        if matches!(change, Change::Opened(_)) && self.opened.is_empty() {
            // Made on the first door, so maps without gates don't carry it.
            self.opened = Cells::new(self.built.len(), 0);
        }
        if matches!(change, Change::Exposed(_)) && self.exposed.is_empty() {
            self.exposed = Cells::new(self.built.len(), false);
        }
        if matches!(change, Change::Barred(_)) && self.barred.is_empty() {
            self.barred = Cells::new(self.built.len(), 0);
        }
        if matches!(change, Change::Bridged(_)) && self.bridged.is_empty() {
            self.bridged = Cells::new(self.built.len(), 0);
        }
        let mut touched: Vec<[i32; 4]> = Vec::new();
        groups.retain(|(_, feet)| {
            let mut moved = false;
            let start = touched.len();
            for &[cx0, cy0, cx1, cy1] in feet {
                touched.push([cx0, cy0, cx1, cy1]);
                for cy in cy0..cy1 {
                    for cx in cx0..cx1 {
                        let i = self.idx(cx, cy) as usize;
                        let bump = |count: &mut Cells<u8>, on: bool| {
                            let n = count[i];
                            count.set(
                                i,
                                if on {
                                    n.saturating_add(1)
                                } else {
                                    n.saturating_sub(1)
                                },
                            );
                        };
                        match change {
                            Change::Built(on) => bump(&mut self.built, on),
                            Change::Opened(open) => bump(&mut self.opened, open),
                            Change::Exposed(on) => self.exposed.set(i, on),
                            Change::Barred(on) => bump(&mut self.barred, on),
                            Change::Bridged(on) => bump(&mut self.bridged, on),
                        }
                        let cost = self.cell_cost(i);
                        moved |= cost != self.cost[i];
                        self.cost.set(i, cost);
                    }
                }
            }
            if !moved {
                touched.truncate(start);
            }
            moved
        });
        let boxes: Vec<[i32; 4]> = groups.into_iter().map(|(g, _)| g).collect();
        if !boxes.is_empty() {
            self.changed_many(&boxes, &touched, None, grid0, search);
        }
        boxes
    }

    /// Apply all living-world mutations in `batch` in one pass over this
    /// grid. Returns `(walk_boxes, cost_boxes, freed_moved)` for route
    /// invalidation and waiting-regiment wake-ups.
    fn apply_living_batch(
        &mut self,
        batch: &LivingBatch<'_>,
        grid0: Option<&Grid>,
        search: &mut Search,
    ) -> (Vec<[i32; 4]>, Vec<[i32; 4]>, bool) {
        let mut walk_groups: Vec<([i32; 4], Vec<[i32; 4]>)> = Vec::new();
        let add_box = |groups: &mut Vec<([i32; 4], Vec<[i32; 4]>)>, c: [i32; 4]| {
            let joined = |g: [i32; 4]| {
                [
                    g[0].min(c[0]),
                    g[1].min(c[1]),
                    g[2].max(c[2]),
                    g[3].max(c[3]),
                ]
            };
            let fits = |u: [i32; 4]| u[2] - u[0] <= GROUP && u[3] - u[1] <= GROUP;
            match groups.iter_mut().find(|(g, _)| fits(joined(*g))) {
                Some((g, feet)) => {
                    *g = joined(*g);
                    feet.push(c);
                }
                None => groups.push((c, vec![c])),
            }
        };
        let frozen_changed = batch.frozen.is_some_and(|on| self.frozen != on);
        if let Some(on) = batch.frozen {
            self.frozen = on;
        }
        let has_exposed = batch.exposed.is_some_and(|(r, _)| !r.is_empty());
        let has_flooded = batch.flooded_on.iter().any(|r| !r.is_empty())
            || batch.flooded_off.iter().any(|r| !r.is_empty());
        if has_exposed && self.exposed.is_empty() {
            self.exposed = Cells::new(self.built.len(), false);
        }
        if has_flooded && self.flooded.is_empty() {
            self.flooded = Cells::new(self.built.len(), false);
        }
        if let Some((runs, on)) = batch.exposed {
            for &tiles in runs {
                let Some(c @ [cx0, cy0, cx1, cy1]) = self.cells(tiles) else {
                    continue;
                };
                add_box(&mut walk_groups, c);
                for cy in cy0..cy1 {
                    for cx in cx0..cx1 {
                        let i = self.idx(cx, cy) as usize;
                        self.exposed.set(i, on);
                    }
                }
            }
        }
        for (on, lists) in [(true, &batch.flooded_on), (false, &batch.flooded_off)] {
            for &runs in lists {
                for &tiles in runs {
                    let Some(c @ [cx0, cy0, cx1, cy1]) = self.cells(tiles) else {
                        continue;
                    };
                    add_box(&mut walk_groups, c);
                    for cy in cy0..cy1 {
                        for cx in cx0..cx1 {
                            let i = self.idx(cx, cy) as usize;
                            self.flooded.set(i, on);
                        }
                    }
                }
            }
        }
        let mut touched: Vec<[i32; 4]> = Vec::new();
        let mut freed_moved = false;
        walk_groups.retain(|(_, feet)| {
            let mut moved = false;
            let start = touched.len();
            for &[cx0, cy0, cx1, cy1] in feet {
                touched.push([cx0, cy0, cx1, cy1]);
                for cy in cy0..cy1 {
                    for cx in cx0..cx1 {
                        let i = self.idx(cx, cy) as usize;
                        let was = self.cost[i];
                        let cost = self.cell_cost(i);
                        if cost != was {
                            moved = true;
                            if was == BLOCKED && cost != BLOCKED {
                                freed_moved = true;
                            }
                            self.cost.set(i, cost);
                        }
                    }
                }
            }
            if !moved {
                touched.truncate(start);
            }
            moved
        });
        let walk_boxes: Vec<[i32; 4]> = walk_groups.into_iter().map(|(g, _)| g).collect();
        let mut ford_dirty: Option<Vec<bool>> = None;
        let mut cost_boxes: Vec<[i32; 4]> = Vec::new();
        if frozen_changed {
            let mut dirty = vec![false; (self.sectors * self.sectors) as usize];
            let fords = self.fords.clone();
            for &c in fords.iter() {
                #[cfg(test)]
                {
                    search.reprice_cells_checked += 1;
                }
                let i = c as usize;
                let cost = self.cell_cost(i);
                if cost != self.cost[i] {
                    self.cost.set(i, cost);
                    dirty[self.sector_of(c) as usize] = true;
                }
            }
            if !self.exposed.is_empty() {
                let exposed = self.exposed.clone();
                exposed.for_each_true(|i| {
                    let cost = self.cell_cost(i);
                    if cost != self.cost[i] {
                        self.cost.set(i, cost);
                        dirty[self.sector_of(i as u32) as usize] = true;
                    }
                });
            }
            cost_boxes = self.dirty_sector_boxes(&dirty);
            if !cost_boxes.is_empty() {
                ford_dirty = Some(dirty);
            }
        }
        if walk_boxes.is_empty() {
            if let Some(dirty) = &ford_dirty {
                self.relink_costs(dirty, grid0, search);
            }
            return (Vec::new(), cost_boxes, freed_moved);
        }
        self.changed_many(&walk_boxes, &touched, ford_dirty.as_deref(), grid0, search);
        (walk_boxes, cost_boxes, freed_moved)
    }

    /// Cell boxes for each sector marked true in `dirty`.
    fn dirty_sector_boxes(&self, dirty: &[bool]) -> Vec<[i32; 4]> {
        dirty
            .iter()
            .enumerate()
            .filter(|&(_, &d)| d)
            .map(|(k, _)| {
                let (sx, sy) = (
                    k as i32 % self.sectors * SECTOR,
                    k as i32 / self.sectors * SECTOR,
                );
                [
                    sx,
                    sy,
                    (sx + SECTOR).min(self.side),
                    (sy + SECTOR).min(self.side),
                ]
            })
            .collect()
    }

    /// Share with `other` every run of cells written on either since they
    /// were last shared that came out alike (see [`Cells::share_from`]).
    fn share_from(&mut self, other: &Grid) {
        macro_rules! each { ($($l:ident)*) => { $(self.$l.share_from(&other.$l);)* } }
        layers!(each);
    }

    /// Whether [`Grid::share_from`] would share a run it doesn't yet.
    fn shares_more_with(&self, other: &Grid) -> bool {
        macro_rules! any { ($($l:ident)*) => { $(self.$l.shares_more_with(&other.$l))||* } }
        layers!(any)
    }

    /// Whether any run of cells was written since they were last shared.
    fn written(&self) -> bool {
        macro_rules! any { ($($l:ident)*) => { $(self.$l.written())||* } }
        layers!(any)
    }

    /// Start counting writes afresh.
    fn settle(&mut self) {
        macro_rules! each { ($($l:ident)*) => { $(self.$l.settle();)* } }
        layers!(each);
    }

    /// What cell `i` costs to walk as things stand: blocked under a
    /// building (unless a door lets this grid's side through) or a flood,
    /// open on a bridge's deck or a frozen ford, a ford on deep water low
    /// water has bared, or open where thick ice bears troops, blocked where
    /// this grid's loads are barred, else the map's ground.
    fn cell_cost(&self, i: usize) -> u8 {
        let opened = self.opened.get(i).copied().unwrap_or(0);
        if self.built[i] > opened {
            BLOCKED
        } else if self.is_bridged(i) {
            super::price(DECK, 100)
        } else if self.is_flooded(i) || self.is_barred(i) {
            BLOCKED
        } else if self.ground[i] == BLOCKED && self.is_exposed(i) {
            let ground = if self.frozen { OPEN } else { super::SHALLOWS };
            self.priced(i, ground)
        } else if self.frozen && self.ground[i] == FORD {
            self.priced(i, OPEN)
        } else {
            self.priced(i, self.ground[i])
        }
    }

    /// Set the going on each of `tiles` (`(x, y, percent)`) and bring the
    /// costs and links up to date, searching in `search`'s room. Returns
    /// the boxes of cells whose cost may have changed: each changed tile's
    /// grown by [`super::BODY_REACH`]. No change while the grid has no
    /// going and every tile keeps its whole pace.
    fn regoing(
        &mut self,
        tiles: &[(i32, i32, u8)],
        grid0: Option<&Grid>,
        search: &mut Search,
    ) -> Vec<[i32; 4]> {
        let side = self.side / CELLS_PER_TILE;
        let on_map = |&&(x, y, _): &&(i32, i32, u8)| self.cells([x, y, 1, 1]).is_some();
        if self.going.is_empty() {
            if tiles.iter().filter(on_map).all(|&(_, _, g)| g == 100) {
                return Vec::new();
            }
            self.going = Cells::new((side * side) as usize, 100);
        }
        let mut dirty = vec![false; (self.sectors * self.sectors) as usize];
        let mut boxes = Vec::new();
        for &(x, y, g) in tiles {
            let Some(cells) = self.cells([x, y, 1, 1]) else {
                continue;
            };
            let t = (y * side + x) as usize;
            if self.going[t] == g {
                continue;
            }
            self.going.set(t, g);
            boxes.push(self.grow(cells, super::BODY_REACH));
        }
        // A cell's cost reads the going within reach of it (see
        // `Grid::block_going_at`), so every cell that near a changed tile
        // is priced again, once: a burnt-out patch is one box.
        let boxes = merged(boxes);
        for &cells in &boxes {
            for c in self.cells_in(cells).collect::<Vec<_>>() {
                let cost = self.cell_cost(c as usize);
                if cost != self.cost[c as usize] {
                    self.cost.set(c as usize, cost);
                    dirty[self.sector_of(c) as usize] = true;
                }
            }
        }
        if !dirty.contains(&true) {
            return Vec::new();
        }
        self.relink_costs(&dirty, grid0, search);
        boxes
    }

    /// Link the sectors marked `dirty` again after only cell costs changed
    /// (portals and reachability stay put), updating `edge_cost` in place
    /// without rebuilding portals.
    fn relink_costs(&mut self, dirty: &[bool], grid0: Option<&Grid>, search: &mut Search) {
        #[cfg(test)]
        {
            search.relink_calls += 1;
        }
        for (s, &d) in dirty.iter().enumerate() {
            if !d {
                continue;
            }
            let n_start = self.sector_first[s] as usize;
            let n_end = self.sector_first[s + 1] as usize;
            // Update cross-edge link costs for nodes in this sector and their partners.
            for idx in n_start..n_end {
                let u = self.sector_nodes[idx];
                let p = u ^ 1;
                let c = self.step_cost(
                    self.node_cell[u as usize],
                    self.node_cell[p as usize],
                    false,
                    GRAPH_BERTH,
                );
                self.edge_cost[self.edge_first[u as usize] as usize] = c;
                self.edge_cost[self.edge_first[p as usize] as usize] = c;
            }
            if n_end - n_start < 2 {
                continue;
            }
            if let Some(g0) = grid0
                && self.same_sector_ground(g0, s)
                && self.cells_of(s).eq(g0.cells_of(s))
            {
                let g0_nodes = g0.nodes_in(s);
                for (k, idx) in (n_start..n_end).enumerate() {
                    let u = self.sector_nodes[idx] as usize;
                    let u0 = g0_nodes[k] as usize;
                    let e0 = self.edge_first[u] as usize + 1;
                    let e1 = self.edge_first[u + 1] as usize;
                    let g0_e0 = g0.edge_first[u0] as usize + 1;
                    let g0_e1 = g0.edge_first[u0 + 1] as usize;
                    debug_assert_eq!(e1 - e0, g0_e1 - g0_e0);
                    self.edge_cost[e0..e1].copy_from_slice(&g0.edge_cost[g0_e0..g0_e1]);
                }
                continue;
            }
            let costs = self.sector_costs(search, s);
            let n = n_end - n_start;
            for p in 0..n {
                let u = self.sector_nodes[n_start + p] as usize;
                let row = &costs[p * n..][..n];
                let mut e = self.edge_first[u] as usize + 1;
                for (k, &c) in row.iter().enumerate() {
                    if k != p && c != super::NONE {
                        debug_assert_eq!(self.edge_to[e], self.sector_nodes[n_start + k]);
                        self.edge_cost[e] = c;
                        e += 1;
                    }
                }
                debug_assert_eq!(e, self.edge_first[u + 1] as usize);
            }
        }
    }

    /// Freeze the fords and bared river beds (`on`) or thaw them and bring the links up to
    /// date, searching in `search`'s room. Only costs change (never
    /// whether a cell is blocked), so clearance, areas and portals stay as
    /// they are and only the sectors holding a ford are linked again.
    /// Returns each of those sectors' box of cells.
    #[cfg(test)]
    fn reprice(&mut self, on: bool, search: &mut Search) -> Vec<[i32; 4]> {
        self.frozen = on;
        let mut dirty = vec![false; (self.sectors * self.sectors) as usize];
        let fords = self.fords.clone();
        for &c in fords.iter() {
            search.reprice_cells_checked += 1;
            let i = c as usize;
            let cost = self.cell_cost(i);
            if cost != self.cost[i] {
                self.cost.set(i, cost);
                dirty[self.sector_of(c) as usize] = true;
            }
        }
        if !self.exposed.is_empty() {
            let exposed = self.exposed.clone();
            exposed.for_each_true(|i| {
                let cost = self.cell_cost(i);
                if cost != self.cost[i] {
                    self.cost.set(i, cost);
                    dirty[self.sector_of(i as u32) as usize] = true;
                }
            });
        }
        let boxes = self.dirty_sector_boxes(&dirty);
        if boxes.is_empty() {
            return boxes;
        }
        self.relink_costs(&dirty, None, search);
        boxes
    }

    /// Bring the grid up to date after all cell boxes in `boxes` (cell
    /// coordinates, end exclusive; `touched` holds the individual changed
    /// footprints/runs) changed cost, plus any extra cost-only `extra_dirty`
    /// sectors (e.g. frozen fords), in one clearance, area, portal, and
    /// relink pass.
    fn changed_many(
        &mut self,
        boxes: &[[i32; 4]],
        touched: &[[i32; 4]],
        extra_dirty: Option<&[bool]>,
        grid0: Option<&Grid>,
        search: &mut Search,
    ) {
        if boxes.is_empty() {
            return;
        }
        // Keep per-group wide/near boxes separate rather than merging them
        // into one giant bounding box (e.g. along a diagonal river): running
        // `measure_clearance_in` sequentially over each `CLEAR_CAP + 1` window
        // is exact by the triangle inequality, and `place_portals` /
        // `renumber_boxes` only touch ground actually near the changed cells.
        let wide_boxes: Vec<[i32; 4]> = boxes
            .iter()
            .map(|&b| self.grow(b, i32::from(CLEAR_CAP) + 1))
            .collect();
        // Cells that may open or shut: areas read only whether a cell is
        // open (clearance of at least CLEARANCE), so a cell further than
        // that from the change can't have moved them, whatever its
        // clearance did.
        let near_boxes: Vec<[i32; 4]> = boxes
            .iter()
            .map(|&b| self.grow(b, i32::from(CLEARANCE)))
            .collect();
        let room_was: Vec<Vec<u8>> = wide_boxes
            .iter()
            .map(|&w| self.cells_in(w).map(|c| self.link_room(c)).collect())
            .collect();
        for &[wx0, wy0, wx1, wy1] in &wide_boxes {
            if let Some(g0) = grid0
                && self.cost_same_in(g0, self.grow([wx0, wy0, wx1, wy1], i32::from(CLEAR_CAP)))
            {
                self.copy_clear_from(g0, [wx0, wy0, wx1, wy1]);
            } else {
                self.measure_clearance_in(wx0, wy0, wx1, wy1);
            }
        }
        self.renumber_boxes(&near_boxes, search);
        // Sectors a cell that may have opened or shut lies in, and those
        // where a cell's room as links read it changed (links keep
        // GRAPH_BERTH from blocked ground where they can, so their costs
        // read clearance up to it, further out than cells open or shut).
        let mut dirty = match extra_dirty {
            Some(d) => d.to_vec(),
            None => vec![false; (self.sectors * self.sectors) as usize],
        };
        for &t in touched {
            let [dx0, dy0, dx1, dy1] = self.grow(t, i32::from(CLEARANCE));
            for sy in dy0 / SECTOR..=(dy1 - 1) / SECTOR {
                for sx in dx0 / SECTOR..=(dx1 - 1) / SECTOR {
                    dirty[(sy * self.sectors + sx) as usize] = true;
                }
            }
        }
        for (&w, was_list) in wide_boxes.iter().zip(&room_was) {
            for (c, &was) in self.cells_in(w).zip(was_list) {
                if self.link_room(c) != was {
                    dirty[self.sector_of(c) as usize] = true;
                }
            }
        }
        let old = OldGraph::take(self);
        #[cfg(test)]
        {
            search.place_portals_calls += 1;
        }
        // Portals sit where clearance is greatest, so only edges near
        // cells whose clearance may have changed can move.
        let partner = self.place_portals(Some((&old, &wide_boxes)));
        // A sector whose portals moved (a neighbour's edge changed) is
        // linked again too.
        for (s, d) in dirty.iter_mut().enumerate() {
            if !*d && !old.cells_of(s).eq(self.cells_of(s)) {
                *d = true;
            }
        }
        self.relink(&partner, &old, &dirty, grid0, search);
        self.node_room = self.node_room();
        search.fit(self);
    }

    /// Bring areas up to date across all `near_boxes` by separating shut-only
    /// and open-only transitions so incremental `renumber_near`/`renumber_far`
    /// handles mixed batches without unnecessary full-map `number_areas`
    /// fallbacks.
    fn renumber_boxes(
        &mut self,
        near_boxes: &[[i32; 4]],
        #[allow(unused_variables)] search: &mut Search,
    ) {
        // Pass 1 (shut-only): cells that were open (`area != 0`) and are now shut.
        for &near in near_boxes {
            let has_shut = self
                .cells_in(near)
                .any(|c| self.area.get(c as usize) != 0 && !self.open_cell(c));
            if !has_shut {
                continue;
            }
            let was_open: Vec<bool> = self
                .cells_in(near)
                .map(|c| self.area.get(c as usize) != 0)
                .collect();
            let now_open: Vec<bool> = self
                .cells_in(near)
                .zip(&was_open)
                .map(|(c, &was)| was && self.open_cell(c))
                .collect();
            if !self.renumber_near_step(near, &was_open, &now_open)
                && !self.renumber_far_step(near, &was_open, &now_open)
            {
                #[cfg(test)]
                {
                    search.number_areas_calls += 1;
                }
                self.number_areas();
                return;
            }
        }
        // Pass 2 (open-only): cells that were shut (`area == 0`) and are now open.
        for &near in near_boxes {
            let has_open = self
                .cells_in(near)
                .any(|c| self.area.get(c as usize) == 0 && self.open_cell(c));
            if !has_open {
                continue;
            }
            let was_open: Vec<bool> = self
                .cells_in(near)
                .map(|c| self.area.get(c as usize) != 0)
                .collect();
            let now_open: Vec<bool> = self
                .cells_in(near)
                .zip(&was_open)
                .map(|(c, &was)| was || self.open_cell(c))
                .collect();
            if !self.renumber_near_step(near, &was_open, &now_open)
                && !self.renumber_far_step(near, &was_open, &now_open)
            {
                #[cfg(test)]
                {
                    search.number_areas_calls += 1;
                }
                self.number_areas();
                return;
            }
        }
    }

    /// The box `[x0, y0, x1, y1]` (cells, end exclusive) grown by `by` on
    /// every side, kept within the map.
    fn grow(&self, [x0, y0, x1, y1]: [i32; 4], by: i32) -> [i32; 4] {
        [
            (x0 - by).max(0),
            (y0 - by).max(0),
            (x1 + by).min(self.side),
            (y1 + by).min(self.side),
        ]
    }

    /// Whether `self.cost` equals `other.cost` across every cell in `box_`.
    fn cost_same_in(&self, other: &Grid, [x0, y0, x1, y1]: [i32; 4]) -> bool {
        let side = self.side as usize;
        let len = (x1 - x0) as usize;
        (y0..y1).all(|y| {
            let start = y as usize * side + x0 as usize;
            self.cost.slice_eq(&other.cost, start, len)
        })
    }

    /// Copy clearance cells in `[x0, y0, x1, y1]` from `other`.
    fn copy_clear_from(&mut self, other: &Grid, [x0, y0, x1, y1]: [i32; 4]) {
        let side = self.side as usize;
        let len = (x1 - x0) as usize;
        for y in y0..y1 {
            let start = y as usize * side + x0 as usize;
            self.clear.copy_slice_from(&other.clear, start, len);
        }
    }

    /// Chessboard distance from each cell in the window `x0..x1` × `y0..y1`
    /// to the nearest blocked cell (the ground beyond the map edge counts
    /// as blocked), up to [`CLEAR_CAP`], in two sweeps, reading the cells
    /// just outside the window as they stand. Over the whole map this is
    /// the grid's clearance; over a window it is exact as long as every
    /// cell outside it is more than [`CLEAR_CAP`] from the cells that
    /// changed.
    pub(super) fn measure_clearance_in(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        // Measured in a list of the window's cells and a ring of cells
        // round it (as they stand; 0 beyond the map's edge), then written
        // back where they changed, so cells shared with other grids that
        // come out the same stay shared.
        let side = self.side;
        let (w, h) = ((x1 - x0 + 2) as usize, (y1 - y0 + 2) as usize);
        let mut local = vec![0u8; w * h];
        for (ly, y) in (y0 - 1..=y1).enumerate() {
            for (lx, x) in (x0 - 1..=x1).enumerate() {
                if x < 0 || y < 0 || x >= side || y >= side {
                    continue;
                }
                let i = (y * side + x) as usize;
                let inside = (x0..x1).contains(&x) && (y0..y1).contains(&y);
                local[ly * w + lx] = if !inside {
                    self.clear[i]
                } else if self.cost[i] == BLOCKED {
                    0
                } else {
                    CLEAR_CAP
                };
            }
        }
        let whole = x0 == 0 && y0 == 0 && x1 == side && y1 == side;
        // The window's cells, as places in the list.
        let cells = (1..h - 1).flat_map(|ly| (1..w - 1).map(move |lx| ly * w + lx));
        let step = |d: u8, here: u8| here.min(d.saturating_add(1).min(CLEAR_CAP));
        for l in cells.clone() {
            if local[l] == 0 {
                continue;
            }
            let mut d = local[l - 1]
                .min(local[l - 1 - w])
                .min(local[l - w])
                .min(local[l + 1 - w]);
            // In a window, every neighbour, so the cells just outside it
            // on the far sides are read too (over the whole map there
            // are none, and the cells ahead are still to be measured).
            if !whole {
                d = d
                    .min(local[l + 1])
                    .min(local[l + 1 + w])
                    .min(local[l + w])
                    .min(local[l - 1 + w]);
            }
            local[l] = step(d, local[l]);
        }
        for l in cells.clone().rev() {
            if local[l] == 0 {
                continue;
            }
            let d = local[l + 1]
                .min(local[l + 1 + w])
                .min(local[l + w])
                .min(local[l - 1 + w]);
            local[l] = step(d, local[l]);
        }
        for (ly, y) in (y0..y1).enumerate() {
            for (lx, x) in (x0..x1).enumerate() {
                self.clear
                    .set((y * side + x) as usize, local[(ly + 1) * w + lx + 1]);
            }
        }
    }

    /// Cell `c`'s clearance as links' costs read it (see [`Grid::weight`]),
    /// and whether it is open.
    fn link_room(&self, c: u32) -> u8 {
        self.clear[c as usize].min(GRAPH_BERTH)
    }

    /// The cells of the box `[x0, y0, x1, y1]` (end exclusive), row by row.
    fn cells_in(&self, [x0, y0, x1, y1]: [i32; 4]) -> impl Iterator<Item = u32> + '_ {
        (y0..y1).flat_map(move |y| (x0..x1).map(move |x| self.idx(x, y)))
    }

    /// Bring the areas up to date after only cells in `near` (a box) may
    /// have opened or shut, `was_open` saying which were open before, by
    /// looking only in a box [`SECTOR`] cells wider. The box's open cells
    /// are joined into pieces, as they stand now and as they stood before,
    /// and each piece now takes the area its cells had. Pieces that reach
    /// out of the box keep their area; so does the first of an area's
    /// pieces when none of them do. The rest (pockets cut off inside the
    /// box, and new ground) take new numbers. Returns false when that
    /// can't be told from the box alone: two areas joined, or a piece from
    /// before cut into two that both reach out (they may or may not meet
    /// again beyond), or new numbers would no longer fit 16 bits (see
    /// [`Areas`]). Then the whole map must be numbered again: cells in
    /// `near` that opened or shut have already lost their areas. Areas are only ever compared, so their numbers may
    /// differ from a fresh numbering's.
    #[cfg(test)]
    pub(super) fn renumber_near(&mut self, near: [i32; 4], was_open: &[bool]) -> bool {
        let now_open: Vec<bool> = self.cells_in(near).map(|c| self.open_cell(c)).collect();
        self.renumber_near_step(near, was_open, &now_open)
    }

    fn renumber_near_step(&mut self, near: [i32; 4], was_open: &[bool], now_open: &[bool]) -> bool {
        let b @ [bx0, by0, bx1, by1] = self.grow(near, SECTOR);
        let (w, h) = ((bx1 - bx0) as usize, (by1 - by0) as usize);
        let side = self.side;
        // The map's index of the box's `l`th cell.
        let cell = |l: u32| {
            let l = l as usize;
            ((by0 + (l / w) as i32) * side + bx0 + (l % w) as i32) as usize
        };
        // Which of the box's cells were open before, and are now (only
        // cells in `near` can differ; outside `near`, `self.area != 0` is
        // exact for the current step).
        let mut before: Vec<bool> = self
            .cells_in(b)
            .map(|c| self.area.get(c as usize) != 0)
            .collect();
        let mut now = before.clone();
        let [nx0, ny0, nx1, ny1] = near;
        let near_local = (ny0..ny1).flat_map(|y| (nx0..nx1).map(move |x| (x, y)));
        for ((x, y), (&was, &is_now)) in near_local.zip(was_open.iter().zip(now_open)) {
            let l = (y - by0) as usize * w + (x - bx0) as usize;
            before[l] = was;
            now[l] = is_now;
            // Cells that shut have no area; cells that opened have none yet.
            if was != is_now {
                self.area.set((y * side + x) as usize, 0);
            }
        }
        let (_, pieces, cells) = pieces_of(&now, w, h);
        let (piece_before, pieces_before, _) = pieces_of(&before, w, h);
        // Whether a cell is on a side of the box that isn't the map's edge,
        // and so may lead on beyond. Such cells never change.
        let edge = |l: u32| {
            let (x, y) = (bx0 + (l as usize % w) as i32, by0 + (l as usize / w) as i32);
            (x == bx0 && bx0 > 0)
                || (y == by0 && by0 > 0)
                || (x == bx1 - 1 && bx1 < side)
                || (y == by1 - 1 && by1 < side)
        };
        // Per piece now: whether it reaches out of the box; (area, piece)
        // for each piece's one old area; and which piece now holds each
        // piece from before's way out of the box.
        let mut reaches = vec![false; pieces.len()];
        let mut had: Vec<(u32, usize)> = Vec::new();
        let mut holder = vec![u32::MAX; pieces_before.len()];
        for (p, range) in pieces.iter().enumerate() {
            let mut area = 0;
            for &l in &cells[range.clone()] {
                match (area, self.area.get(cell(l))) {
                    (_, 0) => {}
                    (0, a) => area = a,
                    (a, b) if a != b => return false, // two areas joined
                    _ => {}
                }
                if edge(l) {
                    reaches[p] = true;
                    let o = &mut holder[piece_before[l as usize] as usize];
                    if *o == u32::MAX {
                        *o = p as u32;
                    } else if *o != p as u32 {
                        return false; // cut in two, both reaching out
                    }
                }
            }
            if area != 0 {
                had.push((area, p));
            }
        }
        let mut number: Vec<u32> = vec![0; pieces.len()];
        had.sort_unstable();
        for run in had.chunk_by(|a, b| a.0 == b.0) {
            let mut kept = false;
            for &(a, p) in run.iter().filter(|&&(_, p)| reaches[p]) {
                number[p] = a;
                kept = true;
            }
            if !kept {
                number[run[0].1] = run[0].0;
            }
        }
        // Numbers that would no longer fit the areas' narrow cells are
        // given out afresh instead, by numbering the whole map again.
        let new = number.iter().filter(|&&n| n == 0).count() as u32;
        if !self.area.holds(self.areas.saturating_add(new)) {
            return false;
        }
        for n in number.iter_mut().filter(|n| **n == 0) {
            self.areas += 1;
            *n = self.areas;
        }
        for (range, &n) in pieces.iter().zip(&number) {
            for &l in &cells[range.clone()] {
                self.area.set(cell(l), n);
            }
        }
        true
    }

    /// Bring the areas up to date where [`Grid::renumber_near`] couldn't
    /// tell from its box alone (it has already cleared the areas of the
    /// cells in `near` that opened or shut), by racing floods out of the
    /// box instead of numbering the whole map again. Every flood takes one
    /// cell a turn, and the race ends when all but one have run out of
    /// ground, so it costs about the second biggest area's cells rather
    /// than the map's: a gate opening or shutting in a town wall walks the
    /// town, not the map.
    ///
    /// - Ground that opened can only join areas: each set of areas joined
    ///   floods within its own cells, and those that run out take the
    ///   number of the one still going.
    /// - Ground that shut can only cut them: the pieces of each piece from
    ///   before that was cut in two or more flood over their area's cells,
    ///   pieces whose floods meet are one, and each that runs out on its
    ///   own takes a new number (and so does any other piece of the area
    ///   its flood reached). An area none of whose pieces was cut in the
    ///   box keeps its number unraced.
    ///
    /// Returns false, for the whole map to be numbered again, when ground
    /// both opened and shut, the numbers wouldn't fit 16 bits, or the
    /// floods would cover more cells than the map holds (numbering the
    /// map costs about that).
    #[cfg(test)]
    pub(super) fn renumber_far(&mut self, near: [i32; 4], was_open: &[bool]) -> bool {
        let now_open: Vec<bool> = self.cells_in(near).map(|c| self.open_cell(c)).collect();
        self.renumber_far_step(near, was_open, &now_open)
    }

    fn renumber_far_step(&mut self, near: [i32; 4], was_open: &[bool], now_open: &[bool]) -> bool {
        let (mut opened, mut shut) = (false, false);
        for (&was, &now) in was_open.iter().zip(now_open) {
            opened |= now && !was;
            shut |= was && !now;
        }
        if opened && shut {
            return false;
        }
        let b @ [bx0, by0, bx1, _] = self.grow(near, SECTOR);
        let w = (bx1 - bx0) as usize;
        let side = self.side;
        let cell = |l: u32| {
            let l = l as usize;
            ((by0 + (l / w) as i32) * side + bx0 + (l % w) as i32) as u32
        };
        let mut now: Vec<bool> = self
            .cells_in(b)
            .map(|c| self.area.get(c as usize) != 0)
            .collect();
        let [nx0, ny0, nx1, ny1] = near;
        let near_local = (ny0..ny1).flat_map(|y| (nx0..nx1).map(move |x| (x, y)));
        for ((x, y), &is_now) in near_local.zip(now_open) {
            now[(y - by0) as usize * w + (x - bx0) as usize] = is_now;
        }
        let h = now.len() / w.max(1);
        let (_, pieces, local) = pieces_of(&now, w, h);
        let cells: Vec<u32> = local.iter().map(|&l| cell(l)).collect();
        // Cells the floods may still cover, all races together. On large maps
        // cap at 32k cells: any walled town fits easily, while a whole-map
        // river split falls back to fast linear `number_areas` instead of
        // walking a million cells through `Cells::set`.
        let mut budget = ((side * side) as usize).min(32_768);
        // Each piece's areas from before, in order, once each.
        let held: Vec<Vec<u32>> = pieces
            .iter()
            .map(|r| {
                let mut a: Vec<u32> = (cells[r.clone()].iter())
                    .map(|&c| self.area.get(c as usize))
                    .filter(|&a| a != 0)
                    .collect();
                a.sort_unstable();
                a.dedup();
                a
            })
            .collect();
        // Each piece's number once the race is run; 0 for a new one.
        let mut number: Vec<u32> = vec![0; pieces.len()];
        if opened {
            // Areas joined in a piece, as sets: each area's set by the
            // smallest area in it.
            let mut all: Vec<u32> = held.iter().flatten().copied().collect();
            all.sort_unstable();
            all.dedup();
            let at = |a: u32| all.binary_search(&a).expect("a held area");
            let mut set: Vec<usize> = (0..all.len()).collect();
            for areas in &held {
                for pair in areas.windows(2) {
                    let (ra, rb) = (root(&mut set, at(pair[0])), root(&mut set, at(pair[1])));
                    set[ra.max(rb)] = ra.min(rb);
                }
            }
            let mut joined: Vec<Vec<u32>> = vec![Vec::new(); all.len()];
            for (k, &a) in all.iter().enumerate() {
                joined[root(&mut set, k)].push(a);
            }
            let mut to = all.clone();
            for areas in joined.iter().filter(|j| j.len() > 1) {
                // A cell of each area to flood from: the first the box has.
                let seeds: Vec<Vec<u32>> = areas
                    .iter()
                    .map(|&a| {
                        let c = cells.iter().find(|&&c| self.area.get(c as usize) == a);
                        vec![*c.expect("a cell of each held area")]
                    })
                    .collect();
                let Some(won) = self.race(areas, seeds, false, &mut budget) else {
                    return false;
                };
                for &a in areas {
                    to[at(a)] = won;
                }
            }
            for (n, areas) in number.iter_mut().zip(&held) {
                if let Some(&a) = areas.first() {
                    *n = to[at(a)];
                }
            }
        } else {
            // Each piece now lies in one piece from before (cells only
            // shut): the pieces from before, as the box stood.
            let mut before = now.clone();
            let [nx0, ny0, nx1, ny1] = near;
            let near_local = (ny0..ny1).flat_map(|y| (nx0..nx1).map(move |x| (x, y)));
            for ((x, y), &was) in near_local.zip(was_open) {
                before[(y - by0) as usize * w + (x - bx0) as usize] = was;
            }
            let (piece_before, _, _) = pieces_of(&before, w, h);
            // The pieces of each area, by the piece from before each was
            // part of.
            let mut by_area: Vec<(u32, u32, usize)> = (held.iter().enumerate())
                .filter_map(|(p, a)| {
                    let was = piece_before[local[pieces[p].start] as usize];
                    a.first().map(|&a| (a, was, p))
                })
                .collect();
            by_area.sort_unstable();
            for run in by_area.chunk_by(|x, y| x.0 == y.0) {
                let area = run[0].0;
                // Pieces of a piece from before that was cut.
                let cut: Vec<usize> = (run.chunk_by(|x, y| x.1 == y.1))
                    .filter(|was| was.len() > 1)
                    .flat_map(|was| was.iter().map(|&(_, _, p)| p))
                    .collect();
                if cut.is_empty() {
                    for &(_, _, p) in run {
                        number[p] = area;
                    }
                    continue;
                }
                let seeds: Vec<Vec<u32>> = (cut.iter())
                    .map(|&p| cells[pieces[p].clone()].to_vec())
                    .collect();
                let areas = vec![area; cut.len()];
                let Some(_) = self.race(&areas, seeds, true, &mut budget) else {
                    return false;
                };
                // The race left each piece's ground numbered (the pieces
                // it didn't start from too): read it back.
                for &(_, _, p) in run {
                    number[p] = self.area.get(cells[pieces[p].start] as usize);
                }
            }
        }
        let new = number.iter().filter(|&&n| n == 0).count() as u32;
        if !self.area.holds(self.areas.saturating_add(new)) {
            return false;
        }
        for (range, n) in pieces.iter().zip(number.iter_mut()) {
            if *n == 0 {
                self.areas += 1;
                *n = self.areas;
            }
            for &c in &cells[range.clone()] {
                self.area.set(c as usize, *n);
            }
        }
        true
    }

    /// Race floods from each of `seeds` (cells of area `areas[k]` for
    /// flood `k`) over the cells of its area, one cell each a turn, until
    /// at most one is still going (see [`Grid::renumber_far`]), and number
    /// the ground they covered. If `meet`, the areas are all one and
    /// floods that run into each other go on as one; a flood out of
    /// ground takes a new number, and the one still going (or, if none is,
    /// the first) keeps the area's. Otherwise each flood stays in its own
    /// area, and every area takes the number of the one still going (or,
    /// if none is, the biggest): that number is returned. `None` if the
    /// numbers wouldn't fit 16 bits, or the floods would cover more than
    /// `budget` cells (which counts down by those they cover); the areas
    /// must then be numbered afresh.
    fn race(
        &mut self,
        areas: &[u32],
        seeds: Vec<Vec<u32>>,
        meet: bool,
        budget: &mut usize,
    ) -> Option<u32> {
        let n = seeds.len() as u32;
        // Each flood marks the cells it covers with a number of its own,
        // above every number given out, and its cells double as its queue.
        let mark = self.areas + 1;
        if !self.area.holds(self.areas.saturating_add(2 * n)) {
            return None;
        }
        let mut floods: Vec<(Vec<u32>, usize)> = seeds.into_iter().map(|s| (s, 0)).collect();
        for (k, (cells, _)) in floods.iter().enumerate() {
            for &c in cells {
                self.area.set(c as usize, mark + k as u32);
            }
        }
        // Floods that met, as sets (each flood's set by its first flood).
        let mut set: Vec<usize> = (0..floods.len()).collect();
        let side = self.side;
        // Floods still going in each set (by its first flood), and how many
        // sets have any.
        let mut left: Vec<usize> = vec![1; floods.len()];
        for (k, (cells, _)) in floods.iter().enumerate() {
            if cells.is_empty() {
                left[k] = 0;
            }
        }
        let mut alive = left.iter().filter(|&&l| l > 0).count();
        'race: while alive > 1 {
            // Each flood still going takes one cell.
            for k in 0..floods.len() {
                if floods[k].1 == floods[k].0.len() {
                    continue;
                }
                let c = floods[k].0[floods[k].1];
                floods[k].1 += 1;
                *budget = budget.checked_sub(1)?;
                let (x, y) = (c as i32 % side, c as i32 / side);
                let next = [
                    (x + 1 < side).then(|| c + 1),
                    (x > 0).then(|| c - 1),
                    (y + 1 < side).then(|| c + side as u32),
                    (y > 0).then(|| c - side as u32),
                ];
                for m in next.into_iter().flatten() {
                    let a = self.area.get(m as usize);
                    if a == areas[k] {
                        self.area.set(m as usize, mark + k as u32);
                        floods[k].0.push(m);
                    } else if meet && (mark..mark + n).contains(&a) {
                        let (ra, rb) = (root(&mut set, k), root(&mut set, (a - mark) as usize));
                        if ra != rb {
                            let (lo, hi) = (ra.min(rb), ra.max(rb));
                            if left[lo] > 0 && left[hi] > 0 {
                                alive -= 1;
                            }
                            set[hi] = lo;
                            left[lo] += left[hi];
                        }
                    }
                }
                if floods[k].1 == floods[k].0.len() {
                    let r = root(&mut set, k);
                    left[r] -= 1;
                    if left[r] == 0 {
                        alive -= 1;
                    }
                }
                if alive <= 1 {
                    break 'race;
                }
            }
        }
        let going = (0..floods.len())
            .find(|&k| floods[k].1 < floods[k].0.len())
            .map(|k| root(&mut set, k));
        if meet {
            // Sets out of ground take new numbers; the one going keeps it.
            let keep = going.unwrap_or(0);
            let mut numbers: Vec<u32> = vec![0; floods.len()];
            for k in 0..floods.len() {
                let r = root(&mut set, k);
                if numbers[r] == 0 {
                    numbers[r] = if r == keep {
                        areas[k]
                    } else {
                        self.areas += 1;
                        self.areas
                    };
                }
                numbers[k] = numbers[r];
            }
            for (k, (cells, _)) in floods.iter().enumerate() {
                for &c in cells {
                    self.area.set(c as usize, numbers[k]);
                }
            }
            Some(areas[keep])
        } else {
            let won = going.unwrap_or_else(|| {
                (0..floods.len())
                    .max_by_key(|&k| (floods[k].0.len(), core::cmp::Reverse(k)))
                    .expect("a flood")
            });
            for (cells, _) in &floods {
                for &c in cells {
                    self.area.set(c as usize, areas[won]);
                }
            }
            Some(areas[won])
        }
    }

    /// Number the connected areas of open ground, so a search never starts
    /// for a goal that can't be reached: each area by the first cell met in
    /// it, row by row, as a flood fill from each new cell would, but in two
    /// passes over the map. A step on the diagonal
    /// needs both squares beside it open, so areas join along rows and
    /// columns only: the first pass gives each open cell the label of the
    /// cell behind or above it (a new one if both are shut), noting labels
    /// that meet as one; the second numbers each area by the first cell
    /// met in it.
    pub(super) fn number_areas(&mut self) {
        let side = self.side as usize;
        let n = side * side;
        let mut narrow = vec![0u16; n];
        self.area = match number_cells(&self.clear, &mut narrow, side) {
            Some(next) => {
                self.areas = next;
                Areas::Narrow(Cells::from_slice(&narrow))
            }
            // More labels than 16 bits hold (only on ground cut into tens
            // of thousands of pieces): label it again in 32, and hold the
            // numbers in 16 if they fit.
            None => {
                drop(narrow);
                let mut wide = vec![0u32; n];
                let next = number_cells(&self.clear, &mut wide, side);
                self.areas = next.expect("a label for every cell");
                match u16::try_from(self.areas) {
                    Ok(_) => Areas::Narrow(Cells::from_slice(
                        &wide.iter().map(|&a| a as u16).collect::<Vec<_>>(),
                    )),
                    Err(_) => Areas::Wide(Cells::from_slice(&wide)),
                }
            }
        };
    }

    /// The node cells of sector `s`, in order.
    fn cells_of(&self, s: usize) -> impl Iterator<Item = u32> + '_ {
        self.nodes_in(s).iter().map(|&n| self.node_cell[n as usize])
    }

    /// Whether sector `s` has identical cell costs and clearances to `other`.
    fn same_sector_ground(&self, other: &Grid, s: usize) -> bool {
        let (x0, y0, x1, y1) = self.sector_bounds(s as u32);
        let side = self.side as usize;
        let len = (x1 - x0) as usize;
        for y in y0..y1 {
            let start = y as usize * side + x0 as usize;
            if !self.cost.slice_eq(&other.cost, start, len)
                || !self.clear.slice_eq(&other.clear, start, len)
            {
                return false;
            }
        }
        true
    }

    /// [`Grid::link_portals`], searching only in `dirty` sectors (copying
    /// directly from `grid0` where the sector came out identical to it) and
    /// copying the links of every other sector from `old`.
    fn relink(
        &mut self,
        partner: &[u32],
        old: &OldGraph,
        dirty: &[bool],
        grid0: Option<&Grid>,
        search: &mut Search,
    ) {
        #[cfg(test)]
        {
            search.relink_calls += 1;
        }
        let nodes = self.node_cell.len();
        let place = places(&self.sector_first, &self.sector_nodes, nodes);
        let mut copy_from_0 = vec![false; dirty.len()];
        let mut any_from_0 = false;
        let costs: Vec<Vec<u32>> = dirty
            .iter()
            .enumerate()
            .map(|(s, &d)| {
                if !d {
                    return Vec::new();
                }
                if let Some(g0) = grid0
                    && self.same_sector_ground(g0, s)
                    && self.cells_of(s).eq(g0.cells_of(s))
                {
                    copy_from_0[s] = true;
                    any_from_0 = true;
                    return Vec::new();
                }
                self.sector_costs(search, s)
            })
            .collect();
        let place0 = if any_from_0 {
            let g0 = grid0.expect("grid 0");
            Some(places(
                &g0.sector_first,
                &g0.sector_nodes,
                g0.node_cell.len(),
            ))
        } else {
            None
        };
        let (mut first, mut to, mut cost) = (
            Vec::with_capacity(nodes + 1),
            Vec::with_capacity(old.edge_to.len()),
            Vec::with_capacity(old.edge_to.len()),
        );
        first.push(0);
        // Sectors whose nodes have the numbers they had.
        let kept: Vec<bool> = (0..dirty.len())
            .map(|s| !dirty[s] && self.nodes_in(s) == old.nodes_in(s))
            .collect();
        for (u, &p) in partner.iter().enumerate() {
            let s = self.sector_of(self.node_cell[u]) as usize;
            if copy_from_0[s] {
                self.link_across(u, p, &mut to, &mut cost);
                let g0 = grid0.expect("grid 0");
                let p0 = place0.as_ref().expect("place0");
                let u0 = g0.nodes_in(s)[place[u] as usize];
                let nodes_here = self.nodes_in(s);
                for e in g0.edge_first[u0 as usize] + 1..g0.edge_first[u0 as usize + 1] {
                    let v0 = g0.edge_to[e as usize];
                    to.push(nodes_here[p0[v0 as usize] as usize]);
                    cost.push(g0.edge_cost[e as usize]);
                }
                first.push(to.len() as u32);
                continue;
            }
            if dirty[s] {
                self.link_across(u, p, &mut to, &mut cost);
                self.link_within(u, place[u], &costs[s], &mut to, &mut cost);
                first.push(to.len() as u32);
                continue;
            }
            // The same node, by its place in the sector, in the old graph;
            // its first edge was to its partner.
            let was = old.nodes_in(s)[place[u] as usize] as usize;
            let edges = old.edge_first[was] as usize..old.edge_first[was + 1] as usize;
            let across = self.sector_of(self.node_cell[p as usize]) as usize;
            if kept[s] && kept[across] && old.edge_to[edges.start] == p {
                to.extend_from_slice(&old.edge_to[edges.clone()]);
                cost.extend_from_slice(&old.edge_cost[edges]);
            } else {
                self.link_across(u, p, &mut to, &mut cost);
                let nodes_here = self.nodes_in(s);
                for e in edges.skip(1) {
                    to.push(nodes_here[old.place[old.edge_to[e] as usize] as usize]);
                    cost.push(old.edge_cost[e]);
                }
            }
            first.push(to.len() as u32);
        }
        self.edge_first = first;
        self.edge_to = to;
        self.edge_cost = cost;
    }
}

/// The pieces the open cells of a `w` × `h` box (`open`, row by row) form,
/// joined along rows and columns as areas are: each cell's piece
/// (`u32::MAX` if shut), each piece's range of the list of cells, and that
/// list, piece by piece, each piece from the first cell met in it.
fn pieces_of(open: &[bool], w: usize, h: usize) -> (Vec<u32>, Vec<Range<usize>>, Vec<u32>) {
    let mut piece = vec![u32::MAX; w * h];
    let mut ranges = Vec::new();
    let mut cells: Vec<u32> = Vec::with_capacity(w * h);
    for first in 0..w * h {
        if piece[first] != u32::MAX || !open[first] {
            continue;
        }
        let p = ranges.len() as u32;
        let start = cells.len();
        piece[first] = p;
        cells.push(first as u32);
        let mut head = start;
        while head < cells.len() {
            let l = cells[head] as usize;
            head += 1;
            let (x, y) = (l % w, l / w);
            let next = [
                (x + 1 < w).then(|| l + 1),
                (x > 0).then(|| l - 1),
                (y + 1 < h).then(|| l + w),
                (y > 0).then(|| l - w),
            ];
            for m in next.into_iter().flatten() {
                if open[m] && piece[m] == u32::MAX {
                    piece[m] = p;
                    cells.push(m as u32);
                }
            }
        }
        ranges.push(start..cells.len());
    }
    (piece, ranges, cells)
}

/// Each node's place in its sector's list, from a graph's sector lists.
pub(super) fn places(sector_first: &[u32], sector_nodes: &[u32], nodes: usize) -> Vec<u32> {
    let mut place = vec![0; nodes];
    for w in sector_first.windows(2) {
        for (k, &n) in sector_nodes[w[0] as usize..w[1] as usize]
            .iter()
            .enumerate()
        {
            place[n as usize] = k as u32;
        }
    }
    place
}

/// The portal graph as it stood before a change.
pub(super) struct OldGraph {
    pub(super) node_cell: Vec<u32>,
    pub(super) pair_first: Vec<u32>,
    sector_first: Vec<u32>,
    sector_nodes: Vec<u32>,
    edge_first: Vec<u32>,
    edge_to: Vec<u32>,
    edge_cost: Vec<u32>,
    /// Each node's place in its sector's list.
    place: Vec<u32>,
}

impl OldGraph {
    /// The grid's portal graph, leaving it empty for placing again.
    fn take(grid: &mut Grid) -> OldGraph {
        let sector_first = core::mem::take(&mut grid.sector_first);
        let sector_nodes = core::mem::take(&mut grid.sector_nodes);
        let node_cell = core::mem::take(&mut grid.node_cell);
        OldGraph {
            place: places(&sector_first, &sector_nodes, node_cell.len()),
            node_cell,
            pair_first: core::mem::take(&mut grid.pair_first),
            sector_first,
            sector_nodes,
            edge_first: core::mem::take(&mut grid.edge_first),
            edge_to: core::mem::take(&mut grid.edge_to),
            edge_cost: core::mem::take(&mut grid.edge_cost),
        }
    }

    /// The nodes of sector `s`, in order.
    fn nodes_in(&self, s: usize) -> &[u32] {
        &self.sector_nodes[self.sector_first[s] as usize..self.sector_first[s + 1] as usize]
    }

    fn cells_of(&self, s: usize) -> impl Iterator<Item = u32> + '_ {
        self.nodes_in(s).iter().map(|&n| self.node_cell[n as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::{CELLS_PER_TILE, DIRS};
    use crate::scenario::ribs_map;
    use gc_fixed::Pcg32;

    /// The same cells in the same areas, whatever the areas' numbers.
    fn same_areas(a: &Grid, b: &Grid) {
        let mut to_b = alloc::collections::BTreeMap::new();
        let mut to_a = alloc::collections::BTreeMap::new();
        for (i, (x, y)) in a.area.all().into_iter().zip(b.area.all()).enumerate() {
            assert_eq!(x == 0, y == 0, "open differs at cell {i}");
            if x != 0 {
                assert_eq!(*to_b.entry(x).or_insert(y), y, "areas differ at cell {i}");
                assert_eq!(*to_a.entry(y).or_insert(x), x, "areas differ at cell {i}");
            }
        }
    }

    /// The costs of a grid with no slow going, as the map would give
    /// them (in steps of open ground), to build it afresh from.
    fn unpriced(g: &Grid) -> Vec<u8> {
        assert!(g.going.is_empty());
        let back = |c: u8| {
            (0..=u8::MAX)
                .find(|&m| super::super::price(m, 100) == c)
                .expect("a map cost")
        };
        g.cost.iter().map(|&c| back(c)).collect()
    }

    /// Every part of the grid that routes read.
    fn same(a: &Grid, b: &Grid) {
        assert!(a.cost == b.cost, "costs differ");
        for (i, (x, y)) in a.clear.iter().zip(b.clear.iter()).enumerate() {
            assert_eq!(x, y, "clearance differs at cell {i}");
        }
        same_areas(a, b);
        assert_eq!(a.node_cell, b.node_cell, "portals differ");
        assert_eq!(a.pair_first, b.pair_first, "portals differ");
        assert_eq!(a.sector_first, b.sector_first);
        assert_eq!(a.sector_nodes, b.sector_nodes);
        assert_eq!(a.edge_first, b.edge_first, "links differ");
        assert_eq!(a.edge_to, b.edge_to, "links differ");
        assert_eq!(a.edge_cost, b.edge_cost, "link costs differ");
    }

    #[test]
    fn a_changed_grid_is_the_grid_built_afresh() {
        let tiles: i32 = 96;
        let side = tiles * CELLS_PER_TILE;
        let ground = ribs_map(tiles as u32);
        let mut g = Grid::build(&ground, side);
        let mut search = Search::for_grid(&g);
        let mut build_on = |g: &mut Grid, b, on| {
            g.set_built(b, on, &mut search);
        };
        let mut rng = Pcg32::new(11, 1);
        let mut standing: Vec<[i32; 4]> = Vec::new();
        for step in 0..40 {
            // Mostly put up, sometimes pull one down; some by the map edge,
            // some across sector edges, some walls a tile thick.
            if standing.len() > 3 && rng.below(3) == 0 {
                let k = rng.below(standing.len() as u32) as usize;
                let b = standing.swap_remove(k);
                build_on(&mut g, b, false);
            } else {
                let (w, d) = if step % 5 == 0 {
                    (1, 2 + rng.below(6) as i32)
                } else {
                    (2 + rng.below(4) as i32, 2 + rng.below(4) as i32)
                };
                let x = rng.below((tiles - w) as u32) as i32;
                let y = rng.below((tiles - d) as u32) as i32;
                standing.push([x, y, w, d]);
                build_on(&mut g, [x, y, w, d], true);
            }
            let mut fresh = Grid::build(&unpriced(&g), side);
            fresh.ground.clone_from(&g.ground);
            fresh.built.clone_from(&g.built);
            same(&g, &fresh);
        }
        // Everything pulled down: the map as it began.
        for b in standing.drain(..) {
            build_on(&mut g, b, false);
        }
        same(&g, &Grid::build(&ground, side));
    }

    #[test]
    fn an_open_door_is_ground_as_if_nothing_stood_there() {
        let tiles: i32 = 96;
        let side = tiles * CELLS_PER_TILE;
        let ground = ribs_map(tiles as u32);
        let mut g = Grid::build(&ground, side);
        let mut search = Search::for_grid(&g);
        // A wall right across, a gate in it, and a house the gate's door
        // knows nothing of.
        let (wall, gate, house) = ([0, 40, 50, 1], [50, 40, 3, 1], [70, 60, 3, 3]);
        for b in [wall, gate, house] {
            g.set_built(b, true, &mut search);
        }
        let mut walled = Grid::build(&unpriced(&g), side);
        walled.ground.clone_from(&g.ground);
        walled.built.clone_from(&g.built);
        same(&g, &walled);
        g.change_all(&[gate], Change::Opened(true), None, &mut search);
        let mut free = Grid::build(&ground, side);
        let mut s2 = Search::for_grid(&free);
        for b in [wall, house] {
            free.set_built(b, true, &mut s2);
        }
        same(&g, &free);
        // Shut again, the wall it was; the gate still stands either way.
        g.change_all(&[gate], Change::Opened(false), None, &mut search);
        same(&g, &walled);
        assert!(g.built[g.idx(101, 81) as usize] > 0);
    }

    #[test]
    fn frozen_fords_cost_as_open_ground_till_the_thaw() {
        // A ford across the map (some cells on its tiles left deep): frozen,
        // the grid is the one built with the ford as open ground; thawed,
        // the map as it was.
        let tiles: i32 = 64;
        let side = tiles * CELLS_PER_TILE;
        let mut ground = vec![OPEN; (side * side) as usize];
        for cy in 60..66 {
            for cx in 0..side {
                ground[(cy * side + cx) as usize] = if cx % 9 == 0 { BLOCKED } else { FORD };
            }
        }
        let mut g = Grid::build(&ground, side);
        let mut search = Search::for_grid(&g);
        assert!(!g.reprice(true, &mut search).is_empty());
        let iced: Vec<u8> = ground
            .iter()
            .map(|&c| if c == FORD { OPEN } else { c })
            .collect();
        let mut fresh = Grid::build(&iced, side);
        fresh.ground.clone_from(&g.ground);
        same(&g, &fresh);
        g.reprice(false, &mut search);
        same(&g, &Grid::build(&ground, side));
    }

    #[test]
    fn woods_burnt_out_leave_the_grid_built_afresh() {
        // A wood across sector edges, then a patch of it burnt out: every
        // link a block's cost reads it from comes out as on a grid built
        // with the new going (see `Grid::block_going_at`).
        let tiles: i32 = 96;
        let side = tiles * CELLS_PER_TILE;
        let ground = ribs_map(tiles as u32);
        let going_with = |burnt: &dyn Fn(i32, i32) -> bool| -> Vec<u8> {
            (0..tiles * tiles)
                .map(|t| {
                    let (x, y) = (t % tiles, t / tiles);
                    let wood = (10..70).contains(&x) && (20..60).contains(&y);
                    if wood && !burnt(x, y) { 85 } else { 100 }
                })
                .collect()
        };
        let mut g = Grid::build_standing(
            &ground,
            side,
            core::iter::empty(),
            going_with(&|_, _| false),
        );
        let mut search = Search::for_grid(&g);
        // Burnt just south of a sector edge (cell row 64), so cells of the
        // sectors north of it read the change.
        let fire = |x: i32, y: i32| (20..60).contains(&x) && (32..35).contains(&y);
        let tiles_burnt: Vec<(i32, i32, u8)> = (0..tiles * tiles)
            .map(|t| (t % tiles, t / tiles))
            .filter(|&(x, y)| fire(x, y))
            .map(|(x, y)| (x, y, 100))
            .collect();
        assert!(!g.regoing(&tiles_burnt, None, &mut search).is_empty());
        let fresh = Grid::build_standing(&ground, side, core::iter::empty(), going_with(&fire));
        same(&g, &fresh);
    }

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

    #[test]
    fn a_building_near_a_sector_edge_reprices_the_sector_beyond() {
        // A building a few cells short of a sector edge narrows the room
        // in the next sector too, which its links' costs read, even where
        // that sector's portals stay put.
        let tiles: i32 = 64;
        let side = tiles * CELLS_PER_TILE;
        let ground = vec![1; (side * side) as usize];
        // Sector edges every 16 tiles: from right by x = 16 to 5 tiles short.
        for y in (0..28).step_by(3) {
            for x in 9..14 {
                let mut g = Grid::build(&ground, side);
                let mut search = Search::for_grid(&g);
                g.set_built([x, y, 2, 3], true, &mut search);
                let mut fresh = Grid::build(&unpriced(&g), side);
                fresh.ground.clone_from(&g.ground);
                fresh.built.clone_from(&g.built);
                same(&g, &fresh);
            }
        }
    }

    #[test]
    fn buildings_put_up_and_pulled_down_together_leave_the_grid_built_afresh() {
        // Two bases' worth of buildings far apart, and a few strays: all
        // put up in one go, half pulled down in another, then the rest.
        let tiles: i32 = 192;
        let side = tiles * CELLS_PER_TILE;
        let ground = ribs_map(tiles as u32);
        let mut g = Grid::build(&ground, side);
        let mut search = Search::for_grid(&g);
        let mut rng = Pcg32::new(4, 7);
        let mut all: Vec<[i32; 4]> = Vec::new();
        for (bx, by) in [(20, 20), (150, 140), (90, 30)] {
            for _ in 0..12 {
                let (w, d) = (2 + rng.below(4) as i32, 2 + rng.below(4) as i32);
                all.push([bx + rng.below(30) as i32, by + rng.below(30) as i32, w, d]);
            }
        }
        let check = |g: &Grid| {
            let mut fresh = Grid::build(&unpriced(g), side);
            fresh.ground.clone_from(&g.ground);
            fresh.built.clone_from(&g.built);
            same(g, &fresh);
        };
        let groups = g.set_built_all(&all, true, &mut search);
        assert!(groups.len() >= 3 && groups.len() < all.len(), "{groups:?}");
        check(&g);
        let (half, rest) = all.split_at(all.len() / 2);
        g.set_built_all(half, false, &mut search);
        check(&g);
        g.set_built_all(rest, false, &mut search);
        same(&g, &Grid::build(&ground, side));
    }

    /// The areas numbered by a flood fill from each new open cell met,
    /// row by row: what [`Grid::number_areas`] must give.
    fn flood_areas(g: &Grid) -> Vec<u32> {
        let mut area = vec![0; g.cost.len()];
        let mut queue: Vec<u32> = Vec::with_capacity(g.cost.len());
        let mut next = 0;
        for c in 0..g.cost.len() as u32 {
            if !g.open_cell(c) || area[c as usize] != 0 {
                continue;
            }
            next += 1;
            area[c as usize] = next;
            queue.clear();
            queue.push(c);
            let mut head = 0;
            while head < queue.len() {
                let (x, y) = g.xy(queue[head]);
                head += 1;
                for (k, &(dx, dy)) in DIRS.iter().enumerate() {
                    if !g.open(x + dx, y + dy)
                        || (k >= 4 && !(g.open(x + dx, y) && g.open(x, y + dy)))
                    {
                        continue;
                    }
                    let m = g.idx(x + dx, y + dy);
                    if area[m as usize] == 0 {
                        area[m as usize] = next;
                        queue.push(m);
                    }
                }
            }
        }
        area
    }

    #[test]
    fn areas_are_numbered_as_the_flood_fill_numbers_them() {
        // Speckled ground: many small areas, and labels that meet late
        // (a U whose arms join at the bottom).
        let side = 96;
        let mut rng = Pcg32::new(5, 2);
        for blocked in [20, 40, 55] {
            let cost: Vec<u8> = (0..side * side)
                .map(|_| if rng.below(100) < blocked { BLOCKED } else { 1 })
                .collect();
            let g = Grid::build(&cost, side);
            assert!(g.area.all() == flood_areas(&g), "{blocked}% blocked");
        }
    }

    /// How [`Grid::changed`] brought the areas up to date.
    #[derive(Debug, PartialEq, Eq)]
    enum Numbered {
        Near,
        Far,
        WholeMap,
    }

    /// Put up (or pull down) a building as [`Grid::set_built`] does, but
    /// bring only clearance and areas up to date, as [`Grid::changed`]
    /// does (near it, by the race out of the box, or over the whole map),
    /// and say which it took.
    fn renumbered(g: &mut Grid, tiles: [i32; 4], on: bool) -> Numbered {
        let [x0, y0, x1, y1] = g.cells(tiles).unwrap();
        let near = g.grow([x0, y0, x1, y1], i32::from(CLEARANCE));
        let was_open: Vec<bool> = g.cells_in(near).map(|c| g.open_cell(c)).collect();
        for c in g.cells_in([x0, y0, x1, y1]).collect::<Vec<_>>() {
            let c = c as usize;
            g.built[c] = if on { g.built[c] + 1 } else { g.built[c] - 1 };
            g.cost[c] = if g.built[c] > 0 {
                BLOCKED
            } else {
                g.priced(c, g.ground[c])
            };
        }
        g.measure_clearance_in(0, 0, g.side, g.side);
        let how = if g.renumber_near(near, &was_open) {
            Numbered::Near
        } else if g.renumber_far(near, &was_open) {
            Numbered::Far
        } else {
            g.number_areas();
            Numbered::WholeMap
        };
        let fresh = Grid::build(&unpriced(g), g.side);
        same_areas(g, &fresh);
        how
    }

    #[test]
    fn areas_joined_or_cut_beyond_the_box_are_settled_by_racing_floods() {
        let tiles = 64;
        let open = vec![1u8; (tiles * CELLS_PER_TILE * tiles * CELLS_PER_TILE) as usize];
        let mut g = Grid::build(&open, tiles * CELLS_PER_TILE);
        // A walled town much wider than the box looked in near a change,
        // with a gate in its south wall that opens and shuts: each swing
        // joins the town to the land round it or cuts it off again.
        let ring = [
            [10, 10, 30, 1],
            [10, 40, 30, 1],
            [10, 11, 1, 29],
            [39, 11, 1, 29],
        ];
        for wall in ring {
            renumbered(&mut g, wall, true);
        }
        // A gap in the south wall joins the town to the land round it, and
        // the gate put up in it cuts the town off again (both sides reach
        // out of the box, so only the race tells).
        assert_eq!(renumbered(&mut g, [24, 40, 2, 1], false), Numbered::Far);
        assert_eq!(renumbered(&mut g, [24, 40, 2, 1], true), Numbered::Far);
        for _ in 0..3 {
            assert_eq!(
                renumbered(&mut g, [24, 40, 2, 1], false),
                Numbered::Far,
                "opened"
            );
            assert_eq!(
                renumbered(&mut g, [24, 40, 2, 1], true),
                Numbered::Far,
                "shut"
            );
        }
        // A building beside the shut gate, inside the town: one piece of
        // ground on each side of the wall, nothing joined or cut.
        assert_eq!(renumbered(&mut g, [24, 37, 2, 2], true), Numbered::Near);
        // A wall right across the map below the town cuts it in two, and
        // pulling a piece down joins the halves again.
        for x in (0..tiles - 8).step_by(8) {
            renumbered(&mut g, [x, 50, 8, 1], true);
        }
        assert_eq!(
            renumbered(&mut g, [tiles - 8, 50, 8, 1], true),
            Numbered::Far
        );
        assert_eq!(renumbered(&mut g, [0, 50, 8, 1], false), Numbered::Far);
        // Three areas joined at once: a cross of walls cut a corner into
        // pockets, and the building at their middle comes down.
        let mut g = Grid::build(&open, tiles * CELLS_PER_TILE);
        for wall in [
            [0, 30, 30, 1],
            [32, 30, 32, 1],
            [30, 0, 1, 30],
            [30, 32, 1, 32],
        ] {
            renumbered(&mut g, wall, true);
        }
        renumbered(&mut g, [30, 30, 2, 2], true);
        assert_eq!(renumbered(&mut g, [30, 30, 2, 2], false), Numbered::Far);
    }

    #[test]
    fn areas_are_renumbered_near_a_building_when_they_can_be() {
        let tiles = 64;
        let open = vec![1u8; (tiles * CELLS_PER_TILE * tiles * CELLS_PER_TILE) as usize];
        let mut g = Grid::build(&open, tiles * CELLS_PER_TILE);
        // A building in the open: nothing cut off.
        assert_eq!(renumbered(&mut g, [30, 30, 2, 2], true), Numbered::Near);
        // A ring of walls round a pocket in the middle of the map: the last
        // wall cuts the pocket off, inside the box looked in.
        let ring = [[20, 20, 8, 1], [20, 27, 8, 1], [20, 21, 1, 6]];
        for wall in ring {
            assert_eq!(renumbered(&mut g, wall, true), Numbered::Near);
        }
        assert_eq!(
            renumbered(&mut g, [27, 21, 1, 6], true),
            Numbered::Near,
            "pocket cut off"
        );
        // Pulling a wall down joins two areas: not told near it.
        assert_ne!(renumbered(&mut g, [27, 21, 1, 6], false), Numbered::Near);
        // A wall right across the map: the last piece cuts it in two, and
        // both sides reach out of the box.
        for x in (0..tiles - 8).step_by(8) {
            assert_eq!(renumbered(&mut g, [x, 50, 8, 1], true), Numbered::Near);
        }
        // Beside the wall, an area is two pieces in the box, joined round
        // the wall's end out of it; a building there cuts neither.
        assert_eq!(renumbered(&mut g, [8, 47, 2, 2], true), Numbered::Near);
        assert_eq!(renumbered(&mut g, [8, 47, 2, 2], false), Numbered::Near);
        assert_ne!(
            renumbered(&mut g, [tiles - 8, 50, 8, 1], true),
            Numbered::Near,
            "map cut in two"
        );
        assert_ne!(
            renumbered(&mut g, [0, 50, 8, 1], false),
            Numbered::Near,
            "halves joined"
        );
    }

    #[test]
    fn areas_numbers_too_high_to_fit_are_given_out_afresh() {
        let tiles = 64;
        let open = vec![1u8; (tiles * CELLS_PER_TILE * tiles * CELLS_PER_TILE) as usize];
        let mut g = Grid::build(&open, tiles * CELLS_PER_TILE);
        // As if a long match had given out every number 16 bits hold: a
        // pocket walled off needs a new one, so the map is numbered again,
        // from 1, and the cells stay narrow.
        g.areas = u32::from(u16::MAX);
        let ring = [[20, 20, 8, 1], [20, 27, 8, 1], [20, 21, 1, 6]];
        for wall in ring {
            assert_eq!(renumbered(&mut g, wall, true), Numbered::Near);
        }
        assert_ne!(renumbered(&mut g, [27, 21, 1, 6], true), Numbered::Near);
        assert_eq!(g.areas, 2);
        assert!(matches!(g.area, Areas::Narrow(_)));
    }

    #[test]
    fn ground_in_more_pieces_than_16_bits_count_is_numbered_in_32() {
        // Open cells a cell apart, each its own area: 260 x 260 of them.
        let side = 520;
        let cost: Vec<u8> = (0..side * side)
            .map(|i| {
                if (i % side) % 2 == 0 && (i / side) % 2 == 0 {
                    1
                } else {
                    BLOCKED
                }
            })
            .collect();
        let g = Grid::build(&cost, side);
        assert!(matches!(g.area, Areas::Wide(_)));
        assert_eq!(g.areas, 260 * 260);
        assert!(g.area.all() == flood_areas(&g), "areas differ");
        // Numbered again with few enough areas, the cells narrow back.
        let mut fewer = g.clone();
        fewer.clear.fill(0);
        fewer.clear[0] = CLEARANCE;
        fewer.number_areas();
        assert!(matches!(fewer.area, Areas::Narrow(_)));
        assert_eq!(fewer.area.get(0), 1);
    }

    #[test]
    fn areas_stay_right_as_walls_come_and_go() {
        // Walls a tile thick put up and pulled down at random in one corner
        // of the ridged map, cutting pockets off and joining them again,
        // the areas checked against a fresh build after each.
        let tiles = 64;
        let mut g = Grid::build(&ribs_map(tiles as u32), tiles * CELLS_PER_TILE);
        let mut rng = Pcg32::new(9, 1);
        let mut up: Vec<[i32; 4]> = Vec::new();
        let mut count = [0; 3];
        for _ in 0..400 {
            let how = if !up.is_empty() && rng.below(3) == 0 {
                let k = rng.below(up.len() as u32) as usize;
                renumbered(&mut g, up.swap_remove(k), false)
            } else {
                let long = 2 + rng.below(8) as i32;
                let [w, d] = if rng.below(2) == 0 {
                    [long, 1]
                } else {
                    [1, long]
                };
                let b = [rng.below(24) as i32, rng.below(24) as i32, w, d];
                up.push(b);
                renumbered(&mut g, b, true)
            };
            count[how as usize] += 1;
        }
        // Joins and cuts the box can't tell are raced, never numbered
        // across the map.
        assert!(count[0] > 0 && count[1] > 0 && count[2] == 0, "{count:?}");
    }

    #[test]
    fn reprice_only_scans_ford_cells_and_skips_portal_rebuild() {
        let tiles: i32 = 64;
        let side = tiles * CELLS_PER_TILE;
        let mut ground = vec![OPEN; (side * side) as usize];
        let mut ford_cells = 0usize;
        for cy in 60..64 {
            for cx in 20..30 {
                ground[(cy * side + cx) as usize] = FORD;
                ford_cells += 1;
            }
        }
        let mut g = Grid::build(&ground, side);
        let mut search = Search::for_grid(&g);
        search.reprice_cells_checked = 0;
        search.place_portals_calls = 0;
        search.relink_calls = 0;
        assert!(!g.reprice(true, &mut search).is_empty());
        assert_eq!(search.reprice_cells_checked, ford_cells);
        assert!(search.reprice_cells_checked * 100 < g.cost.len());
        assert_eq!(search.place_portals_calls, 0);
        assert_eq!(search.relink_calls, 1);
        let iced: Vec<u8> = ground
            .iter()
            .map(|&c| if c == FORD { OPEN } else { c })
            .collect();
        let mut fresh = Grid::build(&iced, side);
        fresh.ground.clone_from(&g.ground);
        same(&g, &fresh);
    }

    #[test]
    fn batched_living_world_transitions_across_gated_grids_match_fresh_build() {
        let tiles: i32 = 96;
        let side = tiles * CELLS_PER_TILE;
        let mut ground = vec![OPEN; (side * side) as usize];
        // A river across y = 48..50 tiles (cells 96..100) with fords and
        // deep water (some of which becomes exposed shallows).
        for cy in 96..100 {
            for cx in 0..side {
                let tx = cx / CELLS_PER_TILE;
                ground[(cy * side + cx) as usize] =
                    if (15..20).contains(&tx) || (45..50).contains(&tx) || (75..80).contains(&tx) {
                        FORD
                    } else {
                        BLOCKED
                    };
            }
        }
        let regs = Regiments::with_capacity(0);
        let mut nav = Nav::standing(&ground, tiles as u32, 0, core::iter::empty(), Vec::new());
        nav.parties = 0b111;
        // Three walled towns with gates so each side walks its own grid.
        let towns = [
            (
                0u8,
                [10, 10, 12, 1],
                [10, 22, 12, 1],
                [10, 11, 1, 11],
                [21, 11, 1, 11],
                [15, 22, 2, 1],
            ),
            (
                1u8,
                [40, 10, 12, 1],
                [40, 22, 12, 1],
                [40, 11, 1, 11],
                [51, 11, 1, 11],
                [45, 22, 2, 1],
            ),
            (
                2u8,
                [70, 10, 12, 1],
                [70, 22, 12, 1],
                [70, 11, 1, 11],
                [81, 11, 1, 11],
                [75, 22, 2, 1],
            ),
        ];
        for (owner, n, s, w, e, gate) in towns {
            nav.set_built_all(&[n, s, w, e], true, &regs);
            nav.set_door(
                gate,
                owner,
                Door::default(),
                Door {
                    own: true,
                    others: false,
                },
                &regs,
            );
        }
        assert_eq!(nav.grids.len(), 3);
        let check_all = |nav: &Nav| {
            for g in &nav.grids {
                let mut fresh = Grid::build(&unpriced(g), side);
                fresh.ground.clone_from(&g.ground);
                fresh.built.clone_from(&g.built);
                same(g, &fresh);
            }
        };
        let ford1 = [[15, 48, 5, 2]];
        let ford2 = [[45, 48, 5, 2]];
        let ford3 = [[75, 48, 5, 2]];
        let shallows = [[30, 48, 4, 2], [60, 48, 4, 2]];
        let plain = [[15, 46, 5, 2]];

        // Batch 1: flood ford1 + ford2, expose shallows, and freeze fords in one pass.
        nav.apply_living_batch(
            &LivingBatch {
                exposed: Some((&shallows, true)),
                frozen: Some(true),
                flooded_on: [&ford1, &ford2],
                flooded_off: [&[], &[]],
            },
            &regs,
        );
        check_all(&nav);

        // Batch 2: mixed open + shut (recede ford1, flood ford3 + floodplain) and thaw.
        nav.apply_living_batch(
            &LivingBatch {
                exposed: None,
                frozen: Some(false),
                flooded_on: [&ford3, &plain],
                flooded_off: [&ford1, &[]],
            },
            &regs,
        );
        check_all(&nav);

        // Batch 3: recede remaining floods, hide shallows, and freeze again.
        nav.apply_living_batch(
            &LivingBatch {
                exposed: Some((&shallows, false)),
                frozen: Some(true),
                flooded_on: [&[], &[]],
                flooded_off: [&ford2, &ford3],
            },
            &regs,
        );
        check_all(&nav);
        nav.apply_living_batch(
            &LivingBatch {
                exposed: None,
                frozen: Some(false),
                flooded_on: [&[], &[]],
                flooded_off: [&plain, &[]],
            },
            &regs,
        );
        check_all(&nav);
    }

    #[test]
    fn multi_group_river_flood_invokes_place_portals_and_relink_once_per_grid() {
        let tiles: i32 = 192;
        let side = tiles * CELLS_PER_TILE;
        let mut ground = vec![OPEN; (side * side) as usize];
        // Three distant ford crossings well over GROUP (128 cells = 64 tiles) apart.
        let ford_runs = [[10, 90, 6, 2], [90, 90, 6, 2], [170, 90, 6, 2]];
        for [tx, ty, tw, td] in ford_runs {
            for cy in ty * CELLS_PER_TILE..(ty + td) * CELLS_PER_TILE {
                for cx in tx * CELLS_PER_TILE..(tx + tw) * CELLS_PER_TILE {
                    ground[(cy * side + cx) as usize] = FORD;
                }
            }
        }
        let regs = Regiments::with_capacity(0);
        let mut nav = Nav::standing(&ground, tiles as u32, 0, core::iter::empty(), Vec::new());
        nav.parties = 0b11;
        // Give side 0 a gate so there are 2 separate grids.
        nav.set_built_all(&[[20, 20, 4, 1]], true, &regs);
        nav.set_door(
            [20, 20, 2, 1],
            0,
            Door::default(),
            Door {
                own: true,
                others: false,
            },
            &regs,
        );
        assert_eq!(nav.grids.len(), 2);

        // Shut all 3 distant ford groups in one batch: place_portals and relink
        // must each run only once per grid (2 total), not once per group (6).
        nav.search.place_portals_calls = 0;
        nav.search.relink_calls = 0;
        nav.search.number_areas_calls = 0;
        nav.apply_living_batch(
            &LivingBatch {
                exposed: None,
                frozen: None,
                flooded_on: [&ford_runs, &[]],
                flooded_off: [&[], &[]],
            },
            &regs,
        );
        assert_eq!(nav.search.place_portals_calls, 2);
        assert_eq!(nav.search.relink_calls, 2);
        assert_eq!(nav.search.number_areas_calls, 0);
        for g in &nav.grids {
            let mut fresh = Grid::build(&unpriced(g), side);
            fresh.ground.clone_from(&g.ground);
            fresh.built.clone_from(&g.built);
            same(g, &fresh);
        }

        // Mixed open + shut in one batch (open group 0, shut a new patch near
        // group 2): incremental renumbering must avoid full-map number_areas.
        nav.search.place_portals_calls = 0;
        nav.search.relink_calls = 0;
        nav.search.number_areas_calls = 0;
        let extra_shut = [[170, 94, 6, 2]];
        nav.apply_living_batch(
            &LivingBatch {
                exposed: None,
                frozen: None,
                flooded_on: [&extra_shut, &[]],
                flooded_off: [&ford_runs[..1], &[]],
            },
            &regs,
        );
        assert_eq!(nav.search.place_portals_calls, 2);
        assert_eq!(nav.search.relink_calls, 2);
        assert_eq!(nav.search.number_areas_calls, 0);
        for g in &nav.grids {
            let mut fresh = Grid::build(&unpriced(g), side);
            fresh.ground.clone_from(&g.ground);
            fresh.built.clone_from(&g.built);
            same(g, &fresh);
        }
    }
}
