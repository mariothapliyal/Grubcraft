//! Rivers written into a map file (docs/48, stage 2) work in the
//! simulation as grown land's do: the water engine finds the river, its
//! stretches and its fords; a storm sends a front down it; long rain
//! shuts its fords; and a dam drawn across a stretch with a ford holds
//! back a reservoir and lets a front go through its spillway.

use gc_fixed::FxVec2;
use gc_map::{Map, MapDef};
use gc_sim::drawn::DrawnPath;
use gc_sim::events::Event;
use gc_sim::rivers::Front;
use gc_sim::scenario::{DRILL_UNITS, NORTH};
use gc_sim::sky::{Spell, Weather, WeatherKind};
use gc_sim::structures::{Armour, DROP_OFF_GRUB, LINE, Role};
use gc_sim::{
    BuildingStats, Capacities, Command, ConquestSetup, ConquestUnit, MatchSetup, PlayerCommand,
    RegimentHandle, Sky, UnitStats, World,
};

const SECOND: u32 = gc_sim::TICKS_PER_SECOND;

/// A river springing on a plateau in the west, falling to the map's line
/// where the plateau slopes down, and running off the east edge, with a
/// ford on its high reach and one on its low reach.
const RIVER: &str =
    "MapDef(name: \"River\", size: Duel, symmetry: None, players: 2, base: 64, water: 24,
    terrain: [(shape: Rect(min: (0, 0), max: (40, 128)), mode: Raise, height: 112, edge: 16)],
    objects: [],
    rivers: [(points: [(0, 64), (36, 64), (46, 64), (128, 64)], width: 4, mouth: Some(8),
              levels: [96, 80, 24, 24],
              fords: [(at: (20, 64)), (at: (90, 64))])])";

const STORM: Weather = Weather {
    kind: WeatherKind::Rain,
    strength: 255,
    cloud: 255,
    wind: (0, 0),
};

/// Changing weather: a storm ten seconds in.
const CHANGING: &[Spell] = &[
    Spell {
        at: 0,
        weather: Weather::FAIR,
    },
    Spell {
        at: 10 * SECOND,
        weather: STORM,
    },
    Spell {
        at: 4 * 60 * SECOND,
        weather: Weather::FAIR,
    },
];

/// Rain all match long.
const RAIN: &[Spell] = &[Spell {
    at: 0,
    weather: STORM,
}];

fn map() -> Map {
    Map::from_def(&MapDef::parse(RIVER).unwrap())
}

fn world(map: &Map, seed: u64, spells: &'static [Spell]) -> World {
    let nav = map.sim_nav_costs();
    let worker = UnitStats {
        models: 1,
        files: 1,
        turn_rate: 180 * 65_536 / 360,
        ..DRILL_UNITS[0]
    };
    let mut w = World::new(&MatchSetup {
        seed,
        capacities: Capacities { regiments: 16 },
        units: &[worker, DRILL_UNITS[0]],
        map_tiles: map.tiles,
        nav: &nav,
        teams: &[],
        ground: map.ground(),
        champions: false,
        sky: Sky {
            spells,
            ..Sky::STILL
        },
        generals: false,
    });
    // Building 0 is a hall (for the dam's tier), 1 the dam.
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
    let dam = BuildingStats {
        role: Role::Dam,
        cost_grub: 10,
        build_ticks: 20,
        hp: 300,
        width: 1,
        depth: 1,
        flags: LINE,
        supply: 0,
        ..hall
    };
    let mut start = [(0, 0); gc_sim::MAX_PARTIES];
    start[0] = (2000, 0);
    let unit = ConquestUnit {
        supply: 1,
        tier: 1,
        ..ConquestUnit::default()
    };
    assert!(w.conquest(&ConquestSetup {
        buildings: &[hall, dam],
        units: &[
            ConquestUnit {
                worker: true,
                ..unit
            },
            unit
        ],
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

fn run(w: &mut World, seconds: u32) {
    for _ in 0..seconds * SECOND {
        w.tick(&[]);
    }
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

#[test]
fn the_water_engine_finds_a_written_river() {
    let map = map();
    let w = world(&map, 1, &[]);
    let rivers = w.flood().rivers();
    assert_eq!(rivers.river_count(), 1);
    // 128 tiles of river in stretches of 16 tiles of reach.
    assert!(rivers.stretches() >= 8, "{}", rivers.stretches());
    assert_eq!(rivers.fords(), 2);
}

#[test]
fn long_rain_shuts_the_fords() {
    let map = map();
    let mut w = world(&map, 1, RAIN);
    assert!(!w.flood().closed());
    run(&mut w, 6 * 60);
    assert!(w.flood().closed(), "the fords shut in the rain");
}

#[test]
fn a_storm_sends_a_front_down_a_written_river() {
    let map = map();
    let front = (0..256).any(|seed| {
        let mut w = world(&map, seed, CHANGING);
        run(&mut w, 12);
        w.flood().rivers().fronts().next().is_some()
    });
    assert!(front, "some seed's storm sends a front down the river");
}

#[test]
fn a_dam_holds_on_a_written_river_and_spills() {
    let map = map();
    let mut w = world(&map, 1, &[]);
    assert!(order(
        &mut w,
        Command::SpawnStructure {
            building: 0,
            tile: (100, 30),
            turn: 0,
        }
    ));
    // Across the low reach, a little above the low ford (in its stretch).
    let x = 84;
    let hand = worker(&mut w, x, 56);
    let c = |v: i32| (2 * v + 1) as i16;
    let path = DrawnPath::new(&[(c(x), c(56)), (c(x), c(73))], |_| true).unwrap();
    assert!(order(
        &mut w,
        Command::DrawLine {
            regiment: Some(hand),
            building: 1,
            path,
            width: 3,
        }
    ));
    assert_eq!(w.flood().rivers().dams().len(), 1, "the dam is laid");
    let mut held = false;
    for _ in 0..300 {
        run(&mut w, 1);
        if w.flood().rivers().dams()[0].holding() {
            held = true;
            break;
        }
    }
    assert!(held, "the dam holds");
    // Its reservoir fills, and its spillway lets a front go once a third full.
    run(&mut w, 120);
    assert!(w.flood().rivers().dam_level(0) > 0);
    let structure = w.flood().rivers().dams()[0].tiles()[0];
    w.tick(&[PlayerCommand {
        player: 0,
        command: Command::Spillway {
            structure,
            open: true,
        },
    }]);
    assert!(
        w.events()
            .iter()
            .any(|e| matches!(e, Event::Spillway { .. })),
        "the spillway opens"
    );
    assert!(w.flood().rivers().fronts().any(Front::from_dam));
}
