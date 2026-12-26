//! One step of the match, every system in its order.

use gc_fixed::Fx;

use crate::{
    PlayerCommand, TICKS_PER_SECOND, TickStats, World, bodies, bridges, fieldworks, hamlets,
    morale, ramps, titan, towns, traps, verdict,
};

impl World {
    /// Advance the world by one tick, applying this turn's commands.
    ///
    /// `commands` must already be in canonical order (the host's turn bundle
    /// order). The same world plus the same commands always yields the same
    /// world, bit for bit, on every platform.
    pub fn tick(&mut self, commands: &[PlayerCommand]) -> TickStats {
        let mut stats = TickStats::default();
        // Summoned regiments whose time is up are gone before anything else
        // happens (not told as losses, like a removed regiment).
        let conquest = &mut self.conquest;
        self.regiments.expire_summons(|i| {
            if let Some(c) = conquest {
                c.stop_work(i);
            }
        });
        self.steering.prune(&self.regiments);
        for pc in commands {
            if self.apply(pc) {
                if let Some(h) = pc.command.sets_to_work() {
                    self.regiments.fresh(h, None);
                }
                // A hero given another order forgets the cast it walked to.
                if let Some(h) = pc.command.redirects() {
                    self.call_off_cast(h);
                }
                // ... and one steered by hand is let go of by any ordinary
                // order, which would otherwise be erased for two seconds.
                if let Some(h) = pc.command.releases_steering() {
                    self.release_steering(h);
                }
                stats.commands_applied += 1;
            } else {
                stats.commands_rejected += 1;
            }
        }
        // Regiments on the walls given other orders come down first.
        if let Some(c) = &mut self.conquest {
            c.release_held(&mut self.regiments, &self.units, &self.nav);
        }
        if !self.deploying() {
            self.advance_orders();
        }
        self.events.clear();
        // The sky moves on even while the armies deploy.
        // The spells under way at the start count as begun on the first tick.
        let begun = if self.tick == 0 { 0 } else { self.sky.begun() };
        if self.sky.tick(self.tick) {
            self.set_air();
        }
        // The ground's wetness moves once a second.
        let mut exposed_turn = None;
        let mut frozen_turn = None;
        if self.tick.is_multiple_of(TICKS_PER_SECOND) {
            self.terrain.soak(self.sky.wet());
            exposed_turn = self.rivers();
            frozen_turn = self.seasons();
        }
        // After the seasons, so a storm on the first tick of spring finds
        // the water thawed.
        self.flash(begun, exposed_turn, frozen_turn);
        // Time stands still while the armies deploy.
        if self.deploying() {
            self.judge.deploying();
            self.tick += 1;
            return stats;
        }
        // A rehearsal has nobody to tell.
        if !self.scratch {
            self.events.before(&self.regiments);
        }
        self.regiments.mark_positions();
        self.combat.before_move(
            &mut self.regiments,
            &self.units,
            &self.stances,
            &self.terrain,
            &self.vision,
            &self.nav,
            &self.brigades,
            self.conquest.as_ref(),
            &self.steering,
            self.tick,
        );
        // What each steered hero does this tick, now its fight is found.
        self.steering
            .drive_all(&mut self.regiments, &self.units, &self.stances, self.tick);
        self.combat.push_lines(
            &mut self.regiments,
            &self.stances,
            &self.terrain,
            &self.units,
            &self.nav,
            self.map_tiles,
        );
        self.brigades.step(
            &mut self.regiments,
            &self.units,
            &mut self.nav,
            &self.terrain,
            self.tick,
        );
        self.nav.plan(&mut self.regiments, &self.units, self.tick);
        self.combat.mark_holders(&self.regiments, &self.nav);
        self.filing.tell_off(
            &self.regiments,
            &self.units,
            &self.stances,
            &self.vision,
            &self.nav,
        );
        self.regiments.step_movement(
            &mut self.nav,
            &self.terrain,
            &self.combat,
            &self.units,
            &self.stances,
            &self.steering,
            &self.filing,
            self.tick,
        );
        // Men near a fight are pushed off their slots before melee picks
        // who strikes whom (docs/28, stage 7).
        bodies::step(
            &mut self.regiments,
            &self.units,
            &self.combat,
            &self.stances,
            self.tick,
            &mut self.body_scratch,
        );
        self.burn();
        let struck = (self.flood.rivers).strike(&mut self.regiments, &self.units, &self.terrain);
        if struck != 0 && !self.scratch {
            self.events.debris_struck(struck);
        }
        if self.tick.is_multiple_of(TICKS_PER_SECOND) {
            self.sweep_fords();
            self.wade_out();
        }
        self.combat.after_move(
            &mut self.regiments,
            &self.units,
            &self.stances,
            &self.terrain,
            &self.vision,
            &self.nav,
            &mut self.steering,
            self.tick,
            &mut self.combat_rng,
        );
        self.steering.prune(&self.regiments);
        self.terrain.settle_rubble();
        // Heroes cast: before the towers and the tick's dead are counted.
        self.abilities();
        if let Some(conquest) = &mut self.conquest {
            conquest.towers(
                &mut self.combat,
                &mut self.regiments,
                &self.units,
                &self.nav,
                &self.stances,
                &self.terrain,
                &self.vision,
                self.tick,
            );
            conquest.drops(
                &mut self.combat,
                &self.regiments,
                &self.units,
                &self.stances,
                &self.vision,
                self.tick,
            );
            // Burning ground sets the growth under it alight.
            for (x, y) in conquest.structures.kindle.drain(..) {
                self.fires.kindle(&self.terrain, x, y);
            }
            conquest.update(
                &mut self.regiments,
                &self.units,
                &mut self.nav,
                &self.stances,
                self.judge.throne().map_or(0, verdict::Throne::out_mask),
                self.sky.air(),
                &self.steering,
                &self.terrain,
                self.tick,
            );
            if self.tick.is_multiple_of(towns::SURVEY_TICKS) {
                (conquest.structures).survey_towns(&self.nav, &self.terrain, &mut self.regiments);
                self.events.towns(&conquest.structures.towns.changed);
            }
            self.regiments.open_cocoons(&self.units);
            if self.tick.is_multiple_of(TICKS_PER_SECOND) {
                towns::mend_in_towns(&conquest.structures.towns, &mut self.regiments, &self.units);
                conquest.reinforce(&mut self.regiments, &self.units);
                conquest.crumble(&mut self.regiments, &self.units);
                if self.flood.rivers.floodplain_shut() {
                    (conquest.structures).drown(&self.flood.rivers, &mut self.nav, &self.regiments);
                }
            }
            for foot in conquest.structures.rubble.drain(..) {
                self.terrain.spread_rubble(foot);
            }
            // What the debris and the water did to the bridges this tick
            // (docs/39-water-engine.md, section 4), told after the update
            // so a tile brought down is in its fallen.
            for (slot, per) in self.flood.rivers.blows().drain(..) {
                (conquest.structures).batter(slot, per, &mut self.nav, &self.regiments);
            }
            // A tile that fell over the river lets its jam go and floats
            // on as a wreck.
            for [x, y, _, _] in conquest.structures.sunk.drain(..) {
                (self.flood.rivers).bridge_fell(&self.terrain, x, y, self.tick);
            }
            bridges::settle_decks(
                &mut conquest.structures.decks,
                &mut self.nav,
                &mut self.terrain,
                &mut self.brigades,
                &mut self.regiments,
                &self.units,
            );
            let mut ramped = core::mem::take(&mut conquest.structures.ramps);
            ramps::settle_ramps(
                &mut ramped,
                &conquest.structures,
                &mut self.nav,
                &mut self.brigades,
                &mut self.regiments,
                &self.units,
            );
            conquest.structures.ramps = ramped;
            fieldworks::stakes_bite(
                &mut conquest.structures,
                &mut self.regiments,
                &self.units,
                &self.terrain,
                &mut self.nav,
            );
            conquest.tend_planting(
                &mut self.regiments,
                &self.units,
                &mut self.nav,
                &self.terrain,
            );
            traps::spring(
                &mut conquest.structures,
                &mut self.regiments,
                &self.units,
                &mut self.nav,
                &self.combat,
                &self.stances,
            );
            // A burrow nest's regiment looks about it from where it stands.
            for h in conquest.structures.sprung.iter().filter_map(|s| s.raised) {
                self.vision.start(
                    &self.regiments,
                    &self.units,
                    &self.terrain,
                    h.index as usize,
                );
            }
            fieldworks::settle_field(&mut conquest.structures.field, &mut self.terrain);
            self.clear_land();
            if let Some(c) = &mut self.conquest {
                c.tend_plans(&mut self.nav, &mut self.regiments, &self.terrain);
            }
        }
        // Once the towers and the traps have killed too.
        self.tricks();
        if self.conquest.is_some() {
            // The tick's dead lie down and pay their Tithe, before the
            // count is cleared, and before a regiment trained now can take
            // the slot of one wiped out (which clears its count).
            if let Some(c) = &mut self.conquest {
                c.tithe
                    .collect(&c.meters, &c.structures, &self.regiments, self.tick);
            }
            (self.heroes).earn(
                &mut self.regiments,
                &self.units,
                &self.roster,
                &self.stances,
            );
            self.plant_fallen();
            self.tricks_late();
            self.abilities_late();
            self.tend_camps();
            self.tend_hamlets();
            self.tend_sites();
            self.tend_companies();
            self.tend_titan();
            self.tend_shrines();
            self.tend_council();
            self.tend_siege();
            self.tend_standards();
            if !self.gut_fog.banks.is_empty() && self.tick.is_multiple_of(TICKS_PER_SECOND) {
                self.gut_fog.tend(self.tick);
                self.vision.drift(self.gut_fog.banks.iter().map(|b| b.at));
            }
            if let Some(c) = &self.conquest
                && !self.scratch
            {
                for &(owner, item) in &c.research.done {
                    self.events.researched(owner, item);
                }
            }
            self.raise_trained();
        } else if !self.heroes.is_empty() {
            // A Field Battle's heroes level as they fight, and cast.
            (self.heroes).earn(
                &mut self.regiments,
                &self.units,
                &self.roster,
                &self.stances,
            );
            self.abilities_late();
        }
        // What powers left on regiments wears off in any world, a copy of
        // one for a forecast too.
        self.regiments.wear_powers();
        self.regiments.wear_orders();
        // Generals and heroes mark the regiments they lead afresh.
        self.regiments.led.fill(false);
        if let Some(generals) = &mut self.generals {
            generals.update(
                &mut self.regiments,
                &self.combat,
                &self.units,
                &self.stances,
                &self.vision,
                &self.heroes,
                self.tick,
            );
        }
        (self.heroes).update(
            &mut self.regiments,
            &self.combat,
            &self.units,
            &self.roster,
            &self.stances,
            self.generals.as_ref(),
        );
        morale::update(
            &mut self.regiments,
            &self.combat,
            &self.units,
            &self.stances,
            &self.vision,
            self.tick,
            self.map_tiles,
            |regs, i| match &self.conquest {
                Some(c) => c.home_of(regs, i),
                None => self.deploy.home_of(regs, i),
            },
        );
        self.take_prisoners();
        self.tend_prisoners();
        if let Some(c) = &mut self.conquest {
            c.see_off_shattered(&mut self.regiments);
            let shrines = self.shrines.held();
            (c.honor).earn(
                &c.meters,
                &c.structures,
                shrines,
                &self.regiments,
                self.tick,
            );
        }
        if let Some(champions) = &mut self.champions {
            champions.update(
                &mut self.regiments,
                &self.units,
                &self.stances,
                &self.vision,
                self.generals.as_ref(),
                self.tick,
            );
        }
        // Once the Titan has begun to wake, everyone sees the ground its
        // beat heals.
        let bared = (self.heart())
            .filter(|h| h.woken() && self.titan.beating(self.tick))
            .map(|h| h.at);
        if !self.hamlets.is_empty()
            || !self.sites.is_empty()
            || !self.shrines.list.is_empty()
            || self.titan.on()
        {
            let rumours = (self.hamlets.services.rumours.iter()).map(|r| (r.owner, r.at));
            let watches = self.sites.watches().chain(self.shrines.watches());
            let far = hamlets::rumour_sight();
            let watched = rumours.chain(watches).map(|(p, at)| (p, at, far));
            let reach = Fx::from_int(titan::HEARTBEAT_TILES);
            let beat = (bared.into_iter())
                .flat_map(|at| verdict::parties(u8::MAX).map(move |p| (p, at, reach)));
            self.vision.hear(beat.chain(watched));
        }
        self.vision.update(
            &mut self.regiments,
            &self.combat,
            &self.units,
            &self.stances,
            &self.terrain,
            &self.fires,
            self.conquest.as_mut().map(|c| &mut c.structures),
            self.tick,
        );
        if !self.scratch {
            let (consumed, left) = self.conquest.as_ref().map_or((&[][..], &[][..]), |c| {
                (&c.structures.consumed[..], &c.left[..])
            });
            self.events.after(
                &self.regiments,
                &self.combat,
                self.vision.ambushes(),
                consumed,
                left,
                &self.prisoners.gone,
            );
            if let Some(conquest) = &self.conquest {
                let s = &conquest.structures;
                self.events.fallen(
                    &s.tolled, &s.struck, &s.twisted, &s.sprung, &s.fallen, &s.seized,
                );
            }
        }
        self.tick += 1;
        self.judge
            .update(&self.regiments, &self.stances, &self.vision, self.tick);
        self.judge_conquest();
        (self.judge).update_surrender(&self.regiments, &self.stances, self.tick);
        stats
    }

    /// Conquest's once-a-second look (see [`verdict`]): who still has a
    /// main building, who is at the Heart, and who is out.
    fn judge_conquest(&mut self) {
        let Some(c) = &mut self.conquest else {
            return;
        };
        let battle = self.deploy.battle_ticks(self.tick);
        let out = self.judge.update_conquest(
            &self.regiments,
            || c.structures.mains(),
            &self.stances,
            self.tick,
            battle,
        );
        if out != 0 {
            self.prisoners.forget_owners(out);
            c.eliminate(out, &mut self.regiments, &mut self.nav);
            self.stances.take_back_from(out);
        }
    }
}
