//! How a bridge is drawn: as one structure, not a row of tiles.
//!
//! The rules know a bridge as the map tiles along a drawn curve. Here those
//! tiles are gathered back into the [`Span`] they were drawn as: the smooth
//! curve itself, a deck that leaves each bank level with the ground and
//! arches over the water between, and the kit's pieces ([`bridge_kit`]) bent
//! along it end to end ([`gc_render::Bend`]), so nothing of it steps with
//! the map's squares. Each piece stands for one map tile, so a tile that
//! falls takes its own planks and rail with it, and the pieces beside it
//! show the gap. The drawing alone: soldiers walk the same tiles, and are
//! drawn as high as the deck is where they stand.

use std::collections::HashMap;

use gc_render::BoxInstance;
use gc_sim::drawn::{Drawing, SUB};
use glam::Vec2;

use crate::bridge_kit::{self, BridgeKit, Piece, Stretch, left_of};
use crate::buildings::{DECK_TOP, centre_of};

/// A bridge tile, as the span it belongs to needs it.
#[derive(Clone, Copy, Debug)]
pub struct DeckTile {
    pub tile: (i32, i32),
    pub owner: gc_sim::PlayerId,
    /// The line it was drawn along: which, and the line itself.
    pub drawing: Option<(u32, Drawing)>,
    /// The map axis its bridge runs along there, `(1, 0)` or `(0, 1)`: all
    /// that a tile set down by itself has.
    pub axis: (i32, i32),
    pub state: TileState,
}

/// What one tile of a bridge shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TileState {
    pub building: gc_sim::BuildingId,
    pub finished: bool,
    pub wear: Wear,
}

/// How worn a deck tile's planks look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Wear {
    Whole,
    Broken,
    Burnt,
}

/// Steps the curve is measured in, a station (one length of deck, about a
/// tile).
const STEPS: usize = 4;

/// How high the middle of a bridge stands over its banks: this share of its
/// length, and between these, in tiles.
const RISE_SHARE: f32 = 0.085;
const RISE: (f32, f32) = (0.3, 1.5);

/// The deck stands this far clear of ground that comes up under it.
const CLEAR: f32 = 0.05;

/// The steepest the deck climbs to clear it, in tiles up for each along.
const STEEP: f32 = 0.6;

/// Two decks side by side this near in height, in tiles, are open to each
/// other.
const STEP: f32 = 0.4;

/// How near a deck's edge soldiers are drawn at most, in tiles.
const EDGE: f32 = 0.32;

/// One bridge: its middle line and how high its deck lies along it.
#[derive(Clone, Debug, PartialEq)]
struct Span {
    /// Points along the middle line, [`STEPS`] to a station, evenly apart.
    line: Vec<Vec2>,
    /// The deck's floor (its top less [`DECK_TOP`]) at each, in tiles.
    floors: Vec<f32>,
    width: f32,
    /// The least and greatest of the line's points.
    bounds: (Vec2, Vec2),
}

/// The heights a span is laid over, at a point.
pub struct Land<'a> {
    /// The ground, the river's bed under water.
    pub bed: &'a dyn Fn(Vec2) -> f32,
    /// The water's surface where there is water.
    pub water: &'a dyn Fn(Vec2) -> f32,
}

/// Where one tile lies on its span.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    tile: (i32, i32),
    span: usize,
    /// How far along the span's line, in steps.
    along: f32,
}

/// Every bridge as it is drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decks {
    /// Every bridge tile, sorted for a binary search.
    places: Vec<Place>,
    spans: Vec<Span>,
    /// Each tile's pieces. Their `lift` is their height, not yet that above
    /// the ground they stand over.
    pieces: HashMap<(i32, i32), Vec<Piece>>,
}

impl Decks {
    /// The bridges made of `tiles`, over `land`, each tile built from the
    /// kit and at the level `kit` says (none: drawn as boxes, on the same
    /// deck).
    pub fn new(
        tiles: &[DeckTile],
        land: &Land<'_>,
        kit: impl Fn(gc_sim::BuildingId) -> Option<(BridgeKit, u8)>,
    ) -> Decks {
        let mut decks = Decks::default();
        let groups = gathered(tiles);
        // The oldest first: one that starts from another's deck, or crosses
        // it, meets it at its height.
        for (k, group) in groups.iter().enumerate() {
            let span = Span::new(&group.line, group.width, land, &|p| decks.top_at(p));
            (decks.places).extend(group.tiles.iter().map(|t| Place {
                tile: t.tile,
                span: k,
                along: span.along(centre_of(t.tile, 1, 1)),
            }));
            decks.places.sort_unstable_by_key(|p| p.tile);
            decks.spans.push(span);
        }
        let mut pieces = HashMap::new();
        for (k, group) in groups.iter().enumerate() {
            decks.build(k, group, land, &kit, &mut pieces);
        }
        decks.pieces = pieces;
        decks
    }

    /// Whether a bridge tile is at `tile`.
    pub fn has(&self, tile: (i32, i32)) -> bool {
        self.find(tile).is_some()
    }

    /// The height of the deck's floor over the middle of `tile`, if a bridge
    /// is there.
    pub fn floor(&self, tile: (i32, i32)) -> Option<f32> {
        let place = self.find(tile)?;
        Some(self.spans[place.span].floor(place.along))
    }

    /// The height of the deck's top at point `p`, if a bridge is there.
    pub fn top_at(&self, p: Vec2) -> Option<f32> {
        let (span, along) = self.on(p)?;
        Some(span.floor(along) + DECK_TOP)
    }

    /// How far over the ground there, `ground` high, what stands at `p` is
    /// raised: up to the deck if a bridge is there.
    pub fn raise(&self, p: Vec2, ground: f32) -> f32 {
        self.top_at(p).map_or(0.0, |top| (top - ground).max(0.0))
    }

    /// Where a soldier standing at `p` is drawn and how high the deck is
    /// there: off its edge and the rail, where the corner of a tile sticks
    /// out past them. None off a bridge, and on a bank (`wet` is whether
    /// there is water at `p`) out past the deck's edge.
    pub fn footing(&self, p: Vec2, wet: impl FnOnce() -> bool) -> Option<(Vec2, f32)> {
        let (span, along) = self.on(p)?;
        let (mid, way) = span.at(along);
        let left = left_of(way);
        let aside = (p - mid).dot(left);
        let half = span.width / 2.0;
        if aside.abs() > half && !wet() {
            return None;
        }
        let at = p + left * (aside.clamp(EDGE - half, half - EDGE) - aside);
        Some((at, span.floor(along) + DECK_TOP))
    }

    /// The pieces that stand for `tile`, each at its own height above the
    /// ground (`ground`, as the game draws it), added to `out`.
    pub fn pieces(&self, tile: (i32, i32), ground: &dyn Fn(Vec2) -> f32, out: &mut Vec<Piece>) {
        let own = self.pieces.get(&tile).into_iter().flatten();
        out.extend(own.map(|p| Piece {
            lift: p.lift - ground(p.at),
            ..*p
        }));
    }

    /// The pieces that were in these decks and are not in `now`, nor have
    /// another standing in their place (whole planks for worn ones): what
    /// came down with a tile. Each keeps its height on the map.
    pub fn lost(&self, now: &Decks) -> Vec<Piece> {
        let key = |p: &Piece| (p.model, p.at.x.to_bits(), p.at.y.to_bits());
        let mut left: HashMap<_, Vec<Piece>> = HashMap::new();
        for p in now.pieces.values().flatten() {
            left.entry(key(p)).or_default().push(*p);
        }
        // (By tile, so the same bridge always comes down the same way.)
        let mut tiles: Vec<_> = self.pieces.iter().collect();
        tiles.sort_unstable_by_key(|(tile, _)| **tile);
        let mut gone: Vec<Piece> = tiles.into_iter().flat_map(|(_, p)| p).copied().collect();
        gone.retain(|p| left.get_mut(&key(p)).and_then(Vec::pop).is_none());
        if gone.is_empty() {
            return gone;
        }
        let mut new: Vec<Piece> = left.into_values().flatten().collect();
        gone.retain(|p| {
            let instead = |n: &Piece| n.at.distance_squared(p.at) < 0.01;
            match new.iter().position(instead) {
                Some(k) => {
                    new.swap_remove(k);
                    false
                }
                None => true,
            }
        });
        gone
    }

    /// Lay the flat marks from `first` on (one regiment's plate and
    /// outlines) on the decks they cross, not on the water under those:
    /// each cut into pieces about a tile across and lifted onto the deck.
    /// Where any lies on a deck, the pieces out over `water` beside it are
    /// left out. `ground` is the height marks are drawn from.
    pub fn carry(
        &self,
        marks: &mut Vec<BoxInstance>,
        first: usize,
        ground: &dyn Fn(Vec2) -> f32,
        water: &dyn Fn(Vec2) -> bool,
    ) {
        if self.places.is_empty() || !self.near(&marks[first..]) {
            return;
        }
        let on_deck = |m: &BoxInstance| cut_up(m).any(|c| self.has(tile_of(Vec2::from(c.pos))));
        if !marks[first..].iter().any(on_deck) {
            return;
        }
        let whole = marks.split_off(first);
        marks.extend(whole.iter().flat_map(cut_up).filter_map(|m| {
            let at = Vec2::from(m.pos);
            let up = match self.top_at(at) {
                Some(top) => top + 0.01 - ground(at),
                None if water(at) => return None,
                None => 0.0,
            };
            Some(BoxInstance {
                lift: m.lift + up,
                ..m
            })
        }));
    }

    /// Whether any of `marks` may reach a bridge.
    fn near(&self, marks: &[BoxInstance]) -> bool {
        marks.iter().any(|m| {
            let reach = Vec2::new(m.size[0], m.size[2]).length() / 2.0;
            let p = Vec2::from(m.pos);
            (self.spans.iter()).any(|s| {
                let out = Vec2::splat(reach + s.width / 2.0 + 1.0);
                p.cmpge(s.bounds.0 - out).all() && p.cmple(s.bounds.1 + out).all()
            })
        })
    }

    /// Lay the pieces of span `k`, the bridge `group`, along it.
    fn build(
        &self,
        k: usize,
        group: &Group,
        land: &Land<'_>,
        kit: &impl Fn(gc_sim::BuildingId) -> Option<(BridgeKit, u8)>,
        out: &mut HashMap<(i32, i32), Vec<Piece>>,
    ) {
        let span = &self.spans[k];
        let other = |tile| self.find(tile).filter(|p| p.span != k);
        let lanes = (span.width.round() as usize).max(1);
        let places = span.lengths(lanes);
        let stands_for = stood_for(&places, &group.band);
        // One of them gone, unfinished or worn shows on all of the length.
        let standing: HashMap<(i32, i32), TileState> =
            group.tiles.iter().map(|t| (t.tile, t.state)).collect();
        let cell = |(at, tiles): (&Vec2, &Vec<(i32, i32)>)| {
            let tile = *tiles.first()?;
            let mut state = *standing.get(&tile)?;
            for t in tiles.iter().filter(|t| other(**t).is_none()) {
                let s = standing.get(t)?;
                state.finished &= s.finished;
                state.wear = state.wear.max(s.wear);
            }
            let (kit, level) = kit(state.building)?;
            Some(bridge_kit::Cell {
                tile,
                state,
                kit,
                level,
                bed: (land.bed)(*at),
            })
        };
        let cells: Vec<Option<bridge_kit::Cell>> =
            places.iter().zip(&stands_for).map(cell).collect();
        let cells: Vec<_> = cells.chunks(lanes).map(<[_]>::to_vec).collect();
        bridge_kit::Whole {
            cells: &cells,
            stretch: &|from, to| span.stretch(from, to),
            joint: &|j| span.joint(j),
            ground: &|p| self.top_at(p).unwrap_or_else(|| (land.bed)(p)),
            joins: &|p, floor| {
                other(tile_of(p))
                    .is_some_and(|o| (self.spans[o.span].floor(o.along) - floor).abs() < STEP)
            },
        }
        .lay(&mut |tile, piece| out.entry(tile).or_default().push(piece));
    }

    fn find(&self, tile: (i32, i32)) -> Option<&Place> {
        let k = (self.places).binary_search_by_key(&tile, |p| p.tile).ok()?;
        Some(&self.places[k])
    }

    /// The span at `p` and how far along it that is, in steps.
    fn on(&self, p: Vec2) -> Option<(&Span, f32)> {
        let tile = tile_of(p);
        let place = self.find(tile)?;
        let span = &self.spans[place.span];
        let (_, way) = span.at(place.along);
        let on = (p - centre_of(tile, 1, 1)).dot(way) / span.step();
        Some((span, place.along + on))
    }
}

/// The map tile `p` is on.
fn tile_of(p: Vec2) -> (i32, i32) {
    (p.x.floor() as i32, p.y.floor() as i32)
}

/// A mark cut into pieces at most a tile or so across, laid side by side.
fn cut_up(mark: &BoxInstance) -> impl Iterator<Item = BoxInstance> + use<> {
    let mark = *mark;
    let [wide, high, long] = mark.size;
    let (across, along) = (wide.ceil().max(1.0), long.ceil().max(1.0));
    let ahead = Vec2::from(mark.facing);
    let side = Vec2::new(-ahead.y, ahead.x);
    let of = |k: usize, n: f32| (k as f32 + 0.5) / n - 0.5;
    (0..across as usize).flat_map(move |x| {
        (0..along as usize).map(move |z| {
            let off = side * (of(x, across) * wide) + ahead * (of(z, along) * long);
            BoxInstance {
                pos: (Vec2::from(mark.pos) + off).to_array(),
                size: [wide / across, high, long / along],
                ..mark
            }
        })
    })
}

/// Raise the flat marks from `first` on by `up` at each place they cross,
/// cut into pieces about a tile across.
pub fn raise_marks(marks: &mut Vec<BoxInstance>, first: usize, up: &dyn Fn(Vec2) -> f32) {
    let whole = marks.split_off(first);
    for mark in whole {
        if cut_up(&mark).all(|m| up(Vec2::from(m.pos)) == 0.0) {
            marks.push(mark);
            continue;
        }
        marks.extend(cut_up(&mark).map(|m| BoxInstance {
            lift: m.lift + up(Vec2::from(m.pos)),
            ..m
        }));
    }
}

/// The tiles of one bridge and the line it was drawn along.
struct Group {
    tiles: Vec<DeckTile>,
    /// Every tile the bridge had when it was whole.
    band: Vec<(i32, i32)>,
    line: Vec<Vec2>,
    width: f32,
}

/// The map tiles each length of each lane, about `places`, stands for: the
/// one of `band` under it (or the nearest, where the edge of a bend runs over
/// a tile outside it) first, then any no other length has.
fn stood_for(places: &[Vec2], band: &[(i32, i32)]) -> Vec<Vec<(i32, i32)>> {
    let nearest = |from: Vec2, of: &[Vec2]| {
        (of.iter().map(|p| p.distance_squared(from)).enumerate())
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(n, _)| n)
    };
    let middles: Vec<Vec2> = band.iter().map(|t| centre_of(*t, 1, 1)).collect();
    let mut spare = vec![true; band.len()];
    let mut out: Vec<Vec<(i32, i32)>> = Vec::with_capacity(places.len());
    for p in places {
        let n = nearest(*p, &middles);
        out.push(n.map(|n| band[n]).into_iter().collect());
        if let Some(n) = n {
            spare[n] = false;
        }
    }
    for (n, t) in band.iter().enumerate().filter(|(n, _)| spare[*n]) {
        if let Some(at) = nearest(middles[n], places) {
            out[at].push(*t);
        }
    }
    out
}

/// The tiles gathered into the bridges they were drawn as, the oldest first.
/// Those laid in a gap of an older bridge that still stands (a mended one)
/// belong to that one. Tiles set down without a line are gathered by the axis they run
/// along into straight ones.
fn gathered(tiles: &[DeckTile]) -> Vec<Group> {
    let mut drawings: Vec<(u32, Drawing)> = tiles.iter().filter_map(|t| t.drawing).collect();
    drawings.sort_unstable_by_key(|d| d.0);
    drawings.dedup_by_key(|d| d.0);
    let mut groups: Vec<Group> = (drawings.iter())
        .map(|(_, d)| {
            let curve = d.path.curve();
            let sub = SUB as f32;
            let line = (curve.samples.iter())
                .map(|s| Vec2::new(s.x as f32, s.y as f32) / sub)
                .collect();
            Group {
                tiles: Vec::new(),
                band: curve.band(d.width),
                line,
                width: f32::from(d.width),
            }
        })
        .collect();
    let mut loose = Vec::new();
    for t in tiles {
        let own = t
            .drawing
            .and_then(|(id, _)| drawings.iter().position(|d| d.0 == id));
        match own {
            Some(k) => groups[k].tiles.push(*t),
            None => loose.push(*t),
        }
    }
    for k in 1..groups.len() {
        // A patch lies wholly in the bridge it mends.
        let mends = |j: &usize| {
            let (old, new) = (&groups[*j], &groups[k]);
            drawings[*j].1.owner == drawings[k].1.owner
                && !old.tiles.is_empty()
                && new.tiles.iter().all(|t| old.band.contains(&t.tile))
        };
        if let Some(j) = (0..k).find(mends) {
            let patch = std::mem::take(&mut groups[k].tiles);
            groups[j].tiles.extend(patch);
        }
    }
    groups.retain(|g| !g.tiles.is_empty());
    groups.extend(straight_runs(loose));
    groups
}

/// Tiles without a drawing, gathered into straight bridges: those joined
/// edge to edge running along one axis are one, as long and as wide as they
/// reach.
fn straight_runs(mut loose: Vec<DeckTile>) -> Vec<Group> {
    let mut groups = Vec::new();
    while let Some(first) = loose.pop() {
        let mut run = vec![first];
        let mut k = 0;
        while let Some(at) = run.get(k).copied() {
            k += 1;
            let joins = |t: &DeckTile| {
                let d = (t.tile.0 - at.tile.0).abs() + (t.tile.1 - at.tile.1).abs();
                d == 1 && t.axis == at.axis && t.owner == at.owner
            };
            let (near, rest) = loose.into_iter().partition(joins);
            loose = rest;
            run.extend::<Vec<DeckTile>>(near);
        }
        let xs = run.iter().map(|t| t.tile.0);
        let ys = run.iter().map(|t| t.tile.1);
        let (x0, x1) = (xs.clone().min().unwrap_or(0), xs.max().unwrap_or(0));
        let (y0, y1) = (ys.clone().min().unwrap_or(0), ys.max().unwrap_or(0));
        let (from, to) = (centre_of((x0, y0), 1, 1), centre_of((x1, y1), 1, 1));
        let mid = (from + to) / 2.0;
        let (line, width) = if first.axis.0 != 0 {
            let line = vec![Vec2::new(from.x, mid.y), Vec2::new(to.x, mid.y)];
            (line, y1 - y0 + 1)
        } else {
            let line = vec![Vec2::new(mid.x, from.y), Vec2::new(mid.x, to.y)];
            (line, x1 - x0 + 1)
        };
        groups.push(Group {
            tiles: run,
            band: (y0..=y1)
                .flat_map(|y| (x0..=x1).map(move |x| (x, y)))
                .collect(),
            line,
            width: width as f32,
        });
    }
    groups
}

/// Points `apart` or so apart along `line` drawn on half a tile past each
/// end (a line runs between the middles of its end tiles), `STEPS` to each
/// of a whole number of stations.
fn stepped(line: &[Vec2]) -> Vec<Vec2> {
    let mut line = line.to_vec();
    let n = line.len();
    let out = |a: Vec2, b: Vec2| (a - b).normalize_or(Vec2::X) * 0.5;
    if n < 2 {
        let p = line.first().copied().unwrap_or_default();
        line = vec![p - Vec2::X * 0.5, p + Vec2::X * 0.5];
    } else if line[0] == line[n - 1] {
        line[0].x -= 0.5;
        line[n - 1].x += 0.5;
    } else {
        let (a, b) = (out(line[0], line[1]), out(line[n - 1], line[n - 2]));
        line[0] += a;
        line[n - 1] += b;
    }
    let length: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    let steps = (length.round().max(1.0) as usize) * STEPS;
    let apart = length / steps as f32;
    let mut points = Vec::with_capacity(steps + 1);
    let mut done = 0.0;
    for w in line.windows(2) {
        let long = w[0].distance(w[1]);
        while points.len() < steps && points.len() as f32 * apart <= done + long {
            let t = (points.len() as f32 * apart - done) / long.max(1e-6);
            points.push(w[0].lerp(w[1], t));
        }
        done += long;
    }
    points.push(line[line.len() - 1]);
    points
}

impl Span {
    /// `deck` is the top of the decks it may start from or cross.
    fn new(line: &[Vec2], width: f32, land: &Land<'_>, deck: &dyn Fn(Vec2) -> Option<f32>) -> Span {
        let line = stepped(line);
        let bounds = (
            line.iter().copied().fold(line[0], Vec2::min),
            line.iter().copied().fold(line[0], Vec2::max),
        );
        let mut span = Span {
            line,
            floors: Vec::new(),
            width,
            bounds,
        };
        span.floors = span.arched(land, deck);
        span
    }

    /// How high the deck lies along it. It leaves each bank level with the
    /// ground there (or the `deck` it starts from) and arches between, higher
    /// the longer it is; where the ground, or another's deck, stands higher
    /// under it, it climbs over.
    fn arched(&self, land: &Land<'_>, deck: &dyn Fn(Vec2) -> Option<f32>) -> Vec<f32> {
        let last = self.line.len() - 1;
        let length = self.step() * last as f32;
        // The highest ground, and water, right across the deck at a step.
        let lanes = (self.width.ceil() as usize).max(1) * 2;
        let highest = |k: usize, of: &dyn Fn(Vec2) -> f32| {
            let (mid, way) = self.at(k as f32);
            (0..=lanes)
                .map(|l| {
                    let aside = (l as f32 / lanes as f32 - 0.5) * (self.width - 0.2);
                    of(mid + left_of(way) * aside)
                })
                .fold(f32::MIN, f32::max)
        };
        let under: Vec<f32> = (0..=last)
            .map(|k| highest(k, land.bed).max(deck(self.line[k]).unwrap_or(f32::MIN)))
            .collect();
        // The deck runs straight between its points: a step in the ground
        // between two of them counts at both.
        let ground: Vec<f32> = (0..=last)
            .map(|k| {
                under[k]
                    .max(under[k.saturating_sub(1)])
                    .max(under[(k + 1).min(last)])
            })
            .collect();
        // It leaves another's deck level with it, from that one's edge.
        let on_deck = |k: &usize| deck(self.line[*k]).is_some();
        let from = (0..=last).take_while(on_deck).last().unwrap_or(0);
        let to = (from + 1..=last).rev().take_while(on_deck).last();
        let to = to.unwrap_or(last);
        let ends = [from, to].map(|k| under[k].max(highest(k, land.water)) + CLEAR);
        let rise = (length * RISE_SHARE).clamp(RISE.0, RISE.1);
        let mut top: Vec<f32> = (0..=last)
            .map(|k| {
                let u = (k as f32 - from as f32) / (to - from).max(1) as f32;
                let u = u.clamp(0.0, 1.0);
                ends[0] + (ends[1] - ends[0]) * u * u * (3.0 - 2.0 * u) + rise * 4.0 * u * (1.0 - u)
            })
            .collect();
        let slope = STEEP * self.step();
        let mut held = false;
        for (k, g) in ground.iter().enumerate() {
            let over = g + CLEAR;
            if over <= top[k] {
                continue;
            }
            held = true;
            for (j, t) in top.iter_mut().enumerate() {
                *t = t.max(over - slope * k.abs_diff(j) as f32);
            }
        }
        if held {
            for _ in 0..STEPS * 3 {
                let was = top.clone();
                for k in 1..last {
                    let smooth = (was[k - 1] + 2.0 * was[k] + was[k + 1]) / 4.0;
                    top[k] = smooth.max(ground[k] + CLEAR);
                }
            }
        }
        top.iter().map(|t| t - DECK_TOP).collect()
    }

    /// How far apart its points are, in tiles.
    fn step(&self) -> f32 {
        self.line[0].distance(self.line[1]).max(1e-3)
    }

    /// How many lengths of deck it has.
    fn stations(&self) -> usize {
        (self.line.len() - 1) / STEPS
    }

    /// The middle of each length of each of its `lanes`, length by length.
    fn lengths(&self, lanes: usize) -> Vec<Vec2> {
        (0..self.stations())
            .flat_map(|s| {
                let (mid, way) = self.at((s as f32 + 0.5) * STEPS as f32);
                let left = left_of(way);
                (0..lanes).map(move |lane| mid + left * (lane as f32 - (lanes - 1) as f32 / 2.0))
            })
            .collect()
    }

    /// The middle line `along` steps from the start, and the way it runs
    /// there.
    fn at(&self, along: f32) -> (Vec2, Vec2) {
        let last = self.line.len() - 1;
        let k = (along.max(0.0) as usize).min(last - 1);
        let mid = self.line[k].lerp(self.line[k + 1], along - k as f32);
        let way = |k: usize| self.line[(k + 1).min(last)] - self.line[k.saturating_sub(1)];
        let t = (along - k as f32).clamp(0.0, 1.0);
        let way = way(k)
            .normalize_or(Vec2::X)
            .lerp(way(k + 1).normalize_or(Vec2::X), t);
        (mid, way.normalize_or(Vec2::X))
    }

    fn floor(&self, along: f32) -> f32 {
        let last = self.floors.len() - 1;
        let along = along.clamp(0.0, last as f32);
        let k = (along as usize).min(last - 1);
        self.floors[k] + (self.floors[k + 1] - self.floors[k]) * (along - k as f32)
    }

    /// How the deck climbs at point `k`, in tiles up for each along.
    fn climb(&self, k: usize) -> f32 {
        let last = self.floors.len() - 1;
        let (a, b) = (k.saturating_sub(1), (k + 1).min(last));
        (self.floors[b] - self.floors[a]) / ((b - a) as f32 * self.step())
    }

    /// How far along it the point of its line nearest `p` is, in steps.
    fn along(&self, p: Vec2) -> f32 {
        let near = (self.line.iter().enumerate())
            .min_by(|a, b| (a.1.distance_squared(p)).total_cmp(&b.1.distance_squared(p)))
            .map_or(0, |(k, _)| k);
        let (mid, way) = self.at(near as f32);
        let last = (self.line.len() - 1) as f32;
        (near as f32 + (p - mid).dot(way) / self.step()).clamp(0.0, last)
    }

    /// The stretch of it between the joints before two stations.
    fn stretch(&self, from: usize, to: usize) -> Stretch {
        let (a, b) = (from * STEPS, to * STEPS);
        let (from, to) = (self.line[a], self.line[b]);
        let facing = (to - from).normalize_or(Vec2::X);
        let turn = |k: usize| {
            let way = self.at(k as f32).1;
            way.dot(left_of(facing)) / way.dot(facing).max(0.2)
        };
        Stretch {
            at: (from + to) / 2.0,
            facing,
            long: from.distance(to),
            high: [self.floors[a], self.floors[b]],
            turn: [turn(a), turn(b)],
            climb: [self.climb(a), self.climb(b)],
        }
    }

    /// A level stretch a tile long across the joint before station `j`.
    fn joint(&self, j: usize) -> Stretch {
        let (at, facing) = self.at((j * STEPS) as f32);
        let floor = self.floors[j * STEPS];
        Stretch {
            at,
            facing,
            long: 1.0,
            high: [floor; 2],
            turn: [0.0; 2],
            climb: [0.0; 2],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_sim::drawn::DrawnPath;

    const WATER: f32 = 1.0;

    fn state() -> TileState {
        TileState {
            building: 0,
            finished: true,
            wear: Wear::Whole,
        }
    }

    /// A river over columns 3 to 8, banks at `west` and `east`.
    fn over<T>(west: f32, east: f32, run: impl FnOnce(&Land<'_>) -> T) -> T {
        let bed = move |p: Vec2| match p.x {
            x if x < 3.0 => west,
            x if x >= 9.0 => east,
            _ => 0.2,
        };
        run(&Land {
            bed: &bed,
            water: &|_| WATER,
        })
    }

    fn drawn(id: u32, points: &[(i16, i16)], width: u8) -> Vec<DeckTile> {
        let path = DrawnPath::new(points, |_| false).unwrap();
        let drawing = Drawing {
            owner: 0,
            path,
            width,
            seed: 0,
        };
        (path.curve().band(width).into_iter())
            .map(|tile| DeckTile {
                tile,
                owner: 0,
                drawing: Some((id, drawing)),
                axis: (1, 0),
                state: state(),
            })
            .collect()
    }

    fn loose(tile: (i32, i32)) -> DeckTile {
        DeckTile {
            tile,
            owner: 0,
            drawing: None,
            axis: (1, 0),
            state: state(),
        }
    }

    fn decks(tiles: &[DeckTile], land: &Land<'_>) -> Decks {
        Decks::new(tiles, land, |_| None)
    }

    #[test]
    fn a_deck_leaves_its_banks_level_and_arches_between() {
        let tiles = drawn(0, &[(5, 5), (19, 5)], 3);
        let decks = over(1.4, 1.4, |land| decks(&tiles, land));
        assert_eq!(decks.spans.len(), 1);
        let top = |x: f32| decks.top_at(Vec2::new(x, 2.5)).unwrap();
        assert!((top(2.01) - 1.4 - CLEAR).abs() < 0.03, "{}", top(2.01));
        assert!((top(9.99) - 1.4 - CLEAR).abs() < 0.03);
        assert!(top(6.0) > top(4.0) && top(4.0) > top(2.5));
        assert!((top(6.0) - 1.4 - 8.0 * RISE_SHARE).abs() < 0.07);
        // No step anywhere along it.
        let mut last = top(2.01);
        for k in 1..79 {
            let now = top(2.01 + k as f32 * 0.1);
            assert!((now - last).abs() < 0.05, "{k}: {last} to {now}");
            last = now;
        }
    }

    #[test]
    fn a_deck_climbs_over_ground_that_stands_under_it() {
        let tiles = drawn(0, &[(5, 5), (19, 5)], 3);
        let bed = |p: Vec2| if (5.0..7.0).contains(&p.x) { 2.6 } else { 1.2 };
        let land = Land {
            bed: &bed,
            water: &|_| WATER,
        };
        let decks = decks(&tiles, &land);
        for x in [5.1, 6.0, 6.9] {
            let top = decks.top_at(Vec2::new(x, 2.5)).unwrap();
            assert!(top > 2.6, "{x}: {top}");
        }
    }

    #[test]
    fn a_mended_tile_joins_the_bridge_it_was_laid_in() {
        let mut tiles = drawn(3, &[(5, 5), (19, 5)], 3);
        let gap = tiles.iter().position(|t| t.tile == (6, 2)).unwrap();
        let old = tiles.remove(gap);
        let patch = drawn(7, &[(13, 5), (15, 5)], 2)[0];
        tiles.push(DeckTile {
            tile: old.tile,
            ..patch
        });
        let decks = over(1.4, 1.4, |land| decks(&tiles, land));
        assert_eq!(decks.spans.len(), 1);
        assert!(decks.has((6, 2)));
    }

    /// `over` drawn after `under`, without the tiles that has already.
    fn after(under: &[DeckTile], over: Vec<DeckTile>) -> Vec<DeckTile> {
        let taken = |t: &DeckTile| under.iter().any(|u| u.tile == t.tile);
        let new = over.into_iter().filter(|t| !taken(t));
        under.iter().copied().chain(new).collect()
    }

    #[test]
    fn a_bridge_across_an_old_ones_line_keeps_its_own_tiles() {
        // Of the old one only the west end still stands.
        let mut old = drawn(3, &[(5, 9), (19, 9)], 3);
        old.retain(|t| t.tile.0 == 2);
        let new = drawn(7, &[(11, 1), (11, 21)], 3);
        let decks = over(1.4, 1.4, |land| decks(&after(&old, new.clone()), land));
        assert_eq!(decks.spans.len(), 2);
        for t in &new {
            assert_eq!(decks.find(t.tile).unwrap().span, 1);
        }
    }

    #[test]
    fn a_bridge_from_anothers_deck_starts_as_high() {
        let old = drawn(3, &[(5, 21), (29, 21)], 3);
        let new = drawn(7, &[(15, 1), (15, 21)], 3);
        let decks = over(1.4, 1.4, |land| decks(&after(&old, new), land));
        let top = |y: f32| decks.top_at(Vec2::new(7.5, y)).unwrap();
        assert!(
            (top(8.95) - top(9.05)).abs() < 0.2,
            "{} {}",
            top(8.95),
            top(9.05)
        );
        assert!(top(9.05) > 1.4 + CLEAR + 0.3);
    }

    #[test]
    fn every_tile_of_a_slanted_bridge_shows_when_it_falls() {
        for points in [[(5, 5), (35, 10)], [(5, 5), (35, 22)], [(5, 5), (35, 35)]] {
            let tiles = drawn(0, &points, 5);
            let span = Span::new(
                &gathered(&tiles)[0].line,
                5.0,
                &Land {
                    bed: &|_| 0.0,
                    water: &|_| WATER,
                },
                &|_| None,
            );
            let places = span.lengths(5);
            let band: Vec<_> = tiles.iter().map(|t| t.tile).collect();
            let shown: Vec<_> = stood_for(&places, &band).concat();
            assert!(band.iter().all(|t| shown.contains(t)), "{points:?}");
        }
    }

    #[test]
    fn a_tile_that_falls_loses_what_it_held_and_no_more() {
        use bridge_kit::tests::{ARCH, kit};
        let tiles = drawn(0, &[(5, 21), (29, 21)], 4);
        let laid = |tiles: &[DeckTile]| {
            over(1.4, 1.4, |land| {
                Decks::new(tiles, land, |_| Some((kit(), 3)))
            })
        };
        let whole = laid(&tiles);
        assert_eq!(whole.lost(&laid(&tiles)), []);
        // Worn planks take the place of whole ones: none has fallen.
        let mut worn = tiles.clone();
        worn[30].state.wear = Wear::Burnt;
        assert_eq!(whole.lost(&laid(&worn)), []);
        // One at the edge goes with its planks, its rail and the arch.
        let edge = (tiles.iter().map(|t| t.tile))
            .filter(|t| t.0 == whole.places[whole.places.len() / 2].tile.0)
            .min_by_key(|t| t.1)
            .unwrap();
        let rest: Vec<_> = tiles.iter().filter(|t| t.tile != edge).copied().collect();
        let lost = whole.lost(&laid(&rest));
        let of = |models: std::ops::Range<usize>| {
            lost.iter().filter(|p| models.contains(&p.model)).count()
        };
        assert_eq!(
            [of(0..5), of(7..9), of(ARCH..ARCH + 1)],
            [1, 1, 1],
            "{lost:?}"
        );
        // And all of it when it all falls.
        let all: usize = whole.pieces.values().map(Vec::len).sum();
        assert_eq!(whole.lost(&laid(&[])).len(), all);
    }

    #[test]
    fn tiles_set_down_by_themselves_make_one_straight_bridge() {
        let tiles: Vec<_> = (2..=9)
            .flat_map(|x| [loose((x, 0)), loose((x, 1))])
            .collect();
        let decks = over(1.4, 1.9, |land| decks(&tiles, land));
        assert_eq!(decks.spans.len(), 1);
        assert_eq!(decks.spans[0].width, 2.0);
        assert_eq!(decks.spans[0].stations(), 8);
        assert_eq!(decks.floor((5, 0)), decks.floor((5, 1)));
        assert_eq!(decks.floor((20, 0)), None);
    }

    #[test]
    fn soldiers_are_drawn_on_the_deck_and_inside_its_rails() {
        // A bend: its band's tiles stick out past the curve's edge.
        let tiles = drawn(0, &[(5, 9), (13, 6), (21, 6), (29, 9)], 3);
        let decks = over(1.4, 1.4, |land| decks(&tiles, land));
        let span = &decks.spans[0];
        for t in &tiles {
            for corner in [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE] {
                let p = Vec2::new(t.tile.0 as f32, t.tile.1 as f32) + corner * 0.98 + 0.01;
                let (at, _) = decks.footing(p, || true).unwrap();
                let off = (at - span.at(span.along(at)).0).dot(left_of(span.at(span.along(at)).1));
                assert!(off.abs() < 1.5 - EDGE + 0.05, "{:?}: {off}", t.tile);
                // A band tile's far corner sticks out this much at most.
                assert!(at.distance(p) < 1.35, "{:?}: {p} to {at}", t.tile);
            }
        }
        assert_eq!(decks.footing(Vec2::new(40.0, 40.0), || true), None);
        // On the bank a tile's far corner is ground, not deck.
        let past = |t: &DeckTile| decks.footing(centre_of(t.tile, 1, 1), || false).is_none();
        assert!(!tiles.iter().all(past));
    }

    #[test]
    fn a_regiments_plate_lies_on_the_deck_it_crosses() {
        let tiles = drawn(0, &[(5, 9), (19, 9)], 3);
        let decks = over(1.4, 1.4, |land| decks(&tiles, land));
        let plate = |x: f32| BoxInstance {
            pos: [x, 4.5],
            facing: [1.0, 0.0],
            size: [5.0, 0.05, 4.0],
            color: [0; 4],
            lift: 0.0,
        };
        let water = |p: Vec2| (3.0..9.0).contains(&p.x);
        let mut marks = vec![plate(30.0), plate(6.0)];
        decks.carry(&mut marks, 1, &|_| WATER, &water);
        assert_eq!(marks[0].size, [5.0, 0.05, 4.0]);
        // Five across: the outer two are over the water, and left out.
        assert_eq!(marks.len(), 1 + 3 * 4);
        for m in &marks[1..] {
            let deck = decks.top_at(Vec2::from(m.pos)).unwrap();
            assert!((m.lift + WATER - deck).abs() < 0.02);
        }
        // One that crosses no deck is left whole.
        let mut far = vec![plate(30.0)];
        decks.carry(&mut far, 0, &|_| WATER, &water);
        assert_eq!(far.len(), 1);
    }

    #[test]
    fn lengths_of_deck_meet_end_to_end() {
        let tiles = drawn(0, &[(5, 9), (13, 6), (21, 6), (29, 9)], 4);
        let decks = over(1.4, 1.8, |land| decks(&tiles, land));
        let span = &decks.spans[0];
        for k in 1..span.stations() {
            let (a, b) = (span.stretch(k - 1, k), span.stretch(k, k + 1));
            assert_eq!(a.high[1], b.high[0]);
            assert_eq!(a.climb[1], b.climb[0]);
            let end = |s: &Stretch, e: usize| {
                let side = if e == 0 { -0.5 } else { 0.5 };
                let way = s.facing + left_of(s.facing) * s.turn[e];
                (s.at + s.facing * s.long * side, way.normalize())
            };
            let (a, b) = (end(&a, 1), end(&b, 0));
            assert!(a.0.distance(b.0) < 1e-3 && a.1.distance(b.1) < 1e-3);
        }
    }
}
