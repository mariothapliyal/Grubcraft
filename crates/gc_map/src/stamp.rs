//! Building a map from its description: stamping the shapes into the height
//! samples and the cover, and adding the rotated copies of shapes and
//! objects.
//!
//! The stamps are drawn at sample resolution (a quarter tile), so a
//! described map's slopes are as smooth on screen as a generated one's;
//! the tile heights the simulation reads are the samples at tile centres.
//! Everything is integer arithmetic, so every machine builds the same bytes
//! from the same file.

use crate::def::{CoverKind, MapDef, Mode, Noise, Pos, Shape, Symmetry, TerrainOp};
use crate::grown::Habitat;
use crate::map::{Map, Placed, SAMPLES_PER_TILE, sample_of_sim};
use gc_fixed::isqrt_u64;
use gc_sim::terrain::HEIGHT_UNITS;

/// Simulation height units in one sixteenth of a tile.
pub(crate) const SIXTEENTH: i32 = HEIGHT_UNITS as i32 / 16;
/// Positions in the stamping maths are in samples: this many per tile.
pub(crate) const UNIT: i64 = SAMPLES_PER_TILE as i64;

/// Quarter turns between one copy and the next.
pub(crate) fn step_turns(sym: Symmetry) -> u32 {
    match sym {
        Symmetry::None => 0,
        Symmetry::Rot2 => 2,
        Symmetry::Rot4 => 1,
    }
}

/// A point turned `n` quarter circles about the centre of a `tiles`-wide map.
pub(crate) fn turn_point(mut p: Pos, tiles: i32, n: u32) -> Pos {
    for _ in 0..n {
        p = (tiles - p.1, p.0);
    }
    p
}

/// A tile turned `n` quarter circles (a tile's index is one less than its far corner).
fn turn_tile(mut p: Pos, tiles: i32, n: u32) -> Pos {
    for _ in 0..n {
        p = (tiles - 1 - p.1, p.0);
    }
    p
}

/// The squared distance between two tiles.
pub(crate) fn dist2(a: Pos, b: Pos) -> i32 {
    let (dx, dy) = (a.0 - b.0, a.1 - b.1);
    dx * dx + dy * dy
}

/// A tile and its turned copies under the symmetry, in the order the
/// loader places them (a tile that turns onto itself appears again).
pub(crate) fn tile_copies(p: Pos, sym: Symmetry, tiles: i32) -> Vec<Pos> {
    let turns = step_turns(sym);
    (0..sym.copies() as u32)
        .map(|k| turn_tile(p, tiles, k * turns))
        .collect()
}

fn turn_shape(s: Shape, tiles: i32, n: u32) -> Shape {
    match s {
        Shape::Disc { at, r } => Shape::Disc {
            at: turn_point(at, tiles, n),
            r,
        },
        Shape::Line { a, b, half_width } => Shape::Line {
            a: turn_point(a, tiles, n),
            b: turn_point(b, tiles, n),
            half_width,
        },
        Shape::Rect { min, max } => {
            let (p, q) = (turn_point(min, tiles, n), turn_point(max, tiles, n));
            Shape::Rect {
                min: (p.0.min(q.0), p.1.min(q.1)),
                max: (p.0.max(q.0), p.1.max(q.1)),
            }
        }
    }
}

/// The shape and its copies under the symmetry.
pub(crate) fn images(s: Shape, sym: Symmetry, tiles: i32) -> Vec<Shape> {
    (0..sym.copies() as u32)
        .map(|k| turn_shape(s, tiles, k * step_turns(sym)))
        .collect()
}

/// A tile position in samples.
fn scaled(p: Pos) -> (i64, i64) {
    (UNIT * i64::from(p.0), UNIT * i64::from(p.1))
}

/// The distance in samples from sample (px, py) to the shape's centre
/// line, and the shape's half-width in samples.
fn distance(s: Shape, px: i64, py: i64) -> (i64, i64) {
    match s {
        Shape::Disc { at, r } => {
            let (cx, cy) = scaled(at);
            let (dx, dy) = (px - cx, py - cy);
            (
                isqrt_u64((dx * dx + dy * dy) as u64) as i64,
                UNIT * i64::from(r),
            )
        }
        Shape::Line { a, b, half_width } => {
            let ((ax, ay), (bx, by)) = (scaled(a), scaled(b));
            let (ex, ey) = (bx - ax, by - ay);
            let (dx, dy) = (px - ax, py - ay);
            let len2 = ex * ex + ey * ey;
            let dot = dx * ex + dy * ey;
            let d2 = if len2 == 0 || dot <= 0 {
                dx * dx + dy * dy
            } else if dot >= len2 {
                let (fx, fy) = (px - bx, py - by);
                fx * fx + fy * fy
            } else {
                let cross = dx * ey - dy * ex;
                cross * cross / len2
            };
            (isqrt_u64(d2 as u64) as i64, UNIT * i64::from(half_width))
        }
        Shape::Rect { min, max } => {
            // How far outside the box, 0 inside it.
            let ((x0, y0), (x1, y1)) = (scaled(min), scaled(max));
            let dx = (x0 - px).max(px - x1).max(0);
            let dy = (y0 - py).max(py - y1).max(0);
            (isqrt_u64((dx * dx + dy * dy) as u64) as i64, 0)
        }
    }
}

/// The height a stamp of `mode` leaves at a sample of height `h`, pulled
/// toward `target` with strength `w` (0 to 256).
fn blend(h: i32, target: i32, w: i64, mode: Mode) -> i32 {
    let blended = h + (i64::from(target - h) * w / 256) as i32;
    match mode {
        Mode::Set => blended,
        Mode::Raise => h.max(blended),
        Mode::Lower => h.min(blended),
    }
}

/// How far along the line from `a` to `b` the nearest point to sample
/// (px, py) lies, 0 at `a` to 256 at `b`.
fn along(a: Pos, b: Pos, px: i64, py: i64) -> i64 {
    let ((ax, ay), (bx, by)) = (scaled(a), scaled(b));
    let (ex, ey) = (bx - ax, by - ay);
    let len2 = ex * ex + ey * ey;
    if len2 == 0 {
        return 0;
    }
    (((px - ax) * ex + (py - ay) * ey) * 256 / len2).clamp(0, 256)
}

/// A stamp's target height in simulation units at sample (px, py) of its
/// copy `s`: its height, or along a sloped line from `height` at the
/// line's start to `to` at its end.
fn target_at(op: &TerrainOp, s: Shape, px: i64, py: i64) -> i32 {
    let (from, sixteenth) = (i64::from(op.height), i64::from(SIXTEENTH));
    let units = match (op.to, s) {
        (Some(to), Shape::Line { a, b, .. }) => {
            from * sixteenth + (i64::from(to) - from) * sixteenth * along(a, b, px, py) / 256
        }
        _ => from * sixteenth,
    };
    units as i32
}

/// How strongly a stamp with the given edge (in tiles) takes hold at a
/// sample: 256 inside the shape, fading to nothing over the edge.
pub(crate) fn weight(s: Shape, edge: i32, px: i64, py: i64) -> i64 {
    let (d, core) = distance(s, px, py);
    let fade = UNIT * i64::from(edge.max(0));
    if d <= core {
        256
    } else if d >= core + fade {
        0
    } else {
        256 * (core + fade - d) / fade
    }
}

/// The samples a stamp can touch, as inclusive ranges clamped to the map:
/// (x0, x1, y0, y1).
pub(crate) fn reach(s: Shape, edge: i32, last: i64) -> (i64, i64, i64, i64) {
    let ((x0, y0), (x1, y1), r) = match s {
        Shape::Disc { at, r } => (at, at, r),
        Shape::Line { a, b, half_width } => (
            (a.0.min(b.0), a.1.min(b.1)),
            (a.0.max(b.0), a.1.max(b.1)),
            half_width,
        ),
        Shape::Rect { min, max } => (min, max, 0),
    };
    let pad = i64::from(r.max(0) + edge.max(0)) + 1;
    let lo = |v: i32| ((i64::from(v) - pad) * UNIT).clamp(0, last);
    let hi = |v: i32| ((i64::from(v) + pad) * UNIT).clamp(0, last);
    (lo(x0), hi(x1), lo(y0), hi(y1))
}

impl Map {
    /// The map a description makes.
    pub fn from_def(def: &MapDef) -> Map {
        Map::build(def, true)
    }

    /// [`Map::from_def`] without grown land's trails, for placing the
    /// sites the trails are worn between.
    pub(crate) fn from_def_untrodden(def: &MapDef) -> Map {
        Map::build(def, false)
    }

    fn build(def: &MapDef, trails: bool) -> Map {
        let tiles = def.size.tiles();
        let side = i64::from(tiles) * UNIT + 1;
        let last = side - 1;
        let at = |x: i64, y: i64| (y * side + x) as usize;
        // Heights in simulation units, one per sample: the base, the
        // rolling ground, then the stamps.
        // Grown land (docs/27) is grown from its seed instead.
        let grown = def.grown.map(|g| crate::grown::grow(tiles as u32, g));
        let mut field = match &grown {
            Some(land) => land.sample_heights(side as usize),
            None => vec![def.base * SIXTEENTH; (side * side) as usize],
        };
        if let (None, Some(noise)) = (&grown, def.noise) {
            roll(&mut field, noise, def.symmetry, side);
        }
        // Each stamp's strength per sample, the strongest of its copies;
        // cleared again as the stamp is applied.
        let mut strength = vec![0u16; field.len()];
        // The target of a sloped stamp's strongest copy per sample, kept
        // only when some stamp slopes.
        let any_slope = def.terrain.iter().any(|op| op.to.is_some());
        let mut targets = vec![0i32; if any_slope { field.len() } else { 0 }];
        for op in &def.terrain {
            let copies = images(op.shape, def.symmetry, tiles);
            let boxes: Vec<_> = copies.iter().map(|&s| reach(s, op.edge, last)).collect();
            // Each sample takes the strongest copy's pull, toward that
            // copy's target (which differs between copies only on a slope).
            let sloped = op.to.is_some();
            for (&s, &(x0, x1, y0, y1)) in copies.iter().zip(&boxes) {
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let w = weight(s, op.edge, x, y) as u16;
                        let i = at(x, y);
                        if !sloped {
                            strength[i] = strength[i].max(w);
                        } else if w > 0 && w >= strength[i] {
                            // Of copies pulling equally the highest target
                            // wins, whichever copy comes first, so turned
                            // copies stay turned copies.
                            let t = target_at(op, s, x, y);
                            if w > strength[i] || t > targets[i] {
                                targets[i] = t;
                            }
                            strength[i] = w;
                        }
                    }
                }
            }
            let flat = op.height * SIXTEENTH;
            for &(x0, x1, y0, y1) in &boxes {
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let i = at(x, y);
                        let w = std::mem::take(&mut strength[i]);
                        if w == 0 {
                            continue;
                        }
                        let target = if sloped { targets[i] } else { flat };
                        let h = &mut field[i];
                        *h = blend(*h, target, i64::from(w), op.mode);
                    }
                }
            }
        }
        // Lakes and rivers (docs/48), cut into the stamped ground.
        let written = crate::waters::carve(def, &mut field, side);
        let samples = field.iter().map(|&h| sample_of_sim(i64::from(h))).collect();
        let water = sample_of_sim(i64::from(def.water * SIXTEENTH));
        let mut map = Map::from_samples(tiles as u32, samples, water);

        // Cover per tile, from the shape at the tile's centre; thicket is
        // woods that also blocks.
        let n = tiles as usize;
        // A layer only a map that uses it fills; empty otherwise.
        let layer = |used: bool| if used { n * n } else { 0 };
        let (mut cover, mut thicket, mut land, habitat) = match &grown {
            Some(g) => (
                g.cover.clone(),
                g.thicket.clone(),
                g.land.clone(),
                g.habitat.clone(),
            ),
            None => (
                vec![0u8; n * n],
                vec![false; layer(def.cover.iter().any(|c| c.kind == CoverKind::Thicket))],
                vec![0u8; layer(!def.land.is_empty())],
                Vec::new(),
            ),
        };
        for op in &def.cover {
            let byte = match op.kind {
                CoverKind::Open => gc_sim::Cover::Open as u8,
                CoverKind::Grass => gc_sim::Cover::Grass as u8,
                CoverKind::Wood | CoverKind::Thicket => gc_sim::Cover::Wood as u8,
            };
            let dense = op.kind == CoverKind::Thicket;
            each_tile_in(op.shape, def.symmetry, tiles, |i| {
                cover[i] = byte;
                if let Some(t) = thicket.get_mut(i) {
                    *t = dense;
                }
            });
        }
        // The land, painted in order.
        for op in &def.land {
            each_tile_in(op.shape, def.symmetry, tiles, |i| land[i] = op.land as u8);
        }
        map.cover = cover;
        map.thicket = thicket;
        map.land = land;
        map.habitat = habitat;
        map.flow = grown.as_ref().map(|g| g.flow.clone()).unwrap_or_default();
        map.levels = grown.as_ref().map(|g| g.sim_levels()).unwrap_or_default();
        // (A grown map makes its own water: the parser refuses written
        // water on one.)
        if let Some(w) = written {
            map.flow = w.flow;
            map.levels = w.levels;
            map.river_levels = w.river_levels;
            map.lake_levels = w.lake_levels;
            crate::waters::shore(&mut map, def.symmetry);
        }
        map.objects = place_objects(def, tiles);
        open_glades(&mut map, def.symmetry);
        map.settle_growth();
        map.name.clone_from(&def.name);
        map.size = Some(def.size);
        map.players = def.players;
        map.set_pieces.clone_from(&def.set_pieces);
        map.siege.clone_from(&def.siege);
        // Grown land's trails are worn between its sites once they stand.
        if let (Some(g), Some(spec), true) = (&grown, def.grown, trails) {
            crate::grown::trails::wear(&mut map, spec.seed, g.mirrored);
            map.settle_growth();
        }
        map
    }
}

/// Call `f` with each tile (as an index, row by row) whose centre lies in
/// a shape or any of its turned copies.
fn each_tile_in(shape: Shape, symmetry: Symmetry, tiles: i32, mut f: impl FnMut(usize)) {
    let n = i64::from(tiles);
    let last = n * UNIT;
    for s in images(shape, symmetry, tiles) {
        let (x0, x1, y0, y1) = reach(s, 0, last);
        let tile_range = |a: i64, b: i64| (a / UNIT).max(0)..(b / UNIT + 1).min(n);
        for y in tile_range(y0, y1) {
            for x in tile_range(x0, x1) {
                let (px, py) = (x * UNIT + UNIT / 2, y * UNIT + UNIT / 2);
                if weight(s, 0, px, py) > 0 {
                    f((y * n + x) as usize);
                }
            }
        }
    }
}

/// Octaves of rolling ground: each finer and half as strong.
const NOISE_OCTAVES: usize = 4;

/// Add the rolling ground to the heights: noise averaged over the map's
/// rotations, so it is as symmetric as the stamps.
fn roll(field: &mut [i32], noise: Noise, symmetry: Symmetry, side: i64) {
    let fbm = crate::generate::Noise { seed: noise.seed };
    let one = crate::generate::ONE;
    let last = side - 1;
    let per_swell = UNIT * i64::from(noise.scale.max(1));
    let copies = symmetry.copies() as i64;
    let turns = step_turns(symmetry);
    // The noise at every sample, worked out once (0 to `one`); a sample
    // then averages it over its turned copies, so they all rise alike.
    // Most of a big map's making is here, so bands of rows are worked out
    // side by side: each sample's noise depends only on where it is, so
    // the heights are the same however many threads there are.
    let mut swells = vec![0i32; (side * side) as usize];
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let band = (side as usize).div_ceil(threads.clamp(1, 16)) * side as usize;
    std::thread::scope(|scope| {
        for (k, out) in swells.chunks_mut(band).enumerate() {
            let fbm = &fbm;
            scope.spawn(move || {
                let first = (k * band) as i64;
                for (i, v) in (first..).zip(out) {
                    let (x, y) = (i % side, i / side);
                    *v = fbm.fbm(x * one / per_swell, y * one / per_swell, NOISE_OCTAVES) as i32;
                }
            });
        }
    });
    for y in 0..side {
        for x in 0..side {
            let mut sum = 0;
            let mut p = (x, y);
            for _ in 0..copies {
                sum += i64::from(swells[(p.1 * side + p.0) as usize]);
                for _ in 0..turns {
                    p = (last - p.1, p.0);
                }
            }
            let v = sum / copies - one / 2;
            let rise = i64::from(noise.amplitude * SIXTEENTH) * v / one;
            field[(y * side + x) as usize] += rise as i32;
        }
    }
}

/// Open the woods and thicket round the sites that stand in a glade (see
/// [`Kind::glade`]), and the scrub there. Tall grass stays.
fn open_glades(map: &mut Map, symmetry: Symmetry) {
    let n = map.tiles as i32;
    let sites: Vec<(Pos, i32)> = (map.objects.iter())
        .filter_map(|o| Some((o.at, o.kind.glade()?)))
        .collect();
    for (at, r) in sites {
        for (dx, dy) in (-r..=r).flat_map(|dy| (-r..=r).map(move |dx| (dx, dy))) {
            let (x, y) = (at.0 + dx, at.1 + dy);
            if dx * dx + dy * dy > r * r || !(0..n).contains(&x) || !(0..n).contains(&y) {
                continue;
            }
            // (Each tile's turned copies too: the Heart's own tile, by the
            // middle, isn't its own copy.)
            for (x, y) in tile_copies((x, y), symmetry, n) {
                clear_growth(map, (y * n + x) as usize);
            }
        }
    }
}

/// Take the wood, thicket or scrub off tile `i`.
fn clear_growth(map: &mut Map, i: usize) {
    let wood = map.cover[i] == gc_sim::Cover::Wood as u8;
    if wood {
        map.cover[i] = gc_sim::Cover::Open as u8;
    }
    if let Some(t) = map.thicket.get_mut(i) {
        *t = false;
    }
    // What grew there on a grown map goes with it, scrub too.
    if let Some(h) = map.habitat.get_mut(i) {
        let was = Habitat::from_u8(*h);
        if wood || was == Habitat::ScrubEdge {
            *h = was.cleared() as u8;
        }
    }
}

/// Apply `def.cover` operations and object glades (`Kind::glade`) to copies
/// of a base map's `cover` and `thicket` layers, returning `true` if any
/// thicket tile changed. Used by `grown::still_fair` to avoid rebuilding the
/// entire map when `def.terrain` is empty.
pub(crate) fn apply_cover_and_glades(
    def: &MapDef,
    tiles: i32,
    cover: &mut [u8],
    thicket: &mut [bool],
    objects: &[Placed],
) -> bool {
    let mut thicket_changed = false;
    for op in &def.cover {
        let byte = match op.kind {
            CoverKind::Open => gc_sim::Cover::Open as u8,
            CoverKind::Grass => gc_sim::Cover::Grass as u8,
            CoverKind::Wood | CoverKind::Thicket => gc_sim::Cover::Wood as u8,
        };
        let dense = op.kind == CoverKind::Thicket;
        each_tile_in(op.shape, def.symmetry, tiles, |i| {
            cover[i] = byte;
            if let Some(t) = thicket.get_mut(i)
                && *t != dense
            {
                *t = dense;
                thicket_changed = true;
            }
        });
    }
    for o in objects {
        let Some(r) = o.kind.glade() else {
            continue;
        };
        for dy in -r..=r {
            for dx in -r..=r {
                let (x, y) = (o.at.0 + dx, o.at.1 + dy);
                if dx * dx + dy * dy > r * r || !(0..tiles).contains(&x) || !(0..tiles).contains(&y)
                {
                    continue;
                }
                for (x, y) in tile_copies((x, y), def.symmetry, tiles) {
                    let i = (y * tiles + x) as usize;
                    if cover[i] == gc_sim::Cover::Wood as u8 {
                        cover[i] = gc_sim::Cover::Open as u8;
                    }
                    if let Some(t) = thicket.get_mut(i)
                        && *t
                    {
                        *t = false;
                        thicket_changed = true;
                    }
                }
            }
        }
    }
    thicket_changed
}

pub(crate) fn place_objects(def: &MapDef, tiles: i32) -> Vec<Placed> {
    let mut out: Vec<Placed> = Vec::new();
    for o in &def.objects {
        let copies = if o.once {
            vec![o.at]
        } else {
            tile_copies(o.at, def.symmetry, tiles)
        };
        let mut spots: Vec<Pos> = Vec::new();
        for (k, at) in (0u32..).zip(copies) {
            // A tile that turns onto itself (or a copy of it) is kept once.
            if spots.contains(&at) {
                continue;
            }
            spots.push(at);
            // Each turned copy belongs to the players a turn further round:
            // with six players under Rot2, a start for player 0, 1 or 2 is
            // also one for 3, 4 or 5. (A file with no players or a bad
            // owner builds without panicking; the map checker reports it.)
            let players = u32::from(def.players.max(1));
            let step = def.symmetry.owner_step(def.players);
            let owner = o.owner.map(|p| ((u32::from(p) + k * step) % players) as u8);
            out.push(Placed {
                kind: o.kind,
                at,
                owner,
                label: o.label.clone(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::def::Kind;

    fn tiny(symmetry: Symmetry, players: u8) -> MapDef {
        MapDef::parse(&format!(
            "MapDef(name: \"Tiny\", size: Duel, symmetry: {symmetry:?}, players: {players}, base: 40, water: 24,
              terrain: [(shape: Disc(at: (32, 32), r: 6), mode: Raise, height: 120, edge: 3)],
              cover: [(shape: Disc(at: (20, 100), r: 4), kind: Wood)],
              objects: [(kind: Start, at: (20, 20), owner: Some(0)), (kind: Heart, at: (64, 64), once: true)])"
        ))
        .unwrap()
    }

    /// A rectangle covers exactly its tiles, corners and all, and its
    /// turned copy covers the turned tiles.
    #[test]
    fn a_rect_covers_exactly_its_tiles() {
        let def = MapDef::parse(
            "MapDef(name: \"Box\", size: Duel, symmetry: Rot2, players: 2, base: 40, water: 24,
              cover: [(shape: Rect(min: (10, 20), max: (13, 25)), kind: Thicket)],
              objects: [])",
        )
        .unwrap();
        let map = Map::from_def(&def);
        let n = map.tiles as i32;
        let dense = |x: i32, y: i32| map.is_thicket((y * n + x) as usize);
        for y in 0..n {
            for x in 0..n {
                let here = (10..13).contains(&x) && (20..25).contains(&y);
                let turned = (n - 13..n - 10).contains(&x) && (n - 25..n - 20).contains(&y);
                assert_eq!(dense(x, y), here || turned, "tile ({x}, {y})");
            }
        }
    }

    /// Six players under Rot2: the three starts written on one half give
    /// the other three their turned copies (0, 1, 2 to 3, 4, 5).
    #[test]
    fn turned_copies_go_to_the_players_a_turn_round() {
        let def = MapDef::parse(
            "MapDef(name: \"Six\", size: Grand, symmetry: Rot2, players: 6, base: 40, water: 24,
              terrain: [], cover: [],
              objects: [(kind: Start, at: (40, 40), owner: Some(0)), (kind: Start, at: (160, 40), owner: Some(1)),
                        (kind: Start, at: (280, 40), owner: Some(2))])",
        )
        .unwrap();
        let map = Map::from_def(&def);
        assert_eq!(
            map.starts(),
            [
                (40, 40),
                (160, 40),
                (280, 40),
                (279, 279),
                (159, 279),
                (39, 279)
            ]
        );
    }

    #[test]
    fn rotated_copies_are_exactly_symmetric() {
        let map = Map::from_def(&tiny(Symmetry::Rot2, 2));
        let n = map.tiles as usize;
        for y in 0..n {
            for x in 0..n {
                let (tx, ty) = (n - 1 - x, n - 1 - y);
                assert_eq!(map.heights[y * n + x], map.heights[ty * n + tx]);
                assert_eq!(map.cover[y * n + x], map.cover[ty * n + tx]);
            }
        }
        let side = map.side() as usize;
        for i in 0..side * side {
            assert_eq!(map.samples[i], map.samples[side * side - 1 - i]);
        }
        assert_eq!(map.starts(), vec![(20, 20), (107, 107)]);
        assert_eq!(map.objects_of(Kind::Heart).count(), 1);
    }

    #[test]
    fn no_wood_stands_round_a_camp_a_shrine_or_a_site() {
        let hand = MapDef::parse(
            "MapDef(name: \"Glade\", size: Duel, tiles: 128, players: 2, symmetry: Rot2, base: 40,
              water: 0, terrain: [],
              cover: [(shape: Rect(min: (0, 0), max: (128, 128)), kind: Thicket)],
              objects: [(kind: Start, at: (20, 20), owner: Some(0)), (kind: Shrine, at: (60, 30)),
                        (kind: CreepCamp, at: (2, 90)), (kind: FrontierSlot, at: (90, 20)), (kind: Heart, at: (64, 64), once: true)])",
        )
        .unwrap();
        let mut maps = vec![("hand".to_string(), Map::from_def(&hand))];
        for seed in 1..=4 {
            let wild = crate::wilds::Wildness::ALL[seed as usize % 3];
            if let Some(d) = crate::grown::describe_conquest(448, seed, wild) {
                maps.push((format!("grown {seed}"), Map::from_def(&d)));
            }
        }
        assert!(maps.len() > 2, "no grown land to look at");
        for (name, map) in &maps {
            let n = map.tiles as i32;
            let mut seen = 0;
            for o in &map.objects {
                let Some(r) = o.kind.glade() else { continue };
                for y in (o.at.1 - r).max(0)..=(o.at.1 + r).min(n - 1) {
                    for x in (o.at.0 - r).max(0)..=(o.at.0 + r).min(n - 1) {
                        if (x - o.at.0).pow(2) + (y - o.at.1).pow(2) <= r * r {
                            let i = (y * n + x) as usize;
                            assert_eq!(
                                map.growth[i],
                                gc_sim::Growth::Open as u8,
                                "{name}: {:?} at {:?}, tile {x} {y}",
                                o.kind,
                                o.at
                            );
                            seen += 1;
                        }
                    }
                }
            }
            assert!(seen > 0, "{name} has no such site");
        }
        // The woods stand as they were a step outside it.
        let hand = &maps[0].1;
        assert!(hand.is_thicket(30 * 128 + 65));
        // And lie the same turned round, about the middle too.
        assert!(hand.growth.iter().eq(hand.growth.iter().rev()));
    }

    #[test]
    fn stamps_reach_the_tile_heights_the_sim_reads() {
        let map = Map::from_def(&tiny(Symmetry::None, 2));
        let n = map.tiles as usize;
        let unit = HEIGHT_UNITS as u16 / 16;
        // Inside the hill, outside it, and the water line, exactly.
        assert_eq!(map.heights[32 * n + 32], 120 * unit);
        assert_eq!(map.heights[100 * n + 100], 40 * unit);
        assert_eq!(map.water, 24 * unit);
        // The hill's edge fades: lower than the top, higher than the plain.
        let rim = map.heights[32 * n + 39];
        assert!(rim > 40 * unit && rim < 120 * unit, "{rim}");
        assert_eq!(map.cover[100 * n + 20], gc_sim::Cover::Wood as u8);
        assert_eq!(map.cover[100 * n + 30], gc_sim::Cover::Open as u8);
    }

    #[test]
    fn a_hill_is_ringed_by_cliffs_and_steep_ground() {
        let map = Map::from_def(&tiny(Symmetry::None, 2));
        let ground = map.tile_ground(&map.nav_costs());
        let n = map.tiles as usize;
        let at = |x: usize, y: usize| ground[y * n + x];
        assert_eq!(at(32, 32), crate::Ground::Open, "the hill top");
        assert_eq!(at(100, 100), crate::Ground::Open, "the plain");
        assert!(
            (36..42).any(|x| at(x, 32) == crate::Ground::Blocked),
            "a cliff on the hill's side"
        );
    }
}
