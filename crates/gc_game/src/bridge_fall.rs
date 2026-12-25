//! A bridge coming down: what a fallen tile took with it (its planks, rail,
//! piers and any arch over it; see [`crate::bridge_span`]) drops from where
//! it was, splashes into the river and sinks to the bed, or goes over on the
//! bank. The drawing alone: the way across is shut the moment the tile falls.

use gc_render::SoldierInstance;
use glam::{Vec2, Vec3};

use crate::bridge_kit::Piece;
use crate::puppets::mix;

/// Pull of the ground, in half tiles a second a second: a little slower than
/// on Earth, for the weight of it.
const PULL: f32 = 3.5;
/// The last piece lets go this long after the first, in seconds.
const LETS_GO: f32 = 0.7;
/// How fast one sinks under water, in tiles a second.
const SINKS: f32 = 0.8;
/// How long one lies where it came to rest, and then takes to go, in seconds.
const LIES: f32 = 9.0;
const GOES: f32 = 4.0;
/// How far into the river's bed a piece settles, in tiles: a shallow river
/// would else show a raft of planks that looks like a way across.
const SETTLES: f32 = 0.4;
/// Pieces drawn coming down at most: the oldest go first.
pub const MOST: usize = 600;
/// A piece at least this tall for its breadth goes right over.
const TALL: f32 = 0.7;

/// One piece on its way down. Its `lift` is its height on the map.
#[derive(Clone, Copy, Debug)]
pub struct Down {
    piece: Piece,
    colour: [u8; 3],
    /// When it lets go, in the siege's time.
    from: f32,
    /// What it comes to rest on, and the water's surface where there is water.
    bed: f32,
    water: Option<f32>,
    /// How far it tips over by the end, in radians, and which way: the third
    /// and fourth bytes of `SoldierInstance::flags`.
    over: f32,
    way: u8,
    splashed: bool,
}

/// The pieces coming down, and those lying where they fell.
#[derive(Debug, Default)]
pub struct Falling(Vec<Down>);

impl Falling {
    /// `piece`, `tall` tiles high, of the bridge of colour `colour`, lets go
    /// about `now`; `bed` and `water` are the heights under it.
    pub fn drop(
        &mut self,
        piece: Piece,
        tall: f32,
        colour: [u8; 3],
        now: f32,
        bed: f32,
        water: f32,
    ) {
        if self.0.len() >= MOST {
            self.0.remove(0);
        }
        let seed = piece.at.x.to_bits() ^ piece.at.y.to_bits().rotate_left(13);
        let wet = water > bed + 0.1;
        let r = |salt| mix(seed, piece.model as u32, 0, salt);
        self.0.push(Down {
            piece: Piece {
                // Bent about its own middle now, not the bridge's.
                bend: piece.bend.map(|b| gc_render::Bend { aside: 0.0, ..b }),
                ..piece
            },
            colour,
            from: now + LETS_GO * r(1),
            bed: if wet { bed - SETTLES } else { bed },
            water: wet.then_some(water),
            over: if tall > TALL {
                1.15 + 0.3 * r(2)
            } else {
                // (A long one's end would stand far out of the water.)
                (0.12 + 0.5 * r(2)) / piece.bend.map_or(1.0, |b| b.long.max(1.0))
            },
            way: (r(3) * 256.0) as u8,
            splashed: false,
        });
    }

    /// Step to `now`: every piece that has just gone into the water is handed
    /// to `splash`, and those long down are forgotten.
    pub fn advance(&mut self, now: f32, mut splash: impl FnMut(Vec3)) {
        self.0.retain_mut(|d| {
            if let Some(water) = d.water
                && !d.splashed
                && now > d.from
                && d.height(now) < water
            {
                d.splashed = true;
                splash(Vec3::new(d.piece.at.x, water, d.piece.at.y));
            }
            now - d.from < d.lands() + LIES + GOES
        });
    }

    pub fn iter(&self) -> impl Iterator<Item = &Down> {
        self.0.iter()
    }
}

impl Down {
    pub fn piece(&self) -> &Piece {
        &self.piece
    }

    /// Seconds from letting go to the water, or the ground where it is dry.
    fn drops(&self) -> f32 {
        let to = self.water.unwrap_or(self.bed);
        ((self.piece.lift - to).max(0.0) / PULL).sqrt()
    }

    /// Seconds from letting go to where it comes to rest.
    fn lands(&self) -> f32 {
        let deep = self
            .water
            .map_or(0.0, |w| w.min(self.piece.lift) - self.bed);
        self.drops() + deep.max(0.0) / SINKS
    }

    /// How high it is at `now`.
    pub fn height(&self, now: f32) -> f32 {
        let t = (now - self.from).max(0.0);
        let (drops, lands) = (self.drops(), self.lands());
        let air = self.piece.lift - PULL * t.min(drops).powi(2);
        let sunk = SINKS * (t.min(lands) - drops).max(0.0);
        let gone = ((t - lands - LIES) / GOES).clamp(0.0, 1.0);
        air - sunk - 1.5 * gone
    }

    /// `figure`, its model at rest, where it is at `now`, over ground drawn
    /// as `ground` has it.
    pub fn put(&self, figure: &mut SoldierInstance, now: f32, ground: impl Fn(Vec2) -> f32) {
        let t = (now - self.from).max(0.0);
        let over = self.over * (t / 1.1).min(1.0).powi(2);
        figure.pos = self.piece.at.to_array();
        figure.facing = self.piece.facing.to_array();
        figure.lift = self.height(now) - ground(self.piece.at);
        figure.flags[2] = gc_render::pitch_bytes(over)[0];
        figure.flags[3] = self.way;
        let [r, g, b] = self.colour;
        figure.color = [r, g, b, gc_render::TONE_NEUTRAL];
        if let Some(bend) = self.piece.bend {
            bend.put(figure);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck(lift: f32) -> Piece {
        Piece {
            model: 3,
            at: Vec2::new(10.5, 8.5),
            facing: Vec2::Y,
            lift,
            pitch: 0.0,
            bend: Some(gc_render::Bend::default()),
        }
    }

    #[test]
    fn a_piece_drops_splashes_once_and_lies_on_the_bed_till_it_goes() {
        let mut falling = Falling::default();
        falling.drop(deck(2.5), 0.2, [1, 2, 3], 0.0, 0.2, 1.0);
        let (mut splashes, mut last) = (0, 2.5);
        for k in 0..100 {
            let now = k as f32 * 0.05;
            falling.advance(now, |at| {
                assert_eq!(at.y, 1.0);
                splashes += 1;
            });
            let y = falling.0[0].height(now);
            assert!(y <= last + 1e-5 && last - y < 0.4, "{last} to {y}");
            last = y;
        }
        assert_eq!(splashes, 1);
        assert!((last - 0.2 + SETTLES).abs() < 1e-3, "on the bed: {last}");
        falling.advance(60.0, |_| panic!("again"));
        assert_eq!(falling.0.len(), 0);
    }

    #[test]
    fn one_on_the_bank_goes_over_where_it_stands() {
        let mut falling = Falling::default();
        falling.drop(deck(1.0), 2.0, [1, 2, 3], 0.0, 1.0, f32::MIN);
        falling.advance(5.0, |_| panic!("on dry land"));
        let mut figure = SoldierInstance::default();
        falling.0[0].put(&mut figure, 5.0, |_| 1.0);
        assert!(figure.lift.abs() < 1e-5);
        assert!(figure.flags[2] > 180, "lies: {}", figure.flags[2]);
    }

    #[test]
    fn a_long_bridge_down_at_once_is_not_drawn_without_end() {
        let mut falling = Falling::default();
        for _ in 0..MOST + 50 {
            falling.drop(deck(1.0), 0.2, [0; 3], 0.0, 0.0, 0.5);
        }
        assert_eq!(falling.0.len(), MOST);
    }
}
