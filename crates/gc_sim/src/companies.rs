//! Mercenary companies (docs/47-the-reach-lives.md, stage 3, "Mercenary
//! companies"): bands of Grubfolk or Titan-spawn swords for hire, each a
//! captain and a roster of regiments, that wander between the hamlets and
//! serve whoever pays.
//!
//! - **Serving means owning.** A hired company's regiments are the
//!   employer's while the contract runs, so they take orders, fight,
//!   march in brigades, see and count against supply as the employer's own
//!   do. When it ends they are the Grubfolk's again, in the company's own
//!   band ([`band_of`]), which fights only the players it is Hostile to.
//! - **Changing hands is never mid-fight.** A company goes back to the
//!   Grubfolk only once none of its regiments is fighting, asked again each
//!   second; a player put out of the match loses it at once. A company
//!   leaving takes no more orders from its employer and drops those queued,
//!   so its fight ends; one fighting can't be hired, and a free one doesn't
//!   wander off mid-fight.
//! - **Hiring** ([`crate::World::hire_company_check`]) wants one of the
//!   player's unbroken regiments within [`PRESENCE_TILES`] of a regiment of
//!   the company, the company free (not serving, leaving or turning) and
//!   Neutral or better to them, the supply, and the fee and the first
//!   minute's upkeep ([`COMPANY_RULES`]). The term is [`TERM_SECS`];
//!   upkeep falls due each [`UPKEEP_SECS`]. A player who ever cheated a
//!   company pays [`CHEAT_PERCENT`] more.
//! - **Unpaid**, the contract is overdue (the player is told) and the next
//!   payment owes both minutes; unpaid again, the company leaves: a cheat,
//!   which the company remembers and its kin hear of. Dismissing it is not
//!   a cheat, nor a term run out, but an overdue minute is paid then, or
//!   it is one.
//! - **Outbidding** ([`crate::World::outbid_check`]): a rival, present as
//!   for a hire, offers [`OUTBID_PERCENT`] of the fee. A company takes it
//!   when its trust in its employer plus its honour is below
//!   [`LOYAL_SUM`]; else it is loyal. Taking it is two steps: out of a
//!   fight it goes back to the Grubfolk, then walks to the rival's nearest
//!   regiment and is theirs once no enemy of theirs stands within
//!   [`HANDOVER_TILES`] of it and they can still pay, when they pay. The
//!   offer lapses after [`OFFER_SECS`].
//! - **Wandering.** A free company walks to the next standing hamlet (in
//!   hamlet order) every [`WANDER_SECS`], and camps [`CAMP_TILES`] off its
//!   green, clear of its trade and its fights.
//! - **Kin.** The companies keep their own ledger ([`crate::relations`]):
//!   paid upkeep earns trust, late upkeep and broken contracts cost it,
//!   and an attack on a free company makes it Hostile to the attacker and
//!   the rest Wary.
//!
//! Every choice is a deterministic rule of the simulation, made once a
//! second; everything is reserved when the match starts and hashed.

use alloc::vec::Vec;
use gc_fixed::{Fx, FxVec2};

use crate::events::Event;
use crate::generals::near;
use crate::hamlets::{MAX_HAMLETS, Quote, Refused, nearest_fighting};
use crate::regiments::{RegimentHandle, hash_handle};
use crate::relations::{Deed, Ledger, START_LIKING, Stance};
use crate::{GRUBFOLK, MAX_PARTIES, PlayerId, StateHasher, TICKS_PER_SECOND, UnitId};

/// The most companies a match has.
pub const MAX_COMPANIES: usize = 3;
/// A company's regiments besides its captain.
pub const MAX_ROSTER: usize = 4;
/// A player's regiment this near one of a company's is with it, tiles.
pub const PRESENCE_TILES: i32 = 8;
/// A contract's term, seconds.
pub const TERM_SECS: u32 = 300;
/// Upkeep falls due this often, seconds: as a hamlet mercenary's.
pub use crate::hamlets::UPKEEP_SECS;
/// What a player who once cheated a company pays, percent.
pub const CHEAT_PERCENT: u32 = 125;
/// What a rival offers to turn a company, percent of its fee.
pub const OUTBID_PERCENT: u32 = 150;
/// A company turns when its trust in its employer and its honour add up to
/// less than this.
pub const LOYAL_SUM: i32 = 100;
/// No enemy of the rival this near a turning company, tiles, for it to
/// hand over.
pub const HANDOVER_TILES: i32 = 10;
/// How long a rival's taken offer stands, seconds.
pub const OFFER_SECS: u32 = 60;
/// A free company moves on this often, seconds.
pub const WANDER_SECS: u32 = 240;
/// A company camps this far from a hamlet's middle, tiles: past
/// [`crate::hamlets::CLEAR_TILES`], so a raid there is not its fight.
pub const CAMP_TILES: i32 = crate::hamlets::CLEAR_TILES + 6;

/// The kinds of company.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CompanyKind {
    /// A Grubfolk free company: spears and slings.
    Free,
    /// Titan-spawn tamers: a Marrow Golem and toads.
    Tamers,
    /// Disgraced ronin: swords and bows.
    Ronin,
}

impl CompanyKind {
    pub const ALL: [CompanyKind; 3] = [CompanyKind::Free, CompanyKind::Tamers, CompanyKind::Ronin];

    pub fn from_u8(v: u8) -> Option<CompanyKind> {
        CompanyKind::ALL.get(usize::from(v)).copied()
    }

    pub fn rule(self) -> CompanyRule {
        COMPANY_RULES[self as usize]
    }
}

/// What a kind of company costs and takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompanyRule {
    /// Paid at the hire (Grub, Marrow), besides the first minute's upkeep.
    pub fee: (u32, u32),
    /// Paid each minute (Grub, Marrow).
    pub upkeep: (u32, u32),
    /// The supply the whole company takes.
    pub supply: u8,
}

/// The companies' prices, as the hamlets' mercenaries' (half a reference
/// price, then a fifth of it a minute): the references are their rosters
/// at the factions' prices, and a level-2 champion for the captain.
pub const COMPANY_RULES: [CompanyRule; 3] = [
    CompanyRule {
        fee: (230, 0),
        upkeep: (92, 0),
        supply: 12,
    },
    CompanyRule {
        fee: (240, 75),
        upkeep: (96, 30),
        supply: 11,
    },
    CompanyRule {
        fee: (240, 0),
        upkeep: (96, 0),
        supply: 13,
    },
];

/// The band company `k` stands in, out of service: past the hamlets' and
/// the lost caravans' ([`crate::sites::CARAVAN_BAND`]).
pub fn band_of(k: usize) -> u8 {
    crate::sites::CARAVAN_BAND + 1 + k as u8
}

/// A company as the map and the match seed give it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompanySetup {
    pub kind: CompanyKind,
    /// Where it camps at first, and goes back to.
    pub home: FxVec2,
    pub captain: UnitId,
    pub roster: [Option<UnitId>; MAX_ROSTER],
    /// Its honour, 0 to 100: how hard it is to turn.
    pub honour: u8,
}

/// What a company is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duty {
    /// Its own, camping or walking to the next hamlet: for hire.
    Free,
    /// Hired by `owner` until `ends`, its next upkeep due at `due`
    /// (`overdue`: the last went unpaid).
    Serving {
        owner: PlayerId,
        due: u32,
        overdue: bool,
        ends: u32,
    },
    /// Done with `from` (the term over, dismissed, unpaid or outbid), going
    /// back to the Grubfolk once out of a fight; then, if outbid, to `to`
    /// before the offer lapses.
    Leaving {
        from: PlayerId,
        to: Option<(PlayerId, u32)>,
    },
    /// Out of service and walking to `to`, who outbid its employer: theirs
    /// once no enemy of theirs is near, if the offer hasn't lapsed.
    Turning { to: PlayerId, lapses: u32 },
    /// Every regiment of it has fallen.
    Gone,
}

/// A company in play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Company {
    pub setup: CompanySetup,
    /// Its captain first, then its roster; none once fallen.
    pub regiments: [Option<RegimentHandle>; 1 + MAX_ROSTER],
    pub duty: Duty,
    /// The hamlet it last walked to (none: it is at home).
    pub at: Option<u8>,
    /// The supply it takes besides what its roster units take of
    /// themselves (a faction's unit has its own; a creep has none).
    supply: u8,
    /// When it moves on, if free.
    next_wander: u32,
    /// Players who set on it this second (a bit each).
    provoked: u8,
}

impl Company {
    /// Its owner now.
    pub fn employer(&self) -> Option<PlayerId> {
        match self.duty {
            Duty::Serving { owner, .. } => Some(owner),
            Duty::Leaving { from, .. } => Some(from),
            _ => None,
        }
    }

    /// The tick it walks on to the next hamlet, if it is free then and
    /// not fighting.
    pub fn moves_on(&self) -> u32 {
        self.next_wander
    }
}

/// Every company of the match, and their kin ledger.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Companies {
    pub(crate) list: Vec<Company>,
    /// What each company thinks of each player (see [`crate::relations`]).
    pub(crate) kin: Ledger,
    /// What orders did this tick, told with the second's events.
    told: Vec<Event>,
    /// What they ask, in percent of their prices, when an Omen changed it
    /// (see [`crate::omens`]).
    percent: Option<u32>,
}

impl Companies {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The supply each player's companies take.
    pub(crate) fn supply(&self) -> [u32; MAX_PARTIES] {
        let mut taken = [0; MAX_PARTIES];
        for c in &self.list {
            if let Some(v) = c.employer().and_then(|p| taken.get_mut(usize::from(p))) {
                *v += u32::from(c.supply);
            }
        }
        taken
    }

    /// The company regiment `h` is in, if any.
    pub(crate) fn of(&self, h: RegimentHandle) -> Option<usize> {
        (self.list.iter()).position(|c| c.regiments.contains(&Some(h)))
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        if self.list.is_empty() {
            return;
        }
        h.u32(self.list.len() as u32);
        for c in &self.list {
            for &r in &c.regiments {
                hash_handle(h, r);
            }
            let (tag, a, b, c2, d) = match c.duty {
                Duty::Free => (0, 0, 0, 0, 0),
                Duty::Serving {
                    owner,
                    due,
                    overdue,
                    ends,
                } => (1, owner, due, u32::from(overdue), ends),
                Duty::Leaving { from, to } => {
                    let (p, t) = to.unwrap_or((u8::MAX, 0));
                    (2, from, t, u32::from(p), 0)
                }
                Duty::Turning { to, lapses } => (3, to, lapses, 0, 0),
                Duty::Gone => (4, 0, 0, 0, 0),
            };
            h.u8(tag);
            h.u8(a);
            h.u32(b);
            h.u32(c2);
            h.u32(d);
            h.u8(c.at.unwrap_or(u8::MAX));
            h.u32(c.next_wander);
            h.u8(c.provoked);
        }
        self.kin.hash_into(h);
        if let Some(percent) = self.percent {
            h.u32(percent);
        }
    }
}

/// What a hire or an outbid costs now, and the upkeep a minute after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompanyQuote {
    pub now: Quote,
    pub upkeep: Quote,
}

/// A company's units, its captain first.
fn units_of(s: &CompanySetup) -> impl Iterator<Item = UnitId> + '_ {
    core::iter::once(s.captain).chain(s.roster.iter().flatten().copied())
}

/// `percent` of `(grub, marrow)`.
fn scaled((grub, marrow): (u32, u32), percent: u32) -> Quote {
    Quote {
        grub: grub * percent / 100,
        marrow: marrow * percent / 100,
    }
}

impl crate::World {
    /// Set out the companies `setups` at their homes, their own (Grubfolk),
    /// in a match with the world's parties, asking `percent` of their prices.
    pub(crate) fn lay_out_companies(&mut self, setups: &[CompanySetup], percent: u32) {
        if setups.is_empty() || !self.stances.is_world(GRUBFOLK) {
            return;
        }
        let n = setups.len().min(MAX_COMPANIES);
        self.companies.list = Vec::with_capacity(n);
        self.companies.kin = Ledger::new(n, START_LIKING);
        self.companies.percent = (percent != 100).then_some(percent.min(1000));
        self.companies.told = Vec::with_capacity(4 * MAX_COMPANIES);
        for (k, s) in setups.iter().take(n).enumerate() {
            let mut regiments = [None; 1 + MAX_ROSTER];
            let units = core::iter::once(Some(s.captain)).chain(s.roster.iter().copied());
            for (slot, unit) in regiments.iter_mut().zip(units) {
                let Some(unit) = unit else { continue };
                let raised = crate::hamlets::raise(
                    &mut self.regiments,
                    &self.units,
                    &self.nav,
                    unit,
                    s.home,
                    band_of(k),
                );
                if let Some((h, _)) = raised {
                    self.vision.start(
                        &self.regiments,
                        &self.units,
                        &self.terrain,
                        h.index as usize,
                    );
                    *slot = Some(h);
                }
            }
            let own: u32 = (self.conquest.as_ref()).map_or(0, |c| {
                units_of(s).map(|u| u32::from(c.unit(u).supply)).sum()
            });
            let rule = u32::from(s.kind.rule().supply);
            self.companies.list.push(Company {
                setup: *s,
                regiments,
                supply: rule.saturating_sub(own) as u8,
                duty: Duty::Free,
                at: None,
                next_wander: WANDER_SECS * TICKS_PER_SECOND,
                provoked: 0,
            });
        }
    }

    /// The match's companies, by number.
    pub fn companies(&self) -> &[Company] {
        &self.companies.list
    }

    /// The company regiment `h` is in, if any.
    pub fn company_of(&self, h: RegimentHandle) -> Option<usize> {
        self.companies.of(h)
    }

    /// Company `k`'s regiments standing, by slot.
    fn company_slots(&self, k: usize) -> impl Iterator<Item = usize> + '_ {
        let regs = &self.regiments;
        (self.companies.list[k].regiments.iter())
            .filter_map(|&h| regs.resolve(h?))
            .filter(|&i| regs.alive[i] && regs.models[i] > 0)
    }

    /// Whether one of `player`'s unbroken regiments stands within
    /// [`PRESENCE_TILES`] of one of company `k`'s.
    fn with_company(&self, player: PlayerId, k: usize) -> bool {
        let regs = &self.regiments;
        let mut at = [None; 1 + MAX_ROSTER];
        for (a, i) in at.iter_mut().zip(self.company_slots(k)) {
            *a = Some(regs.position[i]);
        }
        (0..regs.alive.len()).any(|r| {
            regs.alive[r]
                && regs.owner[r] == player
                && regs.models[r] > 0
                && !regs.morale_state[r].broken()
                && at
                    .iter()
                    .flatten()
                    .any(|&p| near(regs.position[r], p, PRESENCE_TILES))
        })
    }

    /// What company `k` asks of `player`: its fee and upkeep, dearer for a
    /// player who once cheated a company, scaled by `percent`.
    pub(crate) fn company_price(&self, k: usize, player: PlayerId, percent: u32) -> CompanyQuote {
        let rule = self.companies.list[k].setup.kind.rule();
        let kin = &self.companies.kin;
        let cheat = kin.remembers(k, player, Deed::BrokeContract)
            || kin.remembers(k, player, Deed::KinBroke);
        let mark = if cheat { CHEAT_PERCENT } else { 100 };
        let mark = mark * self.companies.percent.unwrap_or(100) / 100;
        let fee = scaled(rule.fee, percent * mark / 100);
        let upkeep = scaled(rule.upkeep, mark);
        CompanyQuote {
            now: Quote {
                grub: fee.grub + upkeep.grub,
                marrow: fee.marrow + upkeep.marrow,
            },
            upkeep,
        }
    }

    /// What company `k` would ask of `player` to hire it now, and a minute
    /// after: the price the card shows, wherever they stand (none for no
    /// such company).
    pub fn company_quote(&self, player: PlayerId, k: usize) -> Option<CompanyQuote> {
        (k < self.companies.list.len()).then(|| self.company_price(k, player, 100))
    }

    /// Whether `player` has the supply for company `k` and can pay `q`.
    fn can_take(&self, player: PlayerId, k: usize, q: Quote) -> Result<(), Refused> {
        let c = self.conquest.as_ref().ok_or(Refused::NoHamlet)?;
        // All of it: its units' own supply is counted once they are the
        // player's.
        let supply = u32::from(self.companies.list[k].setup.kind.rule().supply);
        if c.supply_used(&self.regiments, player) + supply > c.structures.supply_cap(player) {
            return Err(Refused::NoSupply);
        }
        if !c.economy.can_afford(player, q.grub, q.marrow) {
            return Err(Refused::TooPoor);
        }
        Ok(())
    }

    /// What hiring company `k` would cost `player`, or why not.
    pub fn hire_company_check(&self, player: PlayerId, k: usize) -> Result<CompanyQuote, Refused> {
        let c = self.companies.list.get(k).ok_or(Refused::NoHamlet)?;
        match c.duty {
            Duty::Free => {}
            Duty::Gone => return Err(Refused::NoneLeft),
            _ => return Err(Refused::Taken),
        }
        match self.companies.kin.stance(k, player) {
            Stance::Hostile => return Err(Refused::Hostile),
            Stance::Wary => return Err(Refused::Wary),
            _ => {}
        }
        if self.company_fighting(k) {
            return Err(Refused::Busy);
        }
        if !self.with_company(player, k) {
            return Err(Refused::Absent);
        }
        let q = self.company_price(k, player, 100);
        self.can_take(player, k, q.now)?;
        Ok(q)
    }

    /// [`crate::Command::HireCompany`].
    pub(crate) fn hire_company(&mut self, player: PlayerId, k: u8) -> bool {
        let k = usize::from(k);
        let Ok(q) = self.hire_company_check(player, k) else {
            return false;
        };
        self.serve(k, player, q.now);
        true
    }

    /// Company `k` serves `player` from now, who pays `now`.
    fn serve(&mut self, k: usize, player: PlayerId, now: Quote) {
        if let Some(c) = &mut self.conquest {
            c.economy.spend(player, now.grub, now.marrow);
        }
        self.company_hands(k, player);
        let t = self.tick;
        self.companies.list[k].duty = Duty::Serving {
            owner: player,
            due: t + UPKEEP_SECS * TICKS_PER_SECOND,
            overdue: false,
            ends: t + TERM_SECS * TICKS_PER_SECOND,
        };
        self.companies.kin.remember(k, player, Deed::PaidUpkeep, 1);
        self.count_hired();
        (self.companies.told).push(Event::CompanyHired {
            company: k as u8,
            owner: player,
        });
    }

    /// Whether `player` may dismiss company `k`: it serves them.
    pub fn dismiss_company_check(&self, player: PlayerId, k: usize) -> bool {
        (self.companies.list.get(k))
            .is_some_and(|c| matches!(c.duty, Duty::Serving { owner, .. } if owner == player))
    }

    /// [`crate::Command::DismissCompany`]: it leaves once out of a fight.
    pub(crate) fn dismiss_company(&mut self, player: PlayerId, k: u8) -> bool {
        let k = usize::from(k);
        if !self.dismiss_company_check(player, k) {
            return false;
        }
        self.settle_debt(k);
        self.leave(k, player, None);
        true
    }

    /// What outbidding company `k`'s employer would cost `player` (paid
    /// when it hands over), or why not.
    pub fn outbid_check(&self, player: PlayerId, k: usize) -> Result<CompanyQuote, Refused> {
        let c = self.companies.list.get(k).ok_or(Refused::NoHamlet)?;
        let Duty::Serving { owner, .. } = c.duty else {
            return Err(Refused::Taken);
        };
        if owner == player {
            return Err(Refused::Taken);
        }
        if self.companies.kin.stance(k, player) < Stance::Neutral {
            return Err(Refused::Wary);
        }
        if !self.with_company(player, k) {
            return Err(Refused::Absent);
        }
        let q = self.company_price(k, player, OUTBID_PERCENT);
        self.can_take(player, k, q.now)?;
        let trust = self.companies.kin.trust(k, owner);
        if trust + i32::from(c.setup.honour) >= LOYAL_SUM {
            return Err(Refused::Loyal);
        }
        Ok(q)
    }

    /// [`crate::Command::Outbid`]: the company takes the offer, leaves its
    /// employer once out of a fight and walks to `player`.
    pub(crate) fn outbid(&mut self, player: PlayerId, k: u8) -> bool {
        let k = usize::from(k);
        if self.outbid_check(player, k).is_err() {
            return false;
        }
        // The check proved it serves someone.
        let Duty::Serving { owner: from, .. } = self.companies.list[k].duty else {
            return false;
        };
        let lapses = self.tick + OFFER_SECS * TICKS_PER_SECOND;
        self.leave(k, from, Some((player, lapses)));
        (self.companies.told).push(Event::CompanyTurned {
            company: k as u8,
            from,
            to: player,
        });
        true
    }

    /// Company `k`'s regiments are `to`'s now (the Grubfolk's, in the
    /// company's band, when `to` is [`GRUBFOLK`]): each stops what it was
    /// doing, leaves its fight, brigade and general, and starts to see.
    fn company_hands(&mut self, k: usize, to: PlayerId) {
        let band = if to == GRUBFOLK { band_of(k) } else { 0 };
        for h in self.companies.list[k].regiments.into_iter().flatten() {
            let Some(i) = self.regiments.resolve(h) else {
                continue;
            };
            self.leave_off(h);
            self.brigades.drop_member(&mut self.regiments, i);
            let regs = &mut self.regiments;
            regs.vanish_from_fight(i);
            regs.halt(i);
            regs.fresh(h, None);
            regs.owner[i] = to;
            regs.band[i] = band;
            regs.general[i] = None;
            self.vision
                .start(&self.regiments, &self.units, &self.terrain, i);
        }
    }

    /// Company `k` marches to `to`.
    fn company_march(&mut self, k: usize, to: FxVec2) {
        for h in self.companies.list[k].regiments.into_iter().flatten() {
            if self.regiments.resolve(h).is_none() {
                continue;
            }
            self.march(
                h,
                crate::orders::Step::Move {
                    target: to,
                    facing: None,
                    files: 0,
                    pace: Fx::ZERO,
                    hunt: false,
                    brigade: 0,
                },
            );
        }
    }

    /// Whether any of company `k`'s regiments is fighting.
    fn company_fighting(&self, k: usize) -> bool {
        self.company_slots(k)
            .any(|i| self.regiments.foe(i).is_some())
    }

    /// `player` set on regiment `target`: if it is a free company's, the
    /// company is wronged (its kin hear of it).
    pub(crate) fn provoke_company(&mut self, player: PlayerId, target: RegimentHandle) {
        let Some(k) = self.companies.of(target) else {
            return;
        };
        let c = &mut self.companies.list[k];
        if c.employer().is_some() || c.provoked >> player & 1 == 1 {
            return;
        }
        c.provoked |= 1 << player;
        (self.companies.kin).remember_with_kin(k, player, Deed::Attacked, Deed::KinAttacked);
    }

    /// A second goes by for the companies (see the module docs).
    pub(crate) fn tend_companies(&mut self) {
        if self.companies.is_empty() {
            return;
        }
        for e in self.companies.told.drain(..) {
            self.events.hamlet(e);
        }
        if !self.tick.is_multiple_of(TICKS_PER_SECOND) {
            return;
        }
        self.settle_companies();
        for k in 0..self.companies.list.len() {
            self.tend_company(k);
        }
    }

    /// The kin ledger's second: memories fade, stances (and the bands' foes)
    /// are worked out afresh.
    fn settle_companies(&mut self) {
        let players = self.stances.players_mask();
        for c in &mut self.companies.list {
            c.provoked = 0;
        }
        let mut kin = core::mem::take(&mut self.companies.kin);
        kin.fade();
        let fighting: [u8; MAX_COMPANIES] = core::array::from_fn(|k| {
            if k >= self.companies.list.len() {
                return 0;
            }
            let regs = &self.regiments;
            (self.company_slots(k))
                .filter_map(|i| regs.foe(i))
                .fold(0u8, |m, e| {
                    m | 1u8.checked_shl(u32::from(regs.owner[e])).unwrap_or(0)
                })
        });
        let stances = &mut self.stances;
        kin.settle(
            players,
            |k, p| fighting[k] >> p & 1 == 1,
            |k, p, stance| stances.set_band_foe(band_of(k), p, stance == Stance::Hostile),
        );
        self.companies.kin = kin;
    }

    /// Company `k`'s second.
    fn tend_company(&mut self, k: usize) {
        let now = self.tick;
        if self.company_slots(k).next().is_none() {
            if self.companies.list[k].duty != Duty::Gone {
                self.companies.list[k].duty = Duty::Gone;
                self.count_hired();
            }
            return;
        }
        let c = self.companies.list[k];
        match c.duty {
            Duty::Gone => {}
            Duty::Serving { owner, .. } if self.is_out(owner) => {
                // A player put out loses it at once.
                self.company_hands(k, GRUBFOLK);
                self.free_company(k);
                self.count_hired();
            }
            Duty::Serving { owner, ends, .. } if now >= ends => {
                self.settle_debt(k);
                self.leave(k, owner, None);
            }
            Duty::Serving {
                owner,
                due,
                overdue,
                ends,
            } if now >= due => {
                let rule = self.company_price(k, owner, 100).upkeep;
                let owed = if overdue { 2 } else { 1 };
                let paid = (self.conquest.as_mut())
                    .is_some_and(|e| e.economy.spend(owner, owed * rule.grub, owed * rule.marrow));
                if paid || !overdue {
                    // Paid (late or not), or warned once.
                    self.companies.list[k].duty = Duty::Serving {
                        owner,
                        due: now + UPKEEP_SECS * TICKS_PER_SECOND,
                        overdue: !paid,
                        ends,
                    };
                    if !paid {
                        let unpaid = Event::CompanyUnpaid {
                            company: k as u8,
                            owner,
                        };
                        self.events.hamlet(unpaid);
                    } else if overdue {
                        self.companies.kin.remember(k, owner, Deed::PaidLate, 1);
                    } else {
                        self.companies.kin.remember(k, owner, Deed::PaidUpkeep, 1);
                    }
                } else {
                    // Cheated: it walks, and every company hears.
                    (self.companies.kin).remember_with_kin(
                        k,
                        owner,
                        Deed::BrokeContract,
                        Deed::KinBroke,
                    );
                    self.leave(k, owner, None);
                }
            }
            Duty::Serving { .. } => {}
            Duty::Leaving { from, to } => {
                if self.company_fighting(k) && !self.is_out(from) {
                    return;
                }
                self.company_hands(k, GRUBFOLK);
                self.events.hamlet(Event::CompanyLeft {
                    company: k as u8,
                    from,
                });
                match to {
                    Some((to, lapses)) => {
                        self.companies.list[k].duty = Duty::Turning { to, lapses };
                    }
                    None => self.free_company(k),
                }
                self.count_hired();
            }
            Duty::Turning { to, lapses } => self.tend_turning(k, to, lapses),
            Duty::Free if now >= c.next_wander && !self.company_fighting(k) => {
                self.companies.list[k].next_wander = now + WANDER_SECS * TICKS_PER_SECOND;
                let next = self.next_hamlet(c.at);
                self.companies.list[k].at = next;
                let to = self.company_camp(k);
                self.company_march(k, to);
            }
            Duty::Free => {}
        }
    }

    /// A contract ending (its term run out, or dismissed) while overdue:
    /// the owed minute is paid now, late, or it is a cheat.
    fn settle_debt(&mut self, k: usize) {
        let Duty::Serving {
            owner,
            overdue: true,
            ..
        } = self.companies.list[k].duty
        else {
            return;
        };
        let rule = self.company_price(k, owner, 100).upkeep;
        let paid = (self.conquest.as_mut())
            .is_some_and(|e| e.economy.spend(owner, rule.grub, rule.marrow));
        if paid {
            self.companies.kin.remember(k, owner, Deed::PaidLate, 1);
        } else {
            let kin = &mut self.companies.kin;
            kin.remember_with_kin(k, owner, Deed::BrokeContract, Deed::KinBroke);
        }
    }

    /// Company `k` is done with `from` (and, if outbid, bound for `to`):
    /// its queued orders are dropped and it takes no more, so it goes once
    /// out of its fight.
    fn leave(&mut self, k: usize, from: PlayerId, to: Option<(PlayerId, u32)>) {
        self.companies.list[k].duty = Duty::Leaving { from, to };
        for h in self.companies.list[k].regiments.into_iter().flatten() {
            self.regiments.fresh(h, None);
        }
    }

    /// Whether regiment `h` is in a company leaving its employer: it takes
    /// no orders, so its fight ends and it can go.
    pub(crate) fn leaving_company(&self, h: RegimentHandle) -> bool {
        (self.companies.of(h))
            .is_some_and(|k| matches!(self.companies.list[k].duty, Duty::Leaving { .. }))
    }

    /// Company `k` is its own again: free, and walking back to its camp.
    fn free_company(&mut self, k: usize) {
        let c = &mut self.companies.list[k];
        c.duty = Duty::Free;
        c.next_wander = self.tick + WANDER_SECS * TICKS_PER_SECOND;
        let camp = self.company_camp(k);
        self.company_march(k, camp);
    }

    /// Where company `k` stands: its first standing regiment, else its
    /// home.
    pub fn company_at(&self, k: usize) -> Option<FxVec2> {
        let c = self.companies.list.get(k)?;
        let at = self
            .company_slots(k)
            .next()
            .map(|i| self.regiments.position[i]);
        Some(at.unwrap_or(c.setup.home))
    }

    /// Company `k`'s stance to `player` (Neutral for no such company).
    pub fn company_stance(&self, k: usize, player: PlayerId) -> Stance {
        self.companies.kin.stance(k, player)
    }

    /// Where company `k` camps now: by its hamlet, [`CAMP_TILES`] off the
    /// green towards its home (so out of the hamlet's fights and trade),
    /// else at its home. (It may still be on its way there.)
    ///
    /// # Panics
    ///
    /// If there is no company `k`.
    pub fn company_camp(&self, k: usize) -> FxVec2 {
        let c = &self.companies.list[k];
        let Some(green) = (c.at).and_then(|h| self.hamlets.list.get(usize::from(h))) else {
            return c.setup.home;
        };
        let green = green.setup.at;
        let way = c.setup.home - green;
        let way = if way.length() > Fx::ONE {
            way.normalized()
        } else {
            FxVec2::from_ints(1, 0)
        };
        green + way * Fx::from_int(CAMP_TILES)
    }

    /// The next standing hamlet after `at` (in hamlet order), none on a
    /// map with none.
    fn next_hamlet(&self, at: Option<u8>) -> Option<u8> {
        let n = self.hamlets.list.len().min(MAX_HAMLETS);
        let from = at.map_or(0, |a| usize::from(a) + 1);
        (0..n)
            .map(|d| (from + d) % n)
            .find(|&h| self.hamlets.list[h].standing())
            .map(|h| h as u8)
    }

    /// A turning company's second: it walks to `to`'s nearest regiment and
    /// is theirs once no enemy of theirs is near and they can pay.
    fn tend_turning(&mut self, k: usize, to: PlayerId, lapses: u32) {
        let now = self.tick;
        let regs = &self.regiments;
        let Some(captain) = self.company_slots(k).next() else {
            return;
        };
        let at = regs.position[captain];
        let rival = (0..regs.alive.len())
            .filter(|&r| {
                regs.alive[r]
                    && regs.owner[r] == to
                    && regs.models[r] > 0
                    && !regs.morale_state[r].broken()
            })
            .min_by_key(|&r| ((regs.position[r] - at).length_sq_raw(), r));
        let lapsed = now >= lapses || self.is_out(to) || rival.is_none();
        if lapsed {
            self.free_company(k);
            return;
        }
        let Some(r) = rival else { return };
        let meet = regs.position[r];
        let stances = &self.stances;
        // A player's army, not creeps or Grubfolk, holds it off.
        let foe_near = self.company_slots(k).any(|i| {
            nearest_fighting(regs, regs.position[i], HANDOVER_TILES, |e| {
                stances.hostile(to, regs.owner[e]) && !stances.is_world(regs.owner[e])
            })
            .is_some()
        });
        let close = near(meet, at, HANDOVER_TILES);
        let q = self.company_price(k, to, OUTBID_PERCENT);
        let fighting = self.company_fighting(k);
        if close && !foe_near && !fighting && self.can_take(to, k, q.now).is_ok() {
            self.serve(k, to, q.now);
            return;
        }
        if !close && now.is_multiple_of(5 * TICKS_PER_SECOND) {
            self.company_march(k, meet);
        }
    }
}
