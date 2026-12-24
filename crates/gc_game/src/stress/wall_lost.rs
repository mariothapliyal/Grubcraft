//! How a wall is lost and left (docs/26-fortifications.md, "Holding a wall,
//! and losing it"), in three parts on open ground with a Stone Wall right
//! across it.
//!
//! 1. Two regiments climb an unmanned stretch 30 tiles from the Gate, go
//!    along the wall to it and winch it open; 200 soldiers waiting outside
//!    march through.
//! 2. A tile beaten down to a gap passes a column of foot; a Broodmother
//!    Bulk and a Battering Ram sent the same way don't use it.
//! 3. Six regiments on the outer wall fall back at one order to the inner
//!    one, through its Gate, which is Locked behind the last of them.

use gc_sim::breaches::Wear;
use gc_sim::gates::GateMode;
use gc_sim::scenario::NORTH;
use gc_sim::{Command, StructureHandle, TICKS_PER_SECOND, World};

use super::arena::{
    Arena, Real, SOUTH, centre, grid, march, move_to, of, order, put_up, soldiers, spawn,
    until_ticks,
};
use super::{Report, Scenario, seconds};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "wall-lost",
    about: "climbers open the Gate from inside for 200; foot pass a gap that monsters and rams can't; six regiments fall back at one order",
    budget_ms: 6_000,
    run,
};

const TILES: u32 = 96;
const SECOND: u32 = TICKS_PER_SECOND;
/// The wall's row, and the Gate's tiles on it.
const WALL_Y: i32 = 48;
const GATE_X: i32 = 60;
/// Where the climbers go up, and how long they may take to open the Gate.
const LADDER_X: i32 = 30;
const OPEN_SECONDS: u32 = 90;
const THROUGH_SECONDS: u32 = 120;
/// The tile beaten down.
const GAP_X: i32 = 30;
const GAP_SECONDS: u32 = 90;
/// The inner wall's row in the third part.
const INNER_Y: i32 = 64;
const BACK_SECONDS: u32 = 90;

fn run(real: &Real, report: &mut Report) {
    winched(real, report);
    squeezed(real, report);
    fallen_back(real, report);
}

/// A wall of `player` 0's right across the map along `row`, of pieces of
/// `name`, with a Gate at [`GATE_X`] (a quarter turned), its handle.
fn wall(real: &Real, world: &mut World, name: &str, row: i32) -> StructureHandle {
    let (stone, gate) = (real.building(name), real.building("Gate"));
    let stats = &real.table.stats[usize::from(gate)];
    let span = GATE_X..GATE_X + i32::from(stats.width.max(stats.depth));
    let mut pieces: Vec<_> = (0..TILES as i32)
        .filter(|x| !span.contains(x))
        .map(|x| (stone, (x, row), 0))
        .collect();
    pieces.push((gate, (GATE_X, row), 1));
    *put_up(world, 0, &pieces).last().unwrap()
}

fn piece(w: &World, at: (i32, i32)) -> StructureHandle {
    let s = w.structures().unwrap();
    s.iter().find(|v| v.tile == at).expect("a piece").handle
}

fn winched(real: &Real, report: &mut Report) {
    let mut w = Arena::new(TILES).world(real, 3, 0);
    let gate = wall(real, &mut w, "Stone Wall", WALL_Y);
    let [yari, katana, _] = real.ember_line();
    // Its owner's horse waits inside, out of the way: the Gate is Locked.
    w.tick(&[order(
        0,
        Command::SetGate {
            structure: gate,
            mode: GateMode::Locked,
        },
    )]);
    let climbers = spawn(
        &mut w,
        1,
        &[
            (katana, centre(LADDER_X, WALL_Y - 8)),
            (katana, centre(LADDER_X - 12, WALL_Y - 8)),
        ],
        SOUTH,
    );
    let at = |y: i32, i: usize| grid((44, y), 4, (9, 6), i);
    let placed: Vec<_> = (0..8).map(|i| (yari, at(WALL_Y - 30, i))).collect();
    let army = spawn(&mut w, 1, &placed, SOUTH);
    report.metric("soldiers outside the gate", soldiers(&w, &army));
    let up = piece(&w, (LADDER_X, WALL_Y));
    let orders: Vec<_> = (climbers.iter())
        .map(|&regiment| {
            order(
                1,
                Command::Climb {
                    regiment,
                    structure: up,
                },
            )
        })
        .collect();
    let start = w.tick_count();
    report.tick(&mut w, &orders);
    let open = |w: &World| w.structures().unwrap().get(gate).is_some_and(|g| g.open);
    while !open(&w) && w.tick_count() - start < OPEN_SECONDS * SECOND {
        report.tick(&mut w, &[]);
    }
    report.metric(
        "climbers open the Gate after",
        seconds(Some(w.tick_count() - start)),
    );
    report.check(
        format!("the Gate is winched open within {OPEN_SECONDS} s"),
        open(&w),
    );
    let goals: Vec<_> = (0..8).map(|i| at(WALL_Y + 14, i)).collect();
    let through = march(
        real,
        &mut w,
        report,
        &army,
        &goals,
        THROUGH_SECONDS,
        |_, _| {},
    );
    through.report(report, 20);
    report.check("the army marches in through it", through.done.is_some());
}

fn squeezed(real: &Real, report: &mut Report) {
    let mut w = Arena::new(TILES).world(real, 4, 0);
    wall(real, &mut w, "Stone Wall", WALL_Y);
    let [yari, _, _] = real.ember_line();
    let gap = piece(&w, (GAP_X, WALL_Y));
    let wear = |w: &World| w.structures().unwrap().get(gap).map(|v| v.wear);
    // Beaten down by hand (set up, untimed).
    let sappers = spawn(&mut w, 1, &[(yari, centre(GAP_X, WALL_Y - 4))], SOUTH)[0];
    w.tick(&[order(
        1,
        Command::AttackStructure {
            regiment: sappers,
            structure: gap,
        },
    )]);
    until_ticks(&mut w, 600, |w| wear(w) == Some(Wear::Gap));
    report.check("a tile beaten down to a gap", wear(&w) == Some(Wear::Gap));
    w.tick(&[order(1, Command::RemoveRegiment { regiment: sappers })]);
    let foot = spawn(
        &mut w,
        1,
        &[
            (yari, centre(GAP_X, WALL_Y - 8)),
            (yari, centre(GAP_X, WALL_Y - 14)),
            (yari, centre(GAP_X, WALL_Y - 20)),
        ],
        SOUTH,
    );
    let big = spawn(
        &mut w,
        1,
        &[
            (
                real.unit("Broodmother Bulk"),
                centre(GAP_X - 10, WALL_Y - 8),
            ),
            (real.unit("Battering Ram"), centre(GAP_X + 10, WALL_Y - 8)),
        ],
        SOUTH,
    );
    let goals = [
        centre(GAP_X - 8, WALL_Y + 16),
        centre(GAP_X, WALL_Y + 16),
        centre(GAP_X + 8, WALL_Y + 16),
    ];
    let orders: Vec<_> = (big.iter())
        .map(|&r| move_to(1, r, centre(GAP_X, WALL_Y + 8)))
        .collect();
    report.tick(&mut w, &orders);
    let mut inside = false;
    let crossed = march(real, &mut w, report, &foot, &goals, GAP_SECONDS, |_, w| {
        inside |= of(w, &big).any(|v| v.position.y.floor_int() > WALL_Y);
    });
    crossed.report(report, 10);
    report.check(
        "three regiments of foot squeeze through",
        crossed.done.is_some(),
    );
    report.check("neither the monster nor the ram does", !inside);
}

fn fallen_back(real: &Real, report: &mut Report) {
    let mut w = Arena::new(TILES).world(real, 5, 0);
    // (Men stand two deep on a Castle Wall, or six regiments wouldn't fit.)
    wall(real, &mut w, "Castle Wall", WALL_Y);
    let gate = wall(real, &mut w, "Castle Wall", INNER_Y);
    put_up(&mut w, 0, &[(real.building("Castle Keep"), (46, 80), 0)]);
    let [yari, _, yumi] = real.ember_line();
    let men: Vec<_> = (0..3)
        .flat_map(|i| [(yari, 2 * i), (yumi, 2 * i + 1)])
        .map(|(u, i)| (u, centre(8 + 15 * i, WALL_Y + 6)))
        .collect();
    let army = spawn(&mut w, 0, &men, NORTH);
    let orders: Vec<_> = (army.iter().enumerate())
        .map(|(i, &regiment)| {
            order(
                0,
                Command::ManWall {
                    regiment,
                    structure: piece(&w, (4 + 15 * i as i32, WALL_Y)),
                },
            )
        })
        .collect();
    w.tick(&orders);
    let all_on = |w: &World, row: i32| {
        of(w, &army)
            .filter(|v| v.on_wall && (v.position.y.floor_int() - row).abs() <= 1)
            .count()
            == army.len()
    };
    until_ticks(&mut w, 90, |w| all_on(w, WALL_Y));
    report.check("six regiments man the outer wall", all_on(&w, WALL_Y));
    let start = w.tick_count();
    let leave = Command::LeaveWall {
        structure: piece(&w, (20, WALL_Y)),
    };
    report.tick(&mut w, &[order(0, leave)]);
    let locked = |w: &World| {
        w.structures().unwrap().get(gate).and_then(|g| g.gate) == Some(GateMode::Locked)
    };
    let mut early = false;
    while !(all_on(&w, INNER_Y) && locked(&w)) && w.tick_count() - start < BACK_SECONDS * SECOND {
        report.tick(&mut w, &[]);
        early |= locked(&w) && !all_on(&w, INNER_Y);
    }
    report.metric(
        "all back and the Gate shut after",
        seconds(Some(w.tick_count() - start)),
    );
    report.check(
        format!("every regiment mans the inner wall within {BACK_SECONDS} s"),
        all_on(&w, INNER_Y),
    );
    report.check("its Gate is Locked behind the last", locked(&w) && !early);
}
