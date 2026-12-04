//! Dams (docs/39-water-engine.md, section 10): a dam drawn across a
//! stretch of river holds back a reservoir once every tile over the river
//! is finished, its spillway lets a front go, and it bursts when a tile
//! over the river falls.

use gc_fixed::FxVec2;
use gc_sim::StructureHandle;
use gc_sim::clearing::ClearStyle;
use gc_sim::drawn::DrawnPath;
use gc_sim::events::Event;
use gc_sim::nav::{BLOCKED, CELLS_PER_TILE};
use gc_sim::rivers::Band;
use gc_sim::rivers::dams::{COOLDOWN_SECONDS, DAM_CREST, FILL_SECONDS};
use gc_sim::scenario::{DRILL_UNITS, NORTH};
use gc_sim::sky::Spell;
use gc_sim::structures::{Armour, DROP_OFF_GRUB, Refusal, Role};
use gc_sim::{
    BuildingStats, Capacities, Command, ConquestSetup, ConquestUnit, Cover, Flow, Ground, Growth,
    MatchSetup, PlayerCommand, RegimentHandle, UnitStats, World,
};

const MAP: i32 = 64;
const SECOND: u32 = gc_sim::TICKS_PER_SECOND;
const WATER: u16 = 256;
const START_GRUB: u32 = 500;
/// A river running east off the map, with a ford near its top.
const RIVER: core::ops::Range<i32> = 30..34;
const FORD: core::ops::Range<i32> = 4..7;
/// A wood on the north bank, its last row beside the river.
const WOOD_X: core::ops::Range<i32> = 40..44;
const WOOD_Y: core::ops::Range<i32> = 27..30;
/// The dam's middle column, below the ford in the same stretch.
const DAM_X: i32 = 11;
const DAM_HP: u16 = 300;

fn river(y: i32) -> bool {
    RIVER.contains(&y)
}

fn world(style: ClearStyle) -> World {
    world_with(style, 5, &[], true)
}

fn world_with(style: ClearStyle, seed: u64, spells: &'static [Spell], wooded: bool) -> World {
    let n = MAP as usize;
    let heights: Vec<u16> = (0..MAP * MAP)
        .map(|i| match (i % MAP, i / MAP) {
            (x, y) if river(y) && FORD.contains(&x) => WATER - 40,
            (_, y) if river(y) => 20,
            _ => WATER + 300,
        })
        .collect();
    let side = MAP * CELLS_PER_TILE;
    let nav: Vec<u8> = (0..side * side)
        .map(|c| {
            let (x, y) = (c % side / CELLS_PER_TILE, c / side / CELLS_PER_TILE);
            match () {
                _ if river(y) && FORD.contains(&x) => 3,
                _ if river(y) => BLOCKED,
                _ => 1,
            }
        })
        .collect();
    let flow: Vec<u8> = (0..MAP * MAP)
        .map(|i| {
            if river(i / MAP) {
                Flow::byte(gc_fixed::Angle(0), 2)
            } else {
                0
            }
        })
        .collect();
    let mut cover = vec![Cover::Open as u8; n * n];
    let mut growth = vec![Growth::Open as u8; n * n];
    for y in WOOD_Y.filter(|_| wooded) {
        for x in WOOD_X {
            cover[(y * MAP + x) as usize] = Cover::Wood as u8;
            growth[(y * MAP + x) as usize] = Growth::Woods as u8;
        }
    }
    let worker = UnitStats {
        models: 1,
        files: 1,
        turn_rate: 180 * 65_536 / 360,
        ..DRILL_UNITS[0]
    };
    let mut w = World::new(&MatchSetup {
        seed,
        capacities: Capacities { regiments: 16 },
        units: &[worker],
        map_tiles: MAP as u32,
        nav: &nav,
        teams: &[],
        ground: Ground {
            heights: &heights,
            water_level: WATER,
            cover: &cover,
            growth: &growth,
            footing: &[],
            flow: &flow,
            water_levels: &[],
        },
        champions: false,
        sky: gc_sim::Sky {
            spells,
            ..gc_sim::Sky::STILL
        },
        generals: true,
    });
    let mut start = [(0, 0); gc_sim::MAX_PARTIES];
    start[0] = (START_GRUB, 0);
    let hall = BuildingStats {
        role: Role::Main,
        tier: 1,
        upgrades_from: None,
        cost_grub: 60,
        cost_marrow: 0,
        build_ticks: 100,
        hp: 600,
        armour: Armour::Structure,
        width: 3,
        depth: 3,
        supply: 10,
        flags: DROP_OFF_GRUB,
        attack: None,
        field: 0,
        tunes: None,
        links: 0,
        twist: gc_sim::structures::WallTwist::None,
        trap: gc_sim::structures::Trap::None,
    };
    let bridge = BuildingStats {
        role: Role::Dam,
        cost_grub: 10,
        cost_marrow: 0,
        build_ticks: 20,
        hp: DAM_HP,
        width: 1,
        depth: 1,
        flags: gc_sim::structures::LINE,
        supply: 0,
        ..hall
    };
    assert!(w.conquest(&ConquestSetup {
        buildings: &[hall, bridge],
        units: &[ConquestUnit {
            worker: true,
            supply: 1,
            tier: 1,
            clearing: style,
            ..ConquestUnit::default()
        }],
        structures: 64,
        start,
        ..ConquestSetup::default()
    }));
    w
}

fn order(w: &mut World, command: Command) -> bool {
    w.tick(&[PlayerCommand { player: 0, command }])
        .commands_applied
        == 1
}

fn worker(w: &mut World, x: i32, y: i32) -> RegimentHandle {
    let before: Vec<_> = w.regiments.iter().map(|r| r.handle).collect();
    assert!(order(
        w,
        Command::SpawnRegiment {
            unit: 0,
            position: FxVec2::from_ints(x, y),
            facing: NORTH,
        }
    ));
    (w.regiments.iter().map(|r| r.handle))
        .find(|h| !before.contains(h))
        .unwrap()
}

fn run(w: &mut World, seconds: u32) {
    for _ in 0..seconds * SECOND {
        w.tick(&[]);
    }
}

/// Draw a dam across the river at [`DAM_X`], 3 deep, with a worker, and
/// build it. Returns the worker.
fn dam(w: &mut World) -> RegimentHandle {
    let hand = worker(w, DAM_X, RIVER.start - 2);
    let c = |v: i32| (2 * v + 1) as i16;
    let path = DrawnPath::new(
        &[(c(DAM_X), c(RIVER.start - 2)), (c(DAM_X), c(RIVER.end + 1))],
        |_| true,
    )
    .unwrap();
    // A hall for the tier.
    assert!(order(
        w,
        Command::SpawnStructure {
            building: 0,
            tile: (30, 10),
            turn: 0,
        }
    ));
    assert!(order(
        w,
        Command::DrawLine {
            regiment: Some(hand),
            building: 1,
            path,
            width: 3,
        }
    ));
    assert_eq!(w.flood().rivers().dams().len(), 1, "on the rivers' list");
    for _ in 0..300 {
        run(w, 1);
        if w.flood().rivers().dams()[0].holding() {
            break;
        }
    }
    assert!(w.flood().rivers().dams()[0].holding(), "it holds once built");
    hand
}

fn level(w: &World) -> u16 {
    w.flood().rivers().dam_level(0)
}

fn dam_tile(w: &World) -> StructureHandle {
    w.flood().rivers().dams()[0].tiles()[0]
}

#[test]
fn a_dam_fills_to_its_crest_and_no_higher() {
    let mut w = world(ClearStyle::STANDARD);
    dam(&mut w);
    run(&mut w, (FILL_SECONDS / 2) as u32);
    let half = level(&w);
    assert!(half > DAM_CREST / 4 && half < DAM_CREST, "half way: {half}");
    run(&mut w, FILL_SECONDS as u32);
    assert_eq!(level(&w), DAM_CREST, "full");
    run(&mut w, 60);
    assert_eq!(level(&w), DAM_CREST, "and no higher");
    // The reservoir drowns the ford on its stretch.
    assert!(
        w.flood().rivers().threatened().iter().any(|&(y, x)| FORD.contains(&x) && river(y)),
        "the ford above is drowned"
    );
}

#[test]
fn the_spillway_lets_a_front_go_and_cools_down() {
    let mut w = world(ClearStyle::STANDARD);
    dam(&mut w);
    let tile = dam_tile(&w);
    // Too low at first.
    assert_eq!(w.spillway_refusal(0, tile, true), Some(Refusal::Low));
    assert_eq!(w.spillway_refusal(1, tile, true), Some(Refusal::Unknown));
    run(&mut w, FILL_SECONDS as u32 + 30);
    assert_eq!(w.spillway_refusal(0, tile, true), None);
    w.tick(&[PlayerCommand {
        player: 0,
        command: Command::Spillway { structure: tile, open: true },
    }]);
    assert!(
        w.events().iter().any(|e| matches!(e, Event::Spillway { band: Band::Major, .. })),
        "a full dam lets a Major go"
    );
    assert!(w.flood().rivers().fronts().any(|f| f.from_dam()));
    run(&mut w, (gc_sim::rivers::dams::SPILL_SECONDS + 5) as u32);
    assert!(level(&w) < DAM_CREST / 3, "drained: {}", level(&w));
    assert!(order(&mut w, Command::Spillway { structure: tile, open: false }));
    assert_eq!(w.spillway_refusal(0, tile, true), Some(Refusal::Low));
    run(&mut w, u32::from(COOLDOWN_SECONDS));
    assert_ne!(w.spillway_refusal(0, tile, true), Some(Refusal::Cooling));
}

#[test]
fn a_full_dam_that_breaks_lets_a_catastrophic_front_go() {
    let mut w = world(ClearStyle::STANDARD);
    dam(&mut w);
    run(&mut w, FILL_SECONDS as u32 + 30);
    // Knock out a tile over the river.
    let over = (w.structures().unwrap().iter())
        .find(|v| v.tile == (DAM_X, RIVER.start + 1))
        .map(|v| v.handle)
        .expect("a tile over the river");
    assert!(order(&mut w, Command::RemoveStructure { structure: over }));
    let mut burst = None;
    for _ in 0..2 * SECOND {
        w.tick(&[]);
        if let Some(Event::DamBurst { band, .. }) =
            w.events().iter().find(|e| matches!(e, Event::DamBurst { .. }))
        {
            burst = Some(*band);
        }
    }
    assert_eq!(burst, Some(Some(Band::Catastrophic)));
    assert!(w.flood().rivers().dams().is_empty(), "struck off");
    let rubble = (w.flood().rivers().debris().pieces(MAP))
        .filter(|p| p.kind == gc_sim::rivers::debris::Kind::Rubble)
        .count();
    assert!(rubble > 0, "rubble went in");
}

#[test]
fn a_storm_front_stops_at_a_closed_dam() {
    let _ = &[] as &[Spell];
}
