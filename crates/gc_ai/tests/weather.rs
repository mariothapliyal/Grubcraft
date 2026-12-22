//! The computer players read the sky (docs/32-changing-land.md, "Weather
//! and the time of day"): archers' reach as fog, rain and night leave it,
//! the march as snow leaves it, and mud underfoot.

use gc_ai::ground::Line;
use gc_ai::{Perception, Terrain};
use gc_fixed::FxVec2;
use gc_map::{FieldMap, GROWN};
use gc_sim::nav::CELLS_PER_TILE;
use gc_sim::scenario::{DRILL_UNITS, NORTH};
use gc_sim::structures::{Armour, Role, Trap, WallTwist};
use gc_sim::{
    BuildingStats, Capacities, Command, ConquestSetup, ConquestUnit, Ground, MatchSetup,
    PlayerCommand, PlayerId, Sky, Spell, TICKS_PER_SECOND, Weather, WeatherKind, World,
};
use glam::Vec2;

const ARCHERS: usize = 2;
/// Six minutes of heavy rain: long enough to soak the banks through.
const RAIN_TICKS: u32 = TICKS_PER_SECOND * 60 * 6;

fn spell(kind: WeatherKind) -> [Spell; 1] {
    [Spell {
        at: 0,
        weather: Weather {
            kind,
            strength: 255,
            ..Weather::FAIR
        },
    }]
}

/// Heavy rain for [`RAIN_TICKS`], then clear skies.
fn rain_then_clear() -> [Spell; 2] {
    let [rain] = spell(WeatherKind::Rain);
    let [clear] = spell(WeatherKind::Clear);
    [
        rain,
        Spell {
            at: RAIN_TICKS,
            ..clear
        },
    ]
}

fn world<'a>(ground: Ground<'a>, nav: &'a [u8], tiles: u32, spells: &'a [Spell]) -> World {
    World::new(&MatchSetup {
        seed: 1,
        capacities: Capacities { regiments: 8 },
        units: &DRILL_UNITS,
        map_tiles: tiles,
        nav,
        teams: &[],
        ground,
        champions: false,
        sky: Sky {
            spells,
            ..Sky::STILL
        },
        generals: false,
    })
}

#[test]
fn fog_shortens_the_archers_the_minds_see_and_snow_their_march() {
    let read = |kind| {
        let spells = spell(kind);
        let w = world(Ground::FLAT, &[], 64, &spells);
        let mut view = Perception::new();
        view.capture(&w);
        (view.units[ARCHERS].range, view.units[ARCHERS].speed)
    };
    let (clear_range, clear_speed) = read(WeatherKind::Clear);
    let (fog_range, _) = read(WeatherKind::Fog);
    let (_, snow_speed) = read(WeatherKind::Snow);
    assert!(
        (fog_range / clear_range - 0.4).abs() < 0.01,
        "{fog_range} of {clear_range}"
    );
    assert!(
        (snow_speed / clear_speed - 0.85).abs() < 0.01,
        "{snow_speed} of {clear_speed}"
    );
}

#[test]
fn the_minds_ground_follows_the_mud_the_rain_soaks() {
    let map = FieldMap {
        choice: GROWN,
        tiles: 192,
        seed: 1,
        ring: 0,
    }
    .make();
    let nav = map.sim_nav_costs();
    let spells = spell(WeatherKind::Rain);
    let mut w = world(map.ground(), &nav, map.tiles, &spells);
    let n = map.tiles;
    let soft_tiles = |t: &Terrain| (0..n * n).filter(|i| t.soft(centre(i % n, i / n))).count();
    let mut minds = Terrain::new(&nav, n);
    assert!(minds.stale(w.terrain()));
    minds.follow(w.terrain());
    let soft_before = soft_tiles(&minds);
    for _ in 0..RAIN_TICKS {
        w.tick(&[]);
    }
    assert!(w.terrain().soaked() > 0);
    assert!(minds.stale(w.terrain()));
    minds.follow(w.terrain());
    assert!(!minds.stale(w.terrain()));
    assert_eq!(
        soft_tiles(&minds),
        soft_before + w.terrain().soaked() as usize
    );
    // A battle line on the soaked bank has worse footing than it did dry.
    let (x, y) = w.terrain().soaked_tiles().next().unwrap();
    let line = Line {
        centre: centre(x as u32, y as u32),
        forward: Vec2::Y,
        width: 4.0,
        depth: 2.0,
    };
    let mut dry = Terrain::new(&nav, n);
    dry.follow(world(map.ground(), &nav, n, &spells).terrain());
    assert!(line.footing(&minds, 0.0) < line.footing(&dry, 0.0));
}

#[test]
fn the_minds_ground_matches_the_mud_tile_by_tile_as_it_soaks_and_dries() {
    let map = FieldMap {
        choice: GROWN,
        tiles: 192,
        seed: 1,
        ring: 0,
    }
    .make();
    let nav = map.sim_nav_costs();
    let spells = rain_then_clear();
    let n = map.tiles;
    let mut w = world(map.ground(), &nav, n, &spells);
    let mut minds = Terrain::new(&nav, n);
    let (mut most, mut looks, mut dried) = (0, 0, 0);
    for _ in 0..3 * RAIN_TICKS {
        w.tick(&[]);
        if !minds.stale(w.terrain()) {
            continue;
        }
        minds.follow(w.terrain());
        looks += 1;
        let soaked = w.terrain().soaked();
        dried += u32::from(soaked < most);
        most = most.max(soaked);
        // Every tile now and then, as a full read is slow.
        if looks % 16 == 0 || soaked == 0 {
            assert_same_soft_ground(&minds, &w);
        }
    }
    assert!(
        most > 0 && dried > 0,
        "it soaked ({most}) and dried ({dried})"
    );
}

/// Whether every tile is as soft to the minds as it is in `w`.
#[track_caller]
fn assert_same_soft_ground(minds: &Terrain, w: &World) {
    let n = minds.map_tiles();
    for (x, y) in (0..n * n).map(|i| (i % n, i / n)) {
        let at = centre(x, y);
        let truly = w.terrain().soft(gc_ai::perception::to_fx_vec(at));
        let tick = w.tick_count();
        assert_eq!(minds.soft(at), truly, "tile {x}, {y} at tick {tick}");
    }
}

#[test]
fn the_minds_ground_follows_the_rubble_of_buildings_as_it_falls_and_settles() {
    const TILES: u32 = 48;
    let cells = (TILES as i32 * CELLS_PER_TILE) as usize;
    let nav = vec![1; cells * cells];
    let mut w = world(Ground::FLAT, &nav, TILES, &[]);
    let hut = BuildingStats {
        role: Role::Housing,
        tier: 1,
        upgrades_from: None,
        cost_grub: 40,
        cost_marrow: 0,
        build_ticks: 100,
        hp: 100,
        armour: Armour::Fortified,
        width: 3,
        depth: 3,
        supply: 0,
        flags: 0,
        attack: None,
        field: 0,
        tunes: None,
        links: 0,
        twist: WallTwist::None,
        trap: Trap::None,
    };
    assert!(w.conquest(&ConquestSetup {
        buildings: &[hut],
        units: &[ConquestUnit::default(); DRILL_UNITS.len()],
        structures: 8,
        ..ConquestSetup::default()
    }));
    let order = |w: &mut World, player: PlayerId, command| {
        let stats = w.tick(&[PlayerCommand { player, command }]);
        assert_eq!(stats.commands_applied, 1, "{command:?} refused");
    };
    for tile in [(20, 20), (26, 20)] {
        let hut = Command::SpawnStructure {
            building: 0,
            tile,
            turn: 0,
        };
        order(&mut w, 1, hut);
    }
    let spears = Command::SpawnRegiment {
        unit: 0,
        position: FxVec2::from_ints(24, 32),
        facing: NORTH,
    };
    order(&mut w, 0, spears);
    let spears = w.regiments.iter().next().unwrap().handle;
    let mut minds = Terrain::new(&nav, TILES);
    minds.follow(w.terrain());
    // One hut falls, then the other, and the rubble of each settles in its
    // turn.
    let (mut fell, mut settled) = (0, 0);
    let mut lay = 0;
    while settled < 2 {
        assert!(w.tick_count() < 10 * 60 * TICKS_PER_SECOND, "none fell");
        let next = w.structures().unwrap().iter().next().map(|v| v.handle);
        match next.filter(|_| w.siege_target(spears).is_none()) {
            Some(structure) => order(
                &mut w,
                0,
                Command::AttackStructure {
                    regiment: spears,
                    structure,
                },
            ),
            None => {
                w.tick(&[]);
            }
        }
        if minds.stale(w.terrain()) {
            minds.follow(w.terrain());
            assert_same_soft_ground(&minds, &w);
            let lies = w.terrain().rubble().len();
            fell += u32::from(lies > lay);
            settled += u32::from(lies < lay);
            lay = lies;
        }
    }
    assert_eq!((fell, lay), (2, 0), "each fell and settled by itself");
}

fn centre(x: u32, y: u32) -> Vec2 {
    Vec2::new(x as f32 + 0.5, y as f32 + 0.5)
}
