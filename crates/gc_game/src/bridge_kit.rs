//! The bridge kits: what a bridge is built from. Each faction has one, named
//! alike: planked deck, stringers under its edges, rails, posts and lantern
//! posts along them, an abutment on the banks and piers in the water, whose
//! look follows the bridge's level (plain, braced, then founded in stone,
//! with cutwaters). A pylon stands either side of each end, grander on the
//! best bridges, over a threshold worn into the bank; from level 2 arches
//! run between the piers and an ornament crowns the middle.
//!
//! The pieces are straight, 1 tile = 1 unit: deck tiles 1 x 1 running along
//! the model's +z, rails and posts on its +x side, piers 1 tile wide with a
//! cutwater pointing +x, the deck's top at `buildings::DECK_TOP`.
//! [`crate::bridge_span`] says where a bridge runs and how it arches; here
//! the pieces are chosen and bent along it ([`gc_render::Bend`]).

use gc_assets::model::{Models, NAME_BYTES};
use gc_render::Bend;
use glam::Vec2;

use crate::bridge_span::{TileState, Wear};

/// The kits' names, by [`gc_data::Faction`].
pub const KITS: [&str; 4] = ["Bridge", "Chitin Span", "Glass Span", "Bone Causeway"];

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
    landmarks: Landmarks,
}

/// What makes a bridge a landmark. A pack without one of these leaves it
/// out.
#[derive(Clone, Copy, Debug)]
struct Landmarks {
    /// Either side of each end, by level (1 to 3).
    heads: [Option<usize>; 3],
    /// Outside the rail at the middle of the span.
    crown: Option<usize>,
    /// A bay between two rows of piers, under a deck's edge.
    arch: Option<usize>,
    /// The threshold past an end, one lane of it.
    apron: Option<usize>,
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

    /// The tile past its +z end, running down to `far`, the floor's height
    /// at its end.
    fn beyond(self, far: f32) -> Stretch {
        let half = self.facing * (self.long / 2.0);
        Stretch {
            at: self.at + half,
            high: [self.high[1], far],
            climb: [0.0; 2],
            ..self
        }
    }

    /// `model` laid along it, `aside` tiles left of the middle line (where
    /// it stands: the renderer tells like pieces apart by their place). Its
    /// `lift` is the height it stands at.
    fn piece(&self, model: usize, aside: f32, deep: f32) -> Piece {
        let lift = (self.high[0] + self.high[1]) / 2.0;
        Piece {
            model,
            at: self.at + left_of(self.facing) * aside,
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
    /// The bridge from the joint before one length to that before another,
    /// and a level tile of it across the joint before length `j`.
    pub stretch: &'a dyn Fn(usize, usize) -> Stretch,
    pub joint: &'a dyn Fn(usize) -> Stretch,
    /// The height of the ground, or of another bridge's deck, at a point.
    pub ground: &'a dyn Fn(Vec2) -> f32,
    /// Whether another bridge's deck is at a point, about as high as this
    /// one's `floor`: there is no rail between them.
    pub joins: &'a dyn Fn(Vec2, f32) -> bool,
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

/// How far below the floor's height an arch springs, how high an apron's
/// far end is on its model, and the most the ground may step up or down
/// from the deck's end for it.
const ARCH_REACH: f32 = 1.0;
const APRON_END: f32 = 0.18;
const APRON_STEP: f32 = 0.4;

/// Bridges of at least this many lengths are crowned.
const CROWNED: usize = 6;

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
        // A longer kit name is cut short in its pack to fit its piece's.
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
        let (post, tower) = (find("Head Post"), find("Head Tower"));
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
            landmarks: Landmarks {
                heads: [post, post, tower.or(post)],
                crown: find("Crown"),
                arch: find("Arch"),
                apron: find("Apron"),
            },
        })
    }
}

#[cfg(test)]
impl BridgeKit {
    /// Everything that stands along a deck's edges, on the outer lanes' +x
    /// side: what the clearance check holds the way across against.
    pub fn along_the_edges(&self) -> Vec<usize> {
        let marks = &self.landmarks;
        ([self.rope, self.rail, self.post, self.lantern].into_iter())
            .chain(marks.heads.into_iter().chain([marks.crown]).flatten())
            .collect()
    }
}

impl Whole<'_> {
    /// How many lanes wide it is.
    fn lanes(&self) -> usize {
        self.cells.first().map_or(0, Vec::len)
    }

    /// The outer lanes' place aside of the middle line.
    fn edge(&self) -> f32 {
        (self.lanes() as f32 - 1.0) / 2.0
    }

    /// The outer lane on each side of `on`, a stretch of it, and `on` walked
    /// so that side is its left.
    fn edges(&self, on: Stretch) -> [(usize, Stretch); 2] {
        [(self.lanes().saturating_sub(1), on), (0, on.back())]
    }

    /// Every piece of the bridge, each given with the tile it stands for.
    /// A tile going up shows what is under its deck, then the rest once
    /// finished.
    pub fn lay(&self, put: &mut dyn FnMut((i32, i32), Piece)) {
        let edge = self.edge();
        // The lanes' places left of the middle line.
        let aside = |lane: usize| lane as f32 - edge;
        for (k, row) in self.cells.iter().enumerate() {
            let on = (self.stretch)(k, k + 1);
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
            for (lane, on) in self.edges(on) {
                let Some(cell) = row[lane].filter(|c| c.state.finished) else {
                    continue;
                };
                let rail = if cell.level == 1 {
                    cell.kit.rope
                } else {
                    cell.kit.rail
                };
                put(cell.tile, on.piece(cell.kit.stringer, edge + 0.34, 1.0));
                let beside = on.at + left_of(on.facing) * (edge + 1.0);
                if !(self.joins)(beside, floor) {
                    put(cell.tile, on.piece(rail, edge, 1.0));
                }
            }
        }
        let piered = self.pier_rows();
        self.lay_joints(&piered, put);
        self.lay_arches(&piered, put);
        self.lay_aprons(put);
    }

    /// The joints a row of piers stands under.
    fn pier_rows(&self) -> Vec<usize> {
        let n = self.cells.len() as f32;
        let rows = ((n / PIER_EVERY).round() as usize).max(2);
        (1..rows)
            .map(|r| (r as f32 * n / rows as f32).round() as usize)
            .collect()
    }

    /// The finished cell of `lane` nearest the end `j` (a joint) of the
    /// bridge, if that is up.
    fn at_end(&self, j: usize, lane: usize) -> Option<&Cell> {
        let row = self.cells.get(j.min(self.cells.len().checked_sub(1)?))?;
        row[lane].as_ref().filter(|c| c.state.finished)
    }

    /// Arches under both edges, from level 2, between the rows of piers and
    /// the banks: each while every length over it stands.
    fn lay_arches(&self, piered: &[usize], put: &mut dyn FnMut((i32, i32), Piece)) {
        let edge = self.edge();
        let n = self.cells.len();
        let rows: Vec<usize> = [0]
            .into_iter()
            .chain(piered.iter().copied())
            .chain([n])
            .collect();
        for bay in rows.windows(2) {
            let [from, to] = [bay[0], bay[1]];
            if from == to {
                continue;
            }
            let on = (self.stretch)(from, to);
            for (lane, on) in self.edges(on) {
                let cells: Option<Vec<&Cell>> = (self.cells[from..to].iter())
                    .map(|row| {
                        row[lane]
                            .as_ref()
                            .filter(|c| c.state.finished && c.level >= 2)
                    })
                    .collect();
                let Some(cells) = cells else { continue };
                let middle = cells[cells.len() / 2];
                let Some(arch) = middle.kit.landmarks.arch else {
                    continue;
                };
                let bed = cells.iter().map(|c| c.bed).fold(f32::MAX, f32::min);
                let depth = on.high[0].max(on.high[1]) - bed;
                if depth >= PIERED {
                    put(middle.tile, on.piece(arch, edge, depth / ARCH_REACH));
                }
            }
        }
    }

    /// The thresholds past both ends, down to the ground there.
    fn lay_aprons(&self, put: &mut dyn FnMut((i32, i32), Piece)) {
        let n = self.cells.len();
        for (j, out) in [(0, (self.joint)(0).back()), (n, (self.joint)(n))] {
            for lane in 0..self.lanes() {
                let Some(cell) = self.at_end(j, lane) else {
                    continue;
                };
                let Some(apron) = cell.kit.landmarks.apron else {
                    continue;
                };
                // Walked the other way, the lanes run the other way too.
                let left = lane as f32 - self.edge();
                let aside = if j == 0 { -left } else { left };
                let side = left_of(out.facing);
                let ground = (self.ground)(out.at + out.facing + side * aside) - APRON_END;
                let floor = out.high[1];
                let far = ground.clamp(floor - APRON_STEP, floor + APRON_STEP);
                put(cell.tile, out.beyond(far).piece(apron, aside, 1.0));
            }
        }
    }

    /// What stands at the joints between lengths: posts at each, a row of
    /// piers at some.
    fn lay_joints(&self, piered: &[usize], put: &mut dyn FnMut((i32, i32), Piece)) {
        let n = self.cells.len();
        let edge = self.edge();
        // A cell of `lane` touching joint `j`, the one behind it first.
        let beside = |j: usize, lane: usize| {
            let at = |k: usize| self.cells.get(k).and_then(|row| row[lane]);
            j.checked_sub(1).and_then(at).into_iter().chain(at(j))
        };
        for j in 0..=n {
            let on = (self.joint)(j);
            for (lane, on) in self.edges(on) {
                let Some(cell) = beside(j, lane).find(|c| c.state.finished) else {
                    continue;
                };
                // Two bridges open to each other have none between them.
                let beside = on.at + left_of(on.facing) * (edge + 1.0);
                if [-0.5, 0.5]
                    .iter()
                    .all(|k| (self.joins)(beside + on.facing * *k, on.high[0]))
                {
                    continue;
                }
                let end = j == 0 || j == n;
                let level = usize::from(cell.level.clamp(1, 3));
                let marks = &cell.kit.landmarks;
                let head = marks.heads[level - 1].filter(|_| end);
                let crowned = level >= 2 && n >= CROWNED && j == n / 2;
                // Without a head the ends carry lanterns, and from level 2
                // posts between do.
                let lit = level >= 2 && j.min(n - j).is_multiple_of(LANTERN_EVERY);
                let post = if end || lit {
                    cell.kit.lantern
                } else {
                    cell.kit.post
                };
                let stands = (head.or(marks.crown.filter(|_| crowned))).unwrap_or(post);
                put(cell.tile, on.piece(stands, edge, 1.0));
            }
            if !piered.contains(&j) {
                continue;
            }
            for lane in 0..self.lanes() {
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
                for (_, on) in self.edges(on).into_iter().filter(|e| e.0 == lane) {
                    put(cell.tile, on.piece(prow, edge + 0.5, deep));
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

/// The way to the left of `way`: a model's +x when it faces `way`.
pub fn left_of(way: Vec2) -> Vec2 {
    Vec2::new(way.y, -way.x)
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
pub(crate) mod tests {
    use super::*;

    const HEAD: usize = 20;
    const TOWER: usize = 21;
    const CROWN: usize = 22;
    pub const ARCH: usize = 23;
    const APRON: usize = 24;

    pub fn kit() -> BridgeKit {
        BridgeKit {
            decks: [0, 1, 2],
            broken: 3,
            burnt: 4,
            stringer: 5,
            post: 6,
            rail: 7,
            rope: 8,
            lantern: 9,
            abutment: 10,
            piers: [[11; 3]; 3],
            cutwaters: [12; 3],
            landmarks: Landmarks {
                heads: [Some(HEAD), Some(HEAD), Some(TOWER)],
                crown: Some(CROWN),
                arch: Some(ARCH),
                apron: Some(APRON),
            },
        }
    }

    /// A straight bridge of `level`, 9 long and 3 wide along +x over a bed
    /// a tile down, without the tiles `gone`: its pieces.
    fn laid(level: u8, gone: &[(i32, i32)]) -> Vec<((i32, i32), Piece)> {
        let cells: Vec<Vec<Option<Cell>>> = (0..9)
            .map(|x| {
                (0..3)
                    .map(|y| {
                        (!gone.contains(&(x, y))).then_some(Cell {
                            tile: (x, y),
                            state: TileState {
                                building: 0,
                                finished: true,
                                wear: Wear::Whole,
                            },
                            kit: kit(),
                            level,
                            bed: if x == 0 || x == 8 { 0.95 } else { 0.0 },
                        })
                    })
                    .collect()
            })
            .collect();
        let stretch = |from: usize, to: usize| Stretch {
            at: Vec2::new((from + to) as f32 / 2.0, 1.5),
            facing: Vec2::X,
            long: (to - from) as f32,
            high: [1.0; 2],
            turn: [0.0; 2],
            climb: [0.0; 2],
        };
        let joint = |j: usize| Stretch {
            at: Vec2::new(j as f32, 1.5),
            long: 1.0,
            ..stretch(0, 1)
        };
        let mut out = Vec::new();
        Whole {
            cells: &cells,
            stretch: &stretch,
            joint: &joint,
            ground: &|_| 1.3,
            joins: &|_, _| false,
        }
        .lay(&mut |tile, piece| out.push((tile, piece)));
        out
    }

    fn count(pieces: &[((i32, i32), Piece)], model: usize) -> usize {
        pieces.iter().filter(|p| p.1.model == model).count()
    }

    #[test]
    fn every_bridge_has_heads_and_better_ones_arches_and_a_crown() {
        let [plain, braced, stone] = [1, 2, 3].map(|level| laid(level, &[]));
        for (pieces, marks) in [
            (&plain, [4, 0, 0, 0, 6]),
            (&braced, [4, 0, 2, 6, 6]),
            (&stone, [0, 4, 2, 6, 6]),
        ] {
            let has = [HEAD, TOWER, CROWN, ARCH, APRON].map(|m| count(pieces, m));
            assert_eq!(has, marks);
        }
    }

    #[test]
    fn a_gap_takes_the_arch_over_it_and_its_end_takes_the_head() {
        let gap = laid(2, &[(4, 0)]);
        assert_eq!(count(&gap, ARCH), 5);
        let end = laid(2, &[(0, 0)]);
        assert_eq!((count(&end, HEAD), count(&end, APRON)), (3, 5));
    }

    #[test]
    fn thresholds_run_out_from_both_ends_one_a_lane() {
        let pieces = laid(1, &[]);
        let mut places: Vec<(f32, f32)> = (pieces.iter())
            .filter(|p| p.1.model == APRON)
            .map(|(tile, p)| {
                let at = p.at;
                // Each stands for the end tile of its own lane.
                assert_eq!(tile.1 as f32 + 0.5, 3.0 - at.y);
                (at.x, at.y)
            })
            .collect();
        places.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let ends = [-0.5, 9.5].map(|x| [0.5, 1.5, 2.5].map(|y| (x, y)));
        assert_eq!(places, ends.concat());
    }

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
