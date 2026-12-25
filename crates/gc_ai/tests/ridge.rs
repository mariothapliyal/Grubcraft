//! The battle AI on hilly ground (docs/20-ambushes.md, "Line of sight and
//! dead ground"): armies a hill hides from each other still find each
//! other, and a cunning general hides its fast regiments behind a ridge.

use gc_ai::army::{Placement, spawn_commands};
use gc_ai::scripted::ChargeBot;
use gc_ai::{Difficulty, Mind, MindConfig, Minds, Perception, Role, Terrain};
use gc_sim::scenario::DRILL_UNITS;
use gc_sim::terrain::HEIGHT_UNITS;
use gc_sim::{Capacities, Ground, MatchSetup, UnitId, World};
use glam::Vec2;

const MAP: u32 = 256;
const NORTH: Vec2 = Vec2::new(0.0, -1.0);
const SOUTH: Vec2 = Vec2::new(0.0, 1.0);
const SPEARS: UnitId = 0;
const CAVALRY: UnitId = 1;
const ARCHERS: UnitId = 2;

/// Land rising to `high(x, y)` tiles, on a plain a tile above the water, with
/// one tree in a corner so the map has cover.
fn land(high: impl Fn(f32, f32) -> f32) -> (Vec<u16>, Vec<u8>) {
    let tiles = || (0..MAP * MAP).map(|i| (i % MAP, i / MAP));
    let heights = tiles()
        .map(|(x, y)| ((1.0 + high(x as f32, y as f32)) * HEIGHT_UNITS as f32) as u16)
        .collect();
    let cover = tiles().map(|t| if t == (0, 0) { 2 } else { 0 }).collect();
    (heights, cover)
}

fn world((heights, cover): &(Vec<u16>, Vec<u8>)) -> World {
    World::new(&MatchSetup {
        seed: 7,
        capacities: Capacities { regiments: 32 },
        units: &DRILL_UNITS,
        map_tiles: MAP,
        nav: &[],
        teams: &[],
        ground: Ground {
            heights,
            cover,
            ..Ground::FLAT
        },
        champions: false,
        sky: gc_sim::Sky::STILL,
        generals: true,
    })
}

fn minds((heights, cover): &(Vec<u16>, Vec<u8>), generals: &[(u8, &str)]) -> Minds {
    let tall = (heights.iter())
        .map(|&h| f32::from(h) / HEIGHT_UNITS as f32)
        .collect();
    let terrain = Terrain::new(&vec![1; (MAP * MAP * 4) as usize], MAP)
        .with_heights(tall, 0.0)
        .with_cover(cover.clone());
    let mut minds = Minds::new(terrain);
    for &(party, name) in generals {
        minds.add(Mind::new(MindConfig {
            party,
            difficulty: Difficulty::General,
            personality: gc_ai::personality::find(name).unwrap(),
            seed: 11,
        }));
    }
    minds
}

/// Four spears, archers behind them and cavalry at both ends.
fn army(y: f32, facing: Vec2) -> Vec<Placement> {
    let at = |unit, x: f32, back: f32| Placement {
        unit,
        position: Vec2::new(x, y - facing.y * back),
        facing,
    };
    vec![
        at(SPEARS, 98.0, 0.0),
        at(SPEARS, 118.0, 0.0),
        at(SPEARS, 138.0, 0.0),
        at(SPEARS, 158.0, 0.0),
        at(ARCHERS, 128.0, 8.0),
        at(CAVALRY, 80.0, 6.0),
        at(CAVALRY, 176.0, 6.0),
    ]
}

#[test]
fn armies_a_ridge_hides_from_each_other_still_meet() {
    // A ridge four tiles high right across the map between them.
    let ground = land(|_, y| (4.0 - (y - 128.0).abs() * 0.5).max(0.0));
    for generals in [
        ["The Deep Hive", "The Deep Hive"],
        ["The Deep Hive", "The Red Banner"],
    ] {
        let mut world = world(&ground);
        let mut out = Vec::new();
        spawn_commands(0, &army(200.0, NORTH), &mut out);
        spawn_commands(1, &army(56.0, SOUTH), &mut out);
        world.tick(&out);
        let theirs = world.regiments.iter().find(|r| r.owner == 1).unwrap();
        assert!(!world.sees(0, theirs.handle), "the ridge hides nobody");
        let mut minds = minds(&ground, &[(0, generals[0]), (1, generals[1])]);
        let fighting = |w: &World| w.regiments.iter().filter(|r| r.engaged).count() >= 4;
        while !fighting(&world) {
            assert!(
                world.tick_count() < 180 * 20,
                "{generals:?} never met: {} / {}",
                minds.get(0).unwrap().summary(),
                minds.get(1).unwrap().summary()
            );
            out.clear();
            minds.tick(&world, &mut out);
            world.tick(&out);
        }
    }
}

#[test]
fn a_cunning_general_hides_its_fast_troops_behind_a_ridge_and_springs_them() {
    // Low ridges beside the lines, across the way the enemy comes.
    let ground = land(|x, y| {
        let beside = (x - 128.0).abs() > 12.0 && (x - 128.0).abs() < 60.0;
        if beside {
            (4.0 - (y - 180.0).abs()).max(0.0)
        } else {
            0.0
        }
    });
    let mut world = world(&ground);
    let mut out = Vec::new();
    spawn_commands(0, &army(200.0, NORTH), &mut out);
    let foe = &army(70.0, SOUTH)[..5];
    spawn_commands(1, foe, &mut out);
    world.tick(&out);
    let mut minds = minds(&ground, &[(0, "The Deep Hive")]);
    let (mut bot, mut view) = (ChargeBot::new(1), Perception::new());
    let (mut hid, mut sprung) = (0, false);
    while world.tick_count() < 120 * 20 {
        out.clear();
        if world.tick_count() >= 25 * 20 {
            view.capture_for(&world, 1);
            bot.tick(&view, &mut out);
        }
        minds.tick(&world, &mut out);
        world.tick(&out);
        if std::env::var_os("AI_TRACE").is_some() && world.tick_count().is_multiple_of(60) {
            println!("{}", minds.get(0).unwrap().summary());
            for r in world.regiments.iter() {
                println!(
                    "  {} {} at {:?} {}{}{}",
                    r.owner,
                    r.unit,
                    gc_ai::perception::v2(r.position),
                    if world.hidden(r.handle) {
                        "hidden "
                    } else {
                        ""
                    },
                    if world.sees(1 - r.owner, r.handle) {
                        "seen "
                    } else {
                        ""
                    },
                    if r.engaged { "fighting" } else { "" },
                );
            }
        }
        let members = &minds.get(0).unwrap().captain().members;
        let lying = members.iter().filter(|m| {
            m.role == Role::Ambusher && world.hidden(m.handle) && !world.sees(1, m.handle)
        });
        hid = hid.max(lying.count());
        sprung |= (world.events().iter()).any(|e| match e {
            gc_sim::events::Event::Ambush(a) => {
                (world.regiments.get(a.ambusher)).is_some_and(|r| r.owner == 0)
            }
            _ => false,
        });
    }
    assert!(hid > 0, "nobody lay in wait behind the ridge");
    assert!(sprung, "and nobody was sprung on");
}
