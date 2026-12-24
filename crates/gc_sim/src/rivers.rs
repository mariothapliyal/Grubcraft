//! The water engine (docs/39-water-engine.md, stage 1): every river
//! carries its own water.
//!
//! The rivers come from the map's flow layer ([`crate::Flow`]): tiles of
//! running water side by side are one river (joined rivers are one), and
//! each tile's reach is how far it lies up the river from where the river
//! ends (the map's edge, or a lake or pond it runs into). Maps with still
//! water have no rivers, so nothing here runs on them.
//!
//! Each river is cut into **stretches** of [`STRETCH_TILES`] of reach, one
//! tree per river from its top to its mouth (a fork has two stretches
//! above it, never two below). Once a second, rain on a stretch's tiles
//! (and the spring melt) fills its store, wetter ground passing on more,
//! and a share of every store flows on to the stretch below
//! ([`OUTFLOW_DIVISOR`]), so long rain raises a big river's lower reaches
//! most, and later than its head. A stretch's store lifts its water
//! ([`Rivers::swell`]).
//!
//! A storm in changing weather may set off a **front** (a flash flood): a
//! crest that runs down from the upper river at [`WAVE_TILES_PER_SECOND`],
//! drawn from a heavy tail, so most are small and a few are huge
//! ([`Band`]). As it passes a tile the water there stays at the crest for
//! [`HIGH_SECONDS`] and falls over [`FALL_SECONDS`]. Major and
//! catastrophic ones are told map-wide well before they come.
//!
//! Each ford (a connected group of ford tiles on a river, with the summer
//! fords there) belongs to one stretch. It shuts once the water over it
//! (the map's rise, the stretch's swell and any front) reaches a full
//! flood, and opens once it falls under half of one, so the walkable grid
//! changes twice a flood per ford.
//!
//! **The floodplain** (stage 2): land within [`PLAIN_TILES`] of a river
//! and less than a tile above its line belongs to the stretch of the
//! river tile nearest it, so the same water rises over it: once the river
//! stands higher than the land, it is wet (wading ground: slow, no
//! charges). Each stretch's floodplain is grouped by height (bands of
//! [`PLAIN_STEP`]); a group shuts on the walkable grid once the water
//! stands [`WADING_DEPTH`] over it and opens again [`PLAIN_MARGIN`] lower,
//! weighed once a second, so a big flood switches each group at most
//! twice. Troops on shut floodplain are hurt and sent to dry ground, and
//! swept down the river while a front is over it; buildings there lose
//! [`DROWNED_PERCENT`] of their hit points a second.
//!
//! **Dams** (stage 6, see [`dams`]): a dam drawn across a stretch holds
//! back its water as a reservoir, stops the fronts that reach it while
//! closed, and lets a front of its own go through its spillway or when
//! it breaks. The river below a closed one runs low (see [`low`]).

use alloc::sync::Arc;
use alloc::vec::Vec;

pub mod dams;
pub mod debris;
pub mod dikes;
pub mod low;

use crate::TICKS_PER_SECOND;
use crate::flood::FLOOD_RISE;
use crate::hash::StateHasher;
use crate::nav::Nav;
use crate::sky::{Season, Spell, WET_FULL, WeatherKind};
use crate::terrain::{Flow, HEIGHT_UNITS, Terrain};
use low::{BED_REACH, Bed, Levels, water_rise};

/// Tiles of reach in a stretch.
pub const STRETCH_TILES: u16 = 16;
/// How fast a front runs down the river.
pub const WAVE_TILES_PER_SECOND: u32 = 6;
/// How long the water stays up where a front has passed.
pub const HIGH_SECONDS: u32 = 20;
/// How long it then takes to fall back.
pub const FALL_SECONDS: u32 = 30;
/// How long before a front reaches its first ford the warning comes.
pub const WARNING_SECONDS: u32 = 8;
/// A spell of rain at least this strong is a storm.
pub const STORM_STRENGTH: u8 = 220;
/// How far from a river its floodplain reaches, tiles.
pub const PLAIN_TILES: u8 = 6;
/// The floodplain's height bands, height units.
pub const PLAIN_STEP: u16 = (HEIGHT_UNITS / 10) as u16;
/// How deep water over floodplain shuts it, height units: the wading
/// depth.
pub const WADING_DEPTH: u16 = crate::flood::WADE_DEPTH;
/// How far under [`WADING_DEPTH`] the water falls before shut floodplain
/// opens again, height units.
pub const PLAIN_MARGIN: u16 = (HEIGHT_UNITS / 10) as u16;
/// The share of its hit points, in hundredths, a building on shut
/// floodplain loses each second.
pub const DROWNED_PERCENT: u32 = 2;
/// How far down the river a front carries troops it sweeps away, tiles.
pub const CARRY_TILES: u32 = 10;
/// The share of a regiment swept away that drowns, in percent (rounded
/// down, so the last soldier never does).
pub const DROWN_PERCENT: u32 = 30;
/// The morale a regiment swept away loses.
pub const SWEPT_AWAY_MORALE: i16 = 25;
/// Most fronts running at once; a storm while all run sets none off.
pub const MAX_FRONTS: usize = 6;
/// The front slots storms take (the first ones); the rest are kept for
/// dams' spillways and bursts (see [`dams`]).
pub const STORM_FRONTS: usize = 4;
/// A stretch's store flows on to the one below at this share a second
/// (one in eight): a swell runs down a river at about two tiles a second.
pub const OUTFLOW_DIVISOR: u64 = 8;
/// Store that lifts a stretch's water one height unit, per tile of the
/// stretch: long heavy rain lifts the stretch ten stretches down a river
/// about a fifth of a tile.
pub const STORE_PER_UNIT: u64 = 320;
/// The most a stretch's store lifts its water: half a tile.
pub const MAX_SWELL: u16 = (HEIGHT_UNITS / 2) as u16;
/// Rain the spring melt is worth on a stretch, as a strength (0 to 255).
pub const MELT_RAIN: u64 = 120;
/// Furthest above its first ford a front sets off, in tiles: today's
/// warning twice over.
const SET_OFF_ABOVE: u16 = (WARNING_SECONDS * 2 * WAVE_TILES_PER_SECOND) as u16;
/// Ticks between weighings of a running front against the dikes.
const DIKE_TICKS: u32 = 4;
/// A front's crest falls an eighth for every this many tiles it runs.
const CREST_FADE_TILES: u32 = 128;

const NONE: u16 = u16::MAX;

/// How big a flood is, by the crest where it reaches a river's first
/// ford (docs/39-water-engine.md, section 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Band {
    /// Wading is deeper and the current stronger; no ford shuts.
    Minor,
    /// The fords shut (today's flash flood).
    Flood,
    /// The banks go under. Told map-wide [`Band::lead_seconds`] ahead.
    Major,
    /// The valley floor floods. Told map-wide [`Band::lead_seconds`] ahead.
    Catastrophic,
}

impl Band {
    /// The crest, in height units, a band has at the first ford it reaches.
    pub const fn crest(self) -> u16 {
        match self {
            Band::Minor => (HEIGHT_UNITS / 5) as u16,
            Band::Flood => (HEIGHT_UNITS * 3 / 8) as u16,
            Band::Major => (HEIGHT_UNITS * 6 / 10) as u16,
            Band::Catastrophic => (HEIGHT_UNITS * 9 / 10) as u16,
        }
    }

    /// The band of a crest of `crest` height units.
    pub const fn of(crest: u16) -> Band {
        if crest as u32 >= HEIGHT_UNITS * 8 / 10 {
            Band::Catastrophic
        } else if crest as u32 >= HEIGHT_UNITS / 2 {
            Band::Major
        } else if crest >= FLOOD_RISE {
            Band::Flood
        } else {
            Band::Minor
        }
    }

    /// Seconds at least between a front of this band being told map-wide
    /// and its reaching the first ford (0: only the river's own warning).
    pub const fn lead_seconds(self) -> u32 {
        match self {
            Band::Minor | Band::Flood => 0,
            Band::Major => 15,
            Band::Catastrophic => 30,
        }
    }
}

/// The rivers of a map, their stretches and water, their fords, and the
/// fronts running down them.
#[derive(Clone, Debug, Default)]
pub struct Rivers {
    seed: u64,
    /// The map's side, in tiles.
    side: i32,
    /// One per tile: tiles up the river from where it ends (`NONE` off
    /// the rivers).
    reach: Arc<[u16]>,
    /// One per tile: its stretch (`NONE` off the rivers).
    stretch_of: Arc<[u16]>,
    stretches: Arc<[Stretch]>,
    /// The stretches, each before those above it.
    order: Arc<[u16]>,
    /// The fords, one group each, by stretch.
    groups: Arc<[Group]>,
    /// For each river without a ford, the stretch halfway up its main stem:
    /// where its floods are measured.
    fordless: Arc<[u16]>,
    /// Every ford tile on a river, as `(y, x)`, sorted, with its group.
    ford_tiles: Arc<[((i32, i32), u16)]>,
    /// The floodplain, one group per stretch and height band.
    plains: Arc<[Plain]>,
    /// Every floodplain tile, as `(y, x)`, sorted, with its group and the
    /// river tile nearest it (as `(x, y)`).
    plain_tiles: Arc<[PlainTile]>,
    /// Whether each floodplain group is shut, and how many are.
    plain_shut: Vec<bool>,
    plains_shut: u16,
    /// The walls and banks on it, and the land they keep (see [`dikes`]).
    dikes: dikes::Dikes,
    /// The water in each stretch beyond its normal flow.
    store: Vec<u64>,
    /// How far each stretch's store lifts its water, and dams above drop
    /// it, height units.
    levels: Levels,
    /// Room to work out the low water in.
    low_room: Vec<u16>,
    /// The deep river a dam's low water may bare (see [`low`]), its tiles
    /// as `(y, x)`, sorted, each with its bed; whether each bed is bared,
    /// and how many are.
    beds: Arc<[Bed]>,
    bed_tiles: Arc<[((i32, i32), u16)]>,
    bed_open: Vec<bool>,
    beds_open: u16,
    /// Whether each group's fords run too high for siege engines
    /// ([`DEEP_RISE`] or more over the line).
    high: Vec<bool>,
    /// Whether each group's fords are shut by the river (not the map-wide
    /// flood, which shuts every ford at once; see [`crate::flood`]).
    shut: Vec<bool>,
    /// Whether a warned front is coming down on each group's fords.
    coming: Vec<bool>,
    fronts: [Option<Front>; MAX_FRONTS],
    /// The fords the minds keep off: of groups shut, or a front is
    /// coming down on. As `(y, x)`, sorted.
    threatened: Vec<(i32, i32)>,
    /// How many times `threatened` has changed, and room to build it anew.
    threats: u32,
    threat_room: Vec<(i32, i32)>,
    /// What the last tick changed, and runs gathered to shut or open
    /// (both kept for their room).
    turn: Turn,
    runs: Vec<[i32; 4]>,
    /// The debris riding the rivers (stage 3, see [`debris`]).
    debris: debris::Debris,
    /// The dams across them (stage 6, see [`dams`]).
    dams: Vec<dams::Dam>,
    /// Dams that broke and may be mended.
    broken: Vec<dams::Dam>,
}

/// A stretch of river.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    /// The stretch below (`NONE` at a river's mouth).
    below: u16,
    /// Its place in a walk of its river's tree from the mouth, and the
    /// last place under it (see [`Stretch::holds`]).
    tin: u16,
    tout: u16,
    /// The stretch above it with the most land (`NONE` at a river's top),
    /// up which a front sets off.
    up: u16,
    /// Its own tiles, and those of every stretch above it.
    own: u32,
    land: u32,
    /// The furthest up the river any of its tiles lies.
    top: u16,
    /// Its river (joined rivers are one), counted from 0.
    river: u16,
    /// A tile of it about halfway along it, as `(x, y)`: where the
    /// players look for it.
    at: (i32, i32),
}

impl Stretch {
    /// Whether `self` is downstream of `other` (or is it).
    fn holds(&self, other: &Stretch) -> bool {
        self.tin <= other.tin && other.tout <= self.tout
    }
}

/// One ford and the summer fords on it.
#[derive(Clone, Debug)]
struct Group {
    stretch: u16,
    /// The furthest up and the nearest the mouth any of them lies.
    first: u16,
    last: u16,
    /// The ford tiles, and the summer fords on the river, as `(y, x)`,
    /// sorted.
    fords: Vec<(i32, i32)>,
    /// They as runs along each row (`[x, y, w, 1]`).
    runs: Vec<[i32; 4]>,
}

/// Floodplain of one stretch in one height band.
#[derive(Clone, Debug)]
struct Plain {
    stretch: u16,
    /// The middle of its band, height units above the line.
    height: u16,
    /// The furthest up and the nearest the mouth its river tiles lie.
    first: u16,
    last: u16,
    /// Its tiles as runs along each row (`[x, y, w, 1]`).
    runs: Vec<[i32; 4]>,
}

/// A floodplain tile: where, its group, and the river tile nearest it.
#[derive(Clone, Copy, Debug)]
struct PlainTile {
    at: (i32, i32),
    plain: u16,
    river: (i32, i32),
}

/// A front running down a river.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Front {
    /// The stretch it set off in, and the reach it set off from.
    start: u16,
    top: u16,
    /// Its crest where it sets off, height units.
    crest: u16,
    /// Its band at the first ford it reaches.
    band: Band,
    /// The first ford's reach.
    first: u16,
    /// Ticks since it was rolled, and the ticks it waits before it sets
    /// off (so a big one is told long enough ahead).
    ticks: u32,
    delay: u32,
    /// Whether the river's warning has been given.
    warned: bool,
    /// Whether a dam let it go (its spillway, or a burst): told whatever
    /// its band.
    dam: bool,
    /// The stretch and reach of the closed dam it stops at (`NONE` for
    /// none), and whether that is settled: it has got there (so it filled
    /// the reservoir, or passed).
    stop: u16,
    stop_reach: u16,
    settled: bool,
}

impl Front {
    /// Its band at the first ford it reaches.
    pub fn band(&self) -> Band {
        self.band
    }

    /// Whether the river's warning of it has been given (a front of
    /// [`Band::Flood`] or more, [`WARNING_SECONDS`] or its band's lead
    /// before its first ford).
    pub fn warned(&self) -> bool {
        self.warned
    }

    /// The stretch it set off in (see [`Rivers::reading`] for where that
    /// stretch is).
    pub fn start(&self) -> usize {
        usize::from(self.start)
    }

    /// Whether a dam let it go (see [`dams`]).
    pub fn from_dam(&self) -> bool {
        self.dam
    }

    /// A front from stretch `start` at reach `top`, `crest` high there, of
    /// `band`, first reaching a ford at `first`, setting off in `delay`
    /// ticks.
    fn new(start: u16, top: u16, crest: u16, band: Band, first: u16, delay: u32) -> Front {
        Front {
            start,
            top,
            crest,
            band,
            first,
            ticks: 0,
            delay,
            warned: false,
            dam: false,
            stop: NONE,
            stop_reach: 0,
            settled: false,
        }
    }

    /// Ticks since it set off (0 while it waits).
    fn running(&self) -> u32 {
        self.ticks.saturating_sub(self.delay)
    }

    /// Whether it has set off.
    fn moving(&self) -> bool {
        self.ticks >= self.delay
    }

    /// How far it raises the water at `reach`.
    fn rise(&self, reach: u16) -> u16 {
        rise_after(self.running(), self.top, self.crest, reach)
    }
}

/// Where a flash flood is, as told (see [`crate::events::Event::FlashFlood`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stage {
    /// A front is [`WARNING_SECONDS`] from the river's first ford.
    Coming,
    /// The river has shut fords.
    Here,
    /// The water has fallen and the fords are open again.
    Gone,
}

/// What one tick of the rivers changed (see [`Rivers::tick`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Turn {
    /// A front is [`WARNING_SECONDS`] from its first ford.
    pub(crate) coming: bool,
    /// The rivers first shut a ford, or opened the last.
    pub(crate) stage: Option<Stage>,
    /// The water the terrain reads changed.
    pub(crate) water: bool,
    /// Groups whose fords just shut, and just opened.
    shut: Vec<u16>,
    opened: Vec<u16>,
    /// Groups whose fords just rose too high for siege engines, and just
    /// fell again.
    rose: Vec<u16>,
    fell: Vec<u16>,
    /// Floodplain groups that just shut, and just opened.
    plain_shut: Vec<u16>,
    plain_opened: Vec<u16>,
    /// Beds of deep river just bared by low water, and just gone deep.
    bed_opened: Vec<u16>,
    bed_shut: Vec<u16>,
}

/// The way to a neighbour that a flow points.
fn step_of(flow: u8) -> Option<(i32, i32)> {
    // In the order of the eight ways (an eighth of a turn each from east).
    const STEPS: [(i32, i32); 8] = [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ];
    Flow::of(flow).map(|_| STEPS[usize::from(flow & 7)])
}

/// A tile's reach in [`river_reach`] when it is not on a river: still water,
/// dry land, or running water that runs nowhere.
pub const NO_REACH: u16 = NONE;

/// How far up its river each tile of a map `n` a side lies, row by row,
/// through running water (`flow`, one [`Flow`] byte a tile): 0 where the
/// river ends, running off the map or into still water (`under_water` at
/// that tile), counting up from there. [`NO_REACH`] off the rivers, and
/// on running water with no way to an end, which the water engine leaves
/// out (the map checker reports it).
pub fn river_reach(flow: &[u8], n: i32, under_water: impl Fn(i32, i32) -> bool) -> Vec<u16> {
    let at = |x: i32, y: i32| crate::terrain::index_in(n, x, y);
    let xy = |i: usize| (i as i32 % n, i as i32 / n);
    let tiles = flow.len();
    let mut reach = alloc::vec![NONE; tiles];
    let mut queue = Vec::new();
    // Where each river ends: running water that runs off the map, or into
    // still water.
    for i in 0..tiles {
        let Some((dx, dy)) = step_of(flow[i]) else {
            continue;
        };
        let (x, y) = xy(i);
        let ends = match at(x + dx, y + dy) {
            None => true,
            Some(j) => flow[j] == 0 && under_water(x + dx, y + dy),
        };
        if ends {
            reach[i] = 0;
            queue.push(i);
        }
    }
    // How far up each tile lies, through running water.
    let mut head = 0;
    while let Some(&i) = queue.get(head) {
        head += 1;
        let (x, y) = xy(i);
        for (dx, dy) in crate::nav::DIRS {
            if let Some(j) = at(x + dx, y + dy).filter(|&j| flow[j] != 0 && reach[j] == NONE) {
                reach[j] = reach[i].saturating_add(1).min(NONE - 1);
                queue.push(j);
            }
        }
    }
    reach
}

/// Whether front `f` comes down on `reach` of stretch `here`: it set off
/// at or above it, and no closed dam it stops at stands between.
fn reaches(stretches: &[Stretch], f: &Front, here: u16, reach: u16) -> bool {
    let h = &stretches[usize::from(here)];
    h.holds(&stretches[usize::from(f.start)])
        && !(f.stop != NONE
            && h.holds(&stretches[usize::from(f.stop)])
            && (here != f.stop || reach < f.stop_reach))
}

/// The highest any of `fronts` raises the water at `reach` of stretch
/// `here`: only those that set off at or above it count.
fn fronts_rise<'a>(
    stretches: &[Stretch],
    fronts: impl IntoIterator<Item = &'a Front>,
    here: u16,
    reach: u16,
) -> u16 {
    (fronts.into_iter())
        .filter(|f| reaches(stretches, f, here, reach))
        .map(|f| f.rise(reach))
        .max()
        .unwrap_or(0)
}

impl Rivers {
    /// The rivers of `terrain`'s map, `map_tiles` a side, and which of
    /// the `fords` and summer fords (`shallows`), as `(y, x)` tiles, lie
    /// on each.
    pub(crate) fn new(
        terrain: &Terrain,
        nav: &Nav,
        fords: &[(i32, i32)],
        shallows: &[(i32, i32)],
        map_tiles: u32,
        seed: u64,
    ) -> Rivers {
        let flow = terrain.flow_layer();
        let n = map_tiles as i32;
        let none = Rivers {
            seed,
            ..Rivers::default()
        };
        if flow.is_empty() || n == 0 {
            return none;
        }
        let at = |x: i32, y: i32| crate::terrain::index_in(n, x, y);
        let xy = |i: usize| (i as i32 % n, i as i32 / n);
        let tiles = (n * n) as usize;
        let mut reach = river_reach(flow, n, |x, y| terrain.tile_under_water(x, y));
        let mut queue = Vec::new();
        // The stretches: tiles side by side in the same band of reach.
        let band = |i: usize| reach[i] / STRETCH_TILES;
        let mut stretch_of = alloc::vec![NONE; tiles];
        let mut stretches: Vec<Stretch> = Vec::new();
        for start in 0..tiles {
            if reach[start] == NONE || stretch_of[start] != NONE {
                continue;
            }
            if stretches.len() >= usize::from(NONE - 1) {
                break;
            }
            let s = stretches.len() as u16;
            let mut st = Stretch {
                below: NONE,
                tin: 0,
                tout: 0,
                up: NONE,
                own: 0,
                land: 0,
                top: 0,
                river: 0,
                at: xy(start),
            };
            stretch_of[start] = s;
            queue.clear();
            queue.push(start);
            // Halfway along the band, and the nearest tile to it so far.
            let middle = band(start) * STRETCH_TILES + STRETCH_TILES / 2;
            let mut nearest = (reach[start].abs_diff(middle), start);
            while let Some(i) = queue.pop() {
                st.own += 1;
                st.top = st.top.max(reach[i]);
                nearest = nearest.min((reach[i].abs_diff(middle), i));
                let (x, y) = xy(i);
                for (dx, dy) in crate::nav::DIRS {
                    if let Some(j) = at(x + dx, y + dy).filter(|&j| {
                        reach[j] != NONE && stretch_of[j] == NONE && band(j) == band(i)
                    }) {
                        stretch_of[j] = s;
                        queue.push(j);
                    }
                }
            }
            st.at = xy(nearest.1);
            stretches.push(st);
        }
        if stretches.is_empty() {
            return none;
        }
        // Each stretch's stretch below: the lowest-numbered one a band
        // further down that a tile of it touches a step down the river.
        for i in 0..tiles {
            let s = stretch_of[i];
            if s == NONE || reach[i] == 0 || !reach[i].is_multiple_of(STRETCH_TILES) {
                continue;
            }
            let (x, y) = xy(i);
            for (dx, dy) in crate::nav::DIRS {
                let Some(j) = at(x + dx, y + dy) else {
                    continue;
                };
                if reach[j] != NONE && reach[j] + 1 == reach[i] {
                    let below = &mut stretches[usize::from(s)].below;
                    *below = (*below).min(stretch_of[j]);
                }
            }
        }
        // Walk each river's tree from its mouth: places, land, and the
        // stretch above with the most land; and the stretches in the order
        // walked, so each comes before those above it.
        let count = stretches.len();
        let mut order: Vec<u16> = Vec::with_capacity(count);
        let mut above: Vec<Vec<u16>> = alloc::vec![Vec::new(); count];
        for (s, st) in stretches.iter().enumerate() {
            if st.below != NONE {
                above[usize::from(st.below)].push(s as u16);
            }
        }
        let mut place = 0u16;
        let mut river = 0u16;
        let mut stack: Vec<(u16, bool)> = Vec::new();
        for root in 0..count {
            if stretches[root].below != NONE {
                continue;
            }
            stack.push((root as u16, false));
            let this_river = river;
            river += 1;
            while let Some((s, done)) = stack.pop() {
                let su = usize::from(s);
                if done {
                    stretches[su].tout = place.saturating_sub(1);
                    let mut land = stretches[su].own;
                    let mut best = (0, NONE);
                    for &a in &above[su] {
                        let l = stretches[usize::from(a)].land;
                        land += l;
                        if l > best.0 {
                            best = (l, a);
                        }
                    }
                    stretches[su].land = land;
                    stretches[su].up = best.1;
                    continue;
                }
                stretches[su].tin = place;
                stretches[su].river = this_river;
                place = place.saturating_add(1);
                order.push(s);
                stack.push((s, true));
                for &a in above[su].iter().rev() {
                    stack.push((a, false));
                }
            }
        }
        // The fords: each connected group of ford tiles on a river is one,
        // in the stretch of its middle tile up the river; the summer fords
        // join the group of the nearest ford up or down their branch.
        let mut groups: Vec<Group> = Vec::new();
        let mut taken = alloc::vec![false; tiles];
        let mut ford = alloc::vec![false; tiles];
        for &(y, x) in fords {
            if let Some(i) = at(x, y).filter(|&i| stretch_of[i] != NONE) {
                ford[i] = true;
            }
        }
        for &(y0, x0) in fords {
            let Some(start) = at(x0, y0).filter(|&i| ford[i] && !taken[i]) else {
                continue;
            };
            let mut members = Vec::new();
            taken[start] = true;
            queue.clear();
            queue.push(start);
            while let Some(i) = queue.pop() {
                members.push(i);
                let (x, y) = xy(i);
                for (dx, dy) in crate::nav::DIRS {
                    // Side by side only.
                    if dx != 0 && dy != 0 {
                        continue;
                    }
                    if let Some(j) = at(x + dx, y + dy).filter(|&j| ford[j] && !taken[j]) {
                        taken[j] = true;
                        queue.push(j);
                    }
                }
            }
            members.sort_by_key(|&i| (reach[i], i));
            let middle = members[members.len() / 2];
            let tiles_of = members.iter().map(|&i| {
                let (x, y) = xy(i);
                (y, x)
            });
            let reaches = members.iter().map(|&i| reach[i]);
            groups.push(Group {
                stretch: stretch_of[middle],
                first: reaches.clone().max().unwrap_or(0),
                last: reaches.min().unwrap_or(0),
                fords: tiles_of.collect(),
                runs: Vec::new(),
            });
        }
        for &(y, x) in shallows {
            let Some(i) = at(x, y).filter(|&i| stretch_of[i] != NONE) else {
                continue;
            };
            // The nearest ford up or down the same branch of the river.
            let here = stretches[usize::from(stretch_of[i])];
            if let Some(g) = groups
                .iter_mut()
                .filter(|g| {
                    let there = &stretches[usize::from(g.stretch)];
                    here.holds(there) || there.holds(&here)
                })
                .min_by_key(|g| (g.first.abs_diff(reach[i]), g.stretch))
            {
                g.fords.push((y, x));
            }
        }
        for g in &mut groups {
            g.fords.sort_unstable();
            g.runs = crate::flood::runs_of(&g.fords);
        }
        groups.sort_by(|a, b| (a.stretch, &a.fords).cmp(&(b.stretch, &b.fords)));
        let mut ford_tiles: Vec<((i32, i32), u16)> = (groups.iter().enumerate())
            .flat_map(|(g, group)| group.fords.iter().map(move |&t| (t, g as u16)))
            .collect();
        ford_tiles.sort_unstable();
        ford_tiles.dedup_by_key(|t| t.0);
        let (beds, bed_tiles) = low::beds(terrain, nav, n, &reach, &stretch_of);
        let (plains, plain_tiles) = floodplain(terrain, n, &mut reach, &mut stretch_of);
        let fordless = fordless(&stretches, &groups);
        let runs = (groups.iter().map(|g| g.runs.len()))
            .chain(plains.iter().map(|p| p.runs.len()))
            .sum();
        let (groups_n, plains_n) = (groups.len(), plains.len());
        let banks = debris::banks_of(terrain, n, &reach, &stretch_of, count);
        Rivers {
            seed,
            side: n,
            reach: reach.into(),
            stretch_of: stretch_of.into(),
            stretches: stretches.into(),
            order: order.into(),
            groups: groups.into(),
            fordless: fordless.into(),
            threatened: Vec::with_capacity(ford_tiles.len()),
            threat_room: Vec::with_capacity(ford_tiles.len()),
            ford_tiles: ford_tiles.into(),
            plains: plains.into(),
            plain_tiles: plain_tiles.into(),
            plain_shut: alloc::vec![false; plains_n],
            plains_shut: 0,
            dikes: dikes::Dikes::default(),
            store: alloc::vec![0; count],
            levels: Levels::new(count),
            low_room: Vec::with_capacity(count),
            bed_open: alloc::vec![false; beds.len()],
            beds_open: 0,
            high: alloc::vec![false; groups_n],
            shut: alloc::vec![false; groups_n],
            coming: alloc::vec![false; groups_n],
            fronts: [None; MAX_FRONTS],
            threats: 0,
            turn: Turn {
                shut: Vec::with_capacity(groups_n),
                opened: Vec::with_capacity(groups_n),
                rose: Vec::with_capacity(groups_n),
                fell: Vec::with_capacity(groups_n),
                plain_shut: Vec::with_capacity(plains_n),
                plain_opened: Vec::with_capacity(plains_n),
                bed_opened: Vec::with_capacity(beds.len()),
                bed_shut: Vec::with_capacity(beds.len()),
                ..Turn::default()
            },
            beds: beds.into(),
            bed_tiles: bed_tiles.into(),
            runs: Vec::with_capacity(runs),
            debris: debris::Debris::new(banks, groups_n),
            dams: Vec::with_capacity(dams::MAX_DAMS),
            broken: Vec::new(),
        }
    }

    /// Whether the map has rivers: everything here runs only then.
    pub fn any(&self) -> bool {
        !self.stretches.is_empty()
    }

    /// How many fords (groups of ford tiles on a river) there are.
    pub fn fords(&self) -> usize {
        self.groups.len()
    }

    /// How many stretches the rivers have.
    pub fn stretches(&self) -> usize {
        self.stretches.len()
    }

    /// The fronts running now.
    pub fn fronts(&self) -> impl Iterator<Item = &Front> + '_ {
        self.fronts.iter().flatten()
    }

    /// Whether a front is running (or waiting to set off).
    pub fn running(&self) -> bool {
        self.fronts.iter().any(Option::is_some)
    }

    /// Whether the river has shut any ford.
    pub fn shut(&self) -> bool {
        self.shut.iter().any(|&s| s)
    }

    /// How far its store lifts the water of the stretch at tile `(x, y)`
    /// (0 off the rivers).
    pub fn swell(&self, x: i32, y: i32) -> u16 {
        self.stretch_at(x, y).map_or(0, |s| self.levels.swell[s])
    }

    /// The group of ford tile `(x, y)`, if a river's.
    fn group_at(&self, x: i32, y: i32) -> Option<usize> {
        let k = (self.ford_tiles)
            .binary_search_by(|t| t.0.cmp(&(y, x)))
            .ok()?;
        Some(usize::from(self.ford_tiles[k].1))
    }

    /// The floodplain tile `(x, y)`, if it is one.
    fn plain_at(&self, x: i32, y: i32) -> Option<&PlainTile> {
        let k = (self.plain_tiles)
            .binary_search_by(|t| t.at.cmp(&(y, x)))
            .ok()?;
        Some(&self.plain_tiles[k])
    }

    /// Whether the river has shut the ford tile `(x, y)`.
    fn shuts_ford(&self, x: i32, y: i32) -> bool {
        self.group_at(x, y).is_some_and(|g| self.shut[g])
    }

    /// Whether the river has shut the tile `(x, y)`: a ford, or deep
    /// water over its floodplain.
    pub fn shuts(&self, x: i32, y: i32) -> bool {
        self.shuts_ford(x, y)
            || self
                .plain_at(x, y)
                .is_some_and(|t| self.plain_shut[usize::from(t.plain)])
                && !self.kept(x, y)
    }

    /// Whether the river has shut any floodplain.
    pub fn floodplain_shut(&self) -> bool {
        self.plains_shut > 0
    }

    /// Whether the river has shut any tile: a ford or floodplain.
    pub fn flooding(&self) -> bool {
        self.plains_shut > 0 || self.shut()
    }

    /// How many floodplain groups there are, and how many tiles.
    pub fn floodplain(&self) -> (usize, usize) {
        (self.plains.len(), self.plain_tiles.len())
    }

    /// Whether tile `(x, y)` is floodplain (land beside a river, under a
    /// tile above its line).
    pub fn on_floodplain(&self, x: i32, y: i32) -> bool {
        self.plain_at(x, y).is_some()
    }

    /// Whether the river has shut the tile `(x, y)` (see
    /// [`Rivers::shuts`]), or is over a bed low water had bared there (see
    /// [`low`]), and a front is over it, so troops there are swept away
    /// down the river.
    pub fn carries(&self, x: i32, y: i32) -> bool {
        let Some(i) = crate::terrain::index_in(self.side, x, y) else {
            return false;
        };
        (self.shuts(x, y) || (self.on_bed(x, y) && !self.bared(x, y)))
            && fronts_rise(
                &self.stretches,
                self.fronts(),
                self.stretch_of[i],
                self.reach[i],
            ) > 0
    }

    /// The fords and summer fords, as `(row, column)` and sorted, that the
    /// river has shut or a front is coming down on (from its warning till
    /// it reaches them). The computer players keep off them.
    pub fn threatened(&self) -> &[(i32, i32)] {
        &self.threatened
    }

    /// How many times [`Rivers::threatened`] has changed: a mind reads the
    /// list again when this moves.
    pub fn threats(&self) -> u32 {
        self.threats
    }

    /// How many rivers there are (joined rivers are one).
    pub fn river_count(&self) -> usize {
        // (The last stretch walked is in the last river.)
        (self.order.last()).map_or(0, |&s| {
            usize::from(self.stretches[usize::from(s)].river) + 1
        })
    }

    /// The stretch tile `(x, y)` lies in, if it is on a river or its
    /// floodplain.
    pub fn stretch_at(&self, x: i32, y: i32) -> Option<usize> {
        crate::terrain::index_in(self.side, x, y)
            .map(|i| self.stretch_of[i])
            .filter(|&s| s != NONE)
            .map(usize::from)
    }

    /// The stretch below stretch `s` (`None` at a river's mouth, or for
    /// a stretch not under [`Rivers::stretches`]).
    pub fn below(&self, s: usize) -> Option<usize> {
        (self.stretches.get(s))
            .map(|st| st.below)
            .filter(|&b| b != NONE)
            .map(usize::from)
    }

    /// Whether stretch `s` has a ford.
    pub fn has_ford(&self, s: usize) -> bool {
        // (The groups are sorted by stretch.)
        let k = self.groups.partition_point(|g| usize::from(g.stretch) < s);
        self.groups
            .get(k)
            .is_some_and(|g| usize::from(g.stretch) == s)
    }

    /// What the players read of stretch `s` (see [`Reading`]), with the
    /// map-wide flood raising every river `lift` height units.
    ///
    /// # Panics
    ///
    /// If `s` is not under [`Rivers::stretches`].
    pub fn reading(&self, s: usize, lift: u16) -> Reading {
        let st = &self.stretches[s];
        let net = water_rise(
            &self.stretches,
            &self.levels,
            self.fronts(),
            s as u16,
            st.top,
        );
        // The worst front still to reach it (the soonest of equals).
        let coming = (self.fronts())
            .filter_map(|f| self.arriving(s, f))
            .min_by_key(|c| (core::cmp::Reverse(Band::of(c.crest)), c.seconds));
        Reading {
            river: st.river,
            at: st.at,
            rise: lift.saturating_add(net.max(0) as u16),
            low: (-net).max(0) as u16,
            coming,
        }
    }

    /// A tile of stretch `s` about halfway along it, as `(x, y)`: its
    /// [`Reading::at`], without working out the rest.
    ///
    /// # Panics
    ///
    /// If `s` is not under [`Rivers::stretches`].
    pub fn middle(&self, s: usize) -> (i32, i32) {
        self.stretches[s].at
    }

    /// The steps of river from tile `(x, y)` down to its mouth, as
    /// [`dams::Dam::reach`] counts them (`None` off the rivers).
    pub fn reach_at(&self, x: i32, y: i32) -> Option<u16> {
        crate::terrain::index_in(self.side, x, y)
            .filter(|&i| self.stretch_of[i] != NONE)
            .map(|i| self.reach[i])
    }

    /// When front `f` reaches the top of stretch `s`, and how high, if it
    /// is still to come down on it (see [`Reading::coming`]).
    ///
    /// # Panics
    ///
    /// If `s` is not under [`Rivers::stretches`].
    pub fn arriving(&self, s: usize, f: &Front) -> Option<Coming> {
        let st = &self.stretches[s];
        if !reaches(&self.stretches, f, s as u16, st.top) || st.top > f.top {
            return None;
        }
        let ticks = (front_ticks(f.top, st.top) + f.delay).checked_sub(f.ticks)?;
        (ticks > 0).then(|| Coming {
            seconds: ticks.div_ceil(TICKS_PER_SECOND),
            crest: faded(f.crest, f.top - st.top),
        })
    }

    /// How high the rivers stand now over the line of floodplain tile
    /// `(x, y)`'s group, as it is weighed to shut it (the map-wide flood
    /// left out); `None` off the floodplain.
    pub fn over_plain(&self, x: i32, y: i32) -> Option<i32> {
        let p = &self.plains[usize::from(self.plain_at(x, y)?.plain)];
        Some(self.highest(p.stretch, p.first, p.last))
    }

    /// [`Rivers::arriving`] at floodplain tile `(x, y)`'s group instead of
    /// the top of its stretch.
    pub fn arriving_on_plain(&self, x: i32, y: i32, f: &Front) -> Option<Coming> {
        let p = &self.plains[usize::from(self.plain_at(x, y)?.plain)];
        if !reaches(&self.stretches, f, p.stretch, p.first) || p.first > f.top {
            return None;
        }
        let ticks = (front_ticks(f.top, p.first) + f.delay).checked_sub(f.ticks)?;
        (ticks > 0).then(|| Coming {
            seconds: ticks.div_ceil(TICKS_PER_SECOND),
            crest: faded(f.crest, f.top - p.first),
        })
    }

    /// The fords, one group a stretch: the stretch, and its ford tiles
    /// (with any summer fords on it) as `(row, column)`, sorted.
    pub fn ford_groups(&self) -> impl Iterator<Item = (usize, &[(i32, i32)])> + '_ {
        (self.groups.iter()).map(|g| (usize::from(g.stretch), g.fords.as_slice()))
    }

    /// The water the rivers raise, for the terrain (`None` with no
    /// rivers).
    pub(crate) fn water(&self) -> Option<RiverWater> {
        self.any().then(|| RiverWater {
            side: self.side,
            reach: self.reach.clone(),
            stretch_of: self.stretch_of.clone(),
            stretches: self.stretches.clone(),
            levels: self.levels.clone(),
            fronts: [None; MAX_FRONTS],
            most: 0,
            least: 0,
            kept: Vec::new(),
            snags: Vec::with_capacity(self.ford_tiles.len()),
        })
    }

    /// Bring the terrain's copy of the water (made by [`Rivers::water`])
    /// up to date.
    pub(crate) fn write_water(&self, water: &mut RiverWater) {
        water.levels.copy_from(&self.levels);
        water.fronts = self.fronts;
        let swell = self.levels.swell.iter().copied().max().unwrap_or(0);
        let crest = self.fronts().map(|f| f.crest).max().unwrap_or(0);
        water.most = swell.saturating_add(crest);
        water.least = self.levels.lowest();
        self.write_kept(water);
    }

    /// Where a front carries something it sweeps away at tile `(x, y)`:
    /// on down the river by its flow, [`CARRY_TILES`] at most, stopping
    /// at still water or the map's edge.
    /// From floodplain, it is carried from the river tile nearest it.
    pub(crate) fn carried(&self, terrain: &Terrain, x: i32, y: i32) -> (i32, i32) {
        let (flow, n) = (terrain.flow_layer(), self.side);
        let (mut x, mut y) = self.plain_at(x, y).map_or((x, y), |t| t.river);
        for _ in 0..CARRY_TILES {
            let Some(i) = crate::terrain::index_in(n, x, y) else {
                break;
            };
            let Some((dx, dy)) = flow.get(i).and_then(|&f| step_of(f)) else {
                break;
            };
            if crate::terrain::index_in(n, x + dx, y + dy).is_none() {
                break;
            }
            (x, y) = (x + dx, y + dy);
        }
        (x, y)
    }

    /// The runs, to shut or open on the walkable grid, of the floodplain
    /// the last tick shut (`shut`) or opened.
    pub(crate) fn changed_plain_runs(&mut self, shut: bool) -> &[[i32; 4]] {
        let list = if shut {
            &self.turn.plain_shut
        } else {
            &self.turn.plain_opened
        };
        if self.dikes.used() {
            // Walls and banks part the groups: tile by tile.
            let list = if shut {
                &self.dikes.shutting
            } else {
                &self.dikes.opening
            };
            self.runs = crate::flood::runs_of(list);
            return &self.runs;
        }
        gather(&mut self.runs, list, |p| &self.plains[p].runs)
    }

    /// The runs, to shut or open on the walkable grid, of the fords the
    /// last tick shut (`shut`) or opened.
    pub(crate) fn changed_runs(&mut self, shut: bool) -> &[[i32; 4]] {
        let list = if shut {
            &self.turn.shut
        } else {
            &self.turn.opened
        };
        gather(&mut self.runs, list, |g| &self.groups[g].runs)
    }

    /// The runs of the fords the last tick found too high for siege engines
    /// (`high`), or low enough again.
    pub(crate) fn changed_high_runs(&mut self, high: bool) -> &[[i32; 4]] {
        let list = if high {
            &self.turn.rose
        } else {
            &self.turn.fell
        };
        gather(&mut self.runs, list, |g| &self.groups[g].runs)
    }

    /// Whether the ford tile `(x, y)` runs too high for siege engines.
    pub fn too_high_for_engines(&self, x: i32, y: i32) -> bool {
        self.group_at(x, y).is_some_and(|g| self.high[g])
    }

    /// Whether tile `(x, y)` is running water.
    pub(crate) fn runs_at(&self, x: i32, y: i32) -> bool {
        self.stretch_at(x, y).is_some() && !self.on_floodplain(x, y)
    }

    /// Whether the water moves too much to freeze: a front is running, or
    /// rain or melt still swells a stretch (a dam's reservoir lies still).
    pub(crate) fn restless(&self) -> bool {
        let held = |s: usize| {
            self.dam_on(s).is_some() || self.below(s).is_some_and(|b| self.dam_on(b).is_some())
        };
        self.running() || (0..self.stretches.len()).any(|s| self.levels.swell[s] > 0 && !held(s))
    }

    /// One second of the rivers' stores, with rain of `rain` strength
    /// (0 to 255) on ground `wet`, and the spring melt running or not:
    /// each stretch takes its rain and passes a share of its water on.
    pub(crate) fn second(&mut self, rain: u8, wet: u16, melting: bool) {
        if !self.any() {
            return;
        }
        let pour = u64::from(rain) * u64::from(wet.min(WET_FULL)) / u64::from(WET_FULL)
            + if melting { MELT_RAIN } else { 0 };
        // Each stretch comes before those above it, so what flows into it
        // this second flows on only the next.
        for n in 0..self.order.len() {
            let s = self.order[n];
            let st = self.stretches[usize::from(s)];
            let out = match self.dam_on(usize::from(s)) {
                // A dam passes on only what spills over its crest, or
                // drains through its open spillway as its front (the
                // water the front carries goes with it).
                Some(k) => self.hold_back(k, pour * u64::from(st.own)),
                None => {
                    // Jams on the stretch's bridges hold some of it back.
                    let held = 100 - u64::from(self.choke(usize::from(s)));
                    let out = self.store[usize::from(s)].div_ceil(OUTFLOW_DIVISOR) * held / 100;
                    let store = &mut self.store[usize::from(s)];
                    *store = *store + pour * u64::from(st.own) - out;
                    out
                }
            };
            if st.below != NONE {
                self.store[usize::from(st.below)] += out;
            }
        }
        for s in 0..self.stretches.len() {
            self.levels.swell[s] =
                (self.store[s] / self.per_unit(s)).min(u64::from(MAX_SWELL)) as u16;
        }
        self.dam_swell();
        self.low_second();
    }

    /// A storm `spell` began, in `season` (with seasons), on ground `wet`,
    /// with the map's water `rise`n and `snowpack` still to melt: roll once,
    /// from the seed and the spell's start, for a front, and its size.
    /// None on frozen water.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn storm(
        &mut self,
        spell: &Spell,
        season: Option<Season>,
        frozen: bool,
        wet: u16,
        rise: u16,
        snowpack: u32,
    ) -> Option<Band> {
        let w = spell.weather;
        if !self.any() || frozen || w.kind != WeatherKind::Rain || w.strength < STORM_STRENGTH {
            return None;
        }
        let chance: u64 = match season {
            None => 40,
            Some(Season::Spring | Season::Autumn) => 60,
            Some(Season::Summer) => 40,
            Some(Season::Winter) => 15,
        };
        let roll = roll(self.seed, spell.at);
        if roll % 100 >= chance {
            return None;
        }
        // The heavy tail: most small, a few huge.
        // Separate bits of the roll for each choice.
        let mut band = match (roll >> 16 & 0xffff) % 100 {
            0..35 => Band::Minor,
            35..80 => Band::Flood,
            80..96 => Band::Major,
            _ => Band::Catastrophic,
        };
        // Wet ground or a high river makes a bigger one more often.
        let soaked = wet >= crate::flood::FLOOD_WET || rise >= FLOOD_RISE / 2;
        if soaked && (roll >> 32).is_multiple_of(2) {
            band = match band {
                Band::Minor => Band::Flood,
                Band::Flood => Band::Major,
                _ => Band::Catastrophic,
            };
        }
        let mut crest = band.crest();
        if season == Some(Season::Spring) && snowpack >= crate::flood::MELT_MIN {
            // Rain on deep snow.
            crest = crest.saturating_mul(2).min(Band::Catastrophic.crest());
        } else if season == Some(Season::Summer) && wet < crate::flood::EBB_WET {
            crest /= 2;
        }
        let band = Band::of(crest);
        // Which ford's river, or which river without one.
        let (stretch, aim) = self.storm_target(roll >> 40);
        // Up the river's main stem from there, to where it sets off.
        let mut start = stretch;
        let want = aim.saturating_add(SET_OFF_ABOVE);
        loop {
            let st = &self.stretches[usize::from(start)];
            if st.top >= want || st.up == NONE {
                break;
            }
            start = st.up;
        }
        let from = &self.stretches[usize::from(start)];
        let top = from.top.min(want);
        // The first ford it reaches may lie above the one rolled for.
        let first = (self.groups.iter())
            .filter(|g| g.first <= top && self.stretches[usize::from(g.stretch)].holds(from))
            .map(|g| g.first)
            .max()
            .unwrap_or(aim.min(top));
        // Its crest where it sets off, so it is `crest` at the first ford.
        let crest_top = unfaded(crest, top - first);
        let lead = band.lead_seconds() * TICKS_PER_SECOND;
        let delay = lead.saturating_sub(front_ticks(top, first));
        let front = Front::new(start, top, crest_top, band, first, delay);
        // With every storm slot taken, the storm passes with the fronts it
        // has.
        *self.fronts[..STORM_FRONTS]
            .iter_mut()
            .find(|f| f.is_none())? = Some(front);
        Some(band)
    }

    /// The stretch and reach `roll` sends a storm's front down on: a ford,
    /// or halfway along a river without one.
    fn storm_target(&self, roll: u64) -> (u16, u16) {
        let k = (roll % (self.groups.len() + self.fordless.len()) as u64) as usize;
        match self.groups.get(k) {
            Some(g) => (g.stretch, g.first),
            None => {
                let s = self.fordless[k - self.groups.len()];
                (s, self.stretches[usize::from(s)].top)
            }
        }
    }

    /// One tick of the rivers, the map's water `lift` height units above
    /// its line (negative in low water), and whether it is a whole
    /// `second`: the fronts run on, and fords shut and open with the water
    /// over them. Fords are weighed every tick while a front moves, else
    /// once a second.
    pub(crate) fn tick(&mut self, lift: i32, second: bool) -> &Turn {
        let any = self.any();
        let turn = &mut self.turn;
        turn.coming = false;
        turn.stage = None;
        turn.water = second;
        turn.shut.clear();
        turn.opened.clear();
        turn.rose.clear();
        turn.fell.clear();
        turn.plain_shut.clear();
        turn.plain_opened.clear();
        turn.bed_opened.clear();
        turn.bed_shut.clear();
        self.dikes.shutting.clear();
        self.dikes.opening.clear();
        if !any {
            return &self.turn;
        }
        if !self.dams.is_empty() {
            self.stop_fronts();
        }
        let turn = &mut self.turn;
        let mut moving = false;
        for slot in &mut self.fronts {
            let Some(f) = slot else {
                continue;
            };
            f.ticks += 1;
            moving |= f.moving();
            let reached = f.delay + front_ticks(f.top, f.first);
            // A front a closed dam stops above its first ford never
            // reaches it.
            let stopped = f.stop != NONE && f.first < f.stop_reach;
            if !f.warned
                && (f.band >= Band::Flood || f.dam)
                && !stopped
                && f.ticks + WARNING_SECONDS * TICKS_PER_SECOND >= reached
            {
                f.warned = true;
                turn.coming = true;
            }
            // Over once the water has fallen at the river's end.
            let done =
                f.delay + front_ticks(f.top, 0) + (HIGH_SECONDS + FALL_SECONDS) * TICKS_PER_SECOND;
            if f.ticks >= done {
                *slot = None;
                turn.water = true;
            }
        }
        turn.water |= moving;
        if !(moving || second) {
            return &self.turn;
        }
        let was_shut = self.shut();
        for (g, group) in self.groups.iter().enumerate() {
            // The highest the water is anywhere on the ford: a front
            // reaches its top first and falls last at its foot.
            let water = lift + self.highest(group.stretch, group.first, group.last);
            let high = i32::from(if self.high[g] {
                DEEP_RISE / 2
            } else {
                DEEP_RISE
            });
            weigh(
                water >= high,
                g,
                &mut self.high,
                &mut self.turn.rose,
                &mut self.turn.fell,
            );
            let need = (if self.shut[g] {
                FLOOD_RISE / 2
            } else {
                FLOOD_RISE
            })
            .into();
            weigh(
                water >= need,
                g,
                &mut self.shut,
                &mut self.turn.shut,
                &mut self.turn.opened,
            );
        }
        self.weigh_beds(lift);
        if second || (self.fronts()).any(|f| f.running().is_multiple_of(DIKE_TICKS)) {
            self.weigh_dikes(lift);
        }
        if second {
            self.weigh_plains(lift);
            if self.dikes.used() {
                self.part_plains();
            }
        }
        let now_shut = self.shut();
        if now_shut != was_shut {
            self.turn.stage = Some(if now_shut { Stage::Here } else { Stage::Gone });
        }
        // Which fords a warned front is still coming down on.
        let mut changed = !self.turn.shut.is_empty() || !self.turn.opened.is_empty();
        for (g, group) in self.groups.iter().enumerate() {
            let coming = (self.fronts.iter().flatten()).any(|f| {
                f.warned
                    && reaches(&self.stretches, f, group.stretch, group.first)
                    && f.ticks < f.delay + front_ticks(f.top, group.first)
            });
            if coming != self.coming[g] {
                self.coming[g] = coming;
                changed = true;
            }
        }
        if changed {
            self.weigh_threats();
        }
        &self.turn
    }

    /// Shut each floodplain group the water stands [`WADING_DEPTH`] over,
    /// and open each it has fallen [`PLAIN_MARGIN`] under that, with the
    /// map's water `lift`.
    fn weigh_plains(&mut self, lift: i32) {
        for (p, plain) in self.plains.iter().enumerate() {
            let water = lift + self.highest(plain.stretch, plain.first, plain.last);
            let mut need = i32::from(plain.height) + i32::from(WADING_DEPTH);
            if self.plain_shut[p] {
                need -= i32::from(PLAIN_MARGIN);
            }
            let (list, other) = (&mut self.turn.plain_shut, &mut self.turn.plain_opened);
            if weigh(water >= need, p, &mut self.plain_shut, list, other) {
                self.plains_shut = if self.plain_shut[p] {
                    self.plains_shut + 1
                } else {
                    self.plains_shut - 1
                };
            }
        }
    }

    /// The highest the water of `stretch` stands over its line anywhere
    /// from reach `first` down to `last` (a front reaches the top first
    /// and falls last at the foot).
    fn highest(&self, stretch: u16, first: u16, last: u16) -> i32 {
        let at = |r| water_rise(&self.stretches, &self.levels, self.fronts(), stretch, r);
        at(first).max(at(last))
    }

    /// The fords the minds keep off, again, built in the room kept for
    /// them; [`Rivers::threats`] moves when they change.
    fn weigh_threats(&mut self) {
        let mut list = core::mem::take(&mut self.threat_room);
        list.clear();
        for (g, group) in self.groups.iter().enumerate() {
            if self.shut[g] || self.coming[g] || self.debris.fouled[g] {
                list.extend_from_slice(&group.fords);
            }
        }
        list.sort_unstable();
        list.dedup();
        if list != self.threatened {
            self.threats = self.threats.wrapping_add(1);
            core::mem::swap(&mut list, &mut self.threatened);
        }
        self.threat_room = list;
    }

    /// Hashed with the ground only while the rivers hold anything: water
    /// in a store, a shut ford or a front.
    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        if self.store.iter().any(|&s| s > 0) {
            for &s in &self.store {
                h.u64(s);
            }
        }
        if self.high.contains(&true) {
            for &s in &self.high {
                h.u8(u8::from(s));
            }
        }
        if self.shut() {
            for &s in &self.shut {
                h.u8(u8::from(s));
            }
        }
        if self.plains_shut > 0 {
            for &s in &self.plain_shut {
                h.u8(u8::from(s));
            }
        }
        for f in self.fronts.iter().flatten() {
            h.u16(f.start);
            h.u16(f.top);
            h.u16(f.crest);
            h.u32(f.ticks);
            h.u32(f.delay);
            h.u8(u8::from(f.warned));
            // Hashed only once a dam has a part in it.
            if f.dam || f.stop != NONE || f.settled {
                h.u8(u8::from(f.dam) | u8::from(f.settled) << 1);
                h.u16(f.stop);
                h.u16(f.stop_reach);
            }
        }
        self.debris.hash_into(h);
        self.hash_dams(h);
        self.hash_low(h);
        self.hash_dikes(h);
    }
}

/// The water the rivers raise, as the terrain reads it.
#[derive(Clone, Debug)]
pub(crate) struct RiverWater {
    side: i32,
    reach: Arc<[u16]>,
    stretch_of: Arc<[u16]>,
    stretches: Arc<[Stretch]>,
    levels: Levels,
    fronts: [Option<Front>; MAX_FRONTS],
    /// The most it raises the water anywhere, and the most dams drop it,
    /// height units.
    most: u16,
    least: u16,
    /// The floodplain tiles walls and banks keep dry, as `(y, x)`, sorted
    /// (see [`dikes`]).
    kept: Vec<(i32, i32)>,
    /// The ford tiles snagged with debris, as `(y, x)`, sorted (see
    /// [`debris`]).
    snags: Vec<(i32, i32)>,
}

impl RiverWater {
    /// The most it raises the water anywhere: no tile higher than that
    /// above the line need ask.
    pub(crate) fn most(&self) -> u16 {
        self.most
    }

    /// Whether it moves the water anywhere, up or down.
    pub(crate) fn moves(&self) -> bool {
        self.most > 0 || self.least > 0
    }

    /// Whether tile `(x, y)` is a ford snagged with debris: slow to wade.
    pub(crate) fn snagged(&self, x: i32, y: i32) -> bool {
        self.snags.binary_search(&(y, x)).is_ok()
    }

    /// Whether walls or banks keep the water off tile `(x, y)`.
    pub(crate) fn keeps(&self, x: i32, y: i32) -> bool {
        !self.kept.is_empty() && self.kept.binary_search(&(y, x)).is_ok()
    }

    /// How far it raises the water on tile `(x, y)` (negative: how far a
    /// dam above drops it).
    pub(crate) fn rise_at(&self, x: i32, y: i32) -> i32 {
        let Some(i) = crate::terrain::index_in(self.side, x, y) else {
            return 0;
        };
        let s = self.stretch_of[i];
        if s == NONE || self.keeps(x, y) {
            return 0;
        }
        water_rise(
            &self.stretches,
            &self.levels,
            self.fronts.iter().flatten(),
            s,
            self.reach[i],
        )
    }
}

/// What the players read of a stretch of river (see [`Rivers::reading`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    /// Its river, counted from 0 (under [`Rivers::river_count`]).
    pub river: u16,
    /// A tile of it about halfway along it, as `(x, y)`.
    pub at: (i32, i32),
    /// How far its water stands above the map's line at its top, height
    /// units: the map-wide flood, its swell and any front over it.
    pub rise: u16,
    /// How far a dam above has dropped it under the line there, height
    /// units (see [`low`]).
    pub low: u16,
    /// The worst front still to reach it (the soonest of the biggest
    /// band), if one is running or waiting.
    pub coming: Option<Coming>,
}

/// A front on its way to a stretch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coming {
    /// Seconds until its crest reaches the stretch's top.
    pub seconds: u32,
    /// Its crest there, height units ([`Band::of`] tells its band).
    pub crest: u16,
}

/// How high a river runs, as its gauge reads (docs/39-water-engine.md,
/// "What the player sees").
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Gauge {
    /// Below its line in a dry summer.
    Low,
    /// At its line, or barely over it.
    Normal,
    /// Up: wading in it is deeper and slower ([`DEEP_RISE`] or more).
    Up,
    /// Over its fords ([`FLOOD_RISE`] or more).
    InFlood,
    /// Over its banks (half a tile or more).
    Bursting,
}

/// The rise at which wading gets deeper and slower: a tenth of a tile
/// (a minor flood; docs/39-water-engine.md, section 2).
pub const DEEP_RISE: u16 = (HEIGHT_UNITS / 10) as u16;

impl Gauge {
    /// The gauge of water `rise` height units above the line, or `low`
    /// below it.
    pub const fn of(rise: u16, low: u16) -> Gauge {
        if rise as u32 >= HEIGHT_UNITS / 2 {
            Gauge::Bursting
        } else if rise >= FLOOD_RISE {
            Gauge::InFlood
        } else if rise >= DEEP_RISE {
            Gauge::Up
        } else if low > 0 && rise == 0 {
            Gauge::Low
        } else {
            Gauge::Normal
        }
    }
}

/// For each river none of `groups` is a ford of, the stretch halfway up its
/// main stem.
fn fordless(stretches: &[Stretch], groups: &[Group]) -> Vec<u16> {
    let river = |s: u16| stretches[usize::from(s)].river;
    (0..stretches.len() as u16)
        .filter(|&s| stretches[usize::from(s)].below == NONE)
        .filter(|&s| groups.iter().all(|g| river(g.stretch) != river(s)))
        .map(|mouth| {
            let up = |s: &u16| Some(stretches[usize::from(*s)].up).filter(|&u| u != NONE);
            let long = core::iter::successors(Some(mouth), up).count();
            core::iter::successors(Some(mouth), up)
                .nth(long / 2)
                .unwrap_or(mouth)
        })
        .collect()
}

/// Gather into `runs` the runs of each of `list`, by `of`.
fn gather<'a>(
    runs: &'a mut Vec<[i32; 4]>,
    list: &[u16],
    of: impl Fn(usize) -> &'a [[i32; 4]],
) -> &'a [[i32; 4]] {
    runs.clear();
    for &i in list {
        runs.extend_from_slice(of(usize::from(i)));
    }
    runs
}

/// Set `shut[i]` to `now`: if that changes it, `i` goes on `shuts` or
/// `opens`, and returns true.
fn weigh(
    now: bool,
    i: usize,
    shut: &mut [bool],
    shuts: &mut Vec<u16>,
    opens: &mut Vec<u16>,
) -> bool {
    if now == shut[i] {
        return false;
    }
    shut[i] = now;
    if now { shuts } else { opens }.push(i as u16);
    true
}

/// The floodplain of the rivers on `terrain`'s map, `n` tiles a side
/// (see the module docs): its groups, by stretch, [`BED_REACH`] tiles of
/// reach (so a dam parts them) and height band, and its
/// tiles, sorted. Each floodplain tile takes the `reach` and `stretch_of`
/// of the river tile nearest it.
fn floodplain(
    terrain: &Terrain,
    n: i32,
    reach: &mut [u16],
    stretch_of: &mut [u16],
) -> (Vec<Plain>, Vec<PlainTile>) {
    let at = |x: i32, y: i32| crate::terrain::index_in(n, x, y);
    let xy = |i: usize| (i as i32 % n, i as i32 / n);
    // Out from every river tile over dry land, nearest first, measured
    // against that river's own water (docs/27 stage 5).
    let mut from = alloc::vec![u32::MAX; reach.len()];
    let mut steps = alloc::vec![0u8; reach.len()];
    let mut queue: Vec<usize> = (0..reach.len()).filter(|&i| reach[i] != NONE).collect();
    for &i in &queue {
        from[i] = i as u32;
    }
    let mut found: Vec<((u16, u16, u16), usize)> = Vec::new();
    let mut head = 0;
    while let Some(&i) = queue.get(head) {
        head += 1;
        if steps[i] >= PLAIN_TILES {
            continue;
        }
        let (x, y) = xy(i);
        for (dx, dy) in crate::nav::DIRS {
            let Some(j) = at(x + dx, y + dy) else {
                continue;
            };
            if from[j] != u32::MAX || terrain.tile_under_water(x + dx, y + dy) {
                continue;
            }
            // Only over land a flood could reach: not over a ridge, and only
            // land whose own water is this river's (a highland river's
            // shore, or any land by a low one), so the water the flood
            // stands at there is the water `Terrain::wet` reads.
            let line = terrain.level_of(from[i] as usize);
            if terrain.level_of(j) != line {
                continue;
            }
            let above =
                terrain.height(gc_fixed::FxVec2::from_ints(x + dx, y + dy)) - i32::from(line);
            if !(0..HEIGHT_UNITS as i32).contains(&above) {
                continue;
            }
            from[j] = from[i];
            steps[j] = steps[i] + 1;
            queue.push(j);
            let band = above as u16 / PLAIN_STEP;
            let r = from[j] as usize;
            found.push(((stretch_of[r], reach[r] / BED_REACH, band), j));
        }
    }
    found.sort_unstable();
    let mut plains: Vec<Plain> = Vec::new();
    let mut tiles: Vec<PlainTile> = Vec::with_capacity(found.len());
    for run in found.chunk_by(|a, b| a.0 == b.0) {
        let (stretch, _, band) = run[0].0;
        let p = plains.len() as u16;
        let mut cells: Vec<(i32, i32)> = Vec::with_capacity(run.len());
        let (mut first, mut last) = (0, NONE);
        for &(_, j) in run {
            let r = from[j] as usize;
            (first, last) = (first.max(reach[r]), last.min(reach[r]));
            let (x, y) = xy(j);
            cells.push((y, x));
            tiles.push(PlainTile {
                at: (y, x),
                plain: p,
                river: xy(r),
            });
        }
        // (Already in order: `found` is sorted by tile, row by row.)
        plains.push(Plain {
            stretch,
            height: band * PLAIN_STEP + PLAIN_STEP / 2,
            first,
            last,
            runs: crate::flood::runs_of(&cells),
        });
    }
    for t in &tiles {
        let (y, x) = t.at;
        let (j, r) = (at(x, y), at(t.river.0, t.river.1));
        if let (Some(j), Some(r)) = (j, r) {
            reach[j] = reach[r];
            stretch_of[j] = stretch_of[r];
        }
    }
    tiles.sort_unstable_by_key(|t| t.at);
    (plains, tiles)
}

/// A crest of `crest` once it has run `ran` tiles: an eighth lower every
/// [`CREST_FADE_TILES`], at most by half.
fn faded(crest: u16, ran: u16) -> u16 {
    (u32::from(crest) * (FADE_WHOLE - fade_of(ran)) / FADE_WHOLE) as u16
}

/// The crest that has faded to `crest` after running `ran` tiles.
fn unfaded(crest: u16, ran: u16) -> u16 {
    (u32::from(crest) * FADE_WHOLE / (FADE_WHOLE - fade_of(ran))).min(u32::from(u16::MAX)) as u16
}

const FADE_WHOLE: u32 = 8 * CREST_FADE_TILES;

fn fade_of(ran: u16) -> u32 {
    u32::from(ran).min(FADE_WHOLE / 2)
}

/// Ticks from a front setting off at `top` until it reaches `reach`.
fn front_ticks(top: u16, reach: u16) -> u32 {
    u32::from(top.saturating_sub(reach)) * TICKS_PER_SECOND / WAVE_TILES_PER_SECOND
}

/// How far a front `ticks` running that set off at `top` with `crest`
/// has raised the water at `reach`: nothing above where it set off or
/// before it gets there, the crest (fading on the way down) for a while,
/// then falling.
fn rise_after(ticks: u32, top: u16, crest: u16, reach: u16) -> u16 {
    if reach > top {
        return 0;
    }
    let Some(since) = ticks.checked_sub(front_ticks(top, reach)) else {
        return 0;
    };
    let crest = u32::from(faded(crest, top - reach));
    let (high, fall) = (
        HIGH_SECONDS * TICKS_PER_SECOND,
        FALL_SECONDS * TICKS_PER_SECOND,
    );
    if since < high {
        crest as u16
    } else if since < high + fall {
        (crest * (high + fall - since) / fall) as u16
    } else {
        0
    }
}

/// A roll from the match seed and a tick: no random stream moves.
fn roll(seed: u64, tick: u32) -> u64 {
    crate::fire::splitmix(seed ^ u64::from(tick).rotate_left(29) ^ 0xf1a5_4f10_0d00_0000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_water_rises_only_below_where_the_front_set_off() {
        assert_eq!(rise_after(1, 5, 100, 5), 100);
        assert_eq!(rise_after(1, 5, 100, 6), 0);
        // Not yet reached further down.
        assert_eq!(rise_after(1, 5, 100, 0), 0);
    }

    #[test]
    fn the_water_falls_after_it_has_been_high() {
        let high = HIGH_SECONDS * TICKS_PER_SECOND;
        let fall = FALL_SECONDS * TICKS_PER_SECOND;
        assert_eq!(rise_after(0, 10, 80, 10), 80);
        assert_eq!(rise_after(high + fall / 2, 10, 80, 10), 40);
        assert_eq!(rise_after(high + fall, 10, 80, 10), 0);
    }

    #[test]
    fn the_crest_fades_down_the_river() {
        let far = front_ticks(128, 0);
        // An eighth lower after 128 tiles.
        assert_eq!(rise_after(far, 128, 800, 0), 700);
    }

    #[test]
    fn bands_follow_their_crests() {
        for band in [Band::Minor, Band::Flood, Band::Major, Band::Catastrophic] {
            assert_eq!(Band::of(band.crest()), band);
        }
        assert!(Band::Flood.crest() >= FLOOD_RISE);
        assert!(Band::Minor.crest() < FLOOD_RISE);
    }
}
