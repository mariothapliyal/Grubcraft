//! The tracks armies leave, which a scout can read (docs/35-ground-marks.md,
//! "Tracks"). Every regiment that moves, on every side and seen or not,
//! leaves a record on the tiles it passes over: the way it went, how many
//! passed, what was among them and when. A record is only ever shown, as
//! wear on the ground or as words, for a tile the viewer sees now, and only
//! some seconds after the step ([`HELD_BACK`]).
//!
//! The clock is the world's tick, so pausing, game speed and replays behave.
//! Presentation only: it reads the world and writes nothing to it, and it is
//! not kept in saved games or replays.

use std::collections::{HashMap, VecDeque};

use gc_sim::arrange::Role;
use gc_sim::sky::{Season, WeatherKind};
use gc_sim::structures::Breaker;
use gc_sim::terrain::{Footing, HEIGHT_UNITS};
use gc_sim::{PlayerId, RegimentHandle, TICKS_PER_SECOND, UnitStats, World, tricks};
use glam::Vec2;

use crate::from_fx_vec;

/// Ticks between stamp rounds: four a second of game time.
const ROUND: u32 = TICKS_PER_SECOND / 4;
/// A side of a chunk, in tiles. Only trodden chunks are held.
const CHUNK: usize = 32;
/// A regiment has gone somewhere once it is this far (tiles) from where it
/// was last stamped, and has not walked there if it is this far.
const STEP: f32 = 0.2;
const LEAP: f32 = 12.0;
/// The half width of a track, in tiles.
const NARROWEST: f32 = 0.6;
const WIDEST: f32 = 5.0;
/// Passes this close together (seconds) add up.
const WINDOW: u16 = 60;
/// The same regiment back on a tile this soon is still the one pass.
const SAME_PASS: u16 = 15;

/// Ticks before a step shows. Without it the ground would point out men
/// hiding in woods or the dark as they walk.
const HELD_BACK: u32 = 15 * TICKS_PER_SECOND;

/// Weighted men from which a track reads as each size up from a small band.
const REGIMENT: u16 = 15;
const FORCE: u16 = 100;
const MANY: u16 = 400;
/// Seconds a track of each size lasts on dry grass. Mud and snow keep it
/// [`SOFT`] times as long, and rain washes other ground twice as fast.
const LIFE: [u16; 4] = [45, 60, 150, 240];
const SOFT: u16 = 4;
/// The wear a fresh track of each size shows.
const WORN: [u8; 4] = [176, 208, 240, 255];
/// A track fades from sight over its last seconds.
const FADING: u16 = 30;

const RIDERS: u8 = 1;
const BEASTS: u8 = 2;
const WHEELS: u8 = 4;
const CROSSED: u8 = 8;
const KEPT: u8 = 16;

/// What one tile remembers. `mass` 0 is no track.
#[derive(Clone, Copy, Default, Debug)]
struct Track {
    /// When last trodden, in seconds of match time.
    at: u16,
    /// Seconds until it is gone.
    left: u16,
    /// Weighted men who passed.
    mass: u16,
    /// The regiment that passed last (its slot).
    last: u16,
    /// The way they went: 0 north, clockwise in eighths.
    way: u8,
    flags: u8,
    /// The sides that passed, a bit each.
    sides: u8,
}

type Chunk = [Track; CHUNK * CHUNK];

/// What a regiment presses into the ground.
struct Walker {
    slot: u16,
    owner: PlayerId,
    /// Half its width across the way it goes, in tiles.
    half: f32,
    mass: u16,
    flags: u8,
}

/// A step taken, waiting to show.
struct Step {
    tick: u32,
    walker: Walker,
    from: Vec2,
    to: Vec2,
    snow: bool,
}

#[derive(Default)]
pub struct Tracks {
    tiles: usize,
    chunks: Vec<Option<Box<Chunk>>>,
    /// Where each moving regiment was last stamped.
    walkers: HashMap<RegimentHandle, Vec2>,
    /// The steps of the last [`HELD_BACK`] ticks, oldest first.
    steps: VecDeque<Step>,
    /// The tick of the last stamp round.
    round: u32,
}

impl Tracks {
    /// Forget every track, for a new match or map.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Call after every tick of the world: stamps four times a second of
    /// game time. `roles` and `breakers` may be empty (the Field types).
    pub fn tick(
        &mut self,
        world: &World,
        tiles: u32,
        (stats, roles, breakers): (&[UnitStats], &[Role], &[Breaker]),
    ) {
        let (tick, tiles) = (world.tick_count(), tiles as usize);
        if tiles != self.tiles || tick < self.round {
            self.reset();
            self.tiles = tiles;
            self.chunks = vec![None; tiles.div_ceil(CHUNK).pow(2)];
        }
        if tick < self.round + ROUND {
            return;
        }
        let seconds = |t: u32| t / TICKS_PER_SECOND;
        if seconds(tick) > seconds(self.round) {
            let gone = (seconds(tick) - seconds(self.round)).min(u32::from(u16::MAX));
            self.fade(gone as u16, world.weather().kind == WeatherKind::Rain);
        }
        self.round = tick;
        while (self.steps.front()).is_some_and(|s| s.tick + HELD_BACK <= tick) {
            if let Some(step) = self.steps.pop_front() {
                self.stamp(world, &step);
            }
        }
        if world.deploying() {
            return;
        }
        let snow = world.weather().kind == WeatherKind::Snow
            || world.season().is_some_and(|s| s.season == Season::Winter);
        for r in world.regiments.iter() {
            let unit = usize::from(r.unit);
            let Some(s) = stats.get(unit) else {
                continue;
            };
            // Fliers touch nothing, and a wall walk is no ground.
            if s.tricks & tricks::AIR != 0 || r.on_wall || r.models == 0 {
                continue;
            }
            let at = from_fx_vec(r.position);
            let Some(&from) = self.walkers.get(&r.handle) else {
                self.walkers.insert(r.handle, at);
                continue;
            };
            let gone = at.distance(from);
            if gone < STEP {
                continue;
            }
            self.walkers.insert(r.handle, at);
            if gone > LEAP {
                continue;
            }
            let beast = s.tricks & tricks::MONSTER != 0;
            let engine = matches!(
                breakers.get(unit),
                Some(Breaker::Siege | Breaker::Artillery)
            );
            let role = (roles.get(unit).copied()).unwrap_or_else(|| Role::guess(s));
            let rider = !beast && !engine && role == Role::Flanker;
            let weight = match () {
                _ if beast => 8,
                _ if engine => 6,
                _ if rider => 2,
                _ => 1,
            };
            let files = r.files.clamp(1, r.models);
            let wide = f32::from(files) * crate::fx_to_f32(s.file_spacing) / 2.0;
            let deep = f32::from(r.models.div_ceil(files)) * crate::fx_to_f32(s.rank_spacing) / 2.0;
            // Its width across the way it goes.
            let angle = f32::from(r.facing.0) * std::f32::consts::TAU / 65536.0;
            let ahead = Vec2::from_angle(angle);
            let across = (at - from).normalize_or_zero().perp();
            let half = across.dot(ahead.perp()).abs() * wide + across.dot(ahead).abs() * deep;
            let walker = Walker {
                slot: r.handle.index as u16,
                owner: r.owner,
                half: half.clamp(NARROWEST, WIDEST),
                mass: r.models.saturating_mul(weight),
                flags: u8::from(rider) * RIDERS
                    + u8::from(beast) * BEASTS
                    + u8::from(engine) * WHEELS,
            };
            self.steps.push_back(Step {
                tick,
                walker,
                from,
                to: at,
                snow,
            });
        }
    }

    /// Mark the tiles a regiment passed over in `step`.
    fn stamp(&mut self, world: &World, step: &Step) {
        let terrain = world.terrain();
        let Step {
            tick,
            walker: ref w,
            from,
            to,
            snow,
        } = *step;
        let now = (tick / TICKS_PER_SECOND) as u16;
        let way = way_of(to - from);
        let last = self.tiles.saturating_sub(1) as f32;
        let lo = (from.min(to) - Vec2::splat(w.half)).clamp(Vec2::ZERO, Vec2::splat(last));
        let hi = (from.max(to) + Vec2::splat(w.half)).clamp(Vec2::ZERO, Vec2::splat(last));
        let along = to - from;
        for y in lo.y as usize..=hi.y as usize {
            for x in lo.x as usize..=hi.x as usize {
                let mid = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let share = ((mid - from).dot(along) / along.length_squared()).clamp(0.0, 1.0);
                if mid.distance(from + along * share) > w.half {
                    continue;
                }
                let new = mid.distance(from) > w.half;
                // A tile already under them is only trodden again: the
                // ground is asked about once, as they reach it.
                if !new && let Some(t) = self.trodden(x, y) {
                    t.at = now;
                    t.last = w.slot;
                    let keeps = if t.flags & KEPT != 0 { SOFT } else { 1 };
                    t.left = t.left.max(LIFE[size(t.mass)] * keeps);
                    continue;
                }
                if !holds(world, x, y) {
                    continue;
                }
                let spot = tile_point(x as i32, y as i32);
                // Soft ground that is not a fallen building's rubble, or snow.
                let soft = snow || terrain.footing(spot) == Footing::Soft && !terrain.rubbled(spot);
                let t = self.record(x, y);
                let age = now.saturating_sub(t.at);
                if t.mass == 0 {
                    *t = Track {
                        mass: w.mass,
                        flags: w.flags,
                        way,
                        ..Track::default()
                    };
                } else if new && !(t.last == w.slot && age < SAME_PASS) {
                    if age <= WINDOW {
                        t.mass = t.mass.saturating_add(w.mass);
                    } else {
                        t.mass = t.mass.max(w.mass);
                        t.flags &= !CROSSED;
                    }
                    let turn = (way + 8 - t.way) % 8;
                    if (2..=6).contains(&turn) {
                        t.flags |= CROSSED;
                    }
                    t.flags |= w.flags;
                    t.way = way;
                }
                t.at = now;
                t.last = w.slot;
                t.sides |= 1 << w.owner.min(7);
                if soft {
                    t.flags |= KEPT;
                }
                let keeps = if t.flags & KEPT != 0 { SOFT } else { 1 };
                t.left = t.left.max(LIFE[size(t.mass)] * keeps);
            }
        }
    }

    fn record(&mut self, x: usize, y: usize) -> &mut Track {
        let across = self.tiles.div_ceil(CHUNK);
        let chunk = self.chunks[y / CHUNK * across + x / CHUNK]
            .get_or_insert_with(|| Box::new([Track::default(); CHUNK * CHUNK]));
        &mut chunk[y % CHUNK * CHUNK + x % CHUNK]
    }

    /// The track on a tile of the map, if it has one.
    fn trodden(&mut self, x: usize, y: usize) -> Option<&mut Track> {
        let across = self.tiles.div_ceil(CHUNK);
        let chunk = self.chunks[y / CHUNK * across + x / CHUNK].as_mut()?;
        Some(&mut chunk[y % CHUNK * CHUNK + x % CHUNK]).filter(|t| t.mass > 0)
    }

    fn get(&self, (x, y): (i32, i32)) -> Option<&Track> {
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        if x >= self.tiles || y >= self.tiles {
            return None;
        }
        let across = self.tiles.div_ceil(CHUNK);
        let chunk = self.chunks[y / CHUNK * across + x / CHUNK].as_ref()?;
        Some(&chunk[y % CHUNK * CHUNK + x % CHUNK]).filter(|t| t.mass > 0)
    }

    /// `secs` of match time have passed.
    fn fade(&mut self, secs: u16, rain: bool) {
        for slot in &mut self.chunks {
            let Some(chunk) = slot else { continue };
            let mut any = false;
            for t in chunk.iter_mut().filter(|t| t.mass > 0) {
                let washed = if rain && t.flags & KEPT == 0 { 2 } else { 1 };
                t.left = t.left.saturating_sub(secs.saturating_mul(washed));
                if t.left == 0 {
                    *t = Track::default();
                } else {
                    any = true;
                }
            }
            if !any {
                *slot = None;
            }
        }
    }

    /// The wear to show: each tracked tile `sees` says is in sight now, as
    /// (tile index, wear).
    pub fn paint(&self, sees: impl Fn((i32, i32)) -> bool, out: &mut Vec<(u32, u8)>) {
        out.clear();
        let across = self.tiles.div_ceil(CHUNK);
        for (c, chunk) in self.chunks.iter().enumerate() {
            let Some(chunk) = chunk else { continue };
            for (i, t) in chunk.iter().enumerate().filter(|(_, t)| t.mass > 0) {
                let (x, y) = (
                    c % across * CHUNK + i % CHUNK,
                    c / across * CHUNK + i / CHUNK,
                );
                if sees((x as i32, y as i32)) {
                    let full = u16::from(WORN[size(t.mass)]);
                    let worn = full * t.left.min(FADING) / FADING;
                    // Coarse steps, so the ground is not sent for nothing.
                    out.push(((y * self.tiles + x) as u32, (worn & !15) as u8));
                }
            }
        }
    }

    /// The tooltip for the ground at `tile`, at match tick `tick`: only for
    /// a tile in sight now, and only where a side `stranger` picks out has
    /// passed.
    pub fn tip(
        &self,
        tile: (i32, i32),
        tick: u32,
        sees: impl Fn((i32, i32)) -> bool,
        stranger: impl Fn(PlayerId) -> bool,
    ) -> Option<(String, Vec<String>)> {
        let t = self.get(tile).filter(|_| sees(tile))?;
        if !(0..8).any(|p| t.sides & 1 << p != 0 && stranger(p)) {
            return None;
        }
        let mut who = [
            "A small band",
            "A regiment or two",
            "A large force",
            "Many have passed here",
        ][size(t.mass)]
        .to_string();
        let among: Vec<&str> = [
            (RIDERS, "riders"),
            (BEASTS, "great beasts"),
            (WHEELS, "wheels"),
        ]
        .iter()
        .filter(|(f, _)| t.flags & f != 0)
        .map(|&(_, w)| w)
        .collect();
        if !among.is_empty() {
            who = format!("{who}, {} among them", among.join(" and "));
        }
        let way = if t.flags & CROSSED != 0 {
            "Going more than one way".to_string()
        } else {
            const WAYS: [&str; 8] = [
                "north",
                "north-east",
                "east",
                "south-east",
                "south",
                "south-west",
                "west",
                "north-west",
            ];
            format!("Heading {}", WAYS[usize::from(t.way % 8)])
        };
        let age = (tick / TICKS_PER_SECOND).saturating_sub(u32::from(t.at));
        let age = match age {
            0..30 => "a moment ago",
            30..90 => "about a minute ago",
            90..150 => "about two minutes ago",
            150..210 => "about three minutes ago",
            _ => "a while ago",
        };
        Some(("Tracks".to_string(), vec![who, format!("{way}, {age}")]))
    }
}

fn size(mass: u16) -> usize {
    match mass {
        _ if mass >= MANY => 3,
        _ if mass >= FORCE => 2,
        _ if mass >= REGIMENT => 1,
        _ => 0,
    }
}

/// The eighth of the compass `v` points to: 0 north (up the map), clockwise.
fn way_of(v: Vec2) -> u8 {
    let turns = v.x.atan2(-v.y) / std::f32::consts::TAU;
    ((turns * 8.0).round() as i32).rem_euclid(8) as u8
}

/// The middle of tile `(x, y)`, as the terrain asks for points.
fn tile_point(x: i32, y: i32) -> gc_fixed::FxVec2 {
    let half = gc_fixed::FxVec2::new(gc_fixed::Fx::HALF, gc_fixed::Fx::HALF);
    gc_fixed::FxVec2::from_ints(x, y) + half
}

/// Whether the ground at tile `(x, y)` takes a track: not water (fords and
/// ice too), a bridge, or bare rock.
fn holds(world: &World, x: usize, y: usize) -> bool {
    let terrain = world.terrain();
    let (x, y) = (x as i32, y as i32);
    let spot = tile_point(x, y);
    if terrain.wet(spot) || terrain.on_deck(spot) {
        return false;
    }
    if terrain.frozen() && terrain.height(spot) < terrain.water_line_at(spot) {
        return false;
    }
    let rise = |dx, dy| {
        let step = gc_fixed::FxVec2::from_ints(dx, dy);
        (terrain.height(spot + step) - terrain.height(spot - step)) as f32
            / (2.0 * HEIGHT_UNITS as f32)
    };
    // As steep as the ground is drawn as stone.
    rise(1, 0).hypot(rise(0, 1)) < 0.7
}

#[cfg(test)]
mod tests;
