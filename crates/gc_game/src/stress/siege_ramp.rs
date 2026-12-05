//! A siege ramp up the Crown Mesa (docs/48, "The siege kit"): on the real
//! map, laid for a Siege of the Ember Clans and the Brood against the
//! Carrion Concord, every ramp site starts shut. Four regiments of Ember
//! Hands build an Earth Ramp up the west site's cliff, once the towers
//! that reach its foot are pulled down (four single Hands do not live
//! under a tower's bolts: covering builders is the attackers' army's
//! work). Then four Brood foot regiments in column and a Broodmother Bulk
//! (the widest walking monster) go up it to the rim: a ramp is anyone's
//! to climb once it stands. Last, on the map afresh, a computer attacker
//! whose army starts at the east site's foot lays a ramp at a site its
//! army holds and builds it.

use gc_data::Faction::{Brood, CarrionConcord, EmberClans};
use gc_fixed::{Fx, FxVec2};
use gc_sim::ramps::RampSetup;
use gc_sim::scenario::NORTH;
use gc_sim::{Command, PlayerCommand, PlayerId, RegimentHandle, TICKS_PER_SECOND, World};
use gc_ui::lobby::FIRST_STORY_MAP;

use super::arena::{Real, order, spawn};
use super::{Report, Scenario, seconds};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "siege-ramp",
    about: "four regiments of Hands build an earth ramp up the Crown Mesa; an ally's four foot regiments in column and a Broodmother Bulk go up it; a computer attacker holding a ramp site's foot builds one",
    budget_ms: 20_000,
    run,
};

const SECOND: u32 = TICKS_PER_SECOND;
/// The Ember Clans build the ramp; their ally the Brood climbs it.
const ATTACKER: PlayerId = 0;
const ALLY: PlayerId = 1;
const DEFENDER: PlayerId = 2;
/// The Crown Mesa among the Siege maps.
const CROWN_MESA: usize = FIRST_STORY_MAP + 2;
/// Builders: docs/48's table wants a 6-tile cliff ramped in 2 to 4
/// minutes.
const BUILDERS: usize = 4;
const BUILD_LIMIT_SECS: u32 = 300;
const CLIMB_LIMIT_SECS: u32 = 120;
/// The climbing column: four foot regiments, three abreast.
const COLUMN: usize = 4;
const COLUMN_FILES: u16 = 3;
/// How long the computer has to lay and build a ramp, its workers walking
/// from its camp.
const AI_LIMIT_SECS: u32 = 480;

fn run(real: &Real, report: &mut Report) {
    by_hand(real, report);
    by_the_computer(real, report);
}

/// The Crown Mesa laid for the Siege, without the opening orders, so the
/// defenders' army stays home.
fn crown_mesa(real: &Real) -> (crate::headless::Headless<'_>, World) {
    let (game, _, world, roles) = crate::siege_plan::headless_setup(
        real,
        CROWN_MESA,
        &[EmberClans, Brood, CarrionConcord],
        2,
        11,
    );
    assert_eq!(roles.attackers, [ATTACKER, ALLY]);
    (game, world)
}

/// Pull down the defenders' towers that reach `foot` (four single Hands
/// do not live under their bolts).
fn pull_towers(world: &mut World, report: &mut Report, foot: FxVec2) {
    let reach = |w: &World| -> Vec<gc_sim::structures::StructureHandle> {
        let Some(s) = w.structures() else {
            return Vec::new();
        };
        (s.iter())
            .filter(|v| v.owner == DEFENDER)
            .filter(|v| {
                s.buildings()[usize::from(v.building)]
                    .attack
                    .is_some_and(|a| {
                        let at = FxVec2::from_ints(v.tile.0, v.tile.1);
                        (at - foot).length() < a.range + Fx::from_int(12)
                    })
            })
            .map(|v| v.handle)
            .collect()
    };
    let pull: Vec<PlayerCommand> = (reach(world).into_iter())
        .map(|structure| order(DEFENDER, Command::RemoveStructure { structure }))
        .collect();
    report.metric("towers pulled down by a ramp's foot", pull.len());
    report.tick(world, &pull);
    report.check("no tower reaches the ramp's foot", reach(world).is_empty());
}

/// Whether `site`'s ground is shut, halfway up it.
fn shut(world: &World, site: &RampSetup) -> bool {
    let (f, t) = (site.foot_point(), site.top_point());
    !(world.nav()).walkable(ATTACKER, FxVec2::new((f.x + t.x) / 2, (f.y + t.y) / 2))
}

/// `tiles` behind `site`'s foot, away from its top.
fn behind(site: &RampSetup, tiles: i32) -> FxVec2 {
    let (foot, top) = (site.foot_point(), site.top_point());
    let up = top - foot;
    foot - up.normalized() * Fx::from_int(tiles)
}

/// The ramp tiles of building `ramp` standing, and how many are finished.
fn ramp_tiles(world: &World, ramp: u16) -> (usize, usize) {
    (world.structures().into_iter())
        .flat_map(gc_sim::structures::Structures::iter)
        .filter(|v| v.building == ramp)
        .fold((0, 0), |(n, done), v| {
            (n + 1, done + usize::from(v.finished()))
        })
}

/// A computer attacker (a General) whose army of four foot regiments
/// starts at the east ramp site's foot lays a ramp at a site its army
/// holds and builds it with its workers from its camp. Only the attacker
/// plays.
fn by_the_computer(real: &Real, report: &mut Report) {
    let (game, mut world) = crown_mesa(real);
    let Some(&east) = world.ramp_sites().get(1) else {
        return;
    };
    pull_towers(&mut world, report, east.foot_point());
    let spear = real.unit("Yari Ashigaru");
    let army: Vec<(u16, FxVec2)> = (0..4)
        .map(|k| (spear, behind(&east, 8) + FxVec2::from_ints(0, 4 * k - 6)))
        .collect();
    spawn(&mut world, ATTACKER, &army, NORTH);
    let mut minds = game.minds();
    minds.add(game.mind(usize::from(ATTACKER), gc_ai::Difficulty::General, 0, None));
    let ramp = real.building("Earth Ramp");
    let whole = east.tiles().len();
    let (mut laid, mut built) = (None, None);
    let mut cmds = Vec::new();
    for t in 1..=AI_LIMIT_SECS * SECOND {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        report.tick(&mut world, &cmds);
        if t % SECOND != 0 {
            continue;
        }
        let (n, done) = ramp_tiles(&world, ramp);
        if laid.is_none() && n == whole {
            laid = Some(t);
        }
        if done == whole {
            built = Some(t);
            break;
        }
    }
    report.metric("seconds until the computer lays its ramp", seconds(laid));
    report.metric("seconds until the computer's ramp is built", seconds(built));
    report.check(
        "a computer attacker holding a ramp site's foot lays a ramp",
        laid.is_some(),
    );
    report.check("and builds it", built.is_some());
    // Where its army stood when it laid it: the army marches on as the
    // Marshal sends it.
    let sites = world.ramp_sites().to_vec();
    let (n, _) = ramp_tiles(&world, ramp);
    report.check(
        "the ground of the site it built on opens, and only there",
        sites.iter().filter(|s| !shut(&world, s)).count() == 1 && n == whole,
    );
}

/// Hands build a ramp up the west site by hand, and a column and the
/// widest monster go up it.
fn by_hand(real: &Real, report: &mut Report) {
    let (_, mut world) = crown_mesa(real);
    let sites = world.ramp_sites().to_vec();
    report.check(
        "the Crown Mesa's three ramp sites are laid",
        sites.len() == 3,
    );
    report.check(
        "every ramp site starts shut",
        sites.iter().all(|s| shut(&world, s)),
    );
    let Some(&west) = sites.first() else {
        return;
    };
    // Hands at the foot, archers on the rim above.
    let foot = west.foot_point();
    let back = |p: FxVec2, tiles: i32| FxVec2::new(p.x - Fx::from_int(tiles), p.y);
    let hands = real.unit("Hands");
    let builders = spawn(
        &mut world,
        ATTACKER,
        &(0..BUILDERS as i32)
            .map(|k| (hands, back(foot, 3) + FxVec2::from_ints(0, 2 * k - 3)))
            .collect::<Vec<_>>(),
        NORTH,
    );
    pull_towers(&mut world, report, foot);
    let top = west.top_point();
    let ramp = real.building("Earth Ramp");
    let (fx, fy) = west.foot;
    let (tx, ty) = west.top;
    let drawn = report.tick(
        &mut world,
        &[order(
            ATTACKER,
            Command::BuildWall {
                regiment: Some(builders[0]),
                building: ramp,
                from: (fx, fy),
                to: (tx, ty),
            },
        )],
    );
    report.check("the Hands draw the ramp", drawn.commands_applied == 1);
    let tiles: Vec<gc_sim::structures::StructureHandle> = (world.structures().into_iter())
        .flat_map(gc_sim::structures::Structures::iter)
        .filter(|v| v.building == ramp)
        .map(|v| v.handle)
        .collect();
    report.metric("ramp tiles", tiles.len());
    report.check("the ramp is laid whole", tiles.len() == west.tiles().len());
    // The others help build it.
    let help: Vec<PlayerCommand> = (builders.iter().skip(1))
        .filter_map(|&r| {
            Some(order(
                ATTACKER,
                Command::Construct {
                    regiment: r,
                    structure: *tiles.first()?,
                },
            ))
        })
        .collect();
    report.tick(&mut world, &help);
    let finished = |w: &World| {
        (w.structures().into_iter())
            .flat_map(gc_sim::structures::Structures::iter)
            .filter(|v| v.building == ramp)
            .all(|v| v.finished())
    };
    let mut built = None;
    for t in 1..=BUILD_LIMIT_SECS * SECOND {
        report.tick(&mut world, &[]);
        if finished(&world) {
            built = Some(t);
            break;
        }
    }
    let left = builders.iter().filter(|&&b| alive(&world, b)).count();
    report.metric("seconds to build the ramp", seconds(built));
    report.metric("Hands regiments left", format!("{left} of {BUILDERS}"));
    report.check("the ramp is built up the cliff", built.is_some());
    report.check(
        "in 2 to 4 minutes",
        built.is_some_and(|t| (60 * SECOND..=4 * 60 * SECOND).contains(&t)),
    );
    report.check("its ground opens", !shut(&world, &west));
    report.check(
        "the other sites stay shut",
        sites.iter().skip(1).all(|s| shut(&world, s)),
    );

    // A column of four foot regiments, three abreast, goes up and out of
    // the rim wall's gap onto the mesa top; then a Broodmother Bulk.
    let skitter = real.unit("Mantid Reapers");
    let column: Vec<(u16, FxVec2)> = (0..COLUMN as i32)
        .map(|k| (skitter, back(foot, 6 + 4 * k)))
        .collect();
    let column = spawn(&mut world, ALLY, &column, NORTH);
    let up = top - foot;
    // How far past the ramp's top `r` stands, along the ramp.
    let on_top = |w: &World, r: RegimentHandle| {
        (w.regiments.get(r)).is_some_and(|v| (v.position - top).dot(up) > up.length())
    };
    let mut send: Vec<PlayerCommand> = (column.iter().enumerate())
        .map(|(k, &r)| {
            order(
                ALLY,
                Command::MoveTo {
                    regiment: r,
                    target: top + FxVec2::from_ints(5, 4 * k as i32 - 6),
                    facing: None,
                    files: COLUMN_FILES,
                    pace: Fx::ZERO,
                    brigade: 0,
                },
            )
        })
        .collect();
    let mut column_up = None;
    for t in 1..=CLIMB_LIMIT_SECS * SECOND {
        report.tick(&mut world, &std::mem::take(&mut send));
        if column.iter().all(|&r| on_top(&world, r)) {
            column_up = Some(t);
            break;
        }
    }
    report.metric(
        "seconds until the last foot regiment is on top",
        seconds(column_up),
    );
    report.check(
        "the four foot regiments go up the ramp three abreast",
        column_up.is_some(),
    );

    let bulk = spawn(
        &mut world,
        ALLY,
        &[(real.unit("Broodmother Bulk"), back(foot, 6))],
        NORTH,
    )[0];
    let mut send = vec![super::arena::move_to(
        ALLY,
        bulk,
        top + FxVec2::from_ints(8, 0),
    )];
    let mut bulk_up = None;
    for t in 1..=CLIMB_LIMIT_SECS * SECOND {
        report.tick(&mut world, &std::mem::take(&mut send));
        if on_top(&world, bulk) {
            bulk_up = Some(t);
            break;
        }
    }
    report.metric(
        "seconds until the Broodmother Bulk is on top",
        seconds(bulk_up),
    );
    report.check("the Broodmother Bulk goes up the ramp", bulk_up.is_some());
}

fn alive(world: &World, r: RegimentHandle) -> bool {
    world.regiments.get(r).is_some()
}
