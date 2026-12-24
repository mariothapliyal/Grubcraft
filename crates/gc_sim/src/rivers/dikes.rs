//! Walls and earth banks hold a flood back (docs/39-water-engine.md,
//! section 12). Water comes onto the floodplain from the river, side by
//! side from tile to tile over land lower than it stands. A **dike** in its
//! way, a finished stone wall or gate ([`WALL_CREST`]) or an earth bank
//! ([`BANK_CREST`]), stops it until the water stands higher over the tile
//! than the dike: then it is **topped**, and the water goes on over it. So a
//! line of them from high ground to high ground keeps the land behind it
//! dry: nobody wades there, it never shuts, and nothing drowns. A gap (a
//! breach, a tile not yet finished) lets the flood in.
//!
//! A palisade or fence, the first level of a drawn wall, holds nothing: the
//! water runs between the stakes. Nor does a wall that has dropped for want
//! of power.
//!
//! Only land the flood would reach without the dikes is kept: how the water
//! stands elsewhere is as it was. The dikes are read once a second, the
//! water against them five times a second while a front runs.

use alloc::sync::Arc;
use alloc::vec::Vec;

use super::{RiverWater, Rivers};
use crate::hash::StateHasher;
use crate::structures::{GATE, LINE, Role, Structures};
use crate::terrain::{HEIGHT_UNITS, Terrain, index_in};

/// How deep the water must stand against a stone wall or a gate to top it:
/// more than any flood but one over a full reservoir.
pub const WALL_CREST: u16 = HEIGHT_UNITS as u16;
/// How deep it must stand against an earth bank: half a tile.
pub const BANK_CREST: u16 = (HEIGHT_UNITS / 2) as u16;

/// No tile, and the river itself, among a floodplain tile's neighbours.
const NOWHERE: u32 = u32::MAX;
const RIVER: u32 = u32::MAX - 1;

/// A floodplain tile as the dikes see it.
#[derive(Clone, Copy, Debug)]
struct Land {
    /// The floodplain tiles beside it (their places in
    /// [`Rivers::plain_tiles`]), [`RIVER`] or [`NOWHERE`].
    beside: [u32; 4],
    /// How high it lies over the river's line, height units.
    above: u16,
}

/// The dikes on the floodplain and the land they keep.
#[derive(Clone, Debug, Default)]
pub(super) struct Dikes {
    /// Every floodplain tile, once a dike has stood on any (empty before).
    land: Arc<[Land]>,
    /// The dikes, by the place of the tile they stand on, sorted, and how
    /// deep the water must stand to top each.
    crests: Vec<(u32, u16)>,
    /// [`Dikes::crests`] when [`Dikes::behind`] was last worked out.
    was: Vec<(u32, u16)>,
    /// The floodplain tiles kept dry, by place, sorted.
    kept: Vec<u32>,
    /// The land no water comes to past any dike that isn't topped, by
    /// place: behind the stone ones alone, and behind all.
    behind: [Vec<bool>; 2],
    /// Whether each floodplain tile is shut on the walkable grid (kept only
    /// once a dike has stood).
    shut: Vec<bool>,
    /// What the last tick shut and opened of it, as `(y, x)`.
    pub(super) shutting: Vec<(i32, i32)>,
    pub(super) opening: Vec<(i32, i32)>,
    /// Room to work it out in.
    room: Room,
}

/// Room for one flood: what is reached with the dikes and without, and the
/// tiles still to look round.
#[derive(Clone, Debug, Default)]
struct Room {
    reached: Vec<u8>,
    queue: Vec<u32>,
    over: Vec<i32>,
}

impl Dikes {
    /// Whether any dike has stood on the floodplain this match.
    pub(super) fn used(&self) -> bool {
        !self.land.is_empty()
    }
}

impl Rivers {
    /// The place of floodplain tile `(x, y)` in [`Rivers::plain_tiles`].
    fn plain_place(&self, x: i32, y: i32) -> Option<u32> {
        (self.plain_tiles)
            .binary_search_by(|t| t.at.cmp(&(y, x)))
            .ok()
            .map(|k| k as u32)
    }

    /// Whether walls or banks keep the flood off floodplain tile `(x, y)`.
    pub fn kept(&self, x: i32, y: i32) -> bool {
        !self.dikes.kept.is_empty()
            && self
                .plain_place(x, y)
                .is_some_and(|k| self.dikes.kept.binary_search(&k).is_ok())
    }

    /// The floodplain tiles walls and banks keep the flood off now, as
    /// `(x, y)`.
    pub fn kept_tiles(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        (self.dikes.kept.iter()).map(|&k| {
            let (y, x) = self.plain_tiles[k as usize].at;
            (x, y)
        })
    }

    /// Whether floodplain tile `k` is shut by the river, whatever its group:
    /// not while it is kept.
    pub(super) fn plain_shuts(&self, k: usize) -> bool {
        self.plain_shut[usize::from(self.plain_tiles[k].plain)]
            && self.dikes.kept.binary_search(&(k as u32)).is_err()
    }

    /// Read the dikes standing on the floodplain (once a second).
    pub(crate) fn set_dikes(&mut self, s: &Structures, terrain: &Terrain) {
        if self.plain_tiles.is_empty() {
            return;
        }
        let mut crests = core::mem::take(&mut self.dikes.crests);
        crests.clear();
        for i in s.standing() {
            let Some(crest) = crest_of(s, i) else {
                continue;
            };
            let [x, y, w, d] = s.footprint(i);
            for (x, y) in (y..y + d).flat_map(|y| (x..x + w).map(move |x| (x, y))) {
                crests.extend(self.plain_place(x, y).map(|k| (k, crest)));
            }
        }
        crests.sort_unstable();
        if !crests.is_empty() && !self.dikes.used() {
            self.lay_of_land(terrain);
        }
        if crests != self.dikes.was {
            self.dikes.was.clone_from(&crests);
            self.dikes.behind = [WALL_CREST, BANK_CREST].map(|least| self.behind(&crests, least));
        }
        self.dikes.crests = crests;
    }

    /// Which floodplain the dikes with crests of `least` or more part from
    /// the river, by place.
    fn behind(&self, crests: &[(u32, u16)], least: u16) -> Vec<bool> {
        let land = &self.dikes.land;
        let mut open = alloc::vec![true; land.len()];
        for c in crests.iter().filter(|c| c.1 >= least) {
            open[c.0 as usize] = false;
        }
        let mut dry = open.clone();
        let mut queue: Vec<u32> = (0..land.len() as u32)
            .filter(|&k| open[k as usize] && land[k as usize].beside.contains(&RIVER))
            .collect();
        while let Some(k) = queue.pop() {
            if core::mem::take(&mut dry[k as usize]) {
                let beside = land[k as usize].beside;
                queue.extend(beside.iter().filter(|&&b| b < RIVER && dry[b as usize]));
            }
        }
        dry
    }

    /// Whether walls and banks as they stand would keep a flood `over`
    /// height units over the river's line off floodplain tile `(x, y)`
    /// (sure of it: a dike on higher ground holds back more).
    pub fn would_keep(&self, x: i32, y: i32, over: i32) -> bool {
        self.plain_place(x, y).is_some_and(|k| {
            let held = |(land, crest): (&Vec<bool>, u16)| {
                over <= i32::from(crest) && land.get(k as usize) == Some(&true)
            };
            let [stone, all] = &self.dikes.behind;
            held((stone, WALL_CREST)) || held((all, BANK_CREST))
        })
    }

    /// Work out what a flood needs to know of every floodplain tile, and
    /// which are shut now.
    fn lay_of_land(&mut self, terrain: &Terrain) {
        let land: Vec<Land> = (self.plain_tiles.iter())
            .map(|t| {
                let (y, x) = t.at;
                let beside = [(1, 0), (-1, 0), (0, 1), (0, -1)].map(|(dx, dy)| {
                    match self.plain_place(x + dx, y + dy) {
                        Some(k) => k,
                        None if self.runs_at(x + dx, y + dy) => RIVER,
                        None => NOWHERE,
                    }
                });
                let above = index_in(self.side, x, y).map_or(0, |i| {
                    let h = terrain.height(gc_fixed::FxVec2::from_ints(x, y));
                    (h - i32::from(terrain.level_of(i))).max(0) as u16
                });
                Land { beside, above }
            })
            .collect();
        self.dikes.shut = (self.plain_tiles.iter())
            .map(|t| self.plain_shut[usize::from(t.plain)])
            .collect();
        self.dikes.land = land.into();
    }

    /// Weigh the water, the map's own `lift` height units up, against the
    /// dikes: which land they keep.
    pub(super) fn weigh_dikes(&mut self, lift: i32) {
        self.dikes.kept.clear();
        if self.dikes.crests.is_empty() {
            return;
        }
        let mut room = core::mem::take(&mut self.dikes.room);
        let n = self.plain_tiles.len();
        // How high the water stands over the line in each group.
        let over = &mut room.over;
        over.clear();
        over.extend((self.plains.iter()).map(|p| lift + self.highest(p.stretch, p.first, p.last)));
        if over.iter().all(|&w| w <= 0) {
            self.dikes.room = room;
            return;
        }
        let depth = |k: u32| {
            let k = k as usize;
            over[usize::from(self.plain_tiles[k].plain)] - i32::from(self.dikes.land[k].above)
        };
        room.reached.clear();
        room.reached.resize(n, 0);
        for (bit, diked) in [(1u8, false), (2, true)] {
            let passes = |k: u32| {
                let crest = if diked {
                    let at = self.dikes.crests.partition_point(|c| c.0 < k);
                    (self.dikes.crests.get(at))
                        .filter(|c| c.0 == k)
                        .map_or(0, |c| i32::from(c.1))
                } else {
                    0
                };
                depth(k) > crest
            };
            room.queue.clear();
            for k in 0..n as u32 {
                if self.dikes.land[k as usize].beside.contains(&RIVER) && passes(k) {
                    room.reached[k as usize] |= bit;
                    room.queue.push(k);
                }
            }
            while let Some(k) = room.queue.pop() {
                for b in self.dikes.land[k as usize].beside {
                    if b < RIVER && room.reached[b as usize] & bit == 0 && passes(b) {
                        room.reached[b as usize] |= bit;
                        room.queue.push(b);
                    }
                }
            }
        }
        for (k, &r) in room.reached.iter().enumerate() {
            if r == 1 {
                self.dikes.kept.push(k as u32);
            }
        }
        self.dikes.room = room;
    }

    /// Find which floodplain tiles shut or opened since last time, by
    /// themselves: the dikes part a group.
    pub(super) fn part_plains(&mut self) {
        let mut shut = core::mem::take(&mut self.dikes.shut);
        for (k, was) in shut.iter_mut().enumerate() {
            let now = self.plain_shuts(k);
            if now != *was {
                *was = now;
                let list = if now {
                    &mut self.dikes.shutting
                } else {
                    &mut self.dikes.opening
                };
                list.push(self.plain_tiles[k].at);
            }
        }
        self.dikes.shut = shut;
    }

    /// Bring the terrain's copy of the land kept up to date.
    pub(super) fn write_kept(&self, water: &mut RiverWater) {
        water.kept.clear();
        (water.kept).extend(
            self.dikes
                .kept
                .iter()
                .map(|&k| self.plain_tiles[k as usize].at),
        );
    }

    /// Hashed only while land is kept.
    pub(super) fn hash_dikes(&self, h: &mut StateHasher) {
        if !self.dikes.kept.is_empty() {
            h.u32(self.dikes.kept.len() as u32);
            self.dikes.kept.iter().for_each(|&k| h.u32(k));
        }
    }

    /// The land along the river a line of dikes would have to stand on to
    /// keep a flood off `area` (`[x, y, width, depth]`): the floodplain
    /// tiles in it nearest the river, as `(x, y)`.
    pub fn waterside(&self, area: [i32; 4]) -> impl Iterator<Item = (i32, i32)> + '_ {
        let [x0, y0, w, d] = area;
        (self.plain_tiles.iter())
            .map(|t| (t.at.1, t.at.0))
            .filter(move |&(x, y)| (x0..x0 + w).contains(&x) && (y0..y0 + d).contains(&y))
            .filter(|&(x, y)| {
                [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .any(|&(dx, dy)| self.runs_at(x + dx, y + dy))
            })
    }
}

/// How deep the water must stand to top building slot `i`, if it holds a
/// flood back.
fn crest_of(s: &Structures, i: usize) -> Option<u16> {
    if !s.finished(i) || s.gapped[i] {
        return None;
    }
    let b = s.stats_of(i);
    match b.role {
        Role::Bank => Some(BANK_CREST),
        _ if b.flags & GATE != 0 => Some(WALL_CREST),
        // (The first level of a drawn wall is timber, bone or light.)
        Role::Wall if b.flags & LINE != 0 && b.upgrades_from.is_some() && s.powered(i) => {
            Some(WALL_CREST)
        }
        _ => None,
    }
}
