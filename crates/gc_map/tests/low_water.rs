//! What a dam's low water bares on real maps (docs/39-water-engine.md,
//! section 11): on grown land the drop below a dam turns deep river into
//! wading ground an army can cross, bank to bank.

use gc_map::{FieldMap, GROWN, Map};
use gc_sim::nav::{BLOCKED, CELLS_PER_TILE};
use gc_sim::{Capacities, MatchSetup, Sky, World};

fn world(map: &Map, nav: &[u8]) -> World {
    World::new(&MatchSetup {
        seed: 1,
        capacities: Capacities { regiments: 8 },
        units: &[],
        map_tiles: map.tiles,
        nav,
        teams: &[],
        ground: map.ground(),
        champions: false,
        sky: Sky::STILL,
        generals: false,
    })
}

/// Of the river stretches on grown map `seed`, how many have a deep reach
/// that a dam two stretches up would open right across, and the widest such
/// opening in cells along the river; with the stretches in all and the
/// share of the deep tiles that would be bared.
fn bared(seed: u64) -> (usize, usize, usize) {
    let map = FieldMap {
        choice: GROWN,
        tiles: 192,
        seed,
        ring: 0,
    }
    .make();
    let nav = map.sim_nav_costs();
    let side = map.tiles as i32 * CELLS_PER_TILE;
    let w = world(&map, &nav);
    let rivers = w.flood().rivers();
    let (mut crossed, mut tiles) = (0, 0);
    for s in 0..rivers.stretches() {
        let bare = rivers.would_bare(s, u16::MAX);
        tiles = tiles.max(bare.len());
        if bare.is_empty() {
            continue;
        }
        // Cells open before, by area, and whether the bared ones join two
        // stretches of bank that were not within 24 cells' walk before.
        let mut open: Vec<bool> = nav.iter().map(|&c| c != BLOCKED).collect();
        let near = |open: &[bool], from: usize, steps: usize| {
            let mut seen = vec![false; open.len()];
            let (mut now, mut next) = (vec![from], Vec::new());
            seen[from] = true;
            for _ in 0..steps {
                for &c in &now {
                    let (x, y) = (c as i32 % side, c as i32 / side);
                    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let (x, y) = (x + dx, y + dy);
                        if x < 0 || y < 0 || x >= side || y >= side {
                            continue;
                        }
                        let k = (y * side + x) as usize;
                        if open[k] && !seen[k] {
                            seen[k] = true;
                            next.push(k);
                        }
                    }
                }
                now.clear();
                std::mem::swap(&mut now, &mut next);
            }
            seen
        };
        // Dry cells beside a bared tile.
        let mut banks = Vec::new();
        for &(x, y) in &bare {
            for c in 0..CELLS_PER_TILE * CELLS_PER_TILE {
                let (cx, cy) = (
                    x * CELLS_PER_TILE + c % CELLS_PER_TILE,
                    y * CELLS_PER_TILE + c / CELLS_PER_TILE,
                );
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let (nx, ny) = (cx + dx, cy + dy);
                    if nx >= 0 && ny >= 0 && nx < side && ny < side {
                        let k = (ny * side + nx) as usize;
                        if open[k] {
                            banks.push(k);
                        }
                    }
                }
            }
        }
        let dry = open.clone();
        for &(x, y) in &bare {
            for c in 0..CELLS_PER_TILE * CELLS_PER_TILE {
                let (cx, cy) = (
                    x * CELLS_PER_TILE + c % CELLS_PER_TILE,
                    y * CELLS_PER_TILE + c / CELLS_PER_TILE,
                );
                open[(cy * side + cx) as usize] = true;
            }
        }
        banks.dedup();
        let new = banks.iter().step_by(banks.len().div_ceil(12)).any(|&b| {
            let after = near(&open, b, 40);
            let before = near(&dry, b, 160);
            banks.iter().any(|&o| after[o] && !before[o])
        });
        crossed += usize::from(new);
    }
    (crossed, rivers.stretches(), tiles)
}

#[test]
fn a_dam_opens_a_new_way_on_grown_maps() {
    let (mut crossed, mut all) = (0, 0);
    for seed in 1..=4 {
        let (ways, stretches, tiles) = bared(seed);
        println!(
            "seed {seed}: a dam on {ways} of {stretches} stretches opens a new way; most tiles {tiles}"
        );
        assert!(ways > 0, "seed {seed}: some stretch is worth damming");
        (crossed, all) = (crossed + ways, all + stretches);
    }
    // Not everywhere: where to build it is the choice.
    assert!(
        crossed * 100 >= all * 15 && crossed * 100 <= all * 70,
        "{crossed} of {all}"
    );
}
