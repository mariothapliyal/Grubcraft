//! The Envoy's first work (docs/18-ai.md, "Envoy"; docs/47, stage 2,
//! "Computer players"): trading at a hamlet's market and keeping it sweet.
//!
//! - **Its market** is the nearest hamlet to its home it has met that
//!   stands and isn't Hostile to it ([`creeper::market`]); the raiding
//!   party never sacks it.
//! - **Buying Marrow.** Short of Marrow for what it wants (the Steward's
//!   own test) with Grub to spare beyond what it saves for, it walks a
//!   worker to the market and buys up to [`LOTS`] lots there, then lets
//!   the worker go back to work. With Marrow piled up and no Grub, it
//!   sells Marrow the same way.
//! - **Gifts.** Its market turned Wary of it, with Grub to spare, it gives
//!   a gift, at most every [`GIFT_GAP`].
//! - **Mercenaries** (stage 2b). Its army behind an enemy's it knows of,
//!   with Grub to spare, it hires the strongest mercenary its market offers
//!   and it can pay for (Tamers, then Slingers, then Militia), up to
//!   [`HIRED_MOST`] at once. Unpaid ones leave by the sim's rules.
//! - **Rumours.** No enemy building found by [`RUMOUR_FROM`], it buys a
//!   rumour of the nearest start that isn't its own, if its market's
//!   rumours reach there, up to [`RUMOURS_MOST`] times.
//! - **A visit.** Hiring and rumours need one of its regiments at the
//!   market: with none there, it sends a worker, as for trading.
//!
//! A market an enemy army stands by is left alone. Every choice is a
//! command, and the answers come from the same checks the parley panel
//! shows a player.

use gc_sim::hamlets::{HIRE_RULES, HamletKind, Hire, RUMOUR_GRUB, Refused};
use gc_sim::relations::Stance;
use gc_sim::{Command, RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::{Clicks, Look, MARROW_ENOUGH, Steward};
use crate::conquest::kit::EconomyStyle;
use crate::conquest::{Sense, creeper, spymaster};
use crate::perception::{to_fx, to_fx_vec, v2};

/// How often the Envoy thinks.
const THINK: u32 = 5 * TICKS_PER_SECOND;
/// The most lots it trades on one visit.
const LOTS: u32 = 3;
/// Grub it keeps back beyond what it saves for before buying Marrow.
const GRUB_SPARE: u32 = 400;
/// Selling Marrow: with more than this banked and less Grub than
/// [`GRUB_SHORT`].
const MARROW_PILED: u32 = 3 * MARROW_ENOUGH;
const GRUB_SHORT: u32 = 150;
/// A gift: with this much Grub banked, at most every this long.
const GIFT_GRUB: u32 = 600;
const GIFT_GAP: u32 = 90 * TICKS_PER_SECOND;
/// A worker this near its market is there, tiles.
const TRADE_REACH: f32 = gc_sim::hamlets::TRADE_TILES as f32 - 1.0;
/// A worker sent to trade is given this long to get there.
const TRIP: u32 = 60 * TICKS_PER_SECOND;
/// An enemy army this near its market keeps it away, tiles.
const UNSAFE: f32 = 25.0;
/// The most mercenaries it keeps at once.
const HIRED_MOST: usize = 4;
/// Grub it keeps back beyond what it saves for before hiring.
const HIRE_SPARE: u32 = 200;
/// Its army is behind an enemy's when a fight would go this badly or
/// worse (see [`spymaster::odds`]).
const BEHIND: f32 = -0.15;
/// It looks for rumours of an enemy from this tick, at most this many
/// times.
const RUMOUR_FROM: u32 = 240 * TICKS_PER_SECOND;
const RUMOURS_MOST: u8 = 3;
/// The mercenaries it would rather hire, best first.
const HIRE_ORDER: [Hire; 3] = [Hire::Tamers, Hire::Slingers, Hire::Militia];

/// A worker on its way to trade.
#[derive(Clone, Copy, Debug)]
pub(super) struct Trip {
    worker: RegimentHandle,
    hamlet: usize,
    /// To trade (buying Marrow, else selling it), or only a visit.
    trade: Option<bool>,
    ends: u32,
}

/// What the Envoy would do at its market with one of its regiments there.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Errand {
    /// Hire this mercenary, or buy a rumour of this start.
    Hire(Hire),
    Rumour(Vec2),
}

impl Steward {
    pub(super) fn envoy(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        if s.now < self.next_envoy {
            return;
        }
        // The Concord's caravans trade for it; it still hires and asks.
        let trades = s.kit.economy != EconomyStyle::Caravans;
        self.next_envoy = s.now + THINK;
        let Some(bank) = s.world.bank(s.party) else {
            return;
        };
        let Some(k) = creeper::market(s) else {
            self.trip = None;
            return;
        };
        let Some(hamlet) = s.world.hamlets().nth(k) else {
            return;
        };
        let at = v2(hamlet.at);
        let unsafe_ = spymaster::fighters_near(s, &[at], UNSAFE).next().is_some();
        if trades
            && s.world.hamlet_stance(k, s.party) == Stance::Wary
            && bank.grub >= GIFT_GRUB
            && s.now >= self.last_gift + GIFT_GAP
            && s.world.gift_check(s.party, k, 1).is_ok()
            && clicks.give(
                s.now,
                Command::Gift {
                    hamlet: k as u8,
                    lots: 1,
                },
            )
        {
            self.last_gift = s.now;
        }
        let spare = bank.grub.saturating_sub(self.ledger.saving.0);
        let buy = trades && self.wants_marrow(s, look) && spare >= GRUB_SPARE + 100;
        let sell = trades && bank.marrow >= MARROW_PILED && bank.grub < GRUB_SHORT;
        // Hiring or a rumour, done at once with a regiment there.
        let errand = self.errand(s, look, k, spare, &bank);
        let mut visit = false;
        if let Some(e) = errand {
            let (order, answer) = match e {
                Errand::Hire(kind) => (
                    Command::Hire {
                        hamlet: k as u8,
                        kind: kind as u8,
                    },
                    s.world.hire_check(s.party, k, kind).map(|_| ()),
                ),
                Errand::Rumour(to) => (
                    Command::Rumour {
                        hamlet: k as u8,
                        at: to_fx_vec(to),
                    },
                    s.world.rumour_check(s.party, k, to_fx_vec(to)).map(|_| ()),
                ),
            };
            match answer {
                Ok(()) => {
                    if clicks.give(s.now, order) && matches!(e, Errand::Rumour(_)) {
                        self.rumours += 1;
                    }
                }
                Err(Refused::Absent) => visit = true,
                Err(_) => {}
            }
        }
        if let Some(t) = self.trip {
            let worker = s.view.get(t.worker);
            let there = worker.is_some_and(|w| w.pos.distance(at) <= TRADE_REACH);
            if t.hamlet != k || worker.is_none() || s.now >= t.ends || unsafe_ {
                self.trip = None;
            } else if let Some(buy) = t.trade
                && s.world.barter_check(s.party, t.worker, k, buy).is_ok()
            {
                // There: trade what it wants, then back to work.
                let mut n = 0;
                while n < LOTS && clicks.free() {
                    let order = Command::Barter {
                        trader: t.worker,
                        hamlet: k as u8,
                        buy,
                    };
                    if n == 0 {
                        clicks.give(s.now, order);
                    } else {
                        clicks.push(s.now, order);
                    }
                    n += 1;
                    if buy && spare < GRUB_SPARE + 100 * (n + 1) {
                        break;
                    }
                }
                self.trip = None;
            } else if t.trade.is_none() && there {
                // A visit only: what it came for was done above.
                self.trip = None;
            }
            return;
        }
        if unsafe_ || !(buy || sell || visit) {
            return;
        }
        // The free worker nearest the market (a Grub gatherer first).
        let worker = self
            .builder(s, look, at)
            .filter(|&h| !s.world.builds_only(h));
        let Some(w) = worker.and_then(|h| s.view.get(h)) else {
            return;
        };
        let to: Vec2 = at + (w.pos - at).normalize_or_zero() * 4.0;
        let order = Command::MoveTo {
            regiment: w.handle,
            target: to_fx_vec(to),
            facing: None,
            files: 0,
            pace: to_fx(0.0),
            brigade: 0,
        };
        if clicks.give(s.now, order) {
            self.sent.push((w.handle, s.now));
            self.trip = Some(Trip {
                worker: w.handle,
                hamlet: k,
                trade: (buy || sell).then_some(buy),
                ends: s.now + TRIP,
            });
        }
    }

    /// What it would hire or ask about at hamlet `k`, its market, with
    /// `spare` Grub beyond what it saves for: the best mercenary it can pay
    /// for, its army behind; else a rumour, no enemy found yet.
    /// It asks only what nothing but its absence would refuse, so it sends
    /// no worker on a visit that can't succeed.
    fn errand(
        &self,
        s: &Sense,
        look: &Look,
        k: usize,
        spare: u32,
        bank: &gc_sim::economy::Bank,
    ) -> Option<Errand> {
        let hamlet = s.world.hamlets().nth(k)?;
        let hired = (look.army.iter())
            .filter(|r| s.world.contract_of(r.handle).is_some())
            .count();
        let behind = || {
            spymaster::enemies(s).into_iter().any(|e| {
                spymaster::odds(s, look.army.iter().copied(), spymaster::army_of(s, e)) <= BEHIND
            })
        };
        if hired < HIRED_MOST && behind() {
            let offered = hamlet.kind.hires();
            let pick = HIRE_ORDER.into_iter().find(|kind| {
                let r = HIRE_RULES[*kind as usize];
                offered.contains(kind)
                    && spare >= r.fee.0 + r.upkeep.0 + HIRE_SPARE
                    && bank.marrow >= r.fee.1 + r.upkeep.1
                    && bank.supply_used + u32::from(r.supply) <= bank.supply_cap
            });
            if let Some(kind) = pick {
                return Some(Errand::Hire(kind));
            }
        }
        if s.now >= RUMOUR_FROM
            && self.rumours < RUMOURS_MOST
            && s.now >= s.world.rumour_ready(s.party)
            && spare >= RUMOUR_GRUB + GRUB_SPARE
            && spymaster::enemy_buildings(s).is_empty()
        {
            let start = super::super::nearest_other_start(s, self.home?)?;
            let reach = gc_sim::hamlets::RUMOUR_REACH as f32;
            let reaches =
                hamlet.kind == HamletKind::Bazaar || v2(hamlet.at).distance(start) <= reach;
            return reaches.then_some(Errand::Rumour(start));
        }
        None
    }
}
