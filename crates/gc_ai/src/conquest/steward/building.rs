//! Putting buildings up: what is wanted next, where it goes, and the lanes
//! kept open between them.

use gc_sim::economy::SUPPLY_LIMIT;
use gc_sim::structures::{LINE, Role, StructureHandle, TowerShot, VEINS};
use gc_sim::{BuildingId, Command, Resource};
use glam::Vec2;

use crate::conquest::kit::{EconomyStyle, KitBuilding};
use crate::conquest::steward::training::{class_of, is_breaker, trains_fighters};
use crate::conquest::steward::workers::{Mine, free_bloodseep, working};
use crate::conquest::steward::{
    GUARDED, LAY_TICKS, LOW, Lay, Look, PER_BREAKER, SERVE, Steward, gap, siegework,
};
use crate::conquest::strategy::Fortify;
use crate::conquest::{Sense, guarded_posts, placing, spymaster};
use crate::cost::{Planner, timed};
use crate::orders::Hands as Clicks;
use crate::perception::v2;

/// The fewest workers that count as all its level keeps: fewer is a base
/// that has yet to grow, or lost its workers.
const STAFFED_LEAST: u16 = 8;

/// How far from the main building's middle a Pustule may go to carry the
/// veins on towards a seep: inside the Hive's own veins, so it links.
const RELAY_REACH: f32 = 16.0;

/// Where a fortifying mind puts its bolt tower: this many tiles from home
/// on the way the enemy comes, inside its front wall (8 to 12 out).
const BOLT_OUT: f32 = 5.0;

/// Where it puts its blast tower: this many tiles from home away from the
/// enemy, more than a blast's least reach from the front wall.
const BLAST_BACK: f32 = 4.0;

/// Grub it has in hand beyond a blast tower's price before it puts one up.
const WORKS_SPARE: u32 = 250;

impl Steward {
    /// A building going up with nobody building it gets the nearest
    /// worker. One growing on its own (a Brood building that used up its
    /// Gnawer) needs nobody.
    pub(super) fn finish_buildings(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        // A wall goes up tile by tile under one builder: one more worker
        // at most for a line's unfinished tiles, however many there are.
        let is_line = |h: StructureHandle| {
            look.mine
                .iter()
                .any(|m| m.view.handle == h && m.stats.flags & LINE != 0)
        };
        let besieger = siegework::side(s) == Some(true);
        let mut line_manned = self.busy.iter().any(|b| is_line(b.0))
            || look
                .workers
                .iter()
                .any(|w| s.world.building_target(w.handle).is_some_and(is_line));
        // A siege ramp's builders are sent from its foot (see
        // `Steward::build_ramps`).
        for m in look
            .mine
            .iter()
            .filter(|m| !m.finished() && !m.view.growing && !m.stats.is_ramp())
        {
            let line = m.stats.flags & LINE != 0;
            if self.is_busy(m.view.handle) || (line && line_manned) {
                continue;
            }
            let building = look
                .workers
                .iter()
                .any(|w| s.world.building_target(w.handle) == Some(m.view.handle));
            if building
                || besieger && siegework::under_towers(s, m.at())
                || self.raided(s, m.at())
                || !besieger && !line && self.deadly(look, m.at())
            {
                continue;
            }
            let Some(w) = self.builder(s, look, m.at()) else {
                return;
            };
            if clicks.give(
                s.now,
                Command::Construct {
                    regiment: w,
                    structure: m.view.handle,
                },
            ) {
                self.sent.push((w, s.now));
                self.busy.push((m.view.handle, None, s.now));
                line_manned |= line;
            }
        }
    }

    /// Whatever it most wants to lay next, if anything: housing before
    /// supply runs out, a first production building, an expansion, more
    /// production.
    pub(super) fn build(
        &mut self,
        s: &Sense,
        clicks: &mut Clicks,
        look: &Look,
        rally: Option<Vec2>,
        front: Option<Vec2>,
    ) {
        if !self.laying.is_empty() || s.now < self.next_lay {
            return;
        }
        let Some(bank) = s.world.bank(s.party) else {
            return;
        };
        if s.kit.economy == EconomyStyle::Tuned
            && let Some(b) = s.kit.housing()
        {
            self.find_corner(s, look, b);
        }
        // A besieger's forward camp (see `siegework`).
        let forward = self.forward_camp(s, look, rally);
        let rising_supply: u32 = look
            .mine
            .iter()
            .filter(|m| !m.finished())
            .map(|m| u32::from(m.stats.supply))
            .sum();
        let producers: Vec<&Mine> = look
            .mine
            .iter()
            .filter(|m| trains_fighters(s, m.view.building))
            .collect();
        let production = producers
            .iter()
            .filter(|m| m.stats.role != Role::Main)
            .count();
        self.ledger.producers = producers.len() as u8;
        let headroom = 4 + 3 * producers.len() as u32 + self.company_supply(s);
        let cap = bank.supply_cap + rising_supply;
        let workers = working(s, look);
        let marrow = self.wants_marrow(s, look);
        // Housing raises no supply in a Siege.
        let housing = || {
            (s.world.siege_view().is_none()
                && cap < SUPPLY_LIMIT
                && cap < bank.supply_used + headroom)
                .then(|| s.kit.housing())
                .flatten()
                .map(|b| (b, self.housing_spot(s, look, b)))
        };
        // The Choir: a tuner by each node near its buildings not yet tuned,
        // Grub first, Marrow once it wants it; past two tuned nodes, only
        // once it has somewhere to train an army.
        let tune = || {
            if s.kit.economy != EconomyStyle::Tuned || (production == 0 && look.served.len() >= 2) {
                return None;
            }
            [Resource::Grub, Resource::Marrow]
                .into_iter()
                .filter(|&r| r == Resource::Grub || marrow)
                .find_map(|r| Some((s.kit.tuner(r)?, self.tune_site(s, look, r)?)))
        };
        // The Brood: another Hatchery Pit when larvae run short and Grub
        // piles up, one per tier.
        let hatch = || {
            let b = s.kit.hatchery()?;
            let pits = look.mine.iter().filter(|m| m.view.building == b.id).count();
            (s.kit.economy == EconomyStyle::Veins
                && bank.larvae == 0
                && bank.grub >= 2 * u32::from(b.stats.cost_grub) + 200
                && pits < usize::from(look.tier.max(1)))
            .then(|| (b, self.inner_spot(look)))
        };
        let first = || {
            (production == 0 && workers >= usize::from(s.plan.early.workers_first))
                .then(|| self.production_type(s, look))
                .flatten()
                .map(|b| (b, self.inner_spot(look)))
        };
        // The Choir's chords, once it can train: they charge the Resonance
        // its powers cost.
        let sing = || {
            (s.plan.chords && production > 0 && !Steward::sings(s, look))
                .then(|| s.kit.housing())
                .flatten()
                .zip(self.corner)
        };
        // The towers by the hall: its opening's, and its level's.
        let tower = || {
            if s.now < self.next_tower {
                return None;
            }
            let towers = look
                .mine
                .iter()
                .filter(|m| m.stats.role == Role::Defence)
                .count();
            if towers >= usize::from(s.plan.early.towers.max(s.plan.fortifies.towers(s.now))) {
                return None;
            }
            // Against riders or monsters, a bolt tower if it can.
            let bolt = spymaster::heavy_foes(s)
                .then(|| s.kit.tower_of(look.tier, TowerShot::Bolt))
                .flatten();
            Some((
                bolt.or_else(|| s.kit.tower(look.tier))?,
                self.inner_spot(look),
            ))
        };
        // A mind that fortifies in full, once its front wall is drawn, puts
        // up a bolt tower on the way the enemy comes once it has seen riders
        // or monsters, and from tier 2
        // a blast tower behind its hall, out of the way of the fighting at
        // its wall (a blast can't come down close).
        let works = || {
            if s.plan.fortifies != Fortify::Full || self.arming || !self.engineer.walled(s.now) {
                return None;
            }
            let home = self.home?;
            let toward = (super::super::nearest_other_start(s, home)? - home).try_normalize()?;
            let have = |shot: TowerShot| {
                look.mine
                    .iter()
                    .any(|m| m.stats.attack.is_some_and(|a| a.shot == shot))
            };
            // Neither is worth holding the rest of the build back to save
            // for: each waits until there is Grub for it.
            if spymaster::heavy_foes(s) && !have(TowerShot::Bolt) {
                let b = s.kit.tower_of(look.tier, TowerShot::Bolt)?;
                return (bank.grub >= u32::from(b.stats.cost_grub))
                    .then_some((b, home + toward * BOLT_OUT));
            }
            if look.tier < 2 || have(TowerShot::Blast) {
                return None;
            }
            let b = s.kit.tower_of(look.tier, TowerShot::Blast)?;
            (bank.grub >= u32::from(b.stats.cost_grub) + WORKS_SPARE)
                .then_some((b, home - toward * BLAST_BACK))
        };
        let expand = || {
            let b = match s.kit.economy {
                EconomyStyle::Tuned => s.kit.tuner(Resource::Grub),
                _ => s.kit.expansion(),
            }?;
            if !self.time_to_expand(s, look) {
                return None;
            }
            // With nowhere to put it, no saving up for it either.
            Some((b, self.expansion_site(s, look, self.home?)?))
        };
        // The opening's production buildings after the first go up
        // whatever the workers, and while it is arming.
        let opening_more = production > 0 && production < usize::from(s.plan.early.producers);
        let grown = !self.arming
            && production < usize::from(s.plan.producers_per_tier) * usize::from(look.tier.max(1))
            && (workers >= 8 + 6 * production || self.staffed(s));
        // In a Siege, production enough to spend the war chest on.
        let siege = siegework::side(s).is_some();
        let want_more = if siege {
            production < siegework::producers(bank.grub)
        } else {
            opening_more || grown
        };
        let more = || {
            (!siege)
                .then(|| self.missing_type(s, look))
                .flatten()
                .or_else(|| want_more.then(|| self.production_type(s, look)).flatten())
                .map(|b| (b, self.inner_spot(look)))
        };
        // A Siege's supply comes from holdings, not housing, and it can't
        // expand: production, and what the army needs beside it.
        let wanted: Option<(&KitBuilding, Vec2)> = if siege {
            // Its camp by the front comes before a sixth place to train at
            // home.
            (production < siegework::PRODUCERS)
                .then(more)
                .flatten()
                .or(forward.map(|(b, near, _)| (b, near)))
                .or_else(more)
                .or_else(hatch)
                .or_else(|| self.chamber(s, look))
                .or_else(|| self.hero_hall(s, look))
                .or_else(|| self.study_hall(s, look))
        } else {
            housing()
                // An open Bloodseep nobody holds comes before the rest.
                .or_else(|| free_bloodseep(s, look).then(expand).flatten())
                .or_else(tune)
                .or_else(|| self.waystation(s, look))
                .or_else(first)
                .or_else(sing)
                .or_else(tower)
                .or_else(works)
                .or_else(hatch)
                .or_else(|| self.chamber(s, look))
                .or_else(|| self.hero_hall(s, look))
                .or_else(|| self.study_hall(s, look))
                .or_else(|| self.reliquary(s, look, rally, front))
                .or_else(expand)
                .or_else(more)
        };
        let Some((b, near)) = wanted else { return };
        // Housing doesn't wait for a company to hire, which takes supply,
        // nor somewhere to train.
        let waits = production > 0 && s.kit.housing().is_none_or(|h| h.id != b.id);
        let cost = (b.stats.cost_grub, b.stats.cost_marrow);
        if self.must_wait(s, bank, cost, waits) {
            return;
        }
        // A forward camp's building that can't go up is left a while, so
        // the rest of the build isn't held up behind it.
        let forward = forward.filter(|&(fb, fnear, _)| (fb.id, fnear) == (b.id, near));
        // Nor behind a tower.
        let give_up = |st: &mut Steward| {
            if forward.is_some() {
                st.next_forward = s.now + 10 * LAY_TICKS;
            } else if b.stats.role == Role::Defence {
                st.next_tower = s.now + 10 * LAY_TICKS;
            }
        };
        if s.world.may_lay(s.party, b.id).is_err() {
            // (Housing it lays while it saves for a company: for both.)
            let hire = self.hire_price(s).unwrap_or_default();
            self.ledger.saving = (hire.0.max(cost.0.into()), hire.1.max(cost.1.into()));
            if forward.is_some() {
                give_up(self);
            }
            return;
        }
        let tile = timed(Planner::Placing, || {
            placing::spot_for(s.world, s.party, b.id, &b.stats, near, &self.lanes(s, look))
        });
        let mid = tile.map(|t| {
            let size = Vec2::new(f32::from(b.stats.width), f32::from(b.stats.depth));
            Vec2::new(t.0 as f32, t.1 as f32) + size / 2.0
        });
        if self.corner == Some(near) && !self.corner_holds(s, look, b, mid) {
            return;
        }
        let Some((tile, foot_mid)) = tile.zip(mid) else {
            // Nowhere fits: look again in a while, not every think.
            self.next_lay = s.now + LAY_TICKS;
            give_up(self);
            return;
        };
        // A tuner too far from the node it was put up for would tune
        // nothing: give that node up.
        if let Some((r, tiles)) = b.stats.tunes
            && let Some(n) = self.node_at(s, r, near)
            && gap(tile, (b.stats.width, b.stats.depth), near) > f32::from(tiles)
        {
            self.untunable.push(n);
            return;
        }
        // A forward camp's building must stand by its holding, out of reach
        // of the enemy's towers.
        if forward.is_some_and(|(_, _, (camp, reach))| {
            foot_mid.distance(camp) > reach || siegework::under_towers(s, foot_mid)
        }) {
            give_up(self);
            return;
        }
        if self.raided(s, foot_mid) {
            self.next_lay = s.now + LAY_TICKS;
            give_up(self);
            return;
        }
        let Some(w) = self.builder(s, look, foot_mid) else {
            return;
        };
        let order = Command::Build {
            regiment: w,
            building: b.id,
            tile: (tile.0 as i16, tile.1 as i16),
            turn: 0,
        };
        if clicks.give(s.now, order) {
            self.sent.push((w, s.now));
            self.laying.push(Lay {
                building: b.id,
                tile,
                since: s.now,
            });
            // (What it lays may link: it looks for a corner anew.)
            (self.corner, self.next_corner) = (None, s.now);
        }
    }

    /// Where to put housing: for the Brood, a Pustule carrying the veins
    /// towards the nearest seep they don't reach; for the Choir, a
    /// Resonator by a seep it doesn't tune yet, or where it makes the best
    /// chord with those it has; else at home.
    fn housing_spot(&self, s: &Sense, look: &Look, b: &KitBuilding) -> Vec2 {
        let home = self.home.unwrap_or(Vec2::ZERO);
        let site = match s.kit.economy {
            EconomyStyle::Tuned => {
                let tune = || (b.stats.tunes).and_then(|(r, _)| self.tune_site(s, look, r));
                let sing = || self.corner;
                // The chords that charge its Resonance come before another
                // seep: without them it has no powers.
                if Steward::sings(s, look) {
                    tune().or_else(sing)
                } else {
                    sing().or_else(tune)
                }
            }
            EconomyStyle::Veins if b.stats.flags & VEINS != 0 => s.world.economy().and_then(|e| {
                e.nodes()
                    .filter(|n| n.resource == Resource::Grub && n.left > LOW)
                    .filter(|n| !s.world.on_veins(s.party, n.at))
                    .map(|n| v2(n.at))
                    .filter(|p| p.distance(home) <= RELAY_REACH + 10.0)
                    .min_by(|a, b| a.distance(home).total_cmp(&b.distance(home)))
                    .map(|p| {
                        let d = p.distance(home);
                        home + (p - home) / d.max(1.0) * (d - 4.0).clamp(0.0, RELAY_REACH)
                    })
            }),
            _ => None,
        };
        site.unwrap_or_else(|| self.inner_spot(look))
    }

    /// The Choir's next node of `r` to tune: the nearest to home of those
    /// near its buildings that no tuner works and none of its tuners going
    /// up reaches (a tuner works one node, so a finished one in reach may
    /// already have its own).
    fn tune_site(&self, s: &Sense, look: &Look, r: Resource) -> Option<Vec2> {
        let home = self.home?;
        let economy = s.world.economy()?;
        let guarded = guarded_posts(s);
        let free: Vec<Vec2> = economy
            .nodes()
            .filter(|n| n.resource == r && n.left > LOW / 2)
            .filter(|n| guarded.iter().all(|g| g.distance(v2(n.at)) > GUARDED))
            .filter(|n| !self.untunable.contains(&n.index) && n.tuner.is_none())
            .map(|n| v2(n.at))
            .collect();
        // A tuner going up will work one node, the nearest free one it
        // reaches.
        let claimed: Vec<Vec2> = (look.mine.iter().filter(|m| !m.finished()))
            .filter_map(|m| {
                (free.iter().copied())
                    .filter(|&p| m.reaches(r, p))
                    .min_by(|a, b| a.distance(m.at()).total_cmp(&b.distance(m.at())))
            })
            .collect();
        free.into_iter()
            .filter(|p| !claimed.contains(p))
            .filter(|&p| look.mine.iter().any(|m| m.at().distance(p) <= SERVE))
            .filter(|&p| !self.shuns(look, p))
            .min_by(|a, b| a.distance(home).total_cmp(&b.distance(home)))
    }

    /// The node of `r` at `p`, if one is there.
    fn node_at(&self, s: &Sense, r: Resource, p: Vec2) -> Option<u16> {
        s.world
            .economy()?
            .nodes()
            .find(|n| n.resource == r && v2(n.at).distance(p) < 0.5)
            .map(|n| n.index)
    }

    /// Lanes kept free of buildings: from each hall to the nodes it serves,
    /// and where its walls are still to go up.
    pub(super) fn lanes(&self, s: &Sense, look: &Look) -> Vec<(Vec2, Vec2)> {
        let mut lanes = self.work_lanes(s, look);
        // And off the walls it has still to draw, and its gate's way.
        lanes.extend(self.engineer.keep_clear());
        lanes
    }

    /// The lanes from each hall to the nodes it serves.
    pub(super) fn work_lanes(&self, s: &Sense, look: &Look) -> Vec<(Vec2, Vec2)> {
        let mut lanes = Vec::new();
        for m in look.mine.iter().filter(|m| m.hub(s.kit.economy)) {
            for n in &look.served {
                if m.at().distance(n.2) <= SERVE {
                    lanes.push((m.at(), n.2));
                }
            }
        }
        lanes
    }

    /// Where to put a building at home: behind the main building, away
    /// from its seeps and veins.
    pub(super) fn inner_spot(&self, look: &Look) -> Vec2 {
        let home = self.home.unwrap_or(Vec2::ZERO);
        let near: Vec<Vec2> = look
            .served
            .iter()
            .map(|n| n.2)
            .filter(|p| p.distance(home) <= SERVE)
            .collect();
        if near.is_empty() {
            return home + Vec2::new(0.0, 8.0);
        }
        let mid = near.iter().copied().sum::<Vec2>() / near.len() as f32;
        home - (mid - home).normalize_or(Vec2::Y) * 8.0
    }

    /// The production building to add: one that trains fighters it can't
    /// train yet, else the one that trains the most.
    pub(super) fn production_type<'k>(
        &self,
        s: &Sense<'k>,
        look: &Look,
    ) -> Option<&'k KitBuilding> {
        let can =
            |b: &KitBuilding| b.stats.tier <= look.tier.max(1) && b.stats.upgrades_from.is_none();
        let have = |id: BuildingId| look.mine.iter().any(|m| m.view.building == id);
        // (A workshop that trains only breakers comes once the army is big
        // enough to want one: see `train_army`.)
        let wants_breakers = look.army.len() >= 2 * PER_BREAKER;
        let fighters = |b: &KitBuilding| {
            s.kit
                .trained_at(s.world, b.id)
                .filter(|u| u.fighter && u.unit.tier <= look.tier.max(1))
                .filter(|u| wants_breakers || !is_breaker(u))
                .count()
        };
        let options = s
            .kit
            .buildings
            .iter()
            .filter(|b| b.stats.role == Role::Production && can(b))
            .filter(|b| fighters(b) > 0);
        options
            .clone()
            .filter(|b| !have(b.id))
            .max_by_key(|b| (fighters(b), std::cmp::Reverse(b.stats.cost_grub)))
            .or_else(|| options.max_by_key(|b| (fighters(b), std::cmp::Reverse(b.stats.cost_grub))))
    }

    /// A kind of barracks it could put up now that trains a class of soldier
    /// its own barracks don't. (The Concord's Ossuary trains only pikes:
    /// until its second barracks its army was all pikes.)
    fn missing_type<'k>(&self, s: &Sense<'k>, look: &Look) -> Option<&'k KitBuilding> {
        let classes = |b: BuildingId| {
            let mut has = [false; 3];
            for u in s.kit.trained_at(s.world, b) {
                if u.fighter
                    && u.unit.tier <= 1
                    && !is_breaker(u)
                    && let Some(k) = class_of(s, u.id)
                {
                    has[k] = true;
                }
            }
            has
        };
        let mut has = [false; 3];
        for m in (look.mine.iter()).filter(|m| m.stats.role == Role::Production) {
            let c = classes(m.view.building);
            has = std::array::from_fn(|k| has[k] || c[k]);
        }
        if has == [false; 3] || has == [true; 3] {
            return None;
        }
        (s.kit.buildings.iter())
            .filter(|b| b.stats.role == Role::Production && b.stats.tier <= 1)
            .filter(|b| b.stats.upgrades_from.is_none())
            .find(|b| (classes(b.id).iter().zip(has)).any(|(&new, old)| new && !old))
    }

    /// Whether it has all the workers its level keeps at the seeps it
    /// works. That is under a dozen on one base, which must not hold back
    /// its tier for good where there is nowhere to expand to. (Not while its
    /// opening keeps the workers few to attack early.)
    pub(super) fn staffed(&self, s: &Sense) -> bool {
        matches!(s.kit.economy, EconomyStyle::Shared | EconomyStyle::Veins)
            && s.plan.early.worker_cap.is_none()
            && self.ledger.workers >= self.ledger.want_workers.max(STAFFED_LEAST)
    }

    /// A mind that fortifies in full raises its towers to level 2 once
    /// it is at tier 2 and has Grub and Marrow to spare, one at a time and
    /// never while its hall is going up a tier (docs/26 stage 5).
    pub(super) fn raise_towers(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        if s.plan.fortifies != Fortify::Full || self.arming || look.tier < 2 {
            return;
        }
        // Nothing upgrading, nor ordered up and not yet started (an order
        // on a finished building is an upgrade), and nothing saved for.
        let ordered = |h| (self.busy.iter()).any(|&(b, worker, _)| b == h && worker.is_none());
        if self.ledger.saving != (0, 0)
            || (look.mine.iter())
                .any(|m| m.view.upgrading.is_some() || m.finished() && ordered(m.view.handle))
        {
            return;
        }
        let Some(bank) = s.world.bank(s.party) else {
            return;
        };
        let tower = look.mine.iter().find_map(|m| {
            if m.stats.role != Role::Defence || !m.finished() || self.is_busy(m.view.handle) {
                return None;
            }
            // An unpowered tower can't shoot, raised or not.
            if s.world.powered(m.view.handle) == Some(false) {
                return None;
            }
            let to = s.kit.upgrade_of(m.view.building)?;
            let rich = bank.grub >= u32::from(to.stats.cost_grub) + WORKS_SPARE
                && bank.marrow >= u32::from(to.stats.cost_marrow) * 2;
            (rich && s.world.can_upgrade(s.party, m.view.handle).is_ok()).then_some(m.view.handle)
        });
        if let Some(h) = tower {
            self.order_upgrade(s, clicks, h);
        }
    }
}
