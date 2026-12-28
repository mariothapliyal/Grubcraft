//! Hills and woods in the way of sight, ambushes from behind them, and the
//! traits that hide troops and find them (docs/20-ambushes.md, "Line of
//! sight and dead ground").

mod common;

use gc_fixed::{Angle, Fx, FxVec2};
use gc_sim::scenario::DRILL_UNITS;
use gc_sim::structures::{Armour, Role, Trap, WallTwist};
use gc_sim::tricks::{ANTENNAE, SCOUT, STEALTHY, TALL};
use gc_sim::vision::{LINES_EVERY, LINGER_TICKS, SIGHT, SIGHT_EVERY};
use gc_sim::{
    BuildingStats, Capacities, Command, ConquestSetup, Cover, Ground, MatchSetup, RegimentHandle,
    TICKS_PER_SECOND, UnitStats, Victories, World,
};

use common::{order, run};

const MAP: u32 = 96;
const EAST: Angle = Angle(0);
const WEST: Angle = Angle(0x8000);
const SPEARS: u16 = 0;
const ARCHERS: u16 = 2;

/// Land with a ridge two tiles high along x 46 to 49, and one wooded tile
/// in a corner so the map has cover.
fn ridge() -> (Vec<u16>, Vec<u8>) {
    let n = MAP * MAP;
    let heights = (0..n)
        .map(|i| match i % MAP {
            45 | 50 => 512,
            46..=49 => 768,
            _ => 256,
        })
        .collect();
    let cover = (0..n).map(|i| if i == 0 { Cover::Wood as u8 } else { 0 });
    (heights, cover.collect())
}

fn on((heights, cover): &(Vec<u16>, Vec<u8>), units: &[UnitStats], fog: bool) -> World {
    let nav = vec![1u8; (MAP * gc_sim::nav::CELLS_PER_TILE as u32).pow(2) as usize];
    let mut w = World::new(&MatchSetup {
        seed: 7,
        capacities: Capacities { regiments: 16 },
        units,
        map_tiles: MAP,
        nav: &nav,
        teams: &[],
        ground: Ground {
            heights,
            cover,
            ..Ground::FLAT
        },
        champions: false,
        sky: gc_sim::Sky::STILL,
        generals: false,
    });
    if fog {
        let hall = BuildingStats {
            role: Role::Main,
            tier: 1,
            upgrades_from: None,
            cost_grub: 400,
            cost_marrow: 0,
            build_ticks: 100,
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
            twist: WallTwist::None,
            trap: Trap::None,
        };
        assert!(w.conquest(&ConquestSetup {
            buildings: &[hall],
            structures: 16,
            victories: Victories {
                annihilation: true,
                heart: false,
            },
            ..ConquestSetup::default()
        }));
    }
    w
}

fn spawn(w: &mut World, player: u8, unit: u16, x: i32, y: i32) -> RegimentHandle {
    common::spawn_at(
        w,
        player,
        unit,
        FxVec2::new(Fx::from_int(x), Fx::from_int(y)),
        if player == 0 { EAST } else { WEST },
    )
}

/// Long enough for everyone to have looked and every sighting to lapse.
const SETTLE: u32 = LINGER_TICKS as u32 + LINES_EVERY + SIGHT_EVERY + 2;

fn attack(w: &mut World, player: u8, regiment: RegimentHandle, target: RegimentHandle) -> bool {
    order(w, player, Command::Attack { regiment, target })
}

#[test]
fn an_army_behind_a_ridge_is_hidden_until_someone_looks_over_it() {
    for fog in [false, true] {
        let mut w = on(&ridge(), &DRILL_UNITS, fog);
        let ours = spawn(&mut w, 0, SPEARS, 36, 48);
        let theirs = spawn(&mut w, 1, SPEARS, 60, 48);
        run(&mut w, SETTLE);
        assert!(!w.sees(0, theirs) && !w.sees(1, ours), "fog {fog}");
        // In fog of war it isn't told: it would give away who is near.
        assert!(
            w.hidden(ours) != fog && w.hidden(theirs) != fog,
            "fog {fog}"
        );
        assert!(!attack(&mut w, 0, ours, theirs), "nobody to name");
        // A friend on the crest sees down both sides, and is seen.
        let lookout = spawn(&mut w, 0, SPEARS, 48, 20);
        run(&mut w, SETTLE);
        assert!(w.sees(0, theirs) && w.sees(1, lookout), "fog {fog}");
        assert!(!w.sees(1, ours) && !w.hidden(theirs), "fog {fog}");
        assert!(attack(&mut w, 0, ours, theirs));
    }
}

#[test]
fn an_army_out_of_reach_in_the_fog_is_not_hiding() {
    let mut w = on(&ridge(), &DRILL_UNITS, true);
    let ours = spawn(&mut w, 0, SPEARS, 10, 48);
    spawn(&mut w, 1, SPEARS, 85, 48);
    run(&mut w, SETTLE);
    assert!(!w.hidden(ours));
}

#[test]
fn a_wood_hides_what_stands_beyond_it() {
    let mut land = ridge();
    land.0.fill(256);
    for (i, c) in land.1.iter_mut().enumerate() {
        if (43..53).contains(&(i as u32 % MAP)) {
            *c = Cover::Wood as u8;
        }
    }
    let mut w = on(&land, &DRILL_UNITS, false);
    let ours = spawn(&mut w, 0, SPEARS, 36, 48);
    let theirs = spawn(&mut w, 1, SPEARS, 60, 48);
    run(&mut w, SETTLE);
    assert!(!w.sees(0, theirs) && !w.sees(1, ours));
}

/// `ours` waits behind the ridge as `theirs` stands just beyond it, with or
/// without somebody on the crest to watch; whether charging springs an
/// ambush.
fn charge_over(fog: bool, watched: bool) -> bool {
    let quick = UnitStats {
        speed: Fx::from_int(6),
        ..DRILL_UNITS[0]
    };
    let mut w = on(&ridge(), &[quick], fog);
    let ours = spawn(&mut w, 0, 0, 41, 48);
    let theirs = spawn(&mut w, 1, 0, 58, 48);
    if watched {
        spawn(&mut w, 0, 0, 48, 24);
    }
    run(&mut w, 2 * SETTLE);
    assert!(!w.sees(1, ours));
    if watched {
        assert!(attack(&mut w, 0, ours, theirs));
    } else {
        assert!(order(
            &mut w,
            0,
            Command::AttackMove {
                regiment: ours,
                target: FxVec2::new(Fx::from_int(60), Fx::from_int(48)),
                facing: None,
                files: 0,
                pace: Fx::ZERO,
                brigade: 0,
            },
        ));
    }
    for _ in 0..30 * TICKS_PER_SECOND {
        w.tick(&[]);
        if let Some(a) = w.ambushes().first() {
            assert_eq!((a.ambusher, a.victim), (ours, theirs));
            assert!(w.caught_off_guard(theirs));
            return true;
        }
        if w.regiments.get(ours).is_some_and(|r| r.engaged) {
            return false;
        }
    }
    panic!("never met");
}

#[test]
fn a_charge_over_the_crest_is_an_ambush_if_somebody_watched_the_victim() {
    for fog in [false, true] {
        assert!(charge_over(fog, true), "fog {fog}");
        assert!(!charge_over(fog, false), "both stumble on each other");
    }
}

#[test]
fn archers_shoot_over_the_hill_at_what_a_friend_sees_and_give_themselves_away() {
    let mut w = on(&ridge(), &DRILL_UNITS, false);
    let archers = spawn(&mut w, 0, ARCHERS, 41, 48);
    let theirs = spawn(&mut w, 1, SPEARS, 56, 48);
    run(&mut w, SETTLE);
    let whole = w.regiments.get(theirs).unwrap().models;
    run(&mut w, 10 * TICKS_PER_SECOND);
    assert_eq!(w.regiments.get(theirs).unwrap().models, whole);
    assert!(!w.sees(1, archers));
    spawn(&mut w, 0, SPEARS, 48, 20);
    let mut shown = false;
    for _ in 0..20 * TICKS_PER_SECOND {
        w.tick(&[]);
        shown |= w.sees(1, archers);
    }
    assert!(shown);
    assert!((w.regiments.get(theirs)).is_none_or(|r| r.models < whole));
}

#[test]
fn an_army_behind_a_hill_still_holds_the_field_against_one_as_strong() {
    let mut w = on(&ridge(), &DRILL_UNITS, false);
    for y in [30, 40, 50, 60] {
        spawn(&mut w, 0, SPEARS, 36, y);
    }
    spawn(&mut w, 1, SPEARS, 60, 48);
    run(&mut w, 20 * TICKS_PER_SECOND);
    assert_eq!(w.verdict(), None);
}

#[test]
fn a_copied_world_knows_what_the_hill_hides() {
    let mut w = on(&ridge(), &DRILL_UNITS, false);
    spawn(&mut w, 0, SPEARS, 36, 48);
    spawn(&mut w, 1, SPEARS, 60, 48);
    run(&mut w, SETTLE);
    let mut copy = w.clone();
    for _ in 0..40 {
        w.tick(&[]);
        copy.tick(&[]);
        assert_eq!(w.state_hash(), copy.state_hash());
    }
}

/// How far off, in tiles, a watcher of `watcher` first spots a regiment of
/// `hider` standing (or marching) in `kind` of cover all over the map but
/// for a strip.
fn spotted_from(watcher: u64, hider: u64, kind: Cover, marching: bool) -> i32 {
    let land = (vec![256u16; (MAP * MAP) as usize], {
        let tile = |i: u32| if i % MAP < 50 { kind as u8 } else { 0 };
        (0..MAP * MAP).map(tile).collect::<Vec<u8>>()
    });
    let with = |tricks| UnitStats {
        tricks,
        speed: Fx::from_ratio(1, 8),
        ..DRILL_UNITS[0]
    };
    // The nearest gap it isn't spotted over, a tile at a time.
    (1..32)
        .rev()
        .find(|&gap| {
            let mut w = on(&land, &[with(watcher), with(hider)], false);
            let theirs = spawn(&mut w, 1, 1, 46, 48);
            let stats = w.units()[1];
            let half = stats.block_size_in(gc_sim::Formation::default(), stats.files, stats.models);
            let deep = half.1.ceil_int();
            if marching {
                assert!(order(
                    &mut w,
                    1,
                    Command::MoveTo {
                        regiment: theirs,
                        target: FxVec2::new(Fx::from_int(46), Fx::from_int(80)),
                        facing: Some(WEST),
                        files: 0,
                        pace: Fx::ZERO,
                        brigade: 0,
                    },
                ));
            }
            spawn(&mut w, 0, 0, 46 + deep + gap, 48);
            run(&mut w, 3);
            w.sees(0, theirs)
        })
        .unwrap_or(0)
}

#[test]
fn scouts_find_what_hides_and_some_troops_hide_well() {
    let still = |watcher, hider, kind| spotted_from(watcher, hider, kind, false);
    let wood = still(0, 0, Cover::Wood);
    assert!((3..=5).contains(&wood), "{wood}");
    assert!((7..=9).contains(&still(SCOUT, 0, Cover::Wood)));
    assert!((9..=11).contains(&still(ANTENNAE, 0, Cover::Wood)));
    assert!((9..=11).contains(&still(ANTENNAE, STEALTHY, Cover::Grass)));
    assert!((1..=3).contains(&still(0, STEALTHY, Cover::Wood)));
    assert!((5..=7).contains(&still(0, TALL, Cover::Wood)));
    // Grass hides nobody tall, and only the stealthy on the march.
    assert!(still(0, TALL, Cover::Grass) > 20);
    assert!(spotted_from(0, 0, Cover::Grass, true) > 20);
    assert!((2..=4).contains(&spotted_from(0, STEALTHY, Cover::Grass, true)));
}

#[test]
fn sight_in_the_fog_still_ends_where_it_did() {
    let mut w = on(&ridge(), &DRILL_UNITS, true);
    let near = spawn(&mut w, 1, SPEARS, 40, 10);
    let far = spawn(&mut w, 1, SPEARS, 40, 90);
    spawn(&mut w, 0, SPEARS, 40, 10 + SIGHT.floor_int());
    run(&mut w, SETTLE);
    assert!(w.sees(0, near) && !w.sees(0, far));
}

/// What it costs when 300 regiments a side stand across a ridge, no two of
/// them in sight of each other: every line between them is looked along.
/// `cargo test -p gc_sim --release --test dead_ground -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, run by hand"]
fn two_great_armies_across_a_ridge() {
    const SIDE: u32 = 512;
    let n = SIDE * SIDE;
    let heights: Vec<u16> = (0..n)
        .map(|i| {
            if (250..260).contains(&(i % SIDE)) {
                1024
            } else {
                256
            }
        })
        .collect();
    let cover: Vec<u8> = (0..n).map(|i| u8::from(i == 0)).collect();
    let nav = vec![1u8; (SIDE * gc_sim::nav::CELLS_PER_TILE as u32).pow(2) as usize];
    let mut w = World::new(&MatchSetup {
        seed: 7,
        capacities: Capacities { regiments: 600 },
        units: &DRILL_UNITS,
        map_tiles: SIDE,
        nav: &nav,
        teams: &[],
        ground: Ground {
            heights: &heights,
            cover: &cover,
            ..Ground::FLAT
        },
        champions: false,
        sky: gc_sim::Sky::STILL,
        generals: false,
    });
    for k in 0..300 {
        for (player, x) in [(0u8, 20 + k % 10 * 16), (1, 500 - k % 10 * 16)] {
            spawn(&mut w, player, SPEARS, x, 20 + k / 10 * 15);
        }
    }
    let mut ms: Vec<f64> = (0..200)
        .map(|_| {
            let t = std::time::Instant::now();
            w.tick(&[]);
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    println!("first ticks {:.2?}", &ms[..3]);
    ms.drain(..20);
    ms.sort_by(f64::total_cmp);
    let hidden = (w.regiments.iter()).filter(|r| w.hidden(r.handle)).count();
    println!(
        "{hidden} hidden, p50 {:.2} ms, worst {:.2} ms",
        ms[90], ms[179]
    );
}

#[test]
fn chunked_clear_line_matches_tile_reference_in_dead_ground() {
    use gc_fixed::isqrt_u64;
    use gc_sim::Terrain;
    use gc_sim::lines::{EYES, HIGH_EYES, TALL_EYES, TREES, WOOD_DEPTH, WOOD_EDGE};

    const SHIFT: u32 = Fx::ONE.raw().trailing_zeros();

    let reference = |g: &Terrain, a: (FxVec2, i32), b: (FxVec2, i32)| -> bool {
        let turned = (a.0.x, a.0.y) > (b.0.x, b.0.y);
        let ((p, up), (q, uq)) = if turned { (b, a) } else { (a, b) };
        let [px, py, qx, qy] = [p.x, p.y, q.x, q.y].map(Fx::floor_int);
        let rise = |x: i32, y: i32| {
            let pt = FxVec2::new(Fx::from_int(x) + Fx::HALF, Fx::from_int(y) + Fx::HALF);
            g.height(pt).max(g.water_line_on(x, y))
        };
        let cover = |x: i32, y: i32| {
            g.cover(FxVec2::new(
                Fx::from_int(x) + Fx::HALF,
                Fx::from_int(y) + Fx::HALF,
            ))
        };
        let d = q - p;
        let (zp, zq) = (rise(px, py) + up, rise(qx, qy) + uq);
        let far = u64::from(Fx::from_int(65).raw().unsigned_abs());
        if d.length_sq_raw() >= far * far {
            for k in 1..64 {
                let along = |from: Fx, way: Fx| {
                    let s = i64::from(way.raw()) * i64::from(k) / 64;
                    ((i64::from(from.raw()) + s) >> SHIFT) as i32
                };
                if rise(along(p.x, d.x), along(p.y, d.y)) * 64 > zp * (64 - k) + zq * k {
                    return false;
                }
            }
        }
        let n = (isqrt_u64(d.length_sq_raw()) >> SHIFT) as i32;
        if n < 2 {
            return true;
        }
        let (mut trees, mut run) = (0, 0);
        let mut leaving = cover(px, py) == Cover::Wood;
        let entering = cover(qx, qy) == Cover::Wood;
        for k in 1..n {
            let step = |from: Fx, way: Fx| {
                let s = i64::from(way.raw()) * i64::from(k) / i64::from(n);
                ((i64::from(from.raw()) + s) >> SHIFT) as i32
            };
            let (x, y) = (step(p.x, d.x), step(p.y, d.y));
            let line = zp * (n - k) + zq * k;
            let ground = rise(x, y);
            if ground * n > line {
                return false;
            }
            if (ground + TREES) * n > line && cover(x, y) == Cover::Wood {
                if leaving && k <= WOOD_EDGE {
                    continue;
                }
                leaving = false;
                trees += 1;
                run += 1;
                if trees >= WOOD_DEPTH + if entering { WOOD_EDGE } else { 0 } {
                    return false;
                }
            } else {
                (leaving, run) = (false, 0);
            }
        }
        let among = if entering { run.min(WOOD_EDGE) } else { 0 };
        trees - among < WOOD_DEPTH
    };

    let side = MAP as i32;
    let n = (side * side) as usize;
    let heights: Vec<u16> = (0..n)
        .map(|i| {
            let (x, y) = (i as i32 % side, i as i32 / side);
            if (45..=49).contains(&x) {
                896
            } else {
                256 + ((x * 19 + y * 7) % 384) as u16
            }
        })
        .collect();
    let cover: Vec<u8> = (0..n)
        .map(|i| {
            let (x, y) = (i as i32 % side, i as i32 / side);
            if (15..29).contains(&x) && (10..86).contains(&y)
                || (62..76).contains(&x) && (20..80).contains(&y)
            {
                Cover::Wood as u8
            } else {
                Cover::Open as u8
            }
        })
        .collect();
    let own: Vec<u16> = (0..n)
        .map(|i| {
            if (30..44).contains(&(i as i32 % side)) {
                580
            } else {
                0
            }
        })
        .collect();
    let g = Terrain::new(
        &Ground {
            heights: &heights,
            water_level: 320,
            water_levels: &own,
            cover: &cover,
            ..Ground::FLAT
        },
        MAP,
    );
    for k in 0..2000 {
        let pt = |a: i32, b: i32| {
            FxVec2::new(
                Fx::from_ratio((k * a + 1) % (side * 4), 4),
                Fx::from_ratio((k * b + 3) % (side * 4), 4),
            )
        };
        let eyes = [EYES, TALL_EYES, HIGH_EYES];
        let a = (pt(31, 13), eyes[(k as usize) % 3]);
        let b = (pt(17, 23), eyes[((k + 2) as usize) % 3]);
        assert_eq!(g.clear_line(a, b), reference(&g, a, b), "k={k}");
    }
}

#[test]
fn antennae_visibility_is_identical_under_same_tick_symmetry_reuse() {
    let normal = DRILL_UNITS[SPEARS as usize];
    let antennae = UnitStats {
        tricks: ANTENNAE,
        ..normal
    };
    let units = [normal, antennae];
    // Test both slot orders:
    // - antennae_first = true:  slot 0 has ANTENNAE, slot 1 is normal
    // - antennae_first = false: slot 0 is normal, slot 1 has ANTENNAE
    // Both regiments stand on opposite sides of the ridge, separated by ~8 tiles
    // (> EARSHOT = 4, <= ANTENNAE_TILES = 10), so only the ANTENNAE regiment
    // notices the other. On tick 0, both run `overlooked` on the same tick.
    for antennae_first in [true, false] {
        let mut w = on(&ridge(), &units, false);
        let (ant_reg, norm_reg) = if antennae_first {
            let a = spawn(&mut w, 0, 1, 43, 48);
            let b = spawn(&mut w, 1, 0, 53, 48);
            (a, b)
        } else {
            let b = spawn(&mut w, 1, 0, 53, 48);
            let a = spawn(&mut w, 0, 1, 43, 48);
            (a, b)
        };
        run(&mut w, SETTLE);
        assert!(
            w.sees(0, norm_reg),
            "antennae side should detect enemy behind ridge within ANTENNAE_TILES (antennae_first={antennae_first})"
        );
        assert!(
            !w.sees(1, ant_reg),
            "normal side should NOT see antennae enemy behind ridge beyond EARSHOT (antennae_first={antennae_first})"
        );
    }
}
