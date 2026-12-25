//! The map's picture: the minimap's live one, and the same ground without
//! fog for the lobby and the loading screen (docs/08-ui-ux.md, "The
//! minimap").
//!
//! [`MapGround`] is what does not change during a match, sampled once from
//! the map. [`compose`] lays over it what has changed (water, woods, the
//! fog) and the symbols on top.

use std::sync::Arc;

use gc_map::grown::Habitat;
use gc_map::{Kind, Map};
use gc_ui::draw::{MapPicture, PICTURE_SIDE};
use glam::Vec2;

use crate::fog::{EXPLORED, UNEXPLORED};

/// The picture's side, in pixels.
const SIDE: usize = PICTURE_SIDE as usize;
/// Ground never seen.
pub(crate) const DARK: [u8; 3] = [28, 22, 18];
/// How much of the colour ground seen before keeps, out of 256.
const DIMMED: u32 = 141;
/// The dark edge round every symbol.
const EDGE: [u8; 3] = [20, 14, 10];
/// The edge round the symbols of a dark side, which would be lost on the
/// dark edge and in the fog.
const PALE_EDGE: [u8; 3] = [176, 168, 148];
/// The light ring round what is selected.
const RING: [u8; 3] = [255, 250, 230];
/// How many frames it takes to look over the whole land again.
const SWEEP: usize = 60;

/// One sample of the ground.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Cell {
    colour: [u8; 3],
    /// Water as the map made it.
    wet: bool,
    /// Woods or thicket as the map made it.
    wood: bool,
}

/// The ground of a map as the picture draws it, and a still picture of it
/// with the sites marked.
#[derive(Clone)]
pub(crate) struct MapGround {
    cells: Arc<[Cell]>,
    /// Tiles a side.
    pub(crate) tiles: u32,
    pub(crate) still: MapPicture,
}

impl Default for MapGround {
    fn default() -> Self {
        MapGround {
            cells: vec![Cell::default(); SIDE * SIDE].into(),
            tiles: 1,
            still: MapPicture::plain([DARK[0], DARK[1], DARK[2], 255]),
        }
    }
}

/// The colour a site stands out in on a map's picture: villages amber, lairs
/// dark red, standing stones pale blue. (On a Conquest map only its trade
/// posts are marked: the rest of its marks come from the match.)
fn site_colour(kind: Kind) -> Option<[u8; 3]> {
    match kind {
        Kind::Village | Kind::Town | Kind::Bazaar => Some([222, 168, 64]),
        Kind::CreepCamp => Some([150, 40, 50]),
        Kind::Shrine => Some([170, 214, 230]),
        _ => None,
    }
}

/// `c` lighter (`k` over 1) or darker.
fn shade(c: [u8; 3], k: f32) -> [u8; 3] {
    c.map(|v| (f32::from(v) * k).clamp(0.0, 255.0) as u8)
}

fn blend(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t) as u8)
}

impl MapGround {
    /// Sample `map`: the land's colour with shading from the north-west,
    /// water by its depth, woods, thickets and trails.
    pub(crate) fn new(map: &Map) -> MapGround {
        let n = map.tiles as f32;
        let per = n / SIDE as f32;
        // Heights at the samples, so the shading looks a sample to the
        // north-west without asking the map twice.
        let at = |i: usize| (i as f32 + 0.5) * per;
        let heights: Vec<f32> = (0..SIDE * SIDE)
            .map(|k| map.height_at(at(k % SIDE), at(k / SIDE)))
            .collect();
        let top = map.max_height().max(1.0);
        // A step of about a tile and a half, whatever the map's size.
        let step = ((1.5 / per).round() as usize).max(1);
        let cells: Vec<Cell> = (0..SIDE * SIDE)
            .map(|k| {
                let (px, py) = (k % SIDE, k / SIDE);
                let (x, z) = (at(px), at(py));
                let h = heights[k];
                let water = map.water_at(x, z);
                let tile = (z as usize).min(map.tiles as usize - 1) * map.tiles as usize
                    + (x as usize).min(map.tiles as usize - 1);
                if h < water {
                    let deep = ((water - h) / 1.6).clamp(0.0, 1.0);
                    return Cell {
                        colour: blend([92, 142, 168], [30, 58, 102], deep),
                        wet: true,
                        wood: false,
                    };
                }
                let trail = map
                    .habitat
                    .get(tile)
                    .is_some_and(|&b| Habitat::from_u8(b) == Habitat::Trail);
                let cover = map.cover.get(tile).copied().map(gc_sim::Cover::from_u8);
                let wood = cover == Some(gc_sim::Cover::Wood) && !trail;
                let colour = if wood {
                    // A speckle, so woods read as trees and not as paint.
                    let dot = if (px / 3 + py / 3) % 2 == 0 {
                        1.0
                    } else {
                        0.82
                    };
                    let c = if map.is_thicket(tile) {
                        [24, 52, 32]
                    } else {
                        [46, 92, 50]
                    };
                    shade(c, dot)
                } else if trail {
                    [172, 142, 98]
                } else if cover == Some(gc_sim::Cover::Grass) {
                    [116, 150, 72]
                } else if let Some(land) = map.land_at(tile) {
                    land.colour()
                } else {
                    blend([120, 132, 86], [168, 148, 116], (h / top).clamp(0.0, 1.0))
                };
                // Lit from the north-west: ground that rises to the
                // south-east faces away, and high ground is a little lighter.
                let nw = heights[py.saturating_sub(step) * SIDE + px.saturating_sub(step)];
                let slope = (h - nw) / (step as f32 * per * std::f32::consts::SQRT_2);
                let light = (1.0 + slope * 0.9).clamp(0.62, 1.34) * (0.9 + 0.22 * h / top);
                Cell {
                    colour: shade(colour, light),
                    wet: false,
                    wood,
                }
            })
            .collect();
        let mut ground = MapGround {
            cells: cells.into(),
            tiles: map.tiles,
            still: MapPicture::plain([0; 4]),
        };
        let conquest = map.is_conquest();
        let mut rgba = Vec::new();
        ground.paint(&Land::default(), None, &mut rgba);
        let mut canvas = Canvas {
            rgba: &mut rgba,
            scale: SIDE as f32 / n,
            edged: false,
        };
        for o in &map.objects {
            let post = matches!(o.kind, Kind::Village | Kind::Town | Kind::Bazaar);
            if let Some(c) = site_colour(o.kind).filter(|_| !conquest || post) {
                let at = Vec2::new(o.at.0 as f32 + 0.5, o.at.1 as f32 + 0.5);
                canvas.square(at, 6.0, c);
            }
        }
        ground.still = MapPicture::new(rgba);
        ground
    }

    /// The ground with what has changed on it and the fog over it.
    fn paint(&self, land: &Land, fog: Option<Fog>, out: &mut Vec<u8>) {
        out.clear();
        out.resize(SIDE * SIDE * 4, 255);
        let tiles = self.tiles as usize;
        let tile_of: Vec<usize> = (0..SIDE).map(|p| p * tiles / SIDE).collect();
        // A fog of another size is not this map's, and shows nothing.
        let lit = |tile: usize| match fog {
            None => 255,
            Some(f) if f.grid.len() == tiles * tiles => f.grid[tile],
            Some(_) => UNEXPLORED,
        };
        for (py, (row, cells)) in out
            .chunks_exact_mut(SIDE * 4)
            .zip(self.cells.chunks_exact(SIDE))
            .enumerate()
        {
            let ty = tile_of[py];
            for (px, (pixel, cell)) in row.chunks_exact_mut(4).zip(cells).enumerate() {
                let tile = ty * tiles + tile_of[px];
                let lit = lit(tile);
                if lit == UNEXPLORED {
                    pixel[..3].copy_from_slice(&DARK);
                    continue;
                }
                let mut c = cell.colour;
                let now = land.tiles.get(tile).copied().unwrap_or_default();
                if cell.wood && now & CLEARED != 0 {
                    c = [138, 140, 86];
                }
                if now & BURNT != 0 {
                    c = [62, 46, 36];
                }
                let (flooded, dry) = (now & FLOODED != 0, now & DRY != 0);
                if land.frozen && (flooded || cell.wet && !dry) {
                    c = [188, 208, 218];
                } else if flooded && !cell.wet {
                    c = [72, 128, 158];
                } else if dry && cell.wet {
                    c = [150, 128, 94];
                }
                if land.burning.binary_search(&tile).is_ok() {
                    c = [240, 128, 40];
                }
                if lit == EXPLORED {
                    c = c.map(|v| ((u32::from(v) * DIMMED) >> 8) as u8);
                }
                pixel[..3].copy_from_slice(&c);
            }
        }
    }
}

/// Dry land on the map, under water now.
pub(crate) const FLOODED: u8 = 1;
/// Water on the map, dry now.
pub(crate) const DRY: u8 = 2;
/// Nothing grows on it any more.
pub(crate) const CLEARED: u8 = 4;
/// Its woods burnt.
pub(crate) const BURNT: u8 = 8;

/// What has changed about the land since the match began, as far as the
/// viewer knows: ground out of sight stays as it was last seen.
#[derive(Clone, Default)]
pub(crate) struct Land {
    /// Per tile, row by row, which of [`FLOODED`], [`DRY`], [`CLEARED`] and
    /// [`BURNT`] it is. Empty until first looked at.
    tiles: Vec<u8>,
    /// The row [`Land::look`] goes on from.
    next: usize,
    /// The water is ice.
    pub(crate) frozen: bool,
    /// Tiles seen on fire, by index, sorted.
    pub(crate) burning: Vec<usize>,
}

impl Land {
    /// Whether nothing has been looked at yet.
    pub(crate) fn untouched(&self) -> bool {
        self.tiles.is_empty()
    }

    /// Look at the next few rows of a map `side` tiles across: the whole of
    /// it in [`SWEEP`] calls, so that no frame reads it all. `in_sight` says
    /// whether a tile (by index) is seen now, and `now` what it is, given
    /// its place and what it was last seen as.
    pub(crate) fn look(
        &mut self,
        side: usize,
        in_sight: impl Fn(usize) -> bool,
        now: impl Fn(i32, i32, u8) -> u8,
    ) {
        if self.tiles.len() != side * side {
            self.tiles = vec![0; side * side];
            self.next = 0;
        }
        for _ in 0..side.div_ceil(SWEEP) {
            let y = self.next;
            self.next = (y + 1) % side;
            let row = &mut self.tiles[y * side..][..side];
            for (x, tile) in row.iter_mut().enumerate() {
                if in_sight(y * side + x) {
                    *tile = now(x as i32, y as i32, *tile);
                }
            }
        }
    }
}

/// The fog, a byte a tile as [`crate::fog::FogView`] keeps it.
#[derive(Clone, Copy)]
pub(crate) struct Fog<'a> {
    pub(crate) grid: &'a [u8],
    pub(crate) tiles: usize,
}

impl Fog<'_> {
    /// Whether the ground at `at` has ever been seen.
    pub(crate) fn found(&self, at: Vec2) -> bool {
        let clamp = |v: f32| (v.max(0.0) as usize).min(self.tiles.saturating_sub(1));
        self.grid
            .get(clamp(at.y) * self.tiles + clamp(at.x))
            .is_none_or(|&v| v != UNEXPLORED)
    }
}

/// A symbol on the picture, at a place in tiles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Mark {
    /// A gathering spot: a round seep or a pointed vein; `spent` is dim.
    Node { at: Vec2, marrow: bool, spent: bool },
    /// A creep camp: a tent, red while awake.
    Camp { at: Vec2, awake: bool, boss: bool },
    /// A hamlet: a house; `sacked` rings it in red, `open` in white.
    Hamlet {
        at: Vec2,
        colour: [u8; 3],
        sacked: bool,
        open: bool,
    },
    /// A shrine: a cross in its holder's colour.
    Shrine { at: Vec2, colour: [u8; 3] },
    /// The Titan's Heart: a large ringed disc.
    Heart { at: Vec2, colour: [u8; 3] },
    /// A frontier site, a Titan Event's spot or a siege holding: a hollow
    /// square.
    Site { at: Vec2, colour: [u8; 3] },
    /// Where an enemy regiment now out of sight was last seen: a ring.
    LastSeen { at: Vec2, colour: [u8; 3] },
    /// A building's footprint; a main building is drawn larger.
    Building {
        at: Vec2,
        size: Vec2,
        colour: [u8; 3],
        main: bool,
        bridge: bool,
        dam: bool,
        selected: bool,
    },
    Regiment {
        at: Vec2,
        colour: [u8; 3],
        own: bool,
        selected: bool,
    },
    Hero {
        at: Vec2,
        colour: [u8; 3],
        own: bool,
        selected: bool,
    },
}

impl Mark {
    /// Where its middle is.
    fn at(&self) -> Vec2 {
        match *self {
            Mark::Node { at, .. }
            | Mark::Camp { at, .. }
            | Mark::Hamlet { at, .. }
            | Mark::Shrine { at, .. }
            | Mark::Heart { at, .. }
            | Mark::Site { at, .. }
            | Mark::LastSeen { at, .. }
            | Mark::Regiment { at, .. }
            | Mark::Hero { at, .. } => at,
            Mark::Building { at, size, .. } => at + size / 2.0,
        }
    }

    /// Whether the symbol shows only once its ground has been seen. The
    /// rest are given only when the side knows of them: it has found them,
    /// or they are told to all (Shrines, a Siege's holdings, a Tremor's
    /// beacon).
    fn waits_to_be_found(&self) -> bool {
        matches!(
            self,
            Mark::Node { .. } | Mark::Camp { .. } | Mark::Hamlet { .. }
        )
    }

    /// Drawn in this order, later on top.
    fn layer(&self) -> u8 {
        match self {
            Mark::Node { .. } => 0,
            Mark::Building { selected, .. } => 1 + u8::from(*selected),
            Mark::Site { .. } | Mark::Hamlet { .. } | Mark::Camp { .. } => 3,
            Mark::Shrine { .. } | Mark::Heart { .. } | Mark::LastSeen { .. } => 4,
            Mark::Regiment { own, selected, .. } => 5 + u8::from(*own) + 2 * u8::from(*selected),
            Mark::Hero { own, .. } => 9 + u8::from(*own),
        }
    }
}

/// The whole picture, into `out`. `marks` are sorted into drawing order;
/// `edged` puts a light edge round the regiments, heroes and buildings too
/// (Settings > High-contrast banners).
pub(crate) fn compose(
    ground: &MapGround,
    land: &Land,
    fog: Option<Fog>,
    marks: &mut [Mark],
    edged: bool,
    out: &mut Vec<u8>,
) {
    ground.paint(land, fog, out);
    marks.sort_by_key(Mark::layer);
    let mut canvas = Canvas {
        rgba: out,
        scale: SIDE as f32 / ground.tiles as f32,
        edged,
    };
    for m in marks.iter() {
        if m.waits_to_be_found() && fog.is_some_and(|f| !f.found(m.at())) {
            continue;
        }
        canvas.mark(m);
    }
}

/// The edge of a symbol in a side's `colour`: pale for the navy and the black
/// of the colour-blind palette.
fn edge_of(colour: [u8; 3]) -> [u8; 3] {
    let [r, g, b] = colour.map(u32::from);
    if r * 2 + g * 7 + b < 500 {
        PALE_EDGE
    } else {
        EDGE
    }
}

/// Draws symbols into the picture. Places are in tiles, sizes in pixels.
struct Canvas<'a> {
    rgba: &'a mut [u8],
    scale: f32,
    edged: bool,
}

impl Canvas<'_> {
    /// Fill the pixels of the box `half` round `centre` (pixels) that `inside`
    /// takes, given each one's offset from the centre.
    fn fill(
        &mut self,
        centre: Vec2,
        half: Vec2,
        colour: [u8; 3],
        inside: impl Fn(f32, f32) -> bool,
    ) {
        let lo = (centre - half).floor().max(Vec2::ZERO);
        let hi = (centre + half).ceil().min(Vec2::splat(SIDE as f32));
        for y in lo.y as usize..hi.y.max(0.0) as usize {
            for x in lo.x as usize..hi.x.max(0.0) as usize {
                let (dx, dy) = (x as f32 + 0.5 - centre.x, y as f32 + 0.5 - centre.y);
                if inside(dx, dy) {
                    let at = (y * SIDE + x) * 4;
                    self.rgba[at..at + 3].copy_from_slice(&colour);
                }
            }
        }
    }

    fn boxed(&mut self, centre: Vec2, half: Vec2, colour: [u8; 3]) {
        self.fill(centre, half, colour, |dx, dy| {
            dx.abs() <= half.x && dy.abs() <= half.y
        });
    }

    fn disc(&mut self, centre: Vec2, r: f32, colour: [u8; 3]) {
        self.fill(centre, Vec2::splat(r), colour, |dx, dy| {
            dx * dx + dy * dy <= r * r
        });
    }

    fn ring(&mut self, centre: Vec2, r: f32, t: f32, colour: [u8; 3]) {
        self.fill(centre, Vec2::splat(r), colour, |dx, dy| {
            let d = dx * dx + dy * dy;
            d <= r * r && d >= (r - t) * (r - t)
        });
    }

    fn diamond(&mut self, centre: Vec2, r: f32, colour: [u8; 3]) {
        self.fill(centre, Vec2::splat(r), colour, |dx, dy| {
            dx.abs() + dy.abs() <= r
        });
    }

    /// A square `r` pixels from middle to side at `at` (tiles), edged.
    fn square(&mut self, at: Vec2, r: f32, colour: [u8; 3]) {
        let c = at * self.scale;
        self.boxed(c, Vec2::splat(r + 2.0), EDGE);
        self.boxed(c, Vec2::splat(r), colour);
    }

    fn mark(&mut self, m: &Mark) {
        let c = m.at() * self.scale;
        match *m {
            Mark::Node { marrow, spent, .. } => {
                let mut colour = if marrow {
                    [226, 214, 196]
                } else {
                    [188, 210, 72]
                };
                if spent {
                    colour = shade(colour, 0.45);
                }
                if marrow {
                    self.diamond(c, 8.0, EDGE);
                    self.diamond(c, 5.5, colour);
                } else {
                    self.disc(c, 6.0, EDGE);
                    self.disc(c, 4.0, colour);
                }
            }
            Mark::Camp { awake, boss, .. } => {
                let r = if boss { 12.0 } else { 8.0 };
                let tent =
                    |r: f32| move |dx: f32, dy: f32| dy <= r * 0.7 && dy >= dx.abs() * 1.5 - r;
                self.fill(c, Vec2::splat(r + 4.0), EDGE, tent(r + 2.5));
                let colour = if awake { [236, 74, 50] } else { [164, 92, 84] };
                self.fill(c, Vec2::splat(r + 2.0), colour, tent(r));
            }
            Mark::Hamlet {
                colour,
                sacked,
                open,
                ..
            } => {
                if sacked {
                    self.ring(c, 16.0, 3.0, [235, 66, 44]);
                } else if open {
                    self.ring(c, 16.0, 3.0, RING);
                }
                let house = |r: f32| {
                    move |dx: f32, dy: f32| {
                        (dy >= -0.2 * r && dy <= r && dx.abs() <= 0.75 * r)
                            || (dy < -0.2 * r && dy >= dx.abs() - r - 0.2 * r)
                    }
                };
                self.fill(c, Vec2::splat(14.0), edge_of(colour), house(11.0));
                self.fill(c, Vec2::splat(11.0), colour, house(8.0));
            }
            Mark::Shrine { colour, .. } => {
                for half in [Vec2::new(5.0, 10.0), Vec2::new(10.0, 5.0)] {
                    self.boxed(c, half, edge_of(colour));
                }
                self.boxed(c, Vec2::new(2.5, 7.5), colour);
                self.boxed(c, Vec2::new(7.5, 2.5), colour);
            }
            Mark::Heart { colour, .. } => {
                self.disc(c, 16.0, edge_of(colour));
                self.disc(c, 13.0, colour);
                self.ring(c, 9.0, 3.0, RING);
            }
            Mark::Site { colour, .. } => {
                self.boxed(c, Vec2::splat(8.0), edge_of(colour));
                self.boxed(c, Vec2::splat(6.0), colour);
                self.boxed(c, Vec2::splat(2.5), EDGE);
            }
            // Hollow: nobody is known to be there now.
            Mark::LastSeen { colour, .. } => {
                self.ring(c, 11.0, 6.0, edge_of(colour));
                self.ring(c, 9.5, 3.0, colour);
            }
            Mark::Building {
                size,
                colour,
                main,
                bridge,
                dam,
                selected,
                ..
            } => {
                let half = size * self.scale / 2.0;
                if bridge || dam {
                    let k = if dam { [168, 162, 150] } else { [150, 112, 70] };
                    self.boxed(c, half.max(Vec2::splat(2.0)), k);
                    // Whose it is, in the middle.
                    self.boxed(c, Vec2::splat(1.5), colour);
                    return;
                }
                let half = half.max(Vec2::splat(if main { 11.0 } else { 5.0 }));
                let rim = if selected { RING } else { edge_of(colour) };
                if self.edged {
                    self.boxed(c, half + Vec2::splat(5.0), EDGE);
                    self.boxed(c, half + Vec2::splat(3.0), RING);
                }
                self.boxed(c, half + Vec2::splat(2.0), rim);
                self.boxed(c, half, colour);
                if main {
                    self.boxed(c, half * 0.45, EDGE);
                    self.boxed(c, half * 0.45 - Vec2::splat(2.0), RING);
                }
            }
            Mark::Regiment {
                colour,
                own,
                selected,
                ..
            } => {
                let r = if own { 6.0 } else { 4.5 };
                if selected {
                    self.ring(c, r * 2.0 + 2.0, 3.0, RING);
                }
                if self.edged {
                    self.boxed(c, Vec2::splat(r + 5.0), EDGE);
                    self.boxed(c, Vec2::splat(r + 3.0), RING);
                } else {
                    self.boxed(c, Vec2::splat(r + 2.0), edge_of(colour));
                }
                self.boxed(c, Vec2::splat(r), colour);
            }
            Mark::Hero {
                colour,
                own,
                selected,
                ..
            } => {
                let r = if own { 11.0 } else { 9.0 };
                if selected {
                    self.ring(c, r + 7.0, 3.0, RING);
                }
                if self.edged {
                    self.diamond(c, r + 7.0, EDGE);
                    self.diamond(c, r + 4.0, RING);
                } else {
                    self.diamond(c, r + 3.5, edge_of(colour));
                }
                self.diamond(c, r, colour);
                self.diamond(c, 3.0, RING);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(tiles: u32) -> MapGround {
        MapGround {
            cells: vec![
                Cell {
                    colour: [100, 140, 70],
                    wet: false,
                    wood: false,
                };
                SIDE * SIDE
            ]
            .into(),
            tiles,
            ..MapGround::default()
        }
    }

    fn pixel(out: &[u8], ground: &MapGround, at: Vec2) -> [u8; 3] {
        let p = at * (SIDE as f32 / ground.tiles as f32);
        let k = (p.y as usize * SIDE + p.x as usize) * 4;
        [out[k], out[k + 1], out[k + 2]]
    }

    /// The west half seen now, the next quarter seen before, the rest never.
    fn fog(tiles: usize) -> Vec<u8> {
        (0..tiles * tiles)
            .map(|k| match (k % tiles) * 4 / tiles {
                0 | 1 => 255,
                2 => EXPLORED,
                _ => UNEXPLORED,
            })
            .collect()
    }

    #[test]
    fn ground_never_seen_is_dark_and_ground_seen_before_is_dimmed() {
        let ground = flat(64);
        let grid = fog(64);
        let mut out = Vec::new();
        let f = Fog {
            grid: &grid,
            tiles: 64,
        };
        compose(&ground, &Land::default(), Some(f), &mut [], false, &mut out);
        assert_eq!(out.len(), SIDE * SIDE * 4);
        assert_eq!(pixel(&out, &ground, Vec2::new(10.0, 10.0)), [100, 140, 70]);
        let dimmed = pixel(&out, &ground, Vec2::new(40.0, 10.0));
        assert_eq!(dimmed, [55, 77, 38], "about 55%");
        assert_eq!(pixel(&out, &ground, Vec2::new(60.0, 10.0)), DARK);
        // No fog shows all.
        compose(&ground, &Land::default(), None, &mut [], false, &mut out);
        assert_eq!(pixel(&out, &ground, Vec2::new(60.0, 10.0)), [100, 140, 70]);
    }

    #[test]
    fn a_dark_side_has_a_pale_edge() {
        use gc_ui::lobby::{COLORBLIND_COLORS, PLAYER_COLORS};
        for (name, colour) in PLAYER_COLORS.into_iter().chain(COLORBLIND_COLORS) {
            let dark = matches!(name, "Navy" | "Black");
            assert_eq!(edge_of(colour) == PALE_EDGE, dark, "{name}");
        }
        let ground = flat(64);
        let fog = Fog {
            grid: &fog(64),
            tiles: 64,
        };
        let colour = COLORBLIND_COLORS[1].1;
        let at = Vec2::new(60.0, 20.0);
        let mut out = Vec::new();
        let site = &mut [Mark::Site { at, colour }];
        compose(&ground, &Land::default(), Some(fog), site, false, &mut out);
        // Seven pixels from the middle, at eight to a tile.
        let rim = pixel(&out, &ground, at + Vec2::new(0.875, 0.0));
        assert_eq!(rim, PALE_EDGE);
    }

    #[test]
    fn places_in_ground_never_seen_are_not_drawn() {
        let ground = flat(64);
        let grid = fog(64);
        let f = Fog {
            grid: &grid,
            tiles: 64,
        };
        let at = |x: f32| Vec2::new(x, 20.0);
        let colour = [1, 2, 3];
        let found = |x: f32| {
            [
                Mark::Node {
                    at: at(x),
                    marrow: false,
                    spent: false,
                },
                Mark::Camp {
                    at: at(x),
                    awake: true,
                    boss: false,
                },
                Mark::Hamlet {
                    at: at(x),
                    colour,
                    sacked: false,
                    open: false,
                },
            ]
        };
        // Told to all.
        let told = |x: f32| {
            [
                Mark::Shrine { at: at(x), colour },
                Mark::Site { at: at(x), colour },
            ]
        };
        let mut bare = Vec::new();
        compose(
            &ground,
            &Land::default(),
            Some(f),
            &mut [],
            false,
            &mut bare,
        );
        let mut out = Vec::new();
        for m in found(60.0) {
            compose(
                &ground,
                &Land::default(),
                Some(f),
                &mut [m],
                false,
                &mut out,
            );
            assert!(out == bare, "{m:?} shows in the dark");
        }
        for m in found(40.0).into_iter().chain(told(60.0)) {
            compose(
                &ground,
                &Land::default(),
                Some(f),
                &mut [m],
                false,
                &mut out,
            );
            assert!(out != bare, "{m:?} is hidden");
        }
    }

    #[test]
    fn regiments_stand_over_the_ground_in_their_colour_with_a_dark_edge() {
        let ground = flat(256);
        let at = Vec2::new(100.0, 100.0);
        let mut marks = [Mark::Regiment {
            at,
            colour: [200, 30, 30],
            own: true,
            selected: false,
        }];
        let mut out = Vec::new();
        compose(&ground, &Land::default(), None, &mut marks, false, &mut out);
        assert_eq!(pixel(&out, &ground, at), [200, 30, 30]);
        assert_eq!(pixel(&out, &ground, at + Vec2::new(3.5, 0.0)), EDGE);
        // A symbol at the map's corner is clipped, not wrapped.
        let mut corner = [Mark::Hero {
            at: Vec2::ZERO,
            colour: [1, 2, 3],
            own: true,
            selected: true,
        }];
        compose(
            &ground,
            &Land::default(),
            None,
            &mut corner,
            false,
            &mut out,
        );
        assert_eq!(
            pixel(&out, &ground, Vec2::new(250.0, 250.0)),
            [100, 140, 70]
        );
    }

    #[test]
    fn floods_dried_beds_and_fires_show() {
        let mut cells = vec![Cell::default(); SIDE * SIDE];
        for (k, c) in cells.iter_mut().enumerate() {
            c.wet = k % SIDE < SIDE / 2;
            c.colour = if c.wet { [30, 60, 100] } else { [100, 140, 70] };
        }
        let ground = MapGround {
            cells: cells.into(),
            tiles: 64,
            ..MapGround::default()
        };
        // The river has left its bed and lies over the ground beside it.
        let mut land = Land {
            tiles: (0..64 * 64)
                .map(|k| if k % 64 >= 32 { FLOODED } else { DRY })
                .collect(),
            burning: vec![63 * 64 + 63],
            ..Land::default()
        };
        let mut out = Vec::new();
        compose(&ground, &land, None, &mut [], false, &mut out);
        assert_eq!(pixel(&out, &ground, Vec2::new(5.0, 5.0)), [150, 128, 94]);
        assert_eq!(pixel(&out, &ground, Vec2::new(40.0, 5.0)), [72, 128, 158]);
        assert_eq!(pixel(&out, &ground, Vec2::new(63.5, 63.5)), [240, 128, 40]);
        // Winter freezes the water where it stands.
        land.frozen = true;
        compose(&ground, &land, None, &mut [], false, &mut out);
        assert_eq!(pixel(&out, &ground, Vec2::new(5.0, 5.0)), [150, 128, 94]);
        assert_eq!(pixel(&out, &ground, Vec2::new(40.0, 5.0)), [188, 208, 218]);
    }

    #[test]
    fn land_out_of_sight_stays_as_last_seen() {
        let mut land = Land::default();
        // A sweep of a map 100 tiles across, the west half in sight.
        let sweep = |land: &mut Land, sees: fn(usize) -> bool, now: u8| {
            for _ in 0..SWEEP {
                land.look(100, sees, |_, _, _| now);
            }
        };
        sweep(&mut land, |k| k % 100 < 50, BURNT);
        let count = |land: &Land, what: u8| land.tiles.iter().filter(|&&t| t == what).count();
        assert_eq!((count(&land, BURNT), count(&land, 0)), (5000, 5000));
        // Nothing seen, nothing learnt; then all of it.
        sweep(&mut land, |_| false, FLOODED);
        assert_eq!(count(&land, BURNT), 5000);
        sweep(&mut land, |_| true, FLOODED);
        assert_eq!(count(&land, FLOODED), 100 * 100);
    }

    #[test]
    fn a_fog_of_another_map_shows_nothing() {
        let ground = flat(64);
        let mut out = Vec::new();
        let f = Fog {
            grid: &[255; 32 * 32],
            tiles: 32,
        };
        compose(&ground, &Land::default(), Some(f), &mut [], false, &mut out);
        assert_eq!(pixel(&out, &ground, Vec2::new(10.0, 10.0)), DARK);
    }

    /// A Field Battle's villages and stones show on its still picture in
    /// their own colours; a Conquest map's only marks its trade posts.
    #[test]
    fn the_still_picture_marks_a_field_maps_sites() {
        let field = gc_map::FieldMap {
            choice: gc_map::WILDS + 1,
            tiles: 512,
            seed: 3,
            ring: 0,
        }
        .make();
        let amber = site_colour(Kind::Village).unwrap();
        let ground = MapGround::new(&field);
        let site = (field.objects.iter())
            .find(|o| o.kind == Kind::Village)
            .expect("a village");
        let at = Vec2::new(site.at.0 as f32 + 0.5, site.at.1 as f32 + 0.5);
        assert_eq!(pixel(&ground.still.rgba, &ground, at), amber);
        let conquest = Map::from_def(
            &gc_map::conquest::describe_wilds(512, 3, gc_map::wilds::Wildness::Plains).unwrap(),
        );
        let still = MapGround::new(&conquest).still;
        let has = |c: [u8; 3]| still.rgba.chunks_exact(4).any(|p| p[..3] == c);
        assert!(has(amber), "a Conquest map's trade posts");
        assert!(!has(site_colour(Kind::CreepCamp).unwrap()));
    }
}
