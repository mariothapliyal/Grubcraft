//! What troops do that their numbers don't say (`gc_sim::tricks`): each
//! rule, tried beside the same fight without it.

use gc_fixed::{Angle, Fx, FxVec2};
use gc_sim::events::Event;
use gc_sim::scenario::{DRILL_UNITS, NORTH};
use gc_sim::tricks::{self, Kind, Trick};
use gc_sim::{
    Capacities, Command, MatchSetup, MoraleState, PlayerCommand, RegimentHandle, RegimentView,
    UnitStats, World,
};

const SOUTH: Angle = Angle(0x4000);
const WEST: Angle = Angle(0x8000);
/// The regiment with the trick (player 0) and the one it is tried on
/// (player 1): the drill's spearmen, or its archers.
const MINE: u16 = 0;
const THEIRS: u16 = 1;

/// Spearmen who stand a long fight and don't break.
fn foot() -> UnitStats {
    UnitStats {
        morale: 0,
        charge_bonus: 0,
        hp_per_model: 1000,
        ..DRILL_UNITS[0]
    }
}

/// The drill's archers, who hit hard and often enough to count.
fn bows() -> UnitStats {
    UnitStats {
        missile_damage: 40,
        reload_ticks: 20,
        accuracy: 60,
        hp_per_model: 1000,
        ..DRILL_UNITS[2]
    }
}

fn with(tricks: u32, unit: UnitStats) -> UnitStats {
    UnitStats { tricks, ..unit }
}

fn world(units: &[UnitStats]) -> World {
    World::new(&MatchSetup {
        seed: 23,
        capacities: Capacities::default(),
        units,
        map_tiles: 256,
        nav: &[],
        teams: &[],
        ground: gc_sim::Ground::FLAT,
        champions: false,
        sky: gc_sim::Sky::STILL,
        generals: false,
    })
}

fn order(w: &mut World, player: u8, command: Command) {
    let n = w.tick(&[PlayerCommand { player, command }]);
    assert_eq!(n.commands_applied, 1, "{command:?}");
}

fn spawn(w: &mut World, player: u8, unit: u16, x: i32, y: i32, facing: Angle) -> RegimentHandle {
    let before: Vec<_> = w.regiments.iter().map(|r| r.handle).collect();
    let position = FxVec2::from_ints(x, y);
    order(
        w,
        player,
        Command::SpawnRegiment {
            unit,
            position,
            facing,
        },
    );
    (w.regiments.iter())
        .map(|r| r.handle)
        .find(|h| !before.contains(h))
        .unwrap()
}

fn attack(w: &mut World, player: u8, regiment: RegimentHandle, target: RegimentHandle) {
    order(w, player, Command::Attack { regiment, target });
}

fn view(w: &World, h: RegimentHandle) -> RegimentView {
    w.regiments.get(h).unwrap()
}

/// Hit points a regiment has left.
fn hp(w: &World, h: RegimentHandle) -> u32 {
    w.regiments
        .model_hp(h)
        .map_or(0, |hp| hp.iter().copied().map(u32::from).sum())
}

/// Hit points `theirs` loses in `ticks` to `mine` set on it from ahead, or
/// from its side `(x, y)`.
fn harm(mine: UnitStats, theirs: UnitStats, at: (i32, i32), facing: Angle, ticks: u32) -> u32 {
    let mut w = world(&[mine, theirs]);
    let me = spawn(&mut w, 0, MINE, at.0, at.1, facing);
    let foe = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
    let before = hp(&w, foe);
    attack(&mut w, 0, me, foe);
    for _ in 0..ticks {
        w.tick(&[]);
    }
    before - hp(&w, foe)
}

/// `a` is `percent` of `b`, give or take what the dice and a blow or two do.
#[track_caller]
fn about(a: u32, b: u32, percent: u32) {
    let ratio = a * 100 / b.max(1);
    assert!(
        ratio.abs_diff(percent) <= 8,
        "{a} against {b} is {ratio}%, not {percent}%"
    );
}

const AHEAD: (i32, i32) = (100, 88);

#[test]
fn some_blows_and_volleys_are_made_for_a_target() {
    let melee = |mine, theirs| harm(with(mine, foot()), with(theirs, foot()), AHEAD, SOUTH, 1200);
    let tried = |mine, theirs| (melee(mine, theirs), melee(0, theirs));
    let (sweep, plain) = tried(tricks::SCYTHING, tricks::MONSTER);
    about(sweep, plain, 130);
    let (sweep, plain) = tried(tricks::SCYTHING, tricks::ARMOURED);
    about(sweep, plain, 100);
    let far = (100, 80);
    let shots = |mine, theirs| harm(with(mine, bows()), with(theirs, foot()), far, SOUTH, 1200);
    let tried = |mine, theirs| (shots(mine, theirs), shots(0, theirs));
    for (mine, theirs, percent) in [
        (tricks::AUDIT, tricks::ARMOURED, 130),
        (tricks::AUDIT, tricks::MONSTER, 100),
        (tricks::GLINT, tricks::AIR, 150),
        (tricks::GLINT, 0, 100),
    ] {
        let (with, plain) = tried(mine, theirs);
        about(with, plain, percent);
    }
}

/// Each kind hits what it beats half as hard again, and only that; whoever
/// fights alone counters nobody.
#[test]
fn a_regiment_hits_the_kind_it_beats_harder() {
    let spears = UnitStats {
        reach: true,
        ..foot()
    };
    let swords = UnitStats {
        reach: false,
        tricks: tricks::ARMOURED,
        ..foot()
    };
    let monster = with(tricks::MONSTER, foot());
    let hero = UnitStats {
        models: 1,
        ..swords
    };
    assert_eq!(
        [spears, swords, monster, bows(), hero].map(|u| u.kind()),
        [
            Kind::Spears,
            Kind::Swords,
            Kind::Monster,
            Kind::Shooters,
            Kind::Other
        ]
    );
    let melee = |mine, theirs| harm(mine, theirs, AHEAD, SOUTH, 1200);
    about(melee(spears, monster), melee(spears, spears), 150);
    about(melee(spears, swords), melee(spears, spears), 100);
    let shots = |theirs| harm(bows(), theirs, (100, 80), SOUTH, 1200);
    about(shots(swords), shots(spears), 150);
    for a in Kind::ALL {
        assert!(!a.beats(a) && !Kind::Engine.beats(a) && !Kind::Other.beats(a));
        for b in Kind::ALL {
            assert!(!(a.beats(b) && b.beats(a)), "{a:?} and {b:?}");
        }
    }
}

#[test]
fn the_unfeeling_mind_a_flank_less() {
    // Shot at from its right, standing.
    let shots = |theirs| harm(bows(), with(theirs, foot()), (120, 100), WEST, 1200);
    about(shots(tricks::UNFEELING), shots(0), 120 * 100 / 140);
    let front = |theirs| harm(bows(), with(theirs, foot()), (100, 80), SOUTH, 1200);
    about(front(tricks::UNFEELING), front(0), 100);
}

#[test]
fn riders_cut_down_the_broken() {
    let run = |mine| {
        let rider = UnitStats {
            speed: Fx::from_int(6),
            melee_damage: 60,
            ..with(mine, foot())
        };
        // Levies who break at once and bleed long.
        let levy = UnitStats {
            morale: 10,
            ..foot()
        };
        let mut w = world(&[rider, levy]);
        let me = spawn(&mut w, 0, MINE, 100, 92, SOUTH);
        let foe = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
        attack(&mut w, 0, me, foe);
        let mut lost = 0;
        for _ in 0..2400 {
            let was = (hp(&w, foe), view(&w, foe).morale.broken());
            w.tick(&[]);
            if was.1 {
                lost += was.0 - hp(&w, foe);
            }
        }
        lost
    };
    let (plain, ridden) = (run(0), run(tricks::RIDE_DOWN));
    assert!(plain > 200, "it ran and was caught: {plain}");
    assert!(ridden * 100 > plain * 125, "{ridden} against {plain}");
}

#[test]
fn acid_coats_a_regiment_twice_and_wears_off() {
    let mut w = world(&[with(tricks::ACID, bows()), foot()]);
    let me = spawn(&mut w, 0, MINE, 100, 80, SOUTH);
    let foe = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
    let mut most = 0;
    for _ in 0..400 {
        w.tick(&[]);
        most = most.max(view(&w, foe).acid);
    }
    assert_eq!(most, tricks::ACID_COATS);
    order(&mut w, 0, Command::RemoveRegiment { regiment: me });
    for _ in 0..u32::from(tricks::ACID_TICKS) + 60 {
        w.tick(&[]);
    }
    assert_eq!(view(&w, foe).acid, 0);
    // Ten points of defence are ten blows in a hundred: against a foe hit
    // 35 times in a hundred, two coats make it 55.
    let (mut sum, defence) = ([0u32; 2], DRILL_UNITS[0].melee_defence);
    for (k, less) in [0, 20].into_iter().enumerate() {
        let theirs = UnitStats {
            melee_defence: defence - less,
            ..foot()
        };
        sum[k] = harm(foot(), theirs, AHEAD, SOUTH, 600);
    }
    assert!(sum[1] > sum[0] * 13 / 10, "defence counts: {sum:?}");
}

#[test]
fn spores_spoil_an_aim() {
    // Two lines of archers: mine carry the spores or don't; what they
    // take back tells.
    let taken = |mine| {
        let mut w = world(&[with(mine, bows()), bows()]);
        let me = spawn(&mut w, 0, MINE, 100, 80, SOUTH);
        let foe = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
        let before = hp(&w, me);
        for _ in 0..600 {
            w.tick(&[]);
        }
        assert_eq!(view(&w, foe).spored, mine != 0);
        before - hp(&w, me)
    };
    about(taken(tricks::SPORES), taken(0), 85);
}

/// Morale points of a regiment of 60, standing still for `seconds` with a
/// foe that has `tricks` `gap` tiles off.
fn nerve(tricks: u32, gap: i32, seconds: u32) -> u8 {
    let theirs = UnitStats {
        morale: 60,
        ..foot()
    };
    let mut w = world(&[with(tricks, foot()), theirs]);
    let foe = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
    order(
        &mut w,
        1,
        Command::Hold {
            regiment: foe,
            on: true,
        },
    );
    spawn(&mut w, 0, MINE, 100, 100 - gap, SOUTH);
    for _ in 0..seconds * 20 {
        w.tick(&[]);
    }
    view(&w, foe).morale_points
}

#[test]
fn nobody_takes_heart_beside_a_horror() {
    // A point a second, and none of it back while the horror stands there.
    assert_eq!(nerve(tricks::TERROR, 9, 20), 40);
    assert_eq!(nerve(tricks::TERROR, 30, 20), 60);
    assert_eq!(nerve(0, 9, 20), 60);
}

/// Morale of a regiment ten seconds into a fight it can't lose, with or
/// without a horror near it.
fn fighting_nerve(horror: u32, off: i32) -> u8 {
    let theirs = UnitStats {
        morale: 100,
        ..foot()
    };
    let weak = UnitStats {
        melee_damage: 1,
        ..foot()
    };
    let mut w = world(&[weak, theirs, with(horror, foot())]);
    let me = spawn(&mut w, 0, 0, 100, 92, SOUTH);
    let foe = spawn(&mut w, 1, 1, 100, 100, NORTH);
    spawn(&mut w, 0, 2, 100 + off, 100, WEST);
    attack(&mut w, 0, me, foe);
    while !view(&w, foe).engaged {
        w.tick(&[]);
    }
    for _ in 0..200 {
        w.tick(&[]);
    }
    view(&w, foe).morale_points
}

#[test]
fn terror_and_dread_wear_at_a_fighting_regiment() {
    let calm = fighting_nerve(0, 11);
    let terror = fighting_nerve(tricks::TERROR, 11);
    let dread = fighting_nerve(tricks::DREAD_LIGHT, 11);
    // What it drains in ten seconds, and what the calm regiment steadied
    // in the seconds it lost nobody.
    assert!((11..=13).contains(&(calm - terror)), "{calm} {terror}");
    assert!((4..=6).contains(&(terror - dread)), "{terror} {dread}");
    // Out of its reach it is just another regiment.
    assert_eq!(fighting_nerve(tricks::TERROR, 30), fighting_nerve(0, 30));
}

#[test]
fn a_horror_that_charges_home_shakes_whom_it_hits() {
    let hit = |mine| {
        let monster = UnitStats {
            speed: Fx::from_int(5),
            ..with(mine, foot())
        };
        let theirs = UnitStats {
            morale: 100,
            ..foot()
        };
        let mut w = world(&[monster, theirs]);
        let me = spawn(&mut w, 0, MINE, 100, 70, SOUTH);
        let foe = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
        attack(&mut w, 0, me, foe);
        while view(&w, me).charge == 0 {
            w.tick(&[]);
        }
        view(&w, foe).morale_points
    };
    let (plain, terror) = (hit(0), hit(tricks::TERROR));
    assert!((10..=12).contains(&(plain - terror)), "{plain} {terror}");
}

#[test]
fn a_salvo_bursts_on_friend_and_foe_and_not_at_its_feet() {
    let hurt = |mine: u32, gap: i32| {
        let mut w = world(&[with(mine, bows()), foot()]);
        let me = spawn(&mut w, 0, MINE, 100, 100 - gap, SOUTH);
        let aimed = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
        let beside = spawn(&mut w, 1, THEIRS, 106, 100, NORTH);
        let friend = spawn(&mut w, 0, THEIRS, 94, 100, SOUTH);
        for h in [aimed, beside, friend] {
            let owner = view(&w, h).owner;
            order(
                &mut w,
                owner,
                Command::Hold {
                    regiment: h,
                    on: true,
                },
            );
        }
        order(
            &mut w,
            0,
            Command::Hold {
                regiment: me,
                on: true,
            },
        );
        let was = [aimed, beside, friend].map(|h| hp(&w, h));
        for _ in 0..200 {
            w.tick(&[]);
        }
        let now = [aimed, beside, friend].map(|h| hp(&w, h));
        [0, 1, 2].map(|k| was[k] - now[k])
    };
    let plain = hurt(0, 20);
    let salvo = hurt(tricks::SALVO, 20);
    assert!(plain[0] > 0 && salvo[0] > 0);
    // Arrows are aimed; the few points the friend loses are to the blows
    // of the regiment it stands against.
    assert_eq!(plain[1], 0);
    assert!(
        salvo[1] > 200 && salvo[2] > plain[2] + 200,
        "{plain:?} {salvo:?}"
    );
    // Too close to lay the rockets on; arrows have no such trouble.
    let near = hurt(tricks::SALVO, 8);
    assert!(near[0] < 100 && near[1] == 0 && near[2] < 100, "{near:?}");
    assert!(hurt(0, 8)[0] > 200);
}

#[test]
fn a_salvo_in_the_air_bursts_though_its_cart_is_gone() {
    let mut w = world(&[with(tricks::SALVO | tricks::ACID, bows()), foot()]);
    let me = spawn(&mut w, 0, MINE, 100, 80, SOUTH);
    let aimed = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
    let beside = spawn(&mut w, 1, THEIRS, 106, 100, NORTH);
    while w.volleys().next().is_none() {
        w.tick(&[]);
    }
    let was = [aimed, beside].map(|h| hp(&w, h));
    order(&mut w, 0, Command::RemoveRegiment { regiment: me });
    while w.volleys().next().is_some() {
        w.tick(&[]);
    }
    for (h, was) in [aimed, beside].into_iter().zip(was) {
        assert!(hp(&w, h) < was, "it came down on both");
        assert_eq!(view(&w, h).acid, 1);
    }
}

/// Every regiment beside the target feels the burst, not the first few.
#[test]
fn a_salvo_bursts_on_everyone_beside_its_target() {
    let small = UnitStats {
        models: 4,
        files: 2,
        morale: 0,
        hp_per_model: 1000,
        ..DRILL_UNITS[0]
    };
    let mut w = world(&[with(tricks::SALVO, bows()), small]);
    spawn(&mut w, 0, MINE, 100, 80, SOUTH);
    let at = [
        (100, 100),
        (97, 100),
        (103, 100),
        (100, 103),
        (97, 103),
        (103, 103),
    ];
    let crowd = at.map(|(x, y)| spawn(&mut w, 1, THEIRS, x, y, NORTH));
    let was = crowd.map(|h| hp(&w, h));
    while w.volleys().next().is_none() {
        w.tick(&[]);
    }
    for _ in 0..60 {
        w.tick(&[]);
    }
    for (h, was) in crowd.into_iter().zip(was) {
        assert!(hp(&w, h) < was, "{:?}", view(&w, h).position);
    }
}

#[test]
fn screaming_fire_shakes_whom_it_hurts() {
    let nerve = |mine| {
        let theirs = UnitStats {
            morale: 100,
            hp_per_model: 4000,
            ..foot()
        };
        let mut w = world(&[with(mine, bows()), theirs]);
        spawn(&mut w, 0, MINE, 100, 80, SOUTH);
        let foe = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
        for _ in 0..200 {
            w.tick(&[]);
        }
        view(&w, foe).morale_points
    };
    assert!(nerve(tricks::SCREAMING) + 10 < nerve(0));
}

#[test]
fn glass_bursts_as_it_dies() {
    let brittle = |mine| UnitStats {
        hp_per_model: 1,
        melee_attack: 0,
        ..with(mine, foot())
    };
    let killer = UnitStats {
        melee_attack: 100,
        ..foot()
    };
    let taken = |mine| {
        let mut w = world(&[brittle(mine), killer]);
        let me = spawn(&mut w, 0, MINE, 100, 92, SOUTH);
        let foe = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
        let before = hp(&w, foe);
        attack(&mut w, 1, foe, me);
        for _ in 0..1200 {
            w.tick(&[]);
            if w.regiments.get(me).is_none() {
                break;
            }
        }
        assert!(w.regiments.get(me).is_none(), "all of them fell");
        before - hp(&w, foe)
    };
    let models = u32::from(DRILL_UNITS[0].models);
    let (plain, glass) = (taken(0), taken(tricks::SHATTER));
    assert_eq!(glass - plain, models * tricks::SHATTER_HP);
}

#[test]
fn menders_heal_the_quiet_and_tuners_the_crystal() {
    // Shoot at a regiment, take the archers away, and see what comes back.
    let back = |healer: u32, hurt: u32| {
        let mut w = world(&[
            with(hurt, foot()),
            with(healer, foot()),
            UnitStats {
                missile_damage: 200,
                ..bows()
            },
        ]);
        let me = spawn(&mut w, 0, 0, 100, 100, NORTH);
        spawn(&mut w, 0, 1, 108, 100, NORTH);
        spawn(&mut w, 0, 1, 92, 100, NORTH);
        let bows = spawn(&mut w, 1, 2, 100, 80, SOUTH);
        for _ in 0..100 {
            w.tick(&[]);
        }
        order(&mut w, 1, Command::RemoveRegiment { regiment: bows });
        for _ in 0..60 {
            w.tick(&[]);
        }
        let was = hp(&w, me);
        for _ in 0..20 * 20 {
            w.tick(&[]);
        }
        // Back ranks first: one man carries the wound.
        hp(&w, me) - was
    };
    assert_eq!(back(0, 0), 0);
    // Two of them mend no faster than one: 1 every 5 s, 1 every 4 s.
    assert_eq!(back(tricks::MENDING, 0), 20 / tricks::MENDING_SECONDS);
    assert_eq!(back(tricks::TUNING, 0), 0, "only crystal");
    assert_eq!(
        back(tricks::TUNING, tricks::CRYSTAL),
        20 / tricks::TUNING_SECONDS
    );
}

/// The ticks in `ticks` of a fight on which the regiment with `mine` did
/// something by itself, and the fight at its end.
fn told(mine: UnitStats, theirs: UnitStats, ticks: u32) -> (Vec<(u32, Trick)>, World) {
    let mut w = world(&[mine, theirs]);
    let me = spawn(&mut w, 0, MINE, 100, 92, SOUTH);
    let foe = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
    attack(&mut w, 0, me, foe);
    let mut out = Vec::new();
    for t in 0..ticks {
        w.tick(&[]);
        out.extend(w.events().iter().filter_map(|e| match *e {
            Event::Tricked { regiment, trick } => {
                assert_eq!(regiment, me);
                Some((t, trick))
            }
            _ => None,
        }));
    }
    (out, w)
}

#[test]
fn samurai_shout_as_they_meet_and_not_again_for_a_while() {
    let theirs = UnitStats {
        morale: 100,
        ..foot()
    };
    let (told, _) = told(with(tricks::KIAI, foot()), theirs, 1400);
    let ticks: Vec<_> = told.iter().map(|&(t, _)| t).collect();
    assert_eq!(ticks.len(), 2, "{told:?}");
    assert!(told.iter().all(|&(_, k)| k == Trick::Kiai));
    assert_eq!(ticks[1] - ticks[0], u32::from(tricks::KIAI_TICKS));
}

#[test]
fn a_maw_swallows_men_but_no_monster() {
    let maw = with(tricks::DEVOUR, foot());
    let (swallowed, w) = told(maw, foot(), 500);
    assert_eq!(swallowed.len(), 2, "{swallowed:?}");
    let left = (w.regiments.iter()).find(|r| r.owner == 1).unwrap().models;
    assert_eq!(left, DRILL_UNITS[0].models - 2 * tricks::DEVOURED);
    let (none, _) = told(maw, with(tricks::MONSTER, foot()), 500);
    assert!(none.is_empty());
}

#[test]
fn a_swarm_feels_its_dead_less() {
    let nerve = |theirs| {
        let theirs = UnitStats {
            morale: 100,
            hp_per_model: 200,
            ..with(theirs, foot())
        };
        let mut w = world(&[bows(), theirs]);
        spawn(&mut w, 0, MINE, 100, 80, SOUTH);
        let foe = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
        order(
            &mut w,
            1,
            Command::Hold {
                regiment: foe,
                on: true,
            },
        );
        for _ in 0..200 {
            w.tick(&[]);
        }
        let v = view(&w, foe);
        assert_ne!(v.morale, MoraleState::Shattered);
        v.morale_points
    };
    let (plain, swarm) = (nerve(0), nerve(tricks::SWARM));
    let lost = |left: u8| u32::from(100 - left);
    assert!(lost(plain) > 15, "it was hurt: {plain}");
    assert!(lost(swarm) < lost(plain), "{swarm} against {plain}");
}

/// Runs `w` for `ticks`.
fn run(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        w.tick(&[]);
    }
}

#[test]
fn a_regiment_digs_in_where_it_stands_and_loses_it_by_going() {
    // The harm done to it by a foe that comes at it after `stood` ticks.
    let harm = |tricks: u32, stood: u32, marches: bool| {
        let mut w = world(&[with(0, foot()), with(tricks, foot())]);
        let foe = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
        run(&mut w, stood);
        if marches {
            let target = FxVec2::from_ints(100, 98);
            order(
                &mut w,
                1,
                Command::MoveTo {
                    regiment: foe,
                    target,
                    facing: Some(NORTH),
                    files: 0,
                    pace: Fx::ZERO,
                    brigade: 0,
                },
            );
        }
        let me = spawn(&mut w, 0, MINE, 100, 92, SOUTH);
        let before = hp(&w, foe);
        attack(&mut w, 0, me, foe);
        run(&mut w, 900);
        before - hp(&w, foe)
    };
    let stood = 5 * 20;
    let plain = harm(0, stood, false);
    let (hunkered, rooted) = (
        harm(tricks::HUNKER, stood, false),
        harm(tricks::ROOT, stood, false),
    );
    assert!(hunkered * 100 < plain * 85, "{hunkered} of {plain}");
    assert!(rooted < hunkered, "{rooted}, {hunkered}");
    // One that is marching as the foe comes has dug nothing.
    about(harm(tricks::HUNKER, stood, true), harm(0, stood, true), 100);
}

#[test]
fn rooted_shooters_reach_further() {
    let reach = bows().range.floor_int();
    let hurt =
        |tricks: u32, off: i32| harm(with(tricks, bows()), foot(), (100, 100 - off), SOUTH, 0);
    assert_eq!(hurt(tricks::ROOT, reach), 0);
    let shot = |tricks: u32| {
        let mut w = world(&[with(tricks, bows()), foot()]);
        spawn(&mut w, 0, MINE, 100, 100 - reach - 4, SOUTH);
        let foe = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
        let before = hp(&w, foe);
        run(&mut w, 400);
        before - hp(&w, foe)
    };
    assert_eq!(shot(0), 0);
    assert!(shot(tricks::ROOT) > 0);
}

#[test]
fn a_pulse_throws_the_line_back_but_not_the_heavy() {
    let thrown = |mass: gc_sim::Mass, friend_behind: bool| {
        let mut w = world(&[
            with(tricks::SONIC_PULSE, foot()),
            UnitStats { mass, ..foot() },
            UnitStats {
                mass: gc_sim::Mass::Heavy,
                ..foot()
            },
        ]);
        let me = spawn(&mut w, 0, MINE, 100, 88, SOUTH);
        let foe = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
        if friend_behind {
            let friend = spawn(&mut w, 1, 2, 100, 103, NORTH);
            let hold = Command::Hold {
                regiment: friend,
                on: true,
            };
            order(&mut w, 1, hold);
        }
        attack(&mut w, 0, me, foe);
        let (mut told, mut furthest, mut last) = (0, Fx::ZERO, view(&w, foe).position);
        for _ in 0..600 {
            w.tick(&[]);
            told += w
                .events()
                .iter()
                .filter(|e| {
                    matches!(
                        e,
                        Event::Tricked {
                            trick: Trick::SonicPulse,
                            ..
                        }
                    )
                })
                .count();
            let at = view(&w, foe).position;
            furthest = furthest.max((at - last).length());
            last = at;
        }
        // It is back at it after being thrown.
        assert!(view(&w, me).engaged || view(&w, foe).engaged);
        (told, furthest)
    };
    let (told, far) = thrown(gc_sim::Mass::Medium, false);
    assert!((1..=2).contains(&told), "{told}");
    assert!(far > Fx::from_int(2), "{far:?}");
    let (told, far) = thrown(gc_sim::Mass::Heavy, false);
    assert!(told >= 1 && far < Fx::ONE, "{told} {far:?}");
    // Nor onto the second line, which is too heavy to go.
    let (told, far) = thrown(gc_sim::Mass::Medium, true);
    assert!(told >= 1 && far < Fx::from_int(2), "{told} {far:?}");
}

#[test]
fn striders_leap_the_last_stretch_into_a_charge() {
    // The harm in the first moments of contact, and the tick it came.
    let hit = |tricks: u32, braced: bool, friend_between: bool| {
        let horse = UnitStats {
            tricks,
            hp_per_model: 1000,
            morale: 0,
            ..DRILL_UNITS[1]
        };
        let spears = UnitStats {
            reach: true,
            ..foot()
        };
        let mut w = world(&[horse, spears]);
        let me = spawn(&mut w, 0, MINE, 100, 90, SOUTH);
        let foe = spawn(&mut w, 1, THEIRS, 100, 100, NORTH);
        if friend_between {
            spawn(&mut w, 0, MINE, 100, 94, SOUTH);
        }
        if braced {
            order(
                &mut w,
                1,
                Command::Brace {
                    regiment: foe,
                    on: true,
                },
            );
        }
        let before = hp(&w, foe);
        attack(&mut w, 0, me, foe);
        let (mut leapt, mut met) = (None, None);
        for t in 0..200 {
            // (The order's own tick is the first.)
            if t > 0 {
                w.tick(&[]);
            }
            if (w.events().iter()).any(|e| {
                matches!(
                    e,
                    Event::Tricked {
                        trick: Trick::PhaseCharge,
                        ..
                    }
                )
            }) {
                leapt = Some(t);
            }
            if met.is_none() && view(&w, me).engaged {
                met = Some(t);
            }
        }
        (leapt, met.unwrap(), before - hp(&w, foe))
    };
    let (leapt, met, harm) = hit(tricks::PHASE_CHARGE, false, false);
    let (none, walked, plain) = hit(0, false, false);
    assert!(leapt.is_some() && none.is_none());
    assert!(met + 5 < walked, "{met}, {walked}");
    assert!(harm > plain, "{harm}, {plain}");
    assert!(hit(tricks::PHASE_CHARGE, true, false).0.is_none());
    // Not through a friend: only once it has walked past him.
    let (leapt, ..) = hit(tricks::PHASE_CHARGE, false, true);
    assert!(leapt.is_none_or(|t| t > 10), "{leapt:?}");
}
