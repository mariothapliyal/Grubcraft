//! Research (docs/51-research.md): what a side studies in its buildings,
//! and what its regiments fight with for it.
//!
//! - A match has a table of studies ([`ResearchStats`]), each done in one
//!   building type and belonging to a line. A side takes a line's levels in
//!   order. Two studies of the same line and level shut each other out:
//!   that is how the choice at tier 3 works.
//! - It is paid for at the start, one at a time in a building, and never
//!   two of one line at once. It goes on while its building has power, and
//!   faster in a hasted one. Calling it off gives back what calling off an
//!   upgrade does; a building that falls takes it along.
//! - What a side knows is packed into its lore, which each of its regiments
//!   carries ([`Regiments::lore`]): set every tick, so one that changes
//!   sides fights with what its new side knows.

use alloc::vec::Vec;

use crate::regiments::Regiments;
use crate::structures::{StructureHandle, Structures};
use crate::{BuildingId, MAX_PARTIES, PlayerId, Refusal, StateHasher};

/// Studies a match can have, one bit each of what a side knows.
pub const MAX_RESEARCH: usize = 64;
/// Levels a line can have.
pub const MAX_LEVEL: u8 = 3;

/// More damage for each level of weapons, in percent.
pub const WEAPONS_PERCENT: u8 = 8;
/// Less damage taken for each level of armour, in percent.
pub const ARMOUR_PERCENT: u8 = 6;
/// Percent off the breaking point for each level of nerve.
pub const NERVE_BREAK: u8 = 3;
/// How much larger a charge bonus is, in percent.
pub const CHARGE_PERCENT: u8 = 25;
/// How much sooner a volley is ready, in percent.
pub const VOLLEYS_PERCENT: u8 = 15;
/// How much faster a regiment marches, in percent.
pub const MARCH_PERCENT: u8 = 8;
/// A resting regiment's wounded regain a hit point every this many seconds.
pub const MENDING_SECONDS: u32 = 5;
/// How much more damage a building takes, in percent.
pub const WALLS_PERCENT: u8 = 50;

/// What a study does for every regiment of its side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Effect {
    /// [`WEAPONS_PERCENT`] a level.
    #[default]
    Weapons = 0,
    /// [`ARMOUR_PERCENT`] a level.
    Armour = 1,
    /// [`NERVE_BREAK`] a level.
    Nerve = 2,
    /// [`CHARGE_PERCENT`].
    Charge = 3,
    /// [`VOLLEYS_PERCENT`].
    Volleys = 4,
    /// [`MARCH_PERCENT`].
    March = 5,
    /// [`MENDING_SECONDS`].
    Mending = 6,
    /// [`WALLS_PERCENT`].
    Walls = 7,
    /// Hits from the side and rear hurt less (see [`crate::tricks`]'s
    /// `UNFEELING`).
    Flanks = 8,
}

impl Effect {
    pub const ALL: [Effect; 9] = [
        Effect::Weapons,
        Effect::Armour,
        Effect::Nerve,
        Effect::Charge,
        Effect::Volleys,
        Effect::March,
        Effect::Mending,
        Effect::Walls,
        Effect::Flanks,
    ];

    pub fn from_u8(v: u8) -> Option<Effect> {
        Effect::ALL.get(usize::from(v)).copied()
    }

    /// Whether it comes in levels; the rest a side has or hasn't.
    pub fn leveled(self) -> bool {
        self as u8 <= Effect::Nerve as u8
    }
}

/// One study.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ResearchStats {
    /// The building type that does it (and any that grew from it).
    pub building: BuildingId,
    /// The line it is a level of, in its building.
    pub line: u8,
    /// Which level of it: 1 to [`MAX_LEVEL`].
    pub level: u8,
    /// The main building's tier it needs.
    pub tier: u8,
    pub cost_grub: u16,
    pub cost_marrow: u16,
    /// At Standard tempo.
    pub ticks: u16,
    pub effect: Effect,
}

impl ResearchStats {
    /// Its fields brought within what the rules allow.
    pub fn sanitized(self) -> ResearchStats {
        ResearchStats {
            level: self.level.clamp(1, MAX_LEVEL),
            ticks: self.ticks.max(1),
            ..self
        }
    }

    /// Whether `other` is of the same line.
    fn beside(&self, other: &ResearchStats) -> bool {
        (self.building, self.line) == (other.building, other.line)
    }
}

/// Where a side's trophies are in its [`Lore`]: the two top bits.
const TROPHIES_SHIFT: u16 = 14;
const _: () = assert!(crate::standards::MOST_TROPHIES <= 3);

/// What a side's studies come to, packed: two bits for each effect with
/// levels, then one for each other; and in the top two bits its trophies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Lore(pub u16);

impl Lore {
    fn shift(effect: Effect) -> u16 {
        let e = effect as u16;
        if effect.leveled() { 2 * e } else { 3 + e }
    }

    /// The level of `effect`: 0 without it, 1 for one that has no levels.
    pub fn level(self, effect: Effect) -> u8 {
        let mask = if effect.leveled() { 3 } else { 1 };
        (self.0 >> Lore::shift(effect) & mask) as u8
    }

    pub fn has(self, effect: Effect) -> bool {
        self.level(effect) > 0
    }

    fn raise(&mut self, effect: Effect, level: u8) {
        let level = if effect.leveled() { level.min(3) } else { 1 };
        let now = self.level(effect);
        if level > now {
            self.0 += u16::from(level - now) << Lore::shift(effect);
        }
    }

    /// Damage its blows and volleys do, in percent of what they would.
    pub fn weapons(self) -> u64 {
        100 + u64::from(WEAPONS_PERCENT * self.level(Effect::Weapons))
    }

    /// Damage it takes from blows and volleys, in percent.
    pub fn taken(self) -> u64 {
        100 - u64::from(ARMOUR_PERCENT * self.level(Effect::Armour))
    }

    /// Trophies its side holds that count (see [`crate::standards`]).
    pub fn trophies(self) -> u8 {
        (self.0 >> TROPHIES_SHIFT) as u8
    }

    /// What its breaking point is lower by.
    pub(crate) fn nerve(self) -> u8 {
        NERVE_BREAK * self.level(Effect::Nerve) + crate::standards::TROPHY_BREAK * self.trophies()
    }

    /// Damage it does to buildings, in percent.
    pub(crate) fn on_walls(self) -> u64 {
        let more = u64::from(WALLS_PERCENT) * u64::from(self.level(Effect::Walls));
        self.weapons() * (100 + more) / 100
    }

    /// Ticks until its next volley, for a unit that reloads in `ticks`.
    pub(crate) fn reload(self, ticks: u16) -> u16 {
        if self.has(Effect::Volleys) {
            (u32::from(ticks) * (100 - u32::from(VOLLEYS_PERCENT)) / 100) as u16
        } else {
            ticks
        }
    }

    /// Its charge bonus.
    pub(crate) fn charge(self, bonus: u8) -> u8 {
        if self.has(Effect::Charge) {
            let more = u16::from(bonus) * (100 + u16::from(CHARGE_PERCENT)) / 100;
            more.min(u16::from(u8::MAX)) as u8
        } else {
            bonus
        }
    }
}

/// A study under way in a building.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Study {
    building: StructureHandle,
    owner: PlayerId,
    item: u8,
    left: u32,
}

/// What every side knows and studies.
#[derive(Clone)]
pub struct Research {
    table: Vec<ResearchStats>,
    build_percent: u32,
    /// What each side knows, a bit for each study.
    known: [u64; MAX_PARTIES],
    /// [`Research::known`], packed for its regiments.
    lore: [Lore; MAX_PARTIES],
    /// Under way, in the order they were begun.
    going: Vec<Study>,
    /// Finished in the last tick.
    pub(crate) done: Vec<(PlayerId, u8)>,
}

impl Research {
    pub(crate) fn new(table: &[ResearchStats], structures: usize, build_percent: u32) -> Research {
        let table: Vec<_> = (table.iter().take(MAX_RESEARCH))
            .map(|r| r.sanitized())
            .collect();
        // One a building, and nothing to keep without a table.
        let room = if table.is_empty() { 0 } else { structures };
        Research {
            table,
            build_percent,
            known: [0; MAX_PARTIES],
            lore: [Lore::default(); MAX_PARTIES],
            going: Vec::with_capacity(room),
            done: Vec::with_capacity(room),
        }
    }

    /// Every study of the match.
    pub fn table(&self) -> &[ResearchStats] {
        &self.table
    }

    /// Whether `player` has finished study `item`.
    pub fn knows(&self, player: PlayerId, item: u8) -> bool {
        (self.known.get(usize::from(player)))
            .is_some_and(|k| k.checked_shr(item.into()).unwrap_or(0) & 1 != 0)
    }

    /// What `player`'s regiments carry of it.
    pub fn lore(&self, player: PlayerId) -> Lore {
        (self.lore.get(usize::from(player)))
            .copied()
            .unwrap_or_default()
    }

    /// The level of study `item`'s line that `player` has reached.
    fn reached(&self, player: PlayerId, item: &ResearchStats) -> u8 {
        (self.table.iter().enumerate())
            .filter(|(k, r)| r.beside(item) && self.knows(player, *k as u8))
            .map(|(_, r)| r.level)
            .max()
            .unwrap_or(0)
    }

    /// Whether study `item` is the next of its line for `player`: what a
    /// building offers.
    pub fn next(&self, player: PlayerId, item: u8) -> bool {
        (self.table.get(usize::from(item))).is_some_and(|r| r.level == self.reached(player, r) + 1)
    }

    /// Ticks study `item` takes at this tempo.
    fn full(&self, item: u8) -> u32 {
        let ticks = u32::from(self.table[usize::from(item)].ticks);
        crate::conquest::at_tempo(ticks, self.build_percent)
    }

    /// What building `h` studies, and how far it is, in percent.
    pub fn studying(&self, h: StructureHandle) -> Option<(u8, u8)> {
        let s = self.going.iter().find(|s| s.building == h)?;
        let full = self.full(s.item).max(1);
        Some((s.item, (100 - s.left.min(full) * 100 / full) as u8))
    }

    /// Why `player`'s finished building `h`, of a type that `does` the
    /// given type's work, can't begin study `item`: all but tier and price.
    pub(crate) fn may_begin(
        &self,
        player: PlayerId,
        h: StructureHandle,
        item: u8,
        does: impl Fn(BuildingId) -> bool,
    ) -> Result<ResearchStats, Refusal> {
        let r = *(self.table.get(usize::from(item))).ok_or(Refusal::Unknown)?;
        if !does(r.building) || !self.next(player, item) {
            return Err(Refusal::Unknown);
        }
        let taken = |s: &Study| {
            s.building == h || s.owner == player && self.table[usize::from(s.item)].beside(&r)
        };
        if self.going.iter().any(taken) {
            return Err(Refusal::Busy);
        }
        Ok(r)
    }

    /// Building `h` begins study `item`; the caller has checked it may and
    /// taken the price.
    pub(crate) fn begin(&mut self, owner: PlayerId, building: StructureHandle, item: u8) {
        let left = self.full(item).max(1);
        self.going.push(Study {
            building,
            owner,
            item,
            left,
        });
    }

    /// Building `h` stops its study: what it had cost.
    pub(crate) fn call_off(&mut self, h: StructureHandle) -> Option<(u32, u32)> {
        let k = self.going.iter().position(|s| s.building == h)?;
        let r = self.table[usize::from(self.going.remove(k).item)];
        Some((u32::from(r.cost_grub), u32::from(r.cost_marrow)))
    }

    /// `player` learns study `item`.
    fn learn(&mut self, player: PlayerId, item: u8) {
        let (Some(known), Some(lore), Some(r)) = (
            self.known.get_mut(usize::from(player)),
            self.lore.get_mut(usize::from(player)),
            self.table.get(usize::from(item)),
        ) else {
            return;
        };
        *known |= 1 << item;
        lore.raise(r.effect, r.level);
    }

    /// `player` hung another trophy (see [`crate::standards`]).
    pub(crate) fn hang(&mut self, player: PlayerId) {
        if let Some(lore) = self.lore.get_mut(usize::from(player))
            && lore.trophies() < crate::standards::MOST_TROPHIES
        {
            lore.0 += 1 << TROPHIES_SHIFT;
        }
    }

    /// The trophies' part of the state hash. (Studies are hashed by what is
    /// known, in a match that has any.)
    pub(crate) fn hash_trophies(&self, h: &mut StateHasher) {
        for lore in &self.lore {
            h.u8(lore.trophies());
        }
    }

    /// One tick: studies go on, and every regiment has its side's lore.
    pub(crate) fn update(&mut self, structures: &Structures, regs: &mut Regiments) {
        self.done.clear();
        if self.table.is_empty() && self.lore == [Lore::default(); MAX_PARTIES] {
            return;
        }
        // One whose building fell or changed hands is lost.
        self.going
            .retain(|s| structures.owner(s.building) == Some(s.owner));
        for s in &mut self.going {
            let i = s.building.index as usize;
            // Shut down until power returns (the Choir's).
            if structures.powered(i) {
                s.left = s.left.saturating_sub(structures.steps(i));
            }
            if s.left == 0 {
                self.done.push((s.owner, s.item));
            }
        }
        if !self.done.is_empty() {
            self.going.retain(|s| s.left > 0);
            for k in 0..self.done.len() {
                let (owner, item) = self.done[k];
                self.learn(owner, item);
            }
        }
        for (lore, &owner) in regs.lore.iter_mut().zip(&regs.owner) {
            *lore = (self.lore.get(usize::from(owner))).map_or(0, |l| l.0);
        }
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        if self.table.is_empty() {
            return;
        }
        for r in &self.table {
            h.u16(r.building);
            h.u8(r.line);
            h.u8(r.level);
            h.u8(r.tier);
            h.u16(r.cost_grub);
            h.u16(r.cost_marrow);
            h.u16(r.ticks);
            h.u8(r.effect as u8);
        }
        for &k in &self.known {
            h.u64(k);
        }
        h.u32(self.going.len() as u32);
        for s in &self.going {
            h.u32(s.building.index);
            h.u16(s.building.generation);
            h.u8(s.owner);
            h.u8(s.item);
            h.u32(s.left);
        }
    }
}

impl Regiments {
    /// What regiment slot `i` fights with of its side's research.
    pub(crate) fn lore_of(&self, i: usize) -> Lore {
        Lore(self.lore[i])
    }
}
