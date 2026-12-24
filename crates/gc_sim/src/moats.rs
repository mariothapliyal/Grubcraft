//! Channels and moats (docs/39-water-engine.md, section 13): a **channel**
//! ([`Role::Channel`]) is drawn like a wall, a tile at a time, and dug by
//! workers. A finished tile **fills** once water reaches it: from a river or
//! a lake beside it, or from a full channel tile beside it (corner to
//! corner too, whoever dug it). Nobody walks through a full one, so no ladder, ram or
//! siege tower gets to the wall behind it.
//!
//! An attacker gets over by:
//!
//! - **filling it in**: striking a channel tile until its hit points are
//!   gone leaves firm ground there, and cuts off whatever was fed through
//!   it;
//! - **draining it**: a dam up the river that drops the water
//!   [`DRY_LOW`] or more at every place it is fed empties it;
//! - **waiting for the winter**: while the rivers are frozen, it bears
//!   anyone.
//!
//! An empty channel is walked through.
//!
//! **The gate's own crossing**: channel tiles in front of (or behind) a gate
//! of the digger's side, [`CROSSING_SIDE`] tiles to either side of its way
//! and [`CROSSING_REACH`] out, are never opened to the air: the water runs
//! under a causeway there, and everyone walks over it. Once covered, a tile
//! stays covered, whatever becomes of the gate, so a storming army comes in
//! by it once the gate is down.

use alloc::vec::Vec;

use crate::flood::Flood;
use crate::nav::Nav;
use crate::regiments::Regiments;
use crate::structures::{Role, Structures};
use crate::terrain::{HEIGHT_UNITS, Terrain};
use crate::{TICKS_PER_SECOND, World};
use gc_fixed::FxVec2;

/// Bits of [`Structures::moat`]: the tile is full of water; a causeway
/// covers it.
pub(crate) const WET: u8 = 1;
pub(crate) const COVERED: u8 = 2;

/// How far a dam must drop the river beside a channel for none of it to run
/// in, height units: half a tile.
pub const DRY_LOW: u16 = (HEIGHT_UNITS / 2) as u16;
/// How far to either side of a gate, and how far out from it, its own
/// crossing covers a channel, tiles.
pub const CROSSING_SIDE: i32 = 1;
pub const CROSSING_REACH: i32 = 10;

/// The tiles water runs in from: corner to corner too, as a line drawn
/// aslant steps ([`crate::drawn::DrawnPath::wall_tiles`]).
const BESIDE: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

impl Structures {
    /// Whether building slot `i` is an open channel full of water.
    pub(crate) fn full(&self, i: usize) -> bool {
        self.moat[i] == WET
    }

    /// Whether any channel holds water.
    pub(crate) fn moated(&self) -> bool {
        (self.walked_tiles.iter()).any(|&(_, s)| self.moat[s as usize] & WET != 0)
    }

    /// The finished channel tile at `tile`, if any.
    pub(crate) fn channel_at(&self, tile: (i32, i32)) -> Option<usize> {
        let at = self.walked_tiles.partition_point(|&(t, _)| t < tile);
        let &(t, s) = self.walked_tiles.get(at)?;
        let s = s as usize;
        (t == tile && self.stats_of(s).is_channel() && self.finished(s)).then_some(s)
    }

    /// Whether channel slot `i` lies in the crossing of a gate of its
    /// side's.
    fn in_crossing(&self, i: usize) -> bool {
        let [x, y, _, _] = self.footprint(i);
        self.standing().any(|g| {
            if !self.is_gate(g) || !self.shares(self.owner_of(g), self.owner_of(i)) {
                return false;
            }
            let [gx, gy, w, d] = self.footprint(g);
            // A gate's way runs across its shorter side.
            let (side, out) = (CROSSING_SIDE, CROSSING_REACH);
            let (sx, sy) = if w < d { (out, side) } else { (side, out) };
            (gx - sx..gx + w + sx).contains(&x) && (gy - sy..gy + d + sy).contains(&y)
        })
    }

    /// Bring every channel to the water: `fed` says whether open water a
    /// channel would fill from stands on a tile, and `frozen` whether it is
    /// ice.
    fn fill(
        &mut self,
        fed: impl Fn(i32, i32) -> bool,
        frozen: bool,
        nav: &mut Nav,
        regs: &Regiments,
    ) {
        let slots: Vec<usize> = (self.walked_tiles.iter())
            .map(|&(_, s)| s as usize)
            .filter(|&s| self.stats_of(s).is_channel() && self.finished(s))
            .collect();
        if slots.is_empty() {
            return;
        }
        let mut wet: Vec<bool> = alloc::vec![false; self.moat.len()];
        let mut queue: Vec<usize> = Vec::new();
        if !frozen {
            for &s in &slots {
                let [x, y, _, _] = self.footprint(s);
                if BESIDE.iter().any(|&(dx, dy)| fed(x + dx, y + dy)) {
                    wet[s] = true;
                    queue.push(s);
                }
            }
        }
        while let Some(s) = queue.pop() {
            let [x, y, _, _] = self.footprint(s);
            for (dx, dy) in BESIDE {
                if let Some(t) = self.channel_at((x + dx, y + dy)).filter(|&t| !wet[t]) {
                    wet[t] = true;
                    queue.push(t);
                }
            }
        }
        let (mut shut, mut open) = (Vec::new(), Vec::new());
        for &s in &slots {
            let covered = self.moat[s] & COVERED != 0 || self.in_crossing(s);
            let now = u8::from(wet[s]) * WET | u8::from(covered) * COVERED;
            let was = self.full(s);
            self.moat[s] = now;
            let foot = self.footprint(s);
            match (was, self.full(s)) {
                (false, true) => shut.push(foot),
                (true, false) => open.push(foot),
                _ => {}
            }
        }
        for (feet, on) in [(open, false), (shut, true)] {
            if !feet.is_empty() {
                nav.set_built_all(&feet, on, regs);
            }
        }
    }
}

impl World {
    /// Once a second: the channels fill and run dry with the water beside
    /// them.
    pub(crate) fn fill_moats(&mut self) {
        if !self.tick.is_multiple_of(TICKS_PER_SECOND) {
            return;
        }
        let Some(c) = self.conquest.as_mut() else {
            return;
        };
        let (flood, terrain) = (&self.flood, &self.terrain);
        c.structures.fill(
            |x, y| feeds(flood, terrain, x, y),
            terrain.frozen(),
            &mut self.nav,
            &self.regiments,
        );
    }

    /// Whether `p` is on an open channel full of water.
    pub(crate) fn moat_at(&self, p: FxVec2) -> bool {
        let tile = (p.x.floor_int(), p.y.floor_int());
        (self.conquest.as_ref())
            .and_then(|c| c.structures.channel_at(tile).map(|i| c.structures.full(i)))
            .unwrap_or(false)
    }

    /// Whether a channel dug at tile `(x, y)` would fill from the water
    /// beside it now.
    pub fn channel_fed(&self, x: i32, y: i32) -> bool {
        (BESIDE.iter()).any(|&(dx, dy)| feeds(&self.flood, &self.terrain, x + dx, y + dy))
    }

    /// The channel tiles dug, as `(x, y)`, each with whether it is full of
    /// water and whether a gate's causeway covers it.
    pub fn channels(&self) -> impl Iterator<Item = ((i32, i32), bool, bool)> + '_ {
        let s = self.conquest.as_ref().map(|c| &c.structures);
        s.into_iter().flat_map(|s| {
            (s.walked_tiles.iter())
                .filter(|&&(_, i)| s.stats_of(i as usize).role == Role::Channel)
                .filter(|&&(_, i)| s.finished(i as usize))
                .map(|&(t, i)| {
                    let m = s.moat[i as usize];
                    (t, m & WET != 0, m & COVERED != 0)
                })
        })
    }
}

/// Whether tile `(x, y)` is water that runs into a channel beside it: a lake,
/// or a river no dam has dropped [`DRY_LOW`] or more.
fn feeds(flood: &Flood, terrain: &Terrain, x: i32, y: i32) -> bool {
    terrain.tile_under_water(x, y) && flood.rivers().low_at(x, y) < DRY_LOW
}
