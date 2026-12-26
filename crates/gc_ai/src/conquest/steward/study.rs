//! Research (docs/51-research.md; docs/18-ai.md, "Steward"): where to
//! study, and what next.
//!
//! A study is worth what it adds to the army it has: so much of the Grub
//! and Marrow the army cost. One that comes to less than its price waits
//! until the army has grown. Of those that pay, the one that gives most for
//! its price is studied first, which is also how the great work of tier 3
//! that suits the army is chosen.

use gc_sim::Command;
use gc_sim::research::{self, Effect, ResearchStats};
use gc_sim::structures::Role;
use glam::Vec2;

use super::super::kit::KitBuilding;
use super::super::{Sense, menders};
use super::{Clicks, Look, Steward, grew_from};

/// How often over a study serves the army it is bought for: the regiments
/// that follow have it too.
const LASTS: f32 = 2.5;
/// Grub a study may take out of what is saved for something else.
const SMALL_CHANGE: u32 = 30;
/// Grub in hand beyond the price of a building to study in before it puts
/// one up.
const HALL_SPARE: u32 = 150;

/// What the army is made of, in what it cost.
#[derive(Clone, Copy, Debug, Default)]
struct Worth {
    all: f32,
    /// Regiments that shoot, that charge home, that can lose their nerve,
    /// and that feel a hit from the side.
    shooters: f32,
    chargers: f32,
    nervous: f32,
    open: f32,
}

impl Worth {
    fn of(s: &Sense, look: &Look) -> Worth {
        let mut w = Worth::default();
        for r in &look.army {
            let (Some(k), Some(info)) = (s.kit.unit(r.unit), s.view.units.get(r.unit as usize))
            else {
                continue;
            };
            let worth = f32::from(k.unit.cost_grub) + f32::from(k.unit.cost_marrow);
            w.all += worth;
            let stats = &info.stats;
            if info.range > 0.0 {
                w.shooters += worth;
            } else if stats.charge_bonus >= 30 {
                w.chargers += worth;
            }
            if !info.stalwart {
                w.nervous += worth;
            }
            if stats.tricks & gc_sim::tricks::UNFEELING == 0 {
                w.open += worth;
            }
        }
        w
    }

    /// What a study of `effect` adds to the army, in the same measure.
    fn gain(&self, effect: Effect) -> f32 {
        let share = |percent: u8| f32::from(percent) / 100.0;
        match effect {
            Effect::Weapons => self.all * share(research::WEAPONS_PERCENT),
            Effect::Armour => self.all * share(research::ARMOUR_PERCENT),
            // A regiment that stands longer strikes longer.
            Effect::Nerve => self.nervous * 0.04,
            // The first blows of a fight, and they shake the foe.
            Effect::Charge => self.chargers * share(research::CHARGE_PERCENT) / 2.0,
            Effect::Volleys => self.shooters * share(research::VOLLEYS_PERCENT),
            Effect::March => self.all * share(research::MARCH_PERCENT) / 2.0,
            Effect::Mending => self.all * 0.06,
            Effect::Walls => self.all * share(research::WALLS_PERCENT) / 8.0,
            Effect::Flanks => self.open * 0.05,
        }
    }
}

/// What a study costs it. Marrow counts half: past the next tier's price a
/// side seldom has another use for all it digs.
fn price_of(r: &ResearchStats) -> f32 {
    f32::from(r.cost_grub) + f32::from(r.cost_marrow) / 2.0
}

impl Steward {
    /// A building to study in, if it is time to put one up: it has none
    /// that studies, its army is worth the first study, and there is Grub
    /// to spare.
    pub(super) fn study_hall<'k>(
        &self,
        s: &Sense<'k>,
        look: &Look,
    ) -> Option<(&'k KitBuilding, Vec2)> {
        let table = s.world.research()?.table();
        if !s.plan.studies || look.tier == 0 {
            return None;
        }
        let mine = |r: &&ResearchStats| s.kit.building(r.building).is_some();
        let b = s.kit.building(table.iter().find(mine)?.building)?;
        if (look.mine.iter()).any(|m| grew_from(s, m.view.building, b.id)) {
            return None;
        }
        let worth = Worth::of(s, look);
        let pays = (table.iter())
            .filter(|r| r.building == b.id && r.level == 1 && r.tier <= look.tier)
            .any(|r| worth.gain(r.effect) * LASTS >= price_of(r));
        let bank = s.world.bank(s.party)?;
        (pays && bank.grub >= u32::from(b.stats.cost_grub) + HALL_SPARE)
            .then(|| (b, self.inner_spot(look)))
    }

    /// What the healer costs that its army is short of and a building of
    /// its could train now, or nothing.
    fn healer_due(&self, s: &Sense, look: &Look) -> (u32, u32) {
        let has = (s.view.regiments.iter())
            .filter(|r| r.owner == s.party && menders::is_mender(s, r.unit))
            .count();
        let queued = (look.mine.iter())
            .flat_map(|m| {
                s.world
                    .production()
                    .into_iter()
                    .flat_map(|p| p.queue_of(m.view.handle))
            })
            .filter(|&&u| menders::is_mender(s, u))
            .count();
        if !s.plan.weighs_odds || has + queued >= menders::wanted(look.army.len()) {
            return (0, 0);
        }
        (s.kit.units.iter())
            .filter(|u| u.unit.tier <= look.tier && menders::is_mender(s, u.id))
            .find(|u| {
                (look.mine.iter())
                    .any(|m| m.finished() && s.world.trains(s.party, m.view.building, u.id))
            })
            .map_or((0, 0), |u| {
                (u.unit.cost_grub.into(), u.unit.cost_marrow.into())
            })
    }

    /// Begin the study that gives the army most for its price, at a
    /// building with nothing to study, out of what it isn't saving for
    /// something else or the next tier; short of the price, and with
    /// nothing else saved for, it saves for it, unless it is short of an
    /// army.
    pub(super) fn study(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        let Some(research) = s.world.research().filter(|_| s.plan.studies) else {
            return;
        };
        let free: Vec<_> = (look.mine.iter())
            .filter(|m| m.finished() && research.studying(m.view.handle).is_none())
            .filter(|m| !self.is_busy(m.view.handle))
            .collect();
        if free.is_empty() {
            return;
        }
        let worth = Worth::of(s, look);
        let best = (research.table().iter().enumerate())
            .filter_map(|(item, r)| {
                let item = item as u8;
                if r.tier > look.tier || !research.next(s.party, item) {
                    return None;
                }
                let at = (free.iter()).find(|m| {
                    grew_from(s, m.view.building, r.building)
                        && !matches!(
                            s.world.can_research(s.party, m.view.handle, item),
                            Err(e) if e != gc_sim::Refusal::Price
                        )
                })?;
                let gives = worth.gain(r.effect) * LASTS / price_of(r);
                (gives >= 1.0).then_some((gives, item, at.view.handle, r))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let Some((_, item, structure, r)) = best else {
            return;
        };
        let Some(bank) = s.world.bank(s.party) else {
            return;
        };
        let cost = (r.cost_grub, r.cost_marrow);
        // A healer its army is short of comes first.
        let healer = self.healer_due(s, look);
        if self.must_wait(s, bank, cost, true) {
            return;
        }
        let saving = self.ledger.saving;
        // What it saves of the one is held back only as far as the other
        // has come: Grub for a tier is idle until the Marrow is in.
        let come = |have: u32, need: u32| (have as f32 / need.max(1) as f32).min(1.0);
        let kept = (
            (saving.0 as f32 * come(bank.marrow, saving.1)) as u32,
            (saving.1 as f32 * come(bank.grub, saving.0)) as u32,
        );
        let tier = (look.mine.iter())
            .filter(|m| m.stats.role == Role::Main && m.view.upgrading.is_none())
            .filter_map(|m| s.kit.upgrade_of(m.view.building))
            .map(|to| u32::from(to.stats.cost_marrow))
            .max()
            .filter(|_| saving == (0, 0))
            .unwrap_or(0);
        if bank.grub + SMALL_CHANGE < u32::from(cost.0) + kept.0 + healer.0
            || bank.marrow < u32::from(cost.1) + kept.1.max(tier) + healer.1
            || s.world.can_research(s.party, structure, item).is_err()
        {
            // Only what Grub alone is short for is saved for: with the
            // Marrow missing, the Grub would lie idle.
            if saving == (0, 0) && !self.arming && bank.marrow >= u32::from(cost.1).max(tier) {
                self.ledger.saving = (r.cost_grub.into(), r.cost_marrow.into());
            }
            return;
        }
        if clicks.give(s.now, Command::Research { structure, item }) {
            self.busy.push((structure, None, s.now));
        }
    }
}
