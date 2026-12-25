//! Dams (docs/39-water-engine.md, section 10): a dam drawn across a stretch
//! of river holds back a reservoir once every tile over the river is
//! finished, its spillway lets a front go, a breach bursts it, and a
//! battered full dam strains until it falls.

use core::ops::Range;
use gc_fixed::{Fx, FxVec2};
use gc_sim::StructureHandle;
use gc_sim::clearing::ClearStyle;
use gc_sim::drawn::DrawnPath;
use gc_sim::events::Event;
use gc_sim::nav::{BLOCKED, CELLS_PER_TILE};
use gc_sim::rivers::dams::{COOLDOWN_SECONDS, DAM_CREST, FILL_SECONDS};
use gc_sim::rivers::debris::{Kind, Seen};
use gc_sim::rivers::{Band, Front};
use gc_sim::scenario::{DRILL_UNITS, NORTH};
use gc_sim::sky::{Spell, Weather, WeatherKind};
use gc_sim::structures::{Armour, DROP_OFF_GRUB, GATE, LINE, Refusal, Role};
use gc_sim::{
    BuildingStats, Capacities, Command, ConquestSetup, ConquestUnit, Cover, Flow, Ground, Growth,
    MatchSetup, PlayerCommand, RegimentHandle, UnitStats, World,
};

const MAP: i32 = 64;
const SECOND: u32 = gc_sim::TICKS_PER_SECOND;
const WATER: u16 = 256;
const START_GRUB: u32 = 5_000;
/// The low ground beside the river, when it is floodplain: a little above
/// the river's line (floodplain lies under a tile above it).
const PLAIN: u16 = WATER + 32;
/// A river running east off the map, with a ford near its top.
const RIVER: core::ops::Range<i32> = 30..34;
const FORD: core::ops::Range<i32> = 4..7;
/// A wood on the north bank, its last row beside the river.
const WOOD_X: core::ops::Range<i32> = 40..44;
const WOOD_Y: core::ops::Range<i32> = 27..30;
/// The dam's middle column, below the ford in the same stretch.
const DAM_X: i32 = 11;
const DAM_HP: u16 = 300;
const HOUSE_HP: u16 = 300;
/// Buildings 4 to 8, after the dam.
const PALISADE: u16 = 4;
const STONE: u16 = 5;
const BANK: u16 = 6;
const CHANNEL: u16 = 7;
const GATEHOUSE: u16 = 8;

/// How a test's map is laid out.
#[derive(Clone, Copy)]
struct Land {
    style: ClearStyle,
    seed: u64,
    spells: &'static [Spell],
    /// Tiles along each side (the river runs east off the west edge).
    map: i32,
    /// The fords across the river, by column.
    fords: &'static [Range<i32>],
    /// Whether the land near the river is low floodplain.
    plain: bool,
    wooded: bool,
    /// Whether the building table holds the dam (as building 3).
    dam: bool,
    /// The players' teams (none: a lone player).
    teams: &'static [u8],
}

/// The usual map: a 64-tile river with a ford in the top stretch, wooded,
/// and the dam in the building table.
fn base() -> Land {
    Land {
        style: ClearStyle::STANDARD,
        seed: 5,
        spells: &[],
        map: MAP,
        fords: &[FORD],
        plain: false,
        wooded: true,
        dam: true,
        teams: &[],
    }
}

fn river(y: i32) -> bool {
    RIVER.contains(&y)
}

fn world(style: ClearStyle) -> World {
    land(Land { style, ..base() })
}

fn land(l: Land) -> World {
    let ford = |x: i32, y: i32| river(y) && l.fords.iter().any(|f| f.contains(&x));
    let near = |y: i32| !river(y) && (RIVER.start - 6..RIVER.end + 6).contains(&y);
    let heights: Vec<u16> = (0..l.map * l.map)
        .map(|i| {
            let (x, y) = (i % l.map, i / l.map);
            match () {
                _ if ford(x, y) => WATER - 40,
                _ if river(y) => 20,
                _ if l.plain && near(y) => PLAIN,
                _ => WATER + 300,
            }
        })
        .collect();
    let side = l.map * CELLS_PER_TILE;
    let nav: Vec<u8> = (0..side * side)
        .map(|c| {
            let (x, y) = (c % side / CELLS_PER_TILE, c / side / CELLS_PER_TILE);
            match () {
                _ if ford(x, y) => 3,
                _ if river(y) => BLOCKED,
                _ => 1,
            }
        })
        .collect();
    let flow: Vec<u8> = (0..l.map * l.map)
        .map(|i| {
            if river(i / l.map) {
                Flow::byte(gc_fixed::Angle(0), 2)
            } else {
                0
            }
        })
        .collect();
    let n = (l.map * l.map) as usize;
    let mut cover = vec![Cover::Open as u8; n];
    let mut growth = vec![Growth::Open as u8; n];
    for y in WOOD_Y.filter(|_| l.wooded) {
        for x in WOOD_X {
            let i = (y * l.map + x) as usize;
            cover[i] = Cover::Wood as u8;
            growth[i] = Growth::Woods as u8;
        }
    }
    let worker = UnitStats {
        models: 1,
        files: 1,
        turn_rate: 180 * 65_536 / 360,
        ..DRILL_UNITS[0]
    };
    let ram = UnitStats {
        mass: gc_sim::Mass::Heavy,
        ..DRILL_UNITS[0]
    };
    let mut w = World::new(&MatchSetup {
        seed: l.seed,
        capacities: Capacities { regiments: 16 },
        units: &[worker, DRILL_UNITS[0], ram],
        map_tiles: l.map as u32,
        nav: &nav,
        teams: l.teams,
        ground: Ground {
            heights: &heights,
            water_level: WATER,
            cover: &cover,
            growth: &growth,
            footing: &[],
            flow: &flow,
            water_levels: &[],
        },
        champions: false,
        sky: gc_sim::Sky {
            spells: l.spells,
            ..gc_sim::Sky::STILL
        },
        generals: true,
    });
    let mut start = [(0, 0); gc_sim::MAX_PARTIES];
    start[0] = (START_GRUB, 0);
    // Building 0 is the hall, 1 a bridge, 2 a house, 3 the dam.
    let hall = BuildingStats {
        role: Role::Main,
        tier: 1,
        upgrades_from: None,
        cost_grub: 60,
        cost_marrow: 0,
        build_ticks: 100,
        hp: 600,
        armour: Armour::Structure,
        width: 3,
        depth: 3,
        supply: 10,
        flags: DROP_OFF_GRUB,
        attack: None,
        field: 0,
        tunes: None,
        links: 0,
        twist: gc_sim::structures::WallTwist::None,
        trap: gc_sim::structures::Trap::None,
    };
    let bridge = BuildingStats {
        role: Role::Bridge,
        cost_grub: 12,
        build_ticks: 20,
        hp: DAM_HP,
        width: 1,
        depth: 1,
        flags: LINE,
        supply: 0,
        ..hall
    };
    let house = BuildingStats {
        role: Role::Housing,
        cost_grub: 10,
        build_ticks: 20,
        hp: HOUSE_HP,
        width: 1,
        depth: 1,
        flags: 0,
        supply: 0,
        ..hall
    };
    let dam = BuildingStats {
        role: Role::Dam,
        cost_grub: 10,
        cost_marrow: 0,
        build_ticks: 20,
        hp: DAM_HP,
        width: 1,
        depth: 1,
        flags: LINE,
        supply: 0,
        ..hall
    };
    let mut table = vec![hall, bridge, house];
    if l.dam {
        table.push(dam);
        let line = |role, upgrades_from| BuildingStats {
            role,
            upgrades_from,
            flags: LINE,
            ..house
        };
        table.extend([
            line(Role::Wall, None),
            line(Role::Wall, Some(PALISADE)),
            line(Role::Bank, None),
            line(Role::Channel, None),
            BuildingStats {
                role: Role::Wall,
                flags: GATE,
                depth: 3,
                ..house
            },
        ]);
    }
    assert!(w.conquest(&ConquestSetup {
        buildings: &table,
        units: &[
            ConquestUnit {
                worker: true,
                supply: 1,
                tier: 1,
                clearing: l.style,
                ..ConquestUnit::default()
            },
            ConquestUnit {
                supply: 1,
                tier: 1,
                clearing: l.style,
                ..ConquestUnit::default()
            },
            ConquestUnit {
                supply: 1,
                tier: 1,
                engine: Some(gc_sim::siege_kit::Engine::Ram),
                ..ConquestUnit::default()
            },
        ],
        structures: 512,
        start,
        ..ConquestSetup::default()
    }));
    w
}

fn order(w: &mut World, command: Command) -> bool {
    w.tick(&[PlayerCommand { player: 0, command }])
        .commands_applied
        == 1
}

/// A worker regiment (unit 0) for player 0 at tile `(x, y)`.
fn worker(w: &mut World, x: i32, y: i32) -> RegimentHandle {
    spawn(w, 0, 0, FxVec2::from_ints(x, y))
}

/// A regiment of `unit` for `player` standing at `at`.
fn spawn(w: &mut World, player: u8, unit: u16, at: FxVec2) -> RegimentHandle {
    let before: Vec<_> = w.regiments.iter().map(|r| r.handle).collect();
    let r = w.tick(&[PlayerCommand {
        player,
        command: Command::SpawnRegiment {
            unit,
            position: at,
            facing: NORTH,
        },
    }]);
    assert_eq!(r.commands_applied, 1);
    (w.regiments.iter().map(|r| r.handle))
        .find(|h| !before.contains(h))
        .unwrap()
}

fn run(w: &mut World, seconds: u32) {
    for _ in 0..seconds * SECOND {
        w.tick(&[]);
    }
}

/// The hall for the dams' tier.
fn hall(w: &mut World) {
    assert!(order(
        w,
        Command::SpawnStructure {
            building: 0,
            tile: (30, 10),
            turn: 0,
        }
    ));
}

/// Draw a dam across the river at column `x`, with a worker, and return
/// the worker. The dam is the rivers' `k`th once laid, where `k` is how many
/// were before it.
fn lay(w: &mut World, x: i32) -> RegimentHandle {
    let k = w.flood().rivers().dams().len();
    let hand = worker(w, x, RIVER.start - 2);
    let c = |v: i32| (2 * v + 1) as i16;
    let path = DrawnPath::new(
        &[(c(x), c(RIVER.start - 2)), (c(x), c(RIVER.end + 1))],
        |_| true,
    )
    .unwrap();
    assert!(order(
        w,
        Command::DrawLine {
            regiment: Some(hand),
            building: 3,
            path,
            width: 3,
        }
    ));
    assert_eq!(
        w.flood().rivers().dams().len(),
        k + 1,
        "on the rivers' list"
    );
    hand
}

/// Run until dam `k` holds (give up after five minutes).
fn holds(w: &mut World, k: usize) {
    for _ in 0..300 {
        run(w, 1);
        if w.flood().rivers().dams()[k].holding() {
            return;
        }
    }
    panic!("dam {k} never holds");
}

/// Draw and build a dam across the river at [`DAM_X`], 3 deep, with a
/// worker. Returns the worker.
fn dam(w: &mut World) -> RegimentHandle {
    dam_at(w, DAM_X)
}

/// Draw and build a dam across the river at column `x`, with the hall up
/// for the tier. Returns the worker.
fn dam_at(w: &mut World, x: i32) -> RegimentHandle {
    hall(w);
    let hand = lay(w, x);
    holds(w, 0);
    hand
}

fn level_of(w: &World, k: usize) -> u16 {
    w.flood().rivers().dam_level(k)
}

fn level(w: &World) -> u16 {
    level_of(w, 0)
}

fn dam_tile(w: &World, k: usize) -> StructureHandle {
    w.flood().rivers().dams()[k].tiles()[0]
}

fn structure_at(w: &World, at: (i32, i32)) -> Option<StructureHandle> {
    (w.structures()?.iter())
        .find(|v| v.tile == at)
        .map(|v| v.handle)
}

fn hp_at(w: &World, at: (i32, i32)) -> Option<u32> {
    (w.structures()?.iter())
        .find(|v| v.tile == at)
        .map(|v| v.hp)
}

fn hp_of(w: &World, h: StructureHandle) -> Option<u32> {
    (w.structures()?.iter())
        .find(|v| v.handle == h)
        .map(|v| v.hp)
}

/// Seconds till dam `k`'s reservoir is full (at most ten minutes).
fn seconds_to_full(w: &mut World, k: usize) -> u32 {
    let mut s = 0;
    while level_of(w, k) < DAM_CREST && s < 600 {
        run(w, 1);
        s += 1;
    }
    s
}

/// Open (or shut) dam `k`'s spillway. Returns the band of the front it
/// lets go, if it opened.
fn spill(w: &mut World, k: usize, open: bool) -> Option<Band> {
    let structure = dam_tile(w, k);
    w.tick(&[PlayerCommand {
        player: 0,
        command: Command::Spillway { structure, open },
    }]);
    w.events().iter().find_map(|e| match e {
        Event::Spillway { band, .. } => Some(*band),
        _ => None,
    })
}

/// The band of a dam burst told this tick, if one was (`Some(None)` for a
/// burst with no front).
fn burst_told(w: &World) -> Option<Option<Band>> {
    w.events().iter().find_map(|e| match e {
        Event::DamBurst { band, .. } => Some(*band),
        _ => None,
    })
}

fn strain_told(w: &World) -> bool {
    w.events()
        .iter()
        .any(|e| matches!(e, Event::DamStrained { .. }))
}

/// Run up to `seconds`, stopping at the tick a dam burst is told.
fn until_burst(w: &mut World, seconds: u32) -> Option<Option<Band>> {
    for _ in 0..seconds * SECOND {
        w.tick(&[]);
        if let Some(band) = burst_told(w) {
            return Some(band);
        }
    }
    None
}

/// Take the tile at `at` away, and run till the dam breaks (if it does):
/// the band told.
fn breach(w: &mut World, at: (i32, i32)) -> Option<Option<Band>> {
    let structure = structure_at(w, at).expect("a tile there");
    let r = w.tick(&[PlayerCommand {
        player: 0,
        command: Command::RemoveStructure { structure },
    }]);
    assert_eq!(r.commands_applied, 1);
    burst_told(w).or_else(|| until_burst(w, 3))
}

fn pieces(w: &World) -> impl Iterator<Item = Seen> + '_ {
    w.flood().rivers().debris().pieces(MAP)
}

/// Batter dam 0's walkway tile over the river (its middle column, the first
/// row over the water) with an enemy on the deck until it is under half its
/// hit points, then take the enemy away. Returns the tile.
fn batter(w: &mut World) -> StructureHandle {
    let target = structure_at(w, (DAM_X, RIVER.start + 1)).expect("a tile over the river");
    let at = FxVec2::new(
        Fx::from_int(DAM_X) + Fx::HALF,
        Fx::from_int(RIVER.start) + Fx::HALF,
    );
    let enemy = spawn(w, 1, 1, at);
    let hit = w.tick(&[PlayerCommand {
        player: 1,
        command: Command::AttackStructure {
            regiment: enemy,
            structure: target,
        },
    }]);
    assert_eq!(hit.commands_applied, 1);
    for _ in 0..600 {
        if hp_of(w, target).is_some_and(|hp| hp * 2 < u32::from(DAM_HP)) {
            break;
        }
        run(w, 1);
    }
    let stop = w.tick(&[PlayerCommand {
        player: 1,
        command: Command::RemoveRegiment { regiment: enemy },
    }]);
    assert_eq!(stop.commands_applied, 1);
    target
}

/// A downpour all match long: fixed weather, so no fronts.
const DOWNPOUR: &[Spell] = &[Spell {
    at: 0,
    weather: Weather {
        kind: WeatherKind::Rain,
        strength: 255,
        cloud: 255,
        wind: (0, 0),
    },
}];

/// Changing weather: a storm ten seconds in.
const CHANGING: &[Spell] = &[
    Spell {
        at: 0,
        weather: Weather::FAIR,
    },
    Spell {
        at: 10 * SECOND,
        weather: Weather {
            kind: WeatherKind::Rain,
            strength: 255,
            cloud: 255,
            wind: (0, 0),
        },
    },
    Spell {
        at: 4 * 60 * SECOND,
        weather: Weather::FAIR,
    },
];

#[test]
fn a_dam_fills_to_its_crest_and_no_higher() {
    let mut w = world(ClearStyle::STANDARD);
    dam(&mut w);
    run(&mut w, (FILL_SECONDS / 2) as u32);
    let half = level(&w);
    assert!(half > DAM_CREST / 4 && half < DAM_CREST, "half way: {half}");
    run(&mut w, FILL_SECONDS as u32);
    assert_eq!(level(&w), DAM_CREST, "full");
    run(&mut w, 60);
    assert_eq!(level(&w), DAM_CREST, "and no higher");
    // The reservoir drowns the ford on its stretch.
    assert!(
        w.flood()
            .rivers()
            .threatened()
            .iter()
            .any(|&(y, x)| FORD.contains(&x) && river(y)),
        "the ford above is drowned"
    );
}

#[test]
fn the_spillway_lets_a_front_go_and_cools_down() {
    let mut w = world(ClearStyle::STANDARD);
    dam(&mut w);
    let tile = dam_tile(&w, 0);
    // Too low at first.
    assert_eq!(w.spillway_refusal(0, tile, true), Some(Refusal::Low));
    assert_eq!(w.spillway_refusal(1, tile, true), Some(Refusal::Unknown));
    run(&mut w, FILL_SECONDS as u32 + 30);
    assert_eq!(w.spillway_refusal(0, tile, true), None);
    w.tick(&[PlayerCommand {
        player: 0,
        command: Command::Spillway {
            structure: tile,
            open: true,
        },
    }]);
    assert!(
        w.events().iter().any(|e| matches!(
            e,
            Event::Spillway {
                band: Band::Major,
                ..
            }
        )),
        "a full dam lets a Major go"
    );
    assert!(w.flood().rivers().fronts().any(Front::from_dam));
    run(&mut w, (gc_sim::rivers::dams::SPILL_SECONDS + 5) as u32);
    assert!(level(&w) < DAM_CREST / 3, "drained: {}", level(&w));
    assert!(order(
        &mut w,
        Command::Spillway {
            structure: tile,
            open: false
        }
    ));
    assert_eq!(w.spillway_refusal(0, tile, true), Some(Refusal::Low));
    run(&mut w, u32::from(COOLDOWN_SECONDS));
    assert_ne!(w.spillway_refusal(0, tile, true), Some(Refusal::Cooling));
}

#[test]
fn a_full_dam_that_breaks_lets_a_catastrophic_front_go() {
    let mut w = world(ClearStyle::STANDARD);
    dam(&mut w);
    run(&mut w, FILL_SECONDS as u32 + 30);
    // Knock out a tile over the river.
    let over = (w.structures().unwrap().iter())
        .find(|v| v.tile == (DAM_X, RIVER.start + 1))
        .map(|v| v.handle)
        .expect("a tile over the river");
    assert!(order(&mut w, Command::RemoveStructure { structure: over }));
    let mut burst = None;
    for _ in 0..2 * SECOND {
        w.tick(&[]);
        if let Some(Event::DamBurst { band, .. }) = w
            .events()
            .iter()
            .find(|e| matches!(e, Event::DamBurst { .. }))
        {
            burst = Some(*band);
        }
    }
    assert_eq!(burst, Some(Some(Band::Catastrophic)));
    assert!(w.flood().rivers().dams().is_empty(), "struck off");
    let rubble = pieces(&w).filter(|p| p.kind == Kind::Rubble).count();
    assert!(rubble > 0, "rubble went in");
}

#[test]
fn the_reservoir_fills_faster_in_rain_than_dry() {
    let mut dry = world(ClearStyle::STANDARD);
    dam(&mut dry);
    let dry_s = seconds_to_full(&mut dry, 0);
    let mut wet = land(Land {
        spells: DOWNPOUR,
        ..base()
    });
    // Rain soaks the ground over some five minutes; the dam goes up on
    // soft ground.
    run(&mut wet, 300);
    dam(&mut wet);
    let wet_s = seconds_to_full(&mut wet, 0);
    let fill = FILL_SECONDS as u32;
    // From empty on the flow it holds back alone, about FILL_SECONDS.
    assert!(dry_s.abs_diff(fill) <= fill / 10, "dry: {dry_s} s");
    // A downpour fills it at least a third faster.
    assert!(
        wet_s * 3 <= fill * 2,
        "wet: {wet_s} s against dry {dry_s} s"
    );
}

#[test]
fn a_full_reservoir_shuts_its_ford_and_drowns_a_building_on_its_floodplain() {
    let mut w = land(Land {
        plain: true,
        ..base()
    });
    // A house on the low bank, in the dam's stretch.
    let at = (3, RIVER.start - 3);
    assert!(w.flood().rivers().on_floodplain(at.0, at.1), "floodplain");
    assert!(order(
        &mut w,
        Command::SpawnStructure {
            building: 2,
            tile: (at.0 as i16, at.1 as i16),
            turn: 0,
        }
    ));
    run(&mut w, 2);
    let before = hp_at(&w, at).expect("a house");
    dam(&mut w);
    let ford = (5, RIVER.start + 1);
    assert!(
        !w.flood().rivers().shuts(ford.0, ford.1),
        "ford open at first"
    );
    run(&mut w, FILL_SECONDS as u32 + 30);
    assert!(w.flood().rivers().shuts(ford.0, ford.1), "ford shut");
    assert!(w.flood().rivers().shuts(at.0, at.1), "floodplain shut");
    run(&mut w, 10);
    let now = hp_at(&w, at);
    assert!(
        now.is_none_or(|hp| hp < before),
        "the house drowns: {now:?} of {before}"
    );
}

#[test]
fn the_stretches_running_into_a_reservoir_stand_at_least_half_its_level() {
    // The ford sits above the dam, in the dam's stretch.
    let mut w = land(Land {
        fords: core::slice::from_ref(&(20..24)),
        ..base()
    });
    let dam_x = 27;
    let rivers = w.flood().rivers();
    let dam_stretch = rivers.stretch_at(dam_x, RIVER.start + 1).unwrap();
    let up = rivers.stretch_at(8, RIVER.start + 1).unwrap();
    assert_eq!(rivers.below(up), Some(dam_stretch), "the top runs into it");
    dam_at(&mut w, dam_x);
    run(&mut w, FILL_SECONDS as u32 + 30);
    let level = level(&w);
    assert_eq!(level, DAM_CREST);
    let swell = w.flood().rivers().swell(8, RIVER.start + 1);
    assert!(
        swell >= level / 2,
        "backwater {swell} against level {level}"
    );
}

#[test]
fn a_front_from_an_upstream_spillway_stops_at_a_closed_dam_and_fills_it() {
    // Two dams three stretches apart on a 128-tile river.
    let mut w = land(Land {
        map: 128,
        fords: &[4..7, 52..56, 70..74],
        ..base()
    });
    hall(&mut w);
    lay(&mut w, 11);
    holds(&mut w, 0);
    // The lower dam goes up a while after the upper one, so it is not full
    // when the front reaches it.
    run(&mut w, 90);
    lay(&mut w, 60);
    holds(&mut w, 1);
    seconds_to_full(&mut w, 0);
    assert!(spill(&mut w, 0, true).is_some());
    let before = level_of(&w, 1);
    assert!(before < DAM_CREST, "the lower dam is not full: {before}");
    // The front comes down on the ford above the lower dam, and fills the
    // dam. The ford below stays open until the dam is full (after which
    // water over the crest goes on down the river).
    let mut above = false;
    for _ in 0..60 * SECOND {
        w.tick(&[]);
        above |= (w.flood().rivers().threatened().iter()).any(|&(_, x)| (52..56).contains(&x));
        if level_of(&w, 1) < DAM_CREST {
            assert!(
                !w.flood().rivers().shuts(71, RIVER.start + 1),
                "the ford below stays open"
            );
        }
    }
    assert!(above, "the front came down on the ford above the lower dam");
    assert_eq!(level_of(&w, 1), DAM_CREST, "and filled the lower dam");
}

#[test]
fn a_front_passes_a_full_dam() {
    let mut w = land(Land {
        map: 128,
        fords: &[4..7, 52..56, 70..74],
        ..base()
    });
    hall(&mut w);
    lay(&mut w, 11);
    holds(&mut w, 0);
    lay(&mut w, 60);
    holds(&mut w, 1);
    for _ in 0..600 {
        if level_of(&w, 0) == DAM_CREST && level_of(&w, 1) == DAM_CREST {
            break;
        }
        run(&mut w, 1);
    }
    assert_eq!(level_of(&w, 1), DAM_CREST, "the lower dam is full");
    assert!(spill(&mut w, 0, true).is_some());
    let mut below = false;
    for _ in 0..90 * SECOND {
        w.tick(&[]);
        below |= (w.flood().rivers().threatened().iter()).any(|&(_, x)| (70..74).contains(&x));
    }
    assert!(below, "the front runs on past the full dam");
    assert_eq!(level_of(&w, 1), DAM_CREST, "and the dam stays full");
}

/// The band of the front a spillway lets go at a reservoir level of `target`.
fn band_at(target: u16) -> Band {
    let mut w = world(ClearStyle::STANDARD);
    dam(&mut w);
    while level(&w) < target {
        run(&mut w, 1);
    }
    spill(&mut w, 0, true).expect("the spillway opens")
}

#[test]
fn the_spillway_front_is_as_big_as_the_level_it_lets_go() {
    assert_eq!(band_at(DAM_CREST / 3), Band::Minor, "a third full");
    assert_eq!(band_at(DAM_CREST * 2 / 3), Band::Flood, "two thirds full");
    assert_eq!(band_at(DAM_CREST), Band::Major, "full");
}

#[test]
fn the_spillway_refuses_when_busy_cooling_or_not_a_dam() {
    let mut w = world(ClearStyle::STANDARD);
    dam(&mut w);
    run(&mut w, FILL_SECONDS as u32 + 30);
    let tile = dam_tile(&w, 0);
    assert_eq!(w.spillway_refusal(0, tile, true), None);
    assert!(spill(&mut w, 0, true).is_some());
    assert_eq!(
        w.spillway_refusal(0, tile, true),
        Some(Refusal::Busy),
        "already open"
    );
    assert!(spill(&mut w, 0, false).is_none(), "shut again");
    assert_eq!(
        w.spillway_refusal(0, tile, true),
        Some(Refusal::Cooling),
        "cooling down"
    );
    run(&mut w, u32::from(COOLDOWN_SECONDS) + 2);
    assert_eq!(w.spillway_refusal(0, tile, true), None, "cooled");
    let hall = structure_at(&w, (30, 10)).expect("the hall");
    assert_eq!(
        w.spillway_refusal(0, hall, true),
        Some(Refusal::Unknown),
        "the hall is not a dam"
    );
}

#[test]
fn a_burst_under_a_third_full_gives_no_front_but_rubble() {
    let mut w = world(ClearStyle::STANDARD);
    dam(&mut w);
    while level(&w) < DAM_CREST / 4 {
        run(&mut w, 1);
    }
    assert!(level(&w) < DAM_CREST / 3, "under a third: {}", level(&w));
    assert_eq!(
        breach(&mut w, (DAM_X, RIVER.start + 1)),
        Some(None),
        "told of a burst with no front"
    );
    assert!(
        !w.flood().rivers().fronts().any(Front::from_dam),
        "no front"
    );
    assert!(w.flood().rivers().dams().is_empty(), "struck off");
    assert!(pieces(&w).any(|p| p.kind == Kind::Rubble), "rubble went in");
}

#[test]
fn troops_on_a_fallen_dam_tile_go_into_the_water_and_wash_up() {
    let mut w = world(ClearStyle::STANDARD);
    dam(&mut w);
    run(&mut w, FILL_SECONDS as u32 + 30);
    // A regiment standing on the walkway tile over the river.
    let at = FxVec2::new(
        Fx::from_int(DAM_X) + Fx::HALF,
        Fx::from_int(RIVER.start + 1) + Fx::HALF,
    );
    let h = spawn(&mut w, 0, 1, at);
    run(&mut w, 2);
    // Hit points of all the soldiers together.
    let hurt_of = |w: &World| {
        w.regiments
            .model_hp(h)
            .map(|hp| hp.iter().map(|&x| u32::from(x)).sum::<u32>())
    };
    let whole = hurt_of(&w).expect("standing");
    assert_eq!(
        breach(&mut w, (DAM_X, RIVER.start + 1)),
        Some(Some(Band::Catastrophic)),
        "a full dam breaks catastrophically"
    );
    run(&mut w, 60);
    let left = hurt_of(&w).expect("it lives");
    assert!(
        left < whole,
        "hurt in the fall: {left} of {whole} hit points"
    );
    let r = w.regiments.get(h).expect("it lives");
    // On a bank, or the ford above (the nearest ground its block fits on
    // once the breach has taken the walkway's whole depth).
    let (x, y) = (r.position.x.floor_int(), r.position.y.floor_int());
    assert!(
        !RIVER.contains(&y) || FORD.contains(&x),
        "it washed up out of the deep water: {:?}",
        r.position
    );
}

#[test]
fn a_battered_full_dam_strains_and_falls_on_its_own() {
    let mut w = world(ClearStyle::STANDARD);
    dam(&mut w);
    run(&mut w, FILL_SECONDS as u32 + 30);
    let tile = batter(&mut w);
    assert!(hp_of(&w, tile).is_some_and(|hp| hp * 2 < u32::from(DAM_HP)));
    let (mut strained, mut burst) = (false, None);
    for _ in 0..600 * SECOND {
        w.tick(&[]);
        strained |= strain_told(&w);
        if let Some(band) = burst_told(&w) {
            burst = Some(band);
            break;
        }
    }
    assert!(strained, "the owner is told of the strain");
    assert_eq!(burst, Some(Some(Band::Catastrophic)), "it falls on its own");
}

#[test]
fn a_drained_dam_does_not_strain() {
    let mut w = world(ClearStyle::STANDARD);
    dam(&mut w);
    run(&mut w, FILL_SECONDS as u32 + 30);
    let tile = batter(&mut w);
    assert!(spill(&mut w, 0, true).is_some(), "the spillway opens");
    // The reservoir is drained well under two thirds within seconds.
    run(&mut w, 10);
    let hp = hp_of(&w, tile).expect("still standing");
    for _ in 0..100 * SECOND {
        w.tick(&[]);
        assert!(!strain_told(&w), "no strain while draining");
        assert!(burst_told(&w).is_none(), "no burst");
    }
    assert_eq!(hp_of(&w, tile), Some(hp), "the tile is not worn further");
    assert_eq!(w.flood().rivers().dams().len(), 1, "the dam stands");
}

#[test]
fn debris_grounds_at_a_closed_dam_and_rides_on_once_it_bursts() {
    // No woods: their logs would fill the pool and rot the raft.
    let mut w = land(Land {
        wooded: false,
        ..base()
    });
    dam(&mut w);
    // A raft tipped in upstream of the dam.
    let hand = worker(&mut w, 8, 28);
    assert!(order(
        &mut w,
        Command::Dump {
            regiment: hand,
            tile: (8, RIVER.start as i16),
        }
    ));
    let raft = |w: &World| pieces(w).find(|p| p.kind == Kind::Raft);
    // Held on the walkway's upstream tiles (x 10 to 12), never past them.
    let held = |p: &Seen| p.grounded && (DAM_X - 1..DAM_X + 2).contains(&p.at.x.floor_int());
    run(&mut w, 40);
    let p = raft(&w).expect("a raft");
    assert!(held(&p), "it grounds at the dam: {:?}", p.at);
    run(&mut w, 60);
    let p = raft(&w).expect("it stays there");
    assert!(held(&p), "it does not pass: {:?}", p.at);
    // Fill it, then break it: the raft rides on.
    seconds_to_full(&mut w, 0);
    run(&mut w, 30);
    assert_eq!(
        breach(&mut w, (DAM_X, RIVER.start + 1)),
        Some(Some(Band::Catastrophic))
    );
    // The front runs it down the river at once (off the map in half a minute).
    run(&mut w, 5);
    let p = raft(&w).expect("it rode on");
    assert!(
        !p.grounded && p.at.x.floor_int() > DAM_X + 2,
        "down past the dam: {:?}",
        p.at
    );
}

/// The state hash of a match on `seed` where a dam is laid, filled, opened
/// as a storm rolls, and run on.
fn scripted(seed: u64) -> u64 {
    let mut w = land(Land {
        seed,
        spells: CHANGING,
        ..base()
    });
    dam(&mut w);
    run(&mut w, FILL_SECONDS as u32 + 30);
    assert!(spill(&mut w, 0, true).is_some());
    run(&mut w, 120);
    w.state_hash()
}

#[test]
fn the_same_seed_and_orders_give_the_same_hash() {
    assert_eq!(scripted(5), scripted(5));
}

/// A Siege's dam (docs/48, "Story beats"): laid finished by the map, and
/// worked by whoever holds the holding by it, not by its owner.
#[test]
fn a_sieges_dam_is_worked_by_whoever_holds_the_holding_by_it() {
    use gc_sim::siege::{DamSetup, HoldingKind, HoldingSetup, SiegeSetup};
    const ATTACKER: u8 = 0;
    const DEFENDER: u8 = 1;
    let mut w = land(Land {
        teams: &[0, 1],
        ..base()
    });
    let yard = (DAM_X + 8, RIVER.start - 8);
    let holding = HoldingSetup {
        at: FxVec2::from_ints(yard.0, yard.1),
        act: 2,
        last: false,
        adds_time: false,
        holder: Some(DEFENDER),
        kind: HoldingKind::Dam { dam: 0 },
    };
    let dam = DamSetup {
        building: 3,
        from: (DAM_X as i16, (RIVER.start - 2) as i16),
        to: (DAM_X as i16, (RIVER.end + 1) as i16),
        width: 3,
        owner: DEFENDER,
    };
    assert!(w.siege(&SiegeSetup {
        attackers: 1 << ATTACKER,
        clock_ticks: 0,
        attacker_percent: 130,
        holdings: &[holding],
        works: &[],
        lines: &[],
        beacons: &[],
        relief: &[],
        ways: &[],
        dams: &[dam],
        ramps: &[],
        hosts: &[],
    }));
    assert_eq!(w.flood().rivers().dams().len(), 1, "laid by the map");
    let tile = (w.structures().unwrap().iter())
        .find(|v| v.owner == DEFENDER && v.built_percent >= 100)
        .expect("a finished dam tile")
        .handle;
    holds(&mut w, 0);
    run(&mut w, FILL_SECONDS as u32 + 30);
    let refusal = |w: &World, player: u8| w.spillway_refusal(player, tile, true);
    assert_eq!(
        refusal(&w, ATTACKER),
        Some(Refusal::Unknown),
        "not the attackers'"
    );
    assert_eq!(refusal(&w, DEFENDER), None, "the holder's");
    // The attackers take the holding: now it is theirs to work.
    spawn(&mut w, ATTACKER, 1, FxVec2::from_ints(yard.0 + 2, yard.1));
    run(&mut w, u32::from(gc_sim::siege::TAKE_SECS) + 2);
    assert_eq!(w.holdings()[0].holder, Some(ATTACKER));
    assert_eq!(
        refusal(&w, DEFENDER),
        Some(Refusal::Unknown),
        "its owner no longer works it"
    );
    assert_eq!(refusal(&w, ATTACKER), None, "its holder does");
    w.tick(&[PlayerCommand {
        player: ATTACKER,
        command: Command::Spillway {
            structure: tile,
            open: true,
        },
    }]);
    assert!(
        w.events()
            .iter()
            .any(|e| matches!(e, Event::Spillway { .. }))
    );
}

/// Whether `at` can be walked on (by anyone: no gates here).
fn wades(w: &World, x: i32, y: i32) -> bool {
    let p = FxVec2::new(Fx::from_int(x) + Fx::HALF, Fx::from_int(y) + Fx::HALF);
    w.nav().walkable(0, p)
}

/// A column below the dam, in the next stretch down.
const BELOW: i32 = 22;

#[test]
fn the_river_below_a_dam_runs_low_and_can_be_waded() {
    let mut w = land(Land {
        plain: true,
        ..base()
    });
    let foot = spawn(&mut w, 0, 1, FxVec2::from_ints(BELOW, RIVER.start - 6));
    dam(&mut w);
    assert!(!wades(&w, BELOW, RIVER.start + 1), "deep at first");
    run(&mut w, 70);
    let rivers = w.flood().rivers();
    assert!(rivers.any_bared());
    for y in RIVER {
        assert!(wades(&w, BELOW, y), "row {y} of the river bed");
        assert!(rivers.bared(BELOW, y));
    }
    // Above the dam it is deep still, and far down it is as it was.
    assert!(!wades(&w, 8, RIVER.start + 1));
    assert!(!wades(&w, 60, RIVER.start + 1));
    // It stays low once the reservoir is full.
    seconds_to_full(&mut w, 0);
    run(&mut w, 5);
    assert!(wades(&w, BELOW, RIVER.start + 1));
    // A regiment marches over.
    let to = FxVec2::from_ints(BELOW, RIVER.end + 6);
    assert!(order(
        &mut w,
        Command::MoveTo {
            regiment: foot,
            target: to,
            facing: None,
            files: 0,
            pace: Fx::ZERO,
            brigade: 0,
        }
    ));
    run(&mut w, 25);
    let at = w.regiments.get(foot).unwrap().position;
    assert!(at.y.floor_int() >= RIVER.end, "over the river, at {at:?}");
}

#[test]
fn the_spillway_brings_the_river_back_over_troops_in_its_bed() {
    let mut w = land(Land {
        plain: true,
        ..base()
    });
    dam(&mut w);
    seconds_to_full(&mut w, 0);
    let foot = spawn(&mut w, 0, 1, FxVec2::from_ints(BELOW, RIVER.start + 2));
    let before = w.regiments.get(foot).unwrap().models;
    assert!(spill(&mut w, 0, true).is_some());
    run(&mut w, 40);
    let r = w.regiments.get(foot).unwrap();
    assert!(r.models < before, "some of them drowned");
    let y = r.position.y.floor_int();
    assert!(!river(y), "washed up on a bank, at row {y}");
    assert!(!wades(&w, BELOW, RIVER.start + 1), "deep again");
}

#[test]
fn the_low_ground_below_a_dam_stays_dry_as_its_reservoir_fills() {
    let mut w = land(Land {
        plain: true,
        ..base()
    });
    dam(&mut w);
    seconds_to_full(&mut w, 0);
    let rivers = w.flood().rivers();
    let north = RIVER.start - 2;
    assert!(rivers.shuts(8, north), "under the reservoir");
    // (The dam's own stretch runs on to column 15.)
    assert!(!rivers.shuts(DAM_X + 3, north), "below the dam");
}

#[test]
fn a_river_without_a_ford_floods_and_takes_a_dam() {
    let mut w = land(Land {
        fords: &[],
        plain: true,
        spells: CHANGING,
        seed: 1,
        ..base()
    });
    assert!(w.flood().rivers().any());
    dam(&mut w);
    assert!(w.flood().rivers().dams()[0].holding());
    let mut ran = false;
    for seed in 1..8 {
        let mut w = land(Land {
            fords: &[],
            spells: CHANGING,
            seed,
            ..base()
        });
        for _ in 0..30 {
            run(&mut w, 1);
            ran |= w.flood().rivers().running();
        }
    }
    assert!(ran, "a storm sets a flood off down it");
}

/// A finished building of type `building` at `tile`.
fn put(w: &mut World, building: u16, tile: (i32, i32)) {
    let put = Command::SpawnStructure {
        building,
        tile: (tile.0 as i16, tile.1 as i16),
        turn: 0,
    };
    assert!(order(w, put), "{building} at {tile:?}");
}

/// The town a line of `building` guards from the river to the high ground
/// south of it: columns 3 and 9, and the row between them by the water.
fn ring(w: &mut World, building: u16) {
    for x in 3..=9 {
        put(w, building, (x, RIVER.end + 1));
    }
    for y in RIVER.end + 2..RIVER.end + 6 {
        put(w, building, (3, y));
        put(w, building, (9, y));
    }
}

/// A world with a full reservoir over the low ground, `building` ringing a
/// house there.
fn ringed(building: u16) -> World {
    let mut w = land(Land {
        plain: true,
        wooded: false,
        ..base()
    });
    ring(&mut w, building);
    put(&mut w, 2, HOME);
    dam(&mut w);
    run(&mut w, FILL_SECONDS as u32 + 30);
    assert_eq!(level(&w), DAM_CREST);
    w
}

const HOME: (i32, i32) = (6, RIVER.end + 3);

fn mid(t: (i32, i32)) -> FxVec2 {
    FxVec2::from_ints(t.0, t.1) + FxVec2::new(Fx::HALF, Fx::HALF)
}

#[test]
fn a_stone_wall_keeps_a_flood_off_the_town_until_it_is_breached() {
    let mut w = ringed(STONE);
    let (inside, outside) = ((5, RIVER.end + 3), (1, RIVER.end + 3));
    assert!(w.terrain().wet(mid(outside)));
    assert!(!w.nav().walkable(0, mid(outside)));
    assert!(w.flood().rivers().kept(inside.0, inside.1));
    assert!(!w.terrain().wet(mid(inside)), "dry behind the wall");
    assert!(w.nav().walkable(0, mid(inside)));
    assert_eq!(hp_at(&w, HOME), Some(u32::from(HOUSE_HP)));
    assert_eq!(
        hp_at(&w, (6, RIVER.end + 1)),
        Some(u32::from(HOUSE_HP)),
        "the wall itself doesn't drown"
    );
    let keeps = |w: &World, over| w.flood().rivers().would_keep(inside.0, inside.1, over);
    assert!(keeps(&w, 256) && !keeps(&w, 257));
    let structure = structure_at(&w, (6, RIVER.end + 1)).unwrap();
    assert!(order(&mut w, Command::RemoveStructure { structure }));
    run(&mut w, 3);
    assert!(!keeps(&w, 100));
    assert!(w.terrain().wet(mid(inside)), "in by the breach");
    assert!(!w.nav().walkable(0, mid(inside)));
    assert!(hp_at(&w, HOME) < Some(u32::from(HOUSE_HP)));
}

#[test]
fn a_palisade_lets_a_flood_through() {
    let w = ringed(PALISADE);
    assert!(w.flood().rivers().kept_tiles().next().is_none());
    assert_ne!(hp_at(&w, HOME), Some(u32::from(HOUSE_HP)));
}

/// An earth bank half a tile high holds a flood but not a full reservoir,
/// and everyone walks over it.
#[test]
fn an_earth_bank_holds_until_the_water_tops_it() {
    let mut w = land(Land {
        plain: true,
        wooded: false,
        ..base()
    });
    ring(&mut w, BANK);
    put(&mut w, 2, HOME);
    assert!(w.nav().walkable(0, mid((6, RIVER.end + 1))), "walked over");
    run(&mut w, 2);
    let keeps = |over| w.flood().rivers().would_keep(5, RIVER.end + 3, over);
    assert!(keeps(128) && !keeps(129));
    dam(&mut w);
    let (mut held, mut topped) = (false, false);
    for _ in 0..FILL_SECONDS + 30 {
        run(&mut w, 1);
        let kept = w.flood().rivers().kept(5, RIVER.end + 3);
        held |= kept;
        topped |= held && !kept;
        assert_eq!(w.terrain().wet(mid((5, RIVER.end + 3))), topped, "{held}");
    }
    assert!(held && topped);
}

/// A moat two tiles wide from the river round a gate: nobody crosses it but
/// by the gate's causeway, until a tile of it is filled in, or the river is
/// dammed above.
#[test]
fn a_channel_fills_from_the_river_and_leaves_the_gate_its_crossing() {
    let mut w = land(Land {
        map: 96,
        plain: true,
        wooded: false,
        fords: &[FORD, 60..64],
        ..base()
    });
    // From the river south, then east: at column BELOW, two wide.
    let moat = 20..22;
    for y in RIVER.end..RIVER.end + 6 {
        for x in moat.clone() {
            put(&mut w, CHANNEL, (x, y));
        }
    }
    run(&mut w, 2);
    let at = |y: i32| mid((20, RIVER.end + y));
    let full = |w: &World| w.channels().filter(|c| c.1 && !c.2).count();
    assert_eq!(full(&w), 12);
    assert!(!w.nav().walkable(0, at(3)) && !w.nav().walkable(1, at(3)));
    // Cut off from the river, the rest runs dry.
    for x in moat.clone() {
        let structure = structure_at(&w, (x, RIVER.end + 1)).unwrap();
        assert!(order(&mut w, Command::RemoveStructure { structure }));
    }
    run(&mut w, 2);
    assert_eq!(full(&w), 2);
    assert!(w.nav().walkable(1, at(1)), "filled in");
    assert!(w.nav().walkable(1, at(3)), "run dry");
    for x in moat.clone() {
        put(&mut w, CHANNEL, (x, RIVER.end + 1));
    }
    run(&mut w, 2);
    assert_eq!(full(&w), 12);
    // A gate facing it: its way over stays clear, for good.
    put(&mut w, GATEHOUSE, (24, RIVER.end + 2));
    run(&mut w, 2);
    assert_eq!(full(&w), 2, "a crossing five wide");
    assert!(w.nav().walkable(1, at(3)));
    assert!(!w.nav().walkable(1, at(0)));
    let structure = structure_at(&w, (24, RIVER.end + 2)).unwrap();
    assert!(order(&mut w, Command::RemoveStructure { structure }));
    run(&mut w, 2);
    assert!(w.nav().walkable(1, at(3)), "still there with the gate down");
    // A dam above drains it.
    dam(&mut w);
    run(&mut w, 60);
    assert_eq!(full(&w), 0);
    assert!(w.nav().walkable(1, at(0)));
}

/// As a reservoir comes up over a ford, it is too high for a siege engine
/// before it is too high for foot.
#[test]
fn a_ford_running_high_stops_a_ram_before_it_stops_foot() {
    let mut w = world(ClearStyle::STANDARD);
    dam(&mut w);
    let ford = (FORD.start + 2, RIVER.start + 1);
    let high = |w: &World| w.flood().rivers().too_high_for_engines(ford.0, ford.1);
    assert!(!high(&w));
    for _ in 0..FILL_SECONDS {
        if high(&w) {
            break;
        }
        run(&mut w, 1);
    }
    assert!(high(&w) && !w.flood().rivers().shuts(ford.0, ford.1));
    let from = |x: i32| mid((x, RIVER.start - 4));
    let (foot, ram) = (spawn(&mut w, 0, 1, from(3)), spawn(&mut w, 0, 2, from(6)));
    for regiment in [foot, ram] {
        let target = mid((ford.0, RIVER.end + 4));
        assert!(order(
            &mut w,
            Command::MoveTo {
                regiment,
                target,
                facing: None,
                files: 0,
                pace: Fx::ZERO,
                brigade: 0,
            },
        ));
    }
    let wading = |w: &World, r| {
        let p = w.regiments.get(r).unwrap().position;
        FORD.contains(&p.x.floor_int()) && river(p.y.floor_int())
    };
    let (mut foot_in, mut ram_in) = (false, false);
    for _ in 0..12 * gc_sim::TICKS_PER_SECOND {
        w.tick(&[]);
        foot_in |= wading(&w, foot);
        ram_in |= wading(&w, ram);
    }
    assert!(foot_in, "foot wade in");
    assert!(!ram_in, "the ram goes round by the dam's walkway");
}

/// A line drawn aslant steps from corner to corner: the water follows it.
#[test]
fn a_channel_drawn_aslant_fills_and_bars_the_way() {
    let mut w = land(Land {
        map: 96,
        plain: true,
        wooded: false,
        ..base()
    });
    for k in 0..6 {
        put(&mut w, CHANNEL, (20 + k, RIVER.end + k));
    }
    run(&mut w, 2);
    assert_eq!(w.channels().filter(|c| c.1).count(), 6);
    for k in 0..6 {
        assert!(!w.nav().walkable(0, mid((20 + k, RIVER.end + k))));
    }
}

#[test]
fn a_broken_dam_is_mended_for_the_price_of_its_gap() {
    let mut w = world(ClearStyle::STANDARD);
    let hand = dam(&mut w);
    run(&mut w, 60);
    let at = (DAM_X, RIVER.start + 1);
    assert!(breach(&mut w, at).is_some());
    run(&mut w, 1);
    assert!(w.flood().rivers().dams().is_empty());
    assert_eq!(w.flood().rivers().broken_dams().len(), 1);
    let left = structure_at(&w, (DAM_X, RIVER.start - 1)).unwrap();
    let m = w.dam_mending(0, left).unwrap();
    assert_eq!(m.refused, None);
    assert!(m.gap.len() >= 3 && m.gap.contains(&at), "{:?}", m.gap);
    assert_eq!(m.grub, 10 * m.gap.len() as u32);
    let had = w.bank(0).unwrap().grub;
    let mend = Command::Construct {
        regiment: hand,
        structure: left,
    };
    assert!(order(&mut w, mend));
    assert_eq!(w.bank(0).unwrap().grub, had - m.grub);
    assert!(w.flood().rivers().broken_dams().is_empty());
    holds(&mut w, 0);
    run(&mut w, 30);
    assert!(level(&w) > 0, "and fills again");
}

/// A dam isn't mended once its water would drown a main hall: it couldn't
/// have been drawn there either.
#[test]
fn a_broken_dam_is_not_mended_over_a_hall() {
    let mut w = land(Land {
        plain: true,
        wooded: false,
        ..base()
    });
    dam(&mut w);
    run(&mut w, 60);
    assert!(breach(&mut w, (DAM_X, RIVER.start + 1)).is_some());
    run(&mut w, 60);
    let left = structure_at(&w, (DAM_X, RIVER.start - 1)).unwrap();
    assert_eq!(w.dam_mending(0, left).unwrap().refused, None);
    put(&mut w, 0, (7, RIVER.end + 2));
    assert_eq!(
        w.dam_mending(0, left).unwrap().refused,
        Some(Refusal::Drowns)
    );
}

/// No bridge is laid over a channel, wet or not: the water would shut it.
#[test]
fn a_bridge_keeps_off_a_channel() {
    for dug in [false, true] {
        let mut w = land(Land {
            wooded: false,
            ..base()
        });
        hall(&mut w);
        let hand = worker(&mut w, 40, RIVER.start - 3);
        if dug {
            put(&mut w, CHANNEL, (40, RIVER.end));
        }
        let c = |v: i32| (2 * v + 1) as i16;
        let ends = [(c(40), c(RIVER.start - 2)), (c(40), c(RIVER.end + 1))];
        let laid = order(
            &mut w,
            Command::DrawLine {
                regiment: Some(hand),
                building: 1,
                path: DrawnPath::new(&ends, |_| true).unwrap(),
                width: 3,
            },
        );
        assert_eq!(laid, !dug);
    }
}

/// The water is let in last: tiles near one still to dig stay dry, so
/// the workers get to every tile of a moat, however it is drawn.
#[test]
fn workers_dig_every_tile_of_a_moat() {
    let east = |x: i32, y: i32| ((x, y), (x + 24, y));
    let r = RIVER.end;
    type Line = ((i32, i32), (i32, i32));
    let plans: [(&str, &[Line]); 8] = [
        ("one row", &[((20, r), (20, r + 14))]),
        (
            "two rows",
            &[((20, r), (20, r + 14)), ((21, r), (21, r + 14))],
        ),
        (
            "three rows",
            &[
                ((20, r), (20, r + 14)),
                ((22, r), (22, r + 14)),
                ((21, r), (21, r + 14)),
            ],
        ),
        ("a corner", &[((20, r), (20, r + 10)), east(20, r + 11)]),
        (
            "round a town",
            &[
                ((20, r), (20, r + 16)),
                ((21, r + 16), (36, r + 16)),
                ((36, r), (36, r + 15)),
            ],
        ),
        (
            "two rows round a camp, the inner first",
            &[
                ((21, r), (21, r + 12)),
                ((22, r + 12), (32, r + 12)),
                ((32, r), (32, r + 11)),
                ((22, r), (31, r)),
                ((20, r), (20, r + 13)),
                ((21, r + 13), (33, r + 13)),
                ((33, r), (33, r + 12)),
            ],
        ),
        (
            "two rows with a bend",
            &[
                ((25, r), (25, r + 18)),
                ((26, r), (26, r + 19)),
                ((24, r + 19), (14, r + 23)),
                ((25, r + 20), (15, r + 24)),
            ],
        ),
        (
            "three rows round a camp, the outer last",
            &[
                ((21, r), (21, r + 12)),
                ((22, r + 12), (32, r + 12)),
                ((32, r), (32, r + 11)),
                ((22, r), (31, r)),
                ((20, r), (20, r + 13)),
                ((21, r + 13), (33, r + 13)),
                ((33, r), (33, r + 12)),
                ((19, r), (19, r + 14)),
                ((20, r + 14), (34, r + 14)),
                ((34, r), (34, r + 13)),
            ],
        ),
    ];
    for (name, lines) in plans {
        for hands in [1, 4, 8] {
            let mut w = land(Land {
                map: 96,
                plain: true,
                wooded: false,
                ..base()
            });
            hall(&mut w);
            let men: Vec<_> = (0..hands)
                .map(|k| worker(&mut w, 28 + k % 2, r + 4 + k / 2))
                .collect();
            let c = |v: i32| (2 * v + 1) as i16;
            let mut asked = 0;
            for (k, &(from, to)) in lines.iter().enumerate() {
                let path = DrawnPath::new(&[(c(from.0), c(from.1)), (c(to.0), c(to.1))], |_| true)
                    .unwrap();
                asked += path.wall_tiles().len();
                let regiment = Some(men[k % men.len()]);
                let draw = Command::DrawLine {
                    regiment,
                    building: CHANNEL,
                    path,
                    width: 1,
                };
                assert!(order(&mut w, draw), "{name}");
            }
            // (A player sends whoever is done to the next one undug.)
            for _ in 0..80 {
                let structure = (w.structures().unwrap().iter())
                    .find(|s| s.building == CHANNEL && s.built_percent < 100)
                    .map(|s| s.handle);
                let Some(structure) = structure else { break };
                let idle: Vec<_> = w.idle_workers(0).collect();
                for regiment in idle {
                    order(
                        &mut w,
                        Command::Construct {
                            regiment,
                            structure,
                        },
                    );
                }
                run(&mut w, 5);
            }
            run(&mut w, 2);
            let dug = w.channels().count();
            let full = w.channels().filter(|c| c.1).count();
            assert_eq!((dug, full), (asked, asked), "{name}, {hands} at work");
        }
    }
}
