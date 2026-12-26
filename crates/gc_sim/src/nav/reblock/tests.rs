use super::*;
use gc_fixed::Pcg32;

use crate::nav::{CELLS_PER_TILE, CLEARANCE, DIRS};
use crate::scenario::ribs_map;

/// The same cells in the same areas, whatever the areas' numbers.
fn same_areas(a: &Grid, b: &Grid) {
    let mut to_b = alloc::collections::BTreeMap::new();
    let mut to_a = alloc::collections::BTreeMap::new();
    for (i, (x, y)) in a.area.all().into_iter().zip(b.area.all()).enumerate() {
        assert_eq!(x == 0, y == 0, "open differs at cell {i}");
        if x != 0 {
            assert_eq!(*to_b.entry(x).or_insert(y), y, "areas differ at cell {i}");
            assert_eq!(*to_a.entry(y).or_insert(x), x, "areas differ at cell {i}");
        }
    }
}

/// The costs of a grid with no slow going, as the map would give
/// them (in steps of open ground), to build it afresh from.
fn unpriced(g: &Grid) -> Vec<u8> {
    assert!(g.going.is_empty());
    let back = |c: u8| {
        (0..=u8::MAX)
            .find(|&m| super::super::price(m, 100) == c)
            .expect("a map cost")
    };
    g.cost.iter().map(|&c| back(c)).collect()
}

/// Every part of the grid that routes read.
fn same(a: &Grid, b: &Grid) {
    assert!(a.cost == b.cost, "costs differ");
    for (i, (x, y)) in a.clear.iter().zip(b.clear.iter()).enumerate() {
        assert_eq!(x, y, "clearance differs at cell {i}");
    }
    same_areas(a, b);
    assert_eq!(a.node_cell, b.node_cell, "portals differ");
    assert_eq!(a.pair_first, b.pair_first, "portals differ");
    assert_eq!(a.sector_first, b.sector_first);
    assert_eq!(a.sector_nodes, b.sector_nodes);
    assert_eq!(a.edge_first, b.edge_first, "links differ");
    assert_eq!(a.edge_to, b.edge_to, "links differ");
    assert_eq!(a.edge_cost, b.edge_cost, "link costs differ");
    assert_eq!(a.node_room, b.node_room);
}

#[test]
fn a_changed_grid_is_the_grid_built_afresh() {
    let tiles: i32 = 96;
    let side = tiles * CELLS_PER_TILE;
    let ground = ribs_map(tiles as u32);
    let mut g = Grid::build(&ground, side);
    let mut search = Search::for_grid(&g);
    let mut build_on = |g: &mut Grid, b, on| {
        g.set_built(b, on, &mut search);
    };
    let mut rng = Pcg32::new(11, 1);
    let mut standing: Vec<[i32; 4]> = Vec::new();
    for step in 0..40 {
        // Mostly put up, sometimes pull one down; some by the map edge,
        // some across sector edges, some walls a tile thick.
        if standing.len() > 3 && rng.below(3) == 0 {
            let k = rng.below(standing.len() as u32) as usize;
            let b = standing.swap_remove(k);
            build_on(&mut g, b, false);
        } else {
            let (w, d) = if step % 5 == 0 {
                (1, 2 + rng.below(6) as i32)
            } else {
                (2 + rng.below(4) as i32, 2 + rng.below(4) as i32)
            };
            let x = rng.below((tiles - w) as u32) as i32;
            let y = rng.below((tiles - d) as u32) as i32;
            standing.push([x, y, w, d]);
            build_on(&mut g, [x, y, w, d], true);
        }
        let mut fresh = Grid::build(&unpriced(&g), side);
        fresh.ground.clone_from(&g.ground);
        fresh.built.clone_from(&g.built);
        same(&g, &fresh);
    }
    // Everything pulled down: the map as it began.
    for b in standing.drain(..) {
        build_on(&mut g, b, false);
    }
    same(&g, &Grid::build(&ground, side));
}

#[test]
fn an_open_door_is_ground_as_if_nothing_stood_there() {
    let tiles: i32 = 96;
    let side = tiles * CELLS_PER_TILE;
    let ground = ribs_map(tiles as u32);
    let mut g = Grid::build(&ground, side);
    let mut search = Search::for_grid(&g);
    // A wall right across, a gate in it, and a house the gate's door
    // knows nothing of.
    let (wall, gate, house) = ([0, 40, 50, 1], [50, 40, 3, 1], [70, 60, 3, 3]);
    for b in [wall, gate, house] {
        g.set_built(b, true, &mut search);
    }
    let mut walled = Grid::build(&unpriced(&g), side);
    walled.ground.clone_from(&g.ground);
    walled.built.clone_from(&g.built);
    same(&g, &walled);
    g.change_all(&[gate], Change::Opened(true), &mut search);
    let mut free = Grid::build(&ground, side);
    let mut s2 = Search::for_grid(&free);
    for b in [wall, house] {
        free.set_built(b, true, &mut s2);
    }
    same(&g, &free);
    // Shut again, the wall it was; the gate still stands either way.
    g.change_all(&[gate], Change::Opened(false), &mut search);
    same(&g, &walled);
    assert!(g.built[g.idx(101, 81) as usize] > 0);
}

#[test]
fn frozen_fords_cost_as_open_ground_till_the_thaw() {
    // A ford across the map (some cells on its tiles left deep): frozen,
    // the grid is the one built with the ford as open ground; thawed,
    // the map as it was.
    let tiles: i32 = 64;
    let side = tiles * CELLS_PER_TILE;
    let mut ground = vec![OPEN; (side * side) as usize];
    for cy in 60..66 {
        for cx in 0..side {
            ground[(cy * side + cx) as usize] = if cx % 9 == 0 { BLOCKED } else { FORD };
        }
    }
    let mut g = Grid::build(&ground, side);
    let mut search = Search::for_grid(&g);
    assert!(!g.reprice(true, &mut search).is_empty());
    let iced: Vec<u8> = ground
        .iter()
        .map(|&c| if c == FORD { OPEN } else { c })
        .collect();
    let mut fresh = Grid::build(&iced, side);
    fresh.ground.clone_from(&g.ground);
    same(&g, &fresh);
    g.reprice(false, &mut search);
    same(&g, &Grid::build(&ground, side));
}

#[test]
fn woods_burnt_out_leave_the_grid_built_afresh() {
    // A wood across sector edges, then a patch of it burnt out: every
    // link a block's cost reads it from comes out as on a grid built
    // with the new going (see `Grid::block_going_at`).
    let tiles: i32 = 96;
    let side = tiles * CELLS_PER_TILE;
    let ground = ribs_map(tiles as u32);
    let going_with = |burnt: &dyn Fn(i32, i32) -> bool| -> Vec<u8> {
        (0..tiles * tiles)
            .map(|t| {
                let (x, y) = (t % tiles, t / tiles);
                let wood = (10..70).contains(&x) && (20..60).contains(&y);
                if wood && !burnt(x, y) { 85 } else { 100 }
            })
            .collect()
    };
    let mut g = Grid::build_standing(
        &ground,
        side,
        core::iter::empty(),
        going_with(&|_, _| false),
    );
    let mut search = Search::for_grid(&g);
    // Burnt just south of a sector edge (cell row 64), so cells of the
    // sectors north of it read the change.
    let fire = |x: i32, y: i32| (20..60).contains(&x) && (32..35).contains(&y);
    let tiles_burnt: Vec<(i32, i32, u8)> = (0..tiles * tiles)
        .map(|t| (t % tiles, t / tiles))
        .filter(|&(x, y)| fire(x, y))
        .map(|(x, y)| (x, y, 100))
        .collect();
    assert!(!g.regoing(&tiles_burnt, &mut search).is_empty());
    let fresh = Grid::build_standing(&ground, side, core::iter::empty(), going_with(&fire));
    same(&g, &fresh);
}

#[test]
fn a_building_near_a_sector_edge_reprices_the_sector_beyond() {
    // A building a few cells short of a sector edge narrows the room
    // in the next sector too, which its links' costs read, even where
    // that sector's portals stay put.
    let tiles: i32 = 64;
    let side = tiles * CELLS_PER_TILE;
    let ground = vec![1; (side * side) as usize];
    // Sector edges every 16 tiles: from right by x = 16 to 5 tiles short.
    for y in (0..28).step_by(3) {
        for x in 9..14 {
            let mut g = Grid::build(&ground, side);
            let mut search = Search::for_grid(&g);
            g.set_built([x, y, 2, 3], true, &mut search);
            let mut fresh = Grid::build(&unpriced(&g), side);
            fresh.ground.clone_from(&g.ground);
            fresh.built.clone_from(&g.built);
            same(&g, &fresh);
        }
    }
}

#[test]
fn buildings_put_up_and_pulled_down_together_leave_the_grid_built_afresh() {
    // Two bases' worth of buildings far apart, and a few strays: all
    // put up in one go, half pulled down in another, then the rest.
    let tiles: i32 = 192;
    let side = tiles * CELLS_PER_TILE;
    let ground = ribs_map(tiles as u32);
    let mut g = Grid::build(&ground, side);
    let mut search = Search::for_grid(&g);
    let mut rng = Pcg32::new(4, 7);
    let mut all: Vec<[i32; 4]> = Vec::new();
    for (bx, by) in [(20, 20), (150, 140), (90, 30)] {
        for _ in 0..12 {
            let (w, d) = (2 + rng.below(4) as i32, 2 + rng.below(4) as i32);
            all.push([bx + rng.below(30) as i32, by + rng.below(30) as i32, w, d]);
        }
    }
    let check = |g: &Grid| {
        let mut fresh = Grid::build(&unpriced(g), side);
        fresh.ground.clone_from(&g.ground);
        fresh.built.clone_from(&g.built);
        same(g, &fresh);
    };
    let groups = g.set_built_all(&all, true, &mut search);
    assert!(groups.len() >= 3 && groups.len() < all.len(), "{groups:?}");
    check(&g);
    let (half, rest) = all.split_at(all.len() / 2);
    g.set_built_all(half, false, &mut search);
    check(&g);
    g.set_built_all(rest, false, &mut search);
    same(&g, &Grid::build(&ground, side));
}

#[test]
fn a_grid_that_follows_the_first_is_as_if_it_changed_on_its_own() {
    // Two sides' grids of one map, the second with a gate open to it and
    // walls of its own: whatever goes up or down, floods or is bridged
    // on both comes out on the second as with no first to follow.
    let tiles: i32 = 192;
    let side = tiles * CELLS_PER_TILE;
    let mut first = Grid::build(&ribs_map(tiles as u32), side);
    let mut search = Search::for_grid(&first);
    let mut rng = Pcg32::new(9, 3);
    let gate = [60, 60, 6, 2];
    first.set_built(gate, true, &mut search);
    let mut second = first.clone();
    second.change_all(&[gate], Change::Opened(true), &mut search);
    second.set_built([130, 20, 3, 9], true, &mut search);
    let (mut followed, mut not) = (0, 0);
    let mut built: Vec<Vec<[i32; 4]>> = Vec::new();
    for step in 0..96 {
        let (cx, cy) = (rng.below(150) as i32, rng.below(150) as i32);
        let some: Vec<[i32; 4]> = (0..1 + rng.below(12))
            .map(|_| {
                let (w, d) = (1 + rng.below(4) as i32, 1 + rng.below(4) as i32);
                [cx + rng.below(38) as i32, cy + rng.below(38) as i32, w, d]
            })
            .collect();
        // From half way on the fords and the bared beds are frozen.
        if step == 48 {
            for g in [&mut first, &mut second] {
                g.reprice(true, &mut search);
            }
        }
        let (all, change) = match step % 8 {
            0..=2 => {
                built.push(some.clone());
                (some, Change::Built(true))
            }
            3 => (
                built.swap_remove(rng.below(built.len() as u32) as usize),
                Change::Built(false),
            ),
            4 => (some, Change::Flooded(rng.below(3) > 0)),
            5 => (some, Change::Exposed(rng.below(3) > 0)),
            6 => (some, Change::Barred(true)),
            _ => (some, Change::Bridged(true)),
        };
        // (Numbers are given out from the same one, as
        // `Nav::on_every_grid` does.)
        let from = first.areas.max(second.areas);
        (first.areas, second.areas) = (from, from);
        let mut alone = second.clone();
        let boxes = alone.change_all(&all, change, &mut search);
        search.shared = Some(Shared::default());
        first.change_all(&all, change, &mut search);
        let shared = search.shared.as_ref().unwrap().first.clone();
        if shared.is_some_and(|f| second.follows(&f, change, &second.groups(&all))) {
            followed += 1;
        } else {
            not += 1;
        }
        assert_eq!(second.change_all(&all, change, &mut search), boxes);
        search.shared = None;
        same(&second, &alone);
        assert_eq!(second.area.all(), alone.area.all(), "step {step}");
        assert_eq!(second.areas, alone.areas);
        assert!(second.built == alone.built && second.flooded == alone.flooded);
        assert!(second.bridged == alone.bridged && second.opened == alone.opened);
        assert!(second.exposed == alone.exposed && second.barred == alone.barred);
    }
    assert!(followed > 15 && not > 5, "{followed} followed, {not} not");
}

/// The areas numbered by a flood fill from each new open cell met,
/// row by row: what [`Grid::number_areas`] must give.
fn flood_areas(g: &Grid) -> Vec<u32> {
    let mut area = vec![0; g.cost.len()];
    let mut queue: Vec<u32> = Vec::with_capacity(g.cost.len());
    let mut next = 0;
    for c in 0..g.cost.len() as u32 {
        if !g.open_cell(c) || area[c as usize] != 0 {
            continue;
        }
        next += 1;
        area[c as usize] = next;
        queue.clear();
        queue.push(c);
        let mut head = 0;
        while head < queue.len() {
            let (x, y) = g.xy(queue[head]);
            head += 1;
            for (k, &(dx, dy)) in DIRS.iter().enumerate() {
                if !g.open(x + dx, y + dy) || (k >= 4 && !(g.open(x + dx, y) && g.open(x, y + dy)))
                {
                    continue;
                }
                let m = g.idx(x + dx, y + dy);
                if area[m as usize] == 0 {
                    area[m as usize] = next;
                    queue.push(m);
                }
            }
        }
    }
    area
}

#[test]
fn areas_are_numbered_as_the_flood_fill_numbers_them() {
    // Speckled ground: many small areas, and labels that meet late
    // (a U whose arms join at the bottom).
    let side = 96;
    let mut rng = Pcg32::new(5, 2);
    for blocked in [20, 40, 55] {
        let cost: Vec<u8> = (0..side * side)
            .map(|_| if rng.below(100) < blocked { BLOCKED } else { 1 })
            .collect();
        let g = Grid::build(&cost, side);
        assert!(g.area.all() == flood_areas(&g), "{blocked}% blocked");
    }
}

/// How [`Grid::ground_changed`] brought the areas up to date.
#[derive(Debug, PartialEq, Eq)]
enum Numbered {
    Near,
    Far,
    WholeMap,
}

/// Put up (or pull down) a building as [`Grid::set_built`] does, but
/// bring only clearance and areas up to date, as
/// [`Grid::ground_changed`] does (near it, by the race out of the box, or over the whole map),
/// and say which it took.
fn renumbered(g: &mut Grid, tiles: [i32; 4], on: bool) -> Numbered {
    let [x0, y0, x1, y1] = g.cells(tiles).unwrap();
    let was = g.clear_round([x0, y0, x1, y1]).cells;
    for c in g.cells_in([x0, y0, x1, y1]).collect::<Vec<_>>() {
        let c = c as usize;
        g.built[c] = if on { g.built[c] + 1 } else { g.built[c] - 1 };
        g.cost[c] = if g.built[c] > 0 {
            BLOCKED
        } else {
            g.priced(c, g.ground[c])
        };
    }
    g.measure_clearance_in([0, 0, g.side, g.side]);
    let now = g.clear_round([x0, y0, x1, y1]);
    let how = if g.renumber_near(&now, &was) {
        Numbered::Near
    } else if g.renumber_far(&now, &was) {
        Numbered::Far
    } else {
        g.number_areas();
        Numbered::WholeMap
    };
    let fresh = Grid::build(&unpriced(g), g.side);
    same_areas(g, &fresh);
    how
}

#[test]
fn areas_joined_or_cut_beyond_the_box_are_settled_by_racing_floods() {
    let tiles = 64;
    let open = vec![1u8; (tiles * CELLS_PER_TILE * tiles * CELLS_PER_TILE) as usize];
    let mut g = Grid::build(&open, tiles * CELLS_PER_TILE);
    // A walled town much wider than the box looked in near a change,
    // with a gate in its south wall that opens and shuts: each swing
    // joins the town to the land round it or cuts it off again.
    let ring = [
        [10, 10, 30, 1],
        [10, 40, 30, 1],
        [10, 11, 1, 29],
        [39, 11, 1, 29],
    ];
    for wall in ring {
        renumbered(&mut g, wall, true);
    }
    // A gap in the south wall joins the town to the land round it, and
    // the gate put up in it cuts the town off again (both sides reach
    // out of the box, so only the race tells).
    assert_eq!(renumbered(&mut g, [24, 40, 2, 1], false), Numbered::Far);
    assert_eq!(renumbered(&mut g, [24, 40, 2, 1], true), Numbered::Far);
    for _ in 0..3 {
        assert_eq!(
            renumbered(&mut g, [24, 40, 2, 1], false),
            Numbered::Far,
            "opened"
        );
        assert_eq!(
            renumbered(&mut g, [24, 40, 2, 1], true),
            Numbered::Far,
            "shut"
        );
    }
    // A building beside the shut gate, inside the town: one piece of
    // ground on each side of the wall, nothing joined or cut.
    assert_eq!(renumbered(&mut g, [24, 37, 2, 2], true), Numbered::Near);
    // A wall right across the map below the town cuts it in two, and
    // pulling a piece down joins the halves again.
    for x in (0..tiles - 8).step_by(8) {
        renumbered(&mut g, [x, 50, 8, 1], true);
    }
    assert_eq!(
        renumbered(&mut g, [tiles - 8, 50, 8, 1], true),
        Numbered::Far
    );
    assert_eq!(renumbered(&mut g, [0, 50, 8, 1], false), Numbered::Far);
    // Three areas joined at once: a cross of walls cut a corner into
    // pockets, and the building at their middle comes down.
    let mut g = Grid::build(&open, tiles * CELLS_PER_TILE);
    for wall in [
        [0, 30, 30, 1],
        [32, 30, 32, 1],
        [30, 0, 1, 30],
        [30, 32, 1, 32],
    ] {
        renumbered(&mut g, wall, true);
    }
    renumbered(&mut g, [30, 30, 2, 2], true);
    assert_eq!(renumbered(&mut g, [30, 30, 2, 2], false), Numbered::Far);
}

#[test]
fn areas_are_renumbered_near_a_building_when_they_can_be() {
    let tiles = 64;
    let open = vec![1u8; (tiles * CELLS_PER_TILE * tiles * CELLS_PER_TILE) as usize];
    let mut g = Grid::build(&open, tiles * CELLS_PER_TILE);
    // A building in the open: nothing cut off.
    assert_eq!(renumbered(&mut g, [30, 30, 2, 2], true), Numbered::Near);
    // A ring of walls round a pocket in the middle of the map: the last
    // wall cuts the pocket off, inside the box looked in.
    let ring = [[20, 20, 8, 1], [20, 27, 8, 1], [20, 21, 1, 6]];
    for wall in ring {
        assert_eq!(renumbered(&mut g, wall, true), Numbered::Near);
    }
    assert_eq!(
        renumbered(&mut g, [27, 21, 1, 6], true),
        Numbered::Near,
        "pocket cut off"
    );
    // Pulling a wall down joins two areas: not told near it.
    assert_ne!(renumbered(&mut g, [27, 21, 1, 6], false), Numbered::Near);
    // A wall right across the map: the last piece cuts it in two, and
    // both sides reach out of the box.
    for x in (0..tiles - 8).step_by(8) {
        assert_eq!(renumbered(&mut g, [x, 50, 8, 1], true), Numbered::Near);
    }
    // Beside the wall, an area is two pieces in the box, joined round
    // the wall's end out of it; a building there cuts neither.
    assert_eq!(renumbered(&mut g, [8, 47, 2, 2], true), Numbered::Near);
    assert_eq!(renumbered(&mut g, [8, 47, 2, 2], false), Numbered::Near);
    assert_ne!(
        renumbered(&mut g, [tiles - 8, 50, 8, 1], true),
        Numbered::Near,
        "map cut in two"
    );
    assert_ne!(
        renumbered(&mut g, [0, 50, 8, 1], false),
        Numbered::Near,
        "halves joined"
    );
}

#[test]
fn areas_numbers_too_high_to_fit_are_given_out_afresh() {
    let tiles = 64;
    let open = vec![1u8; (tiles * CELLS_PER_TILE * tiles * CELLS_PER_TILE) as usize];
    let mut g = Grid::build(&open, tiles * CELLS_PER_TILE);
    // As if a long match had given out every number 16 bits hold: a
    // pocket walled off needs a new one, so the map is numbered again,
    // from 1, and the cells stay narrow.
    g.areas = u32::from(u16::MAX);
    let ring = [[20, 20, 8, 1], [20, 27, 8, 1], [20, 21, 1, 6]];
    for wall in ring {
        assert_eq!(renumbered(&mut g, wall, true), Numbered::Near);
    }
    assert_ne!(renumbered(&mut g, [27, 21, 1, 6], true), Numbered::Near);
    assert_eq!(g.areas, 2);
    assert!(matches!(g.area, Areas::Narrow(_)));
}

#[test]
fn ground_in_more_pieces_than_16_bits_count_is_numbered_in_32() {
    // Open cells a cell apart, each its own area: 260 x 260 of them.
    let side = 520;
    let cost: Vec<u8> = (0..side * side)
        .map(|i| {
            if (i % side) % 2 == 0 && (i / side) % 2 == 0 {
                1
            } else {
                BLOCKED
            }
        })
        .collect();
    let g = Grid::build(&cost, side);
    assert!(matches!(g.area, Areas::Wide(_)));
    assert_eq!(g.areas, 260 * 260);
    assert!(g.area.all() == flood_areas(&g), "areas differ");
    // Numbered again with few enough areas, the cells narrow back.
    let mut fewer = g.clone();
    fewer.clear.fill(0);
    fewer.clear[0] = CLEARANCE;
    fewer.number_areas();
    assert!(matches!(fewer.area, Areas::Narrow(_)));
    assert_eq!(fewer.area.get(0), 1);
}

#[test]
fn areas_stay_right_as_walls_come_and_go() {
    // Walls a tile thick put up and pulled down at random in one corner
    // of the ridged map, cutting pockets off and joining them again,
    // the areas checked against a fresh build after each.
    let tiles = 64;
    let mut g = Grid::build(&ribs_map(tiles as u32), tiles * CELLS_PER_TILE);
    let mut rng = Pcg32::new(9, 1);
    let mut up: Vec<[i32; 4]> = Vec::new();
    let mut count = [0; 3];
    for _ in 0..400 {
        let how = if !up.is_empty() && rng.below(3) == 0 {
            let k = rng.below(up.len() as u32) as usize;
            renumbered(&mut g, up.swap_remove(k), false)
        } else {
            let long = 2 + rng.below(8) as i32;
            let [w, d] = if rng.below(2) == 0 {
                [long, 1]
            } else {
                [1, long]
            };
            let b = [rng.below(24) as i32, rng.below(24) as i32, w, d];
            up.push(b);
            renumbered(&mut g, b, true)
        };
        count[how as usize] += 1;
    }
    // Joins and cuts the box can't tell are raced, never numbered
    // across the map.
    assert!(count[0] > 0 && count[1] > 0 && count[2] == 0, "{count:?}");
}
