//! A General looks after its home (docs/18-ai.md, "Steward"), in four set
//! pieces on Ribcage Pass, each opened as a match is:
//!
//! - **Step home**: the Choir's army stands far off when enemies come at
//!   its buildings: Phase Shift brings it home.
//! - **Summons**: the Clans fight beside their Shrine at the third tier:
//!   Ancestral Return calls the ghosts up.
//! - **Watch**: two towers reach the same three enemies: both shoot the
//!   same one. A gate enemies stand at is locked, and opens by itself again
//!   once they are gone.
//! - **Shelter**: raiders come at workers on their seep: the workers run
//!   and live, and go back to work once it is quiet.

use gc_ai::{Difficulty, Minds};
use gc_data::Faction;
use gc_fixed::FxVec2;
use gc_sim::gates::GateMode;
use gc_sim::structures::Role;
use gc_sim::{Command, PlayerCommand, RegimentHandle, TICKS_PER_SECOND, Victories, World};
use glam::Vec2;

use super::arena::Real;
use super::{Report, Scenario, seconds};
use crate::conquest;
use crate::conquest_golden::{Kit, main_of, nodes_near, own, regiments_of};
use crate::convert::from_fx_vec;
use crate::headless::Headless;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "ai-home",
    about: "a General steps its army home, calls up ghosts, points its towers, locks its gate and shelters its workers",
    budget_ms: 60_000,
    run,
};

/// Ribcage Pass.
const MAP: usize = 0;
const SEED: u64 = 11;

fn run(real: &Real, report: &mut Report) {
    step_home(real, report);
    summons(real, report);
    watch(real, report);
    shelter(real, report);
}

/// One side with a mind, player 0 (added when the set piece is ready), and
/// an enemy with none.
struct Piece<'a> {
    game: Headless<'a>,
    world: World,
    minds: Minds,
    kits: [Kit; 2],
    /// Player 0's main building's middle, and the way to its enemy.
    home: (i32, i32),
    enemy: (i32, i32),
}

impl<'a> Piece<'a> {
    fn new(real: &'a Real, report: &mut Report, faction: Faction) -> Piece<'a> {
        let sides = [faction, Faction::CarrionConcord];
        let game = Headless::new(real, conquest::make_map(MAP, 0, SEED), &sides, SEED);
        let nobody_wins = Victories {
            annihilation: false,
            heart: false,
        };
        let mut plan = game.plan(gc_ui::lobby::Tempo::Standard, nobody_wins);
        plan.start[0] = (3000, 2000);
        let mut world = game.world(&plan);
        game.open(&mut world, |w, orders| report.tick(w, orders));
        let kits = sides.map(|f| Kit::of(&real.data, &real.table, f));
        let middle = |p: usize| {
            let m = main_of(&world, &kits[p], p as u8).expect("a main building");
            (
                m.tile.0 + i32::from(m.width) / 2,
                m.tile.1 + i32::from(m.depth) / 2,
            )
        };
        Piece {
            minds: game.minds(),
            home: middle(0),
            enemy: middle(1),
            game,
            world,
            kits,
        }
    }

    /// The point `tiles` from home towards the enemy's, `aside` to its left.
    fn ahead(&self, tiles: f32, aside: f32) -> (i32, i32) {
        let (dx, dy) = (
            (self.enemy.0 - self.home.0) as f32,
            (self.enemy.1 - self.home.1) as f32,
        );
        let long = dx.hypot(dy);
        let (dx, dy) = (dx / long, dy / long);
        (
            self.home.0 + (dx * tiles - dy * aside).round() as i32,
            self.home.1 + (dy * tiles + dx * aside).round() as i32,
        )
    }

    /// Carry out `orders` of `player`'s, every one of which must be taken.
    fn order(&mut self, report: &mut Report, player: u8, orders: &[Command]) {
        let cmds: Vec<_> = (orders.iter())
            .map(|&command| PlayerCommand { player, command })
            .collect();
        let stats = report.tick(&mut self.world, &cmds);
        assert_eq!(stats.commands_applied as usize, cmds.len(), "{orders:?}");
    }

    /// Finished buildings of player 0's called `name`, one near each of
    /// `at`.
    fn build(&mut self, report: &mut Report, name: &str, at: &[(i32, i32)], turn: u8) {
        let building = self.game.real.building(name);
        for &(x, y) in at {
            let (x, y) = conquest::ring([x, y, 1, 1], 0)
                .take(400)
                .find(|&t| self.world.can_build(building, t, turn).is_ok())
                .unwrap_or_else(|| panic!("no room for a {name}"));
            self.order(
                report,
                0,
                &[Command::SpawnStructure {
                    building,
                    tile: (x as i16, y as i16),
                    turn,
                }],
            );
        }
    }

    /// `n` of `player`'s regiments of `unit` in a row through `at`, eight
    /// tiles apart, facing the other side.
    fn spawn(&mut self, report: &mut Report, player: u8, unit: u16, n: i32, at: (f32, f32)) {
        for i in 0..n {
            let (x, y) = self.ahead(at.0, at.1 + 8.0 * (i as f32 - 0.5 * (n - 1) as f32));
            self.put(report, player, unit, (x, y));
        }
    }

    /// One of `player`'s regiments of `unit`, as near `at` as there is
    /// ground to stand on.
    fn put(&mut self, report: &mut Report, player: u8, unit: u16, (x, y): (i32, i32)) {
        for (x, y) in conquest::ring([x, y, 1, 1], 0).step_by(3).take(300) {
            let command = Command::SpawnRegiment {
                unit,
                position: FxVec2::from_ints(x, y),
                facing: gc_sim::scenario::NORTH,
            };
            let stats = report.tick(&mut self.world, &[PlayerCommand { player, command }]);
            if stats.commands_applied == 1 {
                return;
            }
        }
        panic!("no room for a regiment near {x}, {y}");
    }

    /// Raise player 0's main building to `tier`, then wait until `ready`.
    fn until(&mut self, report: &mut Report, tier: u8, ready: impl Fn(&World) -> bool) {
        let mut asked = 0;
        for _ in 0..10 * 60 * TICKS_PER_SECOND {
            let now = self.world.structures().map_or(0, |s| s.tier_of(0));
            if now >= tier && ready(&self.world) {
                return;
            }
            if now < tier && asked < now {
                let main = (own(&self.world, 0, None).iter())
                    .find(|v| {
                        self.game.real.table.stats[usize::from(v.building)].role == Role::Main
                    })
                    .map(|v| v.handle)
                    .expect("a main building");
                self.order(report, 0, &[Command::Upgrade { structure: main }]);
                asked = now;
            } else {
                report.tick(&mut self.world, &[]);
            }
        }
        panic!("not ready in ten minutes");
    }

    /// Wake player 0's General.
    fn wake(&mut self) {
        self.minds
            .add(self.game.mind(0, Difficulty::General, 7, None));
    }

    /// Play `secs` seconds, showing `see` the world and the General's orders
    /// after every tick, until it says it has seen enough. Returns how long
    /// that took.
    fn play(
        &mut self,
        report: &mut Report,
        secs: u32,
        mut see: impl FnMut(&World, &[PlayerCommand]) -> bool,
    ) -> Option<u32> {
        let began = self.world.tick_count();
        let mut cmds = Vec::new();
        while self.world.tick_count() < began + secs * TICKS_PER_SECOND {
            cmds.clear();
            self.minds.tick(&self.world, &mut cmds);
            report.tick(&mut self.world, &cmds);
            if see(&self.world, &cmds) {
                return Some(self.world.tick_count() - began);
            }
        }
        None
    }

    /// How far regiment `h` is from home, in tiles.
    fn off(world: &World, home: (i32, i32), h: RegimentHandle) -> Option<f32> {
        let at = from_fx_vec(world.regiments.get(h)?.position);
        Some(at.distance(Vec2::new(home.0 as f32, home.1 as f32)))
    }
}

/// Whether one of `cmds` uses `power`.
fn uses(cmds: &[PlayerCommand], power: u8) -> bool {
    (cmds.iter()).any(|c| matches!(c.command, Command::UsePower { power: p, .. } if p == power))
}

fn step_home(real: &Real, report: &mut Report) {
    let mut p = Piece::new(real, report, Faction::Choir);
    let shift = real.power("Phase Shift");
    let at = [(-10, -4), (-10, 4), (-4, -9), (-4, 9), (-16, 0)]
        .map(|(f, a)| p.ahead(f as f32, a as f32));
    p.build(report, "Resonator", &at, 0);
    p.until(report, 2, |w| w.can_use_power(0, shift).is_ok());
    let army = p.kits[0].fighter;
    p.spawn(report, 0, army, 5, (80.0, 0.0));
    let foe = p.kits[1].fighter;
    p.spawn(report, 1, foe, 4, (16.0, 0.0));
    p.wake();
    let ours = regiments_of(&p.world, 0, army);
    let home = p.home;
    let at = p.play(report, 60, |_, cmds| uses(cmds, shift));
    p.play(report, 1, |_, _| false);
    let back = (ours.iter())
        .filter(|&&h| Piece::off(&p.world, home, h).is_some_and(|d| d < 40.0))
        .count();
    report.metric("step home: Phase Shift used after", seconds(at));
    report.metric("step home: regiments home a second later", back);
    report.check("the Choir's General steps its army home", at.is_some());
    report.check(
        format!("at least 4 of its 5 regiments are there ({back})"),
        back >= 4,
    );
}

fn summons(real: &Real, report: &mut Report) {
    let mut p = Piece::new(real, report, Faction::EmberClans);
    let back = real.power("Ancestral Return");
    let ghosts = real.unit("Spectral Samurai");
    // Eight, so the Honor comes in five minutes and not in forty.
    let at: Vec<_> = (0..8)
        .map(|i| p.ahead(14.0, 6.0 * (i as f32 - 3.5)))
        .collect();
    p.build(report, "Ancestor Shrine", &at, 0);
    p.until(report, 3, |w| w.can_use_power(0, back).is_ok());
    let army = p.kits[0].fighter;
    p.spawn(report, 0, army, 4, (24.0, 0.0));
    let foe = p.kits[1].fighter;
    p.spawn(report, 1, foe, 5, (40.0, 0.0));
    p.wake();
    let at = p.play(report, 60, |w, _| !regiments_of(w, 0, ghosts).is_empty());
    report.metric("summons: ghosts up after", seconds(at));
    report.check(
        "the Clans' General calls its ancestors to a battle by its Shrine",
        at.is_some(),
    );
}

fn watch(real: &Real, report: &mut Report) {
    let mut p = Piece::new(real, report, Faction::EmberClans);
    let towers = [p.ahead(20.0, -5.0), p.ahead(20.0, 5.0)];
    p.build(report, "Watchtower", &towers, 0);
    // The gate stands across the way to the enemy.
    let (gx, gy) = p.ahead(24.0, 0.0);
    let across = (p.enemy.0 - p.home.0).abs() < (p.enemy.1 - p.home.1).abs();
    p.build(report, "Gate", &[(gx, gy)], u8::from(across));
    let gates = |w: &World| -> Vec<_> {
        (own(w, 0, None).iter())
            .filter_map(|v| Some((v.handle, v.gate?)))
            .collect()
    };
    let gate = gates(&p.world)[0].0;
    // Another beside it, which its player locked before the General came.
    let aside = p.ahead(24.0, 12.0);
    p.build(report, "Gate", &[aside], u8::from(across));
    let shut = (gates(&p.world).iter().map(|g| g.0))
        .find(|&g| g != gate)
        .expect("a second gate");
    let lock = Command::SetGate {
        structure: shut,
        mode: GateMode::Locked,
    };
    p.order(report, 0, &[lock]);
    let foe = p.kits[1].fighter;
    p.spawn(report, 1, foe, 3, (32.0, 0.0));
    p.wake();
    let together = p.play(report, 10, |w, _| {
        let s = w.structures().unwrap();
        let aims: Vec<_> = (own(w, 0, None).iter())
            .filter_map(|v| s.focus_of(v.handle))
            .collect();
        aims.len() >= 2 && aims.windows(2).all(|a| a[0] == a[1])
    });
    report.metric("watch: towers on one target after", seconds(together));
    report.check("both towers are pointed at one enemy", together.is_some());
    let mode = |w: &World, gate| gates(w).iter().find(|g| g.0 == gate).map(|g| g.1);
    let locked = p.play(report, 10, |w, _| mode(w, gate) == Some(GateMode::Locked));
    report.metric("watch: gate locked after", seconds(locked));
    report.check("the gate they stand at is locked", locked.is_some());
    let gone: Vec<Command> = (regiments_of(&p.world, 1, foe).into_iter())
        .map(|regiment| Command::RemoveRegiment { regiment })
        .collect();
    p.order(report, 1, &gone);
    let opened = p.play(report, 10, |w, _| mode(w, gate) == Some(GateMode::Auto));
    report.metric("watch: gate back by itself after", seconds(opened));
    report.check("and opens by itself once they are gone", opened.is_some());
    report.check(
        "but not the one its player locked",
        mode(&p.world, shut) == Some(GateMode::Locked),
    );
    // Its player takes the side back with the gate locked again.
    p.spawn(report, 1, foe, 3, (32.0, 0.0));
    p.play(report, 10, |w, _| mode(w, gate) == Some(GateMode::Locked));
    let mut undone = Vec::new();
    p.minds
        .remove(0)
        .expect("the General")
        .hand_back(&mut undone);
    let orders: Vec<Command> = undone.iter().map(|o| o.command).collect();
    p.order(report, 0, &orders);
    report.check(
        "given back, the gate the General locked opens by itself again",
        !orders.is_empty()
            && mode(&p.world, gate) == Some(GateMode::Auto)
            && mode(&p.world, shut) == Some(GateMode::Locked),
    );
}

fn shelter(real: &Real, report: &mut Report) {
    let mut p = Piece::new(real, report, Faction::EmberClans);
    p.wake();
    // Long enough for its workers to be on their seep, and no more.
    p.play(report, 20, |_, _| false);
    let worker = p.kits[0].worker;
    let seep = nodes_near(&p.world, p.home, gc_sim::Resource::Grub)[0];
    let seep_at = (p.world.economy().unwrap().nodes())
        .find(|n| n.index == seep)
        .map(|n| n.at)
        .unwrap();
    let at = from_fx_vec(seep_at);
    let from_seep = |w: &World, h: RegimentHandle| {
        (w.regiments.get(h)).map(|r| from_fx_vec(r.position).distance(at))
    };
    let theirs = regiments_of(&p.world, 0, worker);
    let near = (theirs.iter())
        .filter(|&&h| from_seep(&p.world, h).is_some_and(|d| d < 12.0))
        .count();
    let foe = p.kits[1].fighter;
    // A raider comes at it from beyond the seep, seen from home, and stays.
    let home = Vec2::new(p.home.0 as f32, p.home.1 as f32);
    let raid = at + (at - home).normalize_or(Vec2::Y) * 22.0;
    p.put(report, 1, foe, (raid.x as i32, raid.y as i32));
    let raider = regiments_of(&p.world, 1, foe)[0];
    let come = Command::MoveTo {
        regiment: raider,
        target: seep_at,
        facing: None,
        files: 0,
        pace: gc_fixed::Fx::ZERO,
        brigade: 0,
    };
    p.order(report, 1, &[come]);
    let sent = |cmds: &[PlayerCommand]| {
        (cmds.iter()).any(|c| matches!(c.command, Command::Gather { node, .. } if node == seep))
    };
    let told = p.play(report, 15, |_, cmds| {
        (cmds.iter()).any(
            |c| matches!(c.command, Command::MoveTo { regiment, .. } if theirs.contains(&regiment)),
        )
    });
    let ran = p.play(report, 10, |w, _| {
        (theirs.iter()).all(|&h| from_seep(w, h).is_none_or(|d| d > 6.0))
    });
    let mut again = false;
    p.play(report, 20, |_, cmds| {
        again |= sent(cmds);
        false
    });
    let alive = (theirs.iter())
        .filter(|&&h| p.world.regiments.get(h).is_some())
        .count();
    p.order(report, 1, &[Command::RemoveRegiment { regiment: raider }]);
    let back = p.play(report, 40, |w, _| {
        (theirs.iter()).any(|&h| from_seep(w, h).is_some_and(|d| d < 6.0))
    });
    report.metric("shelter: workers at the seep", near);
    report.metric("shelter: told to run after", seconds(told));
    report.metric("shelter: all off it after", seconds(ran));
    report.metric("shelter: back at it after", seconds(back));
    report.check(
        "workers run from the raiders",
        near > 0 && told.is_some() && ran.is_some(),
    );
    report.check(
        format!("and live ({alive} of {})", theirs.len()),
        alive == theirs.len(),
    );
    report.check("nobody is sent to a seep they stand at", !again);
    report.check("and go back once it is quiet", back.is_some());
}
