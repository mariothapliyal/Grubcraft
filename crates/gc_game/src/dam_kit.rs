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

// Wired up when the dam structures exist (Role::Dam, stage 8b).
#![allow(dead_code)]

use gc_assets::model::Models;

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

#[cfg(test)]
mod tests {
    use super::*;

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
