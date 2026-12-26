//! Which cells of a sector hang together, and numbering them afresh where
//! the ground changed.

use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use crate::nav::cells::Cells;
use crate::nav::reblock::places;
use crate::nav::{CLEARANCE, Grid, SECTOR, Search};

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
pub(in crate::nav) enum Areas {
    Narrow(Cells<u16>),
    Wide(Cells<u32>),
}

impl Areas {
    /// `cells` cells, none in an area yet.
    pub(in crate::nav) fn new(cells: usize) -> Areas {
        Areas::Narrow(Cells::new(cells, 0))
    }

    #[inline]
    pub(in crate::nav) fn get(&self, c: usize) -> u32 {
        match self {
            Areas::Narrow(a) => u32::from(a[c]),
            Areas::Wide(a) => a[c],
        }
    }

    /// Put cell `c` in area `n`, widening the cells if `n` doesn't fit.
    #[inline]
    pub(in crate::nav) fn set(&mut self, c: usize, n: u32) {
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
    pub(in crate::nav) fn holds(&self, n: u32) -> bool {
        matches!(self, Areas::Wide(_)) || n <= u32::from(u16::MAX)
    }

    /// Share with `other` the runs of cells that came out alike (see
    /// [`Cells::share_from`]).
    pub(in crate::nav) fn share_from(&mut self, other: &Areas) {
        match (self, other) {
            (Areas::Narrow(a), Areas::Narrow(b)) => a.share_from(b),
            (Areas::Wide(a), Areas::Wide(b)) => a.share_from(b),
            _ => {}
        }
    }

    /// Whether [`Areas::share_from`] would share a run it doesn't yet.
    pub(in crate::nav) fn shares_more_with(&self, other: &Areas) -> bool {
        match (self, other) {
            (Areas::Narrow(a), Areas::Narrow(b)) => a.shares_more_with(b),
            (Areas::Wide(a), Areas::Wide(b)) => a.shares_more_with(b),
            _ => false,
        }
    }

    pub(in crate::nav) fn settle(&mut self) {
        match self {
            Areas::Narrow(a) => a.settle(),
            Areas::Wide(a) => a.settle(),
        }
    }

    pub(in crate::nav) fn written(&self) -> bool {
        match self {
            Areas::Narrow(a) => a.written(),
            Areas::Wide(a) => a.written(),
        }
    }

    /// Every cell's area, in order.
    #[cfg(test)]
    pub(in crate::nav) fn all(&self) -> Vec<u32> {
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

/// The set `k` is in, as its first member (halving the way up as it goes):
/// each member of `set` holds one nearer the set's first, itself for that.
fn root(set: &mut [usize], mut k: usize) -> usize {
    while set[k] != k {
        set[k] = set[set[k]];
        k = set[k];
    }
    k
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

/// The portal graph as it stood before a change.
pub(in crate::nav) struct OldGraph {
    pub(in crate::nav) node_cell: Vec<u32>,
    pub(in crate::nav) pair_first: Vec<u32>,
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
    pub(super) fn take(grid: &mut Grid) -> OldGraph {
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

    pub(super) fn cells_of(&self, s: usize) -> impl Iterator<Item = u32> + '_ {
        self.nodes_in(s).iter().map(|&n| self.node_cell[n as usize])
    }
}

impl Grid {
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
    pub(in crate::nav) fn renumber_near(&mut self, near: [i32; 4], was_open: &[bool]) -> bool {
        let b @ [bx0, by0, bx1, by1] = self.grow(near, SECTOR);
        let (w, h) = ((bx1 - bx0) as usize, (by1 - by0) as usize);
        let side = self.side;
        // The map's index of the box's `l`th cell.
        let cell = |l: u32| {
            let l = l as usize;
            ((by0 + (l / w) as i32) * side + bx0 + (l % w) as i32) as usize
        };
        // Which of the box's cells are open now, and were before (only
        // cells in `near` can differ).
        let now: Vec<bool> = self.cells_in(b).map(|c| self.open_cell(c)).collect();
        let mut before = now.clone();
        let [nx0, ny0, nx1, ny1] = near;
        let near_local = (ny0..ny1).flat_map(|y| (nx0..nx1).map(move |x| (x, y)));
        for ((x, y), &was) in near_local.zip(was_open) {
            let l = (y - by0) as usize * w + (x - bx0) as usize;
            before[l] = was;
            // Cells that shut have no area; cells that opened have none yet.
            if was != now[l] {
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
    pub(in crate::nav) fn renumber_far(&mut self, near: [i32; 4], was_open: &[bool]) -> bool {
        let (mut opened, mut shut) = (false, false);
        for (c, &was) in self.cells_in(near).zip(was_open) {
            let now = self.open_cell(c);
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
        let now: Vec<bool> = self.cells_in(b).map(|c| self.open_cell(c)).collect();
        let h = now.len() / w.max(1);
        let (_, pieces, local) = pieces_of(&now, w, h);
        let cells: Vec<u32> = local.iter().map(|&l| cell(l)).collect();
        // Cells the floods may still cover, all races together.
        let mut budget = (side * side) as usize;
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
    pub(in crate::nav) fn number_areas(&mut self) {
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
    pub(super) fn cells_of(&self, s: usize) -> impl Iterator<Item = u32> + '_ {
        self.nodes_in(s).iter().map(|&n| self.node_cell[n as usize])
    }

    /// [`Grid::link_portals`], searching only in `dirty` sectors and copying
    /// the links of every other sector from `old`.
    pub(super) fn relink(
        &mut self,
        partner: &[u32],
        old: &OldGraph,
        dirty: &[bool],
        search: &mut Search,
    ) {
        let nodes = self.node_cell.len();
        let place = places(&self.sector_first, &self.sector_nodes, nodes);
        let costs: Vec<Vec<u32>> = dirty
            .iter()
            .enumerate()
            .map(|(s, &d)| {
                if d {
                    self.sector_costs(search, s)
                } else {
                    Vec::new()
                }
            })
            .collect();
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
