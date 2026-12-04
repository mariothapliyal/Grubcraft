//! A sally gone wrong (docs/48, "Gates"): the defenders' archers out in
//! front of their gate are caught by horse and foot and rout back through
//! it. The gate, on Auto, opens for them and carries their pursuers in; the
//! defender then locks it, and no more get through.

use gc_sim::gates::GateMode;
use gc_sim::structures::GATE;

use gc_sim::structures::StructureHandle;
use gc_sim::{Command, MoraleState, PlayerCommand, RegimentHandle, TICKS_PER_SECOND, World};

use super::arena::{Arena, Real, SOUTH, attack_nearest, centre, gated_wall, of, order, spawn};
use super::{Report, Scenario, seconds};
use gc_sim::scenario::NORTH;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "siege-sally",
    about: "routed archers carry their pursuers in through an Auto gate; the defender then locks it",
    budget_ms: 5_000,
    run,
};

const TILES: u32 = 64;
const WALL_ROW: i32 = 30;
const GATE_X: i32 = 30;
const SECOND: u32 = TICKS_PER_SECOND;
/// How long the archers have to break and the pursuers to follow them in.
const ROUT_LIMIT: u32 = 90 * SECOND;
/// After the lock, a gate already swinging shut is given this long.
const SHUTTING: u32 = 3 * SECOND;
/// How long it is watched once locked.
const LOCKED_WATCH: u32 = 30 * SECOND;

fn run(real: &Real, report: &mut Report) {
    let mut world = Arena::new(TILES).world(real, 11, 0);
    // The defender, player 0, holds the wall; inside is north of it.
    gated_wall(real, &mut world, TILES, WALL_ROW, GATE_X);
    let gate = gate_of(&world);
    let [yari, katana, yumi] = real.ember_line();
    let horse = real.unit("Mounted Samurai");
    let mid = GATE_X + 1;
    let archers = spawn(&mut world, 0, &[(yumi, centre(mid, WALL_ROW + 5))], SOUTH);
    let pursuers = spawn(
        &mut world,
        1,
        &[
            (horse, centre(mid - 4, WALL_ROW + 16)),
            (horse, centre(mid + 4, WALL_ROW + 16)),
            (katana, centre(mid, WALL_ROW + 18)),
            (yari, centre(mid - 6, WALL_ROW + 20)),
        ],
        NORTH,
    );
    let inside = |w: &World| {
        of(w, &pursuers)
            .filter(|r| r.position.y.floor_int() < WALL_ROW)
            .count()
    };

    let mut routed = None;
    let mut carried_in = None;
    for t in 0..ROUT_LIMIT {
        let orders = pursue(&world, &pursuers, t);
        report.tick(&mut world, &orders);
        if routed.is_none() && of(&world, &archers).any(|r| r.morale == MoraleState::Routing) {
            routed = Some(t);
        }
        if inside(&world) > 0 {
            carried_in = Some(t);
            break;
        }
    }
    report.metric("archers routed", seconds(routed));
    report.metric("first pursuer through the gate", seconds(carried_in));
    report.check("the archers rout", routed.is_some());
    report.check(
        "the open gate carries pursuers in behind the rout",
        carried_in.is_some(),
    );

    // The defender locks the gate on the rest.
    let locked = report.tick(
        &mut world,
        &[order(
            0,
            Command::SetGate {
                structure: gate,
                mode: GateMode::Locked,
            },
        )],
    );
    report.check("the defender locks the gate", locked.commands_applied == 1);
    let mut at_lock = 0;
    for t in 0..SHUTTING + LOCKED_WATCH {
        let orders = pursue(&world, &pursuers, t);
        report.tick(&mut world, &orders);
        if t == SHUTTING {
            at_lock = inside(&world);
        }
    }
    let after = inside(&world);
    let shut = world
        .structures()
        .and_then(|s| s.iter().find(|v| v.handle == gate))
        .is_some_and(|v| v.gate == Some(GateMode::Locked) && !v.open);
    report.metric("pursuers inside as it shut", at_lock);
    report.metric("pursuers inside after 30 s locked", after);
    report.check("the locked gate is shut", shut);
    report.check(
        "no more pursuers get in once it is locked",
        after <= at_lock,
    );
}

/// Every 2 s the pursuers go after the nearest defender they can find.
fn pursue(world: &World, pursuers: &[RegimentHandle], t: u32) -> Vec<PlayerCommand> {
    if t.is_multiple_of(2 * SECOND) {
        attack_nearest(world, 1, pursuers, 0)
    } else {
        Vec::new()
    }
}

/// The gate in the defender's wall.
fn gate_of(world: &World) -> StructureHandle {
    let s = world.structures().expect("a Conquest world");
    let table = s.buildings();
    (s.iter())
        .find(|v| table[usize::from(v.building)].flags & GATE != 0)
        .map(|v| v.handle)
        .expect("the wall has a gate")
}
