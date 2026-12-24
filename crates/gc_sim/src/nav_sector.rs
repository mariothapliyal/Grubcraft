//! The walking costs between a sector's portal cells, which the portal
//! graph's links are made of ([`super::Grid::sector_costs`]).
//!
//! A building going up links the sectors around it again, and a match
//! starts by linking every one, so this is the busiest search on a big
//! map. Three things keep it cheap, none of which changes an answer:
//!
//! - Two cells with nothing but the sector's cheapest ground between them
//!   are not searched for: no way can beat the one straight there.
//! - The cells sit in a frame of shut ones, so a step off the sector is
//!   refused like any other step onto shut ground.
//! - Costs are small whole numbers, so the cells waiting to be crossed
//!   queue by cost in a ring of buckets rather than in a heap.

use alloc::vec;
use alloc::vec::Vec;

use super::{NONE, SECTOR, WALL_COST};

/// Cells across a sector and its frame.
const FRAMED: usize = SECTOR as usize + 2;
/// The most one step can cost: a diagonal between two of the dearest cells.
const MAX_STEP: usize = 7 * 2 * (u8::MAX as usize + WALL_COST as usize);
/// Buckets in the ring: a power of two above [`MAX_STEP`], so the costs
/// waiting at any time never share a bucket.
const BUCKETS: usize = 8192;
const _: () = assert!(BUCKETS > MAX_STEP && BUCKETS.is_power_of_two());
/// Cells that can ever wait in one search: each cell is crossed once and
/// offers itself to its eight neighbours.
const WAITING: usize = (SECTOR * SECTOR) as usize * 8 + 1;
const _: () = assert!(WAITING < u16::MAX as usize);
/// No cell, in a bucket's chain.
const END: u16 = u16::MAX;

/// One sector's cells and the room to search them.
#[derive(Clone)]
pub(super) struct SectorSearch {
    /// What crossing each cell costs, 0 on shut cells, framed.
    weights: Vec<u32>,
    /// How many open cells dearer than the cheapest, or shut, lie above
    /// and left of each corner: a box of cells holds none if its four
    /// corners say so.
    dearer: Vec<u16>,
    /// The cheapest open cell's weight.
    cheapest: u32,
    /// The last search's cost to each cell, framed.
    cost: Vec<u32>,
    /// Cells the search is still after, framed.
    wanted: Vec<bool>,
    /// Which buckets hold a cell, a bit each; a bucket's first entry in
    /// `waiting`, read only where its bit is set.
    full: Vec<u64>,
    first: Vec<u16>,
    /// The cells waiting (framed) and the entry after each in its bucket.
    waiting: Vec<(u16, u16)>,
}

/// The framed index of the sector's cell `(x, y)`; the frame itself is at -1.
fn framed((x, y): (i32, i32)) -> usize {
    (y + 1) as usize * FRAMED + (x + 1) as usize
}

impl SectorSearch {
    pub(super) fn new() -> SectorSearch {
        let cells = FRAMED * FRAMED;
        SectorSearch {
            weights: vec![0; cells],
            dearer: vec![0; cells],
            cheapest: 0,
            cost: vec![NONE; cells],
            wanted: vec![false; cells],
            full: vec![0; BUCKETS / 64],
            first: vec![END; BUCKETS],
            waiting: Vec::with_capacity(WAITING),
        }
    }

    /// Note a sector `w` × `h` cells big, each of which `weight` gives the
    /// cost of crossing (0 if it is shut).
    pub(super) fn weigh(&mut self, w: i32, h: i32, weight: impl Fn(i32, i32) -> u32) {
        self.weights.fill(0);
        self.cheapest = NONE;
        for y in 0..h {
            for x in 0..w {
                let cost = weight(x, y);
                self.weights[framed((x, y))] = cost;
                if cost > 0 {
                    self.cheapest = self.cheapest.min(cost);
                }
            }
        }
        for y in 1..FRAMED {
            let mut row = 0;
            for x in 1..FRAMED {
                let i = y * FRAMED + x;
                row += u16::from(self.weights[i] != self.cheapest);
                self.dearer[i] = self.dearer[i - FRAMED] + row;
            }
        }
    }

    /// The sector's weights as last noted: all that costs depend on.
    pub(super) fn weights(&self) -> &[u32] {
        &self.weights
    }

    /// The cost of walking between cells `a` and `b` where every cell of
    /// the box they span is as cheap as the sector gets: no way between
    /// them can take fewer steps, nor cheaper ones.
    fn plain_cost(&self, a: (i32, i32), b: (i32, i32)) -> Option<u32> {
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        let at = |x: i32, y: i32| self.dearer[framed((x, y))];
        let held = (at(x1, y1) + at(x0 - 1, y0 - 1)) - at(x0 - 1, y1) - at(x1, y0 - 1);
        let (dx, dy) = ((x1 - x0) as u32, (y1 - y0) as u32);
        (held == 0).then(|| self.cheapest * (10 * dx.max(dy) + 4 * dx.min(dy)))
    }

    /// The cost of walking from `from` to each of `to` without leaving the
    /// sector, into `costs` in the same order ([`NONE`] where there is no
    /// way).
    pub(super) fn costs(&mut self, from: (i32, i32), to: &[(i32, i32)], costs: &mut Vec<u32>) {
        costs.clear();
        let mut after = 0;
        for &cell in to {
            let plain = self.plain_cost(from, cell);
            costs.push(plain.unwrap_or(NONE));
            let wanted = &mut self.wanted[framed(cell)];
            if plain.is_none() && !*wanted {
                *wanted = true;
                after += 1;
            }
        }
        if after == 0 {
            return;
        }
        self.search(framed(from), after);
        for (cost, &cell) in costs.iter_mut().zip(to) {
            if *cost == NONE {
                let i = framed(cell);
                self.wanted[i] = false;
                *cost = self.cost[i];
            }
        }
    }

    /// Work out the cost from `from` to every cell, cheapest first, until
    /// the `after` cells marked wanted have theirs for good or no cell is
    /// left to cross.
    fn search(&mut self, from: usize, mut after: u32) {
        const N: isize = FRAMED as isize;
        /// The straight steps, then the diagonal ones with the two straight
        /// steps (by index) that must both be open to cut the corner.
        const STRAIGHT: [isize; 4] = [1, -1, N, -N];
        const DIAGONAL: [(isize, usize, usize); 4] =
            [(N + 1, 0, 2), (N - 1, 1, 2), (1 - N, 0, 3), (-1 - N, 1, 3)];

        self.cost.fill(NONE);
        self.full.fill(0);
        self.waiting.clear();
        self.offer(from, 0);
        let mut now = 0;
        while let Some(cost) = self.next_cost(now) {
            now = cost;
            let bucket = cost as usize % BUCKETS;
            let mut entry = self.first[bucket];
            self.full[bucket / 64] &= !(1 << (bucket % 64));
            while entry != END {
                let (cell, next) = self.waiting[usize::from(entry)];
                entry = next;
                let cell = usize::from(cell);
                if self.cost[cell] != cost {
                    continue; // reached more cheaply since
                }
                if self.wanted[cell] {
                    self.wanted[cell] = false;
                    after -= 1;
                    if after == 0 {
                        return;
                    }
                }
                let here = self.weights[cell];
                let mut open = [false; 4];
                for (open, step) in open.iter_mut().zip(STRAIGHT) {
                    let next = cell.wrapping_add_signed(step);
                    let there = self.weights[next];
                    if there > 0 {
                        *open = true;
                        self.offer(next, cost + 5 * (here + there));
                    }
                }
                for (step, a, b) in DIAGONAL {
                    let next = cell.wrapping_add_signed(step);
                    let there = self.weights[next];
                    if there > 0 && open[a] && open[b] {
                        self.offer(next, cost + 7 * (here + there));
                    }
                }
            }
        }
    }

    /// Put `cell` in line at `cost`, unless it has a way as cheap.
    fn offer(&mut self, cell: usize, cost: u32) {
        if cost >= self.cost[cell] {
            return;
        }
        self.cost[cell] = cost;
        let bucket = cost as usize % BUCKETS;
        let bit = 1 << (bucket % 64);
        let word = &mut self.full[bucket / 64];
        let next = if *word & bit == 0 {
            END
        } else {
            self.first[bucket]
        };
        *word |= bit;
        self.first[bucket] = self.waiting.len() as u16;
        self.waiting.push((cell as u16, next));
    }

    /// The cheapest cost from `now` up that a cell waits at. Everything
    /// waiting is within [`MAX_STEP`] of `now`, less than once round.
    fn next_cost(&self, now: u32) -> Option<u32> {
        let start = now as usize % BUCKETS;
        let words = self.full.len();
        // The word `now` falls in is looked at twice: from it on, and at
        // the end of the round for the part before it.
        let mut word = self.full[start / 64] & (u64::MAX << (start % 64));
        for k in 0..=words {
            if word != 0 {
                let bucket = (start / 64 + k) % words * 64 + word.trailing_zeros() as usize;
                let ahead = (bucket + BUCKETS - start) % BUCKETS;
                return Some(now + ahead as u32);
            }
            word = self.full[(start / 64 + k + 1) % words];
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::DIRS;
    use gc_fixed::Pcg32;

    /// Every cell's cost from `from`, by letting costs settle until none
    /// changes: slow, and too plain to be wrong.
    fn settled(w: i32, h: i32, weights: &[u32], from: (i32, i32)) -> Vec<u32> {
        let at = |x: i32, y: i32| (y * w + x) as usize;
        let open = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h && weights[at(x, y)] > 0;
        let mut cost = vec![NONE; weights.len()];
        cost[at(from.0, from.1)] = 0;
        let mut changed = true;
        while changed {
            changed = false;
            for (y, x) in (0..h).flat_map(|y| (0..w).map(move |x| (y, x))) {
                let here = cost[at(x, y)];
                if here == NONE {
                    continue;
                }
                for (k, (dx, dy)) in DIRS.into_iter().enumerate() {
                    if !open(x + dx, y + dy) || !(open(x + dx, y) && open(x, y + dy)) && k >= 4 {
                        continue;
                    }
                    let step = if k >= 4 { 7 } else { 5 };
                    let there = at(x + dx, y + dy);
                    let new = here + step * (weights[at(x, y)] + weights[there]);
                    if new < cost[there] {
                        cost[there] = new;
                        changed = true;
                    }
                }
            }
        }
        cost
    }

    #[test]
    fn costs_are_the_cheapest_there_are() {
        let mut rng = Pcg32::new(5, 1);
        let mut search = SectorSearch::new();
        // Weights from bare open ground to the dearest there can be, with
        // more and less shut ground, on whole sectors and a map's last
        // narrow ones.
        for round in 0..60 {
            let (w, h) = [(SECTOR, SECTOR), (SECTOR, 8), (6, SECTOR)][round % 3];
            let (shut, slow) = [(0, 0), (0, 6), (12, 0), (25, 20), (40, 40)][round % 5];
            let weights: Vec<u32> = (0..w * h)
                .map(|_| match rng.below(100) {
                    r if r < shut => 0,
                    r if r < shut + slow => 10 + rng.below(u32::from(u8::MAX) + WALL_COST - 9),
                    _ => 10,
                })
                .collect();
            let open: Vec<(i32, i32)> = (0..w * h)
                .filter(|&i| weights[i as usize] > 0)
                .map(|i| (i % w, i / w))
                .collect();
            let mut pick = || open[rng.below(open.len() as u32) as usize];
            search.weigh(w, h, |x, y| weights[(y * w + x) as usize]);
            let mut costs = Vec::new();
            for _ in 0..4 {
                let from = pick();
                let to: Vec<_> = (0..12).map(|_| pick()).collect();
                search.costs(from, &to, &mut costs);
                let truth = settled(w, h, &weights, from);
                for (&(x, y), &cost) in to.iter().zip(&costs) {
                    assert_eq!(
                        cost,
                        truth[(y * w + x) as usize],
                        "round {round}: {from:?} to {:?}",
                        (x, y)
                    );
                }
            }
        }
    }
}
