//! A scene to look at, not a golden: a river-fed moat two tiles wide before a
//! Stone Wall and its Gate, an Earth Bank beyond it, all drawn by workers, and
//! an army that marches out over the gate's crossing and back. Recorded with
//!
//! ```text
//! MOAT_SCENE=out.gcr cargo test --release -p gc_game moat_scene -- --ignored --nocapture
//! ```

use gc_data::Faction;
use gc_replay::Recorder;
use gc_sim::{Command, PlayerCommand, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::Tempo;

use crate::conquest::{self, tile_centre};
use crate::conquest_golden::Kit;
use crate::headless::{Headless, Real};

const SEED: u64 = 11;
const GROWN: usize = gc_map::SHIPPED.len() + 1 + gc_map::wilds::Wildness::ALL.len();
const GATE: (i32, i32) = (55, 113);
/// When the army marches out and back, and the end, seconds.
const OUT_AT: u32 = 200;
const BACK_AT: u32 = 245;
const SECONDS: u32 = 300;

/// Player 0's regiments of `unit` west of tile `x`.
fn own(world: &World, unit: gc_sim::UnitId, x: i32) -> Vec<gc_sim::RegimentHandle> {
    (world.regiments.iter())
        .filter(|r| r.owner == 0 && r.unit == unit && r.position.x.floor_int() < x)
        .map(|r| r.handle)
        .collect()
}

#[test]
#[ignore = "records a scene to look at"]
fn moat_scene() {
    let Ok(to) = std::env::var("MOAT_SCENE") else {
        return;
    };
    let real = Real::load();
    let map = conquest::make_map(GROWN, 0, SEED);
    let game = Headless::new(&real, map, &[Faction::EmberClans; 2], SEED);
    let mut plan = game.plan(Tempo::Swift, Victories::BOTH);
    plan.start[0] = (20_000, 6_000);
    let near = tile_centre(GATE);
    let clear = |at: gc_fixed::FxVec2| (at - near).length() > gc_fixed::Fx::from_int(45);
    plan.camps.retain(|c| clear(c.at));
    plan.sites.retain(|c| clear(c.at));
    plan.companies.retain(|c| clear(c.home));
    let mut world = game.world(&plan);
    let mut rec = Recorder::new(&game.setup(), &world, String::new()).conquest(plan);
    game.open(&mut world, |w, orders| rec.tick(w, orders));
    let kit = Kit::of(&real.data, &real.table, Faction::EmberClans);
    let order = |command| PlayerCommand { player: 0, command };
    let set_down = |unit, at| {
        order(Command::SpawnRegiment {
            unit,
            position: tile_centre(at),
            facing: crate::stress::arena::EAST,
        })
    };
    let army: Vec<(i32, i32)> = (0..6)
        .map(|i| (44 - 6 * (i / 3), 107 + 7 * (i % 3)))
        .collect();
    let mut men = Vec::new();
    while world.tick_count() < SECONDS * TICKS_PER_SECOND {
        let t = world.tick_count();
        let mut out = Vec::new();
        if t == 2 {
            out.push(order(Command::SpawnStructure {
                building: real.building("Gate"),
                tile: (GATE.0 as i16, GATE.1 as i16),
                turn: 0,
            }));
            out.extend((0..8).map(|k| set_down(kit.worker, (50, 104 + 3 * k))));
        }
        if t == 6 {
            let crew = own(&world, kit.worker, 54);
            let lines = [
                ("Moat", (60, 105), (60, 123)),
                ("Moat", (61, 105), (61, 124)),
                ("Moat", (59, 124), (49, 128)),
                ("Moat", (60, 125), (50, 129)),
                ("Palisade", (56, 105), (56, 112)),
                ("Palisade", (56, 117), (56, 120)),
                ("Earth Bank", (68, 106), (68, 111)),
                ("Earth Bank", (68, 118), (68, 124)),
            ];
            for (i, (name, a, b)) in lines.into_iter().enumerate() {
                out.push(order(Command::DrawLine {
                    regiment: crew.get(i).copied(),
                    building: real.building(name),
                    path: gc_sim::drawn::DrawnPath::straight(a, b),
                    width: 1,
                }));
            }
        }
        if t == OUT_AT * TICKS_PER_SECOND - 10 {
            out.extend(army.iter().map(|&at| set_down(kit.fighter, at)));
        }
        if t == OUT_AT * TICKS_PER_SECOND {
            men = own(&world, kit.fighter, 54);
        }
        for (when, dx) in [(OUT_AT, 34), (BACK_AT, 0)] {
            if t == when * TICKS_PER_SECOND {
                for (&regiment, &(x, y)) in men.iter().zip(&army) {
                    let to = tile_centre((x + dx, y));
                    out.push(crate::stress::arena::move_to(0, regiment, to));
                }
            }
        }
        let stats = rec.tick(&mut world, &out);
        if stats.commands_rejected > 0 {
            println!(
                "at {t}: {} refused of {}",
                stats.commands_rejected,
                out.len()
            );
        }
        if t.is_multiple_of(20 * TICKS_PER_SECOND) {
            let st = world.structures().expect("Conquest");
            let near = |v: &gc_sim::StructureView| {
                (50..75).contains(&v.tile.0) && (100..130).contains(&v.tile.1)
            };
            let all = st.iter().filter(near).count();
            let done = st.iter().filter(|v| near(v) && v.finished()).count();
            let wet = world.channels().filter(|c| c.1).count();
            let over = world.channels().filter(|c| c.2).count();
            let at: Vec<_> = (men.iter().filter_map(|&h| world.regiments.get(h)))
                .map(|r| (r.position.x.floor_int(), r.position.y.floor_int()))
                .collect();
            let left: Vec<_> = (st.iter().filter(|v| near(v) && !v.finished()))
                .map(|v| (v.tile, v.built_percent))
                .collect();
            let s = t / TICKS_PER_SECOND;
            println!(
                "{s} s: {done} of {all} built, {wet} wet, {over} covered, unfinished {left:?}; men {at:?}"
            );
        }
    }
    let mut replay = rec.finish();
    replay.header.map = Some(GROWN as u8);
    replay.header.map_maker = Some(gc_map::MAP_MAKER);
    replay.save(to).expect("saved");
}
