//! The Steward and the mercenary companies (docs/47, stage 3, "Computer
//! players").
//!
//! - **Wanting one.** Short of an army after [`ARMING_FROM`], [`RICH`] in
//!   Grub, or its army behind an enemy's it knows of, with none serving
//!   it, it sets its goal on the free company camping (or on its way to
//!   camp) nearest home within [`REACH`] that isn't wary of it, stays there
//!   [`STAYS`] yet, has no enemy army by it and that it can pay for: the
//!   Marrow banked, the Grub banked or earned within [`EARNED_IN`]. It
//!   keeps a goal for [`GOAL`] at most, and one that came to nothing it
//!   leaves be for [`AGAIN`], so its base goes on growing.
//! - **Hiring.** It walks a worker to the company's camp at once and hires
//!   it when both are there and the sim's check says yes (coin and
//!   supply) and it has banked the first minute's upkeep after it too.
//!   Till then it saves for it (before the army trains, as for a hero) and
//!   keeps supply for it, and what it builds besides housing and a first
//!   production building waits until it can pay for both. The Envoy hires
//!   no hamlet mercenaries meanwhile: a company is worth more than a
//!   hamlet's one or two.
//! - **Paying.** It never cheats: it saves for each upkeep from
//!   [`UPKEEP_SOON`] before it falls due, ahead of anything else it saves
//!   for or spends on, and if it is short all the same as it falls due, it
//!   dismisses the company (no cheat) rather than leave it unpaid, and
//!   wants none for [`REST`].
//! - **Outbidding.** Its regiments by an enemy's company that would take
//!   its offer (not loyal), with the price and [`SPARE`] banked, it
//!   outbids: the company comes over once out of the fight.
//!
//! The answers come from the same checks the company card shows a player.

use gc_sim::companies::{CompanyQuote, Duty};
use gc_sim::economy::{Bank, SUPPLY_LIMIT};
use gc_sim::hamlets::Refused;
use gc_sim::relations::Stance;
use gc_sim::{Command, RegimentHandle, TICKS_PER_SECOND};

use super::envoy::behind;
use super::{Clicks, Look, Steward, THINK_TICKS};
use crate::conquest::{Sense, covers, spymaster};
use crate::perception::v2;

/// How often it thinks about the companies.
const THINK: u32 = 5 * TICKS_PER_SECOND;
/// The farthest company from home it walks a worker to, tiles.
const REACH: f32 = 150.0;
/// An enemy army this near a company keeps the worker away, tiles.
const UNSAFE: f32 = 20.0;
/// How much longer a company must stay for a worker to be sent to it.
const STAYS: u32 = 75 * TICKS_PER_SECOND;
/// Grub it keeps back beyond an upkeep or an outbid.
const SPARE: u32 = 150;
/// Short of an army from this tick, it wants a company: a company is an
/// army at once.
const ARMING_FROM: u32 = 5 * 60 * TICKS_PER_SECOND;
/// With this much Grub banked it wants one even when not behind: idle
/// coin buys swords.
const RICH: u32 = 900;
/// The Grub for a company it hasn't banked it must look to earn in this
/// long, ticks.
const EARNED_IN: u32 = 90 * TICKS_PER_SECOND;
/// How long it keeps after a company, ticks: to save for it, walk a worker
/// there and wait for a company still on its way to its camp.
const GOAL: u32 = 150 * TICKS_PER_SECOND;
/// How long it wants no company after a goal that came to nothing, ticks.
const AGAIN: u32 = 2 * 60 * TICKS_PER_SECOND;
/// It saves for the upkeep this long before it falls due, ticks.
const UPKEEP_SOON: u32 = 20 * TICKS_PER_SECOND;
/// A worker sent stops this short of the company, tiles.
const STOP_SHORT: f32 = 4.0;
/// How long it wants no company after letting one go unpaid, ticks.
const REST: u32 = 4 * 60 * TICKS_PER_SECOND;

/// The company it is after.
#[derive(Clone, Copy, Debug)]
pub(super) struct Goal {
    company: usize,
    until: u32,
    /// The worker it sent there.
    pub(super) worker: Option<RegimentHandle>,
}

impl Steward {
    pub(super) fn companies(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        if s.now < self.next_company || s.world.companies().is_empty() {
            return;
        }
        self.next_company = s.now + THINK;
        let Some(bank) = s.world.bank(s.party) else {
            return;
        };
        let companies = s.world.companies();
        // Paying: dismiss rather than cheat, as the upkeep falls due (while
        // the order can still land before it does).
        if let Some(k) = (0..companies.len()).find(|&k| companies[k].employer() == Some(s.party)) {
            let next_look = THINK + s.reaction + THINK_TICKS;
            if upkeep(s, next_look).is_some_and(|owed| !covers(bank, owed))
                && clicks.give(s.now, Command::DismissCompany { company: k as u8 })
            {
                self.company_rest = s.now + REST;
            }
            self.goal = None;
            return;
        }
        // Outbidding an enemy's company its regiments stand by.
        let outbid = (0..companies.len()).find(|&k| {
            s.world
                .outbid_check(s.party, k)
                .is_ok_and(|q| covers(bank, (q.now.grub + SPARE, q.now.marrow)))
        });
        if let Some(k) = outbid {
            clicks.give(s.now, Command::Outbid { company: k as u8 });
            return;
        }
        // Hiring: the goal, a worker sent, the hire once it is there.
        self.set_goal(s, look);
        let Some(Goal {
            company: k, worker, ..
        }) = self.goal
        else {
            return;
        };
        match s.world.hire_company_check(s.party, k) {
            // The first minute's upkeep after the hire banked too.
            Ok(q) if covers(bank, hire_and_upkeep(q)) => {
                if clicks.give(s.now, Command::HireCompany { company: k as u8 }) {
                    self.goal = None;
                }
            }
            Err(Refused::Absent) => {
                let at = v2(s.world.company_camp(k));
                let sent = worker.and_then(|h| s.view.get(h));
                if sent.is_some_and(|w| w.moving || w.pos.distance(at) <= 2.0 * STOP_SHORT) {
                    return;
                }
                let worker = (sent.map(|w| w.handle))
                    .or_else(|| self.builder(s, look, at))
                    .filter(|&h| self.walk_worker(s, clicks, h, at, STOP_SHORT));
                if let Some(goal) = &mut self.goal {
                    goal.worker = worker;
                }
            }
            // Saving for it, short of supply, or it is fighting: wait.
            Ok(_) | Err(Refused::TooPoor | Refused::NoSupply | Refused::Busy) => {}
            Err(_) => self.goal = None,
        }
    }

    /// Sets its goal on the company it wants (see the module docs), or
    /// keeps the last one while that is free and camps where it did, for
    /// [`GOAL`] at most.
    fn set_goal(&mut self, s: &Sense, look: &Look) {
        let companies = s.world.companies();
        if let Some(goal) = self.goal {
            let stays = (companies.get(goal.company))
                .is_some_and(|c| c.duty == Duty::Free && s.now < c.moves_on());
            if stays && s.now < goal.until {
                return;
            }
            self.goal = None;
            self.company_rest = s.now + AGAIN;
        }
        if s.now < self.company_rest {
            return;
        }
        let (Some(home), Some(bank)) = (self.home, s.world.bank(s.party)) else {
            return;
        };
        let rich = bank.grub >= RICH;
        if !(rich || (self.arming && s.now >= ARMING_FROM) || behind(s, look)) {
            return;
        }
        let coin = (bank.grub + self.earns(EARNED_IN), bank.marrow);
        let free = |k: usize| {
            let c = &companies[k];
            c.duty == Duty::Free
                && c.moves_on() >= s.now + STAYS
                && s.world.company_stance(k, s.party) >= Stance::Neutral
                && bank.supply_used + supply(s, k) <= SUPPLY_LIMIT
                && (s.world.company_quote(s.party, k)).is_some_and(|q| {
                    let (grub, marrow) = hire_and_upkeep(q);
                    grub <= coin.0 && marrow <= coin.1
                })
        };
        self.goal = (0..companies.len())
            .filter(|&k| free(k))
            .map(|k| (k, v2(s.world.company_camp(k))))
            .filter(|&(_, at)| {
                at.distance(home) <= REACH
                    && spymaster::fighters_near(s, &[at], UNSAFE).next().is_none()
            })
            .min_by(|a, b| a.1.distance(home).total_cmp(&b.1.distance(home)))
            .map(|(company, _)| Goal {
                company,
                until: s.now + GOAL,
                worker: None,
            });
    }

    /// Saves for the company it is after, or for its next upkeep within
    /// [`UPKEEP_SOON`], so training doesn't spend it all first; as for a
    /// hero, called before the army trains. An upkeep owed is kept back on
    /// top of whatever else it saves for.
    pub(super) fn save_for_company(&mut self, s: &Sense) {
        let hire = self.hire_price(s);
        let saving = &mut self.ledger.saving;
        if let Some(owed) = upkeep_soon(s) {
            saving.0 = saving.0.saturating_add(owed.0);
            saving.1 = saving.1.saturating_add(owed.1);
        } else if let Some(price) = hire
            && *saving == (0, 0)
        {
            *saving = price;
        }
    }

    /// Whether what costs `cost` waits, since `bank` can't pay for it and
    /// what comes first too: the rafts on their way in, and the upkeep of
    /// the company that serves it, once soon due, or, if it
    /// `waits_for_hire`, the hire of the one it is after.
    pub(super) fn must_wait(
        &self,
        s: &Sense,
        bank: Bank,
        cost: (u16, u16),
        waits_for_hire: bool,
    ) -> bool {
        let hire = || waits_for_hire.then(|| self.hire_price(s)).flatten();
        let (grub, marrow) = upkeep_soon(s).or_else(hire).unwrap_or_default();
        let first = (grub + self.rafts_due(), marrow);
        let all = (first.0 + u32::from(cost.0), first.1 + u32::from(cost.1));
        first != (0, 0) && !covers(bank, all)
    }

    /// What it banks before it hires the company it is after.
    pub(super) fn hire_price(&self, s: &Sense) -> Option<(u32, u32)> {
        let k = self.goal?.company;
        s.world.company_quote(s.party, k).map(hire_and_upkeep)
    }

    /// The supply it keeps for the company it is after.
    pub(super) fn company_supply(&self, s: &Sense) -> u32 {
        self.goal.map_or(0, |g| supply(s, g.company))
    }

    /// Whether a company serves it or it is after one (the Envoy then
    /// hires no hamlet mercenaries).
    pub(super) fn has_company(&self, s: &Sense) -> bool {
        self.goal.is_some() || (s.world.companies().iter()).any(|c| c.employer() == Some(s.party))
    }
}

/// The supply company `k` takes.
fn supply(s: &Sense, k: usize) -> u32 {
    u32::from(s.world.companies()[k].setup.kind.rule().supply)
}

/// What it owes the company that serves it, if any, once that falls due
/// `within` so many ticks: two minutes' upkeep with one overdue.
fn upkeep(s: &Sense, within: u32) -> Option<(u32, u32)> {
    let companies = s.world.companies();
    (0..companies.len()).find_map(|k| match companies[k].duty {
        Duty::Serving {
            owner,
            due,
            overdue,
            ..
        } if owner == s.party && due <= s.now + within => {
            let q = s.world.company_quote(s.party, k)?.upkeep;
            let minutes = 1 + u32::from(overdue);
            Some((minutes * q.grub, minutes * q.marrow))
        }
        _ => None,
    })
}

/// What it keeps back for the company that serves it, once its upkeep is
/// soon due: that and [`SPARE`], since an order given a moment ago is not
/// paid for yet.
fn upkeep_soon(s: &Sense) -> Option<(u32, u32)> {
    upkeep(s, UPKEEP_SOON).map(|(grub, marrow)| (grub + SPARE, marrow))
}

/// What it banks before hiring a company quoted `q`: the hire and the
/// first minute's upkeep after it.
fn hire_and_upkeep(q: CompanyQuote) -> (u32, u32) {
    (q.now.grub + q.upkeep.grub, q.now.marrow + q.upkeep.marrow)
}
