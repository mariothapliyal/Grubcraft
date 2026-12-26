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
//!   sectors where a cell's cost, or its clearance as far as a link looks
//!   at it ([`GRAPH_BERTH`]), came out different, or whose portals moved:
//!   every other edge's portals and sector's links are copied across. That
//!   is done once a change, however many boxes of cells are in it. A sector
//!   linked on one side's grid in a change is not searched again on
//!   another's whose sector came out the same (see `Search::shared`).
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

mod areas;
mod links;

use alloc::vec;
use alloc::vec::Vec;

use alloc::sync::Arc;
use gc_fixed::{Fx, FxVec2};

use super::cells::Cells;
use super::{
    BLOCKED, CELLS_PER_TILE, CLEAR_CAP, DECK, FORD, GRAPH_BERTH, Grid, Load, Nav, OPEN, Route,
    SECTOR, Search, Shared,
};
use crate::passages::{self, Side};
use crate::regiments::Regiments;
use crate::{MAX_PARTIES, PlayerId};

pub(super) use areas::Areas;
pub(super) use links::{Moving, OldGraph, partner, places};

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

/// Numbers a grid keeps free above those it gives out from, when the
/// grids give them out from the same one (see [`Nav::on_every_grid`]).
const ROOM: u32 = 4096;

/// A change to a rectangle of cells.
#[derive(Clone, Copy, PartialEq)]
enum Change {
    /// A building put up (`true`) or pulled down.
    Built(bool),
    /// A door opened (`true`) or shut, on a building already standing.
    Opened(bool),
    /// Ground shut by a flood (`true`), or open again.
    Flooded(bool),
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

    /// Shut (`on`) the ground on each of `all`'s tiles to everyone, as a
    /// flood shuts the fords (see [`crate::flood`]), or open it again, on
    /// every side's grid. A tile stays shut while anything stands on it.
    pub(crate) fn set_flooded_all(&mut self, all: &[[i32; 4]], on: bool, regs: &Regiments) {
        self.on_every_grid(|nav, v, from| nav.change(v, all, Change::Flooded(on), from, regs));
    }

    /// Make the deep water on each of `all`'s tiles wadeable (`on`), as low
    /// water does (see [`crate::flood`]), or deep again, on every side's
    /// grid. Cells the map gave as walkable are left as they are.
    pub(crate) fn set_exposed_all(&mut self, all: &[[i32; 4]], on: bool, regs: &Regiments) {
        self.on_every_grid(|nav, v, from| nav.change(v, all, Change::Exposed(on), from, regs));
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

    /// Freeze the fords (`on`), so routes cost them as open ground, or
    /// thaw them, on every side's grid (see
    /// [`crate::terrain::Terrain::frozen`]). Only costs change, so the
    /// portals stay put and only routes passing through a sector with a
    /// ford are found again.
    pub(crate) fn set_frozen(&mut self, on: bool, regs: &Regiments) {
        self.on_every_grid(|nav, v, _| {
            if nav.grids[v].frozen == on {
                return;
            }
            let work = nav.search.work;
            let changed = Arc::make_mut(&mut nav.grids[v]).reprice(on, &mut nav.search);
            nav.search.work = work;
            nav.reroute_near(v, &changed, 0, false, regs, |_| true);
        });
    }

    /// The going on each of `tiles` (`(x, y, percent)`, those on the map)
    /// is now as given (see [`super::going_of`]): woods cleared or burnt
    /// out. Only costs change, so the portals stay put and only routes
    /// passing near the changed tiles are found again.
    pub(crate) fn set_going(&mut self, tiles: &[(i32, i32, u8)], regs: &Regiments) {
        self.on_every_grid(|nav, v, _| {
            let work = nav.search.work;
            let changed = Arc::make_mut(&mut nav.grids[v]).regoing(tiles, &mut nav.search);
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
        if self.grids.len() > 1 {
            self.search.shared = Some(Shared::default());
        }
        for v in 0..self.grids.len() {
            each(self, v, from);
        }
        self.search.shared = None;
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
        let grid = Arc::make_mut(&mut self.grids[v]);
        // Not so near the most its cells hold that it would have to number
        // the whole map for want of new numbers (and so again each time).
        if grid.area.holds(from.saturating_add(ROOM)) {
            grid.areas = grid.areas.max(from);
        }
        let changed = grid.change_all(all, change, &mut self.search);
        self.search.work = work;
        let freed = match change {
            Change::Built(on) | Change::Flooded(on) | Change::Barred(on) => !on,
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
        let tile = |c: i32| Fx::from_ratio(c, CELLS_PER_TILE);
        let near: Vec<(FxVec2, FxVec2)> = changed
            .iter()
            .map(|&[x0, y0, x1, y1]| {
                (
                    FxVec2::new(tile(x0 - reach), tile(y0 - reach)),
                    FxVec2::new(tile(x1 + reach), tile(y1 + reach)),
                )
            })
            .collect();
        if near.is_empty() {
            return;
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
/// what is done to each (sharing, settling) can't leave one out; or of what
/// stands on a cell (`standing`), which its cost is made from, with the
/// going (kept by the tile).
macro_rules! layers {
    ($m:ident) => {
        layers!(@ $m going cost clear area)
    };
    (standing $m:ident) => {
        layers!(@ $m)
    };
    (@ $m:ident $($more:ident)*) => {
        $m!(ground built opened flooded exposed barred bridged $($more)*)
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
        self.change_all(all, Change::Built(on), search)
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

    /// Make `change` on each of `all`'s tiles (those on the map), as
    /// [`Grid::set_built_all`] does. A group where no cell's cost came out
    /// different (one shut two ways) needs nothing more, and isn't among the
    /// boxes returned.
    fn change_all(
        &mut self,
        all: &[[i32; 4]],
        change: Change,
        search: &mut Search,
    ) -> Vec<[i32; 4]> {
        let mut groups = self.groups(all);
        if matches!(change, Change::Opened(_)) && self.opened.is_empty() {
            // Made on the first door, so maps without gates don't carry it.
            self.opened = Cells::new(self.built.len(), 0);
        }
        if matches!(change, Change::Flooded(_)) && self.flooded.is_empty() {
            self.flooded = Cells::new(self.built.len(), false);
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
        // Made on another grid whose ground hereabouts is this one's?
        let first = (search.shared.as_ref()).and_then(|s| s.first.as_ref());
        if let Some(first) = first
            && self.follows(first, change, &groups)
        {
            let (changed, dirty) = (first.changed.clone(), first.dirty.clone());
            self.follow(first, &groups);
            self.link_changed(dirty, &changed, search);
            return changed;
        }
        let was = (search.shared.as_ref())
            .filter(|s| s.first.is_none())
            .map(|_| self.cells_alone());
        let mut near = true;
        let mut dirty = self.none_dirty();
        groups.retain(|(g, feet)| {
            let mut moved = false;
            for &[cx0, cy0, cx1, cy1] in feet {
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
                            Change::Flooded(on) => self.flooded.set(i, on),
                            Change::Exposed(on) => self.exposed.set(i, on),
                            Change::Barred(on) => bump(&mut self.barred, on),
                            Change::Bridged(on) => bump(&mut self.bridged, on),
                        }
                        moved |= self.price_again(i, &mut dirty);
                    }
                }
            }
            if moved {
                near &= self.ground_changed(*g, &mut dirty);
            }
            moved
        });
        let changed: Vec<[i32; 4]> = groups.into_iter().map(|(g, _)| g).collect();
        if let (Some(was), Some(shared), true) = (was, &mut search.shared, near) {
            shared.first = Some(First {
                change,
                was,
                now: self.cells_alone(),
                changed: changed.clone(),
                dirty: dirty.clone(),
            });
        }
        self.link_changed(dirty, &changed, search);
        changed
    }

    /// Price cell `i` as things stand, marking its sector in `dirty` if its
    /// cost moved. Returns whether it did.
    fn price_again(&mut self, i: usize, dirty: &mut [bool]) -> bool {
        let cost = self.cell_cost(i);
        let moved = cost != self.cost[i];
        if moved {
            self.cost.set(i, cost);
            dirty[self.sector_of(i as u32) as usize] = true;
        }
        moved
    }

    /// No sector marked to be linked again.
    fn none_dirty(&self) -> Vec<bool> {
        vec![false; (self.sectors * self.sectors) as usize]
    }

    /// The grid's cells, without its portals and links.
    fn cells_alone(&self) -> Grid {
        Grid {
            side: self.side,
            cost: self.cost.clone(),
            ground: self.ground.clone(),
            going: self.going.clone(),
            built: self.built.clone(),
            opened: self.opened.clone(),
            flooded: self.flooded.clone(),
            exposed: self.exposed.clone(),
            barred: self.barred.clone(),
            bridged: self.bridged.clone(),
            frozen: self.frozen,
            clear: self.clear.clone(),
            area: self.area.clone(),
            areas: self.areas,
            sectors: self.sectors,
            node_cell: Vec::new(),
            pair_first: Vec::new(),
            sector_first: Vec::new(),
            sector_nodes: Vec::new(),
            edge_first: Vec::new(),
            edge_to: Vec::new(),
            edge_cost: Vec::new(),
            node_room: 0,
        }
    }

    /// Whether making `change` on `groups`, as was done to `first`, would do
    /// to this grid's cells just what it did to `first`'s: everything the cells it touches are
    /// costed from is the same there, and round each group so are the costs,
    /// the clearances and the areas ([`Grid::ground_changed`] reads and
    /// writes no more than that when it can number the areas near the
    /// change, as it could on `first`; the clearances just outside add
    /// nothing, for those along the inside say how near blocked ground lies
    /// beyond), and new areas are numbered from the same one.
    fn follows(&self, first: &First, change: Change, groups: &[([i32; 4], Vec<[i32; 4]>)]) -> bool {
        let was = &first.was;
        let rows = |b| rows_of(b, self.side);
        let standing = |(i, n)| {
            macro_rules! all {
                ($($l:ident)*) => { $(self.$l.same(&was.$l, i, n))&&* };
            }
            layers!(standing all)
        };
        change == first.change
            && self.frozen == was.frozen
            && self.areas == was.areas
            && self.going.len() == was.going.len()
            && self.going.same(&was.going, 0, self.going.len())
            && groups.iter().all(|&(g, _)| {
                rows(g).all(standing)
                    && rows(self.round(g)).all(|(i, n)| {
                        self.cost.same(&was.cost, i, n)
                            && self.clear.same(&was.clear, i, n)
                            && self.area.same(&was.area, i, n)
                    })
            })
    }

    /// Make on this grid's cells the change `first` had made on it, which
    /// this one [`Grid::follows`].
    fn follow(&mut self, first: &First, groups: &[([i32; 4], Vec<[i32; 4]>)]) {
        let First { was, now, .. } = first;
        // Whole runs shared where this grid shared them with `first`'s, and
        // the cells of the rest, no further out than [`Grid::follows`]
        // looked: `n` cells a row from `i`.
        let side = self.side;
        let rows = |boxes: &mut dyn Iterator<Item = [i32; 4]>| -> Vec<(usize, usize)> {
            boxes.flat_map(|b| rows_of(b, side)).collect()
        };
        let here = rows(&mut groups.iter().map(|&(g, _)| g));
        let round = rows(&mut groups.iter().map(|&(g, _)| self.round(g)));
        macro_rules! each {
            ($rows:ident: $($l:ident)*) => {{ $(
                self.$l.follow(&was.$l, &now.$l);
                for &(i, n) in &$rows {
                    self.$l.take(&now.$l, i, n);
                }
            )* }};
        }
        each!(round: cost clear area);
        match first.change {
            Change::Built(_) => each!(here: built),
            Change::Opened(_) => each!(here: opened),
            Change::Flooded(_) => each!(here: flooded),
            Change::Exposed(_) => each!(here: exposed),
            Change::Barred(_) => each!(here: barred),
            Change::Bridged(_) => each!(here: bridged),
        }
        self.areas = now.areas;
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
    fn regoing(&mut self, tiles: &[(i32, i32, u8)], search: &mut Search) -> Vec<[i32; 4]> {
        let side = self.side / CELLS_PER_TILE;
        let on_map = |&&(x, y, _): &&(i32, i32, u8)| self.cells([x, y, 1, 1]).is_some();
        if self.going.is_empty() {
            if tiles.iter().filter(on_map).all(|&(_, _, g)| g == 100) {
                return Vec::new();
            }
            self.going = Cells::new((side * side) as usize, 100);
        }
        let mut dirty = self.none_dirty();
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
                self.price_again(c as usize, &mut dirty);
            }
        }
        if !dirty.contains(&true) {
            return Vec::new();
        }
        // (Costs alone move no portal.)
        self.link_changed(dirty, &[], search);
        boxes
    }

    /// Freeze the fords and bared river beds (`on`) or thaw them and bring the links up to
    /// date, searching in `search`'s room. Only costs change (never
    /// whether a cell is blocked), so clearance, areas and portals stay as
    /// they are and only the sectors holding a ford are linked again.
    /// Returns each of those sectors' box of cells.
    fn reprice(&mut self, on: bool, search: &mut Search) -> Vec<[i32; 4]> {
        self.frozen = on;
        let mut dirty = self.none_dirty();
        for i in 0..self.cost.len() {
            if self.ground[i] == FORD || self.is_exposed(i) {
                self.price_again(i, &mut dirty);
            }
        }
        let boxes = (0..dirty.len() as u32)
            .filter(|&s| dirty[s as usize])
            .map(|s| self.sector_bounds(s).into())
            .collect();
        self.link_changed(dirty, &[], search);
        boxes
    }

    /// Bring clearance and areas up to date after the cells of the box
    /// `change` changed cost, and mark in `dirty` the sectors to be linked
    /// again: [`Grid::link_changed`] does that once for
    /// all the boxes of one change, because the links are only what the
    /// ground and areas they are made from say, whatever came before, and
    /// making the graph again walks the whole of it. (A flood along a river
    /// is dozens of boxes.)
    /// Returns whether that took no more than looking at the clearances
    /// round the box ([`Grid::round`]) and the areas there.
    fn ground_changed(&mut self, change: [i32; 4], dirty: &mut [bool]) -> bool {
        // Past CLEAR_CAP of the change no clearance can have moved.
        let Window {
            bounds,
            w,
            cells: was,
        } = self.clear_round(change);
        self.measure_clearance_in(bounds);
        let now = self.clear_round(change);
        let [x0, y0, x1, _] = bounds;
        // Links cost what their cells' weights say, and those read the
        // cells' own costs (whose sectors are marked already) and their
        // clearance up to GRAPH_BERTH (see `Grid::weight`): the sectors
        // where that moved are linked again.
        for ((y, was), now) in (y0..)
            .zip(was.chunks_exact(w))
            .zip(now.cells.chunks_exact(w))
        {
            if was == now {
                continue;
            }
            let mut x = x0;
            while x < x1 {
                let to = ((x / SECTOR + 1) * SECTOR).min(x1);
                let here = (x - x0) as usize..(to - x0) as usize;
                let room = |c: &u8| (*c).min(GRAPH_BERTH);
                if !was[here.clone()]
                    .iter()
                    .map(room)
                    .eq(now[here].iter().map(room))
                {
                    dirty[self.sector_of(self.idx(x, y)) as usize] = true;
                }
                x = to;
            }
        }
        let near = self.renumber_near(&now, &was);
        if !near && !self.renumber_far(&now, &was) {
            self.number_areas();
        }
        near
    }

    /// The box of every cell whose clearance may change with the cells of
    /// the box `change`.
    fn round(&self, change: [i32; 4]) -> [i32; 4] {
        self.grow(change, i32::from(CLEAR_CAP) + 1)
    }

    /// The clearances round `change` ([`Grid::round`]) as they stand.
    fn clear_round(&self, change: [i32; 4]) -> Window {
        let bounds = self.round(change);
        let [x0, y0, x1, y1] = bounds;
        let w = (x1 - x0) as usize;
        let mut cells = vec![0; w * (y1 - y0) as usize];
        for (y, row) in (y0..).zip(cells.chunks_exact_mut(w)) {
            self.clear.read(self.idx(x0, y) as usize, row);
        }
        Window { bounds, w, cells }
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

    /// Chessboard distance from each cell of the box `x0..x1` × `y0..y1`
    /// to the nearest blocked cell (the ground beyond the map edge counts
    /// as blocked), up to [`CLEAR_CAP`], in two sweeps, reading the cells
    /// just outside the box as they stand. Over the whole map this is the
    /// grid's clearance; over a box it is exact as long as every cell
    /// outside it is more than [`CLEAR_CAP`] from the cells that changed.
    pub(super) fn measure_clearance_in(&mut self, [x0, y0, x1, y1]: [i32; 4]) {
        // Measured in a list of the box's cells, with a frame round it that
        // is never nearer than a cell is, then written back where they
        // changed, so cells shared with other grids that come out the same
        // stay shared.
        let side = self.side;
        let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let framed = w + 2;
        let mut local = vec![CLEAR_CAP; framed * (h + 2)];
        let mut costs = vec![0; w];
        for (ly, y) in (y0..y1).enumerate() {
            self.cost.read(self.idx(x0, y) as usize, &mut costs);
            let row = &mut local[(ly + 1) * framed + 1..][..w];
            for (c, &cost) in row.iter_mut().zip(&costs) {
                *c = if cost == BLOCKED { 0 } else { CLEAR_CAP };
            }
        }
        // What the cells just outside the box say of those along its sides.
        let mut beside = |x: i32, y: i32| {
            let d = if self.inside(x, y) {
                self.clear[(y * side + x) as usize] + 1
            } else {
                1
            };
            for ny in (y - 1).max(y0)..(y + 2).min(y1) {
                for nx in (x - 1).max(x0)..(x + 2).min(x1) {
                    let c = &mut local[(ny - y0 + 1) as usize * framed + (nx - x0 + 1) as usize];
                    *c = (*c).min(d);
                }
            }
        };
        for x in x0 - 1..=x1 {
            beside(x, y0 - 1);
            beside(x, y1);
        }
        for y in y0..y1 {
            beside(x0 - 1, y);
            beside(x1, y);
        }
        // Each cell one more than the nearest of the three in the row
        // before it and the one behind it, down the box and then back up. (No
        // sum passes CLEAR_CAP + 1, and a cell only ever comes down.)
        let nearer = |cells: &mut [u8], before: &[u8]| {
            for (c, near) in cells[1..=w].iter_mut().zip(before.windows(3)) {
                *c = (*c).min(near[0].min(near[1]).min(near[2]) + 1);
            }
        };
        for ly in 1..=h {
            let (before, row) = local.split_at_mut(ly * framed);
            let row = &mut row[..framed];
            nearer(row, &before[(ly - 1) * framed..]);
            let mut behind = CLEAR_CAP;
            for c in &mut row[1..=w] {
                behind = (*c).min(behind + 1);
                *c = behind;
            }
        }
        for ly in (1..=h).rev() {
            let (row, after) = local.split_at_mut((ly + 1) * framed);
            let row = &mut row[ly * framed..];
            nearer(row, &after[..framed]);
            let mut behind = CLEAR_CAP;
            for c in row[1..=w].iter_mut().rev() {
                behind = (*c).min(behind + 1);
                *c = behind;
            }
        }
        for (ly, y) in (y0..y1).enumerate() {
            let row = &local[(ly + 1) * framed + 1..][..w];
            self.clear.write(self.idx(x0, y) as usize, row);
        }
    }

    /// The cells of the box `[x0, y0, x1, y1]` (end exclusive), row by row.
    fn cells_in(&self, [x0, y0, x1, y1]: [i32; 4]) -> impl Iterator<Item = u32> + '_ {
        (y0..y1).flat_map(move |y| (x0..x1).map(move |x| self.idx(x, y)))
    }
}

/// A change as it was made on the first of several grids (see
/// [`Grid::follow`]).
#[derive(Clone)]
pub(super) struct First {
    change: Change,
    /// The grid's cells before it and after, and what came of it.
    was: Grid,
    now: Grid,
    changed: Vec<[i32; 4]>,
    dirty: Vec<bool>,
}

/// The rows of a box of cells on a grid `side` across: each one's first
/// cell, and how many.
fn rows_of([x0, y0, x1, y1]: [i32; 4], side: i32) -> impl Iterator<Item = (usize, usize)> {
    (y0..y1).map(move |y| ((y * side + x0) as usize, (x1 - x0) as usize))
}

/// The clearances of a box of cells, row by row.
struct Window {
    /// The box: `[x0, y0, x1, y1]`, end exclusive.
    bounds: [i32; 4],
    /// Cells across it.
    w: usize,
    cells: Vec<u8>,
}

#[cfg(test)]
mod tests;
