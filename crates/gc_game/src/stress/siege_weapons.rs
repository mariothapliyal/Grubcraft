//! Siege weapons and the works that stop them, for every faction (docs/26,
//! docs/48): each faction's ram and wall-breaker open a stone wall held by
//! archers and towers, and its siege tower docks at it; none dies to a few
//! hits; a tower answers the archers who shoot at it; and riders who run
//! onto stakes go on their way after.

use gc_fixed::FxVec2;
use gc_sim::scenario::NORTH;
use gc_sim::siege::{HoldingKind, HoldingSetup, LineSetup, SiegeSetup};
use gc_sim::structures::StructureHandle;
use gc_sim::{Command, RegimentHandle, TICKS_PER_SECOND, World};

use super::arena::{Arena, Real, SOUTH, centre, hp, move_to, order, put_up, soldiers, spawn};
use super::{Report, Scenario, seconds};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "siege-weapons",
    about: "every faction's ram, siege tower and wall-breaker at a held stone wall, and under attack; archers at towers; riders at stakes",
    budget_ms: 20_000,
    run,
};

const TILES: u32 = 96;
const SECOND: u32 = TICKS_PER_SECOND;
const WALL_Y: i32 = 60;
/// Each faction's ram, siege tower and wall-breaker.
const KITS: [[&str; 3]; 4] = [
    ["Battering Ram", "Seiro", "Ishibiya"],
    ["Coffin Ram", "Bone Belfry", "Corpse Flinger"],
    ["Resonance Spike", "Phase Arch", "Shatter Harp"],
    ["Butting Grub", "Climbing Hulk", "Spitting Gorge"],
];
/// The columns the ram, the siege tower and the wall-breaker go for.
const COLUMNS: [i32; 3] = [48, 40, 56];
/// How long an assault is watched.
const ASSAULT_SECS: u32 = 120;
/// How long a regiment of swordsmen or three of archers has at an engine.
const HACK_SECS: u32 = 25;

fn run(real: &Real, report: &mut Report) {
    for kit in KITS {
        assault(real, report, kit);
    }
    for engine in
        KITS.concat()
            .iter()
            .chain(&["Ember Rocket Cart", "Mausoleum Engine", "Broodmother Bulk"])
    {
        stands(real, report, engine);
    }
    for tower in ["Watchtower", "Tollgate", "Spine Mound"] {
        answers(real, report, tower);
    }
    stakes(real, report);
}

/// A Siege with player 1's stone wall right across the map.
fn siege(real: &Real) -> World {
    let mut world = Arena::new(TILES).world(real, 9, 5_000);
    let laid = world.siege(&SiegeSetup {
        attackers: 1,
        clock_ticks: 0,
        attacker_percent: 130,
        holdings: &[HoldingSetup {
            at: FxVec2::from_ints(88, 88),
            act: 3,
            last: true,
            adds_time: false,
            holder: Some(1),
            kind: HoldingKind::Ground,
        }],
        works: &[],
        lines: &[LineSetup {
            building: real.building("Stone Wall"),
            from: (0, WALL_Y as i16),
            to: ((TILES - 1) as i16, WALL_Y as i16),
            owner: 1,
            hp_percent: 100,
        }],
        beacons: &[],
        relief: &[],
        ways: &[],
        dams: &[],
        ramps: &[],
        hosts: &[],
    });
    assert!(laid, "the Siege is laid");
    world.tick(&[]);
    world
}

fn wall_at(world: &World, x: i32) -> Option<StructureHandle> {
    (world.structures()?.iter())
        .find(|s| s.tile == (x, WALL_Y))
        .map(|s| s.handle)
}

/// `kit` comes 45 tiles at a wall two archer regiments and two towers hold.
fn assault(real: &Real, report: &mut Report, kit: [&str; 3]) {
    let mut world = siege(real);
    let [_, _, yumi] = real.ember_line();
    let walls = COLUMNS.map(|x| wall_at(&world, x).expect("the wall stands"));
    let men = spawn(
        &mut world,
        1,
        &[(yumi, centre(38, 66)), (yumi, centre(47, 66))],
        NORTH,
    );
    let up: Vec<_> = (men.iter().zip(walls))
        .map(|(&regiment, structure)| {
            order(
                1,
                Command::ManWall {
                    regiment,
                    structure,
                },
            )
        })
        .collect();
    world.tick(&up);
    let towers = ["Watchtower", "Ballista Yagura"].map(|t| real.building(t));
    put_up(
        &mut world,
        1,
        &[(towers[0], (40, 63), 0), (towers[1], (48, 63), 0)],
    );
    for _ in 0..30 * SECOND {
        world.tick(&[]);
    }
    let engines = spawn(
        &mut world,
        0,
        &[0, 1, 2].map(|k| (real.unit(kit[k]), centre(COLUMNS[k], 15))),
        SOUTH,
    );
    let strike = |k: usize| {
        order(
            0,
            Command::AttackStructure {
                regiment: engines[k],
                structure: walls[k],
            },
        )
    };
    let climb = order(
        0,
        Command::Climb {
            regiment: engines[1],
            structure: walls[1],
        },
    );
    report.tick(&mut world, &[strike(0), climb, strike(2)]);
    let mut done = [None; 3];
    for t in 0..ASSAULT_SECS * SECOND {
        report.tick(&mut world, &[]);
        let there = [
            wall_at(&world, COLUMNS[0]).is_none(),
            world.dock_of(engines[1]).is_some_and(|(_, docked)| docked),
            wall_at(&world, COLUMNS[2]).is_none(),
        ];
        for (d, there) in done.iter_mut().zip(there) {
            *d = d.or(there.then_some(t));
        }
        if done.iter().all(Option::is_some) {
            break;
        }
    }
    let what = ["opens the wall", "docks at it", "opens the wall"];
    for k in 0..3 {
        report.metric(format!("{} {}", kit[k], what[k]), seconds(done[k]));
        report.check(
            format!("the {} {} under fire", kit[k], what[k]),
            done[k].is_some(),
        );
    }
}

/// `engine` alone in the open: one regiment of swordsmen at it, then three
/// of archers. Its crew stays, and it lasts.
fn stands(real: &Real, report: &mut Report, engine: &str) {
    let [_, katana, yumi] = real.ember_line();
    let left = |foes: &[(u16, FxVec2)], report: &mut Report| {
        let mut world = siege(real);
        let it = spawn(&mut world, 0, &[(real.unit(engine), centre(48, 30))], SOUTH)[0];
        let whole = hp(&world, it).max(1);
        let foes = spawn(&mut world, 1, foes, NORTH);
        report.tick(&mut world, &attack(1, &foes, it));
        for _ in 0..HACK_SECS * SECOND {
            report.tick(&mut world, &[]);
        }
        let ran = (world.regiments.get(it)).is_some_and(|v| v.morale.broken());
        (hp(&world, it) * 100 / whole, ran)
    };
    let (cut, ran) = left(&[(katana, centre(48, 45))], report);
    let archers = [37, 48, 59].map(|x| (yumi, centre(x, 45)));
    let (shot, fled) = left(&archers, report);
    report.metric(
        format!("{engine} left after {HACK_SECS} s of swords, of arrows"),
        format!("{cut}%, {shot}%"),
    );
    report.check(
        format!("the {engine} outlasts them, its crew by it"),
        cut > 0 && shot >= 80 && !ran && !fled,
    );
}

fn attack(
    player: u8,
    foes: &[RegimentHandle],
    target: RegimentHandle,
) -> Vec<gc_sim::PlayerCommand> {
    (foes.iter())
        .map(|&regiment| order(player, Command::Attack { regiment, target }))
        .collect()
}

/// Two archer regiments shoot down an arrow tower, and pay for it.
fn answers(real: &Real, report: &mut Report, tower: &str) {
    let mut world = Arena::new(TILES).world(real, 6, 5_000);
    let structure = put_up(&mut world, 0, &[(real.building(tower), (48, 50), 0)])[0];
    let [_, _, yumi] = real.ember_line();
    let archers = spawn(
        &mut world,
        1,
        &[(yumi, centre(43, 12)), (yumi, centre(53, 12))],
        SOUTH,
    );
    let whole = soldiers(&world, &archers);
    let shoot: Vec<_> = (archers.iter())
        .map(|&regiment| {
            order(
                1,
                Command::AttackStructure {
                    regiment,
                    structure,
                },
            )
        })
        .collect();
    report.tick(&mut world, &shoot);
    for _ in 0..90 * SECOND {
        report.tick(&mut world, &[]);
    }
    let lost = whole - soldiers(&world, &archers);
    report.metric(format!("archers lost to a {tower}"), lost);
    report.check(
        format!("a {tower} answers archers at full range"),
        lost >= 3,
    );
}

/// Riders sent across a row of stakes are held on it, then go on.
fn stakes(real: &Real, report: &mut Report) {
    let mut world = Arena::new(TILES).world(real, 6, 5_000);
    let row: Vec<_> = (30..=66)
        .map(|x| (real.building("Stake Line"), (x, 50), 0))
        .collect();
    put_up(&mut world, 0, &row);
    let riders = spawn(
        &mut world,
        1,
        &[(real.unit("Mounted Samurai"), centre(48, 25))],
        SOUTH,
    )[0];
    let whole = hp(&world, riders);
    let goal = centre(48, 80);
    report.tick(&mut world, &[move_to(1, riders, goal)]);
    let mut there = None;
    for t in 0..60 * SECOND {
        report.tick(&mut world, &[]);
        let at = world.regiments.get(riders).map(|v| v.position);
        if at.is_some_and(|p| (p - goal).length() < gc_fixed::Fx::from_int(3)) {
            there = Some(t);
            break;
        }
    }
    report.metric("riders across the stakes", seconds(there));
    report.check("the stakes hurt the riders", hp(&world, riders) < whole);
    report.check("the riders go on to where they were sent", there.is_some());
}
