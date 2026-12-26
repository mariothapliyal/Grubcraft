use super::*;
use gc_fixed::Fx;
use gc_sim::combat::{Blow, Outcome};
use gc_sim::{Challenge, Mass};

use crate::models::down_depth;
use crate::puppets::fallen::{
    Corpse, FLIGHT_SECONDS, HERO_BRANDISH, Hit, RECOIL, RECOIL_SECONDS, THROW, THROW_TURN,
};
use crate::puppets::kills::{
    CHEER_SECONDS, CROWD, DUEL_KEEP, DUEL_RATE, DUEL_REACH, DUEL_REGIMENT_RANGE, FALL_GLANCE_DOWN,
    FALL_GLANCE_REACH, HEAD_FLINCH_ENDS, HEAD_FLINCH_PEAK, HEAD_FLINCH_STAGGER, HELD, HERO_REACH,
    KILL_HOLD, KillTiming,
};

fn slot(x: f32, lift: f32) -> WallSlot {
    WallSlot {
        centre: Vec2::new(x, 5.5),
        lift,
        half: Vec2::ZERO,
    }
}

/// On a bridge that bends, a deep column's ranks keep to its middle.
#[test]
fn a_column_bends_with_its_bridge() {
    let line: Vec<Vec2> = (0..=20)
        .map(|k| Vec2::from_angle(k as f32 * 0.08) * 12.0)
        .collect();
    let dir = (line[11] - line[9]).normalize();
    for facing in [dir, -dir] {
        let bend = Bend::of(&line, line[10], facing).expect("along the bridge");
        for back in [-5.0, -2.0, 0.0, 2.0, 5.0] {
            let square = line[10] - facing * back;
            let man = bend.put(square, Vec2::new(0.0, back));
            assert!((man.length() - 12.0).abs() < 0.2, "{back}: {man}");
            assert!((man.distance(line[10]) - f32::abs(back)).abs() < 0.3);
        }
        // The man on the right of the front rank stays there.
        let right = Vec2::new(-facing.y, facing.x);
        let man = bend.put(line[10] + right, Vec2::new(1.0, 0.0));
        assert!(man.distance(line[10] + right) < 0.1);
    }
    // Facing across it, the block stays square.
    assert!(Bend::of(&line, line[10], Vec2::new(-dir.y, dir.x)).is_none());
}

#[test]
fn soldiers_stand_one_to_a_wall_tile_when_there_are_tiles_enough() {
    let slots = [slot(1.5, 2.0), slot(2.5, 2.0), slot(3.5, 2.5)];
    for k in 0..3 {
        let (at, lift) = wall_stand(&slots, k, 3, Vec2::X);
        assert_eq!(at, slots[k].centre);
        assert_eq!(lift, slots[k].lift);
    }
}

#[test]
fn men_sharing_a_wall_tile_spread_along_it() {
    // Five men on two tiles: tile 0 holds soldiers 0, 2 and 4, tile 1
    // holds 1 and 3.
    let slots = [slot(1.5, 2.0), slot(2.5, 2.0)];
    let stand = |k| wall_stand(&slots, k, 5, Vec2::X).0;
    let (a, b, c) = (stand(0), stand(2), stand(4));
    assert!(a.x < b.x && b.x < c.x);
    assert!((b.x - 1.5).abs() < 1e-5, "the middle man is on the centre");
    assert!(c.x - a.x < 1.0, "all within the tile");
    assert!((stand(1).x + stand(3).x - 5.0).abs() < 1e-5);
    assert!(stand(1).x < stand(3).x);
}

#[test]
fn men_on_a_gatehouse_spread_along_its_length_at_the_deck() {
    // Three tiles long, running along y.
    let house = WallSlot {
        centre: Vec2::new(10.5, 21.5),
        lift: 2.0,
        half: Vec2::new(0.0, 1.5),
    };
    let stand = |k, models| wall_stand(&[house], k, models, Vec2::X);
    let three: Vec<_> = (0..3).map(|k| stand(k, 3)).collect();
    for (at, lift) in &three {
        assert_eq!((at.x, *lift), (10.5, 2.0));
    }
    // One to a tile, the middle man on the centre.
    let ys: Vec<f32> = three.iter().map(|(at, _)| at.y).collect();
    assert!(ys[0] < ys[1] && ys[1] < ys[2]);
    assert!((ys[1] - 21.5).abs() < 1e-5);
    assert!(ys[2] - ys[0] > 1.5, "{ys:?}");
    // However many, all stay on the gatehouse in ranks of three, and
    // no two share a spot.
    let mut seen: Vec<Vec2> = Vec::new();
    for k in 0..24 {
        let (at, _) = stand(k, 24);
        assert!(
            (20.0..=23.0).contains(&at.y) && (10.0..=11.0).contains(&at.x),
            "{at}"
        );
        assert!((at.y - 20.5 - (k % 3) as f32).abs() < 1e-5, "{at}");
        assert!(seen.iter().all(|p| p.distance(at) > 1e-3));
        seen.push(at);
    }
    // A tile of wall beside it still spreads across the way given.
    let tile = slot(11.5, 2.0);
    assert!((wall_stand(&[tile], 0, 2, Vec2::X).0.x - 11.5).abs() > 0.1);
}

#[test]
fn a_regiment_on_a_wall_climbs_to_its_top_and_comes_down() {
    let mut p = Puppets::new(4, 16);
    let b = block(1, Vec2::new(10.0, 10.0), Vec2::NEG_Y, false);
    let slots = [slot(10.5, 2.0), slot(11.5, 2.0)];
    let mut last = Vec::new();
    p.stand_on_wall(b.handle, slots.into_iter());
    assert!(p.on_wall(b.handle) && p.wall_top(b.handle) == 2.0);
    for _ in 0..300 {
        last.clear();
        p.update(&b, 0, 0.016, |s| last.push(s));
    }
    for (k, s) in last.iter().enumerate() {
        assert!((s.lift - 2.0).abs() < 1e-3, "{}", s.lift);
        assert!(s.pos.distance(slots[k % 2].centre) < 0.5, "{k}: {}", s.pos);
    }
    // Down again: the men leave the wall.
    p.stand_on_wall(b.handle, std::iter::empty());
    assert!(!p.on_wall(b.handle) && p.wall_top(b.handle) == 0.0);
    p.stand_on_ladder(b.handle, 1.5);
    assert!(p.on_ladder(b.handle) && p.wall_top(b.handle) == 1.5);
    p.stand_on_wall(b.handle, std::iter::empty());
    assert!(!p.on_ladder(b.handle));
    for _ in 0..600 {
        last.clear();
        p.update(&b, 0, 0.016, |s| last.push(s));
    }
    assert!(last.iter().all(|s| s.lift.abs() < 1e-3));
}

#[test]
fn slots_match_the_simulation() {
    let fs = Fx::from_ratio(3, 4);
    let rs = Fx::from_ratio(17, 20);
    for (files, models) in [(8, 24), (6, 12), (7, 20), (24, 24), (5, 1)] {
        for k in 0..models {
            let a = gc_sim::formation::slot_offset(k, files, models, fs, rs);
            let b = slot_offset(k, files.min(models), models, 0.75, 0.85);
            let a = Vec2::new(a.x.raw() as f32, a.y.raw() as f32) / 65536.0;
            assert!(
                a.distance(b) < 1e-3,
                "{files}x{models} slot {k}: {a} vs {b}"
            );
        }
    }
}

#[test]
fn soldiers_settle_into_their_slots() {
    let mut p = Puppets::new(4, 16);
    let mut block = Block {
        handle: RegimentHandle {
            index: 2,
            generation: 0,
        },
        unit: 0,
        centre: Vec2::new(10.0, 10.0),
        facing: Vec2::NEG_Y,
        files: 4,
        models: 8,
        file_spacing: 1.0,
        rank_spacing: 1.0,
        speed: 3.0,
        engaged: false,
        routing: false,
        running: false,
        disorder: 0.0,
        wooded: 0.0,
        charge: 0,
        ploughed: 0.0,
        ploughed_by: None,
        general: None,
        fighter: Fighter::default(),
        stance: Stance::None,
    };
    let mut first = Vec::new();
    p.update(&block, 0, 0.016, |s| first.push(s.pos));
    // The block jumps 5 tiles north; soldiers follow and settle.
    block.centre.y -= 5.0;
    let mut last = Vec::new();
    for _ in 0..300 {
        last.clear();
        p.update(&block, 0, 0.016, |s| last.push(s));
    }
    for (a, b) in first.iter().zip(&last) {
        let moved = *a - b.pos;
        // Settled, give or take the sway at rest.
        assert!(
            (moved - Vec2::new(0.0, 5.0)).length() < 0.05 + 3.0 * SWAY,
            "{moved}"
        );
        assert!(b.facing.angle_to(Vec2::NEG_Y).abs() <= GLANCE + 1e-3);
    }
}

#[test]
fn a_disordered_block_loses_its_ranks() {
    // How far, on average, soldiers stand from their exact slots after
    // settling, and how far they look away from the regiment's facing.
    let scatter = |disorder: f32| -> (f32, f32) {
        let mut p = Puppets::new(4, 16);
        let b = Block {
            disorder,
            ..block(1, Vec2::new(10.0, 10.0), Vec2::NEG_Y, false)
        };
        let mut off = (0.0, 0.0);
        for step in 0..400 {
            let mut k = 0;
            p.update(&b, 0, 0.016, |s| {
                if step >= 200 {
                    // Facing north: right is +x and back is +y.
                    let slot = b.centre + slot_offset(k, 4, 8, 1.0, 1.0);
                    off.0 += s.pos.distance(slot);
                    off.1 += s.facing.angle_to(Vec2::NEG_Y).abs();
                }
                k += 1;
            });
        }
        (off.0 / 1600.0, off.1 / 1600.0)
    };
    let (calm_off, calm_look) = scatter(0.0);
    let (mess_off, mess_look) = scatter(1.0);
    assert!(
        mess_off > calm_off + 0.15,
        "{mess_off} vs {calm_off} tiles off"
    );
    assert!(
        mess_look > calm_look + 0.2,
        "{mess_look} vs {calm_look} radians"
    );
}

#[test]
fn a_block_facing_about_turns_its_men_where_they_stand() {
    let mut p = Puppets::new(4, 16);
    let mut b = block(1, Vec2::new(10.0, 10.0), Vec2::NEG_Y, false);
    let settle = |p: &mut Puppets, b: &Block| {
        let mut at = Vec::new();
        for _ in 0..200 {
            at.clear();
            p.update(b, 0, 0.016, |s| at.push((s.pos, s.facing)));
        }
        at
    };
    p.faced_about(b.handle, 0);
    let before = settle(&mut p, &b);
    // It faces about: every man's place turns round with the block.
    b.facing = Vec2::Y;
    p.faced_about(b.handle, 1);
    let mut first = Vec::new();
    p.update(&b, 0, 0.016, |s| first.push(s.pos));
    let n = before.len();
    for k in 0..n {
        // The man now in place k is the one who was in place n-1-k, and
        // he hasn't had to walk across the block to get there.
        assert!(
            first[k].distance(before[n - 1 - k].0) < 0.1,
            "man {k} jumped: {:?} vs {:?}",
            first[k],
            before[n - 1 - k].0
        );
    }
    let after = settle(&mut p, &b);
    for k in 0..n {
        assert!(
            after[k].0.distance(before[n - 1 - k].0) < 0.5,
            "man {k} moved"
        );
        assert!(
            after[k].1.dot(Vec2::Y) > 0.9,
            "man {k} faces {:?}",
            after[k].1
        );
    }
}

fn block(index: u32, centre: Vec2, facing: Vec2, engaged: bool) -> Block {
    Block {
        handle: RegimentHandle {
            index,
            generation: 0,
        },
        unit: 0,
        centre,
        facing,
        files: 4,
        models: 8,
        file_spacing: 1.0,
        rank_spacing: 1.0,
        speed: 3.0,
        engaged,
        routing: false,
        running: false,
        disorder: 0.0,
        wooded: 0.0,
        charge: 0,
        ploughed: 0.0,
        ploughed_by: None,
        general: None,
        fighter: Fighter::default(),
        stance: Stance::None,
    }
}

/// A column that turns off the bank onto a bridge: those behind follow
/// it over the deck, and none cuts the corner over the water.
#[test]
fn men_catching_up_go_by_the_deck_not_over_the_water() {
    // A river from x = 10 to 20, a deck over it from y = 4 to 8.
    let ground = |p: Vec2| !(10.0..20.0).contains(&p.x) || (4.0..8.0).contains(&p.y);
    let mut p = Puppets::new(1, 0);
    // Along the bank from the south to the deck, and over.
    let way = |walked: f32| match walked - 10.0 {
        up if up < 0.0 => (Vec2::new(8.0, 6.0 - up), Vec2::NEG_Y),
        over => (Vec2::new(8.0 + over, 6.0), Vec2::X),
    };
    let mut last = Vec::new();
    let (dt, frames) = (1.0 / 60.0, 660);
    for f in 0..frames {
        let (at, facing) = way((3.0 * dt * f as f32).min(30.0));
        let mut b = block(0, at, facing, false);
        (b.files, b.models) = (2, 16);
        last.clear();
        p.advance(dt);
        p.update_on(&b, 0, dt, ground, Stand::ground, |s, _| last.push(s.pos));
        for m in &last {
            let shore = [Vec2::ZERO, Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y];
            assert!(
                shore.iter().any(|&d| ground(*m + d * 0.25)),
                "a man over the water at {m}, frame {f}"
            );
        }
    }
    // And everyone got over.
    assert!(last.iter().all(|m| m.x > 19.0), "{last:?}");
}

/// Whoever comes up last reaches his place though the regiment stops
/// just off the bridge, where the way to it from behind is over water;
/// and when there is no way at all he comes straight.
#[test]
fn nobody_is_left_behind_by_a_regiment_that_stands() {
    let deck = |p: Vec2| !(10.0..20.0).contains(&p.x) || (4.0..8.0).contains(&p.y);
    let none = |p: Vec2| !(10.0..20.0).contains(&p.x);
    let settled = |jump: Vec2, march: f32, ground: &dyn Fn(Vec2) -> bool| {
        let mut p = Puppets::new(1, 0);
        let dt = 1.0 / 60.0;
        let mut last = Vec::new();
        for f in 0..1200 {
            let walked = (3.0 * dt * f as f32).min(march);
            let jumped = if f > 30 { jump } else { Vec2::ZERO };
            let mut b = block(0, Vec2::new(8.0 + walked, 6.0) + jumped, Vec2::X, false);
            (b.files, b.models) = (8, 16);
            last.clear();
            p.advance(dt);
            p.update_on(&b, 0, dt, ground, Stand::ground, |s, _| {
                last.push((s.pos, b.centre));
            });
        }
        last
    };
    for (jump, march, ground) in [
        (Vec2::ZERO, 12.6, &deck as &dyn Fn(Vec2) -> bool),
        // Carried over by a power, with no bridge.
        (Vec2::new(14.0, 0.0), 0.0, &none),
        (Vec2::new(30.0, 0.0), 0.0, &none),
    ] {
        let men = settled(jump, march, ground);
        for (man, centre) in men {
            let off = (man - centre).abs();
            assert!(off.x < 1.5 && off.y < 4.5, "{man} of the block at {centre}");
        }
    }
}

/// The men of `block` as an update hands them out.
fn handed(p: &mut Puppets, block: &Block) -> Vec<Soldier> {
    let mut men = Vec::new();
    p.update(block, 0, 0.016, |s| men.push(s));
    men
}

#[test]
fn a_block_out_of_sight_keeps_count_and_is_in_place_when_seen_again() {
    let mut p = Puppets::new(2, 64);
    let mut b = block(1, Vec2::new(20.0, 20.0), Vec2::NEG_Y, false);
    assert_eq!(handed(&mut p, &b).len(), 8);
    // Out of sight it marches on and loses three men.
    p.set_watched(b.handle, false);
    for step in 0..300 {
        p.advance(0.016);
        b.centre.x += b.speed * 0.016;
        if step % 100 == 50 {
            b.models -= 1;
        }
        assert!(handed(&mut p, &b).is_empty());
    }
    assert_eq!(p.corpse_count(), 3);
    // They fell where the block stood at the time, not where it started
    // or where it is now.
    for (c, from) in p.corpses().zip([0.0, 100.0, 200.0]) {
        let marched = 20.0 + b.speed * 0.016 * (from + 50.0);
        assert!((c.pos.x - marched).abs() < 2.0, "{} {marched}", c.pos.x);
    }
    // Seen again: all the men left, none outside the block, walking.
    p.set_watched(b.handle, true);
    p.advance(0.016);
    b.centre.x += b.speed * 0.016;
    let men = handed(&mut p, &b);
    assert_eq!(men.len(), 5);
    for (k, s) in men.iter().enumerate() {
        let slot = slot_offset(k as u16, b.files, b.models, 1.0, 1.0);
        // Facing -y, a block's right is +x and its rear +y.
        let at = b.centre + slot;
        assert!(s.pos.distance(at) < 0.25, "{k}: {} for {at}", s.pos);
        assert!((s.speed - b.speed).abs() < 0.2, "{}", s.speed);
    }
    // And nobody jumps on the frames after.
    let mut last: Vec<Vec2> = men.iter().map(|s| s.pos).collect();
    for _ in 0..30 {
        p.advance(0.016);
        b.centre.x += b.speed * 0.016;
        for (s, l) in handed(&mut p, &b).iter().zip(&mut last) {
            assert!(s.pos.distance(*l) < 3.0 * b.speed * 0.016, "{}", s.pos);
            *l = s.pos;
        }
    }
}

#[test]
fn men_first_looked_at_while_paused_are_caught_in_stride() {
    let mut p = Puppets::new(2, 64);
    let mut b = block(1, Vec2::new(20.0, 20.0), Vec2::NEG_Y, false);
    p.set_watched(b.handle, false);
    for _ in 0..120 {
        p.advance(0.016);
        b.centre.x += b.speed * 0.016;
        assert!(handed(&mut p, &b).is_empty());
    }
    let still = |p: &mut Puppets| {
        let mut men = Vec::new();
        p.update(&b, 0, 0.0, |s| men.push(s));
        men
    };
    assert!(still(&mut p).is_empty());
    p.set_watched(b.handle, true);
    for _ in 0..2 {
        let men = still(&mut p);
        assert_eq!(men.len(), 8);
        for s in men {
            assert!((s.speed - b.speed).abs() < 0.2, "{}", s.speed);
        }
    }
}

/// A block sent across the map by a power takes its men with it, and a
/// man dealing a killing blow is not held where he dealt it.
#[test]
fn a_block_set_down_elsewhere_brings_its_men() {
    for hurried in [false, true] {
        let mut p = Puppets::new(2, 64);
        let mut b = block(1, Vec2::new(20.0, 20.0), Vec2::NEG_Y, false);
        for _ in 0..30 {
            p.advance(0.016);
            handed(&mut p, &b);
        }
        let man = b.handle.index as usize * SLOTS;
        p.act[man] = (Act::Kill, p.time);
        p.killing[man].spot = b.centre;
        p.killing[man].front = true;
        // Hurried on, a few tiles are as far out of place as many.
        b.centre.x += if hurried { 3.0 } else { 90.0 };
        if hurried {
            p.hurried();
        }
        p.advance(0.016);
        let men = handed(&mut p, &b);
        assert_eq!(men.len(), 8);
        for (k, s) in men.iter().enumerate() {
            let at = b.centre + slot_offset(k as u16, b.files, b.models, 1.0, 1.0);
            assert!(s.pos.distance(at) < 0.3, "{k}: {} for {at}", s.pos);
            assert!(s.fight.is_none(), "{:?}", s.fight);
            assert!(s.speed < 0.5, "{}", s.speed);
        }
    }
}

/// In a match hurried on, a man is not sent after one who fell where his
/// regiment stood long before.
#[test]
fn nobody_goes_back_for_a_blow_of_a_hurried_match() {
    let mut p = Puppets::new(2, 64);
    let mut a = block(0, Vec2::new(20.0, 20.0), Vec2::NEG_Y, true);
    let mut b = block(1, Vec2::new(20.3, 16.8), Vec2::Y, true);
    for _ in 0..60 {
        p.advance(0.016);
        p.pair(|a, b| a != b);
        p.update(&a, 0, 0.016, |_| {});
        p.update(&b, 1, 0.016, |_| {});
    }
    a.centre.x += 9.0;
    b.centre.x += 9.0;
    b.models -= 1;
    p.hurried();
    for _ in 0..30 {
        p.advance(0.016);
        p.pair(|a, b| a != b);
        let mut men = Vec::new();
        p.update(&a, 0, 0.016, |s| men.push(s.pos));
        p.update(&b, 1, 0.016, |_| {});
        assert!(men.iter().all(|m| m.distance(a.centre) < 5.0), "{men:?}");
    }
    assert_eq!(p.corpse_count(), 1);
}

#[test]
fn a_block_first_met_out_of_sight_stands_in_its_places() {
    let mut p = Puppets::new(1, 8);
    let b = block(0, Vec2::new(5.0, 5.0), Vec2::NEG_Y, false);
    p.set_watched(b.handle, false);
    assert!(handed(&mut p, &b).is_empty());
    assert!(p.extent(&b) < 8.0);
    for k in 0..8 {
        assert!(p.pos[k].distance(b.centre) < 3.0, "{}", p.pos[k]);
    }
    // Wiped out unseen, they lie where they stood.
    p.wiped(b.handle);
    assert_eq!(p.corpse_count(), 8);
}

#[test]
fn partners_are_cleared_once_the_fighting_stops() {
    let mut p = Puppets::new(2, 8);
    let mut a = block(0, Vec2::ZERO, Vec2::NEG_Y, true);
    let b = block(1, Vec2::new(0.0, -2.0), Vec2::Y, true);
    for _ in 0..3 {
        p.advance(0.016);
        p.pair(|x, y| x != y);
        p.update(&a, 0, 0.016, |_| {});
        p.update(&b, 1, 0.016, |_| {});
    }
    assert!(p.partner[..SLOTS].iter().any(|&j| j != NONE));
    a.engaged = false;
    p.update(&a, 0, 0.016, |_| {});
    p.pair(|x, y| x != y);
    assert!(p.partner.iter().take(SLOTS).all(|&j| j == NONE));
    assert!(!p.paired[0]);
}

#[test]
fn soldiers_gather_speed_and_the_front_leads() {
    let mut p = Puppets::new(1, 4);
    let mut b = block(0, Vec2::ZERO, Vec2::NEG_Y, false);
    p.update(&b, 0, 0.016, |_| {});
    b.centre.y -= 2.5;
    let mut speeds = Vec::new();
    p.update(&b, 0, 0.016, |s| speeds.push(s.speed));
    // One frame in, nobody is near marching pace.
    assert!(speeds.iter().all(|&v| v < 0.5), "{speeds:?}");
    let mut at = Vec::new();
    for _ in 0..20 {
        at.clear();
        p.update(&b, 0, 0.016, |s| at.push(s.pos.y));
    }
    // The front rank (slots 0..4) has gone further than the rear.
    let front: f32 = at[..4].iter().sum::<f32>() / 4.0;
    let rear: f32 = at[4..].iter().sum::<f32>() / 4.0 - 1.0;
    assert!(front < rear - 0.05, "front {front} rear {rear}");
}

#[test]
fn a_halting_block_overshoots_and_settles() {
    let mut p = Puppets::new(1, 4);
    let mut b = block(0, Vec2::ZERO, Vec2::NEG_Y, false);
    b.models = 1;
    b.files = 1;
    p.update(&b, 0, 0.016, |_| {});
    // March north at 3 tiles a second for two seconds, then halt.
    let mut furthest = 0.0f32;
    let mut last = Vec2::ZERO;
    for f in 0..400 {
        if f < 125 {
            b.centre.y -= 3.0 * 0.016;
        }
        p.update(&b, 0, 0.016, |s| last = s.pos);
        furthest = furthest.min(last.y);
    }
    // He settles on his slot (within its jitter), having gone past it.
    assert!((last.y + 6.0).abs() < SLOT_JITTER + 0.05, "{last}");
    let past = last.y - furthest;
    assert!(past > 0.02, "no overshoot: {past}");
    assert!(past < 0.25, "too much overshoot: {past}");
}

#[test]
fn front_ranks_pair_off_and_face_their_man() {
    for hostile in [true, false] {
        let mut p = Puppets::new(2, 4);
        // Two blocks face to face, fronts 1.2 tiles apart.
        let a = block(0, Vec2::new(0.0, 0.0), Vec2::NEG_Y, true);
        let b = block(1, Vec2::new(0.3, -3.2), Vec2::Y, true);
        for _ in 0..60 {
            p.advance(0.016);
            p.pair(|x, y| hostile && x != y);
            p.update(&a, 0, 0.016, |_| {});
            p.update(&b, 1, 0.016, |_| {});
        }
        let mut out = Vec::new();
        p.update(&a, 0, 0.016, |s| out.push(s));
        let dueling = out.iter().filter(|s| s.fight.is_some()).count();
        if !hostile {
            assert_eq!(dueling, 0);
            continue;
        }
        assert_eq!(dueling, 4, "the whole front rank is paired");
        for (k, s) in out[..4].iter().enumerate() {
            let foe = p.pos[p.partner[k] as usize];
            assert_eq!(p.partner[k] as usize / SLOTS, 1);
            let to = (foe - p.pos[k]).normalize();
            assert!(p.facing[k].dot(to) > 0.95, "slot {k} faces away");
            assert!(s.striking);
        }
        // The rear rank is not paired.
        assert!(out[4..].iter().all(|s| s.fight.is_none()));
    }
}

#[test]
fn casualties_fall_and_the_rest_close_up() {
    let mut p = Puppets::new(1, 3);
    let mut block = Block {
        handle: RegimentHandle {
            index: 0,
            generation: 0,
        },
        unit: 0,
        centre: Vec2::ZERO,
        facing: Vec2::NEG_Y,
        files: 4,
        models: 8,
        file_spacing: 1.0,
        rank_spacing: 1.0,
        speed: 3.0,
        engaged: true,
        routing: false,
        running: false,
        disorder: 0.0,
        wooded: 0.0,
        charge: 0,
        ploughed: 0.0,
        ploughed_by: None,
        general: None,
        fighter: Fighter::default(),
        stance: Stance::None,
    };
    let mut soldiers = Vec::new();
    p.update(&block, 2, 0.016, |s| soldiers.push(s.pos));
    let front: Vec<Vec2> = soldiers[..4].to_vec();
    block.models = 6;
    p.advance(0.016);
    soldiers.clear();
    p.update(&block, 2, 0.016, |s| soldiers.push(s.pos));
    assert_eq!(soldiers.len(), 6);
    let corpses: Vec<Corpse> = p.corpses().collect();
    assert_eq!(corpses.len(), 2);
    for c in &corpses {
        // Engaged: the fallen are front-rank men.
        assert!(front.iter().any(|f| f.distance(c.pos) < 0.3), "{c:?}");
        assert_eq!((c.owner, c.sink), (2, 0.0));
    }

    // A side remembers those it has seen, wherever it looks after.
    p.look(1, |at| at == corpses[0].pos);
    p.look(1, |_| false);
    assert_eq!(p.corpses().filter(|c| c.seen.by(1)).count(), 1);
    assert!(!p.corpses().any(|c| c.seen.by(0)));

    // The fallen stay as long as the battle lasts, however long that is.
    p.advance(3600.0);
    assert_eq!(p.corpses().count(), 2);
    assert!(p.corpses().all(|c| c.sink == 0.0));

    // Once the field is full (three here) the oldest sink away to make
    // room for the newest, and are gone three seconds later.
    block.models = 2;
    p.advance(0.016);
    p.update(&block, 2, 0.016, |_| {});
    assert_eq!(p.corpse_count(), 6);
    p.advance(CORPSE_SINK_SECONDS * 0.5);
    let mut sinks: Vec<f32> = p.corpses().map(|c| c.sink).collect();
    sinks.sort_by(f32::total_cmp);
    assert_eq!(sinks[..3], [0.0; 3]);
    assert!(
        sinks[3..].iter().all(|s| (s - 0.5).abs() < 0.01),
        "{sinks:?}"
    );
    p.advance(CORPSE_SINK_SECONDS);
    assert_eq!(p.corpse_count(), 3);
    assert!(p.corpses().all(|c| c.sink == 0.0));
}

#[test]
fn the_last_soldiers_of_a_wiped_out_regiment_fall() {
    let mut p = Puppets::new(2, 16);
    let block = Block {
        handle: RegimentHandle {
            index: 1,
            generation: 0,
        },
        unit: 3,
        centre: Vec2::new(5.0, 5.0),
        facing: Vec2::NEG_Y,
        files: 4,
        models: 5,
        file_spacing: 1.0,
        rank_spacing: 1.0,
        speed: 3.0,
        engaged: true,
        routing: false,
        running: false,
        disorder: 0.0,
        wooded: 0.0,
        charge: 0,
        ploughed: 0.0,
        ploughed_by: None,
        general: None,
        fighter: Fighter::default(),
        stance: Stance::None,
    };
    p.update(&block, 2, 0.016, |_| {});
    // Gone from the simulation before the puppets saw a casualty: all
    // five lie where they stood, and a second report adds nobody.
    p.wiped(block.handle);
    p.wiped(block.handle);
    let fallen: Vec<Corpse> = p.corpses().collect();
    assert_eq!(fallen.len(), 5);
    assert!(fallen.iter().all(|c| c.owner == 2 && c.unit == 3));
    assert!(fallen.iter().all(|c| c.pos.distance(block.centre) < 3.0));
}

#[test]
fn arrows_that_kill_stay_in_the_fallen() {
    let mut p = Puppets::new(1, 16);
    let mut block = Block {
        handle: RegimentHandle {
            index: 0,
            generation: 0,
        },
        unit: 0,
        centre: Vec2::ZERO,
        facing: Vec2::NEG_Y,
        files: 4,
        models: 8,
        file_spacing: 1.0,
        rank_spacing: 1.0,
        speed: 3.0,
        engaged: false,
        routing: false,
        running: false,
        disorder: 0.0,
        wooded: 0.0,
        charge: 0,
        ploughed: 0.0,
        ploughed_by: None,
        general: None,
        fighter: Fighter::default(),
        stance: Stance::None,
    };
    p.update(&block, 1, 0.016, |_| {});
    // A volley from the east kills two of the three who fall; the third
    // went to something else.
    p.shot_down(block.handle, Vec2::NEG_X, 2);
    block.models = 5;
    p.advance(0.016);
    p.update(&block, 1, 0.016, |_| {});
    let lodged: Vec<Lodged> = p.drain_lodged().collect();
    assert_eq!(lodged.len(), 2);
    for l in &lodged {
        assert_eq!(l.dir, Vec2::NEG_X);
        assert!(p.corpses().any(|c| c.pos.distance(l.pos) < 0.6), "{l:?}");
    }
    assert_eq!(p.drain_lodged().count(), 0);
    // Arrows that killed nobody this frame don't wait for later deaths.
    p.shot_down(block.handle, Vec2::X, 3);
    p.advance(0.016);
    p.update(&block, 1, 0.016, |_| {});
    block.models = 4;
    p.advance(0.016);
    p.update(&block, 1, 0.016, |_| {});
    assert_eq!(p.drain_lodged().count(), 0);
}

const FRAME: f32 = 1.0 / 60.0;

/// Two regiments facing each other across a melee line, fronts 1.2 tiles
/// apart: `a` (pool index 0) faces north, `b` (1) south.
fn melee_pair(a: Fighter, b: Fighter) -> (Block, Block) {
    let mut x = block(0, Vec2::new(0.0, 0.0), Vec2::NEG_Y, true);
    let mut y = block(1, Vec2::new(0.3, -3.2), Vec2::Y, true);
    x.fighter = a;
    y.fighter = b;
    (x, y)
}

#[test]
fn men_drawn_onto_their_feet_stand_back_by_as_much() {
    let mut p = Puppets::new(2, 4);
    let mut kills = Kills::new(Vec::new());
    kills.add_stand_off(1, 0.4);
    p.set_kills(kills);
    let (a, mut b) = melee_pair(Fighter::default(), Fighter::default());
    b.unit = 1;
    frame(&mut p, &a, &b);
    let plain = (a.fighter.gap() + b.fighter.gap()) / 2.0;
    assert!((p.duel_gap(0, &b) - (plain + 0.4)).abs() < 1e-6);
    assert!((p.duel_gap(1, &a) - (plain + 0.4)).abs() < 1e-6);
    // The bent swing at a man on the ground keeps it too.
    assert!((p.kills.finish_gap(1) - (FINISH_GAP + 0.4)).abs() < 1e-6);
    assert_eq!(p.kills.finish_gap(0), FINISH_GAP);
}

fn frame(p: &mut Puppets, a: &Block, b: &Block) {
    p.advance(FRAME);
    p.pair(|x, y| x != y);
    p.update(a, 0, FRAME, |_| {});
    p.update(b, 1, FRAME, |_| {});
}

/// What `a`'s blows did to `b`'s front rank over `seconds` of melee: how
/// many times each act began.
fn blows(a: Fighter, b: Fighter, seconds: f32) -> [u32; 6] {
    blows_facing(a, b, Vec2::Y, seconds)
}

/// The same with `b` facing `facing`.
fn blows_facing(a: Fighter, b: Fighter, facing: Vec2, seconds: f32) -> [u32; 6] {
    blows_told(a, b, facing, seconds, None)
}

/// The same, with the simulation telling a blow by each of `a`'s front
/// rank on his man, four times a second, that came out as
/// `told`.
fn blows_told(
    a: Fighter,
    b: Fighter,
    facing: Vec2,
    seconds: f32,
    told: Option<Outcome>,
) -> [u32; 6] {
    let mut p = Puppets::new(2, 64);
    let (x, mut y) = melee_pair(a, b);
    y.facing = facing;
    let mut seen = [(Act::None, 0.0); 4];
    let mut count = [0; 6];
    let every = (0.25 / FRAME) as usize;
    for f in 0..(seconds / FRAME) as usize {
        // From the second frame on, when the puppets know the blocks.
        if let Some(outcome) = told.filter(|_| f % every == 1) {
            // On the man he is fighting, as the simulation's man across
            // from him would be.
            for k in 0..4 {
                let man = p.partner[k as usize];
                p.struck(&Blow {
                    striker: x.handle,
                    striker_slot: k,
                    target: y.handle,
                    target_slot: if man == NONE {
                        k
                    } else {
                        (man as usize % SLOTS) as u8
                    },
                    outcome,
                });
            }
        }
        frame(&mut p, &x, &y);
        for (k, last) in seen.iter_mut().enumerate() {
            let now = p.act[SLOTS + k];
            if now != *last {
                count[now.0 as usize] += 1;
                *last = now;
            }
        }
    }
    count
}

/// Two regiments locked in melee, `a` facing north and `b` south, after
/// two seconds of fighting.
fn scrum(a: Block, b: Block) -> Puppets {
    let mut p = Puppets::new(2, 64);
    for _ in 0..(2.0 / FRAME) as usize {
        frame(&mut p, &a, &b);
    }
    p
}

#[test]
fn spears_fight_from_the_second_rank() {
    let spears = Fighter {
        reach: true,
        ..Fighter::default()
    };
    let (a, b) = melee_pair(spears, Fighter::default());
    let p = scrum(a, b);
    let paired = |r: usize, ranks: core::ops::Range<usize>| {
        ranks.filter(|k| p.partner[r * SLOTS + k] != NONE).count()
    };
    assert_eq!(paired(0, 0..8), 8, "both spear ranks fight");
    assert_eq!(paired(1, 0..4), 4);
    assert_eq!(paired(1, 4..8), 0, "swords fight from the front rank only");
    // The second rank strikes from its place, over the shoulders of
    // the first: it is still behind it.
    for k in 0..4 {
        assert!(p.pos[4 + k].y > p.pos[k].y + 0.3, "slot {}", 4 + k);
    }
}

#[test]
fn spearmen_hold_their_foe_off() {
    // How far apart the front ranks stand once they have closed.
    let apart = |a: Fighter| {
        let (x, y) = melee_pair(a, Fighter::default());
        let p = scrum(x, y);
        (0..4)
            .map(|k| p.pos[k].distance(p.pos[p.partner[k] as usize]))
            .sum::<f32>()
            / 4.0
    };
    let spears = apart(Fighter {
        reach: true,
        ..Fighter::default()
    });
    let swarm = apart(Fighter {
        mass: Mass::Light,
        ..Fighter::default()
    });
    let swords = apart(Fighter::default());
    assert!(spears > swords + 0.15, "spears {spears} swords {swords}");
    assert!(swarm < swords - 0.05, "swarm {swarm} swords {swords}");
}

#[test]
fn men_spread_along_the_line_and_gang_up_where_it_overlaps() {
    // Level fronts: one man each.
    let (a, b) = melee_pair(Fighter::default(), Fighter::default());
    let p = scrum(a, b);
    let mut men: Vec<u32> = (0..4).map(|k| p.partner[k]).collect();
    men.sort_unstable();
    men.dedup();
    assert_eq!(men.len(), 4, "{men:?}");
    // Four men against two: two on each.
    let b = Block {
        files: 2,
        models: 4,
        ..block(1, Vec2::new(0.0, -2.6), Vec2::Y, true)
    };
    let p = scrum(block(0, Vec2::ZERO, Vec2::NEG_Y, true), b);
    let mut on = [0; 2];
    for k in 0..4 {
        let j = p.partner[k];
        assert_ne!(j, NONE, "slot {k} has no man");
        on[j as usize - SLOTS] += 1;
    }
    assert_eq!(on, [2, 2]);
}

#[test]
fn men_waiting_their_turn_shout() {
    let (a, b) = melee_pair(Fighter::default(), Fighter::default());
    let mut p = Puppets::new(2, 64);
    let (mut front, mut rear) = (0, 0);
    for _ in 0..(SHOUT_EVERY * 2.0 / FRAME) as usize {
        p.advance(FRAME);
        p.pair(|x, y| x != y);
        let mut k = 0;
        p.update(&a, 0, FRAME, |s| {
            if s.shouting.is_some() {
                if k < 4 { front += 1 } else { rear += 1 }
            }
            k += 1;
        });
        p.update(&b, 1, FRAME, |_| {});
    }
    assert_eq!(front, 0);
    assert!(rear > 0);
}

fn fighter(attack: i32, defence: i32) -> Fighter {
    Fighter {
        attack,
        defence,
        ..Fighter::default()
    }
}

#[test]
fn blows_land_at_the_simulations_odds() {
    // 50 + 80 - 20 caps at 90%: nearly every blow staggers its man.
    let c = blows(fighter(80, 20), fighter(0, 20), 60.0);
    let total: u32 = c.iter().sum();
    assert!(total > 150, "{c:?}");
    assert!(c[Act::Stagger as usize] * 100 > total * 80, "{c:?}");
    assert_eq!(c[Act::Down as usize] + c[Act::Block as usize], 0, "{c:?}");

    // 10%: nearly every blow is parried.
    let c = blows(fighter(0, 20), fighter(0, 60), 60.0);
    let total: u32 = c.iter().sum();
    assert!(c[Act::Parry as usize] * 100 > total * 80, "{c:?}");

    // A shield takes the blows a blade would parry.
    let c = blows(
        fighter(0, 20),
        Fighter {
            shield: true,
            ..fighter(0, 60)
        },
        60.0,
    );
    let total: u32 = c.iter().sum();
    assert_eq!(c[Act::Parry as usize], 0, "{c:?}");
    assert!(c[Act::Block as usize] * 100 > total * 80, "{c:?}");

    // A wavering regiment lands fewer.
    let sure = blows(fighter(45, 0), fighter(0, 45), 60.0)[Act::Stagger as usize];
    let shaken = Fighter {
        sharpness: 50,
        ..fighter(45, 0)
    };
    let unsure = blows(shaken, fighter(0, 45), 60.0)[Act::Stagger as usize];
    assert!(unsure * 3 < sure * 2, "{unsure} of {sure}");
}

#[test]
fn swings_play_the_simulations_blows() {
    // At 90% odds, blows the simulation says were parried are parried...
    let sure = fighter(80, 20);
    let c = blows_told(sure, fighter(0, 20), Vec2::Y, 60.0, Some(Outcome::Parried));
    let total: u32 = c.iter().sum();
    assert!(total > 100, "{c:?}");
    assert!(c[Act::Parry as usize] * 100 > total * 80, "{c:?}");
    // ...and at 10%, blows it says wounded stagger their man.
    let c = blows_told(
        fighter(0, 20),
        fighter(0, 60),
        Vec2::Y,
        60.0,
        Some(Outcome::Wounded),
    );
    let total: u32 = c.iter().sum();
    assert!(total > 100, "{c:?}");
    assert!(c[Act::Stagger as usize] * 100 > total * 80, "{c:?}");
    // A heavy blade the simulation says was parried never crushes
    // through; one it says wounded often does.
    let heavy = Fighter {
        mass: Mass::Heavy,
        heavy_blade: true,
        ..fighter(0, 20)
    };
    let light = Fighter {
        mass: Mass::Light,
        ..fighter(0, 60)
    };
    let c = blows_told(heavy, light, Vec2::Y, 60.0, Some(Outcome::Parried));
    assert!(c.iter().sum::<u32>() > 100, "{c:?}");
    assert_eq!(c[Act::Down as usize], 0, "{c:?}");
    let c = blows_told(heavy, light, Vec2::Y, 60.0, Some(Outcome::Wounded));
    assert!(c[Act::Down as usize] > 0, "{c:?}");
}

#[test]
fn blows_on_a_flank_meet_its_flank_defence() {
    // A shield wall: 60 to the front, nothing off it.
    let wall = Fighter {
        flank_defence: 0,
        ..fighter(0, 60)
    };
    let share = |c: [u32; 6]| c[Act::Stagger as usize] as f32 / c.iter().sum::<u32>() as f32;
    let front = share(blows_facing(fighter(10, 0), wall, Vec2::Y, 60.0));
    let flank = share(blows_facing(fighter(10, 0), wall, Vec2::X, 60.0));
    assert!(front < 0.2, "{front}");
    assert!(flank > 0.4, "{flank}");
}

#[test]
fn heavy_blades_crush_through_a_light_mans_guard() {
    let heavy = Fighter {
        mass: Mass::Heavy,
        heavy_blade: true,
        ..fighter(0, 20)
    };
    let light = Fighter {
        mass: Mass::Light,
        ..fighter(0, 60)
    };
    let c = blows(heavy, light, 60.0);
    let total: u32 = c.iter().sum();
    assert!(c[Act::Down as usize] * 2 > total, "{c:?}");
    // Men of a weight parry each other, and so do medium men against
    // light ones.
    let c = blows(fighter(0, 20), fighter(0, 60), 60.0);
    assert_eq!(c[Act::Down as usize], 0, "{c:?}");
    let c = blows(fighter(0, 20), light, 60.0);
    assert_eq!(c[Act::Down as usize], 0, "{c:?}");
}

#[test]
fn a_staggered_man_loses_his_next_swing() {
    let mut p = Puppets::new(2, 4);
    let (a, b) = melee_pair(Fighter::default(), Fighter::default());
    for _ in 0..30 {
        frame(&mut p, &a, &b);
    }
    let j = p.partner[0] as usize;
    assert_ne!(p.partner[0], NONE);
    // Just after his swing begins.
    let next = Puppets::beat(0, j, p.time).floor() + 1.0;
    p.time += (next - Puppets::beat(0, j, p.time)) / DUEL_RATE + 0.05;
    let beat = Puppets::beat(0, j, p.time);
    let swing = p.swing(0, beat).expect("swinging");
    assert!(swing < 0.2, "{swing}");
    // Staggered just before it began, he reels through it...
    let now = p.time;
    p.time = now - 0.1;
    p.suffer(0, j, Act::Stagger);
    p.time = now;
    assert_eq!(p.swing(0, beat), None);
    // ...even once the stagger is over and a later blow is parried.
    p.time = now + 0.55;
    p.suffer(0, j, Act::Parry);
    assert_eq!(p.act[0].0, Act::Parry);
    assert_eq!(p.swing(0, Puppets::beat(0, j, p.time)), None);
    // A parry alone doesn't cost him the swing.
    p.time = now;
    p.reeling[0] = f32::NEG_INFINITY;
    assert!(p.swing(0, beat).is_some());
}

#[test]
fn blows_are_told_as_they_land_and_a_kill_as_its_man_falls() {
    let mut p = Puppets::new(2, 4);
    let (a, mut b) = melee_pair(Fighter::default(), Fighter::default());
    let mut hits = Vec::new();
    for _ in 0..600 {
        frame(&mut p, &a, &b);
        hits.extend(p.drain_impacts().map(|i| i.hit));
    }
    assert!(hits.contains(&Hit::Parried) || hits.contains(&Hit::Wounded));
    assert!(!hits.contains(&Hit::Killed));
    // The man who is killed stands until the blow lands: told then.
    b.models -= 1;
    frame(&mut p, &a, &b);
    assert!(p.drain_impacts().all(|i| i.hit != Hit::Killed));
    p.advance(BLOW_AT * SWING_SECONDS);
    let told: Vec<Impact> = p.drain_impacts().collect();
    assert_eq!(told.iter().filter(|i| i.hit == Hit::Killed).count(), 1);
    // Collected once.
    assert_eq!(p.drain_impacts().count(), 0);
    // The blow travels from the killer toward the man struck.
    let killed = told.iter().find(|i| i.hit == Hit::Killed).unwrap();
    assert!((killed.dir.length() - 1.0).abs() < 1e-3);
    // `melee_pair` stands the man struck south of his killer.
    assert!(killed.dir.y < 0.0, "{:?}", killed.dir);
}

#[test]
fn a_blow_taken_snaps_the_head_back_and_it_comes_back() {
    let at = |f| flinch(Act::Stagger, f, 1.0);
    let peak = at(HEAD_FLINCH_PEAK);
    assert!(peak.pitch < 0.0 && peak.yaw > 0.0, "{peak:?}");
    assert_eq!(peak.pitch, -HEAD_FLINCH_STAGGER);
    assert!(at(0.05).pitch > peak.pitch);
    assert_eq!(at(HEAD_FLINCH_ENDS), Head::default());
    // A blow caught jolts less than one taken, and turns him aside less.
    let block = flinch(Act::Block, HEAD_FLINCH_PEAK, 1.0);
    assert!(block.pitch > peak.pitch && block.yaw < peak.yaw);
    assert_eq!(flinch(Act::Kill, 0.2, 1.0), Head::default());
}

#[test]
fn a_man_looks_at_a_comrade_falling_beside_him_but_not_behind() {
    let (me, north) = (Vec2::ZERO, Vec2::Y);
    let left = Vec2::new(north.y, -north.x);
    // Ahead and to his left: turned left and looking down, eased in.
    let g = fall_glance(me, north, Vec2::new(0.0, 1.0) + left, 0.5, 0.0);
    assert!(g.yaw > 0.7 && g.pitch == FALL_GLANCE_DOWN, "{g:?}");
    assert!(fall_glance(me, north, left * 1.5, 0.05, 0.0).yaw < g.yaw);
    // Not before he fell, nor once a slow man has yet to react, nor after.
    assert_eq!(fall_glance(me, north, left, -0.1, 0.0), Head::default());
    assert_eq!(fall_glance(me, north, left, 0.1, 0.2), Head::default());
    assert_eq!(
        fall_glance(me, north, left, FALL_GLANCE_SECONDS, 0.0),
        Head::default()
    );
    // Not behind him, at his feet or out of reach; fading toward each.
    assert_eq!(
        fall_glance(me, north, -north * 1.5, 0.5, 0.0),
        Head::default()
    );
    assert_eq!(
        fall_glance(me, north, north * 0.2, 0.5, 0.0),
        Head::default()
    );
    assert_eq!(
        fall_glance(me, north, north * 3.0, 0.5, 0.0),
        Head::default()
    );
    let edge = fall_glance(me, north, north * (FALL_GLANCE_REACH - 0.25), 0.5, 0.0);
    assert!(
        (edge.pitch - FALL_GLANCE_DOWN / 2.0).abs() < 1e-4,
        "{edge:?}"
    );
}

#[test]
fn men_turn_their_heads_to_a_comrade_falling_beside_them() {
    let mut p = Puppets::new(2, 4);
    let (a, mut b) = melee_pair(Fighter::default(), Fighter::default());
    for _ in 0..120 {
        frame(&mut p, &a, &b);
    }
    b.models -= 1;
    frame(&mut p, &a, &b);
    let (at, fell) = p.last_fall[1];
    assert!(fell.is_finite());
    // Once he is down, the men not fighting turn his way, easing round.
    p.time = fell + FALL_GLANCE_LATE + 0.2;
    let mut looked = 0;
    for _ in 0..20 {
        looked = 0;
        p.update(&b, 1, FRAME, |s| {
            if let Some(h) = s.head.filter(|_| s.fight.is_none()) {
                let left = Vec2::new(s.facing.y, -s.facing.x);
                // Clearly to one side, he looks that way.
                let side = (at - s.pos).dot(left);
                assert!(side.abs() < 0.5 || h.yaw * side > 0.0, "{h:?} {side}");
                assert!(h.pitch > 0.0);
                looked += 1;
            }
        });
        p.advance(FRAME);
    }
    assert!(looked > 0);
    // And look away again, easing back.
    p.advance(FALL_GLANCE_SECONDS);
    for _ in 0..60 {
        p.update(&b, 1, FRAME, |_| {});
        p.advance(FRAME);
    }
    p.update(&b, 1, FRAME, |s| {
        assert!(s.fight.is_some() || s.head.is_none(), "{:?}", s.head);
    });
}

/// A melee where `a`'s general (slot 5, second rank) stands near
/// `b`'s front, run until the two lines have met.
fn a_general_in_melee(p: &mut Puppets) -> (Block, Block) {
    let (mut a, b) = melee_pair(Fighter::default(), Fighter::default());
    a.general = Some(5);
    for _ in 0..120 {
        frame(p, &a, &b);
    }
    (a, b)
}

#[test]
fn a_general_steps_through_to_deal_a_matched_kill_and_brandishes() {
    const KILL: KillTiming = KillTiming {
        seconds: 1.8,
        contact: 0.5,
        reach: 1.2,
    };
    let mut p = with_a_kill(KILL);
    let (a, mut b) = a_general_in_melee(&mut p);
    // A man of theirs falls near him: he deals the blow, not his man.
    b.models -= 1;
    frame(&mut p, &a, &b);
    let (at, fell) = p.last_fall[1];
    assert!(
        p.pos[5].distance(at) <= HERO_REACH,
        "this seed's man falls near him"
    );
    assert!(
        matches!(p.acting(5), Some((Act::Kill, _))),
        "{:?}",
        p.act[5]
    );
    assert!(p.pair_of(5).is_some(), "with their matched kill");
    let striker = (0..4).find(|&k| p.partner[k] as usize >= SLOTS);
    assert!((0..4).all(|k| !matches!(p.acting(k), Some((Act::Kill, _)))));
    // He reaches the kill's reach as it lands, beside his man.
    while p.time < fell {
        frame(&mut p, &a, &b);
    }
    assert!((p.pos[5].distance(at) - KILL.reach).abs() < 0.05);
    if let Some(k) = striker {
        assert!(p.pos[5].distance(p.pos[k]) > 0.3, "not inside his man");
    }
    // Played out, he stays where he struck, brandishing, facing the man.
    let struck_from = p.pos[5];
    let mut cheered = 0;
    for _ in 0..((KILL.seconds * (1.0 - KILL.contact) + HERO_BRANDISH) / FRAME) as usize {
        p.advance(FRAME);
        p.pair(|x, y| x != y);
        p.update(&a, 0, FRAME, |s| {
            if s.general && s.fight == Some(Move::Cheer) {
                cheered += 1;
                assert!(s.facing.dot((at - s.pos).normalize()) > 0.7, "{s:?}");
            }
        });
        p.update(&b, 1, FRAME, |_| {});
    }
    assert!(cheered > 20, "{cheered}");
    assert!(p.pos[5].distance(struck_from) < 0.3);
    // And rests before he takes another.
    b.models -= 1;
    frame(&mut p, &a, &b);
    assert!(!matches!(p.acting(5), Some((Act::Kill, _))));
}

#[test]
fn a_general_too_far_to_reach_a_single_blow_leaves_it_to_his_man() {
    let mut p = Puppets::new(2, 4);
    let (a, mut b) = a_general_in_melee(&mut p);
    b.models -= 1;
    frame(&mut p, &a, &b);
    // From the second rank he can't cover the ground by its landing.
    assert!(!matches!(p.acting(5), Some((Act::Kill, _))));
    assert!((0..4).any(|k| matches!(p.acting(k), Some((Act::Kill, _)))));
}

#[test]
fn a_general_stops_brandishing_when_his_men_run() {
    let mut p = Puppets::new(2, 4);
    let (mut a, b) = a_general_in_melee(&mut p);
    p.brandish[5] = p.time + 5.0;
    frame(&mut p, &a, &b);
    let mut fight = None;
    p.update(&a, 0, 0.0, |s| {
        fight = fight.or(s.general.then_some(s.fight));
    });
    assert_eq!(fight, Some(Some(Move::Cheer)));
    a.routing = true;
    a.engaged = false;
    p.update(&a, 0, FRAME, |s| {
        if s.general {
            assert_ne!(s.fight, Some(Move::Cheer));
        }
    });
}

#[test]
fn a_full_queue_gives_up_lesser_blows_for_kills() {
    let mut p = Puppets::new(2, 4);
    let (a, b) = melee_pair(Fighter::default(), Fighter::default());
    frame(&mut p, &a, &b);
    p.impacts.clear();
    for _ in 0..MAX_IMPACTS + 10 {
        p.impact(0.0, 0, SLOTS, Hit::Parried);
    }
    assert_eq!(p.impacts.len(), MAX_IMPACTS);
    p.impact(0.0, 0, SLOTS, Hit::Killed);
    assert_eq!(p.impacts.len(), MAX_IMPACTS);
    assert_eq!(
        p.impacts
            .iter()
            .filter(|(_, i)| i.hit == Hit::Killed)
            .count(),
        1
    );
    // Further lesser blows are turned away, and kills keep their place.
    p.impact(0.0, 0, SLOTS, Hit::Wounded);
    assert!(p.impacts.iter().all(|(_, i)| i.hit != Hit::Wounded));
}

#[test]
fn the_killing_blow_comes_from_his_man() {
    let mut p = Puppets::new(2, 4);
    let (a, mut b) = melee_pair(Fighter::default(), Fighter::default());
    for _ in 0..30 {
        frame(&mut p, &a, &b);
    }
    b.models -= 1;
    frame(&mut p, &a, &b);
    let corpse = p.corpses().next().expect("a man fell");
    // He stands until the blow lands...
    assert!(corpse.age < 0.0, "{corpse:?}");
    // ...dealt by one of the front rank facing him, who swings it now.
    let killers: Vec<usize> = (0..4).filter(|&k| p.act[k].0 == Act::Kill).collect();
    assert_eq!(killers.len(), 1, "{:?}", &p.act[..4]);
    // He falls facing his killer.
    let to = (p.pos[killers[0]] - corpse.pos).normalize();
    assert!(corpse.facing.dot(to) > 0.99, "{:?} {to}", corpse.facing);
    let mut fights = Vec::new();
    p.advance(FRAME);
    p.update(&a, 0, FRAME, |s| fights.push(s.fight));
    assert!(
        matches!(fights[killers[0]], Some(Move::Swing { at, blow: None }) if at < 0.1),
        "{:?}",
        fights[killers[0]]
    );
    p.advance(BLOW_AT * SWING_SECONDS);
    assert!(p.corpses().next().unwrap().age >= 0.0);
}

#[test]
fn a_kill_lines_up_drives_its_man_back_and_holds_the_follow_through() {
    // How far back the dead man was driven, and the killer's fights.
    let kill = |killer: Mass| {
        let mut p = Puppets::new(2, 4);
        let (a, mut b) = melee_pair(
            Fighter {
                mass: killer,
                ..Fighter::default()
            },
            Fighter::default(),
        );
        for _ in 0..30 {
            frame(&mut p, &a, &b);
        }
        b.models -= 1;
        frame(&mut p, &a, &b);
        let k = (0..4).find(|&k| p.act[k].0 == Act::Kill).expect("a killer");
        let stood = p.corpses().next().unwrap().pos;
        assert_eq!(p.killing[k].spot, stood);
        let mut fights = Vec::new();
        let mut t = 0.0;
        while t < SWING_SECONDS + KILL_HOLD + RECOIL_SECONDS {
            p.advance(FRAME);
            p.pair(|x, y| x != y);
            p.update(&a, 0, FRAME, |s| fights.push((t, s.fight, s.pos)));
            p.update(&b, 1, FRAME, |_| {});
            t += FRAME;
        }
        let lies = p.corpses().next().unwrap();
        let men = fights.iter().filter(|(t, ..)| *t == 0.0).count();
        let killer_at = fights[fights.len() - men + k].2;
        // He fell away from his killer, along the blow.
        assert!(
            lies.pos.distance(killer_at) > stood.distance(killer_at),
            "{lies:?} {stood} {killer_at}"
        );
        // The killer swung, then held his follow-through.
        let held = fights
            .iter()
            .skip(k)
            .step_by(men)
            .filter(|(t, ..)| *t > SWING_SECONDS + 0.05 && *t < SWING_SECONDS + KILL_HOLD - 0.05)
            .all(|(_, f, _)| matches!(f, Some(Move::Swing { at, .. }) if *at == HELD));
        assert!(held, "{fights:?}");
        lies.pos.distance(stood)
    };
    let (light, heavy) = (kill(Mass::Light), kill(Mass::Heavy));
    assert!((light - RECOIL).abs() < 0.02, "{light}");
    assert!(heavy > light + RECOIL / 2.0, "{heavy} vs {light}");
}

#[test]
fn a_matched_kill_plays_both_halves_together() {
    const KILL: KillTiming = KillTiming {
        seconds: 1.8,
        contact: 0.2,
        reach: 1.2,
    };
    let mut p = with_a_kill(KILL);
    let (a, mut b) = melee_pair(Fighter::default(), Fighter::default());
    for _ in 0..30 {
        frame(&mut p, &a, &b);
    }
    b.models -= 1;
    frame(&mut p, &a, &b);
    let k = (0..4).find(|&k| p.act[k].0 == Act::Kill).expect("a killer");
    // He stands at the kill's reach, and the two start their halves at
    // once: the blow lands as the victim's half reaches its contact.
    assert_eq!(p.killing[k].pair, Some((0, KILL)));
    assert_eq!(p.killing[k].gap, KILL.reach);
    let stood = p.corpses().next().unwrap();
    assert_eq!(stood.kill, Some(0));
    let lands = KILL.contact * KILL.seconds;
    assert!((stood.age + lands).abs() < 1e-4, "{stood:?}");
    assert!(p.drain_impacts().all(|i| i.hit != Hit::Killed));
    let mut fights = Vec::new();
    let mut t = 0.0;
    let mut told = None;
    while t < KILL.seconds + 0.1 {
        p.advance(FRAME);
        t += FRAME;
        p.pair(|x, y| x != y);
        p.update(&a, 0, FRAME, |s| fights.push((t, s.fight, s.pos)));
        p.update(&b, 1, FRAME, |_| {});
        if p.drain_impacts().any(|i| i.hit == Hit::Killed) {
            told.get_or_insert(t);
        }
    }
    let told = told.expect("the blow was told");
    assert!((told - lands).abs() <= FRAME, "{told} vs {lands}");
    // He plays his half through to its end, then fights on.
    let men = fights.iter().filter(|(t, ..)| *t == FRAME).count();
    let his: Vec<_> = fights.iter().skip(k).step_by(men).collect();
    for (t, fight, _) in &his {
        match fight {
            Some(Move::Kill { pair: 0, at }) => {
                assert!((at - t / KILL.seconds).abs() < 0.02, "{t}: {at}");
            }
            _ => assert!(*t > KILL.seconds - FRAME, "{t}: {fight:?}"),
        }
    }
    // He closed to the kill's reach as the blow landed, and the victim
    // was not driven back: his half plays his fall.
    let at_contact = his.iter().find(|(t, ..)| *t >= lands).unwrap().2;
    let lies = p.corpses().next().unwrap();
    assert_eq!(lies.pos, stood.pos);
    let apart = lies.pos.distance(at_contact);
    assert!((apart - KILL.reach).abs() < 0.01, "{apart}");
}

/// Puppets whose men (unit 0) all play one matched kill on each other.
fn with_a_kill(kill: KillTiming) -> Puppets {
    let mut p = Puppets::new(2, 4);
    let mut kills = Kills::new(vec![kill]);
    kills.add(0, 0, &[0]);
    p.set_kills(kills);
    p
}

#[test]
fn a_matched_kill_is_played_out_and_only_from_the_front_rank() {
    const KILL: KillTiming = KillTiming {
        seconds: 1.8,
        contact: 0.2,
        reach: 1.2,
    };
    let mut p = with_a_kill(KILL);
    let (a, mut b) = melee_pair(Fighter::default(), Fighter::default());
    for _ in 0..30 {
        frame(&mut p, &a, &b);
    }
    // A man of the second rank strikes the blow: his own swing, from
    // his place.
    let rear = 5;
    assert!(rear >= p.front(0));
    p.slain.push((b.handle, 0, rear as u32));
    b.models -= 1;
    frame(&mut p, &a, &b);
    assert_eq!(p.act[rear].0, Act::Kill);
    assert_eq!(p.killing[rear].pair, None);
    assert_eq!(p.corpses().last().unwrap().kill, None);
    // A front-rank man plays the kill; a man who falls to him once it
    // has landed just drops, and he plays it out.
    b.models -= 1;
    frame(&mut p, &a, &b);
    let k = (0..4).find(|&k| p.act[k].0 == Act::Kill).expect("a killer");
    let started = p.act[k].1;
    assert!(p.pair_of(k).is_some());
    while p.time - started < KILL.contact * KILL.seconds + 0.1 {
        frame(&mut p, &a, &b);
    }
    let next = p.partner[k];
    assert_ne!(next, NONE, "he has a new man");
    p.slain
        .push((b.handle, (next as usize % SLOTS) as u8, k as u32));
    b.models -= 1;
    frame(&mut p, &a, &b);
    let dropped = p.corpses().last().unwrap();
    assert!(dropped.age >= 0.0 && dropped.kill.is_none(), "{dropped:?}");
    assert_eq!(p.act[k].1, started);
    assert!(p.pair_of(k).is_some());
}

#[test]
fn a_big_body_lunges_further_onto_its_kills_reach() {
    // A kill made for most of a tile closer than the gap a pair keeps:
    // a man strikes his own blow rather than slide in to it, but a beast
    // or a rider (heavy) lunges onto it, as a lone monster among men
    // keeps them further off than the length of its kill.
    let plays = |mass: Mass, beyond: f32| {
        let gap = (Fighter {
            mass,
            ..Fighter::default()
        }
        .gap()
            + DUEL_GAP)
            / 2.0;
        let kill = KillTiming {
            seconds: 1.8,
            contact: 0.2,
            reach: gap + beyond,
        };
        let mut p = with_a_kill(kill);
        let (a, mut b) = melee_pair(
            Fighter {
                mass,
                ..Fighter::default()
            },
            Fighter::default(),
        );
        for _ in 0..30 {
            frame(&mut p, &a, &b);
        }
        b.models -= 1;
        frame(&mut p, &a, &b);
        let k = (0..4).find(|&k| p.act[k].0 == Act::Kill).expect("a killer");
        p.killing[k].pair.is_some()
    };
    assert!(!plays(Mass::Medium, -0.8));
    assert!(plays(Mass::Heavy, -0.8));
    // It steps back onto a longer kill no further than a man does.
    assert!(!plays(Mass::Heavy, 0.9));
}

#[test]
fn a_much_heavier_blow_or_a_charge_throws_its_man() {
    // How the dead man flew: his lift and facing over his first second,
    // and where he started and came down.
    let thrown = |killer: Mass, victim: Mass, charge: bool| {
        let mut p = Puppets::new(2, 4);
        let (a, mut b) = melee_pair(
            Fighter {
                mass: killer,
                ..Fighter::default()
            },
            Fighter {
                mass: victim,
                ..Fighter::default()
            },
        );
        for _ in 0..30 {
            frame(&mut p, &a, &b);
        }
        if charge {
            b.ploughed_by = Some(a.handle);
            b.ploughed = 1.0;
        }
        b.models -= 1;
        frame(&mut p, &a, &b);
        let stood = p.corpses().next().unwrap();
        let mut flight = Vec::new();
        while p.corpses().next().unwrap().age < 1.0 {
            frame(&mut p, &a, &b);
            let c = p.corpses().next().unwrap();
            flight.push((c.age, c.lift, c.facing));
        }
        (stood, flight, p.corpses().next().unwrap())
    };
    // A blow one class heavier only drives its man back.
    let (stood, flight, lies) = thrown(Mass::Heavy, Mass::Medium, false);
    assert!(
        flight
            .iter()
            .all(|&(_, lift, facing)| lift == 0.0 && facing == stood.facing)
    );
    assert!(lies.pos.distance(stood.pos) < THROW / 2.0, "{lies:?}");
    for charge in [false, true] {
        let (killer, victim) = if charge {
            (Mass::Medium, Mass::Medium)
        } else {
            (Mass::Heavy, Mass::Light)
        };
        let (stood, flight, lies) = thrown(killer, victim, charge);
        // In the air after the blow lands, and down again soon after.
        assert!(
            flight
                .iter()
                .any(|&(age, lift, _)| age > 0.1 && age < 0.3 && lift > 0.2),
            "{charge}: {flight:?}"
        );
        // Down before the blow lands and once he comes down.
        assert!(
            (flight.iter())
                .filter(|&&(age, ..)| age <= 0.0 || age >= FLIGHT_SECONDS)
                .all(|&(_, lift, _)| lift == 0.0)
        );
        // Most of a tile back along the blow, turned over.
        assert!(
            (lies.pos.distance(stood.pos) - THROW).abs() < 1e-3,
            "{charge}: {lies:?}"
        );
        let turned = lies.facing.angle_to(stood.facing).abs();
        assert!(
            (turned - THROW_TURN).abs() < 1e-3,
            "{charge}: {lies:?} {stood:?}"
        );
        assert!((lies.facing.length() - 1.0).abs() < 1e-3);
    }
}

#[test]
fn a_man_killed_on_the_ground_is_finished_where_he_lies() {
    finished_where_he_lies(Puppets::new(2, 4), FINISH_GAP, false);
}

#[test]
fn a_finisher_made_for_it_is_struck_from_its_own_reach() {
    let mut p = Puppets::new(2, 4);
    let mut kills = Kills::new(Vec::new());
    kills.add_finisher(0, 1.6, 1.5);
    // His chest lies behind his feet, a little to his left.
    for unit in 0..2 {
        kills.add_chests(unit, vec![Some(CHEST); 256]);
    }
    p.set_kills(kills);
    finished_where_he_lies(p, 1.6, true);
}

/// Where the lying men of [`a_finisher_made_for_it_is_struck_from_its_own_reach`]
/// have their chests.
const CHEST: Vec2 = Vec2::new(0.2, -0.8);

/// A man knocked down and killed lying is finished by his killer from
/// `gap` away, striking down at him: with a move made for it (`strike`),
/// else bent over his swing.
fn finished_where_he_lies(mut p: Puppets, gap: f32, strike: bool) {
    let (a, mut b) = melee_pair(Fighter::default(), Fighter::default());
    for _ in 0..30 {
        frame(&mut p, &a, &b);
    }
    // Knocked down, and lying still a moment later.
    let k = (0..4).find(|&k| p.partner[k] != NONE).expect("a pair");
    let down = p.partner[k] as usize;
    p.suffer(down, k, Act::Down);
    while !matches!(p.acting(down), Some((Act::Down, f)) if down_depth(f) >= 1.0) {
        p.advance(FRAME);
    }
    let (lay, facing) = (p.pos[down], p.facing[down]);
    p.slain.push((b.handle, (down % SLOTS) as u8, k as u32));
    b.models -= 1;
    frame(&mut p, &a, &b);
    // His killer stands over him to strike down at him...
    assert_eq!(p.act[k].0, Act::Kill);
    assert!(p.killing[k].finish && p.killing[k].gap == gap);
    let lies = p.corpses().last().unwrap();
    assert!(lies.lying && lies.age < 0.0, "{lies:?}");
    let (mut stooped, mut landed, mut struck) = (0.0_f32, None, false);
    while p.corpses().last().unwrap().age < 1.0 {
        p.advance(FRAME);
        p.pair(|x, y| x != y);
        p.update(&a, 0, FRAME, |s| {
            stooped = stooped.max(s.stoop);
            struck |= matches!(s.fight, Some(Move::Finish { .. }));
        });
        p.update(&b, 1, FRAME, |_| {});
        if p.corpses().last().unwrap().age >= 0.0 {
            // A finishing move strikes at his chest, behind his feet.
            let chest = if strike {
                lay + facing * CHEST.y + Vec2::new(facing.y, -facing.x) * CHEST.x
            } else {
                lay
            };
            landed.get_or_insert(p.pos[k].distance(chest));
        }
    }
    assert_eq!(struck, strike);
    if strike {
        assert_eq!(stooped, 0.0);
    } else {
        assert!(stooped > 0.99, "{stooped}");
    }
    // ...and he lies as he was, not driven or turned.
    let lies = p.corpses().last().unwrap();
    assert!(lies.lying);
    assert!(lies.pos.distance(lay) < 0.2, "{lies:?} {lay}");
    assert_eq!(lies.facing, facing);
    // He stood over him as the blow landed.
    let landed = landed.unwrap();
    assert!((landed - gap).abs() < 0.01, "{landed}");
}

#[test]
fn a_killer_is_warped_onto_his_blow_even_beyond_his_leash() {
    let mut p = Puppets::new(2, 4);
    let (a, mut b) = melee_pair(Fighter::default(), Fighter::default());
    for _ in 0..30 {
        frame(&mut p, &a, &b);
    }
    b.models -= 1;
    frame(&mut p, &a, &b);
    let k = (0..4).find(|&k| p.act[k].0 == Act::Kill).expect("a killer");
    // His man stood further off than his leash lets him go.
    let spot = p.pos[k] + Vec2::new(0.0, -3.0);
    p.killing[k].spot = spot;
    let gap = p.killing[k].gap;
    let lands = p.kill_lands_in(k, 0.0);
    let (mut t, mut at_blow, mut held) = (0.0, None, Vec::new());
    while t < Act::Kill.seconds() - 2.0 * FRAME {
        p.advance(FRAME);
        t += FRAME;
        p.pair(|x, y| x != y);
        let mut men = Vec::new();
        p.update(&a, 0, FRAME, |s| men.push(s));
        p.update(&b, 1, FRAME, |_| {});
        let his = men[k];
        if t >= lands {
            at_blow.get_or_insert(his.pos.distance(spot));
            held.push(his.speed);
        }
    }
    let at_blow = at_blow.unwrap();
    assert!((at_blow - gap).abs() < 0.01, "{at_blow} vs {gap}");
    // Held there, standing, as he follows through.
    assert!(held.iter().skip(1).all(|&v| v < 0.15), "{held:?}");
}

#[test]
fn a_man_killed_during_the_follow_through_waits_for_a_new_blow() {
    let mut p = Puppets::new(2, 4);
    let (a, mut b) = melee_pair(Fighter::default(), Fighter::default());
    for _ in 0..30 {
        frame(&mut p, &a, &b);
    }
    b.models -= 1;
    frame(&mut p, &a, &b);
    let k = (0..4).find(|&k| p.act[k].0 == Act::Kill).expect("a killer");
    // The blow lands; he follows through.
    while !matches!(p.acting(k), Some((Act::Kill, f)) if kill_swing(f) == HELD) {
        frame(&mut p, &a, &b);
    }
    // His next man falls to a fresh swing of his, not on the spot.
    let partner = p.partner[k];
    assert_ne!(partner, NONE, "he has a new man");
    p.slain
        .push((b.handle, (partner as usize % SLOTS) as u8, k as u32));
    b.models -= 1;
    frame(&mut p, &a, &b);
    let newest = p.corpses().last().unwrap();
    assert!(newest.age < 0.0, "{newest:?}");
    assert!(matches!(p.acting(k), Some((Act::Kill, f)) if kill_swing(f) < BLOW_AT));
}

#[test]
fn a_heavy_charge_knocks_men_off_their_feet() {
    let downed = |charger: Mass, foe: Mass| {
        let mut p = Puppets::new(2, 4);
        let (mut a, mut b) = melee_pair(
            Fighter {
                mass: charger,
                ..Fighter::default()
            },
            Fighter {
                mass: foe,
                ..Fighter::default()
            },
        );
        (a.engaged, b.engaged) = (false, false);
        frame(&mut p, &a, &b);
        (a.engaged, b.engaged, a.charge) = (true, true, 60);
        for _ in 0..3 {
            frame(&mut p, &a, &b);
        }
        (SLOTS..SLOTS + 4)
            .filter(|&i| p.act[i].0 == Act::Down)
            .count()
    };
    use Mass::*;
    // Heavy into light: most of the front rank goes down.
    assert!(downed(Heavy, Light) >= 2, "{}", downed(Heavy, Light));
    // Men of a weight only stagger, and so do light men charged by
    // medium ones.
    assert_eq!(downed(Medium, Medium), 0);
    assert_eq!(downed(Medium, Light), 0);
    assert_eq!(downed(Heavy, Heavy), 0);
}

#[test]
fn a_charge_that_ploughs_in_dents_the_line_and_bowls_men_over() {
    // Narrow chargers into the middle of a wide line: where the front
    // rank stands after settling, along the line's facing, and how many
    // of them were knocked down.
    let line = |ploughed: f32| {
        let mut p = Puppets::new(2, 64);
        let mut a = block(0, Vec2::ZERO, Vec2::NEG_Y, true);
        (a.files, a.models) = (2, 4);
        let mut b = block(1, Vec2::new(0.0, -3.2), Vec2::Y, true);
        (b.files, b.models) = (8, 16);
        (a.engaged, b.engaged) = (false, false);
        frame(&mut p, &a, &b);
        // The charge hits home, ploughing in or not.
        (a.engaged, b.engaged, a.charge) = (true, true, 60);
        (b.ploughed, b.ploughed_by) = (ploughed, Some(a.handle));
        for _ in 0..3 {
            frame(&mut p, &a, &b);
        }
        let downed = (SLOTS..SLOTS + 8)
            .filter(|&i| p.act[i].0 == Act::Down)
            .count();
        for _ in 0..120 {
            frame(&mut p, &a, &b);
        }
        let mut front = Vec::new();
        p.update(&b, 1, 0.0, |s| front.push(s.pos.y));
        front.truncate(8);
        (front, downed)
    };
    let ((held, none), (dented, downed)) = (line(0.0), line(1.0));
    let back: Vec<f32> = held.iter().zip(&dented).map(|(h, d)| h - d).collect();
    // Driven in where the charge hit, and not at the ends of the line.
    for k in [3, 4] {
        assert!(back[k] > 1.0, "file {k} gave {back:?}");
    }
    for k in [0, 7] {
        assert!(back[k].abs() < 0.3, "file {k} gave {back:?}");
    }
    // Men of a weight are knocked down only when the charge ploughs in.
    assert_eq!(none, 0);
    assert!(downed >= 2, "{downed}");
}

/// Two regiments 30 tiles apart whose champions fight: champion 0
/// lands the blows of beats 0, 2 and 4 (each costing the other his
/// next swing) and kills champion 1.
fn champions_called() -> (Block, Block, Challenge) {
    let a = block(0, Vec2::new(0.0, 30.0), Vec2::NEG_Y, false);
    let b = block(1, Vec2::ZERO, Vec2::Y, false);
    let c = Challenge {
        champions: [a.handle, b.handle],
        spot: gc_fixed::FxVec2::from_ints(0, 15),
        sides: [0, 1],
        called: 0,
        meet: 100,
        beats: 5,
        landed: 0b10101,
        winner: Some(0),
        abandoned: None,
    };
    (a, b, c)
}

#[test]
fn a_general_stands_out_his_men_cheer_his_speech_and_flinch_when_he_falls() {
    let mut p = Puppets::new(2, 4);
    let mut a = block(0, Vec2::ZERO, Vec2::NEG_Y, false);
    a.general = Some(5);
    let b = block(1, Vec2::new(10.0, 0.0), Vec2::NEG_Y, false);
    let mut g = General {
        party: 0,
        regiment: a.handle,
        at: gc_fixed::FxVec2::ZERO,
        picked: 0,
        spoke: None,
        fell: None,
        hero: false,
    };
    let tick = TICKS_PER_SECOND as f32 * FRAME;
    let frame = |p: &mut Puppets, a: &Block, g: &General, now: f32| {
        p.advance(FRAME);
        p.generals(core::iter::once(g), now);
        let mut out = Vec::new();
        p.update(a, 0, FRAME, |s| out.push(s));
        p.update(&b, 0, FRAME, |s| out.push(s));
        out
    };
    let out = frame(&mut p, &a, &g, 0.0);
    let generals: Vec<usize> = (0..out.len()).filter(|&k| out[k].general).collect();
    assert_eq!(generals, [5], "only he is drawn as the general");
    assert!(out.iter().all(|s| s.fight.is_none()));
    // He speaks: he raises his weapon at once, and most of the men of
    // both his regiments (they are near him) cheer within a few seconds.
    g.spoke = Some(20);
    let mut now = 20.0;
    let mut cheered = [false; 16];
    while now < 20.0 + 5.0 * TICKS_PER_SECOND as f32 {
        let out = frame(&mut p, &a, &g, now);
        if now < 20.0 + tick {
            assert_eq!(out[5].fight, Some(Move::Cheer));
        }
        for (k, s) in out.iter().enumerate() {
            cheered[k] |= s.fight == Some(Move::Cheer);
        }
        now += tick;
    }
    let count = cheered.iter().filter(|&&c| c).count();
    assert!((8..16).contains(&count), "{count} cheered");
    // He falls: a moment later every man near him flinches.
    g.fell = Some(400);
    a.general = None;
    let out = frame(&mut p, &a, &g, 400.0 + 0.5 * TICKS_PER_SECOND as f32);
    assert!(
        out.iter()
            .all(|s| matches!(s.fight, Some(Move::Stagger(_))) && !s.general)
    );
}

#[test]
fn champions_run_out_fight_and_the_loser_falls() {
    let mut p = Puppets::new(2, 4);
    let (a, mut b, c) = champions_called();
    let tick = TICKS_PER_SECOND as f32 * FRAME;
    let mut now = -tick;
    let mut seen = Vec::new();
    let step = |p: &mut Puppets, a: &Block, b: &Block, now: f32| {
        p.advance(FRAME);
        p.champions((now >= 0.0).then_some(&c), now);
        let mut out = Vec::new();
        p.update(a, 0, FRAME, |s| out.push(s));
        p.update(b, 1, FRAME, |s| out.push(s));
        out
    };
    // Settle in the ranks, then the challenge is called.
    while now < c.meet as f32 {
        seen = step(&mut p, &a, &b, now);
        now += tick;
    }
    let [x, y] = p.duel.unwrap().champion.map(|i| i as usize);
    assert_eq!((x / SLOTS, y / SLOTS), (0, 1));
    // They have run out and face each other at the spot.
    let sx = seen[x];
    assert!(sx.pos.distance(Vec2::new(0.0, 15.5)) < 0.3, "{:?}", sx.pos);
    assert!(
        p.pos[y].distance(Vec2::new(0.0, 14.5)) < 0.3,
        "{:?}",
        p.pos[y]
    );
    assert!(sx.facing.dot(Vec2::NEG_Y) > 0.9);
    // Beat by beat: 0 swings and lands, 1 reels and loses his swing, ...
    let mut moves = [vec![None], vec![None]];
    while now < c.ends() as f32 {
        let out = step(&mut p, &a, &b, now);
        moves[0].push(out[x % SLOTS].fight);
        moves[1].push(out[8 + y % SLOTS].fight);
        now += tick;
    }
    let swings = |m: &[Option<Move>]| {
        m.windows(2)
            .filter(|w| {
                matches!(w[1], Some(Move::Swing { .. }))
                    && !matches!(w[0], Some(Move::Swing { .. }))
            })
            .count()
    };
    assert_eq!(swings(&moves[0]), 3, "{:?}", moves[0]);
    assert_eq!(swings(&moves[1]), 0, "a reeling man swung: {:?}", moves[1]);
    assert!(moves[1].iter().any(|m| matches!(m, Some(Move::Stagger(_)))));
    // The simulation takes the loser as the last blow lands: he falls at
    // the spot, facing his killer, and the winner cheers.
    b.models -= 1;
    let out = step(&mut p, &a, &b, now);
    let corpse = p.corpses().next().expect("the loser fell");
    assert!(
        corpse.pos.distance(Vec2::new(0.0, 14.5)) < 0.3,
        "{corpse:?}"
    );
    assert_eq!(corpse.owner, 1);
    assert!(corpse.facing.dot(Vec2::Y) > 0.9, "{corpse:?}");
    assert_eq!(out[x % SLOTS].fight, Some(Move::Cheer));
    // Then he walks back to his place in the ranks.
    for _ in 0..(CHEER_SECONDS / FRAME) as usize + 10 {
        now += tick;
        step(&mut p, &a, &b, now);
    }
    assert!(p.champion_of(0).is_none());
    for _ in 0..600 {
        now += tick;
        step(&mut p, &a, &b, now);
    }
    assert!(p.pos[x].distance(a.centre) < 3.0, "{:?}", p.pos[x]);
}

#[test]
fn a_champion_can_end_his_duel_with_a_matched_kill() {
    const KILL: KillTiming = KillTiming {
        seconds: 1.8,
        contact: 0.3,
        reach: 1.4,
    };
    let mut p = with_a_kill(KILL);
    let (a, mut b, c) = champions_called();
    let tick = TICKS_PER_SECOND as f32 * FRAME;
    let mut now = -tick;
    let step = |p: &mut Puppets, a: &Block, b: &Block, now: f32| {
        p.advance(FRAME);
        p.champions((now >= 0.0).then_some(&c), now);
        let mut out = Vec::new();
        p.update(a, 0, FRAME, |s| out.push(s));
        p.update(b, 1, FRAME, |s| out.push(s));
        out
    };
    let lead = KILL.contact * KILL.seconds * TICKS_PER_SECOND as f32;
    let ends = c.ends() as f32;
    while now < c.meet as f32 {
        step(&mut p, &a, &b, now);
        now += tick;
    }
    let [x, y] = p.duel.unwrap().champion.map(|i| i as usize % SLOTS);
    let mut last = Vec::new();
    while now < ends {
        let out = step(&mut p, &a, &b, now);
        let (w, l) = (out[x].fight, out[8 + y].fight);
        if now >= ends - lead + tick {
            // The winner winds up his half and the loser plays his.
            assert!(
                matches!(w, Some(Move::Kill { pair: 0, .. })),
                "{now}: {w:?}"
            );
            assert!(
                matches!(l, Some(Move::Killed { pair: 0, .. })),
                "{now}: {l:?}"
            );
        } else if now < ends - lead - tick {
            assert!(!matches!(w, Some(Move::Kill { .. })), "{now}: {w:?}");
        }
        last = vec![out[x], out[8 + y]];
        now += tick;
    }
    // He stepped back to the kill's reach as he wound up.
    let apart = last[0].pos.distance(last[1].pos);
    assert!((apart - KILL.reach).abs() < 0.02, "{apart}");
    // The loser falls as the blow lands, playing on the kill's half.
    b.models -= 1;
    let out = step(&mut p, &a, &b, now);
    let corpse = p.corpses().next().expect("the loser fell");
    assert_eq!(corpse.kill, Some(0));
    assert!(corpse.age.abs() < 2.0 * FRAME, "{corpse:?}");
    let x = p.duel.unwrap().champion[0] as usize % SLOTS;
    assert!(
        matches!(out[x].fight, Some(Move::Kill { .. })),
        "{:?}",
        out[x].fight
    );
    // He plays his half out, then cheers.
    let tail = (1.0 - KILL.contact) * KILL.seconds;
    for _ in 0..((tail / FRAME) as usize + 2) {
        now += tick;
        step(&mut p, &a, &b, now);
    }
    let out = step(&mut p, &a, &b, now + tick);
    assert_eq!(out[x].fight, Some(Move::Cheer));
    // And cheers where he stands, not walking back up to the body.
    let body = p.corpses().next().expect("the loser lies").pos;
    assert!((out[x].pos.distance(body) - KILL.reach).abs() < 0.05);
}

#[test]
fn soldiers_fall_around_a_champion_still_fighting() {
    let mut p = Puppets::new(2, 4);
    let (a, b, c) = champions_called();
    let mut a = a;
    p.champions(None, 0.0);
    p.advance(FRAME);
    p.update(&a, 0, FRAME, |_| {});
    p.update(&b, 1, FRAME, |_| {});
    p.champions(Some(&c), 110.0);
    let x = p.duel.unwrap().champion[0];
    for lost in 1..=4 {
        a.models -= 1;
        p.advance(FRAME);
        p.update(&a, 0, FRAME, |_| {});
        assert_eq!(p.corpses().count(), lost);
        assert!(
            p.corpses()
                .all(|c| c.pos.distance(Vec2::new(0.0, 15.5)) > 1.0)
        );
        assert_eq!(p.duel.unwrap().champion[0], x);
    }
}

#[test]
fn a_stance_ripples_back_through_the_ranks() {
    use Stance::{Guarded, None};
    for (was, now) in [(None, Guarded), (Guarded, None)] {
        assert_eq!(stance_at(was, now, 0.0, 0.0), now, "the front rank first");
        assert_eq!(stance_at(was, now, 0.1, 2.0), was);
        assert_eq!(stance_at(was, now, 0.1, 1.0), now);
        assert_eq!(stance_at(was, now, 9.0, 7.0), now);
    }
}

/// Reference implementation of the original quadratic pairing algorithm,
/// used to verify exact partner equivalence with the spatial hash.
fn brute_force_pair(p: &Puppets, hostile: impl Fn(u8, u8) -> bool) -> Vec<u32> {
    let mut partner = p.partner.clone();
    let mut paired = p.paired.clone();
    let mut marked = vec![0u8; p.partner.len()];
    let mut fighting = Vec::new();
    for r in 0..p.owner.len() {
        if p.live(r) && p.engaged[r] {
            fighting.push(r);
            paired[r] = true;
        } else if paired[r] {
            partner[r * SLOTS..(r + 1) * SLOTS].fill(NONE);
            paired[r] = false;
        }
    }
    let foes_near = |a: usize| -> Vec<usize> {
        fighting
            .iter()
            .copied()
            .filter(|&b| {
                b != a
                    && hostile(p.player[a], p.player[b])
                    && p.centre[a].distance_squared(p.centre[b])
                        <= DUEL_REGIMENT_RANGE * DUEL_REGIMENT_RANGE
            })
            .collect()
    };
    for &a in &fighting {
        let near = foes_near(a);
        let band = if near.is_empty() { 0 } else { p.band(a) };
        for k in 0..SLOTS {
            let i = a * SLOTS + k;
            let j = partner[i];
            let ok = k < band && j != NONE && {
                let j = j as usize;
                let b = j / SLOTS;
                b != a
                    && near.contains(&b)
                    && j % SLOTS < p.front(b)
                    && p.pos[i].distance_squared(p.pos[j])
                        <= (DUEL_KEEP + p.stand_offs(a, b)).powi(2)
            };
            if !ok {
                partner[i] = NONE;
            } else {
                marked[j as usize] = marked[j as usize].saturating_add(1);
            }
        }
    }
    for &a in &fighting {
        let near = foes_near(a);
        if near.is_empty() {
            continue;
        }
        for k in 0..p.band(a) {
            let i = a * SLOTS + k;
            if partner[i] == NONE {
                let mut best = (NONE, f32::INFINITY);
                for &b in &near {
                    let reach = (DUEL_REACH + p.stand_offs(a, b)).powi(2);
                    for (offset, &mark) in
                        marked[b * SLOTS..b * SLOTS + p.front(b)].iter().enumerate()
                    {
                        let j = b * SLOTS + offset;
                        let d = p.pos[i].distance_squared(p.pos[j]);
                        if d >= reach {
                            continue;
                        }
                        let m = f32::from(mark);
                        let score = d + CROWD * m * m;
                        if score < best.1 {
                            best = (j as u32, score);
                        }
                    }
                }
                partner[i] = best.0;
                if best.0 != NONE {
                    marked[best.0 as usize] = marked[best.0 as usize].saturating_add(1);
                }
            }
        }
    }
    partner
}

#[test]
fn spatial_hash_pairing_matches_brute_force() {
    let mut p = Puppets::new(10, 16);
    let mut kills = Kills::default();
    kills.add_stand_off(1, 0.9);
    kills.add_stand_off(2, 1.4);
    p.set_kills(kills);

    // Place engaged regiments across negative, origin, and large
    // coordinates, plus an out-of-range enemy, an ally, and a non-engaged
    // regiment, and a symmetric tie configuration.
    let configs: [(u32, u8, u16, Vec2, Vec2, bool, bool); 9] = [
        // Negative coordinates, with stand-off unit 1 vs unit 2.
        (0, 0, 1, Vec2::new(-12.0, -8.0), Vec2::Y, true, true),
        (1, 1, 2, Vec2::new(-12.0, -4.5), Vec2::NEG_Y, true, false),
        // Exact tie: regiment 2 faces two enemies (3 and 4) equidistant.
        (2, 0, 0, Vec2::new(0.0, 0.0), Vec2::Y, true, false),
        (3, 1, 0, Vec2::new(-1.0, 1.5), Vec2::NEG_Y, true, false),
        (4, 1, 0, Vec2::new(1.0, 1.5), Vec2::NEG_Y, true, false),
        // Large coordinates.
        (5, 0, 2, Vec2::new(10_000.0, -5_000.0), Vec2::X, true, false),
        (
            6,
            1,
            1,
            Vec2::new(10_003.2, -5_000.0),
            Vec2::NEG_X,
            true,
            false,
        ),
        // Friendly regiment nearby (must not pair with player 0).
        (7, 0, 0, Vec2::new(0.0, 1.2), Vec2::NEG_Y, true, false),
        // Out of DUEL_REGIMENT_RANGE from everyone else.
        (8, 1, 0, Vec2::new(50.0, 50.0), Vec2::NEG_Y, true, false),
    ];

    let mut blocks: Vec<(Block, u8)> = configs
        .into_iter()
        .map(|(idx, owner, unit, centre, facing, engaged, reach)| {
            let mut b = block(idx, centre, facing, engaged);
            b.unit = unit;
            b.fighter.reach = reach;
            if idx == 3 || idx == 4 {
                b.models = 1;
                b.files = 1;
            }
            (b, owner)
        })
        .collect();

    // Populate positions and verify identical pairing across several
    // frames (initial pairing, partner retention, movement, and disengagement).
    for step in 0..5 {
        p.advance(FRAME);
        for (b, owner) in &mut blocks {
            if step == 2 {
                // Shift regiments slightly to break some existing pairs and
                // force re-pairing.
                b.centre += b.facing * 0.8;
            }
            if step == 4 && b.handle.index == 4 {
                b.engaged = false;
            }
            p.update(b, *owner, FRAME, |_| {});
        }
        // Force exact equidistant tie positions for regiment 2's front man
        // against regiments 3 and 4's front men on step 0.
        if step == 0 {
            p.pos[2 * SLOTS] = Vec2::new(0.0, 0.0);
            p.pos[3 * SLOTS] = Vec2::new(-1.0, 1.0);
            p.pos[4 * SLOTS] = Vec2::new(1.0, 1.0);
        }
        let expected = brute_force_pair(&p, |a, b| a != b);
        p.pair(|a, b| a != b);
        assert_eq!(p.partner, expected, "mismatch on step {step}");
        // Also verify the tie broke to the smaller soldier index (reg 3 < reg 4).
        if step == 0 {
            assert_eq!(p.partner[2 * SLOTS], (3 * SLOTS) as u32);
        }
    }
}

#[test]
fn pair_does_not_allocate_and_clears_buckets() {
    let mut p = Puppets::new(16, 16);
    let mut blocks = Vec::new();
    for r in 0..16u32 {
        let side = (r % 2) as u8;
        let x = (r / 2) as f32 * 4.0;
        let y = if side == 0 { 0.0 } else { 1.8 };
        let facing = if side == 0 { Vec2::Y } else { Vec2::NEG_Y };
        blocks.push((block(r, Vec2::new(x, y), facing, true), side));
    }
    p.advance(FRAME);
    for (b, owner) in &blocks {
        p.update(b, *owner, FRAME, |_| {});
    }

    let before = (
        p.fighting.as_ptr(),
        p.fighting.capacity(),
        p.pair_head.as_ptr(),
        p.pair_head.capacity(),
        p.pair_next.as_ptr(),
        p.pair_next.capacity(),
        p.pair_cell.as_ptr(),
        p.pair_cell.capacity(),
        p.pair_touched.as_ptr(),
        p.pair_touched.capacity(),
    );

    // Frame 1: all soldiers unpaired (builds and clears spatial hash).
    p.pair(|a, b| a != b);
    assert!(p.pair_touched.is_empty());
    assert!(p.pair_head.iter().all(|&h| h == NONE));

    // Frame 2: existing partners hold (lazy path skips building hash).
    p.advance(FRAME);
    for (b, owner) in &blocks {
        p.update(b, *owner, FRAME, |_| {});
    }
    p.pair(|a, b| a != b);
    assert!(p.pair_touched.is_empty());
    assert!(p.pair_head.iter().all(|&h| h == NONE));

    let after = (
        p.fighting.as_ptr(),
        p.fighting.capacity(),
        p.pair_head.as_ptr(),
        p.pair_head.capacity(),
        p.pair_next.as_ptr(),
        p.pair_next.capacity(),
        p.pair_cell.as_ptr(),
        p.pair_cell.capacity(),
        p.pair_touched.as_ptr(),
        p.pair_touched.capacity(),
    );
    assert_eq!(before, after, "pair() must not reallocate scratch buffers");
}
