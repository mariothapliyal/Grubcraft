//! Carrying out a player's command.

use crate::deploy::Zone;
use crate::{
    Command, MAX_PARTIES, PlayerCommand, PlayerId, RegimentHandle, StructureHandle, World,
    clearing, orders, tile, walls,
};

impl World {
    pub(super) fn apply(&mut self, pc: &PlayerCommand) -> bool {
        // While the armies deploy, only setting out and placing armies,
        // formations, bracing, torches, readiness and hand-overs are
        // accepted.
        if self.deploying()
            && !matches!(
                pc.command,
                Command::DeployZone { .. }
                    | Command::SpawnRegiment { .. }
                    | Command::SpawnHero { .. }
                    | Command::SpawnCopy { .. }
                    | Command::SpawnStructure { .. }
                    | Command::MoveTo { .. }
                    | Command::AttackMove { .. }
                    | Command::SetFormation { .. }
                    | Command::Brace { .. }
                    | Command::Hold { .. }
                    | Command::Skirmish { .. }
                    | Command::Torches { .. }
                    | Command::Ready
                    | Command::HandOver { .. }
            )
        {
            return false;
        }
        if self.siege.is_some() && !self.siege_allows(pc) {
            return false;
        }
        match pc.command {
            Command::SpawnRegiment {
                unit,
                position,
                facing,
            } => self
                .spawn_regiment(pc.player, unit, position, facing)
                .is_some(),
            Command::SpawnHero {
                unit,
                position,
                facing,
                level,
            } => self.spawn_hero(pc.player, unit, position, facing, level),
            Command::SpawnCopy {
                unit,
                position,
                facing,
                files,
                models,
                rank,
                lore,
                level,
                items,
            } => self.spawn_copy(
                pc.player,
                unit,
                (position, facing),
                (files, models, rank, lore),
                level,
                items,
            ),
            Command::MoveTo {
                regiment,
                target,
                facing,
                files,
                pace,
                brigade,
            }
            | Command::AttackMove {
                regiment,
                target,
                facing,
                files,
                pace,
                brigade,
            } => {
                if self.deploying() {
                    return self.place(pc.player, regiment, target, facing, files);
                }
                // Players may only order the regiments they command.
                if !self.commands(pc.player, regiment) {
                    return false;
                }
                let hunt = matches!(pc.command, Command::AttackMove { .. });
                let step = orders::Step::Move {
                    target,
                    facing,
                    files,
                    pace,
                    hunt,
                    brigade,
                };
                // A hero told to go elsewhere while it fights cuts its way
                // out (see `heroes`); anyone else marches on once free.
                let hero = self.hero_of(regiment).is_some();
                let held = self.regiments.resolve(regiment).is_some_and(|i| {
                    self.regiments.engaged[i].is_some() || self.regiments.breaking_out(i)
                });
                // A hero steered before pays the steered break-out's
                // cooldown (and keeps one under way) however it is sent.
                let barred = self
                    .regiments
                    .resolve(regiment)
                    .is_some_and(|i| self.steering.bars_break_out(&self.regiments, i, self.tick));
                let done = self.march(regiment, step);
                if done {
                    if hero && held && !hunt && !barred {
                        self.regiments.break_out(regiment);
                    }
                    self.regiments.fresh(regiment, hunt.then_some(step));
                }
                done
            }
            Command::Attack { regiment, target } => {
                let done = self.commands(pc.player, regiment) && self.charge_at(regiment, target);
                if done {
                    self.regiments.fresh(regiment, None);
                }
                done
            }
            Command::Then { regiment, step } => {
                let Some(i) = self.regiments.resolve(regiment) else {
                    return false;
                };
                if self.deploying() || !self.commands(pc.player, regiment) {
                    return false;
                }
                if self.regiments.morale_state[i].broken() {
                    return false;
                }
                // Behind anything it is still to do, its work included.
                let mut plan = self.regiments.plan(i);
                if self.free(i) && plan.queue.is_empty() && !self.held_by_water(i) {
                    self.start_step(i, step)
                } else {
                    plan.queue.push(step) && self.regiments.set_plan(i, plan)
                }
            }
            Command::RemoveRegiment { regiment } => self.regiments.despawn(regiment),
            Command::TuneUnit { unit, stats } => {
                let Some(slot) = self.units.get_mut(unit as usize) else {
                    return false;
                };
                *slot = stats.sanitized();
                self.regiments.retune(unit, slot);
                true
            }
            Command::SetFormation {
                regiment,
                formation,
            } => match self.regiments.owner(regiment) {
                _ if self.on_wall(regiment) => false,
                Some(owner) if self.stances.can_command(pc.player, owner) => self
                    .regiments
                    .set_formation(regiment, formation, &self.units),
                _ => false,
            },
            Command::FallBack { regiment } => match self.regiments.resolve(regiment) {
                Some(i) if self.stances.can_command(pc.player, self.regiments.owner[i]) => {
                    if let Some(c) = &mut self.conquest {
                        // Falling back takes a worker off the plans.
                        c.blueprints.forget(i);
                    }
                    let to = self.fall_back_point(i);
                    let done = self.regiments.fall_back(regiment, to);
                    if done {
                        self.regiments.fresh(regiment, None);
                    }
                    done
                }
                _ => false,
            },
            Command::Brace { regiment, on } => match self.regiments.owner(regiment) {
                // The wall holds a regiment on it in its rank.
                _ if self.on_wall(regiment) => false,
                Some(owner) if self.stances.can_command(pc.player, owner) => {
                    self.regiments.brace(regiment, on, &self.units)
                }
                _ => false,
            },
            Command::Hold { regiment, on } => {
                // (On a wall it keeps to its stretch: see `manning::along`.)
                let done = self.commands(pc.player, regiment) && self.regiments.hold(regiment, on);
                if done && on {
                    self.regiments.fresh(regiment, None);
                    if let Some(c) = &mut self.conquest {
                        c.halt_along(regiment);
                    }
                }
                done
            }
            Command::Skirmish { regiment, on } => {
                self.commands(pc.player, regiment)
                    && self.regiments.set_skirmish(regiment, on, &self.units)
            }
            Command::Run { regiment } => {
                !self.on_wall(regiment)
                    && self.commands(pc.player, regiment)
                    && self.regiments.run(regiment)
            }
            Command::Torches { regiment, lit } => match self.regiments.owner(regiment) {
                Some(owner) if self.stances.can_command(pc.player, owner) => {
                    self.regiments.light(regiment, lit)
                }
                _ => false,
            },
            Command::Burn { regiment } => match self.regiments.resolve(regiment) {
                Some(i)
                    if self.stances.can_command(pc.player, self.regiments.owner[i])
                        && self.regiments.engaged[i].is_none()
                        && !self.regiments.morale_state[i].broken()
                        && self.weather_lets_fire() =>
                {
                    // The nearest of the woods and the jams against bridges
                    // in reach (docs/39, "Burning it").
                    let rivers = &mut self.flood.rivers;
                    let lit = (self.fires)
                        .tinder(
                            &self.terrain,
                            &self.regiments,
                            &self.units,
                            i,
                            rivers.unlit_jams(),
                        )
                        .filter(|&(x, y)| {
                            if rivers.light_jam(x, y) {
                                // A jam catching is told as woods catching are.
                                self.fires.kindled.push((x, y));
                                return true;
                            }
                            self.fires.kindle(&self.terrain, x, y)
                        });
                    lit.is_some()
                }
                _ => false,
            },
            Command::DeployZone { center, radius } => {
                self.deploy
                    .set_zone(pc.player, Zone { center, radius }, self.tick)
            }
            Command::Ready => self.deploy.set_ready(pc.player, self.tick),
            Command::Concede => self.judge.concede(pc.player),
            // Nobody hands an army to, or from, a party that is out.
            Command::HandOver { to } => {
                !self.is_out(pc.player) && !self.is_out(to) && self.stances.hand_over(pc.player, to)
            }
            Command::SpawnStructure {
                building,
                tile,
                turn,
            } => {
                let Some(conquest) = &mut self.conquest else {
                    return false;
                };
                let tile = (i32::from(tile.0), i32::from(tile.1));
                if usize::from(pc.player) >= MAX_PARTIES
                    || conquest
                        .check(
                            &[],
                            building,
                            tile,
                            turn,
                            &self.nav,
                            &self.regiments,
                            &self.terrain,
                        )
                        .is_err()
                    || conquest
                        .structures
                        .spawn(
                            pc.player,
                            building,
                            tile,
                            turn,
                            &mut self.nav,
                            &self.regiments,
                        )
                        .is_none()
                {
                    return false;
                }
                // A finished building stands on cleared ground.
                let [x, y, w, d] =
                    conquest.structures.buildings()[usize::from(building)].footprint(tile, turn);
                self.change_ground((y..y + d).flat_map(|y| (x..x + w).map(move |x| (x, y, false))));
                true
            }
            Command::AttackStructure {
                regiment,
                structure,
            } => {
                let r = self.regiments.resolve(regiment).filter(|&r| {
                    let owner = self.regiments.owner[r];
                    self.stances.can_command(pc.player, owner)
                        && !self.leaving_company(regiment)
                        && self.may_assault(owner, structure)
                        && !self.regiments.morale_state[r].broken()
                });
                let (Some(r), Some(conquest)) = (r, &mut self.conquest) else {
                    return false;
                };
                conquest.stop_work(r);
                conquest
                    .structures
                    .besiege(&mut self.regiments, r, structure);
                true
            }
            Command::Gather { regiment, node } => {
                let Some(conquest) = &mut self.conquest else {
                    return false;
                };
                match self.regiments.resolve(regiment) {
                    Some(r)
                        if self.regiments.owner[r] == pc.player
                            && !self.regiments.morale_state[r].broken() =>
                    {
                        conquest.order_gather(&mut self.regiments, r, node)
                    }
                    _ => false,
                }
            }
            Command::Trade { regiment, post } => {
                let Some(conquest) = &mut self.conquest else {
                    return false;
                };
                match self.regiments.resolve(regiment) {
                    Some(r)
                        if self.regiments.owner[r] == pc.player
                            && !self.regiments.morale_state[r].broken() =>
                    {
                        conquest.order_trade(&mut self.regiments, &self.stances, r, post)
                    }
                    _ => false,
                }
            }
            Command::Build {
                regiment,
                building,
                tile,
                turn,
            } => {
                let tile = (i32::from(tile.0), i32::from(tile.1));
                let laid = match (self.worker_of(pc.player, regiment), &mut self.conquest) {
                    (Some(r), Some(c)) => c.lay(
                        pc.player,
                        r,
                        building,
                        tile,
                        turn,
                        &mut self.nav,
                        &mut self.regiments,
                        &self.terrain,
                    ),
                    _ => false,
                };
                if laid {
                    self.siege_laid(pc.player, building);
                }
                laid
            }
            Command::BuildWall {
                regiment,
                building,
                from,
                to,
            } => {
                match (
                    self.optional_worker(pc.player, regiment),
                    &mut self.conquest,
                ) {
                    (Some(r), Some(c)) => c.lay_wall(
                        pc.player,
                        r,
                        building,
                        &walls::Line::straight(tile(from), tile(to)),
                        &mut self.nav,
                        &mut self.regiments,
                        &self.terrain,
                    ),
                    _ => false,
                }
            }
            Command::DrawLine {
                regiment,
                building,
                path,
                width,
            } => {
                let line = walls::Line::drawn(path, width);
                if self.is_dam_building(building) {
                    return (self.optional_worker(pc.player, regiment))
                        .is_some_and(|r| self.lay_dam(pc.player, r, building, &line));
                }
                match (
                    self.optional_worker(pc.player, regiment),
                    &mut self.conquest,
                ) {
                    (Some(r), Some(c)) => c.lay_wall(
                        pc.player,
                        r,
                        building,
                        &line,
                        &mut self.nav,
                        &mut self.regiments,
                        &self.terrain,
                    ),
                    _ => false,
                }
            }
            Command::RaiseWall {
                structure,
                regiment,
            } => {
                match (
                    self.optional_worker(pc.player, regiment),
                    &mut self.conquest,
                ) {
                    (Some(r), Some(c)) => {
                        c.raise_wall(pc.player, structure, r, &mut self.regiments)
                    }
                    _ => false,
                }
            }
            Command::PlanWall { building, from, to } => self.conquest.as_mut().is_some_and(|c| {
                c.plan_wall(
                    pc.player,
                    building,
                    &walls::Line::straight(tile(from), tile(to)),
                    &self.nav,
                    &self.regiments,
                    &self.terrain,
                )
            }),
            Command::PlanLine { building, path } => self.conquest.as_mut().is_some_and(|c| {
                let line = walls::Line::drawn(path, 1);
                c.plan_wall(
                    pc.player,
                    building,
                    &line,
                    &self.nav,
                    &self.regiments,
                    &self.terrain,
                )
            }),
            Command::DropPlan { from, to } => (self.conquest.as_mut())
                .is_some_and(|c| c.drop_plan(pc.player, tile(from), tile(to))),
            Command::ManWall {
                regiment,
                structure,
            } => {
                let Some(conquest) = &mut self.conquest else {
                    return false;
                };
                match self.regiments.resolve(regiment) {
                    Some(r) if self.stances.can_command(pc.player, self.regiments.owner[r]) => {
                        let owner = self.regiments.owner[r];
                        conquest.man_wall(
                            owner,
                            r,
                            structure,
                            &mut self.regiments,
                            &self.units,
                            &self.nav,
                        )
                    }
                    _ => false,
                }
            }
            Command::LeaveWall { structure } => self.leave_the_wall(pc.player, structure),
            Command::Climb {
                regiment,
                structure,
            } => {
                let r = self.regiments.resolve(regiment).filter(|&r| {
                    let owner = self.regiments.owner[r];
                    self.stances.can_command(pc.player, owner)
                        && !self.leaving_company(regiment)
                        && self.may_assault(owner, structure)
                });
                let (Some(r), Some(conquest)) = (r, &mut self.conquest) else {
                    return false;
                };
                if conquest.structures.get(structure).is_none() {
                    // A wall that is gone, though its side doesn't know: it
                    // goes there and finds out.
                    if (conquest.climb_remembered(r, &self.regiments, structure)).is_err() {
                        return false;
                    }
                    conquest.stop_work(r);
                    (conquest.structures).besiege(&mut self.regiments, r, structure);
                    return true;
                }
                conquest.climb_wall(r, structure, &mut self.regiments, &self.units, &self.nav)
            }
            Command::PlantStakes { regiment, building } => {
                let r = self
                    .regiments
                    .resolve(regiment)
                    .filter(|&r| self.stances.can_command(pc.player, self.regiments.owner[r]));
                let (Some(r), Some(conquest)) = (r, &mut self.conquest) else {
                    return false;
                };
                conquest.plant_stakes(r, &mut self.regiments, &self.units, building)
            }
            Command::WorkPlan { regiment } => {
                match (self.worker_of(pc.player, regiment), &mut self.conquest) {
                    (Some(r), Some(c)) => c.work_plans(pc.player, r, &self.regiments),
                    _ => false,
                }
            }
            Command::Clear {
                regiment,
                tile,
                size,
            }
            | Command::Fell {
                regiment,
                tile,
                size,
            } => {
                let side = 1..=clearing::MAX_CLEAR_SIDE;
                let (w, d) = (i32::from(size.0), i32::from(size.1));
                let area = [i32::from(tile.0), i32::from(tile.1), w, d];
                let work = match pc.command {
                    Command::Fell { .. } => clearing::Work::Fell,
                    _ => clearing::Work::Clear,
                };
                let clearable = self.clearable(area);
                match (self.worker_of(pc.player, regiment), &mut self.conquest) {
                    (Some(r), Some(c)) if side.contains(&w) && side.contains(&d) && clearable => {
                        c.clear(&mut self.regiments, r, area, work)
                    }
                    _ => false,
                }
            }
            Command::Dump { regiment, tile: t } => {
                let (x, y) = tile(t);
                let takes = (self.flood.rivers).takes_raft(&self.terrain, x, y, pc.player);
                match (self.worker_of(pc.player, regiment), &mut self.conquest) {
                    (Some(r), Some(c)) if takes => {
                        c.dump(pc.player, &mut self.regiments, r, (x, y))
                    }
                    _ => false,
                }
            }
            Command::Construct {
                regiment,
                structure,
            } => match self.worker_of(pc.player, regiment) {
                Some(r) => {
                    self.mend_dam(pc.player, r, structure)
                        || (self.conquest.as_mut()).is_some_and(|c| {
                            c.construct(pc.player, r, structure, &mut self.regiments)
                        })
                }
                None => false,
            },
            Command::CallOff { structure } => self
                .conquest
                .as_mut()
                .is_some_and(|c| c.call_off(pc.player, structure, &mut self.nav, &self.regiments)),
            Command::Train { structure, unit } => self
                .conquest
                .as_mut()
                .is_some_and(|c| c.train(&self.heroes, pc.player, structure, unit)),
            Command::Untrain { structure } => self
                .conquest
                .as_mut()
                .is_some_and(|c| c.untrain(&self.heroes, pc.player, structure)),
            Command::Upgrade { structure } => self
                .conquest
                .as_mut()
                .is_some_and(|c| c.upgrade(pc.player, structure)),
            Command::Research { structure, item } => self
                .conquest
                .as_mut()
                .is_some_and(|c| c.study(pc.player, structure, item)),
            Command::Rally { structure, at } => self
                .conquest
                .as_mut()
                .is_some_and(|c| c.set_rally(pc.player, structure, at)),
            Command::UsePower { power, target } => self.use_power(pc.player, power, target),
            Command::Cast {
                regiment,
                ability,
                target,
            } => self.cast(pc.player, regiment, ability, target),
            Command::Evolve { regiment, into } => self.conquest.as_mut().is_some_and(|c| {
                c.evolve(&mut self.regiments, &self.units, pc.player, regiment, into)
            }),
            Command::Ransom { from, unit } => self.ransom(pc.player, from, unit),
            Command::Recruit { from, unit } => self.recruit(pc.player, from, unit),
            Command::Steer {
                regiment,
                move_heading,
                face,
                gait,
                seq,
            } => self.steer(pc.player, regiment, move_heading, face, gait, seq),
            Command::Strike {
                regiment,
                aim,
                power,
            } => self.strike(pc.player, regiment, aim, power),
            Command::Guard { regiment, up } => self.guard(pc.player, regiment, up),
            Command::Execute { stockade } => self.execute(pc.player, stockade),
            Command::Barter {
                trader,
                hamlet,
                buy,
            } => self.barter(pc.player, trader, hamlet, buy),
            Command::Gift { hamlet, lots } => self.gift(pc.player, hamlet, lots),
            Command::Hire { hamlet, kind } => self.hire(pc.player, hamlet, kind),
            Command::Dismiss { regiment } => self.dismiss(pc.player, regiment),
            Command::Rumour { hamlet, at } => self.rumour(pc.player, hamlet, at),
            Command::BuyItem { hero, hamlet, slot } => self.buy_item(pc.player, hero, hamlet, slot),
            Command::Rob { site } => self.rob(pc.player, site),
            Command::KeepGrain => self.keep_grain(pc.player),
            Command::HireCompany { company } => self.hire_company(pc.player, company),
            Command::DismissCompany { company } => self.dismiss_company(pc.player, company),
            Command::Outbid { company } => self.outbid(pc.player, company),
            Command::FocusTower { structure, target } => {
                self.focus_tower(pc.player, structure, target)
            }
            Command::Spillway { structure, open } => self.spillway(pc.player, structure, open),
            Command::LightBeacon { beacon } => self.light_beacon(pc.player, beacon),
            Command::Council { what, at } => self.call_council(pc.player, what, at),
            Command::SetGate { structure, mode } => self.conquest.as_mut().is_some_and(|c| {
                let s = &mut c.structures;
                let Some(i) = s.usable(structure, pc.player).filter(|&i| s.is_gate(i)) else {
                    return false;
                };
                s.set_gate(i, mode);
                true
            }),
            Command::RemoveStructure { structure } => self.conquest.as_mut().is_some_and(|c| {
                c.structures
                    .despawn(structure, &mut self.nav, &self.regiments)
            }),
        }
    }

    /// `player` tells their tower `structure` whom to shoot first (see
    /// [`Command::FocusTower`]).
    fn focus_tower(
        &mut self,
        player: PlayerId,
        structure: StructureHandle,
        target: Option<RegimentHandle>,
    ) -> bool {
        let Some(c) = &mut self.conquest else {
            return false;
        };
        let Some(i) = c
            .structures
            .owned(structure, player)
            .filter(|&i| c.structures.is_tower(i))
        else {
            return false;
        };
        let target = match target {
            None => None,
            Some(h) => {
                let Some(j) = self.regiments.resolve(h) else {
                    return false;
                };
                let enemy = self.regiments.owner[j];
                if !self.stances.hostile(player, enemy) || !self.vision.sees(player, j, enemy) {
                    return false;
                }
                Some(h)
            }
        };
        c.structures.set_focus(i, target);
        true
    }

    /// Regiment `h` was given another order: it stops attacking any
    /// building, gathering, trading and planting stakes (see
    /// `Conquest::stop_work`).
    pub(crate) fn leave_off(&mut self, h: RegimentHandle) {
        if let (Some(conquest), Some(i)) = (&mut self.conquest, self.regiments.resolve(h)) {
            conquest.stop_work(i);
        }
    }

    /// Whether `player` may give regiment `h` orders.
    fn commands(&self, player: PlayerId, h: RegimentHandle) -> bool {
        self.regiments
            .owner(h)
            .is_some_and(|owner| self.stances.can_command(player, owner))
            && !self.leaving_company(h)
    }

    /// Whether slot `i` has nothing to carry out: no march, no enemy to
    /// attack and no work.
    pub(super) fn free(&self, i: usize) -> bool {
        self.regiments.idle(i)
            && self
                .conquest
                .as_ref()
                .is_none_or(|c| !c.has_job(&self.regiments, i))
    }
}
