//! Byte encoding: little helpers for writing and reading packets, and the
//! compact form of simulation commands (docs/11-networking.md, "Bandwidth").
//!
//! Integers are LEB128 varints (signed ones zigzagged first), so small
//! numbers cost one byte. Readers never panic on bad input: every read
//! returns `None` once the bytes run out or make no sense, and a packet that
//! fails to decode is dropped.

use gc_fixed::{Angle, Fx, FxVec2};
use gc_sim::abilities::CastTarget;
use gc_sim::orders::Step;
use gc_sim::research::Lore;
use gc_sim::steering::{Gait, Power};
use gc_sim::{
    Command, Formation, Mass, PlayerCommand, PowerTarget, RegimentHandle, StructureHandle,
    TradePost, UnitStats,
};

#[derive(Default)]
pub struct Writer {
    pub buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Writer {
        Writer::default()
    }

    pub fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn bool(&mut self, v: bool) {
        self.u8(u8::from(v));
    }

    pub fn var(&mut self, mut v: u64) {
        while v >= 0x80 {
            self.buf.push(v as u8 | 0x80);
            v >>= 7;
        }
        self.buf.push(v as u8);
    }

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

    pub fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
    }

    pub fn fx(&mut self, v: Fx) {
        self.ivar(i64::from(v.raw()));
    }

    pub fn vec(&mut self, v: FxVec2) {
        self.fx(v.x);
        self.fx(v.y);
    }

    /// An angle as two bytes, low first (a steering order's angles are
    /// quantised to fill them, so a varint would only cost a third byte).
    pub fn angle(&mut self, a: Angle) {
        self.buf.extend_from_slice(&a.0.to_le_bytes());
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
}

pub struct Reader<'a> {
    buf: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Reader<'a> {
        Reader { buf }
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn u8(&mut self) -> Option<u8> {
        let (&b, rest) = self.buf.split_first()?;
        self.buf = rest;
        Some(b)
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

    /// A varint that must fit in `T`.
    pub fn var_as<T: TryFrom<u64>>(&mut self) -> Option<T> {
        T::try_from(self.var()?).ok()
    }

    pub fn ivar(&mut self) -> Option<i64> {
        let v = self.var()?;
        Some((v >> 1) as i64 ^ -((v & 1) as i64))
    }

    pub fn u64(&mut self) -> Option<u64> {
        let b = self.take(8)?;
        Some(u64::from_le_bytes(b.try_into().ok()?))
    }

    pub fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if n > self.buf.len() {
            return None;
        }
        let (head, rest) = self.buf.split_at(n);
        self.buf = rest;
        Some(head)
    }

    pub fn bytes(&mut self) -> Option<&'a [u8]> {
        let n = self.var_as::<usize>()?;
        self.take(n)
    }

    pub fn str(&mut self) -> Option<String> {
        String::from_utf8(self.bytes()?.to_vec()).ok()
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

    /// An angle, as [`Writer::angle`] wrote it.
    pub fn angle(&mut self) -> Option<Angle> {
        Some(Angle(u16::from_le_bytes(self.array::<2>()?)))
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
}

fn write_stats(w: &mut Writer, s: &UnitStats) {
    w.fx(s.speed);
    w.var(u64::from(s.turn_rate));
    w.var(u64::from(s.models));
    w.var(u64::from(s.hp_per_model));
    w.var(u64::from(s.files));
    w.fx(s.file_spacing);
    w.fx(s.rank_spacing);
    w.u8(s.melee_attack);
    w.u8(s.melee_defence);
    w.var(u64::from(s.melee_damage));
    w.u8(s.charge_bonus);
    w.fx(s.range);
    w.var(u64::from(s.missile_damage));
    w.var(u64::from(s.reload_ticks));
    w.u8(s.accuracy);
    w.u8(s.morale);
    w.u8(s.mass as u8);
    w.u8(s.weapons());
    w.var(s.tricks);
}

fn read_stats(r: &mut Reader) -> Option<UnitStats> {
    let stats = UnitStats {
        speed: r.fx()?,
        turn_rate: r.var_as()?,
        models: r.var_as()?,
        hp_per_model: r.var_as()?,
        files: r.var_as()?,
        file_spacing: r.fx()?,
        rank_spacing: r.fx()?,
        melee_attack: r.u8()?,
        melee_defence: r.u8()?,
        melee_damage: r.var_as()?,
        charge_bonus: r.u8()?,
        range: r.fx()?,
        missile_damage: r.var_as()?,
        reload_ticks: r.var_as()?,
        accuracy: r.u8()?,
        morale: r.u8()?,
        mass: Mass::from_u8(r.u8()?)?,
        reach: false,
        swing_room: false,
        shield: false,
        discipline: false,
        tricks: 0,
    }
    .with_weapons(r.u8()?)?;
    Some(UnitStats {
        tricks: r.var_as()?,
        ..stats
    })
}

pub fn write_command(w: &mut Writer, c: &Command) {
    match *c {
        Command::SpawnRegiment {
            unit,
            position,
            facing,
        } => {
            w.u8(0);
            w.var(u64::from(unit));
            w.vec(position);
            w.var(u64::from(facing.0));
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
            w.u8(if brigade == 0 { 1 } else { 50 });
            w.handle(regiment);
            w.vec(target);
            w.opt_angle(facing);
            w.var(u64::from(files));
            w.fx(pace);
            if brigade != 0 {
                w.var(u64::from(brigade));
            }
        }
        Command::Attack { regiment, target } => {
            w.u8(2);
            w.handle(regiment);
            w.handle(target);
        }
        Command::AttackMove {
            regiment,
            target,
            facing,
            files,
            pace,
            brigade,
        } => {
            w.u8(if brigade == 0 { 41 } else { 51 });
            w.handle(regiment);
            w.vec(target);
            w.opt_angle(facing);
            w.var(u64::from(files));
            w.fx(pace);
            if brigade != 0 {
                w.var(u64::from(brigade));
            }
        }
        Command::Then { regiment, step } => {
            w.u8(42);
            w.handle(regiment);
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
                    w.u8(u8::from(hunt) + if brigade == 0 { 0 } else { 3 });
                    w.vec(target);
                    w.opt_angle(facing);
                    w.var(u64::from(files));
                    w.fx(pace);
                    if brigade != 0 {
                        w.var(u64::from(brigade));
                    }
                }
                Step::Attack { target } => {
                    w.u8(2);
                    w.handle(target);
                }
            }
        }
        Command::RemoveRegiment { regiment } => {
            w.u8(3);
            w.handle(regiment);
        }
        Command::TuneUnit { unit, stats } => {
            w.u8(4);
            w.var(u64::from(unit));
            write_stats(w, &stats);
        }
        Command::SetFormation {
            regiment,
            formation,
        } => {
            w.u8(5);
            w.handle(regiment);
            w.u8(formation as u8);
        }
        Command::DeployZone { center, radius } => {
            w.u8(6);
            w.vec(center);
            w.fx(radius);
        }
        Command::Ready => w.u8(7),
        Command::Concede => w.u8(46),
        Command::Evolve { regiment, into } => {
            w.u8(52);
            w.handle(regiment);
            w.var(u64::from(into));
        }
        Command::Ransom { from, unit } => {
            w.u8(54);
            w.u8(from);
            w.var(u64::from(unit));
        }
        Command::Recruit { from, unit } => {
            w.u8(55);
            w.u8(from);
            w.var(u64::from(unit));
        }
        Command::Execute { stockade } => {
            w.u8(56);
            w.structure(stockade);
        }
        Command::SpawnHero {
            unit,
            position,
            facing,
            level,
        } => {
            w.u8(57);
            w.var(u64::from(unit));
            w.vec(position);
            w.var(u64::from(facing.0));
            w.u8(level);
        }
        Command::SpawnStructure {
            building,
            tile,
            turn,
        } => {
            w.u8(8);
            w.var(u64::from(building));
            // Two's complement, so tiles off the map's north-west edge
            // still travel (and are refused by the sim).
            w.var(u64::from(tile.0 as u16));
            w.var(u64::from(tile.1 as u16));
            w.u8(turn);
        }
        Command::AttackStructure {
            regiment,
            structure,
        } => {
            w.u8(9);
            w.handle(regiment);
            w.structure(structure);
        }
        Command::RemoveStructure { structure } => {
            w.u8(10);
            w.structure(structure);
        }
        Command::Gather { regiment, node } => {
            w.u8(11);
            w.handle(regiment);
            w.var(u64::from(node));
        }
        Command::Trade { regiment, post } => {
            w.u8(23);
            w.handle(regiment);
            match post {
                TradePost::Hamlet(i) => {
                    w.u8(0);
                    w.var(u64::from(i));
                }
                TradePost::Structure(h) => {
                    w.u8(1);
                    w.structure(h);
                }
            }
        }
        Command::Build {
            regiment,
            building,
            tile,
            turn,
        } => {
            w.u8(12);
            w.handle(regiment);
            w.var(u64::from(building));
            w.var(u64::from(tile.0 as u16));
            w.var(u64::from(tile.1 as u16));
            w.u8(turn);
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
            w.u8(if matches!(*c, Command::Fell { .. }) {
                44
            } else {
                25
            });
            w.handle(regiment);
            w.var(u64::from(tile.0 as u16));
            w.var(u64::from(tile.1 as u16));
            w.u8(size.0);
            w.u8(size.1);
        }
        Command::Dump { regiment, tile } => {
            w.u8(45);
            w.handle(regiment);
            w.var(u64::from(tile.0 as u16));
            w.var(u64::from(tile.1 as u16));
        }
        Command::Construct {
            regiment,
            structure,
        } => {
            w.u8(13);
            w.handle(regiment);
            w.structure(structure);
        }
        Command::CallOff { structure } => {
            w.u8(14);
            w.structure(structure);
        }
        Command::Train { structure, unit } => {
            w.u8(15);
            w.structure(structure);
            w.var(u64::from(unit));
        }
        Command::Untrain { structure } => {
            w.u8(16);
            w.structure(structure);
        }
        Command::Upgrade { structure } => {
            w.u8(17);
            w.structure(structure);
        }
        Command::Research { structure, item } => {
            w.u8(74);
            w.structure(structure);
            w.u8(item);
        }
        Command::Rally { structure, at } => {
            w.u8(18);
            w.structure(structure);
            w.vec(at);
        }
        Command::FallBack { regiment } => {
            w.u8(19);
            w.handle(regiment);
        }
        Command::Brace { regiment, on } => {
            w.u8(20);
            w.handle(regiment);
            w.bool(on);
        }
        Command::Hold { regiment, on } => {
            w.u8(47);
            w.handle(regiment);
            w.bool(on);
        }
        Command::Skirmish { regiment, on } => {
            w.u8(48);
            w.handle(regiment);
            w.bool(on);
        }
        Command::Run { regiment } => {
            w.u8(49);
            w.handle(regiment);
        }
        Command::HandOver { to } => {
            w.u8(21);
            w.u8(to);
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
                    w.u8(27);
                    w.handle(r);
                }
                None => w.u8(28),
            }
            w.var(u64::from(building));
            for v in [from.0, from.1, to.0, to.1] {
                w.var(u64::from(v as u16));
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
                    w.u8(39);
                    w.handle(r);
                }
                None => w.u8(40),
            }
            w.var(u64::from(building));
            w.path(&path);
            w.u8(width);
        }
        Command::PlanLine { building, path } => {
            w.u8(43);
            w.var(u64::from(building));
            w.path(&path);
        }
        Command::PlanWall { building, from, to } => {
            w.u8(29);
            w.var(u64::from(building));
            for v in [from.0, from.1, to.0, to.1] {
                w.var(u64::from(v as u16));
            }
        }
        Command::DropPlan { from, to } => {
            w.u8(30);
            for v in [from.0, from.1, to.0, to.1] {
                w.var(u64::from(v as u16));
            }
        }
        Command::WorkPlan { regiment } => {
            w.u8(31);
            w.handle(regiment);
        }
        Command::ManWall {
            regiment,
            structure,
        } => {
            w.u8(35);
            w.handle(regiment);
            w.structure(structure);
        }
        Command::Climb {
            regiment,
            structure,
        } => {
            w.u8(36);
            w.handle(regiment);
            w.structure(structure);
        }
        Command::PlantStakes { regiment, building } => {
            w.u8(38);
            w.handle(regiment);
            w.var(u64::from(building));
        }
        Command::RaiseWall {
            structure,
            regiment,
        } => {
            // A grown wall, with no worker, has a tag of its own.
            w.u8(if regiment.is_some() { 32 } else { 33 });
            w.structure(structure);
            if let Some(h) = regiment {
                w.handle(h);
            }
        }
        Command::Torches { regiment, lit } => {
            w.u8(34);
            w.handle(regiment);
            w.bool(lit);
        }
        Command::Burn { regiment } => {
            w.u8(37);
            w.handle(regiment);
        }
        Command::Spillway { structure, open } => {
            w.u8(72);
            w.structure(structure);
            w.bool(open);
        }
        Command::LeaveWall { structure } => {
            w.u8(75);
            w.structure(structure);
        }
        Command::SetGate { structure, mode } => {
            w.u8(26);
            w.structure(structure);
            w.u8(mode as u8);
        }
        Command::FocusTower { structure, target } => {
            w.u8(24);
            w.structure(structure);
            match target {
                None => w.u8(0),
                Some(h) => {
                    w.u8(1);
                    w.handle(h);
                }
            }
        }
        Command::Cast {
            regiment,
            ability,
            target,
        } => {
            w.u8(53);
            w.handle(regiment);
            w.u8(ability);
            match target {
                CastTarget::Hero => w.u8(0),
                CastTarget::Point(at) => {
                    w.u8(1);
                    w.vec(at);
                }
                CastTarget::Regiment(h) => {
                    w.u8(2);
                    w.handle(h);
                }
            }
        }
        // First person (docs/46). Tags 55 to 57 were taken by Recruit,
        // Execute and SpawnHero before these were added.
        Command::Steer {
            regiment,
            move_heading,
            face,
            gait,
            seq,
        } => {
            w.u8(58);
            w.handle(regiment);
            w.angle(move_heading);
            w.angle(face);
            w.u8(match gait {
                Gait::Stop => 0,
                Gait::Walk => 1,
                Gait::Sprint => 2,
                Gait::Dodge => 3,
            });
            w.u8(seq);
        }
        Command::Strike {
            regiment,
            aim,
            power,
        } => {
            w.u8(59);
            w.handle(regiment);
            w.angle(aim);
            w.u8(match power {
                Power::Light => 0,
                Power::Heavy => 1,
            });
        }
        Command::Guard { regiment, up } => {
            w.u8(60);
            w.handle(regiment);
            w.u8(u8::from(up));
        }
        Command::Barter {
            trader,
            hamlet,
            buy,
        } => {
            w.u8(61);
            w.handle(trader);
            w.u8(hamlet);
            w.bool(buy);
        }
        Command::Hire { hamlet, kind } => {
            w.u8(63);
            w.u8(hamlet);
            w.u8(kind);
        }
        Command::Dismiss { regiment } => {
            w.u8(64);
            w.handle(regiment);
        }
        Command::Rumour { hamlet, at } => {
            w.u8(65);
            w.u8(hamlet);
            w.vec(at);
        }
        Command::BuyItem { hero, hamlet, slot } => {
            w.u8(66);
            w.handle(hero);
            w.u8(hamlet);
            w.u8(slot);
        }
        Command::Rob { site } => {
            w.u8(67);
            w.u8(site);
        }
        Command::KeepGrain => w.u8(77),
        Command::HireCompany { company } => {
            w.u8(68);
            w.u8(company);
        }
        Command::DismissCompany { company } => {
            w.u8(69);
            w.u8(company);
        }
        Command::LightBeacon { beacon } => {
            w.u8(73);
            w.u8(beacon);
        }
        Command::Council { what, at } => {
            w.u8(76);
            w.u8(what);
            w.vec(at);
        }
        Command::Outbid { company } => {
            w.u8(70);
            w.u8(company);
        }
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
            w.u8(71);
            w.var(u64::from(unit));
            w.vec(position);
            w.var(u64::from(facing.0));
            w.var(u64::from(files));
            w.var(u64::from(models));
            w.u8(rank);
            w.var(u64::from(lore.0));
            w.u8(level);
            for item in items {
                w.u8(item.unwrap_or(u8::MAX));
            }
        }
        Command::Gift { hamlet, lots } => {
            w.u8(62);
            w.u8(hamlet);
            w.u8(lots);
        }
        Command::UsePower { power, target } => {
            w.u8(22);
            w.u8(power);
            match target {
                PowerTarget::Structure(h) => {
                    w.u8(0);
                    w.structure(h);
                }
                PowerTarget::Regiment(h) => {
                    w.u8(1);
                    w.handle(h);
                }
                PowerTarget::Shift { regiment, to } => {
                    w.u8(2);
                    w.handle(regiment);
                    w.structure(to);
                }
                PowerTarget::Caster => w.u8(3),
                PowerTarget::Point(at) => {
                    w.u8(4);
                    w.vec(at);
                }
            }
        }
    }
}

pub fn read_command(r: &mut Reader) -> Option<Command> {
    Some(match r.u8()? {
        0 => Command::SpawnRegiment {
            unit: r.var_as()?,
            position: r.vec()?,
            facing: Angle(r.var_as()?),
        },
        tag @ (1 | 50) => Command::MoveTo {
            regiment: r.handle()?,
            target: r.vec()?,
            facing: r.opt_angle()?,
            files: r.var_as()?,
            pace: r.fx()?,
            brigade: if tag == 50 { r.var_as()? } else { 0 },
        },
        2 => Command::Attack {
            regiment: r.handle()?,
            target: r.handle()?,
        },
        tag @ (41 | 51) => Command::AttackMove {
            regiment: r.handle()?,
            target: r.vec()?,
            facing: r.opt_angle()?,
            files: r.var_as()?,
            pace: r.fx()?,
            brigade: if tag == 51 { r.var_as()? } else { 0 },
        },
        42 => Command::Then {
            regiment: r.handle()?,
            step: match r.u8()? {
                tag @ (0 | 1 | 3 | 4) => Step::Move {
                    target: r.vec()?,
                    facing: r.opt_angle()?,
                    files: r.var_as()?,
                    pace: r.fx()?,
                    hunt: tag % 3 == 1,
                    brigade: if tag >= 3 { r.var_as()? } else { 0 },
                },
                2 => Step::Attack {
                    target: r.handle()?,
                },
                _ => return None,
            },
        },
        3 => Command::RemoveRegiment {
            regiment: r.handle()?,
        },
        4 => Command::TuneUnit {
            unit: r.var_as()?,
            stats: read_stats(r)?,
        },
        5 => Command::SetFormation {
            regiment: r.handle()?,
            formation: Formation::from_u8(r.u8()?)?,
        },
        6 => Command::DeployZone {
            center: r.vec()?,
            radius: r.fx()?,
        },
        7 => Command::Ready,
        46 => Command::Concede,
        52 => Command::Evolve {
            regiment: r.handle()?,
            into: r.var_as()?,
        },
        54 => Command::Ransom {
            from: r.u8()?,
            unit: r.var_as()?,
        },
        55 => Command::Recruit {
            from: r.u8()?,
            unit: r.var_as()?,
        },
        56 => Command::Execute {
            stockade: r.structure()?,
        },
        57 => Command::SpawnHero {
            unit: r.var_as()?,
            position: r.vec()?,
            facing: Angle(r.var_as()?),
            level: r.u8()?,
        },
        8 => Command::SpawnStructure {
            building: r.var_as()?,
            tile: (r.var_as::<u16>()? as i16, r.var_as::<u16>()? as i16),
            turn: r.u8()?,
        },
        9 => Command::AttackStructure {
            regiment: r.handle()?,
            structure: r.structure()?,
        },
        10 => Command::RemoveStructure {
            structure: r.structure()?,
        },
        11 => Command::Gather {
            regiment: r.handle()?,
            node: r.var_as()?,
        },
        23 => Command::Trade {
            regiment: r.handle()?,
            post: match r.u8()? {
                0 => TradePost::Hamlet(r.var_as()?),
                1 => TradePost::Structure(r.structure()?),
                _ => return None,
            },
        },
        12 => Command::Build {
            regiment: r.handle()?,
            building: r.var_as()?,
            tile: (r.var_as::<u16>()? as i16, r.var_as::<u16>()? as i16),
            turn: r.u8()?,
        },
        25 => Command::Clear {
            regiment: r.handle()?,
            tile: (r.var_as::<u16>()? as i16, r.var_as::<u16>()? as i16),
            size: (r.u8()?, r.u8()?),
        },
        44 => Command::Fell {
            regiment: r.handle()?,
            tile: (r.var_as::<u16>()? as i16, r.var_as::<u16>()? as i16),
            size: (r.u8()?, r.u8()?),
        },
        45 => Command::Dump {
            regiment: r.handle()?,
            tile: (r.var_as::<u16>()? as i16, r.var_as::<u16>()? as i16),
        },
        13 => Command::Construct {
            regiment: r.handle()?,
            structure: r.structure()?,
        },
        14 => Command::CallOff {
            structure: r.structure()?,
        },
        15 => Command::Train {
            structure: r.structure()?,
            unit: r.var_as()?,
        },
        16 => Command::Untrain {
            structure: r.structure()?,
        },
        17 => Command::Upgrade {
            structure: r.structure()?,
        },
        18 => Command::Rally {
            structure: r.structure()?,
            at: r.vec()?,
        },
        19 => Command::FallBack {
            regiment: r.handle()?,
        },
        20 => Command::Brace {
            regiment: r.handle()?,
            on: r.bool()?,
        },
        21 => Command::HandOver { to: r.u8()? },
        47 => Command::Hold {
            regiment: r.handle()?,
            on: r.bool()?,
        },
        48 => Command::Skirmish {
            regiment: r.handle()?,
            on: r.bool()?,
        },
        49 => Command::Run {
            regiment: r.handle()?,
        },
        tag @ (27 | 28) => Command::BuildWall {
            regiment: if tag == 27 { Some(r.handle()?) } else { None },
            building: r.var_as()?,
            from: (r.var_as::<u16>()? as i16, r.var_as::<u16>()? as i16),
            to: (r.var_as::<u16>()? as i16, r.var_as::<u16>()? as i16),
        },
        tag @ (39 | 40) => Command::DrawLine {
            regiment: if tag == 39 { Some(r.handle()?) } else { None },
            building: r.var_as()?,
            path: r.path()?,
            width: r.u8()?,
        },
        43 => Command::PlanLine {
            building: r.var_as()?,
            path: r.path()?,
        },
        29 => Command::PlanWall {
            building: r.var_as()?,
            from: (r.var_as::<u16>()? as i16, r.var_as::<u16>()? as i16),
            to: (r.var_as::<u16>()? as i16, r.var_as::<u16>()? as i16),
        },
        30 => Command::DropPlan {
            from: (r.var_as::<u16>()? as i16, r.var_as::<u16>()? as i16),
            to: (r.var_as::<u16>()? as i16, r.var_as::<u16>()? as i16),
        },
        31 => Command::WorkPlan {
            regiment: r.handle()?,
        },
        35 => Command::ManWall {
            regiment: r.handle()?,
            structure: r.structure()?,
        },
        36 => Command::Climb {
            regiment: r.handle()?,
            structure: r.structure()?,
        },
        38 => Command::PlantStakes {
            regiment: r.handle()?,
            building: r.var_as()?,
        },
        tag @ (32 | 33) => Command::RaiseWall {
            structure: r.structure()?,
            regiment: if tag == 32 { Some(r.handle()?) } else { None },
        },
        34 => Command::Torches {
            regiment: r.handle()?,
            lit: r.bool()?,
        },
        37 => Command::Burn {
            regiment: r.handle()?,
        },
        72 => Command::Spillway {
            structure: r.structure()?,
            open: r.bool()?,
        },
        75 => Command::LeaveWall {
            structure: r.structure()?,
        },
        26 => Command::SetGate {
            structure: r.structure()?,
            mode: gc_sim::gates::GateMode::from_u8(r.u8()?)?,
        },
        24 => Command::FocusTower {
            structure: r.structure()?,
            target: match r.u8()? {
                0 => None,
                1 => Some(r.handle()?),
                _ => return None,
            },
        },
        53 => Command::Cast {
            regiment: r.handle()?,
            ability: r.u8()?,
            target: match r.u8()? {
                0 => CastTarget::Hero,
                1 => CastTarget::Point(r.vec()?),
                2 => CastTarget::Regiment(r.handle()?),
                _ => return None,
            },
        },
        58 => Command::Steer {
            regiment: r.handle()?,
            move_heading: r.angle()?,
            face: r.angle()?,
            gait: match r.u8()? {
                0 => Gait::Stop,
                1 => Gait::Walk,
                2 => Gait::Sprint,
                3 => Gait::Dodge,
                _ => return None,
            },
            seq: r.u8()?,
        },
        59 => Command::Strike {
            regiment: r.handle()?,
            aim: r.angle()?,
            power: match r.u8()? {
                0 => Power::Light,
                1 => Power::Heavy,
                _ => return None,
            },
        },
        60 => Command::Guard {
            regiment: r.handle()?,
            up: match r.u8()? {
                0 => false,
                1 => true,
                _ => return None,
            },
        },
        61 => Command::Barter {
            trader: r.handle()?,
            hamlet: r.u8()?,
            buy: r.bool()?,
        },
        62 => Command::Gift {
            hamlet: r.u8()?,
            lots: r.u8()?,
        },
        63 => Command::Hire {
            hamlet: r.u8()?,
            kind: r.u8()?,
        },
        64 => Command::Dismiss {
            regiment: r.handle()?,
        },
        65 => Command::Rumour {
            hamlet: r.u8()?,
            at: r.vec()?,
        },
        66 => Command::BuyItem {
            hero: r.handle()?,
            hamlet: r.u8()?,
            slot: r.u8()?,
        },
        67 => Command::Rob { site: r.u8()? },
        77 => Command::KeepGrain,
        68 => Command::HireCompany { company: r.u8()? },
        69 => Command::DismissCompany { company: r.u8()? },
        70 => Command::Outbid { company: r.u8()? },
        73 => Command::LightBeacon { beacon: r.u8()? },
        76 => Command::Council {
            what: r.u8()?,
            at: r.vec()?,
        },
        74 => Command::Research {
            structure: r.structure()?,
            item: r.u8()?,
        },
        71 => Command::SpawnCopy {
            unit: r.var_as()?,
            position: r.vec()?,
            facing: Angle(r.var_as()?),
            files: r.var_as()?,
            models: r.var_as()?,
            rank: r.u8()?,
            lore: Lore(r.var_as()?),
            level: r.u8()?,
            items: {
                let mut items = [None; gc_sim::items::SLOTS];
                for item in &mut items {
                    *item = Some(r.u8()?).filter(|&i| i != u8::MAX);
                }
                items
            },
        },
        22 => Command::UsePower {
            power: r.u8()?,
            target: match r.u8()? {
                0 => PowerTarget::Structure(r.structure()?),
                1 => PowerTarget::Regiment(r.handle()?),
                2 => PowerTarget::Shift {
                    regiment: r.handle()?,
                    to: r.structure()?,
                },
                3 => PowerTarget::Caster,
                4 => PowerTarget::Point(r.vec()?),
                _ => return None,
            },
        },
        _ => return None,
    })
}

/// Commands with the player who issued each.
pub fn write_player_commands(w: &mut Writer, cmds: &[PlayerCommand]) {
    w.var(cmds.len() as u64);
    for c in cmds {
        w.u8(c.player);
        write_command(w, &c.command);
    }
}

pub fn read_player_commands(r: &mut Reader) -> Option<Vec<PlayerCommand>> {
    let n = r.var_as::<usize>()?;
    // Each command takes at least two bytes: don't trust a huge count.
    let mut out = Vec::with_capacity(n.min(r.buf.len() / 2));
    for _ in 0..n {
        out.push(PlayerCommand {
            player: r.u8()?,
            command: read_command(r)?,
        });
    }
    Some(out)
}

/// Bytes `c` takes on the wire, for packing bundles under the packet size.
pub fn command_size(c: &PlayerCommand) -> usize {
    let mut w = Writer::new();
    w.u8(c.player);
    write_command(&mut w, &c.command);
    w.buf.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(index: u32, generation: u16) -> RegimentHandle {
        RegimentHandle { index, generation }
    }

    fn v(x: i32, y: i32) -> FxVec2 {
        FxVec2 {
            x: Fx::from_raw(x),
            y: Fx::from_raw(y),
        }
    }

    const U_CASES: [u64; 7] = [0, 1, 127, 128, 300, u32::MAX as u64, u64::MAX];
    const I_CASES: [i64; 8] = [0, -1, 1, -64, 64, i32::MIN as i64, i64::MAX, i64::MIN];

    #[test]
    fn varints_round_trip() {
        let mut w = Writer::new();
        for x in U_CASES {
            w.var(x);
        }
        for x in I_CASES {
            w.ivar(x);
        }
        let mut r = Reader::new(&w.buf);
        for x in U_CASES {
            assert_eq!(r.var(), Some(x));
        }
        for x in I_CASES {
            assert_eq!(r.ivar(), Some(x));
        }
        assert!(r.is_empty());
        assert_eq!(r.u8(), None);
    }

    fn every_sample_command() -> Vec<Command> {
        let stats = gc_sim::scenario::DRILL_UNITS[0];
        vec![
            Command::Cast {
                regiment: h(7, 2),
                ability: 1,
                target: CastTarget::Hero,
            },
            Command::Cast {
                regiment: h(7, 2),
                ability: 0,
                target: CastTarget::Point(v(300, -400)),
            },
            Command::Cast {
                regiment: h(7, 2),
                ability: 1,
                target: CastTarget::Regiment(h(9, 1)),
            },
            Command::SpawnRegiment {
                unit: 3,
                position: v(-5000, 70_000),
                facing: Angle(65_535),
            },
            Command::MoveTo {
                regiment: h(1535, 9),
                target: v(1 << 20, -(1 << 20)),
                facing: Some(Angle(0)),
                files: 12,
                pace: Fx::ZERO,
                brigade: 0,
            },
            Command::MoveTo {
                regiment: h(0, 0),
                target: v(0, 0),
                facing: None,
                files: 0,
                pace: Fx::from_raw(77),
                brigade: 0,
            },
            Command::Attack {
                regiment: h(4, 1),
                target: h(900, 65_535),
            },
            Command::AttackMove {
                regiment: h(3, 1),
                target: v(-5, 1 << 18),
                facing: Some(Angle(65_535)),
                files: 7,
                pace: Fx::ZERO,
                brigade: 0,
            },
            Command::Then {
                regiment: h(3, 1),
                step: Step::Move {
                    target: v(9, -9),
                    facing: None,
                    files: 0,
                    pace: Fx::from_raw(5),
                    hunt: true,
                    brigade: 0,
                },
            },
            Command::Then {
                regiment: h(3, 1),
                step: Step::Attack { target: h(8, 2) },
            },
            Command::RemoveRegiment { regiment: h(2, 2) },
            Command::TuneUnit { unit: 1, stats },
            Command::TuneUnit {
                unit: 2,
                stats: UnitStats {
                    mass: Mass::Heavy,
                    reach: true,
                    shield: true,
                    tricks: gc_sim::tricks::ALL,
                    ..stats
                },
            },
            Command::SetFormation {
                regiment: h(7, 3),
                formation: Formation::ShieldWall,
            },
            Command::DeployZone {
                center: FxVec2::new(Fx::from_raw(-5), Fx::from_int(200)),
                radius: Fx::from_int(30),
            },
            Command::Ready,
            Command::Concede,
            Command::Evolve {
                regiment: h(5, 1),
                into: 3,
            },
            Command::Ransom { from: 3, unit: 7 },
            Command::Recruit { from: 2, unit: 4 },
            Command::SpawnHero {
                unit: 11,
                position: FxVec2::from_ints(-8, 30),
                facing: Angle(512),
                level: 4,
            },
            Command::Execute {
                stockade: StructureHandle {
                    index: 5,
                    generation: 1,
                },
            },
            Command::Barter {
                trader: h(4, 2),
                hamlet: 7,
                buy: false,
            },
            Command::Gift { hamlet: 2, lots: 9 },
            Command::Hire { hamlet: 4, kind: 1 },
            Command::Dismiss { regiment: h(6, 3) },
            Command::Rumour {
                hamlet: 0,
                at: FxVec2::from_ints(120, -8),
            },
            Command::BuyItem {
                hero: h(2, 1),
                hamlet: 9,
                slot: 0,
            },
            Command::Rob { site: 7 },
            Command::KeepGrain,
            Command::HireCompany { company: 2 },
            Command::DismissCompany { company: 0 },
            Command::Outbid { company: 1 },
            Command::LightBeacon { beacon: 2 },
            Command::Council {
                what: 1,
                at: FxVec2::from_ints(12, 40),
            },
            Command::Research {
                structure: StructureHandle {
                    index: 6,
                    generation: 2,
                },
                item: 13,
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
                building: 40,
                tile: (-1, 4000),
                turn: 3,
            },
            Command::AttackStructure {
                regiment: h(3, 1),
                structure: StructureHandle {
                    index: 1023,
                    generation: 65_535,
                },
            },
            Command::RemoveStructure {
                structure: StructureHandle {
                    index: 0,
                    generation: 0,
                },
            },
            Command::Gather {
                regiment: h(2, 9),
                node: 300,
            },
            Command::Trade {
                regiment: h(2, 9),
                post: TradePost::Hamlet(300),
            },
            Command::Trade {
                regiment: h(2, 10),
                post: TradePost::Structure(StructureHandle {
                    index: 77,
                    generation: 3,
                }),
            },
            Command::Build {
                regiment: h(4, 2),
                building: 300,
                tile: (-3, 4000),
                turn: 1,
            },
            Command::Clear {
                regiment: h(4, 2),
                tile: (-3, 700),
                size: (1, 16),
            },
            Command::Fell {
                regiment: h(4, 2),
                tile: (5, 9),
                size: (3, 2),
            },
            Command::Dump {
                regiment: h(3, 1),
                tile: (-1, 120),
            },
            Command::Construct {
                regiment: h(1, 1),
                structure: StructureHandle {
                    index: 7,
                    generation: 2,
                },
            },
            Command::CallOff {
                structure: StructureHandle {
                    index: 1023,
                    generation: 1,
                },
            },
            Command::Train {
                structure: StructureHandle {
                    index: 4,
                    generation: 9,
                },
                unit: 200,
            },
            Command::Untrain {
                structure: StructureHandle {
                    index: 5,
                    generation: 0,
                },
            },
            Command::Upgrade {
                structure: StructureHandle {
                    index: 6,
                    generation: 65_535,
                },
            },
            Command::Rally {
                structure: StructureHandle {
                    index: 0,
                    generation: 3,
                },
                at: FxVec2::new(Fx::from_raw(-9), Fx::from_int(300)),
            },
            Command::FallBack { regiment: h(5, 9) },
            Command::Brace {
                regiment: h(6, 0),
                on: true,
            },
            Command::Brace {
                regiment: h(6, 1),
                on: false,
            },
            Command::Hold {
                regiment: h(6, 2),
                on: true,
            },
            Command::Skirmish {
                regiment: h(7, 0),
                on: true,
            },
            Command::Run { regiment: h(7, 1) },
            Command::HandOver { to: 2 },
            Command::LeaveWall {
                structure: StructureHandle {
                    index: 7,
                    generation: 1,
                },
            },
            Command::Spillway {
                structure: StructureHandle {
                    index: 8,
                    generation: 2,
                },
                open: false,
            },
            Command::SetGate {
                structure: StructureHandle {
                    index: 9,
                    generation: 3,
                },
                mode: gc_sim::gates::GateMode::Locked,
            },
            Command::BuildWall {
                regiment: Some(RegimentHandle {
                    index: 3,
                    generation: 1,
                }),
                building: 1,
                from: (-2, 7),
                to: (30, 7),
            },
            Command::BuildWall {
                regiment: None,
                building: 4,
                from: (7, 7),
                to: (7, 1),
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
            Command::PlanWall {
                building: 1,
                from: (5, -3),
                to: (5, 20),
            },
            Command::DropPlan {
                from: (5, 0),
                to: (5, 2),
            },
            Command::WorkPlan { regiment: h(6, 2) },
            Command::PlantStakes {
                regiment: h(7, 1),
                building: 41,
            },
            Command::Climb {
                regiment: h(9, 1),
                structure: StructureHandle {
                    index: 34,
                    generation: 3,
                },
            },
            Command::ManWall {
                regiment: h(8, 3),
                structure: StructureHandle {
                    index: 33,
                    generation: 2,
                },
            },
            Command::RaiseWall {
                structure: StructureHandle {
                    index: 30,
                    generation: 4,
                },
                regiment: Some(h(7, 1)),
            },
            Command::RaiseWall {
                structure: StructureHandle {
                    index: 31,
                    generation: 0,
                },
                regiment: None,
            },
            Command::Torches {
                regiment: h(8, 3),
                lit: true,
            },
            Command::Burn { regiment: h(5, 2) },
            Command::FocusTower {
                structure: StructureHandle {
                    index: 9,
                    generation: 3,
                },
                target: Some(h(4, 1)),
            },
            Command::FocusTower {
                structure: StructureHandle {
                    index: 9,
                    generation: 3,
                },
                target: None,
            },
            Command::Steer {
                regiment: h(7, 2),
                move_heading: Angle(0xFFFF),
                face: Angle(0x4001),
                gait: Gait::Sprint,
                seq: 255,
            },
            Command::Steer {
                regiment: h(u32::MAX, u16::MAX),
                move_heading: Angle(0),
                face: Angle(0x8000),
                gait: Gait::Dodge,
                seq: 0,
            },
            Command::Steer {
                regiment: h(0, 0),
                move_heading: Angle(1),
                face: Angle(2),
                gait: Gait::Stop,
                seq: 9,
            },
            Command::Steer {
                regiment: h(1, 1),
                move_heading: Angle(3),
                face: Angle(4),
                gait: Gait::Walk,
                seq: 10,
            },
            Command::Strike {
                regiment: h(3, 1),
                aim: Angle(0xBEEF),
                power: Power::Light,
            },
            Command::Strike {
                regiment: h(3, 1),
                aim: Angle(5),
                power: Power::Heavy,
            },
            Command::Guard {
                regiment: h(4, 4),
                up: true,
            },
            Command::Guard {
                regiment: h(4, 4),
                up: false,
            },
            Command::UsePower {
                power: 3,
                target: PowerTarget::Shift {
                    regiment: h(4, 1),
                    to: StructureHandle {
                        index: 9,
                        generation: 2,
                    },
                },
            },
            Command::UsePower {
                power: 0,
                target: PowerTarget::Regiment(h(1, 0)),
            },
            Command::UsePower {
                power: 4,
                target: PowerTarget::Caster,
            },
            Command::UsePower {
                power: 6,
                target: PowerTarget::Point(FxVec2::new(Fx::from_int(-3), Fx::from_raw(77))),
            },
        ]
    }

    #[test]
    fn every_command_round_trips() {
        let cmds = every_sample_command();
        let pcs: Vec<PlayerCommand> = cmds
            .iter()
            .enumerate()
            .map(|(i, &command)| PlayerCommand {
                player: i as u8 % 4,
                command,
            })
            .collect();
        let mut w = Writer::new();
        write_player_commands(&mut w, &pcs);
        let mut r = Reader::new(&w.buf);
        assert_eq!(read_player_commands(&mut r).as_deref(), Some(&pcs[..]));
        assert!(r.is_empty());
        // A move order for one regiment stays small.
        assert!(command_size(&pcs[1]) <= 16, "{}", command_size(&pcs[1]));
    }

    fn steer(regiment: RegimentHandle, seq: u8) -> Command {
        Command::Steer {
            regiment,
            move_heading: Angle(0xABCD),
            face: Angle(0x1234),
            gait: Gait::Walk,
            seq,
        }
    }

    #[test]
    fn first_person_orders_are_small_and_reject_bad_bytes() {
        // Worst case: the widest handle there is.
        let big = h(u32::MAX, u16::MAX);
        for command in [
            steer(big, 255),
            Command::Strike {
                regiment: big,
                aim: Angle(0xFFFF),
                power: Power::Heavy,
            },
            Command::Guard {
                regiment: big,
                up: true,
            },
        ] {
            let n = command_size(&PlayerCommand { player: 7, command });
            assert!(n <= 16, "{command:?} takes {n} bytes");
        }
        // A hero's handle in a real match is small: a Steer is about 10.
        let n = command_size(&PlayerCommand {
            player: 1,
            command: steer(h(300, 2), 7),
        });
        assert!(n <= 12, "{n}");
        // Unknown gait, power and guard bytes, and a cut-off steer, are
        // refused rather than guessed at.
        let mut w = Writer::new();
        write_command(&mut w, &steer(h(1, 1), 1));
        let mut bad = w.buf.clone();
        let at = bad.len() - 2;
        bad[at] = 4;
        assert_eq!(read_command(&mut Reader::new(&bad)), None);
        for cut in 1..w.buf.len() {
            assert_eq!(read_command(&mut Reader::new(&w.buf[..cut])), None);
        }
        let mut w = Writer::new();
        w.u8(59);
        w.handle(h(1, 1));
        w.angle(Angle(1));
        w.u8(2);
        assert_eq!(read_command(&mut Reader::new(&w.buf)), None);
        let mut w = Writer::new();
        w.u8(60);
        w.handle(h(1, 1));
        w.u8(2);
        assert_eq!(read_command(&mut Reader::new(&w.buf)), None);
    }

    /// The kind of a command, by an exhaustive match: adding a `Command`
    /// variant does not compile until it is named here (and in `KINDS`).
    fn kind_name(command: &Command) -> &'static str {
        match command {
            Command::SpawnRegiment { .. } => "SpawnRegiment",
            Command::SpawnHero { .. } => "SpawnHero",
            Command::MoveTo { .. } => "MoveTo",
            Command::Attack { .. } => "Attack",
            Command::AttackMove { .. } => "AttackMove",
            Command::Then { .. } => "Then",
            Command::RemoveRegiment { .. } => "RemoveRegiment",
            Command::TuneUnit { .. } => "TuneUnit",
            Command::SetFormation { .. } => "SetFormation",
            Command::FallBack { .. } => "FallBack",
            Command::Brace { .. } => "Brace",
            Command::Hold { .. } => "Hold",
            Command::Skirmish { .. } => "Skirmish",
            Command::Run { .. } => "Run",
            Command::Torches { .. } => "Torches",
            Command::Burn { .. } => "Burn",
            Command::DeployZone { .. } => "DeployZone",
            Command::Ready => "Ready",
            Command::SpawnStructure { .. } => "SpawnStructure",
            Command::AttackStructure { .. } => "AttackStructure",
            Command::Gather { .. } => "Gather",
            Command::Trade { .. } => "Trade",
            Command::Build { .. } => "Build",
            Command::Clear { .. } => "Clear",
            Command::Fell { .. } => "Fell",
            Command::Dump { .. } => "Dump",
            Command::Construct { .. } => "Construct",
            Command::CallOff { .. } => "CallOff",
            Command::Train { .. } => "Train",
            Command::Untrain { .. } => "Untrain",
            Command::Upgrade { .. } => "Upgrade",
            Command::Rally { .. } => "Rally",
            Command::RemoveStructure { .. } => "RemoveStructure",
            Command::HandOver { .. } => "HandOver",
            Command::Concede => "Concede",
            Command::UsePower { .. } => "UsePower",
            Command::Cast { .. } => "Cast",
            Command::Evolve { .. } => "Evolve",
            Command::Ransom { .. } => "Ransom",
            Command::Recruit { .. } => "Recruit",
            Command::Steer { .. } => "Steer",
            Command::Strike { .. } => "Strike",
            Command::Guard { .. } => "Guard",
            Command::Execute { .. } => "Execute",
            Command::Barter { .. } => "Barter",
            Command::Gift { .. } => "Gift",
            Command::Hire { .. } => "Hire",
            Command::Dismiss { .. } => "Dismiss",
            Command::Rumour { .. } => "Rumour",
            Command::BuyItem { .. } => "BuyItem",
            Command::Rob { .. } => "Rob",
            Command::KeepGrain => "KeepGrain",
            Command::HireCompany { .. } => "HireCompany",
            Command::DismissCompany { .. } => "DismissCompany",
            Command::Outbid { .. } => "Outbid",
            Command::LightBeacon { .. } => "LightBeacon",
            Command::Council { .. } => "Council",
            Command::Research { .. } => "Research",
            Command::SpawnCopy { .. } => "SpawnCopy",
            Command::FocusTower { .. } => "FocusTower",
            Command::SetGate { .. } => "SetGate",
            Command::Spillway { .. } => "Spillway",
            Command::LeaveWall { .. } => "LeaveWall",
            Command::BuildWall { .. } => "BuildWall",
            Command::DrawLine { .. } => "DrawLine",
            Command::PlanLine { .. } => "PlanLine",
            Command::RaiseWall { .. } => "RaiseWall",
            Command::PlanWall { .. } => "PlanWall",
            Command::DropPlan { .. } => "DropPlan",
            Command::WorkPlan { .. } => "WorkPlan",
            Command::ManWall { .. } => "ManWall",
            Command::Climb { .. } => "Climb",
            Command::PlantStakes { .. } => "PlantStakes",
        }
    }

    const KINDS: [&str; 73] = [
        "SpawnRegiment",
        "SpawnHero",
        "MoveTo",
        "Attack",
        "AttackMove",
        "Then",
        "RemoveRegiment",
        "TuneUnit",
        "SetFormation",
        "FallBack",
        "Brace",
        "Hold",
        "Skirmish",
        "Run",
        "Torches",
        "Burn",
        "DeployZone",
        "Ready",
        "SpawnStructure",
        "AttackStructure",
        "Gather",
        "Trade",
        "Build",
        "Clear",
        "Fell",
        "Dump",
        "Construct",
        "CallOff",
        "Train",
        "Untrain",
        "Upgrade",
        "Rally",
        "RemoveStructure",
        "HandOver",
        "Concede",
        "UsePower",
        "Cast",
        "Evolve",
        "Ransom",
        "Recruit",
        "Steer",
        "Strike",
        "Guard",
        "Execute",
        "Barter",
        "Gift",
        "Hire",
        "Dismiss",
        "Rumour",
        "BuyItem",
        "Rob",
        "KeepGrain",
        "HireCompany",
        "DismissCompany",
        "Outbid",
        "LightBeacon",
        "Council",
        "Research",
        "SpawnCopy",
        "FocusTower",
        "SetGate",
        "Spillway",
        "LeaveWall",
        "BuildWall",
        "DrawLine",
        "PlanLine",
        "RaiseWall",
        "PlanWall",
        "DropPlan",
        "WorkPlan",
        "ManWall",
        "Climb",
        "PlantStakes",
    ];

    /// No two kinds of command share a tag: the tag a command is written
    /// under reads back as the same kind, and every tag from 0 to the last
    /// is used by exactly one kind (variants that carry a flag in the tag,
    /// like the two MoveTo forms, use two).
    #[test]
    fn every_kind_of_command_has_its_own_tag() {
        // Written tag of every sample command, by kind name.
        let mut seen: Vec<(u8, String)> = Vec::new();
        for command in every_sample_command() {
            let mut w = Writer::new();
            write_command(&mut w, &command);
            let tag = w.buf[0];
            let kind = kind_name(&command).to_string();
            match seen.iter().find(|(t, _)| *t == tag) {
                Some((_, k)) => assert_eq!(*k, kind, "tag {tag} used by two kinds"),
                None => seen.push((tag, kind)),
            }
        }
        // And one kind never writes under two tags unless it is one of the
        // kinds that have a variant tag.
        for (tag, kind) in &seen {
            let others: Vec<u8> = seen
                .iter()
                .filter(|(t, k)| k == kind && t != tag)
                .map(|(t, _)| *t)
                .collect();
            assert!(
                others.is_empty()
                    || matches!(
                        kind.as_str(),
                        "MoveTo"
                            | "AttackMove"
                            | "BuildWall"
                            | "DrawLine"
                            | "RaiseWall"
                            | "Fell"
                            | "Clear"
                    ),
                "{kind} writes under tags {tag} and {others:?}"
            );
        }
        // Every kind has a sample (so every kind was checked above).
        for kind in KINDS {
            assert!(
                seen.iter().any(|(_, k)| k == kind),
                "no sample command of kind {kind}"
            );
        }
        for tag in [58u8, 59, 60] {
            assert!(seen.iter().any(|(t, _)| *t == tag), "tag {tag} unused");
        }
    }

    #[test]
    fn a_steer_at_the_hosts_coalescing_rate_fits_the_bundle() {
        // Even uncoalesced, every player steering all three heroes (the
        // most a player has) once per turn is a fraction of the cap.
        let steers: Vec<PlayerCommand> = (0..6u8)
            .flat_map(|player| {
                (0..3u32).map(move |k| PlayerCommand {
                    player,
                    command: steer(h(500 + k, 3), 200),
                })
            })
            .collect();
        let bytes: usize = steers.iter().map(command_size).sum();
        assert!(bytes <= 300, "{bytes} bytes of steers per turn");
        // The real cadence (docs/46 5.6): a keepalive every 4 ticks is 5 a
        // second, plus about one change a second, about 10 bytes each, so
        // about 60 bytes a second and 216 KB an hour of history and replay.
        let size = command_size(&steers[0]);
        assert!((9..=11).contains(&size), "a Steer is {size} bytes");
        let per_hour = size * 6 * 3600;
        assert!(per_hour <= 240_000, "{per_hour} bytes an hour");
        // The same budget, one turn at a time: 6 a second over 20 turns is
        // at most one Steer a turn.
        assert!(size <= 12, "{size}");
    }

    #[test]
    fn garbage_never_panics() {
        let mut seed = 0x1234_5678u32;
        for len in 0..200 {
            let bytes: Vec<u8> = (0..len)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    seed as u8
                })
                .collect();
            let _ = read_player_commands(&mut Reader::new(&bytes));
        }
    }
}
