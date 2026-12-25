//! The factions' lands, drawn over the ground (docs/33-faction-lands.md).
//!
//! The simulation says where each faction's land spreads from: the Brood's
//! linked Hives and Pustules (`World::veins`, with how far their veins
//! reach), the Choir's fields of power, and the finished buildings of the
//! Clans and the Concord. A few times a second this turns that into a grid
//! for the renderer, four bytes a tile: how much of the tile the land
//! covers, whose land it is, and how far it is from the nearest source. The
//! shader draws the ground; this decides only where. The land is not a ring
//! round each building: it spreads from tile to tile over uneven ground
//! ([`spread`]), so it runs out in tongues and falls short in bays,
//! and stops at water and cliffs. The cover grows
//! outwards over a few seconds when a building appears and fades when one is
//! lost, so the land creeps rather than appears. Presentation only: it reads
//! the world and writes nothing to it.

use std::cell::Cell;
use std::collections::BinaryHeap;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gc_data::Faction;
use gc_render::{LAND_BROOD, LAND_CHOIR, LAND_CLANS, LAND_CONCORD, Renderer};
use gc_sim::structures::Role;
use gc_sim::terrain::HEIGHT_UNITS;
use gc_sim::{StructureView, Terrain, World};
use glam::Vec2;

use crate::buildings::{Table, centre_of};

/// The grid is redrawn this often.
const EVERY: Duration = Duration::from_millis(250);
/// How fast the cover spreads and withdraws, in full covers a second.
const GROW: f32 = 0.3;
const FADE: f32 = 0.6;
/// How far the Clans' and the Concord's land reaches from the edge of a
/// main building, an outpost and any other building, in tiles. Walls and
/// towers spread none.
const MAIN_REACH: f32 = 14.0;
const OUTPOST_REACH: f32 = 8.0;
const OTHER_REACH: f32 = 4.5;
/// Half the width of the corridor of land between a building and the one it
/// links through, in tiles.
const CORRIDOR: f32 = 2.6;
/// The Clans' and the Concord's buildings are joined to the nearest main
/// building or outpost of their side, if one is this near (tiles, centre to
/// centre).
const LINK: f32 = 26.0;
/// How far a corridor wanders off the straight line, in tiles.
const WANDER: f32 = 2.2;
/// The land thins to nothing over the last of its reach, this many tiles: the
/// Clans' and the Concord's, and the Brood's and the Choir's.
const SETTLED_FRAY: f32 = 4.0;
const RULED_FRAY: f32 = 1.5;
/// What a tile of ground costs the spreading land, in tiles of its reach, on
/// the easiest and the hardest ground.
const SETTLED_GOING: (f32, f32) = (0.5, 2.6);
/// The Brood's and the Choir's land says where they can build, so it lies as
/// the simulation measures that: straight from the building's edge, over any
/// ground. So it is no clean ring, small bays up to this many tiles deep are
/// missing.
const RULED_RAGGED: f32 = 2.0;
/// The Brood's has deep bays too, up to this share of its reach, with veins
/// and patches in them that carry on to where the land ends.
const BROOD_BAYS: f32 = 0.5;
/// The spread is counted in this many parts of a tile.
const PARTS: f32 = 256.0;
/// Ground steeper than this between two tiles, in tiles of height, is a
/// cliff (too steep to walk).
const CLIFF: f32 = 0.6;
/// Distances are stored in quarter tiles, up to this many tiles (the shader
/// scales them back).
const FAR: f32 = 63.75;

/// One building the land spreads from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    /// Whose land it is (`LAND_BROOD`...).
    pub kind: u8,
    pub centre: Vec2,
    /// Half the footprint's sides.
    pub half: Vec2,
    /// How far from the edge the land reaches, in tiles.
    pub reach: f32,
    /// The centre of the building it links through, when that is shown too.
    pub linked: Option<Vec2>,
}

impl Source {
    /// How far `p` is from the building's edge, in tiles; 0 inside.
    fn outside(&self, p: Vec2) -> f32 {
        ((p - self.centre).abs() - self.half)
            .max(Vec2::ZERO)
            .length()
    }
}

#[derive(Default)]
pub struct LandView {
    land: Land,
    /// When the grid was last drawn.
    last: Option<Instant>,
    /// Whether the cover had stopped moving.
    settled: bool,
    /// Whether the renderer holds anything but bare ground.
    shown: bool,
    /// Whether the last match's land may still be on the renderer.
    stale: bool,
    /// Where the land will head, being worked out for `land.sources` beside
    /// the game: some milliseconds, too long for a frame. Taken at the next
    /// redraw, so runs repeat exactly.
    coming: Option<JoinHandle<Spread>>,
}

/// The land per tile, in the order of the map.
#[derive(Default)]
struct Land {
    tiles: usize,
    /// What it spreads from. The next two are worked out when this changes
    /// ([`spread`]).
    sources: Vec<Source>,
    /// Where the land is heading and how far from the nearest source.
    target: Vec<f32>,
    dist: Vec<f32>,
    /// How much is covered now.
    cover: Vec<f32>,
    /// Whose land each tile last was (0 for none yet, else a `Source::kind`),
    /// kept while it fades.
    owner: Vec<u8>,
    /// What the renderer is given.
    grid: Vec<u8>,
}

/// Where the land is heading, by tile ([`spread`]).
struct Spread {
    target: Vec<f32>,
    dist: Vec<f32>,
    /// Whose it is, where any is to be.
    owner: Vec<u8>,
}

/// What a step came to.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Step {
    /// Any land remains.
    any: bool,
    /// Some cover moved, so the grid differs from the last one.
    moved: bool,
}

impl LandView {
    /// Forget the land, for a new match.
    pub fn reset(&mut self) {
        *self = Self {
            stale: true,
            ..Self::default()
        };
    }

    /// Draw the factions' lands for the buildings `shown` allows (see
    /// `shown_to`). Call it every frame; it only redraws a few times a
    /// second, and does nothing where there is no land or it has settled.
    pub fn update(
        &mut self,
        now: Instant,
        renderer: &mut Renderer,
        world: &World,
        shown: impl Fn(&StructureView) -> bool + Copy,
        tiles: u32,
        table: &Table,
    ) {
        let elapsed = self.last.map(|t| now.duration_since(t));
        if elapsed.is_some_and(|e| e < EVERY) {
            return;
        }
        self.last = Some(now);
        if std::mem::take(&mut self.stale) {
            renderer.set_land(None);
        }
        let tiles = tiles as usize;
        let mut changed = false;
        if let Some(spread) = self.coming.take().and_then(|s| s.join().ok()) {
            self.land.head_for(spread);
            changed = true;
        }
        let sources = sources(world, shown, table);
        let same = sources == self.land.sources;
        if !changed && ((sources.is_empty() && !self.shown) || (self.settled && same)) {
            return;
        }
        // Land that is not yet on screen is shown as it stands, not grown
        // (a game just started or loaded, an enemy base just seen).
        let dt = elapsed
            .filter(|_| self.shown)
            .map_or(f32::INFINITY, |e| e.as_secs_f32());
        self.land.fit(tiles);
        if !same {
            self.land.sources.clone_from(&sources);
            let terrain = world.terrain().clone();
            let work = move || spread(tiles, &sources, &|x, y| barred(&terrain, tiles, x, y));
            if self.shown {
                self.coming = Some(std::thread::spawn(work));
            } else {
                self.land.head_for(work());
                changed = true;
            }
        }
        let step = self.land.step(dt);
        // The distances in the grid change with the sources even when no
        // cover moves.
        if step.moved || changed {
            renderer.set_land(step.any.then_some(self.land.grid.as_slice()));
        }
        self.settled = !step.moved && self.coming.is_none();
        self.shown = step.any;
    }
}

/// The buildings `side` is shown that spread land, as sources of it: the
/// Brood's veins, the Choir's fields of power, and what the Clans and the
/// Concord have built and finished.
pub(crate) fn sources(
    world: &World,
    shown: impl Fn(&StructureView) -> bool + Copy,
    table: &Table,
) -> Vec<Source> {
    let Some(structures) = world.structures() else {
        return Vec::new();
    };
    let source = |kind, s: &StructureView, reach: f32, linked| Source {
        kind,
        centre: centre_of(s.tile, s.width, s.depth),
        half: Vec2::new(f32::from(s.width), f32::from(s.depth)) / 2.0,
        reach,
        linked,
    };
    let veins = world.veins().filter_map(|v| {
        let s = structures.get(v.building).filter(|s| shown(s))?;
        let linked = structures
            .get(v.parent)
            .filter(|p| v.parent != v.building && shown(p))
            .map(|_| crate::from_fx_vec(v.from));
        Some(source(LAND_BROOD, &s, v.reach as f32, linked))
    });
    let fields = world.power_fields().filter_map(|f| {
        let s = structures.get(f.building).filter(|s| shown(s))?;
        Some(source(LAND_CHOIR, &s, f.reach as f32, None))
    });
    let settled = structures
        .iter()
        .filter(|s| s.finished() && shown(s))
        .filter_map(|s| {
            let kind = match table.faction(s.building)? {
                Faction::EmberClans => LAND_CLANS,
                Faction::CarrionConcord => LAND_CONCORD,
                _ => return None,
            };
            let reach = settled_reach(table.stats.get(usize::from(s.building))?.role)?;
            Some((s.owner, source(kind, &s, reach, None)))
        });
    // The middles of the main buildings and outposts, which the rest of a
    // settled base is joined to.
    let hubs: Vec<_> = (structures.iter())
        .filter(|s| s.finished() && shown(s))
        .filter(|s| {
            let role = table.stats.get(usize::from(s.building)).map(|b| b.role);
            matches!(role, Some(Role::Main | Role::Outpost))
        })
        .map(|s| (s.owner, centre_of(s.tile, s.width, s.depth)))
        .collect();
    let settled = settled.map(|(owner, mut s)| {
        let hub = (hubs.iter())
            .filter(|(o, at)| *o == owner && *at != s.centre)
            .map(|&(_, at)| at)
            .min_by(|a, b| {
                let gap = |p: &Vec2| p.distance_squared(s.centre);
                gap(a).total_cmp(&gap(b))
            });
        s.linked = hub.filter(|at| at.distance(s.centre) < LINK);
        s
    });
    veins.chain(fields).chain(settled).collect()
}

/// Whether the tile `(x, y)` of a map `tiles` across is water or a cliff,
/// which land cannot lie on. The water is the map's own: ice, a flood or a
/// bridge would leave its mark on the land until the next building.
fn barred(terrain: &Terrain, tiles: usize, x: usize, y: usize) -> bool {
    let at = |dx: f32, dy: f32| crate::fx_vec(Vec2::new(x as f32 + 0.5 + dx, y as f32 + 0.5 + dy));
    let here = terrain.height(at(0.0, 0.0));
    here < i32::from(terrain.level_of(y * tiles + x))
        || [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)]
            .iter()
            .any(|&(dx, dy)| {
                let rise = (terrain.height(at(dx, dy)) - here).abs();
                rise as f32 > CLIFF * HEIGHT_UNITS as f32
            })
}

/// Smooth noise at `p`, 0 to 1.
fn noise(p: Vec2) -> f32 {
    let cell = p.floor();
    let f = p - cell;
    let f = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let at = |dx: f32, dy: f32| {
        let c = cell + Vec2::new(dx, dy);
        let seed = (c.x as i32 as u32).wrapping_mul(0x9E37_79B1);
        crate::spread_hash(seed, c.y as i32 as u32 as usize, 0) * 0.5 + 0.5
    };
    let row = |dy: f32| at(0.0, dy) + (at(1.0, dy) - at(0.0, dy)) * f.x;
    row(0.0) + (row(1.0) - row(0.0)) * f.y
}

/// How hard the ground round `p` is for land to lie on, 0 to 1: the same
/// every match, in patches of several tiles.
fn hardness(p: Vec2) -> f32 {
    // Turned off the tiles' axes, so nothing lines up with them.
    let q = Vec2::new(p.x * 0.8 + p.y * 0.6, p.y * 0.8 - p.x * 0.6);
    let hard = noise(q / 5.5) * 0.6 + noise(q / 2.1 + 40.0) * 0.4;
    smooth(0.25, 0.75, hard)
}

/// How much of `RULED_RAGGED` is missing at `p`, 0 to 1: small bays, a tile
/// or three wide.
fn bays(p: Vec2) -> f32 {
    let q = Vec2::new(p.x * 0.8 + p.y * 0.6, p.y * 0.8 - p.x * 0.6);
    smooth(0.2, 0.8, noise(q / 3.1 + 17.0) * 0.6 + noise(q / 1.3) * 0.4)
}

/// How much of a deep bay of the Brood's land is at `p`, 0 to 1: none along
/// the winding veins that cross it.
fn deep_bays(p: Vec2) -> f32 {
    let q = Vec2::new(p.x * 0.8 + p.y * 0.6, p.y * 0.8 - p.x * 0.6);
    let bay = smooth(0.3, 0.55, noise(q / 4.0 + 71.0));
    // A line where the noise crosses its middle.
    let off = (noise(q / 3.0 + 23.0) - 0.5).abs();
    bay * smooth(0.04, 0.13, off)
}

/// How much of its reach the ruled land of `s` has left at `p`.
fn ruled_left(s: &Source, p: Vec2) -> f32 {
    // (A tile is reached by its near side, half a tile before its middle.)
    let left = (s.reach + 0.5 - s.outside(p)).min(s.reach);
    let deep = if s.kind == LAND_BROOD {
        s.reach * BROOD_BAYS * deep_bays(p)
    } else {
        0.0
    };
    left - (RULED_RAGGED * bays(p)).max(deep)
}

/// What the tile round `p` costs the Clans' and the Concord's land to cross,
/// in tiles of its reach.
fn going(p: Vec2) -> f32 {
    let (easy, tough) = SETTLED_GOING;
    easy + (tough - easy) * hardness(p)
}

/// Whether where land of `kind` lies is the simulation's rule, not only a
/// look.
fn ruled(kind: u8) -> bool {
    matches!(kind, LAND_BROOD | LAND_CHOIR)
}

/// How far the Clans' and the Concord's land reaches from a building of
/// `role`: none for walls and towers.
fn settled_reach(role: Role) -> Option<f32> {
    match role {
        Role::Main => Some(MAIN_REACH),
        Role::Outpost => Some(OUTPOST_REACH),
        Role::Housing | Role::Economy | Role::Production | Role::Tech | Role::Heroes => {
            Some(OTHER_REACH)
        }
        Role::Defence
        | Role::Wall
        | Role::Bridge
        | Role::Dam
        | Role::Ramp
        | Role::Stakes
        | Role::Barricade
        | Role::Bank
        | Role::Channel
        | Role::Trap => None,
    }
}

impl Land {
    /// Hold a map `tiles` across.
    fn fit(&mut self, tiles: usize) {
        if self.tiles != tiles {
            self.tiles = tiles;
            for v in [&mut self.target, &mut self.dist, &mut self.cover] {
                v.clear();
                v.resize(tiles * tiles, 0.0);
            }
            self.owner.clear();
            self.owner.resize(tiles * tiles, 0);
            self.grid.clear();
            self.grid.resize(tiles * tiles * 4, 0);
        }
    }

    /// Head for `to` from now on. What fades keeps its owner.
    fn head_for(&mut self, to: Spread) {
        self.target = to.target;
        self.dist = to.dist;
        for (owner, new) in self.owner.iter_mut().zip(to.owner) {
            if new != 0 {
                *owner = new;
            }
        }
    }

    /// Move the cover towards where it is heading, `dt` seconds on, and fill
    /// `grid`.
    fn step(&mut self, dt: f32) -> Step {
        let mut step = Step {
            any: false,
            moved: false,
        };
        for (i, (cover, &target)) in self.cover.iter_mut().zip(&self.target).enumerate() {
            let before = *cover;
            *cover = if target > before {
                (before + GROW * dt).min(target)
            } else {
                (before - FADE * dt).max(target)
            };
            step.moved |= *cover != before;
            let texel = &mut self.grid[i * 4..i * 4 + 4];
            // Bare tiles keep their distance (far), so the edge of the land
            // does not blend towards a source.
            texel[2] = (self.dist[i] * 4.0).round().min(255.0) as u8;
            if *cover > 0.0 {
                step.any = true;
                texel[0] = (*cover * 255.0).round() as u8;
                texel[1] = self.owner[i];
            } else {
                texel[..2].fill(0);
            }
        }
        step
    }
}

/// Work out where the land is heading: from each source it runs from tile to
/// tile, spending its reach on the ground it crosses (`going`), and from a
/// corridor to the building it links through; the Brood's and the Choir's lies
/// on all its reach at once (`ruled_left`). Where lands meet, the one with
/// the most reach left has the tile. `barred`: the tiles land cannot lie on.
fn spread(tiles: usize, sources: &[Source], barred: &dyn Fn(usize, usize) -> bool) -> Spread {
    let mut to = Spread {
        target: vec![0.0; tiles * tiles],
        dist: vec![FAR; tiles * tiles],
        owner: vec![0; tiles * tiles],
    };
    // Whether a tile is barred, once it has been asked.
    let known = vec![Cell::new(None); tiles * tiles];
    let barred = |i: usize| {
        known[i].get().unwrap_or_else(|| {
            let is = barred(i % tiles, i / tiles);
            known[i].set(Some(is));
            is
        })
    };
    // Tiles to take, the one with the most reach left first: what is left,
    // the tile, and the source.
    let mut next = BinaryHeap::new();
    // The most any way to a tile has left so far, so worse ones are not
    // queued.
    let mut most = vec![0u32; tiles * tiles];
    // A river holds the Clans and the Concord back. The others' veins and
    // fields reach over it, as the rules have it, so nothing of the first two
    // may take a tile of it from them.
    let mut queue = |next: &mut BinaryHeap<_>, left: u32, i: usize, n: usize| {
        if left > most[i] && (ruled(sources[n].kind) || !barred(i)) {
            most[i] = left;
            next.push((left, i, n));
        }
    };
    for (n, s) in sources.iter().enumerate() {
        let own = if ruled(s.kind) { s.reach + 0.5 } else { 0.0 };
        let pad = s.half + own;
        for (x, y) in tiles_in(s.centre - pad, s.centre + pad, tiles) {
            let mut left = s.reach;
            if ruled(s.kind) {
                left = ruled_left(s, Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
            }
            queue(&mut next, (left.max(0.0) * PARTS) as u32, y * tiles + x, n);
        }
        for p in s.linked.iter().flat_map(|&to| corridor(s.centre, to)) {
            if ruled(s.kind) {
                let pad = Vec2::splat(CORRIDOR);
                for (x, y) in tiles_in(p - pad, p + pad, tiles) {
                    let left = CORRIDOR - p.distance(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
                    queue(&mut next, (left.max(0.0) * PARTS) as u32, y * tiles + x, n);
                }
            } else if p.min_element() >= 0.0 && p.max_element() < tiles as f32 {
                let i = p.y as usize * tiles + p.x as usize;
                queue(&mut next, (CORRIDOR * PARTS) as u32, i, n);
            }
        }
    }
    let mut taken = vec![false; tiles * tiles];
    while let Some((left, i, n)) = next.pop() {
        if std::mem::replace(&mut taken[i], true) {
            continue;
        }
        let (x, y) = (i % tiles, i / tiles);
        let kind = sources[n].kind;
        if !barred(i) {
            let fray = if ruled(kind) {
                RULED_FRAY
            } else {
                SETTLED_FRAY
            };
            to.owner[i] = kind;
            to.target[i] = smooth(0.0, fray, left as f32 / PARTS);
        }
        if ruled(kind) {
            continue;
        }
        let cost = going(Vec2::new(x as f32 + 0.5, y as f32 + 0.5)) * PARTS;
        for (dx, dy) in [
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ] {
            let (Some(x), Some(y)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else {
                continue;
            };
            let far = if dx != 0 && dy != 0 {
                std::f32::consts::SQRT_2
            } else {
                1.0
            };
            let left = left.saturating_sub((cost * far) as u32);
            if x < tiles && y < tiles {
                queue(&mut next, left, y * tiles + x, n);
            }
        }
    }
    for s in sources {
        // As far as the land can have run, and the corridor with it.
        let pad = Vec2::splat(s.reach / SETTLED_GOING.0 + WANDER + CORRIDOR);
        let end = s.linked.unwrap_or(s.centre);
        let (lo, hi) = (
            (s.centre - s.half).min(end) - pad,
            (s.centre + s.half).max(end) + pad,
        );
        for (x, y) in tiles_in(lo, hi, tiles) {
            let i = y * tiles + x;
            if to.target[i] > 0.0 && to.owner[i] == s.kind {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                to.dist[i] = to.dist[i].min(s.outside(p));
            }
        }
    }
    to
}

/// The tiles from `lo` to `hi` on a map `tiles` across.
fn tiles_in(lo: Vec2, hi: Vec2, tiles: usize) -> impl Iterator<Item = (usize, usize)> {
    let (lo, hi) = (lo.max(Vec2::ZERO), hi.min(Vec2::splat(tiles as f32)));
    let (x0, x1) = (lo.x as usize, hi.x.ceil().max(0.0) as usize);
    (lo.y as usize..hi.y.ceil().max(0.0) as usize).flat_map(move |y| (x0..x1).map(move |x| (x, y)))
}

/// The middle of the corridor from `a` to `b`, a point every half tile: it
/// wanders as a path does, and meets both ends.
fn corridor(a: Vec2, b: Vec2) -> impl Iterator<Item = Vec2> {
    let along = b - a;
    let steps = (along.length() * 2.0).ceil().max(1.0);
    let side = along.normalize_or_zero().perp();
    (0..=steps as usize).map(move |k| {
        let t = k as f32 / steps;
        let p = a + along * t;
        let ends = (t * (1.0 - t) * 4.0).min(1.0);
        p + side * ((noise(p / 5.0 + 90.0) - 0.5) * 2.0 * WANDER * ends)
    })
}

/// 0 below `a`, 1 above `b`, smooth between.
pub(crate) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPEN: fn(usize, usize) -> bool = |_, _| false;

    /// Head for what `sources` ask for on a map `tiles` across, and move
    /// `dt` seconds towards it.
    fn step(
        land: &mut Land,
        tiles: usize,
        sources: &[Source],
        dt: f32,
        barred: &dyn Fn(usize, usize) -> bool,
    ) -> Step {
        land.fit(tiles);
        land.head_for(spread(tiles, sources, barred));
        land.step(dt)
    }

    fn hive() -> Source {
        Source {
            kind: LAND_BROOD,
            centre: Vec2::new(32.0, 32.0),
            half: Vec2::splat(2.5),
            reach: 15.0,
            linked: None,
        }
    }

    fn texel(land: &Land, x: usize, y: usize) -> [u8; 4] {
        let i = (y * land.tiles + x) * 4;
        land.grid[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn land_spreads_from_a_source_and_stops_at_its_reach() {
        let mut land = Land::default();
        // The first look shows the land as it stands.
        assert!(step(&mut land, 64, &[hive()], f32::INFINITY, &OPEN).any);
        let centre = texel(&land, 32, 32);
        assert_eq!((centre[0], centre[1]), (255, LAND_BROOD));
        // 2.5 to the edge, 15 of reach: 20 tiles from the centre is bare.
        assert_eq!(texel(&land, 52, 32)[0], 0);
        // Between, it thins and the distance grows.
        let (near, far) = (texel(&land, 40, 32), texel(&land, 49, 32));
        assert!(near[0] > far[0], "{near:?} {far:?}");
        assert!(near[2] < far[2], "{near:?} {far:?}");
    }

    #[test]
    fn the_cover_creeps_out_over_seconds_and_withdraws_when_the_source_goes() {
        let mut land = Land::default();
        step(&mut land, 64, &[hive()], 0.0, &OPEN);
        assert!(land.cover.iter().all(|&c| c == 0.0));
        step(&mut land, 64, &[hive()], 1.0, &OPEN);
        let after_a_second = land.cover[32 * 64 + 32];
        assert!((after_a_second - GROW).abs() < 1e-4, "{after_a_second}");
        for _ in 0..8 {
            step(&mut land, 64, &[hive()], 1.0, &OPEN);
        }
        assert_eq!(land.cover[32 * 64 + 32], 1.0);
        // The source is lost: it fades, not vanishes, and then goes.
        assert!(step(&mut land, 64, &[], 1.0, &OPEN).any);
        assert!(land.cover[32 * 64 + 32] < 1.0);
        for _ in 0..3 {
            step(&mut land, 64, &[], 1.0, &OPEN);
        }
        assert!(!step(&mut land, 64, &[], 1.0, &OPEN).any);
        // Bare, and far from any source.
        assert_eq!(texel(&land, 32, 32), [0, 0, 255, 0]);
    }

    #[test]
    fn a_linked_building_is_joined_to_its_parent_by_a_corridor() {
        let mut land = Land::default();
        let pustule = Source {
            kind: LAND_BROOD,
            centre: Vec2::new(52.0, 32.0),
            half: Vec2::splat(1.0),
            reach: 3.0,
            linked: Some(Vec2::new(32.0, 32.0)),
        };
        step(&mut land, 64, &[hive(), pustule], f32::INFINITY, &OPEN);
        // Midway the two reaches do not meet (15 from the hive's edge and 3
        // from the pustule's leave a gap), but the corridor does.
        assert!(texel(&land, 44, 32)[0] > 200);
        // Off the corridor it is bare.
        assert_eq!(texel(&land, 44, 60)[0], 0);
    }

    #[test]
    fn a_settled_land_reports_no_movement() {
        let mut land = Land::default();
        let first = step(&mut land, 64, &[hive()], f32::INFINITY, &OPEN);
        assert_eq!(
            first,
            Step {
                any: true,
                moved: true
            }
        );
        // Nothing asked for has changed, so nothing moves.
        let again = step(&mut land, 64, &[hive()], 0.25, &OPEN);
        assert_eq!(
            again,
            Step {
                any: true,
                moved: false
            }
        );
        // A lost source moves it again.
        assert!(step(&mut land, 64, &[], 0.25, &OPEN).moved);
    }

    #[test]
    fn where_two_lands_overlap_the_one_with_more_cover_takes_the_tile() {
        let clans = Source {
            kind: LAND_CLANS,
            centre: Vec2::new(52.0, 32.0),
            ..hive()
        };
        for sources in [[hive(), clans], [clans, hive()]] {
            let mut land = Land::default();
            step(&mut land, 64, &sources, f32::INFINITY, &OPEN);
            // Each keeps the tiles by its own building, and where one's
            // cover has thinned the other's takes over, in either order.
            assert_eq!(texel(&land, 32, 32)[1], LAND_BROOD);
            assert_eq!(texel(&land, 34, 32)[1], LAND_BROOD);
            assert_eq!(texel(&land, 52, 32)[1], LAND_CLANS);
            assert_eq!(texel(&land, 46, 32)[1], LAND_CLANS);
        }
    }

    fn hall() -> Source {
        Source {
            kind: LAND_CLANS,
            reach: MAIN_REACH,
            ..hive()
        }
    }

    #[test]
    fn a_hall_s_land_is_no_circle_and_stops_at_a_river() {
        let mut land = Land::default();
        step(&mut land, 64, &[hall()], f32::INFINITY, &OPEN);
        // How far it runs each way, from the middle.
        let runs: Vec<usize> = [(1, 0), (0, 1), (-1, 0), (0, -1)]
            .into_iter()
            .map(|(dx, dy): (i32, i32)| {
                (0..31)
                    .take_while(|k| {
                        texel(&land, (32 + dx * k) as usize, (32 + dy * k) as usize)[0] > 60
                    })
                    .count()
            })
            .collect();
        let (least, most) = (runs.iter().min().unwrap(), runs.iter().max().unwrap());
        assert!(most - least >= 2, "{runs:?}");
        // A river east of it: nothing on it, and nothing past it.
        let mut land = Land::default();
        step(&mut land, 64, &[hall()], f32::INFINITY, &|x, _| x == 38);
        assert!(texel(&land, 37, 32)[0] > 200);
        for x in 38..64 {
            assert!((0..64).all(|y| texel(&land, x, y)[0] == 0), "{x}");
        }
    }

    #[test]
    fn the_brood_s_land_never_runs_past_its_reach() {
        let mut land = Land::default();
        step(&mut land, 64, &[hive()], f32::INFINITY, &|x, _| x == 40);
        // It is no disc: much of its outer half is bare. But veins of it show
        // where it ends, all the way round.
        let (mut shown, mut bare) = (0, 0);
        let mut ends = [false; 12];
        for (x, y) in tiles_in(Vec2::ZERO, Vec2::splat(64.0), 64) {
            let outside = hive().outside(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
            let cover = texel(&land, x, y)[0];
            if outside > 15.5 {
                assert_eq!(cover, 0, "{x} {y}");
            } else if x != 40 && outside < 5.0 {
                assert!(cover > 200, "{x} {y}: {cover}");
            } else if x != 40 {
                *(if cover > 80 { &mut shown } else { &mut bare }) += 1;
            }
            if cover > 80 && outside > 12.0 {
                let turn = (y as f32 - 31.5).atan2(x as f32 - 31.5) / std::f32::consts::TAU;
                ends[(turn.rem_euclid(1.0) * 12.0) as usize % 12] = true;
            }
        }
        assert!(
            shown > bare / 2 && bare > shown / 4,
            "{shown} shown, {bare} bare"
        );
        assert_eq!(ends, [true; 12]);
        // Over the river, not on it.
        assert_eq!(texel(&land, 40, 32)[0], 0);
        assert!(texel(&land, 42, 32)[0] > 0);
    }
}
