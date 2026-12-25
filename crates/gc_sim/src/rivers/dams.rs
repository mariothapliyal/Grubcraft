//! Dams (docs/39-water-engine.md, section 10): a dam is drawn straight
//! across one stretch of a river, bank to bank, and walked over
//! as a bridge is. Once every tile of it over the river is finished it
//! **holds**: its stretch passes nothing on but what spills over its crest,
//! and fills from the flow it holds back ([`FILL_SECONDS`] from empty in
//! dry weather) and the rain, up to [`DAM_CREST`]. The reservoir is the
//! stretch's swell, so the built machinery does the rest: its fords and
//! low floodplain above the dam shut, buildings there drown, and the
//! stretches running into it stand at least half as high (backwater). The
//! river below the dam runs low meanwhile (see [`super::low`]).
//!
//! A front coming down on a closed dam that isn't full stops there and
//! fills it. The owner may open the **spillway** (at least a third full,
//! [`COOLDOWN_SECONDS`] between openings): a front of its own sets off
//! from the dam, three quarters of the level high, told with its band's
//! lead, and the reservoir drains over [`SPILL_SECONDS`]. A dam whose tile
//! over the river falls **bursts**, through the walkway's whole depth
//! there: a front as high as the level sets off
//! at once, rubble goes in, and the dam is struck off (its
//! standing tiles stay as a broken walkway). A worker sent to build at what
//! is left of it **mends** it: the tiles that fell are laid again at their
//! full price, built out from the banks, and once they are finished it holds
//! again and fills from empty. A full dam with a tile under
//! half its hit points **strains**, so a battered full dam fails on its
//! own unless it is drained.

use alloc::vec::Vec;

use super::{
    Band, Front, MAX_FRONTS, NONE, OUTFLOW_DIVISOR, Rivers, STORE_PER_UNIT, STORM_FRONTS,
    WADING_DEPTH, WARNING_SECONDS, faded, front_ticks, step_of,
};
use crate::BuildingStats;
use crate::hash::StateHasher;
use crate::structures::{LINE, Refusal, Role, StructureHandle, Structures};
use crate::terrain::{HEIGHT_UNITS, index_in};
use crate::walls::{Line, tiles_area};
use crate::{BuildingId, PlayerId, TICKS_PER_SECOND, World};

/// Dams a map may have at once.
pub const MAX_DAMS: usize = 6;
/// Dams each player may have at once (standing or going up).
pub const DAMS_EACH: usize = 2;
/// How high a full reservoir stands over the river's line: 0.9 tile.
pub const DAM_CREST: u16 = (HEIGHT_UNITS * 9 / 10) as u16;
/// Seconds a reservoir takes to fill from empty on the flow held back
/// alone (rain and floods fill it faster).
pub const FILL_SECONDS: u64 = 180;
/// Seconds an open spillway takes to drain a reservoir.
pub const SPILL_SECONDS: u64 = 50;
/// Seconds between one opening of a spillway and the next.
pub const COOLDOWN_SECONDS: u16 = 60;
/// A dam's walkway along the flow, in tiles: narrow or standard.
pub const DAM_WIDTHS: [u8; 2] = [3, 4];
/// The widest river a dam may cross, in tiles of water.
pub const MAX_DAM_RIVER: usize = 16;
/// How far apart, in stretches, two dams must be.
pub const DAM_SPACING: usize = 2;
/// Under this share of its hit points (thousandths) a tile of a full dam
/// strains, and falls with a neighbour that breaks.
pub const WEAK_PERMILLE: u16 = 500;
/// What a straining tile loses a second, ten-thousandths of its whole.
pub const STRAIN_PER_TEN_THOUSAND: u32 = 30;
/// Seconds between one telling of a strain and the next.
pub const STRAIN_NEWS_SECONDS: u16 = 30;

/// A dam across a stretch of river.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dam {
    pub(super) stretch: u16,
    /// The reach of its middle tile over the river.
    pub(super) reach: u16,
    owner: PlayerId,
    /// Its middle tile over the river, as `(x, y)`.
    at: (i32, i32),
    /// The way its line runs, bank to bank (in half tiles).
    across: (i32, i32),
    /// Every tile of it, as laid, and where each lies.
    tiles: Vec<StructureHandle>,
    beds: Vec<Bedding>,
    /// Every tile over the river is finished and standing.
    pub(super) holding: bool,
    /// Its spillway is open.
    open: bool,
    /// What the open spillway drains a second.
    drain: u64,
    /// Seconds till the spillway may open again.
    cooldown: u16,
    /// It was full when last weighed (so it is told once a filling).
    full: bool,
    /// Seconds till a strain may be told again.
    strained: u16,
}

impl Dam {
    /// The stretch it dams (see [`Rivers::reading`]).
    pub fn stretch(&self) -> usize {
        usize::from(self.stretch)
    }

    /// Whose it is.
    pub fn owner(&self) -> PlayerId {
        self.owner
    }

    /// How far up the river its middle tile lies: the water nearer the
    /// mouth is the river below it.
    pub fn reach(&self) -> u16 {
        self.reach
    }

    /// Its middle tile over the river, as `(x, y)`.
    pub fn at(&self) -> (i32, i32) {
        self.at
    }

    /// Every tile of it, as laid.
    pub fn tiles(&self) -> &[StructureHandle] {
        &self.tiles
    }

    /// Whether every tile of it over the river is finished and standing,
    /// so it holds water.
    pub fn holding(&self) -> bool {
        self.holding
    }

    /// Whether its spillway is open.
    pub fn open(&self) -> bool {
        self.open
    }

    /// Seconds till its spillway may open again.
    pub fn cooldown(&self) -> u16 {
        self.cooldown
    }

    /// Its tiles over the river, each with where it is (`(x, y)`).
    fn water(&self) -> impl Iterator<Item = (StructureHandle, (i32, i32))> + '_ {
        (self.tiles.iter().zip(&self.beds))
            .filter(|(_, b)| !b.ashore)
            .map(|(&h, b)| (h, b.at))
    }

    /// Whether it holds water back now: holding, its spillway shut.
    pub fn closed(&self) -> bool {
        self.holding && !self.open
    }
}

/// Where one tile of a dam lies, to lay it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bedding {
    at: (i32, i32),
    /// The line it runs along, and whether it is on dry ground (see
    /// [`crate::walls`]).
    line: [i16; 4],
    ashore: bool,
}

/// What mending a broken dam takes (see [`World::dam_mending`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mending {
    /// The tiles to lay again, as `(x, y)`.
    pub gap: Vec<(i32, i32)>,
    /// What they cost together.
    pub grub: u32,
    pub marrow: u32,
    /// Why it can't be mended now, if it can't.
    pub refused: Option<Refusal>,
}

/// Where a dam drawn along a line would stand (see [`World::dam_site`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DamSite {
    /// The stretch it would dam, and the reach of its middle tile over the
    /// river.
    pub stretch: usize,
    pub reach: u16,
    /// Its middle tile over the river, as `(x, y)`.
    pub at: (i32, i32),
    /// Its tiles, as `(x, y)`.
    pub band: Vec<(i32, i32)>,
    /// The way its line runs, bank to bank (in half tiles).
    pub across: (i32, i32),
    /// The floodplain its full reservoir puts under, as `(x, y)`, sorted.
    pub flooded: Vec<(i32, i32)>,
}

/// What a dam drawn along a line would do once full (see
/// [`World::dam_preview`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DamPreview {
    /// The floodplain its reservoir would put under, as `(x, y)`.
    pub flooded: Vec<(i32, i32)>,
    /// Buildings of the player drawing it there, which would drown.
    pub drowns: Vec<StructureHandle>,
}

impl Rivers {
    /// The dams across the rivers.
    pub fn dams(&self) -> &[Dam] {
        &self.dams
    }

    /// The dams that broke and still stand in part: each may be mended (see
    /// [`World::dam_mending`]).
    pub fn broken_dams(&self) -> &[Dam] {
        &self.broken
    }

    /// The dam building tile `h` is part of, by its place in
    /// [`Rivers::dams`].
    pub fn dam_of(&self, h: StructureHandle) -> Option<usize> {
        self.dams.iter().position(|d| d.tiles.contains(&h))
    }

    /// How high dam `k`'s reservoir stands over the river's line, height
    /// units (0 till it holds).
    ///
    /// # Panics
    ///
    /// If `k` is not under the number of [`Rivers::dams`].
    pub fn dam_level(&self, k: usize) -> u16 {
        let d = &self.dams[k];
        if d.holding {
            self.levels.swell[d.stretch()].min(DAM_CREST)
        } else {
            0
        }
    }

    /// About how many seconds dam `k`'s reservoir takes to fill from where
    /// it stands, on the flow it holds back alone (0 when full).
    ///
    /// # Panics
    ///
    /// If `k` is not under the number of [`Rivers::dams`].
    pub fn dam_fill_seconds(&self, k: usize) -> u32 {
        let short = u64::from(DAM_CREST - self.dam_level(k));
        (short * FILL_SECONDS).div_ceil(u64::from(DAM_CREST)) as u32
    }

    /// The floodplain a full reservoir behind a dam at `reach` of stretch
    /// `s` puts under, as `(x, y)`: of `s` itself above the dam, and the backwater of the stretches running
    /// into it.
    pub fn reservoir(&self, s: usize, reach: u16) -> impl Iterator<Item = (i32, i32)> + '_ {
        (self.plain_tiles.iter())
            .filter(move |t| {
                let p = &self.plains[usize::from(t.plain)];
                let level = if usize::from(p.stretch) == s {
                    if p.first >= reach { DAM_CREST } else { 0 }
                } else if usize::from(self.stretches[usize::from(p.stretch)].below) == s {
                    DAM_CREST / 2
                } else {
                    0
                };
                p.height.saturating_add(WADING_DEPTH) <= level
            })
            .map(|t| (t.at.1, t.at.0))
    }

    /// The holding dam on stretch `s`, by its place in [`Rivers::dams`].
    pub(super) fn dam_on(&self, s: usize) -> Option<usize> {
        (self.dams.iter()).position(|d| d.holding && d.stretch() == s)
    }

    /// The store that stands water one height unit up on stretch `s`.
    pub(super) fn per_unit(&self, s: usize) -> u64 {
        STORE_PER_UNIT * u64::from(self.stretches[s].own.max(1))
    }

    /// The store that stands a full reservoir on stretch `s`.
    fn dam_cap(&self, s: usize) -> u64 {
        u64::from(DAM_CREST) * self.per_unit(s)
    }

    /// Whether dam `k` is loaded: closed and two thirds full or more, a
    /// flood worth letting go (and strained by it).
    ///
    /// # Panics
    ///
    /// If `k` is not under the number of [`Rivers::dams`].
    pub fn dam_loaded(&self, k: usize) -> bool {
        self.dams[k].closed() && loaded(self.dam_level(k))
    }

    /// How many seconds' warning a spillway opened on dam `k` now gives
    /// before its front arrives below it.
    ///
    /// # Panics
    ///
    /// If `k` is not under the number of [`Rivers::dams`].
    pub fn spill_lead_seconds(&self, k: usize) -> u32 {
        Band::of(self.dam_level(k) * 3 / 4)
            .lead_seconds()
            .max(super::WARNING_SECONDS)
    }

    /// One second of the store of holding dam `k`'s stretch, with `rain`
    /// falling on it. Returns what it passes on to the stretch below: what
    /// spills over the crest of a closed one, its flow through an open
    /// one (whose draining goes with its front).
    pub(super) fn hold_back(&mut self, k: usize, rain: u64) -> u64 {
        let (s, open, drain) = (
            self.dams[k].stretch(),
            self.dams[k].open,
            self.dams[k].drain,
        );
        let cap = self.dam_cap(s);
        let store = &mut self.store[s];
        *store += rain;
        if open {
            let out = store.div_ceil(OUTFLOW_DIVISOR);
            *store -= out;
            *store -= drain.min(*store);
            out
        } else {
            *store += cap.div_ceil(FILL_SECONDS);
            let over = store.saturating_sub(cap);
            *store -= over;
            over
        }
    }

    /// The swell of each holding dam's stretch is its reservoir (past
    /// [`super::MAX_SWELL`], up to [`DAM_CREST`]), and the stretches
    /// running into it stand at least half as high.
    pub(super) fn dam_swell(&mut self) {
        for d in &self.dams {
            if !d.holding {
                continue;
            }
            let s = d.stretch();
            let level = (self.store[s] / self.per_unit(s)).min(u64::from(DAM_CREST)) as u16;
            self.levels.swell[s] = level;
            for (t, st) in self.stretches.iter().enumerate() {
                if usize::from(st.below) == s {
                    self.levels.swell[t] = self.levels.swell[t].max(level / 2);
                }
            }
        }
    }

    /// Where each front not yet stopped stops: at the first closed dam
    /// down its way that isn't full. One reaching such a dam fills its
    /// reservoir with its crest there, and stops there for good; one
    /// reaching an open or full dam goes on.
    pub(super) fn stop_fronts(&mut self) {
        for k in 0..MAX_FRONTS {
            let Some(mut f) = self.fronts[k] else {
                continue;
            };
            if f.settled {
                continue;
            }
            let from = self.stretches[usize::from(f.start)];
            let (mut stop, mut now) = (None::<usize>, false);
            for (j, d) in self.dams.iter().enumerate() {
                let ds = &self.stretches[d.stretch()];
                if !ds.holds(&from) || (d.stretch == f.start && d.reach >= f.top) {
                    continue;
                }
                let at = front_ticks(f.top, d.reach);
                let here = f.moving() && f.running() == at;
                let ahead = !f.moving() || f.running() < at;
                let s = d.stretch();
                if (here || ahead)
                    && d.closed()
                    && self.store[s] < self.dam_cap(s)
                    && stop.is_none_or(|b| d.reach > self.dams[b].reach)
                {
                    (stop, now) = (Some(j), here);
                }
            }
            match stop {
                Some(j) => {
                    let d = &self.dams[j];
                    (f.stop, f.stop_reach) = (d.stretch, d.reach);
                    if now {
                        f.settled = true;
                        let s = d.stretch();
                        let crest = faded(f.crest, f.top - d.reach);
                        self.store[s] += u64::from(crest) * self.per_unit(s);
                    }
                }
                None => (f.stop, f.stop_reach) = (NONE, 0),
            }
            self.fronts[k] = Some(f);
        }
    }

    /// A front dam `k` lets go, `crest` high at the dam, setting off once
    /// its band's warning has been given (see [`Band::lead_seconds`]).
    fn dam_front(&self, k: usize, crest: u16) -> Front {
        let d = &self.dams[k];
        let here = &self.stretches[d.stretch()];
        // The first ford below it.
        let first = (self.groups.iter())
            .filter(|g| g.first < d.reach && self.stretches[usize::from(g.stretch)].holds(here))
            .map(|g| g.first)
            .max()
            .unwrap_or(0);
        let band = Band::of(crest);
        let lead = band.lead_seconds().max(WARNING_SECONDS) * TICKS_PER_SECOND;
        let delay = lead.saturating_sub(front_ticks(d.reach, first));
        let mut f = Front::new(d.stretch, d.reach, crest, band, first, delay);
        f.dam = true;
        f
    }

    /// A free slot for a dam's front.
    fn dam_slot(&self) -> Option<usize> {
        (STORM_FRONTS..MAX_FRONTS).find(|&k| self.fronts[k].is_none())
    }

    /// Why `open`ing (or shutting) dam `k`'s spillway is refused, if it is:
    /// not holding; already so; too low; cooling down; or both slots for
    /// dams' fronts running.
    ///
    /// # Panics
    ///
    /// If `k` is not under the number of [`Rivers::dams`].
    pub fn spillway_refusal(&self, k: usize, open: bool) -> Option<Refusal> {
        let d = &self.dams[k];
        if !d.holding || d.open == open {
            Some(Refusal::Busy)
        } else if !open {
            None
        } else if self.dam_level(k) < DAM_CREST / 3 {
            Some(Refusal::Low)
        } else if d.cooldown > 0 {
            Some(Refusal::Cooling)
        } else if self.dam_slot().is_none() {
            Some(Refusal::Busy)
        } else {
            None
        }
    }

    /// Open or shut dam `k`'s spillway, as [`Rivers::spillway_refusal`]
    /// allows. Opening lets go a front three quarters of the level high,
    /// and returns its band.
    pub(crate) fn set_spillway(&mut self, k: usize, open: bool) -> Option<Band> {
        if self.spillway_refusal(k, open).is_some() {
            return None;
        }
        let s = self.dams[k].stretch();
        if !open {
            self.dams[k].open = false;
            return None;
        }
        let front = self.dam_front(k, self.dam_level(k) * 3 / 4);
        let slot = self.dam_slot()?;
        self.fronts[slot] = Some(front);
        let d = &mut self.dams[k];
        d.open = true;
        d.drain = self.store[s].div_ceil(SPILL_SECONDS);
        d.cooldown = COOLDOWN_SECONDS;
        Some(front.band)
    }

    /// Dam `k` breaks, on tick `tick`: its reservoir lets go at once as a
    /// front as high as it stood (none under a third full), rubble goes
    /// into the river where it broke, and it is struck off. Returns the
    /// front's band.
    pub(crate) fn burst(&mut self, k: usize, tick: u32) -> Option<Band> {
        let level = self.dam_level(k);
        let front = (level >= DAM_CREST / 3).then(|| {
            let mut f = self.dam_front(k, level);
            (f.delay, f.warned) = (0, true);
            f
        });
        let d = self.dams.remove(k);
        // The reservoir goes with the front: its stretch, and the
        // backwater above it, stand as their own stores do at once (not
        // at the next second's reckoning, which would count it twice).
        let s = d.stretch();
        self.store[s] = 0;
        self.levels.swell[s] = 0;
        for t in 0..self.stretches.len() {
            if usize::from(self.stretches[t].below) == s {
                self.levels.swell[t] =
                    (self.store[t] / self.per_unit(t)).min(u64::from(super::MAX_SWELL)) as u16;
            }
        }
        if let Some(f) = front {
            // A burst always runs: with both slots taken it takes the
            // place of the oldest dam's front.
            let slot = self.dam_slot().unwrap_or_else(|| {
                (STORM_FRONTS..MAX_FRONTS)
                    .max_by_key(|&j| self.fronts[j].map_or(0, |f| f.ticks))
                    .unwrap_or(STORM_FRONTS)
            });
            self.fronts[slot] = Some(f);
        }
        self.broken.push(d.clone());
        // Rubble at its first, middle and last water tiles.
        let water: Vec<(i32, i32)> = d.water().map(|w| w.1).collect();
        let n = water.len();
        if n > 0 {
            let mut at = alloc::vec![0, n / 2, n - 1];
            at.dedup();
            for (j, &w) in at.iter().enumerate() {
                let (x, y) = water[w];
                if let Some(i) = index_in(self.side, x, y) {
                    self.rubble_in(i as u32, j as u8, tick);
                }
            }
        }
        front.map(|f| f.band)
    }

    /// Whether river tile `i` is a tile of a closed dam: debris grounds
    /// against it.
    pub(super) fn dammed(&self, i: u32) -> bool {
        let n = self.side;
        let at = (i as i32 % n, i as i32 / n);
        (self.dams.iter()).any(|d| d.closed() && d.water().any(|w| w.1 == at))
    }

    /// Whether dams on stretches `a` and `b` would stand within
    /// [`DAM_SPACING`] stretches of each other, along the river.
    fn near(&self, a: usize, b: usize) -> bool {
        let within = |from: usize, to: usize| {
            let mut s = Some(from);
            for _ in 0..=DAM_SPACING {
                match s {
                    Some(t) if t == to => return true,
                    Some(t) => s = self.below(t),
                    None => return false,
                }
            }
            false
        };
        within(a, b) || within(b, a)
    }

    /// Whether `player` may have one dam more, on stretch `s`.
    fn room_for_dam(&self, player: PlayerId, s: usize) -> Result<(), Refusal> {
        let theirs = self.dams.iter().filter(|d| d.owner == player).count();
        if self.dams.len() >= MAX_DAMS || theirs >= DAMS_EACH {
            return Err(Refusal::DamLimit);
        }
        if self.dams.iter().any(|d| self.near(d.stretch(), s)) {
            return Err(Refusal::Undammable);
        }
        Ok(())
    }

    pub(super) fn hash_dams(&self, h: &mut StateHasher) {
        for d in self.dams.iter().chain(&self.broken) {
            h.u16(d.stretch);
            h.u16(d.reach);
            h.u8(d.owner);
            h.u8(u8::from(d.holding) | u8::from(d.open) << 1 | u8::from(d.full) << 2);
            h.u64(d.drain);
            h.u16(d.cooldown);
            h.u16(d.strained);
            h.u32(d.tiles.len() as u32);
            for t in &d.tiles {
                h.u32(t.index);
                h.u16(t.generation);
            }
        }
    }
}

impl World {
    /// Whether building `building` is a dam.
    pub(crate) fn is_dam_building(&self, building: BuildingId) -> bool {
        (self.conquest.as_ref())
            .and_then(|c| c.structures.buildings().get(usize::from(building)))
            .is_some_and(BuildingStats::is_dam)
    }

    /// Where a dam `player` draws along `line` would stand, or why it
    /// can't (the river's half of the check; the bridge's half is
    /// [`World::line_plan`]'s): drawn straight, [`DAM_WIDTHS`] deep, within
    /// 30 degrees of square across the flow at its middle; every tile of
    /// it over the river in one stretch, no more than
    /// [`MAX_DAM_RIVER`] tiles of water across; no other dam within
    /// [`DAM_SPACING`] stretches; no more than [`DAMS_EACH`] of the
    /// player's and [`MAX_DAMS`] in all; and its full reservoir drowning no
    /// main building, Heart, Shrine or hamlet.
    pub fn dam_site(&self, player: PlayerId, line: &Line) -> Result<DamSite, Refusal> {
        let rivers = &self.flood.rivers;
        if line.old || !rivers.any() {
            return Err(Refusal::Undammable);
        }
        let points = line.path.points();
        if points.len() != 2 {
            return Err(Refusal::Crooked);
        }
        if !DAM_WIDTHS.contains(&line.width) {
            return Err(Refusal::Unknown);
        }
        let band = line.path.curve().band(line.width);
        let flow = self.terrain.flow_layer();
        let river: Vec<(i32, i32, usize)> = (band.iter())
            .filter_map(|&(x, y)| {
                let i = index_in(rivers.side, x, y)?;
                let runs = flow.get(i).is_some_and(|&f| f != 0)
                    && rivers.stretch_of[i] != NONE
                    && self.terrain.tile_under_water(x, y);
                runs.then_some((x, y, i))
            })
            .collect();
        let Some(&(_, _, first)) = river.first() else {
            return Err(Refusal::Rough);
        };
        let s = usize::from(rivers.stretch_of[first]);
        if river
            .iter()
            .any(|t| usize::from(rivers.stretch_of[t.2]) != s)
            || river.len() > MAX_DAM_RIVER * usize::from(line.width)
        {
            return Err(Refusal::Undammable);
        }
        // Its middle over the river: the tile nearest the line's middle.
        let (a, b) = (points[0], points[1]);
        let (mx, my) = (
            i32::from(a.0) + i32::from(b.0),
            i32::from(a.1) + i32::from(b.1),
        );
        let &(x, y, i) = (river.iter())
            .min_by_key(|t| ((4 * t.0 + 2 - mx).abs() + (4 * t.1 + 2 - my).abs(), t.2))
            .expect("some river");
        // Square across the flow there.
        let (fx, fy) = step_of(flow[i]).ok_or(Refusal::Undammable)?;
        let (lx, ly) = (i64::from(b.0 - a.0), i64::from(b.1 - a.1));
        let dot = lx * i64::from(fx) + ly * i64::from(fy);
        if 4 * dot * dot > (lx * lx + ly * ly) * i64::from(fx * fx + fy * fy) {
            return Err(Refusal::Crooked);
        }
        rivers.room_for_dam(player, s)?;
        let mut flooded: Vec<(i32, i32)> = rivers.reservoir(s, rivers.reach[i]).collect();
        flooded.sort_unstable();
        if self.drowns_a_place(&flooded) {
            return Err(Refusal::Drowns);
        }
        Ok(DamSite {
            stretch: s,
            reach: rivers.reach[i],
            at: (x, y),
            band,
            across: (i32::from(b.0 - a.0), i32::from(b.1 - a.1)),
            flooded,
        })
    }

    /// Whether a main building, the Heart, a Shrine or a hamlet stands on
    /// the sorted tiles `flooded`.
    fn drowns_a_place(&self, flooded: &[(i32, i32)]) -> bool {
        let drowned = |p: crate::FxVec2| under(flooded, p);
        let halls = self.conquest.as_ref().is_some_and(|c| {
            let st = &c.structures;
            st.standing()
                .any(|j| st.stats_of(j).role == Role::Main && drowned(st.centre(j)))
        });
        halls
            || self.heart().is_some_and(|h| drowned(h.at))
            || self.shrines().iter().any(|sh| drowned(sh.at))
            || self.hamlets().any(|h| drowned(h.at))
    }

    /// What a dam of type `building` that `player` draws along `line`
    /// would do once full, or why it can't be drawn (the check
    /// [`crate::Command::DrawLine`] makes): the floodplain it puts under,
    /// and the player's buildings there, which would drown.
    pub fn dam_preview(
        &self,
        player: PlayerId,
        building: BuildingId,
        line: &Line,
    ) -> Result<DamPreview, Refusal> {
        if !self.is_dam_building(building) {
            return Err(Refusal::Unknown);
        }
        let flooded = self.dam_site(player, line)?.flooded;
        self.line_plan(player, building, line)?;
        // As the sim drowns them: the middle of a building under water.
        let drowns = self.conquest.as_ref().map_or_else(Vec::new, |c| {
            let st = &c.structures;
            (st.standing())
                .filter(|&j| st.owner_of(j) == player && !st.is_deck(j))
                .filter(|&j| under(&flooded, st.centre(j)))
                .map(|j| st.handle(j))
                .collect()
        });
        Ok(DamPreview { flooded, drowns })
    }

    /// `player`'s worker `r` (if any) lays a dam of type `building` along
    /// `line`, as [`crate::Command::DrawLine`] does: the river's check,
    /// then the bridge's, and the dam goes on the rivers' list.
    pub(crate) fn lay_dam(
        &mut self,
        player: PlayerId,
        r: Option<usize>,
        building: BuildingId,
        line: &Line,
    ) -> bool {
        let Ok(site) = self.dam_site(player, line) else {
            return false;
        };
        let Some(c) = self.conquest.as_mut() else {
            return false;
        };
        let laid = c.lay_wall(
            player,
            r,
            building,
            line,
            &mut self.nav,
            &mut self.regiments,
            &self.terrain,
        );
        if !laid {
            return false;
        }
        self.register_dam(player, site);
        true
    }

    /// Lay the map's finished dam `d` (see [`crate::siege::DamSetup`]):
    /// the river's check, then every tile finished at once, and the dam on
    /// the rivers' list. Where the rivers keep it ([`Dam::at`]), if laid.
    pub(crate) fn lay_finished_dam(&mut self, d: &crate::siege::DamSetup) -> Option<(i32, i32)> {
        let ends = (crate::tile(d.from), crate::tile(d.to));
        let line = Line::drawn(crate::drawn::DrawnPath::straight(ends.0, ends.1), d.width);
        let site = self.dam_site(d.owner, &line).ok()?;
        let c = self.conquest.as_mut()?;
        let ground = (&mut self.nav, &self.regiments, &self.terrain);
        if !c.lay_finished_line(d.owner, d.building, &line, 100, ground) {
            return None;
        }
        let at = site.at;
        self.register_dam(d.owner, site);
        Some(at)
    }

    /// Put the dam `player` has just laid on `site` on the rivers' list.
    fn register_dam(&mut self, player: PlayerId, site: DamSite) {
        let Some(c) = self.conquest.as_ref() else {
            return;
        };
        let st = &c.structures;
        let (tiles, beds) = dam_tiles(st, player, &site.band)
            .map(|(j, at)| {
                let bed = Bedding {
                    at,
                    line: st.line[j],
                    ashore: st.ashore[j],
                };
                (st.handle(j), bed)
            })
            .unzip();
        self.flood.rivers.dams.push(Dam {
            stretch: site.stretch as u16,
            reach: site.reach,
            owner: player,
            at: site.at,
            across: site.across,
            tiles,
            beds,
            holding: false,
            open: false,
            drain: 0,
            cooldown: 0,
            full: false,
            strained: 0,
        });
    }

    /// What it takes `player` to mend the broken dam that building tile
    /// `structure` is part of; `None` if it is part of none. Refused for one
    /// that isn't the player's, with another dam since built too near it, as
    /// many dams as they may have, something in the gap, a place its water
    /// would drown, or not the price.
    pub fn dam_mending(&self, player: PlayerId, structure: StructureHandle) -> Option<Mending> {
        let rivers = &self.flood.rivers;
        let c = self.conquest.as_ref()?;
        let st = &c.structures;
        let d = (rivers.broken.iter()).find(|d| d.tiles.contains(&structure))?;
        let b = *st.stats_of(st.resolve(structure)?);
        let gap: Vec<(i32, i32)> = (d.tiles.iter().zip(&d.beds))
            .filter(|(h, _)| st.resolve(**h).is_none())
            .map(|(_, bed)| bed.at)
            .collect();
        let n = gap.len() as u32;
        let (grub, marrow) = (u32::from(b.cost_grub) * n, u32::from(b.cost_marrow) * n);
        let taken = |&(x, y): &(i32, i32)| {
            self.nav.deck_footing(x, y).is_err() || st.walked_in([x, y, 1, 1])
        };
        let room = rivers.room_for_dam(player, d.stretch());
        let drowns = || {
            let mut flooded: Vec<(i32, i32)> = rivers.reservoir(d.stretch(), d.reach).collect();
            flooded.sort_unstable();
            self.drowns_a_place(&flooded)
        };
        let refused = if d.owner != player {
            Some(Refusal::Unknown)
        } else if let Err(why) = room {
            Some(why)
        } else if st.free_slots() < gap.len() {
            Some(Refusal::NoRoom)
        } else if gap.iter().any(taken) {
            Some(Refusal::Rough)
        } else if drowns() {
            Some(Refusal::Drowns)
        } else if !c.economy.can_afford(player, grub, marrow) {
            Some(Refusal::Price)
        } else {
            None
        };
        Some(Mending {
            gap,
            grub,
            marrow,
            refused,
        })
    }

    /// `player`'s worker `r` mends the broken dam `structure` is part of, if
    /// it is one and may be (see [`World::dam_mending`]): the tiles that
    /// fell are laid again and paid for, the dam is back on the rivers'
    /// list, and the worker goes to the first it can reach.
    pub(crate) fn mend_dam(
        &mut self,
        player: PlayerId,
        r: usize,
        structure: StructureHandle,
    ) -> bool {
        let Some(m) = (self.dam_mending(player, structure)).filter(|m| m.refused.is_none()) else {
            return false;
        };
        let Some(c) = self.conquest.as_mut() else {
            return false;
        };
        let rivers = &mut self.flood.rivers;
        let Some(k) = (rivers.broken.iter()).position(|d| d.tiles.contains(&structure)) else {
            return false;
        };
        let st = &c.structures;
        let Some(old) = st.resolve(structure) else {
            return false;
        };
        let (building, drawing) = (st.kind_of(old), st.drawing[old]);
        let plan: Vec<crate::walls::WallTile> = (m.gap.iter())
            .map(|&tile| crate::walls::WallTile { tile, fits: Ok(()) })
            .collect();
        let mut d = rivers.broken.remove(k);
        let place = |t: (i32, i32)| {
            let bed = d.beds.iter().find(|b| b.at == t).expect("a tile of it");
            (bed.line, bed.ashore)
        };
        c.structures.found_wall(
            player,
            building,
            &plan,
            drawing,
            place,
            &mut self.nav,
            &self.regiments,
        );
        c.economy.spend(player, m.grub, m.marrow);
        // The new tiles take the fallen ones' places.
        for (i, at) in dam_tiles(&c.structures, player, &m.gap) {
            if let Some(n) = d.beds.iter().position(|b| b.at == at) {
                d.tiles[n] = c.structures.handle(i);
            }
        }
        (d.holding, d.open, d.full) = (false, false, false);
        (d.drain, d.cooldown, d.strained) = (0, 0, 0);
        rivers.dams.push(d);
        // The nearest it can build from what still stands.
        let here = self.regiments.position[r];
        let s = &c.structures;
        let first = (s.standing())
            .filter(|&i| {
                let [x, y, _, _] = s.footprint(i);
                m.gap.contains(&(x, y)) && s.reachable_deck(i)
            })
            .min_by_key(|&i| ((s.centre(i) - here).length_sq_raw(), i))
            .map(|i| s.handle(i));
        c.stop_work(r);
        if let Some(first) = first {
            (c.structures).send(
                &mut self.regiments,
                r,
                first,
                crate::structures::Work::Build,
            );
        }
        true
    }

    /// Why `player` may not open (or shut) the spillway of the dam tile
    /// `structure` is part of, if they may not (see
    /// [`Rivers::spillway_refusal`]).
    pub fn spillway_refusal(
        &self,
        player: PlayerId,
        structure: StructureHandle,
        open: bool,
    ) -> Option<Refusal> {
        let Some(c) = &self.conquest else {
            return Some(Refusal::NoBuildings);
        };
        let rivers = &self.flood.rivers;
        let Some(k) = rivers.dam_of(structure) else {
            return Some(Refusal::Unknown);
        };
        if self.works_dam(player, k) && c.structures.get(structure).is_some() {
            rivers.spillway_refusal(k, open)
        } else {
            Some(Refusal::Unknown)
        }
    }

    /// Whether `player` works dam `k`'s spillway: its owner's, but in a
    /// Siege a dam with a holding by it is that holding's holder's.
    pub fn works_dam(&self, player: PlayerId, k: usize) -> bool {
        self.dam_worker(k) == Some(player)
    }

    /// `player` opens or shuts the spillway of the dam tile `structure`
    /// is part of (see [`crate::Command::Spillway`]).
    pub(crate) fn spillway(
        &mut self,
        player: PlayerId,
        structure: StructureHandle,
        open: bool,
    ) -> bool {
        if self.spillway_refusal(player, structure, open).is_some() {
            return false;
        }
        let Some(k) = self.flood.rivers.dam_of(structure) else {
            return false;
        };
        let at = self.flood.rivers.dams[k].at;
        if let Some(band) = self.flood.rivers.set_spillway(k, open)
            && !self.scratch
        {
            self.events.spillway(at, band);
        }
        true
    }

    /// One second of the dams: each holds once every tile of it over the
    /// river is finished; one that held and lost such a tile bursts (the
    /// walkway's whole depth there, and neighbours under [`WEAK_PERMILLE`],
    /// falling with it), and
    /// one that never held is struck off; a full one is told, and strains
    /// its weak tiles.
    pub(crate) fn weigh_dams(&mut self) {
        if self.flood.rivers.dams.is_empty() && self.flood.rivers.broken.is_empty() {
            return;
        }
        let Some(c) = self.conquest.as_mut() else {
            return;
        };
        let rivers = &mut self.flood.rivers;
        // A broken dam none of whose tiles stands is gone.
        rivers
            .broken
            .retain(|d| (d.tiles.iter()).any(|&h| c.structures.resolve(h).is_some()));
        let mut k = rivers.dams.len();
        while k > 0 {
            k -= 1;
            let d = &rivers.dams[k];
            let mut up = true;
            let mut fallen: Vec<(i32, i32)> = Vec::new();
            for (h, at) in d.water() {
                match c.structures.resolve(h) {
                    Some(i) => up &= c.structures.finished(i),
                    None => {
                        up = false;
                        fallen.push(at);
                    }
                }
            }
            if !fallen.is_empty() {
                if !d.holding {
                    let d = rivers.dams.remove(k);
                    rivers.broken.push(d);
                    continue;
                }
                // The water bursting through takes the walkway's whole depth
                // where it broke (the tiles in line with a fallen one along
                // the flow), and neighbours under half their hit points.
                let (lx, ly) = (i64::from(d.across.0), i64::from(d.across.1));
                let through = |f: (i32, i32), at: (i32, i32)| {
                    let (dx, dy) = (i64::from(at.0 - f.0), i64::from(at.1 - f.1));
                    let along = dx * lx + dy * ly;
                    dx.abs().max(dy.abs()) <= i64::from(DAM_WIDTHS[1])
                        && 4 * along * along <= lx * lx + ly * ly
                };
                let next = |at: (i32, i32)| {
                    (fallen.iter()).any(|f| (f.0 - at.0).abs().max((f.1 - at.1).abs()) == 1)
                };
                let weak: Vec<StructureHandle> = (d.water())
                    .filter(|&(h, at)| {
                        (c.structures.resolve(h)).is_some_and(|i| {
                            fallen.iter().any(|&f| through(f, at))
                                || next(at) && c.structures.left_permille(i) < WEAK_PERMILLE
                        })
                    })
                    .map(|w| w.0)
                    .collect();
                for h in weak {
                    (c.structures).batter(h, 10_000, &mut self.nav, &self.regiments);
                }
                let at = d.at;
                let band = rivers.burst(k, self.tick);
                if !self.scratch {
                    self.events.dam_burst(at, band);
                }
                continue;
            }
            let level_now = up.then(|| rivers.levels.swell[d.stretch()].min(DAM_CREST));
            let d = &mut rivers.dams[k];
            d.holding = up;
            d.cooldown = d.cooldown.saturating_sub(1);
            d.strained = d.strained.saturating_sub(1);
            let Some(level) = level_now else {
                continue;
            };
            if level >= DAM_CREST && !d.full {
                d.full = true;
                let to = crate::siege_beats::dam_worker(self.siege.as_ref(), d.owner, d.at);
                if let (false, Some(to)) = (self.scratch, to) {
                    self.events.dam_full(to, d.at);
                }
            } else if level < DAM_CREST * 9 / 10 {
                d.full = false;
            }
            // (An open spillway takes the strain off as it drains.)
            if !d.closed() || !loaded(level) {
                continue;
            }
            let mut strain = false;
            for (h, _) in d.water() {
                let weak = (c.structures.resolve(h))
                    .is_some_and(|i| c.structures.left_permille(i) < WEAK_PERMILLE);
                if weak {
                    (c.structures).batter(
                        h,
                        STRAIN_PER_TEN_THOUSAND,
                        &mut self.nav,
                        &self.regiments,
                    );
                    strain = true;
                }
            }
            if strain && d.strained == 0 {
                d.strained = STRAIN_NEWS_SECONDS;
                let to = crate::siege_beats::dam_worker(self.siege.as_ref(), d.owner, d.at);
                if let (false, Some(to)) = (self.scratch, to) {
                    self.events.dam_strained(to, d.at);
                }
            }
        }
    }
}

/// `player`'s dam pieces standing on `tiles`: each one's slot, and its tile.
fn dam_tiles<'a>(
    s: &'a Structures,
    player: PlayerId,
    tiles: &'a [(i32, i32)],
) -> impl Iterator<Item = (usize, (i32, i32))> + 'a {
    s.own_in(player, LINE, tiles_area(tiles))
        .filter(|&i| s.stats_of(i).is_dam())
        .map(|i| {
            let [x, y, _, _] = s.footprint(i);
            (i, (x, y))
        })
        .filter(|(_, at)| tiles.contains(at))
}

/// Whether a reservoir `level` high is two thirds full or more.
fn loaded(level: u16) -> bool {
    u32::from(level) * 3 >= u32::from(DAM_CREST) * 2
}

/// Whether point `p` lies on a tile of sorted tiles `flooded`.
fn under(flooded: &[(i32, i32)], p: crate::FxVec2) -> bool {
    flooded
        .binary_search(&(p.x.floor_int(), p.y.floor_int()))
        .is_ok()
}
