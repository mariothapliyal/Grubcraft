//! Two Warlords play 15 minutes of Conquest on grown land with a river by
//! both starts, on several seeds, under a heavy squall every minute from
//! the third that sends floods
//! down it (docs/39-water-engine.md, section 5, stage 5): the minds hold
//! their waves short of fords a crest will cut, keep their rally points
//! off a floodplain a big flood is coming down on, and put debris in above
//! each other's bridges. It checks they use the river and that the floods
//! catch few of them in the fords, over all the matches (a squall floods
//! the river only some of the time, and only some floods meet an army on
//! its way over, so one match alone can miss them all).

use std::collections::BTreeSet;

use gc_ai::Difficulty;
use gc_sim::rivers::Band;
use gc_sim::sky::{Spell, Weather, WeatherKind};
use gc_sim::{RegimentHandle, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::Tempo;

use super::{Report, Scenario};
use crate::conquest;
use crate::headless::{Headless, Real};
use crate::river_ai::{GROWN, SIDES};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "river-match",
    about: "two Warlords play 15 minutes on a river map under squalls, using the floods and the river",
    budget_ms: 45_000,
    run,
};

const SECOND: u32 = TICKS_PER_SECOND;
const MINUTES: u32 = 15;
/// Seeds of grown land at the smallest Conquest size with a river near
/// both starts, those where armies meet the floods at fords: on most they
/// don't. Of seeds 1 to 60 a Warlord used the river in 6 matches before
/// siege weapons were toughened and in 9 after, and in these three both
/// times. (5, 9 and 11 hung on one line in one match, which was gone after.)
const SEEDS: [u64; 3] = [20, 33, 38];
/// The most regiments the floods may sweep out of the fords, in all the
/// matches.
const SWEPT_MOST: usize = 2;

const SQUALL: Weather = Weather {
    kind: WeatherKind::Rain,
    strength: 255,
    cloud: 255,
    wind: (0, 0),
};

/// How many squalls, and the minute of the first; one a minute.
const STORMS: usize = 12;
const FIRST_STORM: u32 = 3;

/// Fair, with a squall of 10 s every minute from the third.
const SQUALLS: &[Spell] = &{
    let mut s = [Spell {
        at: 0,
        weather: Weather::FAIR,
    }; 1 + 2 * STORMS];
    let mut k = 0;
    while k < STORMS {
        let at = (FIRST_STORM + k as u32) * 60 * SECOND;
        s[1 + 2 * k] = Spell {
            at,
            weather: SQUALL,
        };
        s[2 + 2 * k] = Spell {
            at: at + 10 * SECOND,
            weather: Weather::FAIR,
        };
        k += 1;
    }
    s
};

/// What a mind does with the river, by a line its journal writes.
const DEEDS: [(&str, &str); 6] = [
    (
        "holding waves short of a ford",
        "Holding the wave short of the ford",
    ),
    (
        "waiting for a crest to pass",
        "waiting for the crest to pass",
    ),
    ("off the floodplain", "Off the floodplain"),
    ("debris into the river", "into the river"),
    (
        "crossing on the falling water",
        "crossing on the falling water",
    ),
    ("burning a lost jam", "burning it free"),
];

/// What one match came to.
#[derive(Default)]
struct Tally {
    /// Journal lines for each of [`DEEDS`].
    deeds: [usize; DEEDS.len()],
    floods: u32,
    swept: usize,
}

fn run(real: &Real, report: &mut Report) {
    let mut all = Tally::default();
    for seed in SEEDS {
        let one = play(real, report, seed);
        for (a, n) in all.deeds.iter_mut().zip(one.deeds) {
            *a += n;
        }
        all.floods += one.floods;
        all.swept += one.swept;
    }
    for ((name, _), n) in DEEDS.iter().zip(all.deeds) {
        report.metric(format!("journal lines: {name}"), n);
    }
    let used: usize = all.deeds.iter().sum();
    report.metric("floods of Flood band or more", all.floods);
    report.metric("regiments swept out of the fords", all.swept);
    report.check("the squalls send floods down the river", all.floods > 0);
    report.check("the Warlords use the river", used > 0);
    report.check(
        format!("the floods sweep no more than {SWEPT_MOST} regiments out of the fords"),
        all.swept <= SWEPT_MOST,
    );
}

/// One match on `seed`.
fn play(real: &Real, report: &mut Report, seed: u64) -> Tally {
    let game = Headless::new(real, conquest::make_map(GROWN, 0, seed), &SIDES, seed);
    let plan = game.plan(Tempo::Swift, Victories::BOTH);
    let setup = gc_sim::MatchSetup {
        sky: gc_sim::Sky {
            spells: SQUALLS,
            ..gc_sim::Sky::STILL
        },
        ..game.setup()
    };
    let mut world = World::new(&setup);
    assert!(world.conquest(&plan.setup()), "the Conquest setup refused");
    game.open(&mut world, |w, orders| report.tick(w, orders));
    let mut minds = game.minds();
    for p in 0..SIDES.len() {
        minds.add(game.mind(p, Difficulty::Warlord, 3, None));
    }
    let mut said: BTreeSet<(u8, u32, String)> = BTreeSet::new();
    let mut floods = 0u32;
    let mut was_running = false;
    let mut swept: Vec<RegimentHandle> = Vec::new();
    let mut cmds = Vec::new();
    while world.verdict().is_none() && world.tick_count() < MINUTES * 60 * SECOND {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        report.tick(&mut world, &cmds);
        if !world.tick_count().is_multiple_of(SECOND) {
            continue;
        }
        let rivers = world.flood().rivers();
        let running = rivers.fronts().any(|f| f.band() >= Band::Flood);
        floods += u32::from(running && !was_running);
        was_running = running;
        for r in world.regiments.iter() {
            if world.swept(r.handle) && !swept.contains(&r.handle) {
                swept.push(r.handle);
            }
        }
        for m in minds.iter() {
            for e in m.journal().entries() {
                said.insert((m.party(), e.tick, e.text.clone()));
            }
        }
    }
    let count = |what: &str| said.iter().filter(|s| s.2.contains(what)).count();
    report.metric(
        format!("seed {seed}: played"),
        super::clock(Some(world.tick_count())),
    );
    Tally {
        deeds: DEEDS.map(|(_, line)| count(line)),
        floods,
        swept: swept.len(),
    }
}
