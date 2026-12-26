//! Hamlets in real use (docs/47-the-reach-lives.md, stage 2), on a real
//! grown Conquest map and the real game data (its Villages, Towns and
//! Bazaar come from the map, each with its garrison).
//!
//! - **Passing through.** A column and then a line of three regiments march
//!   through the green of a hamlet that is Neutral to them: no fight, no
//!   man lost on either side, its stance unchanged.
//! - **Raided.** Three regiments attack a Village's garrison: it turns
//!   Hostile to them within two seconds, the garrison falls, the raiders
//!   hold the green and sack it (its store is theirs, and fire is kindled
//!   round it), it stands ruined for five minutes and rebuilds, still
//!   Hostile to them, and the hamlets round it are Wary. Then the same
//!   against a Town.

use gc_fixed::FxVec2;
use gc_sim::events::Event;
use gc_sim::hamlets::{HamletKind, HamletView, RUIN_SECS, SACK_SECS, burn_ring};
use gc_sim::relations::Stance;
use gc_sim::{Command, PlayerCommand, TICKS_PER_SECOND, World};

use super::arena;
use super::camps::{beside, tiles, world};
use super::{Report, Scenario, seconds};
use crate::headless::Real;
use gc_ui::lobby::MapSize;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "hamlets",
    about: "three regiments raid a Village and then a Town, a column and a line march through a hamlet's green",
    budget_ms: 20_000,
    run,
};

/// Raiders in each raid.
const RAIDERS: usize = 3;
/// How long a raid is followed at most (the garrison's fight, the sack,
/// the ruin and the rebuilding).
const RAID_SECS: u32 = 420;
/// Each march is followed this long.
const MARCH_SECS: u32 = 90;
/// How near a camp's creeps may be to passers-by without waking.
const CAMP_TILES: f32 = 24.0;
const SECOND: u32 = TICKS_PER_SECOND;
/// Fire near a sacked hamlet: within this many tiles of its middle.
const BURN_TILES: f32 = 10.0;

fn run(real: &Real, report: &mut Report) {
    passing(real, report);
    raids(real, report);
}

/// The number of the first hamlet on the map of `kind`, not `skip`.
fn find(world: &World, kind: HamletKind, skip: Option<usize>) -> Option<usize> {
    (world.hamlets().enumerate())
        .find(|&(k, h)| h.kind == kind && Some(k) != skip)
        .map(|(k, _)| k)
}

/// The offset `dy` tiles south of `p`.
fn below(p: FxVec2, dy: i32) -> FxVec2 {
    p + FxVec2::from_ints(0, dy)
}

/// A column and then a line of three regiments march through the green of
/// a hamlet (a Town if the map has one), with no fight and no man lost.
fn passing(real: &Real, report: &mut Report) {
    let mut world = world(real, MapSize::Medium.conquest_tiles());
    // One whose road east, where the column starts, passes no creeps' camp.
    let quiet = |h: &HamletView| {
        (0..=5).all(|k| {
            let road = h.at + FxVec2::from_ints(10 * k, 0);
            world.camps().all(|c| tiles(c.at - road) >= CAMP_TILES)
        })
    };
    let Some(k) = (world.hamlets().enumerate())
        .filter(|(_, h)| quiet(h))
        .min_by_key(|(_, h)| h.kind != HamletKind::Town)
        .map(|(k, _)| k)
    else {
        report.check("the map has a hamlet to march through", false);
        return;
    };
    let h = world.hamlets().nth(k).unwrap();
    let (Some(g), Some(east)) = (h.garrison, beside(&world, h.at, 30, 0)) else {
        report.check("open ground either side of the hamlet", false);
        return;
    };
    let line = real.ember_line();
    let garrison_men = world.regiments.get(g).map_or(0, |v| v.models);

    // The column: one behind another along the road, through the green.
    let spots: Vec<_> = (0..RAIDERS)
        .filter_map(|n| beside(&world, h.at, 30 + 6 * n as i32, 2).map(|p| (line[n % 3], p)))
        .collect();
    let column = arena::spawn(&mut world, 0, &spots, arena::EAST);
    let column_men = arena::soldiers(&world, &column);
    let orders: Vec<_> = column
        .iter()
        .enumerate()
        .map(|(n, &r)| {
            let to = beside(&world, h.at, 30 + 6 * n as i32, 0).unwrap_or(east);
            arena::move_to(0, r, to)
        })
        .collect();
    report.tick(&mut world, &orders);
    let mut stance_changed = false;
    for _ in 0..MARCH_SECS * SECOND {
        report.tick(&mut world, &[]);
        stance_changed |= (world.events().iter())
            .any(|e| matches!(e, Event::HamletStance { hamlet, .. } if usize::from(*hamlet) == k));
    }
    let through = column
        .iter()
        .all(|&r| (world.regiments.get(r)).is_some_and(|v| tiles(v.position - h.at) >= 25.0));
    let column_left = arena::soldiers(&world, &column);
    report.metric(
        "column through the green: men lost",
        format!("{} of {column_men}", column_men - column_left),
    );
    report.check("the column marches through", through);
    report.check(
        "the column loses no man, and the garrison none",
        column_left == column_men && world.regiments.get(g).map_or(0, |v| v.models) == garrison_men,
    );
    report.check(
        "the hamlet's stance does not change",
        !stance_changed && world.hamlet_opinion(k, 0).unwrap().stance == Stance::Neutral,
    );

    // The line: abreast across the road, back through the same green.
    // Each regiment's place found on open ground, 6 tiles apart.
    let abreast: Vec<_> = [-6, 0, 6]
        .into_iter()
        .filter_map(|dy| beside(&world, below(h.at, dy), 30, 2))
        .collect();
    let line_spots: Vec<_> = (abreast.iter().enumerate())
        .map(|(n, &p)| (line[n % 3], p))
        .collect();
    let row = arena::spawn(&mut world, 0, &line_spots, arena::EAST);
    let row_men = arena::soldiers(&world, &row);
    let orders: Vec<_> = row
        .iter()
        .enumerate()
        .map(|(n, &r)| {
            let to = beside(&world, below(h.at, 6 * n as i32 - 6), 30, 0).unwrap_or(east);
            arena::move_to(0, r, to)
        })
        .collect();
    report.tick(&mut world, &orders);
    for _ in 0..MARCH_SECS * SECOND {
        report.tick(&mut world, &[]);
    }
    let row_left = arena::soldiers(&world, &row);
    report.metric(
        "line through the green: men lost",
        format!("{} of {row_men}", row_men - row_left),
    );
    report.check(
        "the line marches through without a fight",
        row_left == row_men && world.regiments.get(g).map_or(0, |v| v.models) == garrison_men,
    );
}

/// Three regiments of player 0's attack hamlet `k`'s garrison, hold its
/// green and sack it; the hamlet is followed through its ruin and its
/// rebuilding. Returns whether it was sacked.
fn raid(real: &Real, report: &mut Report, world: &mut World, k: usize, name: &str) -> bool {
    let Some(h) = world.hamlets().nth(k) else {
        return false;
    };
    let Some(garrison) = h.garrison else {
        return false;
    };
    let line = real.ember_line();
    let spots: Vec<_> = (0..RAIDERS)
        .filter_map(|n| beside(world, h.at, 14 + 6 * n as i32, 2).map(|p| (line[n % 3], p)))
        .collect();
    let raiders = arena::spawn(world, 0, &spots, arena::EAST);
    // Fire catches only where something grows on the cottage ring (counted
    // before the sack burns it).
    let burnable = burnable_ring(world, h.at);
    let men_before = arena::soldiers(world, &raiders);
    let grub_before = world.bank(0).map_or(0, |b| b.grub);
    let attack: Vec<PlayerCommand> = raiders
        .iter()
        .map(|&r| {
            arena::order(
                0,
                Command::Attack {
                    regiment: r,
                    target: garrison,
                },
            )
        })
        .collect();
    // A hill or trees may hide the garrison from where they start: they
    // march on the green until one of them sees it, and attack then.
    let mut orders: Vec<PlayerCommand> = (raiders.iter())
        .map(|&r| arena::move_to(0, r, h.at))
        .collect();
    let mut attacked = None;

    let (mut hostile, mut fell, mut sacked, mut raised, mut ruined) =
        (None, None, None, None, None);
    let mut others_wary = None;
    let mut on_green = None;
    let (mut burnt, mut loot) = (0u32, (0, 0));
    for t in 0..RAID_SECS * SECOND {
        if attacked.is_none() && world.sees(0, garrison) {
            attacked = Some(t);
            orders.clone_from(&attack);
        }
        report.tick(world, &orders);
        orders.clear();
        for e in world.events() {
            match *e {
                Event::HamletStance {
                    hamlet,
                    player: 0,
                    stance: Stance::Hostile,
                } if usize::from(hamlet) == k => {
                    hostile.get_or_insert(t);
                }
                Event::HamletSacked {
                    hamlet,
                    grub,
                    marrow,
                    ..
                } if usize::from(hamlet) == k => {
                    sacked.get_or_insert(t);
                    loot = (grub, marrow);
                }
                Event::HamletRaised { hamlet, .. } if usize::from(hamlet) == k => {
                    raised.get_or_insert(t);
                }
                Event::Kindled { x, y } if tiles(FxVec2::from_ints(x, y) - h.at) <= BURN_TILES => {
                    burnt += 1;
                }
                _ => {}
            }
        }
        let down = (world.regiments.get(garrison)).is_none_or(|g| g.morale.broken());
        if fell.is_none() && down {
            fell = Some(t);
            // The guard is down or running: the raiders stand on the green
            // to sack it (rather than chase it off).
            orders.extend(raiders.iter().map(|&r| arena::move_to(0, r, h.at)));
        }
        let sack_reach = gc_fixed::Fx::from_int(gc_sim::hamlets::SACK_TILES);
        if fell.is_some() && on_green.is_none() {
            let back = (raiders.iter())
                .filter_map(|&r| world.regiments.position(r))
                .any(|p| (p - h.at).length() <= sack_reach);
            if back {
                on_green = Some(t);
            }
        }
        if ruined.is_none() && world.hamlets().nth(k).is_some_and(|v| v.ruined) {
            ruined = Some(t);
        }
        if hostile.is_some() && others_wary.is_none() {
            // Settled in the same second: every other hamlet Wary (or
            // Hostile already, from an earlier raid).
            others_wary = Some((world.hamlets().enumerate()).filter(|&(j, _)| j != k).all(
                |(j, _)| {
                    matches!(
                        world.hamlet_opinion(j, 0).unwrap().stance,
                        Stance::Wary | Stance::Hostile
                    )
                },
            ));
        }
        if raised.is_some() {
            break;
        }
    }

    let hostile_ok = hostile
        .zip(attacked)
        .is_some_and(|(t, from)| t <= from + 2 * SECOND + 2);
    // From the first raider back on the green after the guard is down.
    let sacked_ok =
        sacked.is_some_and(|t| on_green.is_some_and(|f| t <= f + (SACK_SECS + 5) * SECOND));
    let (grub, marrow) = h.kind.store();
    let bank = world.bank(0).map_or(0, |b| b.grub);
    let rebuilt_after = sacked.zip(raised).map(|(s, r)| r - s);
    report.metric(
        format!("{name}: garrison seen and attacked after"),
        seconds(attacked),
    );
    report.metric(
        format!("{name}: Hostile to the raiders after"),
        seconds(hostile),
    );
    report.metric(
        format!("{name}: garrison fell or broke after"),
        seconds(fell),
    );
    report.metric(format!("{name}: sacked after"), seconds(sacked));
    report.metric(
        format!("{name}: loot, Grub and Marrow"),
        format!("{} and {}", loot.0, loot.1),
    );
    report.metric(
        format!("{name}: fires kindled within {BURN_TILES} tiles"),
        burnt,
    );
    report.metric(format!("{name}: ruined from the sack"), seconds(ruined));
    report.metric(
        format!("{name}: rebuilt after the sack"),
        seconds(rebuilt_after),
    );
    report.metric(
        format!("{name}: raiders' men lost"),
        format!(
            "{} of {men_before}",
            men_before - arena::soldiers(world, &raiders)
        ),
    );
    report.check(
        format!("{name}: Hostile to the raiders within two seconds of the attack"),
        hostile_ok,
    );
    report.check(
        format!("{name}: the garrison falls or breaks"),
        fell.is_some(),
    );
    report.check(
        format!("{name}: sacked soon after the garrison falls or breaks"),
        sacked_ok,
    );
    report.check(
        format!("{name}: the store is taken ({grub} Grub, {marrow} Marrow)"),
        loot == (grub, marrow),
    );
    report.check(
        format!("{name}: the raiders' Grub bank grows by the loot"),
        sacked.is_some() && bank >= grub_before + loot.0,
    );
    report.metric(format!("{name}: tiles on its ring that can burn"), burnable);
    report.check(
        format!("{name}: fire is kindled round it where anything grows"),
        burnt > 0 || burnable == 0,
    );
    report.check(
        format!("{name}: it stands ruined for the ruin's length, then rebuilds"),
        ruined.is_some()
            && rebuilt_after.is_some_and(|d| d.abs_diff(RUIN_SECS * SECOND) <= 2 * SECOND),
    );
    report.check(
        format!("{name}: the hamlets round it are Wary of the raiders"),
        others_wary == Some(true),
    );
    report.check(
        format!("{name}: it is Hostile to the raiders still"),
        world.hamlet_opinion(k, 0).unwrap().stance == Stance::Hostile,
    );
    sacked.is_some()
}

/// The tiles of the ring round `at` that a sack burns where something
/// grows.
fn burnable_ring(world: &World, at: FxVec2) -> usize {
    let terrain = world.terrain();
    (burn_ring(at))
        .filter(|&(x, y)| gc_sim::fire::burn_ticks(terrain.growth(x, y)) > 0)
        .count()
}

fn raids(real: &Real, report: &mut Report) {
    let mut world = world(real, MapSize::Medium.conquest_tiles());
    let (Some(v), Some(t)) = (
        find(&world, HamletKind::Village, None),
        find(&world, HamletKind::Town, None),
    ) else {
        report.check("the map has a Village and a Town", false);
        return;
    };
    let village = raid(real, report, &mut world, v, "Village");
    let town = raid(real, report, &mut world, t, "Town");
    report.check("the Village and the Town are both sacked", village && town);
}
