//! A moat before a wall (docs/39-water-engine.md, section 13): a channel
//! two tiles wide fed by the river, a Stone Wall and a Gate behind it. The
//! defenders' army marches out over the gate's own crossing; the enemy has
//! no way to the wall until its foot fill a tile of each row in.

use gc_sim::scenario::NORTH;
use gc_sim::{Command, RegimentHandle, StructureHandle, TICKS_PER_SECOND, World};

use super::arena::{
    Arena, Real, SOUTH, centre, grid, march, of, order, put_up, spawn, until_ticks,
};
use super::{Report, Scenario, seconds};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "moat",
    about: "an army marches out over a moat by the gate's crossing; ladders can't reach the wall until the moat is filled in",
    budget_ms: 4_000,
    run,
};

const TILES: u32 = 96;
const SECOND: u32 = TICKS_PER_SECOND;
/// The river runs south along the west edge; the moat's two rows run from
/// it to the east edge, with the wall a few rows behind.
const RIVER: core::ops::Range<i32> = 8..12;
const MOAT: core::ops::Range<i32> = 44..46;
const WALL_Y: i32 = 50;
const GATE_X: i32 = 56;
/// Where the enemy tries the moat, far from the gate.
const TRY_X: i32 = 28;
const OUT_SECONDS: u32 = 90;
const HELD_SECONDS: u32 = 40;
const FILL_SECONDS: u32 = 240;
const CLIMB_SECONDS: u32 = 60;

fn run(real: &Real, report: &mut Report) {
    let mut arena = Arena::new(TILES);
    arena.river(RIVER, 0..TILES as i32);
    arena.flowing(SOUTH);
    let mut w = arena.world(real, 6, 0);
    let (stone, gate, channel) = (
        real.building("Stone Wall"),
        real.building("Gate"),
        real.building("Moat"),
    );
    let stats = &real.table.stats[usize::from(gate)];
    let span = GATE_X..GATE_X + i32::from(stats.width.max(stats.depth));
    let mut pieces: Vec<_> = (RIVER.end..TILES as i32)
        .filter(|x| !span.contains(x))
        .map(|x| (stone, (x, WALL_Y), 0))
        .collect();
    pieces.push((gate, (GATE_X, WALL_Y), 1));
    for y in MOAT {
        pieces.extend((RIVER.end..TILES as i32).map(|x| (channel, (x, y), 0)));
    }
    put_up(&mut w, 0, &pieces);
    until_ticks(&mut w, 5, |_| false);
    let (full, covered) = w.channels().fold((0, 0), |(f, c), (_, wet, over)| {
        (f + u32::from(wet && !over), c + u32::from(over))
    });
    report.metric(
        "channel tiles full / under the crossing",
        format!("{full} / {covered}"),
    );
    report.check("the moat fills from the river", full > 0 && covered > 0);

    // Ten regiments out by the gate.
    let [yari, katana, _] = real.ember_line();
    let army: Vec<_> = (0..10)
        .map(|i| {
            (
                if i % 2 == 0 { yari } else { katana },
                grid((38, 60), 5, (8, 6), i),
            )
        })
        .collect();
    let army = spawn(&mut w, 0, &army, NORTH);
    let goals: Vec<_> = (0..10).map(|i| grid((38, 26), 5, (8, 6), i)).collect();
    let out = march(real, &mut w, report, &army, &goals, OUT_SECONDS, |_, _| {});
    out.report(report, 25);
    let away: Vec<_> = (army.iter())
        .map(|&regiment| order(0, Command::RemoveRegiment { regiment }))
        .collect();
    w.tick(&away);

    // Ladders against the wall behind the water: they can only go round by
    // the crossing, under the gate.
    let party = [(katana, centre(TRY_X, 36)), (yari, centre(TRY_X + 8, 36))];
    let foes = spawn(&mut w, 1, &party, SOUTH);
    let wall = piece(&w, (TRY_X, WALL_Y)).expect("a wall");
    let climb = |world: &mut World, foes: &[RegimentHandle], report: &mut Report| {
        report.tick(
            world,
            &[order(
                1,
                Command::Climb {
                    regiment: foes[0],
                    structure: wall,
                },
            )],
        );
    };
    climb(&mut w, &foes, report);
    let mut over = false;
    for _ in 0..HELD_SECONDS * SECOND {
        report.tick(&mut w, &[]);
        over |= of(&w, &foes).any(|v| {
            let (x, y) = (v.position.x.floor_int(), v.position.y.floor_int());
            MOAT.contains(&y) && !(GATE_X - 2..span.end + 2).contains(&x)
        });
    }
    report.check("ladders get over the water by the crossing alone", !over);
    let away: Vec<_> = (foes.iter())
        .map(|&regiment| order(1, Command::RemoveRegiment { regiment }))
        .collect();
    w.tick(&away);
    let foes = spawn(&mut w, 1, &party, SOUTH);

    // Both rows filled in, then up the wall.
    let start = w.tick_count();
    for y in MOAT {
        let at = (TRY_X, y);
        if let Some(structure) = piece(&w, at) {
            let strike = |&regiment| {
                order(
                    1,
                    Command::AttackStructure {
                        regiment,
                        structure,
                    },
                )
            };
            let orders: Vec<_> = foes.iter().map(strike).collect();
            report.tick(&mut w, &orders);
        }
        while piece(&w, at).is_some() && w.tick_count() - start < FILL_SECONDS * SECOND {
            report.tick(&mut w, &[]);
        }
    }
    report.metric(
        "both rows filled in after",
        seconds(Some(w.tick_count() - start)),
    );
    report.check(
        format!("two regiments fill a way over within {FILL_SECONDS} s"),
        MOAT.into_iter().all(|y| piece(&w, (TRY_X, y)).is_none()),
    );
    climb(&mut w, &foes, report);
    let start = w.tick_count();
    while !w.on_wall(foes[0]) && w.tick_count() - start < CLIMB_SECONDS * SECOND {
        report.tick(&mut w, &[]);
    }
    report.check("the ladders go up over the filled way", w.on_wall(foes[0]));
}

/// The building on tile `at`, if one stands there.
fn piece(w: &World, at: (i32, i32)) -> Option<StructureHandle> {
    let s = w.structures()?;
    s.iter().find(|v| v.tile == at).map(|v| v.handle)
}
