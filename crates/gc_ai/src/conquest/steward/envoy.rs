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
//!
//! A market an enemy army stands by is left alone. Every choice is a
//! command, and the answers come from the same checks the parley panel
//! shows a player.

use gc_sim::relations::Stance;
use gc_sim::{Command, RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::{Clicks, Look, MARROW_ENOUGH, Steward};
use crate::conquest::kit::EconomyStyle;
use crate::conquest::{Sense, creeper};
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
/// A worker sent to trade is given this long to get there.
const TRIP: u32 = 60 * TICKS_PER_SECOND;
/// An enemy army this near its market keeps it away, tiles.
const UNSAFE: f32 = 25.0;

/// A worker on its way to trade.
#[derive(Clone, Copy, Debug)]
pub(super) struct Trip {
    worker: RegimentHandle,
    hamlet: usize,
    buy: bool,
    ends: u32,
}

impl Steward {
    pub(super) fn envoy(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        if s.now < self.next_envoy || s.kit.economy == EconomyStyle::Caravans {
            return;
        }
        self.next_envoy = s.now + THINK;
        let (Some(home), Some(bank)) = (self.home, s.world.bank(s.party)) else {
            return;
        };
        let Some(k) = creeper::market(s, home) else {
            self.trip = None;
            return;
        };
        let Some(hamlet) = s.world.hamlets().nth(k) else {
            return;
        };
        let at = v2(hamlet.at);
        let unsafe_ = (s.view.regiments.iter())
            .any(|r| s.view.rival(s.party, r.owner) && r.pos.distance(at) <= UNSAFE);
        let stance = s.world.hamlet_opinion(k, s.party).map(|o| o.stance);
        if stance == Some(Stance::Wary)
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
        let buy = self.wants_marrow(s, look) && spare >= GRUB_SPARE + 100;
        let sell = bank.marrow >= MARROW_PILED && bank.grub < GRUB_SHORT;
        if let Some(t) = self.trip {
            let worker = s.view.get(t.worker);
            if t.hamlet != k || worker.is_none() || s.now >= t.ends || unsafe_ {
                self.trip = None;
            } else if s.world.barter_check(s.party, t.worker, k, t.buy).is_ok() {
                // There: trade what it wants, then back to work.
                let mut n = 0;
                while n < LOTS && clicks.free() {
                    let order = Command::Barter {
                        trader: t.worker,
                        hamlet: k as u8,
                        buy: t.buy,
                    };
                    if n == 0 {
                        clicks.give(s.now, order);
                    } else {
                        clicks.push(s.now, order);
                    }
                    n += 1;
                    if t.buy && spare < GRUB_SPARE + 100 * (n + 1) {
                        break;
                    }
                }
                self.trip = None;
            }
            return;
        }
        if unsafe_ || !(buy || sell) {
            return;
        }
        // The worker nearest the market that isn't building.
        let worker = (look.workers.iter())
            .filter(|w| !self.recently_sent(w.handle) && !s.world.builds_only(w.handle))
            .min_by(|a, b| a.pos.distance(at).total_cmp(&b.pos.distance(at)));
        let Some(w) = worker else { return };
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
                buy,
                ends: s.now + TRIP,
            });
        }
    }
}
