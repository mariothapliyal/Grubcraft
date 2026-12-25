use gc_fixed::{Angle, FxVec2};
use gc_sim::scenario::DRILL_UNITS;
use gc_sim::{Command, Ground, MatchSetup, PlayerCommand, Sky, Spell, Weather, World};

use super::*;

const MAP: u32 = 64;

/// A world on `ground` under `sky`.
fn world(ground: Ground, sky: Sky) -> World {
    World::new(&MatchSetup {
        seed: 1,
        capacities: Default::default(),
        units: &DRILL_UNITS,
        map_tiles: MAP,
        nav: &[],
        teams: &[],
        ground,
        champions: false,
        sky,
        generals: false,
    })
}

fn flat() -> World {
    world(Ground::FLAT, Sky::STILL)
}

fn run(w: &mut World, t: &mut Tracks, ticks: u32, commands: &[PlayerCommand]) {
    for k in 0..ticks {
        w.tick(if k == 0 { commands } else { &[] });
        t.tick(w, MAP, (&DRILL_UNITS, &[], &[]), |p| p != 0);
    }
}

/// `side` raises a regiment for each of `from` and marches each `by` tiles.
fn march(w: &mut World, t: &mut Tracks, side: PlayerId, from: &[(i32, i32)], by: (i32, i32)) {
    let spawns: Vec<PlayerCommand> = from
        .iter()
        .map(|&(x, y)| PlayerCommand {
            player: side,
            command: Command::SpawnRegiment {
                unit: 0,
                position: FxVec2::from_ints(x, y),
                facing: Angle(if by.0 != 0 { 0 } else { 0x4000 }),
            },
        })
        .collect();
    let before: Vec<_> = w.regiments.iter().map(|r| r.handle).collect();
    run(w, t, 1, &spawns);
    let moves: Vec<PlayerCommand> = (w.regiments.iter())
        .filter(|r| !before.contains(&r.handle))
        .map(|r| PlayerCommand {
            player: side,
            command: Command::MoveTo {
                regiment: r.handle,
                target: r.position + FxVec2::from_ints(by.0, by.1),
                facing: None,
                files: 0,
                pace: gc_fixed::Fx::ZERO,
                brigade: 0,
            },
        })
        .collect();
    run(w, t, 1, &moves);
}

fn words(t: &Tracks, w: &World, tile: (i32, i32)) -> Option<Vec<String>> {
    t.tip(tile, w.tick_count(), |_| true)
        .map(|(_, lines)| lines)
}

fn shown(t: &Tracks, tile: (usize, usize)) -> bool {
    let mut out = Vec::new();
    t.paint(|_| true, &mut out);
    out.iter()
        .any(|&(i, worn)| i as usize == tile.1 * MAP as usize + tile.0 && worn > 0)
}

#[test]
fn one_regiment_on_dry_grass_reads_as_one_and_fades_in_about_a_minute() {
    let (mut w, mut t) = (flat(), Tracks::default());
    march(&mut w, &mut t, 1, &[(10, 32)], (30, 0));
    run(&mut w, &mut t, 30 * 20, &[]);
    let lines = words(&t, &w, (20, 32)).expect("a track");
    assert_eq!(lines, ["A regiment or two", "Heading east, a moment ago"]);
    assert!(shown(&t, (20, 32)));
    assert_eq!(words(&t, &w, (20, 50)), None);
    run(&mut w, &mut t, 80 * 20, &[]);
    assert_eq!(words(&t, &w, (20, 32)), None);
    assert!(t.chunks.iter().all(Option::is_none));
}

#[test]
fn men_still_walking_are_not_given_away() {
    let (mut w, mut t) = (flat(), Tracks::default());
    march(&mut w, &mut t, 1, &[(10, 32)], (30, 0));
    run(&mut w, &mut t, HELD_BACK - 20, &[]);
    assert!(t.steps.len() > 10, "it marches");
    let mut out = Vec::new();
    t.paint(|_| true, &mut out);
    assert!(out.is_empty());
    assert_eq!(words(&t, &w, (12, 32)), None);
    run(&mut w, &mut t, 40, &[]);
    assert!(words(&t, &w, (10, 32)).is_some());
}

#[test]
fn ten_in_column_cut_a_deep_track_that_gives_no_number() {
    let (mut w, mut t) = (flat(), Tracks::default());
    for _ in 0..10 {
        march(&mut w, &mut t, 1, &[(6, 32)], (50, 0));
        run(&mut w, &mut t, 4 * 20, &[]);
    }
    run(&mut w, &mut t, HELD_BACK, &[]);
    let lines = words(&t, &w, (36, 32)).expect("a track");
    assert_eq!(lines[0], "A large force");
    assert!(lines.iter().all(|l| !l.chars().any(|c| c.is_ascii_digit())));
}

#[test]
fn ten_abreast_leave_a_wide_track() {
    let (mut w, mut t) = (flat(), Tracks::default());
    let line: Vec<_> = (0..10).map(|i| (10, 8 + 5 * i)).collect();
    march(&mut w, &mut t, 1, &line, (20, 0));
    run(&mut w, &mut t, 27 * 20, &[]);
    for i in 0..10 {
        assert!(words(&t, &w, (20, 8 + 5 * i)).is_some(), "lane {i}");
    }
}

#[test]
fn water_and_fords_keep_none() {
    // A strip of shallows from north to south.
    let heights: Vec<u16> = (0..MAP * MAP)
        .map(|i| {
            if (20..24).contains(&(i % MAP)) {
                90
            } else {
                110
            }
        })
        .collect();
    let ground = Ground {
        heights: &heights,
        water_level: 100,
        ..Ground::FLAT
    };
    let (mut w, mut t) = (world(ground, Sky::STILL), Tracks::default());
    march(&mut w, &mut t, 1, &[(10, 32)], (30, 0));
    run(&mut w, &mut t, 30 * 20, &[]);
    assert!(words(&t, &w, (16, 32)).is_some());
    assert_eq!(words(&t, &w, (21, 32)), None);
    assert!(!shown(&t, (21, 32)));
}

#[test]
fn mud_and_snow_keep_a_track_four_times_as_long() {
    let soft = vec![1u8; (MAP * MAP) as usize];
    let mud = Ground {
        footing: &soft,
        ..Ground::FLAT
    };
    let snow = [Spell {
        at: 0,
        weather: Weather {
            kind: WeatherKind::Snow,
            strength: 200,
            ..Weather::FAIR
        },
    }];
    let snowing = Sky {
        spells: &snow,
        ..Sky::STILL
    };
    for mut w in [world(mud, Sky::STILL), world(Ground::FLAT, snowing)] {
        let mut t = Tracks::default();
        march(&mut w, &mut t, 1, &[(10, 32)], (30, 0));
        run(&mut w, &mut t, 150 * 20, &[]);
        let lines = words(&t, &w, (20, 32)).expect("still there");
        assert_eq!(lines[1], "Heading east, about two minutes ago");
    }
}

#[test]
fn crossing_armies_read_as_more_than_one_way() {
    let (mut w, mut t) = (flat(), Tracks::default());
    march(&mut w, &mut t, 1, &[(10, 32)], (30, 0));
    run(&mut w, &mut t, 12 * 20, &[]);
    march(&mut w, &mut t, 2, &[(24, 16)], (0, 30));
    run(&mut w, &mut t, 30 * 20, &[]);
    let lines = words(&t, &w, (24, 32)).expect("a track");
    assert!(lines[1].starts_with("Going more than one way"), "{lines:?}");
}

#[test]
fn a_tile_out_of_sight_gives_no_words_and_no_wear() {
    let (mut w, mut t) = (flat(), Tracks::default());
    march(&mut w, &mut t, 1, &[(10, 32)], (30, 0));
    run(&mut w, &mut t, 30 * 20, &[]);
    let dark = |tile: (i32, i32)| tile.0 >= 20;
    assert_eq!(t.tip((15, 32), w.tick_count(), dark), None);
    assert!(t.tip((25, 32), w.tick_count(), dark).is_some());
    let mut out = Vec::new();
    t.paint(dark, &mut out);
    assert!(!out.is_empty());
    assert!(out.iter().all(|&(i, _)| i % MAP >= 20));
}

#[test]
fn your_own_march_neither_leaves_tracks_nor_spoils_a_strangers() {
    let (mut w, mut t) = (flat(), Tracks::default());
    march(&mut w, &mut t, 1, &[(10, 32)], (30, 0));
    run(&mut w, &mut t, 25 * 20, &[]);
    march(&mut w, &mut t, 0, &[(20, 20), (20, 50)], (0, 12));
    run(&mut w, &mut t, 25 * 20, &[]);
    assert_eq!(words(&t, &w, (20, 24)), None);
    let lines = words(&t, &w, (20, 32)).expect("the stranger's");
    assert!(lines[1].starts_with("Heading east"), "{lines:?}");
}

#[test]
fn a_trail_ends_where_the_woods_begin() {
    let cover: Vec<u8> = (0..MAP * MAP)
        .map(|i| if i % MAP >= 24 { 2 } else { 0 })
        .collect();
    let ground = Ground {
        cover: &cover,
        ..Ground::FLAT
    };
    let (mut w, mut t) = (world(ground, Sky::STILL), Tracks::default());
    march(&mut w, &mut t, 1, &[(10, 32)], (20, 0));
    run(&mut w, &mut t, 35 * 20, &[]);
    assert!(words(&t, &w, (20, 32)).is_some());
    let mut out = Vec::new();
    t.paint(|_| true, &mut out);
    assert!(out.iter().all(|&(i, _)| i % MAP < 24));
}

#[test]
fn a_beaten_path_does_not_grow_into_an_army() {
    let (mut w, mut t) = (flat(), Tracks::default());
    let mut most = 0;
    for _ in 0..24 {
        march(&mut w, &mut t, 1, &[(10, 32)], (30, 0));
        run(&mut w, &mut t, 25 * 20, &[]);
        most = most.max(t.get((20, 32)).map_or(0, |t| t.mass));
    }
    let one = w.regiments.iter().map(|r| r.models).max().expect("men");
    // Five or so to a window, and half of what went before.
    assert!(most <= one * 12, "{most} from regiments of {one}");
}

#[test]
fn a_paused_world_ages_nothing() {
    let (mut w, mut t) = (flat(), Tracks::default());
    march(&mut w, &mut t, 1, &[(10, 32)], (30, 0));
    run(&mut w, &mut t, 30 * 20, &[]);
    let before = words(&t, &w, (20, 32));
    for _ in 0..10_000 {
        t.tick(&w, MAP, (&DRILL_UNITS, &[], &[]), |p| p != 0);
    }
    assert_eq!(words(&t, &w, (20, 32)), before);
}

/// The cost of a round with 200 regiments marching; run in release with
/// `--ignored --nocapture`.
#[test]
#[ignore = "a timing"]
fn time_a_round_with_two_hundred_regiments() {
    let (mut w, mut t) = (flat(), Tracks::default());
    let block: Vec<_> = (0..200)
        .map(|i| (2 + 3 * (i % 20), 2 + 3 * (i / 20)))
        .collect();
    march(&mut w, &mut t, 1, &block, (0, 30));
    let (mut spent, mut rounds) = (std::time::Duration::ZERO, 0);
    for _ in 0..600 {
        w.tick(&[]);
        let due = w.tick_count() >= t.round + ROUND;
        let start = std::time::Instant::now();
        t.tick(&w, MAP, (&DRILL_UNITS, &[], &[]), |p| p != 0);
        if due {
            spent += start.elapsed();
            rounds += 1;
        }
    }
    println!("{rounds} rounds, {:?} each", spent / rounds);
}

/// What asking for every track costs on a big map trodden all over.
#[test]
#[ignore = "a timing"]
fn time_painting_a_big_trodden_map() {
    const BIG: usize = 768;
    let mut t = Tracks {
        tiles: BIG,
        chunks: vec![None; BIG.div_ceil(CHUNK).pow(2)],
        ..Tracks::default()
    };
    for (x, y) in (0..BIG).flat_map(|y| (0..BIG).map(move |x| (x, y))) {
        *t.record(x, y) = Track {
            mass: 100,
            left: 100,
            ..Track::default()
        };
    }
    let mut out = Vec::new();
    t.paint(|_| true, &mut out);
    let start = std::time::Instant::now();
    t.paint(|_| true, &mut out);
    let paint = start.elapsed();
    let start = std::time::Instant::now();
    t.fade(1, false);
    println!("paint {paint:?}, fade {:?}", start.elapsed());
}

#[test]
fn a_way_in_words_has_north_up_the_map() {
    assert_eq!(way_word(Vec2::new(0.0, -40.0)), "north");
    assert_eq!(way_word(Vec2::new(40.0, 40.0)), "south-east");
    assert_eq!(way_word(Vec2::new(-40.0, -2.0)), "west");
}
