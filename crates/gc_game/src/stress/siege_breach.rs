//! A breach made and used (docs/48, "The siege kit"): a Siege's wall of
//! Stone Wall runs the whole width of the map. An Ember wall-breaker
//! (Ishibiya) shoots at it from its reach until two of its tiles are
//! down; then eight foot regiments march through the breach in column,
//! and last a Broodmother Bulk, the widest unit, goes through after them.
//! The breaker's blows spread a third to the tiles beside the one hit, so
//! a breach should come out two to four tiles wide.

use gc_fixed::{Fx, FxVec2};
use gc_sim::siege::{HoldingKind, HoldingSetup, LineSetup, SiegeSetup};
use gc_sim::structures::StructureHandle;
use gc_sim::{Command, PlayerCommand, PlayerId, RegimentHandle, TICKS_PER_SECOND, World};

use super::arena::{Arena, Real, SOUTH, centre, move_to, of, order, soldiers, spawn};
use super::{Report, Scenario, seconds};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "siege-breach",
    about: "a wall-breaker opens a stone wall, eight foot regiments in column go through the breach, then a Broodmother Bulk",
    budget_ms: 10_000,
    run,
};

const TILES: u32 = 96;
const SECOND: u32 = TICKS_PER_SECOND;
const ATTACKER: PlayerId = 0;
const DEFENDER: PlayerId = 1;
/// The wall: a row of Stone Wall across the whole map.
const WALL_Y: i32 = 60;
/// Where the breach is aimed: the middle of the wall.
const BREACH_X: i32 = 48;
/// The breaker stands 42 tiles off the wall, within its reach of 44 and
/// well outside its 10-tile minimum.
const BREAKER_Y: i32 = 18;
/// The foot column, eight regiments spaced 4 tiles apart from this row.
const COLUMN: usize = 8;
const COLUMN_Y: i32 = 26;
const COLUMN_GAP: i32 = 4;
/// The column marches two files wide to these goals, beyond the wall.
const COLUMN_FILES: u16 = 2;
const GOAL_Y: i32 = 70;
const GOAL_GAP: i32 = 3;
/// The Bulk starts 10 tiles short of the wall and marches to this goal.
const BULK_Y: i32 = 50;
const BULK_GOAL: i32 = 76;
/// The breaker works until this many wall tiles are down.
const BREACH_WANT: usize = 2;
const OPEN_LIMIT_SECS: u32 = 240;
const COLUMN_LIMIT_SECS: u32 = 180;
const BULK_LIMIT_SECS: u32 = 120;

fn run(real: &Real, report: &mut Report) {
    let arena = Arena::new(TILES);
    let mut world = arena.world(real, 7, 5_000);
    let stone = real.building("Stone Wall");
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
        works: &[],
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
    report.check("the Siege is laid with its wall", laid);
    let whole = standing(&world, stone).len();
    report.check("the wall stands whole", whole == TILES as usize);

    let [foot, _, _] = real.ember_line();
    let breaker_unit = real.unit("Ishibiya");
    let bulk = real.unit("Broodmother Bulk");
    let breaker = spawn(
        &mut world,
        ATTACKER,
        &[(breaker_unit, centre(BREACH_X, BREAKER_Y))],
        SOUTH,
    )[0];
    let at: Vec<_> = (0..COLUMN as i32)
        .map(|k| (foot, centre(BREACH_X, COLUMN_Y + COLUMN_GAP * k)))
        .collect();
    let column = spawn(&mut world, ATTACKER, &at, SOUTH);
    let column_soldiers = soldiers(&world, &column);

    // The breaker shoots the wall's tile nearest the breach's middle,
    // and the next standing one nearest it once that tile is down, until
    // the breach is wide enough to send the column through.
    let open_limit = OPEN_LIMIT_SECS * SECOND;
    let mut first_down = None;
    let mut aim = None;
    let mut now = 0;
    loop {
        let up = standing(&world, stone);
        if first_down.is_none() && up.len() < whole {
            first_down = Some(now);
        }
        if whole - up.len() >= BREACH_WANT || now >= open_limit {
            break;
        }
        let mut orders = Vec::new();
        if !aim.is_some_and(|h| up.iter().any(|&(_, s)| s == h)) {
            aim = up
                .iter()
                .min_by_key(|(x, _)| (x - BREACH_X).abs())
                .map(|&(_, h)| h);
            if let Some(structure) = aim {
                orders.push(order(
                    ATTACKER,
                    Command::AttackStructure {
                        regiment: breaker,
                        structure,
                    },
                ));
            }
        }
        report.tick(&mut world, &orders);
        now += 1;
    }
    let fallen_open = whole - standing(&world, stone).len();
    report.metric("seconds to first wall tile down", seconds(first_down));
    report.metric("wall tiles down when the column goes", fallen_open);
    report.check(
        "the breaker opens the wall within 4 minutes",
        first_down.is_some_and(|t| t < open_limit),
    );
    report.check("at least 2 wall tiles fall", fallen_open >= BREACH_WANT);

    // The column goes through the breach, two files wide.
    let mut send: Vec<PlayerCommand> = column
        .iter()
        .enumerate()
        .map(|(k, &r)| PlayerCommand {
            player: ATTACKER,
            command: Command::MoveTo {
                regiment: r,
                target: centre(BREACH_X, GOAL_Y + GOAL_GAP * k as i32),
                facing: None,
                files: COLUMN_FILES,
                pace: Fx::ZERO,
                brigade: 0,
            },
        })
        .collect();
    let mut all_through = None;
    for k in 0..COLUMN_LIMIT_SECS * SECOND {
        report.tick(&mut world, &std::mem::take(&mut send));
        if column.iter().all(|&r| past(&world, r)) {
            all_through = Some(k);
            break;
        }
    }
    let fallen_column = whole - standing(&world, stone).len();
    report.metric(
        "seconds for the 8 regiments to be through",
        seconds(all_through),
    );
    report.metric(
        "soldiers in the column, before and after",
        format!("{column_soldiers} / {}", soldiers(&world, &column)),
    );
    report.metric("wall tiles down when the column is through", fallen_column);
    report.check("all 8 regiments get through", all_through.is_some());

    // Last, the widest unit: the Broodmother Bulk.
    let bulk_h = spawn(
        &mut world,
        ATTACKER,
        &[(bulk, centre(BREACH_X, BULK_Y))],
        SOUTH,
    )[0];
    let mut bulk_orders = vec![move_to(ATTACKER, bulk_h, centre(BREACH_X, BULK_GOAL))];
    let mut bulk_through = None;
    for k in 0..BULK_LIMIT_SECS * SECOND {
        report.tick(&mut world, &std::mem::take(&mut bulk_orders));
        if past(&world, bulk_h) {
            bulk_through = Some(k);
            break;
        }
    }
    let fallen_end = whole - standing(&world, stone).len();
    report.metric("seconds for the Bulk to be through", seconds(bulk_through));
    report.metric("wall tiles down at the end", fallen_end);
    report.check("the Broodmother Bulk gets through", bulk_through.is_some());
}

/// The wall tiles of the line still standing: their x and handle.
fn standing(world: &World, stone: u16) -> Vec<(i32, StructureHandle)> {
    world.structures().map_or_else(Vec::new, |s| {
        s.iter()
            .filter(|v| v.building == stone && v.owner == DEFENDER && v.tile.1 == WALL_Y)
            .map(|v| (v.tile.0, v.handle))
            .collect()
    })
}

/// Whether regiment `r` stands past the wall row, on the far side.
fn past(world: &World, r: RegimentHandle) -> bool {
    of(world, &[r])
        .next()
        .is_some_and(|v| v.position.y.floor_int() > WALL_Y)
}
