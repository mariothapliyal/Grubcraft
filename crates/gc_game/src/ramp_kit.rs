//! The siege ramp kits (docs/49, "The ramp kits"): how a drawn ramp is
//! built, a row at a time across its width, from its faction's pieces
//! (Earth Ramp, Bone Ramp, Glass Stair, Resin Ramp) rather than one model
//! per tile. A ramp is laid whole, one structure per tile of its site's
//! band, so the rows come from the site (`gc_sim::ramps`): one piece, as
//! wide as the ramp, stands on each row's middle, and what it shows is
//! worked out from every tile of the row. The same ramp looks the same on
//! every screen and every frame.
//!
//! The pieces keep their authored positions (assets-src/buildings/siege-ramps.ron):
//! 1 tile = 1 unit, a deck 5 wide and 1 deep running along the model's +z,
//! its top 0.30 above the plane, kerbs on the +x side. The game pitches
//! each piece to the slope the map carries under it (`Piece::pitch`).

use crate::bridge_kit::{Piece, side_facing};
use gc_assets::model::Models;
use gc_sim::ramps::RampSetup;
use gc_sim::structures::StructureView;
use glam::Vec2;

/// The kit's models, found by name. `None` from [`RampKit::new`] when any
/// piece is missing, and the ramp is drawn as boxes.
#[derive(Clone, Copy, Debug)]
pub struct RampKit {
    decks: [usize; 2],
    broken: usize,
    burnt: usize,
    footing: usize,
    frame: usize,
    kerb: usize,
    post: usize,
    foot: usize,
    head: usize,
}

/// Below this share of its hit points a deck shows broken planks, and
/// below the second the burnt (cracked, withered) piece, as a bridge's does.
const BROKEN_BELOW: u32 = 50;
const BURNT_BELOW: u32 = 20;

/// A row whose tiles are all at least this far built shows its frame
/// rather than its footing.
const FRAME_FROM: u8 = 50;

/// Every how many rows along the ramp a kerb post stands.
const POST_EVERY: usize = 2;

/// How far the toe sits behind the foot row's middle, and the head ahead
/// of the top row's, in tiles.
const FOOT_BACK: f32 = 1.5;
const HEAD_FORWARD: f32 = 1.25;
/// How long they are along the ramp (the toe 2, the head 1.5), over which
/// each is pitched to the ground it stands on.
const FOOT_LEN: f32 = 2.0;
const HEAD_LEN: f32 = 1.5;

/// A deck's top above the piece's plane (docs/49): each piece is let down
/// by this, so the deck's face is the drawn ground soldiers walk on.
const DECK_TOP: f32 = 0.30;

/// How high the bar over a ramp tile floats above its ground, in tiles: a
/// kerb's top.
pub const BAR_HEIGHT: f32 = 0.8;

/// The name of a kit's fire-damaged deck piece.
fn burnt_name(kit: &str) -> &'static str {
    match kit {
        "Glass Stair" => "Deck Cracked",
        "Resin Ramp" => "Deck Withered",
        _ => "Deck Burnt",
    }
}

impl RampKit {
    /// The kit called `kit` ("Earth Ramp", ...), if the pack has all of it.
    pub fn new(models: &Models<'_>, kit: &str) -> Option<RampKit> {
        let find = |name: &str| models.by_name(&format!("{kit} {name}"));
        Some(RampKit {
            decks: [find("Deck A")?, find("Deck B")?],
            broken: find("Deck Broken")?,
            burnt: find(burnt_name(kit))?,
            footing: find("Footing")?,
            frame: find("Frame")?,
            kerb: find("Kerb")?,
            post: find("Kerb Post")?,
            foot: find("Foot")?,
            head: find("Head")?,
        })
    }
}

/// What the tiles of one row add up to.
#[derive(Clone, Copy, Debug, Default)]
struct Row {
    /// Tiles of the row that stand.
    tiles: u8,
    /// Of them, how many are finished.
    done: u8,
    /// The least built of them, in percent.
    built: u8,
    /// The fewest hit points any of them has, in percent.
    hp: u32,
    /// The tile that draws the row: its middle one if that stands, else
    /// the least of the others.
    drawn_by: Option<(i32, i32)>,
}

/// One ramp site's rows, foot to top.
#[derive(Clone, Debug)]
struct Site {
    /// The way up the ramp, a unit vector.
    dir: Vec2,
    /// The middle tile of each row.
    middles: Vec<(i32, i32)>,
    rows: Vec<Row>,
}

/// The rows of a match's ramps and what each looks like now: [`Self::refresh`]
/// when the sites may have changed, [`Self::begin`] each frame, [`Self::add`]
/// for every ramp tile in sight, then [`Self::pieces`] for each.
#[derive(Clone, Debug, Default)]
pub struct RampRows {
    sites: Vec<RampSetup>,
    layout: Vec<Site>,
    /// Every band tile with its site and row, sorted by tile.
    row_of: Vec<((i32, i32), u8, u16)>,
}

impl RampRows {
    /// Lay out the rows of `sites` (a Siege's ramp sites), unless they are
    /// the ones laid out already.
    pub fn refresh(&mut self, sites: &[RampSetup]) {
        if self.sites == sites {
            return;
        }
        self.sites = sites.to_vec();
        self.layout.clear();
        self.row_of.clear();
        for (k, site) in sites.iter().enumerate() {
            let middles = site.band(1);
            let (foot, top) = (
                crate::from_fx_vec(site.foot_point()),
                crate::from_fx_vec(site.top_point()),
            );
            let dir = (top - foot).normalize_or(Vec2::Y);
            // A tile belongs to the row whose middle is nearest along the
            // ramp (the first on a tie).
            let along = |t: (i32, i32)| Vec2::new(t.0 as f32 + 0.5, t.1 as f32 + 0.5).dot(dir);
            for tile in site.tiles() {
                let a = along(tile);
                let nearest = (0..middles.len()).min_by(|&i, &j| {
                    (along(middles[i]) - a)
                        .abs()
                        .total_cmp(&(along(middles[j]) - a).abs())
                });
                if let Some(row) = nearest {
                    self.row_of.push((tile, k as u8, row as u16));
                }
            }
            self.layout.push(Site {
                dir,
                rows: vec![Row::default(); middles.len()],
                middles,
            });
        }
        self.row_of.sort_unstable();
        self.row_of.dedup_by_key(|r| r.0);
    }

    /// Whether there are ramp sites at all.
    pub fn any(&self) -> bool {
        !self.layout.is_empty()
    }

    /// Forget what the rows looked like, for a new frame.
    pub fn begin(&mut self) {
        for row in self.layout.iter_mut().flat_map(|s| s.rows.iter_mut()) {
            *row = Row {
                built: 100,
                hp: 100,
                ..Row::default()
            };
        }
    }

    fn slot(&self, tile: (i32, i32)) -> Option<(usize, usize)> {
        let i = self.row_of.binary_search_by_key(&tile, |r| r.0).ok()?;
        Some((usize::from(self.row_of[i].1), usize::from(self.row_of[i].2)))
    }

    /// Count ramp tile `s` into its row.
    pub fn add(&mut self, s: &StructureView) {
        let Some((site, row)) = self.slot(s.tile) else {
            return;
        };
        let middle = self.layout[site].middles[row];
        let r = &mut self.layout[site].rows[row];
        r.tiles += 1;
        r.done += u8::from(s.finished());
        r.built = r.built.min(s.built_percent);
        r.hp = r.hp.min(s.hp * 100 / s.max_hp.max(1));
        r.drawn_by = match r.drawn_by {
            Some(t) if t == middle || (s.tile != middle && t < s.tile) => Some(t),
            _ => Some(s.tile),
        };
    }
}

impl RampKit {
    /// The pieces that dress `s`'s row, added to `out`, if `s` is the tile
    /// that draws it (the rest of the row's tiles add nothing). `ground` is
    /// the height the game draws at a point.
    pub fn pieces(
        &self,
        rows: &RampRows,
        s: &StructureView,
        ground: &dyn Fn(Vec2) -> f32,
        out: &mut Vec<Piece>,
    ) {
        let Some((k, i)) = rows.slot(s.tile) else {
            return;
        };
        let site = &rows.layout[k];
        let row = &site.rows[i];
        if row.drawn_by != Some(s.tile) {
            return;
        }
        let dir = site.dir;
        let (x, y) = site.middles[i];
        let centre = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
        // A piece lies along the ground under it, pitched about its middle
        // (`len` tiles long), and the other way round if it is turned to
        // face down the ramp (a kerb on one side).
        let mut put = |model: usize, at: Vec2, facing: Vec2, len: f32| {
            let half = dir * (len / 2.0);
            let slope = (ground(at + half) - ground(at - half)).atan2(len);
            out.push(Piece {
                model,
                at,
                facing,
                lift: -DECK_TOP,
                pitch: if facing.dot(dir) < 0.0 { -slope } else { slope },
            });
        };
        if row.done < row.tiles {
            let model = if row.built < FRAME_FROM {
                self.footing
            } else {
                self.frame
            };
            put(model, centre, dir, 1.0);
            return;
        }
        let deck = if row.hp < BURNT_BELOW {
            self.burnt
        } else if row.hp < BROKEN_BELOW {
            self.broken
        } else {
            self.decks[pick(site.middles[i], self.decks.len())]
        };
        put(deck, centre, dir, 1.0);
        // A kerb on each side (one piece, turned half a turn for the other
        // side) and a post by it on every second row.
        let across = Vec2::new(-dir.y, dir.x);
        for out_of in [across, -across] {
            let facing = side_facing(out_of);
            put(self.kerb, centre, facing, 1.0);
            if i % POST_EVERY == 0 {
                put(self.post, centre, facing, 1.0);
            }
        }
        if i == 0 {
            put(self.foot, centre - dir * FOOT_BACK, dir, FOOT_LEN);
        }
        if i + 1 == site.rows.len() {
            put(self.head, centre + dir * HEAD_FORWARD, dir, HEAD_LEN);
        }
    }
}

/// A number below `n` that tile `tile` always gets.
fn pick(tile: (i32, i32), n: usize) -> usize {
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
    use gc_sim::structures::StructureHandle;

    fn kit() -> RampKit {
        RampKit {
            decks: [1, 2],
            broken: 3,
            burnt: 4,
            footing: 5,
            frame: 6,
            kerb: 7,
            post: 8,
            foot: 9,
            head: 10,
        }
    }

    fn view(tile: (i32, i32), built: u8, hp: u32) -> StructureView {
        StructureView {
            handle: StructureHandle {
                index: (tile.0 * 100 + tile.1) as u32,
                generation: 0,
            },
            owner: 0,
            building: 0,
            tile,
            width: 1,
            depth: 1,
            turn: 0,
            hp,
            max_hp: 100,
            built_percent: built,
            upgrading: None,
            growing: false,
            seen: 1,
            gate: None,
            open: false,
            line: None,
            drawing: None,
        }
    }

    /// A 5 x 9 ramp straight up the map (+y) with a mix of states: how
    /// each row is dressed, and that only one deck stands on a row.
    #[test]
    fn a_ramp_row_is_dressed_by_its_least_built_tile() {
        let site = RampSetup {
            foot: (10, 2),
            top: (10, 10),
        };
        let mut rows = RampRows::default();
        rows.refresh(&[site]);
        assert!(rows.any());
        let tiles = site.tiles();
        assert_eq!(tiles.len(), 45);
        let state = |t: (i32, i32)| -> (u8, u32) {
            match t.1 - 2 {
                // One tile just begun in an otherwise half-built row.
                4 if t.0 == 8 => (10, 100),
                4 => (60, 100),
                5 => (70, 100),
                6 => (0, 100),
                // One hurt tile in a finished row, one nearly dead.
                3 if t.0 == 12 => (100, 40),
                7 if t.0 == 9 => (100, 10),
                _ => (100, 100),
            }
        };
        let views: Vec<StructureView> = tiles
            .iter()
            .map(|&t| {
                let (built, hp) = state(t);
                view(t, built, hp)
            })
            .collect();
        rows.begin();
        for s in &views {
            rows.add(s);
        }
        // One level piece per tile of ground a tile climbs.
        let ground = |p: Vec2| p.y;
        let mut by_row: Vec<Vec<Piece>> = vec![Vec::new(); 9];
        for s in &views {
            let mut out = Vec::new();
            kit().pieces(&rows, s, &ground, &mut out);
            by_row[(s.tile.1 - 2) as usize].extend(out);
        }
        let decks = [1, 2, 3, 4];
        for (y, pieces) in by_row.iter().enumerate() {
            let decked = pieces.iter().filter(|p| decks.contains(&p.model)).count();
            let bare = pieces.iter().filter(|p| [5, 6].contains(&p.model)).count();
            let looks: Vec<usize> = pieces.iter().map(|p| p.model).collect();
            match y {
                4 | 6 => assert_eq!((decked, bare, looks[0]), (0, 1, 5), "row {y}: footing"),
                5 => assert_eq!((decked, bare, looks[0]), (0, 1, 6), "row {y}: frame"),
                _ => {
                    assert_eq!((decked, bare), (1, 0), "row {y}: one deck");
                    // Kerbs on both sides, a post by each on every second row.
                    let kerbs = pieces.iter().filter(|p| p.model == 7).count();
                    let posts = pieces.iter().filter(|p| p.model == 8).count();
                    assert_eq!(
                        (kerbs, posts),
                        (2, if y % 2 == 0 { 2 } else { 0 }),
                        "row {y}"
                    );
                }
            }
            let deck = pieces.iter().find(|p| decks.contains(&p.model));
            match y {
                3 => assert_eq!(deck.map(|p| p.model), Some(3), "hurt: broken"),
                7 => assert_eq!(deck.map(|p| p.model), Some(4), "nearly dead: burnt"),
                0..=2 | 8 => assert!([1, 2].contains(&deck.unwrap().model)),
                _ => {}
            }
            // The toe at the foot row and the head at the top row.
            assert_eq!(pieces.iter().any(|p| p.model == 9), y == 0, "foot, row {y}");
            assert_eq!(
                pieces.iter().any(|p| p.model == 10),
                y == 8,
                "head, row {y}"
            );
        }
        // Every piece faces up the ramp (+y) or, for the far kerb, down
        // it, and lies at 45 degrees along ground that climbs a tile a tile.
        for p in by_row.concat() {
            let up = p.facing.dot(Vec2::Y);
            assert!((up.abs() - 1.0).abs() < 1e-4, "{p:?}");
            assert!(
                (p.pitch.abs() - std::f32::consts::FRAC_PI_4).abs() < 1e-4,
                "{p:?}"
            );
            assert_eq!(p.pitch > 0.0, up > 0.0, "{p:?}");
        }
        // The same ramp the same way next time.
        let again = |s: &StructureView| {
            let mut out = Vec::new();
            kit().pieces(&rows, s, &ground, &mut out);
            out
        };
        assert_eq!(again(&views[0]), again(&views[0]));
    }

    /// The pack has all four kits.
    #[test]
    fn every_faction_has_its_ramp_kit() {
        let models = crate::models::load().expect("model pack");
        for name in ["Earth Ramp", "Bone Ramp", "Glass Stair", "Resin Ramp"] {
            assert!(RampKit::new(&models, name).is_some(), "{name}");
        }
    }
}
