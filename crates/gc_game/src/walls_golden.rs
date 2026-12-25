//! The walls golden replay (`replays/conquest-walls-1v1.gcr`): two scripted
//! minutes of Conquest on Ribcage Pass between two Ember Clans sides
//! (docs/26, "Holding a wall, and losing it"). The host puts up two lines
//! of Stone Wall below the first side's keep, each with a Gate, a regiment
//! of Yari and one of bows behind the outer line and two of swordsmen
//! before it. The defenders man the outer wall's west end; the swordsmen
//! go up its east end, along it to the Gate and winch it open. Then the
//! defenders fall back at one order to the inner wall (`LeaveWall`), whose
//! Gate is shut behind them.
//!
//! To record it again (only when the script or the data change what it
//! does; a simulation change that only moves the hashes is blessed
//! instead):
//!
//! ```text
//! GOLDEN=conquest-walls-1v1 cargo test --release -p gc_game record_golden_replays -- --ignored --nocapture
//! ```

use gc_data::Faction;
use gc_replay::{Recorder, Replay};
use gc_sim::events::Event;
use gc_sim::{
    Command, PlayerCommand, PlayerId, RegimentHandle, StructureHandle, TICKS_PER_SECOND, UnitId,
    Victories, World,
};
use gc_ui::lobby::Tempo;

use crate::conquest;
use crate::conquest_golden::{nearest, regiments_of};
use crate::headless::{Headless, Real};
use crate::stress::arena::order;

pub const NAME: &str = "conquest-walls-1v1";
const SEED: u64 = 0x3a11;
const MINUTES: u32 = 2;
const FACTIONS: [Faction; 2] = [Faction::EmberClans, Faction::EmberClans];
const STORES: (u32, u32) = (2000, 800);
/// When the host puts the walls and the men down, when the defenders go
/// up, and the attackers.
const RAISE_AT: u32 = 2 * TICKS_PER_SECOND;
const MAN_AT: u32 = 4 * TICKS_PER_SECOND;
const CLIMB_AT: u32 = 20 * TICKS_PER_SECOND;
/// When the defenders leave the wall if the Gate hasn't been taken.
const LEAVE_BY: u32 = 80 * TICKS_PER_SECOND;
/// Half the walls' length, and how many rows the inner one stands behind.
const HALF: i32 = 9;
const BEHIND: i32 = 9;

struct Script {
    /// The middle of the outer wall.
    at: (i32, i32),
    wall: u16,
    gate: u16,
    /// Defenders (melee, bows) and attackers.
    men: [UnitId; 3],
    left: bool,
}

/// Room round the outer wall's middle for both lines and the men.
fn room(world: &World, x: i32, y: i32) -> bool {
    (y - BEHIND - 6..=y + 8)
        .flat_map(|y| (x - HALF - 1..=x + HALF + 1).map(move |x| (x, y)))
        .all(|t| world.nav().standable(0, conquest::tile_centre(t)))
}

fn piece(world: &World, at: (i32, i32)) -> Option<StructureHandle> {
    let s = world.structures()?;
    s.iter().find(|v| v.tile == at).map(|v| v.handle)
}

impl Script {
    fn tick(&mut self, world: &World, real: &Real, out: &mut Vec<PlayerCommand>) {
        let t = world.tick_count();
        let (x, y) = self.at;
        let all = |p: PlayerId, unit: UnitId| -> Vec<RegimentHandle> {
            regiments_of(world, p, unit)
                .into_iter()
                .filter(|&r| {
                    let at = world.regiments.get(r).expect("listed").position;
                    (at - conquest::tile_centre(self.at)).length() < gc_fixed::Fx::from_int(30)
                })
                .collect()
        };
        if t == RAISE_AT {
            let stats = &real.table.stats[usize::from(self.gate)];
            let long = i32::from(stats.width.max(stats.depth));
            let span = x - long / 2..x - long / 2 + long;
            let mut put = |building, (x, y): (i32, i32), turn| {
                out.push(order(
                    0,
                    Command::SpawnStructure {
                        building,
                        tile: (x as i16, y as i16),
                        turn,
                    },
                ));
            };
            for row in [y, y - BEHIND] {
                for x in (x - HALF..=x + HALF).filter(|x| !span.contains(x)) {
                    put(self.wall, (x, row), 0);
                }
                put(self.gate, (span.start, row), 1);
            }
            let [melee, bows, foes] = self.men;
            for (p, unit, at) in [
                (0, melee, (x - 6, y - 3)),
                (0, bows, (x - 2, y - 4)),
                (1, foes, (x + 6, y + 5)),
                (1, foes, (x + 1, y + 6)),
            ] {
                out.push(order(
                    p,
                    Command::SpawnRegiment {
                        unit,
                        position: conquest::tile_centre(at),
                        facing: gc_sim::scenario::NORTH,
                    },
                ));
            }
        }
        if t == MAN_AT {
            let structure = piece(world, (x - 6, y)).expect("the outer wall");
            for regiment in self.men[..2].iter().flat_map(|&u| all(0, u)) {
                out.push(order(
                    0,
                    Command::ManWall {
                        regiment,
                        structure,
                    },
                ));
            }
        }
        if t == CLIMB_AT {
            let structure = piece(world, (x + 7, y)).expect("the outer wall");
            for regiment in all(1, self.men[2]) {
                out.push(order(
                    1,
                    Command::Climb {
                        regiment,
                        structure,
                    },
                ));
            }
        }
        let seized = (world.events().iter()).any(|e| matches!(e, Event::GateSeized { .. }));
        if !self.left && (seized || t == LEAVE_BY) {
            self.left = true;
            let structure = piece(world, (x - 6, y)).expect("the outer wall");
            out.push(order(0, Command::LeaveWall { structure }));
        }
    }
}

/// Play the script through a recorder.
pub fn record() -> Replay {
    let real = Real::load();
    let game = Headless::new(&real, conquest::make_map(0, 0, 0), &FACTIONS, SEED);
    let mut plan = game.plan(Tempo::Swift, Victories::BOTH);
    plan.start[0] = STORES;
    plan.start[1] = STORES;
    let mut world = game.world(&plan);
    let mut rec = Recorder::new(&game.setup(), &world, String::new()).conquest(plan);
    game.open(&mut world, |w, orders| rec.tick(w, orders));
    let home = game.map.starts()[0];
    let at = nearest(&world, (home.0 + 6, home.1 + 24), |x, y| {
        y > home.1 + 14 && room(&world, x, y)
    })
    .expect("room for two walls below the keep");
    let mut script = Script {
        at,
        wall: real.building("Stone Wall"),
        gate: real.building("Gate"),
        men: ["Yari Ashigaru", "Yumi Ashigaru", "Katana Samurai"].map(|n| real.unit(n)),
        left: false,
    };
    let mut out = Vec::new();
    while world.tick_count() < MINUTES * 60 * TICKS_PER_SECOND {
        out.clear();
        script.tick(&world, &real, &mut out);
        let stats = rec.tick(&mut world, &out);
        assert_eq!(
            stats.commands_rejected,
            0,
            "at tick {}: {out:?}",
            world.tick_count() - 1
        );
    }
    let mut replay = rec.finish();
    replay.note = format!(
        "{NAME}: Conquest recorded from gc_game's walls_golden.rs, seed {SEED:#x}; Ember Clans v \
         Ember Clans, scripted: swordsmen go up a wall, along it and winch its Gate open, and the \
         defenders fall back at one order to the wall behind, {MINUTES} minutes"
    );
    replay
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_sim::gates::GateMode;

    /// The Gate is taken from inside, and the defenders are up on the wall
    /// behind with its Gate shut.
    #[test]
    fn the_gate_is_seized_and_the_men_fall_back() {
        let replay = record();
        let mut world = replay.new_world();
        let (mut seized, mut locked) = (false, false);
        for t in 0..replay.info().ticks {
            world.tick(replay.commands_at(t));
            seized |= (world.events().iter()).any(|e| matches!(e, Event::GateSeized { .. }));
            locked |= (world.structures().expect("Conquest").iter())
                .any(|v| v.owner == 0 && v.gate == Some(GateMode::Locked));
        }
        assert!(seized, "the Gate is winched open");
        assert!(locked, "the inner Gate is shut behind the last man");
        assert!(
            (world.regiments.iter()).any(|r| r.owner == 0 && r.on_wall),
            "the defenders man the inner wall"
        );
    }
}
