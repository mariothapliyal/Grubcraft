//! What a building comes down as: its own beams, wall panels and stones
//! (`<Name> Piece N` in the pack, each modelled where it sat) dropped from
//! their places into a heap, on what is left standing of it
//! (`<Name> Breach`). A building with neither sinks (`siege.rs`).

use std::f32::consts::{FRAC_PI_2, TAU};

use gc_sim::BuildingId;
use glam::{Vec2, Vec3};

use crate::buildings::Table;
use crate::wall_kit::look_name;
use gc_assets::model::Models;

/// How fast a piece falls, in tiles a second each second: a little slower
/// than on Earth, for the weight of it.
const GRAVITY: f32 = 7.0;
/// The last piece lets go this long after the first.
const LETS_GO: f32 = 0.7;
/// Every piece has come to rest this long after the building gave way (from
/// thirty tiles up), and a wall's stump has settled between its neighbours'.
pub const AT_REST: f32 = 4.5;
/// Pieces a building breaks into at most.
const MOST_PIECES: usize = 40;

/// What a hall leaves standing of a shell all in one piece, in tiles.
const SHELL_LEFT: f32 = 1.2;
/// The same of a tower's shaft: men walk over where it stood.
const SHAFT_LEFT: f32 = 0.45;

/// One piece, in its building's own space (tiles, +z its front).
#[derive(Clone, Copy, Debug)]
struct Part {
    model: usize,
    centre: Vec3,
    half: Vec3,
}

/// What one type of building comes down as.
#[derive(Debug, Default)]
pub struct Wreck {
    /// What is left standing.
    stump: Option<Part>,
    parts: Vec<Part>,
}

/// A piece where it is now.
#[derive(Clone, Copy, Debug)]
pub struct Lying {
    pub model: usize,
    pub pos: Vec2,
    /// Height of its model's floor over the building's.
    pub lift: f32,
    /// The tip and way bytes of `SoldierInstance::flags`.
    pub tip: [u8; 2],
    /// Where it comes to lie, and how far it has come from the building's
    /// floor to the ground there, 0 to 1.
    pub on: Vec2,
    pub landed: f32,
}

/// By building type, what it comes down as, if the pack has it.
pub struct Wrecks(Vec<Option<Wreck>>);

impl Wrecks {
    pub fn new(table: &Table, models: &Models<'_>) -> Wrecks {
        let of = |name: &str| {
            // (The pack's name for it, as in `wall_kit.rs`.)
            let name = if name == "Stake Line" { "Stakes" } else { name };
            // (A name is cut as for two figures.)
            let ten = look_name(name, "Piece 10");
            let stem = ten.trim_end_matches("10");
            let wreck = Wreck {
                stump: (models.by_name(&look_name(name, "Breach"))).map(|m| part(models, m)),
                parts: (1..=MOST_PIECES)
                    .map_while(|n| models.by_name(&format!("{stem}{n}")))
                    .map(|model| part(models, model))
                    .collect(),
            };
            (wreck.stump.is_some() || wreck.breaks()).then_some(wreck)
        };
        Wrecks(
            (0..table.len())
                .map(|b| of(table.name(b as BuildingId)))
                .collect(),
        )
    }

    /// The wreck of the building type at `place` in the game's own table
    /// (see `Art::wreck`).
    pub fn at(&self, place: usize) -> Option<&Wreck> {
        self.0.get(place)?.as_ref()
    }
}

fn part(models: &Models<'_>, model: usize) -> Part {
    let (lo, hi) = (models.vertices_of(model).iter())
        .map(|v| Vec3::from(v.pos.map(f32::from)) / gc_assets::model::POSITION_SCALE)
        .fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
    Part {
        model,
        centre: (lo + hi) / 2.0,
        half: (hi - lo) / 2.0,
    }
}

impl Wreck {
    /// Whether it breaks into pieces (else it falls as it stood).
    pub fn breaks(&self) -> bool {
        !self.parts.is_empty()
    }

    /// Where everything is `age` seconds after the building gave way at
    /// `centre`, its front toward `front`: pieces thrown along `way` if it was
    /// knocked over, the heap `sunk` (0 to 1) into the ground at the end.
    #[allow(clippy::too_many_arguments)]
    pub fn lying(
        &self,
        centre: Vec2,
        front: Vec2,
        way: Option<Vec2>,
        age: f32,
        sunk: f32,
        in_a_row: f32,
        seed: u32,
    ) -> impl Iterator<Item = Lying> + '_ {
        let left = Vec2::new(front.y, -front.x);
        let on_map = move |x: f32, z: f32| left * x + front * z;
        let broadest = (self.parts.iter())
            .map(|p| p.half.x * p.half.z)
            .fold(0.0, f32::max);
        // A wall's stump is the torn ends of the runs beside it. With those
        // down as well it is only what sticks out of the ground.
        let low = in_a_row * (0.62 + 0.2 * crate::puppets::mix(seed, 0, 0, 9));
        let stump = self.stump.map(|p| Lying {
            model: p.model,
            pos: centre,
            lift: -2.0 * p.half.y * (low + (1.0 - low) * sunk),
            tip: [0, 0],
            on: centre,
            landed: 0.0,
        });
        let pieces = self.parts.iter().enumerate().map(move |(k, p)| {
            let r = |salt: u32| crate::puppets::mix(seed, k as u32, 0, salt);
            // The footing it stood on stays where it is.
            let footing = p.centre.y - p.half.y < 0.15 && p.half.x * p.half.z > 0.45 * broadest;
            if footing {
                // A hall's whole shell (a Hive's, all one piece) slumps to a
                // low ruin, and a tower's shaft to a stub, further askew.
                let (left, askew) = if p.half.x.min(p.half.z) > 1.1 {
                    (SHELL_LEFT, 0.02)
                } else {
                    (SHAFT_LEFT, 0.05)
                };
                let slumps = (p.centre.y + p.half.y - left).max(0.0);
                let t = (age - LETS_GO * r(5)).max(0.0);
                let down = (0.25 * GRAVITY * t * t).min(slumps);
                let lean = down * askew * (1.0 + r(3));
                return Lying {
                    model: p.model,
                    pos: centre,
                    lift: -down - (2.2 * p.half.y + 0.2) * sunk,
                    tip: [(lean * 255.0) as u8, (r(1) * 255.0) as u8],
                    on: centre,
                    landed: 0.0,
                };
            }
            // A panel or post standing on edge goes over flat, toward its
            // thin side; what lay flat already lands a little askew.
            let thin = p.half.x.min(p.half.z);
            let (turn, over) = if p.half.y > thin {
                let side = if p.half.x < p.half.z { 0.25 } else { 0.0 };
                let back = if r(1) < 0.5 { 0.5 } else { 0.0 };
                (side + back + (r(2) - 0.5) * 0.12, 0.8 + 0.18 * r(3))
            } else {
                (r(1), 0.04 + 0.2 * r(3))
            };
            let turn = (turn.rem_euclid(1.0) * 256.0) as u8;
            let u = Vec2::from_angle(f32::from(turn) / 255.0 * TAU);
            // (x is the sine and z the cosine of the turn from its front.)
            let u = Vec2::new(u.y, u.x);
            let tipped = |tip: u8| {
                let (s, c) = (f32::from(tip) / 255.0 * FRAC_PI_2).sin_cos();
                let along = p.centre.x * u.x + p.centre.z * u.y;
                let by = along * c + p.centre.y * s - along;
                Vec3::new(
                    p.centre.x + u.x * by,
                    p.centre.y * c - along * s,
                    p.centre.z + u.y * by,
                )
            };
            let (s, c) = (over * FRAC_PI_2).sin_cos();
            let reach = (p.half.x * u.x).abs() + (p.half.z * u.y).abs();
            let flat = p.half.y * c + reach * s;
            // On others already there, the more so in the middle.
            let from_middle = Vec2::new(p.centre.x, p.centre.z).length();
            let rest =
                (flat * 0.7 + r(4) * 0.45 / (1.0 + 0.4 * from_middle)).min(p.centre.y.max(flat));
            let time = (2.0 * (p.centre.y - rest).max(0.05) / GRAVITY).sqrt();
            let t = (age - LETS_GO * r(5)).max(0.0);
            let done = (t / time).min(1.0);
            let height = (p.centre.y - 0.5 * GRAVITY * t * t).max(rest);
            let height = if p.centre.y < rest {
                p.centre.y + (rest - p.centre.y) * done
            } else {
                height
            };
            let out = 0.10 + 0.35 * r(6);
            let thrown = way.unwrap_or(Vec2::ZERO) * p.centre.y * (0.45 + 0.4 * r(7));
            let away = |done: f32| {
                centre + on_map(p.centre.x, p.centre.z) * (1.0 + out * done) + thrown * done
            };
            let at = away(done);
            let tip = ((over * done * done.sqrt() * 255.0) as u8).min(254);
            let c = tipped(tip);
            Lying {
                model: p.model,
                pos: at - on_map(c.x, c.z),
                lift: height - c.y - (rest + flat + 0.3) * sunk,
                tip: [tip, turn],
                on: away(1.0),
                landed: done,
            }
        });
        stump.into_iter().chain(pieces)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A piece's centre over the building's floor.
    fn height(p: &Part, l: &Lying) -> f32 {
        let (s, c) = (f32::from(l.tip[0]) / 255.0 * FRAC_PI_2).sin_cos();
        let a = f32::from(l.tip[1]) / 255.0 * TAU;
        l.lift + p.centre.y * c - (p.centre.x * a.sin() + p.centre.z * a.cos()) * s
    }

    #[test]
    fn a_towers_shaft_comes_down_with_its_top() {
        let table = Table::new(&crate::data::load());
        let all = Wrecks::new(&table, &crate::models::load().unwrap());
        for name in ["Watchtower", "Horoku Tower"] {
            let Some(wreck) = all.at(table.named(name).into()).filter(|w| w.breaks()) else {
                continue;
            };
            let skip = usize::from(wreck.stump.is_some());
            let down = wreck.lying(Vec2::ZERO, Vec2::Y, None, 9.0, 0.0, 0.0, 7);
            for (p, l) in wreck.parts.iter().zip(down.skip(skip)) {
                let top = if l.tip[0] < 64 { p.half.y } else { 0.0 };
                assert!(height(p, &l) + top < 1.6, "{name}: {p:?} {l:?}");
            }
        }
    }

    #[test]
    fn a_building_starts_whole_and_ends_as_a_low_heap_about_its_place() {
        let table = Table::new(&crate::data::load());
        let all = Wrecks::new(&table, &crate::models::load().unwrap());
        // (A pack without the pieces lets it sink.)
        let Some(wreck) = all.at(table.named("Granary").into()) else {
            return;
        };
        assert!(wreck.breaks());
        let at = Vec2::new(50.0, 60.0);
        for l in wreck.lying(at, Vec2::Y, None, 0.0, 0.0, 0.0, 7) {
            assert_eq!((l.pos, l.tip[0]), (at, 0), "in its place at first");
            assert!(l.lift.abs() < 1e-3, "{l:?}");
        }
        let high = wreck.parts.iter().map(|p| p.centre.y).fold(0.0, f32::max);
        let skip = usize::from(wreck.stump.is_some());
        let down: Vec<_> = wreck
            .lying(at, Vec2::Y, None, 9.0, 0.0, 0.0, 7)
            .skip(skip)
            .collect();
        for (p, l) in wreck.parts.iter().zip(&down) {
            let y = height(p, l);
            assert!(
                y + p.half.y > 0.5 * SHELL_LEFT.min(p.half.y)
                    && y < (0.6 * high).max(p.half.y + 0.5),
                "{y} of {high}"
            );
        }
        // It rests: nothing moves once it is down.
        let later: Vec<_> = wreck
            .lying(at, Vec2::Y, None, 20.0, 0.0, 0.0, 7)
            .skip(skip)
            .collect();
        for (a, b) in down.iter().zip(&later) {
            assert_eq!((a.pos, a.lift, a.tip), (b.pos, b.lift, b.tip));
        }
    }
}
