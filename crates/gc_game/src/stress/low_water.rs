//! An army crosses the bed of a dammed river in full lines
//! (docs/39-water-engine.md, section 11): the river has no ford and no
//! bridge, so 24 regiments have no way over until the dam upstream runs it
//! low. Then they cross in three places at once, the biggest monster and
//! an engine with them. The spillway brings the water back.

use gc_sim::{Command, TICKS_PER_SECOND};

use super::arena::{
    Arena, EAST, Real, SOUTH, centre, grid, march, move_to, of, order, put_up, raise_dam, soldiers,
    spawn,
};
use super::{Report, Scenario, seconds};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "low-water",
    about: "26 regiments, a Bulk and a ram among them, cross a bared river bed in three columns of full lines; the spillway shuts it",
    budget_ms: 6_000,
    run,
};

const TILES: u32 = 144;
const SECOND: u32 = TICKS_PER_SECOND;
const STORES: u32 = 1_000;
/// The river's bed, and how far its banks shelve.
const RIVER: core::ops::Range<i32> = 60..66;
const EDGE: i32 = 3;
const DAM_SPAN: core::ops::RangeInclusive<i32> = 55..=70;
/// (Its three rows lie in one stretch of the river.)
const DAM_ROW: i32 = 26;
const BUILDER: (i32, i32) = (52, 27);
const KEEP: (i32, i32) = (20, 8);
/// The three columns: the row each starts on.
const COLUMNS: [i32; 3] = [56, 84, 112];
const PER_COLUMN: usize = 8;
const WEST_X: i32 = 32;
const EAST_X: i32 = 84;
/// How long an army denied the river is watched, and how long it may take
/// to cross once it is low.
const DENIED_SECONDS: u32 = 40;
const CROSS_SECONDS: u32 = 120;
/// How soon the river is deep again once the spillway opens.
const BACK_SECONDS: u32 = 60;

fn run(real: &Real, report: &mut Report) {
    let mut arena = Arena::new(TILES);
    arena.shelving_river(RIVER, 0..TILES as i32, EDGE);
    arena.flowing(SOUTH);
    let mut w = arena.world(real, 7, STORES);
    put_up(&mut w, 0, &[(real.building("Castle Keep"), KEEP, 0)]);
    let [yari, katana, yumi] = real.ember_line();

    // Before the dam: a regiment sent over goes nowhere.
    let scout = spawn(&mut w, 0, &[(katana, centre(WEST_X, 70))], EAST)[0];
    report.tick(&mut w, &[move_to(0, scout, centre(EAST_X, 70))]);
    for _ in 0..DENIED_SECONDS * SECOND {
        report.tick(&mut w, &[]);
    }
    let denied = of(&w, &[scout]).all(|v| v.position.x.floor_int() < RIVER.end);
    report.check("no way over the river before the dam", denied);
    w.tick(&[order(0, Command::RemoveRegiment { regiment: scout })]);

    let full = raise_dam(real, &mut w, DAM_SPAN, DAM_ROW, BUILDER);
    report.metric("reservoir full at", seconds(full));
    let bared = w.flood().rivers().bared_tiles().count();
    report.metric("river tiles bared", bared);
    report.check("the river below runs low", bared > 0);

    let mut placed = Vec::new();
    let mut goals = Vec::new();
    for row in COLUMNS {
        for i in 0..PER_COLUMN {
            let unit = [yari, yari, katana, yumi][i % 4];
            placed.push((unit, grid((WEST_X - 14, row), 2, (8, 6), i)));
            goals.push(grid((EAST_X, row), 2, (8, 6), i));
        }
    }
    for (name, row) in [("Broodmother Bulk", 78), ("Battering Ram", 106)] {
        placed.push((real.unit(name), centre(WEST_X - 6, row)));
        goals.push(centre(EAST_X + 4, row));
    }
    let army = spawn(&mut w, 0, &placed, EAST);
    report.metric("soldiers", soldiers(&w, &army));
    let crossed = march(
        real,
        &mut w,
        report,
        &army,
        &goals,
        CROSS_SECONDS,
        |_, _| {},
    );
    crossed.report(report, 40);

    // The water comes back with the spillway.
    let tile = w.flood().rivers().dams()[0].tiles()[0];
    report.tick(
        &mut w,
        &[order(
            0,
            Command::Spillway {
                structure: tile,
                open: true,
            },
        )],
    );
    let start = w.tick_count();
    while w.flood().rivers().any_bared() && w.tick_count() - start < BACK_SECONDS * SECOND {
        report.tick(&mut w, &[]);
    }
    report.metric(
        "bed under water again after",
        seconds(Some(w.tick_count() - start)),
    );
    report.check(
        format!("the spillway shuts the way within {BACK_SECONDS} s"),
        !w.flood().rivers().any_bared(),
    );
}
