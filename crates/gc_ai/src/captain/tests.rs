//! The Captain's own state, checked against small made-up fields.

use super::*;
use crate::army::{Placement, spawn_commands};
use crate::difficulty::Difficulty;
use gc_sim::scenario::DRILL_UNITS;
use gc_sim::{Capacities, MatchSetup, PlayerCommand, World};

const MAP: u32 = 256;

/// A flat field with one regiment of ours (party 0) and one of theirs
/// (party 1) standing where given, as party 0 sees it.
fn field(ours: Vec2, theirs: Vec2) -> Perception {
    let nav = vec![gc_sim::nav::OPEN; (MAP as usize * gc_sim::nav::CELLS_PER_TILE as usize).pow(2)];
    let mut world = World::new(&MatchSetup {
        seed: 1,
        capacities: Capacities { regiments: 8 },
        units: &DRILL_UNITS,
        map_tiles: MAP,
        nav: &nav,
        teams: &[],
        ground: gc_sim::Ground::FLAT,
        champions: false,
        sky: gc_sim::Sky::STILL,
        generals: false,
    });
    let at = |position: Vec2, facing: Vec2| Placement {
        unit: 0,
        position,
        facing,
    };
    let mut out: Vec<PlayerCommand> = Vec::new();
    spawn_commands(0, &[at(ours, Vec2::Y)], &mut out);
    spawn_commands(1, &[at(theirs, -Vec2::Y)], &mut out);
    world.tick(&out);
    let mut view = Perception::new();
    view.capture(&world);
    view
}

/// What a Captain thinks with, on `view`.
struct Mind {
    terrain: Terrain,
    knobs: Knobs,
    rng: Pcg32,
    journal: Journal,
    next_slip: u32,
}

impl Mind {
    fn new() -> Mind {
        Mind {
            terrain: Terrain::open(MAP),
            knobs: Difficulty::General.knobs(),
            rng: Pcg32::new(1, 1),
            journal: Journal::new(),
            next_slip: 0,
        }
    }

    fn ctx<'a>(&'a mut self, view: &'a Perception) -> Ctx<'a> {
        Ctx {
            view,
            terrain: &self.terrain,
            party: 0,
            knobs: &self.knobs,
            persona: &crate::personality::all()[0],
            rng: &mut self.rng,
            journal: &mut self.journal,
            next_slip: &mut self.next_slip,
            crests: &[],
            low_ground: None,
        }
    }
}

fn sides(view: &Perception) -> (Vec<&Seen>, Vec<&Seen>) {
    let ours = view.regiments.iter().filter(|r| r.owner == 0).collect();
    let theirs = view.regiments.iter().filter(|r| r.owner == 1).collect();
    (ours, theirs)
}

#[test]
fn an_army_sent_to_attack_still_crosses_when_its_ford_is_called_off() {
    // The enemy stands right where the ford comes out: it is watched.
    let exit = Vec2::new(128.0, 100.0);
    let mut view = field(Vec2::new(128.0, 160.0), exit);
    view.tick = 60 * TICKS_PER_SECOND;
    let mut mind = Mind::new();
    for pressing in [false, true] {
        // It chose that ford itself, then (or not) was sent to attack.
        let mut c = Captain::new();
        c.started = true;
        c.posture = Posture::Advance;
        c.forward = -Vec2::Y;
        c.anchor = Vec2::new(128.0, 160.0);
        c.river = Some(ground::Crossing {
            near: 10.0,
            far: 20.0,
        });
        c.crossing = true;
        c.bridgehead = Some((exit - Vec2::Y * 5.0, exit));
        c.press(pressing);
        // Nobody is in the water or across yet.
        let (_, fighting) = sides(&view);
        c.hold_bridgehead(&mut mind.ctx(&view), &[], &fighting);
        assert_eq!(c.bridgehead, None);
        // Only one that chose to cross goes back to waiting; one sent to
        // attack must not halt at the bank for good.
        assert_eq!(c.crossing, pressing, "pressing {pressing}");
        let note = &mind.journal.latest().unwrap().text;
        assert_eq!(note.ends_with("pressing on"), pressing, "{note}");
        // After its moment's hold, one sent to attack goes on.
        let mut later = view.clone();
        later.tick += POSTURE_TICKS + 1;
        let (ours, fighting) = sides(&later);
        c.choose_posture(&mut mind.ctx(&later), &ours, &fighting);
        let advancing = c.posture == Posture::Advance;
        assert_eq!(advancing, pressing, "pressing {pressing}: {:?}", c.posture);
    }
}

#[test]
fn pressing_on_or_stopping_drops_the_wait_behind_the_water() {
    let mut c = Captain::new();
    c.baiting = true;
    c.press(true);
    assert!(!c.baiting, "no standing back to tempt them while attacking");
    c.press(false);
    assert!(!c.crossing, "still crossing with no ford to go for");
}

/// Two hundred seconds of standing with the enemy where `view` has it and
/// nobody coming on: whether it went over the water, and when.
fn wait_by_the_river(view: &Perception, near: f32, margin: f32) -> Option<u32> {
    let mut mind = Mind::new();
    let mut c = Captain::new();
    c.started = true;
    c.posture = Posture::Hold;
    c.river = Some(ground::Crossing {
        near,
        far: near + 10.0,
    });
    c.estimate = Some(Estimate {
        margin,
        ours_break: 0.0,
        theirs_break: 0.0,
        ours_lost: 0.0,
        theirs_lost: 0.0,
    });
    let mut view = view.clone();
    (0..200).find(|s| {
        view.tick = s * TICKS_PER_SECOND;
        let (ours, theirs) = sides(&view);
        c.choose_posture(&mut mind.ctx(&view), &ours, &theirs);
        c.crossing
    })
}

#[test]
fn two_armies_watching_each_other_over_a_river_dont_wait_for_ever() {
    // The enemy stands at the only way over: every ford is watched.
    let view = field(Vec2::new(128.0, 160.0), Vec2::new(128.0, 100.0));
    let even = wait_by_the_river(&view, 10.0, 0.0).expect("it goes over in the end");
    let weaker = wait_by_the_river(&view, 10.0, -0.1).expect("so does the weaker");
    // After giving them a fair time to come; the weaker waits longer.
    assert!(even >= site::RIVER_TIRED as u32, "{even} s");
    assert!(weaker > even, "{weaker} s against {even} s");
}

#[test]
fn an_army_expecting_to_lose_goes_to_fetch_them_over_the_river() {
    let view = field(Vec2::new(128.0, 160.0), Vec2::new(128.0, 100.0));
    assert!(wait_by_the_river(&view, 10.0, 2.0 * LOSING).is_some());
}

#[test]
fn a_far_river_is_marched_up_to_and_then_waited_at() {
    // The water is 100 tiles ahead: too far to be a bank to hold.
    let enemy = Vec2::new(128.0, 90.0);
    let far = field(Vec2::new(128.0, 230.0), enemy);
    let mut mind = Mind::new();
    mind.terrain = river_across();
    let mut c = Captain::new();
    c.started = true;
    c.line_width = 20.0;
    c.enemy_at = enemy;
    let mut look = |c: &mut Captain, view: &Perception| {
        c.next_ground = 0;
        let (ours, theirs) = sides(view);
        c.choose_ground(&mut mind.ctx(view), &ours, &theirs);
        c.river.is_some()
    };
    c.posture = Posture::Hold;
    c.anchor = Vec2::new(128.0, 230.0);
    assert!(!look(&mut c, &far));
    // On the march its place is by the enemy, over the water already; it
    // sees the river when the men come up to it.
    c.posture = Posture::Advance;
    c.anchor = Vec2::new(128.0, 95.0);
    assert!(!look(&mut c, &far));
    let near = field(Vec2::new(128.0, 160.0), enemy);
    assert!(look(&mut c, &near), "it walks into the river");
    assert_eq!(c.posture, Posture::Hold);
    assert!(c.anchor.distance(Vec2::new(128.0, 160.0)) < 5.0);
    // Once over a river it chose to cross, it waits at the next one.
    c.crossing = true;
    c.posture = Posture::Advance;
    let over = field(Vec2::new(128.0, 105.0), enemy);
    look(&mut c, &over);
    assert!(!c.crossing);
}

#[test]
fn a_whole_army_that_vanished_is_looked_for_in_the_end() {
    let spot = Vec2::new(128.0, 100.0);
    let mut view = field(Vec2::new(128.0, 160.0), spot);
    let foe = sides(&view).1[0].handle;
    view.lose_sight(foe);
    let mut mind = Mind::new();
    let mut c = Captain::new();
    let mut looks = |view: &Perception| {
        let (ours, _) = sides(view);
        let looking = c.search_for(&mut mind.ctx(view), &ours, ours[0].pos);
        looking.map(|(at, _)| at)
    };
    // As strong as we are, it may be lying in wait for us: not at once.
    let start = view.tick;
    assert_eq!(looks(&view), None);
    view.tick = start + 60 * TICKS_PER_SECOND;
    assert_eq!(looks(&view), None);
    // But nobody else will end the battle.
    view.tick = start + 200 * TICKS_PER_SECOND;
    assert_eq!(looks(&view), Some(spot));
}

/// Open ground two tiles high with a river across the whole field, from
/// 110 to 130 tiles down it, wadeable everywhere.
fn river_across() -> Terrain {
    let n = MAP as usize;
    let heights = (0..n * n)
        .map(|t| {
            if (110..130).contains(&(t / n)) {
                0.0
            } else {
                2.0
            }
        })
        .collect();
    Terrain::open(MAP).with_heights(heights, 1.0)
}

#[test]
fn stopping_on_the_way_to_a_ford_of_its_own_gives_it_up_unless_in_the_water() {
    // It chose a ford and was then sent to attack; the attack ends. On the
    // near bank it gives the ford up and waits again, rather than wading
    // on towards the enemy it was pulled away from; already in the water
    // it goes on to the far bank rather than halting in the river. Either
    // way it never waits with a ford still calling it forward.
    let exit = Vec2::new(128.0, 109.0);
    let to = exit - Vec2::Y * 5.0;
    for (at, in_water) in [(160.0, false), (120.0, true)] {
        let view = field(Vec2::new(128.0, at), Vec2::new(40.0, 40.0));
        let (ours, _) = sides(&view);
        let mut mind = Mind::new();
        mind.terrain = river_across();
        let mut c = Captain::new();
        c.started = true;
        c.posture = Posture::Advance;
        c.crossing = true;
        c.bridgehead = Some((to, exit));
        c.press(true);
        c.press(false);
        c.called_back(&mut mind.ctx(&view), &ours);
        assert_eq!(c.crossing, in_water, "at {at}");
        assert_eq!(c.bridgehead.is_some(), in_water, "at {at}");
        if !in_water {
            assert_eq!(c.posture, Posture::Hold);
            assert!(c.waiting_behind_water() || c.river.is_none());
        }
    }
}

#[test]
fn no_bridgehead_by_a_ford_the_water_is_shutting() {
    // Nobody is watching where the ford comes out, straight ahead.
    let view = field(Vec2::new(128.0, 160.0), Vec2::new(40.0, 40.0));
    let (ours, fighting) = sides(&view);
    let mut mind = Mind::new();
    for (shut_x, chosen) in [(None, true), (Some(175), true), (Some(148), false)] {
        let mut c = Captain::new();
        c.started = true;
        c.forward = -Vec2::Y;
        c.anchor = Vec2::new(128.0, 160.0);
        c.river = Some(ground::Crossing {
            near: 30.0,
            far: 50.0,
        });
        mind.terrain = river_across().with_shut(shut_x.map(|x| (x, 109)).into_iter().collect());
        let b = c.bridgehead_at(&mind.ctx(&view), &ours, &fighting);
        assert_eq!(b.is_some(), chosen, "shut at {shut_x:?}: {b:?}");
        // One it picks is not called off as soon as it is chosen.
        if let Some(b) = b {
            c.bridgehead = Some(b);
            c.crossing = true;
            c.hold_bridgehead(&mut mind.ctx(&view), &ours, &fighting);
            assert!(c.bridgehead.is_some(), "shut at {shut_x:?}");
        }
    }
}

#[test]
fn turning_to_face_a_new_way_forgets_the_covered_end() {
    // The enemy is off to the east; the line faced south.
    let view = field(Vec2::new(100.0, 128.0), Vec2::new(180.0, 128.0));
    let (ours, fighting) = sides(&view);
    let mut mind = Mind::new();
    let mut c = Captain::new();
    c.started = true;
    c.posture = Posture::Hold;
    c.forward = Vec2::Y;
    c.covered = 1.0;
    c.relayout = false;
    c.update_frame(&mut mind.ctx(&view), &ours, &fighting);
    assert!(c.forward.x > 0.9, "it turned: {}", c.forward);
    assert_eq!(c.covered, 0.0);
}

#[test]
fn going_over_to_a_bridgehead_forgets_the_covered_end() {
    // Nobody is watching where the ford comes out.
    let view = field(Vec2::new(128.0, 160.0), Vec2::new(40.0, 40.0));
    let mut mind = Mind::new();
    // A river across the field, from 110 to 130 tiles down it.
    let n = MAP as usize;
    let heights = (0..n * n)
        .map(|t| {
            if (110..130).contains(&(t / n)) {
                0.0
            } else {
                2.0
            }
        })
        .collect();
    mind.terrain = Terrain::open(MAP).with_heights(heights, 1.0);
    let mut c = Captain::new();
    c.started = true;
    c.posture = Posture::Advance;
    c.crossing = true;
    c.bridgehead = Some((Vec2::new(200.0, 100.0), Vec2::new(200.0, 105.0)));
    c.covered = 1.0;
    c.relayout = false;
    let (ours, fighting) = sides(&view);
    c.hold_bridgehead(&mut mind.ctx(&view), &ours, &fighting);
    assert_eq!(c.anchor, Vec2::new(200.0, 100.0), "not going over");
    assert_eq!(c.covered, 0.0);
    assert!(c.relayout);
}

#[test]
fn a_bridgehead_nobody_comes_to_is_given_up_in_the_end() {
    // The army never comes together there, and the enemy never comes on.
    let mut view = field(Vec2::new(128.0, 160.0), Vec2::new(40.0, 40.0));
    let mut mind = Mind::new();
    let n = MAP as usize;
    let heights = (0..n * n)
        .map(|t| {
            if (110..130).contains(&(t / n)) {
                0.0
            } else {
                2.0
            }
        })
        .collect();
    mind.terrain = Terrain::open(MAP).with_heights(heights, 1.0);
    for pressing in [false, true] {
        let mut c = Captain::new();
        c.started = true;
        c.posture = Posture::Advance;
        c.crossing = true;
        c.pressing = pressing;
        c.bridgehead = Some((Vec2::new(200.0, 100.0), Vec2::new(200.0, 105.0)));
        let mut held = 0;
        while c.bridgehead.is_some() && held < 300 {
            held += 1;
            view.tick = held * TICKS_PER_SECOND;
            let (ours, fighting) = sides(&view);
            c.hold_bridgehead(&mut mind.ctx(&view), &ours, &fighting);
        }
        assert!((60..=110).contains(&held), "held it for {held} s");
        // It goes on over the water, and looks for no other ford yet.
        assert!(c.crossing && !c.fetching);
        assert!(c.no_ford_until > view.tick);
    }
    // Slow troops still on their way there are not waiting.
    let mut c = Captain::new();
    c.started = true;
    c.crossing = true;
    let b = Vec2::new(250.0, 100.0);
    c.bridgehead = Some((b, b + Vec2::Y * 5.0));
    let steps = 130;
    for s in 1..=steps {
        view.tick += TICKS_PER_SECOND;
        for r in view.regiments.iter_mut().filter(|r| r.owner == 0) {
            r.pos = Vec2::new(250.0 - (steps - s) as f32, 160.0);
        }
        let (ours, fighting) = sides(&view);
        c.hold_bridgehead(&mut mind.ctx(&view), &ours, &fighting);
        assert!(c.bridgehead.is_some(), "given up on the way, after {s} s");
    }
}

#[test]
fn falling_back_forgets_the_covered_end() {
    let mut view = field(Vec2::new(128.0, 160.0), Vec2::new(128.0, 80.0));
    // Long enough into the battle that it may fall back at once.
    view.tick = 60 * TICKS_PER_SECOND;
    let (ours, fighting) = sides(&view);
    let mut mind = Mind::new();
    let mut c = Captain::new();
    c.started = true;
    c.posture = Posture::Hold;
    c.forward = -Vec2::Y;
    c.anchor = Vec2::new(128.0, 160.0);
    c.covered = -1.0;
    c.relayout = false;
    // Keeping out of others' way: it steps back now.
    c.shy = Some(Vec2::Y);
    c.choose_posture(&mut mind.ctx(&view), &ours, &fighting);
    assert_eq!(c.posture, Posture::Withdraw);
    assert_eq!(c.covered, 0.0);
    assert!(c.relayout);
}

#[test]
fn one_standing_to_the_last_never_falls_back() {
    // Losing badly, with the enemy well off: it would step back for better
    // odds, as it does without the order.
    for to_the_last in [false, true] {
        let mut view = field(Vec2::new(128.0, 160.0), Vec2::new(128.0, 80.0));
        view.tick = 60 * TICKS_PER_SECOND;
        let mut mind = Mind::new();
        let mut c = Captain::new();
        c.started = true;
        c.posture = Posture::Hold;
        c.forward = -Vec2::Y;
        c.anchor = Vec2::new(128.0, 160.0);
        c.estimate = Some(Estimate {
            margin: -1.0,
            ours_break: 1.0,
            theirs_break: 60.0,
            ours_lost: 1.0,
            theirs_lost: 0.0,
        });
        if to_the_last {
            c.stand_to_the_last();
        }
        for _ in 0..3 {
            view.tick += WITHDRAW_AFTER_TICKS;
            let (ours, fighting) = sides(&view);
            c.choose_posture(&mut mind.ctx(&view), &ours, &fighting);
            if !to_the_last && c.posture == Posture::Withdraw {
                break;
            }
        }
        assert_eq!(c.posture == Posture::Withdraw, !to_the_last);
        // Told so halfway back, it turns and stands.
        c.stand_to_the_last();
        assert_ne!(c.posture, Posture::Withdraw);
    }
}

#[test]
fn the_line_does_not_stand_below_an_enemys_loaded_dam() {
    let line = Vec2::new(128.0, 160.0);
    let mut view = field(line, Vec2::new(128.0, 80.0));
    view.tick = 60 * TICKS_PER_SECOND;
    let (ours, fighting) = sides(&view);
    let low = |p: Vec2| p.distance(line) < 6.0;
    for threatened in [false, true] {
        let mut mind = Mind::new();
        let mut c = Captain::new();
        c.started = true;
        c.posture = Posture::Hold;
        c.forward = -Vec2::Y;
        c.anchor = line;
        c.enemy_at = Vec2::new(128.0, 80.0);
        c.line_width = 12.0;
        c.line_depth = 4.0;
        let mut ctx = mind.ctx(&view);
        ctx.low_ground = threatened.then_some(&low);
        c.choose_ground(&mut ctx, &ours, &fighting);
        assert_eq!(low(c.anchor), !threatened, "{}", c.anchor);
    }
}

#[test]
fn a_line_halfway_over_a_river_never_halts_in_it() {
    let mut view = field(Vec2::new(128.0, 120.0), Vec2::new(128.0, 70.0));
    view.tick = 60 * TICKS_PER_SECOND;
    let (ours, theirs) = sides(&view);
    let mut mind = Mind::new();
    mind.terrain = river_across();
    let mut c = Captain::new();
    c.started = true;
    c.posture = Posture::Hold;
    c.river = Some(ground::Crossing {
        near: 0.0,
        far: 10.0,
    });
    // The attack that sent it over is called off while it wades.
    c.press(true);
    c.press(false);
    c.called_back(&mut mind.ctx(&view), &ours);
    assert!(c.crossing);
    // Nor does expecting to lose stop it.
    c.estimate = Some(Estimate {
        margin: 2.0 * LOSING,
        ours_break: 0.0,
        theirs_break: 0.0,
        ours_lost: 0.0,
        theirs_lost: 0.0,
    });
    c.choose_posture(&mut mind.ctx(&view), &ours, &theirs);
    assert_eq!(c.posture, Posture::Advance);
}

#[test]
fn rain_that_never_lets_up_doesnt_hold_it_for_ever() {
    // One flood after another: always a crest on the ford.
    let mut c = Captain::new();
    let holds: Vec<bool> = (0..200)
        .map(|s| c.hold_for_crest(s * TICKS_PER_SECOND) == site::CrestWait::Hold)
        .collect();
    let gave_up = holds.iter().position(|&h| !h).expect("it stops waiting");
    // Longer than one crest takes, and once tired of them it stays so.
    assert!((60..150).contains(&gave_up), "{gave_up} s");
    assert!(holds[gave_up..].iter().all(|h| !h));
}
