//! What a hamlet sells besides Marrow (docs/47-the-reach-lives.md, stage
//! 2b): mercenaries, rumours and, at Towns and the Bazaar, items.
//!
//! Every service wants the hamlet met, standing, Neutral or better to the
//! buyer and not held against them (the one held rule,
//! [`super::held_against`]), with one of the buyer's own unbroken
//! regiments within [`TRADE_TILES`] of its middle (for an item, the hero
//! who buys it).
//!
//! - **Mercenaries.** A Village hires out Grubfolk Militia; a Town also
//!   Slingers and a Reeve; the Bazaar also Titan-spawn Tamers (see
//!   [`Hire`]). A hire costs a fee and the first minute's upkeep at once,
//!   then upkeep every [`UPKEEP_SECS`] (a contract). Unpaid, the contract
//!   is overdue and the player is warned; still unpaid a minute later, the
//!   regiment leaves as soon as it is out of a fight. A player may dismiss
//!   a mercenary out of a fight. The Reeve is a lone champion for
//!   [`REEVE_SECS`], paid once, with no upkeep. Mercenaries take supply
//!   (the rules table's, as creep units have no roster entry), and a hire
//!   that would go over the cap is refused. Each hamlet has a pool of
//!   hires that refills one every [`POOL_REFILL_SECS`]; a sack empties it
//!   and a ruin does not refill. The Concord's Hire Militia does not draw
//!   on it.
//! - **Rumours.** [`RUMOUR_GRUB`] for sight [`RUMOUR_TILES`] round a point within [`RUMOUR_REACH`] of the hamlet
//!   (anywhere from the Bazaar), for [`RUMOUR_SECS`]; one a player every
//!   [`RUMOUR_EVERY_SECS`]. A rumour is a watch post in fog of war
//!   ([`crate::vision`]), unaffected by the dark.
//! - **Items.** A Town offers two of stage 1's items (tiers 1 and 2), the
//!   Bazaar four (tiers 1 to 3), restocked every [`RESTOCK_SECS`]; a hero
//!   with a free slot buys one at [`ITEM_PRICES`]. A sold slot stays empty
//!   until the restock.
//!
//! Friendly hamlets charge 10% less for all of it. Everything is in the
//! state hash with the hamlets.

use gc_fixed::{Fx, FxVec2};

use super::{HamletKind, Hamlets, Quote, Refused, TRADE_TILES, nearest_fighting};
use crate::generals::near;
use crate::items::{self, ItemId};
use crate::regiments::{RegimentHandle, hash_handle};
use crate::relations::{Deed, Stance};
use crate::{MAX_PARTIES, PlayerId, StateHasher, TICKS_PER_SECOND, UnitId};

/// The kinds of mercenary, in the order of
/// [`crate::conquest::ConquestSetup::hires`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Hire {
    /// Grubfolk Militia: spears, from any hamlet.
    Militia,
    /// Grubfolk Slingers: from a Town or the Bazaar.
    Slingers,
    /// A Grubfolk Reeve: a lone champion for a while, from a Town or the
    /// Bazaar.
    Reeve,
    /// Titan-spawn Tamers driving a tamed Marrow Golem: the Bazaar's.
    Tamers,
}

/// How many kinds of mercenary there are.
pub const HIRE_KINDS: usize = 4;

impl Hire {
    pub const ALL: [Hire; HIRE_KINDS] = [Hire::Militia, Hire::Slingers, Hire::Reeve, Hire::Tamers];

    pub fn from_u8(v: u8) -> Option<Hire> {
        Hire::ALL.get(usize::from(v)).copied()
    }

    /// Its prices and supply.
    pub fn rule(self) -> HireRule {
        HIRE_RULES[self as usize]
    }
}

/// What a kind of mercenary costs and takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HireRule {
    /// Paid at the hire (Grub, Marrow), besides the first minute's upkeep.
    pub fee: (u32, u32),
    /// Paid each minute (Grub, Marrow); none for the Reeve.
    pub upkeep: (u32, u32),
    /// The supply it takes.
    pub supply: u8,
}

const fn rule(fee: (u32, u32), upkeep: (u32, u32), supply: u8) -> HireRule {
    HireRule {
        fee,
        upkeep,
        supply,
    }
}

/// The mercenaries' prices: a fee of half a reference price and upkeep of
/// a fifth of it each minute, the first minute paid at the hire, so five
/// minutes cost about 1.5 times the reference. The references are the
/// rosters' tier-1 spears (110 Grub) and archers (128), and tier-3
/// monsters (260 Grub, 150 Marrow) for the Tamers; the Reeve is a level-3
/// hero for five minutes, paid once.
pub const HIRE_RULES: [HireRule; HIRE_KINDS] = [
    rule((55, 0), (22, 0), 3),
    rule((64, 0), (26, 0), 4),
    rule((300, 50), (0, 0), 2),
    rule((130, 75), (52, 30), 6),
];

/// How long a hired Reeve stays.
pub const REEVE_SECS: u32 = 300;
/// How often a contract's upkeep falls due, and how long an overdue one
/// is warned before it leaves.
pub const UPKEEP_SECS: u32 = 60;
/// A pool refills one hire this often.
pub const POOL_REFILL_SECS: u32 = 180;
/// The most contracts in play at once.
pub const MAX_CONTRACTS: usize = 32;
/// A rumour's price, in Grub.
pub const RUMOUR_GRUB: u32 = 60;
/// A rumour's sight, radius in tiles.
pub const RUMOUR_TILES: i32 = 24;
/// How far from a hamlet a rumour may point (the Bazaar's: anywhere).
pub const RUMOUR_REACH: i32 = 64;
/// How long a rumour lasts.
pub const RUMOUR_SECS: u32 = 30;
/// How often a player may buy a rumour.
pub const RUMOUR_EVERY_SECS: u32 = 90;
/// A shop's slots at most (the Bazaar's).
pub const SHOP_SLOTS: usize = 4;
/// How often a shop restocks.
pub const RESTOCK_SECS: u32 = 300;
/// What an item of each tier costs (Grub, Marrow).
pub const ITEM_PRICES: [(u32, u32); 3] = [(150, 0), (300, 0), (500, 100)];

/// An item of `tier`'s price (Grub, Marrow) before the hamlet's stance.
pub fn item_price(tier: u8) -> (u32, u32) {
    ITEM_PRICES[usize::from(tier.clamp(1, 3)) - 1]
}

impl HamletKind {
    /// The mercenaries it hires out.
    pub fn hires(self) -> &'static [Hire] {
        match self {
            HamletKind::Village => &Hire::ALL[..1],
            HamletKind::Town => &Hire::ALL[..3],
            HamletKind::Bazaar => &Hire::ALL,
        }
    }

    /// How many hires its pool holds.
    pub fn pool(self) -> u8 {
        match self {
            HamletKind::Village => 2,
            HamletKind::Town => 3,
            HamletKind::Bazaar => 4,
        }
    }

    /// How many items it offers, and their highest tier.
    pub fn shop(self) -> (usize, u8) {
        match self {
            HamletKind::Village => (0, 0),
            HamletKind::Town => (2, 2),
            HamletKind::Bazaar => (SHOP_SLOTS, 3),
        }
    }
}

/// `(grub, marrow)` as a player of stance `stance` pays it: 10% less
/// Friendly.
fn priced(stance: Stance, (grub, marrow): (u32, u32)) -> Quote {
    let cut = |v: u32| {
        if stance == Stance::Friendly {
            v - v / 10
        } else {
            v
        }
    };
    Quote {
        grub: cut(grub),
        marrow: cut(marrow),
    }
}

/// One mercenary's contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contract {
    pub owner: PlayerId,
    pub regiment: RegimentHandle,
    pub hamlet: u8,
    pub kind: Hire,
    /// Its upkeep a minute, as priced at the hire.
    pub upkeep: Quote,
    /// The tick its next upkeep falls due.
    pub due: u32,
    /// Its last upkeep went unpaid: the next payment owes that minute too,
    /// and it leaves if that goes unpaid.
    pub overdue: bool,
}

/// One rumour: sight of a circle for a while.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rumour {
    pub owner: PlayerId,
    pub at: FxVec2,
    /// The tick it is forgotten.
    pub until: u32,
}

/// What a hamlet has to sell besides Marrow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stall {
    /// Hires left in its pool, and the tick the next comes (0: full).
    pub(crate) pool: u8,
    pool_at: u32,
    /// Its items, and the tick it restocks.
    pub(crate) stock: [Option<ItemId>; SHOP_SLOTS],
    stock_at: u32,
}

/// Every hamlet's mercenaries, rumours and items.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Services {
    /// The unit each kind of mercenary is (from the match's setup).
    pub(crate) units: [Option<UnitId>; HIRE_KINDS],
    pub(crate) stalls: alloc::vec::Vec<Stall>,
    pub(crate) contracts: alloc::vec::Vec<Contract>,
    pub(crate) rumours: alloc::vec::Vec<Rumour>,
    /// The tick each player may buy a rumour again from.
    rumour_ready: [u32; MAX_PARTIES],
    /// What orders did this tick, told with the tick's events (orders
    /// come before the events are cleared).
    pub(crate) told: alloc::vec::Vec<crate::events::Event>,
}

/// The item a shop numbered `k` offers in slot `slot` when it restocks at
/// `now`: one of the tiers up to `top`, the slots going round them.
fn stocked(k: usize, slot: usize, top: u8, now: u32) -> Option<ItemId> {
    let tier = (slot % usize::from(top.max(1))) as u8 + 1;
    let turn = now / (RESTOCK_SECS * TICKS_PER_SECOND);
    items::drop_of(
        tier,
        (k * SHOP_SLOTS + slot) as u16,
        turn * TICKS_PER_SECOND,
    )
}

impl Services {
    pub(crate) fn new(
        kinds: impl Iterator<Item = HamletKind>,
        units: [Option<UnitId>; HIRE_KINDS],
    ) -> Services {
        Services {
            units,
            stalls: kinds
                .map(|kind| Stall {
                    pool: kind.pool(),
                    ..Stall::default()
                })
                .collect(),
            contracts: alloc::vec::Vec::with_capacity(MAX_CONTRACTS),
            rumours: alloc::vec::Vec::with_capacity(MAX_PARTIES),
            rumour_ready: [0; MAX_PARTIES],
            told: alloc::vec::Vec::with_capacity(2 * MAX_CONTRACTS),
        }
    }

    /// The supply each player's mercenaries take.
    fn supply(&self) -> [u32; MAX_PARTIES] {
        let mut hired = [0; MAX_PARTIES];
        for c in &self.contracts {
            if let Some(v) = hired.get_mut(usize::from(c.owner)) {
                *v += u32::from(c.kind.rule().supply);
            }
        }
        hired
    }

    /// Hamlet `k` was sacked: its pool is empty.
    pub(crate) fn sacked(&mut self, k: usize) {
        if let Some(s) = self.stalls.get_mut(k) {
            s.pool = 0;
            s.pool_at = 0;
        }
    }

    /// A second goes by for the stalls at `now`: pools refill (not while
    /// their hamlet is ruined), shops restock, rumours are forgotten.
    fn tend(&mut self, kinds: impl Iterator<Item = (HamletKind, bool)>, now: u32) {
        for (k, (s, (kind, standing))) in self.stalls.iter_mut().zip(kinds).enumerate() {
            if !standing {
                s.pool_at = 0;
            } else if s.pool < kind.pool() {
                if s.pool_at == 0 {
                    s.pool_at = now + POOL_REFILL_SECS * TICKS_PER_SECOND;
                } else if now >= s.pool_at {
                    s.pool += 1;
                    s.pool_at = 0;
                }
            }
            let (slots, top) = kind.shop();
            if slots > 0 && now >= s.stock_at {
                for (slot, item) in s.stock.iter_mut().enumerate().take(slots) {
                    *item = stocked(k, slot, top, now);
                }
                s.stock_at = now + RESTOCK_SECS * TICKS_PER_SECOND;
            }
        }
        self.rumours.retain(|r| r.until > now);
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        for s in &self.stalls {
            h.u8(s.pool);
            h.u32(s.pool_at);
            for item in s.stock {
                h.u8(item.map_or(u8::MAX, |i| i));
            }
            h.u32(s.stock_at);
        }
        h.u32(self.contracts.len() as u32);
        for c in &self.contracts {
            h.u8(c.owner);
            hash_handle(h, Some(c.regiment));
            h.u8(c.hamlet);
            h.u8(c.kind as u8);
            h.u32(c.upkeep.grub);
            h.u32(c.upkeep.marrow);
            h.u32(c.due);
            h.u8(u8::from(c.overdue));
        }
        h.u32(self.rumours.len() as u32);
        for r in &self.rumours {
            h.u8(r.owner);
            h.i32(r.at.x.raw());
            h.i32(r.at.y.raw());
            h.u32(r.until);
        }
        for t in self.rumour_ready {
            h.u32(t);
        }
    }
}

impl Hamlets {
    /// Hamlet `k`, if it will serve `player` at all: met, standing,
    /// Neutral or better, not held against them; the stance it prices by.
    fn serves(
        &self,
        regs: &crate::regiments::Regiments,
        stances: &crate::stances::Stances,
        k: usize,
        player: PlayerId,
    ) -> Result<Stance, Refused> {
        self.may_deal(regs, stances, k, player)?;
        let stance = self.ledger.stance(k, player);
        if stance < Stance::Neutral {
            return Err(Refused::Wary);
        }
        Ok(self.price_stance(k, player))
    }

    /// A minute's upkeep of a mercenary of `kind` from hamlet `k`, as
    /// `player` would pay it.
    pub(crate) fn upkeep_for(&self, k: usize, player: PlayerId, kind: Hire) -> Quote {
        priced(self.price_stance(k, player), kind.rule().upkeep)
    }
}

/// What a hire costs now: the fee and the first minute's upkeep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HireQuote {
    pub now: Quote,
    pub upkeep: Quote,
}

impl crate::World {
    /// Whether one of `player`'s own unbroken regiments stands within
    /// [`TRADE_TILES`] of hamlet `k`.
    fn present_at(&self, player: PlayerId, k: usize) -> bool {
        let regs = &self.regiments;
        let at = self.hamlets.list[k].setup.at;
        nearest_fighting(regs, at, TRADE_TILES, |r| regs.owner[r] == player).is_some()
    }

    /// Whether `player` can pay `q`.
    fn can_pay(&self, player: PlayerId, q: Quote) -> bool {
        (self.conquest.as_ref()).is_some_and(|c| c.economy.can_afford(player, q.grub, q.marrow))
    }

    /// The hamlet's answer for a service, then whether one of `player`'s
    /// regiments is there.
    fn served(&self, player: PlayerId, k: usize) -> Result<Stance, Refused> {
        let stance = (self.hamlets).serves(&self.regiments, &self.stances, k, player)?;
        if !self.present_at(player, k) {
            return Err(Refused::Absent);
        }
        Ok(stance)
    }

    /// What hiring a mercenary of `kind` at hamlet `k` would cost
    /// `player`, or why not.
    pub fn hire_check(&self, player: PlayerId, k: usize, kind: Hire) -> Result<HireQuote, Refused> {
        let stance = self.served(player, k)?;
        let s = &self.hamlets.services;
        let h = &self.hamlets.list[k];
        if !h.setup.kind.hires().contains(&kind)
            || s.units[kind as usize].is_none()
            || s.stalls[k].pool == 0
            || s.contracts.len() >= MAX_CONTRACTS
        {
            return Err(Refused::NoneLeft);
        }
        let r = kind.rule();
        let c = self.conquest.as_ref().ok_or(Refused::NoHamlet)?;
        let used = c.supply_used(&self.regiments, player);
        if used + u32::from(r.supply) > c.structures.supply_cap(player) {
            return Err(Refused::NoSupply);
        }
        let upkeep = priced(stance, r.upkeep);
        let fee = priced(stance, r.fee);
        let now = Quote {
            grub: fee.grub + upkeep.grub,
            marrow: fee.marrow + upkeep.marrow,
        };
        if !self.can_pay(player, now) {
            return Err(Refused::TooPoor);
        }
        Ok(HireQuote { now, upkeep })
    }

    /// [`crate::Command::Hire`]: a mercenary of `kind` comes out on hamlet
    /// `k`'s green for `player`.
    pub(crate) fn hire(&mut self, player: PlayerId, k: u8, kind: u8) -> bool {
        let k = usize::from(k);
        let Some(kind) = Hire::from_u8(kind) else {
            return false;
        };
        let Ok(q) = self.hire_check(player, k, kind) else {
            return false;
        };
        let due = self.tick + UPKEEP_SECS * TICKS_PER_SECOND;
        let came = self.mercenary_comes(player, k, kind, q.upkeep, due);
        if came {
            if let Some(c) = &mut self.conquest {
                c.economy.spend(player, q.now.grub, q.now.marrow);
            }
            self.hamlets.services.stalls[k].pool -= 1;
            self.hamlets.ledger.remember(k, player, Deed::Traded, 1);
        }
        came
    }

    /// A mercenary of `kind` comes out on hamlet `k`'s green for `player`,
    /// its `upkeep` first due at tick `due`; `false` with no room for it.
    pub(crate) fn mercenary_comes(
        &mut self,
        player: PlayerId,
        k: usize,
        kind: Hire,
        upkeep: Quote,
        due: u32,
    ) -> bool {
        let Some(unit) = self.hamlets.services.units[kind as usize] else {
            return false;
        };
        let at = self.hamlets.list[k].setup.at;
        let lasts = if kind == Hire::Reeve {
            (REEVE_SECS * TICKS_PER_SECOND) as u16
        } else {
            0
        };
        let (regs, units, nav) = (&mut self.regiments, &self.units, &self.nav);
        let Some(stats) = units.get(usize::from(unit)) else {
            return false;
        };
        let spots = crate::powers::rings_round(at, 0);
        let Some(spot) = crate::powers::spot_among(regs, nav, stats, player, spots) else {
            return false;
        };
        let facing = crate::tithe::facing_foe(regs, &self.stances, player, spot);
        let Some(h) =
            crate::powers::put_down(regs, units, player, unit, (spot, facing), None, lasts)
        else {
            return false;
        };
        if let Some(i) = self.regiments.resolve(h) {
            self.vision
                .start(&self.regiments, &self.units, &self.terrain, i);
        }
        self.hamlets.services.contracts.push(Contract {
            owner: player,
            regiment: h,
            hamlet: k as u8,
            kind,
            upkeep,
            due,
            overdue: false,
        });
        self.count_hired();
        self.hamlets
            .services
            .told
            .push(crate::events::Event::Hired {
                hamlet: k as u16,
                owner: player,
                regiment: h,
                kind,
            });
        true
    }

    /// Whether `player` may dismiss mercenary `h` now: theirs, under
    /// contract, out of a fight.
    pub fn dismiss_check(&self, player: PlayerId, h: RegimentHandle) -> bool {
        self.contract_of(h).is_some_and(|c| c.owner == player)
            && (self.regiments.resolve(h)).is_some_and(|i| self.regiments.foe(i).is_none())
    }

    /// The contract regiment `h` serves under, if it is a mercenary.
    pub fn contract_of(&self, h: RegimentHandle) -> Option<&Contract> {
        self.hamlets
            .services
            .contracts
            .iter()
            .find(|c| c.regiment == h)
    }

    /// [`crate::Command::Dismiss`].
    pub(crate) fn dismiss(&mut self, player: PlayerId, h: RegimentHandle) -> bool {
        if !self.dismiss_check(player, h) {
            return false;
        }
        self.mercenary_leaves(h);
        true
    }

    /// Mercenary `h` leaves the field (not a loss: no corpses, no Tithe).
    fn mercenary_leaves(&mut self, h: RegimentHandle) {
        let s = &mut self.hamlets.services;
        let owner = s
            .contracts
            .iter()
            .find(|c| c.regiment == h)
            .map(|c| c.owner);
        s.contracts.retain(|c| c.regiment != h);
        if let Some(owner) = owner {
            (s.told).push(crate::events::Event::MercenaryLeft { owner, regiment: h });
        }
        self.count_hired();
        let Some(i) = self.regiments.resolve(h) else {
            return;
        };
        self.leave_off(h);
        self.regiments.vanish_from_fight(i);
        self.regiments.despawn(h);
    }

    /// What a rumour of a circle round `at` from hamlet `k` would cost
    /// `player`, or why not.
    pub fn rumour_check(&self, player: PlayerId, k: usize, at: FxVec2) -> Result<Quote, Refused> {
        let stance = self.served(player, k)?;
        if self.tick < self.rumour_ready(player) {
            return Err(Refused::Busy);
        }
        let h = &self.hamlets.list[k];
        if h.setup.kind != HamletKind::Bazaar && !near(h.setup.at, at, RUMOUR_REACH) {
            return Err(Refused::TooFar);
        }
        let q = priced(stance, (RUMOUR_GRUB, 0));
        if !self.can_pay(player, q) {
            return Err(Refused::TooPoor);
        }
        Ok(q)
    }

    /// The tick `player` may buy a rumour again from.
    pub fn rumour_ready(&self, player: PlayerId) -> u32 {
        (self.hamlets.services.rumour_ready)
            .get(usize::from(player))
            .copied()
            .unwrap_or(0)
    }

    /// [`crate::Command::Rumour`].
    pub(crate) fn rumour(&mut self, player: PlayerId, k: u8, at: FxVec2) -> bool {
        let k = usize::from(k);
        let Ok(q) = self.rumour_check(player, k, at) else {
            return false;
        };
        let paid =
            (self.conquest.as_mut()).is_some_and(|c| c.economy.spend(player, q.grub, q.marrow));
        if !paid {
            return false;
        }
        let s = &mut self.hamlets.services;
        s.rumour_ready[usize::from(player)] = self.tick + RUMOUR_EVERY_SECS * TICKS_PER_SECOND;
        self.hear_rumour(Rumour {
            owner: player,
            at,
            until: self.tick + RUMOUR_SECS * TICKS_PER_SECOND,
        });
        true
    }

    /// `rumour` goes round: at most one live a player, the last.
    pub(crate) fn hear_rumour(&mut self, rumour: Rumour) {
        let rumours = &mut self.hamlets.services.rumours;
        rumours.retain(|r| r.owner != rumour.owner);
        rumours.push(rumour);
    }

    /// The live rumours.
    pub fn rumours(&self) -> &[Rumour] {
        &self.hamlets.services.rumours
    }

    /// The mercenaries hamlet `k` has left to hire out, and its items for
    /// sale by slot.
    pub fn stall(&self, k: usize) -> Option<(u8, [Option<ItemId>; SHOP_SLOTS])> {
        let s = self.hamlets.services.stalls.get(k)?;
        Some((s.pool, s.stock))
    }

    /// What hero `hero` of `player`'s would pay for the item in slot
    /// `slot` of hamlet `k`'s shop, and which item it is, or why not.
    pub fn buy_check(
        &self,
        player: PlayerId,
        hero: RegimentHandle,
        k: usize,
        slot: usize,
    ) -> Result<(ItemId, Quote), Refused> {
        let stance = (self.hamlets).serves(&self.regiments, &self.stances, k, player)?;
        let item = (self.hamlets.services.stalls[k].stock)
            .get(slot)
            .copied()
            .flatten()
            .ok_or(Refused::NoneLeft)?;
        let at = self.hamlets.list[k].setup.at;
        let carrier = (self.heroes.of_regiment(hero))
            .filter(|h| h.owner == player && h.items.contains(&None))
            .and_then(|_| self.regiments.standing(hero, player))
            .filter(|&i| near(self.regiments.position[i], at, TRADE_TILES));
        if carrier.is_none() {
            return Err(Refused::NoHero);
        }
        let tier = items::ITEMS.get(usize::from(item)).map_or(1, |i| i.tier);
        let q = priced(stance, item_price(tier));
        if !self.can_pay(player, q) {
            return Err(Refused::TooPoor);
        }
        Ok((item, q))
    }

    /// [`crate::Command::BuyItem`].
    pub(crate) fn buy_item(
        &mut self,
        player: PlayerId,
        hero: RegimentHandle,
        k: u8,
        slot: u8,
    ) -> bool {
        let (k, slot) = (usize::from(k), usize::from(slot));
        let Ok((item, q)) = self.buy_check(player, hero, k, slot) else {
            return false;
        };
        let paid =
            (self.conquest.as_mut()).is_some_and(|c| c.economy.spend(player, q.grub, q.marrow));
        if !paid {
            return false;
        }
        self.hamlets.services.stalls[k].stock[slot] = None;
        let at = self.hamlets.list[k].setup.at;
        let given = (self.heroes).give(hero, item, &mut self.regiments, &self.units, &self.roster);
        if let Some(owner) = given {
            (self.hamlets.services.told).push(crate::events::Event::ItemTaken {
                hero,
                owner,
                item,
                at,
            });
        }
        self.hamlets.ledger.remember(k, player, Deed::Traded, 1);
        true
    }

    /// A second goes by for the hamlets' services: stalls (see
    /// [`Services::tend`]), and contracts: the fallen are struck off,
    /// upkeep is paid, warned or the mercenary leaves.
    pub(crate) fn tend_services(&mut self) {
        let now = self.tick;
        let kinds = self
            .hamlets
            .list
            .iter()
            .map(|h| (h.setup.kind, h.standing()));
        self.hamlets.services.tend(kinds, now);
        let regs = &self.regiments;
        let before = self.hamlets.services.contracts.len();
        (self.hamlets.services.contracts).retain(|c| regs.resolve(c.regiment).is_some());
        if self.hamlets.services.contracts.len() != before {
            self.count_hired();
        }
        let mut n = 0;
        while n < self.hamlets.services.contracts.len() {
            let c = self.hamlets.services.contracts[n];
            n += 1;
            if now < c.due {
                continue;
            }
            // Overdue, it owes the missed minute as well.
            let owed = if c.overdue { 2 } else { 1 };
            let (grub, marrow) = (owed * c.upkeep.grub, owed * c.upkeep.marrow);
            let paid =
                (self.conquest.as_mut()).is_some_and(|e| e.economy.spend(c.owner, grub, marrow));
            let fighting = (self.regiments.resolve(c.regiment))
                .is_some_and(|i| self.regiments.foe(i).is_some());
            let entry = &mut self.hamlets.services.contracts[n - 1];
            if paid {
                entry.due = now + UPKEEP_SECS * TICKS_PER_SECOND;
                entry.overdue = false;
            } else if !c.overdue {
                entry.due = now + UPKEEP_SECS * TICKS_PER_SECOND;
                entry.overdue = true;
                self.events.hamlet(crate::events::Event::UpkeepUnpaid {
                    owner: c.owner,
                    regiment: c.regiment,
                });
            } else if !fighting {
                // Out of a fight: it goes (asked again each second until
                // then).
                self.mercenary_leaves(c.regiment);
                n -= 1;
            }
        }
    }

    /// Tell the economy the supply each player's mercenaries take.
    pub(crate) fn count_hired(&mut self) {
        let mut hired = self.hamlets.services.supply();
        for (h, c) in hired.iter_mut().zip(self.companies.supply()) {
            *h += c;
        }
        if let Some(c) = &mut self.conquest {
            c.economy.set_hired(hired);
        }
    }
}

/// A rumour's sight as a watch post.
pub(crate) fn rumour_sight() -> Fx {
    Fx::from_int(RUMOUR_TILES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_minutes_of_a_mercenary_cost_about_one_and_a_half_times_its_reference() {
        // Fee and the first minute at the hire, then minutes 1 to 4.
        for (r, reference) in HIRE_RULES.iter().zip([110, 128, 0, 260]) {
            if r.upkeep == (0, 0) {
                continue;
            }
            let five = r.fee.0 + 5 * r.upkeep.0;
            let ratio = five * 100 / reference;
            assert!((145..=155).contains(&ratio), "{ratio}%");
        }
    }

    #[test]
    fn friendly_hamlets_charge_a_tenth_less() {
        let q = priced(Stance::Friendly, (60, 0));
        assert_eq!((q.grub, q.marrow), (54, 0));
        assert_eq!(priced(Stance::Neutral, (60, 10)).grub, 60);
    }

    #[test]
    fn a_town_stocks_tiers_one_and_two_and_the_bazaar_up_to_three() {
        let tiers = |k, top, slots| {
            (0..slots)
                .map(|s| items::ITEMS[usize::from(stocked(k, s, top, 0).unwrap())].tier)
                .collect::<alloc::vec::Vec<_>>()
        };
        assert_eq!(tiers(0, 2, 2), [1, 2]);
        assert_eq!(tiers(1, 3, 4), [1, 2, 3, 1]);
        // A later restock may offer others.
        let later = (0..8u32).map(|t| stocked(0, 0, 2, t * RESTOCK_SECS * TICKS_PER_SECOND));
        assert!(later.collect::<alloc::collections::BTreeSet<_>>().len() > 1);
    }
}
