//! Headless simulation benchmark with budget gates (docs/12-performance.md).
//!
//! Runs scripted scenarios at maximum speed on the ridged test map and reports
//! per-tick time percentiles, simulation heap and process memory. Exits
//! non-zero when a budget is exceeded, so CI can enforce it (wall-clock times
//! get a margin, see `--warn-on-time` below).
//!
//! Scenarios:
//! - `drill`: four players with 300 regiments each, ordering moves and group
//!   moves and fighting, for ten minutes of game time.
//! - `pathing-storm`: 120 regiments all ordered across the map in the same
//!   tick; measures how long the last one waits for its route.
//! - `field-8000pt-2v2`: the recorded grand battle in
//!   `replays/field-8000pt-2v2.gcr`, played back: four armies of 1,500
//!   soldiers on a generated 384-tile map, charging into one brawl.
//! - `conquest-6p`: six players in a Conquest match played in fog of war on
//!   a 768-tile ridged map, each with 100 regiments drilling about the map
//!   and 40 buildings keeping watch round its corner, laid one a tick at
//!   first. `--no-fog` plays it as the sandbox does, with no fog, to show
//!   what fog costs. Held to the big-map budgets (a 768-tile map's walking
//!   grid alone is bigger than the 256-tile heap budget), with the ticks a
//!   building goes up in, which may allocate, held to their own. Run only
//!   when asked for; CI runs it as a step of its own.
//! - `big-storm`: the pathing storm on the 768-tile map: six players' 60
//!   regiments each, 360 in all, ordered across the map in the same tick.
//!   Held to the big-map budgets; run only when asked for.
//!
//! Usage: gc_bench [--scenario drill|pathing-storm|field-8000pt-2v2|conquest-6p|big-storm]
//!                 [--ticks N] [--regiments-per-player N] [--seed N] [--open]
//!                 [--no-fog] [--warn-on-time] [--bodies]
//! `--bodies` also moves the men near each fight as bodies beside the
//! simulation, without changing it, and reports their cost (`bodies`).
//! A p99 tick, or a laying tick, over budget by a quarter or less is a
//! warning: the same code times that differently from one CI machine to the
//! next. Further over fails. `--warn-on-time` never fails on time, for
//! runners whose clocks are too noisy to gate on (CI's macOS runner); heap,
//! allocation and route-wait budgets still fail.
//! `--open` runs the scripted scenarios on an open plane with no obstacles
//! (no route searches); `--ticks` cuts the replay short. The grand battle
//! takes its map, armies and seed from the replay. With no `--scenario`,
//! runs the first three.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

mod bodies;

/// `--bodies`: measure option C's bodies beside each tick (see `bodies`).
static BODIES: AtomicBool = AtomicBool::new(false);

use gc_fixed::{Fx, FxVec2};
use gc_platform::tagged_alloc::{self, Tag, TaggedAlloc};
use gc_replay::Replay;
use gc_sim::scenario::{DRILL_UNITS, Drill, NORTH, ribs_map};
use gc_sim::structures::{Armour, Role};
use gc_sim::{
    BuildingStats, Capacities, Command, ConquestSetup, MatchSetup, PlayerCommand, Victories, World,
};

#[global_allocator]
static ALLOC: TaggedAlloc = TaggedAlloc;

/// The budgets a scenario's ticks are held to.
struct Budgets {
    /// p99 tick time.
    p99_us: f64,
    /// Simulation heap at the end.
    sim_heap: usize,
}

/// The budget table's: a 2 ms p99 is the real target on the low-tier
/// laptop running a full game, so the benchmark warns above it and fails on
/// CI's Linux runners above [`TIME_MARGIN`] times it (macOS and Windows only
/// warn, see `--warn-on-time`); 8 MB of simulation heap on a 256-tile map.
const BUDGETS: Budgets = Budgets {
    p99_us: 2_000.0,
    sim_heap: 8 * 1024 * 1024,
};
/// Six-player Conquest on a 768-tile map (docs/12-performance.md, "Big
/// maps"): its ticks with no building going up, and a heap that holds the
/// map's walking grid and fog, nine times a 256-tile map's.
const BIG_MAP_BUDGETS: Budgets = Budgets {
    p99_us: 5_000.0,
    sim_heap: 48 * 1024 * 1024,
};
/// How far over its budget a wall-clock time may be and only warn. CI's
/// Linux runners have timed the same drill from 1.26 to 2.09 ms (2026-12-26).
const TIME_MARGIN: f64 = 1.25;
/// The longest a tick a building goes up in may take on a 768-tile map.
const LAYING_BUDGET_US: f64 = 40_000.0;
/// The pathing storm's last regiment must have its route within this many
/// ticks of the order (2 s).
const STORM_WAIT_BUDGET: u32 = 40;
/// The big storm's, on the biggest map (4 s).
const BIG_STORM_WAIT_BUDGET: u32 = 80;
const MAP_TILES: u32 = 256;
/// The recorded grand battle, built into the benchmark so it runs from
/// any folder.
const GRAND_BATTLE: &[u8] = include_bytes!("../../../replays/field-8000pt-2v2.gcr");
const SCENARIOS: [&str; 5] = [
    "drill",
    "pathing-storm",
    "field-8000pt-2v2",
    "conquest-6p",
    "big-storm",
];
/// The six-player Conquest map's edge, the largest map size.
const CONQUEST_TILES: u32 = 768;

struct Options {
    scenario: Option<String>,
    ticks: Option<u32>,
    per_player: Option<u32>,
    seed: u64,
    /// Run on an open plane instead of the ridged map (no pathfinding).
    open: bool,
    /// Play `conquest-6p` with no fog of war.
    no_fog: bool,
    /// Warn instead of failing when the p99 tick is over budget.
    warn_on_time: bool,
}

fn main() {
    let mut opts = Options {
        scenario: None,
        ticks: None,
        per_player: None,
        seed: 1,
        open: false,
        no_fog: false,
        warn_on_time: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        if flag == "--open" {
            opts.open = true;
            continue;
        }
        if flag == "--no-fog" {
            opts.no_fog = true;
            continue;
        }
        if flag == "--bodies" {
            BODIES.store(true, Ordering::Relaxed);
            continue;
        }
        if flag == "--warn-on-time" {
            opts.warn_on_time = true;
            continue;
        }
        let value = args.next();
        let number = value.as_deref().and_then(|v| v.parse::<u64>().ok());
        match (flag.as_str(), number) {
            ("--scenario", _) if value.is_some() => opts.scenario = value,
            ("--ticks", Some(v)) => opts.ticks = Some(v as u32),
            ("--regiments-per-player", Some(v)) => opts.per_player = Some(v as u32),
            ("--seed", Some(v)) => opts.seed = v,
            _ => usage(),
        }
    }

    let run_all = opts.scenario.is_none();
    let scripted = matches!(
        opts.scenario.as_deref(),
        None | Some("drill" | "pathing-storm")
    );
    let nav = if scripted {
        opts.nav(MAP_TILES)
    } else {
        Vec::new()
    };
    let mut failed = false;
    if run_all || opts.scenario.as_deref() == Some("drill") {
        failed |= drill(&opts, &nav);
    }
    if run_all || opts.scenario.as_deref() == Some("pathing-storm") {
        if run_all {
            println!();
        }
        failed |= pathing_storm(&opts, &nav);
    }
    if run_all || opts.scenario.as_deref() == Some("field-8000pt-2v2") {
        if run_all {
            println!();
        }
        failed |= grand_battle(&opts);
    }
    if opts.scenario.as_deref() == Some("conquest-6p") {
        failed |= conquest_six(&opts);
    }
    if opts.scenario.as_deref() == Some("big-storm") {
        failed |= big_storm(&opts);
    }
    if !run_all && !SCENARIOS.contains(&opts.scenario.as_deref().unwrap_or("")) {
        usage();
    }
    if failed {
        std::process::exit(1);
    }
}

fn usage() -> ! {
    eprintln!(
        "usage: gc_bench [--scenario {}] [--ticks N] \
         [--regiments-per-player N] [--seed N] [--open] [--no-fog] [--warn-on-time] [--bodies]",
        SCENARIOS.join("|")
    );
    std::process::exit(2);
}

impl Options {
    /// The walking grid of the map the scripted scenarios run on, `tiles`
    /// across (empty for the open plane).
    fn nav(&self, tiles: u32) -> Vec<u8> {
        if self.open {
            Vec::new()
        } else {
            ribs_map(tiles)
        }
    }

    fn map_name(&self) -> &'static str {
        if self.open {
            "open plane"
        } else {
            "ridged map"
        }
    }
}

fn new_world(seed: u64, regiments: u32, nav: &[u8], map_tiles: u32) -> World {
    let capacities = Capacities {
        regiments: regiments.max(Capacities::default().regiments),
    };
    tagged_alloc::scope(Tag::Sim, || {
        World::new(&MatchSetup {
            seed,
            capacities,
            units: &DRILL_UNITS,
            map_tiles,
            nav,
            teams: &[],
            ground: gc_sim::Ground::FLAT,
            champions: false,
            sky: gc_sim::Sky::STILL,
            generals: true,
        })
    })
}

/// Per-tick timings and allocation count for a run.
struct Timings {
    times_us: Vec<f64>,
    allocs: usize,
    bodies: Option<bodies::Bodies>,
}

impl Timings {
    fn new(ticks: u32) -> Timings {
        Timings {
            times_us: Vec::with_capacity(ticks as usize),
            allocs: 0,
            bodies: BODIES
                .load(Ordering::Relaxed)
                .then(|| bodies::Bodies::new(1024)),
        }
    }

    fn tick(&mut self, world: &mut World, commands: &[PlayerCommand]) {
        let a0 = tagged_alloc::allocation_count();
        let t0 = Instant::now();
        world.tick(commands);
        self.times_us.push(t0.elapsed().as_secs_f64() * 1e6);
        self.allocs += tagged_alloc::allocation_count() - a0;
        if let Some(b) = &mut self.bodies {
            let t0 = Instant::now();
            b.step(world);
            b.times_us.push(t0.elapsed().as_secs_f64() * 1e6);
        }
    }

    /// Print the common report; returns true if one of `budgets` was
    /// missed (see [`time_over_budget`] for the p99 tick).
    fn report(mut self, world: &World, budgets: &Budgets, warn_on_time: bool) -> bool {
        self.times_us.sort_by(f64::total_cmp);
        let pct = |p: f64| {
            let last = self.times_us.len().saturating_sub(1);
            self.times_us
                .get((last as f64 * p) as usize)
                .copied()
                .unwrap_or(0.0)
        };
        let sim_heap = tagged_alloc::live_bytes(Tag::Sim);
        let mem = gc_platform::memory::process_memory();
        println!("tick p50     {:>9.1} us", pct(0.50));
        println!(
            "tick p99     {:>9.1} us   (budget {:.0} us)",
            pct(0.99),
            budgets.p99_us
        );
        println!("tick max     {:>9.1} us", pct(1.0));
        println!(
            "sim heap     {:>9.2} MB   (budget {:.0} MB)",
            mb(sim_heap),
            mb(budgets.sim_heap)
        );
        println!("tick allocs  {:>9}      (budget 0)", self.allocs);
        if let Some(c) = mem.current {
            println!("process      {:>9.2} MB", mb(c as usize));
        }
        println!("final hash   {:#018x}", world.state_hash());
        if let Some(b) = &mut self.bodies {
            b.report(&self.times_us);
        }

        let mut failed = time_over_budget(
            "p99 tick",
            "p99 tick time over budget",
            pct(0.99),
            budgets.p99_us,
            warn_on_time,
        );
        if sim_heap > budgets.sim_heap {
            eprintln!("FAIL: simulation heap over budget");
            failed = true;
        }
        if self.allocs > 0 {
            eprintln!("FAIL: the simulation allocated during ticks");
            failed = true;
        }
        failed
    }
}

fn drill(opts: &Options, nav: &[u8]) -> bool {
    let ticks = opts.ticks.unwrap_or(12_000); // ten minutes of game time
    let per_player = opts.per_player.unwrap_or(300);
    let mut world = new_world(opts.seed, per_player * 4, nav, MAP_TILES);
    let mut drill = Drill::new(opts.seed);
    drill.regiments_per_player = per_player;
    let mut commands = Vec::with_capacity(4096);
    let mut timings = Timings::new(ticks);
    let mut most_queued = 0;
    for _ in 0..ticks {
        drill.commands_for(&world, &mut commands);
        timings.tick(&mut world, &commands);
        most_queued = most_queued.max(world.nav().queued());
    }
    let map = opts.map_name();
    println!("scenario     drill, 4 players x {per_player} regiments, {ticks} ticks, {map}");
    println!("route queue  {most_queued:>9}      (most waiting at once)");
    timings.report(&world, &BUDGETS, opts.warn_on_time)
}

fn pathing_storm(opts: &Options, nav: &[u8]) -> bool {
    // Each player's regiments stand in a block in their corner.
    let near = MAP_TILES as i32 / 8;
    let far = MAP_TILES as i32 - near;
    let corner = |player: u8| {
        (
            if player & 1 == 0 { near } else { far },
            if player & 2 == 0 { near } else { far },
        )
    };
    storm(
        opts,
        nav,
        &Storm {
            name: "pathing-storm",
            tiles: MAP_TILES,
            players: 4,
            per_player: opts.per_player.unwrap_or(30),
            corner: &corner,
            budgets: &BUDGETS,
            wait_budget: STORM_WAIT_BUDGET,
        },
    )
}

/// The pathing storm on the biggest map: six players' regiments, each
/// player's in a block near its corner (or edge), all ordered to the far
/// side in the same tick. Held to the big-map budgets.
fn big_storm(opts: &Options) -> bool {
    let nav = opts.nav(CONQUEST_TILES);
    // The drill's corners: four, then the middle of two edges.
    let mut drill = Drill::new(opts.seed);
    drill.map_tiles = CONQUEST_TILES as i32;
    storm(
        opts,
        &nav,
        &Storm {
            name: "big-storm",
            tiles: CONQUEST_TILES,
            players: 6,
            per_player: opts.per_player.unwrap_or(60),
            corner: &|player| drill.corner(player),
            budgets: &BIG_MAP_BUDGETS,
            wait_budget: BIG_STORM_WAIT_BUDGET,
        },
    )
}

/// A pathing storm: `players` x `per_player` regiments on a `tiles`-tile
/// map, each player's standing in a block about its `corner`, all ordered
/// across the map in the same tick; the last regiment must have its route
/// within `wait_budget` ticks.
struct Storm<'a> {
    name: &'a str,
    tiles: u32,
    players: u8,
    per_player: u32,
    corner: &'a dyn Fn(u8) -> (i32, i32),
    budgets: &'a Budgets,
    wait_budget: u32,
}

fn storm(opts: &Options, nav: &[u8], storm: &Storm) -> bool {
    let &Storm {
        name,
        tiles,
        players,
        per_player,
        corner,
        budgets,
        wait_budget,
    } = storm;
    let ticks = opts.ticks.unwrap_or(1_200);
    let mut world = new_world(opts.seed, per_player * u32::from(players), nav, tiles);
    // ...and the far one: across the middle.
    let opposite = |player: u8| {
        let (x, y) = corner(player);
        (tiles as i32 - x, tiles as i32 - y)
    };
    let mut spawns = Vec::new();
    for player in 0..players {
        let (cx, cy) = corner(player);
        for k in 0..per_player as i32 {
            spawns.push(PlayerCommand {
                player,
                command: Command::SpawnRegiment {
                    unit: u16::from(player % 4),
                    position: FxVec2::from_ints(cx + (k % 6) * 8 - 20, cy + (k / 6) * 6 - 15),
                    facing: NORTH,
                },
            });
        }
    }
    let mut timings = Timings::new(ticks);
    timings.tick(&mut world, &spawns);
    let orders: Vec<_> = world
        .regiments
        .iter()
        .map(|r| {
            let (cx, cy) = opposite(r.owner);
            let k = r.handle.index as i32;
            PlayerCommand {
                player: r.owner,
                command: Command::MoveTo {
                    regiment: r.handle,
                    target: FxVec2::from_ints(cx + (k % 6) * 8 - 20, cy + (k / 6 % 5) * 6 - 15),
                    facing: None,
                    files: 0,
                    pace: Fx::ZERO,
                    brigade: 0,
                },
            }
        })
        .collect();
    timings.tick(&mut world, &orders);
    let (mut wait, mut stood) = (None, None);
    for t in 1..ticks.saturating_sub(1) {
        if stood.is_none() && world.nav().standing_for_routes() == 0 {
            stood = Some(t);
        }
        if wait.is_none() && world.nav().queued() == 0 {
            wait = Some(t);
        }
        timings.tick(&mut world, &[]);
    }
    let wait = wait.unwrap_or(u32::MAX);
    let stood = stood.unwrap_or(u32::MAX);
    println!(
        "scenario     {name}, {} regiments ordered across the {tiles}-tile map at once, {ticks} ticks",
        per_player * u32::from(players)
    );
    println!(
        "route wait   {wait:>9} ticks (budget {wait_budget}; last regiment's wait for its own route)"
    );
    println!("standing     {stood:>9} ticks (until the last regiment set off)");
    let mut failed = timings.report(&world, budgets, opts.warn_on_time);
    if wait > wait_budget {
        eprintln!("FAIL: routes took too long to find");
        failed = true;
    }
    failed
}

fn grand_battle(opts: &Options) -> bool {
    let replay = Replay::decode(GRAND_BATTLE).expect("the grand battle replay is built in");
    let ticks = opts.ticks.unwrap_or(replay.ticks).min(replay.ticks);
    let mut world = tagged_alloc::scope(Tag::Sim, || replay.new_world());
    let mut timings = Timings::new(ticks);
    let mut most_in_melee = (0, 0);
    let (mut regiments, mut soldiers) = (0, 0);
    let last_check = replay
        .checkpoints
        .iter()
        .rev()
        .find(|&&(t, _)| t <= ticks)
        .copied();
    let mut golden = None;
    for tick in 0..ticks {
        timings.tick(&mut world, replay.commands_at(tick));
        if tick == 0 {
            regiments = world.regiments.len();
            soldiers = world
                .regiments
                .iter()
                .map(|r| u32::from(r.models))
                .sum::<u32>();
        }
        let in_melee: u32 = world
            .regiments
            .iter()
            .filter(|r| r.engaged)
            .map(|r| u32::from(r.models))
            .sum();
        if in_melee > most_in_melee.0 {
            most_in_melee = (in_melee, tick + 1);
        }
        if let Some((t, hash)) = last_check
            && t == tick + 1
        {
            golden = Some(world.state_hash() == hash);
        }
    }
    let at = most_in_melee.1 / gc_sim::TICKS_PER_SECOND;
    println!(
        "scenario     field-8000pt-2v2, replayed: {regiments} regiments, {soldiers} soldiers, \
         {ticks} ticks, {}-tile map",
        replay.map_tiles
    );
    println!(
        "in melee     {:>9}      (most soldiers fighting at once, at {}:{:02})",
        most_in_melee.0,
        at / 60,
        at % 60
    );
    if golden == Some(false) {
        // Not a failure here: `gc_replay verify` is the determinism check.
        println!("note         the simulation no longer plays this replay as recorded");
    }
    timings.report(&world, &BUDGETS, opts.warn_on_time)
}

/// Six players in Conquest on the largest map, in fog of war unless
/// `--no-fog`: the drill's orders, and buildings round each corner.
fn conquest_six(opts: &Options) -> bool {
    const PLAYERS: u8 = 6;
    const BUILDINGS_PER_PLAYER: i32 = 40;
    let ticks = opts.ticks.unwrap_or(6_000); // five minutes of game time
    let per_player = opts.per_player.unwrap_or(100);
    let nav = opts.nav(CONQUEST_TILES);
    let hall = BuildingStats {
        role: Role::Main,
        tier: 1,
        upgrades_from: None,
        cost_grub: 0,
        cost_marrow: 0,
        build_ticks: 1,
        hp: 3000,
        armour: Armour::Fortified,
        width: 3,
        depth: 3,
        supply: 10,
        flags: 0,
        attack: None,
        field: 0,
        tunes: None,
        links: 0,
        twist: gc_sim::structures::WallTwist::None,
        trap: gc_sim::structures::Trap::None,
    };
    let buildings = [
        hall,
        BuildingStats {
            role: Role::Housing,
            width: 2,
            depth: 2,
            ..hall
        },
        BuildingStats {
            role: Role::Defence,
            width: 2,
            depth: 2,
            ..hall
        },
    ];
    let fog = !opts.no_fog;
    let mut world = new_world(
        opts.seed,
        per_player * u32::from(PLAYERS),
        &nav,
        CONQUEST_TILES,
    );
    let set_up = tagged_alloc::scope(Tag::Sim, || {
        world.conquest(&ConquestSetup {
            buildings: &buildings,
            structures: 512,
            victories: Victories {
                annihilation: fog,
                heart: false,
            },
            ..ConquestSetup::default()
        })
    });
    assert!(set_up);
    let mut drill = Drill::new(opts.seed);
    drill.players = PLAYERS;
    drill.regiments_per_player = per_player;
    drill.map_tiles = CONQUEST_TILES as i32;
    let mut commands = Vec::with_capacity(4096);
    // Each player's buildings in rows south of where its regiments start
    // (the drill's corners): a hall, then houses and a tower in every five.
    let mut setup = Vec::new();
    for player in 0..PLAYERS {
        let (cx, cy) = drill.corner(player);
        for k in 0..BUILDINGS_PER_PLAYER {
            let building = match k {
                0 => 0,
                k if k % 5 == 0 => 2,
                _ => 1,
            };
            let tile = (cx - 40 + (k % 10) * 8, cy + 45 + (k / 10) * 8);
            setup.push(PlayerCommand {
                player,
                command: Command::SpawnStructure {
                    building,
                    tile: (tile.0 as i16, tile.1 as i16),
                    turn: 0,
                },
            });
        }
    }
    // One building goes up each tick at first, as players lay them one by
    // one; each changes the walking grid.
    let mut setup = setup.into_iter();
    // A tick a building goes up in changes the walking grid, which may
    // allocate; it is held to its own budget, and every other tick to the
    // big-map budgets.
    let mut timings = Timings::new(ticks);
    let mut laid_us = Vec::new();
    let standing = |w: &World| w.structures().map_or(0, |s| s.iter().count());
    for _ in 0..ticks {
        drill.commands_for(&world, &mut commands);
        commands.extend(setup.next());
        let (before, allocs) = (standing(&world), timings.allocs);
        timings.tick(&mut world, &commands);
        if standing(&world) > before {
            laid_us.extend(timings.times_us.pop());
            timings.allocs = allocs;
        }
    }
    let standing = standing(&world);
    let map = opts.map_name();
    println!(
        "scenario     conquest-6p, {PLAYERS} players x {per_player} regiments, {standing} buildings, \
         {ticks} ticks, {CONQUEST_TILES}-tile {map}, {}",
        if fog { "fog of war" } else { "no fog" }
    );
    laid_us.sort_by(f64::total_cmp);
    let worst = laid_us.last().copied().unwrap_or(0.0);
    println!(
        "laying       {:>9.1} us   (typical tick a building went up in; worst {worst:.1} us, \
         budget {LAYING_BUDGET_US:.0} us)",
        laid_us.get(laid_us.len() / 2).copied().unwrap_or(0.0)
    );
    let mut failed = time_over_budget(
        "worst laying tick",
        "a building took too long to go up",
        worst,
        LAYING_BUDGET_US,
        opts.warn_on_time,
    );
    failed |= timings.report(&world, &BIG_MAP_BUDGETS, opts.warn_on_time);
    failed
}

/// Whether a wall-clock time over its budget fails the run: it must be over
/// by more than [`TIME_MARGIN`], and never with `warn_on_time` (a runner
/// whose clock is too noisy to gate on, like CI's macOS one, where one
/// scheduling spike can slow a single tick). Otherwise it warns, as a GitHub
/// Actions annotation so the warning shows on the run.
fn time_over_budget(what: &str, fail: &str, us: f64, budget_us: f64, warn_on_time: bool) -> bool {
    if us <= budget_us {
        return false;
    }
    let limit = budget_us * TIME_MARGIN;
    if !warn_on_time && us > limit {
        eprintln!("FAIL: {fail} (fails over {limit:.0} us)");
        return true;
    }
    let why = if warn_on_time {
        "not gated on this runner"
    } else {
        "within the margin for a slow runner"
    };
    println!(
        "::warning title=gc_bench::{what} {us:.0} us over the {budget_us:.0} us budget ({why})"
    );
    false
}

fn mb(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}
