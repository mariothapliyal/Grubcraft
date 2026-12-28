//! Reading the rivers (docs/39-water-engine.md, "What the player sees"):
//! every river's name, the gauge of the worst river the viewer can see
//! for the top bar, and the river watch, which tells the viewer when
//! water they can see is rising and when its crest will reach a ford.
//!
//! All of it is read from the simulation's rivers
//! ([`gc_sim::rivers::Rivers::reading`]); none of it changes the match.

use std::cmp::Ordering;
use std::time::{Duration, Instant};

use gc_render::{Renderer, WaterTile};
use gc_sim::flood::FLOOD_RISE;
use gc_sim::rivers::{Band, Gauge, Reading, Rivers};

/// The first halves and second halves river names are made of.
const HEADS: [&str; 24] = [
    "Brack", "Mir", "Cold", "Ash", "Grey", "Wil", "Thorn", "Fen", "Black", "Sedge", "Rush", "Stag",
    "Marrow", "Crow", "Hollow", "Bitter", "Long", "Pike", "Elder", "Rook", "Sorrow", "Iron",
    "Bram", "Wend",
];
const TAILS: [&str; 12] = [
    "water", "row", "burn", "brook", "wash", "run", "mere", "rill", "beck", "flow", "wend",
    "stream",
];

/// The name of river `river` of rivers laid out as `seed` says (see
/// `layout_seed`): "the Brackwater".
/// The rivers of one map never share a name.
pub fn name(seed: u64, river: usize) -> String {
    let (h, t) = name_parts(seed, river);
    format!("the {}{}", HEADS[h], TAILS[t])
}

/// Which head and tail river `river` is named from: a pick from the seed
/// for the first, and each one after takes the next head and a tail
/// stepped by a number with no factor in common with the tails, so no two
/// rivers of a map (there are never 24) share either half.
fn name_parts(seed: u64, river: usize) -> (usize, usize) {
    let mix = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 16;
    let (h0, t0) = (
        (mix % HEADS.len() as u64) as usize,
        ((mix >> 8) % TAILS.len() as u64) as usize,
    );
    ((h0 + river) % HEADS.len(), (t0 + river * 5) % TAILS.len())
}

/// The gauge, in a few words: "in flood".
pub fn gauge_word(gauge: Gauge) -> &'static str {
    match gauge {
        Gauge::Low | Gauge::Normal => "",
        Gauge::Up => "up",
        Gauge::InFlood => "in flood",
        Gauge::Bursting => "bursting its banks",
    }
}

/// A number for the shape of a map's rivers, the same in every match on
/// that map: what the rivers' names are drawn from.
fn layout_seed(rivers: &Rivers) -> u64 {
    (0..rivers.stretches()).fold(rivers.stretches() as u64, |h, s| {
        let (x, y) = rivers.reading(s, 0).at;
        (h ^ ((x as u64) << 20) ^ (y as u64)).wrapping_mul(0x9E37_79B9_7F4A_7C15)
    })
}

/// The name of river `river` of `rivers`.
pub fn name_of(rivers: &Rivers, river: usize) -> String {
    name(layout_seed(rivers), river)
}

/// What the viewer has been told of the rivers, and how they stood a
/// second ago.
#[derive(Default)]
pub struct RiverWatch {
    /// The rivers' layout the names below were made for.
    made_for: Option<u64>,
    names: Vec<String>,
    /// Each stretch's reading when last looked at, and whether its water
    /// was rising (`Greater`), falling (`Less`) or holding then.
    last: Vec<(Reading, Ordering)>,
    /// Per river: whether the crest now coming down it has been told, and
    /// whether one is still coming (room for each look).
    told: Vec<bool>,
    coming: Vec<bool>,
    /// The top bar's words, as of the last look.
    chip: Option<String>,
}

impl RiverWatch {
    /// The name of river `river` (empty before the first look).
    pub fn name(&self, river: u16) -> &str {
        self.names
            .get(usize::from(river))
            .map_or("", String::as_str)
    }

    /// Forget what was seen and told, for a new match (the names stay
    /// with the map).
    pub fn reset(&mut self) {
        self.last.clear();
        self.told.clear();
        self.chip = None;
    }

    /// Look at the rivers once a second (`sees` says whether the viewer
    /// sees a tile). Returns what the river watch tells the viewer, if
    /// anything: "The Brackwater is rising upriver: its crest reaches a
    /// ford in about 40 s". The map-wide flood, which shuts every ford at
    /// once, is told on its own, so it is not read here. `dry` is a dry
    /// summer, whose low water is told on its own too.
    pub fn look(
        &mut self,
        rivers: &Rivers,
        dry: bool,
        sees: impl Fn((i32, i32)) -> bool,
    ) -> Option<String> {
        let count = rivers.stretches();
        if self.last.len() != count {
            let seed = layout_seed(rivers);
            if self.made_for != Some(seed) {
                self.made_for = Some(seed);
                self.names = (0..rivers.river_count()).map(|r| name(seed, r)).collect();
            }
            self.last = (0..count)
                .map(|s| (rivers.reading(s, 0), Ordering::Equal))
                .collect();
            self.told = vec![false; rivers.river_count()];
        }
        self.coming.clear();
        self.coming.resize(self.told.len(), false);
        for (s, (last, trend)) in self.last.iter_mut().enumerate() {
            let now = rivers.reading(s, 0);
            *trend = now.rise.cmp(&last.rise);
            *last = now;
            if now.coming.is_some_and(|c| c.crest >= FLOOD_RISE) {
                self.coming[usize::from(now.river)] = true;
            }
        }
        self.chip = self.chip_now(&sees).or_else(|| self.dammed(dry, &sees));
        // A crest no stretch still waits for has gone by: the next one is
        // news again.
        for (told, &c) in self.told.iter_mut().zip(&self.coming) {
            *told &= c;
        }
        // Water the viewer sees rising in flood, with a crest still to come
        // down on a ford below it.
        for (s, &(here, trend)) in self.last.iter().enumerate() {
            let river = usize::from(here.river);
            if self.told[river]
                || here.rise < FLOOD_RISE
                || trend != Ordering::Greater
                || !sees(here.at)
            {
                continue;
            }
            let mut below = rivers.below(s);
            let mut soonest = None;
            while let Some(b) = below {
                let c = self.last[b].0.coming;
                if let Some(c) = c.filter(|c| rivers.has_ford(b) && c.crest >= FLOOD_RISE) {
                    soonest = Some(c);
                    break;
                }
                below = rivers.below(b);
            }
            let Some(c) = soonest else {
                continue;
            };
            self.told[river] = true;
            let big = match Band::of(c.crest) {
                Band::Catastrophic => "a catastrophic flood, ",
                Band::Major => "a major flood, ",
                _ => "",
            };
            return Some(format!(
                "{} is rising upriver: {big}its crest reaches a ford in about {} s",
                capitalised(&self.names[river]),
                c.seconds
            ));
        }
        None
    }

    /// The worst river the viewer saw at the last look, for the top bar,
    /// if any is up or higher: "the Brackwater in flood, rising"; else one
    /// a dam has left low. (A dry summer's low water is told map-wide, with
    /// what it opens.)
    pub fn chip(&self) -> Option<&str> {
        self.chip.as_deref()
    }

    /// A river the viewer saw running low below a dam.
    fn dammed(&self, dry: bool, sees: &impl Fn((i32, i32)) -> bool) -> Option<String> {
        if dry {
            return None;
        }
        (self.last.iter())
            .map(|(r, _)| r)
            .find(|r| Gauge::of(r.rise, r.low) == Gauge::Low && sees(r.at))
            .map(|r| format!("{} low: dammed upstream", self.name(r.river)))
    }

    fn chip_now(&self, sees: impl Fn((i32, i32)) -> bool) -> Option<String> {
        let (gauge, trend, river) = (self.last.iter().enumerate())
            .filter(|(_, (r, _))| sees(r.at))
            .map(|(s, &(r, trend))| {
                (
                    Gauge::of(r.rise, 0),
                    r.rise,
                    core::cmp::Reverse(s),
                    trend,
                    r.river,
                )
            })
            .max_by_key(|&(g, rise, s, _, _)| (g, rise, s))
            .map(|(g, _, _, trend, river)| (g, trend, river))?;
        if gauge <= Gauge::Normal {
            return None;
        }
        let way = match trend {
            Ordering::Greater => ", rising",
            Ordering::Less => ", falling",
            Ordering::Equal => "",
        };
        Some(format!("{} {}{way}", self.name(river), gauge_word(gauge)))
    }
}

/// How often the drawn water is brought up to date.
const DRAW_EVERY: Duration = Duration::from_millis(100);
/// How much thicker the drawn ice grows (or thinner, or a hole freezes
/// over) each of those times, of 255: about three seconds for all of it.
const ICE_STEP: u8 = 8;

/// The rivers' water as the rules have it, for the renderer: how far each
/// tile's stands over the map's water line ([`Renderer::set_river_water`])
/// or under it ([`Renderer::set_river_low`]), and the thick ice on it with
/// the holes broken in that ([`Renderer::set_water_tiles`]).
#[derive(Default)]
pub struct RiverPicture {
    /// The map's side and stretches the tiles below were found for.
    made_for: Option<(u32, usize)>,
    /// The river tiles, as `(x, y)`.
    tiles: Vec<(i32, i32)>,
    /// What the renderer was last given, a tile's half height units over
    /// the line and under it, and room for the next.
    levels: [Vec<u8>; 2],
    next: [Vec<u8>; 2],
    /// Whether `next[k]` holds non-zero data from a prior swap and must be
    /// zeroed before being written to again.
    next_dirty: [bool; 2],
    ice: Vec<WaterTile>,
    /// Whether any of the water drawn stands over the line, or under it.
    moved: [bool; 2],
    /// Whether the renderer draws a low river low (the old water does not).
    low_drawn: bool,
    /// When it was last brought up to date.
    last: Option<Instant>,
}

/// Which parts of a [`RiverPicture`] changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Changed {
    up: bool,
    low: bool,
    ice: bool,
}

impl RiverPicture {
    /// Forget the map, for a new one (whose water starts at the line, open).
    pub fn reset(&mut self) {
        *self = RiverPicture::default();
    }

    /// Draw the rivers' water as `world` has it, on a map `side` tiles
    /// across, with the holes in the ice on tiles `seen`. Call it every
    /// frame; it looks a few times a second and redraws only what changed.
    pub fn update(
        &mut self,
        now: Instant,
        renderer: &mut Renderer,
        world: &gc_sim::World,
        side: u32,
        seen: impl Fn((i32, i32)) -> bool,
    ) {
        let early = |t| now.duration_since(t) < DRAW_EVERY;
        if self.last.is_some_and(early) {
            return;
        }
        self.last = Some(now);
        let changed = self.look(world, side, seen);
        let [up, low] = &self.levels;
        if changed.up {
            renderer.set_river_water(self.moved[0].then_some(up.as_slice()));
        }
        if changed.low {
            renderer.set_river_low(self.moved[1].then_some(low.as_slice()));
        }
        // (One water draws both; the old one stays at its line.)
        self.low_drawn = renderer.draws_channels();
        if changed.ice {
            let ice = Some(self.ice.as_slice());
            renderer.set_water_tiles(ice.filter(|v| v.iter().any(|t| t.ice > 0)));
        }
    }

    /// Bring it up to date with `world`.
    fn look(
        &mut self,
        world: &gc_sim::World,
        side: u32,
        seen: impl Fn((i32, i32)) -> bool,
    ) -> Changed {
        let rivers = world.flood().rivers();
        let n = side as i32;
        // (A match joined or opened in a hard winter starts frozen.)
        let mut ice_step = ICE_STEP;
        if self.made_for != Some((side, rivers.stretches())) {
            ice_step = u8::MAX;
            self.made_for = Some((side, rivers.stretches()));
            self.tiles = (0..n * n)
                .map(|i| (i % n, i / n))
                .filter(|&(x, y)| rivers.stretch_at(x, y).is_some())
                .collect();
            let flat = vec![0; (n * n) as usize];
            self.levels = [flat.clone(), flat.clone()];
            self.next = [flat.clone(), flat];
            self.next_dirty = [false; 2];
            self.moved = [false; 2];
            self.ice = vec![WaterTile::default(); (n * n) as usize];
        }
        let terrain = world.terrain();
        let changed = if !terrain.rivers_moved() {
            if self.moved == [false; 2] {
                [false; 2]
            } else {
                [0, 1].map(|k| {
                    if self.moved[k] {
                        self.levels[k].fill(0);
                        self.moved[k] = false;
                        true
                    } else {
                        false
                    }
                })
            }
        } else {
            let now_moved = self.look_at_levels(terrain, n);
            [0, 1].map(|k| match (self.moved[k], now_moved[k]) {
                (false, false) => false,
                (true, false) => {
                    self.levels[k].fill(0);
                    self.moved[k] = false;
                    true
                }
                (was_moved, true) => {
                    std::mem::swap(&mut self.next[k], &mut self.levels[k]);
                    self.next_dirty[k] = was_moved;
                    self.moved[k] = true;
                    !was_moved || self.next[k] != self.levels[k]
                }
            })
        };
        Changed {
            up: changed[0],
            low: changed[1],
            ice: self.look_at_ice(world.flood(), n, ice_step, seen),
        }
    }

    /// It as a renderer that draws all of it is given it.
    #[cfg(test)]
    pub(crate) fn of(world: &gc_sim::World, side: u32) -> RiverPicture {
        let mut picture = RiverPicture {
            low_drawn: true,
            ..RiverPicture::default()
        };
        picture.look(world, side, |_| true);
        picture
    }

    /// Whether a river is drawn below its line anywhere.
    pub fn runs_low(&self) -> bool {
        self.low_drawn && self.moved[1]
    }

    /// How far the river at `p` is drawn over its line and under it, tiles,
    /// eased between tile centres as the renderer does.
    pub fn drawn_at(&self, p: glam::Vec2) -> [f32; 2] {
        let on = [self.moved[0], self.runs_low()];
        let n = self.made_for.map_or(0, |(side, _)| side as i32);
        if n == 0 || on == [false; 2] {
            return [0.0; 2];
        }
        let from = p - 0.5;
        let (tile, f) = (from.floor().as_ivec2(), from - from.floor());
        let ease = |v: &[u8]| {
            let at = |x: i32, y: i32| {
                let (x, y) = ((tile.x + x).clamp(0, n - 1), (tile.y + y).clamp(0, n - 1));
                f32::from(v[(y * n + x) as usize]) / 128.0
            };
            let row = |y| at(0, y) + (at(1, y) - at(0, y)) * f.x;
            row(0) + (row(1) - row(0)) * f.y
        };
        [0, 1].map(|k| if on[k] { ease(&self.levels[k]) } else { 0.0 })
    }

    /// How the water stands now, into `next`: on the river's tiles, and as
    /// high on the bank beside them, so that it meets its banks at its own
    /// height. Returns which channels (`[up, low]`) have any non-zero level.
    fn look_at_levels(&mut self, terrain: &gc_sim::terrain::Terrain, n: i32) -> [bool; 2] {
        let mut now_moved = [false; 2];
        for &(x, y) in &self.tiles {
            let level = terrain.river_level(gc_fixed::FxVec2::from_ints(x, y));
            let byte = (level.unsigned_abs() / 2).min(255) as u8;
            if byte == 0 {
                continue;
            }
            let k = usize::from(level < 0);
            if !now_moved[k] {
                if self.next_dirty[k] {
                    self.next[k].fill(0);
                    self.next_dirty[k] = false;
                }
                now_moved[k] = true;
            }
            let to = &mut self.next[k];
            for (bx, by) in (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (x + dx, y + dy))) {
                if (0..n).contains(&bx) && (0..n).contains(&by) {
                    let cell = &mut to[(by * n + bx) as usize];
                    *cell = (*cell).max(byte);
                }
            }
        }
        now_moved
    }

    /// Let the ice drawn grow or melt by `step` towards what bears troops
    /// now, and its holes open and freeze over; whether any did.
    fn look_at_ice(
        &mut self,
        flood: &gc_sim::flood::Flood,
        n: i32,
        step: u8,
        seen: impl Fn((i32, i32)) -> bool,
    ) -> bool {
        let ice = flood.ice();
        let mut changed = false;
        // (The fords between freeze too, long before.)
        for (x, y) in ice.tiles().chain(flood.fords()) {
            let tile = &mut self.ice[(y * n + x) as usize];
            let was = *tile;
            tile.ice = if ice.thick() {
                was.ice.saturating_add(step)
            } else {
                was.ice.saturating_sub(step)
            };
            tile.hole = if ice.broken(x, y) && (was.hole > 0 || seen((x, y))) {
                255
            } else {
                was.hole.saturating_sub(step)
            };
            changed |= *tile != was;
        }
        changed
    }
}

/// `s` with its first letter in capitals: "The Brackwater".
pub fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::stress::arena::{self, squall};
    use gc_sim::sky::{Spell, Weather, WeatherKind};

    const MINUTE: u32 = 60 * gc_sim::TICKS_PER_SECOND;
    /// A year of [`hard_winter`], ticks: its rivers are thick with ice
    /// before it ends.
    pub(crate) const WINTER: u32 = 12 * MINUTE;

    pub(crate) fn hard_winter() -> gc_sim::Sky<'static> {
        const SNOW: Weather = Weather {
            kind: WeatherKind::Snow,
            strength: 255,
            cloud: 255,
            wind: (0, 0),
        };
        const HARD: [Spell; 3] = [
            Spell {
                at: 0,
                weather: Weather::FAIR,
            },
            Spell {
                at: 9 * MINUTE,
                weather: SNOW,
            },
            Spell {
                at: WINTER,
                weather: Weather::FAIR,
            },
        ];
        gc_sim::Sky {
            spells: &HARD,
            year_ticks: WINTER,
            ..gc_sim::Sky::STILL
        }
    }

    #[test]
    fn rivers_of_a_map_have_names_of_their_own() {
        for seed in [0, 1, 7, 0x570a, u64::MAX] {
            let names: Vec<String> = (0..12).map(|r| name(seed, r)).collect();
            for (i, a) in names.iter().enumerate() {
                assert!(a.starts_with("the "), "{a}");
                assert!(names[..i].iter().all(|b| b != a), "{names:?}");
            }
        }
        assert_eq!(name(5, 2), name(5, 2));
    }

    /// The renderer reads a flow byte without the simulation's crate, so its
    /// copy of the decode (`gc_render::flow_vector`, which the water's ripples
    /// run along) must agree with `gc_sim::Flow`: the same way, the same
    /// speed, and no motion at all in still water.
    #[test]
    fn the_renderers_flow_decode_matches_the_simulations() {
        for byte in 0..=u8::MAX {
            let [x, z] = gc_render::flow_vector(byte);
            match gc_sim::terrain::Flow::of(byte) {
                None => assert_eq!((x, z), (0.0, 0.0), "byte {byte:#x}"),
                Some((way, speed)) => {
                    let unit = way.to_vec();
                    let speed =
                        f32::from(gc_sim::terrain::DRIFT_PERCENT[usize::from(speed)]) / 100.0;
                    let want = (
                        unit.x.raw() as f32 / 65536.0 * speed,
                        unit.y.raw() as f32 / 65536.0 * speed,
                    );
                    assert!(
                        (x - want.0).abs() < 0.01,
                        "byte {byte:#x}: {x} against {}",
                        want.0
                    );
                    assert!(
                        (z - want.1).abs() < 0.01,
                        "byte {byte:#x}: {z} against {}",
                        want.1
                    );
                }
            }
        }
    }

    /// A 128-tile map with one river running east off it along rows
    /// 60 to 67, a ford at columns 100 to 103, and a storm ten seconds in.
    fn river_world(seed: u64, sky: gc_sim::Sky<'_>) -> gc_sim::World {
        const MAP: i32 = 128;
        const WATER: u16 = 256;
        let river = |y: i32| (60..68).contains(&y);
        let ford = |x: i32| (100..104).contains(&x);
        let heights: Vec<u16> = (0..MAP * MAP)
            .map(|i| match (i % MAP, i / MAP) {
                (x, y) if river(y) && ford(x) => WATER - 40,
                (_, y) if river(y) => 20,
                _ => 600,
            })
            .collect();
        let side = MAP * gc_sim::nav::CELLS_PER_TILE;
        let nav: Vec<u8> = (0..side * side)
            .map(|c| {
                let (x, y) = (
                    c % side / gc_sim::nav::CELLS_PER_TILE,
                    c / side / gc_sim::nav::CELLS_PER_TILE,
                );
                match () {
                    _ if river(y) && ford(x) => 3,
                    _ if river(y) => gc_sim::nav::BLOCKED,
                    _ => 1,
                }
            })
            .collect();
        let flow: Vec<u8> = (0..MAP * MAP)
            .map(|i| {
                if river(i / MAP) {
                    gc_sim::Flow::byte(gc_fixed::Angle(0), 2)
                } else {
                    0
                }
            })
            .collect();
        gc_sim::World::new(&gc_sim::MatchSetup {
            seed,
            capacities: gc_sim::Capacities::default(),
            units: &gc_sim::scenario::DRILL_UNITS,
            map_tiles: MAP as u32,
            nav: &nav,
            teams: &[],
            ground: gc_sim::Ground {
                heights: &heights,
                water_level: WATER,
                cover: &[],
                growth: &[],
                footing: &[],
                flow: &flow,
                water_levels: &[],
            },
            champions: false,
            sky,
            generals: false,
        })
    }

    #[test]
    fn the_river_watch_tells_a_crest_coming_once_and_the_chip_reads_the_river() {
        // A seed whose storm sends a front that shuts the ford.
        let floods =
            |w: &gc_sim::World| w.flood().rivers().fronts().any(|f| f.band() >= Band::Flood);
        let seed = (0..4000)
            .find(|&seed| {
                let mut w = river_world(seed, squall());
                (0..11 * gc_sim::TICKS_PER_SECOND).for_each(|_| {
                    w.tick(&[]);
                });
                floods(&w)
            })
            .expect("a flood");
        let mut w = river_world(seed, squall());
        let mut watch = RiverWatch::default();
        let (mut told, mut chips) = (Vec::new(), Vec::new());
        while w.tick_count() < 90 * gc_sim::TICKS_PER_SECOND {
            w.tick(&[]);
            if !w.tick_count().is_multiple_of(gc_sim::TICKS_PER_SECOND) {
                continue;
            }
            let rivers = w.flood().rivers();
            told.extend(watch.look(rivers, false, |_| true));
            chips.extend(watch.chip().map(str::to_owned));
        }
        let river = watch.name(0).to_owned();
        let name = capitalised(&river);
        let [news] = told.as_slice() else {
            panic!("{told:?}");
        };
        assert!(
            news.starts_with(&format!("{name} is rising upriver: ")),
            "{news}"
        );
        assert!(
            news.contains("its crest reaches a ford in about "),
            "{news}"
        );
        assert!(
            chips.iter().any(|c| c.ends_with("in flood, rising")),
            "{chips:?}"
        );
        assert!(chips.iter().any(|c| c.ends_with(", falling")), "{chips:?}");
        assert!(chips.iter().all(|c| c.starts_with(&river)), "{chips:?}");
        // Nobody sees the river: nothing is told.
        let mut w = river_world(seed, squall());
        let mut blind = RiverWatch::default();
        while w.tick_count() < 90 * gc_sim::TICKS_PER_SECOND {
            w.tick(&[]);
            if w.tick_count().is_multiple_of(gc_sim::TICKS_PER_SECOND) {
                let rivers = w.flood().rivers();
                assert_eq!(blind.look(rivers, false, |_| false), None);
                assert_eq!(blind.chip(), None);
            }
        }
    }

    /// A dam's low water and its reservoir go to the renderer, a byte a
    /// tile, and the spillway takes both away.
    #[test]
    fn low_water_below_a_dam_is_drawn_low() {
        const TILES: u32 = 144;
        let real = crate::headless::Real::load();
        let mut land = arena::Arena::new(TILES);
        land.shelving_river(60..66, 0..TILES as i32, 3);
        land.flowing(arena::SOUTH);
        let mut w = land.world(&real, 7, 1_000);
        arena::put_up(&mut w, 0, &[(real.building("Castle Keep"), (20, 8), 0)]);
        let mut picture = RiverPicture::default();
        let all = |_| true;
        assert_eq!(picture.look(&w, TILES, all), Changed::default());
        arena::raise_dam(&real, &mut w, 55..=70, 26, (52, 27)).expect("full");
        let changed = picture.look(&w, TILES, all);
        assert!(changed.up && changed.low && !changed.ice, "{changed:?}");
        let at = |v: &[u8], x: usize, y: usize| v[y * TILES as usize + x];
        let [up, low] = &picture.levels;
        // (Half height units: seven eighths of `DAM_LOW`, a stretch down.)
        assert_eq!((at(low, 63, 40), at(up, 63, 40)), (84, 0), "below");
        assert_eq!(at(low, 63, 10), 0, "above");
        assert!(at(up, 63, 20) > 0, "the reservoir");
        assert_eq!(at(low, 40, 40), 0, "land");
        assert_eq!(picture.look(&w, TILES, all), Changed::default(), "once");
    }

    /// Thick ice grows over the deep river and its ford, and is gone after
    /// the thaw.
    #[test]
    fn thick_ice_is_drawn_till_the_thaw() {
        let mut w = river_world(3, hard_winter());
        let mut picture = RiverPicture::default();
        assert!(!picture.look(&w, 128, |_| true).ice);
        while !w.flood().ice().thick() {
            assert!(w.tick_count() < WINTER, "never froze");
            w.tick(&[]);
        }
        let mut looks = 0;
        while picture.look(&w, 128, |_| true).ice {
            looks += 1;
        }
        assert_eq!(looks, 32, "grown by degrees");
        let mut joined = RiverPicture::default();
        joined.look(&w, 128, |_| true);
        assert!(joined.ice == picture.ice, "frozen at once for who joins");
        let at = |p: &RiverPicture, x: usize, y: usize| p.ice[y * 128 + x];
        assert_eq!(at(&picture, 50, 64), WaterTile { ice: 255, hole: 0 });
        assert_eq!(at(&picture, 101, 64).ice, 255, "the ford");
        assert_eq!(at(&picture, 50, 40), WaterTile::default(), "land");
        while w.flood().ice().thick() {
            w.tick(&[]);
        }
        while picture.look(&w, 128, |_| true).ice {}
        assert!(picture.ice.iter().all(|t| *t == WaterTile::default()));
    }

    #[test]
    fn a_name_starts_with_a_capital_at_the_start_of_a_line() {
        assert_eq!(capitalised("the Brackwater"), "The Brackwater");
        assert_eq!(capitalised(""), "");
    }

    #[test]
    fn flat_rivers_early_out_and_flood_to_flat_clears_once() {
        let mut w = river_world(3, gc_sim::Sky::STILL);
        let mut picture = RiverPicture::default();
        let all = |_| true;
        assert!(!w.terrain().rivers_moved());
        assert_eq!(picture.look(&w, 128, all), Changed::default());
        assert_eq!(picture.moved, [false, false]);

        // Sentinel in `next` must stay untouched while rivers remain flat.
        picture.next[0][0] = 77;
        picture.next[1][0] = 88;
        picture.next_dirty = [true, true];
        assert_eq!(picture.look(&w, 128, all), Changed::default());
        assert_eq!(picture.next[0][0], 77);
        assert_eq!(picture.next[1][0], 88);

        // Simulate a prior flood on channel 0 only, then look at a flat world:
        // only channel 0 clears and reports changed once, leaving channel 1 untouched.
        picture.levels[0][10] = 42;
        picture.moved = [true, false];
        let changed = picture.look(&w, 128, all);
        assert!(changed.up && !changed.low && !changed.ice, "{changed:?}");
        assert_eq!(picture.moved, [false, false]);
        assert!(picture.levels[0].iter().all(|&b| b == 0));
        assert_eq!(picture.next[1][0], 88);
        assert_eq!(picture.look(&w, 128, all), Changed::default());

        // Now send an actual flood wave (channel 0 rises, channel 1 stays flat)
        // and verify `next_dirty[0]` is properly zeroed before writing and
        // `next[1]` stays untouched.
        let seed = (0..4000)
            .find(|&s| {
                let mut test_w = river_world(s, squall());
                (0..11 * gc_sim::TICKS_PER_SECOND).for_each(|_| {
                    test_w.tick(&[]);
                });
                test_w.terrain().rivers_moved()
            })
            .expect("a flood");
        let mut stormy = river_world(seed, squall());
        (0..11 * gc_sim::TICKS_PER_SECOND).for_each(|_| {
            stormy.tick(&[]);
        });
        assert!(stormy.terrain().rivers_moved());
        let changed = picture.look(&stormy, 128, all);
        assert!(changed.up && !changed.low, "{changed:?}");
        assert!(picture.moved[0] && !picture.moved[1]);
        assert_eq!(picture.levels[0][0], 0, "stale sentinel must be cleared");
        assert_eq!(picture.next[1][0], 88, "flat channel stays untouched");

        // Transition back to a flat world: clears channel 0 once, then stays flat.
        w.tick(&[]);
        assert!(!w.terrain().rivers_moved());
        let changed = picture.look(&w, 128, all);
        assert!(changed.up && !changed.low, "{changed:?}");
        assert_eq!(picture.moved, [false, false]);
        assert!(picture.levels[0].iter().all(|&b| b == 0));
        assert_eq!(picture.look(&w, 128, all), Changed::default());
    }
}
