//! Thick ice (docs/39-water-engine.md, section 14): in a winter cold
//! enough for long enough, the deep rivers freeze over too, not only the
//! fords. Foot and light horse walk across anywhere; heavy cavalry,
//! monsters and siege engines go round, for it won't bear them, and one
//! that ends up on it breaks it, dropping everyone near into the water.
//! The hole freezes over again. The thaw, or a flood, breaks it all up.

use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::hash::StateHasher;
use crate::nav::{Load, Nav};
use crate::regiments::Regiments;
use crate::rivers::Rivers;
use crate::terrain::Terrain;

/// How cold it must have been for the deep rivers to bear troops: a second
/// of winter counts one, a second of snowfall [`SNOW_COLD`]. About the
/// middle of a short winter with its share of snow.
pub const THICK: u32 = 420;
pub const SNOW_COLD: u32 = 3;
/// How far round a heavy regiment the ice breaks, tiles.
pub const HOLE: i32 = 2;
/// Seconds till a hole has frozen over again.
pub const HOLE_SECONDS: u16 = 60;

/// The deep rivers' ice.
#[derive(Clone, Debug)]
pub struct Ice {
    /// The deep river tiles that can freeze, as `(y, x)`, sorted.
    tiles: Arc<[(i32, i32)]>,
    /// How cold this winter has been so far.
    cold: u32,
    /// Whether it bears troops now.
    thick: bool,
    /// The holes broken in it, as `(y, x)`, sorted, each with the seconds
    /// till it has frozen over.
    holes: Vec<((i32, i32), u16)>,
}

impl Ice {
    /// The deep river of `terrain`'s map, `n` tiles a side, that can
    /// freeze: with no cliff beside it.
    pub(crate) fn new(terrain: &Terrain, nav: &Nav, rivers: &Rivers, n: i32) -> Ice {
        let tiles: Vec<(i32, i32)> = (0..n)
            .flat_map(|y| (0..n).map(move |x| (y, x)))
            .filter(|&(y, x)| {
                rivers.runs_at(x, y) && nav.deep_ground(x, y) && terrain.tile_gentle(x, y)
            })
            .collect();
        Ice {
            tiles: tiles.into(),
            cold: 0,
            thick: false,
            holes: Vec::new(),
        }
    }

    /// Whether the deep rivers bear troops.
    pub fn thick(&self) -> bool {
        self.thick
    }

    /// Whether the ice at tile `(x, y)` bears foot now.
    pub fn bears(&self, x: i32, y: i32) -> bool {
        self.thick && self.freezes(x, y) && self.hole(x, y).is_none()
    }

    /// The deep river tiles that can freeze, as `(x, y)`, row by row.
    pub fn tiles(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.tiles.iter().map(|&(y, x)| (x, y))
    }

    /// Whether `(x, y)` is a tile of deep river that can freeze.
    pub(crate) fn freezes(&self, x: i32, y: i32) -> bool {
        self.tiles.binary_search(&(y, x)).is_ok()
    }

    fn hole(&self, x: i32, y: i32) -> Option<usize> {
        (self.holes).binary_search_by(|h| h.0.cmp(&(y, x))).ok()
    }

    /// Whether a hole is broken in it at tile `(x, y)` now.
    pub fn broken(&self, x: i32, y: i32) -> bool {
        self.hole(x, y).is_some()
    }

    /// The holes broken in it now, as `(x, y)`.
    pub fn holes(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.holes.iter().map(|h| (h.0.1, h.0.0))
    }

    /// The deep river tiles that can freeze, as `(y, x)`, sorted.
    pub(crate) fn frozen(&self) -> &[(i32, i32)] {
        &self.tiles
    }

    /// One second of the winter's cold: in `winter`, with `snow` falling,
    /// the water `still` (no flood). Whether the ice has just come to bear
    /// troops, or just stopped.
    pub(crate) fn second(&mut self, winter: bool, snow: bool, still: bool) -> Option<bool> {
        self.cold = match winter {
            true => self.cold + if snow { SNOW_COLD } else { 1 },
            false => 0,
        };
        let now = still && self.cold >= THICK && !self.tiles.is_empty();
        if now == self.thick {
            return None;
        }
        self.thick = now;
        self.holes.clear();
        Some(now)
    }

    /// The holes one second nearer frozen over: into `closed` go those that
    /// just did, as `(y, x)`.
    pub(crate) fn freeze_holes(&mut self, closed: &mut Vec<(i32, i32)>) {
        self.holes.retain_mut(|h| {
            h.1 = h.1.saturating_sub(1);
            if h.1 == 0 {
                closed.push(h.0);
            }
            h.1 > 0
        });
    }

    /// Break the ice [`HOLE`] tiles round every heavy regiment on it. The
    /// tiles broken, as `(y, x)`, sorted.
    pub(crate) fn crack(&mut self, regs: &Regiments, terrain: &Terrain) -> Vec<(i32, i32)> {
        let mut broken = Vec::new();
        if !self.thick {
            return broken;
        }
        for i in 0..regs.alive.len() {
            if !regs.alive[i] || regs.load(i) == Load::Foot || regs.on_wall[i] {
                continue;
            }
            let p = regs.position[i];
            let (x, y) = (p.x.floor_int(), p.y.floor_int());
            if !self.bears(x, y) || terrain.on_deck(p) {
                continue;
            }
            for ty in y - HOLE..=y + HOLE {
                broken.extend(
                    (x - HOLE..=x + HOLE)
                        .filter(|&tx| self.bears(tx, ty))
                        .map(|tx| (ty, tx)),
                );
            }
        }
        broken.sort_unstable();
        broken.dedup();
        self.holes.extend(broken.iter().map(|&t| (t, HOLE_SECONDS)));
        self.holes.sort_unstable();
        broken
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        if self.cold == 0 {
            return;
        }
        h.u32(self.cold);
        h.u8(u8::from(self.thick));
        for &((y, x), left) in &self.holes {
            h.i32(y);
            h.i32(x);
            h.u16(left);
        }
    }
}
