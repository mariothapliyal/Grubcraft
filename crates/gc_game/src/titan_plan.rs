//! What a Conquest map gives the Titan Events, the Shrines and the Gut Fog
//! (docs/47, stage 4), worked out alike on every machine from the map and
//! the match seed: the Bloodseep sites in Tremor order, the guarded veins
//! that bloom, the Shrines and the low ground the fog drifts over.

use gc_fixed::{FxVec2, Pcg32};
use gc_map::{Kind, Map};
use gc_sim::camps::CampSetup;
use gc_sim::gut_fog::MAX_LOW;
use gc_sim::shrines::MAX_SHRINES;
use gc_sim::titan::{MAX_BLOODSEEPS, MAX_BLOOMS};

use crate::conquest::tile_centre;

/// A vein this near a camp's post is guarded by it, tiles.
const GUARDED_TILES: i32 = 14;
/// The low ground is looked for on a grid this many tiles apart.
const LOW_STEP: u32 = 12;

/// The map's Bloodseep sites, in Tremor order: the furthest on average
/// from every start first (ties drawn from `seed`).
pub fn bloodseeps_of(map: &Map, seed: u64) -> Vec<FxVec2> {
    let starts: Vec<FxVec2> = map
        .objects_of(Kind::Start)
        .map(|o| tile_centre(o.at))
        .collect();
    let mut sites: Vec<FxVec2> = map
        .objects_of(Kind::Bloodseep)
        .map(|o| tile_centre(o.at))
        .collect();
    shuffle(&mut sites, Pcg32::new(seed, 0x7E3B));
    let far = |p: &FxVec2| -> i64 {
        (starts.iter())
            .map(|&s| i64::from((s - *p).length().raw()))
            .sum()
    };
    // Stable: equals keep their drawn order.
    sites.sort_by_key(|p| core::cmp::Reverse(far(p)));
    sites.truncate(MAX_BLOODSEEPS);
    sites
}

/// The veins a creep camp guards, by node index (the order of
/// [`crate::conquest::nodes_of`]): a vein of nobody's with a camp's post
/// within [`GUARDED_TILES`].
pub fn blooms_of(map: &Map, camps: &[CampSetup]) -> Vec<u16> {
    let nodes = map
        .objects
        .iter()
        .filter(|o| matches!(o.kind, Kind::GrubSeep | Kind::MarrowVein));
    (nodes.enumerate())
        .filter(|(_, o)| o.kind == Kind::MarrowVein && o.owner.is_none())
        .filter(|(_, o)| {
            let at = tile_centre(o.at);
            (camps.iter()).any(|c| (c.at - at).length() <= gc_fixed::Fx::from_int(GUARDED_TILES))
        })
        .map(|(n, _)| n as u16)
        .take(MAX_BLOOMS)
        .collect()
}

/// The map's Shrines.
pub fn shrines_of(map: &Map) -> Vec<FxVec2> {
    (map.objects_of(Kind::Shrine))
        .map(|o| tile_centre(o.at))
        .take(MAX_SHRINES)
        .collect()
}

/// Low ground the Gut Fog's banks drift over: dry tiles on a grid below
/// the middle height of the dry ones, in an order drawn from `seed`.
pub fn low_ground_of(map: &Map, seed: u64) -> Vec<FxVec2> {
    let n = map.tiles;
    let margin = LOW_STEP;
    let mut dry: Vec<((u32, u32), u16)> = Vec::new();
    let mut y = margin;
    while y + margin < n {
        let mut x = margin;
        while x + margin < n {
            let i = (y * n + x) as usize;
            let h = map.heights[i];
            // Above its own water: a lake or river above the sea counts wet.
            if h > map.level_of(i) {
                dry.push(((x, y), h));
            }
            x += LOW_STEP;
        }
        y += LOW_STEP;
    }
    let mut heights: Vec<u16> = dry.iter().map(|d| d.1).collect();
    heights.sort_unstable();
    let Some(&middle) = heights.get(heights.len() / 2) else {
        return Vec::new();
    };
    let mut low: Vec<FxVec2> = (dry.iter())
        .filter(|d| d.1 < middle)
        .map(|d| tile_centre((d.0.0 as i32, d.0.1 as i32)))
        .collect();
    shuffle(&mut low, Pcg32::new(seed, 0xF06B));
    low.truncate(MAX_LOW);
    low
}

/// A Fisher-Yates shuffle with `rng`.
fn shuffle<T>(v: &mut [T], mut rng: Pcg32) {
    for i in (1..v.len()).rev() {
        let j = rng.below(i as u32 + 1) as usize;
        v.swap(i, j);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_ui::lobby::MapSize;

    fn grown() -> Map {
        let tiles = MapSize::Medium.conquest_tiles();
        crate::conquest::make_map(gc_ui::lobby::DEFAULT_CONQUEST_MAP, tiles, 0x51)
    }

    #[test]
    fn a_grown_map_has_bloodseeps_furthest_first_shrines_and_low_ground() {
        let map = grown();
        let seeps = bloodseeps_of(&map, 1);
        assert!(seeps.len() >= 3, "{}", seeps.len());
        let starts: Vec<FxVec2> = map
            .objects_of(Kind::Start)
            .map(|o| tile_centre(o.at))
            .collect();
        let far = |p: FxVec2| -> i64 {
            starts
                .iter()
                .map(|&s| i64::from((s - p).length().raw()))
                .sum()
        };
        assert!(
            seeps.windows(2).all(|w| far(w[0]) >= far(w[1])),
            "furthest first"
        );
        assert_eq!(seeps, bloodseeps_of(&map, 1), "the same on every machine");
        assert!(!shrines_of(&map).is_empty());
        let low = low_ground_of(&map, 1);
        assert!(!low.is_empty() && low.len() <= MAX_LOW);
    }
}
