//! The war council's moves with real armies (docs/48, "The war council"):
//! a mine dug under a wall is stopped by a regiment standing over it; the
//! next one brings the wall down and a formed regiment walks in through
//! the hole; a regiment that heeds a bombardment's warning walks clear of
//! it while one that stays is cut up; the townsfolk muster in the keep and
//! march out of it to the wall; and the masons mend what the stones left
//! standing.

use gc_sim::council::{self, Move};
use gc_sim::events::Event;
use gc_sim::siege::{HoldingKind, HoldingSetup, SiegeSetup, WorkSetup};
use gc_sim::{Command, PlayerCommand, PlayerId, TICKS_PER_SECOND, World};

use super::arena::{Arena, Real, SOUTH, centre, gated_wall, hp, move_to, order, spawn};
use super::{Report, Scenario, seconds};
use gc_sim::scenario::NORTH;

pub(super) const SCENARIO: Scenario = Scenario {
    name: "siege-council",
    about: "a mine foiled and one sprung and walked through, a bombardment dodged and not, townsfolk marching out, masons at the wall",
    budget_ms: 10_000,
    run,
};

const TILES: u32 = 96;
const SECOND: u32 = TICKS_PER_SECOND;
/// The defender holds the wall, and all north of it.
const DEFENDER: PlayerId = 0;
const ATTACKER: PlayerId = 1;
const WALL_ROW: i32 = 48;
const GATE_X: i32 = 20;
const KEEP: (i32, i32) = (48, 14);
/// Where the mines go under the wall, and where the stones fall.
const FOILED_X: i32 = 60;
const SPRUNG_X: i32 = 40;
const STONES_AT: (i32, i32) = (74, 44);
/// How long a regiment has to walk in through the hole.
const THROUGH_SECS: u32 = 60;

fn run(real: &Real, report: &mut Report) {
    let mut world = Arena::new(TILES).world(real, 5, 100_000);
    let [yari, katana, _] = real.ember_line();
    let keep = real.building("Castle Keep");
    let hosts: Vec<_> = [(ATTACKER, katana), (DEFENDER, yari), (DEFENDER, yari)]
        .map(|(owner, unit)| council::HostSetup { owner, unit })
        .into();
    let work = |tile, owner| WorkSetup {
        building: keep,
        tile,
        turn: 0,
        owner,
        hp_percent: 100,
    };
    let laid = world.siege(&SiegeSetup {
        attackers: 1 << ATTACKER,
        clock_ticks: 0,
        attacker_percent: 130,
        holdings: &[HoldingSetup {
            at: centre(KEEP.0, KEEP.1),
            act: 1,
            last: true,
            adds_time: false,
            holder: Some(DEFENDER),
            kind: HoldingKind::Ground,
        }],
        works: &[work((46, 84), ATTACKER), work((46, 4), DEFENDER)],
        lines: &[],
        beacons: &[],
        relief: &[],
        ways: &[],
        dams: &[],
        ramps: &[],
        hosts: &hosts,
    });
    report.check("the Siege is laid with its hosts", laid);
    gated_wall(real, &mut world, TILES, WALL_ROW, GATE_X);
    mines(report, &mut world, yari, katana);
    stones(report, &mut world, yari);
    townsfolk(report, &mut world);
}

fn call(player: PlayerId, what: Move, (x, y): (i32, i32)) -> PlayerCommand {
    let at = centre(x, y);
    order(
        player,
        Command::Council {
            what: what as u8,
            at,
        },
    )
}

/// Tick for `secs` seconds, and the first event `find` finds.
fn watch<T>(
    report: &mut Report,
    world: &mut World,
    secs: u32,
    find: impl Fn(&Event) -> Option<T>,
) -> Option<T> {
    let mut found = None;
    for _ in 0..secs * SECOND {
        report.tick(world, &[]);
        found = found.or_else(|| world.events().iter().find_map(&find));
    }
    found
}

fn mines(report: &mut Report, world: &mut World, yari: u16, katana: u16) {
    let miners = spawn(
        world,
        ATTACKER,
        &[
            (katana, centre(FOILED_X, WALL_ROW + 14)),
            (katana, centre(SPRUNG_X, WALL_ROW + 14)),
        ],
        NORTH,
    );
    let guard = spawn(
        world,
        DEFENDER,
        &[(yari, centre(FOILED_X, WALL_ROW - 9))],
        SOUTH,
    )[0];
    // The defender hears it and sends a regiment to stand over it.
    let r = report.tick(world, &[call(ATTACKER, Move::Mine, (FOILED_X, WALL_ROW))]);
    report.check("the attackers dig", r.commands_applied == 1);
    report.tick(
        world,
        &[move_to(DEFENDER, guard, centre(FOILED_X, WALL_ROW - 3))],
    );
    let foiled = watch(report, world, council::MINE_SECS + 1, |e| {
        matches!(e, Event::MineFoiled { .. }).then_some(())
    });
    report.check("a regiment sent over the mine stops it", foiled.is_some());

    // The next one nobody answers.
    while world.council_cooling(ATTACKER, Move::Mine) > 0 {
        report.tick(world, &[]);
    }
    report.tick(world, &[call(ATTACKER, Move::Mine, (SPRUNG_X, WALL_ROW))]);
    let fell = watch(report, world, council::MINE_SECS + 1, |e| match *e {
        Event::MineSprung { fell, .. } => Some(fell),
        _ => None,
    });
    report.metric("wall pieces the mine brought down", fell.unwrap_or(0));
    report.check("the mine brings the wall down", fell.is_some_and(|n| n > 0));
    let storm = miners[1];
    report.tick(
        world,
        &[move_to(ATTACKER, storm, centre(SPRUNG_X, WALL_ROW - 10))],
    );
    let mut through = None;
    for t in 0..THROUGH_SECS * SECOND {
        report.tick(world, &[]);
        let in_town =
            (world.regiments.get(storm)).is_some_and(|r| r.position.y.floor_int() < WALL_ROW - 6);
        if in_town {
            through = Some(t);
            break;
        }
    }
    report.metric("a regiment in through the hole after", seconds(through));
    report.check("a regiment walks in through the hole", through.is_some());
}

/// Two regiments stand where the stones will fall: one walks clear in the
/// time it is given, the other stays. Then the masons mend the wall there.
fn stones(report: &mut Report, world: &mut World, yari: u16) {
    let (x, y) = STONES_AT;
    let men = spawn(
        world,
        DEFENDER,
        &[(yari, centre(x - 4, y)), (yari, centre(x + 4, y))],
        SOUTH,
    );
    spawn(world, ATTACKER, &[(yari, centre(x, WALL_ROW + 16))], NORTH);
    let before = men.iter().map(|&h| hp(world, h)).collect::<Vec<_>>();
    let clear = centre(x - 4, y - 20);
    let r = report.tick(world, &[call(ATTACKER, Move::Bombardment, STONES_AT)]);
    report.check("the attackers' engines open fire", r.commands_applied == 1);
    report.tick(world, &[move_to(DEFENDER, men[0], clear)]);
    let secs = council::WARN_SECS + council::BARRAGE_SECS + 1;
    watch(report, world, secs, |_| None::<()>);
    let lost = |i: usize| 100 - 100 * hp(world, men[i]) / before[i].max(1);
    let (walked, stayed) = (lost(0), lost(1));
    report.metric(
        "health lost to the stones: walked clear / stayed",
        format!("{walked}% / {stayed}%"),
    );
    report.check("walking clear of the ring saves a regiment", walked <= 5);
    report.check("staying in it costs dearly", stayed >= 25);

    let wall = |w: &World| -> u32 {
        (w.structures()
            .into_iter()
            .flat_map(gc_sim::Structures::iter))
        .filter(|v| v.owner == DEFENDER && i32::from(v.tile.1 as i16) == WALL_ROW)
        .map(|v| v.hp)
        .sum()
    };
    let broken = wall(world);
    let r = report.tick(world, &[call(DEFENDER, Move::Masons, (x, WALL_ROW))]);
    report.check("the defender calls the masons", r.commands_applied == 1);
    watch(report, world, council::MASONS_SECS, |_| None::<()>);
    let mended = wall(world);
    report.metric(
        "the wall's hit points, before / after",
        format!("{broken} / {mended}"),
    );
    report.check("the masons mend the wall", mended > broken);
}

/// The townsfolk muster in the keep and march to the wall.
fn townsfolk(report: &mut Report, world: &mut World) {
    let had: Vec<_> = world.regiments.iter().map(|r| r.handle).collect();
    let r = report.tick(world, &[call(DEFENDER, Move::Townsfolk, KEEP)]);
    report.check("the town takes up arms", r.commands_applied == 1);
    let host: Vec<_> = (world.regiments.iter())
        .map(|r| r.handle)
        .filter(|h| !had.contains(h))
        .collect();
    report.check("both of its regiments come", host.len() == 2);
    let orders: Vec<_> = (host.iter().zip([30, 66]))
        .map(|(&h, x)| move_to(DEFENDER, h, centre(x, WALL_ROW - 8)))
        .collect();
    report.tick(world, &orders);
    watch(report, world, 60, |_| None::<()>);
    let there = (host.iter())
        .filter_map(|&h| world.regiments.get(h))
        .filter(|r| r.position.y.floor_int() >= WALL_ROW - 12)
        .count();
    report.metric("townsfolk regiments at the wall in 60 s, of 2", there);
    report.check("they march out of the keep to the wall", there == 2);
}
