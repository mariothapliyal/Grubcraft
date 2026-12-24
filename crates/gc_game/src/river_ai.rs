//! The computer players keep their bridges standing (docs/39-water-engine.md,
//! section 5, stage 4d): on a grown river map, an enemy worker tips rafts
//! into the river above a bridge of theirs until a heavy jam builds, then
//! an enemy soldier hacks at a deck tile; they send workers to clear the
//! jam and to mend the tile.
//!
//! The other half of the river use (stage 5): a General tips rafts above
//! an enemy bridge it has seen, and a Veteran braces its own bridge when
//! debris threatens it.

use std::collections::BTreeSet;

use gc_ai::{Difficulty, Minds};
use gc_data::Faction;
use gc_sim::rivers::dams::DAM_CREST;
use gc_sim::{Command, PlayerCommand, PlayerId, TICKS_PER_SECOND, Victories, World};
use gc_ui::lobby::Tempo;

use crate::conquest;
use crate::conquest_golden::{Kit, regiments_of};
use crate::headless::{Headless, Real};

/// A grown map with a river near the first start (as `river_golden`).
const SEED: u64 = 3;
pub(crate) const GROWN: usize = gc_map::SHIPPED.len() + 1 + gc_map::wilds::Wildness::ALL.len();
pub(crate) const SIDES: [Faction; 2] = [Faction::EmberClans, Faction::EmberClans];
/// The bridge, across the river near the first start, and where the
/// rafts go in upstream of it.
pub(crate) const BRIDGE_Y: i32 = 62;
pub(crate) const BRIDGE_X: std::ops::RangeInclusive<i32> = 47..=53;
const RAFT_AT: (i16, i16) = (52, 66);
/// Where player 0's fighter stands on the west bank beside the bridge's
/// end, so the bridge is in its sight (a structure is seen only from near).
const WATCH_AT: (i32, i32) = (44, 61);
/// Grub the mind's side starts with: the Clans' start (`conquest::start_stores`).
pub(crate) const START_GRUB: u32 = 250;
/// How long the river raids run, in seconds of game time.
pub(crate) const RAID_SECONDS: u32 = 5 * 60;

/// The set-up the river tests and the river-raid stress scenario share: the
/// grown map at [`SEED`], a Conquest world opened for two Ember Clans
/// sides, and player 0's computer player at `level`.
pub(crate) struct Raid<'a> {
    pub game: Headless<'a>,
    pub world: World,
    pub minds: Minds,
}

/// The raid on its one map, its chances (`luck`) apart: whether debris
/// strikes a bridge, or jams on it, is a throw of the dice.
pub(crate) fn raid_set_up(real: &Real, level: Difficulty, grub: u32, luck: u64) -> Raid<'_> {
    let game = Headless::new(
        real,
        conquest::make_map(GROWN, 0, SEED),
        &SIDES,
        SEED + luck,
    );
    let mut plan = game.plan(Tempo::Swift, Victories::BOTH);
    plan.start[0].0 = grub;
    let mut world = game.world(&plan);
    let mut minds = game.minds();
    minds.add(game.mind(0, level, 0, None));
    game.open(&mut world, World::tick);
    Raid { game, world, minds }
}

impl Raid<'_> {
    /// Put a Timber Bridge of `owner`'s across the river at [`BRIDGE_X`],
    /// [`BRIDGE_Y`].
    pub fn bridge(&mut self, owner: PlayerId) {
        let bridge = self.game.real.building("Timber Bridge");
        let decks: Vec<_> = BRIDGE_X
            .map(|x| PlayerCommand {
                player: owner,
                command: Command::SpawnStructure {
                    building: bridge,
                    tile: (x as i16, BRIDGE_Y as i16),
                    turn: 0,
                },
            })
            .collect();
        assert_eq!(
            self.world.tick(&decks).commands_applied as usize,
            decks.len()
        );
    }

    /// Put one of player 0's fighters down beside the bridge, so its mind
    /// sees the bridge (and so may send rafts at it).
    pub fn watcher(&mut self) {
        let fighter = Kit::of(&self.game.real.data, &self.game.real.table, SIDES[0]).fighter;
        let spawn = PlayerCommand {
            player: 0,
            command: Command::SpawnRegiment {
                unit: fighter,
                position: gc_fixed::FxVec2::from_ints(WATCH_AT.0, WATCH_AT.1),
                facing: gc_sim::scenario::NORTH,
            },
        };
        assert_eq!(
            self.world.tick(&[spawn]).commands_applied,
            1,
            "the watcher is put down"
        );
    }

    /// Player 0's mind's orders for this tick.
    pub fn orders(&mut self) -> Vec<PlayerCommand> {
        let mut cmds = Vec::new();
        self.minds.tick(&self.world, &mut cmds);
        cmds
    }
}

/// Player 0's journal, read as the game goes on: the journal keeps only
/// its last few entries, so read it often and keep what it said.
#[derive(Default)]
pub(crate) struct Notes(BTreeSet<(u32, String)>);

impl Notes {
    pub fn read(&mut self, minds: &Minds) {
        if let Some(mind) = minds.get(0) {
            for e in mind.journal().entries() {
                self.0.insert((e.tick, e.text.clone()));
            }
        }
    }

    /// The lines said so far, oldest first.
    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(_, text)| text.as_str())
    }

    /// How many lines say `what`.
    pub fn count(&self, what: &str) -> usize {
        self.lines().filter(|t| t.contains(what)).count()
    }
}

#[test]
fn computer_players_clear_jams_off_their_bridges_and_mend_them() {
    let real = Real::load();
    let game = Headless::new(&real, conquest::make_map(GROWN, 0, SEED), &SIDES, SEED);
    let plan = game.plan(Tempo::Swift, gc_sim::Victories::BOTH);
    let mut world = game.world(&plan);
    let mut minds = game.minds();
    minds.add(game.mind(0, Difficulty::Veteran, 0, None));
    game.open(&mut world, World::tick);
    let worker = Kit::of(&real.data, &real.table, SIDES[0]).worker;
    let bridge = real.building("Timber Bridge");
    // The bridge, the mind's.
    let decks: Vec<_> = BRIDGE_X
        .map(|x| PlayerCommand {
            player: 0,
            command: Command::SpawnStructure {
                building: bridge,
                tile: (x as i16, BRIDGE_Y as i16),
                turn: 0,
            },
        })
        .collect();
    assert_eq!(world.tick(&decks).commands_applied as usize, decks.len());
    // The second side has no mind: one of its workers tips the rafts.
    let before = regiments_of(&world, 1, worker);
    let spawn = PlayerCommand {
        player: 1,
        command: Command::SpawnRegiment {
            unit: worker,
            position: gc_fixed::FxVec2::from_ints(54, 67),
            facing: gc_sim::scenario::NORTH,
        },
    };
    assert_eq!(
        world.tick(&[spawn]).commands_applied,
        1,
        "the tipper is put down"
    );
    let tipper = (regiments_of(&world, 1, worker).into_iter())
        .find(|h| !before.contains(h))
        .unwrap();
    // In thousandths of each tile's whole: the mind braces the bridge
    // once the jam threatens it (stage 5), and a braced tile has more.
    let hp = |w: &World| -> Vec<u32> {
        let s = w.structures().unwrap();
        (BRIDGE_X)
            .filter_map(|x| s.iter().find(|v| v.tile == (x, BRIDGE_Y)))
            .map(|v| v.hp * 1000 / v.max_hp.max(1))
            .collect()
    };
    let full: u32 = hp(&world).iter().sum();
    let mut cmds = Vec::new();
    let (mut most_jam, mut lowest) = (0u8, full);
    let mut hackers = Vec::new();
    let fighter = Kit::of(&real.data, &real.table, SIDES[1]).fighter;
    let mut fighters = Vec::new();
    let end = 4 * 60 * TICKS_PER_SECOND;
    while world.tick_count() < end {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        let t = world.tick_count();
        // A raft every 8 seconds for the first two minutes.
        if t.is_multiple_of(8 * TICKS_PER_SECOND)
            && t < 120 * TICKS_PER_SECOND
            && world.takes_raft(1, i32::from(RAFT_AT.0), i32::from(RAFT_AT.1))
        {
            cmds.push(PlayerCommand {
                player: 1,
                command: Command::Dump {
                    regiment: tipper,
                    tile: RAFT_AT,
                },
            });
        }
        // Then three of its regiments hack at a deck tile until it is hurt,
        // and walk off (one alone is beaten off by the mind's soldiers
        // before the tile is hurt enough to mend).
        let deck = (world.structures().unwrap().iter())
            .find(|v| v.tile == (50, BRIDGE_Y))
            .map(|v| (v.handle, v.hp * 100 / v.max_hp));
        if t == 145 * TICKS_PER_SECOND {
            fighters = regiments_of(&world, 1, fighter);
            // On the west bank beside the bridge's end (the river north of
            // the deck is deep).
            for (x, y) in [(46, BRIDGE_Y - 1), (44, BRIDGE_Y - 1), (45, BRIDGE_Y + 2)] {
                cmds.push(PlayerCommand {
                    player: 1,
                    command: Command::SpawnRegiment {
                        unit: fighter,
                        position: gc_fixed::FxVec2::from_ints(x, y),
                        facing: gc_sim::scenario::NORTH,
                    },
                });
            }
        }
        if t == 150 * TICKS_PER_SECOND
            && let Some((structure, _)) = deck
        {
            hackers = regiments_of(&world, 1, fighter)
                .into_iter()
                .filter(|h| !fighters.contains(h))
                .collect();
            assert!(!hackers.is_empty(), "the hackers are put down");
            for &regiment in &hackers {
                cmds.push(PlayerCommand {
                    player: 1,
                    command: Command::AttackStructure {
                        regiment,
                        structure,
                    },
                });
            }
        }
        if deck.is_some_and(|d| d.1 < 60) {
            for regiment in hackers.drain(..) {
                cmds.push(PlayerCommand {
                    player: 1,
                    command: Command::MoveTo {
                        regiment,
                        target: gc_fixed::FxVec2::from_ints(62, 72),
                        facing: None,
                        files: 0,
                        pace: gc_fixed::Fx::ZERO,
                        brigade: 0,
                    },
                });
            }
        }
        world.tick(&cmds);
        if t.is_multiple_of(TICKS_PER_SECOND) {
            let jams = world.flood().rivers().jams().filter(|j| j.owner == 0);
            most_jam = most_jam.max(jams.map(|j| j.mass).max().unwrap_or(0));
            lowest = lowest.min(hp(&world).iter().sum());
        }
    }
    let journal: Vec<_> = (minds.get(0).unwrap().journal().entries())
        .map(|e| e.text.clone())
        .collect();
    let said = |what: &str| journal.iter().any(|t| t.contains(what));
    assert!(most_jam > 3, "a jam built up: {most_jam}");
    assert!(lowest < full, "the bridge was hurt");
    assert!(
        said("sending a worker to clear it"),
        "it cleared the jam: {journal:?}"
    );
    assert!(
        said("sending a worker to mend it"),
        "it mended the bridge: {journal:?}"
    );
    let jam_left = (world.flood().rivers().jams())
        .filter(|j| j.owner == 0)
        .map(|j| j.mass)
        .max()
        .unwrap_or(0);
    assert!(jam_left <= 3, "no heavy jam left: {jam_left}");
    assert!(
        hp(&world).iter().sum::<u32>() > lowest,
        "and the bridge mended"
    );
}

/// Five minutes of player 0's mind at `level` with a bridge of player 1's
/// across the river in its sight, and nothing else done: what it said, and
/// the most debris of its own afloat at once.
fn tip_rafts(real: &Real, level: Difficulty) -> (Notes, usize) {
    let mut raid = raid_set_up(real, level, START_GRUB, 0);
    raid.bridge(1);
    raid.watcher();
    let (mut notes, mut most) = (Notes::default(), 0);
    while raid.world.tick_count() < RAID_SECONDS * TICKS_PER_SECOND {
        let cmds = raid.orders();
        if raid.world.tick_count().is_multiple_of(TICKS_PER_SECOND) {
            notes.read(&raid.minds);
        }
        most = most.max(raid.world.flood().rivers().debris().owned(0));
        raid.world.tick(&cmds);
    }
    notes.read(&raid.minds);
    (notes, most)
}

#[test]
fn computer_players_tip_rafts_at_enemy_bridges() {
    let real = Real::load();
    let (general, most) = tip_rafts(&real, Difficulty::General);
    let said: Vec<_> = general.lines().collect();
    assert!(
        general.count("into the river") > 0,
        "it tipped debris into the river above their bridge: {said:?}"
    );
    assert!(most > 0, "its debris was afloat at some point: {most}");
    let (veteran, most) = tip_rafts(&real, Difficulty::Veteran);
    let said: Vec<_> = veteran.lines().collect();
    assert_eq!(
        veteran.count("into the river"),
        0,
        "a Veteran never does: {said:?}"
    );
    assert_eq!(most, 0, "a Veteran's debris never went afloat");
}

#[test]
fn computer_players_brace_bridges_rafts_threaten() {
    let real = Real::load();
    let mut raid = raid_set_up(&real, Difficulty::Veteran, START_GRUB, 0);
    raid.bridge(0);
    // The second side has no mind: one of its workers tips the rafts.
    let worker = Kit::of(&real.data, &real.table, SIDES[0]).worker;
    let before = regiments_of(&raid.world, 1, worker);
    let spawn = PlayerCommand {
        player: 1,
        command: Command::SpawnRegiment {
            unit: worker,
            position: gc_fixed::FxVec2::from_ints(54, 67),
            facing: gc_sim::scenario::NORTH,
        },
    };
    assert_eq!(
        raid.world.tick(&[spawn]).commands_applied,
        1,
        "the tipper is put down"
    );
    let tipper = (regiments_of(&raid.world, 1, worker).into_iter())
        .find(|h| !before.contains(h))
        .unwrap();
    let braced = real.building("Braced Timber Bridge");
    let mut braced_at = None;
    let end = 4 * 60 * TICKS_PER_SECOND;
    while raid.world.tick_count() < end {
        let mut cmds = raid.orders();
        let t = raid.world.tick_count();
        // A raft every 8 seconds for the first two minutes.
        if t.is_multiple_of(8 * TICKS_PER_SECOND)
            && t < 120 * TICKS_PER_SECOND
            && raid
                .world
                .takes_raft(1, i32::from(RAFT_AT.0), i32::from(RAFT_AT.1))
        {
            cmds.push(PlayerCommand {
                player: 1,
                command: Command::Dump {
                    regiment: tipper,
                    tile: RAFT_AT,
                },
            });
        }
        raid.world.tick(&cmds);
        if braced_at.is_none() {
            let s = raid.world.structures().unwrap();
            let up = s.iter().any(|v| {
                v.owner == 0
                    && v.building == braced
                    && v.tile.1 == BRIDGE_Y
                    && BRIDGE_X.contains(&v.tile.0)
            });
            if up {
                braced_at = Some(t);
            }
        }
    }
    assert!(
        braced_at.is_some(),
        "its bridge was braced against the rafts (none raised by {} s)",
        end / TICKS_PER_SECOND
    );
}

/// Two places on dry land close by the first and the last of the ford
/// `tiles`, for soldiers to watch the ford from.
fn watchers(world: &World, tiles: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let rivers = world.flood().rivers();
    let by = |&(fx, fy): &(i32, i32)| {
        let dry = |&(x, y): &(i32, i32)| {
            world.nav().standable(1, conquest::tile_centre((x, y)))
                && (-1..=1).all(|d| !rivers.bank_river(world.terrain(), x + d, y))
        };
        (5..12)
            .flat_map(|r| [(fx - r, fy), (fx + r, fy), (fx, fy - r), (fx, fy + r)])
            .find(dry)
    };
    (tiles.first().and_then(by).into_iter())
        .chain(tiles.last().and_then(by))
        .collect()
}

#[test]
fn computer_players_dam_and_open_the_spillway() {
    let real = Real::load();
    // A grown map with a ford 30 tiles from the first start, toward the
    // second, and another below it.
    let seed = 11;
    let game = Headless::new(&real, conquest::make_map(GROWN, 0, seed), &SIDES, seed);
    let mut plan = game.plan(Tempo::Swift, Victories::BOTH);
    plan.start[0] = (6000, 3000);
    let mut world = game.world(&plan);
    let mut minds = game.minds();
    minds.add(game.mind(0, Difficulty::General, 0, None));
    game.open(&mut world, World::tick);
    let kit = Kit::of(&real.data, &real.table, SIDES[0]);
    let fighter = kit.fighter;
    let mut notes = Notes::default();
    let (mut full_at, mut spilled) = (None, false);
    while world.tick_count() < 12 * 60 * TICKS_PER_SECOND {
        let mut cmds = Vec::new();
        minds.tick(&world, &mut cmds);
        let t = world.tick_count();
        let r = world.flood().rivers();
        if full_at.is_none()
            && r.dams()
                .first()
                .is_some_and(|_| r.dam_level(0) * 3 >= DAM_CREST * 2)
        {
            let below = gc_ai::river::below_dam(r, r.dams()[0].stretch());
            let tiles: Vec<(i32, i32)> = (r.ford_groups())
                .filter(|(st, _)| below[1..].contains(st))
                .flat_map(|(_, f)| f.iter().map(|&(y, x)| (x, y)))
                .collect();
            // (Its own army is taken off first: it would never let the flood
            // go on that, and where it is by now depends on the whole match.)
            let army: Vec<_> = (world.regiments.iter())
                .filter(|v| v.owner == 0 && v.unit != kit.worker)
                .map(|v| v.handle)
                .collect();
            for regiment in army {
                let command = Command::RemoveRegiment { regiment };
                world.tick(&[PlayerCommand { player: 0, command }]);
            }
            full_at = Some(t);
            // An enemy army wades the fords below, a regiment a ford tile,
            // and two of its own fighters watch them.
            let mut put = 0;
            for &(x, y) in &tiles {
                if put == 6 {
                    break;
                }
                let spawn = PlayerCommand {
                    player: 1,
                    command: Command::SpawnRegiment {
                        unit: fighter,
                        position: gc_fixed::FxVec2::from_ints(x, y),
                        facing: gc_sim::scenario::NORTH,
                    },
                };
                put += world.tick(&[spawn]).commands_applied;
            }
            assert!(put >= 4, "an army of {put} in the fords below");
            for (x, y) in watchers(&world, &tiles) {
                cmds.push(PlayerCommand {
                    player: 0,
                    command: Command::SpawnRegiment {
                        unit: fighter,
                        position: gc_fixed::FxVec2::from_ints(x, y),
                        facing: gc_sim::scenario::NORTH,
                    },
                });
            }
        }
        world.tick(&cmds);
        spilled |= world
            .events()
            .iter()
            .any(|e| matches!(e, gc_sim::events::Event::Spillway { .. }));
        if t.is_multiple_of(TICKS_PER_SECOND) {
            notes.read(&minds);
        }
        if spilled && full_at.is_some_and(|f| t > f + 30 * TICKS_PER_SECOND) {
            break;
        }
    }
    let said: Vec<_> = notes.lines().collect();
    let r = world.flood().rivers();
    let own = r.dams().iter().filter(|d| d.owner() == 0).count();
    assert_eq!(own, 1, "a General draws one dam: {said:?}");
    assert!(full_at.is_some(), "its reservoir filled");
    assert!(spilled, "it opened the spillway: {said:?}");
    assert!(
        notes.count("Opening the spillway: their army is in the ford below") > 0,
        "on the army in the ford below: {said:?}"
    );
}

/// Seeds and places for this file's bridge, when the land changes:
/// `cargo test --release -p gc_game river_sites -- --ignored --nocapture`.
#[test]
#[ignore = "a probe: prints places for the bridge"]
fn river_sites() {
    let flows = |map: &gc_map::Map, x: i32, y: i32| {
        let f = map.flow[(y * map.tiles as i32 + x) as usize];
        (f >> 3, f & 7)
    };
    for seed in 1..60 {
        let map = conquest::make_map(GROWN, 0, seed);
        let n = map.tiles as i32;
        let ground = map.tile_ground(&map.nav_costs());
        let stands = map.standable(&ground);
        let at = |x: i32, y: i32| (y * n + x) as usize;
        let starts = conquest::player_starts(&map, 2);
        let wet = |x: i32, y: i32| map.flow[at(x, y)] != 0;
        for y in 30..n - 30 {
            for x0 in 30..n - 30 {
                let Some(wide) = (5..=8).find(|w| !wet(x0 + w, y)) else {
                    continue;
                };
                let x1 = x0 + wide - 1;
                let far = |s: (i32, i32)| (s.0 - x0).abs().max((s.1 - y).abs());
                let dry = [
                    (x0 - 1, y - 1), (x0 - 3, y - 1), (x0 - 2, y + 2), (x1 + 1, y + 5), (x0 - 1, y), (x1 + 1, y),
                ];
                if !(x0..=x1).all(|x| wet(x, y) && ground[at(x, y)] != gc_map::Ground::Ford)
                    || !(12..40).contains(&far(starts[0]))
                    || far(starts[1]) < 70
                    || !dry.iter().all(|&(x, y)| stands[at(x, y)] && !wet(x, y))
                    || !wet(x1 - 1, y + 4)
                {
                    continue;
                }
                let run: Vec<_> = (0..5).map(|k| flows(&map, x1 - 2, y + k)).collect();
                println!("seed {seed} x {x0}..={x1} y {y} start {:?} {run:?}", starts[0]);
            }
        }
    }
}

/// Where a General dams, seed by seed (for the dam tests):
/// `cargo test --release -p gc_game --lib dam_sites -- --ignored --nocapture`.
#[test]
#[ignore = "a probe: prints where a General dams"]
fn dam_sites() {
    let real = Real::load();
    let next = std::sync::atomic::AtomicU64::new(1);
    let probe = || loop {
        let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if seed > 40 {
            break;
        }
        let game = Headless::new(&real, conquest::make_map(GROWN, 0, seed), &SIDES, seed);
        let mut plan = game.plan(Tempo::Swift, Victories::BOTH);
        plan.start[0] = (6000, 3000);
        let mut world = game.world(&plan);
        let mut minds = game.minds();
        minds.add(game.mind(0, Difficulty::General, 0, None));
        game.open(&mut world, World::tick);
        let (mut up, mut full) = (None, None);
        while world.tick_count() < 9 * 60 * TICKS_PER_SECOND && full.is_none() {
            let mut cmds = Vec::new();
            minds.tick(&world, &mut cmds);
            world.tick(&cmds);
            let r = world.flood().rivers();
            if let Some(d) = r.dams().first() {
                up.get_or_insert(world.tick_count() / TICKS_PER_SECOND);
                if r.dam_level(0) * 3 >= DAM_CREST * 2 {
                    let below = gc_ai::river::below_dam(r, d.stretch());
                    let fords: usize = (r.ford_groups())
                        .filter(|(st, _)| below[1..].contains(st))
                        .map(|(_, f)| f.len())
                        .sum();
                    full = Some((world.tick_count() / TICKS_PER_SECOND, fords));
                }
            }
        }
        let start = conquest::player_starts(&game.map, 2)[0];
        let r = world.flood().rivers();
        let st = world.structures().unwrap();
        let tiles = r.dams().first().map(|d| {
            let at = |h: &gc_sim::StructureHandle| {
                let v = st.iter().find(|v| v.handle == *h);
                v.map(|v| (v.tile, v.turn))
            };
            (d.owner(), d.tiles().iter().filter_map(at).collect::<Vec<_>>())
        });
        println!("seed {seed} start {start:?} up {up:?} full, ford tiles below {full:?} {tiles:?}");
    };
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(probe);
        }
    });
}
