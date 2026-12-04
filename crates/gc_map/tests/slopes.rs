//! A terrain stamp along a line can slope (docs/48): its height runs
//! evenly from `height` at its start to `to` at its end, so a written map
//! can have ramps, causeways, passes and switchbacks.

use gc_map::{Ground, Map, MapDef};

const UNIT: u16 = (gc_sim::terrain::HEIGHT_UNITS / 16) as u16;

fn ramp(edge: i32) -> Map {
    Map::from_def(
        &MapDef::parse(&format!(
            "MapDef(name: \"Ramp\", size: Duel, symmetry: None, players: 2, base: 48, water: 8, objects: [],
              terrain: [(shape: Line(a: (20, 64), b: (100, 64), half_width: 3), mode: Raise, height: 64, to: Some(160), edge: {edge})])"
        ))
        .unwrap(),
    )
}

#[test]
fn a_sloped_line_climbs_evenly_from_end_to_end() {
    let map = ramp(4);
    let n = map.tiles as usize;
    let h = |x: usize| map.heights[64 * n + x];
    // Exactly the written heights at the ends and halfway.
    assert!(h(20).abs_diff(64 * UNIT) <= UNIT, "{}", h(20));
    assert!(h(60).abs_diff(112 * UNIT) <= UNIT, "{}", h(60));
    assert!(h(99).abs_diff(160 * UNIT) <= 2 * UNIT, "{}", h(99));
    // Climbing all the way, and walkable all the way up its middle.
    assert!((21..100).all(|x| h(x) >= h(x - 1)));
    let ground = map.tile_ground(&map.nav_costs());
    for x in 20..100 {
        assert_ne!(ground[64 * n + x], Ground::Blocked, "({x}, 64)");
    }
}

#[test]
fn a_causeway_with_a_hard_edge_has_cliffs_for_sides() {
    let map = ramp(0);
    let n = map.tiles as usize;
    let ground = map.tile_ground(&map.nav_costs());
    // Up near its top the causeway stands far over the plain: its sides
    // are cliffs, its top a road.
    assert_eq!(ground[64 * n + 90], Ground::Open);
    assert!((60..68).any(|y| ground[y * n + 90] == Ground::Blocked));
}

#[test]
fn only_a_line_can_slope() {
    let text = "MapDef(name: \"Odd\", size: Duel, symmetry: None, players: 2, base: 48, water: 8, objects: [],
        terrain: [(shape: Disc(at: (64, 64), r: 8), mode: Raise, height: 64, to: Some(160), edge: 4)])";
    let e = MapDef::parse(text).unwrap_err();
    assert!(e.contains("only a Line stamp slopes"), "{e}");
}
