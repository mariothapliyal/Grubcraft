//! Titan Events (docs/47-the-reach-lives.md, stage 4; docs/04-economy.md,
//! "Titan events"): the land itself moving under a Conquest match.
//!
//! - **Tremor** at [`TREMOR_MINUTES`]: a beacon stands [`BEACON_SECS`] over
//!   the next Bloodseep site, then the ground opens there: a Grub seep
//!   holding [`BLOODSEEP_GRUB`] that is gathered at [`BLOODSEEP_PERCENT`]
//!   of a seep's rate. The sites come in Tremor order (the game puts the
//!   one furthest from every start first, so it is always contested); each
//!   is a node of the economy from the start, sealed, so nothing is built
//!   on it, until its Tremor. Regiments standing within [`SEEP_TILES`] of
//!   it are sent out of the way [`CLEAR_SECS`] before it opens.
//! - **Marrow Bloom**, from [`BLOOM_FROM_MINUTES`], every
//!   [`BLOOM_EVERY_MINUTES`] (drawn): one creep-guarded vein that is no
//!   longer full fills again.
//! - **Heartbeat** every [`HEARTBEAT_MINUTES`]: for [`HEARTBEAT_SECS`],
//!   every regiment within [`HEARTBEAT_TILES`] of the Titan's Heart, of any
//!   side, heals [`HEARTBEAT_HP`] a soldier a second and gains
//!   [`HEARTBEAT_MORALE`] morale a second.
//!
//! Every time is scaled by the match's tempo as the Heart's unlock is. The
//! draws come from the match seed's own stream ([`crate::streams::TITAN`]);
//! everything is reserved when the match starts and hashed.

use alloc::vec::Vec;
use gc_fixed::{Fx, FxVec2, Pcg32};

use crate::events::Event;
use crate::generals::near;
use crate::{PlayerId, StateHasher, TICKS_PER_SECOND};

/// The most Bloodseep sites a match keeps.
pub const MAX_BLOODSEEPS: usize = 8;
/// The most blooming veins a match keeps.
pub const MAX_BLOOMS: usize = 64;
/// What a Bloodseep holds before it runs to dregs.
pub const BLOODSEEP_GRUB: u32 = 5000;
/// A Bloodseep's gathering rate, percent of a seep's.
pub const BLOODSEEP_PERCENT: u32 = 200;
/// When the Tremors come, minutes at Standard tempo.
pub const TREMOR_MINUTES: [u32; 3] = [12, 24, 36];
/// How long the beacon stands before the ground opens, seconds.
pub const BEACON_SECS: u32 = 60;
/// Regiments on a Bloodseep's ground are sent off this long before it
/// opens, seconds.
pub const CLEAR_SECS: u32 = 5;
/// How long before a Tremor's beacon a hermit's word shows its site,
/// seconds (see [`crate::sites`]).
pub const FORETELL_SECS: u32 = 60;
/// The ground a Bloodseep opens on, tiles from its middle.
pub const SEEP_TILES: i32 = 3;
/// Marrow Blooms come from this minute, at Standard tempo.
pub const BLOOM_FROM_MINUTES: u32 = 15;
/// And then every so many minutes, drawn from this range.
pub const BLOOM_EVERY_MINUTES: (u32, u32) = (4, 7);
/// The Heart beats this often, minutes at Standard tempo.
pub const HEARTBEAT_MINUTES: u32 = 10;
/// And beats for this long, seconds.
pub const HEARTBEAT_SECS: u32 = 30;
/// Regiments this near the Heart's middle feel it, tiles.
pub const HEARTBEAT_TILES: i32 = 16;
/// Hit points a soldier gets back each second of a Heartbeat.
pub const HEARTBEAT_HP: u16 = 1;
/// Morale a regiment gains each second of a Heartbeat, in the morale
/// scale's tenths (see [`crate::morale::SCALE`]).
pub const HEARTBEAT_MORALE: i16 = 2 * crate::morale::SCALE;

const MINUTE: u32 = 60 * TICKS_PER_SECOND;
/// The latest a Tremor may be asked for (a recording may say anything).
const MOST_MINUTES: u32 = 24 * 60;

/// What a match's Titan Events are given (see the module docs).
#[derive(Clone, Copy, Debug, Default)]
pub struct TitanSetup<'a> {
    /// The Bloodseep sites, in the order the Tremors open them.
    pub bloodseeps: &'a [FxVec2],
    /// The creep-guarded veins a Bloom can fill, by node index.
    pub blooms: &'a [u16],
}

/// A Bloodseep site as the game sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeepView {
    pub at: FxVec2,
    /// Its node in the economy.
    pub node: u16,
    /// The next to open, at this tick (its beacon stands the last
    /// [`BEACON_SECS`] before).
    pub opens: Option<u32>,
    pub open: bool,
    /// When it opened, if it has.
    pub opened_at: Option<u32>,
}

/// The Titan Events of a match (empty, and off, when it has none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Titan {
    /// The Bloodseep sites in Tremor order.
    seeps: Vec<FxVec2>,
    /// Bloodseep `k` is node `first + k`.
    first: u16,
    /// How many have opened.
    opened: u8,
    /// When each Tremor opens its site, ticks.
    tremors: [u32; 3],
    blooms: Vec<u16>,
    next_bloom: u32,
    heart: Option<FxVec2>,
    /// The Heart beats every `beat_every` ticks, for [`HEARTBEAT_SECS`].
    beat_every: u32,
    rng: Pcg32,
    /// The match's tempo (see [`crate::ConquestSetup::build_percent`]).
    tempo: u32,
    on: bool,
    /// The players a hermit has told where the next Tremor opens, a bit
    /// each (see [`crate::sites`]); cleared when it opens.
    pub(crate) foretold: u8,
}

impl Default for Titan {
    fn default() -> Titan {
        Titan {
            seeps: Vec::new(),
            first: 0,
            opened: 0,
            tremors: [0; 3],
            blooms: Vec::new(),
            next_bloom: 0,
            heart: None,
            beat_every: 0,
            rng: Pcg32::new(0, crate::streams::TITAN),
            tempo: 100,
            on: false,
            foretold: 0,
        }
    }
}

impl Titan {
    /// No events yet, drawing from the match seed `seed` once they start.
    pub(crate) fn seeded(seed: u64) -> Titan {
        Titan {
            rng: Pcg32::new(seed, crate::streams::TITAN),
            ..Titan::default()
        }
    }

    /// The events start for `setup`, the Bloodseeps being nodes from
    /// `first`, in a match of tempo `build_percent` with the Heart at
    /// `heart` and the Tremors at `tremor_minutes`.
    pub(crate) fn start(
        &mut self,
        setup: &TitanSetup,
        first: usize,
        heart: Option<FxVec2>,
        build_percent: u32,
        tremor_minutes: [u32; 3],
    ) {
        // Clamped as production clamps it, and on whole seconds, as the
        // events are looked at once a second.
        let build_percent = build_percent.clamp(10, 1000);
        let scale = |t: u32| {
            let t = crate::conquest::at_tempo(t, build_percent);
            (t - t % TICKS_PER_SECOND).max(TICKS_PER_SECOND)
        };
        let mut rng = self.rng.clone();
        let seeps: Vec<FxVec2> = setup
            .bloodseeps
            .iter()
            .take(MAX_BLOODSEEPS)
            .copied()
            .collect();
        let next_bloom = scale(BLOOM_FROM_MINUTES * MINUTE) + bloom_gap(&mut rng, build_percent);
        *self = Titan {
            seeps,
            first: first as u16,
            opened: 0,
            tremors: tremor_minutes.map(|m| scale(m.min(MOST_MINUTES) * MINUTE)),
            blooms: setup.blooms.iter().take(MAX_BLOOMS).copied().collect(),
            next_bloom,
            heart,
            beat_every: scale(HEARTBEAT_MINUTES * MINUTE),
            rng,
            tempo: build_percent,
            on: true,
            foretold: 0,
        };
    }

    /// A hermit tells player `p` where the next Tremor opens.
    pub(crate) fn tell(&mut self, p: PlayerId) {
        self.foretold |= 1 << p;
    }

    /// Whether a hermit has told player `p` where the next Tremor opens.
    pub fn told(&self, p: PlayerId) -> bool {
        self.foretold >> p & 1 == 1
    }

    /// Whether the match has Titan Events.
    pub fn on(&self) -> bool {
        self.on
    }

    /// Whether the Heart is beating at tick `now`.
    pub fn beating(&self, now: u32) -> bool {
        self.on
            && self.heart.is_some()
            && self.beat_every > 0
            && now >= self.beat_every
            && now % self.beat_every < HEARTBEAT_SECS * TICKS_PER_SECOND
    }

    /// When the next Tremor opens a site, if one is to come.
    pub(crate) fn next_tremor(&self) -> Option<u32> {
        let k = usize::from(self.opened);
        (k < self.seeps.len()).then(|| self.tremors.get(k).copied())?
    }

    /// The Bloodseep sites, in Tremor order.
    pub fn seeps(&self) -> impl Iterator<Item = SeepView> + '_ {
        let next = self.next_tremor();
        (self.seeps.iter().enumerate()).map(move |(k, &at)| SeepView {
            at,
            node: self.first + k as u16,
            opens: next.filter(|_| k == usize::from(self.opened)),
            open: k < usize::from(self.opened),
            opened_at: (k < usize::from(self.opened))
                .then(|| self.tremors.get(k).copied())
                .flatten(),
        })
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        if !self.on {
            return;
        }
        h.u32(self.seeps.len() as u32);
        h.u16(self.first);
        h.u8(self.opened);
        h.u8(self.foretold);
        h.u32(self.next_bloom);
        let (state, inc) = self.rng.raw_state();
        h.u64(state);
        h.u64(inc);
    }
}

/// The ticks to the next Bloom, drawn.
fn bloom_gap(rng: &mut Pcg32, build_percent: u32) -> u32 {
    let (lo, hi) = BLOOM_EVERY_MINUTES;
    let minutes = lo + rng.below(hi - lo + 1);
    crate::conquest::at_tempo(minutes * MINUTE, build_percent)
}

impl crate::World {
    /// The Bloodseep site a beacon stands over at tick `now`, if any.
    pub fn beacon_at(&self, now: u32) -> Option<SeepView> {
        let beacon = BEACON_SECS * TICKS_PER_SECOND;
        (self.titan.seeps()).find(|s| s.opens.is_some_and(|t| now + beacon >= t && now < t))
    }

    /// The Bloodseep site a hermit has told player `p` of, at tick `now`:
    /// the next Tremor's, from [`FORETELL_SECS`] before its beacon.
    pub fn foretold(&self, p: PlayerId, now: u32) -> Option<SeepView> {
        if !self.titan.told(p) {
            return None;
        }
        let early = (BEACON_SECS + FORETELL_SECS) * TICKS_PER_SECOND;
        (self.titan.seeps()).find(|s| s.opens.is_some_and(|t| now + early >= t && now < t))
    }

    /// The next Bloodseep site player `p` knows of at tick `now`: the one
    /// with a beacon, or the one a hermit told them of before that.
    pub fn coming_seep(&self, p: PlayerId, now: u32) -> Option<SeepView> {
        self.beacon_at(now).or_else(|| self.foretold(p, now))
    }

    /// The match's Titan Events.
    pub fn titan(&self) -> &Titan {
        &self.titan
    }

    /// A tick goes by for the Titan Events (see the module docs).
    pub(crate) fn tend_titan(&mut self) {
        if !self.titan.on || !self.tick.is_multiple_of(TICKS_PER_SECOND) {
            return;
        }
        let now = self.tick;
        self.tremor(now);
        self.bloom(now);
        if self.titan.beating(now) {
            self.heartbeat(now);
        }
    }

    /// The next Tremor's beacon, its ground cleared, and its opening.
    fn tremor(&mut self, now: u32) {
        let Some(at_tick) = self.titan.next_tremor() else {
            return;
        };
        let k = usize::from(self.titan.opened);
        let at = self.titan.seeps[k];
        let beacon = BEACON_SECS * TICKS_PER_SECOND;
        let clear = CLEAR_SECS * TICKS_PER_SECOND;
        if now + beacon == at_tick {
            self.events
                .hamlet(Event::TremorBeacon { seep: k as u8, at });
        }
        if now + clear == at_tick {
            self.clear_seep_ground(at);
        }
        if now >= at_tick {
            let node = self.titan.first + k as u16;
            self.titan.opened += 1;
            self.titan.foretold = 0;
            if let Some(c) = &mut self.conquest {
                c.economy.unseal(usize::from(node));
            }
            self.events.hamlet(Event::BloodseepOpened {
                seep: k as u8,
                node,
                at,
            });
        }
    }

    /// Every regiment standing within [`SEEP_TILES`] of `at` and doing
    /// nothing is sent just beyond it, straight away from its middle.
    fn clear_seep_ground(&mut self, at: FxVec2) {
        let out = Fx::from_int(SEEP_TILES + 2);
        for i in 0..self.regiments.alive.len() {
            let regs = &self.regiments;
            // Only those standing idle: one on the march goes on its way, and
            // so does one that waits for the water to let it on.
            if !regs.fit(i) || !near(regs.position[i], at, SEEP_TILES) {
                continue;
            }
            if regs.engaged[i].is_some() || !self.free(i) || self.held_by_water(i) {
                continue;
            }
            let away = regs.position[i] - at;
            let way = if away.length() > Fx::from_ratio(1, 4) {
                away.normalized()
            } else {
                FxVec2::from_ints(1, 0)
            };
            let h = regs.handle(i);
            self.march(
                h,
                crate::orders::Step::Move {
                    target: at + way * out,
                    facing: None,
                    files: 0,
                    pace: Fx::ZERO,
                    hunt: false,
                    brigade: 0,
                },
            );
        }
    }

    /// A Marrow Bloom, when one is due: a guarded vein no longer full,
    /// drawn, fills again.
    fn bloom(&mut self, now: u32) {
        if now < self.titan.next_bloom {
            return;
        }
        let gap = bloom_gap(&mut self.titan.rng, self.titan.tempo);
        self.titan.next_bloom = now + gap;
        let Some(c) = &mut self.conquest else { return };
        let wanting = |n: &u16| c.economy.below_full(usize::from(*n));
        let count = self.titan.blooms.iter().filter(|n| wanting(n)).count();
        if count == 0 {
            return;
        }
        let pick = self.titan.rng.below(count as u32) as usize;
        let Some(&node) = self.titan.blooms.iter().filter(|n| wanting(n)).nth(pick) else {
            return;
        };
        let at = c.economy.refill(usize::from(node));
        self.events.hamlet(Event::MarrowBloom { node, at });
    }

    /// A second of the Heart's beat: every regiment near it heals and takes
    /// heart.
    fn heartbeat(&mut self, now: u32) {
        let Some(heart) = self.titan.heart else {
            return;
        };
        if now.is_multiple_of(self.titan.beat_every) {
            self.events.hamlet(Event::Heartbeat { at: heart });
        }
        for i in 0..self.regiments.alive.len() {
            let regs = &self.regiments;
            if !regs.alive[i]
                || regs.models[i] == 0
                || !near(regs.position[i], heart, HEARTBEAT_TILES)
            {
                continue;
            }
            let full = crate::heroes::full_hp(regs, &self.units[usize::from(regs.unit[i])], i);
            self.regiments.mend(i, HEARTBEAT_HP, full);
            crate::morale::lift(&mut self.regiments, i, HEARTBEAT_MORALE);
        }
    }
}
