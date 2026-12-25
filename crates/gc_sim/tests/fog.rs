//! Fog of war in Conquest (docs/20-ambushes.md, "Fog of war and line of
//! sight"): regiments and buildings see so far and no further, buildings
//! stay known once seen, and coming into sight is no ambush.

use gc_fixed::{Fx, FxVec2};
use gc_sim::nav::CELLS_PER_TILE;
use gc_sim::scenario::{DRILL_UNITS, NORTH};
use gc_sim::structures::{Armour, Role};
use gc_sim::vision::{SIGHT, SIGHT_EVERY};
use gc_sim::{
    BuildingStats, Capacities, Command, ConquestSetup, MatchSetup, PlayerCommand, RegimentHandle,
    StructureHandle, TICKS_PER_SECOND, UnitStats, Victories, World,
};

const HALL: u16 = 0;
const HOUSE: u16 = 1;
const TILES: i32 = 128;

fn buildings() -> [BuildingStats; 2] {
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
        twist: gc_sim::structures::WallTwist::None,
        trap: gc_sim::structures::Trap::None,
    };
    let house = BuildingStats {
        role: Role::Housing,
        ..hall
    };
    [hall, house]
}

/// An open map 128 tiles across in Conquest, played for `victories`.
fn conquest(victories: Victories) -> World {
    with_units(victories, &[DRILL_UNITS[0]])
}

/// The same with `units` to field.
fn with_units(victories: Victories, units: &[UnitStats]) -> World {
    let side = TILES as usize * CELLS_PER_TILE as usize;
    let nav = vec![1u8; side * side];
    let mut w = World::new(&MatchSetup {
        seed: 4,
        capacities: Capacities { regiments: 16 },
        units,
        map_tiles: TILES as u32,
        nav: &nav,
        teams: &[],
        ground: gc_sim::Ground::FLAT,
        champions: false,
        sky: gc_sim::Sky::STILL,
        generals: true,
    });
    assert!(w.conquest(&ConquestSetup {
        buildings: &buildings(),
        structures: 16,
        victories,
        ..ConquestSetup::default()
    }));
    w
}

/// Played for Annihilation, so in fog, with no Heart to hold.
const ANNIHILATION: Victories = Victories {
    annihilation: true,
    heart: false,
};

fn fogged() -> World {
    conquest(ANNIHILATION)
}

fn order(w: &mut World, player: u8, command: Command) -> bool {
    w.tick(&[PlayerCommand { player, command }])
        .commands_applied
        == 1
}

fn spawn(w: &mut World, player: u8, x: i32, y: i32) -> RegimentHandle {
    spawn_as(w, player, 0, x, y)
}

fn spawn_as(w: &mut World, player: u8, unit: u16, x: i32, y: i32) -> RegimentHandle {
    let before: Vec<_> = w.regiments.iter().map(|r| r.handle).collect();
    assert!(order(
        w,
        player,
        Command::SpawnRegiment {
            unit,
            position: FxVec2::from_ints(x, y),
            facing: NORTH,
        },
    ));
    (w.regiments.iter())
        .map(|r| r.handle)
        .find(|h| !before.contains(h))
        .unwrap()
}

fn put_up(w: &mut World, player: u8, building: u16, x: i16, y: i16) -> StructureHandle {
    assert!(order(
        w,
        player,
        Command::SpawnStructure {
            building,
            tile: (x, y),
            turn: 0,
        },
    ));
    (w.structures().unwrap().iter())
        .find(|v| v.tile == (i32::from(x), i32::from(y)))
        .unwrap()
        .handle
}

fn march(w: &mut World, player: u8, regiment: RegimentHandle, x: i32, y: i32) {
    assert!(order(
        w,
        player,
        Command::MoveTo {
            regiment,
            target: FxVec2::from_ints(x, y),
            facing: None,
            files: 0,
            pace: Fx::ZERO,
            brigade: 0,
        },
    ));
}

fn run(w: &mut World, ticks: u32) {
    for _ in 0..ticks {
        w.tick(&[]);
    }
}

/// Ticks until `done`, up to `most`.
fn until(w: &mut World, most: u32, done: impl Fn(&World) -> bool) -> u32 {
    for t in 1..=most {
        w.tick(&[]);
        if done(w) {
            return t;
        }
    }
    panic!("not done in {most} ticks");
}

fn seen_by(w: &World, h: StructureHandle, party: u8) -> bool {
    w.structures().unwrap().get(h).unwrap().seen_by(party)
}

#[test]
fn a_regiment_sees_so_far_and_no_further() {
    let mut w = fogged();
    assert!(w.fog());
    let ours = spawn(&mut w, 0, 20, 64);
    let theirs = spawn(&mut w, 1, 110, 64);
    run(&mut w, 2);
    assert!(!w.sees(0, theirs) && !w.sees(1, ours));
    assert!(w.sees(0, ours), "a side sees its own");
    march(&mut w, 1, theirs, 45, 64);
    until(&mut w, 60 * TICKS_PER_SECOND, |w| w.sees(0, theirs));
    // Each regiment is looked round on its own tick, a few apart.
    run(&mut w, SIGHT_EVERY);
    assert!(w.sees(1, ours), "sight works both ways");
    // Out of sight again: unseen once the sighting lingers out.
    march(&mut w, 1, theirs, 120, 64);
    until(&mut w, 60 * TICKS_PER_SECOND, |w| !w.sees(0, theirs));
}

#[test]
fn a_regiment_placed_in_sight_is_seen_at_once() {
    // Each regiment is looked round on its own tick, but a new one on
    // the tick it is placed (placing takes a tick here), so it is never
    // unseen by a side with it in sight.
    let mut w = fogged();
    let ours = spawn(&mut w, 0, 20, 64);
    let theirs = spawn(&mut w, 1, 30, 64);
    assert!(w.sees(0, theirs));
    run(&mut w, SIGHT_EVERY);
    assert!(w.sees(1, ours));
}

#[test]
fn the_sandbox_sees_everything() {
    let mut w = conquest(Victories::default());
    assert!(!w.fog());
    spawn(&mut w, 0, 20, 64);
    let theirs = spawn(&mut w, 1, 110, 64);
    run(&mut w, 2);
    assert!(w.sees(0, theirs));
    let hall = put_up(&mut w, 1, HALL, 100, 100);
    assert!(seen_by(&w, hall, 0));
}

#[test]
fn a_building_keeps_watch_round_itself() {
    let mut w = fogged();
    put_up(&mut w, 0, HOUSE, 20, 20);
    let near = spawn(&mut w, 1, 21, 36);
    let far = spawn(&mut w, 1, 21, 80);
    run(&mut w, 2);
    assert!(w.sees(0, near));
    assert!(!w.sees(0, far));
}

#[test]
fn an_enemy_building_is_known_once_seen() {
    let mut w = fogged();
    let scout = spawn(&mut w, 0, 20, 20);
    let hall = put_up(&mut w, 1, HALL, 100, 100);
    run(&mut w, 2);
    assert!(!seen_by(&w, hall, 0));
    assert!(seen_by(&w, hall, 1));
    // An attack order needs a building its side has seen.
    let attack = Command::AttackStructure {
        regiment: scout,
        structure: hall,
    };
    assert!(!order(&mut w, 0, attack));
    march(&mut w, 0, scout, 80, 100);
    until(&mut w, 60 * TICKS_PER_SECOND, |w| seen_by(w, hall, 0));
    march(&mut w, 0, scout, 10, 10);
    run(&mut w, 30 * TICKS_PER_SECOND);
    assert!(seen_by(&w, hall, 0), "it stays known");
    assert!(order(&mut w, 0, attack));
}

/// A hall of party 1's at (100, 100) that party 0's scout has seen, and the
/// scout, gone home since.
fn seen_and_left(w: &mut World) -> (RegimentHandle, StructureHandle) {
    let scout = spawn(w, 0, 20, 20);
    // (So that party 1 has something left.)
    spawn(w, 1, 120, 20);
    let hall = put_up(w, 1, HALL, 100, 100);
    march(w, 0, scout, 80, 100);
    until(w, 60 * TICKS_PER_SECOND, |w| seen_by(w, hall, 0));
    march(w, 0, scout, 10, 10);
    run(w, 40 * TICKS_PER_SECOND);
    (scout, hall)
}

fn knows(w: &World, party: u8, h: StructureHandle) -> bool {
    let s = w.structures().unwrap();
    let recalled = s.recall(party, h).is_some();
    assert_eq!(recalled, s.known(party).any(|v| v.handle == h));
    recalled
}

fn raze(w: &mut World, structure: StructureHandle) {
    assert!(order(w, 1, Command::RemoveStructure { structure }));
    assert!(w.structures().unwrap().get(structure).is_none());
}

#[test]
fn a_building_gone_out_of_sight_is_remembered_till_the_spot_is_seen() {
    let mut w = fogged();
    let (scout, hall) = seen_and_left(&mut w);
    let never = put_up(&mut w, 1, HOUSE, 60, 120);
    let as_seen = w.structures().unwrap().get(hall).unwrap();
    raze(&mut w, hall);
    raze(&mut w, never);
    assert!(knows(&w, 0, hall), "nobody told party 0");
    assert!(!knows(&w, 1, hall), "its owner knows");
    assert!(!knows(&w, 0, never), "it never saw this one");
    assert_eq!(
        w.structures().unwrap().recall(0, hall).unwrap().tile,
        as_seen.tile
    );
    run(&mut w, 60 * TICKS_PER_SECOND);
    assert!(knows(&w, 0, hall), "and it goes on not knowing");
    march(&mut w, 0, scout, 80, 100);
    until(&mut w, 60 * TICKS_PER_SECOND, |w| !knows(w, 0, hall));
    let at = w.regiments.get(scout).unwrap().position;
    assert!(at.x > Fx::from_int(60), "it had to come and see: {at:?}");
}

#[test]
fn a_building_seen_to_go_is_not_remembered() {
    let mut w = fogged();
    let hall = put_up(&mut w, 1, HALL, 100, 100);
    spawn(&mut w, 0, 90, 100);
    until(&mut w, SIGHT_EVERY + 1, |w| seen_by(w, hall, 0));
    raze(&mut w, hall);
    assert!(!knows(&w, 0, hall));
}

/// An order against a building that is gone gives nothing away: it is taken
/// as for a standing one, and one under way when the building falls goes on.
#[test]
fn an_attack_on_a_building_that_is_gone_marches_there_to_see() {
    for fell_first in [true, false] {
        let mut w = fogged();
        let (scout, hall) = seen_and_left(&mut w);
        let attack = Command::AttackStructure {
            regiment: scout,
            structure: hall,
        };
        let climb = w.climb_check(scout, hall);
        if fell_first {
            raze(&mut w, hall);
        }
        assert_eq!(w.climb_check(scout, hall), climb, "asking doesn't tell");
        assert!(order(&mut w, 0, attack));
        run(&mut w, 2 * TICKS_PER_SECOND);
        if !fell_first {
            raze(&mut w, hall);
        }
        run(&mut w, 2 * TICKS_PER_SECOND);
        assert_eq!(w.siege_target(scout), Some(hall), "{fell_first}");
        until(&mut w, 60 * TICKS_PER_SECOND, |w| {
            w.siege_target(scout).is_none()
        });
        assert!(!knows(&w, 0, hall), "it stopped once it saw ({fell_first})");
        let at = w.regiments.get(scout).unwrap().position;
        assert!(at.x > Fx::from_int(60), "{at:?}");
        run(&mut w, 5 * TICKS_PER_SECOND);
        let since = w.regiments.get(scout).unwrap().position;
        let on = (since - at).length_sq_raw();
        let few = u64::from(Fx::from_int(4).raw().unsigned_abs());
        assert!(on <= few * few, "it stands: {at:?} then {since:?}");
        // Now it is known to be gone, there is nothing to attack.
        assert!(!order(&mut w, 0, attack));
    }
}

/// Whoever shoots a building down knows it, though nobody on their side sees
/// the spot: the others shooting with them stay where they are.
#[test]
fn a_building_shot_down_out_of_sight_is_known_to_be_gone() {
    let long = UnitStats {
        range: Fx::from_int(60),
        missile_damage: 200,
        ..DRILL_UNITS[2]
    };
    let mut w = with_units(ANNIHILATION, &[DRILL_UNITS[0], long]);
    let (_, hall) = seen_and_left(&mut w);
    let archers = [90, 110].map(|y| spawn_as(&mut w, 0, 1, 50, y));
    for regiment in archers {
        assert!(order(
            &mut w,
            0,
            Command::AttackStructure {
                regiment,
                structure: hall,
            },
        ));
    }
    until(&mut w, 600 * TICKS_PER_SECOND, |w| {
        let stands = w.structures().unwrap().get(hall);
        assert!(!stands.is_some_and(|v| w.sees_building(0, &v)));
        stands.is_none()
    });
    assert!(!knows(&w, 0, hall), "they knocked it down");
    run(&mut w, 10 * TICKS_PER_SECOND);
    for h in archers {
        let at = w.regiments.get(h).unwrap().position;
        assert!(at.x < Fx::from_int(54), "it stayed: {at:?}");
    }
}

#[test]
fn coming_into_sight_is_no_ambush() {
    let mut w = fogged();
    let ours = spawn(&mut w, 0, 20, 64);
    let theirs = spawn(&mut w, 1, 110, 64);
    march(&mut w, 1, theirs, 40, 64);
    until(&mut w, 60 * TICKS_PER_SECOND, |w| w.sees(1, ours));
    assert!(order(
        &mut w,
        1,
        Command::Attack {
            regiment: theirs,
            target: ours,
        },
    ));
    for _ in 0..60 * TICKS_PER_SECOND {
        w.tick(&[]);
        assert!(w.ambushes().is_empty());
        if w.regiments.get(theirs).is_some_and(|r| r.engaged) {
            return;
        }
    }
    panic!("never met");
}

#[test]
fn a_side_looks_round_from_its_regiments_and_buildings() {
    let mut w = fogged();
    spawn(&mut w, 0, 20, 64);
    put_up(&mut w, 0, HOUSE, 30, 30);
    spawn(&mut w, 1, 110, 64);
    let mut looks = Vec::new();
    w.looks(0, &mut looks);
    assert_eq!(looks.len(), 2);
    assert!(looks.iter().all(|l| l.reach > Role::Housing.sight()));
    assert!(looks[0].reach > SIGHT);
    assert!(looks[1].eyes > looks[0].eyes, "a house looks out higher up");
}

#[test]
fn archers_shoot_as_far_as_their_side_sees() {
    // Archers that carry further than sight, shooting at what a friend
    // sees: out of their target's sight is not hidden, so they loose.
    let long = UnitStats {
        range: Fx::from_int(60),
        ..DRILL_UNITS[2]
    };
    let mut w = with_units(ANNIHILATION, &[long, DRILL_UNITS[0]]);
    let archers = spawn(&mut w, 0, 20, 64);
    spawn_as(&mut w, 0, 1, 75, 40);
    let theirs = spawn_as(&mut w, 1, 1, 75, 64);
    run(&mut w, 2);
    assert!(w.sees(0, theirs), "a friend sees them");
    assert!(!w.sees(1, archers), "they can't see the archers");
    let before = w.regiments.get(theirs).unwrap().models;
    until(&mut w, 30 * TICKS_PER_SECOND, |w| {
        w.regiments.get(theirs).is_none_or(|r| r.models < before)
    });
}

#[test]
fn a_flyer_sees_further_than_the_rest() {
    let flyer = UnitStats {
        tricks: gc_sim::tricks::HIGH_WATCH,
        ..DRILL_UNITS[0]
    };
    let mut w = with_units(ANNIHILATION, &[DRILL_UNITS[0], flyer]);
    let foot = spawn_as(&mut w, 0, 0, 20, 64);
    let theirs = spawn(&mut w, 1, 64, 64);
    let hall = put_up(&mut w, 1, HALL, 62, 70);
    run(&mut w, 2 * SIGHT_EVERY);
    assert!(!w.sees(0, theirs) && !seen_by(&w, hall, 0), "44 tiles off");
    assert!(order(&mut w, 0, Command::RemoveRegiment { regiment: foot }));
    let high = spawn_as(&mut w, 0, 1, 20, 64);
    run(&mut w, 2 * SIGHT_EVERY);
    assert!(w.sees(0, theirs) && seen_by(&w, hall, 0));
    assert!(!w.sees(1, high), "and isn't seen back");
    let mut looks = Vec::new();
    w.looks(0, &mut looks);
    assert!(looks[0].reach > gc_sim::tricks::HIGH_SIGHT);
}

#[test]
fn some_troops_have_a_way_with_buildings() {
    // What six regiments' worth of blows takes off a hall, and brings in.
    let strike = |tricks| {
        let troop = UnitStats {
            tricks,
            melee_damage: 20,
            ..DRILL_UNITS[0]
        };
        let mut w = with_units(Victories::default(), &[troop]);
        let me = spawn(&mut w, 0, 50, 60);
        let hall = put_up(&mut w, 1, HALL, 50, 50);
        let grub = |w: &World| w.bank(0).unwrap().grub;
        let before = grub(&w);
        assert!(order(
            &mut w,
            0,
            Command::AttackStructure {
                regiment: me,
                structure: hall,
            },
        ));
        let mut hp = 0;
        for _ in 0..12 * TICKS_PER_SECOND {
            let Some(v) = w.structures().unwrap().get(hall) else {
                hp = 0;
                break;
            };
            hp = v.hp;
            w.tick(&[]);
        }
        (3000 - hp, grub(&w) - before)
    };
    let (plain, none) = strike(0);
    assert!(plain > 0 && none == 0, "{plain} {none}");
    let (loud, _) = strike(gc_sim::tricks::SONIC_BEAM);
    assert_eq!(loud, (plain * 3).min(3000));
    // Half the hall's 400 Grub for all of it.
    let (same, taken) = strike(gc_sim::tricks::REPOSSESS);
    assert_eq!(same, plain);
    let due = plain * 200 / 3000;
    assert!(taken.abs_diff(due) <= 1, "{taken} of {due}");
}
