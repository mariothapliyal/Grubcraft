//! Charges by weight and speed in real use (docs/05-combat.md, "Charges
//! by weight", "Real use"), on the real game data: Mounted Samurai riding
//! into the front of braced Bone Pikes and of unbraced ones, into Katana
//! Samurai from the front, the flank and the rear, into Bone Pikes locked
//! with Yari from the side, up a hill and through woods, with the
//! casualties on both sides printed; horse riding at a General's pikes on
//! the march; and two Generals bracing their spears
//! and pulling their horse out to charge again in a Conquest match.

use gc_fixed::{Angle, FxVec2};
use gc_sim::{Command, TICKS_PER_SECOND};

use super::arena::{Arena, Real, SOUTH, WEST, centre, hp, order, spawn};
use super::{Report, Scenario};
use crate::conquest;
use crate::headless::Headless;
use gc_ai::Difficulty;
use gc_data::Faction;
use gc_sim::Victories;
use gc_sim::scenario::NORTH;
use gc_ui::lobby::Tempo;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "charges",
    about: "horse into braced and unbraced pikes, front, flank and rear, uphill, through woods, a General's pikes meeting horse on the march, and Generals bracing and charging again",
    // Up to twelve Conquest matches of up to 40 minutes, most of it, at
    // about 8 s each; one or two are usually enough.
    budget_ms: 120_000,
    run,
};

const TILES: u32 = 64;
const HORSE: &str = "Mounted Samurai";
const PIKES: &str = "Bone Pikes";
const KATANA: &str = "Katana Samurai";
const YARI: &str = "Yari Ashigaru";
/// Rides of the horse at a General's pikes.
const RIDES: u32 = 24;
/// Conquest matches to look for a brace and a pull-out in.
const SEEDS: [u64; 12] = [148, 161, 124, 123, 125, 143, 149, 151, 163, 165, 140, 162];

/// What one charge did, over the 4 s after the horse met its target.
#[derive(Clone, Copy)]
struct Hit {
    /// The charge bonus it hit home with, in percent of the unit's own.
    bonus: u8,
    /// Hit points the target lost, and the horse lost.
    dealt: u32,
    taken: u32,
    /// The horse's disorder when it met them, in ticks.
    disorder: u8,
    /// How long the charge drove the target back, in ticks.
    ploughed: u8,
}

fn secs(ticks: u8) -> f32 {
    f32::from(ticks) / TICKS_PER_SECOND as f32
}

impl Hit {
    fn line(&self) -> String {
        format!(
            "{} dealt / {} taken, bonus {}, disorder {:.1} s, ploughed {:.2} s",
            self.dealt,
            self.taken,
            self.bonus,
            secs(self.disorder),
            secs(self.ploughed),
        )
    }
}

/// Where the target stands and which way it faces, and what lies on the
/// way in.
struct Field {
    /// The target and its facing.
    target: (&'static str, Angle),
    /// Whether the target braces before the horse sets off.
    braced: bool,
    /// Where the horse starts and which way it faces: 30 tiles north of
    /// the target, facing south, unless given.
    from: Option<(FxVec2, Angle)>,
    /// Ground: a hill under the target, woods on the way.
    hill: bool,
    woods: bool,
    /// Yari Ashigaru locked with the target from the north first (heavy
    /// foot, which beats spears, breaks them before the horse is there).
    locked: bool,
}

const FRONT: Field = Field {
    target: (KATANA, NORTH),
    braced: false,
    from: None,
    hill: false,
    woods: false,
    locked: false,
};

/// The target at (32, 40), the horse from `field.from`.
fn charge(real: &Real, report: &mut Report, field: Field) -> Hit {
    let mut arena = Arena::new(TILES);
    if field.hill {
        // A summit four tiles up, its sides falling over eight: climbable
        // going, half a tile a tile, the horse still on the slope when it
        // meets the target.
        arena.hill((32, 40), 1, 4, 8);
    }
    if field.woods {
        arena.woods(20..44, 24..32);
    }
    let mut world = arena.world(real, 21, 0);
    let target = spawn(
        &mut world,
        1,
        &[(real.unit(field.target.0), centre(32, 40))],
        field.target.1,
    )[0];
    let from = field.from.unwrap_or((centre(32, 10), SOUTH));
    let horse = spawn(&mut world, 0, &[(real.unit(HORSE), from.0)], from.1)[0];
    let mut orders = Vec::new();
    if field.braced {
        orders.push(order(
            1,
            Command::Brace {
                regiment: target,
                on: true,
            },
        ));
    }
    if field.locked {
        let yari = spawn(&mut world, 0, &[(real.unit(YARI), centre(32, 37))], SOUTH)[0];
        orders.push(order(
            0,
            Command::Attack {
                regiment: yari,
                target,
            },
        ));
        report.tick(&mut world, &orders);
        orders.clear();
        for _ in 0..3 * TICKS_PER_SECOND {
            report.tick(&mut world, &[]);
        }
    }
    orders.push(order(
        0,
        Command::Attack {
            regiment: horse,
            target,
        },
    ));
    report.tick(&mut world, &orders);
    let (mut theirs, mut ours) = (hp(&world, target), hp(&world, horse));
    let mut hit = None;
    for _ in 0..25 * TICKS_PER_SECOND {
        report.tick(&mut world, &[]);
        if let Some(v) = world.regiments.get(horse).filter(|v| v.engaged) {
            hit = Some((v.charge_bonus, v.disorder));
            break;
        }
        (theirs, ours) = (hp(&world, target), hp(&world, horse));
    }
    let (bonus, disorder) = hit.unwrap_or_default();
    let braced_bonus = world.regiments.get(target).map_or(0, |v| v.charge_bonus);
    let mut ploughed = 0;
    for _ in 0..4 * TICKS_PER_SECOND {
        // A tick more for every tick its men are still being run into.
        if (world.regiments.get(target)).is_some_and(|v| v.ploughed > 0) {
            ploughed += 1;
        }
        report.tick(&mut world, &[]);
    }
    Hit {
        bonus: if field.braced { braced_bonus } else { bonus },
        dealt: theirs - hp(&world, target),
        taken: ours - hp(&world, horse),
        disorder,
        ploughed,
    }
}

fn run(real: &Real, report: &mut Report) {
    let open = charge(
        real,
        report,
        Field {
            target: (PIKES, NORTH),
            ..FRONT
        },
    );
    let braced = charge(
        real,
        report,
        Field {
            target: (PIKES, NORTH),
            braced: true,
            ..FRONT
        },
    );
    report.metric(
        format!("{HORSE} into {PIKES}' front, unbraced"),
        open.line(),
    );
    report.metric("braced (bonus is the pikes')", braced.line());
    report.check(
        "braced points take the charge: the horse loses more, deals less and is disordered",
        braced.taken > open.taken && braced.dealt < open.dealt && braced.disorder > 0,
    );

    let front = charge(real, report, FRONT);
    let flank = charge(
        real,
        report,
        Field {
            from: Some((centre(62, 40), WEST)),
            ..FRONT
        },
    );
    let rear = charge(
        real,
        report,
        Field {
            from: Some((centre(32, 62), NORTH)),
            ..FRONT
        },
    );
    report.metric(format!("{HORSE} into {KATANA}, front"), front.line());
    report.metric("flank", flank.line());
    report.metric("rear", rear.line());
    report.check(
        "a charge into the flank or rear ploughs deeper than into the front",
        flank.ploughed > front.ploughed && rear.ploughed > front.ploughed,
    );

    let locked = charge(
        real,
        report,
        Field {
            target: (PIKES, NORTH),
            from: Some((centre(62, 40), WEST)),
            locked: true,
            ..FRONT
        },
    );
    report.metric(
        format!("{HORSE} into the flank of {PIKES} locked with {YARI}"),
        locked.line(),
    );
    report.check(
        "pikes locked in a fight and hit in the flank are ploughed, and cost the horse less than braced ones",
        locked.ploughed > 0 && braced.ploughed == 0 && locked.taken < braced.taken,
    );

    let uphill = charge(
        real,
        report,
        Field {
            hill: true,
            ..FRONT
        },
    );
    let woods = charge(
        real,
        report,
        Field {
            woods: true,
            ..FRONT
        },
    );
    report.metric("uphill into Katana on a hill", uphill.line());
    report.metric("through woods first", woods.line());
    report.check(
        "a charge uphill or out of woods hits home with less than one on the flat",
        uphill.bonus < front.bonus && woods.bonus < front.bonus,
    );

    let [met, set] = general_meets_horse(real, report);
    report.metric("horse that rode at a General's pikes head on", met);
    report.metric("of those, met by points set against them", set);
    report.check(
        "a General's pikes on the march nearly always meet horse with their points set",
        met >= RIDES && set * 10 >= met * 9,
    );

    // The same in whole matches, where the army is the Marshal's. A match
    // goes its own way with any change to how battles play out, and in half
    // of them neither side trains horse at all (11 of 24 did on 2026-12-25,
    // and 8 of those gave a brace), so matches are played until both have
    // been seen.
    let mut seen = [0u32; 2];
    for seed in SEEDS {
        let more = ai_match(real, report, seed);
        seen = [seen[0] + more[0], seen[1] + more[1]];
        if seen.iter().all(|&n| n > 0) {
            break;
        }
    }
    report.metric("Generals' brace orders in a Conquest match", seen[0]);
    report.metric("pull-outs to charge again", seen[1]);
    report.check(
        "two Generals in Conquest brace spears against horse and pull horse out to charge again",
        seen.iter().all(|&n| n > 0),
    );
}

/// Two Generals, Ember Clans (Mounted Samurai, Yari spears) against
/// Carrion Concord (Bone Pikes, Debt Collectors), play Conquest match
/// `seed` on Four Teeth for up to 40 minutes: how many brace orders and
/// pull-outs (fall backs) they give, stopping once both have been given.
fn ai_match(real: &Real, report: &mut Report, seed: u64) -> [u32; 2] {
    let factions = [Faction::EmberClans, Faction::CarrionConcord];
    let game = Headless::new(real, conquest::make_map(1, 0, seed), &factions, seed);
    let mut world = game.world(&game.plan(Tempo::Standard, Victories::default()));
    game.open(&mut world, |w, orders| report.tick(w, orders));
    let mut minds = game.minds();
    for p in 0..factions.len() {
        minds.add(game.mind(p, Difficulty::General, 7, None));
    }
    let mut seen = [0u32; 2];
    let mut cmds = Vec::new();
    while world.verdict().is_none() && world.tick_count() < 40 * 60 * TICKS_PER_SECOND {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        for c in &cmds {
            match c.command {
                Command::Brace { on: true, .. } => seen[0] += 1,
                Command::FallBack { .. } => seen[1] += 1,
                _ => {}
            }
        }
        report.tick(&mut world, &cmds);
        if seen.iter().all(|&n| n > 0) {
            break;
        }
    }
    report.metric(
        format!("Conquest match {seed} played"),
        super::clock(Some(world.tick_count())),
    );
    seen
}

/// Four Bone Pikes under a General march on Katana Samurai, and two
/// Mounted Samurai ride at the pikes, `RIDES` times over from other places
/// and at other moments: how many of the charges met pikes head on, and how
/// many of those met points set against them.
fn general_meets_horse(real: &Real, report: &mut Report) -> [u32; 2] {
    let mut met = [0u32; 2];
    for ride in 0..RIDES {
        let arena = Arena::new(128);
        let mut world = arena.world(real, u64::from(ride), 0);
        let (pike, horse) = (real.unit(PIKES), real.unit(HORSE));
        let line = |unit, y, n: i32| -> Vec<_> {
            (0..n)
                .map(|k| (unit, centre(64 + (2 * k + 1 - n) * 7, y)))
                .collect()
        };
        let pikes = spawn(&mut world, 1, &line(pike, 96, 4), NORTH);
        spawn(&mut world, 0, &line(real.unit(KATANA), 40, 3), SOUTH);
        let side = 8 * (ride as i32 % 4);
        let riders = spawn(
            &mut world,
            0,
            &[
                (horse, centre(48 + side, 30)),
                (horse, centre(80 - side, 30)),
            ],
            SOUTH,
        );
        let mut minds = gc_ai::Minds::new(arena.ai_terrain());
        minds.add(gc_ai::Mind::new(gc_ai::MindConfig {
            party: 1,
            difficulty: Difficulty::General,
            personality: ride as usize,
            seed: u64::from(ride),
        }));
        let sets_off = (2 + ride) * TICKS_PER_SECOND;
        let mut struck = [false; 2];
        let mut cmds = Vec::new();
        for tick in 0..60 * TICKS_PER_SECOND {
            cmds.clear();
            minds.tick(&world, &mut cmds);
            if tick >= sets_off && tick % TICKS_PER_SECOND == 0 {
                for (&h, done) in riders.iter().zip(struck) {
                    let Some(v) = world.regiments.get(h).filter(|_| !done) else {
                        continue;
                    };
                    let near = |p: &&gc_sim::RegimentHandle| {
                        world
                            .regiments
                            .get(**p)
                            .map_or(i32::MAX, |p| (p.position - v.position).length().raw())
                    };
                    if let Some(&target) = pikes.iter().min_by_key(near) {
                        cmds.push(order(
                            0,
                            Command::Attack {
                                regiment: h,
                                target,
                            },
                        ));
                    }
                }
            }
            let braced: Vec<bool> = pikes
                .iter()
                .map(|&p| world.regiments.get(p).is_some_and(|v| v.braced))
                .collect();
            report.tick(&mut world, &cmds);
            for (h, done) in riders.iter().zip(&mut struck) {
                let Some(v) = world.regiments.get(*h).filter(|v| v.engaged && !*done) else {
                    continue;
                };
                *done = true;
                // The pike it struck, if it came at that one's points.
                let hit = pikes
                    .iter()
                    .zip(&braced)
                    .filter_map(|(&p, &b)| Some((world.regiments.get(p)?, b)))
                    .min_by_key(|(p, _)| (p.position - v.position).length().raw());
                if let Some((p, b)) = hit
                    && p.facing
                        .wrapping_add(Angle::HALF)
                        .delta_to(v.facing)
                        .unsigned_abs()
                        < 0x2000
                {
                    met[0] += 1;
                    met[1] += u32::from(b);
                }
            }
        }
    }
    met
}
