//! The Steward and the mercenary companies (docs/47, stage 3, "Computer
//! players").
//!
//! - **Wanting one.** Short of an army after [`ARMING_FROM`], [`RICH`] in
//!   Grub, or its army behind an enemy's it knows of, with none serving
//!   it, it sets its goal on the free company camping (or on its way to
//!   camp) nearest home within [`REACH`], that isn't wary of it, stays
//!   there long enough to be reached, has no enemy army by it and that it
//!   earns enough to pay for within [`GOAL`]. It saves for it (before the army trains, as for a hero) for up to
//!   [`GOAL`].
//! - **Hiring.** It walks a worker to the company's camp at once and hires
//!   it when both are there and the sim's check says yes (coin and
//!   supply) and it has banked the first minute's upkeep after it too.
//!   Other buildings than housing wait until it can pay for both. Meanwhile the Envoy hires no hamlet mercenaries: a company is
//!   worth more than a hamlet's one or two.
//! - **Paying.** It never cheats: it saves for each upkeep from
//!   [`UPKEEP_SOON`] before it falls due, ahead of anything else it saves
//!   for, and if, as it falls due, less is banked than it owes, it
//!   dismisses the company (no cheat) rather than leave it unpaid, and
//!   wants none for [`REST`].
//! - **Outbidding.** Its regiments by an enemy's company that would take
//!   its offer (not loyal), with the price and [`SPARE`] banked, it
//!   outbids: the company comes over once out of the fight.
//!
//! The answers come from the same checks the company card shows a player.

use gc_sim::companies::{CompanyQuote, Duty};
use gc_sim::economy::Bank;
use gc_sim::hamlets::Refused;
use gc_sim::relations::Stance;
use gc_sim::{Command, RegimentHandle, TICKS_PER_SECOND};

use super::envoy::behind;
use crate::conquest::kit::KitBuilding;
use super::{Clicks, Look, Steward};
use crate::conquest::{Sense, covers, spymaster};
use crate::perception::v2;

/// How often it thinks about the companies.
const THINK: u32 = 5 * TICKS_PER_SECOND;
/// The farthest company from home it walks a worker to, tiles.
const REACH: f32 = 150.0;
/// An enemy army this near a company keeps the worker away, tiles.
const UNSAFE: f32 = 20.0;
/// A worker sent is given this long to get there.
const TRIP: u32 = 75 * TICKS_PER_SECOND;
/// Grub it keeps back beyond an upkeep or an outbid.
const SPARE: u32 = 150;
/// Short of an army from this tick, it wants a company: a company is an
/// army at once.
const ARMING_FROM: u32 = 5 * 60 * TICKS_PER_SECOND;
/// With this much Grub banked it wants one even when not behind: idle
/// coin buys swords.
const RICH: u32 = 900;
/// How long it keeps saving for a company it wanted, ticks.
const GOAL: u32 = 90 * TICKS_PER_SECOND;
/// It saves for the upkeep this long before it falls due, ticks.
const UPKEEP_SOON: u32 = 20 * TICKS_PER_SECOND;
/// A worker sent stops this short of the company, tiles.
const STOP_SHORT: f32 = 4.0;
/// How long it wants no company after letting one go unpaid, ticks.
const REST: u32 = 4 * 60 * TICKS_PER_SECOND;

/// A worker on its way to hire a company.
#[derive(Clone, Copy, Debug)]
pub(super) struct Trip {
    pub(super) worker: RegimentHandle,
    company: usize,
    ends: u32,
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
        // Paying: dismiss rather than cheat, as the upkeep falls due.
        if let Some(k) = (0..companies.len()).find(|&k| companies[k].employer() == Some(s.party)) {
            if let (Duty::Serving { due, overdue, .. }, Some(q)) =
                (companies[k].duty, s.world.company_quote(s.party, k))
            {
                let owed = if overdue { 2 } else { 1 };
                let short = !covers(bank, (owed * q.upkeep.grub, owed * q.upkeep.marrow));
                if short
                    && (overdue || due <= s.now + THINK)
                    && clicks.give(s.now, Command::DismissCompany { company: k as u8 })
                {
                    self.company_rest = s.now + REST;
                }
            }
            self.company_trip = None;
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
        if std::env::var("CO").is_ok() && s.now % 200 < 20 {
            eprintln!("CO t{} p{} goal {:?} arming {} behind {} grub {} trip {:?} check {:?} rest {}", s.now / 20, s.party, self.goal, self.arming, behind(s, look), bank.grub, self.company_trip.map(|t| t.company), self.goal.map(|g| s.world.hire_company_check(s.party, g.0)), self.company_rest / 20);
        }
        let Some((k, _)) = self.goal else {
            return;
        };
        match s.world.hire_company_check(s.party, k) {
            // The first minute's upkeep after the hire, and some over.
            Ok(q) if !covers(bank, hire_and_upkeep(q)) => {}
            Ok(_) => {
                clicks.give(s.now, Command::HireCompany { company: k as u8 });
                self.company_trip = None;
                self.goal = None;
            }
            Err(Refused::Absent) => {
                let on_the_way = self.company_trip.is_some_and(|t| {
                    t.company == k && s.view.get(t.worker).is_some() && s.now < t.ends
                });
                if on_the_way {
                    return;
                }
                self.company_trip = None;
                let at = v2(s.world.company_camp(k));
                if let Some(worker) = self.send_worker(s, clicks, look, at, STOP_SHORT) {
                    self.company_trip = Some(Trip {
                        worker,
                        company: k,
                        ends: s.now + TRIP,
                    });
                }
            }
            // Saving for it, or short of supply: wait.
            Err(Refused::TooPoor | Refused::NoSupply) => {}
            Err(_) => {
                self.company_trip = None;
                self.goal = None;
            }
        }
    }

    /// Sets its goal on the company it wants (see the module docs), or
    /// keeps the last one for [`GOAL`], or till the worker it sent is
    /// there, while it is free and camps where it did.
    fn set_goal(&mut self, s: &Sense, look: &Look) {
        if let Some((k, until)) = self.goal {
            // (A worker near the end of its walk isn't called back.)
            let trip = self.company_trip.as_ref().map_or(0, |t| t.ends);
            let stays = (s.world.companies().get(k))
                .is_some_and(|c| c.duty == Duty::Free && s.now < c.moves_on());
            if stays && s.now < until.max(trip) {
                return;
            }
            self.goal = None;
            self.company_trip = None;
        }
        let Some(home) = self.home else {
            return;
        };
        if s.now < self.company_rest {
            return;
        }
        let Some(bank) = s.world.bank(s.party) else {
            return;
        };
        let rich = bank.grub >= RICH;
        if !(rich || (self.arming && s.now >= ARMING_FROM) || behind(s, look)) {
            return;
        }
        let companies = s.world.companies();
        let coin = bank.grub + self.earns(GOAL);
        let free = |k: usize| {
            companies[k].duty == Duty::Free
                && companies[k].moves_on() >= s.now + TRIP
                && s.world.company_stance(k, s.party) >= Stance::Neutral
                && (s.world.company_quote(s.party, k)).is_some_and(|q| hire_and_upkeep(q).0 <= coin)
        };
        self.goal = (0..companies.len())
            .filter(|&k| free(k))
            .map(|k| (k, v2(s.world.company_camp(k))))
            .filter(|&(_, at)| {
                at.distance(home) <= REACH
                    && spymaster::fighters_near(s, &[at], UNSAFE).next().is_none()
            })
            .min_by(|a, b| a.1.distance(home).total_cmp(&b.1.distance(home)))
            .map(|(k, _)| (k, s.now + GOAL));
    }

    /// Saves for the company it is after, or for its next upkeep within
    /// [`UPKEEP_SOON`], so training doesn't spend it all first; as for a
    /// hero, called before the army trains. An upkeep owed is kept back on
    /// top of whatever else it saves for.
    pub(super) fn save_for_company(&mut self, s: &Sense) {
        let companies = s.world.companies();
        let serving = (0..companies.len()).find_map(|k| match companies[k].duty {
            Duty::Serving { owner, due, .. } if owner == s.party => Some((k, due)),
            _ => None,
        });
        let saving = &mut self.ledger.saving;
        match (serving, self.goal) {
            (Some((k, due)), _) if due <= s.now + UPKEEP_SOON => {
                if let Some(q) = s.world.company_quote(s.party, k) {
                    let (owed, spare) = (q.upkeep, if *saving == (0, 0) { SPARE } else { 0 });
                    saving.0 = saving.0.saturating_add(owed.grub + spare);
                    saving.1 = saving.1.saturating_add(owed.marrow);
                }
            }
            (None, Some((k, _))) if *saving == (0, 0) => {
                if let Some(q) = s.world.company_quote(s.party, k) {
                    *saving = hire_and_upkeep(q);
                }
            }
            _ => {}
        }
    }

    /// Whether building `b` waits: it is after a company and `bank` can't
    /// pay for both. Housing doesn't wait, since a company takes supply.
    pub(super) fn company_first(&self, s: &Sense, bank: Bank, b: &KitBuilding) -> bool {
        let Some((k, _)) = self.goal else {
            return false;
        };
        if s.kit.housing().is_some_and(|h| h.id == b.id) {
            return false;
        }
        s.world.company_quote(s.party, k).is_some_and(|q| {
            let (grub, marrow) = hire_and_upkeep(q);
            let (b_grub, b_marrow) = (b.stats.cost_grub, b.stats.cost_marrow);
            !covers(bank, (grub + u32::from(b_grub), marrow + u32::from(b_marrow)))
        })
    }

    /// Whether a company serves it or it is after one (the Envoy then
    /// hires no hamlet mercenaries).
    pub(super) fn has_company(&self, s: &Sense) -> bool {
        self.goal.is_some() || (s.world.companies().iter()).any(|c| c.employer() == Some(s.party))
    }
}

/// What it banks before hiring a company quoted `q`: the hire and the
/// first minute's upkeep after it.
fn hire_and_upkeep(q: CompanyQuote) -> (u32, u32) {
    (q.now.grub + q.upkeep.grub, q.now.marrow + q.upkeep.marrow)
}
