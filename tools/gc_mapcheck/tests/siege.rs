//! The siege checks (docs/48, stage 2): a plain siege map passes, and each
//! thing an author can get wrong is caught.

use gc_mapcheck::{MapDef, check};

const SIEGE: &str = include_str!("fixtures/siege.ron");

fn errors_of(text: &str) -> Vec<String> {
    check(&MapDef::parse(text).unwrap()).errors
}

/// The fixture with one piece of text swapped; the piece must be there.
fn edited(from: &str, to: &str) -> Vec<String> {
    assert!(SIEGE.contains(from), "the fixture no longer has {from:?}");
    errors_of(&SIEGE.replace(from, to))
}

fn has(errors: &[String], what: &str) -> bool {
    errors.iter().any(|e| e.contains(what))
}

#[test]
fn a_plain_siege_map_checks_clean() {
    let r = check(&MapDef::parse(SIEGE).unwrap());
    assert!(r.ok(), "{:?}", r.errors);
    assert!(
        r.notes.iter().any(|n| n.starts_with("siege: 3 v 2 starts")),
        "{:?}",
        r.notes
    );
}

#[test]
fn a_camp_in_reach_of_the_walls_is_an_error() {
    let e = edited(
        "attacker_starts: [(128, 230),",
        "attacker_starts: [(128, 150),",
    );
    assert!(has(&e, "within 50 tiles"), "{e:?}");
}

#[test]
fn a_siege_has_one_last_objective_in_act_three() {
    let e = edited(
        "label: \"The Keep\", held: true",
        "label: \"The Keep\", last: true, held: true",
    );
    assert!(has(&e, "2 last objectives"), "{e:?}");
    let e = edited(
        "act: 3, label: \"The Hall\", last: true",
        "act: 2, label: \"The Hall\", last: true",
    );
    assert!(has(&e, "must be in act 3"), "{e:?}");
}

#[test]
fn every_act_needs_two_ways_besides_the_gate_and_one_for_a_big_army() {
    let e = edited(
        "(label: \"East Wall\", act: 2, points: [(170, 140), (170, 121)], width: 6),",
        "",
    );
    assert!(has(&e, "act 2 has 1 ways"), "{e:?}");
    let e = edited(
        "(label: \"The Street\", act: 3, points: [(128, 110), (140, 45)], width: 9),",
        "(label: \"The Street\", act: 3, points: [(128, 110), (140, 45)], width: 6),",
    );
    assert!(has(&e, "act 3 has no way 9 tiles wide"), "{e:?}");
}

#[test]
fn a_route_narrower_than_written_is_an_error() {
    // A ridge of cliffs across the road leaves a 5-tile pass.
    let e = edited(
        "objects: [],",
        "objects: [], terrain: [
            (shape: Rect(min: (60, 200), max: (126, 204)), mode: Raise, height: 200),
            (shape: Rect(min: (131, 200), max: (200, 204)), mode: Raise, height: 200)],",
    );
    assert!(has(&e, "route 'The Road' is"), "{e:?}");
}

#[test]
fn a_holding_needs_a_yard_clear_of_works() {
    let e = edited("(at: (128, 100), act: 2,", "(at: (128, 118), act: 2,");
    assert!(has(&e, "in its yard"), "{e:?}");
}

#[test]
fn a_keep_and_a_clock_are_needed() {
    let e = edited("(kind: Hall, at: (128, 30)),", "");
    assert!(has(&e, "no keep"), "{e:?}");
    let e = edited("clock_secs: 1500,", "clock_secs: 0,");
    assert!(has(&e, "no clock"), "{e:?}");
}

#[test]
fn deploying_ground_must_be_open() {
    let e = edited(
        "objects: [],",
        "objects: [], cover: [(shape: Disc(at: (128, 162), r: 12), kind: Thicket)],",
    );
    assert!(has(&e, "deploying ground"), "{e:?}");
}

#[test]
fn a_beat_names_what_is_on_the_map() {
    let e = edited(
        "Beacon(holding: \"The Keep\"",
        "Beacon(holding: \"The Tower\"",
    );
    assert!(has(&e, "beacon's holding 'The Tower'"), "{e:?}");
}

#[test]
fn a_wall_line_needs_its_end_and_a_level() {
    let e = edited(
        "(kind: Wall(2), at: (60, 120), to: Some((125, 120))),",
        "(kind: Wall(2), at: (60, 120)),",
    );
    assert!(has(&e, "needs a `to`"), "{e:?}");
    let e = edited(
        "(kind: Wall(2), at: (60, 120),",
        "(kind: Wall(4), at: (60, 120),",
    );
    assert!(has(&e, "level 4"), "{e:?}");
}

#[test]
fn a_relief_army_must_be_able_to_march_in() {
    // A cliff from edge to edge between the beacon's entry and the fight.
    let e = edited(
        "objects: [],",
        "objects: [], terrain: [(shape: Line(a: (20, 0), b: (20, 255), half_width: 3), mode: Raise, height: 200, edge: 0)],",
    );
    assert!(has(&e, "the beacon's relief road can't be walked"), "{e:?}");
}

#[test]
fn the_siege_story_maps_check_clean() {
    for (name, text) in gc_map::SIEGE_MAPS {
        let r = check(&MapDef::parse(text).unwrap());
        assert!(r.ok(), "{name}: {:?}", r.errors);
        assert!(r.warnings.is_empty(), "{name}: {:?}", r.warnings);
    }
}

#[test]
fn a_dam_must_cross_water() {
    let e = edited(
        "(kind: Hall,",
        "(kind: Dam, at: (20, 200), to: Some((30, 200)), label: \"Dry Dam\"), (kind: Hall,",
    );
    assert!(has(&e, "crosses no water"), "{e:?}");
}

#[test]
fn a_gate_lies_along_its_wall_and_nothing_stands_on_another_work() {
    let e = edited(
        "(kind: Gatehouse, at: (128, 120), turn: 1)",
        "(kind: Gatehouse, at: (128, 120))",
    );
    assert!(has(&e, "lies across its wall"), "{e:?}");
    // A wall run into the gatehouse's side tile.
    let e = edited(
        "(60, 120), to: Some((125, 120))",
        "(60, 120), to: Some((127, 120))",
    );
    assert!(has(&e, "both stand on (127, 120)"), "{e:?}");
}

#[test]
fn a_building_is_its_whole_footprint() {
    // A start beside a Hall's centre stands in its 5-tile footprint.
    let e = edited("defender_starts: [", "defender_starts: [(128, 33), ");
    assert!(has(&e, "is on the Hall at (128, 30)"), "{e:?}");
}
