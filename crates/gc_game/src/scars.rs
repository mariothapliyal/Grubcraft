//! Marks on the ground, as the field shows them (docs/35-ground-marks.md):
//! turned earth where trees were felled (`Event::Cleared`) and bare tracks
//! worn by regiments marching and fighting, and the scorch round buildings
//! that burn or fall. A few times a second this fills
//! a grid for the renderer, four bytes a tile: felled, scorched, worn, and
//! soaked (ground the rain has turned to mud). The shader draws the marks; this
//! decides only where. Wear builds where a regiment the viewing side can see moves or fights, and
//! heals over minutes as the grass comes back. Presentation only: it reads
//! the world and writes nothing to it, and it is not part of any replay.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use gc_render::Renderer;
use gc_sim::events::Event;
use gc_sim::{Growth, PlayerId, World};

use glam::{Vec2, Vec3};

use crate::scenery::{self, Extra, Model, Stood};
use crate::siege::Look;
use crate::tracks::{Eyes, Tracks};

/// Wear builds this often.
const EVERY: Duration = Duration::from_millis(250);
/// What a regiment adds to the ground under it each time: marching, and
/// fighting (which churns it up).
const MARCH: f32 = 0.05;
const FIGHT: f32 = 0.15;
/// How much wear heals a second.
const HEAL: f32 = 0.004;
/// Wear heals this often (the whole map is walked, and sent, to do it).
const HEAL_EVERY: Duration = Duration::from_secs(5);
/// In the realistic look: the share of its wear a track shows, and the most
/// it comes up by each time the tracks are looked at (four times a second).
const TRODDEN: f32 = 0.45;
const TRACK_RISE: u8 = 6;
/// How strongly felled ground is marked, by what stood on it.
const SCRUB: u8 = 150;
const WOODS: u8 = 255;
/// How strongly ground the Concord burnt is scorched.
const SCORCH: u8 = 255;
/// How strongly the ground round a burnt or fallen building is scorched (less
/// than burnt woods, which `ScarView::burnt` tells by their full mark), how
/// far from its walls, in tiles, and how much of that heals a second.
const CHAR: f32 = 0.94;
const CHAR_REACH: f32 = 2.4;
const CHAR_HEAL: f32 = 0.0035;
/// A building with less of its hit points left than this chars the ground
/// round it.
const BURNING: f32 = 0.5;
/// Stumps are kept for this many felled trees (the oldest go first) and at
/// most `MAX_SHOWN` are drawn a frame, so a wide view of a big clearing
/// cannot crowd out the rest of the scenery.
const MAX_STUMPS: usize = 20_000;
const MAX_SHOWN: usize = 8_000;

/// What a felled tree left: a stump where it stood, as it stood.
struct Stump {
    model: Model,
    at: Vec2,
    turn: u8,
    scale: f32,
    tint: [u8; 3],
}

/// A tile scorched round a building, which heals.
struct Char {
    /// The other scorch it has, which stays.
    under: u8,
    level: f32,
}

/// How worn each tile of a map is, 0 to 1.
#[derive(Clone, Default)]
pub struct Wear {
    tiles: usize,
    worn: Vec<f32>,
}

impl Wear {
    pub fn new(tiles: usize) -> Wear {
        Wear {
            tiles,
            worn: vec![0.0; tiles * tiles],
        }
    }

    /// Wear the ground under the regiments that move or fight and `seen`
    /// allows, for `EVERY` at `pace` times the normal speed, and tell `worn`
    /// each tile's place and new wear.
    fn tread(
        &mut self,
        world: &World,
        pace: f32,
        seen: impl Fn(gc_sim::RegimentHandle) -> bool,
        mut worn: impl FnMut(usize, f32),
    ) {
        for r in world.regiments.iter() {
            let amount = match (r.engaged, r.still) {
                (true, _) => FIGHT,
                (false, false) => MARCH,
                _ => continue,
            };
            if seen(r.handle) {
                let at = crate::from_fx_vec(r.position);
                let radius = 0.6 + 0.12 * f32::from(r.models).sqrt();
                self.stamp(at, radius, amount * pace, &mut worn);
            }
        }
    }

    /// Take in a tick `world` has played away from the screen, as `update`
    /// would have shown it.
    pub fn note(&mut self, world: &World, seen: impl Fn(gc_sim::RegimentHandle) -> bool) {
        let tick = world.tick_count();
        if tick.is_multiple_of(gc_sim::TICKS_PER_SECOND / 4) {
            self.tread(world, 1.0, seen, |_, _| {});
        }
        let heal = HEAL_EVERY.as_secs() as u32;
        if tick.is_multiple_of(gc_sim::TICKS_PER_SECOND * heal) {
            let by = HEAL * heal as f32;
            self.worn.iter_mut().for_each(|w| *w = (*w - by).max(0.0));
        }
    }

    /// Add `amount` of wear to the tiles within `radius` of `at`, most at
    /// the middle, and tell `worn` of each.
    fn stamp(&mut self, at: Vec2, radius: f32, amount: f32, mut worn: impl FnMut(usize, f32)) {
        let tiles = self.tiles;
        let lo = (at - Vec2::splat(radius)).max(Vec2::ZERO);
        let hi = (at + Vec2::splat(radius)).min(Vec2::splat(tiles as f32));
        for y in lo.y as usize..(hi.y.ceil() as usize).min(tiles) {
            for x in lo.x as usize..(hi.x.ceil() as usize).min(tiles) {
                let gap = Vec2::new(x as f32 + 0.5, y as f32 + 0.5).distance(at);
                let share = 1.0 - (gap / radius).clamp(0.0, 1.0);
                if share > 0.0 {
                    let i = y * tiles + x;
                    self.worn[i] = (self.worn[i] + amount * share).min(1.0);
                    worn(i, self.worn[i]);
                }
            }
        }
    }
}

#[derive(Default)]
pub struct ScarView {
    tiles: usize,
    /// Wear per tile, 0 to 1.
    wear: Wear,
    /// The tracks in sight, as [`Tracks::paint`] gave them, and those asked
    /// for now: they show as wear while the tile is in sight and no longer.
    shown: Vec<(u32, u8)>,
    seen: Vec<(u32, u8)>,
    /// The tracks' stamp round and the viewer they were last asked for.
    asked: Option<(u32, PlayerId, bool)>,
    /// What the renderer is given.
    grid: Vec<u8>,
    /// When wear was last added and last healed.
    last: Option<Instant>,
    healed: Option<Instant>,
    /// The grid differs from what the renderer holds.
    dirty: bool,
    /// How many tiles were soaked when last looked.
    soaked: u32,
    stumps: Vec<Stump>,
    /// The tiles scorched round buildings, by their place in the grid.
    chars: BTreeMap<usize, Char>,
}

impl ScarView {
    /// Forget every mark, for a new match or map. The renderer is told at
    /// the next `update`, since it may still hold some.
    pub fn reset(&mut self) {
        *self = Self {
            dirty: true,
            ..Self::default()
        };
    }

    /// Whether the tile at `(x, y)`, on the map, was woods that burnt.
    pub fn burnt(&self, x: i32, y: i32) -> bool {
        let at = (y as usize * self.tiles + x as usize) * 4;
        (self.grid.get(at..at + 2)).is_some_and(|t| t[0] > 0 && t[1] == SCORCH)
    }

    /// Scorch the ground round a building standing from `min` to `max`, most
    /// at its walls: `much` of full.
    pub fn scorch(&mut self, min: Vec2, max: Vec2, much: f32) {
        let tiles = self.tiles;
        let reach = CHAR_REACH * (0.4 + 0.6 * much);
        let lo = (min - reach).max(Vec2::ZERO);
        let hi = (max + reach).min(Vec2::splat(tiles as f32));
        for y in lo.y as usize..(hi.y.ceil() as usize).min(tiles) {
            for x in lo.x as usize..(hi.x.ceil() as usize).min(tiles) {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let out = (min - p).max(p - max).max(Vec2::ZERO).length();
                let level = CHAR * much.min(1.0) * (1.0 - out / reach).clamp(0.0, 1.0).sqrt();
                if level <= 0.0 {
                    continue;
                }
                let at = (y * tiles + x) * 4 + 1;
                let under = self.grid[at];
                let char = (self.chars.entry(at)).or_insert(Char { under, level });
                char.level = char.level.max(level);
                self.grid[at] = self.grid[at].max((level * 255.0) as u8);
                self.dirty = true;
            }
        }
    }

    /// Let every scorched tile heal by `by`.
    fn heal_scorch(&mut self, by: f32) {
        let grid = &mut self.grid;
        self.dirty |= !self.chars.is_empty();
        self.chars.retain(|&at, c| {
            // Woods burnt since keep their own mark.
            if grid[at] == SCORCH {
                return false;
            }
            c.level = (c.level - by).max(0.0);
            grid[at] = c.under.max((c.level * 255.0) as u8);
            c.level > 0.0
        });
    }

    /// Leave a stump for each of `trees`, the ones about to come down,
    /// charred if the tile was `burnt`.
    pub fn stumps_left(&mut self, trees: impl Iterator<Item = Stood>, burnt: bool) {
        for t in trees.filter(|t| t.tree) {
            if let Some(model) = scenery::stump_of(t.model) {
                if self.stumps.len() >= MAX_STUMPS {
                    self.stumps.drain(..MAX_STUMPS / 10);
                }
                let [r, g, b, _] = t.tint.map(|c| if burnt { c / 5 } else { c });
                self.stumps.push(Stump {
                    model,
                    at: t.at,
                    turn: t.turn,
                    scale: t.scale,
                    tint: [r, g, b],
                });
            }
        }
    }

    /// The stumps within `reach` tiles of `focus` as scenery extras, on
    /// `ground`.
    pub fn stumps(
        &self,
        focus: Vec2,
        reach: f32,
        ground: impl Fn(Vec2) -> f32,
    ) -> impl Iterator<Item = Extra> {
        self.stumps
            .iter()
            .filter(move |s| s.at.distance_squared(focus) < reach * reach)
            .take(MAX_SHOWN)
            .map(move |s| Extra {
                model: s.model,
                at: Vec3::new(s.at.x, ground(s.at), s.at.y),
                turn: s.turn,
                scale: s.scale,
                tint: s.tint,
                phase: 0,
                lean: 0,
                fall: 0,
            })
    }

    /// Mark the tiles the simulation cleared in the last tick as felled.
    pub fn felled(&mut self, events: &[Event], tiles: u32) {
        let cleared = events.iter().filter_map(|e| match *e {
            Event::Cleared { x, y, was, burnt } => Some((x, y, was, burnt)),
            _ => None,
        });
        self.size(tiles as usize);
        for (x, y, was, burnt) in cleared {
            let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
                continue;
            };
            if x < self.tiles && y < self.tiles {
                let strength = if was == Growth::Scrub { SCRUB } else { WOODS };
                let at = (y * self.tiles + x) * 4;
                self.grid[at] = strength;
                if burnt {
                    self.grid[at + 1] = SCORCH;
                }
                self.dirty = true;
            }
        }
    }

    /// Wear the ground under the regiments `side` sees (all with
    /// `reveal_all`) and send the marks to the renderer. `pace` is the
    /// game's speed (0 paused, 1 normal): wear builds with game time and
    /// heals with the clock. Call it every frame; it only works a few times
    /// a second.
    pub fn update(
        &mut self,
        now: Instant,
        renderer: &mut Renderer,
        world: &World,
        (side, reveal_all): (PlayerId, bool),
        (tiles, pace): (u32, f32),
        (tracks, eyes, looks): (&Tracks, &Eyes, impl Iterator<Item = Look>),
    ) {
        if self.last.is_some_and(|t| now.duration_since(t) < EVERY) {
            return;
        }
        self.last = Some(now);
        self.size(tiles as usize);
        if pace > 0.0 {
            let (grid, dirty) = (&mut self.grid, &mut self.dirty);
            let seen = |h| reveal_all || world.sees(side, h);
            self.wear.tread(world, pace, seen, |i, w| {
                grid[i * 4 + 2] = (w * 255.0).round() as u8;
                *dirty = true;
            });
        }
        if self
            .healed
            .is_none_or(|t| now.duration_since(t) >= HEAL_EVERY)
        {
            let secs = self
                .healed
                .map_or(0.0, |t| now.duration_since(t).as_secs_f32());
            self.healed = Some(now);
            self.heal(HEAL * secs);
            self.heal_scorch(CHAR_HEAL * secs);
            for l in looks.filter(|l| l.takes_fire && l.finished && l.hp < BURNING) {
                self.scorch(l.min, l.max, 1.0 - 0.8 * l.hp / BURNING);
            }
        }
        self.soak(world.terrain());
        // Neither the tracks nor what is in sight change between rounds.
        let ask = Some((tracks.round, side, reveal_all));
        if self.asked != ask {
            self.asked = ask;
            tracks.paint(|tile| eyes.see(tile), &mut self.seen);
            if Renderer::realistic() {
                self.ease_tracks();
            }
            self.show_tracks();
        }
        if self.dirty {
            self.dirty = false;
            // Stamping and healing write the plain wear.
            self.lay_tracks();
            let marked = self.grid.iter().any(|&b| b != 0);
            renderer.set_scars(marked.then_some(self.grid.as_slice()));
        }
    }

    /// Mark the ground the rain has soaked, if that has changed. Soaked
    /// tiles are always the first of the terrain's soak order, so only the
    /// ones between the old count and the new change.
    fn soak(&mut self, terrain: &gc_sim::Terrain) {
        let (was, now) = (self.soaked as usize, terrain.soaked() as usize);
        if was == now {
            return;
        }
        self.soaked = now as u32;
        let mark = if now > was { 255 } else { 0 };
        for (x, y) in terrain
            .soak_order()
            .skip(was.min(now))
            .take(was.abs_diff(now))
        {
            let (x, y) = (x as usize, y as usize);
            if x < self.tiles && y < self.tiles {
                self.grid[(y * self.tiles + x) * 4 + 3] = mark;
            }
        }
        self.dirty = true;
    }

    fn size(&mut self, tiles: usize) {
        if self.tiles != tiles {
            self.tiles = tiles;
            self.soaked = 0;
            self.shown.clear();
            self.chars.clear();
            self.wear = Wear::new(tiles);
            self.grid = vec![0; tiles * tiles * 4];
        }
    }

    /// Have the tracks in `seen` come up over some seconds from what is shown
    /// now, and only as trodden grass: a whole army's tracks turn up at once
    /// (`tracks::HELD_BACK`), and bare earth all at once reads as a fault.
    fn ease_tracks(&mut self) {
        self.seen.sort_unstable_by_key(|&(i, _)| i);
        for (i, worn) in &mut self.seen {
            let was = (self.shown)
                .binary_search_by_key(i, |&(i, _)| i)
                .map_or(0, |k| self.shown[k].1);
            let full = (f32::from(*worn) * TRODDEN) as u8;
            *worn = full.min(was.saturating_add(TRACK_RISE));
        }
    }

    /// Have the tracks in `seen` in place of those shown before, for
    /// [`ScarView::lay_tracks`] to lay.
    fn show_tracks(&mut self) {
        if self.seen == self.shown {
            return;
        }
        for &(i, _) in &self.shown {
            let i = i as usize;
            self.grid[i * 4 + 2] = (self.wear.worn[i] * 255.0).round() as u8;
        }
        std::mem::swap(&mut self.shown, &mut self.seen);
        self.dirty = true;
    }

    /// Lay the shown tracks over the wear, whichever is deeper.
    fn lay_tracks(&mut self) {
        for &(i, worn) in &self.shown {
            let at = i as usize * 4 + 2;
            if let Some(b) = self.grid.get_mut(at) {
                *b = (*b).max(worn);
            }
        }
    }

    /// The wear as it is, to go on from away from the screen.
    pub fn wear(&self) -> Wear {
        self.wear.clone()
    }

    /// Take `wear`, which went on from here, or began with the match, away
    /// from the screen for `secs`.
    pub fn take_wear(&mut self, wear: Wear, tiles: u32, secs: f32) {
        self.size(tiles as usize);
        self.heal_scorch(CHAR_HEAL * secs);
        if wear.tiles != self.tiles {
            return;
        }
        self.wear = wear;
        for (texel, w) in self.grid.chunks_exact_mut(4).zip(&self.wear.worn) {
            texel[2] = (w * 255.0).round() as u8;
        }
        self.dirty = true;
    }

    /// Carry what the ground marks map (High and Ultra) holds of the tiles
    /// that have left its window into the per-tile scars: the compression
    /// as wear, the scorch as char at the strength it had. A tile outside the
    /// map is ignored.
    pub fn resolve(&mut self, marks: &[gc_render::ResolvedMark]) {
        for m in marks {
            let [x, y] = m.tile;
            let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
                continue;
            };
            if x >= self.tiles || y >= self.tiles {
                continue;
            }
            let i = y * self.tiles + x;
            if m.worn > 0.02 {
                let worn = &mut self.wear.worn[i];
                *worn = (*worn + m.worn * 0.8).min(1.0);
                self.grid[i * 4 + 2] = (*worn * 255.0).round() as u8;
                self.dirty = true;
            }
            if m.scorch > 0.15 {
                let char = (m.scorch.min(1.0) * f32::from(SCORCH)).round() as u8;
                self.grid[i * 4 + 1] = self.grid[i * 4 + 1].max(char);
                if let Some(c) = self.chars.get_mut(&(i * 4 + 1)) {
                    c.under = c.under.max(char);
                }
                self.dirty = true;
            }
        }
    }

    /// Let every worn tile heal by `by`.
    fn heal(&mut self, by: f32) {
        for (i, w) in self
            .wear
            .worn
            .iter_mut()
            .enumerate()
            .filter(|(_, w)| **w > 0.0)
        {
            *w = (*w - by).max(0.0);
            self.grid[i * 4 + 2] = (*w * 255.0).round() as u8;
            self.dirty = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> ScarView {
        let mut v = ScarView::default();
        v.size(32);
        v
    }

    fn stamp(v: &mut ScarView, at: Vec2, radius: f32, amount: f32) {
        let grid = &mut v.grid;
        (v.wear).stamp(at, radius, amount, |i, w| {
            grid[i * 4 + 2] = (w * 255.0).round() as u8;
        });
        v.dirty = true;
    }

    fn worn(v: &ScarView, x: usize, y: usize) -> u8 {
        v.grid[(y * v.tiles + x) * 4 + 2]
    }

    #[test]
    fn a_stamp_wears_most_at_its_middle_and_nothing_beyond_its_radius() {
        let mut v = view();
        stamp(&mut v, Vec2::new(10.5, 10.5), 2.0, 0.5);
        assert!(v.dirty);
        let (middle, beside, far) = (worn(&v, 10, 10), worn(&v, 11, 10), worn(&v, 14, 10));
        assert!(middle > beside && beside > 0, "{middle} {beside}");
        assert_eq!(far, 0);
        // Wear stops at 1, and the edges of the map are safe.
        for _ in 0..10 {
            stamp(&mut v, Vec2::new(0.0, 0.0), 3.0, 0.5);
        }
        assert_eq!(worn(&v, 0, 0), 255);
        stamp(&mut v, Vec2::new(40.0, 40.0), 3.0, 0.5);
    }

    #[test]
    fn a_track_shows_as_wear_only_while_it_is_given() {
        let mut v = view();
        stamp(&mut v, Vec2::new(10.5, 10.5), 2.0, 0.2);
        let (own, at) = (worn(&v, 10, 10), 10 * 32 + 10);
        v.seen = vec![(at, 240)];
        v.show_tracks();
        v.lay_tracks();
        assert_eq!(worn(&v, 10, 10), 240);
        v.seen.clear();
        v.show_tracks();
        v.lay_tracks();
        assert_eq!(worn(&v, 10, 10), own);
    }

    #[test]
    fn a_track_comes_up_slowly_in_the_realistic_look() {
        let mut v = view();
        let mut last = 0;
        for _ in 0..40 {
            v.seen = vec![(330, 240), (12, 176)];
            v.ease_tracks();
            v.show_tracks();
            v.lay_tracks();
            let now = worn(&v, 10, 10);
            assert!(now >= last && now - last <= TRACK_RISE, "{last} {now}");
            last = now;
        }
        assert_eq!(last, (240.0 * TRODDEN) as u8);
        assert_eq!(worn(&v, 12, 0), (176.0 * TRODDEN) as u8);
    }

    #[test]
    fn worn_ground_heals_to_nothing() {
        let mut v = view();
        stamp(&mut v, Vec2::new(10.5, 10.5), 2.0, 1.0);
        v.heal(0.5);
        assert!(worn(&v, 10, 10) > 0 && worn(&v, 10, 10) < 255);
        v.heal(1.0);
        assert!((0..32 * 32).all(|i| v.grid[i * 4 + 2] == 0));
    }

    #[test]
    fn a_fallen_building_scorches_its_ground_for_some_minutes() {
        let mut v = view();
        let char = |v: &ScarView, x: usize, y: usize| v.grid[(y * v.tiles + x) * 4 + 1];
        v.scorch(Vec2::splat(10.0), Vec2::splat(13.0), 1.0);
        assert!(char(&v, 11, 11) > 200 && char(&v, 13, 11) > 100);
        assert_eq!(char(&v, 17, 11), 0);
        // It is no burnt wood, though trees were felled there.
        v.grid[(11 * 32 + 11) * 4] = WOODS;
        assert!(!v.burnt(11, 11));
        v.heal_scorch(CHAR_HEAL * 120.0);
        assert!(char(&v, 11, 11) > 60);
        v.heal_scorch(CHAR_HEAL * 240.0);
        assert!((0..32 * 32).all(|i| v.grid[i * 4 + 1] == 0) && v.chars.is_empty());
    }

    #[test]
    fn a_workers_repeated_trips_wear_a_lasting_track() {
        // A worker (a regiment of one model, walking at about 1.2 tiles a
        // second) goes along a 12-tile way and back every 30 seconds. Wear
        // is stamped each `EVERY`, and heals by `HEAL` a second.
        let mut v = view();
        let radius = 0.6 + 0.12;
        let (every, speed) = (EVERY.as_secs_f32(), 1.2);
        let trip = |v: &mut ScarView| {
            for pass in 0..2 {
                let mut along = 0.0;
                while along < 12.0 {
                    let x = if pass == 0 { 4.5 + along } else { 16.5 - along };
                    stamp(v, Vec2::new(x, 10.5), radius, MARCH);
                    along += speed * every;
                }
            }
            v.heal(HEAL * 30.0);
        };
        for _ in 0..8 {
            trip(&mut v);
        }
        // Midway along the way the ground is bare enough to show (the shader
        // starts to turn it at a quarter), and beside the way it is not.
        assert!(worn(&v, 10, 10) > 128, "{}", worn(&v, 10, 10));
        assert_eq!(worn(&v, 10, 14), 0);
        // Once the worker stops it takes minutes to heal: still there after
        // two, gone before five.
        v.heal(HEAL * 120.0);
        assert!(worn(&v, 10, 10) > 32);
        v.heal(HEAL * 180.0);
        assert_eq!(worn(&v, 10, 10), 0);
    }

    #[test]
    fn cleared_tiles_are_felled_by_what_stood_on_them() {
        let mut v = ScarView::default();
        let cleared = |x, y, was| Event::Cleared {
            x,
            y,
            was,
            burnt: false,
        };
        let burnt = |x, y, was| Event::Cleared {
            x,
            y,
            was,
            burnt: true,
        };
        v.felled(
            &[
                cleared(3, 4, Growth::Woods),
                cleared(5, 6, Growth::Scrub),
                cleared(-1, 0, Growth::Woods),
                cleared(99, 0, Growth::Woods),
                burnt(8, 9, Growth::Woods),
            ],
            32,
        );
        assert_eq!(v.grid[(4 * 32 + 3) * 4], WOODS);
        assert_eq!(v.grid[(6 * 32 + 5) * 4], SCRUB);
        // Only what the Concord burnt is scorched.
        assert_eq!(v.grid[(4 * 32 + 3) * 4 + 1], 0);
        assert_eq!(v.grid[(9 * 32 + 8) * 4 + 1], SCORCH);
        assert!(v.burnt(8, 9));
        assert_eq!(v.grid[(9 * 32 + 8) * 4], WOODS);
        assert!(v.dirty);
        v.reset();
        assert!(v.grid.is_empty());
    }

    fn stood(model: Model, tree: bool, at: Vec2) -> Stood {
        Stood {
            model,
            at,
            turn: 7,
            scale: 1.2,
            tint: [10, 20, 30, 99],
            tree,
        }
    }

    #[test]
    fn felled_trees_leave_stumps_but_bushes_and_grass_do_not() {
        let mut v = ScarView::default();
        v.stumps_left(
            [
                stood(Model::OakA, true, Vec2::new(5.0, 5.0)),
                stood(Model::PineB, true, Vec2::new(6.0, 5.0)),
                stood(Model::OakB, false, Vec2::new(7.0, 5.0)),
            ]
            .into_iter(),
            false,
        );
        let near: Vec<Extra> = v.stumps(Vec2::new(5.0, 5.0), 70.0, |_| 2.0).collect();
        assert_eq!(near.len(), 2);
        assert_eq!(near[0].model, Model::StumpBroad);
        assert_eq!(near[1].model, Model::StumpConifer);
        // Where the tree stood, as it stood, without the wind phase.
        assert_eq!(near[0].at, Vec3::new(5.0, 2.0, 5.0));
        assert_eq!(
            (near[0].turn, near[0].scale, near[0].tint),
            (7, 1.2, [10, 20, 30])
        );
        assert_eq!(near[0].phase, 0);
        // Far from the camera they are left out; a new map forgets them.
        assert_eq!(v.stumps(Vec2::new(500.0, 5.0), 70.0, |_| 0.0).count(), 0);
        v.reset();
        assert_eq!(v.stumps(Vec2::new(5.0, 5.0), 70.0, |_| 0.0).count(), 0);
    }

    #[test]
    fn burnt_trees_leave_charred_stumps() {
        let mut v = ScarView::default();
        v.stumps_left(
            std::iter::once(stood(Model::OakA, true, Vec2::new(5.0, 5.0))),
            true,
        );
        let [stump] = v
            .stumps(Vec2::new(5.0, 5.0), 70.0, |_| 0.0)
            .collect::<Vec<_>>()[..]
        else {
            panic!("one stump")
        };
        assert_eq!(stump.tint, [2, 4, 6]);
    }

    #[test]
    fn the_oldest_stumps_go_when_too_many_are_kept() {
        let mut v = ScarView::default();
        let at = |i: usize| Vec2::new(i as f32 * 0.001, 0.0);
        let trees = (0..MAX_STUMPS + 10).map(|i| stood(Model::Birch, true, at(i)));
        v.stumps_left(trees, false);
        assert!(v.stumps.len() <= MAX_STUMPS && v.stumps.len() > MAX_STUMPS / 2);
        // The newest is still there; the first is not.
        assert_eq!(v.stumps.last().map(|s| s.at), Some(at(MAX_STUMPS + 9)));
        assert!(v.stumps.first().is_some_and(|s| s.at != at(0)));
    }
}
