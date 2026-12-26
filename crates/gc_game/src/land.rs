//! The factions' lands, drawn over the ground (docs/33-faction-lands.md).
//!
//! The simulation says where each faction's land spreads from: the Brood's
//! linked Hives and Pustules (`World::veins`, with how far their veins
//! reach), the Choir's fields of power, and the finished buildings of the
//! Clans and the Concord. A few times a second this turns that into a grid
//! for the renderer, four bytes a tile: how much of the tile the land
//! covers, whose land it is and what yard lies there, how far it is from the
//! nearest source, and how much of a yard it is. The
//! shader draws the ground; this decides only where. The land is not a ring
//! round each building: it spreads from tile to tile over uneven ground
//! ([`spread`]), so it runs out in tongues and falls short in bays,
//! and stops at water and cliffs. When a building is
//! finished the land creeps out from it; when one is lost its plot lies
//! abandoned, and what nothing else holds withers and draws back from its
//! edge over a minute or two. The fourth byte is the yard: the ground round
//! each building is worked as its trade works it ([`yard_of`]). Presentation
//! only: it reads the world and writes nothing to it.

use std::cell::Cell;
use std::collections::{BinaryHeap, HashMap};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gc_data::Faction;
use gc_render::{LAND_BROOD, LAND_CHOIR, LAND_CLANS, LAND_CONCORD, Renderer};
use gc_sim::structures::Role;
use gc_sim::terrain::HEIGHT_UNITS;
use gc_sim::{PlayerId, StructureHandle, StructureView, Terrain, World};
use glam::Vec2;

use crate::buildings::{Table, centre_of};
use crate::fields;
use crate::known::Known;

/// The grid is redrawn this often.
const EVERY: Duration = Duration::from_millis(250);
/// And only this often while nothing grows and old land is going back to
/// grass, which takes minutes.
const EVERY_SLOW: Duration = Duration::from_secs(2);
/// How fast the edge of new land creeps out from its building, in tiles a
/// second, and how fast a tile it has come to is covered, in full covers a
/// second.
const CREEP: f32 = 0.8;
const GROW: f32 = 0.6;
/// How fast the edge of abandoned land draws back, in tiles a second, the
/// Clans' and the Concord's, and the Brood's and the Choir's (theirs shows
/// where they can build, so it goes sooner); and how fast a tile it has left
/// goes bare.
const RETREAT: f32 = 0.13;
const RULED_RETREAT: f32 = 0.35;
const FADE: f32 = 0.1;
/// The creeping edge is this ragged, in tiles.
const RAGGED: f32 = 3.0;
/// How fast a yard comes and goes, in full yards a second.
const WORK: f32 = 0.3;
/// How fast abandoned land withers, a second, and how long a lost building's
/// plot takes to be forgotten where other land still lies.
const WITHER: f32 = 0.4;
const FORGET: f32 = 1.0 / 200.0;
/// How fast the distance to the nearest source follows a new one, in tiles a
/// second.
const NEARING: f32 = 1.2;
/// A building going up breaks the ground this far round it.
const SITE_REACH: f32 = 1.5;
/// The match has jumped, not played on, when this many ticks pass between two
/// looks at it (a quarter of a second apart, at up to eight times the speed).
const JUMP: u32 = 200;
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

/// What the ground round a building is worked as: bits 3 to 5 of the grid's
/// second byte, over the land's kind (`FG_YARD_*` in faction_ground.wgsl).
mod yard {
    pub const NONE: u8 = 0;
    /// Timber, straw, sorted bone, digesting pits.
    pub const STORE: u8 = 1;
    /// Ash and cinders.
    pub const FORGE: u8 = 2;
    /// Ground raked and trampled by drill.
    pub const DRILL: u8 = 3;
    /// The paved court of a hall.
    pub const COURT: u8 = 4;
    /// Kitchen beds, graves, fungus, frost flowers.
    pub const GARDEN: u8 = 5;
    /// Earth broken for a building going up.
    pub const SITE: u8 = 6;
    /// Abandoned.
    pub const RUIN: u8 = 7;
    /// Where the yard is in the byte.
    pub const SHIFT: u8 = 3;
}

/// The land of `faction`.
pub fn kind_of(faction: Faction) -> u8 {
    match faction {
        Faction::EmberClans => LAND_CLANS,
        Faction::Brood => LAND_BROOD,
        Faction::Choir => LAND_CHOIR,
        Faction::CarrionConcord => LAND_CONCORD,
    }
}

/// The yard a finished building of `role` keeps.
fn yard_of(role: Role) -> u8 {
    match role {
        Role::Main | Role::Outpost | Role::Heroes => yard::COURT,
        Role::Housing => yard::GARDEN,
        Role::Economy => yard::STORE,
        Role::Production => yard::DRILL,
        Role::Tech => yard::FORGE,
        _ => yard::NONE,
    }
}

/// One building the land spreads from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    /// The building.
    pub of: StructureHandle,
    /// Whose land it is (`LAND_BROOD`...).
    pub kind: u8,
    pub centre: Vec2,
    /// Half the footprint's sides.
    pub half: Vec2,
    /// How far from the edge the land reaches, in tiles.
    pub reach: f32,
    /// The centre of the building it links through, when that is shown too.
    pub linked: Option<Vec2>,
    /// What the ground round it is worked as (`yard`), and the way its door
    /// looks, where most of the yard lies.
    yard: u8,
    facing: Vec2,
}

impl Source {
    /// How much of its yard is at `p`, 0 to 1: a skirt round the building and
    /// a yard before its door, with an uneven edge.
    fn yard_at(&self, p: Vec2) -> f32 {
        let out = self.outside(p);
        let ahead = (p - self.centre).normalize_or_zero().dot(self.facing);
        let front = match self.yard {
            yard::NONE => return 0.0,
            yard::SITE => 0.0,
            yard::DRILL => 4.5,
            yard::GARDEN => 1.6,
            _ => 2.8,
        };
        let uneven = noise(p / 2.3 + 11.0) - 0.4;
        let reach = 1.5 + front * smooth(0.1, 0.8, ahead) + 1.6 * uneven;
        1.0 - smooth(reach - 0.4, reach + 0.9, out)
    }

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
    /// When the world was last looked at, for whom, and at which tick.
    last: Option<Instant>,
    view: (PlayerId, bool),
    tick: u32,
    /// When the land was last moved on, and whether nothing was growing, so
    /// it need not be as often.
    stepped: Option<Instant>,
    slow: bool,
    /// The middles of the finished buildings, seen or not, at the last look.
    standing: Vec<Vec2>,
    /// Whether the cover had stopped moving.
    settled: bool,
    /// Whether the renderer holds anything but bare ground.
    shown: bool,
    /// Whether the last match's land may still be on the renderer.
    stale: bool,
    /// Where the land will head, being worked out for `land.sources` beside
    /// the game: some milliseconds, too long for a frame. Taken at the next
    /// redraw, so runs repeat exactly.
    coming: Option<JoinHandle<(Spread, News)>>,
    /// What each building spread when it was last in sight, if anything.
    seen: HashMap<StructureHandle, Option<Source>>,
}

/// The land per tile, in the order of the map. What moves is moved only where
/// it does (`moving`), since most of a map never does.
#[derive(Default)]
struct Land {
    tiles: usize,
    /// What it spreads from. The next two are worked out when this changes
    /// ([`spread`]).
    sources: Vec<Source>,
    /// Where the land is heading and how far from the nearest source.
    target: Vec<f32>,
    dist: Vec<f32>,
    /// The yard it is to have, and how much of it.
    yard: Vec<u8>,
    worked: Vec<f32>,
    /// How much is covered now, how far from a source it shows, and how much
    /// of its yard is there.
    cover: Vec<f32>,
    near: Vec<f32>,
    work: Vec<f32>,
    /// How withered it is, 0 to 1.
    ruin: Vec<f32>,
    /// Seconds until the creeping or withdrawing edge comes to it.
    wait: Vec<f32>,
    /// The tiles that are not yet as they are to be.
    moving: Vec<u32>,
    /// How many tiles have any cover.
    covered: usize,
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
    /// The yard and how much of it (`Source::yard_at`).
    yard: Vec<u8>,
    worked: Vec<f32>,
    /// Which source, counted from 1, it runs from.
    from: Vec<u16>,
}

/// What became of the buildings between one [`Spread`] and the next.
#[derive(Default)]
struct News {
    /// By source: it stood before it was first shown, so its land did too.
    stood: Vec<bool>,
    /// The sources lost.
    lost: Vec<Source>,
}

/// What a step came to.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Step {
    /// Any land remains.
    any: bool,
    /// The grid differs from the last one.
    moved: bool,
    /// Some land is growing, or a yard coming.
    growing: bool,
}

impl LandView {
    /// The tiles of living land within `reach` of `focus` that are not wholly
    /// covered: each one's place, kind of land and cover, and the way the
    /// cover thins.
    pub fn edges(
        &self,
        focus: Vec2,
        reach: f32,
    ) -> impl Iterator<Item = ((i32, i32), u8, f32, Vec2)> {
        let l = &self.land;
        tiles_in(focus - reach, focus + reach, l.tiles).filter_map(move |(x, y)| {
            let i = y * l.tiles + x;
            let cover = l.cover[i];
            if cover <= 0.0 || cover >= 1.0 || l.ruin[i] > 0.5 {
                return None;
            }
            let at = |dx: isize, dy: isize| {
                let (x, y) = (x.checked_add_signed(dx)?, y.checked_add_signed(dy)?);
                (x < l.tiles && y < l.tiles).then(|| l.cover[y * l.tiles + x])
            };
            let thins = |a: Option<f32>, b: Option<f32>| b.unwrap_or(cover) - a.unwrap_or(cover);
            let out = Vec2::new(thins(at(1, 0), at(-1, 0)), thins(at(0, 1), at(0, -1)));
            Some(((x as i32, y as i32), l.owner[i], cover, out))
        })
    }

    /// The Clans' field whose crop grows at `p`, if one does.
    pub fn field_at(&self, p: Vec2) -> Option<fields::Field> {
        let l = &self.land;
        // As the shader reads the grid: eased between the tiles' middles.
        let eased = |of: &[f32], p: Vec2| {
            let p = (p - 0.5).clamp(Vec2::ZERO, Vec2::splat(l.tiles as f32 - 1.001));
            let (x, y, f) = (p.x as usize, p.y as usize, p.fract());
            let row = |y: usize| of[y * l.tiles + x] * (1.0 - f.x) + of[y * l.tiles + x + 1] * f.x;
            row(y) * (1.0 - f.y) + row(y + 1) * f.y
        };
        let (x, y) = (p.x as usize, p.y as usize);
        if p.min_element() < 0.0
            || x.max(y) >= l.tiles
            || l.tiles < 2
            || l.owner[y * l.tiles + x] != LAND_CLANS
        {
            return None;
        }
        // It thins out towards the walls and where the ground is a yard.
        let here = eased(&l.cover, p) > 0.2 && eased(&l.near, p) > 2.4 && eased(&l.work, p) < 0.4;
        let field = fields::at(p);
        let whole = here
            && field.pick > fields::FALLOW
            && eased(&l.cover, field.mid) > fields::COVERED
            && eased(&l.near, field.mid) > fields::CLEAR_OF_WALLS;
        (whole && field.inside > 0.3).then_some(field)
    }

    /// Forget the land, for a new match.
    pub fn reset(&mut self) {
        *self = Self {
            stale: true,
            ..Self::default()
        };
    }

    /// Draw the factions' lands for the buildings the viewer knows of, as
    /// they lay when each was last in sight. `view` is the viewing side, and
    /// whether all is revealed. Call it every frame; it only redraws a few
    /// times a second, and does nothing where there is no land or it has
    /// settled.
    pub fn update(
        &mut self,
        now: Instant,
        renderer: &mut Renderer,
        world: &World,
        (view, known): ((PlayerId, bool), &Known),
        tiles: u32,
        table: &Table,
    ) {
        if (self.last).is_some_and(|t| now.duration_since(t) < EVERY) {
            return;
        }
        self.last = Some(now);
        let tiles = tiles as usize;
        if std::mem::take(&mut self.stale) {
            renderer.set_land(None);
        }
        // Another side's view, or another moment of the match, is shown as it
        // stands: nobody's buildings were lost.
        let tick = world.tick_count();
        let jumped = self.view != view || !(self.tick..self.tick + JUMP).contains(&tick);
        (self.view, self.tick) = (view, tick);
        let sources = self.remembered(world, known, table);
        let same = sources == self.land.sources;
        let stood = std::mem::replace(&mut self.standing, standing(world, table));
        let elapsed = self.stepped.map(|t| now.duration_since(t));
        let mut changed = false;
        if let Some((spread, news)) = self.coming.take().and_then(|s| s.join().ok()) {
            self.land.head_for(spread, &news);
            changed = true;
        }
        if !changed && ((sources.is_empty() && !self.shown) || (self.settled && same)) {
            return;
        }
        let early = elapsed.is_some_and(|e| e < EVERY_SLOW);
        if same && self.slow && !changed && !jumped && early {
            return;
        }
        self.stepped = Some(now);
        // Land that is not yet on screen is shown as it stands, not grown
        // (a game just started or loaded).
        let whole = !self.shown || jumped;
        let dt = elapsed
            .filter(|_| !whole)
            .map_or(f32::INFINITY, |e| e.as_secs_f32());
        self.land.fit(tiles);
        if !same {
            let news = self.land.news(&sources, &stood, &self.standing);
            self.land.sources.clone_from(&sources);
            let terrain = world.terrain().clone();
            let work = move || {
                let to = spread(tiles, &sources, &|x, y| barred(&terrain, tiles, x, y));
                (to, news)
            };
            if whole {
                let (to, _) = work();
                self.land.head_for(to, &News::default());
                changed = true;
            } else {
                self.coming = Some(std::thread::spawn(work));
            }
        }
        let step = self.land.step(dt);
        if step.moved || changed {
            renderer.set_land(step.any.then_some(self.land.grid.as_slice()));
        }
        self.slow = !step.growing;
        self.settled = self.land.moving.is_empty() && self.coming.is_none();
        self.shown = step.any;
    }

    /// What the buildings of `known` spread: those in sight as things are
    /// now, the rest as they were.
    pub(crate) fn remembered(
        &mut self,
        world: &World,
        known: &Known,
        table: &Table,
    ) -> Vec<Source> {
        let now: HashMap<StructureHandle, Source> =
            sources(world, |s| known.get(s.handle).is_some(), table)
                .into_iter()
                .map(|s| (s.of, s))
                .collect();
        self.seen.retain(|&h, _| known.get(h).is_some());
        (known.iter())
            .filter_map(|s| {
                let now = now.get(&s.handle).copied();
                let seen = self.seen.entry(s.handle).or_insert(now);
                if known.is_live(s.handle) {
                    *seen = now;
                }
                *seen
            })
            .collect()
    }
}

/// The middles of every finished building that may spread land, shown or not.
fn standing(world: &World, table: &Table) -> Vec<Vec2> {
    (world.structures().into_iter())
        .flat_map(gc_sim::Structures::iter)
        .filter(|s| {
            let role = table.stats.get(usize::from(s.building)).map(|b| b.role);
            s.finished() && role.and_then(settled_reach).is_some()
        })
        .map(|s| centre_of(s.tile, s.width, s.depth))
        .collect()
}

/// The buildings `side` is shown that spread land, as sources of it: the
/// Brood's veins, the Choir's fields of power, and what the Clans and the
/// Concord have built, or are building.
pub(crate) fn sources(
    world: &World,
    shown: impl Fn(&StructureView) -> bool + Copy,
    table: &Table,
) -> Vec<Source> {
    let Some(structures) = world.structures() else {
        return Vec::new();
    };
    let source = |kind, s: &StructureView, reach: f32, linked| Source {
        of: s.handle,
        kind,
        centre: centre_of(s.tile, s.width, s.depth),
        half: Vec2::new(f32::from(s.width), f32::from(s.depth)) / 2.0,
        reach,
        linked,
        yard: if s.finished() {
            (table.stats.get(usize::from(s.building))).map_or(yard::NONE, |b| yard_of(b.role))
        } else {
            yard::SITE
        },
        facing: crate::buildings::facing_of(s.turn),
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
    let settled = structures.iter().filter(|s| shown(s)).filter_map(|s| {
        let kind = kind_of(table.faction(s.building)?);
        if ruled(kind) {
            return None;
        }
        let mut reach = settled_reach(table.stats.get(usize::from(s.building))?.role)?;
        if !s.finished() {
            reach = SITE_REACH;
        }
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
        // (No lane is trodden to a building before it stands.)
        if s.yard == yard::SITE {
            return s;
        }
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
            let n = tiles * tiles;
            *self = Land {
                tiles,
                target: vec![0.0; n],
                dist: vec![FAR; n],
                yard: vec![0; n],
                worked: vec![0.0; n],
                cover: vec![0.0; n],
                near: vec![FAR; n],
                work: vec![0.0; n],
                ruin: vec![0.0; n],
                wait: vec![0.0; n],
                owner: vec![0; n],
                // (Bare, and far from any source.)
                grid: [0, 0, 255, 0].repeat(n),
                ..Land::default()
            };
        }
    }

    /// What changes from the sources now to `to`, where buildings stood at
    /// `before` at the last look and stand at `after`.
    fn news(&self, to: &[Source], before: &[Vec2], after: &[Vec2]) -> News {
        let is = |s: &Source, all: &[Source]| {
            (all.iter()).any(|o| o.centre == s.centre && o.kind == s.kind)
        };
        News {
            stood: (to.iter())
                .map(|s| before.contains(&s.centre) && !is(s, &self.sources))
                .collect(),
            // (A Pustule cut off from its Hive still stands.)
            lost: (self.sources.iter())
                .filter(|s| !is(s, to) && !after.contains(&s.centre))
                .copied()
                .collect(),
        }
    }

    /// Head for `to` from now on, given the `news`. What withdraws keeps its
    /// owner.
    fn head_for(&mut self, to: Spread, news: &News) {
        let tiles = self.tiles;
        // The land's furthest tile that is to go, by kind of land: the edge
        // draws back from there.
        let mut furthest = [0.0f32; 8];
        for i in 0..self.cover.len() {
            if to.target[i] < self.target[i] && self.cover[i] > 0.0 {
                let k = usize::from(self.owner[i] & 7);
                furthest[k] = furthest[k].max(self.dist[i]);
            }
        }
        for s in &news.lost {
            let pad = s.half + 2.5;
            for (x, y) in tiles_in(s.centre - pad, s.centre + pad, tiles) {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let edge = 1.0 + 1.5 * noise(p / 1.7 + 53.0);
                let left = 1.0 - smooth(edge - 0.8, edge, s.outside(p));
                let i = y * tiles + x;
                if self.cover[i] > 0.0 {
                    self.ruin[i] = self.ruin[i].max(left);
                }
            }
        }
        self.moving.clear();
        for i in 0..self.cover.len() {
            let (was, now) = (self.target[i], to.target[i]);
            let p = Vec2::new((i % tiles) as f32 + 0.5, (i / tiles) as f32 + 0.5);
            let stood = (usize::from(to.from[i]).checked_sub(1))
                .and_then(|n| news.stood.get(n))
                .is_some_and(|&stood| stood);
            let ragged = || RAGGED * noise(p / 1.9 + 31.0);
            if now > was {
                self.wait[i] = (to.dist[i] + ragged()) / CREEP;
            } else if now < was && now < self.cover[i] {
                let kind = self.owner[i];
                let pace = if ruled(kind) { RULED_RETREAT } else { RETREAT };
                let in_from_edge = furthest[usize::from(kind & 7)] - self.dist[i];
                self.wait[i] = (in_from_edge.max(0.0) + ragged()) / pace;
            }
            let mut anew = stood;
            if to.owner[i] != 0 && self.owner[i] != to.owner[i] {
                self.owner[i] = to.owner[i];
                anew = true;
            }
            self.target[i] = now;
            // Land that goes keeps its place in the base it was.
            if now > 0.0 || self.cover[i] == 0.0 {
                self.dist[i] = to.dist[i];
            }
            // A yard that goes thins out as what it was.
            if to.worked[i] > 0.0 && self.yard[i] != to.yard[i] {
                self.yard[i] = to.yard[i];
                self.work[i] = self.work[i].min(to.worked[i]);
                anew = true;
            }
            self.worked[i] = to.worked[i];
            if stood && now > was {
                self.cover[i] = self.cover[i].max(now);
                self.near[i] = self.dist[i];
                self.work[i] = self.worked[i];
            } else if self.cover[i] == 0.0 {
                self.near[i] = self.dist[i];
            }
            if self.unsettled(i) || anew {
                self.moving.push(i as u32);
            }
        }
        self.covered = self.cover.iter().filter(|&&c| c > 0.0).count();
    }

    /// Whether tile `i` is not yet as it is to be.
    fn unsettled(&self, i: usize) -> bool {
        self.cover[i] != self.target[i]
            || self.near[i] != self.dist[i]
            || self.work[i] != self.worked[i]
            || self.ruin[i] > 0.0
    }

    /// Move the land towards where it is heading, `dt` seconds on (all the
    /// way, for no end of time), and fill `grid`.
    fn step(&mut self, dt: f32) -> Step {
        let (mut moved, mut growing) = (false, false);
        let mut moving = std::mem::take(&mut self.moving);
        moving.retain(|&i| {
            let i = i as usize;
            let (before, target) = (self.cover[i], self.target[i]);
            let left = self.wait[i];
            self.wait[i] = (left - dt).max(0.0);
            // The part of the step after the edge came to the tile.
            let on = (dt - left).max(0.0);
            let mut cover = before;
            if target > before {
                cover = (before + GROW * on).min(target);
                growing = true;
            } else if target < before {
                cover = (before - FADE * on).max(target);
            }
            self.cover[i] = cover;
            match (before > 0.0, cover > 0.0) {
                (false, true) => self.covered += 1,
                (true, false) => self.covered -= 1,
                _ => {}
            }
            // Land with nothing to hold it withers; the plot of a lost
            // building among other land is forgotten, and at once when
            // something else is made of it.
            self.ruin[i] = if dt == f32::INFINITY || cover == 0.0 {
                0.0
            } else if target == 0.0 {
                (self.ruin[i] + WITHER * dt).min(1.0)
            } else {
                let pace = if self.worked[i] > 0.3 { WORK } else { FORGET };
                (self.ruin[i] - pace * dt).max(0.0)
            };
            if cover > 0.0 {
                let (near, dist) = (self.near[i], self.dist[i]);
                let work = (self.work[i], self.worked[i]);
                self.near[i] = towards(near, dist, NEARING * dt);
                self.work[i] = towards(work.0, work.1, WORK * dt);
                growing |= near != dist || work.0 < work.1;
            } else if target == 0.0 {
                self.dist[i] = FAR;
                self.near[i] = FAR;
                self.work[i] = self.worked[i];
            }
            let texel = self.texel(i);
            let drawn = &mut self.grid[i * 4..i * 4 + 4];
            moved |= *drawn != texel;
            drawn.copy_from_slice(&texel);
            self.unsettled(i)
        });
        self.moving = moving;
        Step {
            any: self.covered > 0,
            moved,
            growing,
        }
    }

    /// Tile `i` as the renderer is given it.
    fn texel(&self, i: usize) -> [u8; 4] {
        // Bare tiles keep their distance (far), so the edge of the land
        // does not blend towards a source.
        let near = (self.near[i] * 4.0).round().min(255.0) as u8;
        if self.cover[i] <= 0.0 {
            return [0, 0, near, 0];
        }
        let byte = |v: f32| (v * 255.0).round() as u8;
        let (yard, much) = if self.ruin[i] > self.work[i] {
            (yard::RUIN, self.ruin[i])
        } else {
            (self.yard[i], self.work[i])
        };
        let kind = self.owner[i] | yard << yard::SHIFT;
        [byte(self.cover[i]), kind, near, byte(much)]
    }
}

/// `from`, moved towards `to` by at most `by`.
fn towards(from: f32, to: f32, by: f32) -> f32 {
    from + (to - from).clamp(-by, by)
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
        yard: vec![0; tiles * tiles],
        worked: vec![0.0; tiles * tiles],
        from: vec![0; tiles * tiles],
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
            to.from[i] = u16::try_from(n + 1).unwrap_or(0);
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
    lay_yards(tiles, sources, &mut to);
    to
}

/// Lay each building's yard on its own land. Where two meet, the one there is
/// more of has the tile, and thins towards the other, so that no line shows.
fn lay_yards(tiles: usize, sources: &[Source], to: &mut Spread) {
    // The most of any other kind of yard on each tile.
    let mut other = vec![0.0f32; tiles * tiles];
    for s in sources.iter().filter(|s| s.yard != yard::NONE) {
        let pad = s.half + 8.0;
        for (x, y) in tiles_in(s.centre - pad, s.centre + pad, tiles) {
            let i = y * tiles + x;
            if to.target[i] == 0.0 || to.owner[i] != s.kind {
                continue;
            }
            let much = s.yard_at(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
            if to.yard[i] == s.yard {
                to.worked[i] = to.worked[i].max(much);
            } else if much > to.worked[i] {
                other[i] = other[i].max(to.worked[i]);
                (to.yard[i], to.worked[i]) = (s.yard, much);
            } else {
                other[i] = other[i].max(much);
            }
        }
    }
    for (worked, other) in to.worked.iter_mut().zip(other) {
        *worked = (*worked - 0.8 * other).max(0.0);
    }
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
        if land.sources != sources {
            let news = land.news(sources, &[], &[]);
            land.sources = sources.to_vec();
            land.head_for(spread(tiles, sources, barred), &news);
        }
        land.step(dt)
    }

    fn hive() -> Source {
        Source {
            of: StructureHandle {
                index: 0,
                generation: 0,
            },
            kind: LAND_BROOD,
            centre: Vec2::new(32.0, 32.0),
            half: Vec2::splat(2.5),
            reach: 15.0,
            linked: None,
            yard: yard::NONE,
            facing: Vec2::Y,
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

    /// Move `land` on by `secs`, a quarter of a second at a time.
    fn wait(land: &mut Land, secs: f32) {
        for _ in 0..(secs * 4.0) as usize {
            land.step(0.25);
        }
    }

    #[test]
    fn new_land_creeps_out_from_its_building() {
        let mut land = Land::default();
        step(&mut land, 64, &[hall()], 0.0, &OPEN);
        assert!(land.cover.iter().all(|&c| c == 0.0));
        wait(&mut land, 6.0);
        // It has come to the building's own ground, and not to its edge.
        assert!(texel(&land, 32, 32)[0] > 200);
        let most = |land: &Land| {
            (0..64 * 64)
                .filter(|&i| land.cover[i] > 0.5)
                .map(|i| land.dist[i])
                .fold(0.0, f32::max)
        };
        let early = most(&land);
        wait(&mut land, 6.0);
        let later = most(&land);
        assert!(early > 1.0 && later > early + 2.0, "{early} {later}");
        wait(&mut land, 60.0);
        // It is where the first look at it would have shown it.
        let mut whole = Land::default();
        step(&mut whole, 64, &[hall()], f32::INFINITY, &OPEN);
        assert_eq!(land.grid, whole.grid);
        assert!(land.moving.is_empty());
    }

    #[test]
    fn lost_land_withers_and_draws_back_from_its_edge() {
        let mut land = Land::default();
        step(&mut land, 64, &[hall()], f32::INFINITY, &OPEN);
        let all = land.covered;
        assert!(step(&mut land, 64, &[], 0.25, &OPEN).any);
        wait(&mut land, 5.0);
        assert_eq!(
            texel(&land, 32, 32)[1],
            LAND_CLANS | yard::RUIN << yard::SHIFT
        );
        assert!(texel(&land, 32, 32)[3] > 200);
        // Half a minute on some of its edge is gone, and the plot is not.
        wait(&mut land, 30.0);
        assert!(land.covered < all && land.covered > all / 3);
        assert_eq!(texel(&land, 32, 32)[0], 255);
        wait(&mut land, 240.0);
        assert_eq!(land.covered, 0);
        assert!(land.moving.is_empty());
        // Bare, and far from any source.
        assert_eq!(texel(&land, 32, 32), [0, 0, 255, 0]);
    }

    #[test]
    fn a_lost_building_leaves_its_plot_in_the_land_round_it() {
        let shed = Source {
            centre: Vec2::new(40.0, 32.0),
            half: Vec2::splat(1.5),
            reach: OTHER_REACH,
            yard: yard::STORE,
            ..hall()
        };
        let mut land = Land::default();
        step(&mut land, 64, &[hall(), shed], f32::INFINITY, &OPEN);
        let yard = texel(&land, 40, 34);
        assert_eq!(yard[1] >> yard::SHIFT, yard::STORE);
        assert!(yard[3] > 200, "{yard:?}");
        step(&mut land, 64, &[hall()], 0.25, &OPEN);
        wait(&mut land, 5.0);
        let plot = texel(&land, 40, 32);
        assert_eq!((plot[0], plot[1] >> yard::SHIFT), (255, yard::RUIN));
        // Forgotten after some minutes.
        wait(&mut land, 220.0);
        assert_eq!(texel(&land, 40, 32)[3], 0);
        assert!(land.moving.is_empty());
        // A building that comes into sight long after it was built has its
        // land about it at once.
        let news = land.news(&[hall(), shed], &[shed.centre], &[shed.centre]);
        assert_eq!(news.stood, [false, true]);
        assert!(news.lost.is_empty());
    }

    #[test]
    fn yards_thin_out_where_two_meet() {
        let at = |x: f32, yard: u8| Source {
            centre: Vec2::new(x, 32.0),
            half: Vec2::splat(1.5),
            reach: OTHER_REACH,
            yard,
            ..hall()
        };
        let sources = [at(30.0, yard::STORE), at(35.0, yard::FORGE)];
        let to = spread(64, &sources, &OPEN);
        let row = |x: usize| (to.yard[32 * 64 + x], to.worked[32 * 64 + x]);
        assert_eq!((row(30).0, row(35).0), (yard::STORE, yard::FORGE));
        assert!(row(30).1 > 0.9 && row(35).1 > 0.9);
        let least = (30..36).map(|x| row(x).1).fold(1.0, f32::min);
        assert!(least < 0.6, "{least}");
    }

    #[test]
    fn a_linked_building_is_joined_to_its_parent_by_a_corridor() {
        let mut land = Land::default();
        let pustule = Source {
            of: hive().of,
            kind: LAND_BROOD,
            centre: Vec2::new(52.0, 32.0),
            half: Vec2::splat(1.0),
            reach: 3.0,
            linked: Some(Vec2::new(32.0, 32.0)),
            ..hive()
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
                moved: true,
                growing: true
            }
        );
        // Nothing asked for has changed, so nothing moves.
        let again = step(&mut land, 64, &[hive()], 0.25, &OPEN);
        assert_eq!(
            again,
            Step {
                any: true,
                moved: false,
                growing: false
            }
        );
        // A lost source moves it again.
        assert!(step(&mut land, 64, &[], 0.25, &OPEN).moved);
        assert!(!land.moving.is_empty());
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
