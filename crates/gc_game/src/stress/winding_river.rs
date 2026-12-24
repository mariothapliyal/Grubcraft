//! Rivers that wander (docs/27-living-land.md, "Rivers that wander"): on
//! grown land of each wildness, unique all over, eight regiments march
//! from one start to the other, whatever loops the rivers make between.
//! They go round or by the fords, all arrive, and none may stand in deep
//! water.

use gc_fixed::{Fx, FxVec2};
use gc_map::grown::Fairness;
use gc_map::wilds::Wildness;
use gc_map::{Map, Pos, grown};
use gc_sim::nav::{BLOCKED, FORD};
use gc_sim::scenario::NORTH;
use gc_sim::{Capacities, MatchSetup, World};

use super::arena::{centre, march, of, spawn};
use super::{Report, Scenario};
use crate::headless::Real;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "winding-river",
    about: "8 regiments march from start to start over rivers that double back, on grown land of each wildness",
    budget_ms: 60_000,
    run,
};

const TILES: u32 = 256;
/// A seed for each wildness, each with fords on the way between the starts.
const SEEDS: [u64; 3] = [7, 7, 7];
const LIMIT_SECONDS: u32 = 400;

fn run(real: &Real, report: &mut Report) {
    for (wildness, seed) in Wildness::ALL.into_iter().zip(SEEDS) {
        let def = grown::describe(TILES as i32, seed, wildness, Fairness::Measured, 2);
        cross(real, report, &Map::from_def(&def), wildness.name());
    }
}

/// March the army over `map` from its first start to the one furthest off.
fn cross(real: &Real, report: &mut Report, map: &Map, name: &str) {
    let nav = map.sim_nav_costs();
    let side = nav.len().isqrt() as i32;
    let per = side / TILES as i32;
    let cost = |p: FxVec2| {
        let cell = |v: Fx| ((v * per).floor_int()).clamp(0, side - 1);
        nav[(cell(p.y) * side + cell(p.x)) as usize]
    };
    let mut world = World::new(&MatchSetup {
        seed: 7,
        capacities: Capacities { regiments: 32 },
        units: &real.units,
        map_tiles: map.tiles,
        nav: &nav,
        teams: &[0, 1],
        ground: map.ground(),
        champions: false,
        sky: gc_sim::Sky::STILL,
        generals: false,
    });
    let starts = map.starts();
    let from = starts[0];
    let far = |p: &&Pos| (p.0 - from.0).pow(2) + (p.1 - from.1).pow(2);
    let to = *starts.iter().max_by_key(far).expect("a map has starts");
    // Two ranks of four in the clearing, and the same at the other end.
    let place =
        |at: Pos, i: usize| centre(at.0 - 9 + 6 * (i as i32 % 4), at.1 - 3 + 6 * (i as i32 / 4));
    let [yari, katana, yumi] = real.ember_line();
    let units = [yari, katana, yumi, yari, katana, yumi, yari, katana];
    let start: Vec<_> = (0..8).map(|i| (units[i], place(from, i))).collect();
    let army = spawn(&mut world, 0, &start, NORTH);
    let goals: Vec<_> = (0..8).map(|i| place(to, i)).collect();
    let (mut waded, mut in_deep) = (vec![false; army.len()], 0u32);
    let walked = march(
        real,
        &mut world,
        report,
        &army,
        &goals,
        LIMIT_SECONDS,
        |_, w| {
            for v in of(w, &army) {
                let i = army.iter().position(|&r| r == v.handle).unwrap();
                waded[i] |= cost(v.position) == FORD;
                in_deep += u32::from(cost(v.position) == BLOCKED && w.terrain().wet(v.position));
            }
        },
    );
    walked.report(report, 50);
    let wading = waded.iter().filter(|&&w| w).count();
    report.metric(
        format!("{name}: regiments that waded a ford"),
        format!("{wading}/8"),
    );
    report.check(format!("{name}: a ford lay on the way"), wading > 0);
    report.check(
        format!("{name}: no regiment stood in deep water"),
        in_deep == 0,
    );
}
