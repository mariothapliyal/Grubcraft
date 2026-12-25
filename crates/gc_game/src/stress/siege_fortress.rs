//! The fortress builder (docs/48-siege.md, stage 6): on Conquest maps
//! without works of their own, grown land among them, every fortress size
//! at several side sizes is laid by the builder (not the plain square),
//! every defender's town is walled once it stands, every ring has its gate
//! and every wall it draws goes up. Then General computer players play a
//! Citadel out for a few minutes: the attackers take ground, bring a siege
//! train and work the walls with it.
//!
//! `FORTRESS_SWEEP=1` lays every Conquest map at more side sizes instead
//! (by hand: it takes minutes), to see which leave a town open.

use gc_data::Faction::{self, Brood, CarrionConcord, Choir, EmberClans};
use gc_sim::TICKS_PER_SECOND;
use gc_sim::structures::GATE;
use gc_ui::lobby::{CONQUEST_MAP_PLAYERS, SiegeClock, SiegeFortress};

use super::siege_match::{Must, play_sized, report_played};
use super::{Report, Scenario};
use crate::headless::Real;
use crate::siege_plan;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "siege-fortress",
    about: "Every fortress size laid on Conquest maps at several side sizes, and a Citadel played out",
    budget_ms: 90_000,
    run,
};

const SECOND: u32 = TICKS_PER_SECOND;
/// The maps: Ribcage Pass (a shipped map in a pass), grown land of each
/// kind, and a launch map.
const MAPS: [usize; 4] = [0, 6, 9, 10];
/// Attackers and defenders.
const SIDES: [(usize, usize); 3] = [(1, 1), (2, 3), (1, 3)];
/// Those of a sweep.
const SWEEP_SIDES: [(usize, usize); 6] = [(1, 1), (1, 2), (2, 1), (2, 3), (3, 3), (1, 5)];
const FACTIONS: [Faction; 6] = [EmberClans, CarrionConcord, Brood, Choir, EmberClans, Brood];
/// How long the Citadel is played.
const MATCH_MINUTES: u32 = 8;

fn run(real: &Real, report: &mut Report) {
    let sweep = std::env::var("FORTRESS_SWEEP").is_ok_and(|v| v == "1");
    let (maps, sides): (Vec<usize>, &[(usize, usize)]) = if sweep {
        ((0..CONQUEST_MAP_PLAYERS.len()).collect(), &SWEEP_SIDES)
    } else {
        (MAPS.to_vec(), &SIDES)
    };
    let (mut by_builder, mut set_out) = (0, 0);
    let mut open: Vec<String> = Vec::new();
    let mut short_gated: Vec<String> = Vec::new();
    let (mut missing, mut drawn) = (0, 0);
    let mut slowest = std::time::Duration::ZERO;
    for map in maps {
        for size in SiegeFortress::ALL {
            for &(a, d) in sides
                .iter()
                .filter(|(a, d)| a + d <= CONQUEST_MAP_PLAYERS[map])
            {
                let case = format!("map {map} {} {a}v{d}", size.name());
                let factions = &FACTIONS[..a + d];
                let (game, _, mut world, roles) =
                    siege_plan::headless_world(real, map, factions, a, 7);
                let t = std::time::Instant::now();
                let wall = siege_plan::defender_wall(&real.table, factions, &roles);
                let built = crate::fortress::fortress(&game.map, &world, &roles, size, wall);
                slowest = slowest.max(t.elapsed());
                set_out += 1;
                by_builder += usize::from(built.is_some());
                let rules = (&real.table, &real.data);
                let layout = built
                    .unwrap_or_else(|| siege_plan::layout(&game.map, &world, &roles, size, wall));
                let clock = SiegeClock::Standard;
                let Some(record) =
                    siege_plan::begin_laid(rules, &mut world, factions, &roles, &layout, clock)
                else {
                    open.push(format!("{case} (refused)"));
                    continue;
                };
                for _ in 0..3 * SECOND {
                    report.tick(&mut world, &[]);
                }
                let s = world.structures().expect("structures");
                let towns = s.towns();
                let defenders = &roles.defenders;
                if let Some(p) = defenders.iter().find(|&&p| !towns.walled(p)) {
                    open.push(format!("{case} (defender {p})"));
                }
                // A gate in each ring, and the outer ring's side gate.
                let gates = (s.iter())
                    .filter(|v| defenders.contains(&v.owner))
                    .filter(|v| s.buildings()[usize::from(v.building)].flags & GATE != 0)
                    .count();
                let rings = size as usize + 1;
                if gates < rings {
                    short_gated.push(format!("{case} ({gates} gates)"));
                }
                // Every wall tile the record draws stands.
                let mut stands = std::collections::HashSet::new();
                for v in s.iter() {
                    for dy in 0..i32::from(v.depth) {
                        for dx in 0..i32::from(v.width) {
                            stands.insert((v.tile.0 + dx, v.tile.1 + dy));
                        }
                    }
                }
                for l in &record.lines {
                    let at = |t: (i16, i16)| (i32::from(t.0), i32::from(t.1));
                    for t in gc_sim::walls::line_steps(at(l.from), at(l.to)) {
                        drawn += 1;
                        missing += usize::from(!stands.contains(&t));
                    }
                }
            }
        }
    }
    report.metric(
        "fortresses laid by the builder, of those set out",
        format!("{by_builder} of {set_out}"),
    );
    report.metric("the slowest layout", format!("{slowest:.2?}"));
    report.metric(
        "wall tiles drawn that didn't go up, of all drawn",
        format!("{missing} of {drawn}"),
    );
    report.check("the builder lays every fortress", by_builder == set_out);
    report.check(
        format!("every defender's town is walled (open: {open:?})"),
        open.is_empty(),
    );
    report.check(
        format!("every ring has a gate (short: {short_gated:?})"),
        short_gated.is_empty(),
    );
    report.check(
        "nearly every wall tile drawn goes up (99%)",
        missing * 100 <= drawn,
    );
    if sweep {
        return;
    }

    let sides = [Choir, Brood, CarrionConcord];
    let ticks = Some(MATCH_MINUTES * 60 * SECOND);
    let citadel = (6, SiegeFortress::Citadel);
    let played = play_sized(real, report, citadel, &sides, 2, ticks);
    report_played(report, "Citadel 2v1", &played, Must::ALL);
    // The first ground they take is far from the walls here.
    report.metric(
        "Citadel 2v1: buildings that train at the front",
        played.forward_works,
    );
    report.check(
        "the Citadel 2v1 attackers train by the front",
        played.forward_works > 0,
    );
}
