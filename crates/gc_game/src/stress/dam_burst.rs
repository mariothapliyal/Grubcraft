//! A full dam breaks while a column stands on its walkway, a
//! regiment wades a ford 40 tiles below it, and a bridge 70 tiles below
//! has been hurt (docs/39-water-engine.md, section 10, "Destruction
//! burst"). The break is a catastrophic burst told at once: the troops on
//! the fallen tile wash up on a bank, the column behind goes round, the
//! wader is swept down the river, the hurt bridge takes strain, and the
//! fords the reservoir drowned come open again.

use gc_fixed::FxVec2;
use gc_sim::events::Event;
use gc_sim::rivers::Band;
use gc_sim::{Command, StructureHandle, TICKS_PER_SECOND, World};

use super::arena::{
    Arena, EAST, Real, SOUTH, centre, grid, in_water, move_to, of, order, put_up, raise_dam, spawn,
    timber_bridge, until_ticks,
};
use super::{Report, Scenario, seconds};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "dam-burst",
    about: "a full dam breaks: a catastrophic burst, a column washed up and rerouted, a wader swept, the bridge below strained",
    budget_ms: 1_500,
    run,
};

const TILES: u32 = 128;
const SECOND: u32 = TICKS_PER_SECOND;
const SEED: u64 = 5;
const STORES: u32 = 1_000;
/// The river runs south in columns 46 to 49. A ford above the dam is in
/// its reach band, so the reservoir drowns it; a ford 40 tiles below the
/// dam's walkway (row 56) takes the wader; a bridge 70 tiles below spans
/// columns 43 to 52 on rows 124 to 126.
const RIVER: core::ops::Range<i32> = 46..50;
const FORD_ABOVE: core::ops::Range<i32> = 50..54;
const FORD_BELOW: core::ops::Range<i32> = 96..100;
const SPAN: core::ops::RangeInclusive<i32> = 43..=52;
const DAM_ROW: i32 = 56;
const BRIDGE_ROWS: core::ops::Range<i32> = 124..127;
const KEEP: (i32, i32) = (20, 10);
const BUILDER: (i32, i32) = (40, 57);
/// The tile the archers break: the middle of the walkway's centre row.
const BREAK: (i32, i32) = (47, 57);
/// The bridge tile worn down before the break, to under 75% of its hit
/// points (the strain line).
const BRIDGE_HIT: (i32, i32) = (46, 125);
const BRIDGE_WORN: u32 = 70;
/// Where the wader stands in the ford below.
const WADER: (i32, i32) = (48, 98);
/// The column on the walkway: over the tile that breaks, and either side.
const HEAD: [(i32, i32); 3] = [(45, 57), (47, 57), (49, 57)];
/// The rest of the column, on the west bank, walking across.
const BEHIND_AT: (i32, i32) = (30, 55);
const BEHIND: usize = 4;
/// Where the column goes: each regiment its own spot on the far bank.
const FAR_BANK: (i32, i32) = (60, 57);
/// A regiment within this many tiles of its spot has arrived, not stalled.
const ARRIVED_TILES: i32 = 2;
/// What is watched after the break.
const AFTER_SECONDS: u32 = 120;
/// How long a regiment behind the gap may stand still, and how long the
/// drowned fords above may take to open again.
const REROUTE_SECONDS: u32 = 10;
const REOPEN_SECONDS: u32 = 90;

fn run(real: &Real, report: &mut Report) {
    let mut arena = Arena::new(TILES);
    arena.river(RIVER, 0..TILES as i32);
    arena.ford(RIVER, FORD_ABOVE);
    arena.ford(RIVER, FORD_BELOW);
    arena.flowing(SOUTH);
    let mut world = arena.world(real, SEED, STORES);
    put_up(&mut world, 0, &[(real.building("Castle Keep"), KEEP, 0)]);
    let [yari, katana, yumi] = real.ember_line();

    // The bridge below, its tile worn under 75% by an archer on the bank
    // (set up, untimed).
    let bridge = timber_bridge(real, &mut world, SPAN, BRIDGE_ROWS);
    let hit = bridge
        .iter()
        .find(|b| b.0 == BRIDGE_HIT)
        .expect("the bridge tile")
        .1;
    let wearer = spawn(&mut world, 1, &[(yumi, centre(41, BRIDGE_HIT.1))], EAST)[0];
    order_ok(
        &mut world,
        1,
        Command::AttackStructure {
            regiment: wearer,
            structure: hit,
        },
    );
    until_ticks(&mut world, 300, |w| {
        tile_hp(w, hit).is_some_and(|(hp, max)| hp * 100 / max.max(1) < BRIDGE_WORN)
    });
    order_ok(&mut world, 1, Command::RemoveRegiment { regiment: wearer });
    let hit_before = tile_hp(&world, hit).expect("standing").0;
    report.metric("bridge tile, hit points before the break", hit_before);

    // The dam, laid and filled (set up, untimed).
    let full = raise_dam(real, &mut world, SPAN, DAM_ROW, BUILDER);
    report.metric("reservoir full at", seconds(full));

    // The column on the walkway, the column behind it, the wader and the
    // archers (set up, untimed).
    let head = spawn(
        &mut world,
        0,
        &[
            (yari, centre(HEAD[0].0, HEAD[0].1)),
            (katana, centre(HEAD[1].0, HEAD[1].1)),
            (yumi, centre(HEAD[2].0, HEAD[2].1)),
        ],
        EAST,
    );
    let behind_at: Vec<_> = (0..BEHIND)
        .map(|i| (yari, grid(BEHIND_AT, 2, (3, 3), i)))
        .collect();
    let behind = spawn(&mut world, 0, &behind_at, EAST);
    let wader = spawn(&mut world, 0, &[(katana, centre(WADER.0, WADER.1))], EAST)[0];
    let broke_tile = tile_at(&world, BREAK).expect("a tile over the river").0;
    let wader_from = of(&world, &[wader]).next().expect("the wader").position;

    // The break is taken away (archers would need minutes to wear 900 hit
    // points down), with the column behind setting off across, in the same
    // tick. The burst is watched for a second after the tile falls.
    let mut orders = vec![order(
        0,
        Command::RemoveStructure {
            structure: broke_tile,
        },
    )];
    let goals: Vec<FxVec2> = (0..BEHIND).map(|i| grid(FAR_BANK, 2, (3, 3), i)).collect();
    orders.extend(behind.iter().zip(&goals).map(|(&r, &g)| move_to(0, r, g)));
    report.tick(&mut world, &orders);
    let broke = world.tick_count();
    assert!(tile_at(&world, BREAK).is_none(), "the tile is gone");
    let mut told = burst_told(&world).map(|band| (broke, band));
    for _ in 0..SECOND {
        report.tick(&mut world, &[]);
        if told.is_none() {
            told = burst_told(&world).map(|band| (world.tick_count(), band));
        }
    }
    report.metric("tile broke at", seconds(Some(broke)));
    report.metric(
        "burst told at",
        match told {
            Some((t, band)) => format!("{} ({band:?})", seconds(Some(t))),
            None => "never".into(),
        },
    );

    // What happens after the break: the column behind, the wader, the fords
    // above, and the bridge below, each watched tick by tick.
    let on_tile_before = of(&world, &head)
        .nth(1)
        .map(|v| v.handle)
        .expect("the regiment on the fallen tile");
    let mut still = vec![0u32; behind.len()];
    let mut longest_still = vec![0u32; behind.len()];
    let mut swept = None;
    let mut reopened = None;
    let mut bridge_gone = None;
    let mut bridge_low = tile_hp(&world, hit).map_or(0, |(hp, _)| hp);
    for _ in 0..AFTER_SECONDS * SECOND {
        report.tick(&mut world, &[]);
        let now = world.tick_count();
        if swept.is_none() && (world.events().iter()).any(|e| matches!(e, Event::SweptAway { .. }))
        {
            swept = Some(now);
        }
        if reopened.is_none() && !world.flood().rivers().shuts(47, FORD_ABOVE.start + 1) {
            reopened = Some(now);
        }
        let bridge_now = tile_hp(&world, hit).map_or(0, |(hp, _)| hp);
        bridge_low = bridge_low.min(bridge_now);
        if bridge_now == 0 && bridge_gone.is_none() {
            bridge_gone = Some(now);
        }
        for (k, &r) in behind.iter().enumerate() {
            match of(&world, &[r]).next() {
                // Standing still short of the river, not over it at the far
                // bank among the others. (Once the flood has the bridge
                // below too there is no way over here, its fords' banks being
                // sheer: those still short of it wait as near as they can
                // get.)
                Some(v)
                    if !v.moving
                        && bridge_gone.is_none()
                        && !near(v.position, goals[k])
                        && v.position.x.floor_int() < RIVER.start =>
                {
                    still[k] += 1;
                    longest_still[k] = longest_still[k].max(still[k]);
                }
                Some(_) => still[k] = 0,
                None => {}
            }
        }
    }

    // Where the regiment on the fallen tile ended up, and the wader.
    let on_bank = of(&world, &[on_tile_before])
        .next()
        .is_some_and(|v| !in_water(&arena, &world, v.position));
    let wader_now = of(&world, &[wader]).next().map(|v| v.position);
    let wader_moved = wader_now.is_none_or(|p| (p.y - wader_from.y).floor_int() >= 5);
    let reopen_after = reopened.map(|at| at - broke);
    let bridge_hurt = bridge_low < hit_before;

    report.metric(
        "the wader swept at",
        swept.map_or("never".into(), |t| seconds(Some(t))),
    );
    report.metric(
        "fords above open again, after the break",
        reopen_after.map_or("never".into(), |t| seconds(Some(t))),
    );
    report.metric(
        "longest still behind the gap",
        seconds(longest_still.iter().copied().max()),
    );
    report.metric("bridge below gone at", seconds(bridge_gone));
    report.metric(
        "bridge tile hit points, before / lowest after",
        format!("{hit_before} / {bridge_low}"),
    );
    report.check(
        "a catastrophic burst, told within a second of the tile falling",
        matches!(told, Some((t, Some(Band::Catastrophic))) if t <= broke + SECOND),
    );
    report.check(
        "the troops on the fallen tile wash up out of the water",
        on_bank,
    );
    report.check(
        format!("the column behind goes on its way round within {REROUTE_SECONDS} s"),
        longest_still.iter().all(|&t| t <= REROUTE_SECONDS * SECOND),
    );
    report.check(
        "the wader in the ford below is swept (a sweep, or downstream)",
        swept.is_some() || wader_moved,
    );
    report.check(
        "the bridge below takes strain (its hurt tile loses hit points)",
        bridge_hurt,
    );
    report.check(
        format!("the fords the reservoir drowned open within {REOPEN_SECONDS} s"),
        reopen_after.is_some_and(|t| t <= REOPEN_SECONDS * SECOND),
    );
}

/// Whether `p` is within [`ARRIVED_TILES`] of `goal`, on both axes.
fn near(p: FxVec2, goal: FxVec2) -> bool {
    (p.x.floor_int() - goal.x.floor_int()).abs() <= ARRIVED_TILES
        && (p.y.floor_int() - goal.y.floor_int()).abs() <= ARRIVED_TILES
}

/// The handle of the structure on tile `at`, and its hit points, if any.
fn tile_at(w: &World, at: (i32, i32)) -> Option<(StructureHandle, u32)> {
    (w.structures()?.iter())
        .find(|v| v.tile == at)
        .map(|v| (v.handle, v.hp))
}

/// Hit points of structure `h` and its maximum, if it stands.
fn tile_hp(w: &World, h: StructureHandle) -> Option<(u32, u32)> {
    w.structures()?.get(h).map(|v| (v.hp, v.max_hp))
}

/// The band of the dam burst told this tick, if one was (`Some(None)`
/// for a burst with no front).
fn burst_told(w: &World) -> Option<Option<Band>> {
    w.events().iter().find_map(|e| match e {
        Event::DamBurst { band, .. } => Some(*band),
        _ => None,
    })
}

/// Give `command` as `player` in a tick of its own (setting up, untimed).
fn order_ok(world: &mut World, player: u8, command: Command) {
    let applied = world.tick(&[order(player, command)]).commands_applied;
    assert_eq!(applied, 1, "the order is given");
}
