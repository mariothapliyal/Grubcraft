//! Loads the ground won't always bear (docs/39-water-engine.md, sections
//! 14 and 15): in a hard winter the deep rivers freeze over and foot
//! crosses anywhere, but heavy cavalry and monsters go round by the fords
//! and break the ice if they end up on it; the thaw drops whoever is on it
//! in the water. And siege engines won't go into a ford running high.

use gc_fixed::{Angle, Fx, FxVec2};
use gc_sim::events::Event;
use gc_sim::nav::{BLOCKED, CELLS_PER_TILE};
use gc_sim::scenario::DRILL_UNITS;
use gc_sim::sky::{Spell, Weather, WeatherKind};
use gc_sim::{
    Capacities, Command, Flow, Ground, Mass, MatchSetup, PlayerCommand, RegimentHandle, Sky,
    UnitStats, World,
};

const MAP: i32 = 64;
const SECOND: u32 = gc_sim::TICKS_PER_SECOND;
const MINUTE: u32 = 60 * SECOND;
/// Four-minute seasons: winter from 12 minutes to 16.
const YEAR: u32 = 16 * MINUTE;
const WATER: u16 = 256;
const RIVER: core::ops::Range<i32> = 30..34;
/// The only ford, far from where the troops cross.
const FORD: core::ops::Range<i32> = 52..56;
const FOOT: u16 = 0;
const HEAVY: u16 = 1;

const SNOW: Weather = Weather {
    kind: WeatherKind::Snow,
    strength: 255,
    cloud: 255,
    wind: (0, 0),
};

const HARD: &[Spell] = &[
    Spell {
        at: 0,
        weather: Weather::FAIR,
    },
    Spell {
        at: 12 * MINUTE,
        weather: SNOW,
    },
    Spell {
        at: 16 * MINUTE,
        weather: Weather::FAIR,
    },
];

fn world() -> World {
    world_with(true)
}

/// With the ford, or deep from end to end.
fn world_with(forded: bool) -> World {
    let river = |i: i32| RIVER.contains(&(i / MAP));
    let ford = |i: i32| forded && river(i) && FORD.contains(&(i % MAP));
    let heights: Vec<u16> = (0..MAP * MAP)
        .map(|i| match () {
            _ if ford(i) => WATER - 40,
            _ if river(i) => 20,
            _ => WATER + 40,
        })
        .collect();
    let side = MAP * CELLS_PER_TILE;
    let nav: Vec<u8> = (0..side * side)
        .map(|c| c / side / CELLS_PER_TILE * MAP + c % side / CELLS_PER_TILE)
        .map(|i| match () {
            _ if ford(i) => 3,
            _ if river(i) => BLOCKED,
            _ => 1,
        })
        .collect();
    let flow: Vec<u8> = (0..MAP * MAP)
        .map(|i| if river(i) { Flow::byte(Angle(0), 2) } else { 0 })
        .collect();
    let heavy = UnitStats {
        models: 12,
        files: 4,
        mass: Mass::Heavy,
        ..DRILL_UNITS[0]
    };
    World::new(&MatchSetup {
        seed: 3,
        capacities: Capacities { regiments: 8 },
        units: &[DRILL_UNITS[0], heavy],
        map_tiles: MAP as u32,
        nav: &nav,
        teams: &[],
        ground: Ground {
            heights: &heights,
            water_level: WATER,
            flow: &flow,
            ..Ground::FLAT
        },
        champions: false,
        sky: Sky {
            spells: HARD,
            year_ticks: YEAR,
            ..Sky::STILL
        },
        generals: false,
    })
}

fn mid(x: i32, y: i32) -> FxVec2 {
    FxVec2::new(Fx::from_int(x) + Fx::HALF, Fx::from_int(y) + Fx::HALF)
}

fn order(w: &mut World, command: Command) {
    let r = w.tick(&[PlayerCommand { player: 0, command }]);
    assert_eq!(r.commands_applied, 1);
}

fn spawn(w: &mut World, unit: u16, x: i32, y: i32) -> RegimentHandle {
    let before: Vec<_> = w.regiments.iter().map(|r| r.handle).collect();
    order(
        w,
        Command::SpawnRegiment {
            unit,
            position: mid(x, y),
            facing: Angle(0x4000),
        },
    );
    (w.regiments.iter().map(|r| r.handle))
        .find(|h| !before.contains(h))
        .unwrap()
}

fn march(w: &mut World, h: RegimentHandle, x: i32, y: i32) {
    order(
        w,
        Command::MoveTo {
            regiment: h,
            target: mid(x, y),
            facing: None,
            files: 0,
            pace: Fx::ZERO,
            brigade: 0,
        },
    );
}

/// Run till tick `to`, counting the events `pick` picks.
fn until(w: &mut World, to: u32, pick: impl Fn(&Event) -> bool) -> usize {
    let mut n = 0;
    while w.tick_count() < to {
        w.tick(&[]);
        n += w.events().iter().filter(|e| pick(e)).count();
    }
    n
}

fn row(w: &World, h: RegimentHandle) -> i32 {
    w.regiments.get(h).unwrap().position.y.floor_int()
}

/// Run half way through the hard winter, the deep river frozen.
fn frozen() -> World {
    let mut w = world();
    let told = until(&mut w, 14 * MINUTE + 30 * SECOND, |e| {
        matches!(e, Event::Ice { thick: true })
    });
    assert_eq!(told, 1, "told once");
    assert!(w.flood().ice().thick());
    w
}

#[test]
fn foot_crosses_the_deep_ice_and_heavies_go_round() {
    let mut w = frozen();
    let foot = spawn(&mut w, FOOT, 10, 26);
    let heavy = spawn(&mut w, HEAVY, 16, 26);
    march(&mut w, foot, 10, 40);
    march(&mut w, heavy, 16, 40);
    let mut east = 0;
    for _ in 0..50 {
        let to = w.tick_count() + SECOND;
        until(&mut w, to, |_| false);
        assert!(w.flood().ice().holes().next().is_none(), "nothing broke it");
        east = east.max(w.regiments.get(heavy).unwrap().position.x.floor_int());
        if RIVER.contains(&row(&w, heavy)) {
            assert!(east >= FORD.start - 1, "only by the ford");
        }
    }
    assert!(row(&w, foot) >= RIVER.end, "straight over the ice");
    assert!(east > 30, "off to the ford");
}

#[test]
fn a_heavy_regiment_put_down_on_the_ice_goes_through_it() {
    let mut w = frozen();
    // Heavies may not be put there; foot may, near where it breaks.
    let foot = spawn(&mut w, FOOT, 20, 31);
    let before = w.regiments.get(foot).unwrap().models;
    assert!(w.flood().passable_deep(20, 31));
    let r = w.tick(&[PlayerCommand {
        player: 0,
        command: Command::SpawnRegiment {
            unit: HEAVY,
            position: mid(21, 32),
            facing: Angle(0),
        },
    }]);
    assert_eq!(r.commands_applied, 1);
    let to = w.tick_count() + 2 * SECOND;
    let broke = until(&mut w, to, |e| matches!(e, Event::IceBroke { .. }));
    assert_eq!(broke, 1);
    assert!(!w.flood().passable_deep(20, 31), "a hole");
    let r = w.regiments.get(foot).unwrap();
    assert!(!RIVER.contains(&r.position.y.floor_int()), "out on a bank");
    assert!(r.models <= before);
    // It freezes over again.
    let to = w.tick_count() + 60 * SECOND;
    until(&mut w, to, |_| false);
    assert!(w.flood().passable_deep(20, 31));
}

#[test]
fn the_thaw_drops_those_on_the_ice_in_the_river() {
    let mut w = frozen();
    let foot = spawn(&mut w, FOOT, 10, 31);
    let told = until(&mut w, 16 * MINUTE + 2 * SECOND, |e| {
        matches!(e, Event::Ice { thick: false })
    });
    assert_eq!(told, 1);
    assert!(!w.nav().walkable(0, mid(10, 31)), "deep again");
    assert!(!RIVER.contains(&row(&w, foot)), "out on a bank");
}

#[test]
fn a_march_with_no_way_over_goes_on_when_the_river_freezes() {
    let mut w = world_with(false);
    let foot = spawn(&mut w, FOOT, 10, 26);
    march(&mut w, foot, 10, 40);
    until(&mut w, 60 * SECOND, |_| false);
    assert!(row(&w, foot) < RIVER.start, "no way over");
    until(&mut w, 14 * MINUTE + 30 * SECOND, |_| false);
    assert!(w.flood().ice().thick());
    assert!(row(&w, foot) >= RIVER.end, "over the ice");
}
