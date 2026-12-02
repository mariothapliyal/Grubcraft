//! The creep camps in play, on a real grown Conquest map with the real
//! data (docs/47-the-reach-lives.md, stage 1): a camp sleeps until a
//! player comes near, chases no further than its leash and goes home to
//! heal, a tier-1 force clears a small camp at a small cost and is paid
//! for it, and nothing is built within a camp's leash.

use gc_data::Faction;
use gc_fixed::{Angle, Fx, FxVec2};
use gc_sim::camps::{AGGRO_TILES, CampView, LEASH_TILES, Mood};
use gc_sim::{Command, PlayerCommand, PlayerId, TICKS_PER_SECOND, UnitId, Victories, World};
use gc_ui::lobby::Tempo;

use crate::conquest;
use crate::headless::{Headless, Real};

const SEED: u64 = 0xca4b;
const MAP_TILES: u32 = 384;

fn match_on(real: &Real) -> (Headless<'_>, World) {
    let map = conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, MAP_TILES, SEED);
    let h = Headless::new(real, map, &[Faction::EmberClans, Faction::Brood], SEED);
    let plan = h.plan(Tempo::Standard, Victories::default());
    let world = h.world(&plan);
    (h, world)
}

fn spawn(player: PlayerId, unit: UnitId, at: FxVec2) -> PlayerCommand {
    PlayerCommand {
        player,
        command: Command::SpawnRegiment {
            unit,
            position: at,
            facing: Angle(0),
        },
    }
}

fn hero(player: PlayerId, unit: UnitId, at: FxVec2) -> PlayerCommand {
    PlayerCommand {
        player,
        command: Command::SpawnHero {
            unit,
            position: at,
            facing: Angle(0),
            level: 1,
        },
    }
}

fn tiles(v: FxVec2) -> f32 {
    v.length().raw() as f32 / Fx::ONE.raw() as f32
}

/// The camp nearest the map's middle with exactly `regiments` creeps.
fn camp_with(world: &World, regiments: u8) -> (usize, CampView) {
    let mid = Fx::from_int(MAP_TILES as i32 / 2);
    let mid = FxVec2::new(mid, mid);
    world
        .camps()
        .enumerate()
        .filter(|(_, c)| c.regiments == regiments)
        .min_by_key(|(_, c)| (c.at - mid).length_sq_raw())
        .expect("a camp of that size")
}

/// Open ground `tiles` from `at`, towards the map's middle or away.
fn beside(world: &World, at: FxVec2, tiles: i32, k: i32) -> FxVec2 {
    let dirs = [
        (1, 0),
        (0, 1),
        (-1, 0),
        (0, -1),
        (1, 1),
        (-1, -1),
        (1, -1),
        (-1, 1),
    ];
    for r in tiles..tiles + 12 {
        for (dx, dy) in dirs.iter().cycle().skip(k as usize).take(8) {
            let p = at + FxVec2::from_ints(dx * r, dy * r);
            if world.nav().walkable(0, p) {
                return p;
            }
        }
    }
    panic!("no open ground near {at:?}");
}

fn run(world: &mut World, seconds: u32, orders: &mut Vec<PlayerCommand>) {
    for _ in 0..seconds * TICKS_PER_SECOND {
        let n = orders.len() as u32;
        let stats = world.tick(orders);
        assert_eq!(stats.commands_applied, n, "orders refused: {orders:?}");
        orders.clear();
    }
}

#[test]
fn a_camp_sleeps_until_a_player_comes_near() {
    let real = Real::load();
    let (_, mut world) = match_on(&real);
    let (k, camp) = camp_with(&world, 1);
    assert_eq!(camp.mood, Mood::Asleep);
    let yari = real.unit("Yari Ashigaru");
    let far = beside(&world, camp.at, AGGRO_TILES + 8, 0);
    let mut orders = vec![spawn(0, yari, far)];
    run(&mut world, 3, &mut orders);
    assert_eq!(
        world.camps().nth(k).unwrap().mood,
        Mood::Asleep,
        "woke from afar"
    );
    // Another comes near.
    orders.push(spawn(0, yari, beside(&world, camp.at, AGGRO_TILES - 4, 2)));
    let mut woke = false;
    for _ in 0..3 {
        run(&mut world, 1, &mut orders);
        woke |= world.camps().nth(k).unwrap().mood == Mood::Awake;
    }
    assert!(woke, "the camp never woke");
}

#[test]
fn creeps_chase_no_further_than_the_leash_and_go_home_to_heal() {
    let real = Real::load();
    let (_, mut world) = match_on(&real);
    let (k, camp) = camp_with(&world, 3);
    // Fast riders poke the camp, then ride far away.
    let riders = real.unit("Mounted Samurai");
    let near = beside(&world, camp.at, AGGRO_TILES - 4, 1);
    let mut orders = vec![spawn(0, riders, near)];
    run(&mut world, 4, &mut orders);
    assert_eq!(world.camps().nth(k).unwrap().mood, Mood::Awake);
    let me = world
        .regiments
        .iter()
        .find(|r| r.owner == 0)
        .unwrap()
        .handle;
    let away = beside(&world, camp.at, LEASH_TILES + 30, 1);
    orders.push(PlayerCommand {
        player: 0,
        command: Command::MoveTo {
            regiment: me,
            target: away,
            facing: None,
            files: 0,
            pace: Fx::ZERO,
            brigade: 0,
        },
    });
    // This camp's creeps: those that started near its post.
    let ours: Vec<_> = (world.regiments.iter())
        .filter(|r| r.owner == gc_sim::TITAN_SPAWN && tiles(r.position - camp.at) < 12.0)
        .map(|r| r.handle)
        .collect();
    assert_eq!(ours.len(), 3);
    let creeps = |w: &World| -> Vec<FxVec2> {
        ours.iter()
            .filter_map(|&h| w.regiments.get(h))
            .map(|r| r.position)
            .collect()
    };
    let mut furthest = 0.0f32;
    for _ in 0..60 {
        run(&mut world, 1, &mut orders);
        for p in creeps(&world) {
            furthest = furthest.max(tiles(p - camp.at));
        }
    }
    assert!(
        furthest <= LEASH_TILES as f32 + 8.0,
        "a creep chased {furthest} tiles from its post"
    );
    let now = world.camps().nth(k).unwrap();
    assert_eq!(now.mood, Mood::Home);
    // Every creep still standing is whole again.
    for &h in &ours {
        let (Some(r), Some(hp)) = (world.regiments.get(h), world.regiments.model_hp(h)) else {
            continue;
        };
        let full = real.units[usize::from(r.unit)].hp_per_model;
        assert!(hp.iter().all(|&x| x == full), "{hp:?} of {full}");
    }
}

#[test]
fn a_tier_one_force_clears_a_small_camp_cheaply_and_is_paid() {
    let real = Real::load();
    let (h, mut world) = match_on(&real);
    let (k, camp) = camp_with(&world, 1);
    let line = h.real.ember_line();
    let daimyo = real.unit("The Daimyo");
    let mut orders = Vec::new();
    for (n, &u) in line.iter().enumerate() {
        orders.push(spawn(
            0,
            u,
            beside(&world, camp.at, AGGRO_TILES + 6, 2 * n as i32),
        ));
    }
    orders.push(hero(0, daimyo, beside(&world, camp.at, AGGRO_TILES + 8, 1)));
    run(&mut world, 1, &mut orders);
    let mine: Vec<_> = world.regiments.iter().filter(|r| r.owner == 0).collect();
    let men_before: u32 = mine.iter().map(|r| u32::from(r.models)).sum();
    let bank_before = world.bank(0).unwrap();
    for r in &mine {
        orders.push(PlayerCommand {
            player: 0,
            command: Command::AttackMove {
                regiment: r.handle,
                target: camp.at,
                facing: None,
                files: 0,
                pace: Fx::ZERO,
                brigade: 0,
            },
        });
    }
    let mut cleared_at = None;
    for s in 0..180 {
        run(&mut world, 1, &mut orders);
        if world.camps().nth(k).unwrap().mood == Mood::Cleared {
            cleared_at = Some(s);
            break;
        }
    }
    let cleared_at = cleared_at.expect("the camp was never cleared");
    let c = world.camps().nth(k).unwrap();
    assert_eq!(c.cleared_by, Some(0));
    let men_after: u32 = (world.regiments.iter())
        .filter(|r| r.owner == 0)
        .map(|r| u32::from(r.models))
        .sum();
    let lost = men_before - men_after;
    println!("small camp cleared in {cleared_at} s, {lost} of {men_before} men lost");
    assert!(lost * 5 <= men_before, "lost {lost} of {men_before}");
    let bank = world.bank(0).unwrap();
    assert!(bank.marrow >= bank_before.marrow + u32::from(camp.marrow));
}

#[test]
fn nothing_is_built_inside_a_camps_leash() {
    let real = Real::load();
    let (_, world) = match_on(&real);
    let (_, camp) = camp_with(&world, 1);
    let house = real.building("Farmstead");
    let at = beside(&world, camp.at, 10, 0);
    let tile = (at.x.floor_int(), at.y.floor_int());
    assert_eq!(
        world.can_build(house, tile, 0),
        Err(gc_sim::structures::Refusal::Guarded)
    );
}

#[test]
fn a_medium_camp_feeds_a_hero_and_drops_an_item_it_picks_up() {
    let real = Real::load();
    let (h, mut world) = match_on(&real);
    let mid = Fx::from_int(MAP_TILES as i32 / 2);
    let mid = FxVec2::new(mid, mid);
    let (k, camp) = (world.camps().enumerate())
        .filter(|(_, c)| c.prize == 1)
        .min_by_key(|(_, c)| (c.at - mid).length_sq_raw())
        .expect("a medium camp");
    let line = h.real.ember_line();
    let daimyo = real.unit("The Daimyo");
    let mut orders = Vec::new();
    for n in 0..5 {
        let u = line[n % line.len()];
        let at = beside(&world, camp.at, AGGRO_TILES + 6, n as i32);
        orders.push(spawn(0, u, at));
    }
    orders.push(hero(0, daimyo, beside(&world, camp.at, AGGRO_TILES + 8, 1)));
    run(&mut world, 1, &mut orders);
    let mine: Vec<_> = (world.regiments.iter())
        .filter(|r| r.owner == 0)
        .map(|r| r.handle)
        .collect();
    let attack = |orders: &mut Vec<PlayerCommand>, target: FxVec2| {
        for &r in &mine {
            orders.push(PlayerCommand {
                player: 0,
                command: Command::AttackMove {
                    regiment: r,
                    target,
                    facing: None,
                    files: 0,
                    pace: Fx::ZERO,
                    brigade: 0,
                },
            });
        }
    };
    attack(&mut orders, camp.at);
    let mut cleared = false;
    for _ in 0..240 {
        run(&mut world, 1, &mut orders);
        if world.camps().nth(k).unwrap().mood == Mood::Cleared {
            cleared = true;
            break;
        }
    }
    assert!(cleared, "the medium camp was never cleared");
    let mine: Vec<_> = mine
        .into_iter()
        .filter(|&r| world.regiments.get(r).is_some())
        .collect();
    let hero_now = world.heroes().find(|x| x.owner == 0).expect("a hero");
    assert!(hero_now.xp > 0, "the creeps fed the hero nothing");
    // The prize lies at the post until a hero walks over it.
    let got = |w: &World| {
        w.heroes()
            .any(|x| x.owner == 0 && x.items.iter().any(Option::is_some))
    };
    if !got(&world) {
        assert_eq!(world.items_on_ground().count(), 1);
        let prize = world.items_on_ground().next().unwrap().at;
        for &r in &mine {
            if world.hero_of(r).is_some() {
                orders.push(PlayerCommand {
                    player: 0,
                    command: Command::MoveTo {
                        regiment: r,
                        target: prize,
                        facing: None,
                        files: 0,
                        pace: Fx::ZERO,
                        brigade: 0,
                    },
                });
            }
        }
        for _ in 0..40 {
            run(&mut world, 1, &mut orders);
            if got(&world) {
                break;
            }
        }
    }
    assert!(got(&world), "the hero never picked up the prize");
    assert_eq!(world.items_on_ground().count(), 0);
}
