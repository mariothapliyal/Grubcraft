//! The dam tile kits (M4 stage 8b, assets-src/buildings/dams.ron): how a
//! drawn dam is dressed, lane by lane, from its faction's kit pieces.
//!
//! A dam is a straight line of tiles bank to bank, `lanes` (3 or 4) deep
//! along the flow. Each tile of each lane is one structure, drawn from one
//! piece of the faction's kit, picked by where the lane lies across the
//! flow and whether it is the line's middle tile:
//!
//! | lane | piece |
//! |---|---|
//! | upstream | `Upstream` (+x is the upstream face) |
//! | inner | `Deck` (plain walkway, flush both sides) |
//! | downstream | `Downstream` (+x is the spillway apron) |
//! | downstream, middle tile of the line | `Sluice` (a gate in the face) |
//!
//! A lane that is the only one (a one-lane dam) shows the finished tile
//! model under the dam's own name (parapets on both faces); so does every
//! lane while it is going up (`#1` to `#3`, [`crate::buildings::stage_name`]).
//!
//! The pieces keep their authored positions: 1 tile = 1 unit, `z = 0` on
//! the plane the game draws (the river line), the walkway top at
//! [`DAM_TOP`], tiles 1 x 1 running along the model's +z, one-sided pieces
//! with their outer side on +x ([`crate::bridge_kit::side_facing`] turns
//! them). The finished tile and its pieces are named by faction:
//!
//! | faction | dam | kit prefix |
//! |---|---|---|
//! | Ember Clans | Stone Weir | `Weir Kit` |
//! | Carrion Concord | Ossuary Dam | `Ossuary Kit` |
//! | Choir | Glass Sluice | `Glass Kit` |
//! | Brood | Chitin Dam | `Chitin Kit` |

use std::collections::HashMap;

use gc_assets::model::Models;
use glam::Vec2;

/// How high the walkway of a dam stands above the plane the game draws
/// (the river line), in tiles. A bridge deck is `buildings::DECK_TOP`.
pub const DAM_TOP: f32 = 1.0;

/// The kit prefixes, by dam name.
pub const KITS: [(&str, &str); 4] = [
    ("Stone Weir", "Weir Kit"),
    ("Ossuary Dam", "Ossuary Kit"),
    ("Glass Sluice", "Glass Kit"),
    ("Chitin Dam", "Chitin Kit"),
];

/// Which piece of the kit a lane takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Upstream,
    Inner,
    Downstream,
    Sluice,
}

/// The lane `lane` (0 = the upstream edge, `lanes - 1` = the downstream
/// edge) takes at tile `row` of a line `rows` long. The sluice is the
/// downstream edge of the middle tile (the lower middle for an even line).
pub fn lane_of(lane: usize, lanes: usize, row: usize, rows: usize) -> Lane {
    if lane == 0 {
        Lane::Upstream
    } else if lane + 1 < lanes {
        Lane::Inner
    } else if row == (rows.max(1) - 1) / 2 {
        Lane::Sluice
    } else {
        Lane::Downstream
    }
}

/// A faction's dam kit, found by name. `None` from [`DamKit::new`] when
/// any piece is missing, and the dam is drawn from its tile models (or as
/// boxes).
#[derive(Clone, Copy, Debug)]
pub struct DamKit {
    upstream: usize,
    deck: usize,
    downstream: usize,
    sluice: usize,
    /// The one-lane tile with parapets on both faces (the finished model).
    both: usize,
}

impl DamKit {
    /// The kit of the dam named `dam` (`"Stone Weir"`, ...).
    pub fn new(models: &Models<'_>, dam: &str) -> Option<DamKit> {
        let prefix = KITS.iter().find(|(n, _)| *n == dam)?.1;
        let find = |piece: &str| models.by_name(&format!("{prefix} {piece}"));
        Some(DamKit {
            upstream: find("Upstream")?,
            deck: find("Deck")?,
            downstream: find("Downstream")?,
            sluice: find("Sluice")?,
            both: models.by_name(dam)?,
        })
    }

    /// The model of a lane's piece.
    pub fn piece(&self, lane: Lane) -> usize {
        match lane {
            Lane::Upstream => self.upstream,
            Lane::Inner => self.deck,
            Lane::Downstream => self.downstream,
            Lane::Sluice => self.sluice,
        }
    }

    /// The finished tile with parapets on both faces.
    pub fn whole(&self) -> usize {
        self.both
    }
}

/// Where one dam tile lies in its dam: which lane across the flow, how
/// deep the dam is there, and which way is upstream.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub lane: Lane,
    /// How many lanes the dam has across the flow at this tile's place.
    pub lanes: usize,
    /// The map axis step that points upstream (into the reservoir).
    pub upstream: Vec2,
}

impl Placed {
    /// The way the lane's piece faces: its +x side is its outer face, the
    /// reservoir side for the upstream lane (and the deck), the spillway
    /// side for the downstream ones.
    pub fn facing(&self) -> Vec2 {
        let out = match self.lane {
            Lane::Upstream | Lane::Inner => self.upstream,
            Lane::Downstream | Lane::Sluice => -self.upstream,
        };
        crate::bridge_kit::side_facing(out)
    }
}

/// Every dam tile and where it lies (see [`Placed`]), worked out for the
/// dam tiles standing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DamLayout {
    tiles: HashMap<(i32, i32), Placed>,
}

impl DamLayout {
    /// The layout of `tiles`; `flow` gives the way water runs at a tile
    /// (a vector; `None` where it is not in the river). Tiles that touch
    /// (diagonals too) are one dam. A dam runs across the flow: each
    /// place along it takes its tiles in order from the upstream side.
    /// Without any flow to read (a dam whose tiles are all dry), the
    /// dam's shorter side is the way across, and the flow runs towards
    /// higher coordinates.
    pub fn new(tiles: &[(i32, i32)], flow: impl Fn((i32, i32)) -> Option<Vec2>) -> DamLayout {
        let mut left: Vec<(i32, i32)> = tiles.to_vec();
        left.sort_unstable();
        left.dedup();
        let mut placed = HashMap::new();
        while let Some(first) = left.pop() {
            let mut dam = vec![first];
            let mut k = 0;
            while k < dam.len() {
                let (x, y) = dam[k];
                k += 1;
                let (near, rest): (Vec<_>, Vec<_>) = left
                    .iter()
                    .partition(|t| (t.0 - x).abs() <= 1 && (t.1 - y).abs() <= 1);
                left = rest;
                dam.extend(near);
            }
            place(&dam, &flow, &mut placed);
        }
        DamLayout { tiles: placed }
    }

    /// Where dam tile `tile` lies, if it is one.
    pub fn get(&self, tile: (i32, i32)) -> Option<Placed> {
        self.tiles.get(&tile).copied()
    }

    /// Whether a dam tile is under map position `p`.
    pub fn has_at(&self, p: Vec2) -> bool {
        !self.tiles.is_empty()
            && self
                .tiles
                .contains_key(&(p.x.floor() as i32, p.y.floor() as i32))
    }
}

fn place(
    dam: &[(i32, i32)],
    flow: &impl Fn((i32, i32)) -> Option<Vec2>,
    out: &mut HashMap<(i32, i32), Placed>,
) {
    let sum: Vec2 = dam.iter().filter_map(|&t| flow(t)).sum();
    // The way the water runs, snapped to an axis.
    let down = if sum.length_squared() > 1e-6 {
        crate::bridge_kit::snap(sum)
    } else {
        let (x0, x1) = dam
            .iter()
            .fold((i32::MAX, i32::MIN), |(a, b), t| (a.min(t.0), b.max(t.0)));
        let (y0, y1) = dam
            .iter()
            .fold((i32::MAX, i32::MIN), |(a, b), t| (a.min(t.1), b.max(t.1)));
        if x1 - x0 >= y1 - y0 { Vec2::Y } else { Vec2::X }
    };
    let up = -down;
    let line = Vec2::new(down.y, down.x).abs();
    let coord = |t: (i32, i32), v: Vec2| t.0 * v.x as i32 + t.1 * v.y as i32;
    let mut rows: Vec<i32> = dam.iter().map(|&t| coord(t, line)).collect();
    rows.sort_unstable();
    rows.dedup();
    let rows_n = rows.len();
    for (row, &at) in rows.iter().enumerate() {
        let mut lane: Vec<(i32, i32)> = dam
            .iter()
            .copied()
            .filter(|&t| coord(t, line) == at)
            .collect();
        // Upstream first: the highest coordinate towards `up`.
        lane.sort_unstable_by_key(|&t| -coord(t, up));
        let lanes = lane.len();
        for (l, t) in lane.into_iter().enumerate() {
            out.insert(
                t,
                Placed {
                    lane: lane_of(l, lanes, row, rows_n),
                    lanes,
                    upstream: up,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dam_is_laid_out_from_its_upstream_edge() {
        // A dam along x, three deep along y; the water runs towards +y.
        let tiles: Vec<(i32, i32)> = (0..5).flat_map(|x| (10..13).map(move |y| (x, y))).collect();
        let layout = DamLayout::new(&tiles, |_| Some(Vec2::new(0.1, 1.0)));
        assert_eq!(layout.get((2, 10)).unwrap().lane, Lane::Upstream);
        assert_eq!(layout.get((2, 11)).unwrap().lane, Lane::Inner);
        assert_eq!(layout.get((2, 12)).unwrap().lane, Lane::Sluice);
        assert_eq!(layout.get((1, 12)).unwrap().lane, Lane::Downstream);
        assert_eq!(layout.get((2, 10)).unwrap().upstream, Vec2::NEG_Y);
        // The upstream lane's outer face (+x) points up the river.
        let f = layout.get((2, 10)).unwrap().facing();
        assert_eq!(Vec2::new(f.y, -f.x), Vec2::NEG_Y);
        assert!(layout.has_at(Vec2::new(2.5, 11.5)));
        assert!(!layout.has_at(Vec2::new(2.5, 13.5)));
        // Reversed flow, and a dam along y.
        let tiles: Vec<(i32, i32)> = (20..24).flat_map(|x| (0..6).map(move |y| (x, y))).collect();
        let layout = DamLayout::new(&tiles, |_| Some(Vec2::NEG_X));
        let at = |x| layout.get((x, 2)).unwrap().lane;
        assert_eq!(
            [at(23), at(22), at(21), at(20)],
            [Lane::Upstream, Lane::Inner, Lane::Inner, Lane::Sluice]
        );
        assert_eq!(layout.get((23, 2)).unwrap().upstream, Vec2::X);
    }

    #[test]
    fn lanes_take_their_pieces() {
        // A 3-deep dam, 5 tiles long: upstream edge, one inner lane, downstream edge with the sluice in the middle.
        let col = |row| [0, 1, 2].map(|l| lane_of(l, 3, row, 5));
        assert_eq!(col(0), [Lane::Upstream, Lane::Inner, Lane::Downstream]);
        assert_eq!(col(2), [Lane::Upstream, Lane::Inner, Lane::Sluice]);
        // Four deep: two inner lanes. An even line puts the sluice on the lower middle tile.
        assert_eq!(lane_of(1, 4, 0, 4), Lane::Inner);
        assert_eq!(lane_of(2, 4, 0, 4), Lane::Inner);
        assert_eq!(lane_of(3, 4, 1, 4), Lane::Sluice);
        assert_eq!(lane_of(3, 4, 2, 4), Lane::Downstream);
        // Exactly one sluice a line.
        for rows in 1..12 {
            let n = (0..rows)
                .filter(|&r| lane_of(2, 3, r, rows) == Lane::Sluice)
                .count();
            assert_eq!(n, 1, "{rows} tiles");
        }
    }

    #[test]
    fn every_dam_has_a_kit_prefix_that_fits_the_name_field() {
        for (dam, prefix) in KITS {
            for piece in ["Upstream", "Deck", "Downstream", "Sluice"] {
                assert!(format!("{prefix} {piece}").len() <= 24, "{prefix} {piece}");
            }
            assert!(format!("{dam} #3").len() <= 24);
        }
    }
}
