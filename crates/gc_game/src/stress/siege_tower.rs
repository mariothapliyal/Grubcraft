//! A siege tower over a wall (docs/48, "The siege kit"): an Ember tower
//! (Seiro) is pushed 40 tiles across flat ground to a Stone Wall. The
//! defenders' foot man its walkway, and a Watchtower behind the wall
//! shoots at the tower on the way in. The tower docks at the wall, and
//! then two attacker foot regiments are sent up it onto the walkway,
//! through the defenders holding it.

use gc_fixed::FxVec2;
use gc_sim::scenario::NORTH;
use gc_sim::siege::{HoldingKind, HoldingSetup, LineSetup, SiegeSetup, WorkSetup};
use gc_sim::structures::StructureHandle;
use gc_sim::{Command, PlayerCommand, PlayerId, TICKS_PER_SECOND, World};

use super::arena::{Arena, Real, SOUTH, centre, hp, order, soldiers, spawn, until_ticks};
use super::{Report, Scenario, seconds};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "siege-tower",
    about: "a siege tower pushed 40 tiles under a watchtower's fire docks at a manned stone wall; two foot regiments go over it",
    budget_ms: 8_000,
    run,
};

const TILES: u32 = 96;
const SECOND: u32 = TICKS_PER_SECOND;
const ATTACKER: PlayerId = 0;
const DEFENDER: PlayerId = 1;
/// The wall: a row of Stone Wall across the whole map.
const WALL_Y: i32 = 60;
/// The tower is pushed up the column at this x.
const TOWER_X: i32 = 40;
/// The tower starts 40 tiles south of the wall (north in map terms: at a
/// smaller y than the wall).
const PUSH_Y: i32 = WALL_Y - 40;
/// A Watchtower of the defenders' behind the wall, two tiles square.
const WATCHTOWER: (i32, i32) = (38, WALL_Y + 3);
/// The defenders' foot start just behind the wall, and man the walkway.
const MANNING_Y: i32 = WALL_Y + 4;
/// The two attackers' foot start this far short of the wall.
const FOOT_Y: i32 = WALL_Y - 14;
const FOOT_X: [i32; 2] = [TOWER_X - 4, TOWER_X + 4];
const MAN_LIMIT_SECS: u32 = 60;
const DOCK_LIMIT_SECS: u32 = 120;
const CLIMB_LIMIT_SECS: u32 = 60;
/// How long the fight on the walkway is watched.
const FIGHT_SECS: u32 = 20;

fn run(real: &Real, report: &mut Report) {
    let arena = Arena::new(TILES);
    let mut world = arena.world(real, 9, 5_000);
    let stone = real.building("Stone Wall");
    let watchtower = real.building("Watchtower");
    let laid = world.siege(&SiegeSetup {
        attackers: 1 << ATTACKER,
        clock_ticks: 0,
        attacker_percent: 130,
        holdings: &[HoldingSetup {
            at: FxVec2::from_ints(88, 88),
            act: 3,
            last: true,
            adds_time: false,
            holder: Some(DEFENDER),
            kind: HoldingKind::Ground,
        }],
        works: &[WorkSetup {
            building: watchtower,
            tile: (WATCHTOWER.0 as i16, WATCHTOWER.1 as i16),
            turn: 0,
            owner: DEFENDER,
            hp_percent: 100,
        }],
        lines: &[LineSetup {
            building: stone,
            from: (0, WALL_Y as i16),
            to: ((TILES - 1) as i16, WALL_Y as i16),
            owner: DEFENDER,
            hp_percent: 100,
        }],
        beacons: &[],
        relief: &[],
        ways: &[],
        dams: &[],
        ramps: &[],
        hosts: &[],
    });
    report.check("the Siege is laid with its wall and watchtower", laid);
    let wall =
        structure_at(&world, (TOWER_X, WALL_Y)).expect("the wall stands at the tower's column");

    // The defenders' foot man the walkway at the tower's column.
    let [yari, _, _] = real.ember_line();
    let manners = spawn(
        &mut world,
        DEFENDER,
        &[(yari, centre(TOWER_X, MANNING_Y))],
        NORTH,
    )[0];
    let manning = world.tick(&[order(
        DEFENDER,
        Command::ManWall {
            regiment: manners,
            structure: wall,
        },
    )]);
    report.check(
        "the defenders order their foot onto the walkway",
        manning.commands_applied == 1,
    );
    let up = until_ticks(&mut world, MAN_LIMIT_SECS, |w| w.on_wall(manners));
    report.check("the defenders' foot man the walkway", up.is_some());

    // The siege tower is pushed up from 40 tiles off.
    let tower_unit = real.unit("Seiro");
    let tower = spawn(
        &mut world,
        ATTACKER,
        &[(tower_unit, centre(TOWER_X, PUSH_Y))],
        SOUTH,
    )[0];
    let whole = hp(&world, tower).max(1);
    let pushed = report.tick(
        &mut world,
        &[order(
            ATTACKER,
            Command::Climb {
                regiment: tower,
                structure: wall,
            },
        )],
    );
    report.check(
        "the tower is pushed to the wall",
        pushed.commands_applied == 1,
    );

    let mut docked = None;
    for t in 1..=DOCK_LIMIT_SECS * SECOND {
        report.tick(&mut world, &[]);
        if world.dock_of(tower).is_some_and(|(_, d)| d) {
            docked = Some(t);
            break;
        }
    }
    let at_dock = hp(&world, tower) * 100 / whole;
    let dock_tile = world.dock_of(tower).map(|(tile, _)| tile);
    report.metric("seconds to dock", seconds(docked));
    report.metric("tower hit points left when docked", format!("{at_dock}%"));
    report.check(
        "the tower docks at the wall",
        docked.is_some() && dock_tile == Some(wall),
    );
    report.check(
        "it keeps over half its hit points when docked",
        docked.is_some() && at_dock > 50,
    );

    // Two foot regiments go up over the docked tower.
    let foot = spawn(
        &mut world,
        ATTACKER,
        &FOOT_X.map(|x| (yari, centre(x, FOOT_Y))),
        SOUTH,
    );
    let climbs: Vec<PlayerCommand> = foot
        .iter()
        .map(|&f| {
            order(
                ATTACKER,
                Command::Climb {
                    regiment: f,
                    structure: wall,
                },
            )
        })
        .collect();
    let sent = report.tick(&mut world, &climbs);
    report.check(
        "both foot regiments are sent up the tower",
        sent.commands_applied == 2,
    );
    let mut on_wall = None;
    for t in 1..=CLIMB_LIMIT_SECS * SECOND {
        report.tick(&mut world, &[]);
        if foot.iter().filter(|&&f| world.on_wall(f)).count() >= 2 {
            on_wall = Some(t);
            break;
        }
    }
    report.metric(
        "seconds until 2 regiments are on the wall",
        seconds(on_wall),
    );
    report.check("2 regiments get onto the walkway", on_wall.is_some());
    // Up there they fight the walkway's holders.
    let holders = soldiers(&world, &[manners]);
    for _ in 0..FIGHT_SECS * SECOND {
        report.tick(&mut world, &[]);
    }
    let left = soldiers(&world, &[manners]);
    report.metric(
        format!("defenders on the walkway, then {FIGHT_SECS} s later"),
        format!("{holders} / {left}"),
    );
    report.metric(
        "attackers' soldiers after the fight",
        soldiers(&world, &foot),
    );
    report.check(
        "the attackers over the tower fight the walkway's holders",
        left < holders,
    );
}

/// The structure on tile `at`, if one stands there.
fn structure_at(world: &World, at: (i32, i32)) -> Option<StructureHandle> {
    world
        .structures()
        .and_then(|s| s.iter().find(|v| v.tile == at).map(|v| v.handle))
}
