//! An army whose every way over a river is shut waits near the bank, and
//! carries on with the one order it was given once a way opens
//! (docs/42-armies-that-march.md, "When every way is shut"): when the flood
//! that shut the only ford falls, and when a bridge goes up over a river
//! that had none.

use gc_sim::morale::MoraleState;
use gc_sim::{RegimentHandle, TICKS_PER_SECOND, World};

use super::arena::{
    Arena, CATASTROPHIC_SEED, EAST, Real, SOUTH, grid, move_to, of, soldiers, spawn, squall,
    timber_bridge,
};
use super::{Report, Scenario, seconds};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "carry-on",
    about: "an army waits by a flooded ford, and by a river with no bridge, and carries on when it can cross",
    budget_ms: 3_000,
    run,
};

const TILES: u32 = 96;
const SECOND: u32 = TICKS_PER_SECOND;
const RIVER: core::ops::Range<i32> = 46..50;
const FORD: core::ops::Range<i32> = 45..51;
const SPAN: core::ops::RangeInclusive<i32> = 43..=52;
const REGIMENTS: usize = 12;
/// Half set off before the flood has shut the ford, half after.
const EARLY: u32 = 20 * SECOND;
const LATE: u32 = 45 * SECOND;
/// How long the river with no bridge is waited by.
const BRIDGED: u32 = 60 * SECOND;
/// How soon after a way opens all must be over and standing.
const OVER_SECONDS: u32 = 90;
/// How many may be caught in the water and run.
const RAN: usize = 2;
const LIMIT_SECONDS: u32 = 600;

fn run(real: &Real, report: &mut Report) {
    for bridge in [false, true] {
        let name = if bridge {
            "a bridge put up"
        } else {
            "a flooded ford"
        };
        let mut arena = Arena::new(TILES);
        arena.river(RIVER, 0..TILES as i32);
        if !bridge {
            arena.shelving_ford(RIVER, FORD, 2);
        }
        arena.flowing(SOUTH);
        let mut world = arena.world_under(real, CATASTROPHIC_SEED, 0, squall());
        let units = real.ember_line();
        // The early half stand further off, so the flood is there first.
        let at: Vec<_> = (0..REGIMENTS)
            .map(|i| (units[i % 3], grid((6, 36), 4, (6, 8), i)))
            .collect();
        let army = spawn(&mut world, 0, &at, EAST);
        let men = soldiers(&world, &army);
        let goals: Vec<_> = (0..REGIMENTS)
            .map(|i| grid((62, 36), 4, (6, 8), i))
            .collect();
        let shut = |w: &World| {
            if bridge {
                w.structures().is_none_or(|s| s.iter().next().is_none())
            } else {
                w.flood().rivers().shuts(RIVER.start, FORD.start + 1)
            }
        };
        let over = |w: &World, h: RegimentHandle| {
            of(w, &[h]).all(|v| v.position.x.floor_int() > RIVER.end && !v.moving)
        };
        let (mut closed, mut opened, mut done) = (bridge.then_some(0), None, None);
        let mut waited = 0;
        // Those that ran, shaken by the water, forget their orders.
        let mut ran = [false; REGIMENTS];
        for t in 1..=LIMIT_SECONDS * SECOND {
            if bridge && t == BRIDGED {
                timber_bridge(real, &mut world, SPAN, FORD.start..FORD.start + 3);
            }
            let orders: Vec<_> = (0..REGIMENTS)
                .filter(|i| t == if i % 2 == 0 { EARLY } else { LATE })
                .map(|i| move_to(0, army[i], goals[i]))
                .collect();
            report.tick(&mut world, &orders);
            let now = world.tick_count();
            for (ran, &h) in ran.iter_mut().zip(&army) {
                *ran |= of(&world, &[h]).any(|v| v.morale == MoraleState::Routing);
            }
            if shut(&world) {
                closed = closed.or(Some(now));
                let short = |v: gc_sim::RegimentView| v.position.x.floor_int() < RIVER.start;
                waited = waited.max(of(&world, &army).filter(|v| short(*v) && !v.moving).count());
            } else if closed.is_some() {
                opened = opened.or(Some(now));
            }
            if opened.is_some()
                && t > LATE
                && army
                    .iter()
                    .zip(&ran)
                    .all(|(&h, &ran)| ran || over(&world, h))
            {
                done = Some(now);
                break;
            }
        }
        let after = opened.zip(done).map(|(a, b)| b - a);
        let lost = men - soldiers(&world, &army);
        report.metric(format!("{name}: way shut at"), seconds(closed));
        report.metric(format!("{name}: way open again at"), seconds(opened));
        report.metric(format!("{name}: regiments waiting, at most"), waited);
        report.metric(
            format!("{name}: all over and standing, after it opened"),
            seconds(after),
        );
        report.metric(format!("{name}: soldiers lost"), lost);
        let ran = ran.iter().filter(|&&r| r).count();
        report.metric(format!("{name}: regiments that ran"), ran);
        report.check(
            format!("{name}: the water broke no more than {RAN}"),
            ran <= RAN,
        );
        report.check(
            format!("{name}: at least half the army had to wait"),
            waited >= REGIMENTS / 2,
        );
        report.check(
            format!("{name}: all over within {OVER_SECONDS} s of its opening, on the one order"),
            after.is_some_and(|t| t <= OVER_SECONDS * SECOND),
        );
    }
}
