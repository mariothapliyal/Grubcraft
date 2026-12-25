//! What a player meets at each computer level (docs/18-ai.md, "What a level
//! promises"): how big its army is at each point of a Conquest match, when
//! its first attack arrives and how big it is, how much of the match it
//! spends at the player's door, and when an opponent who does nothing
//! falls. Win rates between levels say none of that.
//!
//! ```text
//! SURVEY_SEEDS=4 cargo test --release -p gc_game level_survey -- --ignored --nocapture
//! ```

use std::collections::{HashMap, HashSet};

use gc_ai::Difficulty;
use gc_data::Faction;
use gc_data::conquest::Role;
use gc_fixed::{Fx, FxVec2};
use gc_sim::{PlayerId, TICKS_PER_SECOND, World};

use crate::conquest;
use crate::conquest_ai::tests::{drop_habit, env_number, over_every_core};
use crate::headless::{Headless, Real};

/// The minutes its army is weighed at.
const MARKS: [u32; 5] = [3, 5, 8, 12, 18];
/// Fighters this near an opponent's start, in tiles, are at their door.
const DOOR: i32 = 45;
/// An attack is this much supply at the door; it is over once there is
/// less than half of it.
const ATTACK: u32 = 6;
/// An undecided match is as good as won with this many times the other
/// side's army.
const AHEAD: f32 = 1.5;
const MINUTE: u32 = 60 * TICKS_PER_SECOND;

/// Who sits opposite the level surveyed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Foe {
    /// Nobody: a player who does nothing at all.
    Idle,
    /// The same yardstick every time: a Veteran of the Ember Clans.
    Veteran,
}

/// One match as the player opposite saw it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Met {
    /// Supply in fighters at each of [`MARKS`] the match reached.
    pub army: Vec<u32>,
    /// When each attack came to the door, in seconds, and the most supply
    /// there while it lasted.
    pub attacks: Vec<(u32, u32)>,
    /// The mean supply at the door from its first attack on (or over the
    /// whole match).
    pub pressure: f32,
    /// When it was decided, in seconds, and whether the level won.
    pub end: Option<(u32, bool)>,
    /// How many times the other side's army its own is at the end.
    pub lead: f32,
    /// When its first field work, wall and tower went up, in seconds.
    pub works: [Option<u32>; 3],
    /// When it first saw a building of the other side's (seconds).
    pub found: Option<u32>,
    /// Its workers, tier, unspent Grub and supply of fighters lost so far
    /// at each of [`MARKS`].
    pub state: Vec<[u32; 4]>,
}

/// Supply in fighters of `p`, in all and within [`DOOR`] of `door`.
fn supply(world: &World, real: &Real, p: PlayerId, door: FxVec2) -> (u32, u32) {
    let mut all = 0;
    let mut there = 0;
    for r in world.regiments.iter().filter(|r| r.owner == p) {
        let Some(u) = real.conquest_units.get(usize::from(r.unit)) else {
            continue;
        };
        if u.worker || u.trades() || r.morale.broken() {
            continue;
        }
        all += u32::from(u.supply);
        if (r.position - door).length() <= Fx::from_int(DOOR) {
            there += u32::from(u.supply);
        }
    }
    (all, there)
}

/// Play `level` as `faction` with the personality `temper` picks, against
/// `foe`, for `minutes`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn meet(
    real: &Real,
    (choice, tiles): (usize, u32),
    faction: Faction,
    temper: u32,
    level: Difficulty,
    foe: Foe,
    seed: u64,
    minutes: u32,
) -> Met {
    let map = conquest::make_map(choice, tiles, seed);
    // It takes either start in turn.
    let me = usize::from(seed % 2 == 1);
    let them = 1 - me;
    // `SURVEY_MIRROR=1`: the same faction opposite, so that only the levels
    // differ.
    let mirror = std::env::var_os("SURVEY_MIRROR").is_some();
    let mut factions = [if mirror { faction } else { Faction::EmberClans }; 2];
    factions[me] = faction;
    let (game, plan) = Headless::new(real, map, &factions, seed).planned(false);
    let mut world = game.world(&plan);
    let mut minds = game.minds();
    let without = std::env::var("SURVEY_WITHOUT").unwrap_or_default();
    let opening = std::env::var("SURVEY_OPENING").ok();
    let opening = opening.and_then(|o| gc_ai::conquest::opening::find(&o));
    let mut mind = game.mind(me, level, temper, opening);
    if let Some(realm) = mind.realm_mut() {
        for habit in without.split(',').filter(|h| !h.is_empty()) {
            realm.change_plan(|p| drop_habit(p, habit));
        }
    }
    minds.add(mind);
    if foe == Foe::Veteran {
        let steady = gc_ai::conquest::opening::find("Steady");
        let yardstick = env_number("SURVEY_YARDSTICK", Difficulty::Veteran.index() as u64);
        let yardstick = Difficulty::from_index(yardstick as usize);
        // (`SURVEY_EVEN=1`: with a personality and an opening of its own, as
        // the side surveyed has, so equal levels come out even.)
        let (temper, opening) = match std::env::var_os("SURVEY_EVEN") {
            Some(_) => (temper, None),
            None => (0, steady),
        };
        minds.add(game.mind(them, yardstick, temper, opening));
    }
    game.open(&mut world, World::tick);
    let start = game.map.starts()[them];
    let door = FxVec2::new(Fx::from_int(start.0), Fx::from_int(start.1));
    let me = me as PlayerId;
    let mut met = Met::default();
    let (mut on, mut sum, mut looks) = (false, 0u64, 0u32);
    let mut cmds = Vec::new();
    let mut alive = HashMap::new();
    let mut told = String::new();
    let name = |u: u16| {
        // (Creeps and hired companies come after the factions' units.)
        (real.data.conquest_units.get(usize::from(u))).map_or("creep or company", |u| u.name())
    };
    let diary = std::env::var_os("SURVEY_DIARY").is_some();
    let (mut seen, mut raised) = (HashSet::new(), 0);
    while world.verdict().is_none() && world.tick_count() < minutes * MINUTE {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        world.tick(&cmds);
        let t = world.tick_count();
        if diary {
            for e in minds.iter().flat_map(|m| m.journal().entries()) {
                if e.tick + 1 == t || e.tick == 0 && t == 1 {
                    let (min, sec) = (t / MINUTE, t / TICKS_PER_SECOND % 60);
                    println!("  {min}:{sec:02} {}", e.text);
                }
            }
        }
        if !t.is_multiple_of(TICKS_PER_SECOND) {
            continue;
        }
        let (all, there) = supply(&world, real, me, door);
        for r in world.regiments.iter().filter(|r| r.owner == me) {
            let unit = real.conquest_units.get(usize::from(r.unit));
            if let Some(u) = unit.filter(|u| !u.worker && !u.trades())
                && seen.insert(r.handle)
            {
                raised += u32::from(u.supply);
            }
        }
        if diary {
            // Its regiments gone since the last look, and who stood by.
            let now: HashMap<_, _> = (world.regiments.iter())
                .filter(|r| r.owner == me)
                .map(|r| (r.handle, (r.unit, r.position)))
                .collect();
            for (_, (unit, p)) in alive.iter().filter(|(h, _)| !now.contains_key(*h)) {
                let by = (world.regiments.iter())
                    .filter(|r| r.owner != me)
                    .min_by_key(|r| (r.position - *p).length());
                println!(
                    "  {}s lost {} at {:.0},{:.0} by {:?}",
                    t / TICKS_PER_SECOND,
                    name(*unit),
                    p.x.floor_int(),
                    p.y.floor_int(),
                    by.map(|r| (
                        r.owner,
                        name(r.unit),
                        (r.position - *p).length().floor_int()
                    ))
                );
            }
            alive = now;
        }
        for b in (world.structures().into_iter()).flat_map(gc_sim::Structures::iter) {
            if b.owner == them as PlayerId && b.seen_by(me) {
                met.found.get_or_insert(t / TICKS_PER_SECOND);
            }
            let kind = match real.data.buildings[usize::from(b.building)].role() {
                Role::Barricade | Role::Stakes => 0,
                Role::Wall => 1,
                Role::Defence => 2,
                _ => continue,
            };
            if b.owner == me {
                met.works[kind].get_or_insert(t / TICKS_PER_SECOND);
            }
        }
        // What its scout is about, as it changes.
        if diary
            && let Some(scout) = minds
                .iter()
                .find(|m| m.party() == me)
                .and_then(|m| m.realm())
                .map(|r| &r.marshal.scout)
        {
            let at = scout
                .regiment()
                .and_then(|h| world.regiments.get(h))
                .map(|r| r.position);
            let note = scout.note(t);
            if !note.starts_with("lost")
                && (note != told || at.is_some() && t.is_multiple_of(20 * TICKS_PER_SECOND))
            {
                println!(
                    "  {}s scout: {note} at {:?}",
                    t / TICKS_PER_SECOND,
                    at.map(|p| (p.x.floor_int(), p.y.floor_int()))
                );
                told = note;
            }
        }
        if diary && t.is_multiple_of(MINUTE) {
            for p in 0..2u8 {
                let bank = world.bank(p).unwrap_or_default();
                let mut kinds = std::collections::BTreeMap::new();
                for r in world.regiments.iter().filter(|r| r.owner == p) {
                    *kinds.entry(name(r.unit).to_string()).or_insert(0) += 1;
                }
                for b in world
                    .structures()
                    .into_iter()
                    .flat_map(gc_sim::Structures::iter)
                {
                    if b.owner == p {
                        let name = real.data.buildings[usize::from(b.building)].name();
                        *kinds.entry(format!("#{name}")).or_insert(0) += 1;
                    }
                }
                println!(
                    "{}m p{p}{} grub {} marrow {} supply {}/{}: {kinds:?}",
                    t / MINUTE,
                    if p == me { " ME" } else { "" },
                    bank.grub,
                    bank.marrow,
                    bank.supply_used,
                    bank.supply_cap
                );
            }
        }
        if MARKS.iter().any(|m| t == m * MINUTE) {
            met.army.push(all);
            let workers = (world.regiments.iter())
                .filter(|r| r.owner == me)
                .filter(|r| {
                    (real.conquest_units.get(usize::from(r.unit))).is_some_and(|u| u.worker)
                })
                .count();
            let tier = world.structures().map_or(0, |s| s.tier_of(me));
            let grub = world.bank(me).map_or(0, |b| b.grub);
            met.state.push([
                workers as u32,
                u32::from(tier),
                grub,
                raised.saturating_sub(all),
            ]);
        }
        if there >= ATTACK && !on {
            on = true;
            met.attacks.push((t / TICKS_PER_SECOND, there));
        } else if on && there * 2 < ATTACK {
            on = false;
        }
        if on && let Some(a) = met.attacks.last_mut() {
            a.1 = a.1.max(there);
        }
        if !met.attacks.is_empty() {
            sum += u64::from(there);
            looks += 1;
        }
    }
    if diary {
        println!("{:?}", world.verdict());
        for b in world
            .structures()
            .into_iter()
            .flat_map(gc_sim::Structures::iter)
        {
            let c = b.centre();
            println!(
                "  {} p{} {:.0},{:.0}",
                real.data.buildings[usize::from(b.building)].name(),
                b.owner,
                c.x.floor_int(),
                c.y.floor_int()
            );
        }
    }
    met.pressure = sum as f32 / looks.max(1) as f32;
    let (ours, _) = supply(&world, real, me, door);
    let (theirs, _) = supply(&world, real, them as PlayerId, door);
    met.lead = (ours as f32 + 1.0) / (theirs as f32 + 1.0);
    met.end = (world.verdict()).map(|v| {
        (
            v.tick / TICKS_PER_SECOND,
            v.holder == me && v.by != gc_sim::Win::Draw,
        )
    });
    met
}

/// `v` at `share` of the way up it once sorted.
pub(crate) fn at(v: &mut [f32], share: f32) -> f32 {
    v.sort_by(f32::total_cmp);
    if v.is_empty() {
        return f32::NAN;
    }
    v[((v.len() - 1) as f32 * share).round() as usize]
}

/// "middle (tenth lowest to tenth highest)" of `v`.
fn spread(mut v: Vec<f32>, show: impl Fn(f32) -> String) -> String {
    if v.is_empty() {
        return "-".into();
    }
    let (lo, mid, hi) = (at(&mut v, 0.1), at(&mut v, 0.5), at(&mut v, 0.9));
    format!("{} ({}-{})", show(mid), show(lo), show(hi))
}

fn line(name: &str, mets: &[&Met]) {
    let n = |x: f32| format!("{x:.0}");
    let clock = |x: f32| format!("{}:{:02}", x as u32 / 60, x as u32 % 60);
    let army: Vec<String> = (0..MARKS.len())
        .map(|i| {
            let v = (mets.iter().filter_map(|m| m.army.get(i)))
                .map(|&x| x as f32)
                .collect();
            format!("{}m {}", MARKS[i], spread(v, n))
        })
        .collect();
    let state: Vec<String> = (0..MARKS.len())
        .map(|i| {
            let mid = |k: usize| {
                let mut v: Vec<f32> = (mets.iter().filter_map(|m| m.state.get(i)))
                    .map(|x| x[k] as f32)
                    .collect();
                at(&mut v, 0.5)
            };
            format!(
                "{}m {:.0}w t{:.0} {:.0}g -{:.0}",
                MARKS[i],
                mid(0),
                mid(1),
                mid(2),
                mid(3)
            )
        })
        .collect();
    println!("{:<34} state {}", "", state.join("  "));
    let works = ["field works", "walls", "towers"]
        .iter()
        .enumerate()
        .map(|(k, name)| {
            let v: Vec<f32> = (mets.iter().filter_map(|m| m.works[k]))
                .map(|t| t as f32)
                .collect();
            format!(
                "{name} in {} of {} from {}",
                v.len(),
                mets.len(),
                spread(v, clock)
            )
        });
    println!("{:<34} {}", "", works.collect::<Vec<_>>().join(", "));
    let found: Vec<f32> = (mets.iter().filter_map(|m| m.found))
        .map(|t| t as f32)
        .collect();
    println!(
        "{:<34} found the enemy in {} of {} at {}",
        "",
        found.len(),
        mets.len(),
        spread(found, clock)
    );
    let first = |f: fn(&(u32, u32)) -> u32| {
        (mets.iter().filter_map(|m| m.attacks.first()))
            .map(|a| f(a) as f32)
            .collect::<Vec<f32>>()
    };
    let ends = |won: bool| {
        (mets.iter().filter_map(|m| m.end))
            .filter(|e| e.1 == won)
            .map(|e| e.0 as f32)
            .collect::<Vec<f32>>()
    };
    let open = |f: fn(f32) -> bool| {
        (mets.iter())
            .filter(|m| m.end.is_none() && f(m.lead))
            .count()
    };
    println!(
        "{name:<34} army {}\n{:<34} first attack {} of {} supply, none in {} of {}; attacks {}; pressure {}; won {} at {}, lost {}, ahead {}, behind {}",
        army.join("  "),
        "",
        spread(first(|a| a.0), clock),
        spread(first(|a| a.1), n),
        mets.iter().filter(|m| m.attacks.is_empty()).count(),
        mets.len(),
        spread(mets.iter().map(|m| m.attacks.len() as f32).collect(), n),
        spread(mets.iter().map(|m| m.pressure).collect(), n),
        ends(true).len(),
        spread(ends(true), clock),
        ends(false).len(),
        open(|lead| lead >= AHEAD),
        open(|lead| lead <= 1.0 / AHEAD),
    );
}

/// Every level, faction and personality, over `SURVEY_SEEDS` seeds from
/// `SURVEY_FROM` on Ribcage Pass and a grown Medium land, against a player
/// who does nothing and against a Veteran. `SURVEY_FOE=Idle` plays one
/// foe, `SURVEY_LEVELS=02` some levels, `SURVEY_SIDES=2` some factions, `SURVEY_OPENING=Steady` one opening,
/// and `SURVEY_FULL=1` prints each match and personality. The Veteran is an
/// Ember Clans one: `SURVEY_MIRROR=1` gives it the other side's faction, and
/// `SURVEY_YARDSTICK=2` makes it a General.
#[test]
#[ignore = "a measuring run, not a check: run it by hand with --release"]
fn level_survey() {
    let real = Real::load();
    let seeds = env_number("SURVEY_SEEDS", 2);
    let from = env_number("SURVEY_FROM", 1);
    let minutes = env_number("SURVEY_MINUTES", 20) as u32;
    let only = std::env::var("SURVEY_FOE").unwrap_or_default();
    let picked = std::env::var("SURVEY_LEVELS").unwrap_or_default();
    let sides = std::env::var("SURVEY_SIDES").unwrap_or_default();
    let full = std::env::var_os("SURVEY_FULL").is_some();
    let medium = gc_ui::lobby::MapSize::Medium.conquest_tiles();
    // `SURVEY_MAP=0` plays the small map alone, 1 the grown one.
    let mut maps = vec![(0, 0), (6, medium)];
    // `SURVEY_LAND=9` plays the grown land of that choice alone (7 plains,
    // 8 mixed, 9 wild).
    if let Ok(k) = std::env::var("SURVEY_LAND") {
        maps = vec![(k.parse::<usize>().expect("a number"), medium)];
    }
    if let Ok(k) = std::env::var("SURVEY_MAP") {
        maps = vec![maps[k.parse::<usize>().expect("a number")]];
    }
    for foe in [Foe::Idle, Foe::Veteran] {
        if !only.is_empty() && only != format!("{foe:?}") {
            continue;
        }
        let mut jobs = Vec::new();
        for level in Difficulty::ALL {
            if !picked.is_empty() && !picked.contains(&level.index().to_string()) {
                continue;
            }
            for f in Faction::ALL {
                if !sides.is_empty() && !sides.contains(&(f as usize).to_string()) {
                    continue;
                }
                for temper in 0..2 {
                    for seed in from..from + seeds {
                        for map in maps.clone() {
                            jobs.push((level, f, temper, seed, map));
                        }
                    }
                }
            }
        }
        // `SURVEY_ONLY=5` plays the fifth match alone, for a diary of it
        // (`SURVEY_DIARY=1`); `SURVEY_WITHOUT=raids,creeps` drops habits.
        if let Ok(k) = std::env::var("SURVEY_ONLY") {
            jobs = vec![jobs[k.parse::<usize>().expect("a number")]];
        }
        let mets = over_every_core(&jobs, |&(level, f, temper, seed, map)| {
            meet(&real, map, f, temper, level, foe, seed, minutes)
        });
        println!("\n== against {foe:?} ==");
        if full {
            for (k, (j, m)) in jobs.iter().zip(&mets).enumerate() {
                println!("match {k}: {j:?} {:?} army {:?}", m.end, m.army);
            }
        }
        for level in Difficulty::ALL {
            let of = |f: Option<Faction>, temper: Option<u32>| -> Vec<&Met> {
                (jobs.iter().zip(&mets))
                    .filter(|(j, _)| j.0 == level)
                    .filter(|(j, _)| f.is_none_or(|f| f == j.1))
                    .filter(|(j, _)| temper.is_none_or(|t| t == j.2))
                    .map(|(_, m)| m)
                    .collect()
            };
            if of(None, None).is_empty() {
                continue;
            }
            line(&format!("{} (all)", level.name()), &of(None, None));
            for f in Faction::ALL {
                if of(Some(f), None).is_empty() {
                    continue;
                }
                line(&format!("  {f:?}"), &of(Some(f), None));
                for t in (0..2).filter(|_| full) {
                    let who = gc_ai::personality::pick(f, t);
                    let name = &gc_ai::personality::all()[who].name;
                    line(&format!("    {name}"), &of(Some(f), Some(t)));
                }
            }
        }
    }
}
