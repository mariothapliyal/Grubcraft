//! Regiments that every way was shut to wait near the bank and carry on
//! once the water lets them over (docs/42-armies-that-march.md, "When
//! every way is shut").

use alloc::vec::Vec;

use gc_fixed::{Angle, Fx, FxVec2};

use crate::events::Event;
use crate::nav::{BLOCKED, CELLS_PER_TILE};
use crate::scenario::DRILL_UNITS;
use crate::sky::{Spell, Weather, WeatherKind};
use crate::{
    Capacities, Command, Ground, MatchSetup, PlayerCommand, RegimentHandle, Sky, TICKS_PER_SECOND,
    World,
};

const MAP: i32 = 64;
const RIVER: core::ops::Range<i32> = 30..34;
const FORD: core::ops::Range<i32> = 24..40;
const SECOND: u32 = TICKS_PER_SECOND;
const SOUTH: Angle = Angle(0x4000);
/// Rain for six minutes, then fair: the ford floods, and opens again.
const SHOWER: &[Spell] = &[
    Spell {
        at: 0,
        weather: Weather {
            kind: WeatherKind::Rain,
            strength: 255,
            cloud: 255,
            wind: (0, 0),
        },
    },
    Spell {
        at: 360 * SECOND,
        weather: Weather::FAIR,
    },
];

/// Two banks and a deep river between them, with one wide ford.
fn world() -> World {
    let heights: Vec<u16> = (0..MAP * MAP)
        .map(|i| match i / MAP {
            y if RIVER.contains(&y) => 100,
            y if y == RIVER.start - 1 || y == RIVER.end => 300,
            _ => 600,
        })
        .collect();
    let side = MAP * CELLS_PER_TILE;
    let nav: Vec<u8> = (0..side * side)
        .map(|c| (c % side / CELLS_PER_TILE, c / side / CELLS_PER_TILE))
        .map(|(x, y)| match (RIVER.contains(&y), FORD.contains(&x)) {
            (true, false) => BLOCKED,
            (true, true) => 3,
            _ => 1,
        })
        .collect();
    World::new(&MatchSetup {
        seed: 9,
        capacities: Capacities::default(),
        units: &DRILL_UNITS,
        map_tiles: MAP as u32,
        nav: &nav,
        teams: &[],
        ground: Ground {
            heights: &heights,
            water_level: 256,
            ..Ground::FLAT
        },
        champions: false,
        sky: Sky {
            spells: SHOWER,
            ..Sky::STILL
        },
        generals: false,
    })
}

fn mid(x: i32, y: i32) -> FxVec2 {
    FxVec2::new(Fx::from_int(x) + Fx::HALF, Fx::from_int(y) + Fx::HALF)
}

fn give(w: &mut World, player: u8, command: Command) {
    let done = w.tick(&[PlayerCommand { player, command }]);
    assert_eq!(done.commands_applied, 1);
}

fn spawn(w: &mut World, player: u8, x: i32, y: i32) -> RegimentHandle {
    let before: Vec<_> = w.regiments.iter().map(|r| r.handle).collect();
    let command = Command::SpawnRegiment {
        unit: 0,
        position: mid(x, y),
        facing: SOUTH,
    };
    give(w, player, command);
    (w.regiments.iter().map(|r| r.handle))
        .find(|h| !before.contains(h))
        .unwrap()
}

fn march(w: &mut World, regiment: RegimentHandle, x: i32, y: i32, hunt: bool) {
    let (target, facing, files, pace, brigade) = (mid(x, y), None, 0, Fx::ZERO, 0);
    let command = if hunt {
        Command::AttackMove {
            regiment,
            target,
            facing,
            files,
            pace,
            brigade,
        }
    } else {
        Command::MoveTo {
            regiment,
            target,
            facing,
            files,
            pace,
            brigade,
        }
    };
    give(w, 0, command);
}

fn run(w: &mut World, seconds: u32) {
    for _ in 0..seconds * SECOND {
        w.tick(&[]);
    }
}

fn until_flooded(w: &mut World, closed: bool) {
    for _ in 0..600 * SECOND {
        w.tick(&[]);
        if w.events().contains(&Event::Flooded { closed }) {
            return;
        }
    }
    panic!("no flood");
}

fn row(w: &World, h: RegimentHandle) -> i32 {
    w.regiments.get(h).unwrap().position.y.floor_int()
}

fn waits(w: &World, h: RegimentHandle) -> bool {
    let i = w.regiments.resolve(h).unwrap();
    w.regiments.plan(i).waits.is_some()
}

#[test]
fn a_march_a_flood_shuts_off_goes_on_when_the_ford_opens() {
    let mut w = world();
    let sent_before = spawn(&mut w, 0, 26, 6);
    let sent_after = spawn(&mut w, 0, 32, 22);
    let hunting = spawn(&mut w, 0, 38, 22);
    let mut before = w.clone();
    until_flooded(&mut before, true);
    let shuts = before.tick_count();
    // One is on its way when the river comes up.
    while w.tick_count() + 5 * SECOND < shuts {
        w.tick(&[]);
    }
    march(&mut w, sent_before, 26, 42, false);
    until_flooded(&mut w, true);
    assert!(row(&w, sent_before) < RIVER.start);
    march(&mut w, sent_after, 32, 42, false);
    march(&mut w, hunting, 38, 42, true);
    run(&mut w, 30);
    // They stand by the bank, and look for no way meanwhile.
    for _ in 0..5 * SECOND {
        w.tick(&[]);
        assert_eq!(w.nav.worked(), 0);
    }
    for h in [sent_before, sent_after, hunting] {
        assert!(waits(&w, h));
        assert!(!w.regiments.get(h).unwrap().moving);
        assert!((20..RIVER.start).contains(&row(&w, h)), "at {}", row(&w, h));
    }
    until_flooded(&mut w, false);
    run(&mut w, 2);
    let i = w.regiments.resolve(hunting).unwrap();
    assert!(w.regiments.plan(i).hunt.is_some(), "still an attack-move");
    run(&mut w, 60);
    for h in [sent_before, sent_after, hunting] {
        assert!(row(&w, h) >= 40, "at {}", row(&w, h));
        assert!(!waits(&w, h));
    }
}

#[test]
fn another_order_ends_the_wait() {
    let mut w = world();
    let held = spawn(&mut w, 0, 28, 22);
    let sent = spawn(&mut w, 0, 36, 22);
    until_flooded(&mut w, true);
    for h in [held, sent] {
        march(&mut w, h, 32, 42, false);
    }
    run(&mut w, 20);
    assert!(waits(&w, held) && waits(&w, sent));
    let hold = Command::Hold {
        regiment: held,
        on: true,
    };
    give(&mut w, 0, hold);
    march(&mut w, sent, 36, 10, false);
    assert!(!waits(&w, held) && !waits(&w, sent));
    until_flooded(&mut w, false);
    run(&mut w, 60);
    assert!(row(&w, held) < RIVER.start);
    assert_eq!(row(&w, sent), 10);
}

#[test]
fn one_caught_in_the_ford_goes_on_from_the_bank() {
    let mut w = world();
    let h = spawn(&mut w, 0, 32, 22);
    let mut before = w.clone();
    until_flooded(&mut before, true);
    let shuts = before.tick_count();
    while w.tick_count() + 5 * SECOND < shuts {
        w.tick(&[]);
    }
    march(&mut w, h, 32, 42, false);
    until_flooded(&mut w, true);
    assert!(RIVER.contains(&row(&w, h)), "at {}", row(&w, h));
    run(&mut w, 60);
    assert!(!RIVER.contains(&row(&w, h)));
    until_flooded(&mut w, false);
    run(&mut w, 60);
    assert!(row(&w, h) >= 40, "at {}", row(&w, h));
}

#[test]
fn one_sent_at_an_enemy_over_the_river_goes_on_too() {
    let mut w = world();
    let h = spawn(&mut w, 0, 32, 22);
    let foe = spawn(&mut w, 1, 32, 44);
    until_flooded(&mut w, true);
    let attack = Command::Attack {
        regiment: h,
        target: foe,
    };
    give(&mut w, 0, attack);
    run(&mut w, 30);
    let mut worked = 0;
    for _ in 0..5 * SECOND {
        w.tick(&[]);
        worked += u32::from(w.nav.worked() > 0);
    }
    assert!(worked <= 1, "looked for a way in {worked} of 100 ticks");
    assert!(row(&w, h) < RIVER.start);
    until_flooded(&mut w, false);
    run(&mut w, 30);
    assert!(row(&w, h) >= 38, "at {}", row(&w, h));
}

#[test]
fn a_brigade_the_water_takes_goes_on_from_the_bank() {
    let mut w = world();
    let army: Vec<_> = (0..4).map(|k| spawn(&mut w, 0, 26 + 4 * k, 20)).collect();
    let orders: Vec<_> = (army.iter().zip(0..))
        .map(|(&regiment, k)| PlayerCommand {
            player: 0,
            command: Command::MoveTo {
                regiment,
                target: mid(20 + 8 * k, 44),
                facing: None,
                files: 0,
                pace: Fx::ZERO,
                brigade: 7,
            },
        })
        .collect();
    w.tick(&orders);
    let steered = |w: &World, h| {
        let i = w.regiments.resolve(h).unwrap();
        w.brigades.steers(&w.regiments, i)
    };
    let caught = |w: &World, h| RIVER.contains(&row(w, h)) && steered(w, h);
    for _ in 0..30 * SECOND {
        if !army.iter().any(|&h| caught(&w, h)) {
            w.tick(&[]);
        }
    }
    assert!(
        army.iter().any(|&h| caught(&w, h)),
        "one steered in the ford"
    );
    // The water takes those in it as a flash flood does.
    for &h in &army {
        let i = w.regiments.resolve(h).unwrap();
        if RIVER.contains(&row(&w, h)) {
            let p = w.regiments.position[i];
            let World {
                nav,
                brigades,
                regiments,
                units,
                ..
            } = &mut w;
            crate::bridges::wash_up(nav, brigades, regiments, units, i, p);
            assert!(waits(&w, h));
        }
    }
    run(&mut w, 60);
    for &h in &army {
        assert!(row(&w, h) >= 40, "at {}", row(&w, h));
    }
}

#[test]
fn queued_orders_wait_behind_the_crossing() {
    let mut w = world();
    let h = spawn(&mut w, 0, 32, 22);
    until_flooded(&mut w, true);
    let then = |x, y| Command::Then {
        regiment: h,
        step: crate::orders::Step::Move {
            target: mid(x, y),
            facing: None,
            files: 0,
            pace: Fx::ZERO,
            hunt: false,
            brigade: 0,
        },
    };
    march(&mut w, h, 32, 42, false);
    give(&mut w, 0, then(32, 50));
    run(&mut w, 20);
    // And one given while it waits.
    give(&mut w, 0, then(40, 50));
    run(&mut w, 20);
    assert!(waits(&w, h) && row(&w, h) < RIVER.start);
    until_flooded(&mut w, false);
    run(&mut w, 60);
    let at = w.regiments.get(h).unwrap().position;
    assert_eq!((at.x.floor_int(), at.y.floor_int()), (40, 50));
}

#[test]
fn one_that_braces_drops_what_was_queued_behind_the_crossing() {
    let mut w = world();
    let h = spawn(&mut w, 0, 32, 22);
    until_flooded(&mut w, true);
    march(&mut w, h, 32, 42, false);
    run(&mut w, 20);
    let i = w.regiments.resolve(h).unwrap();
    let mut plan = w.regiments.plan(i);
    let step = plan.waits.unwrap().march;
    assert!(plan.queue.push(step) && w.regiments.set_plan(i, plan));
    w.regiments.give_up_wait(i);
    let at = row(&w, h);
    until_flooded(&mut w, false);
    run(&mut w, 30);
    assert_eq!(row(&w, h), at);
}
