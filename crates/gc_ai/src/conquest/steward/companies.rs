//! The Steward and the mercenary companies (docs/47, stage 3, "Computer
//! players").
//!
//! - **Hiring.** Its army behind an enemy's it knows of, short of an army
//!   after [`ARMING_FROM`] or [`RICH`] in Grub, none serving it
//!   yet, it picks the nearest free company within [`REACH`] of home that
//!   it can pay for (fee, first minute and [`SPARE`] Grub besides) and has
//!   the supply for, with no enemy army by it. It walks a worker there and
//!   hires it when the worker arrives; meanwhile the Envoy hires no
//!   hamlet mercenaries. A company is worth more than a hamlet's one or
//!   two.
//! - **Paying.** It never cheats: with less Grub banked than the next
//!   minute's upkeep and [`SPARE`], it dismisses the company (no cheat)
//!   rather than leave it unpaid.
//! - **Outbidding.** Its regiments by an enemy's company that would take
//!   its offer (not loyal), with the price and [`SPARE`] banked, it
//!   outbids: the company comes over once out of the fight.
//!
//! The answers come from the same checks the company card shows a player.

use gc_sim::companies::Duty;
use gc_sim::hamlets::Refused;
use gc_sim::{Command, TICKS_PER_SECOND};
use glam::Vec2;

use super::envoy::behind;
use super::{Clicks, Look, Steward};
use crate::conquest::{Sense, spymaster};
use crate::perception::v2;

/// How often it thinks about the companies.
const THINK: u32 = 5 * TICKS_PER_SECOND;
/// The farthest company from home it walks a worker to, tiles.
const REACH: f32 = 150.0;
/// An enemy army this near a company keeps the worker away, tiles.
const UNSAFE: f32 = 20.0;
/// A worker sent is given this long to get there.
const TRIP: u32 = 75 * TICKS_PER_SECOND;
/// Grub it keeps back beyond any price or upkeep.
const SPARE: u32 = 150;
/// Short of an army from this tick, it hires too: a company is an army
/// at once.
const ARMING_FROM: u32 = 5 * 60 * TICKS_PER_SECOND;
/// With this much Grub banked it hires even when not behind: idle coin
/// buys swords.
const RICH: u32 = 900;
/// How long it keeps saving for a company it wanted, ticks.
const GOAL: u32 = 90 * TICKS_PER_SECOND;
/// A worker sent stops this short of the company, tiles.
const STOP_SHORT: f32 = 4.0;

/// A worker on its way to hire a company.
#[derive(Clone, Copy, Debug)]
pub(super) struct Trip {
    worker: gc_sim::RegimentHandle,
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
        let mine = (0..companies.len()).find(|&k| companies[k].employer() == Some(s.party));
        // Paying: dismiss rather than cheat.
        if let Some(k) = mine {
            if let Duty::Serving { overdue, .. } = companies[k].duty {
                let upkeep = s.world.company_quote(s.party, k).upkeep;
                let owed = if overdue { 2 } else { 1 };
                if bank.grub < owed * upkeep.grub + SPARE || bank.marrow < owed * upkeep.marrow {
                    clicks.give(s.now, Command::DismissCompany { company: k as u8 });
                }
            }
            self.company_trip = None;
            return;
        }
        // Outbidding an enemy's company its regiments stand by.
        let outbid = (0..companies.len()).find(|&k| {
            s.world
                .outbid_check(s.party, k)
                .is_ok_and(|q| bank.grub >= q.now.grub + SPARE && bank.marrow >= q.now.marrow)
        });
        if let Some(k) = outbid {
            clicks.give(s.now, Command::Outbid { company: k as u8 });
            return;
        }
        // Hiring: a worker's trip, then the hire on arrival.
        if let Some(t) = self.company_trip {
            match s.world.hire_company_check(s.party, t.company) {
                Ok(_) => {
                    clicks.give(
                        s.now,
                        Command::HireCompany {
                            company: t.company as u8,
                        },
                    );
                    self.company_trip = None;
                }
                Err(Refused::Absent | Refused::TooPoor | Refused::NoSupply)
                    if s.view.get(t.worker).is_some() && s.now < t.ends => {}
                Err(_) => self.company_trip = None,
            }
            return;
        }
        let Some((k, at)) = self.company_goal(s, look) else {
            return;
        };
        // The worker goes at once; the hire waits for the coin.
        let rule = companies[k].setup.kind.rule();
        let q = s.world.company_quote(s.party, k).now;
        let affordable = bank.grub >= q.grub
            && bank.marrow >= q.marrow
            && bank.supply_used + u32::from(rule.supply) <= bank.supply_cap;
        if affordable && s.world.hire_company_check(s.party, k).is_ok() {
            clicks.give(s.now, Command::HireCompany { company: k as u8 });
            return;
        }
        if s.world.hire_company_check(s.party, k) != Err(Refused::Absent) {
            return;
        }
        if let Some(worker) = self.send_worker(s, clicks, look, at, STOP_SHORT) {
            self.company_trip = Some(Trip {
                worker,
                company: k,
                ends: s.now + TRIP,
            });
        }
    }
}

impl Steward {
    /// The company it wants: its army behind, short of an army after
    /// [`ARMING_FROM`], or [`RICH`] in Grub; none
    /// serving it and no worker on the way, the nearest free one within
    /// [`REACH`] of home with no enemy army by it.
    fn company_wanted(&self, s: &Sense, look: &Look) -> Option<(usize, Vec2)> {
        let home = self.home?;
        let companies = s.world.companies();
        let rich = s.world.bank(s.party).is_some_and(|b| b.grub >= RICH);
        if self.company_trip.is_some()
            || companies.iter().any(|c| c.employer() == Some(s.party))
            || !(rich || behind(s, look) || (self.arming && s.now >= ARMING_FROM))
        {
            return None;
        }
        let free = |k: usize| {
            matches!(
                s.world.hire_company_check(s.party, k),
                Ok(_) | Err(Refused::Absent)
            )
        };
        (0..companies.len())
            .filter_map(|k| Some((k, company_at(s, k)?)))
            .filter(|&(k, at)| {
                at.distance(home) <= REACH
                    && free(k)
                    && spymaster::fighters_near(s, &[at], UNSAFE).next().is_none()
            })
            .min_by(|a, b| a.1.distance(home).total_cmp(&b.1.distance(home)))
    }

    /// The company it is saving for, if still free and in reach: the one
    /// it wants now, else the one it last wanted, for [`GOAL`] after.
    fn company_goal(&mut self, s: &Sense, look: &Look) -> Option<(usize, Vec2)> {
        if let Some(t) = self.company_trip {
            return Some((t.company, company_at(s, t.company)?));
        }
        if let Some((k, at)) = self.company_wanted(s, look) {
            self.goal = Some((k, s.now + GOAL));
            return Some((k, at));
        }
        let (k, until) = self.goal?;
        let free = s
            .world
            .companies()
            .get(k)
            .is_some_and(|c| c.duty == Duty::Free);
        if s.now >= until || !free {
            self.goal = None;
            return None;
        }
        Some((k, company_at(s, k)?))
    }

    /// Saves for the company it is after, so training doesn't spend it all
    /// first; as for a hero, called before the army trains.
    pub(super) fn save_for_company(&mut self, s: &Sense, look: &Look) {
        if s.world.companies().is_empty() || self.ledger.saving != (0, 0) {
            return;
        }
        if let Some((k, _)) = self.company_goal(s, look) {
            let q = s.world.company_quote(s.party, k).now;
            self.ledger.saving = (q.grub, q.marrow);
        }
    }
}

/// Where company `k` stands: its first standing regiment.
fn company_at(s: &Sense, k: usize) -> Option<Vec2> {
    let c = s.world.companies().get(k)?;
    (c.regiments.iter().flatten())
        .find_map(|&h| s.world.regiments.get(h))
        .map(|r| v2(r.position))
}
