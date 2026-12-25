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

/// A grown map with a river near the first start, where a General dams too
/// (see the probes at the end).
const SEED: u64 = 18;
pub(crate) const GROWN: usize = gc_map::SHIPPED.len() + 1 + gc_map::wilds::Wildness::ALL.len();
pub(crate) const SIDES: [Faction; 2] = [Faction::EmberClans, Faction::EmberClans];

/// A bridge's place over the river near the first start, and where the
/// soldiers and rafts of these tests go by it: found on the land, so a
/// change to how land grows moves them with the river.
#[derive(Clone, Debug)]
pub(crate) struct Site {
    /// The deck's row, and its tiles along it.
    pub y: i32,
    pub deck: std::ops::RangeInclusive<i32>,
    /// Where the rafts go in, upstream of the bridge, and where the worker
    /// that tips them stands.
    pub raft: (i16, i16),
    tipper: (i32, i32),
    /// Where three regiments hack at the bridge from, by its end nearer the
    /// first start. (The first has the bridge in its sight: a structure is
    /// seen only from near.)
    by: [(i32, i32); 3],
}

impl Site {
    /// The nearest place to the first start on `map` where a river of 5 to
    /// 8 tiles runs up or down the map between banks a soldier can stand on.
    fn find(map: &gc_map::Map) -> Option<Site> {
        let n = map.tiles as i32;
        let ground = map.tile_ground(&map.nav_costs());
        let stands = map.standable(&ground);
        let at = |x: i32, y: i32| (y * n + x) as usize;
        let wet = |x: i32, y: i32| map.flow[at(x, y)] != 0;
        let deep = |x: i32, y: i32| wet(x, y) && ground[at(x, y)] != gc_map::Ground::Ford;
        let stand = |x: i32, y: i32| stands[at(x, y)] && !wet(x, y);
        let start = conquest::player_starts(map, SIDES.len())[0];
        // The way along the map a tile's water runs: 1 down it, -1 up it.
        let runs = |x: i32, y: i32| match map.flow[at(x, y)] & 7 {
            2 => 1,
            6 => -1,
            _ => 0,
        };
        let site = |x0: i32, y: i32| {
            let wide = (1..=9).find(|w| !wet(x0 + w, y))?;
            let (x1, middle) = (x0 + wide - 1, x0 + wide / 2);
            let down = runs(middle, y);
            let sound = (5..=8).contains(&wide)
                && !wet(x0 - 1, y)
                && down != 0
                && (x0..=x1).all(|x| deep(x, y))
                && (1..=6).all(|k| deep(middle, y - down * k));
            if !sound {
                return None;
            }
            let near = |x: i32, y: i32, ok: &dyn Fn(i32, i32) -> bool| {
                (0..5i32)
                    .flat_map(|r| (-r..=r).flat_map(move |dy| (-r..=r).map(move |dx| (dx, dy))))
                    .map(|(dx, dy)| (x + dx, y + dy))
                    .find(|&(x, y)| ok(x, y))
            };
            // The raft goes in by the far bank, out of the bridge's way.
            let (side, end) = if start.0 < x0 { (1, x0) } else { (-1, x1) };
            let up = y - down * 5;
            let bank = (1..12).find(|k| !wet(middle + side * k, up))?;
            let raft = (middle + side * (bank - 1), up);
            let tipper = near(raft.0 + 2 * side, up, &stand)?;
            let mut by = [(0, 0); 3];
            for (k, spot) in by.iter_mut().enumerate() {
                let (dx, dy) = [(3, -1), (5, 0), (4, 2)][k];
                *spot = near(end - side * dx, y + dy, &stand)?;
            }
            Some(Site {
                y,
                deck: x0..=x1,
                raft: (raft.0 as i16, raft.1 as i16),
                tipper,
                by,
            })
        };
        let far = |x: i32, y: i32| (x - start.0).abs().max((y - start.1).abs());
        let mut places: Vec<(i32, i32, i32)> = (12..n - 12)
            .flat_map(|y| (12..n - 24).map(move |x| (x, y)))
            .map(|(x, y)| (far(x, y), y, x))
            .filter(|&(d, y, x)| (16..=40).contains(&d) && wet(x, y))
            .collect();
        places.sort_unstable();
        places.into_iter().find_map(|(_, y, x)| site(x, y))
    }
}

/// Grub the mind's side starts with: the Clans' start (`conquest::start_stores`).
pub(crate) const START_GRUB: u32 = 250;
/// How long the river raids run, in seconds of game time.
const RAID_SECONDS: u32 = 5 * 60;

/// The set-up the river tests and the river-raid stress scenario share: the
/// grown map at [`SEED`], a Conquest world opened for two Ember Clans
/// sides, and player 0's computer player at `level`.
pub(crate) struct Raid<'a> {
    pub game: Headless<'a>,
    pub world: World,
    pub minds: Minds,
    pub site: Site,
}

/// The raid on its one map, its chances (`luck`) apart: whether debris
/// strikes a bridge, or jams on it, is a throw of the dice.
pub(crate) fn raid_set_up(real: &Real, level: Difficulty, grub: u32, luck: u64) -> Raid<'_> {
    let map = conquest::make_map(GROWN, 0, SEED);
    let site = Site::find(&map).expect("a river near the first start");
    let game = Headless::new(real, map, &SIDES, SEED + luck);
    let mut plan = game.plan(Tempo::Swift, Victories::BOTH);
    plan.start[0].0 = grub;
    let mut world = game.world(&plan);
    let mut minds = game.minds();
    minds.add(game.mind(0, level, 0, None));
    game.open(&mut world, World::tick);
    Raid {
        game,
        world,
        minds,
        site,
    }
}

impl Raid<'_> {
    /// Put a Timber Bridge of `owner`'s across the river at its [`Site`].
    pub fn bridge(&mut self, owner: PlayerId) {
        let bridge = self.game.real.building("Timber Bridge");
        let y = self.site.y as i16;
        let decks: Vec<_> = (self.site.deck.clone())
            .map(|x| PlayerCommand {
                player: owner,
                command: Command::SpawnStructure {
                    building: bridge,
                    tile: (x as i16, y),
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
                position: conquest::tile_centre(self.site.by[0]),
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
    let map = conquest::make_map(GROWN, 0, SEED);
    let site = Site::find(&map).expect("a river near the first start");
    let game = Headless::new(&real, map, &SIDES, SEED);
    let plan = game.plan(Tempo::Swift, gc_sim::Victories::BOTH);
    let mut world = game.world(&plan);
    let mut minds = game.minds();
    minds.add(game.mind(0, Difficulty::Veteran, 0, None));
    game.open(&mut world, World::tick);
    let worker = Kit::of(&real.data, &real.table, SIDES[0]).worker;
    let bridge = real.building("Timber Bridge");
    // The bridge, the mind's.
    let decks: Vec<_> = (site.deck.clone())
        .map(|x| PlayerCommand {
            player: 0,
            command: Command::SpawnStructure {
                building: bridge,
                tile: (x as i16, site.y as i16),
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
            position: conquest::tile_centre(site.tipper),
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
        (site.deck.clone())
            .filter_map(|x| s.iter().find(|v| v.tile == (x, site.y)))
            .map(|v| v.hp * 1000 / v.max_hp.max(1))
            .collect()
    };
    let full: u32 = hp(&world).iter().sum();
    let mut cmds = Vec::new();
    let (mut most_jam, mut lowest) = (0u8, full);
    let mut hackers = Vec::new();
    let fighter = Kit::of(&real.data, &real.table, SIDES[1]).fighter;
    let mut fighters = Vec::new();
    // (Its worker keeps off until its soldiers have seen the hackers off.)
    let end = 6 * 60 * TICKS_PER_SECOND;
    while world.tick_count() < end {
        cmds.clear();
        minds.tick(&world, &mut cmds);
        let t = world.tick_count();
        // A raft every 8 seconds for the first two minutes.
        if t.is_multiple_of(8 * TICKS_PER_SECOND)
            && t < 120 * TICKS_PER_SECOND
            && world.takes_raft(1, i32::from(site.raft.0), i32::from(site.raft.1))
        {
            cmds.push(PlayerCommand {
                player: 1,
                command: Command::Dump {
                    regiment: tipper,
                    tile: site.raft,
                },
            });
        }
        // Then three of its regiments hack at a deck tile until it is hurt,
        // and walk off (one alone is beaten off by the mind's soldiers
        // before the tile is hurt enough to mend).
        let deck = (world.structures().unwrap().iter())
            .find(|v| v.tile == ((site.deck.start() + site.deck.end()) / 2, site.y))
            .map(|v| (v.handle, v.hp * 100 / v.max_hp));
        if t == 145 * TICKS_PER_SECOND {
            fighters = regiments_of(&world, 1, fighter);
            for at in site.by {
                cmds.push(PlayerCommand {
                    player: 1,
                    command: Command::SpawnRegiment {
                        unit: fighter,
                        position: conquest::tile_centre(at),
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
                        target: conquest::tile_centre(site.tipper),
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
            position: conquest::tile_centre(raid.site.tipper),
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
                .takes_raft(1, i32::from(raid.site.raft.0), i32::from(raid.site.raft.1))
        {
            cmds.push(PlayerCommand {
                player: 1,
                command: Command::Dump {
                    regiment: tipper,
                    tile: raid.site.raft,
                },
            });
        }
        raid.world.tick(&cmds);
        if braced_at.is_none() {
            let s = raid.world.structures().unwrap();
            let up = s.iter().any(|v| {
                v.owner == 0
                    && v.building == braced
                    && v.tile.1 == raid.site.y
                    && raid.site.deck.contains(&v.tile.0)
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
    let seed = SEED;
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
    // (It draws the dam at about 8:30 and the reservoir fills by 13:10.)
    while world.tick_count() < 15 * 60 * TICKS_PER_SECOND {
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

/// The bridge's place on each seed's land, for choosing [`SEED`]:
/// `cargo test --release -p gc_game river_sites -- --ignored --nocapture`.
#[test]
#[ignore = "a probe: prints places for the bridge"]
fn river_sites() {
    for seed in 1..40 {
        let site = Site::find(&conquest::make_map(GROWN, 0, seed));
        println!("seed {seed} {site:?}");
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
        let (mut up, mut full, mut most) = (None, None, 0);
        while world.tick_count() < 12 * 60 * TICKS_PER_SECOND && full.is_none() {
            let mut cmds = Vec::new();
            minds.tick(&world, &mut cmds);
            world.tick(&cmds);
            let r = world.flood().rivers();
            if let Some(d) = r.dams().first() {
                up.get_or_insert(world.tick_count() / TICKS_PER_SECOND);
                most = most.max(r.dam_level(0));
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
            (
                d.owner(),
                d.tiles().iter().filter_map(at).collect::<Vec<_>>(),
            )
        });
        println!(
            "seed {seed} start {start:?} up {up:?} full, ford tiles below {full:?} level {most} of {DAM_CREST} {tiles:?}"
        );
    };
    std::thread::scope(|s| {
        for _ in 0..3 {
            s.spawn(probe);
        }
    });
}
