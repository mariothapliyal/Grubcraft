//! The bridge kits: what a bridge is built from. Each faction has one, named
//! alike: planked deck, stringers under its edges, rails, posts and lantern
//! posts along them, an abutment on the banks and piers in the water, whose
//! look follows the bridge's level (plain, braced, then founded in stone,
//! with cutwaters).
//!
//! The pieces are straight, 1 tile = 1 unit: deck tiles 1 x 1 running along
//! the model's +z, rails and posts on its +x side, piers 1 tile wide with a
//! cutwater pointing +x, the deck's top at `buildings::DECK_TOP`.
//! [`crate::bridge_span`] says where a bridge runs and how it arches; here
//! the pieces are chosen and bent along it ([`gc_render::Bend`]).

use gc_assets::model::Models;
use gc_render::Bend;
use glam::Vec2;

use crate::bridge_span::{TileState, Wear};

/// The kits' names, by [`gc_data::Faction`].
pub const KITS: [&str; 4] = ["Bridge", "Chitin Span", "Glass Span", "Bone Causeway"];

/// The longest name a model has in its pack: a longer kit name is cut short
/// to fit its piece's.
const NAME_BYTES: usize = 24;

/// One faction's kit, its models found by name.
#[derive(Clone, Copy, Debug)]
pub struct BridgeKit {
    decks: [usize; 3],
    broken: usize,
    burnt: usize,
    stringer: usize,
    post: usize,
    rail: usize,
    rope: usize,
    lantern: usize,
    abutment: usize,
    /// By level (1 to 3), then short, mid and tall.
    piers: [[usize; 3]; 3],
    /// Short, mid and tall, for level 3.
    cutwaters: [usize; 3],
}

/// One kit piece of a building: its model, where it stands, the way its
/// +z faces, how far it is lifted above the drawn ground there, how far its
/// +z end is tipped up (radians; a siege ramp's pieces lie along the slope,
/// the rest stay level), and the stretch of bridge it is bent along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub model: usize,
    pub at: Vec2,
    pub facing: Vec2,
    pub lift: f32,
    pub pitch: f32,
    pub bend: Option<Bend>,
}

/// A stretch of a bridge's middle line: where the middle of its chord is,
/// which way that runs and how long it is, the floor's height at its two
/// ends, and which way it turns (tiles left for each along) and climbs
/// there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub at: Vec2,
    pub facing: Vec2,
    pub long: f32,
    pub high: [f32; 2],
    pub turn: [f32; 2],
    pub climb: [f32; 2],
}

impl Stretch {
    /// The same stretch walked the other way: what was right is left.
    fn back(self) -> Stretch {
        let ([h0, h1], [t0, t1], [c0, c1]) = (self.high, self.turn, self.climb);
        Stretch {
            facing: -self.facing,
            high: [h1, h0],
            turn: [t1, t0],
            climb: [-c1, -c0],
            ..self
        }
    }

    /// `model` laid along it, `aside` tiles left of the middle line. Its
    /// `lift` is the height it stands at.
    fn piece(&self, model: usize, aside: f32, deep: f32) -> Piece {
        let lift = (self.high[0] + self.high[1]) / 2.0;
        Piece {
            model,
            at: self.at,
            facing: self.facing,
            lift,
            pitch: 0.0,
            bend: Some(Bend {
                aside,
                long: self.long,
                high: self.high.map(|h| h - lift),
                wide: 1.0,
                deep,
                turn: self.turn,
                climb: self.climb,
            }),
        }
    }
}

/// One length of one lane of a bridge, where its tile stands.
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub tile: (i32, i32),
    pub state: TileState,
    pub kit: BridgeKit,
    /// 1 plain, 2 braced, 3 founded in stone.
    pub level: u8,
    /// The height of the ground under it (the river's bed under water).
    pub bed: f32,
}

/// A whole bridge to be built: its cells by length then lane (from its right
/// side to its left), none where its tile is gone.
pub struct Whole<'a> {
    pub cells: &'a [Vec<Option<Cell>>],
    /// Length `k` of the bridge, and a level tile of it across the joint
    /// before length `j`.
    pub stretch: &'a dyn Fn(usize) -> Stretch,
    pub joint: &'a dyn Fn(usize) -> Stretch,
}

/// How far below a deck's floor the short, mid and tall piers reach. A
/// pier is stretched or squashed to stand on the bed.
const PIER_REACH: [f32; 3] = [0.6, 1.1, 1.7];

/// A deck at least this high over the bed (in tiles) stands on piers;
/// lower, it lies on an abutment, which reaches this far.
const PIERED: f32 = 0.42;
const ABUTMENT_REACH: f32 = 0.52;

/// How far apart rows of piers stand, in lengths of deck, about.
const PIER_EVERY: f32 = 3.0;

/// Every how many posts one carries a lantern, from level 2.
const LANTERN_EVERY: usize = 4;

/// Below this share of its hit points a deck tile shows broken planks, and
/// below the second, burnt ones.
pub(crate) const BROKEN_BELOW: u32 = 50;
pub(crate) const BURNT_BELOW: u32 = 20;

/// The wear a tile with `hp` of `max_hp` left shows.
pub fn wear(hp: u32, max_hp: u32) -> Wear {
    match hp * 100 / max_hp.max(1) {
        h if h < BURNT_BELOW => Wear::Burnt,
        h if h < BROKEN_BELOW => Wear::Broken,
        _ => Wear::Whole,
    }
}

impl BridgeKit {
    /// The kit named `kit` (one of [`KITS`]), or `None` if the pack lacks a
    /// piece it can't do without.
    pub fn new(models: &Models<'_>, kit: &str) -> Option<BridgeKit> {
        let find = |piece: &str| {
            let room = NAME_BYTES.saturating_sub(piece.len() + 1);
            let kit = kit.get(..room).unwrap_or(kit).trim_end();
            models.by_name(&format!("{kit} {piece}"))
        };
        let sizes = |what: &str| -> Option<[usize; 3]> {
            Some([
                find(&format!("{what} Short"))?,
                find(&format!("{what} Mid"))?,
                find(&format!("{what} Tall"))?,
            ])
        };
        let (b, c) = (find("Deck B")?, find("Deck C")?);
        let rail = find("Rail")?;
        Some(BridgeKit {
            decks: [find("Deck A").unwrap_or(b), b, c],
            broken: find("Deck Broken")?,
            burnt: find("Deck Burnt").or_else(|| find("Deck Cracked"))?,
            stringer: find("Stringer")?,
            post: find("Rail Post")?,
            rail,
            rope: find("Rail Rope").unwrap_or(rail),
            lantern: find("Lantern Post")?,
            abutment: find("Abutment")?,
            piers: [sizes("Pier L1")?, sizes("Pier L2")?, sizes("Pier L3")?],
            cutwaters: sizes("Cutwater")?,
        })
    }
}

impl Whole<'_> {
    /// Every piece of the bridge, each given with the tile it stands for.
    /// A tile going up shows what is under its deck, then the rest once
    /// finished.
    pub fn lay(&self, put: &mut dyn FnMut((i32, i32), Piece)) {
        let lanes = self.cells.first().map_or(0, Vec::len);
        // The lanes' places left of the middle line.
        let aside = |lane: usize| lane as f32 - (lanes as f32 - 1.0) / 2.0;
        let edge = (lanes as f32 - 1.0) / 2.0;
        for (k, row) in self.cells.iter().enumerate() {
            let on = (self.stretch)(k);
            let floor = (on.high[0] + on.high[1]) / 2.0;
            for (lane, cell) in row.iter().enumerate() {
                let Some(cell) = cell else { continue };
                let kit = &cell.kit;
                let depth = floor - cell.bed;
                if depth < PIERED {
                    let deep = (depth / ABUTMENT_REACH + 0.3).max(1.0);
                    put(cell.tile, on.piece(kit.abutment, aside(lane), deep));
                }
                if !cell.state.finished {
                    // The bearers a deck is laid on.
                    put(cell.tile, on.piece(kit.stringer, aside(lane), 1.0));
                    continue;
                }
                let deck = match cell.state.wear {
                    Wear::Whole => kit.decks[pick(cell.tile, kit.decks.len())],
                    Wear::Broken => kit.broken,
                    Wear::Burnt => kit.burnt,
                };
                // Turned end for end at random, so the same planks do not
                // repeat down the deck.
                let piece = if pick((cell.tile.1, cell.tile.0), 2) == 0 {
                    on.piece(deck, aside(lane), 1.0)
                } else {
                    on.back().piece(deck, -aside(lane), 1.0)
                };
                put(cell.tile, piece);
            }
            // Along each edge: the bearer under it and the rail over it.
            for (lane, on) in [(lanes - 1, on), (0, on.back())] {
                let Some(cell) = row[lane].filter(|c| c.state.finished) else {
                    continue;
                };
                let rail = if cell.level == 1 {
                    cell.kit.rope
                } else {
                    cell.kit.rail
                };
                put(cell.tile, on.piece(cell.kit.stringer, edge + 0.34, 1.0));
                put(cell.tile, on.piece(rail, edge, 1.0));
            }
        }
        self.lay_joints(lanes, put);
    }

    /// What stands at the joints between lengths: posts at each, a row of
    /// piers at some.
    fn lay_joints(&self, lanes: usize, put: &mut dyn FnMut((i32, i32), Piece)) {
        let n = self.cells.len();
        let edge = (lanes as f32 - 1.0) / 2.0;
        // A cell of `lane` touching joint `j`, the one behind it first.
        let beside = |j: usize, lane: usize| {
            let at = |k: usize| self.cells.get(k).and_then(|row| row[lane]);
            j.checked_sub(1).and_then(at).into_iter().chain(at(j))
        };
        let rows = ((n as f32 / PIER_EVERY).round() as usize).max(2);
        let piered: Vec<usize> = (1..rows)
            .map(|r| (r as f32 * n as f32 / rows as f32).round() as usize)
            .collect();
        for j in 0..=n {
            let on = (self.joint)(j);
            for (lane, on) in [(lanes - 1, on), (0, on.back())] {
                let Some(cell) = beside(j, lane).find(|c| c.state.finished) else {
                    continue;
                };
                // The ends carry lanterns, and from level 2 posts between.
                let end = j == 0 || j == n;
                let lit = cell.level >= 2 && j.min(n - j).is_multiple_of(LANTERN_EVERY);
                let post = if end || lit {
                    cell.kit.lantern
                } else {
                    cell.kit.post
                };
                put(cell.tile, on.piece(post, edge, 1.0));
            }
            if !piered.contains(&j) {
                continue;
            }
            for lane in 0..lanes {
                let Some(cell) = beside(j, lane).next() else {
                    continue;
                };
                let bed = beside(j, lane).map(|c| c.bed).fold(f32::MAX, f32::min);
                let depth = on.high[0] - bed;
                if depth < PIERED {
                    continue;
                }
                let size = (PIER_REACH.iter())
                    .position(|reach| depth <= reach * 1.1)
                    .unwrap_or(PIER_REACH.len() - 1);
                let deep = (depth + 0.05) / PIER_REACH[size];
                let level = usize::from(cell.level.clamp(1, 3));
                let aside = lane as f32 - edge;
                put(
                    cell.tile,
                    on.piece(cell.kit.piers[level - 1][size], aside, deep),
                );
                if level < 3 {
                    continue;
                }
                // A stone prow at each end of the row, pointing out.
                let prow = cell.kit.cutwaters[size];
                if lane == lanes - 1 {
                    put(cell.tile, on.piece(prow, edge + 0.5, deep));
                }
                if lane == 0 {
                    put(cell.tile, on.back().piece(prow, edge + 0.5, deep));
                }
            }
        }
    }
}

/// `dir` snapped to the nearest of the four map axes.
pub fn snap(dir: Vec2) -> Vec2 {
    if dir.x.abs() >= dir.y.abs() {
        Vec2::new(dir.x.signum(), 0.0)
    } else {
        Vec2::new(0.0, if dir.y < 0.0 { -1.0 } else { 1.0 })
    }
}

/// The way a piece authored on its +x side faces so that side is `out`
/// (a model's +x is its facing turned a quarter clockwise seen from above:
/// `(facing.y, -facing.x)`, as a gate's leaves take it).
pub fn side_facing(out: Vec2) -> Vec2 {
    Vec2::new(-out.y, out.x)
}

/// A number below `n` that tile `tile` always gets.
pub(crate) fn pick(tile: (i32, i32), n: usize) -> usize {
    let mut h =
        (tile.0 as u32).wrapping_mul(0x9E37_79B1) ^ (tile.1 as u32).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 13;
    h as usize % n.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_side_piece_faces_so_its_plus_x_points_out() {
        for out in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
            let f = side_facing(out);
            assert_eq!(Vec2::new(f.y, -f.x), out);
        }
    }

    #[test]
    fn snapping_keeps_the_nearest_axis() {
        assert_eq!(snap(Vec2::new(0.9, 0.3)), Vec2::X);
        assert_eq!(snap(Vec2::new(-0.2, -0.7)), Vec2::NEG_Y);
        assert_eq!(snap(Vec2::new(0.0, 0.0)), Vec2::X);
    }

    #[test]
    fn every_tile_picks_within_range_and_varies() {
        let picks: Vec<usize> = (0..40).map(|k| pick((k, 7), 3)).collect();
        assert!(picks.iter().all(|&p| p < 3));
        assert!((0..3).all(|v| picks.contains(&v)));
    }
}
