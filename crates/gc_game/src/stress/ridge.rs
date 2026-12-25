//! Hills that hide armies (docs/20-ambushes.md, "Line of sight and dead
//! ground"). Two regiments and Mounted Samurai lie behind a long ridge while
//! an enemy column marches past its foot, watched by a friend on the
//! crest's far end. Nobody may see them till they
//! come over the crest, and they must spring an ambush; with a War Kite over
//! the ridge first, the column's side must see them all. Then a whole Field
//! Battle between two computer players on hilly grown land: it must be
//! decided, however often a hill hides them from each other.

use gc_ai::Difficulty;
use gc_sim::events::Event;
use gc_sim::{Command, PlayerCommand, TICKS_PER_SECOND};
use gc_ui::lobby::{Faction as F, LobbySettings, MatchStart, Slot, SlotKind};

use super::arena::{Arena, EAST, Real, SOUTH, centre, move_to, of, order, soldiers, spawn};
use super::{Report, Scenario, seconds};

pub(super) const SCENARIO: Scenario = Scenario {
    name: "ridge-ambush",
    about: "a column marches past a ridge with an enemy behind it, with and without a War Kite; two generals fight over hills",
    budget_ms: 60_000,
    run,
};

const TILES: u32 = 128;
/// The ridge's top, its rows: its sides fall over [`SLOPE`] more.
const TOP: i32 = 50;
const SLOPE: i32 = 5;
/// The road the column marches along, and where the ambushers lie.
const ROAD: i32 = 62;
const LAIR: i32 = 40;
/// The longest a battle between the computer players may take.
const BATTLE_MINUTES: u32 = 12;

fn run(real: &Real, report: &mut Report) {
    column(real, report, false);
    column(real, report, true);
    let (decided, ticks) = battle(0x51d6e, Some(report));
    report.metric("two generals on hills: decided at", seconds(decided));
    report.check(
        format!("the battle is decided inside {BATTLE_MINUTES} minutes ({ticks} ticks)"),
        decided.is_some(),
    );
}

fn column(real: &Real, report: &mut Report, kite: bool) {
    let label = if kite { "with a kite" } else { "no scout" };
    let mut arena = Arena::new(TILES);
    arena.plateau(20..108, TOP..TOP + 3, 40 + 4 * 16, SLOPE);
    // One tree, far off: maps with cover have rules of sight.
    arena.woods(2..6, 120..124);
    let mut world = arena.world(real, 13, 0);
    let [yari, katana, _] = real.ember_line();
    let riders = real.unit("Mounted Samurai");
    let lair = [
        (katana, centre(56, LAIR)),
        (riders, centre(68, LAIR)),
        (yari, centre(80, LAIR)),
    ];
    let hidden = spawn(&mut world, 0, &lair, SOUTH);
    let marching: Vec<_> = (0..5).map(|k| (yari, centre(10 + 9 * k, ROAD))).collect();
    let column = spawn(&mut world, 1, &marching, EAST);
    // Somebody has to watch the road for them, or both sides stumble on each
    // other: a regiment on the far end of the crest.
    spawn(&mut world, 0, &[(yari, centre(104, TOP + 1))], SOUTH);
    if kite {
        let up = [(real.unit("War Kite"), centre(68, 56))];
        spawn(&mut world, 1, &up, EAST);
    }
    let start = soldiers(&world, &column);
    let march: Vec<PlayerCommand> = (column.iter().enumerate())
        .map(|(k, &r)| move_to(1, r, centre(84 + 9 * k as i32, ROAD)))
        .collect();
    report.tick(&mut world, &march);
    // The column's head is well past before they come over the crest.
    let (mut seen_early, mut sprung, mut charged) = (0, 0, None);
    for t in 1..=75 * TICKS_PER_SECOND {
        let mut orders = Vec::new();
        let head = of(&world, &column).any(|r| r.position.x.floor_int() > 78);
        if charged.is_none() && head {
            charged = Some(t);
            let seen = hidden.iter().filter(|&&h| world.sees(1, h)).count();
            seen_early = seen_early.max(seen);
            // The riders and the foot take the regiments below them.
            for (k, &h) in hidden.iter().enumerate() {
                let target = column[1 + k];
                orders.push(move_to(0, h, centre(56 + 12 * k as i32, ROAD)));
                if world.sees(0, target) {
                    orders.pop();
                    orders.push(order(
                        0,
                        Command::Attack {
                            regiment: h,
                            target,
                        },
                    ));
                }
            }
        } else if charged.is_some() && t.is_multiple_of(10) {
            for &h in &hidden {
                let Some(r) = of(&world, &[h]).next().filter(|r| !r.engaged) else {
                    continue;
                };
                let near = (of(&world, &column).filter(|c| world.sees(0, c.handle)))
                    .min_by_key(|c| (c.position - r.position).length_sq_raw());
                if let Some(c) = near {
                    orders.push(order(
                        0,
                        Command::Attack {
                            regiment: h,
                            target: c.handle,
                        },
                    ));
                }
            }
        }
        report.tick(&mut world, &orders);
        sprung += (world.events().iter())
            .filter(|e| matches!(e, Event::Ambush(a) if hidden.contains(&a.ambusher)))
            .count();
    }
    let left = soldiers(&world, &column);
    report.metric(format!("{label}: came over the crest at"), seconds(charged));
    report.metric(format!("{label}: of 3 seen before that"), seen_early);
    report.metric(format!("{label}: ambushes sprung"), sprung);
    report.metric(
        format!("{label}: column lost"),
        format!("{} of {start}", start - left),
    );
    if kite {
        report.check("the kite sees all three behind the ridge", seen_early == 3);
        report.check("so none of them springs an ambush", sprung == 0);
    } else {
        report.check("nobody is seen behind the ridge", seen_early == 0);
        report.check("they spring an ambush over the crest", sprung > 0);
    }
}

/// A Field Battle between two Generals on the lobby's hilly land from
/// `seed`: the tick it was decided at, if it was, and the ticks played.
pub(crate) fn battle(seed: u64, mut report: Option<&mut Report>) -> (Option<u32>, u32) {
    let factions = [F::EmberClans, F::Brood, F::Choir, F::CarrionConcord];
    let pick = |k: u64| factions[(seed.wrapping_mul(0x9e37_79b9) >> (8 + 2 * k)) as usize % 4];
    let players = (0..2)
        .map(|k| {
            let mut s = Slot::open(k);
            s.team = k as u8;
            s.faction = pick(k as u64);
            s.kind = SlotKind::Ai;
            s.name = format!("AI {}", k + 1);
            s.ai_level = Difficulty::General.index() as u8;
            s
        })
        .collect();
    let setup = MatchStart {
        settings: LobbySettings {
            map_seed: seed,
            ..LobbySettings::default()
        },
        players,
        local_player: 0,
        seed: None,
    };
    let data = crate::data::load();
    let tables = crate::roster::field_tables(&data);
    let map = gc_ui::menu::preview_key(&setup.settings, 2);
    let map = crate::MapKey::from(map).make();
    let mut m = gc_match::play::Match::new(&setup, seed, &map, &tables, false, None);
    let trace = std::env::var_os("AI_TRACE").is_some();
    let mut decided = None;
    while decided.is_none() && m.world.tick_count() < BATTLE_MINUTES * 60 * TICKS_PER_SECOND {
        let began = std::time::Instant::now();
        if m.step(&[]).decided {
            decided = Some(m.world.tick_count());
        }
        if trace && m.world.tick_count().is_multiple_of(20 * TICKS_PER_SECOND) {
            println!("{}", seconds(Some(m.world.tick_count())));
            for p in 0..2 {
                if let Some(mind) = m.minds.get(p) {
                    println!("  {}", mind.summary());
                }
            }
            for r in m.world.regiments.iter() {
                println!(
                    "    {} {} of {} at {:?} high {}, seen {}",
                    r.owner,
                    m.world.units()[usize::from(r.unit)].tricks,
                    r.models,
                    gc_ai::perception::v2(r.position),
                    m.world.terrain().height(r.position),
                    m.world.sees(1 - r.owner, r.handle),
                );
            }
        }
        if let Some(r) = report.as_deref_mut() {
            r.times.push(began.elapsed().as_secs_f64() * 1000.0);
        }
    }
    (decided, m.world.tick_count())
}

/// Every battle of a run of seeds is decided: hills leave no two armies
/// waiting for each other. `cargo test --release -p gc_game hill_battles --
/// --ignored --nocapture`; `HILL_BATTLES=n` plays n of them from the
/// `HILL_BATTLES_FROM`th, and `AI_TRACE=1` prints the field every 20 seconds.
#[test]
#[ignore = "a minute of battles"]
fn hill_battles_are_all_decided() {
    let number = |name, or| std::env::var(name).map_or(or, |v| v.parse().expect("a number"));
    let from = number("HILL_BATTLES_FROM", 0);
    let n = from + number("HILL_BATTLES", 18);
    let next = std::sync::atomic::AtomicU64::new(from);
    let undecided = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get()) {
            s.spawn(|| {
                loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if k >= n {
                        return;
                    }
                    let (decided, ticks) = battle(0x4e52 + k, None);
                    println!(
                        "seed {:#x}: {} ({ticks} ticks)",
                        0x4e52 + k,
                        seconds(decided)
                    );
                    if decided.is_none() {
                        undecided.lock().unwrap().push(0x4e52 + k);
                    }
                }
            });
        }
    });
    let undecided = undecided.into_inner().unwrap();
    assert!(undecided.is_empty(), "undecided: {undecided:x?}");
}
