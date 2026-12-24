//! The research golden replay (`replays/conquest-research-1v1.gcr`): four
//! minutes of Conquest on Ribcage Pass at Swift tempo between a scripted
//! Ember Clans side and a scripted Carrion Concord side (docs/51). The host
//! puts up each side's last main building and the place it studies. The
//! Clans call their first study off and begin it again, then study steel to
//! its third level; the Concord studies armour to its third and then its
//! great work (`Research`, replay format 78). At 2:50 two regiments a side
//! are set down midway and fight with what they know.
//!
//! To record it again (only when the script or the data change what it
//! does; a simulation change that only moves the hashes is blessed
//! instead):
//!
//! ```text
//! GOLDEN=conquest-research-1v1 cargo test --release -p gc_game record_golden_replays -- --ignored --nocapture
//! ```

use gc_data::Faction;
use gc_fixed::{Angle, Fx, FxVec2};
use gc_replay::{Recorder, Replay};
use gc_sim::research::Effect;
use gc_sim::{
    Command, PlayerCommand, PlayerId, StructureHandle, TICKS_PER_SECOND, UnitId, Victories, World,
};
use gc_ui::lobby::Tempo;

use crate::conquest;
use crate::conquest_golden::nearest;
use crate::headless::{Headless, Real};

pub const NAME: &str = "conquest-research-1v1";
const SEED: u64 = 0x5e51;
const MINUTES: u32 = 4;
const FACTIONS: [Faction; 2] = [Faction::EmberClans, Faction::CarrionConcord];
/// What each side opens with, Grub and Marrow.
const STORES: (u32, u32) = (2500, 1500);
/// When the host puts the buildings up.
const BUILD_AT: u32 = 2 * TICKS_PER_SECOND;
/// When the Clans call their first study off.
const CALL_OFF_AT: u32 = 12 * TICKS_PER_SECOND;
/// When the host sets the regiments down, and they are sent at each other.
const RAISE_AT: u32 = 170 * TICKS_PER_SECOND;
/// What each side studies, in order.
const STUDIES: [&[(Effect, u8)]; 2] = [
    &[
        (Effect::Weapons, 1),
        (Effect::Weapons, 2),
        (Effect::Weapons, 3),
    ],
    &[
        (Effect::Armour, 1),
        (Effect::Armour, 2),
        (Effect::Armour, 3),
        (Effect::Flanks, 1),
    ],
];

struct Script {
    /// Each side's last main building and the place it studies.
    buildings: [[u16; 2]; 2],
    army: [[UnitId; 2]; 2],
    starts: Vec<(i32, i32)>,
    called_off: bool,
}

impl Script {
    /// The place side `p` studies, once it stands.
    fn place(&self, world: &World, p: PlayerId) -> Option<StructureHandle> {
        let building = self.buildings[usize::from(p)][1];
        (world.structures()?.iter())
            .find(|s| s.owner == p && s.building == building)
            .map(|s| s.handle)
    }

    fn tick(&mut self, world: &World, out: &mut Vec<PlayerCommand>) {
        let t = world.tick_count();
        for p in 0..2u8 {
            let mut order = |command| out.push(PlayerCommand { player: p, command });
            let side = usize::from(p);
            let start = self.starts[side];
            if t == BUILD_AT {
                let mut built: Vec<(i32, i32)> = Vec::new();
                for building in self.buildings[side] {
                    let (x, y) = nearest(world, (start.0 + 8, start.1 + 8), |x, y| {
                        world.can_build(building, (x, y), 0).is_ok()
                            && (built.iter())
                                .all(|&(bx, by)| (bx - x).abs().max((by - y).abs()) >= 8)
                    })
                    .expect("room for a building");
                    built.push((x, y));
                    order(Command::SpawnStructure {
                        building,
                        tile: (x as i16, y as i16),
                        turn: 0,
                    });
                }
            }
            if t == RAISE_AT {
                let (a, b) = (self.starts[0], self.starts[1]);
                let middle = ((a.0 + b.0) / 2, (a.1 + b.1) / 2);
                let (dx, dy) = ((start.0 - middle.0) as f32, (start.1 - middle.1) as f32);
                let len = dx.hypot(dy).max(1.0);
                let (dx, dy) = (dx / len, dy / len);
                let house = self.buildings[side][1];
                for (unit, along) in self.army[side].into_iter().zip([-7.0, 7.0]) {
                    let want = (
                        middle.0 + (dx * 9.0 - dy * along) as i32,
                        middle.1 + (dy * 9.0 + dx * along) as i32,
                    );
                    let (x, y) = nearest(world, want, |x, y| {
                        world.can_build(house, (x - 1, y - 1), 0).is_ok()
                    })
                    .expect("open ground");
                    order(Command::SpawnRegiment {
                        unit,
                        position: FxVec2::new(Fx::from_int(x), Fx::from_int(y)),
                        facing: Angle(0),
                    });
                }
            }
            // Each goes for the nearest foe.
            if t > RAISE_AT && t.is_multiple_of(5 * TICKS_PER_SECOND) {
                let army = self.army.as_flattened();
                for r in world.regiments.iter().filter(|r| r.owner == p) {
                    if !self.army[side].contains(&r.unit) || r.morale.broken() {
                        continue;
                    }
                    let foe = (world.regiments.iter())
                        .filter(|f| f.owner != p && army.contains(&f.unit))
                        .min_by_key(|f| (f.position - r.position).length_sq_raw());
                    if let Some(foe) = foe {
                        order(Command::AttackMove {
                            regiment: r.handle,
                            target: foe.position,
                            facing: None,
                            files: 0,
                            brigade: 0,
                            pace: Fx::ZERO,
                        });
                    }
                }
            }
            let (Some(research), Some(place)) = (world.research(), self.place(world, p)) else {
                continue;
            };
            if p == 0 && t == CALL_OFF_AT {
                self.called_off = research.studying(place).is_some();
                order(Command::CallOff { structure: place });
                continue;
            }
            if research.studying(place).is_some() || !t.is_multiple_of(TICKS_PER_SECOND) {
                continue;
            }
            let building = self.buildings[side][1];
            let next = (STUDIES[side].iter()).find_map(|&(effect, level)| {
                (research.table().iter())
                    .position(|r| r.building == building && r.effect == effect && r.level == level)
                    .map(|i| i as u8)
                    .filter(|&i| !research.knows(p, i))
            });
            if let Some(item) = next.filter(|&i| world.can_research(p, place, i).is_ok()) {
                order(Command::Research {
                    structure: place,
                    item,
                });
            }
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
    let mut script = Script {
        buildings: [
            [real.building("Daimyo's Citadel"), real.building("Forge")],
            [real.building("Grand Bourse"), real.building("Guildhall")],
        ],
        army: [
            [real.unit("Yari Ashigaru"), real.unit("Yumi Ashigaru")],
            [real.unit("Bone Pikes"), real.unit("Crossbow Auditors")],
        ],
        starts: game.map.starts().to_vec(),
        called_off: false,
    };
    let mut out = Vec::new();
    while world.tick_count() < MINUTES * 60 * TICKS_PER_SECOND {
        out.clear();
        script.tick(&world, &mut out);
        let stats = rec.tick(&mut world, &out);
        assert_eq!(
            stats.commands_rejected,
            0,
            "at tick {}: {out:?}",
            world.tick_count() - 1
        );
    }
    assert!(script.called_off, "the Clans' first study was called off");
    let mut replay = rec.finish();
    replay.note = format!(
        "{NAME}: Conquest recorded from gc_game's research_golden.rs, seed {SEED:#x}, Ribcage \
         Pass; Ember Clans v Carrion Concord, scripted: both study to the third level, one \
         study is called off, and two regiments a side fight with it, {MINUTES} minutes"
    );
    replay
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both sides learn all the script has them study, and shoot and fight
    /// with it.
    #[test]
    fn both_sides_study_and_then_fight() {
        let replay = record();
        let mut world = replay.new_world();
        let mut fought = false;
        for t in 0..replay.info().ticks {
            world.tick(replay.commands_at(t));
            fought |= t > RAISE_AT && world.regiments.iter().any(|r| r.engaged);
        }
        assert!(fought, "the regiments met");
        let research = world.research().expect("a Conquest match");
        for (p, studies) in (0..).zip(STUDIES) {
            for &(effect, level) in studies {
                assert!(research.lore(p).level(effect) >= level, "{p} {effect:?}");
            }
        }
    }
}
