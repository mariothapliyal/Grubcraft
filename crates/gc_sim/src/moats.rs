//! Channels and moats (docs/39-water-engine.md, section 13): a **channel**
//! ([`Role::Channel`]) is drawn like a wall, a tile at a time, and dug by
//! workers. A finished tile **fills** once water reaches it: from a river or
//! a lake beside it, or from a full channel tile beside it (corner to
//! corner too, whoever dug it). Nobody walks through a full one, so no
//! ladder, ram or siege tower gets to the wall behind it. The water is let
//! in last: a tile within [`DIG_ROOM`] of one of its side's still to dig
//! stays dry until that is dug, or the diggers would be cut off from it.
//!
//! An attacker gets over by:
//!
//! - **filling it in**: striking a channel tile until its hit points are
//!   gone leaves firm ground there, and cuts off whatever was fed through
//!   it;
//! - **draining it**: a dam up the river that drops the water
//!   [`DRY_LOW`] or more at every place it is fed empties it;
//! - **waiting for a hard winter**: once the deep rivers bear foot (see
//!   [`crate::ice`]), so does a channel, and heavy loads go round it too.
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

use crate::conquest::overlaps;
use crate::flood::Flood;
use crate::nav::{DIRS, Load, Nav};
use crate::regiments::Regiments;
use crate::structures::{Role, Structures};
use crate::terrain::{HEIGHT_UNITS, Terrain};
use crate::{PlayerId, TICKS_PER_SECOND, World};
use gc_fixed::FxVec2;

/// Bits of [`Structures::moat`]: the tile is full of water; a causeway
/// covers it; ice that bears foot covers it.
pub(crate) const WET: u8 = 1;
pub(crate) const COVERED: u8 = 2;
pub(crate) const ICED: u8 = 4;

/// How far a dam must drop the river beside a channel for none of it to run
/// in, height units: half a tile.
pub const DRY_LOW: u16 = (HEIGHT_UNITS / 2) as u16;
/// How far above a river or lake a channel may be dug and still fill from
/// it, height units: a tile, so none runs up a cliff.
const LIFT: i32 = HEIGHT_UNITS as i32;
/// How far to either side of a gate, and how far out from it, its own
/// crossing covers a channel, tiles.
pub const CROSSING_SIDE: i32 = 1;
pub const CROSSING_REACH: i32 = 10;

/// How far round a tile still to dig its side's others stay dry, tiles: a
/// way in to it over a moat five wide.
const DIG_ROOM: i32 = 2;

/// Room for one weighing of the channels.
#[derive(Clone, Debug, Default)]
pub(crate) struct Room {
    slots: Vec<usize>,
    wet: Vec<bool>,
    queue: Vec<usize>,
    /// Each gate's owner, and the land its crossing covers.
    crossings: Vec<(PlayerId, [i32; 4])>,
}

impl Structures {
    /// Whether building slot `i` is an open channel full of water nobody can
    /// walk over.
    pub(crate) fn full(&self, i: usize) -> bool {
        self.moat[i] == WET
    }

    /// Whether any channel holds water.
    pub(crate) fn moated(&self) -> bool {
        (self.walked_tiles.iter()).any(|&(_, s)| self.moat[s as usize] & WET != 0)
    }

    /// The finished channel tile at `tile`, if any.
    pub(crate) fn channel_at(&self, tile: (i32, i32)) -> Option<usize> {
        self.walked_at(tile, Role::Channel)
    }

    /// Whether a channel is dug, or being dug, at `tile`.
    pub(crate) fn channel_on(&self, tile: (i32, i32)) -> bool {
        self.walked_slot(tile)
            .is_some_and(|s| self.stats_of(s).is_channel())
    }

    /// Whether the dug channel tile `s`, not full yet, is kept dry for those
    /// digging one near it.
    fn kept_dry(&self, s: usize) -> bool {
        let [x, y, _, _] = self.footprint(s);
        let being_dug = |tile| {
            self.walked_slot(tile).is_some_and(|t| {
                self.stats_of(t).is_channel()
                    && !self.finished(t)
                    && self.shares(self.owner_of(s), self.owner_of(t))
            })
        };
        let near = -DIG_ROOM..=DIG_ROOM;
        self.moat[s] & WET == 0
            && (near.clone()).any(|dy| near.clone().any(|dx| being_dug((x + dx, y + dy))))
    }

    /// The land the crossing of gate slot `g` covers a channel on.
    fn crossing(&self, g: usize) -> [i32; 4] {
        let [x, y, w, d] = self.footprint(g);
        // A gate's way runs across its shorter side.
        let (side, out) = (CROSSING_SIDE, CROSSING_REACH);
        let (sx, sy) = if w < d { (out, side) } else { (side, out) };
        [x - sx, y - sy, w + 2 * sx, d + 2 * sy]
    }

    /// Bring every channel to the water: `fed` says whether open water runs
    /// into a channel on a tile, and `iced` whether ice on it bears foot. A
    /// channel full of water is shut to everyone, and an iced one to the
    /// heavy loads.
    fn fill(
        &mut self,
        fed: impl Fn(i32, i32) -> bool,
        iced: bool,
        nav: &mut Nav,
        regs: &Regiments,
    ) {
        let mut room = core::mem::take(&mut self.moat_room);
        let Room {
            slots,
            wet,
            queue,
            crossings,
        } = &mut room;
        slots.clear();
        slots.extend(
            (self.walked_tiles.iter())
                .map(|&(_, s)| s as usize)
                .filter(|&s| self.stats_of(s).is_channel() && self.finished(s)),
        );
        if slots.is_empty() && self.moat_ice.is_empty() {
            self.moat_room = room;
            return;
        }
        wet.clear();
        wet.resize(self.moat.len(), false);
        for &s in slots.iter() {
            let [x, y, _, _] = self.footprint(s);
            if fed(x, y) && !self.kept_dry(s) {
                wet[s] = true;
                queue.push(s);
            }
        }
        // Corner to corner too, as a line drawn aslant steps
        // ([`crate::drawn::DrawnPath::wall_tiles`]).
        while let Some(s) = queue.pop() {
            let [x, y, _, _] = self.footprint(s);
            for (dx, dy) in DIRS {
                let next = self.channel_at((x + dx, y + dy));
                if let Some(t) = next.filter(|&t| !wet[t] && !self.kept_dry(t)) {
                    wet[t] = true;
                    queue.push(t);
                }
            }
        }
        crossings.clear();
        if slots.iter().any(|&s| self.moat[s] & COVERED == 0) {
            crossings.extend(
                (self.standing().filter(|&g| self.is_gate(g)))
                    .map(|g| (self.owner_of(g), self.crossing(g))),
            );
        }
        let (mut shut, mut open, mut ice) = (Vec::new(), Vec::new(), Vec::new());
        for &s in slots.iter() {
            let foot = self.footprint(s);
            let over = |&(owner, land): &(PlayerId, [i32; 4])| {
                self.shares(owner, self.owner_of(s)) && overlaps(land, foot)
            };
            let covered = self.moat[s] & COVERED != 0 || crossings.iter().any(over);
            let was = self.full(s);
            self.moat[s] = (u8::from(wet[s]) * WET)
                | (u8::from(covered) * COVERED)
                | (u8::from(wet[s] && iced) * ICED);
            match (was, self.full(s)) {
                (false, true) => shut.push(foot),
                (true, false) => open.push(foot),
                _ => {}
            }
            if self.moat[s] == WET | ICED {
                ice.push((foot[0], foot[1]));
            }
        }
        // (In order, as the walked tiles are.)
        let gone = |of: &[(i32, i32)], from: &[(i32, i32)]| -> Vec<[i32; 4]> {
            (of.iter().filter(|t| from.binary_search(t).is_err()))
                .map(|&(x, y)| [x, y, 1, 1])
                .collect()
        };
        for load in [Load::Heavy, Load::Engine] {
            nav.set_barred_all(load, &gone(&ice, &self.moat_ice), true, regs);
            nav.set_barred_all(load, &gone(&self.moat_ice, &ice), false, regs);
        }
        self.moat_ice = ice;
        for (feet, on) in [(open, false), (shut, true)] {
            if !feet.is_empty() {
                nav.freeing(true, |nav| nav.set_built_all(&feet, on, regs));
            }
        }
        self.moat_room = room;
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
            |x, y| sources(terrain, x, y).any(|t| runs(flood, t)),
            flood.ice().thick(),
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
        (self.channel_sources(x, y)).any(|t| runs(&self.flood, t))
    }

    /// The tiles of river and lake a channel dug at tile `(x, y)` would
    /// fill from, run low or not.
    pub fn channel_sources(&self, x: i32, y: i32) -> impl Iterator<Item = (i32, i32)> + '_ {
        sources(&self.terrain, x, y)
    }

    /// The channel tiles dug, as `(x, y)`, each with whether it is full of
    /// open water (not iced over) and whether a gate's causeway covers it.
    pub fn channels(&self) -> impl Iterator<Item = ((i32, i32), bool, bool)> + '_ {
        let s = self.conquest.as_ref().map(|c| &c.structures);
        s.into_iter().flat_map(|s| {
            (s.walked_tiles.iter())
                .filter(|&&(_, i)| s.stats_of(i as usize).role == Role::Channel)
                .filter(|&&(_, i)| s.finished(i as usize))
                .map(|&(t, i)| {
                    let m = s.moat[i as usize];
                    (t, m & (WET | ICED) == WET, m & COVERED != 0)
                })
        })
    }

    /// The channel tiles full of water that ice covers, thick enough to
    /// bear foot (for drawing: to [`World::channels`] they are not wet).
    pub fn iced_channels(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        let s = self.conquest.as_ref().map(|c| &c.structures);
        s.into_iter().flat_map(|s| {
            (s.walked_tiles.iter())
                .filter(|&&(_, i)| s.moat[i as usize] & (WET | ICED) == WET | ICED)
                .map(|&(t, _)| t)
        })
    }
}

/// The water tiles beside tile `(x, y)` a channel there fills from: those
/// it lies no more than [`LIFT`] over.
fn sources(terrain: &Terrain, x: i32, y: i32) -> impl Iterator<Item = (i32, i32)> + '_ {
    (DIRS.iter())
        .map(move |&(dx, dy)| (x + dx, y + dy))
        .filter(move |&t| {
            terrain.tile_under_water(t.0, t.1)
                && (terrain.over_water((x, y), t)).is_some_and(|lift| lift <= LIFT)
        })
}

/// Whether the water on tile `t` runs into a channel by it: a lake's, or a
/// river's no dam has dropped [`DRY_LOW`] or more.
fn runs(flood: &Flood, t: (i32, i32)) -> bool {
    flood.rivers().low_at(t.0, t.1) < DRY_LOW
}
