//! Computer players fight the five Siege story maps (docs/48), each at a
//! different split of the sides, for eight minutes: every map's works,
//! holdings and beats are laid for its count of players, the attackers
//! march out and take ground, and supply stays inside the Siege's caps.

use gc_data::Faction::{Brood, CarrionConcord, Choir, EmberClans};
use gc_sim::TICKS_PER_SECOND;
use gc_ui::lobby::{FIRST_STORY_MAP, SIEGE_STORY_MAPS};

use super::siege_match::{Must, play, report_played};
use super::{Report, Scenario};
use crate::headless::Real;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "siege-story",
    about: "Generals fight each Siege story map, each at another split of the sides, for eight minutes",
    budget_ms: 120_000,
    run,
};

/// How long each story map is played.
const MINUTES: u32 = 8;
/// The Ribwall's: its walls stand so far back that the first attackers come
/// within 30 tiles of them, and the defenders man them, at five to nine
/// minutes.
const RIBWALL_MINUTES: u32 = 14;

fn run(real: &Real, report: &mut Report) {
    // Each map at another split: 1v1, a few holding the wall against
    // three, 1v2, 2v2 and 3v3.
    let games = [
        (vec![EmberClans, CarrionConcord], 1),
        (vec![Brood, CarrionConcord, EmberClans, Choir, Brood], 3),
        (vec![CarrionConcord, EmberClans, Brood], 1),
        (vec![Choir, Brood, EmberClans, CarrionConcord], 2),
        (
            vec![EmberClans, CarrionConcord, Brood, Choir, EmberClans, Brood],
            3,
        ),
    ];
    let (mut blows, mut camps, mut manned) = (0, 0, 0);
    for (k, (factions, attackers)) in games.into_iter().enumerate() {
        let name = SIEGE_STORY_MAPS[k].trim_start_matches("The ");
        let split = format!("{attackers}v{}", factions.len() - attackers);
        let label = format!("{name} {split}");
        let minutes = match name {
            "Ribwall" => RIBWALL_MINUTES,
            _ => MINUTES,
        };
        let ticks = Some(minutes * 60 * TICKS_PER_SECOND);
        let played = play(
            real,
            report,
            FIRST_STORY_MAP + k,
            &factions,
            attackers,
            ticks,
        );
        // Whether a story map's army reaches its walls inside eight minutes
        // is the field battle's (the computer generals, docs/48 stage 5),
        // and the Crown Mesa's works stand on a mesa only ramps reach
        // (stage 3b): each map brings its siege train, and the trains work
        // the walls on the maps together. So do the defenders man them: one
        // that meets the attackers in the field may never get up in time.
        let must = Must {
            works: false,
            manned: false,
            ..Must::ALL
        };
        report_played(report, &label, &played, must);
        blows += played.engine_blows;
        camps += played.forward_halls;
        manned += u32::from(!played.up[1].is_empty());
        report.metric(format!("{label}: forward camps"), played.forward_halls);
        let verdict = played.verdict.map(|v| format!("{:?}", v.by));
        report.metric(
            format!("{label}: after {} s", played.seconds),
            verdict.unwrap_or_else(|| "undecided".into()),
        );
    }
    report.check("the story maps' siege trains work the walls", blows > 0);
    report.check(
        "defenders man their walls on at least four of the five",
        manned >= 4,
    );
    // Far from home, attackers put up a hall by the front (stage 5b).
    report.check("the attackers put up forward camps", camps > 0);
}
