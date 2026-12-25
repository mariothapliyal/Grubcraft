//! Armies cross one bridge or one gate as a player sends them, all picked
//! and one order given: one way, both ways at once, and against each other.
//! They must take turns, each side keeping to its own half of the deck when
//! friends come the other way, with nobody walking through anybody or off
//! the edge (docs/42-armies-that-march.md, "Over a bridge in full").

use std::ops::Range;

use gc_fixed::{Angle, FxVec2};
use gc_sim::formation::{GroupOrder, group_move};
use gc_sim::{PlayerCommand, RegimentHandle, TICKS_PER_SECOND, World};

use super::arena::{
    Arena, EAST, Real, WEST, centre, gated_wall, grid, members, of, order, soldiers, spawn,
    timber_bridge,
};
use super::drawn::Drawn;
use super::{Report, Scenario, seconds};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "taking-turns",
    about: "six regiments a side cross one bridge and one gate: one way, both ways, and fighting",
    budget_ms: 6_000,
    run,
};

const TILES: u32 = 96;
const RIVER: Range<i32> = 42..54;
const SPAN: core::ops::RangeInclusive<i32> = 39..=56;
const ROW: i32 = 46;
/// The wall's row and the gate's first tile, for the crossings of a gate.
const WALL_ROW: i32 = 48;
const GATE_X: i32 = 46;
/// Regiments a side.
const SIDE: usize = 6;
/// How long a fight on the bridge is watched, in seconds.
const FIGHT: u32 = 60;
/// The most men, in percent, whose places are past the passage's edge (where
/// they are drawn is a stricter matter: see [`Drawn`]): a man at the end
/// of a rank brushes it as he turns in or out, more at a gate, which is one
/// tile long and three wide.
const OFF_BRIDGE: f32 = 2.0;
/// (A bent deck's tiles go in steps, which the deck as drawn does not.)
const OFF_BENT: f32 = 7.0;
const OFF_GATE: f32 = 5.0;
/// (In a fight some men are pushed past it, most where the armies meet at
/// the end of the bridge: 5% over 24 starts, and no fewer before regiments
/// took turns. docs/42, "What it does not do yet".)
const OFF_FIGHT: f32 = 8.0;
/// Two men of different regiments nearer than this, in tiles, stand in the
/// same place.
const INSIDE: f32 = 0.2;

/// How far from the edge a man may be drawn, in tiles: as he shifts his
/// weight or steps in to strike.
const SHORE: f32 = 0.25;

/// How long the men are given to come up once their regiments stand, in
/// seconds.
const SETTLE: u32 = 5;

/// Who crosses.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Who {
    OneArmy,
    /// Two friendly armies, opposite ways.
    BothWays,
    /// Two armies at war.
    Foes,
}

/// One crossing: what it is over, how wide, and who crosses.
struct Case {
    name: &'static str,
    /// The bridge's width; none: a gate in a wall.
    bridge: Option<i32>,
    /// How far its middle bows out to one side, in tiles.
    bend: i32,
    who: Who,
    /// Everyone is over and standing within this many seconds.
    limit: u32,
}

const CASES: [Case; 9] = [
    Case {
        name: "4-wide bridge, one way",
        bridge: Some(4),
        bend: 0,
        who: Who::OneArmy,
        limit: 33,
    },
    Case {
        name: "3-wide bridge, one way",
        bridge: Some(3),
        bend: 0,
        who: Who::OneArmy,
        limit: 33,
    },
    Case {
        name: "4-wide bridge, both ways",
        bridge: Some(4),
        bend: 0,
        who: Who::BothWays,
        limit: 40,
    },
    Case {
        name: "3-wide bridge, both ways",
        bridge: Some(3),
        bend: 0,
        who: Who::BothWays,
        limit: 40,
    },
    Case {
        name: "bent bridge, one way",
        bridge: Some(4),
        bend: 3,
        who: Who::OneArmy,
        limit: 35,
    },
    Case {
        name: "bent bridge, both ways",
        bridge: Some(4),
        bend: 3,
        who: Who::BothWays,
        limit: 42,
    },
    Case {
        name: "gate, both ways",
        bridge: None,
        bend: 0,
        who: Who::BothWays,
        limit: 40,
    },
    Case {
        name: "4-wide bridge, a fight",
        bridge: Some(4),
        bend: 0,
        who: Who::Foes,
        limit: FIGHT,
    },
    Case {
        name: "3-wide bridge, a fight",
        bridge: Some(3),
        bend: 0,
        who: Who::Foes,
        limit: FIGHT,
    },
];

impl Case {
    /// How far aside the bridge's tiles in column `x` lie.
    fn bow(&self, x: i32) -> i32 {
        let (from, long) = (SPAN.start(), SPAN.end() - SPAN.start());
        let (on, left) = (x - from, SPAN.end() - x);
        (4 * self.bend * on * left + long * long / 2) / (long * long)
    }
}

fn send(
    real: &Real,
    world: &World,
    player: u8,
    army: &[RegimentHandle],
    to: FxVec2,
    facing: Angle,
    brigade: u16,
) -> Vec<PlayerCommand> {
    let mut m = members(real, world, army);
    let mut out = Vec::new();
    group_move(
        &mut m,
        GroupOrder {
            target: to,
            facing: Some(facing),
            width: None,
            brigade,
        },
        &mut out,
    );
    out.into_iter().map(|c| order(player, c)).collect()
}

fn run(real: &Real, report: &mut Report) {
    for case in &CASES {
        play(real, report, case);
    }
}

/// How much farther east the second army starts, in tiles: a fight goes
/// very differently with where the armies meet, so it is played from each
/// and judged by all together.
const STARTS: [i32; 4] = [-3, 0, 3, 6];

fn play(real: &Real, report: &mut Report, case: &Case) {
    let mut seen = Seen::default();
    let fight = case.who == Who::Foes;
    let starts = if fight { &STARTS[..] } else { &[0] };
    for &start in starts {
        cross(real, report, case, start, &mut seen);
    }
    let name = case.name;
    let off = percent(seen.off, seen.men);
    report.metric(
        format!("{name}: men off its edge, percent"),
        format!("{off:.1}"),
    );
    let most = match case.bridge {
        None => OFF_GATE,
        Some(_) if fight => OFF_FIGHT,
        Some(_) if case.bend > 0 => OFF_BENT,
        Some(_) => OFF_BRIDGE,
    };
    report.check(
        format!("{name}: under {most} percent of men off its edge"),
        off < most,
    );
    report.metric(format!("{name}: men drawn over the water"), seen.over_water);
    report.check(
        format!("{name}: not one man in a thousand is drawn over the water"),
        seen.over_water * 1000 <= seen.men,
    );
    let inside = percent(seen.inside, seen.men);
    report.metric(
        format!("{name}: men inside one of another regiment, percent"),
        format!("{inside:.1}"),
    );
    report.check(
        format!("{name}: regiments keep out of each other"),
        inside < 3.0,
    );
}

fn cross(real: &Real, report: &mut Report, case: &Case, east: i32, seen: &mut Seen) {
    let mut arena = Arena::new(TILES);
    if case.bridge.is_some() {
        arena.river(RIVER, 0..TILES as i32);
    }
    let mut world = arena.world(real, 12, 0);
    // The passage: its tiles, and which way over it is.
    let (xs, ys, along_x) = if let Some(wide) = case.bridge {
        for x in SPAN {
            let y = ROW + case.bow(x);
            timber_bridge(real, &mut world, x..=x, y..y + wide);
        }
        (RIVER, ROW..ROW + wide, true)
    } else {
        let span = gated_wall(real, &mut world, TILES, WALL_ROW, GATE_X);
        (span, WALL_ROW..WALL_ROW + 1, false)
    };
    let turned = |x: i32, y: i32| if along_x { (x, y) } else { (y, x) };
    let [yari, katana, yumi] = real.ember_line();
    let kinds = [yari, katana, yari, yumi, katana, yumi];
    // Three abreast, two deep, some way to one side of the way over.
    let placed = |x: i32, back: i32| -> Vec<_> {
        (0..SIDE)
            .map(|i| {
                let (rank, file) = (i as i32 / 3, i as i32 % 3);
                let (x, y) = turned(x + back * 6 * rank, 40 + 7 * file);
                (kinds[i], grid((x, y), 1, (0, 0), 0))
            })
            .collect()
    };
    let (there, back) = if along_x {
        (EAST, WEST)
    } else {
        (Angle::QUARTER, Angle::QUARTER.wrapping_add(Angle::HALF))
    };
    let to = |x: i32| {
        let (x, y) = turned(x, 47);
        centre(x, y)
    };
    let a = spawn(&mut world, 0, &placed(25, -1), there);
    let mut orders = send(real, &world, 0, &a, to(74), there, 1);
    let mut all = a;
    if case.who != Who::OneArmy {
        let owner = u8::from(case.who == Who::Foes);
        let b = spawn(&mut world, owner, &placed(70 + east, 1), back);
        orders.extend(send(real, &world, owner, &b, to(21), back, 2));
        all.extend(b);
    }
    let start = soldiers(&world, &all);
    let mut drawn = Drawn::new(&world);
    report.tick(&mut world, &orders);
    let mut done = None;
    for t in 1..=case.limit * TICKS_PER_SECOND {
        report.tick(&mut world, &[]);
        drawn.tick(&world);
        if t % 5 == 0 {
            seen.over_water += drawn.off_ground(&world, SHORE);
            seen.look(&world, &all, (&xs, &ys), along_x, case);
        }
        if of(&world, &all).all(|v| !v.moving) {
            done = Some(t);
            break;
        }
    }
    let name = case.name;
    if case.who != Who::Foes {
        report.metric(format!("{name}: all over and standing"), seconds(done));
        report.check(
            format!("{name}: all over and standing within {} s", case.limit),
            done.is_some(),
        );
        for _ in 0..SETTLE * TICKS_PER_SECOND {
            report.tick(&mut world, &[]);
            drawn.tick(&world);
        }
        report.check(
            format!("{name}: everyone is drawn at his place at the end"),
            drawn.astray(&world, 1.0) == 0,
        );
        report.check(
            format!("{name}: no soldier lost"),
            soldiers(&world, &all) == start,
        );
    }
}

fn percent(n: u32, of: u32) -> f32 {
    100.0 * n as f32 / of.max(1) as f32
}

/// The men seen in the passage, and what was wrong with how they stood.
#[derive(Default)]
struct Seen {
    men: u32,
    off: u32,
    inside: u32,
    /// Those drawn further than [`SHORE`] from ground they can stand on.
    over_water: u32,
}

impl Seen {
    fn look(
        &mut self,
        world: &World,
        all: &[RegimentHandle],
        (xs, ys): (&Range<i32>, &Range<i32>),
        along_x: bool,
        case: &Case,
    ) {
        let within = |v: f32, r: &Range<i32>| v > r.start as f32 && v < r.end as f32;
        let mut men = Vec::new();
        for v in of(world, all).filter(|v| !v.morale.broken()) {
            // Where they are drawn: a column bends with its bridge.
            let line: Vec<_> = (world.winding(v.handle).iter())
                .map(|&p| crate::from_fx_vec(p))
                .collect();
            let (at, facing) = (
                crate::from_fx_vec(v.position),
                crate::from_fx_vec(v.facing.to_vec()),
            );
            for p in world.men_at(v.handle) {
                let p = crate::from_fx_vec(p);
                let (x, y) = crate::puppets::drawn_on_bend(&line, at, facing, p).into();
                let (over, on) = if along_x {
                    (within(x, xs), within(y - case.bow(x as i32) as f32, ys))
                } else {
                    (within(y, ys), within(x, xs))
                };
                if over {
                    self.off += u32::from(!on);
                    men.push((v.handle, x, y));
                }
            }
        }
        self.men += men.len() as u32;
        self.inside += (men.iter())
            .filter(|(h, x, y)| {
                (men.iter()).any(|(g, u, w)| g != h && (x - u).hypot(y - w) < INSIDE)
            })
            .count() as u32;
    }
}
