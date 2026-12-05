//! The siege kit (docs/48-siege.md, "The siege kit"): the engines an
//! attacker trains at a camp in a Siege, and the rules they bring. Every
//! rule here is a Siege's alone, so Conquest and Field Battles play exactly
//! as they did.
//!
//! - **Engines hit only buildings.** A ram, siege tower or wall-breaker
//!   ([`ConquestUnit::engine`]) neither shoots at regiments nor wounds one
//!   in melee (the Corpse Flinger's shots are the one exception: they hurt
//!   the defenders on the wall tile they hit).
//! - **Roofs.** Volleys at a roofed engine (a ram or siege tower) do
//!   [`ROOF_PERCENT`] of their damage.
//! - **Siege blows spread.** A blow from a siege or artillery regiment on a
//!   wall tile also does [`SPREAD_PERCENT`] of its damage (the Resonance
//!   Spike's [`SPREAD_HALF_PERCENT`]) to each wall tile touching it, so
//!   engines wear a stretch and make breaches of 2 to 4 tiles.
//! - **Breach rubble.** A wall tile or gate felled by blows leaves rubble
//!   on its footprint and [`BREACH_RUBBLE_TILES`] round it, so a breach is
//!   slow ground nobody charges through.
//! - **Braced gates.** A shut gate with a defending foot regiment standing
//!   in its gateway (within [`BRACE_TILES`] of it) takes
//!   [`BRACED_PERCENT`] of every blow.
//! - **Wall-breakers** shoot buildings from their full reach but can't hit
//!   one within [`BREAKER_MIN_TILES`]: closer, they back off first.
//! - **Siege towers** (see [`crate::manning`]) dock at a raised enemy wall
//!   over clear ground and let [`TOWER_REGIMENTS`] foot regiments over,
//!   [`TOWER_FRONT`] wide, at full damage and with no spear bonus against
//!   them.
//!
//! [`ConquestUnit::engine`]: crate::ConquestUnit::engine

use alloc::vec::Vec;
use gc_fixed::{Fx, FxVec2};

use crate::terrain::Terrain;
use crate::veins::foot_reaches;
use crate::{MAX_PARTIES, PlayerId, TICKS_PER_SECOND};

/// A siege engine: which piece of the kit a unit is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Engine {
    /// Roofed, and its blows only harm buildings.
    Ram = 1,
    /// Docks at a raised wall for foot to cross.
    Tower = 2,
    /// Shoots buildings from afar.
    Breaker = 3,
}

impl Engine {
    /// Its place in a per-engine array: 0 for a ram, 1 a tower, 2 a breaker.
    pub fn index(self) -> usize {
        self as usize - 1
    }

    /// The engine a baked `PIECE_*` names; `None` for none.
    pub fn from_u8(v: u8) -> Option<Engine> {
        match v {
            1 => Some(Engine::Ram),
            2 => Some(Engine::Tower),
            3 => Some(Engine::Breaker),
            _ => None,
        }
    }

    /// Whether volleys at it are cut by its roof.
    pub fn roofed(self) -> bool {
        matches!(self, Engine::Ram | Engine::Tower)
    }
}

/// A siege engine's faction twist.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum KitTwist {
    #[default]
    None = 0,
    /// Its blows spread half along a wall (the Resonance Spike).
    SpreadsHalf = 1,
    /// Its shots also hurt the defenders on the wall tile they hit, and
    /// every [`RAISE_AT`] it kills there rise inside the walls (the Corpse
    /// Flinger).
    Raises = 2,
    /// Its hits leave a pool of acid (the Spitting Gorge).
    Acid = 3,
    /// No bridge: its faction's foot within [`PHASE_TILES`] phase onto the
    /// walkway (the Phase Arch).
    Phases = 4,
}

impl KitTwist {
    /// The twist a baked `KIT_TWIST_*` names.
    pub fn from_u8(v: u8) -> KitTwist {
        match v {
            1 => KitTwist::SpreadsHalf,
            2 => KitTwist::Raises,
            3 => KitTwist::Acid,
            4 => KitTwist::Phases,
            _ => KitTwist::None,
        }
    }
}

/// What volleys do to a roofed engine, in percent.
pub const ROOF_PERCENT: u64 = 50;
/// What a siege blow on a wall tile does to each wall tile touching it,
/// in percent of the blow.
pub const SPREAD_PERCENT: u64 = 33;
/// How many wall tiles touching a struck one a siege blow spreads to, the
/// nearest first: one each way along a line.
pub const SPREAD_TILES: usize = 2;
/// The Resonance Spike's spread, in percent.
pub const SPREAD_HALF_PERCENT: u64 = 50;
/// Rubble round a breach: tiles out from the fallen footprint.
pub const BREACH_RUBBLE_TILES: i32 = 2;
/// A defending foot regiment this near a shut gate braces it, tiles.
pub const BRACE_TILES: i32 = 2;
/// What a blow does to a braced gate, in percent (+50% hit points).
pub const BRACED_PERCENT: u64 = 67;
/// The nearest a wall-breaker shoots a building from, tiles.
pub const BREAKER_MIN_TILES: i32 = 10;
/// Ticks a siege tower takes to dock at the wall.
pub const DOCK_TICKS: u16 = 5 * TICKS_PER_SECOND as u16;
/// Tiles before the wall a siege tower needs clear of stakes, rubble,
/// barricades and water to dock.
pub const DOCK_CLEAR_TILES: i32 = 6;
/// Foot regiments that go over one docked siege tower.
pub const TOWER_REGIMENTS: u8 = 2;
/// Soldiers a side fights with at the head of a siege tower.
pub const TOWER_FRONT: u16 = 4;

/// How many files wide the head of a climb is: [`TOWER_FRONT`] over a siege
/// tower, else a ladder's [`crate::manning::LADDER_FRONT`].
pub(crate) fn head_front(towered: bool) -> u16 {
    if towered {
        TOWER_FRONT
    } else {
        crate::manning::LADDER_FRONT
    }
}
/// How far from a docked Phase Arch its faction's foot phase onto the
/// walkway, tiles.
pub const PHASE_TILES: i32 = 6;
/// How far along the wall from a docked tower's tile foot may be sent over
/// it, tiles.
pub const TOWER_REACH_TILES: i32 = 2;
/// Soldiers a Corpse Flinger's shots kill on the walls for each regiment it
/// raises (as a Corpse Catapult's).
pub const RAISE_AT: u8 = crate::towers::RAISE_AT;
/// What a Corpse Flinger's shot does to the defenders on the wall piece it
/// hits and those touching it, hit points for each soldier standing there.
pub const FLINGER_HP: u32 = 12;

/// Whether a siege tower at `from` may dock at the wall point `wall`: no
/// stakes, rubble, barricades or water on the last [`DOCK_CLEAR_TILES`]
/// before the wall, looked at every half tile.
pub(crate) fn clear_to_dock(terrain: &Terrain, from: FxVec2, wall: FxVec2) -> bool {
    let way = wall - from;
    let length = way.length();
    if length == Fx::ZERO {
        return true;
    }
    let step = way.normalized() * Fx::from_ratio(1, 2);
    let steps = DOCK_CLEAR_TILES * 2;
    (0..=steps).all(|n| {
        let p = wall - step * Fx::from_int(n);
        // Short of the tower's own ground: nothing to cross there.
        if (p - wall).length() > length {
            return true;
        }
        let barricaded = (0..MAX_PARTIES as PlayerId).any(|o| terrain.sheltered(o, p));
        !(terrain.rubbled(p) || terrain.wet(p) || terrain.staked(p) || barricaded)
    })
}

impl crate::conquest::Conquest {
    /// After the tick's blows on buildings: each Corpse Flinger shot that
    /// struck a wall hurts the defenders standing on that piece and the
    /// pieces touching it, and every
    /// [`RAISE_AT`] it has killed there rise beside the wall as its side's
    /// (see the module docs).
    pub(crate) fn fling_corpses(
        &mut self,
        regs: &mut crate::regiments::Regiments,
        units: &[crate::UnitStats],
        nav: &crate::nav::Nav,
        stances: &crate::stances::Stances,
    ) {
        if !self.structures.in_siege() {
            return;
        }
        let mut hit: Vec<(usize, u16)> = Vec::new();
        for k in 0..self.structures.struck.len() {
            let (wall, by) = self.structures.struck[k];
            let Some(r) = regs.resolve(by) else {
                continue;
            };
            let kind = self.unit(regs.unit[r]);
            let (KitTwist::Raises, Some(raises)) = (kind.kit_twist, kind.raises) else {
                continue;
            };
            // The piece struck and the pieces touching it: the shot bursts
            // over them (a piece it brought down has dropped its men
            // already).
            let Some(struck) = self.structures.resolve(wall) else {
                continue;
            };
            let foot = self.structures.footprint(struck);
            let owner = regs.owner[r];
            // Only its enemies: its own side's climbers up there are spared.
            let mut killed = 0u16;
            for t in 0..self.structures.slots() {
                let s = &self.structures;
                if !s.stands(t) || !s.wall_piece(t) || !foot_reaches(s.footprint(t), foot, 0) {
                    continue;
                }
                hit.clear();
                hit.extend(
                    (self.manning.men_on(s.handle(t), regs))
                        .filter(|&(j, _)| stances.hostile(owner, regs.owner[j])),
                );
                for &(j, on_it) in &hit {
                    killed +=
                        crate::combat::hurt(regs, units, nav, j, u32::from(on_it) * FLINGER_HP);
                    if regs.models[j] == 0 {
                        regs.despawn(regs.handle(j));
                    }
                }
            }
            let tally = &mut self.structures.flung[r];
            let kept = (u16::from(RAISE_AT) * crate::towers::RAISE_KEPT) as u8;
            *tally = tally.saturating_add(killed.min(255) as u8).min(kept);
            while self.structures.flung[r] >= RAISE_AT
                && crate::powers::raise_beside(
                    &self.structures,
                    regs,
                    nav,
                    units,
                    owner,
                    raises,
                    struck,
                    crate::towers::RAISED_TICKS,
                    Some(RAISE_AT.into()),
                )
                .is_some()
            {
                self.structures.flung[r] -= RAISE_AT;
            }
        }
    }
}
