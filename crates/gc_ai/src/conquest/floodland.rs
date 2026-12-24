//! The floodplain round a place, and which of it a flood would reach past a
//! side's own stone walls and earth banks (docs/39-water-engine.md,
//! section 12), read in dry weather: the simulation works the same out only
//! while a river is up (`gc_sim::rivers::Rivers::kept`).
//!
//! A look at one place costs a walk over its square, so it is made when a
//! building is to be laid or a bank planned, never every tick.

use gc_sim::structures::{BuildingStats, GATE, LINE, Role};
use gc_sim::{PlayerId, World};

/// A square of map with its floodplain.
pub struct Floodland {
    /// Its north-west tile and tiles along each side.
    at: (i32, i32),
    side: i32,
    /// Whether each tile is floodplain with no dike of the side's on it.
    low: Vec<bool>,
    /// The tiles water comes onto it from: beside the river, and the
    /// square's edge (what holds the water back beyond isn't looked at).
    from: Vec<usize>,
    /// Which of it a flood reaches.
    wet: Vec<bool>,
}

/// Whether a finished building of type `b` keeps a flood off the land behind
/// it: an earth bank, a gate, or a drawn wall past its first level.
pub fn holds_floods(b: &BuildingStats) -> bool {
    match b.role {
        Role::Bank => true,
        _ if b.flags & GATE != 0 => true,
        Role::Wall => b.flags & LINE != 0 && b.upgrades_from.is_some(),
        _ => false,
    }
}

impl Floodland {
    /// The square `reach` tiles out from `mid`, as `party`'s dikes stand;
    /// `None` where it holds no floodplain.
    pub fn round(world: &World, party: PlayerId, mid: (i32, i32), reach: i32) -> Option<Floodland> {
        let rivers = world.flood().rivers();
        if rivers.floodplain().1 == 0 {
            return None;
        }
        let at = (mid.0 - reach, mid.1 - reach);
        let side = 2 * reach + 1;
        let mut land = Floodland {
            at,
            side,
            low: (0..side * side)
                .map(|i| rivers.on_floodplain(at.0 + i % side, at.1 + i / side))
                .collect(),
            from: Vec::new(),
            wet: Vec::new(),
        };
        if !land.low.contains(&true) {
            return None;
        }
        if let Some(st) = world.structures() {
            let dikes = st.iter().filter(|v| v.owner == party && v.finished());
            for v in dikes {
                let table = st.buildings().get(usize::from(v.building));
                if !table.is_some_and(holds_floods) {
                    continue;
                }
                let (x, y) = v.tile;
                for dy in 0..i32::from(v.depth) {
                    for dx in 0..i32::from(v.width) {
                        if let Some(i) = land.index((x + dx, y + dy)) {
                            land.low[i] = false;
                        }
                    }
                }
            }
        }
        let river = rivers.waterside([at.0, at.1, side, side]);
        land.from = river.filter_map(|t| land.index(t)).collect();
        let edge = |i: &i32| {
            let (x, y) = (i % side, i / side);
            x == 0 || y == 0 || x == side - 1 || y == side - 1
        };
        (land.from).extend((0..side * side).filter(edge).map(|i| i as usize));
        land.wet = land.reached(&[]);
        Some(land)
    }

    fn index(&self, (x, y): (i32, i32)) -> Option<usize> {
        let (dx, dy) = (x - self.at.0, y - self.at.1);
        ((0..self.side).contains(&dx) && (0..self.side).contains(&dy))
            .then(|| (dy * self.side + dx) as usize)
    }

    /// Which tiles a flood reaches with a dike on each of `more` too.
    fn reached(&self, more: &[(i32, i32)]) -> Vec<bool> {
        let mut dry: Vec<bool> = self.low.iter().map(|low| !low).collect();
        for i in more.iter().filter_map(|&t| self.index(t)) {
            dry[i] = true;
        }
        let mut wet = vec![false; self.low.len()];
        let mut queue: Vec<usize> = Vec::new();
        for &i in &self.from {
            if !dry[i] && !wet[i] {
                wet[i] = true;
                queue.push(i);
            }
        }
        while let Some(i) = queue.pop() {
            let (x, y) = (i as i32 % self.side, i as i32 / self.side);
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let t = (self.at.0 + x + dx, self.at.1 + y + dy);
                if let Some(j) = self.index(t).filter(|&j| !dry[j] && !wet[j]) {
                    wet[j] = true;
                    queue.push(j);
                }
            }
        }
        wet
    }

    /// Whether a flood would reach any of `[x, y, width, depth]`.
    pub fn floods(&self, foot: [i32; 4]) -> bool {
        self.any(&self.wet, foot)
    }

    /// Whether, with a dike on every tile of `line`, it would reach none of
    /// `feet`.
    pub fn kept_by(&self, line: &[(i32, i32)], feet: &[[i32; 4]]) -> bool {
        let wet = self.reached(line);
        !feet.iter().any(|&f| self.any(&wet, f))
    }

    /// Whether tile `t` is floodplain no dike stands on.
    pub fn low(&self, t: (i32, i32)) -> bool {
        self.index(t).is_some_and(|i| self.low[i])
    }

    fn any(&self, wet: &[bool], [x, y, w, d]: [i32; 4]) -> bool {
        (y..y + d)
            .flat_map(|y| (x..x + w).map(move |x| (x, y)))
            .any(|t| self.index(t).is_some_and(|i| wet[i]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conquest::testbed::{BANK, Bed, Land, RIVER};

    #[test]
    fn land_behind_a_bank_from_high_ground_to_high_ground_stays_dry() {
        let mut bed = Bed::new(Land {
            plain: 8,
            ..Land::default()
        });
        // The plain is rows 38 to 43 (it runs six tiles out).
        let (house, mid) = ([48, 38, 1, 1], (48, 38));
        let land = Floodland::round(&bed.world, 0, mid, 20).unwrap();
        assert!(land.floods(house) && !land.floods([48, 34, 1, 1]));
        let row = RIVER.start - 3;
        let bank: Vec<_> = (36..=row)
            .flat_map(|y| [(43, y), (53, y)])
            .chain((43..=53).map(|x| (x, row)))
            .collect();
        assert!(land.kept_by(&bank, &[house]));
        let gap: Vec<_> = bank.iter().copied().filter(|&t| t != (48, row)).collect();
        assert!(!land.kept_by(&gap, &[house]), "a gap lets it in");
        bed.line(0, BANK, ((43, 36), (43, row)), 1);
        bed.line(0, BANK, ((44, row), (53, row)), 1);
        let land = Floodland::round(&bed.world, 0, mid, 20).unwrap();
        assert!(land.floods(house));
        bed.line(0, BANK, ((53, 36), (53, row - 1)), 1);
        let land = Floodland::round(&bed.world, 0, mid, 20).unwrap();
        assert!(!land.floods(house) && land.floods([40, 38, 1, 1]));
        // The enemy's banks aren't its own.
        let theirs = Floodland::round(&bed.world, 1, mid, 20).unwrap();
        assert!(theirs.floods(house));
    }
}
