//! Two armies of 200 soldiers cross a dam's 3-wide walkway opposite ways
//! while its reservoir has drowned the ford above it, and then a Broodmother
//! Bulk, a Siege Engine and a line of 8 files cross the same walkway
//! (docs/39-water-engine.md, section 10). The dam is the only crossing, so
//! every regiment must use its walkway: nobody may wade the reservoir.

use gc_sim::TICKS_PER_SECOND;
use gc_sim::rivers::dams::DAM_CREST;

use super::arena::{
    Arena, EAST, Real, SOUTH, WEST, centre, grid, in_water, march, of, put_up, raise_dam, soldiers,
    spawn,
};
use super::{Report, Scenario};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "dam-walkway",
    about: "two armies of 200 cross a dam's walkway opposite ways, with its reservoir drowning the ford above",
    budget_ms: 1_500,
    run,
};

const TILES: u32 = 96;
const SECOND: u32 = TICKS_PER_SECOND;
/// The river runs south in columns 46 to 49. The ford above the dam is in
/// the dam's reach band (rows 48 to 63), so the reservoir drowns it.
const RIVER: core::ops::Range<i32> = 46..50;
const FORD: core::ops::Range<i32> = 50..54;
/// The dam: its walkway 3 rows deep (56 to 58), across columns 43 to 52.
const SPAN: core::ops::RangeInclusive<i32> = 43..=52;
const DAM_ROW: i32 = 56;
/// The keep that lets the owner draw a tier 2 dam, far from the reservoir.
const KEEP: (i32, i32) = (20, 10);
/// Where the dam's builder stands to start the line, on the west bank.
const BUILDER: (i32, i32) = (40, 57);
const STORES: u32 = 1_000;
const SEED: u64 = 5;
/// Regiments a side, and the least soldiers a side.
const REGIMENTS: usize = 11;
const LEAST: u32 = 200;
const LIMIT_SECONDS: u32 = 180;
/// The longest any regiment may stand stuck on its way.
const STALL_SECONDS: u32 = 10;

fn run(real: &Real, report: &mut Report) {
    let mut arena = Arena::new(TILES);
    arena.river(RIVER, 0..TILES as i32);
    arena.ford(RIVER, FORD);
    arena.flowing(SOUTH);
    let mut world = arena.world(real, SEED, STORES);
    put_up(&mut world, 0, &[(real.building("Castle Keep"), KEEP, 0)]);

    // The dam is drawn and laid, and fills (set up, untimed).
    let full = raise_dam(real, &mut world, SPAN, DAM_ROW, BUILDER);
    report.metric("reservoir full at", super::seconds(full));
    let rivers = world.flood().rivers();
    report.check(
        "the dam holds a full reservoir",
        rivers.dam_level(0) >= DAM_CREST,
    );
    report.check(
        "the reservoir has drowned the ford above",
        rivers.shuts(47, FORD.start + 1),
    );

    // Two armies, 200 soldiers a side, each to where the other began.
    let units = real.ember_line();
    let at = |x: i32, i: usize| grid((x, 36), 3, (6, 8), i);
    let west: Vec<_> = (0..REGIMENTS).map(|i| (units[i % 3], at(14, i))).collect();
    let east: Vec<_> = (0..REGIMENTS)
        .map(|i| (units[(i + 1) % 3], at(70, i)))
        .collect();
    let west_army = spawn(&mut world, 0, &west, EAST);
    let east_army = spawn(&mut world, 0, &east, WEST);
    let a_side = soldiers(&world, &west_army).min(soldiers(&world, &east_army));
    report.metric("soldiers a side, the fewer", a_side);
    report.check(
        format!("each side has at least {LEAST} soldiers"),
        a_side >= LEAST,
    );
    let mut army = west_army;
    army.extend(east_army);
    let goals: Vec<_> = east.iter().chain(&west).map(|&(_, p)| p).collect();
    let mut wading = 0u32;
    let walked = march(
        real,
        &mut world,
        report,
        &army,
        &goals,
        LIMIT_SECONDS,
        |_, w| {
            wading += of(w, &army)
                .filter(|v| in_water(&arena, w, v.position))
                .count() as u32;
        },
    );
    walked.report(report, 20);
    report.metric("regiment-seconds wading the reservoir", wading / SECOND);
    report.check(
        format!("no regiment stuck more than {STALL_SECONDS} s"),
        walked.stuck <= STALL_SECONDS * SECOND,
    );
    report.check("nobody in the reservoir", wading == 0);

    // Then a Broodmother Bulk (the widest walking body), a Siege Engine and
    // a line of 8 files, the same way across.
    let big = [
        (real.unit("Broodmother Bulk"), centre(30, 60)),
        (real.unit("Battering Ram"), centre(30, 66)),
        (units[0], centre(30, 72)),
    ];
    let trio = spawn(&mut world, 0, &big, EAST);
    let line = of(&world, &trio[2..]).next().expect("the line");
    report.metric("files in the line", line.files);
    let goals = [centre(66, 60), centre(66, 66), centre(66, 72)];
    let crossed = march(
        real,
        &mut world,
        report,
        &trio,
        &goals,
        LIMIT_SECONDS,
        |_, _| {},
    );
    crossed.report(report, 20);
    report.check(
        format!("no big regiment stuck more than {STALL_SECONDS} s"),
        crossed.stuck <= STALL_SECONDS * SECOND,
    );
}
