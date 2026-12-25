//! A wall held by men (docs/26, "Holding a wall"): a storm with as many as
//! hold it fails, one with three times as many takes it; both pay for it
//! at the wall's foot; a garrison goes along to where the ladders are; and
//! a crew at the gate or the wall is stoned.

use gc_sim::scenario::NORTH;
use gc_sim::{Command, RegimentHandle, TICKS_PER_SECOND, World};

use super::arena::{Real, SOUTH, centre, hp, order, soldiers, spawn, structure_at, walled_siege};
use super::{Report, Scenario, seconds};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "held-wall",
    about: "a held stone wall stormed on ladders by as many and by three times as many, and hacked at from its foot",
    budget_ms: 12_000,
    run,
};

const SECOND: u32 = TICKS_PER_SECOND;
const WALL_Y: i32 = 60;
/// How long a storm is watched.
const STORM_SECS: u32 = 150;

fn run(real: &Real, report: &mut Report) {
    let [_, katana, yumi] = real.ember_line();
    let mixed = [(katana, 38), (katana, 54), (yumi, 46)];
    let one = [(katana, 46)];
    for (name, holders, ladders, takes) in [
        ("as many", &mixed[..], &[41, 46, 51][..], false),
        (
            "three times as many",
            &mixed[..],
            &[34, 37, 40, 43, 46, 49, 52, 55, 58][..],
            true,
        ),
        (
            "one for one, far along the wall",
            &one[..],
            &[70][..],
            false,
        ),
    ] {
        storm(real, report, name, holders, ladders, takes);
    }
    foot(real, report);
}

/// `holders` (unit, column) up on the wall, half a minute to settle.
fn held(real: &Real, holders: &[(u16, i32)]) -> (World, Vec<RegimentHandle>) {
    let mut world = walled_siege(real, 9, WALL_Y, &[]);
    let list: Vec<_> = (holders.iter())
        .map(|&(unit, x)| (unit, centre(x, WALL_Y + 6)))
        .collect();
    let men = spawn(&mut world, 1, &list, NORTH);
    let up: Vec<_> = (men.iter().zip(holders))
        .map(|(&regiment, &(_, x))| {
            let structure = structure_at(&world, (x, WALL_Y)).expect("the wall stands");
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
    for _ in 0..30 * SECOND {
        world.tick(&[]);
    }
    (world, men)
}

fn storm(
    real: &Real,
    report: &mut Report,
    name: &str,
    holders: &[(u16, i32)],
    ladders: &[i32],
    takes: bool,
) {
    let [_, katana, _] = real.ember_line();
    let (mut world, men) = held(real, holders);
    let up = men.iter().filter(|&&h| world.on_wall(h)).count();
    report.check(format!("{name}: the garrison is up"), up == men.len());
    let list: Vec<_> = (ladders.iter().enumerate())
        .map(|(k, &x)| {
            let (middle, k) = (ladders.len() as i32 / 2, k as i32);
            (katana, centre(x + (k - middle) * 4, WALL_Y - 22))
        })
        .collect();
    let foes = spawn(&mut world, 0, &list, SOUTH);
    let (ours, theirs) = (soldiers(&world, &men), soldiers(&world, &foes));
    let climb: Vec<_> = (foes.iter().zip(ladders))
        .map(|(&regiment, &x)| {
            let structure = structure_at(&world, (x, WALL_Y)).expect("the wall stands");
            order(
                0,
                Command::Climb {
                    regiment,
                    structure,
                },
            )
        })
        .collect();
    report.tick(&mut world, &climb);
    let (mut lost, mut met) = (None, false);
    for t in 0..STORM_SECS * SECOND {
        report.tick(&mut world, &[]);
        met |= (men.iter()).any(|&h| world.regiments.get(h).is_some_and(|v| v.engaged));
        if !men.iter().any(|&h| world.on_wall(h)) {
            lost = Some(t);
            break;
        }
    }
    let (left, came) = (soldiers(&world, &men), soldiers(&world, &foes));
    report.metric(format!("storm by {name}: the wall falls"), seconds(lost));
    report.metric(
        format!("storm by {name}: holders, stormers lost"),
        format!("{} of {ours}, {} of {theirs}", ours - left, theirs - came),
    );
    report.check(format!("{name}: the garrison met them"), met);
    report.check(
        format!("{name}: the wall {}", if takes { "falls" } else { "holds" }),
        lost.is_some() == takes,
    );
}

/// Swordsmen, spearmen and a ram hack at a stretch one regiment of swords
/// holds.
fn foot(real: &Real, report: &mut Report) {
    let [yari, katana, _] = real.ember_line();
    for (name, unit) in [
        ("swordsmen", katana),
        ("spearmen", yari),
        ("ram", real.unit("Battering Ram")),
    ] {
        let (mut world, _) = held(real, &[(katana, 46)]);
        let it = spawn(&mut world, 0, &[(unit, centre(46, WALL_Y - 12))], SOUTH)[0];
        let structure = structure_at(&world, (46, WALL_Y)).expect("the wall stands");
        let whole = hp(&world, it);
        report.tick(
            &mut world,
            &[order(
                0,
                Command::AttackStructure {
                    regiment: it,
                    structure,
                },
            )],
        );
        for _ in 0..60 * SECOND {
            report.tick(&mut world, &[]);
        }
        let left = hp(&world, it) * 100 / whole;
        let wall = structure_at(&world, (46, WALL_Y)).is_some();
        report.metric(
            format!("{name} a minute at a held wall"),
            format!("{left}% left, wall {}", if wall { "up" } else { "down" }),
        );
        report.check(format!("the {name} are stoned"), left < 100);
    }
}
