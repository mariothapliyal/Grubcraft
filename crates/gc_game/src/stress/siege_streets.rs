//! A breach and the streets behind it (docs/48, stage 5): on The Gullet
//! the defender's Old Wall has lost its gate and towers, and computer
//! Generals fight it out, two attackers against one defender. The attackers
//! come through and take the wall's ground; the defenders fall back from it
//! in good order to their inner acts rather than dying in the breach, and
//! fight for the last objective if the attackers get onto it.

use gc_ai::Difficulty;
use gc_ai::conquest::kit::Kit;
use gc_data::Faction::{Brood, CarrionConcord, EmberClans};
use gc_fixed::FxVec2;
use gc_sim::structures::{GATE, Role};
use gc_sim::{Command, PlayerCommand, PlayerId, TICKS_PER_SECOND, World};
use gc_ui::lobby::FIRST_STORY_MAP;

use super::arena::{Real, order};
use super::{Report, Scenario};
use crate::siege_plan;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "siege-streets",
    about: "Generals fight through a breach in the Gullet's Old Wall; the defenders fall back to the last objective",
    budget_ms: 60_000,
    run,
};

const SECOND: u32 = TICKS_PER_SECOND;
/// How long it is played.
const MINUTES: u32 = 12;
const ATTACKERS: [PlayerId; 2] = [0, 1];
const DEFENDER: PlayerId = 2;
/// How near the Old Wall's ground the defender's gate and towers stand
/// that it pulls down, in tiles.
const BREACH_REACH: f32 = 24.0;
/// How long after the wall's ground falls the defenders have to be back
/// from it.
const FALL_BACK: u32 = 90 * SECOND;
/// Once the attackers stand on the last objective, the defenders have this
/// long to turn for it; from then on, at some moment, most of their
/// standing fighters have to be this near it, in tiles (the attackers'
/// crowd on it keeps a few regiments off its middle).
const TURN_BACK: u32 = 20 * SECOND;
const COME_BACK: f32 = 24.0;

fn run(real: &Real, report: &mut Report) {
    let (game, mut world, roles) = siege_plan::headless(
        real,
        FIRST_STORY_MAP,
        &[EmberClans, Brood, CarrionConcord],
        2,
        11,
    );
    assert_eq!(roles.attackers, ATTACKERS);
    let holdings = world.holdings().to_vec();
    let wall_k = (holdings.iter())
        .position(|h| h.act == 2)
        .expect("The Gullet has its Old Wall's ground");
    let wall_at = v2(holdings[wall_k].at);
    let last = (holdings.iter())
        .position(|h| h.last)
        .expect("The Gullet has a last objective");
    let inner: Vec<_> = (holdings.iter())
        .filter(|h| h.act == 3)
        .map(|h| v2(h.at))
        .collect();
    breach(&mut world, report, wall_at);
    let kit = crate::conquest_ai::kit(&real.data, &real.table, &game.map, CarrionConcord);

    let mut minds = game.minds();
    for p in 0..=DEFENDER {
        minds.add(game.mind(usize::from(p), Difficulty::General, 0, None));
    }
    let mut fell = None;
    let mut back = None;
    // When the attackers first stood on the last objective, and the most of
    // the defender's standing fighters near it at once after, in percent.
    let mut last_lost = None;
    let mut last_near = None;
    let mut cmds = Vec::new();
    while world.verdict().is_none() && world.battle_ticks() < MINUTES * 60 * SECOND {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        report.tick(&mut world, &cmds);
        let now = world.battle_ticks();
        let h = &world.holdings()[wall_k];
        if fell.is_none() && h.holder.is_some_and(|p| ATTACKERS.contains(&p)) {
            fell = Some(now);
        }
        let l = &world.holdings()[last];
        if last_lost.is_none() && l.holder.is_some_and(|p| ATTACKERS.contains(&p)) {
            last_lost = Some(now);
        }
        if last_lost.is_some_and(|t| now >= t + TURN_BACK) && now.is_multiple_of(SECOND) {
            let at = v2(l.at);
            let (mut near, mut all) = (0, 0);
            for p in fighters(&world, &kit, true) {
                all += 1;
                near += usize::from(p.distance(at) <= COME_BACK);
            }
            last_near = last_near.max((near * 100usize).checked_div(all));
        }
        if let Some(t) = fell
            && back.is_none()
            && now.is_multiple_of(SECOND)
            && now <= t + FALL_BACK
        {
            // Back from the breach: the defenders' fighters nearer their
            // inner acts than the wall's ground, most of them.
            let (near_inner, all) = defenders_back(&world, &kit, wall_at, &inner);
            if all > 0 && near_inner * 3 >= all * 2 {
                back = Some(now);
            }
        }
    }
    report.metric(
        "the attackers take the Old Wall's ground",
        super::seconds(fell),
    );
    report.metric("the defenders back from the breach", super::seconds(back));
    report.metric(
        "the attackers onto the last objective",
        super::seconds(last_lost),
    );
    if let Some(last_near) = last_near {
        report.metric(
            "the most of the defenders back at it at once",
            format!("{last_near}%"),
        );
    }
    report.metric(
        "verdict",
        format!(
            "{:?} after {} s",
            world.verdict().map(|v| v.by),
            world.battle_ticks() / SECOND
        ),
    );
    report.check(
        "the attackers come through the breach and take the wall's ground",
        fell.is_some(),
    );
    report.check(
        "the defenders fall back from the breach to their inner acts",
        back.is_some(),
    );
    report.check(
        "the defenders come back at the last objective if the attackers take it",
        last_near.is_none_or(|n| n > 50),
    );
}

/// The defender pulls down its gate and the towers by the Old Wall's
/// ground at `wall`: the breach the scenario starts from.
fn breach(world: &mut World, report: &mut Report, wall: glam::Vec2) {
    let pull: Vec<PlayerCommand> = world.structures().map_or(Vec::new(), |s| {
        let table = s.buildings();
        (s.iter())
            .filter(|v| v.owner == DEFENDER)
            .filter(|v| {
                let b = &table[usize::from(v.building)];
                b.flags & GATE != 0 || b.role == Role::Defence
            })
            .filter(|v| v2(v.centre()).distance(wall) <= BREACH_REACH)
            .map(|v| {
                order(
                    DEFENDER,
                    Command::RemoveStructure {
                        structure: v.handle,
                    },
                )
            })
            .collect()
    });
    report.metric("gate and towers pulled down by the Old Wall", pull.len());
    let applied = report.tick(world, &pull).commands_applied as usize;
    report.check(
        "the Old Wall is breached",
        applied == pull.len() && applied >= 2,
    );
}

/// Of the defenders' fighters, how many stand nearer one of `inner` than
/// `wall`, and how many there are.
fn defenders_back(
    world: &World,
    kit: &Kit,
    wall: glam::Vec2,
    inner: &[glam::Vec2],
) -> (usize, usize) {
    let mut near = 0;
    let mut all = 0;
    for p in fighters(world, kit, false) {
        all += 1;
        let to_inner = inner.iter().map(|i| i.distance(p)).fold(f32::MAX, f32::min);
        if to_inner < p.distance(wall) {
            near += 1;
        }
    }
    (near, all)
}

/// Where the defender's fighting regiments are (no worker, caravan or
/// healer), only those `standing` (not broken) or all.
fn fighters(world: &World, kit: &Kit, standing: bool) -> impl Iterator<Item = glam::Vec2> {
    (world.regiments.iter())
        .filter(|r| r.owner == DEFENDER && r.models > 0 && kit.is_fighter(r.unit))
        .filter(move |r| !standing || !r.morale.broken())
        .map(|r| v2(r.position))
}

fn v2(p: FxVec2) -> glam::Vec2 {
    glam::Vec2::new(crate::fx_to_f32(p.x), crate::fx_to_f32(p.y))
}
