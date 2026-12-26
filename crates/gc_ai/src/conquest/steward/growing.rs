//! Growing: when to expand and where, and the next tier.

use gc_sim::economy::GRUB_SLOTS;
use gc_sim::structures::{Role, StructureHandle};
use gc_sim::{Command, Resource, TICKS_PER_SECOND};
use glam::Vec2;

use crate::conquest::kit::EconomyStyle;
use crate::conquest::steward::training::trains_fighters;
use crate::conquest::steward::workers::{Mine, free_bloodseep, in_danger, running_out, working};
use crate::conquest::steward::{GUARDED, LOW, Look, SERVE, Steward, siegework};
use crate::conquest::strategy::Early;
use crate::conquest::{Sense, guarded_posts};
use crate::orders::Hands as Clicks;
use crate::perception::{segment_distance, v2};

/// How far from a hall of its own it expands at most, and how near the way
/// there may pass a camp not yet cleared, tiles.
const EXPAND_REACH: f32 = 130.0;

const CAMP_WAKES: f32 = gc_sim::camps::GUARD_TILES as f32;

/// How long an army it is short of puts off its second base.
const EXPAND_ANYWAY: u32 = 120 * TICKS_PER_SECOND;

impl Steward {
    /// Whether a building the opening asks for is still to go up: its
    /// towers, its production after the first, or its early expansion.
    pub(super) fn opening_due(&self, s: &Sense, look: &Look) -> bool {
        let early = s.plan.early;
        if early == Early::USUAL {
            return false;
        }
        let count = |f: &dyn Fn(&Mine) -> bool| look.mine.iter().filter(|m| f(m)).count();
        let towers = count(&|m| m.stats.role == Role::Defence);
        let production =
            count(&|m| m.stats.role != Role::Main && trains_fighters(s, m.view.building));
        let expanding = early.expand_at.is_some_and(|t| s.now >= t) && self.hubs_at_home(s, look);
        towers < usize::from(early.towers)
            || (production > 0 && production < usize::from(early.producers))
            || expanding
    }

    /// Whether every hub it has is at home: it hasn't expanded yet.
    fn hubs_at_home(&self, s: &Sense, look: &Look) -> bool {
        self.home.is_some_and(|home| {
            look.mine
                .iter()
                .filter(|m| m.hub(s.kit.economy))
                .all(|m| m.at().distance(home) <= SERVE)
        })
    }

    /// Whether it is time to expand: its seeps are running out, or the
    /// time has come and they are full.
    pub(super) fn time_to_expand(&self, s: &Sense, look: &Look) -> bool {
        let grub: Vec<_> = look
            .served
            .iter()
            .filter(|n| n.1 == Resource::Grub)
            .collect();
        // The Choir's tuned seeps need nobody: they are as full as they get.
        // Others count as full with as many on each as their level keeps.
        let keeps = (u16::from(GRUB_SLOTS) - 1) * u16::from(s.plan.workers_percent) / 100;
        let full = s.kit.economy == EconomyStyle::Tuned
            || grub.iter().all(|n| look.at_node[usize::from(n.0)] >= keeps);
        let running_out = running_out(look);
        let time = s.now >= s.expand_after;
        // An opening that expands early does, seeps full or not, once: while
        // every hub it has is at home.
        let early =
            s.plan.early.expand_at.is_some_and(|t| s.now >= t) && self.hubs_at_home(s, look);
        // Nor does being outmatched put its second base off for long: on
        // one base it only falls further behind, and arms for ever.
        let late = s.now >= s.expand_after.saturating_add(EXPAND_ANYWAY)
            && full
            && self.hubs_at_home(s, look)
            && !in_danger(s, look);
        let rising = look
            .mine
            .iter()
            .any(|m| !m.finished() && m.hub(s.kit.economy));
        // Arming puts off growing, but not replacing seeps that run dry, nor
        // taking an open Bloodseep nobody holds.
        !rising
            && (running_out
                || early
                || late
                || (time && full && !self.arming)
                || free_bloodseep(s, look))
    }

    /// The middle of the nearest cluster of Grub seeps no hall of its own
    /// serves, away from any building of anyone else's it has seen and any
    /// enemy in sight.
    pub(super) fn expansion_site(&self, s: &Sense, look: &Look, home: Vec2) -> Option<Vec2> {
        let economy = s.world.economy()?;
        let structures = s.world.structures()?;
        let theirs: Vec<Vec2> = structures
            .known(s.party)
            .filter(|v| v.owner != s.party)
            .map(|v| v2(v.centre()))
            .collect();
        let foes: Vec<Vec2> = s
            .view
            .regiments
            .iter()
            .filter(|r| s.view.rival(s.party, r.owner))
            .map(|r| r.pos)
            .collect();
        let guarded = guarded_posts(s);
        let hubs: Vec<Vec2> = (look.mine.iter())
            .filter(|m| m.hub(s.kit.economy))
            .map(Mine::at)
            .chain([home])
            .collect();
        let bloodseeps: Vec<Vec2> = (s.world.titan().seeps())
            .filter(|v| v.open)
            .map(|v| v2(v.at))
            .collect();
        let free: Vec<Vec2> = economy
            .nodes()
            .filter(|n| n.resource == Resource::Grub && n.left > LOW)
            .map(|n| v2(n.at))
            .filter(|&p| !look.served.iter().any(|x| x.2 == p))
            .filter(|&p| look.mine.iter().all(|m| m.at().distance(p) > SERVE))
            .filter(|&p| theirs.iter().all(|t| t.distance(p) > SERVE + 6.0))
            .filter(|&p| foes.iter().all(|f| f.distance(p) > 20.0))
            .filter(|&p| !self.shuns(look, p))
            // Nothing is built by a camp not yet cleared.
            .filter(|&p| guarded.iter().all(|g| g.distance(p) > GUARDED))
            .collect();
        // Nor far off, or past a camp: its workers walk there, and the
        // creeps they woke on the way followed them home and killed every
        // worker of the base. With its own seeps running out it has to.
        let safe = |p: Vec2| {
            hubs.iter().any(|&h| {
                h.distance(p) <= EXPAND_REACH
                    && guarded
                        .iter()
                        .all(|&g| segment_distance(g, h, p) > CAMP_WAKES)
            })
        };
        let near: Vec<Vec2> = free.iter().copied().filter(|&p| safe(p)).collect();
        let free = if near.is_empty() && running_out(look) {
            free
        } else {
            near
        };
        free.iter()
            .map(|&p| {
                let cluster: Vec<Vec2> = free
                    .iter()
                    .copied()
                    .filter(|q| q.distance(p) <= 12.0)
                    .collect();
                let mid = cluster.iter().copied().sum::<Vec2>() / cluster.len() as f32;
                // A Bloodseep, gathered twice as fast and full, is worth
                // five seeps.
                let rich = cluster.iter().filter(|q| bloodseeps.contains(q)).count();
                let worth = (cluster.len() + 4 * rich) as f32;
                (p, mid, home.distance(mid) - 25.0 * worth)
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            // A tuner goes by a seep, to tune it; a hall in the middle.
            .map(|(p, mid, _)| match s.kit.economy {
                EconomyStyle::Tuned => p,
                _ => mid,
            })
    }

    /// Tier up when the economy and army can stand the wait.
    pub(super) fn tier_up(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        if look.tier >= 3 || look.mine.iter().any(|m| m.view.upgrading.is_some()) {
            return;
        }
        let production = look
            .mine
            .iter()
            .any(|m| m.finished() && trains_fighters(s, m.view.building));
        let workers = working(s, look);
        let army = s.kit.supply_of(look.army.iter().copied());
        // In a Siege either side keeps a few workers only (the war chest
        // pays), so their count holds nothing back: its kit and best regiments need
        // the tiers (the Clans' siege kit is all tier 2).
        let siege = siegework::side(s).is_some();
        let ready = production
            && (siege
                || workers >= 12 + 6 * usize::from(look.tier.saturating_sub(1))
                || self.staffed(s))
            && army >= 8.0 * f32::from(look.tier);
        if !ready {
            return;
        }
        let Some(main) = look
            .mine
            .iter()
            .find(|m| m.stats.role == Role::Main && m.finished())
        else {
            return;
        };
        let Some(to) = s.kit.upgrade_of(main.view.building) else {
            return;
        };
        let bank = s.world.bank(s.party);
        let cost = (to.stats.cost_grub, to.stats.cost_marrow);
        if bank.is_some_and(|bank| self.must_wait(s, bank, cost, true)) {
            return;
        }
        if s.world.can_upgrade(s.party, main.view.handle).is_err() {
            if self.ledger.saving == (0, 0) {
                self.ledger.saving = (
                    u32::from(to.stats.cost_grub),
                    u32::from(to.stats.cost_marrow),
                );
            }
            return;
        }
        if !self.is_busy(main.view.handle) {
            self.order_upgrade(s, clicks, main.view.handle);
        }
    }

    /// Order a building up a level and mark it busy.
    pub(super) fn order_upgrade(&mut self, s: &Sense, clicks: &mut Clicks, h: StructureHandle) {
        if clicks.give(s.now, Command::Upgrade { structure: h }) {
            self.busy.push((h, None, s.now));
        }
    }
}
