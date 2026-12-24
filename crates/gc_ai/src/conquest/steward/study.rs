//! Research (docs/51-research.md; docs/18-ai.md, "Steward"): where to
//! study, and what next.
//!
//! A study is worth what it adds to the army it has: so much of the Grub
//! and Marrow the army cost. One that comes to less than its price waits
//! until the army has grown. Of those that pay, the one that gives most for
//! its price is studied first, which is also how the great work of tier 3
//! that suits the army is chosen.

use gc_sim::research::{self, Effect, ResearchStats};
use gc_sim::{Command, ResearchStats as Study};
use glam::Vec2;

use super::super::Sense;
use super::super::kit::KitBuilding;
use super::{Clicks, Look, Steward, grew_from};

/// How often over a study serves the army it is bought for: the regiments
/// that follow have it too.
const LASTS: f32 = 2.5;
/// Grub in hand beyond the price of a building to study in before it puts
/// one up.
const HALL_SPARE: u32 = 150;

/// What the army is made of, in what it cost (Marrow counted double: there
/// is half as much of it to be had).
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
            let worth = price((k.unit.cost_grub, k.unit.cost_marrow));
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

fn price((grub, marrow): (u16, u16)) -> f32 {
    f32::from(grub) + 2.0 * f32::from(marrow)
}

fn price_of(r: &Study) -> f32 {
    price((r.cost_grub, r.cost_marrow))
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

    /// Begin the study that gives the army most for its price, at a
    /// building with nothing to study; short of the price, and with nothing
    /// else saved for, it saves for it, unless it is short of an army.
    pub(super) fn study(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        let Some(research) = s.world.research().filter(|_| s.plan.studies) else {
            return;
        };
        let free: Vec<_> = (look.mine.iter())
            .filter(|m| m.finished() && research.studying(m.view.handle).is_none())
            .filter(|m| !self.is_busy(m.view.handle))
            .collect();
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
        if self.ledger.saving != (0, 0)
            || self.must_wait(s, bank, (r.cost_grub, r.cost_marrow), true)
        {
            return;
        }
        if s.world.can_research(s.party, structure, item).is_err() {
            if !self.arming {
                self.ledger.saving = (r.cost_grub.into(), r.cost_marrow.into());
            }
            return;
        }
        if clicks.give(s.now, Command::Research { structure, item }) {
            self.busy.push((structure, None, s.now));
        }
    }
}
