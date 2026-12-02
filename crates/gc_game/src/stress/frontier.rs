//! The frontier sites in real use (docs/47-the-reach-lives.md, stage 3),
//! on a real grown Medium Conquest map and the real game data, which has a
//! slot for each start and so one site of each kind:
//!
//! - a regiment of player 0's finds and takes a ruined waystation's cache;
//! - player 1 claims a Titan scar, and their side sees round it from then on;
//! - player 0 finds a lost caravan, robs it, and every hamlet likes them
//!   less; the caravan is gone;
//! - the relic barrow is a strong camp whose prize is a tier-3 item;
//! - then two General computer players play the same map from the start:
//!   their scouts find frontier sites and they take what they can.

use gc_sim::events::Event;
use gc_sim::sites::{CACHE, ROB, SiteKind, TAKE_TILES};
use gc_sim::{Command, PlayerCommand, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::{MapSize, Tempo};

use super::arena;
use super::camps::{beside, tiles};
use super::{Report, Scenario};
use crate::conquest;
use crate::headless::{Headless, Real};
use gc_data::Faction;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "frontier",
    about: "take a waystation cache, claim a Titan scar, rob a lost caravan, a relic barrow's prize, computer players on the frontier",
    budget_ms: 40_000,
    run,
};

const SECOND: u32 = TICKS_PER_SECOND;
const SEED: u64 = 0xf207;
/// How long the computer players play, seconds.
const AI_SECS: u32 = 9 * 60;

fn game(real: &Real) -> Headless<'_> {
    let tiles = MapSize::Medium.conquest_tiles();
    let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, SEED);
    Headless::new(real, map, &[Faction::EmberClans, Faction::Brood], SEED)
}

fn fresh(game: &Headless) -> World {
    let mut world = game.world(&game.plan(Tempo::Standard, Victories::BOTH));
    game.open(&mut world, World::tick);
    world
}

/// `s` seconds, the orders given in the first tick, the events kept.
fn play(world: &mut World, report: &mut Report, s: u32, orders: &[PlayerCommand]) -> Vec<Event> {
    let mut log = Vec::new();
    report.tick(world, orders);
    log.extend_from_slice(world.events());
    for _ in 1..s * SECOND {
        report.tick(world, &[]);
        log.extend_from_slice(world.events());
    }
    log
}

fn site_of(world: &World, kind: SiteKind) -> Option<usize> {
    world.sites().iter().position(|s| s.setup.kind == kind)
}

fn run(real: &Real, report: &mut Report) {
    let game = game(real);
    let mut world = fresh(&game);
    report.metric(
        "sites",
        format!(
            "{:?}",
            (world.sites().iter())
                .map(|s| s.setup.kind)
                .collect::<Vec<_>>()
        ),
    );
    for kind in SiteKind::ALL {
        report.check(
            &format!("the map has a {kind:?}"),
            site_of(&world, kind).is_some(),
        );
    }
    waystation(real, report, &mut world);
    scar(real, report, &mut world);
    caravan(real, report, &mut world);
    barrow(report, &world);
    computer_players(report, &game);
}

fn waystation(real: &Real, report: &mut Report, world: &mut World) {
    let Some(k) = site_of(world, SiteKind::Waystation) else {
        return;
    };
    let at = world.sites()[k].setup.at;
    let Some(by) = beside(world, at, TAKE_TILES - 2, 0) else {
        report.check("open ground by the waystation", false);
        return;
    };
    let before = world
        .bank(0)
        .map(|b| (b.grub, b.marrow))
        .unwrap_or_default();
    let unit = real.ember_line()[0];
    arena::spawn(world, 0, &[(unit, by)], arena::EAST);
    let log = play(world, report, 3, &[]);
    let after = world
        .bank(0)
        .map(|b| (b.grub, b.marrow))
        .unwrap_or_default();
    report.metric("bank", format!("{before:?} -> {after:?}"));
    report.check(
        "player 0 finds the waystation",
        log.iter().any(
            |e| matches!(*e, Event::FirstSight { player: 0, site, .. } if usize::from(site) == k),
        ),
    );
    report.check(
        "the first regiment there takes the cache",
        world.sites()[k].taken == Some(0)
            && log
                .iter()
                .any(|e| matches!(e, Event::CacheTaken { player: 0, .. })),
    );
    report.check(
        "the cache is banked",
        after.0 >= before.0 + CACHE.0 && after.1 >= before.1 + CACHE.1,
    );
    // Nothing more for a second comer.
    let banked = after;
    play(world, report, 2, &[]);
    let again = world
        .bank(0)
        .map(|b| (b.grub, b.marrow))
        .unwrap_or_default();
    report.check(
        "a cache is taken once",
        again.0 < banked.0 + CACHE.0 && again.1 < banked.1 + CACHE.1,
    );
}

fn scar(real: &Real, report: &mut Report, world: &mut World) {
    let Some(k) = site_of(world, SiteKind::Scar) else {
        return;
    };
    let at = world.sites()[k].setup.at;
    let Some(by) = beside(world, at, TAKE_TILES - 2, 1) else {
        report.check("open ground by the scar", false);
        return;
    };
    let mine = arena::spawn(world, 1, &[(real.unit("Skitterlings"), by)], arena::EAST)[0];
    let log = play(world, report, 3, &[]);
    report.check(
        "player 1 claims the scar",
        world.sites()[k].taken == Some(1)
            && log
                .iter()
                .any(|e| matches!(e, Event::ScarClaimed { player: 1, .. })),
    );
    // It walks far off; the scar still watches for its side.
    let away = beside(world, at, 40, 3).unwrap_or(by);
    let walk = arena::order(
        1,
        Command::MoveTo {
            regiment: mine,
            target: away,
            facing: None,
            files: 0,
            pace: gc_fixed::Fx::ZERO,
            brigade: 0,
        },
    );
    play(world, report, 30, &[walk]);
    let gone = world
        .regiments
        .get(mine)
        .map_or(0.0, |r| tiles(r.position - at));
    report.metric("regiment from the scar, tiles", format!("{gone:.0}"));
    let mut circles = Vec::new();
    world.sight(1, &mut circles);
    let watched = circles
        .iter()
        .any(|&(c, r)| tiles(c - at) < 1.0 && r > gc_fixed::Fx::from_int(10));
    report.metric("fog of war", world.fog());
    report.check(
        "the scar watches for its side after its finder walks off",
        !world.fog() || (gone > 25.0 && watched),
    );
    report.check("the scar stays theirs", world.sites()[k].taken == Some(1));
}

fn caravan(real: &Real, report: &mut Report, world: &mut World) {
    let Some(k) = site_of(world, SiteKind::Caravan) else {
        return;
    };
    let Some(wagon) = world.sites()[k].caravan else {
        report.check("the caravan is there", false);
        return;
    };
    let at = world.regiments.position(wagon).expect("the caravan stands");
    let Some(by) = beside(world, at, 4, 2) else {
        report.check("open ground by the caravan", false);
        return;
    };
    let liking = |w: &World| -> i32 {
        (0..w.hamlets().count())
            .filter_map(|h| w.hamlet_opinion(h, 0))
            .map(|o| o.liking)
            .sum()
    };
    let unit = real.ember_line()[0];
    arena::spawn(world, 0, &[(unit, by)], arena::EAST);
    let log = play(world, report, 2, &[]);
    report.check(
        "player 0 finds the caravan",
        log.iter().any(
            |e| matches!(*e, Event::FirstSight { player: 0, site, .. } if usize::from(site) == k),
        ),
    );
    report.check(
        "a caravan by player 0 can be robbed",
        world.rob_check(0, k) == Ok(ROB),
    );
    let before = (world.bank(0).map(|b| (b.grub, b.marrow))).unwrap_or_default();
    let liked = liking(world);
    let rob = arena::order(0, Command::Rob { site: k as u8 });
    let log = play(world, report, 2, &[rob]);
    let after = (world.bank(0).map(|b| (b.grub, b.marrow))).unwrap_or_default();
    report.metric("bank", format!("{before:?} -> {after:?}"));
    report.metric(
        "liking at every hamlet",
        format!("{liked} -> {}", liking(world)),
    );
    report.check(
        "robbing it pays",
        log.iter()
            .any(|e| matches!(e, Event::CaravanRobbed { player: 0, .. }))
            && after.0 >= before.0 + ROB.0
            && after.1 >= before.1 + ROB.1,
    );
    report.check(
        "every hamlet likes the robber less",
        world.hamlets().count() == 0 || liking(world) < liked,
    );
    report.check(
        "the caravan is gone and can't be robbed twice",
        world.regiments.get(wagon).is_none() && world.rob_check(0, k).is_err(),
    );
}

fn barrow(report: &mut Report, world: &World) {
    let Some(k) = site_of(world, SiteKind::Barrow) else {
        return;
    };
    let at = world.sites()[k].setup.at;
    let camp = world.sites()[k]
        .setup
        .camp
        .and_then(|c| world.camps().nth(usize::from(c)));
    report.check(
        "the relic barrow is a camp by its site with a tier-3 prize",
        camp.is_some_and(|c| c.prize == 3 && tiles(c.at - at) < 12.0 && c.regiments >= 2),
    );
}

/// Two General computer players from the start of a fresh match.
fn computer_players(report: &mut Report, game: &Headless) {
    let mut world = fresh(game);
    let mut minds = game.minds();
    minds.add(game.mind(0, gc_ai::Difficulty::General, 3, None));
    minds.add(game.mind(1, gc_ai::Difficulty::General, 9, None));
    let mut cmds = Vec::new();
    let (mut found, mut taken, mut robbed_or_rescued) = (0, 0, 0);
    for _ in 0..AI_SECS * SECOND {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        report.tick(&mut world, &cmds);
        for e in world.events() {
            match e {
                Event::FirstSight { player, .. } if *player < 2 => found += 1,
                Event::CacheTaken { player, .. } | Event::ScarClaimed { player, .. }
                    if *player < 2 =>
                {
                    taken += 1
                }
                Event::CaravanRobbed { .. } | Event::CaravanRescued { .. } => {
                    robbed_or_rescued += 1
                }
                _ => {}
            }
        }
    }
    report.metric("sites found by the computer players", found);
    report.metric("caches and scars they took", taken);
    report.metric("caravans robbed or rescued", robbed_or_rescued);
    report.check("the computer players find frontier sites", found >= 2);
    report.check("the computer players take a cache or a scar", taken >= 1);
}
