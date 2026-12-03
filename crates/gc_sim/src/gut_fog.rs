//! Gut Fog (docs/47-the-reach-lives.md, stage 4; docs/04-economy.md): a
//! map setting, banks of fog that drift over the low ground.
//!
//! - **Banks.** Light fog has [`LIGHT_BANKS`], heavy [`HEAVY_BANKS`], each
//!   [`BANK_TILES`] across from its middle. Each starts on a low-ground
//!   point the game gives (drawn), and every [`DRIFT_SECS`] (drawn from the
//!   range) sets off for another, at [`DRIFT_PACE`].
//! - **Sight.** Seeing into, out of or within a bank reaches half as far,
//!   for regiments and buildings alike, in fog of war and in cover (see
//!   [`crate::vision`]). Fog never changes movement.
//!
//! The draws come from the match seed's own stream
//! ([`crate::streams::GUT_FOG`]); everything is reserved at the start and
//! hashed.

use alloc::vec::Vec;
use gc_fixed::{Fx, FxVec2, Pcg32};

use crate::{StateHasher, TICKS_PER_SECOND};

/// Banks in light fog.
pub const LIGHT_BANKS: u8 = 2;
/// Banks in heavy fog.
pub const HEAVY_BANKS: u8 = 4;
/// A bank's reach from its middle, tiles.
pub const BANK_TILES: i32 = 16;
/// How often a bank moves on, seconds, drawn from this range.
pub const DRIFT_SECS: (u32, u32) = (180, 300);
/// How fast a bank drifts, tiles a second.
pub const DRIFT_PACE: Fx = Fx::from_ratio(1, 2);
/// The most low-ground points a match keeps.
pub const MAX_LOW: usize = 32;

/// How much Gut Fog a match has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum GutFogLevel {
    #[default]
    Off,
    Light,
    Heavy,
}

impl GutFogLevel {
    pub const ALL: [GutFogLevel; 3] = [GutFogLevel::Off, GutFogLevel::Light, GutFogLevel::Heavy];

    pub fn from_u8(v: u8) -> Option<GutFogLevel> {
        GutFogLevel::ALL.get(usize::from(v)).copied()
    }

    /// How many banks it has.
    pub fn banks(self) -> u8 {
        match self {
            GutFogLevel::Off => 0,
            GutFogLevel::Light => LIGHT_BANKS,
            GutFogLevel::Heavy => HEAVY_BANKS,
        }
    }
}

/// What a match's Gut Fog is given.
#[derive(Clone, Copy, Debug, Default)]
pub struct GutFogSetup<'a> {
    pub level: GutFogLevel,
    /// Low-ground points the banks drift between.
    pub low: &'a [FxVec2],
}

/// A bank of fog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bank {
    pub at: FxVec2,
    /// Where it drifts to.
    pub to: FxVec2,
    /// When it next sets off somewhere new.
    pub moves: u32,
}

/// The match's fog banks (none without Gut Fog).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GutFog {
    pub(crate) banks: Vec<Bank>,
    low: Vec<FxVec2>,
    rng: Pcg32,
}

impl GutFog {
    /// No fog yet, drawing from the match seed `seed` once it starts.
    pub(crate) fn seeded(seed: u64) -> GutFog {
        GutFog {
            banks: Vec::new(),
            low: Vec::new(),
            rng: Pcg32::new(seed, crate::streams::GUT_FOG),
        }
    }

    /// The fog starts as `setup` gives it.
    pub(crate) fn start(&mut self, setup: &GutFogSetup) {
        self.low = setup.low.iter().take(MAX_LOW).copied().collect();
        let n = if self.low.is_empty() {
            0
        } else {
            setup.level.banks()
        };
        self.banks = Vec::with_capacity(usize::from(n));
        for _ in 0..n {
            let at = self.draw_low();
            let moves = self.draw_wait(0);
            self.banks.push(Bank { at, to: at, moves });
        }
    }

    fn draw_low(&mut self) -> FxVec2 {
        let k = self.rng.below(self.low.len() as u32) as usize;
        self.low[k]
    }

    fn draw_wait(&mut self, now: u32) -> u32 {
        let (lo, hi) = DRIFT_SECS;
        now + (lo + self.rng.below(hi - lo + 1)) * TICKS_PER_SECOND
    }

    /// A second goes by: banks due set off, and every bank drifts.
    pub(crate) fn tend(&mut self, now: u32) {
        for b in 0..self.banks.len() {
            if now >= self.banks[b].moves {
                let to = self.draw_low();
                let moves = self.draw_wait(now);
                (self.banks[b].to, self.banks[b].moves) = (to, moves);
            }
            let bank = &mut self.banks[b];
            let way = bank.to - bank.at;
            let d = way.length();
            bank.at = if d <= DRIFT_PACE {
                bank.to
            } else {
                bank.at + way.normalized() * DRIFT_PACE
            };
        }
    }

    /// Whether `p` lies in a bank.
    pub fn covers(&self, p: FxVec2) -> bool {
        (self.banks.iter()).any(|b| crate::generals::near(b.at, p, BANK_TILES))
    }

    /// The banks.
    pub fn banks(&self) -> &[Bank] {
        &self.banks
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        if self.banks.is_empty() {
            return;
        }
        for b in &self.banks {
            h.i32(b.at.x.raw());
            h.i32(b.at.y.raw());
            h.i32(b.to.x.raw());
            h.i32(b.to.y.raw());
            h.u32(b.moves);
        }
        let (state, inc) = self.rng.raw_state();
        h.u64(state);
        h.u64(inc);
    }
}

impl crate::World {
    /// The match's Gut Fog.
    pub fn gut_fog(&self) -> &GutFog {
        &self.gut_fog
    }
}
