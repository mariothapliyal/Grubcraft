//! Playable hamlets (docs/47-the-reach-lives.md, stage 2; docs/07,
//! "Grubfolk hamlets"): the Grubfolk's Villages, Towns and Bazaar as
//! places, each with a garrison, a store, a market and an opinion of every
//! player (the relations ledger, [`crate::relations`]).
//!
//! - **The garrison.** One regiment of the [`GRUBFOLK`] party on the green,
//!   in the hamlet's own band: it fights only the players the hamlet is
//!   Hostile to, within [`GUARD_TILES`] of its home, walks home past
//!   [`LEASH_TILES`], and heals at home. Every other player's armies march
//!   through the green as past a friendly regiment. A garrison killed with
//!   no sack is raised afresh after [`REFORM_SECS`] with none of the
//!   hamlet's enemies near.
//! - **First contact.** A hamlet is unknown to a player until one of their
//!   regiments comes within [`MEET_TILES`]; unknown, it neither trades nor
//!   takes gifts.
//! - **The market.** A player's worker or caravan within [`TRADE_TILES`]
//!   buys Marrow for 100 Grub a lot, or sells Marrow for 100 Grub, at the
//!   hamlet's price (see [`Hamlet::quote`]). Each lot moves the price
//!   [`PRICE_STEP_PERCENT`] against the side that traded; it drifts back a
//!   little every [`DRIFT_SECS`]. One price for everyone at each hamlet.
//! - **Gifts** of Grub win liking from anywhere once a hamlet is known.
//! - **Sacking.** With no unbroken garrison within its leash, a player the
//!   hamlet is Hostile to who holds the green (a fighting regiment within
//!   [`SACK_TILES`] of its middle, none of their enemies within
//!   [`CLEAR_TILES`]) for [`SACK_SECS`] sacks it: they take its store, it
//!   burns (the dry ground of its cottage ring is set alight), stands
//!   ruined for [`RUIN_SECS`], then rebuilds with a fresh garrison, an
//!   empty store that refills over [`REFILL_SECS`], and a long memory. A
//!   sacked Bazaar never rebuilds.
//!
//! Hamlets are laid out only in a match with room for the world's parties,
//! everything reserved then; they are in the state hash.

use alloc::vec::Vec;

use gc_fixed::{Fx, FxVec2};

use crate::generals::near;
use crate::regiments::{RegimentHandle, Regiments, hash_handle};
use crate::relations::{Deed, Ledger, Stance};
use crate::stances::{MAX_BANDS, Stances};
use crate::{GRUBFOLK, PlayerId, StateHasher, TICKS_PER_SECOND, UnitId};

mod hirelings;
pub use hirelings::*;

/// The most hamlets a map has.
pub const MAX_HAMLETS: usize = 16;
/// A garrison goes for the hamlet's enemies this near its home (tiles).
pub const GUARD_TILES: i32 = 12;
/// A garrison strayed this far from home walks back.
pub const LEASH_TILES: i32 = 16;
/// A player's regiment this near a hamlet's middle meets it.
pub const MEET_TILES: i32 = 20;
/// A trader this near a hamlet's middle may trade there.
pub const TRADE_TILES: i32 = 8;
/// Enemies of a player this near a hamlet's middle hold it against them:
/// no trade, and no sack.
pub const CLEAR_TILES: i32 = 10;
/// Holding the green: a fighting regiment this near the middle.
pub const SACK_TILES: i32 = 6;
/// How long the green must be held to sack it.
pub const SACK_SECS: u32 = 20;
/// How long a sacked hamlet stands ruined.
pub const RUIN_SECS: u32 = 300;
/// How long a rebuilt hamlet's store takes to fill.
pub const REFILL_SECS: u32 = 600;
/// A garrison killed without a sack is raised again after this long.
pub const REFORM_SECS: u32 = 180;
/// The Grub a lot of trade is worth.
pub const LOT_GRUB: u32 = 100;
/// Each lot moves the price this much against the trade, in percent.
pub const PRICE_STEP_PERCENT: i32 = 5;
/// The price drifts back by 1% of its base every this many seconds.
pub const DRIFT_SECS: u32 = 10;
/// What a garrison at home heals each second, in percent of full.
pub const HEAL_PERCENT: u32 = 5;
/// How often hamlets look about them: twice a second.
pub const LOOK_TICKS: u32 = TICKS_PER_SECOND / 2;

/// A kind of hamlet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum HamletKind {
    #[default]
    Village,
    Town,
    Bazaar,
}

impl HamletKind {
    /// The Grub and Marrow a full store holds: what a sack takes.
    pub fn store(self) -> (u32, u32) {
        match self {
            HamletKind::Village => (400, 100),
            HamletKind::Town => (700, 180),
            HamletKind::Bazaar => (1200, 300),
        }
    }

    /// The price of a Marrow in Grub when nobody has traded, in Fx.
    pub fn base_price(self) -> Fx {
        match self {
            HamletKind::Village => Fx::from_int(4),
            HamletKind::Town => Fx::from_ratio(18, 5),
            HamletKind::Bazaar => Fx::from_ratio(16, 5),
        }
    }

    pub fn from_u8(v: u8) -> Option<HamletKind> {
        match v {
            0 => Some(HamletKind::Village),
            1 => Some(HamletKind::Town),
            2 => Some(HamletKind::Bazaar),
            _ => None,
        }
    }
}

/// A hamlet as the map lays it out (see [`crate::ConquestSetup::hamlets`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HamletSetup {
    /// Its middle, in tiles.
    pub at: FxVec2,
    pub kind: HamletKind,
    /// Its garrison's unit type in the world's unit table, if it has one.
    pub garrison: Option<UnitId>,
}

/// One hamlet in play.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Hamlet {
    pub(crate) setup: HamletSetup,
    pub(crate) garrison: Option<RegimentHandle>,
    /// Where its garrison stands at home.
    home: FxVec2,
    /// Its store.
    grub: u32,
    marrow: u32,
    /// What a Marrow costs here now, in Grub.
    pub(crate) price: Fx,
    /// The tick it rebuilds (sacked), or 0 standing.
    ruined_until: u32,
    /// A sacked Bazaar: never rebuilds.
    razed: bool,
    /// The players who have met it, as a bitmask.
    pub(crate) known: u8,
    /// Who is holding its green to sack it, and since when.
    sack: Option<(PlayerId, u32)>,
    /// Since when it has had no garrison (killed with no sack).
    bare_since: Option<u32>,
    /// The players who attacked it since the ledger last settled (a
    /// bitmask): one order to many regiments is one attack.
    provoked: u8,
}

/// Why a trade or gift was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    NoHamlet,
    Unknown,
    Ruined,
    Hostile,
    /// An enemy of the player holds it.
    Held,
    /// No worker or caravan of the player near enough.
    NoTrader,
    TooPoor,
    /// Wary of the player: it sells them nothing but Marrow, dearer.
    Wary,
    /// None of the player's regiments near enough.
    Absent,
    /// Nothing of that kind left (its pool or shop slot is empty, or it
    /// never had any).
    NoneLeft,
    /// The hire would take the player over their supply cap.
    NoSupply,
    /// The player's last rumour was too lately.
    Busy,
    /// The rumour points too far from the hamlet.
    TooFar,
    /// No hero of the player's with a free slot near enough.
    NoHero,
    /// The company trusts its employer too well to be bought.
    Loyal,
    /// The company is not free: it serves someone (or, for an outbid, is
    /// not serving), or is changing hands.
    Taken,
}

/// The price of one lot: what the player pays and what they get.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quote {
    pub grub: u32,
    pub marrow: u32,
}

/// A hamlet as the screen and the computer players see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HamletView {
    pub at: FxVec2,
    pub kind: HamletKind,
    pub garrison: Option<RegimentHandle>,
    pub ruined: bool,
    pub razed: bool,
    pub known: u8,
    /// Its store: what a sack would take.
    pub grub: u32,
    pub marrow: u32,
    /// What a Marrow costs here now, in Grub, before stance.
    pub price: Fx,
    /// Who is sacking it and since when.
    pub sack: Option<(PlayerId, u32)>,
}

impl Hamlet {
    pub(crate) fn standing(&self) -> bool {
        self.ruined_until == 0 && !self.razed
    }

    /// The price of a lot here for a player of stance `stance`: buying
    /// Marrow (`buy`) for [`LOT_GRUB`], or selling Marrow for it. Buying
    /// costs 25% more Wary and 10% less Friendly; selling pays 70% of the
    /// buying price, whatever the stance.
    pub(crate) fn quote(&self, stance: Stance, buy: bool) -> Quote {
        let mut price = self.price;
        if buy {
            match stance {
                Stance::Wary => price = price * Fx::from_ratio(5, 4),
                Stance::Friendly => price = price * Fx::from_ratio(9, 10),
                _ => {}
            }
        } else {
            price = price * Fx::from_ratio(7, 10);
        }
        // Marrow worth a lot at this price, at least one.
        let marrow = (Fx::from_int(LOT_GRUB as i32) / price.max(Fx::ONE / 16))
            .floor_int()
            .max(1);
        Quote {
            grub: LOT_GRUB,
            marrow: marrow as u32,
        }
    }
}

/// Every hamlet in play, and the ledger of what they think.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hamlets {
    pub(crate) list: Vec<Hamlet>,
    pub(crate) ledger: Ledger,
    /// Their mercenaries, rumours and items.
    pub(crate) services: Services,
    /// What they ask of the players (see [`crate::pleas`]).
    pub(crate) pleas: crate::pleas::Pleas,
}

/// The band hamlet `k`'s garrison is in.
pub(crate) fn band_of(k: usize) -> u8 {
    (k + 1) as u8
}

impl Hamlets {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Set out the hamlets `setups`, their stores full, no garrisons yet
    /// and every player liked by `liking`.
    pub(crate) fn lay_out(
        setups: &[HamletSetup],
        hires: [Option<UnitId>; HIRE_KINDS],
        liking: i32,
    ) -> Hamlets {
        let n = setups.len().min(MAX_HAMLETS).min(MAX_BANDS - 1);
        let mut list = Vec::with_capacity(n);
        for s in setups.iter().take(n) {
            let (grub, marrow) = s.kind.store();
            list.push(Hamlet {
                setup: *s,
                home: s.at,
                grub,
                marrow,
                price: s.kind.base_price(),
                ..Hamlet::default()
            });
        }
        Hamlets {
            ledger: Ledger::new(list.len(), liking),
            services: Services::new(list.iter().map(|h| h.setup.kind), hires),
            list,
            pleas: crate::pleas::Pleas::default(),
        }
    }

    pub(crate) fn views(&self) -> impl Iterator<Item = HamletView> + '_ {
        self.list.iter().map(|h| HamletView {
            at: h.setup.at,
            kind: h.setup.kind,
            garrison: h.garrison,
            ruined: h.ruined_until != 0,
            razed: h.razed,
            known: h.known,
            grub: h.grub,
            marrow: h.marrow,
            price: h.price,
            sack: h.sack,
        })
    }

    /// The hamlet whose garrison is regiment `i`, by its band.
    pub(crate) fn of_band(&self, band: u8) -> Option<usize> {
        let k = usize::from(band).checked_sub(1)?;
        (k < self.list.len()).then_some(k)
    }

    /// Hamlet `k`'s price of a lot for `player`.
    pub(crate) fn quote(&self, k: usize, player: PlayerId, buy: bool) -> Option<Quote> {
        let h = self.list.get(k)?;
        Some(h.quote(self.price_stance(k, player), buy))
    }

    /// The stance hamlet `k` prices things for `player` by: its own, or
    /// Friendly while it owes them a favour (see [`crate::pleas`]).
    fn price_stance(&self, k: usize, player: PlayerId) -> Stance {
        match self.pleas.favours(k, player) {
            true => Stance::Friendly,
            false => self.ledger.stance(k, player),
        }
    }

    /// Whether `player` may deal with hamlet `k`: known, standing, not
    /// Hostile to them, not held against them.
    pub(crate) fn may_deal(
        &self,
        regs: &Regiments,
        stances: &Stances,
        k: usize,
        player: PlayerId,
    ) -> Result<(), Refused> {
        let h = self.met_standing(k, player)?;
        if self.ledger.stance(k, player) == Stance::Hostile {
            return Err(Refused::Hostile);
        }
        if held_against(regs, stances, h.setup.at, player) {
            return Err(Refused::Held);
        }
        Ok(())
    }

    /// Hamlet `k`, if `player` has met it and it stands.
    fn met_standing(&self, k: usize, player: PlayerId) -> Result<&Hamlet, Refused> {
        let h = self.list.get(k).ok_or(Refused::NoHamlet)?;
        if h.known >> player & 1 == 0 {
            return Err(Refused::Unknown);
        }
        if !h.standing() {
            return Err(Refused::Ruined);
        }
        Ok(h)
    }

    /// A lot is traded at hamlet `k`: the price moves against the trade.
    pub(crate) fn traded(&mut self, k: usize, player: PlayerId, buy: bool) {
        let Some(h) = self.list.get_mut(k) else {
            return;
        };
        let step = Fx::from_ratio(PRICE_STEP_PERCENT, 100);
        h.price = if buy {
            h.price + h.price * step
        } else {
            h.price - h.price * step
        };
        self.ledger.remember(k, player, Deed::Traded, 1);
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        h.u32(self.list.len() as u32);
        for x in &self.list {
            hash_handle(h, x.garrison);
            h.i32(x.home.x.raw());
            h.i32(x.home.y.raw());
            h.u32(x.grub);
            h.u32(x.marrow);
            h.i32(x.price.raw());
            h.u32(x.ruined_until);
            h.u8(u8::from(x.razed));
            h.u8(x.known);
            match x.sack {
                Some((p, since)) => {
                    h.u8(p);
                    h.u32(since);
                }
                None => h.u8(u8::MAX),
            }
            h.u32(x.bare_since.map_or(u32::MAX, |t| t));
            h.u8(x.provoked);
        }
        self.ledger.hash_into(h);
        self.services.hash_into(h);
        self.pleas.hash_into(h);
    }
}

/// The nearest live, unbroken regiment within `tiles` of `at` that `keep`
/// takes (the lowest slot among equals).
pub(crate) fn nearest_fighting(
    regs: &Regiments,
    at: FxVec2,
    tiles: i32,
    keep: impl Fn(usize) -> bool,
) -> Option<usize> {
    (0..regs.alive.len())
        .filter(|&r| regs.fit(r) && near(regs.position[r], at, tiles) && keep(r))
        .min_by_key(|&r| ((regs.position[r] - at).length_sq_raw(), r))
}

/// Whether a regiment `player` fights, not broken and not a hamlet's
/// garrison, stands within [`CLEAR_TILES`] of `at`: the hamlet there is
/// held against them (for trade, sacking, and the Concord's Hire Militia
/// and caravans).
pub(crate) fn held_against(
    regs: &Regiments,
    stances: &Stances,
    at: FxVec2,
    player: PlayerId,
) -> bool {
    nearest_fighting(regs, at, CLEAR_TILES, |r| {
        regs.owner[r] != GRUBFOLK && regs.fights_party(stances, player, r)
    })
    .is_some()
}

/// What a look decided for a hamlet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Move {
    Attack(RegimentHandle, RegimentHandle),
    Home(RegimentHandle, FxVec2),
    /// Hamlet `k` was met by these players (a bitmask).
    Met(u16, u8),
    /// Hamlet `k` was sacked by the player.
    Sacked(u16, PlayerId),
    /// Hamlet `k` rebuilds (`true`), or raises a new garrison.
    Raise(u16, bool),
}

impl Hamlets {
    /// One look at every hamlet at tick `now`. What garrisons are to do,
    /// and hamlets met, sacked and raised, go in `moves`.
    pub(crate) fn look(
        &mut self,
        regs: &mut Regiments,
        stances: &Stances,
        civil: impl Fn(UnitId) -> bool,
        hp_per_model: impl Fn(UnitId) -> u16,
        now: u32,
        moves: &mut Vec<Move>,
    ) {
        // The players (never the world's parties), who can meet a hamlet.
        let players = (0..8)
            .filter(|&o| stances.players_mask() >> o & 1 == 1 && !stances.is_world(o))
            .fold(0u8, |m, o| m | 1 << o);
        let second = now.is_multiple_of(TICKS_PER_SECOND);
        let drift = now.is_multiple_of(DRIFT_SECS * TICKS_PER_SECOND);
        for (k, h) in self.list.iter_mut().enumerate() {
            let at = h.setup.at;
            // First contact (until every player has met it).
            let mut met = 0u8;
            let unmet = (0..regs.alive.len()).filter(|_| h.known & players != players);
            for r in unmet {
                let o = regs.owner[r];
                if regs.alive[r]
                    && players >> o & 1 == 1
                    && (h.known | met) >> o & 1 == 0
                    && near(regs.position[r], at, MEET_TILES)
                {
                    met |= 1 << o;
                }
            }
            if met != 0 {
                h.known |= met;
                moves.push(Move::Met(k as u16, met));
            }
            if drift {
                let base = h.setup.kind.base_price();
                let step = base / 100;
                h.price = if h.price > base {
                    (h.price - step).max(base)
                } else {
                    (h.price + step).min(base)
                };
            }
            if h.razed {
                continue;
            }
            if h.ruined_until != 0 {
                if now >= h.ruined_until {
                    h.ruined_until = 0;
                    h.sack = None;
                    moves.push(Move::Raise(k as u16, true));
                }
                continue;
            }
            if second {
                let (grub, marrow) = h.setup.kind.store();
                h.grub = (h.grub + grub.div_ceil(REFILL_SECS)).min(grub);
                h.marrow = (h.marrow + marrow.div_ceil(REFILL_SECS)).min(marrow);
            }
            let band = band_of(k);
            let foes = stances.band_foes(band);
            // The hamlet's enemies' nearest fighting regiment within reach.
            let enemy = |regs: &Regiments, from: FxVec2, tiles: i32| {
                nearest_fighting(regs, from, tiles, |r| foes >> regs.owner[r] & 1 == 1)
            };
            let garrison = h.garrison.and_then(|g| regs.resolve(g));
            match garrison {
                Some(i) => {
                    h.bare_since = None;
                    let g = regs.handle(i);
                    let foe = (foes != 0)
                        .then(|| enemy(regs, h.home, GUARD_TILES))
                        .flatten();
                    let strayed = !near(regs.position[i], h.home, LEASH_TILES);
                    if let (Some(f), false) = (foe, strayed) {
                        let keeps = regs.attack_target[i]
                            .and_then(|t| regs.resolve(t))
                            .is_some_and(|t| {
                                foes >> regs.owner[t] & 1 == 1
                                    && !regs.morale_state[t].broken()
                                    && near(regs.position[t], h.home, LEASH_TILES)
                            });
                        if !keeps {
                            moves.push(Move::Attack(g, regs.handle(f)));
                        }
                    } else if !near(regs.position[i], h.home, 2) {
                        if regs.attack_target[i].is_some() || regs.idle(i) {
                            moves.push(Move::Home(g, h.home));
                        }
                    } else if second && regs.engaged[i].is_none() {
                        let full = hp_per_model(regs.unit[i]);
                        let amount = (u32::from(full) * HEAL_PERCENT / 100).max(1) as u16;
                        regs.mend(i, amount, full);
                    }
                }
                None => {
                    h.garrison = None;
                    let since = *h.bare_since.get_or_insert(now);
                    if now >= since + REFORM_SECS * TICKS_PER_SECOND
                        && enemy(regs, at, CLEAR_TILES).is_none()
                    {
                        h.bare_since = None;
                        moves.push(Move::Raise(k as u16, false));
                    }
                }
            }
            // Sacking: no unbroken garrison within its leash.
            let guarded = garrison.is_some_and(|i| {
                !regs.morale_state[i].broken() && near(regs.position[i], h.home, LEASH_TILES)
            });
            let holder = (!guarded)
                .then(|| {
                    nearest_fighting(regs, at, SACK_TILES, |r| {
                        foes >> regs.owner[r] & 1 == 1 && !civil(regs.unit[r])
                    })
                })
                .flatten()
                .map(|r| regs.owner[r])
                .filter(|&p| !held_against(regs, stances, at, p));
            h.sack = match (holder, h.sack) {
                (Some(p), Some((q, since))) if p == q => {
                    if now >= since + SACK_SECS * TICKS_PER_SECOND {
                        moves.push(Move::Sacked(k as u16, p));
                        None
                    } else {
                        Some((q, since))
                    }
                }
                (Some(p), _) => Some((p, now)),
                (None, _) => None,
            };
        }
    }

    /// Hamlet `k` was sacked by `p` at `now`: the store it gives up.
    pub(crate) fn sack(&mut self, k: usize, p: PlayerId, now: u32) -> (u32, u32) {
        let h = &mut self.list[k];
        let loot = (h.grub, h.marrow);
        h.grub = 0;
        h.marrow = 0;
        h.sack = None;
        self.services.sacked(k);
        if h.setup.kind == HamletKind::Bazaar {
            h.razed = true;
        } else {
            h.ruined_until = now + RUIN_SECS * TICKS_PER_SECOND;
        }
        self.ledger
            .remember_with_kin(k, p, Deed::Raided, Deed::KinAttacked);
        loot
    }

    /// Whether hamlet `k`'s garrison is fighting a regiment of `p`'s.
    pub(crate) fn fighting(&self, regs: &Regiments, k: usize, p: PlayerId) -> bool {
        (self.list[k].garrison)
            .and_then(|g| regs.resolve(g))
            .and_then(|i| regs.foe(i))
            .is_some_and(|e| regs.owner[e] == p)
    }
}

/// The ring of a sacked hamlet's cottages, in tiles from its middle: what
/// burns.
const BURN_RING: (i32, i32) = (7, 9);

/// The tiles of the cottage ring round a hamlet whose middle is `at`, row
/// by row: what a sack sets alight.
pub fn burn_ring(at: FxVec2) -> impl Iterator<Item = (i32, i32)> {
    let (cx, cy) = (at.x.floor_int(), at.y.floor_int());
    let (r0, r1) = BURN_RING;
    (cy - r1..=cy + r1)
        .flat_map(move |y| (cx - r1..=cx + r1).map(move |x| (x, y)))
        .filter(move |&(x, y)| {
            let d2 = (x - cx) * (x - cx) + (y - cy) * (y - cy);
            (r0 * r0..=r1 * r1).contains(&d2)
        })
}

/// Raise a Grubfolk regiment of `unit` in band `band` at room near `at`
/// (a hamlet's garrison, a lost caravan).
pub(crate) fn raise(
    regs: &mut Regiments,
    units: &[crate::UnitStats],
    nav: &crate::nav::Nav,
    unit: UnitId,
    at: FxVec2,
    band: u8,
) -> Option<(RegimentHandle, FxVec2)> {
    let stats = units.get(usize::from(unit))?;
    let spots = core::iter::once(at).chain(crate::powers::rings_round(at, 0));
    let spot = crate::powers::spot_among(regs, nav, stats, GRUBFOLK, spots)?;
    let h = regs.spawn(GRUBFOLK, unit, spot, gc_fixed::Angle::ZERO, stats)?;
    regs.band[h.index as usize] = band;
    Some((h, spot))
}

impl crate::World {
    /// Set out the hamlets `setups` with their garrisons, in a match with
    /// room for the world's parties.
    pub(crate) fn lay_out_hamlets(
        &mut self,
        setups: &[HamletSetup],
        hires: [Option<UnitId>; HIRE_KINDS],
        liking: i32,
    ) {
        if setups.is_empty() || !self.stances.is_world(GRUBFOLK) {
            return;
        }
        self.hamlets = Hamlets::lay_out(setups, hires, liking);
        self.hamlet_moves = Vec::with_capacity(self.hamlets.list.len() * 3);
        for k in 0..self.hamlets.list.len() {
            self.raise_garrison(k);
        }
    }

    /// Hamlet `k` raises a fresh garrison at room near its middle, which
    /// becomes its home, and it starts to see.
    fn raise_garrison(&mut self, k: usize) {
        let (regs, units, nav) = (&mut self.regiments, &self.units, &self.nav);
        let s = &self.hamlets.list[k].setup;
        let raised = s
            .garrison
            .and_then(|unit| raise(regs, units, nav, unit, s.at, band_of(k)));
        let h = &mut self.hamlets.list[k];
        h.garrison = raised.map(|(g, _)| g);
        if let Some((g, home)) = raised {
            h.home = home;
            if let Some(i) = self.regiments.resolve(g) {
                self.vision
                    .start(&self.regiments, &self.units, &self.terrain, i);
            }
        }
    }

    /// The hamlets' look (see the module docs), every [`LOOK_TICKS`], and
    /// once a second the ledger's fading and stances.
    pub(crate) fn tend_hamlets(&mut self) {
        if self.hamlets.is_empty() {
            return;
        }
        for e in self.hamlets.services.told.drain(..) {
            self.events.hamlet(e);
        }
        if !self.tick.is_multiple_of(LOOK_TICKS) {
            return;
        }
        let mut moves = core::mem::take(&mut self.hamlet_moves);
        moves.clear();
        let (units, combat) = (&self.units, &self.combat);
        self.hamlets.look(
            &mut self.regiments,
            &self.stances,
            |unit| combat.civil_unit(unit),
            |unit| units.get(usize::from(unit)).map_or(1, |s| s.hp_per_model),
            self.tick,
            &mut moves,
        );
        for &m in &moves {
            self.hamlet_move(m);
        }
        self.hamlet_moves = moves;
        if self.tick.is_multiple_of(TICKS_PER_SECOND) {
            self.settle_hamlets();
            self.tend_services();
            self.tend_pleas();
            for e in self.hamlets.services.told.drain(..) {
                self.events.hamlet(e);
            }
        }
    }

    fn hamlet_move(&mut self, m: Move) {
        use crate::events::Event;
        match m {
            Move::Attack(h, target) => {
                self.regiments.attack(h, target);
            }
            Move::Home(h, home) => {
                self.march(
                    h,
                    crate::orders::Step::Move {
                        target: home,
                        facing: Some(gc_fixed::Angle::ZERO),
                        files: 0,
                        pace: Fx::ZERO,
                        hunt: false,
                        brigade: 0,
                    },
                );
            }
            Move::Met(k, players) => {
                let at = self.hamlets.list[usize::from(k)].setup.at;
                self.events.hamlet(Event::HamletMet {
                    hamlet: k,
                    players,
                    at,
                });
            }
            Move::Sacked(k, p) => {
                let at = self.hamlets.list[usize::from(k)].setup.at;
                let (grub, marrow) = self.hamlets.sack(usize::from(k), p, self.tick);
                if let Some(c) = &mut self.conquest {
                    c.economy.refund(p, grub, marrow);
                    c.economy.close_post(usize::from(k), true);
                }
                self.burn_hamlet(at);
                self.events.hamlet(Event::HamletSacked {
                    hamlet: k,
                    by: p,
                    grub,
                    marrow,
                    at,
                });
            }
            Move::Raise(k, rebuilt) => {
                let k = usize::from(k);
                let h = self.hamlets.list[k];
                if h.garrison.and_then(|g| self.regiments.resolve(g)).is_none() {
                    self.raise_garrison(k);
                }
                if rebuilt && let Some(c) = &mut self.conquest {
                    c.economy.close_post(k, false);
                }
                // Told only when it rebuilt or a guard did come (no room on
                // the green: it tries again later).
                if rebuilt || self.hamlets.list[k].garrison.is_some() {
                    self.events.hamlet(Event::HamletRaised {
                        hamlet: k as u16,
                        at: h.setup.at,
                    });
                }
            }
        }
    }

    /// The dry ground of a sacked hamlet's cottage ring catches fire,
    /// whatever the weather: the hamlet is burned.
    fn burn_hamlet(&mut self, at: FxVec2) {
        // Told as woods catching are, when the fires next burn.
        for (x, y) in burn_ring(at) {
            self.fires.kindle(&self.terrain, x, y);
        }
    }

    /// A second goes by for the ledger: memories fade, and stances (and
    /// with them the bands' foes) are worked out afresh.
    fn settle_hamlets(&mut self) {
        let players = self.stances.players_mask();
        for h in &mut self.hamlets.list {
            h.provoked = 0;
        }
        // The ledger is lent out so the stances and events can change.
        let mut ledger = core::mem::take(&mut self.hamlets.ledger);
        ledger.fade();
        let (regs, hamlets, stances, events) = (
            &self.regiments,
            &self.hamlets,
            &mut self.stances,
            &mut self.events,
        );
        ledger.settle(
            players,
            |k, p| hamlets.fighting(regs, k, p),
            |k, p, stance| {
                stances.set_band_foe(band_of(k), p, stance == Stance::Hostile);
                events.hamlet(crate::events::Event::HamletStance {
                    hamlet: k as u16,
                    player: p,
                    stance,
                });
            },
        );
        self.hamlets.ledger = ledger;
    }
}

impl crate::World {
    /// The hamlets (Conquest only; none in a match without the world's
    /// parties), by number.
    pub fn hamlets(&self) -> impl Iterator<Item = HamletView> + '_ {
        self.hamlets.views()
    }

    /// What hamlet `k` thinks of `player`, and why.
    pub fn hamlet_opinion(&self, k: usize, player: PlayerId) -> Option<crate::relations::Opinion> {
        (k < self.hamlets.list.len()).then(|| self.hamlets.ledger.opinion(k, player))
    }

    /// Hamlet `k`'s stance to `player` (Neutral for no such hamlet).
    pub fn hamlet_stance(&self, k: usize, player: PlayerId) -> crate::relations::Stance {
        self.hamlets.ledger.stance(k, player)
    }

    /// Whether hamlet `k` will deal with `player` at all, whoever trades,
    /// and what one lot costs and gives there (buying Marrow if `buy`):
    /// the hamlet's half of [`World::barter_check`].
    pub fn deal_quote(&self, player: PlayerId, k: usize, buy: bool) -> Result<Quote, Refused> {
        (self.hamlets).may_deal(&self.regiments, &self.stances, k, player)?;
        self.hamlets.quote(k, player, buy).ok_or(Refused::NoHamlet)
    }

    /// Whether `player` spares regiment `h`: a hamlet's garrison that
    /// their side would fight as a party but whose hamlet is not Hostile
    /// to them (orders on it are a move; attacking it is an act).
    pub fn spares(&self, player: PlayerId, h: RegimentHandle) -> bool {
        self.regiments.resolve(h).is_some_and(|i| {
            self.stances.hostile(player, self.regiments.owner[i])
                && !self.regiments.fights_party(&self.stances, player, i)
        })
    }

    /// The hamlet whose garrison regiment `h` is, if it is one.
    pub fn hamlet_of(&self, h: RegimentHandle) -> Option<usize> {
        let i = self.regiments.resolve(h)?;
        (self.regiments.owner[i] == GRUBFOLK)
            .then(|| self.hamlets.of_band(self.regiments.band[i]))
            .flatten()
    }

    /// What `player`'s trader `trader` would pay and get for one lot at
    /// hamlet `k` (buying Marrow if `buy`, else selling it), or why not.
    pub fn barter_check(
        &self,
        player: PlayerId,
        trader: RegimentHandle,
        k: usize,
        buy: bool,
    ) -> Result<Quote, Refused> {
        // The hamlet's own answer, then the trader's.
        let q = self.deal_quote(player, k, buy)?;
        let at = self.hamlets.list[k].setup.at;
        (self.regiments.standing(trader, player))
            .filter(|&i| self.combat.civil(&self.regiments, i))
            .filter(|&i| near(self.regiments.position[i], at, TRADE_TILES))
            .ok_or(Refused::NoTrader)?;
        let (grub, marrow) = if buy { (q.grub, 0) } else { (0, q.marrow) };
        let rich =
            (self.conquest.as_ref()).is_some_and(|c| c.economy.can_afford(player, grub, marrow));
        if !rich {
            return Err(Refused::TooPoor);
        }
        Ok(q)
    }

    /// [`crate::Command::Barter`].
    pub(crate) fn barter(
        &mut self,
        player: PlayerId,
        trader: RegimentHandle,
        k: u8,
        buy: bool,
    ) -> bool {
        let k = usize::from(k);
        let Ok(q) = self.barter_check(player, trader, k, buy) else {
            return false;
        };
        let Some(c) = &mut self.conquest else {
            return false;
        };
        let paid = if buy {
            c.economy.spend(player, q.grub, 0) && {
                c.economy.refund(player, 0, q.marrow);
                true
            }
        } else {
            c.economy.spend(player, 0, q.marrow) && {
                c.economy.refund(player, q.grub, 0);
                true
            }
        };
        if paid {
            self.hamlets.traded(k, player, buy);
        }
        paid
    }

    /// Whether `player` may give hamlet `k` `lots` of 100 Grub, or why not.
    pub fn gift_check(&self, player: PlayerId, k: usize, lots: u8) -> Result<(), Refused> {
        self.hamlets.met_standing(k, player)?;
        let grub = u32::from(lots) * LOT_GRUB;
        let rich = (self.conquest.as_ref()).is_some_and(|c| c.economy.can_afford(player, grub, 0));
        if lots == 0 || !rich {
            return Err(Refused::TooPoor);
        }
        Ok(())
    }

    /// [`crate::Command::Gift`]: liking for every 20 Grub given.
    pub(crate) fn gift(&mut self, player: PlayerId, k: u8, lots: u8) -> bool {
        let k = usize::from(k);
        if self.gift_check(player, k, lots).is_err() {
            return false;
        }
        let grub = u32::from(lots) * LOT_GRUB;
        let paid = (self.conquest.as_mut()).is_some_and(|c| c.economy.spend(player, grub, 0));
        if paid {
            // One it asked for counts twice (and no further than any).
            let times = if self.gift_eases(player, k) { 2 } else { 1 };
            self.hamlets
                .ledger
                .remember(k, player, Deed::Gift, times * (grub / 20) as i32);
        }
        paid
    }

    /// `player` sets on regiment `target`: if it is a garrison of a hamlet
    /// not yet Hostile to them, that is an attack on the hamlet (its kin
    /// hear of it), and it turns at the ledger's next second.
    pub(crate) fn provoke(&mut self, player: PlayerId, target: RegimentHandle) {
        if !self.spares(player, target) {
            return;
        }
        self.provoke_company(player, target);
        if let Some(k) = self.hamlet_of(target)
            && self.hamlets.list[k].provoked >> player & 1 == 0
        {
            self.hamlets.list[k].provoked |= 1 << player;
            (self.hamlets.ledger).remember_with_kin(k, player, Deed::Attacked, Deed::KinAttacked);
        }
    }

    /// Creeps cleared by `by` near a hamlet's home win its liking, and a
    /// little of its kin's.
    pub(crate) fn creeps_cleared_near(&mut self, by: PlayerId, at: FxVec2) {
        for k in 0..self.hamlets.list.len() {
            if near(self.hamlets.list[k].setup.at, at, CREEPS_NEAR_TILES) {
                (self.hamlets.ledger).remember_with_kin(k, by, Deed::Creeps, Deed::KinCreeps);
            }
        }
    }
}

/// Clearing a creep camp this near a hamlet (tiles) is a kindness to it.
pub const CREEPS_NEAR_TILES: i32 = 30;

#[cfg(test)]
mod tests {
    use super::*;

    fn village() -> Hamlet {
        let s = HamletSetup {
            kind: HamletKind::Village,
            ..HamletSetup::default()
        };
        Hamlet {
            setup: s,
            price: s.kind.base_price(),
            ..Hamlet::default()
        }
    }

    #[test]
    fn a_lot_of_marrow_costs_more_wary_and_less_friendly_and_sells_for_less() {
        let h = village();
        assert_eq!(h.quote(Stance::Neutral, true).marrow, 25);
        assert_eq!(h.quote(Stance::Wary, true).marrow, 20);
        assert_eq!(h.quote(Stance::Friendly, true).marrow, 27);
        // Selling: 100 Grub for Marrow at 70% of 4 a Marrow.
        assert_eq!(h.quote(Stance::Friendly, false).marrow, 35);
    }

    #[test]
    fn buying_a_thousand_grub_of_marrow_costs_about_thirty_percent_more_than_the_first_lot() {
        let mut hs = Hamlets {
            list: alloc::vec![village()],
            ledger: Ledger::new(1, crate::relations::START_LIKING),
            services: Services::default(),
            pleas: crate::pleas::Pleas::default(),
        };
        let first = hs.quote(0, 0, true).unwrap().marrow;
        let mut got = 0;
        for _ in 0..10 {
            got += hs.quote(0, 0, true).unwrap().marrow;
            hs.traded(0, 0, true);
        }
        // Ten lots at the first lot's rate would have given ten times as
        // much; the rising price makes it cost about 30% more a Marrow.
        let dearer = (first * 10 * 100 / got) as i32 - 100;
        assert!((20..=35).contains(&dearer), "{dearer}% dearer");
        assert!(hs.ledger.liking(0, 0) > crate::relations::START_LIKING);
    }
}
