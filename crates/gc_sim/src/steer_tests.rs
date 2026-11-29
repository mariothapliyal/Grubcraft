//! Tests of taking command of a hero (see [`crate::steering`]): the three
//! commands, the side table, steered movement, aimed blows and the guard.
//! A small Field Battle with heroes of several kits on flat open ground.

use alloc::vec;
use alloc::vec::Vec;

use gc_fixed::{Angle, FxVec2};

use crate::abilities::{CastTarget, HeroKit, Kit};
use crate::combat::Combat;
use crate::conquest::ConquestUnit;
use crate::events::Event;
use crate::heroes::HeroGrowth;
use crate::nav::CELLS_PER_TILE;
use crate::scenario::{DRILL_UNITS, NORTH};
use crate::steering::{
    BREAKOUT_COOLDOWN, DODGE_COOLDOWN, DODGE_COST, DODGE_NO_REGEN, GUARD_BREAK_TICKS, Gait,
    HEAVY_INTERVAL, HEAVY_WINDUP, LIGHT_INTERVAL, LIGHT_WINDUP, Power, STAMINA_MAX, STEER_TICKS,
};
use crate::test_util::spawn;
use crate::{
    Capacities, Command, Ground, MAX_MODELS, MatchSetup, PlayerCommand, RegimentHandle, UnitStats,
    World,
};

const MAP: u32 = 128;
const LINE: u16 = 0;
const HERO: u16 = 1;
const RONIN: u16 = 2;
const ARCHER: u16 = 3;

const EAST: Angle = Angle(0);
const SOUTH: Angle = Angle(0x4000);
const WEST: Angle = Angle(0x8000);

fn units() -> Vec<UnitStats> {
    let base = UnitStats {
        morale: 0,
        ..DRILL_UNITS[0]
    };
    let hero = UnitStats {
        models: 1,
        files: 1,
        hp_per_model: 300,
        melee_damage: 10,
        melee_attack: 60,
        melee_defence: 40,
        ..base
    };
    let archer = UnitStats {
        range: gc_fixed::Fx::from_int(22),
        missile_damage: 14,
        reload_ticks: 50,
        accuracy: 70,
        ..hero
    };
    vec![base, hero, hero, archer]
}

fn roster() -> Vec<ConquestUnit> {
    let line = ConquestUnit {
        tier: 1,
        ..ConquestUnit::default()
    };
    let hero = |kit| ConquestUnit {
        tier: 1,
        hero: Some(HeroGrowth {
            hp: 30,
            melee: 2,
            missile: 0,
        }),
        kit: Some(HeroKit { kit, summons: None }),
        ..ConquestUnit::default()
    };
    vec![
        line,
        hero(Kit::Daimyo),
        hero(Kit::Ronin),
        hero(Kit::Onmyoji),
    ]
}

fn battle(seed: u64) -> World {
    let side = (MAP as i32 * CELLS_PER_TILE) as usize;
    let nav = vec![1u8; side * side];
    let units = units();
    let mut w = World::new(&MatchSetup {
        seed,
        capacities: Capacities { regiments: 24 },
        units: &units,
        map_tiles: MAP,
        nav: &nav,
        teams: &[],
        ground: Ground::FLAT,
        champions: false,
        sky: crate::Sky::STILL,
        generals: false,
    });
    assert!(w.field_roster(&roster()));
    w
}

fn tick(w: &mut World, player: u8, command: Command) -> bool {
    w.tick(&[PlayerCommand { player, command }])
        .commands_applied
        == 1
}

fn hero_at(w: &mut World, player: u8, unit: u16, x: i32, y: i32) -> RegimentHandle {
    assert!(tick(
        w,
        player,
        Command::SpawnHero {
            unit,
            position: FxVec2::from_ints(x, y),
            facing: NORTH,
            level: 1,
        }
    ));
    (w.heroes())
        .find(|h| h.owner == player && h.unit == unit)
        .and_then(|h| h.regiment)
        .unwrap()
}

fn slot(w: &World, h: RegimentHandle) -> usize {
    w.regiments.resolve(h).unwrap()
}

fn steer(h: RegimentHandle, heading: Angle, face: Angle, gait: Gait, seq: u8) -> Command {
    Command::Steer {
        regiment: h,
        move_heading: heading,
        face,
        gait,
        seq,
    }
}

fn stand(h: RegimentHandle, face: Angle) -> Command {
    steer(h, face, face, Gait::Stop, 0)
}

fn pos(w: &World, h: RegimentHandle) -> FxVec2 {
    w.regiments.position[slot(w, h)]
}

fn hp_of(w: &World, h: RegimentHandle) -> u32 {
    let i = slot(w, h);
    w.regiments.hp[i * MAX_MODELS as usize..][..w.regiments.models[i] as usize]
        .iter()
        .map(|&p| u32::from(p))
        .sum()
}

/// Ticks with `steer` sent as a keepalive every 10 ticks, and `extra`
/// commands on the first.
fn run(w: &mut World, ticks: u32, keep: Command, extra: &[Command]) {
    for t in 0..ticks {
        let mut cmds = Vec::new();
        if t % 10 == 0 {
            cmds.push(PlayerCommand {
                player: 0,
                command: keep,
            });
        }
        if t == 0 {
            cmds.extend(
                extra
                    .iter()
                    .map(|&command| PlayerCommand { player: 0, command }),
            );
        }
        w.tick(&cmds);
    }
}

/// A hero of player 0 at (60, 60) facing north and a foe line facing
/// south in contact in front of it, with the fight begun.
fn duel(seed: u64) -> (World, RegimentHandle, RegimentHandle) {
    let mut w = battle(seed);
    let hero = hero_at(&mut w, 0, HERO, 60, 60);
    let foe = spawn(&mut w, 1, LINE, 60, 58);
    let j = slot(&w, foe);
    w.regiments.facing[j] = SOUTH;
    for _ in 0..30 {
        w.tick(&[]);
    }
    assert!(
        w.regiments.engaged[slot(&w, hero)].is_some(),
        "not in contact"
    );
    (w, hero, foe)
}

/// The distance between two points in thousandths of a tile.
fn dist(a: FxVec2, b: FxVec2) -> i64 {
    let d = a - b;
    (i64::from(d.length().raw()) * 1000) >> 16
}

#[test]
fn steer_strike_and_guard_are_refused_for_what_is_not_a_hero_you_command() {
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, HERO, 60, 60);
    let line = spawn(&mut w, 0, LINE, 40, 60);
    for c in [
        steer(line, EAST, EAST, Gait::Walk, 1),
        Command::Strike {
            regiment: line,
            aim: EAST,
            power: Power::Light,
        },
        Command::Guard {
            regiment: line,
            up: true,
        },
    ] {
        assert!(!tick(&mut w, 0, c), "a plain regiment is steered");
    }
    // Not another player's hero.
    assert!(!tick(&mut w, 1, steer(hero, EAST, EAST, Gait::Walk, 1)));
    assert!(!tick(
        &mut w,
        1,
        Command::Guard {
            regiment: hero,
            up: true
        }
    ));
    assert!(w.steering.is_empty(), "a refusal left a record behind");
    assert!(tick(&mut w, 0, steer(hero, EAST, EAST, Gait::Walk, 7)));
    assert_eq!(w.steering_of(hero).unwrap().seq, 7);
    // Strike needs contact; none here.
    assert!(!tick(
        &mut w,
        0,
        Command::Strike {
            regiment: hero,
            aim: EAST,
            power: Power::Light
        }
    ));
}

#[test]
fn nothing_steered_leaves_the_legacy_path_alone() {
    // One world never hears of steering; the other hears face-only steers
    // (a player who only looks about). Every regiment's state is the same.
    let hashes = |looking: bool| {
        let (mut w, hero, _) = duel(4);
        let mut out = Vec::new();
        for t in 0..300u32 {
            let mut cmds = Vec::new();
            if looking && t % 10 == 0 {
                let face = Angle((t as u16).wrapping_mul(97));
                cmds.push(PlayerCommand {
                    player: 0,
                    command: stand(hero, face),
                });
            }
            w.tick(&cmds);
            let mut h = crate::StateHasher::new();
            w.regiments.hash_into(&mut h);
            out.push(h.finish());
        }
        out
    };
    assert_eq!(hashes(false), hashes(true));
}

#[test]
fn an_empty_table_hashes_as_if_there_were_none() {
    let (mut a, _, _) = duel(3);
    let (b, hero, _) = duel(3);
    assert_eq!(a.state_hash(), b.state_hash());
    assert!(a.steering.is_empty());
    // Steered, the table is in the hash; pruned away with the hero, out.
    assert!(tick(&mut a, 0, stand(hero, NORTH)));
    assert_ne!(a.state_hash(), b.state_hash());
}

#[test]
fn a_steered_hero_walks_where_pointed_at_the_pace_of_its_way() {
    let walked = |heading: Angle, gait: Gait| {
        let mut w = battle(1);
        let hero = hero_at(&mut w, 0, HERO, 60, 60);
        let from = pos(&w, hero);
        run(&mut w, 20, steer(hero, heading, NORTH, gait, 1), &[]);
        assert_eq!(w.regiments.facing[slot(&w, hero)], NORTH, "the body turned");
        dist(pos(&w, hero), from)
    };
    let forward = walked(NORTH, Gait::Walk);
    let side = walked(EAST, Gait::Walk);
    let back = walked(SOUTH, Gait::Walk);
    let sprint = walked(NORTH, Gait::Sprint);
    // 3 tiles a second for a second (the first tick's steer lands in it).
    assert!((2700..3200).contains(&forward), "forward {forward}");
    assert!((72..78).contains(&(side * 100 / forward)), "side {side}");
    assert!((57..63).contains(&(back * 100 / forward)), "back {back}");
    assert!(
        (147..153).contains(&(sprint * 100 / forward)),
        "sprint {sprint}"
    );
    // And it goes where it points, not where it faces.
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, HERO, 60, 60);
    run(&mut w, 20, steer(hero, EAST, NORTH, Gait::Walk, 1), &[]);
    let p = pos(&w, hero);
    assert!(
        p.x > FxVec2::from_ints(62, 0).x && (p.y - FxVec2::from_ints(0, 60).y).raw().abs() < 100
    );
}

#[test]
fn a_steer_lapses_to_a_stop() {
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, HERO, 60, 60);
    assert!(tick(&mut w, 0, steer(hero, EAST, EAST, Gait::Walk, 1)));
    for _ in 0..STEER_TICKS - 1 {
        w.tick(&[]);
    }
    let there = pos(&w, hero);
    assert!(there.x > FxVec2::from_ints(61, 0).x);
    for _ in 0..30 {
        w.tick(&[]);
    }
    assert_eq!(pos(&w, hero), there, "kept walking after it lapsed");
    assert!(
        !w.steering
            .steered(&w.regiments, slot(&w, hero), w.tick_count())
    );
}

#[test]
fn sprint_spends_stamina_and_runs_out_into_a_walk_until_twenty() {
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, HERO, 20, 60);
    let keep = steer(hero, EAST, EAST, Gait::Sprint, 1);
    let step = |w: &mut World| {
        let from = pos(w, hero);
        w.tick(&[PlayerCommand {
            player: 0,
            command: keep,
        }]);
        dist(pos(w, hero), from)
    };
    let fast = step(&mut w);
    assert!((215..235).contains(&fast), "sprint step {fast}");
    // 100 stamina at 15 a second lasts about 6.7 s.
    let mut ticks = 1;
    while !w.steering_of(hero).unwrap().winded() {
        step(&mut w);
        ticks += 1;
        assert!(ticks < 160, "never tired");
    }
    assert!((130..140).contains(&ticks), "tired after {ticks} ticks");
    let slow = step(&mut w);
    assert!((140..160).contains(&slow), "forced walk {slow}");
    // Holding sprint it walks until 20, then sprints again.
    let mut walked = 0;
    while w.steering_of(hero).unwrap().winded() {
        step(&mut w);
        walked += 1;
        assert!(walked < 100);
    }
    assert!((30..36).contains(&walked), "walked {walked} ticks");
    assert!(step(&mut w) > 200);
}

#[test]
fn a_marching_hero_once_steered_has_no_brigade_and_no_target() {
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, HERO, 40, 60);
    let line = spawn(&mut w, 0, LINE, 40, 70);
    for r in [hero, line] {
        assert!(tick(
            &mut w,
            0,
            Command::MoveTo {
                regiment: r,
                target: FxVec2::from_ints(100, 40),
                facing: None,
                files: 0,
                pace: gc_fixed::Fx::ZERO,
                brigade: 5,
            }
        ));
    }
    for _ in 0..40 {
        w.tick(&[]);
    }
    let (i, l) = (slot(&w, hero), slot(&w, line));
    assert!(w.brigades.of(&w.regiments, i).is_some(), "never joined");
    assert!(w.regiments.target[i].is_some());
    // Queue something behind the march too.
    assert!(tick(
        &mut w,
        0,
        Command::Then {
            regiment: hero,
            step: crate::orders::Step::Move {
                target: FxVec2::from_ints(10, 10),
                facing: None,
                files: 0,
                pace: gc_fixed::Fx::ZERO,
                hunt: false,
                brigade: 0
            }
        }
    ));
    assert!(w.regiments.queued(hero).is_some_and(|q| !q.is_empty()));
    assert!(tick(&mut w, 0, steer(hero, EAST, EAST, Gait::Walk, 1)));
    for t in 0..60u32 {
        let c = (t % 10 == 9).then(|| PlayerCommand {
            player: 0,
            command: steer(hero, EAST, EAST, Gait::Walk, 2),
        });
        w.tick(c.as_slice());
        assert!(
            w.brigades.of(&w.regiments, i).is_none(),
            "still in a brigade"
        );
        assert_eq!(w.regiments.target[i], None, "given a target again");
    }
    assert!(w.regiments.queued(hero).is_none_or(|q| q.is_empty()));
    assert!(w.regiments.target[l].is_some(), "the others march on");
    // It went where steered, not on to the march's end.
    assert!(pos(&w, hero).y < FxVec2::from_ints(0, 61).y);
}

#[test]
fn cast_then_steer_in_one_tick_still_casts() {
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, RONIN, 60, 60);
    let dash = Command::Cast {
        regiment: hero,
        ability: 0,
        target: CastTarget::Point(FxVec2::from_ints(66, 60)),
    };
    let r = w.tick(&[
        PlayerCommand {
            player: 0,
            command: dash,
        },
        PlayerCommand {
            player: 0,
            command: steer(hero, EAST, EAST, Gait::Walk, 1),
        },
    ]);
    assert_eq!((r.commands_applied, r.commands_rejected), (2, 0));
    assert!(
        w.events().iter().any(|e| matches!(e, Event::Cast { .. })),
        "the cast was lost: {:?}",
        w.events()
    );
}

#[test]
fn a_steered_hero_never_walks_to_cast() {
    let far = Command::Cast {
        regiment: RegimentHandle {
            index: 0,
            generation: 0,
        },
        ability: 0,
        target: CastTarget::Point(FxVec2::from_ints(100, 60)),
    };
    let cast = |hero| match far {
        Command::Cast {
            ability, target, ..
        } => Command::Cast {
            regiment: hero,
            ability,
            target,
        },
        c => c,
    };
    // Unsteered, it walks there.
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, RONIN, 60, 60);
    assert!(tick(&mut w, 0, cast(hero)));
    // Steered, the same cast is refused.
    let mut s = battle(1);
    let hero = hero_at(&mut s, 0, RONIN, 60, 60);
    assert!(tick(&mut s, 0, stand(hero, EAST)));
    assert!(!tick(&mut s, 0, cast(hero)));
    // And in reach it is accepted.
    let near = Command::Cast {
        regiment: hero,
        ability: 0,
        target: CastTarget::Point(FxVec2::from_ints(65, 60)),
    };
    assert!(tick(&mut s, 0, near));
}

#[test]
fn a_steer_cancels_a_walking_cast_only_when_it_changes_the_way() {
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, RONIN, 60, 60);
    let k = w.heroes.index_of(hero).unwrap();
    assert!(tick(
        &mut w,
        0,
        Command::Cast {
            regiment: hero,
            ability: 0,
            target: CastTarget::Point(FxVec2::from_ints(100, 60)),
        }
    ));
    for _ in 0..3 {
        w.tick(&[]);
    }
    assert!(w.heroes.get(k).pending.is_some_and(|p| p.toward.is_some()));
    // A stop that goes nowhere does not call it off.
    assert!(tick(&mut w, 0, stand(hero, NORTH)));
    assert!(w.heroes.get(k).pending.is_some());
    // One that sets it walking another way does.
    assert!(tick(&mut w, 0, steer(hero, SOUTH, SOUTH, Gait::Walk, 1)));
    assert!(w.heroes.get(k).pending.is_none());
}

#[test]
fn an_engaged_hero_moves_at_sixty_percent_and_cannot_sprint() {
    let (mut w, hero, _) = duel(2);
    let i = slot(&w, hero);
    // Along the foe's front: it stays in contact.
    let from = pos(&w, hero);
    let keep = steer(hero, WEST, NORTH, Gait::Sprint, 1);
    w.tick(&[PlayerCommand {
        player: 0,
        command: keep,
    }]);
    assert!(w.regiments.engaged[i].is_some());
    let step = dist(pos(&w, hero), from);
    // Sideways (75%) in contact (60%), and the sprint refused.
    assert!((57..78).contains(&step), "step {step}");
    assert_eq!(w.steering_of(hero).unwrap().stamina(), 100);
}

#[test]
fn walking_out_of_a_lock_costs_a_break_out_and_then_a_cooldown() {
    let (mut w, hero, foe) = duel(2);
    let i = slot(&w, hero);
    // Straight back, away from the foe, for a few seconds.
    let away = steer(hero, SOUTH, NORTH, Gait::Walk, 1);
    let mut broke = None;
    for t in 0..120u32 {
        let c = (t % 10 == 0).then_some(PlayerCommand {
            player: 0,
            command: away,
        });
        w.tick(c.as_slice());
        if w.regiments.breaking_out(i) && broke.is_none() {
            broke = Some(t);
            assert_eq!(
                w.regiments.target[i], None,
                "a break-out must set no target"
            );
            assert!(w.regiments.engaged[i].is_none());
            // Strike is refused while breaking out.
            assert!(!tick(
                &mut w,
                0,
                Command::Strike {
                    regiment: hero,
                    aim: NORTH,
                    power: Power::Light
                }
            ));
        }
    }
    assert!(
        broke.is_some(),
        "never broke out: {:?}",
        (
            pos(&w, hero),
            w.regiments.position[slot(&w, foe)],
            w.regiments.engaged[i],
            w.regiments.falling_back[i]
        )
    );
    assert_eq!(w.regiments.target[i], None);
    // The foe did not follow it (parted), and it is well away.
    let j = slot(&w, foe);
    assert!(dist(pos(&w, hero), w.regiments.position[j]) > 5000);
    // Ended, with a cooldown before another can begin.
    assert!(!w.regiments.breaking_out(i));
}

#[test]
fn after_a_break_out_another_waits_four_seconds() {
    let (mut w, hero, _) = duel(2);
    let i = slot(&w, hero);
    let away = steer(hero, SOUTH, NORTH, Gait::Walk, 1);
    let mut ended = None;
    let mut was = false;
    for t in 0..400u32 {
        let c = (t % 10 == 0).then_some(PlayerCommand {
            player: 0,
            command: away,
        });
        w.tick(c.as_slice());
        let now = w.regiments.breaking_out(i);
        if was && !now && ended.is_none() {
            ended = Some(w.tick_count());
        }
        was |= now;
        if ended.is_some() {
            break;
        }
    }
    let at = ended.expect("the break-out never ended");
    // The next tick's drive notes the end and starts the cooldown.
    w.tick(&[]);
    let left = w
        .steering_of(hero)
        .unwrap()
        .breakout_cooling(w.tick_count());
    assert!(
        (BREAKOUT_COOLDOWN - 3..=BREAKOUT_COOLDOWN).contains(&left),
        "cooling {left} at {at}"
    );
}

#[test]
fn combat_does_not_turn_a_steered_hero_to_its_foe() {
    let (mut w, hero, _) = duel(2);
    let i = slot(&w, hero);
    assert!(tick(
        &mut w,
        0,
        Command::Guard {
            regiment: hero,
            up: true
        }
    ));
    // Turn away, toward the east, while locked with the foe in front.
    run(&mut w, 60, stand(hero, EAST), &[]);
    assert_eq!(w.regiments.facing[i], EAST);
    assert!(
        w.regiments.engaged[i].is_some(),
        "lost the fight by turning"
    );
}

#[test]
fn a_dodge_moves_two_and_a_half_tiles_for_stamina_and_cools_down() {
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, HERO, 60, 60);
    assert!(tick(&mut w, 0, steer(hero, EAST, EAST, Gait::Walk, 1)));
    let from = pos(&w, hero);
    // (The walk's first tick is in `from`; the dodge replaces the pace.)
    assert!(tick(&mut w, 0, steer(hero, SOUTH, NORTH, Gait::Dodge, 2)));
    for _ in 0..5 {
        w.tick(&[]);
    }
    let moved = pos(&w, hero) - from;
    let along_south = (i64::from(moved.y.raw()) * 1000) >> 16;
    assert!((2400..3000).contains(&along_south), "dodged {along_south}");
    let r = w.steering_of(hero).unwrap();
    assert!(
        r.stamina() <= 100 - (DODGE_COST / 100) as u8 + 5,
        "stamina {}",
        r.stamina()
    );
    // Cooling: refused for two seconds.
    assert!(!tick(&mut w, 0, steer(hero, SOUTH, NORTH, Gait::Dodge, 3)));
    assert!(w.steering_of(hero).unwrap().dodge_cooling(w.tick_count()) <= DODGE_COOLDOWN);
    for _ in 0..DODGE_COOLDOWN {
        w.tick(&[]);
    }
    assert!(tick(&mut w, 0, steer(hero, SOUTH, NORTH, Gait::Dodge, 4)));
    // Without stamina it is refused.
    for _ in 0..DODGE_COOLDOWN {
        w.tick(&[]);
    }
    let i = slot(&w, hero);
    w.steering.set_stamina(&w.regiments, i, 10);
    assert!(!tick(&mut w, 0, steer(hero, SOUTH, NORTH, Gait::Dodge, 5)));
    assert_eq!(STAMINA_MAX, 10_000);
}

#[test]
fn stamina_does_not_come_back_for_a_second_after_a_dodge() {
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, HERO, 60, 60);
    assert!(tick(&mut w, 0, steer(hero, EAST, EAST, Gait::Walk, 1)));
    assert!(tick(&mut w, 0, steer(hero, SOUTH, NORTH, Gait::Dodge, 2)));
    let after = w.steering_of(hero).unwrap().stamina();
    assert!(after <= 100 - 30 + 1, "a dodge costs 30: {after}");
    // (keep the steer alive) the first second regains nothing
    for t in 0..(DODGE_NO_REGEN - 2) {
        let keep = (t % 8 == 0).then_some(PlayerCommand {
            player: 0,
            command: steer(hero, EAST, EAST, Gait::Stop, 3),
        });
        w.tick(keep.as_slice());
    }
    assert_eq!(
        w.steering_of(hero).unwrap().stamina(),
        after,
        "regained too soon"
    );
    for _ in 0..40 {
        w.tick(&[]);
    }
    assert!(
        w.steering_of(hero).unwrap().stamina() > after,
        "never came back"
    );
}

#[test]
fn a_dodge_does_not_cross_blocked_ground() {
    let side = (MAP as i32 * CELLS_PER_TILE) as usize;
    let mut nav = vec![1u8; side * side];
    // A wall of blocked cells across the map at y = 61 to 62.
    for y in 61 * CELLS_PER_TILE as usize..62 * CELLS_PER_TILE as usize {
        for x in 0..side {
            nav[y * side + x] = 0;
        }
    }
    let units = units();
    let mut w = World::new(&MatchSetup {
        seed: 1,
        capacities: Capacities { regiments: 8 },
        units: &units,
        map_tiles: MAP,
        nav: &nav,
        teams: &[],
        ground: Ground::FLAT,
        champions: false,
        sky: crate::Sky::STILL,
        generals: false,
    });
    assert!(w.field_roster(&roster()));
    let hero = hero_at(&mut w, 0, HERO, 60, 60);
    let y0 = pos(&w, hero).y;
    assert!(tick(&mut w, 0, steer(hero, SOUTH, NORTH, Gait::Dodge, 1)));
    for _ in 0..10 {
        w.tick(&[]);
    }
    assert!(
        pos(&w, hero).y < FxVec2::from_ints(0, 61).y,
        "crossed the wall"
    );
    assert!(pos(&w, hero).y >= y0);
}

/// Ticks from a `Strike` sent now to each blow the hero strikes (the
/// listing is of the hero's blows only).
fn blows_over(
    w: &mut World,
    hero: RegimentHandle,
    ticks: u32,
    send: &[(u32, Command)],
) -> Vec<u32> {
    let mut at = Vec::new();
    for t in 0..ticks {
        let mut cmds: Vec<PlayerCommand> = send
            .iter()
            .filter(|(n, _)| *n == t)
            .map(|&(_, command)| PlayerCommand { player: 0, command })
            .collect();
        if t % 10 == 0 {
            cmds.push(PlayerCommand {
                player: 0,
                command: stand(hero, NORTH),
            });
        }
        w.tick(&cmds);
        if w.blows().iter().any(|b| b.striker == hero) {
            at.push(t);
        }
    }
    at
}

fn strike(hero: RegimentHandle, aim: Angle, power: Power) -> Command {
    Command::Strike {
        regiment: hero,
        aim,
        power,
    }
}

#[test]
fn a_light_blow_winds_up_four_ticks_and_replaces_the_automatic_one() {
    let (mut w, hero, _) = duel(5);
    // A face-only stop makes no one steered: the blow is refused? No: a
    // live record is all a strike needs, and the strike makes it steered.
    assert!(tick(&mut w, 0, stand(hero, NORTH)));
    let at = blows_over(&mut w, hero, 38, &[(0, strike(hero, NORTH, Power::Light))]);
    // Exactly the aimed blow: no automatic blow on its own turn.
    assert_eq!(at, vec![LIGHT_WINDUP], "blows at {at:?}");
}

#[test]
fn the_automatic_blow_comes_back_after_two_seconds_without_a_strike() {
    let (mut w, hero, _) = duel(5);
    assert!(tick(&mut w, 0, stand(hero, NORTH)));
    let at = blows_over(&mut w, hero, 100, &[(0, strike(hero, NORTH, Power::Light))]);
    assert_eq!(at[0], LIGHT_WINDUP);
    let resumed = at.iter().filter(|&&t| t > 40 + 25).count();
    assert!(resumed >= 1, "never resumed: {at:?}");
    assert_eq!(
        at.iter()
            .filter(|&&t| (LIGHT_WINDUP + 1..40).contains(&t))
            .count(),
        0
    );
}

#[test]
fn strikes_keep_their_intervals_and_the_heavy_one_its_own() {
    let (mut w, hero, _) = duel(6);
    assert!(tick(&mut w, 0, stand(hero, NORTH)));
    let t0 = w.tick_count();
    assert!(tick(&mut w, 0, strike(hero, NORTH, Power::Light)));
    let _ = t0;
    // Refused until 16 ticks after (this tick was one of them).
    for _ in 0..LIGHT_INTERVAL - 1 {
        assert!(!tick(&mut w, 0, strike(hero, NORTH, Power::Light)));
    }
    assert!(tick(&mut w, 0, strike(hero, NORTH, Power::Light)));
    // A heavy one: refused for 28 ticks, and wound up for 6.
    let (mut w, hero, _) = duel(6);
    assert!(tick(&mut w, 0, stand(hero, NORTH)));
    assert!(tick(&mut w, 0, strike(hero, NORTH, Power::Heavy)));
    for _ in 0..HEAVY_INTERVAL - 1 {
        assert!(!tick(&mut w, 0, strike(hero, NORTH, Power::Light)));
    }
    assert!(tick(&mut w, 0, strike(hero, NORTH, Power::Light)));
    let (mut w, hero, _) = duel(6);
    assert!(tick(&mut w, 0, stand(hero, NORTH)));
    let at = blows_over(&mut w, hero, 12, &[(0, strike(hero, NORTH, Power::Heavy))]);
    assert_eq!(at, vec![HEAVY_WINDUP]);
}

/// The foe's hit points lost to one aimed blow of `power`, over many
/// seeds.
fn damage_of_one(power: Power) -> (u32, u32) {
    let (mut dealt, mut blows) = (0, 0);
    for seed in 0..80 {
        let (mut w, hero, foe) = duel(100 + seed);
        let before = hp_of(&w, foe);
        assert!(tick(&mut w, 0, stand(hero, NORTH)));
        assert!(tick(&mut w, 0, strike(hero, NORTH, power)));
        // Only the aimed blow counts: stop the foe striking back is not
        // needed, the foe's hit points are the measure.
        let at = blows_over(&mut w, hero, 30, &[]);
        blows += at.len() as u32;
        dealt += before - hp_of(&w, foe);
    }
    (dealt, blows)
}

#[test]
fn a_heavy_blow_does_one_and_six_tenths_of_a_light_one() {
    let (light, lb) = damage_of_one(Power::Light);
    let (heavy, hb) = damage_of_one(Power::Heavy);
    assert!(lb > 0 && hb > 0);
    let ratio = u64::from(heavy) * 100 / u64::from(light);
    assert!(
        (135..190).contains(&ratio),
        "heavy/light {ratio} ({heavy} vs {light})"
    );
}

#[test]
fn a_blow_with_no_soldier_in_its_arc_whiffs_and_the_interval_still_runs() {
    let (mut w, hero, _) = duel(5);
    assert!(tick(&mut w, 0, stand(hero, NORTH)));
    // Aimed away from the foe.
    assert!(tick(&mut w, 0, strike(hero, SOUTH, Power::Light)));
    let mut whiffed = false;
    for _ in 0..LIGHT_WINDUP {
        w.tick(&[]);
        whiffed |= w.events().iter().any(
            |e| matches!(e, Event::Whiff { striker, aim } if *striker == hero && *aim == SOUTH),
        );
    }
    assert!(whiffed, "no whiff: {:?}", w.events());
    assert!(!w.blows().iter().any(|b| b.striker == hero));
    // It still waits out its interval.
    assert!(!tick(&mut w, 0, strike(hero, NORTH, Power::Light)));
}

#[test]
fn strike_is_refused_without_contact_or_without_a_live_steer() {
    let (mut w, hero, _) = duel(5);
    // No record yet.
    assert!(!tick(&mut w, 0, strike(hero, NORTH, Power::Light)));
    // Far from any foe.
    let mut far = battle(1);
    let h = hero_at(&mut far, 0, HERO, 20, 20);
    assert!(tick(&mut far, 0, stand(h, NORTH)));
    assert!(!tick(&mut far, 0, strike(h, NORTH, Power::Light)));
    assert!(Combat::in_contact(
        &w.regiments,
        &w.units,
        &w.stances,
        slot(&w, hero)
    ));
}

/// The foe's hit points lost over `seconds` of a fight, the hero striking
/// (light, on cooldown) or not.
fn foe_lost(seed: u64, seconds: u32, aimed: bool) -> u32 {
    let (mut w, hero, foe) = duel(seed);
    let before = hp_of(&w, foe);
    for t in 0..seconds * 20 {
        let mut cmds = Vec::new();
        if aimed {
            if t % 10 == 0 {
                cmds.push(PlayerCommand {
                    player: 0,
                    command: stand(hero, NORTH),
                });
            }
            if t % 16 == 1 {
                cmds.push(PlayerCommand {
                    player: 0,
                    command: strike(hero, NORTH, Power::Light),
                });
            }
        }
        w.tick(&cmds);
    }
    before - hp_of(&w, foe)
}

#[test]
fn aimed_blows_replace_the_automatic_ones_at_a_quarter_more() {
    let (mut auto, mut aimed) = (0, 0);
    for seed in 0..40 {
        auto += foe_lost(200 + seed, 6, false);
        aimed += foe_lost(200 + seed, 6, true);
    }
    let ratio = u64::from(aimed) * 100 / u64::from(auto);
    // 125% of the automatic rate at most; not a doubling by mashing.
    assert!(
        (95..155).contains(&ratio),
        "aimed/auto {ratio} ({aimed} vs {auto})"
    );
}

#[test]
fn possessed_idle_fights_within_ten_percent_of_autopilot() {
    let lost = |looking: bool| {
        (0..20)
            .map(|seed| {
                let (mut w, hero, foe) = duel(300 + seed);
                let before = hp_of(&w, foe);
                for t in 0..15 * 20u32 {
                    let mut cmds = Vec::new();
                    if looking && t % 10 == 0 {
                        // The mouse moving, no keys.
                        cmds.push(PlayerCommand {
                            player: 0,
                            command: stand(hero, Angle((t as u16).wrapping_mul(131))),
                        });
                    }
                    w.tick(&cmds);
                }
                before - hp_of(&w, foe)
            })
            .sum::<u32>()
    };
    let (auto, idle) = (lost(false), lost(true));
    assert!(auto > 0);
    assert!(
        auto.abs_diff(idle) * 10 <= auto,
        "idle {idle} vs autopilot {auto}"
    );
}

#[test]
fn a_raised_guard_halves_front_blows_and_costs_stamina() {
    let (mut free, mut guarded) = (0, 0);
    let mut stamina = 100;
    for seed in 0..12 {
        for guard in [false, true] {
            let (mut w, hero, _) = duel(400 + seed);
            let before = hp_of(&w, hero);
            let keep = stand(hero, NORTH);
            let extra = [Command::Guard {
                regiment: hero,
                up: guard,
            }];
            run(&mut w, 120, keep, if guard { &extra } else { &[] });
            let lost = before - hp_of(&w, hero);
            if guard {
                guarded += lost;
                stamina = stamina.min(w.steering_of(hero).unwrap().stamina());
            } else {
                free += lost;
            }
        }
    }
    assert!(free > 0);
    let ratio = u64::from(guarded) * 100 / u64::from(free);
    assert!(
        (35..70).contains(&ratio),
        "guarded/free {ratio} ({guarded} vs {free})"
    );
    assert!(stamina < 100, "blocking cost no stamina");
}

#[test]
fn a_guard_does_not_cover_the_rear() {
    // The foe stands behind the hero: nothing is blocked.
    let lost = |guard: bool| {
        (0..12)
            .map(|seed| {
                let mut w = battle(500 + seed);
                let hero = hero_at(&mut w, 0, HERO, 60, 60);
                let foe = spawn(&mut w, 1, LINE, 60, 62);
                let j = slot(&w, foe);
                w.regiments.facing[j] = NORTH;
                for _ in 0..20 {
                    w.tick(&[]);
                }
                let before = hp_of(&w, hero);
                let extra = [Command::Guard {
                    regiment: hero,
                    up: guard,
                }];
                run(
                    &mut w,
                    100,
                    stand(hero, NORTH),
                    if guard { &extra } else { &[] },
                );
                before - hp_of(&w, hero)
            })
            .sum::<u32>()
    };
    let (free, guarded) = (lost(false), lost(true));
    assert!(free > 0);
    let ratio = u64::from(guarded) * 100 / u64::from(free);
    assert!(ratio > 85, "a guard turned blows from behind: {ratio}");
}

#[test]
fn a_broken_guard_holds_the_hero_a_second_and_drops() {
    let (mut w, hero, _) = duel(7);
    assert!(tick(&mut w, 0, stand(hero, NORTH)));
    assert!(tick(
        &mut w,
        0,
        Command::Guard {
            regiment: hero,
            up: true
        }
    ));
    let i = slot(&w, hero);
    w.steering.set_stamina(&w.regiments, i, 1);
    let mut broke = None;
    for t in 0..200u32 {
        let c = (t % 10 == 0).then_some(PlayerCommand {
            player: 0,
            command: stand(hero, NORTH),
        });
        w.tick(c.as_slice());
        if broke.is_none() && !w.steering_of(hero).unwrap().guard {
            broke = Some(w.tick_count());
        }
    }
    let at = broke.expect("the guard never broke");
    let r = w.steering_of(hero).unwrap();
    assert!(r.held(at) && !r.held(at + GUARD_BREAK_TICKS));
    // No guard while held.
    let _ = tick(&mut w, 0, stand(hero, NORTH));
}

#[test]
fn a_ranged_hero_strikes_a_volley_and_does_not_shoot_while_it_walks() {
    // Standing, it shoots as before; walking, it holds its fire.
    let shots = |walk: bool| {
        let mut w = battle(1);
        let hero = hero_at(&mut w, 0, ARCHER, 60, 80);
        spawn(&mut w, 1, LINE, 60, 62);
        let gait = if walk { Gait::Walk } else { Gait::Stop };
        // Walking away (east), still in range of the foe.
        let keep = steer(hero, EAST, NORTH, gait, 1);
        let mut loosed = 0;
        for t in 0..100u32 {
            let c = (t % 10 == 0).then_some(PlayerCommand {
                player: 0,
                command: keep,
            });
            w.tick(c.as_slice());
            loosed += w
                .events()
                .iter()
                .filter(|e| matches!(e, Event::Loosed { .. }))
                .count();
        }
        loosed
    };
    // A face-only steer is not steered: it fires as the autopilot does.
    assert!(shots(false) >= 1, "a standing hero never shot");
    assert_eq!(shots(true), 0, "a walking hero shot");
    // Strike looses one volley under the aim, gated by reload. (A standing
    // hero fires on its own too, so walk out the reload, then stop and
    // strike in the same tick.)
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, ARCHER, 60, 80);
    let foe = spawn(&mut w, 1, LINE, 60, 70);
    assert!(tick(&mut w, 0, steer(hero, EAST, NORTH, Gait::Walk, 1)));
    while w.regiments.reload[slot(&w, hero)] > 0 {
        let keep = w.tick_count().is_multiple_of(10).then_some(PlayerCommand {
            player: 0,
            command: steer(hero, EAST, NORTH, Gait::Walk, 1),
        });
        w.tick(keep.as_slice());
    }
    let aim = Angle::of_vec(pos(&w, foe) - pos(&w, hero));
    let both = [
        PlayerCommand {
            player: 0,
            command: steer(hero, EAST, NORTH, Gait::Stop, 2),
        },
        PlayerCommand {
            player: 0,
            command: strike(hero, aim, Power::Light),
        },
    ];
    w.tick(&both);
    let mut loosed = 0;
    for e in w.events() {
        if let Event::Loosed { target, .. } = e {
            assert_eq!(*target, foe);
            loosed += 1;
        }
    }
    assert_eq!(loosed, 1, "Strike did not loose a volley: {:?}", w.events());
    // On the move it may not shoot: refused while walking, sprinting or dodging.
    let mut w2 = battle(1);
    let hero2 = hero_at(&mut w2, 0, ARCHER, 60, 80);
    let _foe2 = spawn(&mut w2, 1, LINE, 60, 70);
    assert!(tick(&mut w2, 0, steer(hero2, EAST, NORTH, Gait::Walk, 1)));
    while w2.regiments.reload[slot(&w2, hero2)] > 0 {
        let keep = w2.tick_count().is_multiple_of(10).then_some(PlayerCommand {
            player: 0,
            command: steer(hero2, EAST, NORTH, Gait::Walk, 1),
        });
        w2.tick(keep.as_slice());
    }
    assert!(
        !tick(&mut w2, 0, strike(hero2, NORTH, Power::Light)),
        "shot on the move"
    );
    // The reload refuses the next.
    assert!(!tick(&mut w, 0, strike(hero, NORTH, Power::Light)));
}

#[test]
fn two_identical_runs_of_a_scripted_fight_hash_equal() {
    let run_it = || {
        let (mut w, hero, _) = duel(9);
        let mut hashes = Vec::new();
        for t in 0..400u32 {
            let mut cmds = Vec::new();
            if t % 10 == 0 {
                let gait = if t % 80 < 40 { Gait::Walk } else { Gait::Stop };
                cmds.push(PlayerCommand {
                    player: 0,
                    command: steer(
                        hero,
                        Angle((t as u16).wrapping_mul(311)),
                        NORTH,
                        gait,
                        t as u8,
                    ),
                });
            }
            match t % 60 {
                3 => cmds.push(PlayerCommand {
                    player: 0,
                    command: strike(hero, NORTH, Power::Light),
                }),
                20 => cmds.push(PlayerCommand {
                    player: 0,
                    command: Command::Guard {
                        regiment: hero,
                        up: t % 120 < 60,
                    },
                }),
                40 => cmds.push(PlayerCommand {
                    player: 0,
                    command: steer(hero, SOUTH, NORTH, Gait::Dodge, 1),
                }),
                _ => {}
            }
            w.tick(&cmds);
            hashes.push(w.state_hash());
        }
        hashes
    };
    assert_eq!(run_it(), run_it());
}

#[test]
fn a_copy_of_the_world_carries_the_steering_table() {
    let (mut w, hero, _) = duel(3);
    assert!(tick(&mut w, 0, steer(hero, EAST, NORTH, Gait::Walk, 4)));
    let copy = w.fork_region(FxVec2::from_ints(60, 60), gc_fixed::Fx::from_int(500));
    assert_eq!(
        copy.steering.get(&copy.regiments, slot(&w, hero)),
        w.steering.get(&w.regiments, slot(&w, hero))
    );
    // The table is gone with the hero.
    assert!(tick(&mut w, 0, Command::RemoveRegiment { regiment: hero }));
    w.tick(&[]);
    assert!(w.steering.is_empty());
}

// ---- Review fixes (docs/46 section 6, review log) ----

fn move_order(h: RegimentHandle, x: i32, y: i32) -> Command {
    Command::MoveTo {
        regiment: h,
        target: FxVec2::from_ints(x, y),
        facing: None,
        files: 0,
        pace: gc_fixed::Fx::ZERO,
        brigade: 0,
    }
}

fn guard(h: RegimentHandle, up: bool) -> Command {
    Command::Guard { regiment: h, up }
}

/// A ranged hero of player 0 at (60, 80) with a steer on it, and a foe
/// line that comes into range (at 18 tiles) only when `into_range` says.
fn archer_duel() -> (World, RegimentHandle, RegimentHandle) {
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, ARCHER, 60, 80);
    let foe = spawn(&mut w, 1, LINE, 60, 40);
    assert!(tick(&mut w, 0, stand(hero, NORTH)));
    let j = slot(&w, foe);
    w.regiments.position[j] = FxVec2::from_ints(60, 62);
    (w, hero, foe)
}

#[test]
fn a_heavy_aimed_shot_is_not_pre_empted_by_the_automatic_volley() {
    let (mut w, hero, foe) = archer_duel();
    assert!(tick(&mut w, 0, strike(hero, NORTH, Power::Heavy)));
    // The heavy shot waits HEAVY_SHOT_WAIT ticks; the automatic volley
    // must not spend the reload (and the aim) in the meantime.
    let mut at = Vec::new();
    for t in 1..30u32 {
        let keep = (t % 10 == 0).then_some(PlayerCommand {
            player: 0,
            command: stand(hero, NORTH),
        });
        w.tick(keep.as_slice());
        for e in w.events() {
            if let Event::Loosed { target, .. } = e {
                assert_eq!(*target, foe);
                at.push(t);
            }
        }
    }
    assert_eq!(at, vec![crate::steering::HEAVY_SHOT_WAIT], "volleys {at:?}");
}

#[test]
fn an_ordinary_order_lets_a_steered_hero_go() {
    // Strike, then a MoveTo within two seconds: the hero obeys it (it was
    // silently erased while the strike kept the hero steered).
    let (mut w, hero, _) = archer_duel();
    assert!(tick(&mut w, 0, strike(hero, NORTH, Power::Light)));
    assert!(
        w.steering
            .steered(&w.regiments, slot(&w, hero), w.tick_count())
    );
    let from = pos(&w, hero);
    assert!(tick(&mut w, 0, move_order(hero, 90, 80)));
    for _ in 0..40 {
        w.tick(&[]);
    }
    let moved = pos(&w, hero) - from;
    assert!(
        i64::from(moved.x.raw()) > 3 << 16,
        "it did not move: {moved:?}"
    );
    assert!(
        !w.steering
            .steered(&w.regiments, slot(&w, hero), w.tick_count())
    );
}

#[test]
fn every_ordinary_order_releases_but_the_heros_own_do_not() {
    type Order = (&'static str, fn(RegimentHandle) -> Command, bool);
    let kinds: [Order; 7] = [
        ("move", |h| move_order(h, 70, 60), true),
        (
            "hold",
            |h| Command::Hold {
                regiment: h,
                on: true,
            },
            true,
        ),
        ("fall back", |h| Command::FallBack { regiment: h }, true),
        (
            "attack-move",
            |h| Command::AttackMove {
                regiment: h,
                target: FxVec2::from_ints(70, 60),
                facing: None,
                files: 0,
                pace: gc_fixed::Fx::ZERO,
                brigade: 0,
            },
            true,
        ),
        ("steer", |h| steer(h, EAST, EAST, Gait::Walk, 9), false),
        ("guard up", |h| guard(h, true), false),
        ("guard down", |h| guard(h, false), false),
    ];
    for (name, make, releases) in kinds {
        let mut w = battle(1);
        let hero = hero_at(&mut w, 0, HERO, 60, 60);
        assert!(tick(&mut w, 0, steer(hero, EAST, EAST, Gait::Walk, 1)));
        let i = slot(&w, hero);
        assert!(w.steering.steered(&w.regiments, i, w.tick_count()));
        let _ = tick(&mut w, 0, make(hero));
        let now = w.tick_count();
        assert_eq!(
            !w.steering.steered(&w.regiments, i, now) || !w.steering.live(&w.regiments, i, now),
            releases,
            "{name}"
        );
    }
}

#[test]
fn a_guard_let_down_does_not_keep_the_hero_steered() {
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, HERO, 60, 60);
    let i = slot(&w, hero);
    assert!(tick(&mut w, 0, guard(hero, true)));
    let up_at = w.tick_count();
    for _ in 0..30 {
        w.tick(&[PlayerCommand {
            player: 0,
            command: stand(hero, NORTH),
        }]);
    }
    assert!(tick(&mut w, 0, guard(hero, false)));
    // Past two seconds after the guard went up (not after it came down),
    // with a face-only steer still arriving: no longer steered.
    while w.tick_count() < up_at + 2 * crate::TICKS_PER_SECOND + 5 {
        w.tick(&[PlayerCommand {
            player: 0,
            command: stand(hero, NORTH),
        }]);
    }
    assert!(!w.steering.steered(&w.regiments, i, w.tick_count()));
}

#[test]
fn stop_and_guard_down_then_a_move_order_is_obeyed_and_release_steering_lets_go() {
    // The cover injection a host sends: Steer Stop, Guard down. The hero is
    // then given an ordinary order and obeys it.
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, HERO, 60, 60);
    let i = slot(&w, hero);
    assert!(tick(&mut w, 0, guard(hero, true)));
    assert!(tick(&mut w, 0, stand(hero, NORTH)));
    assert!(tick(&mut w, 0, guard(hero, false)));
    assert!(tick(&mut w, 0, move_order(hero, 60, 40)));
    for _ in 0..60 {
        w.tick(&[]);
    }
    assert!(
        pos(&w, hero).y < FxVec2::from_ints(0, 58).y,
        "{:?}",
        pos(&w, hero)
    );
    // And the API lets go at once, keeping the stamina spent.
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, HERO, 60, 60);
    let i2 = slot(&w, hero);
    assert!(tick(&mut w, 0, guard(hero, true)));
    w.steering.set_stamina(&w.regiments, i2, 30);
    w.release_steering(hero);
    assert!(!w.steering.steered(&w.regiments, i2, w.tick_count()));
    assert_eq!(w.steering_of(hero).unwrap().stamina(), 30);
    assert!(!w.steering_of(hero).unwrap().guard);
    let _ = i;
}

#[test]
fn a_steered_hero_walking_to_a_gate_opens_it() {
    use crate::conquest::ConquestSetup;
    use crate::gates::GateMode;
    use crate::structures::{Armour, GATE, Role, Trap, WallTwist};
    let gate = crate::BuildingStats {
        role: Role::Wall,
        tier: 1,
        upgrades_from: None,
        cost_grub: 20,
        cost_marrow: 0,
        build_ticks: 500,
        hp: 1000,
        armour: Armour::Fortified,
        width: 1,
        depth: 3,
        supply: 0,
        flags: GATE,
        attack: None,
        field: 0,
        tunes: None,
        links: 0,
        twist: WallTwist::None,
        trap: Trap::None,
    };
    let opens = |walk: bool| {
        let side = (MAP as i32 * CELLS_PER_TILE) as usize;
        let nav = vec![1u8; side * side];
        let units = units();
        let mut w = World::new(&MatchSetup {
            seed: 3,
            capacities: Capacities { regiments: 16 },
            units: &units,
            map_tiles: MAP,
            nav: &nav,
            teams: &[],
            ground: Ground::FLAT,
            champions: false,
            sky: crate::Sky::STILL,
            generals: true,
        });
        let roster = roster();
        assert!(w.conquest(&ConquestSetup {
            buildings: &[gate],
            units: &roster,
            structures: 8,
            ..ConquestSetup::default()
        }));
        assert!(tick(
            &mut w,
            0,
            Command::SpawnStructure {
                building: 0,
                tile: (60, 60),
                turn: 1
            }
        ));
        let g = w.structures().unwrap().iter().next().unwrap().handle;
        let hero = hero_at(&mut w, 0, HERO, 61, 64);
        let mut opened = false;
        for t in 0..8u32 {
            let c = steer(
                hero,
                NORTH,
                NORTH,
                if walk { Gait::Walk } else { Gait::Stop },
                1,
            );
            let keep = (t % 10 == 0).then_some(PlayerCommand {
                player: 0,
                command: c,
            });
            w.tick(keep.as_slice());
            opened |= w.structures().unwrap().get(g).unwrap().open;
        }
        let _ = GateMode::Auto;
        opened
    };
    assert!(!opens(false), "a hero standing about opened the gate");
    assert!(opens(true), "a hero walking to the gate did not");
}

#[test]
fn a_steered_hero_pushing_through_a_friend_regiment_pays_in_pace() {
    // Walking north into a friend line: the crowd slows the steered hero as
    // it does any marching regiment (to 40% at full depth), where open ground
    // costs nothing.
    let stride = |friend: bool| {
        let mut w = battle(1);
        let hero = hero_at(&mut w, 0, HERO, 60, 70);
        if friend {
            let f = spawn(&mut w, 0, LINE, 60, 62);
            let j = slot(&w, f);
            w.regiments.facing[j] = SOUTH;
        }
        let keep = steer(hero, NORTH, NORTH, Gait::Walk, 1);
        let mut slow = 0usize;
        let mut last = pos(&w, hero);
        for t in 0..160u32 {
            let c = (t % 10 == 0).then_some(PlayerCommand {
                player: 0,
                command: keep,
            });
            w.tick(c.as_slice());
            let now = pos(&w, hero);
            let step = dist(now, last);
            last = now;
            if t > 20 && step > 0 && step * 100 <= 52 * 149 {
                slow += 1;
            }
        }
        slow
    };
    let free = stride(false);
    let pushing = stride(true);
    assert_eq!(free, 0, "open ground costs nothing");
    assert!(
        pushing >= 8,
        "pushing through a friend was not slowed: {pushing}"
    );
}

#[test]
fn a_slot_reused_inherits_no_steering_record() {
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, HERO, 60, 60);
    let i = slot(&w, hero);
    assert!(tick(&mut w, 0, guard(hero, true)));
    w.steering.set_stamina(&w.regiments, i, 5);
    assert!(w.steering.steered(&w.regiments, i, w.tick_count()));
    // Another regiment takes the slot (a new generation) before the table
    // is pruned: the old record is not its own.
    w.regiments.generation[i] = w.regiments.generation[i].wrapping_add(1);
    let now = w.tick_count();
    assert!(w.steering.get(&w.regiments, i).is_none());
    assert!(!w.steering.steered(&w.regiments, i, now));
    assert!(!w.steering.live(&w.regiments, i, now));
    assert!(!w.steering.walking(&w.regiments, i, now));
    assert!(!w.steering.is_steered_slot(&w.regiments, i));
    // Making a record for the newcomer starts from a fresh one.
    let r = *w.steering.ensure(&w.regiments, i, now);
    assert_eq!(r.regiment, w.regiments.handle(i));
    assert_eq!(r.stamina(), 100);
    assert!(!r.guard);
}

#[test]
fn a_ranged_hero_may_strike_while_it_crouches_but_a_melee_hero_may_not_while_it_guards() {
    // (Crouched before the foe is in range, so the automatic volley has
    // not spent the reload.)
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, ARCHER, 60, 80);
    let foe = spawn(&mut w, 1, LINE, 60, 40);
    assert!(tick(&mut w, 0, guard(hero, true)));
    assert!(w.steering_of(hero).unwrap().crouch);
    let j = slot(&w, foe);
    w.regiments.position[j] = FxVec2::from_ints(60, 62);
    assert!(tick(&mut w, 0, strike(hero, NORTH, Power::Light)));
    let (mut w, hero, _) = duel(5);
    assert!(tick(&mut w, 0, guard(hero, true)));
    assert!(!tick(&mut w, 0, strike(hero, NORTH, Power::Light)));
}

#[test]
fn a_dodge_out_of_touch_pays_the_break_out_and_strike_dodge_strike_is_not_free() {
    let (mut w, hero, foe) = duel(2);
    let i = slot(&w, hero);
    assert!(tick(&mut w, 0, stand(hero, NORTH)));
    assert!(tick(&mut w, 0, strike(hero, NORTH, Power::Light)));
    // Back, away from the foe.
    assert!(tick(&mut w, 0, steer(hero, SOUTH, NORTH, Gait::Dodge, 2)));
    let mut broke = false;
    for t in 0..12u32 {
        let keep = (t % 10 == 9).then_some(PlayerCommand {
            player: 0,
            command: stand(hero, NORTH),
        });
        w.tick(keep.as_slice());
        broke |= w.regiments.breaking_out(i);
    }
    assert!(broke, "the dodge freed it for nothing");
    assert!(w.regiments.engaged[i].is_none());
    // Out of touch, and in a break-out: the second blow is refused.
    assert!(!tick(&mut w, 0, strike(hero, NORTH, Power::Light)));
    let _ = foe;
    // And the 4 s cooldown follows it, as for walking out.
    while w.regiments.breaking_out(i) {
        w.tick(&[PlayerCommand {
            player: 0,
            command: stand(hero, NORTH),
        }]);
    }
    w.tick(&[]);
    assert!(
        w.steering_of(hero)
            .unwrap()
            .breakout_cooling(w.tick_count())
            > 0
    );
}

#[test]
fn a_dodge_takes_the_heading_it_is_given_from_a_standstill() {
    let mut w = battle(1);
    let hero = hero_at(&mut w, 0, HERO, 60, 60);
    let from = pos(&w, hero);
    assert!(tick(&mut w, 0, steer(hero, EAST, NORTH, Gait::Dodge, 1)));
    for _ in 0..8 {
        w.tick(&[]);
    }
    let d = pos(&w, hero) - from;
    assert!(i64::from(d.x.raw()) > (2 << 16), "dodged {d:?}");
    assert!(i64::from(d.y.raw()).abs() < (1 << 14), "dodged {d:?}");
}

#[test]
fn a_ranged_hero_aimed_volley_carries_a_split_beam_charge() {
    let damage_of = |charged: bool| {
        let (mut w, hero, _) = archer_duel();
        let i = slot(&w, hero);
        if charged {
            w.regiments.volleys_up[i] = 3;
            w.regiments.volley_bonus[i] = 50;
        }
        assert!(tick(&mut w, 0, strike(hero, NORTH, Power::Light)));
        let mut dmg = 0;
        for e in w.events() {
            if let Event::Loosed { .. } = e {
                dmg += 1;
            }
        }
        assert_eq!(dmg, 1);
        (
            w.regiments.volleys_up[i],
            u32::from(w.combat.newest_volley_damage().unwrap()),
        )
    };
    let (up, dmg) = damage_of(true);
    let (_, plain) = damage_of(false);
    assert_eq!(up, 2, "the charge was not spent");
    assert_eq!(dmg * 2, plain * 3, "{dmg} vs {plain}");
}

fn guard_cmd(h: RegimentHandle, up: bool) -> Command {
    Command::Guard { regiment: h, up }
}

fn move_to(h: RegimentHandle, x: i32, y: i32) -> Command {
    Command::MoveTo {
        regiment: h,
        target: FxVec2::from_ints(x, y),
        facing: None,
        files: 0,
        pace: gc_fixed::Fx::ZERO,
        brigade: 0,
    }
}

#[test]
fn a_guard_raised_in_the_wind_up_calls_the_blow_off() {
    // Guard down, Strike, Guard up in one tick: no blow, and none lands
    // while the guard stays up.
    let (mut w, hero, foe) = duel(11);
    let i = slot(&w, hero);
    let before = hp_of(&w, foe);
    assert!(tick(&mut w, 0, stand(hero, NORTH)));
    w.tick(&[
        PlayerCommand {
            player: 0,
            command: guard_cmd(hero, false),
        },
        PlayerCommand {
            player: 0,
            command: strike(hero, NORTH, Power::Light),
        },
        PlayerCommand {
            player: 0,
            command: guard_cmd(hero, true),
        },
    ]);
    assert!(
        w.steering_of(hero).unwrap().pending.is_none(),
        "the blow is still winding under a raised guard"
    );
    let mut hurt = 0;
    for t in 0..120u32 {
        let keep = (t % 10 == 0).then_some(PlayerCommand {
            player: 0,
            command: guard_cmd(hero, true),
        });
        w.tick(keep.as_slice());
        let r = w.steering_of(hero).unwrap();
        assert_eq!(r.last_hit, 0, "a blow connected under a raised guard");
        assert!(r.pending.is_none());
        hurt = before - hp_of(&w, foe);
    }
    let _ = (i, hurt);
}

#[test]
fn a_blow_due_under_a_raised_guard_whiffs() {
    let (mut w, hero, _) = duel(12);
    assert!(tick(&mut w, 0, stand(hero, NORTH)));
    assert!(tick(&mut w, 0, strike(hero, NORTH, Power::Light)));
    // Force the guard up with the blow still wound up (as an old record
    // or another route might leave it): the blow must not land.
    let i = slot(&w, hero);
    let r = w.steering.get_mut_for_test(&w.regiments, i);
    r.guard = true;
    for _ in 0..8 {
        w.tick(&[]);
    }
    let r = w.steering_of(hero).unwrap();
    assert_eq!(r.last_hit, 0);
    assert!(r.pending.is_none(), "the blow stayed pending");
}

#[test]
fn a_steered_break_out_ends_when_the_steer_walks_back_into_reach() {
    let (mut w, hero, foe) = duel(13);
    let i = slot(&w, hero);
    let away = steer(hero, SOUTH, NORTH, Gait::Walk, 1);
    let mut t = 0;
    while !w.regiments.breaking_out(i) {
        let c = (t % 10 == 0).then_some(PlayerCommand {
            player: 0,
            command: away,
        });
        w.tick(c.as_slice());
        t += 1;
        assert!(t < 200, "never broke out");
    }
    // Turn and walk straight back at the foe.
    let back = steer(hero, NORTH, NORTH, Gait::Walk, 2);
    let (mut immune_in_contact, mut touched) = (0, false);
    let before = hp_of(&w, hero);
    for t in 0..200u32 {
        let c = (t % 10 == 0).then_some(PlayerCommand {
            player: 0,
            command: back,
        });
        w.tick(c.as_slice());
        let contact = Combat::in_contact(&w.regiments, &w.units, &w.stances, i);
        touched |= contact;
        if contact && w.regiments.breaking_out(i) {
            immune_in_contact += 1;
        }
    }
    assert!(touched, "never walked back to the foe");
    assert!(
        immune_in_contact <= 1,
        "{immune_in_contact} ticks in contact while breaking out"
    );
    assert!(hp_of(&w, hero) < before, "walked into the foe untouched");
    let _ = foe;
}

#[test]
fn a_move_order_cannot_reset_the_break_out_cooldown() {
    // A hero that was steered pays the cooldown on an ordinary move order
    // as well: strike, MoveTo, Steer, strike is not free.
    let cut = |cooling: bool| {
        let (mut w, hero, _) = duel(14);
        let i = slot(&w, hero);
        assert!(tick(&mut w, 0, stand(hero, NORTH)));
        if cooling {
            let now = w.tick_count();
            w.steering.start_breakout_cooldown(&w.regiments, i, now);
        }
        assert!(tick(&mut w, 0, move_to(hero, 60, 90)));
        w.tick(&[]);
        let broke = w.regiments.breaking_out(i);
        (broke, w.regiments.engaged[i].is_some())
    };
    let (free, _) = cut(false);
    assert!(free, "a move order stopped cutting a hero out of a fight");
    let (barred, locked) = cut(true);
    assert!(!barred, "MoveTo ignored the break-out cooldown");
    assert!(locked, "the hero left its lock for nothing");
}

#[test]
fn a_move_order_does_not_refresh_a_break_out_under_way() {
    let (mut w, hero, _) = duel(15);
    let i = slot(&w, hero);
    let away = steer(hero, SOUTH, NORTH, Gait::Walk, 1);
    let mut t = 0;
    while !w.regiments.breaking_out(i) {
        let c = (t % 10 == 0).then_some(PlayerCommand {
            player: 0,
            command: away,
        });
        w.tick(c.as_slice());
        t += 1;
        assert!(t < 200, "never broke out");
    }
    for _ in 0..20 {
        w.tick(&[]);
    }
    let left = w.regiments.falling_back[i];
    assert!(left > 0 && w.regiments.breaking_out(i));
    assert!(tick(&mut w, 0, move_to(hero, 60, 90)));
    assert!(
        w.regiments.falling_back[i] < left,
        "a move order gave a fresh immunity ({} after {left})",
        w.regiments.falling_back[i]
    );
}

#[test]
fn a_steered_hero_is_not_at_ease_for_crowding() {
    // A line parked on top of an idle hero makes room by shoving it aside
    // (or moving itself); with a live steer the hero is left where the
    // player has it and the line is the one that gives way.
    let moved = |steered: bool| {
        let mut w = battle(16);
        let line = spawn(&mut w, 0, LINE, 60, 60);
        let hero = hero_at(&mut w, 0, HERO, 60, 60);
        let (from, line_from) = (pos(&w, hero), w.regiments.position[slot(&w, line)]);
        for t in 0..200u32 {
            let c = (steered && t % 10 == 0).then_some(PlayerCommand {
                player: 0,
                command: stand(hero, NORTH),
            });
            w.tick(c.as_slice());
        }
        (
            dist(pos(&w, hero), from),
            dist(w.regiments.position[slot(&w, line)], line_from),
        )
    };
    let (idle, idle_line) = moved(false);
    let (held, held_line) = moved(true);
    assert!(
        idle > 300,
        "the control hero was not shoved ({idle}, {idle_line})"
    );
    assert!(
        held < 100,
        "the steered hero was shoved ({held}, {held_line})"
    );
}

#[test]
fn taking_command_stops_hold_skirmish_and_bracing() {
    let mut w = battle(17);
    let hero = hero_at(&mut w, 0, HERO, 60, 60);
    let i = slot(&w, hero);
    w.regiments.hold[i] = true;
    w.regiments.skirmish[i] = true;
    w.regiments.braced[i] = true;
    assert!(tick(&mut w, 0, steer(hero, EAST, EAST, Gait::Walk, 1)));
    assert!(!w.regiments.hold[i]);
    assert!(!w.regiments.skirmish[i]);
    assert!(!w.regiments.braced[i]);
}

#[test]
fn a_heavy_blow_wears_the_guard_by_its_own_damage() {
    // Wear is worked out on the damage after the heavy blow's 160%.
    let wear = |power: Power| {
        let mut w = battle(18);
        let hit = hero_at(&mut w, 0, HERO, 60, 60);
        let guard = hero_at(&mut w, 1, RONIN, 60, 59);
        let g = slot(&w, guard);
        w.regiments.facing[g] = SOUTH;
        assert!(tick(&mut w, 1, steer(guard, SOUTH, SOUTH, Gait::Stop, 1)));
        for t in 0..40u32 {
            let c = (t % 10 == 0).then_some(PlayerCommand {
                player: 1,
                command: guard_cmd(guard, true),
            });
            w.tick(c.as_slice());
        }
        assert!(w.steering.guarding(&w.regiments, g, w.tick_count()));
        assert!(tick(&mut w, 0, steer(hit, NORTH, NORTH, Gait::Stop, 1)));
        let before = w.steering.stamina_raw(&w.regiments, g);
        assert!(tick(&mut w, 0, strike(hit, NORTH, power)));
        for _ in 0..10 {
            w.tick(&[PlayerCommand {
                player: 1,
                command: guard_cmd(guard, true),
            }]);
        }
        assert!(w.steering_of(hit).unwrap().pending.is_none());
        u32::from(before - w.steering.stamina_raw(&w.regiments, g))
    };
    let (light, heavy) = (wear(Power::Light), wear(Power::Heavy));
    assert!(light > 0, "the guard took no wear");
    let ratio = heavy * 100 / light;
    assert!(
        (150..=170).contains(&ratio),
        "heavy wore {heavy} against {light}"
    );
}

#[test]
fn a_blow_finds_only_a_soldier_within_half_a_tile_of_reach() {
    use crate::combat::{REACH, man_pos};
    let (mut w, hero, foe) = duel(19);
    let (i, j) = (slot(&w, hero), slot(&w, foe));
    let radius = crate::combat::Block::of(&w.regiments, &w.units, i).radius();
    let limit = radius + REACH + gc_fixed::Fx::HALF;
    let mut found = 0;
    for steps in 0..30 {
        w.regiments.position[j] = FxVec2::from_ints(60, 58)
            + FxVec2::new(gc_fixed::Fx::from_ratio(steps - 10, 10), gc_fixed::Fx::ZERO);
        for a in 0..16u16 {
            let aim = Angle(a * 4096);
            if let Some((jj, k)) = Combat::soldier_under(&w.regiments, &w.units, &w.stances, i, aim)
            {
                found += 1;
                // Where he stands, his body off his slot (see `bodies`).
                let d = man_pos(&w.regiments, &w.units, jj, k) - w.regiments.position[i];
                assert!(
                    d.length() <= limit,
                    "found a soldier {:?} beyond {:?}",
                    d.length(),
                    limit
                );
            }
        }
    }
    assert!(found > 0);
}

#[test]
fn no_sprint_in_melee_contact_even_when_not_locked() {
    let (mut w, hero, foe) = duel(20);
    let (i, j) = (slot(&w, hero), slot(&w, foe));
    assert!(tick(&mut w, 0, stand(hero, WEST)));
    // Within reach of the foe, but nobody can lock (it is pulling out).
    w.regiments.leave_fight(i);
    w.regiments.leave_fight(j);
    w.regiments.falling_back[i] = 200;
    w.steering.set_stamina(&w.regiments, i, 50);
    let start = w.steering.stamina_raw(&w.regiments, i);
    assert!(tick(&mut w, 0, steer(hero, WEST, WEST, Gait::Sprint, 1)));
    assert!(w.regiments.engaged[i].is_none(), "it was locked after all");
    assert!(Combat::in_contact(&w.regiments, &w.units, &w.stances, i));
    let now = w.steering.stamina_raw(&w.regiments, i);
    assert!(
        now >= start,
        "sprinting drained {start} to {now} in melee contact"
    );
}
