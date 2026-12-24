//! Fallen standards (`gc_sim::standards`, docs/52-standards.md) and the
//! abilities troops use in a match by themselves, in real use on the real
//! game data.
//!
//! - **Home again.** Veteran Katana Samurai are wiped out; a Yari regiment
//!   takes up their standard and marches it to the Dojo, and the next Samurai
//!   trained there are veterans.
//! - **A trophy.** Crossbow Auditors carry the same standard to their Guildhall:
//!   the Concord's regiments hold out longer.
//! - **Shot off the field.** The bearer dies on the way: the standard lies
//!   where it fell and another takes it up.
//! - **Computer players use them.** Four Generals, one of each faction,
//!   play the Four Teeth: standards fall, are taken up and brought home, and
//!   a regiment is trained that starts with its rank. The Brood digest, and
//!   the Brood and the Choir dig in.

use gc_ai::Difficulty;
use gc_data::Faction::{self, CarrionConcord, EmberClans};
use gc_fixed::FxVec2;
use gc_sim::events::Event;
use gc_sim::tricks::Trick;
use gc_sim::{Command, PlayerId, RegimentHandle, TICKS_PER_SECOND, UnitId, Victories, World};
use gc_ui::lobby::Tempo;

use super::arena::{Arena, EAST, Real, WEST, centre, move_to, order, put_up, spawn};
use super::{Report, Scenario};
use crate::conquest;
use crate::headless::Headless;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "standards",
    about: "fallen standards: brought home, taken as a trophy, dropped by a dead bearer, and four Generals that fetch them and use their troops' abilities",
    budget_ms: 60_000,
    run,
};

const SECOND: u32 = TICKS_PER_SECOND;
/// The fallen regiment's rank.
const RANK: u8 = 3;
/// How long the four Generals play.
const MATCH_MINUTES: u32 = 20;

fn run(real: &Real, report: &mut Report) {
    home(real, report);
    trophy(real, report);
    dropped(real, report);
    computer_players(real, report);
}

/// The Clans in the west, the Concord in the east, each with its main
/// building and the place it trains at, and the Clans' veterans in the
/// middle, who are gone a tick later.
fn field(real: &Real, seed: u64, report: &mut Report) -> (World, UnitId) {
    let factions = [Some(EmberClans), Some(CarrionConcord)];
    let mut world = Arena::new(96).world_for(real, seed, 3000, &factions, &[]);
    for (p, main, at, x) in [
        (0, "Daimyo's Citadel", "Dojo", 8),
        (1, "Grand Bourse", "Guildhall", 80),
    ] {
        let sites = [
            (real.building(main), (x, 6), 0),
            (real.building(at), (x, 44), 0),
        ];
        put_up(&mut world, p, &sites);
    }
    let unit = real.unit("Katana Samurai");
    let copy = Command::SpawnCopy {
        unit,
        position: centre(48, 48),
        facing: EAST,
        files: 1,
        models: 1,
        rank: RANK,
        lore: Default::default(),
        level: 0,
        items: Default::default(),
    };
    // The last man of them, and the bows about to bring him down.
    let bows = real.unit("Crossbow Auditors");
    let bows = [(bows, centre(56, 42)), (bows, centre(56, 54))];
    let bows = spawn(&mut world, 1, &bows, WEST);
    report.tick(&mut world, &[order(0, copy)]);
    let last = (world.regiments.iter())
        .find(|r| r.unit == unit)
        .map(|r| r.handle)
        .expect("the veterans stand");
    let shoot = |&regiment: &RegimentHandle| {
        let target = last;
        order(1, Command::Attack { regiment, target })
    };
    let shoot: Vec<_> = bows.iter().map(shoot).collect();
    report.tick(&mut world, &shoot);
    let mut fell = None;
    for t in 0..60 * SECOND {
        report.tick(&mut world, &[]);
        let rank = world.events().iter().find_map(|e| match *e {
            Event::StandardFell { rank, .. } => Some(rank),
            _ => None,
        });
        if rank.is_some() {
            fell = rank.map(|r| (r, t));
            break;
        }
    }
    report.check(
        "the last of the veterans falls and leaves a standard of his rank",
        fell.is_some_and(|(r, _)| r == RANK),
    );
    // The bows go, so that each part has the field to itself.
    let gone = |&regiment: &RegimentHandle| order(1, Command::RemoveRegiment { regiment });
    let gone: Vec<_> = bows.iter().map(gone).collect();
    report.tick(&mut world, &gone);
    (world, unit)
}

/// March `h` along `way`, halting at each point until it stands there;
/// when the standard was taken up and when it came home, in ticks.
fn fetch(
    world: &mut World,
    report: &mut Report,
    p: PlayerId,
    h: RegimentHandle,
    way: &[FxVec2],
) -> (Option<u32>, Option<u32>) {
    let (mut taken, mut home, mut t) = (None, None, 0);
    for &to in way {
        report.tick(world, &[move_to(p, h, to)]);
        for on_the_way in 1..=70 * SECOND {
            report.tick(world, &[]);
            t += 1;
            for e in world.events() {
                match e {
                    Event::StandardTaken { .. } => taken = Some(t),
                    Event::StandardHome { .. } => home = Some(t),
                    _ => {}
                }
            }
            let there = (world.regiments.get(h)).is_some_and(|r| !r.moving);
            // (It is looked at once a second while it stands.)
            if there && on_the_way.is_multiple_of(4 * SECOND) {
                break;
            }
        }
    }
    (taken, home)
}

fn home(real: &Real, report: &mut Report) {
    let (mut world, unit) = field(real, 81, report);
    let yari = real.unit("Yari Ashigaru");
    let bearer = spawn(&mut world, 0, &[(yari, centre(36, 60))], EAST)[0];
    let way = [centre(47, 50), centre(19, 47)];
    let (taken, home) = fetch(&mut world, report, 0, bearer, &way);
    report.metric(
        "taken up and home after",
        format!("{} {}", super::seconds(taken), super::seconds(home)),
    );
    report.check(
        "a Yari regiment takes the standard up and brings it to the Dojo",
        taken.is_some() && home.is_some(),
    );
    let dojo = (world.structures().into_iter())
        .flat_map(gc_sim::Structures::iter)
        .find(|s| s.owner == 0 && s.building == real.building("Dojo"))
        .map(|s| s.handle)
        .expect("the Dojo stands");
    let train = Command::Train {
        structure: dojo,
        unit,
    };
    report.tick(&mut world, &[order(0, train), order(0, train)]);
    let mut ranks = Vec::new();
    for _ in 0..240 * SECOND {
        report.tick(&mut world, &[]);
        ranks = (world.regiments.iter())
            .filter(|r| r.unit == unit)
            .map(|r| r.rank)
            .collect();
        if ranks.len() == 2 {
            break;
        }
    }
    report.metric("ranks of the next two Samurai", format!("{ranks:?}"));
    ranks.sort_unstable();
    report.check(
        "the next Samurai trained start as veterans, the ones after not",
        ranks == [0, RANK],
    );
}

fn trophy(real: &Real, report: &mut Report) {
    let (mut world, _) = field(real, 82, report);
    let bearer = spawn(
        &mut world,
        1,
        &[(real.unit("Crossbow Auditors"), centre(60, 60))],
        WEST,
    )[0];
    let break_at = |w: &World| w.regiments.get(bearer).map_or(0, |r| r.break_at);
    let before = break_at(&world);
    let way = [centre(49, 50), centre(75, 47)];
    let (_, home) = fetch(&mut world, report, 1, bearer, &way);
    let after = break_at(&world);
    report.metric(
        "home after, the Auditors break at before and after",
        format!("{} {before} {after}", super::seconds(home)),
    );
    report.check(
        "hung in their Guildhall, it makes the Auditors hold longer",
        home.is_some() && after < before,
    );
}

fn dropped(real: &Real, report: &mut Report) {
    let (mut world, _) = field(real, 83, report);
    let yari = real.unit("Yari Ashigaru");
    let two = [(yari, centre(36, 60)), (yari, centre(20, 60))];
    let two = spawn(&mut world, 0, &two, EAST);
    let way = [centre(47, 50), centre(36, 48)];
    let (taken, _) = fetch(&mut world, report, 0, two[0], &way);
    let gone = Command::RemoveRegiment { regiment: two[0] };
    report.tick(&mut world, &[order(0, gone)]);
    for _ in 0..2 * SECOND {
        report.tick(&mut world, &[]);
    }
    let lying = (world.standards().into_iter())
        .flat_map(gc_sim::standards::Standards::iter)
        .find(|s| s.carrier.is_none())
        .map(|s| s.at);
    let near = lying.is_some_and(|at| (at - centre(36, 48)).length() < gc_fixed::Fx::from_int(4));
    let way = [lying.unwrap_or(centre(36, 48)), centre(19, 47)];
    let (again, home) = fetch(&mut world, report, 0, two[1], &way);
    report.check(
        "with its bearer gone it lies where he stood, and another brings it home",
        taken.is_some() && near && again.is_some() && home.is_some(),
    );
}

/// What was told of the standards of a match and of its troops' doings.
#[derive(Default, Debug)]
struct Told {
    fell: u32,
    own: u32,
    captured: u32,
    home: u32,
    trophies: u32,
    /// Regiments trained that started with a rank that had waited for them.
    raised: u32,
    risen: u32,
    pulses: u32,
    leaps: u32,
    /// Looks (once a second) at a regiment dug in.
    dug: u32,
}

fn computer_players(real: &Real, report: &mut Report) {
    let game = Headless::new(real, conquest::make_map(1, 0, 9), &Faction::ALL, 9);
    let plan = game.plan(Tempo::Standard, Victories::default());
    let mut world = game.world(&plan);
    game.open(&mut world, |w, orders| report.tick(w, orders));
    let mut minds = game.minds();
    for p in 0..4 {
        minds.add(game.mind(p, Difficulty::General, 3 + 6 * p as u32, None));
    }
    let mut cmds = Vec::new();
    let mut told = Told::default();
    let kept = |w: &World| {
        let all = w.standards().expect("a Conquest match");
        (0..4).map(|p| all.kept(p).count() as u32).sum::<u32>()
    };
    let mut waiting = 0u32;
    for t in 0..MATCH_MINUTES * 60 * SECOND {
        minds.tick(&world, &mut cmds);
        report.tick(&mut world, &cmds);
        cmds.clear();
        let mut came = 0;
        for e in world.events() {
            match *e {
                Event::StandardFell { .. } => told.fell += 1,
                Event::StandardTaken { owner, by, .. } if owner == by => told.own += 1,
                Event::StandardTaken { .. } => told.captured += 1,
                Event::StandardHome { owner, by, .. } if owner == by => {
                    told.home += 1;
                    came += 1;
                }
                Event::StandardHome { .. } => told.trophies += 1,
                Event::Tricked { trick, .. } => match trick {
                    Trick::Interment => told.risen += 1,
                    Trick::SonicPulse => told.pulses += 1,
                    Trick::PhaseCharge => told.leaps += 1,
                    _ => {}
                },
                _ => {}
            }
        }
        let now = kept(&world);
        told.raised += (waiting + came).saturating_sub(now);
        waiting = now;
        if t.is_multiple_of(SECOND) {
            told.dug += (world.regiments.iter()).filter(|r| r.dug_in).count() as u32;
        }
    }
    report.metric("four Generals, 20 minutes", format!("{told:?}"));
    report.check(
        "of the standards that fell, the Generals take up at least a third",
        told.fell > 0 && 3 * (told.own + told.captured) >= told.fell,
    );
    report.check(
        "one at least is brought home, its own side's or as a trophy",
        told.home + told.trophies > 0,
    );
    report.check("their troops dig in", told.dug > 0);
}
