//! Heroes for the Steward (docs/43-heroes.md, docs/18-ai.md "Steward"):
//! once it is at the second tier, with a building that trains soldiers and
//! an army enough, it puts up its faction's hero building by the hall
//! (saving for it); it hires a hero as soon as it may (one a tier), its best
//! fighter first ([`might`]), and revives a fallen one as soon as it can
//! pay, saving for either when nothing else is saved for (a building due
//! still comes first).
//! Heroes march with the army like any regiment, and cast their two
//! abilities (docs/44-hero-abilities.md) by the simple rules of
//! [`casting`]. A hero passing a Town's or the Bazaar's shop with a free
//! slot buys the dearest item there the Steward can pay for with Grub to
//! spare (docs/47, stage 2b).

use core::cmp::Reverse;

use gc_sim::structures::Refusal;
use gc_sim::{Command, UnitStats};
use glam::Vec2;

use super::super::Sense;
use super::super::kit::KitBuilding;
use super::{Clicks, Look, Steward, trains_fighters};
use crate::casting::{self, CAST_AGAIN_TICKS};
use crate::perception::Seen;

/// Fighting regiments it has before it puts up its hero building.
const ARMY_FIRST: usize = 3;

impl Steward {
    /// The hero building to put up, if it is time: none yet, the second
    /// tier, a building that trains soldiers standing and an army enough. Short of
    /// its price, the Steward saves for it.
    pub(super) fn hero_hall<'k>(
        &self,
        s: &Sense<'k>,
        look: &Look,
    ) -> Option<(&'k KitBuilding, Vec2)> {
        let b = s.kit.hero_hall()?;
        if look.mine.iter().any(|m| m.view.building == b.id) {
            return None;
        }
        let trains =
            (look.mine.iter()).any(|m| m.finished() && trains_fighters(s, m.view.building));
        // Not while short of an army, nor before the second tier: a hero
        // building early costs an army its first fight. Arming doesn't hold
        // it back: a General arms most of a match, and held back by it, the
        // Choir built one in 13 of 48 four-player matches (docs/18-ai.md).
        let ready = trains && look.army.len() >= ARMY_FIRST && look.tier >= 2;
        ready.then(|| (b, self.inner_spot(look)))
    }

    /// Hire or revive the first hero it may, at a finished hero building
    /// with room in its queue; short of the price, it saves for it unless
    /// a building or the tier is saved for. The hero building itself is
    /// put up with the others ([`Steward::hero_hall`]); due and short, it
    /// saves for that, as for a hero.
    pub(super) fn hire_heroes(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        let Some(bank) = s.world.bank(s.party) else {
            return;
        };
        if let Some((b, _)) = self.hero_hall(s, look) {
            // Short of it, and with nothing else saved for, it saves for
            // the hero building.
            let price = (u32::from(b.stats.cost_grub), u32::from(b.stats.cost_marrow));
            if bank.grub < price.0 || bank.marrow < price.1 {
                self.ledger.saving = price;
            }
            return;
        }
        for m in (look.mine.iter()).filter(|m| m.finished() && !self.is_busy(m.view.handle)) {
            let mut heroes: Vec<_> = (s.kit.trained_at(s.world, m.view.building))
                .filter(|u| u.unit.hero.is_some())
                .collect();
            heroes.sort_by_key(|u| {
                let info = s.view.units.get(usize::from(u.id));
                Reverse(info.map_or(0, |i| might(&i.stats)))
            });
            for hero in heroes {
                match s.world.can_train(s.party, m.view.handle, hero.id) {
                    Ok(()) => {}
                    // Short of the price it saves for him, so the army
                    // doesn't spend every Grub as it comes in; the
                    // buildings and the tier, which save after this, still
                    // go first.
                    Err(Refusal::Price) => {
                        if self.ledger.saving == (0, 0) {
                            self.ledger.saving = (
                                u32::from(hero.unit.cost_grub),
                                u32::from(hero.unit.cost_marrow),
                            );
                        }
                        return;
                    }
                    Err(_) => continue,
                }
                let used = bank.supply_used + self.supply_waiting(s, look);
                if used + u32::from(hero.unit.supply) > bank.supply_cap {
                    return;
                }
                let cost = (hero.unit.cost_grub, hero.unit.cost_marrow);
                if self.must_wait(s, bank, cost, false) {
                    return;
                }
                if clicks.give(
                    s.now,
                    Command::Train {
                        structure: m.view.handle,
                        unit: hero.id,
                    },
                ) {
                    self.busy.push((m.view.handle, Some(hero.id), s.now));
                }
                return;
            }
        }
    }

    /// Each of its heroes casts by the simple rules of [`casting`].
    pub(super) fn cast_abilities(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        let reaction = s.reaction;
        self.cast
            .retain(|&(_, t)| s.now < t + reaction + CAST_AGAIN_TICKS);
        for me in look.army.iter().filter(|r| !r.broken()) {
            if self.cast.iter().any(|&(h, _)| h == me.handle) {
                continue;
            }
            let foe = |r: &Seen| s.view.rival(s.party, r.owner);
            let Some(cast) = casting::cast_for(s.world, s.view, s.party, me, foe, s.casts_well)
            else {
                continue;
            };
            if clicks.give(s.now, cast) {
                self.cast.push((me.handle, s.now));
            }
        }
    }

    /// A hero of its own within reach of a hamlet's shop buys the dearest
    /// item there it can pay for, keeping [`SHOP_SPARE`] Grub beyond what
    /// it saves for.
    pub(super) fn shop(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        let Some(bank) = s.world.bank(s.party) else {
            return;
        };
        let spare = bank.grub.saturating_sub(self.ledger.saving.0);
        // The cheapest item, at a Friendly hamlet.
        if spare < gc_sim::hamlets::item_price(1).0 * 9 / 10 + SHOP_SPARE {
            return;
        }
        for me in (look.army.iter()).filter(|r| s.world.hero_of(r.handle).is_some()) {
            for k in 0..s.world.hamlets().count() {
                let Some((_, stock)) = s.world.stall(k) else {
                    continue;
                };
                let best = (0..stock.len())
                    .filter_map(|slot| {
                        Some((slot, s.world.buy_check(s.party, me.handle, k, slot).ok()?))
                    })
                    .filter(|(_, (_, q))| spare >= q.grub + SHOP_SPARE)
                    .max_by_key(|&(slot, (_, q))| (q.grub, q.marrow, Reverse(slot)));
                if let Some((slot, _)) = best {
                    clicks.give(
                        s.now,
                        Command::BuyItem {
                            hero: me.handle,
                            hamlet: k as u8,
                            slot: slot as u8,
                        },
                    );
                    return;
                }
            }
        }
    }
}

/// How much of a fighter a hero is: his health times the harder of his two
/// blows. (Hired in the roster's order, the Clans' two fighters came first
/// and the Concord's third, so it met them with its Magnate and Undertaker.)
fn might(u: &UnitStats) -> u32 {
    u32::from(u.hp_per_model) * u32::from(u.melee_damage.max(u.missile_damage))
}

/// Grub it keeps back beyond what it saves for before buying an item.
const SHOP_SPARE: u32 = 300;

#[cfg(test)]
mod tests {
    use gc_sim::scenario::DRILL_UNITS;

    use super::*;

    #[test]
    fn a_fighter_outranks_a_hero_who_only_lasts_or_only_shoots() {
        let hero = |hp_per_model, melee_damage, missile_damage| UnitStats {
            hp_per_model,
            melee_damage,
            missile_damage,
            ..DRILL_UNITS[0]
        };
        let fighter = might(&hero(400, 40, 0));
        assert!(fighter > might(&hero(500, 10, 0)));
        assert!(fighter > might(&hero(150, 10, 60)));
        assert_eq!(fighter, might(&hero(400, 10, 40)));
    }
}
