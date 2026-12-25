//! TRACE (temporary): armies over one bridge, every man's place written out.
use std::fmt::Write as _;

use gc_fixed::{Angle, Fx, FxVec2};
use gc_sim::formation::{GroupMember, GroupOrder, group_move};
use gc_sim::{PlayerCommand, RegimentHandle, TICKS_PER_SECOND, World};

use super::arena::{
    Arena, EAST, Real, WEST, centre, grid, of, order, soldiers, spawn, timber_bridge,
};
use super::{Report, Scenario, seconds};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "bridge-march",
    about: "trace",
    budget_ms: 30_000,
    run,
};

const TILES: u32 = 96;
const RIVER: core::ops::Range<i32> = 42..54;
const SPAN: core::ops::RangeInclusive<i32> = 39..=56;
const ROW: i32 = 46;

fn send(
    real: &Real,
    world: &World,
    player: u8,
    army: &[RegimentHandle],
    to: FxVec2,
    facing: Angle,
    brigade: u16,
) -> Vec<PlayerCommand> {
    let mut m: Vec<_> = of(world, army)
        .map(|v| GroupMember::of(&v, &real.units[usize::from(v.unit)]))
        .collect();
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
    for (name, wide, n, m, foes, brigade) in [
        ("one4", 4, 6, 0, false, 1u16),
        ("one3", 3, 6, 0, false, 1),
        ("two4", 4, 6, 6, false, 1),
        ("two3", 3, 6, 6, false, 1),
        ("apart4", 4, 6, 0, false, 0),
        ("foes4", 4, 6, 6, true, 1),
        ("foes3", 3, 6, 6, true, 1),
    ] {
        play(real, report, name, wide, n, m, foes, brigade);
    }
}

#[allow(clippy::too_many_arguments)]
fn play(
    real: &Real,
    report: &mut Report,
    name: &str,
    wide: i32,
    n: usize,
    m: usize,
    foes: bool,
    brigade: u16,
) {
    let mut arena = Arena::new(TILES);
    arena.river(RIVER, 0..TILES as i32);
    let mut world = arena.world(real, 12, 0);
    timber_bridge(real, &mut world, SPAN, ROW..ROW + wide);
    let [yari, katana, yumi] = real.ember_line();
    let kinds = if foes {
        [yari, katana, yari, katana, yari, katana]
    } else {
        [yari, katana, yari, yumi, katana, yumi]
    };
    let west: Vec<_> = (0..n)
        .map(|i| {
            (
                kinds[i % 6],
                grid((25, 40), 3, (0, 7), i % 3)
                    - FxVec2::new(Fx::from_int(6 * (i as i32 / 3)), Fx::ZERO),
            )
        })
        .collect();
    let east: Vec<_> = (0..m)
        .map(|i| {
            (
                kinds[i % 6],
                grid((70, 40), 3, (0, 7), i % 3)
                    + FxVec2::new(Fx::from_int(6 * (i as i32 / 3)), Fx::ZERO),
            )
        })
        .collect();
    let a = spawn(&mut world, 0, &west, EAST);
    let other = u8::from(foes);
    let b = if m > 0 {
        spawn(&mut world, other, &east, WEST)
    } else {
        vec![]
    };
    let mut orders = send(real, &world, 0, &a, centre(74, 47), EAST, brigade);
    if m > 0 {
        orders.extend(send(
            real,
            &world,
            other,
            &b,
            centre(21, 47),
            WEST,
            brigade * 2,
        ));
    }
    let all: Vec<_> = a.iter().chain(&b).copied().collect();
    let start = soldiers(&world, &all);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "bridge {} {} {} {} river {} {}",
        SPAN.start(),
        ROW,
        SPAN.end() + 1,
        ROW + wide,
        RIVER.start,
        RIVER.end
    );
    report.tick(&mut world, &orders);
    let (mut wet, mut men_ticks, mut dis, mut done) = (0u32, 0u32, 0u32, None);
    for t in 1..=100 * TICKS_PER_SECOND {
        report.tick(&mut world, &[]);
        let dump = t % 5 == 0;
        if dump {
            let _ = writeln!(out, "t {t}");
        }
        let mut moving = 0;
        for v in of(&world, &all) {
            moving += usize::from(v.moving);
            dis += u32::from(v.disorder > 0);
            if dump {
                let _ = write!(
                    out,
                    "r {} {} {:.2} {:.2} {:.0} {} {} {} {} {}",
                    v.handle.index,
                    u8::from(b.contains(&v.handle)),
                    v.position.x.raw() as f32 / 65536.0,
                    v.position.y.raw() as f32 / 65536.0,
                    f32::from(v.facing.0) * 360.0 / 65536.0,
                    v.files,
                    v.models,
                    v.disorder,
                    u8::from(v.engaged),
                    u8::from(v.moving)
                );
            }
            for p in world.men_at(v.handle) {
                let (x, y) = (p.x.raw() as f32 / 65536.0, p.y.raw() as f32 / 65536.0);
                men_ticks += 1;
                let over = x > RIVER.start as f32 && x < RIVER.end as f32;
                wet += u32::from(over && !(y >= ROW as f32 && y <= (ROW + wide) as f32));
                if dump {
                    let _ = write!(out, " {x:.2},{y:.2}");
                }
            }
            if dump {
                out.push('\n');
            }
        }
        if moving == 0 && !foes {
            done = Some(t);
            break;
        }
    }
    std::fs::create_dir_all("/tmp/march").unwrap();
    std::fs::write(
        format!(
            "/tmp/march/{}{name}.txt",
            std::env::var("TAG").unwrap_or_default()
        ),
        out,
    )
    .unwrap();
    report.metric(
        name,
        format!(
            "done {}  off-deck men {:.1}%  disorder {:.1} rs  lost {}",
            seconds(done),
            100.0 * wet as f32 / men_ticks as f32,
            dis as f32 / TICKS_PER_SECOND as f32,
            start - soldiers(&world, &all)
        ),
    );
}
