//! The river below a dam (docs/39-water-engine.md, section 11): while a
//! dam holds its water back, the river below it runs low. Its water falls
//! [`DAM_LOW`] under its line just below the dam, less for every stretch
//! further down and for every river that joins it, so the fords there dry
//! out and the deep channel can be waded: a road opens, and a river that
//! guarded a town no longer does. Opening the spillway, or losing the dam,
//! brings the water back.
//!
//! The **bed** is the deep water that can be bared so: grouped by stretch,
//! by [`BED_REACH`] tiles of reach and by depth, each group opening on the
//! walkable grid once its water is no deeper than a regiment wades, and
//! going deep again [`BED_MARGIN`] higher.

use alloc::vec::Vec;

use super::dams::MAX_DAMS;
use super::{Front, NONE, Rivers, Stretch, Turn, fronts_rise, weigh};
use crate::flood::WADE_DEPTH;
use crate::hash::StateHasher;
use crate::nav::Nav;
use crate::terrain::{HEIGHT_UNITS, Terrain, index_in};

/// How far the river just below a closed dam falls under its line, height
/// units: three quarters of a tile, so all but the deepest channels can be
/// waded there.
pub const DAM_LOW: u16 = (HEIGHT_UNITS * 3 / 4) as u16;
/// The share of the fall, in eighths, the next stretch down keeps.
pub const LOW_KEPT_EIGHTHS: u32 = 7;
/// Height units a second the water falls below a closed dam (all of it in
/// about a minute), and comes back once the dam lets go.
pub const LOW_FALL: u16 = 3;
pub const LOW_RETURN: u16 = 8;
/// Tiles of reach in a group of the bed (and of floodplain).
pub const BED_REACH: u16 = 4;
/// The bed's depth bands, height units.
pub const BED_STEP: u16 = (HEIGHT_UNITS / 10) as u16;
/// How far the water comes back over a bared bed before it is deep again,
/// height units.
pub const BED_MARGIN: u16 = (HEIGHT_UNITS / 20) as u16;

/// The river below a holding dam in the dam's own stretch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Tail {
    pub(super) stretch: u16,
    /// The dam's reach: the tail is the water nearer the mouth.
    pub(super) reach: u16,
    /// How far its water is raised by the stretch below it, and lowered by
    /// the dam, height units.
    pub(super) up: u16,
    pub(super) down: u16,
}

/// How each stretch's water stands, fronts aside.
#[derive(Clone, Debug, Default)]
pub(super) struct Levels {
    /// How far each stretch's store lifts its water, height units.
    pub(super) swell: Vec<u16>,
    /// How far dams above drop each stretch's water, height units.
    pub(super) low: Vec<u16>,
    /// The river just below each holding dam.
    pub(super) tails: [Option<Tail>; MAX_DAMS],
}

impl Levels {
    pub(super) fn new(stretches: usize) -> Levels {
        Levels {
            swell: alloc::vec![0; stretches],
            low: alloc::vec![0; stretches],
            tails: [None; MAX_DAMS],
        }
    }

    /// How far the water at `reach` of stretch `here` is raised, and how
    /// far dams drop it.
    pub(super) fn still(&self, here: u16, reach: u16) -> (u16, u16) {
        (self.tails.iter().flatten())
            .find(|t| t.stretch == here && reach < t.reach)
            .map_or_else(
                || (self.swell[usize::from(here)], self.low[usize::from(here)]),
                |t| (t.up, t.down),
            )
    }

    /// The furthest any stretch's water is dropped.
    pub(super) fn lowest(&self) -> u16 {
        let tails = self.tails.iter().flatten().map(|t| t.down);
        self.low.iter().copied().chain(tails).max().unwrap_or(0)
    }

    pub(super) fn copy_from(&mut self, other: &Levels) {
        self.swell.copy_from_slice(&other.swell);
        self.low.copy_from_slice(&other.low);
        self.tails = other.tails;
    }
}

/// How far the water stands above the line (or, negative, below it) at
/// `reach` of stretch `here`: its swell and the highest of `fronts` there,
/// less what dams above hold back (which a front makes up first).
pub(super) fn water_rise<'a>(
    stretches: &[Stretch],
    levels: &Levels,
    fronts: impl IntoIterator<Item = &'a Front>,
    here: u16,
    reach: u16,
) -> i32 {
    let (up, down) = levels.still(here, reach);
    let front = fronts_rise(stretches, fronts, here, reach);
    i32::from(up) + i32::from(front) - i32::from(down.saturating_sub(front))
}

/// Deep river a dam above may bare, of one stretch, [`BED_REACH`] tiles of
/// reach and depth band.
#[derive(Clone, Debug)]
pub(super) struct Bed {
    pub(super) stretch: u16,
    /// How far the water must fall for it to be waded, height units.
    need: u16,
    /// The furthest up and the nearest the mouth its tiles lie.
    first: u16,
    last: u16,
    /// Its tiles as runs along each row (`[x, y, w, 1]`).
    pub(super) runs: Vec<[i32; 4]>,
}

/// The beds of the rivers on `terrain`'s map, `n` tiles a side, and their
/// tiles as `(y, x)`, sorted, each with its bed.
pub(super) fn beds(
    terrain: &Terrain,
    nav: &Nav,
    n: i32,
    reach: &[u16],
    stretch_of: &[u16],
) -> (Vec<Bed>, Vec<((i32, i32), u16)>) {
    let mut found: Vec<((u16, u16, u16), usize)> = Vec::new();
    for (i, (&r, &s)) in reach.iter().zip(stretch_of).enumerate() {
        let (x, y) = (i as i32 % n, i as i32 / n);
        if s == NONE
            || !terrain.tile_within(x, y, DAM_LOW + WADE_DEPTH)
            || !terrain.tile_gentle(x, y)
            || !nav.deep_ground(x, y)
        {
            continue;
        }
        // The band's deepest, less what can be waded.
        let deep = terrain.tile_depth(x, y).div_ceil(BED_STEP) * BED_STEP;
        let need = deep.saturating_sub(WADE_DEPTH).clamp(BED_STEP, DAM_LOW);
        found.push(((s, r / BED_REACH, need), i));
    }
    found.sort_unstable();
    let mut beds: Vec<Bed> = Vec::new();
    let mut tiles = Vec::with_capacity(found.len());
    for run in found.chunk_by(|a, b| a.0 == b.0) {
        let (stretch, _, need) = run[0].0;
        let cells: Vec<(i32, i32)> = (run.iter())
            .map(|&(_, i)| (i as i32 / n, i as i32 % n))
            .collect();
        tiles.extend(cells.iter().map(|&t| (t, beds.len() as u16)));
        let reaches = run.iter().map(|&(_, i)| reach[i]);
        beds.push(Bed {
            stretch,
            need,
            first: reaches.clone().max().unwrap_or(0),
            last: reaches.min().unwrap_or(0),
            runs: crate::flood::runs_of(&cells),
        });
    }
    tiles.sort_unstable();
    (beds, tiles)
}

/// `now` moved towards `to` by at most `fall` when it grows and `back`
/// when it shrinks.
fn eased(now: u16, to: u16) -> u16 {
    if to > now {
        now.saturating_add(LOW_FALL).min(to)
    } else {
        now.saturating_sub(LOW_RETURN).max(to)
    }
}

impl Rivers {
    /// How far dams above drop the water on tile `(x, y)` under its line,
    /// height units (0 off the rivers), fronts aside.
    pub fn low_at(&self, x: i32, y: i32) -> u16 {
        index_in(self.side, x, y)
            .filter(|&i| self.stretch_of[i] != NONE)
            .map_or(0, |i| {
                self.levels.still(self.stretch_of[i], self.reach[i]).1
            })
    }

    /// The bed of river tile `(x, y)`, if it has one.
    fn bed_at(&self, x: i32, y: i32) -> Option<usize> {
        let k = (self.bed_tiles)
            .binary_search_by(|t| t.0.cmp(&(y, x)))
            .ok()?;
        Some(usize::from(self.bed_tiles[k].1))
    }

    /// Whether tile `(x, y)` is deep river a dam's low water may bare.
    pub fn on_bed(&self, x: i32, y: i32) -> bool {
        self.bed_at(x, y).is_some()
    }

    /// Whether low water below a dam has bared the deep river at tile
    /// `(x, y)`, so it can be waded.
    pub fn bared(&self, x: i32, y: i32) -> bool {
        self.beds_open > 0 && self.bed_at(x, y).is_some_and(|b| self.bed_open[b])
    }

    /// Whether dams have any river below them running low.
    pub fn running_low(&self) -> bool {
        self.levels.lowest() > 0
    }

    /// Whether low water below a dam has bared any deep river.
    pub fn any_bared(&self) -> bool {
        self.beds_open > 0
    }

    /// A stamp of which river beds are bared now, for whoever keeps a map of
    /// where troops can wade (the computer players): 0 with none, and another
    /// number whenever a bed opens or shuts.
    pub fn bared_stamp(&self) -> u64 {
        if self.beds_open == 0 {
            return 0;
        }
        let mut h = StateHasher::new();
        for &open in &self.bed_open {
            h.u8(u8::from(open));
        }
        h.finish().max(1)
    }

    /// Every tile of river bed bared now, as `(x, y)`, row by row.
    pub fn bared_tiles(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        let any = self.beds_open > 0;
        (self.bed_tiles.iter())
            .filter(move |t| any && self.bed_open[usize::from(t.1)])
            .map(|t| (t.0.1, t.0.0))
    }

    /// The deep river a closed dam at `reach` of stretch `s` would bare
    /// once the river below it has run low, as `(x, y)`.
    pub fn would_bare(&self, s: usize, reach: u16) -> Vec<(i32, i32)> {
        let mut low = alloc::vec![0u16; self.stretches.len()];
        self.lower_below(s, &mut low);
        let bares = |b: &Bed| {
            if usize::from(b.stretch) == s {
                b.first < reach && DAM_LOW >= b.need
            } else {
                low[usize::from(b.stretch)] >= b.need
            }
        };
        (self.bed_tiles.iter())
            .filter(|t| bares(&self.beds[usize::from(t.1)]))
            .map(|t| (t.0.1, t.0.0))
            .collect()
    }

    /// How far a closed dam at `reach` of stretch `s` would drop the river
    /// at tile `(x, y)` once it has run low, height units.
    pub fn would_lower(&self, s: usize, reach: u16, (x, y): (i32, i32)) -> u16 {
        let Some(i) = index_in(self.side, x, y).filter(|&i| self.stretch_of[i] != NONE) else {
            return 0;
        };
        let t = usize::from(self.stretch_of[i]);
        if t == s {
            return if self.reach[i] < reach { DAM_LOW } else { 0 };
        }
        let mut low = alloc::vec![0u16; self.stretches.len()];
        self.lower_below(s, &mut low);
        low[t]
    }

    /// Into `low` (one a stretch), how far a closed dam on stretch `s`
    /// drops the river below it: less for every stretch down, and shared
    /// with the land of every river that joins on the way. It ends at the
    /// next holding dam's reservoir.
    fn lower_below(&self, s: usize, low: &mut [u16]) {
        let own = u64::from(self.stretches[s].land.max(1));
        let (mut from, mut joined) = (s, 0u64);
        let mut drop = u64::from(DAM_LOW);
        while let Some(t) = self.below(from) {
            if self.dam_on(t).is_some() {
                break;
            }
            let st = &self.stretches[t];
            joined += u64::from(st.land - st.own - self.stretches[from].land);
            drop = drop * u64::from(LOW_KEPT_EIGHTHS) / 8;
            low[t] = low[t].max((drop * own / (own + joined)) as u16);
            from = t;
        }
    }

    /// One second of the low water below the dams.
    pub(super) fn low_second(&mut self) {
        if self.dams.is_empty() && self.levels.lowest() == 0 {
            return;
        }
        let mut want = core::mem::take(&mut self.low_room);
        want.clear();
        want.resize(self.stretches.len(), 0);
        for d in self.dams.iter().filter(|d| d.closed()) {
            self.lower_below(d.stretch(), &mut want);
        }
        for (now, &to) in self.levels.low.iter_mut().zip(&want) {
            *now = eased(*now, to);
        }
        self.low_room = want;
        let was = self.levels.tails;
        self.levels.tails = [None; MAX_DAMS];
        for (k, d) in self.dams.iter().enumerate().filter(|(_, d)| d.holding) {
            let before = (was.iter().flatten())
                .find(|t| (t.stretch, t.reach) == (d.stretch, d.reach))
                .map_or(0, |t| t.down);
            let below = self.stretches[d.stretch()].below;
            self.levels.tails[k] = Some(Tail {
                stretch: d.stretch,
                reach: d.reach,
                up: match below {
                    NONE => 0,
                    b => self.levels.swell[usize::from(b)],
                },
                down: eased(before, if d.closed() { DAM_LOW } else { 0 }),
            });
        }
    }

    /// Open each bed the low water has bared, and shut each the water has
    /// come back over, with the map's water `lift`.
    pub(super) fn weigh_beds(&mut self, lift: i32) {
        if self.beds_open == 0 && self.levels.lowest() == 0 {
            return;
        }
        for b in 0..self.beds.len() {
            let bed = &self.beds[b];
            let lowered = [bed.first, bed.last]
                .iter()
                .all(|&r| self.levels.still(bed.stretch, r).1 > 0);
            let water = lift + self.highest(bed.stretch, bed.first, bed.last);
            let mut need = i32::from(bed.need);
            if self.bed_open[b] {
                need -= i32::from(BED_MARGIN);
            }
            let Turn {
                bed_opened,
                bed_shut,
                ..
            } = &mut self.turn;
            if weigh(
                lowered && -water >= need,
                b,
                &mut self.bed_open,
                bed_opened,
                bed_shut,
            ) {
                if self.bed_open[b] {
                    self.beds_open += 1;
                } else {
                    self.beds_open -= 1;
                }
            }
        }
    }

    /// The tiles, as `(y, x)`, of the beds the last tick bared (`open`) or
    /// put under again.
    pub(crate) fn changed_beds(&self, open: bool) -> Vec<(i32, i32)> {
        let list = if open {
            &self.turn.bed_opened
        } else {
            &self.turn.bed_shut
        };
        (list.iter())
            .flat_map(|&b| &self.beds[usize::from(b)].runs)
            .flat_map(|&[x, y, w, _]| (x..x + w).map(move |x| (y, x)))
            .collect()
    }

    /// Hashed only while a dam lowers any water.
    pub(super) fn hash_low(&self, h: &mut StateHasher) {
        if self.beds_open == 0 && self.levels.lowest() == 0 {
            return;
        }
        for &l in &self.levels.low {
            h.u16(l);
        }
        for t in self.levels.tails.iter().flatten() {
            h.u16(t.stretch);
            h.u16(t.down);
        }
        for &open in &self.bed_open {
            h.u8(u8::from(open));
        }
    }
}
