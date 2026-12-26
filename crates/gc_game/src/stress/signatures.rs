//! The troops' abilities that work by themselves (`gc_sim::tricks`,
//! docs/17-unit-rosters.md), in real use on the real game data.
//!
//! - **Fear.** An Oni-Bound among two Yari regiments: the panel says why
//!   they waver, as it does after the shout of Katana Samurai.
//! - **The shout.** Katana Samurai marched into Crossbow Auditors shout once, as
//!   the two lines meet.
//! - **Rockets.** Two Ember Rocket Carts behind their own Yari line shoot
//!   at an enemy line on it: the bursts take more of the enemy than of
//!   their own.
//! - **Repossession.** Debt Collectors tear a Farmstead down and are paid
//!   half its price.
//! - **Healers.** A cut-up Chitin Guard rests by a Reclaimer and is whole
//!   again; one out of its reach is not.
//! - **Digging in.** Chitin Guard and Shellbacks left standing dig in, and
//!   are out again as they march.
//! - **The dead.** On the ground of a fight a Reclaimer is paid for the
//!   corpses, and a Mausoleum Engine with an enemy near raises Bound Dead.
//! - **The pulse and the leap.** Harmonic Walkers throw a line back and lay
//!   it open as they meet it; Glass Striders leap the last tiles into a
//!   charge; what a Broodmother Bulk's sacs land on finds Spawnlings there.
//! - **Computer players use them.** Two Generals of the Brood, then two of
//!   the Choir, on Ribcage Pass: a healer is trained once there is an army,
//!   and kept by its regiments and out of melee.

use gc_ai::Difficulty;
use gc_data::Faction::{self, Brood, CarrionConcord, Choir, EmberClans};
use gc_fixed::Fx;
use gc_sim::events::Event;
use gc_sim::tricks::{MENDING, TUNING, Trick};
use gc_sim::{Command, PlayerId, RegimentHandle, TICKS_PER_SECOND, Victories, World, morale};
use gc_ui::lobby::Tempo;

use super::arena::{Arena, EAST, Real, WEST, centre, hp, move_to, order, put_up, spawn};
use super::{Report, Scenario};
use crate::conquest;
use crate::headless::Headless;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "signatures",
    about: "the abilities troops use by themselves: fear, the shout, bursting rockets, repossession, healers, and two Generals that use theirs",
    budget_ms: 30_000,
    run,
};

const TILES: u32 = 96;
const SECOND: u32 = TICKS_PER_SECOND;
/// How long the two Generals play.
const MATCH_MINUTES: u32 = 14;
/// A healer this near one of its side's fighters is with them, tiles.
const WITH_THEM: i32 = 14;
/// And one this near a building of its side is at home, tiles each way.
const HOME: Fx = Fx::from_int(24);

fn run(real: &Real, report: &mut Report) {
    fear(real, report);
    shout(real, report);
    rockets(real, report);
    repossession(real, report);
    healers(real, report);
    dig_in(real, report);
    the_dead(real, report);
    pulse(real, report);
    leap(real, report);
    sacs(real, report);
    computer_players(real, report, Brood);
    computer_players(real, report, Choir);
}

fn arena(real: &Real, seed: u64) -> World {
    let factions = [Some(EmberClans), Some(CarrionConcord)];
    Arena::new(TILES).world_for(real, seed, 3000, &factions, &[])
}

fn attack(p: PlayerId, regiment: RegimentHandle, target: RegimentHandle) -> gc_sim::PlayerCommand {
    order(p, Command::Attack { regiment, target })
}

fn fear(real: &Real, report: &mut Report) {
    let yari = real.unit("Yari Ashigaru");
    // The morale of two Yari regiments ten seconds into a fight with
    // `foe`, and whether it says they are terrified.
    let mut against = |foe: &str| {
        let mut world = arena(real, 61);
        let line = spawn(
            &mut world,
            0,
            &[(yari, centre(40, 44)), (yari, centre(40, 54))],
            EAST,
        );
        let foe = spawn(&mut world, 1, &[(real.unit(foe), centre(48, 49))], WEST)[0];
        report.tick(
            &mut world,
            &[attack(0, line[0], foe), attack(0, line[1], foe)],
        );
        let mut told = false;
        for _ in 0..15 * SECOND {
            report.tick(&mut world, &[]);
            told |= (line.iter().filter_map(|&h| world.regiments.feedback(h)))
                .any(|f| f.why & morale::WHY_TERROR != 0);
        }
        let nerve: u32 = (line.iter().filter_map(|&h| world.regiments.get(h)))
            .map(|r| u32::from(r.morale_points))
            .sum();
        (nerve, told)
    };
    let (oni, told) = against("Oni-Bound");
    let (katana, plain) = against("Katana Samurai");
    report.metric(
        "morale of two Yari after 15 s: the Oni-Bound, Katana Samurai",
        format!("{oni} {katana}"),
    );
    report.check(
        "the panel says the Oni-Bound, and the samurai's shout, terrify them",
        told && plain,
    );
}

fn shout(real: &Real, report: &mut Report) {
    let mut world = arena(real, 62);
    let katana = spawn(
        &mut world,
        0,
        &[(real.unit("Katana Samurai"), centre(20, 48))],
        EAST,
    )[0];
    let pikes = spawn(
        &mut world,
        1,
        &[(real.unit("Crossbow Auditors"), centre(60, 48))],
        WEST,
    )[0];
    report.tick(&mut world, &[attack(0, katana, pikes)]);
    let mut shouts = Vec::new();
    let mut met = None;
    for t in 0..40 * SECOND {
        report.tick(&mut world, &[]);
        let cried = |e: &Event| matches!(*e, Event::Tricked { regiment, trick: Trick::Kiai } if regiment == katana);
        if world.events().iter().any(cried) {
            shouts.push(t);
        }
        if met.is_none() && world.regiments.get(katana).is_some_and(|r| r.engaged) {
            met = Some(t);
        }
    }
    report.metric("shouts at, met at, ticks", format!("{shouts:?} {met:?}"));
    report.check(
        "the samurai shout once, within a second of meeting them",
        shouts.len() == 1 && met.is_some_and(|m| shouts[0].abs_diff(m) <= SECOND),
    );
}

fn rockets(real: &Real, report: &mut Report) {
    // What is left of a Yari line and of the Bone Pikes that walk onto it,
    // in percent after 45 s, with `carts` behind the line; and the carts.
    let mut line = |carts: usize| {
        let mut world = arena(real, 63);
        let [yari, _, _] = real.ember_line();
        let ours = [(yari, centre(44, 42)), (yari, centre(44, 54))];
        let ours = spawn(&mut world, 0, &ours, EAST);
        let cart = real.unit("Ember Rocket Cart");
        let behind = [(cart, centre(24, 42)), (cart, centre(24, 54))];
        let behind = spawn(&mut world, 0, &behind[..carts], EAST);
        let pikes = real.unit("Bone Pikes");
        let theirs = [(pikes, centre(62, 42)), (pikes, centre(62, 54))];
        let theirs = spawn(&mut world, 1, &theirs, WEST);
        let sum = |world: &World, side: &[RegimentHandle]| -> u32 {
            side.iter().map(|&h| hp(world, h)).sum()
        };
        let full = (sum(&world, &ours), sum(&world, &theirs));
        let orders: Vec<_> = (0..2).map(|k| attack(1, theirs[k], ours[k])).collect();
        report.tick(&mut world, &orders);
        for _ in 0..45 * SECOND {
            report.tick(&mut world, &[]);
        }
        let whole = behind.iter().all(|&h| hp(&world, h) > 0);
        (
            sum(&world, &ours) * 100 / full.0,
            sum(&world, &theirs) * 100 / full.1,
            whole,
        )
    };
    let (with, without) = (line(2), line(0));
    report.metric(
        "Yari line and Pikes left, %: with two carts, without",
        format!("{} {}, {} {}", with.0, with.1, without.0, without.1),
    );
    report.check(
        "carts behind a line win it more than their bursts cost it",
        with.2 && with.0 + without.1 > without.0 + with.1,
    );
}

fn repossession(real: &Real, report: &mut Report) {
    let mut world = arena(real, 64);
    put_up(
        &mut world,
        1,
        &[(real.building("Counting House"), (80, 80), 0)],
    );
    let farm = put_up(&mut world, 0, &[(real.building("Farmstead"), (40, 40), 0)])[0];
    let price = u32::from(real.table.stats[usize::from(real.building("Farmstead"))].cost_grub);
    let rider = spawn(
        &mut world,
        1,
        &[(real.unit("Debt Collectors"), centre(50, 41))],
        WEST,
    )[0];
    let grub = |w: &World| w.bank(1).map_or(0, |b| b.grub);
    let before = grub(&world);
    let storm = Command::AttackStructure {
        regiment: rider,
        structure: farm,
    };
    report.tick(&mut world, &[order(1, storm)]);
    let mut took = None;
    for t in 0..180 * SECOND {
        report.tick(&mut world, &[]);
        if world.structures().is_none_or(|s| s.get(farm).is_none()) {
            took = Some(t);
            break;
        }
    }
    let paid = grub(&world).saturating_sub(before);
    report.metric("a Farmstead down in, s", super::seconds(took));
    report.metric("paid, of its price", format!("{paid} of {price}"));
    report.check(
        "its breakers are paid half a Farmstead's price",
        took.is_some() && paid.abs_diff(price / 2) <= 1,
    );
}

fn healers(real: &Real, report: &mut Report) {
    let mut world = arena(real, 65);
    let guard = real.unit("Chitin Guard");
    let by = spawn(
        &mut world,
        0,
        &[(guard, centre(30, 30)), (guard, centre(30, 70))],
        EAST,
    );
    let foe = spawn(
        &mut world,
        1,
        &[
            (real.unit("Crossbow Auditors"), centre(50, 30)),
            (real.unit("Crossbow Auditors"), centre(50, 70)),
        ],
        WEST,
    );
    for _ in 0..12 * SECOND {
        report.tick(&mut world, &[]);
    }
    let gone: Vec<_> = (foe.iter())
        .map(|&regiment| order(1, Command::RemoveRegiment { regiment }))
        .collect();
    report.tick(&mut world, &gone);
    // The bolts still in the air come down.
    for _ in 0..3 * SECOND {
        report.tick(&mut world, &[]);
    }
    let healer = spawn(
        &mut world,
        0,
        &[(real.unit("Reclaimer"), centre(20, 30))],
        EAST,
    )[0];
    report.tick(&mut world, &[move_to(0, healer, centre(26, 30))]);
    let hurt: Vec<u32> = by.iter().map(|&h| hp(&world, h)).collect();
    for _ in 0..60 * SECOND {
        report.tick(&mut world, &[]);
    }
    let after: Vec<u32> = by.iter().map(|&h| hp(&world, h)).collect();
    report.metric(
        "hit points, shot up and a minute on",
        format!("{hurt:?} {after:?}"),
    );
    report.check(
        "the regiment by the Reclaimer mends, the other doesn't",
        after[0] > hurt[0] && after[1] == hurt[1],
    );
}

/// March `h` of side `p` against `foe` for up to `secs` and say when it did
/// `trick`, in ticks.
fn until(
    world: &mut World,
    report: &mut Report,
    (h, foe): (RegimentHandle, RegimentHandle),
    trick: Trick,
    secs: u32,
) -> Option<u32> {
    report.tick(world, &[attack(0, h, foe)]);
    (0..secs * SECOND).find(|_| {
        report.tick(world, &[]);
        let did = |e: &Event| matches!(*e, Event::Tricked { regiment, trick: t } if regiment == h && t == trick);
        world.events().iter().any(did)
    })
}

fn dig_in(real: &Real, report: &mut Report) {
    let mut world = arena(real, 66);
    let two = [
        (real.unit("Chitin Guard"), centre(30, 30)),
        (real.unit("Shellbacks"), centre(30, 60)),
    ];
    let two = spawn(&mut world, 0, &two, EAST);
    let dug = |w: &World| {
        let dug = |&&h: &&RegimentHandle| w.regiments.get(h).is_some_and(|r| r.dug_in);
        two.iter().filter(dug).count()
    };
    for _ in 0..5 * SECOND {
        report.tick(&mut world, &[]);
    }
    let standing = dug(&world);
    let on = [
        move_to(0, two[0], centre(50, 30)),
        move_to(0, two[1], centre(50, 60)),
    ];
    report.tick(&mut world, &on);
    for _ in 0..2 * SECOND {
        report.tick(&mut world, &[]);
    }
    let marching = dug(&world);
    report.check(
        "Chitin Guard and Shellbacks dig in where they stand, and out to march",
        standing == 2 && marching == 0,
    );
}

/// Yari wiped out by bows, who are gone then; where they fell.
fn killing_ground(real: &Real, report: &mut Report, seed: u64) -> World {
    let mut world = arena(real, seed);
    let yari = [(real.unit("Yari Ashigaru"), centre(40, 48)); 2];
    let yari = spawn(&mut world, 0, &yari, EAST);
    let bows = real.unit("Crossbow Auditors");
    let bows: Vec<_> = (0..4).map(|k| (bows, centre(54, 36 + 8 * k))).collect();
    spawn(&mut world, 1, &bows, WEST);
    let hold: Vec<_> = (yari.iter())
        .map(|&regiment| order(0, Command::Hold { regiment, on: true }))
        .collect();
    report.tick(&mut world, &hold);
    for _ in 0..90 * SECOND {
        report.tick(&mut world, &[]);
        if yari.iter().all(|&h| world.regiments.get(h).is_none()) {
            break;
        }
    }
    let gone: Vec<_> = (world.regiments.iter())
        .map(|r| {
            let regiment = r.handle;
            order(r.owner, Command::RemoveRegiment { regiment })
        })
        .collect();
    report.tick(&mut world, &gone);
    world
}

fn the_dead(real: &Real, report: &mut Report) {
    let mut world = killing_ground(real, report, 67);
    let grub = |w: &World| w.bank(1).map_or(0, |b| b.grub);
    let before = grub(&world);
    // It goes to them by itself.
    let eater = (real.unit("Reclaimer"), centre(48, 48));
    spawn(&mut world, 1, &[eater], WEST);
    for _ in 0..30 * SECOND {
        report.tick(&mut world, &[]);
    }
    let paid = grub(&world).saturating_sub(before);
    report.metric("Grub for the dead in 30 s", paid);
    report.check(
        "a Reclaimer goes to the dead and is paid for them",
        paid >= 10,
    );

    let mut world = killing_ground(real, report, 68);
    let engine = (real.unit("Mausoleum Engine"), centre(46, 48));
    let engine = spawn(&mut world, 1, &[engine], WEST)[0];
    let bound = real.unit("Bound Dead");
    let raised = |w: &World| w.regiments.iter().filter(|r| r.unit == bound).count();
    for _ in 0..5 * SECOND {
        report.tick(&mut world, &[]);
    }
    let alone = raised(&world);
    let foe = [(real.unit("Yari Ashigaru"), centre(22, 48))];
    let foe = spawn(&mut world, 0, &foe, EAST)[0];
    let hold = Command::Hold {
        regiment: foe,
        on: true,
    };
    report.tick(&mut world, &[order(0, hold)]);
    let mut at = None;
    for t in 0..20 * SECOND {
        report.tick(&mut world, &[]);
        if raised(&world) > 0 {
            at = Some(t);
            break;
        }
    }
    report.metric("the dead stand up after", super::seconds(at));
    report.check(
        "a Mausoleum Engine raises them with an enemy near, and only then",
        alone == 0 && at.is_some() && world.regiments.get(engine).is_some(),
    );
}

fn pulse(real: &Real, report: &mut Report) {
    let mut world = arena(real, 69);
    let ours = [(real.unit("Harmonic Walkers"), centre(30, 48))];
    let ours = spawn(&mut world, 0, &ours, EAST)[0];
    let foe = [(real.unit("Crossbow Auditors"), centre(46, 48))];
    let foe = spawn(&mut world, 1, &foe, WEST)[0];
    let hold = Command::Hold {
        regiment: foe,
        on: true,
    };
    report.tick(&mut world, &[order(1, hold)]);
    let x = |w: &World| w.regiments.get(foe).map_or(Fx::ZERO, |r| r.position.x);
    let before = x(&world);
    let at = until(&mut world, report, (ours, foe), Trick::SonicPulse, 40);
    let rung = world.regiments.get(foe).is_some_and(|r| r.rung);
    for _ in 0..2 * SECOND {
        report.tick(&mut world, &[]);
    }
    let thrown = x(&world) - before;
    report.metric(
        "the pulse after, and how far it threw them",
        format!(
            "{} {:.1}",
            super::seconds(at),
            crate::convert::fx_to_f32(thrown)
        ),
    );
    report.check(
        "Walkers throw the line back and leave its armour ringing",
        at.is_some() && rung && thrown > Fx::ONE,
    );
}

fn leap(real: &Real, report: &mut Report) {
    let mut world = arena(real, 70);
    let ours = [(real.unit("Glass Striders"), centre(20, 48))];
    let ours = spawn(&mut world, 0, &ours, EAST)[0];
    let foe = [(real.unit("Crossbow Auditors"), centre(50, 48))];
    let foe = spawn(&mut world, 1, &foe, WEST)[0];
    let before = hp(&world, foe);
    let at = until(&mut world, report, (ours, foe), Trick::PhaseCharge, 40);
    for _ in 0..SECOND {
        report.tick(&mut world, &[]);
    }
    let left = hp(&world, foe) * 100 / before;
    report.metric(
        "the leap after, and the foe left a second on, %",
        format!("{} {left}", super::seconds(at)),
    );
    report.check(
        "Striders leap the last tiles and hit home at once",
        at.is_some() && left < 97,
    );
}

fn sacs(real: &Real, report: &mut Report) {
    let mut world = arena(real, 71);
    let ours = [(real.unit("Broodmother Bulk"), centre(24, 48))];
    let ours = spawn(&mut world, 0, &ours, EAST)[0];
    let foe = [(real.unit("Crossbow Auditors"), centre(56, 48))];
    let foe = spawn(&mut world, 1, &foe, WEST)[0];
    let hatched = real.unit("Spawnlings");
    report.tick(&mut world, &[attack(0, ours, foe)]);
    let mut near = false;
    for _ in 0..40 * SECOND {
        report.tick(&mut world, &[]);
        let there = world.regiments.get(foe).map(|r| r.position);
        near |= world.regiments.iter().any(|r| {
            r.unit == hatched && there.is_some_and(|p| (r.position - p).length() < Fx::from_int(8))
        });
    }
    report.check("a Bulk's sacs hatch Spawnlings among the enemy", near);
}

/// What was seen of one side's healers.
#[derive(Default, Debug)]
struct Seen {
    /// The tick the first was trained.
    first: Option<u32>,
    /// Looks at one, those out in the field with no fighter of its side
    /// near, and those in melee.
    looks: u32,
    alone: u32,
    melee: u32,
}

/// Two Generals of one `faction`, so neither is run over early.
fn computer_players(real: &Real, report: &mut Report, faction: Faction) {
    let sides = [faction; 2];
    let game = Headless::new(real, conquest::make_map(0, 0, 9), &sides, 9);
    let plan = game.plan(Tempo::Standard, Victories::default());
    let mut world = game.world(&plan);
    game.open(&mut world, |w, orders| report.tick(w, orders));
    let mut minds = game.minds();
    for p in 0..2 {
        minds.add(game.mind(p, Difficulty::General, 3 + 6 * p as u32, None));
    }
    let heals = |unit: u16| {
        // (The world's own creeps come after the rosters' units.)
        (real.data.conquest_units.get(usize::from(unit)))
            .is_some_and(|u| u.stats.tricks() & (MENDING | TUNING) != 0)
    };
    let reach = Fx::from_int(WITH_THEM * WITH_THEM);
    let mut seen = [Seen::default(), Seen::default()];
    let mut cmds = Vec::new();
    for t in 0..MATCH_MINUTES * 60 * SECOND {
        minds.tick(&world, &mut cmds);
        report.tick(&mut world, &cmds);
        cmds.clear();
        if !t.is_multiple_of(SECOND) {
            continue;
        }
        for r in world.regiments.iter().filter(|r| heals(r.unit)) {
            let s = &mut seen[usize::from(r.owner)];
            s.first.get_or_insert(t);
            s.looks += 1;
            s.melee += u32::from(r.engaged);
            let with = (world.regiments.iter()).any(|f| {
                let d = f.position - r.position;
                let fights = (real.data.conquest_units.get(usize::from(f.unit)))
                    .is_some_and(|u| !u.worker());
                f.owner == r.owner
                    && fights
                    && !heals(f.unit)
                    && d.x.abs() < Fx::from_int(WITH_THEM)
                    && d.y.abs() < Fx::from_int(WITH_THEM)
                    && d.x * d.x + d.y * d.y < reach
            });
            let home = (world
                .structures()
                .into_iter()
                .flat_map(gc_sim::Structures::iter))
            .any(|b| {
                let d = b.centre() - r.position;
                b.owner == r.owner && d.x.abs() < HOME && d.y.abs() < HOME
            });
            s.alone += u32::from(!with && !home);
        }
    }
    for p in 0..2u8 {
        let realm = minds.get(p).and_then(|m| m.realm());
        report.metric(
            format!("{faction:?} General {p} at the end"),
            realm.map_or(String::new(), gc_ai::conquest::Realm::summary),
        );
    }
    for s in &seen {
        report.metric(
            format!("{faction:?}: first healer, share alone in the field and in melee, %"),
            format!(
                "{} {} {}",
                super::seconds(s.first),
                s.alone * 100 / s.looks.max(1),
                s.melee * 100 / s.looks.max(1)
            ),
        );
    }
    let sum = |f: fn(&Seen) -> u32| seen.iter().map(f).sum::<u32>();
    let (looks, alone, melee) = (sum(|s| s.looks), sum(|s| s.alone), sum(|s| s.melee));
    report.check(format!("a {faction:?} General trains a healer"), looks > 0);
    report.check(
        format!("{faction:?} Generals keep healers by their armies or bases and out of melee"),
        looks > 0 && alone * 100 <= looks * 20 && melee * 100 <= looks * 10,
    );
}
