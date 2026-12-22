//! The map's open ground, sorted into the pieces that are joined on foot:
//! what tells a mind that water cuts its base off, or that a bridge would
//! reach somewhere new.
//!
//! One pass over the map answers for every mind and every place, where a
//! flood fill for each question took about 10 ms on a Large map. It keeps
//! each row's unbroken runs of open cells and which piece each belongs to,
//! not a mark for each cell: some hundred kilobytes, not some megabytes.

use gc_sim::nav::BLOCKED;

/// A piece of ground: every open cell that can be walked to from any other
/// of it, cell to cell (not diagonally), buildings aside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece(u32);

/// Open cells `from..to` of a row, all of one piece.
#[derive(Clone, Copy, Debug)]
struct Run {
    from: u32,
    to: u32,
    piece: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Grounds {
    side: usize,
    runs: Vec<Run>,
    /// Where each row's runs begin in `runs`, and one past the last row's.
    rows: Vec<u32>,
    /// Cells in the piece named after each run (0 for one named after
    /// another).
    cells: Vec<u32>,
}

impl Grounds {
    /// Sort the open cells of `cost`, `side` cells a row.
    pub fn of(cost: &[u8], side: usize) -> Grounds {
        let mut g = Grounds {
            side,
            ..Grounds::default()
        };
        if side == 0 {
            return g;
        }
        let mut above = 0;
        for row in cost.chunks_exact(side) {
            let begin = g.runs.len();
            g.rows.push(begin as u32);
            let mut x = 0;
            while let Some(open) = row[x..].iter().position(|&c| c != BLOCKED) {
                let from = x + open;
                x = (row[from..].iter().position(|&c| c == BLOCKED)).map_or(side, |n| from + n);
                g.runs.push(Run {
                    from: from as u32,
                    to: x as u32,
                    piece: g.runs.len() as u32,
                });
            }
            g.join(above, begin);
            above = begin;
        }
        g.rows.push(g.runs.len() as u32);
        // A piece is named after its first run, which every other run's
        // chain of names leads down to.
        g.cells = vec![0; g.runs.len()];
        for k in 0..g.runs.len() {
            let r = g.runs[k];
            let piece = g.runs[r.piece as usize].piece;
            g.runs[k].piece = piece;
            g.cells[piece as usize] += r.to - r.from;
        }
        g
    }

    /// Join the runs of the last row (from `begin`) to those of the row
    /// above (`above..begin`) they touch.
    fn join(&mut self, above: usize, begin: usize) {
        let (mut a, mut b) = (above, begin);
        while a < begin && b < self.runs.len() {
            let (up, low) = (self.runs[a], self.runs[b]);
            if up.from < low.to && low.from < up.to {
                let (p, q) = (self.first(a), self.first(b));
                self.runs[p.max(q)].piece = p.min(q) as u32;
            }
            if up.to <= low.to {
                a += 1;
            } else {
                b += 1;
            }
        }
    }

    /// The first run of the piece run `k` is in, as known so far.
    fn first(&mut self, mut k: usize) -> usize {
        while self.runs[k].piece as usize != k {
            let next = self.runs[k].piece as usize;
            self.runs[k].piece = self.runs[next].piece;
            k = next;
        }
        k
    }

    /// The piece cell `c` is on, if it is open.
    pub fn at(&self, c: usize) -> Option<Piece> {
        let (row, x) = (c / self.side.max(1), (c % self.side.max(1)) as u32);
        let (from, to) = (*self.rows.get(row)?, *self.rows.get(row + 1)?);
        let runs = &self.runs[from as usize..to as usize];
        let k = runs.partition_point(|r| r.to <= x);
        (runs.get(k).filter(|r| r.from <= x)).map(|r| Piece(r.piece))
    }

    /// How many cells `piece` has.
    pub fn cells(&self, piece: Piece) -> u32 {
        self.cells[piece.0 as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cells joined to `start`, by walking them.
    fn flood(cost: &[u8], side: usize, start: usize) -> Vec<bool> {
        let mut seen = vec![false; cost.len()];
        let mut todo = vec![start];
        seen[start] = true;
        while let Some(c) = todo.pop() {
            let (x, y) = (c % side, c / side);
            let next = [
                (x > 0).then(|| c - 1),
                (x + 1 < side).then(|| c + 1),
                (y > 0).then(|| c - side),
                (y + 1 < side).then(|| c + side),
            ];
            for n in next.into_iter().flatten() {
                if !seen[n] && cost[n] != BLOCKED {
                    seen[n] = true;
                    todo.push(n);
                }
            }
        }
        seen
    }

    #[test]
    fn pieces_are_what_a_walk_from_any_cell_reaches() {
        const SIDE: usize = 24;
        let mut seed = 7u64;
        for blocked_in_ten in [1, 3, 4, 5, 8] {
            let cost: Vec<u8> = (0..SIDE * SIDE)
                .map(|_| {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    if (seed >> 33) % 10 < blocked_in_ten {
                        BLOCKED
                    } else {
                        1
                    }
                })
                .collect();
            let g = Grounds::of(&cost, SIDE);
            for c in (0..cost.len()).filter(|&c| cost[c] != BLOCKED) {
                let piece = g.at(c).expect("open ground is in a piece");
                let walked = flood(&cost, SIDE, c);
                let same: Vec<bool> = (0..cost.len()).map(|o| g.at(o) == Some(piece)).collect();
                assert_eq!(walked, same, "from cell {c}");
                let n = walked.iter().filter(|&&w| w).count();
                assert_eq!(g.cells(piece) as usize, n);
            }
            assert!((0..cost.len()).all(|c| g.at(c).is_some() == (cost[c] != BLOCKED)));
        }
    }

    #[test]
    fn a_map_of_nothing_has_no_ground() {
        assert_eq!(Grounds::of(&[], 0).at(0), None);
        assert_eq!(Grounds::of(&[BLOCKED; 16], 4).at(5), None);
    }
}
