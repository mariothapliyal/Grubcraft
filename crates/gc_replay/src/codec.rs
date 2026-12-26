//! Byte encoding of a replay's contents: varints, and the simulation's
//! commands, unit stats and Conquest tables.
//!
//! This is deliberately the replay file's own encoding, not the network's
//! (`gc_net::wire`): the wire format changes whenever the protocol does,
//! while a stored replay must keep reading. Changing anything here means
//! bumping [`crate::FORMAT`].

use gc_fixed::{Angle, Fx, FxVec2};
use gc_sim::abilities::CastTarget;
use gc_sim::orders::Step;
use gc_sim::research::{Effect, Lore};
use gc_sim::steering::{Gait, Power};
use gc_sim::structures::{
    Armour, Breaker, Quirk, Role, TowerAttack, TowerShot, Trap, VEINS, WallTwist,
};
use gc_sim::{
    BuildingStats, Command, ConquestUnit, Formation, Mass, Meter, NodeSetup, PlayerCommand,
    PowerEffect, PowerStats, PowerTarget, RegimentHandle, ResearchStats, Resource, StructureHandle,
    TradePost, UnitStats,
};

#[derive(Default)]
pub struct Writer {
    pub buf: Vec<u8>,
    /// Write unit stats as formats before 77 did, without their tricks:
    /// for the tests of the older formats.
    #[cfg(test)]
    pub no_tricks: bool,
}

impl Writer {
    /// A writer of what formats before 77 held.
    #[cfg(test)]
    pub fn before_tricks() -> Writer {
        Writer {
            no_tricks: true,
            ..Writer::default()
        }
    }

    pub fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn bool(&mut self, v: bool) {
        self.u8(u8::from(v));
    }

    /// Unsigned LEB128.
    pub fn var(&mut self, mut v: u64) {
        while v >= 0x80 {
            self.buf.push(v as u8 | 0x80);
            v >>= 7;
        }
        self.buf.push(v as u8);
    }

    /// Zigzag, then LEB128, so small negative numbers stay small.
    pub fn ivar(&mut self, v: i64) {
        self.var(((v << 1) ^ (v >> 63)) as u64);
    }

    pub fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn bytes(&mut self, b: &[u8]) {
        self.var(b.len() as u64);
        self.buf.extend_from_slice(b);
    }

    pub fn fx(&mut self, v: Fx) {
        self.ivar(i64::from(v.raw()));
    }

    pub fn vec(&mut self, v: FxVec2) {
        self.fx(v.x);
        self.fx(v.y);
    }

    /// An optional angle: 0 for none, else the angle plus one.
    pub fn opt_angle(&mut self, a: Option<Angle>) {
        self.var(a.map_or(0, |a| u64::from(a.0) + 1));
    }

    pub fn handle(&mut self, h: RegimentHandle) {
        self.var(u64::from(h.index));
        self.var(u64::from(h.generation));
    }

    /// A drawn path: how many points, which are corners, then each point.
    pub fn path(&mut self, p: &gc_sim::drawn::DrawnPath) {
        self.u8(p.len);
        self.var(u64::from(p.corners));
        for &(x, y) in p.points() {
            self.var(u64::from(x as u16));
            self.var(u64::from(y as u16));
        }
    }

    /// A building's handle, laid out as a regiment's.
    pub fn structure(&mut self, h: StructureHandle) {
        self.var(u64::from(h.index));
        self.var(u64::from(h.generation));
    }

    pub fn stats(&mut self, s: &UnitStats) {
        self.fx(s.speed);
        self.var(u64::from(s.turn_rate));
        self.var(u64::from(s.models));
        self.var(u64::from(s.hp_per_model));
        self.var(u64::from(s.files));
        self.fx(s.file_spacing);
        self.fx(s.rank_spacing);
        self.u8(s.melee_attack);
        self.u8(s.melee_defence);
        self.var(u64::from(s.melee_damage));
        self.u8(s.charge_bonus);
        self.fx(s.range);
        self.var(u64::from(s.missile_damage));
        self.var(u64::from(s.reload_ticks));
        self.u8(s.accuracy);
        self.u8(s.morale);
        self.u8(s.mass as u8);
        self.u8(s.weapons());
        #[cfg(test)]
        if self.no_tricks {
            return;
        }
        self.var(s.tricks);
    }

    pub fn building(&mut self, b: &BuildingStats) {
        self.u8(b.role as u8);
        self.u8(b.tier);
        self.var(b.upgrades_from.map_or(0, |f| u64::from(f) + 1));
        self.var(u64::from(b.cost_grub));
        self.var(u64::from(b.cost_marrow));
        self.var(u64::from(b.build_ticks));
        self.var(u64::from(b.hp));
        self.u8(b.armour as u8);
        self.u8(b.width);
        self.u8(b.depth);
        self.u8(b.supply);
        self.var(u64::from(b.flags));
        match b.attack {
            Some(a) => {
                self.bool(true);
                self.fx(a.range);
                self.var(u64::from(a.damage));
                self.var(u64::from(a.reload_ticks));
                self.u8(a.shots);
            }
            None => self.bool(false),
        }
        self.u8(b.field);
        match b.tunes {
            Some((r, tiles)) => {
                self.u8(1 + r as u8);
                self.u8(tiles);
            }
            None => self.u8(0),
        }
        self.u8(b.links);
        self.u8(b.twist as u8);
        self.u8(b.trap.kind());
        if let Trap::Nest(unit) = b.trap {
            self.var(u64::from(unit));
        }
        // Format 49: what a tower looses, and its quirk.
        if let Some(a) = b.attack {
            self.u8(a.shot as u8);
            self.u8(a.quirk.kind());
            if let Quirk::Raises(unit) = a.quirk {
                self.var(u64::from(unit));
            }
        }
    }

    pub fn study(&mut self, r: &ResearchStats) {
        self.var(u64::from(r.building));
        self.u8(r.line);
        self.u8(r.level);
        self.u8(r.tier);
        self.var(u64::from(r.cost_grub));
        self.var(u64::from(r.cost_marrow));
        self.var(u64::from(r.ticks));
        self.u8(r.effect as u8);
    }

    pub fn power(&mut self, p: &PowerStats) {
        self.u8(p.tier);
        self.u8(p.cost);
        self.meter(p.meter);
        self.var(u64::from(p.cooldown_ticks));
        self.var(u64::from(p.duration_ticks));
        match p.effect {
            PowerEffect::NotBuilt => self.u8(0),
            PowerEffect::Haste { percent } => {
                self.u8(1);
                self.u8(percent);
            }
            PowerEffect::Shift { to } => {
                self.u8(2);
                self.var(u64::from(to));
            }
            PowerEffect::Grant { grub } => {
                self.u8(3);
                self.var(u64::from(grub));
            }
            PowerEffect::March { percent } => {
                self.u8(4);
                self.u8(percent);
            }
            PowerEffect::Steadfast { tiles } => {
                self.u8(5);
                self.var(u64::from(tiles));
            }
            PowerEffect::Summon { unit } => {
                self.u8(6);
                self.var(u64::from(unit));
            }
            // Format 55.
            PowerEffect::Raise { unit, tiles } => {
                self.u8(7);
                self.var(u64::from(unit));
                self.u8(tiles);
            }
            PowerEffect::Hire { unit, tiles } => {
                self.u8(8);
                self.var(u64::from(unit));
                self.u8(tiles);
            }
            // Format 64.
            PowerEffect::Foreclose { tiles } => {
                self.u8(9);
                self.u8(tiles);
            }
        }
    }

    /// A faction meter (format 22 on).
    pub fn meter(&mut self, m: Meter) {
        self.u8(m as u8);
    }

    pub fn conquest_unit(&mut self, u: &ConquestUnit) {
        self.u8(u.breaker as u8);
        self.bool(u.worker);
        self.u8(u.supply);
        self.var(u64::from(u.cost_grub));
        self.var(u64::from(u.cost_marrow));
        self.var(u64::from(u.train_ticks));
        self.var(u.trained_at.map_or(0, |b| u64::from(b) + 1));
        self.u8(u.tier);
        self.bool(u.hatches);
        self.bool(u.consumed);
        self.bool(u.burrows);
        self.bool(u.builds_only);
        self.bool(u.mans_walls);
        self.var(u64::from(u.trade_base));
        self.var(u64::from(u.trade_tenths));
        self.var(u64::from(u.cannot_bank));
        let c = u.clearing;
        for i in 0..3 {
            self.var(u64::from(c.pace[i]));
            self.u8(c.pays[i]);
        }
        self.bool(c.burns);
        self.var(u64::from(u.gather_percent));
        self.bool(c.fells);
        // Format 55: evolutions and the undead.
        self.var(u.evolves_from.map_or(0, |b| u64::from(b) + 1));
        self.var(u.unlocked_at.map_or(0, |b| u64::from(b) + 1));
        self.bool(u.undead);
        // Format 56: heroes.
        match u.hero {
            Some(g) => {
                self.bool(true);
                self.var(u64::from(g.hp));
                self.var(u64::from(g.melee));
                self.var(u64::from(g.missile));
            }
            None => self.bool(false),
        }
        // Format 58: heroes' abilities.
        match u.kit {
            Some(k) => {
                self.u8(1 + k.kit as u8);
                self.var(k.summons.map_or(0, |s| u64::from(s) + 1));
            }
            None => self.u8(0),
        }
        // Format 74: the siege kit.
        self.u8(u.engine.map_or(0, |e| e as u8));
        self.u8(u.kit_twist as u8);
        self.var(u.raises.map_or(0, |b| u64::from(b) + 1));
        self.var(u.camp.map_or(0, |b| u64::from(b) + 1));
    }

    /// What a hero's cast is aimed at (format 58 on).
    pub fn cast_target(&mut self, target: CastTarget) {
        match target {
            CastTarget::Hero => self.u8(0),
            CastTarget::Point(at) => {
                self.u8(1);
                self.vec(at);
            }
            CastTarget::Regiment(h) => {
                self.u8(2);
                self.handle(h);
            }
        }
    }

    /// A caravan's trade post (format 24 on).
    pub fn trade_post(&mut self, post: TradePost) {
        match post {
            TradePost::Hamlet(i) => {
                self.u8(0);
                self.var(u64::from(i));
            }
            TradePost::Structure(h) => {
                self.u8(1);
                self.structure(h);
            }
        }
    }

    pub fn node(&mut self, n: &NodeSetup) {
        self.u8(n.resource as u8);
        self.vec(n.at);
        self.var(u64::from(n.amount));
    }

    pub fn command(&mut self, pc: &PlayerCommand) {
        self.u8(pc.player);
        match pc.command {
            Command::SpawnRegiment {
                unit,
                position,
                facing,
            } => {
                self.u8(0);
                self.var(u64::from(unit));
                self.vec(position);
                self.var(u64::from(facing.0));
            }
            Command::MoveTo {
                regiment,
                target,
                facing,
                files,
                pace,
                brigade,
            } => {
                // A move in no brigade is written as it always was.
                self.u8(if brigade == 0 { 1 } else { 52 });
                self.handle(regiment);
                self.vec(target);
                self.opt_angle(facing);
                self.var(u64::from(files));
                self.fx(pace);
                if brigade != 0 {
                    self.var(u64::from(brigade));
                }
            }
            Command::Attack { regiment, target } => {
                self.u8(2);
                self.handle(regiment);
                self.handle(target);
            }
            Command::AttackMove {
                regiment,
                target,
                facing,
                files,
                pace,
                brigade,
            } => {
                self.u8(if brigade == 0 { 41 } else { 53 });
                self.handle(regiment);
                self.vec(target);
                self.opt_angle(facing);
                self.var(u64::from(files));
                self.fx(pace);
                if brigade != 0 {
                    self.var(u64::from(brigade));
                }
            }
            Command::Then { regiment, step } => {
                self.u8(42);
                self.handle(regiment);
                match step {
                    Step::Move {
                        target,
                        facing,
                        files,
                        pace,
                        hunt,
                        brigade,
                    } => {
                        // 0 and 1 for a step in no brigade, as always; 3 and 4
                        // with its brigade after.
                        self.u8(u8::from(hunt) + if brigade == 0 { 0 } else { 3 });
                        self.vec(target);
                        self.opt_angle(facing);
                        self.var(u64::from(files));
                        self.fx(pace);
                        if brigade != 0 {
                            self.var(u64::from(brigade));
                        }
                    }
                    Step::Attack { target } => {
                        self.u8(2);
                        self.handle(target);
                    }
                }
            }
            Command::RemoveRegiment { regiment } => {
                self.u8(3);
                self.handle(regiment);
            }
            Command::TuneUnit { unit, stats } => {
                self.u8(4);
                self.var(u64::from(unit));
                self.stats(&stats);
            }
            Command::SetFormation {
                regiment,
                formation,
            } => {
                self.u8(5);
                self.handle(regiment);
                self.u8(formation as u8);
            }
            Command::DeployZone { center, radius } => {
                self.u8(6);
                self.vec(center);
                self.fx(radius);
            }
            Command::Ready => self.u8(7),
            Command::Concede => self.u8(48),
            // Format 55.
            Command::Evolve { regiment, into } => {
                self.u8(54);
                self.handle(regiment);
                self.var(u64::from(into));
            }
            // Format 60.
            Command::Ransom { from, unit } => {
                self.u8(56);
                self.u8(from);
                self.var(u64::from(unit));
            }
            // Format 61.
            Command::Recruit { from, unit } => {
                self.u8(57);
                self.u8(from);
                self.var(u64::from(unit));
            }
            Command::Execute { stockade } => {
                self.u8(58);
                self.structure(stockade);
            }
            // Format 62.
            Command::SpawnHero {
                unit,
                position,
                facing,
                level,
            } => {
                self.u8(59);
                self.var(u64::from(unit));
                self.vec(position);
                self.var(u64::from(facing.0));
                self.u8(level);
            }
            Command::SpawnStructure {
                building,
                tile,
                turn,
            } => {
                // A turned one has a tag of its own (format 26), so files
                // from before turning read as they were.
                self.u8(if turn == 0 { 8 } else { 25 });
                self.var(u64::from(building));
                // Two's complement, as the network sends it.
                self.var(u64::from(tile.0 as u16));
                self.var(u64::from(tile.1 as u16));
                if turn != 0 {
                    self.u8(turn);
                }
            }
            Command::AttackStructure {
                regiment,
                structure,
            } => {
                self.u8(9);
                self.handle(regiment);
                self.structure(structure);
            }
            Command::RemoveStructure { structure } => {
                self.u8(10);
                self.structure(structure);
            }
            Command::Gather { regiment, node } => {
                self.u8(11);
                self.handle(regiment);
                self.var(u64::from(node));
            }
            Command::Trade { regiment, post } => {
                self.u8(23);
                self.handle(regiment);
                self.trade_post(post);
            }
            Command::Build {
                regiment,
                building,
                tile,
                turn,
            } => {
                self.u8(if turn == 0 { 12 } else { 26 });
                self.handle(regiment);
                self.var(u64::from(building));
                self.var(u64::from(tile.0 as u16));
                self.var(u64::from(tile.1 as u16));
                if turn != 0 {
                    self.u8(turn);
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
                let fell = matches!(pc.command, Command::Fell { .. });
                self.u8(if fell { 46 } else { 27 });
                self.handle(regiment);
                self.var(u64::from(tile.0 as u16));
                self.var(u64::from(tile.1 as u16));
                self.u8(size.0);
                self.u8(size.1);
            }
            Command::Dump { regiment, tile } => {
                self.u8(47);
                self.handle(regiment);
                self.var(u64::from(tile.0 as u16));
                self.var(u64::from(tile.1 as u16));
            }
            Command::Construct {
                regiment,
                structure,
            } => {
                self.u8(13);
                self.handle(regiment);
                self.structure(structure);
            }
            Command::CallOff { structure } => {
                self.u8(14);
                self.structure(structure);
            }
            Command::Train { structure, unit } => {
                self.u8(15);
                self.structure(structure);
                self.var(u64::from(unit));
            }
            Command::Untrain { structure } => {
                self.u8(16);
                self.structure(structure);
            }
            Command::Upgrade { structure } => {
                self.u8(17);
                self.structure(structure);
            }
            Command::Research { structure, item } => {
                self.u8(76);
                self.structure(structure);
                self.u8(item);
            }
            Command::Rally { structure, at } => {
                self.u8(18);
                self.structure(structure);
                self.vec(at);
            }
            Command::FallBack { regiment } => {
                self.u8(19);
                self.handle(regiment);
            }
            Command::Brace { regiment, on } => {
                self.u8(20);
                self.handle(regiment);
                self.bool(on);
            }
            Command::Torches { regiment, lit } => {
                self.u8(36);
                self.handle(regiment);
                self.bool(lit);
            }
            Command::Burn { regiment } => {
                self.u8(39);
                self.handle(regiment);
            }
            Command::Hold { regiment, on } => {
                self.u8(49);
                self.handle(regiment);
                self.bool(on);
            }
            Command::Skirmish { regiment, on } => {
                self.u8(50);
                self.handle(regiment);
                self.bool(on);
            }
            Command::Run { regiment } => {
                self.u8(51);
                self.handle(regiment);
            }
            Command::HandOver { to } => {
                self.u8(21);
                self.u8(to);
            }
            Command::BuildWall {
                regiment,
                building,
                from,
                to,
            } => {
                // A grown wall, with no worker, has a tag of its own.
                match regiment {
                    Some(r) => {
                        self.u8(29);
                        self.handle(r);
                    }
                    None => self.u8(30),
                }
                self.var(u64::from(building));
                for v in [from.0, from.1, to.0, to.1] {
                    self.var(u64::from(v as u16));
                }
            }
            Command::RaiseWall {
                structure,
                regiment,
            } => {
                // A grown wall, with no worker, has a tag of its own.
                match regiment {
                    Some(r) => {
                        self.u8(34);
                        self.structure(structure);
                        self.handle(r);
                    }
                    None => {
                        self.u8(35);
                        self.structure(structure);
                    }
                }
            }
            Command::DrawLine {
                regiment,
                building,
                path,
                width,
            } => {
                // A grown wall, with no worker, has a tag of its own.
                match regiment {
                    Some(r) => {
                        self.u8(43);
                        self.handle(r);
                    }
                    None => self.u8(44),
                }
                self.var(u64::from(building));
                self.path(&path);
                self.u8(width);
            }
            Command::PlanLine { building, path } => {
                self.u8(45);
                self.var(u64::from(building));
                self.path(&path);
            }
            Command::PlanWall { building, from, to } => {
                self.u8(31);
                self.var(u64::from(building));
                for v in [from.0, from.1, to.0, to.1] {
                    self.var(u64::from(v as u16));
                }
            }
            Command::DropPlan { from, to } => {
                self.u8(32);
                for v in [from.0, from.1, to.0, to.1] {
                    self.var(u64::from(v as u16));
                }
            }
            Command::WorkPlan { regiment } => {
                self.u8(33);
                self.handle(regiment);
            }
            Command::ManWall {
                regiment,
                structure,
            } => {
                self.u8(37);
                self.handle(regiment);
                self.structure(structure);
            }
            Command::Climb {
                regiment,
                structure,
            } => {
                self.u8(38);
                self.handle(regiment);
                self.structure(structure);
            }
            Command::PlantStakes { regiment, building } => {
                self.u8(40);
                self.handle(regiment);
                self.var(u64::from(building));
            }
            // Format 71.
            Command::Spillway { structure, open } => {
                self.u8(74);
                self.structure(structure);
                self.bool(open);
            }
            // Format 80.
            Command::LeaveWall { structure } => {
                self.u8(77);
                self.structure(structure);
            }
            Command::SetGate { structure, mode } => {
                self.u8(28);
                self.structure(structure);
                self.u8(mode as u8);
            }
            Command::FocusTower { structure, target } => {
                self.u8(24);
                self.structure(structure);
                match target {
                    None => self.u8(0),
                    Some(h) => {
                        self.u8(1);
                        self.handle(h);
                    }
                }
            }
            Command::Cast {
                regiment,
                ability,
                target,
            } => {
                self.u8(55);
                self.handle(regiment);
                self.u8(ability);
                self.cast_target(target);
            }
            // First person (docs/46).
            Command::Steer {
                regiment,
                move_heading,
                face,
                gait,
                seq,
            } => {
                self.u8(60);
                self.handle(regiment);
                self.var(u64::from(move_heading.0));
                self.var(u64::from(face.0));
                self.u8(match gait {
                    Gait::Stop => 0,
                    Gait::Walk => 1,
                    Gait::Sprint => 2,
                    Gait::Dodge => 3,
                });
                self.u8(seq);
            }
            Command::Strike {
                regiment,
                aim,
                power,
            } => {
                self.u8(61);
                self.handle(regiment);
                self.var(u64::from(aim.0));
                self.u8(match power {
                    Power::Light => 0,
                    Power::Heavy => 1,
                });
            }
            Command::Guard { regiment, up } => {
                self.u8(62);
                self.handle(regiment);
                self.u8(u8::from(up));
            }
            // Format 65.
            Command::Barter {
                trader,
                hamlet,
                buy,
            } => {
                self.u8(63);
                self.handle(trader);
                self.u8(hamlet);
                self.bool(buy);
            }
            Command::Gift { hamlet, lots } => {
                self.u8(64);
                self.u8(hamlet);
                self.u8(lots);
            }
            // Format 66.
            Command::Hire { hamlet, kind } => {
                self.u8(65);
                self.u8(hamlet);
                self.u8(kind);
            }
            Command::Dismiss { regiment } => {
                self.u8(66);
                self.handle(regiment);
            }
            Command::Rumour { hamlet, at } => {
                self.u8(67);
                self.u8(hamlet);
                self.vec(at);
            }
            Command::BuyItem { hero, hamlet, slot } => {
                self.u8(68);
                self.handle(hero);
                self.u8(hamlet);
                self.u8(slot);
            }
            Command::Rob { site } => {
                self.u8(69);
                self.u8(site);
            }
            Command::KeepGrain => self.u8(79),
            Command::HireCompany { company } => {
                self.u8(70);
                self.u8(company);
            }
            Command::DismissCompany { company } => {
                self.u8(71);
                self.u8(company);
            }
            Command::Outbid { company } => {
                self.u8(72);
                self.u8(company);
            }
            // Format 73.
            Command::LightBeacon { beacon } => {
                self.u8(75);
                self.u8(beacon);
            }
            // Format 81.
            Command::Council { what, at } => {
                self.u8(78);
                self.u8(what);
                self.vec(at);
            }
            // Format 70.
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
            } => {
                self.u8(73);
                self.var(u64::from(unit));
                self.vec(position);
                self.var(u64::from(facing.0));
                self.var(u64::from(files));
                self.var(u64::from(models));
                self.u8(rank);
                // Format 78.
                self.var(u64::from(lore.0));
                self.u8(level);
                for item in items {
                    self.u8(item.unwrap_or(u8::MAX));
                }
            }
            Command::UsePower { power, target } => {
                self.u8(22);
                self.u8(power);
                match target {
                    PowerTarget::Structure(h) => {
                        self.u8(0);
                        self.structure(h);
                    }
                    PowerTarget::Regiment(h) => {
                        self.u8(1);
                        self.handle(h);
                    }
                    PowerTarget::Shift { regiment, to } => {
                        self.u8(2);
                        self.handle(regiment);
                        self.structure(to);
                    }
                    PowerTarget::Caster => self.u8(3),
                    PowerTarget::Point(at) => {
                        self.u8(4);
                        self.vec(at);
                    }
                }
            }
        }
    }
}

pub struct Reader<'a> {
    buf: &'a [u8],
    /// The file format it reads.
    format: u16,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Reader<'a> {
        Reader::of_format(buf, crate::FORMAT)
    }

    /// A reader of what file format `format` wrote.
    pub fn of_format(buf: &'a [u8], format: u16) -> Reader<'a> {
        Reader { buf, format }
    }

    pub fn remaining(&self) -> usize {
        self.buf.len()
    }

    /// Room to set aside for `n` things about to be read. What is read can
    /// take many times the bytes a file holds it in, so a file's own count
    /// is trusted only this far; a longer list grows as it is read.
    pub fn room_for(&self, n: usize) -> usize {
        const MOST: usize = 4096;
        n.min(self.remaining()).min(MOST)
    }

    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.buf.len() < n {
            return None;
        }
        let (head, rest) = self.buf.split_at(n);
        self.buf = rest;
        Some(head)
    }

    pub fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    pub fn bool(&mut self) -> Option<bool> {
        match self.u8()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    pub fn var(&mut self) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let b = self.u8()?;
            v |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }

    pub fn var_as<T: TryFrom<u64>>(&mut self) -> Option<T> {
        T::try_from(self.var()?).ok()
    }

    pub fn ivar(&mut self) -> Option<i64> {
        let v = self.var()?;
        Some((v >> 1) as i64 ^ -((v & 1) as i64))
    }

    pub fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    pub fn bytes(&mut self) -> Option<&'a [u8]> {
        let n = self.var_as()?;
        self.take(n)
    }

    pub fn fx(&mut self) -> Option<Fx> {
        Some(Fx::from_raw(i32::try_from(self.ivar()?).ok()?))
    }

    pub fn vec(&mut self) -> Option<FxVec2> {
        Some(FxVec2 {
            x: self.fx()?,
            y: self.fx()?,
        })
    }

    /// An optional angle, as [`Writer::opt_angle`] wrote it; `None` when
    /// cut short or out of range.
    pub fn opt_angle(&mut self) -> Option<Option<Angle>> {
        Some(match self.var()? {
            0 => None,
            a => Some(Angle(u16::try_from(a - 1).ok()?)),
        })
    }

    pub fn handle(&mut self) -> Option<RegimentHandle> {
        Some(RegimentHandle {
            index: self.var_as()?,
            generation: self.var_as()?,
        })
    }

    /// A drawn path, as [`Writer::path`] writes it.
    pub fn path(&mut self) -> Option<gc_sim::drawn::DrawnPath> {
        let len = usize::from(self.u8()?);
        if len > gc_sim::drawn::MAX_POINTS {
            return None;
        }
        let mut p = gc_sim::drawn::DrawnPath {
            len: len as u8,
            corners: self.var_as()?,
            ..Default::default()
        };
        for k in 0..len {
            p.points[k] = (self.var_as::<u16>()? as i16, self.var_as::<u16>()? as i16);
        }
        Some(p)
    }

    pub fn structure(&mut self) -> Option<StructureHandle> {
        Some(StructureHandle {
            index: self.var_as()?,
            generation: self.var_as()?,
        })
    }

    pub fn stats(&mut self) -> Option<UnitStats> {
        let stats = UnitStats {
            speed: self.fx()?,
            turn_rate: self.var_as()?,
            models: self.var_as()?,
            hp_per_model: self.var_as()?,
            files: self.var_as()?,
            file_spacing: self.fx()?,
            rank_spacing: self.fx()?,
            melee_attack: self.u8()?,
            melee_defence: self.u8()?,
            melee_damage: self.var_as()?,
            charge_bonus: self.u8()?,
            range: self.fx()?,
            missile_damage: self.var_as()?,
            reload_ticks: self.var_as()?,
            accuracy: self.u8()?,
            morale: self.u8()?,
            mass: Mass::from_u8(self.u8()?)?,
            reach: false,
            swing_room: false,
            shield: false,
            discipline: false,
            tricks: 0,
        }
        .with_weapons(self.u8()?)?;
        Some(UnitStats {
            tricks: if self.format >= 77 { self.var_as()? } else { 0 },
            ..stats
        })
    }

    /// 0 for none, else the id plus one.
    fn maybe_id(&mut self) -> Option<Option<u16>> {
        let v: u16 = self.var_as()?;
        Some(v.checked_sub(1))
    }

    /// A building as file format `format` wrote it.
    pub fn building(&mut self, format: u16) -> Option<BuildingStats> {
        let mut b = BuildingStats {
            role: Role::from_u8(self.u8()?)?,
            tier: self.u8()?,
            upgrades_from: self.maybe_id()?,
            cost_grub: self.var_as()?,
            cost_marrow: self.var_as()?,
            build_ticks: self.var_as()?,
            hp: self.var_as()?,
            armour: Armour::from_u8(self.u8()?)?,
            width: self.u8()?,
            depth: self.u8()?,
            supply: self.u8()?,
            flags: if format >= 24 {
                self.var_as()?
            } else {
                u16::from(self.u8()?)
            },
            attack: if self.bool()? {
                Some(TowerAttack {
                    range: self.fx()?,
                    damage: self.var_as()?,
                    reload_ticks: self.var_as()?,
                    shots: self.u8()?,
                    shot: TowerShot::Arrows,
                    quirk: Quirk::None,
                })
            } else {
                None
            },
            field: 0,
            tunes: None,
            links: 0,
            twist: gc_sim::structures::WallTwist::None,
            trap: Trap::None,
        };
        if format >= 19 {
            b.field = self.u8()?;
            b.tunes = match self.u8()? {
                0 => None,
                r => Some((Resource::from_u8(r - 1)?, self.u8()?)),
            };
            if format >= 20 {
                b.links = self.u8()?;
            }
            if format >= 42 {
                b.twist = WallTwist::from_u8(self.u8()?)?;
            }
            if format >= 45 {
                let kind = self.u8()?;
                let unit = if kind == Trap::Nest(0).kind() {
                    self.var_as()?
                } else {
                    0
                };
                b.trap = Trap::from_kind(kind, unit)?;
            }
            if format >= 50
                && let Some(a) = &mut b.attack
            {
                a.shot = TowerShot::from_u8(self.u8()?)?;
                let kind = self.u8()?;
                let unit = if kind == Quirk::Raises(0).kind() {
                    self.var_as()?
                } else {
                    0
                };
                a.quirk = Quirk::from_kind(kind, unit)?;
            }
        } else if b.flags & VEINS != 0 {
            // Before fields were data, root-veins reached 15 tiles from a
            // main building and 8 from any other.
            b.field = if b.role == Role::Main { 15 } else { 8 };
        }
        Some(b)
    }

    /// A study (format 78 on).
    pub fn study(&mut self) -> Option<ResearchStats> {
        Some(ResearchStats {
            building: self.var_as()?,
            line: self.u8()?,
            level: self.u8()?,
            tier: self.u8()?,
            cost_grub: self.var_as()?,
            cost_marrow: self.var_as()?,
            ticks: self.var_as()?,
            effect: Effect::from_u8(self.u8()?)?,
        })
    }

    /// A faction power as file format `format` (21 on) wrote it: before 22,
    /// every power was paid from Resonance, and summons came with 23.
    pub fn power(&mut self, format: u16) -> Option<PowerStats> {
        Some(PowerStats {
            tier: self.u8()?,
            cost: self.u8()?,
            meter: if format >= 22 {
                self.meter()?
            } else {
                Meter::Resonance
            },
            cooldown_ticks: self.var_as()?,
            duration_ticks: self.var_as()?,
            effect: match self.u8()? {
                0 => PowerEffect::NotBuilt,
                1 => PowerEffect::Haste {
                    percent: self.u8()?,
                },
                2 => PowerEffect::Shift { to: self.var_as()? },
                3 => PowerEffect::Grant {
                    grub: self.var_as()?,
                },
                4 => PowerEffect::March {
                    percent: self.u8()?,
                },
                5 => PowerEffect::Steadfast {
                    tiles: self.var_as()?,
                },
                6 if format >= 23 => PowerEffect::Summon {
                    unit: self.var_as()?,
                },
                7 if format >= 55 => PowerEffect::Raise {
                    unit: self.var_as()?,
                    tiles: self.u8()?,
                },
                8 if format >= 55 => PowerEffect::Hire {
                    unit: self.var_as()?,
                    tiles: self.u8()?,
                },
                9 if format >= 64 => PowerEffect::Foreclose { tiles: self.u8()? },
                _ => return None,
            },
        })
    }

    /// A faction meter (format 22 on).
    pub fn meter(&mut self) -> Option<Meter> {
        Meter::from_u8(self.u8()?)
    }

    /// A Conquest unit as file format `format` wrote it.
    pub fn conquest_unit(&mut self, format: u16) -> Option<ConquestUnit> {
        let mut u = ConquestUnit {
            breaker: Breaker::from_u8(self.u8()?)?,
            worker: self.bool()?,
            supply: self.u8()?,
            cost_grub: self.var_as()?,
            cost_marrow: self.var_as()?,
            train_ticks: self.var_as()?,
            trained_at: self.maybe_id()?,
            tier: self.u8()?,
            ..ConquestUnit::default()
        };
        if format >= 17 {
            u.hatches = self.bool()?;
            u.consumed = self.bool()?;
        }
        if format >= 18 {
            u.burrows = self.bool()?;
        }
        if format >= 19 {
            u.builds_only = self.bool()?;
        }
        if format >= 39 {
            u.mans_walls = self.bool()?;
        }
        if format >= 24 {
            u.trade_base = self.var_as()?;
            u.trade_tenths = self.var_as()?;
            u.cannot_bank = self.var_as()?;
        }
        if format >= 30 {
            for i in 0..3 {
                u.clearing.pace[i] = self.var_as()?;
                u.clearing.pays[i] = self.u8()?;
            }
            u.clearing.burns = self.bool()?;
        }
        if format >= 47 {
            u.gather_percent = self.var_as()?;
        }
        if format >= 51 {
            u.clearing.fells = self.bool()?;
        }
        if format >= 55 {
            u.evolves_from = self.maybe_id()?;
            u.unlocked_at = self.maybe_id()?;
            u.undead = self.bool()?;
        }
        if format >= 56 && self.bool()? {
            u.hero = Some(gc_sim::heroes::HeroGrowth {
                hp: self.var_as()?,
                melee: self.var_as()?,
                missile: self.var_as()?,
            });
        }
        if format >= 59 {
            u.kit = match self.u8()? {
                0 => None,
                k => Some(gc_sim::abilities::HeroKit {
                    kit: gc_sim::abilities::Kit::from_u8(k - 1)?,
                    summons: self.maybe_id()?,
                }),
            };
        }
        if format >= 74 {
            u.engine = gc_sim::siege_kit::Engine::from_u8(self.u8()?);
            u.kit_twist = gc_sim::siege_kit::KitTwist::from_u8(self.u8()?);
            u.raises = self.maybe_id()?;
            u.camp = self.maybe_id()?;
        }
        Some(u)
    }

    /// What a hero's cast is aimed at (format 58 on).
    pub fn cast_target(&mut self) -> Option<CastTarget> {
        Some(match self.u8()? {
            0 => CastTarget::Hero,
            1 => CastTarget::Point(self.vec()?),
            2 => CastTarget::Regiment(self.handle()?),
            _ => return None,
        })
    }

    /// A caravan's trade post (format 24 on).
    pub fn trade_post(&mut self) -> Option<TradePost> {
        Some(match self.u8()? {
            0 => TradePost::Hamlet(self.var_as()?),
            1 => TradePost::Structure(self.structure()?),
            _ => return None,
        })
    }

    pub fn node(&mut self) -> Option<NodeSetup> {
        Some(NodeSetup {
            resource: Resource::from_u8(self.u8()?)?,
            at: self.vec()?,
            amount: self.var_as()?,
        })
    }

    pub fn command(&mut self) -> Option<PlayerCommand> {
        let player = self.u8()?;
        let command = match self.u8()? {
            0 => Command::SpawnRegiment {
                unit: self.var_as()?,
                position: self.vec()?,
                facing: Angle(self.var_as()?),
            },
            tag @ (1 | 52) => Command::MoveTo {
                regiment: self.handle()?,
                target: self.vec()?,
                facing: self.opt_angle()?,
                files: self.var_as()?,
                pace: self.fx()?,
                brigade: if tag == 52 { self.var_as()? } else { 0 },
            },
            2 => Command::Attack {
                regiment: self.handle()?,
                target: self.handle()?,
            },
            tag @ (41 | 53) => Command::AttackMove {
                regiment: self.handle()?,
                target: self.vec()?,
                facing: self.opt_angle()?,
                files: self.var_as()?,
                pace: self.fx()?,
                brigade: if tag == 53 { self.var_as()? } else { 0 },
            },
            42 => Command::Then {
                regiment: self.handle()?,
                step: match self.u8()? {
                    tag @ (0 | 1 | 3 | 4) => Step::Move {
                        target: self.vec()?,
                        facing: self.opt_angle()?,
                        files: self.var_as()?,
                        pace: self.fx()?,
                        hunt: tag % 3 == 1,
                        brigade: if tag >= 3 { self.var_as()? } else { 0 },
                    },
                    2 => Step::Attack {
                        target: self.handle()?,
                    },
                    _ => return None,
                },
            },
            3 => Command::RemoveRegiment {
                regiment: self.handle()?,
            },
            4 => Command::TuneUnit {
                unit: self.var_as()?,
                stats: self.stats()?,
            },
            5 => Command::SetFormation {
                regiment: self.handle()?,
                formation: Formation::from_u8(self.u8()?)?,
            },
            6 => Command::DeployZone {
                center: self.vec()?,
                radius: self.fx()?,
            },
            7 => Command::Ready,
            48 => Command::Concede,
            54 => Command::Evolve {
                regiment: self.handle()?,
                into: self.var_as()?,
            },
            56 => Command::Ransom {
                from: self.u8()?,
                unit: self.var_as()?,
            },
            57 => Command::Recruit {
                from: self.u8()?,
                unit: self.var_as()?,
            },
            58 => Command::Execute {
                stockade: self.structure()?,
            },
            59 => Command::SpawnHero {
                unit: self.var_as()?,
                position: self.vec()?,
                facing: Angle(self.var_as()?),
                level: self.u8()?,
            },
            tag @ (8 | 25) => Command::SpawnStructure {
                building: self.var_as()?,
                tile: (self.var_as::<u16>()? as i16, self.var_as::<u16>()? as i16),
                turn: if tag == 25 { self.u8()? } else { 0 },
            },
            9 => Command::AttackStructure {
                regiment: self.handle()?,
                structure: self.structure()?,
            },
            10 => Command::RemoveStructure {
                structure: self.structure()?,
            },
            11 => Command::Gather {
                regiment: self.handle()?,
                node: self.var_as()?,
            },
            tag @ (12 | 26) => Command::Build {
                regiment: self.handle()?,
                building: self.var_as()?,
                tile: (self.var_as::<u16>()? as i16, self.var_as::<u16>()? as i16),
                turn: if tag == 26 { self.u8()? } else { 0 },
            },
            27 => Command::Clear {
                regiment: self.handle()?,
                tile: (self.var_as::<u16>()? as i16, self.var_as::<u16>()? as i16),
                size: (self.u8()?, self.u8()?),
            },
            46 => Command::Fell {
                regiment: self.handle()?,
                tile: (self.var_as::<u16>()? as i16, self.var_as::<u16>()? as i16),
                size: (self.u8()?, self.u8()?),
            },
            47 => Command::Dump {
                regiment: self.handle()?,
                tile: (self.var_as::<u16>()? as i16, self.var_as::<u16>()? as i16),
            },
            23 => Command::Trade {
                regiment: self.handle()?,
                post: self.trade_post()?,
            },
            13 => Command::Construct {
                regiment: self.handle()?,
                structure: self.structure()?,
            },
            14 => Command::CallOff {
                structure: self.structure()?,
            },
            15 => Command::Train {
                structure: self.structure()?,
                unit: self.var_as()?,
            },
            16 => Command::Untrain {
                structure: self.structure()?,
            },
            17 => Command::Upgrade {
                structure: self.structure()?,
            },
            18 => Command::Rally {
                structure: self.structure()?,
                at: self.vec()?,
            },
            19 => Command::FallBack {
                regiment: self.handle()?,
            },
            20 => Command::Brace {
                regiment: self.handle()?,
                on: self.bool()?,
            },
            21 => Command::HandOver { to: self.u8()? },
            36 => Command::Torches {
                regiment: self.handle()?,
                lit: self.bool()?,
            },
            39 => Command::Burn {
                regiment: self.handle()?,
            },
            49 => Command::Hold {
                regiment: self.handle()?,
                on: self.bool()?,
            },
            50 => Command::Skirmish {
                regiment: self.handle()?,
                on: self.bool()?,
            },
            51 => Command::Run {
                regiment: self.handle()?,
            },
            tag @ (29 | 30) => Command::BuildWall {
                regiment: if tag == 29 {
                    Some(self.handle()?)
                } else {
                    None
                },
                building: self.var_as()?,
                from: (self.var_as::<u16>()? as i16, self.var_as::<u16>()? as i16),
                to: (self.var_as::<u16>()? as i16, self.var_as::<u16>()? as i16),
            },
            tag @ (43 | 44) => Command::DrawLine {
                regiment: if tag == 43 {
                    Some(self.handle()?)
                } else {
                    None
                },
                building: self.var_as()?,
                path: self.path()?,
                width: self.u8()?,
            },
            45 => Command::PlanLine {
                building: self.var_as()?,
                path: self.path()?,
            },
            31 => Command::PlanWall {
                building: self.var_as()?,
                from: (self.var_as::<u16>()? as i16, self.var_as::<u16>()? as i16),
                to: (self.var_as::<u16>()? as i16, self.var_as::<u16>()? as i16),
            },
            32 => Command::DropPlan {
                from: (self.var_as::<u16>()? as i16, self.var_as::<u16>()? as i16),
                to: (self.var_as::<u16>()? as i16, self.var_as::<u16>()? as i16),
            },
            33 => Command::WorkPlan {
                regiment: self.handle()?,
            },
            37 => Command::ManWall {
                regiment: self.handle()?,
                structure: self.structure()?,
            },
            38 => Command::Climb {
                regiment: self.handle()?,
                structure: self.structure()?,
            },
            40 => Command::PlantStakes {
                regiment: self.handle()?,
                building: self.var_as()?,
            },
            tag @ (34 | 35) => Command::RaiseWall {
                structure: self.structure()?,
                regiment: if tag == 34 {
                    Some(self.handle()?)
                } else {
                    None
                },
            },
            74 => Command::Spillway {
                structure: self.structure()?,
                open: self.bool()?,
            },
            77 => Command::LeaveWall {
                structure: self.structure()?,
            },
            28 => Command::SetGate {
                structure: self.structure()?,
                mode: gc_sim::gates::GateMode::from_u8(self.u8()?)?,
            },
            24 => Command::FocusTower {
                structure: self.structure()?,
                target: match self.u8()? {
                    0 => None,
                    1 => Some(self.handle()?),
                    _ => return None,
                },
            },
            55 => Command::Cast {
                regiment: self.handle()?,
                ability: self.u8()?,
                target: self.cast_target()?,
            },
            60 => Command::Steer {
                regiment: self.handle()?,
                move_heading: Angle(self.var_as()?),
                face: Angle(self.var_as()?),
                gait: match self.u8()? {
                    0 => Gait::Stop,
                    1 => Gait::Walk,
                    2 => Gait::Sprint,
                    3 => Gait::Dodge,
                    _ => return None,
                },
                seq: self.u8()?,
            },
            61 => Command::Strike {
                regiment: self.handle()?,
                aim: Angle(self.var_as()?),
                power: match self.u8()? {
                    0 => Power::Light,
                    1 => Power::Heavy,
                    _ => return None,
                },
            },
            62 => Command::Guard {
                regiment: self.handle()?,
                up: match self.u8()? {
                    0 => false,
                    1 => true,
                    _ => return None,
                },
            },
            63 => Command::Barter {
                trader: self.handle()?,
                hamlet: self.u8()?,
                buy: self.bool()?,
            },
            64 => Command::Gift {
                hamlet: self.u8()?,
                lots: self.u8()?,
            },
            65 => Command::Hire {
                hamlet: self.u8()?,
                kind: self.u8()?,
            },
            66 => Command::Dismiss {
                regiment: self.handle()?,
            },
            67 => Command::Rumour {
                hamlet: self.u8()?,
                at: self.vec()?,
            },
            68 => Command::BuyItem {
                hero: self.handle()?,
                hamlet: self.u8()?,
                slot: self.u8()?,
            },
            69 => Command::Rob { site: self.u8()? },
            79 => Command::KeepGrain,
            70 => Command::HireCompany {
                company: self.u8()?,
            },
            71 => Command::DismissCompany {
                company: self.u8()?,
            },
            72 => Command::Outbid {
                company: self.u8()?,
            },
            75 => Command::LightBeacon { beacon: self.u8()? },
            78 => Command::Council {
                what: self.u8()?,
                at: self.vec()?,
            },
            76 => Command::Research {
                structure: self.structure()?,
                item: self.u8()?,
            },
            73 => Command::SpawnCopy {
                unit: self.var_as()?,
                position: self.vec()?,
                facing: Angle(self.var_as()?),
                files: self.var_as()?,
                models: self.var_as()?,
                rank: self.u8()?,
                lore: Lore(if self.format >= 78 { self.var_as()? } else { 0 }),
                level: self.u8()?,
                items: {
                    let mut items = [None; gc_sim::items::SLOTS];
                    for item in &mut items {
                        *item = Some(self.u8()?).filter(|&i| i != u8::MAX);
                    }
                    items
                },
            },
            22 => Command::UsePower {
                power: self.u8()?,
                target: match self.u8()? {
                    0 => PowerTarget::Structure(self.structure()?),
                    1 => PowerTarget::Regiment(self.handle()?),
                    2 => PowerTarget::Shift {
                        regiment: self.handle()?,
                        to: self.structure()?,
                    },
                    3 => PowerTarget::Caster,
                    4 => PowerTarget::Point(self.vec()?),
                    _ => return None,
                },
            },
            _ => return None,
        };
        Some(PlayerCommand { player, command })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A building's flags were a byte before format 24 and are a
    /// variable-length number after it (the Waystation's trade post flag is
    /// bit 256); a number under 128 takes one byte either way, so a file of
    /// format 23 reads as it did.
    #[test]
    fn a_buildings_flags_read_as_older_formats_wrote_them() {
        let building = |flags| BuildingStats {
            role: Role::Outpost,
            tier: 1,
            upgrades_from: None,
            cost_grub: 200,
            cost_marrow: 0,
            build_ticks: 1200,
            hp: 1200,
            armour: Armour::Structure,
            width: 4,
            depth: 4,
            supply: 0,
            flags,
            attack: None,
            field: 0,
            tunes: None,
            links: 0,
            twist: gc_sim::structures::WallTwist::None,
            trap: gc_sim::structures::Trap::None,
        };
        let drop_off_marrow = 2;
        let trade_post = gc_sim::structures::TRADE_POST;
        for (flags, formats) in [
            (drop_off_marrow, 23..=24),
            (drop_off_marrow | trade_post, 24..=24),
        ] {
            let mut w = Writer::default();
            w.building(&building(flags));
            for format in formats {
                let mut r = Reader::new(&w.buf);
                let read = r.building(format).expect("it reads");
                assert_eq!(read.flags, flags, "format {format}");
                // All but the twist and trap bytes, which came in formats
                // 42 and 45.
                assert_eq!(r.remaining(), 2, "format {format}");
            }
        }
        // A flag past a byte takes two.
        let mut one = Writer::default();
        one.building(&building(drop_off_marrow));
        let mut two = Writer::default();
        two.building(&building(trade_post));
        assert_eq!(two.buf.len(), one.buf.len() + 1);
    }

    #[test]
    fn deployment_and_building_commands_round_trip() {
        let h = gc_sim::RegimentHandle {
            index: 6,
            generation: 2,
        };
        let commands = [
            Command::AttackMove {
                regiment: h,
                target: FxVec2::from_ints(-3, 90),
                facing: Some(Angle(77)),
                files: 6,
                pace: Fx::from_raw(9),
                brigade: 0,
            },
            Command::Then {
                regiment: h,
                step: Step::Move {
                    target: FxVec2::from_ints(5, 5),
                    facing: None,
                    files: 0,
                    pace: Fx::ZERO,
                    hunt: false,
                    brigade: 0,
                },
            },
            Command::Then {
                regiment: h,
                step: Step::Attack { target: h },
            },
            Command::DeployZone {
                center: FxVec2::from_ints(40, -7),
                radius: Fx::from_int(30),
            },
            Command::Ready,
            Command::Concede,
            Command::Evolve {
                regiment: h,
                into: 3,
            },
            Command::Ransom { from: 2, unit: 5 },
            Command::Recruit { from: 1, unit: 6 },
            Command::Steer {
                regiment: h,
                move_heading: Angle(65535),
                face: Angle(300),
                gait: Gait::Sprint,
                seq: 250,
            },
            Command::Steer {
                regiment: h,
                move_heading: Angle(0),
                face: Angle(0x8000),
                gait: Gait::Dodge,
                seq: 0,
            },
            Command::Steer {
                regiment: h,
                move_heading: Angle(1),
                face: Angle(2),
                gait: Gait::Stop,
                seq: 1,
            },
            Command::Steer {
                regiment: h,
                move_heading: Angle(3),
                face: Angle(4),
                gait: Gait::Walk,
                seq: 2,
            },
            Command::Strike {
                regiment: h,
                aim: Angle(0xBEEF),
                power: Power::Light,
            },
            Command::Strike {
                regiment: h,
                aim: Angle(7),
                power: Power::Heavy,
            },
            Command::Guard {
                regiment: h,
                up: true,
            },
            Command::Guard {
                regiment: h,
                up: false,
            },
            Command::SpawnHero {
                unit: 9,
                position: FxVec2::from_ints(12, -3),
                facing: Angle(4096),
                level: 7,
            },
            Command::Execute {
                stockade: StructureHandle {
                    index: 3,
                    generation: 2,
                },
            },
            Command::Barter {
                trader: h,
                hamlet: 3,
                buy: true,
            },
            Command::Gift {
                hamlet: 15,
                lots: 4,
            },
            Command::Hire { hamlet: 2, kind: 3 },
            Command::Dismiss { regiment: h },
            Command::Rumour {
                hamlet: 7,
                at: FxVec2::from_ints(-40, 300),
            },
            Command::BuyItem {
                hero: h,
                hamlet: 1,
                slot: 3,
            },
            Command::Rob { site: 2 },
            Command::KeepGrain,
            Command::HireCompany { company: 0 },
            Command::DismissCompany { company: 1 },
            Command::Outbid { company: 2 },
            Command::LightBeacon { beacon: 1 },
            Command::Council {
                what: 3,
                at: FxVec2::from_ints(70, -2),
            },
            Command::Research {
                structure: StructureHandle {
                    index: 3,
                    generation: 1,
                },
                item: 47,
            },
            Command::SpawnCopy {
                unit: 11,
                position: FxVec2::from_ints(30, 41),
                facing: Angle(2048),
                files: 8,
                models: 23,
                rank: 2,
                lore: Lore(0b1_0110),
                level: 0,
                items: [None; gc_sim::items::SLOTS],
            },
            Command::SpawnCopy {
                unit: 9,
                position: FxVec2::from_ints(-5, 6),
                facing: Angle(0),
                files: 1,
                models: 1,
                rank: 0,
                lore: Lore(0),
                level: 6,
                items: [Some(3), None, Some(0)],
            },
            Command::SpawnStructure {
                building: 3,
                tile: (-2, 140),
                turn: 0,
            },
            Command::SpawnStructure {
                building: 4,
                tile: (12, 7),
                turn: 3,
            },
            Command::AttackStructure {
                regiment: RegimentHandle {
                    index: 5,
                    generation: 2,
                },
                structure: StructureHandle {
                    index: 900,
                    generation: 7,
                },
            },
            Command::RemoveStructure {
                structure: StructureHandle {
                    index: 1,
                    generation: 0,
                },
            },
            Command::Gather {
                regiment: RegimentHandle {
                    index: 7,
                    generation: 3,
                },
                node: 65_535,
            },
            Command::Trade {
                regiment: RegimentHandle {
                    index: 7,
                    generation: 3,
                },
                post: TradePost::Hamlet(300),
            },
            Command::Trade {
                regiment: RegimentHandle {
                    index: 8,
                    generation: 0,
                },
                post: TradePost::Structure(StructureHandle {
                    index: 12,
                    generation: 5,
                }),
            },
            Command::Build {
                regiment: RegimentHandle {
                    index: 8,
                    generation: 1,
                },
                building: 2,
                tile: (40, -5),
                turn: 0,
            },
            Command::Build {
                regiment: RegimentHandle {
                    index: 8,
                    generation: 1,
                },
                building: 2,
                tile: (40, -5),
                turn: 1,
            },
            Command::Clear {
                regiment: RegimentHandle {
                    index: 8,
                    generation: 1,
                },
                tile: (12, -3),
                size: (16, 1),
            },
            Command::Fell {
                regiment: RegimentHandle {
                    index: 8,
                    generation: 1,
                },
                tile: (12, 30),
                size: (2, 3),
            },
            Command::Dump {
                regiment: RegimentHandle {
                    index: 9,
                    generation: 2,
                },
                tile: (-4, 200),
            },
            Command::Construct {
                regiment: RegimentHandle {
                    index: 9,
                    generation: 0,
                },
                structure: StructureHandle {
                    index: 3,
                    generation: 4,
                },
            },
            Command::CallOff {
                structure: StructureHandle {
                    index: 900,
                    generation: 7,
                },
            },
            Command::SetGate {
                structure: StructureHandle {
                    index: 4,
                    generation: 2,
                },
                mode: gc_sim::gates::GateMode::Open,
            },
            Command::LeaveWall {
                structure: StructureHandle {
                    index: 5,
                    generation: 1,
                },
            },
            Command::Spillway {
                structure: StructureHandle {
                    index: 6,
                    generation: 1,
                },
                open: true,
            },
            Command::BuildWall {
                regiment: Some(RegimentHandle {
                    index: 8,
                    generation: 1,
                }),
                building: 2,
                from: (40, -5),
                to: (12, 3),
            },
            Command::BuildWall {
                regiment: None,
                building: 5,
                from: (3, 9),
                to: (9, 3),
            },
            Command::DrawLine {
                regiment: Some(RegimentHandle {
                    index: 3,
                    generation: 2,
                }),
                building: 7,
                path: gc_sim::drawn::DrawnPath::new(&[(1, 3), (-9, 40), (61, 22)], |k| k == 1)
                    .unwrap(),
                width: 3,
            },
            Command::DrawLine {
                regiment: None,
                building: 2,
                path: gc_sim::drawn::DrawnPath::straight((4, 4), (9, 2)),
                width: 1,
            },
            Command::PlanLine {
                building: 5,
                path: gc_sim::drawn::DrawnPath::new(
                    &[(1, 1), (9, 1), (9, 9), (1, 9), (1, 1)],
                    |_| false,
                )
                .unwrap(),
            },
            Command::RaiseWall {
                structure: StructureHandle {
                    index: 6,
                    generation: 1,
                },
                regiment: Some(RegimentHandle {
                    index: 2,
                    generation: 3,
                }),
            },
            Command::RaiseWall {
                structure: StructureHandle {
                    index: 7,
                    generation: 0,
                },
                regiment: None,
            },
            Command::Torches {
                regiment: RegimentHandle {
                    index: 4,
                    generation: 2,
                },
                lit: true,
            },
            Command::Burn {
                regiment: RegimentHandle {
                    index: 6,
                    generation: 1,
                },
            },
            Command::Hold {
                regiment: RegimentHandle {
                    index: 3,
                    generation: 1,
                },
                on: true,
            },
            Command::Skirmish {
                regiment: RegimentHandle {
                    index: 5,
                    generation: 0,
                },
                on: false,
            },
            Command::Run {
                regiment: RegimentHandle {
                    index: 8,
                    generation: 2,
                },
            },
            Command::SetFormation {
                regiment: RegimentHandle {
                    index: 1,
                    generation: 0,
                },
                formation: Formation::Wedge,
            },
            Command::PlanWall {
                building: 2,
                from: (-4, 7),
                to: (20, 7),
            },
            Command::DropPlan {
                from: (1, 2),
                to: (3, -4),
            },
            Command::WorkPlan {
                regiment: RegimentHandle {
                    index: 9,
                    generation: 3,
                },
            },
            Command::Climb {
                regiment: RegimentHandle {
                    index: 5,
                    generation: 1,
                },
                structure: StructureHandle {
                    index: 13,
                    generation: 4,
                },
            },
            Command::PlantStakes {
                regiment: RegimentHandle {
                    index: 6,
                    generation: 2,
                },
                building: 41,
            },
            Command::ManWall {
                regiment: RegimentHandle {
                    index: 4,
                    generation: 2,
                },
                structure: StructureHandle {
                    index: 12,
                    generation: 5,
                },
            },
            Command::FocusTower {
                structure: StructureHandle {
                    index: 4,
                    generation: 2,
                },
                target: Some(RegimentHandle {
                    index: 11,
                    generation: 6,
                }),
            },
            Command::FocusTower {
                structure: StructureHandle {
                    index: 4,
                    generation: 2,
                },
                target: None,
            },
            Command::Train {
                structure: StructureHandle {
                    index: 2,
                    generation: 1,
                },
                unit: 13,
            },
            Command::Untrain {
                structure: StructureHandle {
                    index: 2,
                    generation: 1,
                },
            },
            Command::Upgrade {
                structure: StructureHandle {
                    index: 0,
                    generation: 65535,
                },
            },
            Command::Rally {
                structure: StructureHandle {
                    index: 1,
                    generation: 2,
                },
                at: FxVec2::from_ints(-8, 120),
            },
            Command::HandOver { to: 3 },
        ];
        let mut w = Writer::default();
        for command in commands {
            w.command(&PlayerCommand { player: 2, command });
        }
        let mut r = Reader::new(&w.buf);
        for command in commands {
            assert_eq!(r.command(), Some(PlayerCommand { player: 2, command }));
        }
        assert_eq!(r.remaining(), 0);
    }
}
