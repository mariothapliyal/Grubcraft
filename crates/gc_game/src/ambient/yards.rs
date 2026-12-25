//! What stands about the yards of a base (docs/33-faction-lands.md, "What
//! stands on it"): hay and hurdles by the Clans' farms and torches round
//! their drill yards, glowcaps on the Brood's flesh, headstones over the
//! Concord's graves, and crystals grown out of the Choir's ground. And a few
//! along the edge of each land, which come up as it creeps out and go as it
//! withers.
//!
//! All of it is chosen by a hash of the building or the tile, so a base looks
//! the same each time you look at it. Picture only: soldiers walk through it,
//! as through all ambient things, so it stands close to walls and is small.

use gc_render::{LAND_BROOD, LAND_CHOIR, LAND_CLANS, LAND_CONCORD};
use gc_sim::structures::Role;
use glam::{Vec2, Vec3};

use super::bases::hash;
use crate::fields::Field;
use crate::props::Prop;
use crate::scenery::{Extra, Model, turn_of};
use crate::siege::Look;

/// The first of the hash salts used here.
const SALT: u32 = 140;
/// The most the ground may differ under a thing, from its middle to half a
/// tile off, in tiles.
const LEVEL: f32 = 0.22;
/// How near anything may come to a building's walls, in tiles.
pub const CLEAR: f32 = 0.35;
/// Of a hundred tiles at a land's edge, how many have something on them.
const EDGE_SHARE: f32 = 0.07;
/// The edge is where this much of a tile is covered.
const EDGE: (f32, f32) = (0.35, 0.9);

/// How far a slab is tipped to stand on end, nearly upright, as `Extra::lean`,
/// and the way, as `Extra::fall`: over its side, which is its long way.
const UPRIGHT: u8 = 236;
const OVER_ITS_SIDE: u8 = 64;

/// And everything else, by a hair: `plant_growth` in plants.wgsl clears the
/// wild plants off the land, and tells by this what is planted there.
const PLANTED: u8 = 1;

/// How far an old hurdle leans.
const SAGGING: u8 = 45;

/// Something to stand on the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Thing {
    Scenery(Model),
    /// A rough headstone: a slab of rock on end.
    Headstone,
    /// A heap of bones, by how many lie under it.
    Grave(u16),
    /// A torch on its stand.
    Torch,
    /// A crystal (one of three), on end.
    Shard(u8),
}

/// A thing and where it stands.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub thing: Thing,
    pub at: Vec2,
    /// The way it faces.
    pub facing: Vec2,
    pub scale: f32,
}

/// Half a hurdle's length at scale 1, in tiles.
const HURDLE: f32 = 1.06;

impl Placed {
    /// It where it stands clear of the fields' crops: as it is, or out on the
    /// grass way beside the field it would be in, a hurdle along the way.
    /// Nothing if there is no room there. `field` gives the field with a crop
    /// at a place.
    pub fn off_the_crops(mut self, field: impl Fn(Vec2) -> Option<Field>) -> Option<Placed> {
        if let Some(f) = field(self.at) {
            self.at += f.out * f.inside;
            self.facing = f.out;
        }
        self.ends()
            .iter()
            .all(|&p| field(p).is_none())
            .then_some(self)
    }

    /// Whether it and `other` would stand in each other.
    pub fn crosses(&self, other: &Placed) -> bool {
        let near = |a: &Placed, b: &Placed| {
            let [from, _, to] = a.ends();
            let along = to - from;
            let t = (b.at - from).dot(along) / along.length_squared().max(1e-6);
            b.at.distance(from + along * t.clamp(0.0, 1.0)) < 0.5
        };
        // (Two hurdles by both their ends as well.)
        let hurdle = |p: &Placed| matches!(p.thing, Thing::Scenery(Model::WattleFence));
        match (hurdle(self), hurdle(other)) {
            (false, false) => false,
            (true, false) => near(self, other),
            (false, true) => near(other, self),
            (true, true) => self.at.distance(other.at) < HURDLE * (self.scale + other.scale),
        }
    }

    /// Its middle, between its two ends: the same place but for a hurdle.
    fn ends(&self) -> [Vec2; 3] {
        let half = match self.thing {
            Thing::Scenery(Model::WattleFence) => self.facing.perp() * HURDLE * self.scale,
            _ => Vec2::ZERO,
        };
        [self.at - half, self.at, self.at + half]
    }

    /// It as scenery on ground `y` high, if it is any.
    pub fn extra(&self, y: f32) -> Option<Extra> {
        let (model, lean, fall, facing) = match self.thing {
            Thing::Scenery(Model::WattleFence) => (Model::WattleFence, SAGGING, 0, self.facing),
            Thing::Scenery(model) => (model, PLANTED, 0, self.facing),
            // (Tipped over its side, its flat face looks the way its side did.)
            Thing::Headstone => (Model::Slab, UPRIGHT, OVER_ITS_SIDE, self.facing.perp()),
            _ => return None,
        };
        let turn = turn_of(facing);
        Some(Extra {
            model,
            at: Vec3::new(self.at.x, y, self.at.y),
            turn,
            scale: self.scale,
            // Darker wicker than the trodden earth it stands on.
            tint: if model == Model::WattleFence {
                [150; 3]
            } else {
                [128; 3]
            },
            phase: turn,
            lean,
            fall,
        })
    }

    /// It as one of the realistic look's props.
    pub fn prop(&self) -> Prop {
        // A crystal chip lies across its facing, centred: on end it stands
        // half its length up, a little sunk and a little askew, the end that
        // comes to a point (the second chip's other one) on top.
        let (pitch, lift) = match self.thing {
            Thing::Shard(k) => (
                if k == 1 { -1.25 } else { 1.25 },
                crate::props::CHIP_LENGTH * self.scale * 0.28,
            ),
            _ => (0.0, 0.0),
        };
        Prop {
            facing: self.facing,
            scale: self.scale,
            pitch,
            sideways: true,
            lift,
            still: true,
            ..Prop::at(self.at)
        }
    }
}

/// A place in a building's yard: `along` its front (from -1 at one corner to 1
/// at the other) and `out` tiles from the wall there; behind it if `back`.
#[derive(Clone, Copy)]
struct Spot {
    along: f32,
    out: f32,
    back: bool,
}

fn front(along: f32, out: f32) -> Spot {
    Spot {
        along,
        out,
        back: false,
    }
}

fn back(along: f32, out: f32) -> Spot {
    Spot {
        along,
        out,
        back: true,
    }
}

/// What stands in the yard of a building of `role` on land of `kind`: each
/// thing, its scale and its place.
fn kept(kind: u8, role: Role) -> Vec<(Thing, f32, Spot)> {
    use Model::{BoneRibs, Glowcap, Haystack, WattleFence};
    use Thing::{Grave, Headstone, Scenery, Shard, Torch};
    let hall = matches!(role, Role::Main | Role::Outpost | Role::Heroes);
    match (kind, role) {
        (LAND_CLANS, _) if hall => vec![
            (Torch, 1.0, front(-0.55, 1.2)),
            (Torch, 1.0, front(0.55, 1.2)),
            (Torch, 1.0, front(-0.55, 3.4)),
            (Torch, 1.0, front(0.55, 3.4)),
        ],
        (LAND_CLANS, Role::Economy) => vec![
            (Scenery(Haystack), 0.62, front(-1.25, 1.0)),
            (Scenery(Haystack), 0.48, front(-0.55, 1.9)),
            (Scenery(Haystack), 0.55, back(0.8, 1.0)),
            (Scenery(WattleFence), 0.8, front(1.5, 1.2)),
            (Scenery(WattleFence), 0.8, front(0.7, 2.6)),
        ],
        (LAND_CLANS, Role::Housing) => vec![
            (Scenery(WattleFence), 0.75, front(-1.0, 2.7)),
            (Scenery(WattleFence), 0.75, front(0.9, 2.7)),
            (Scenery(WattleFence), 0.75, back(-0.4, 1.7)),
        ],
        (LAND_CLANS | LAND_CONCORD, Role::Production) => vec![
            (Torch, 1.0, front(-1.1, 0.9)),
            (Torch, 1.0, front(1.1, 0.9)),
            (Torch, 1.0, front(-1.1, 4.6)),
            (Torch, 1.0, front(1.1, 4.6)),
        ],
        (LAND_BROOD, Role::Production) => vec![
            (Scenery(BoneRibs), 1.03, front(-1.2, 2.2)),
            (Scenery(BoneRibs), 0.92, front(1.2, 2.4)),
            (Scenery(Glowcap), 1.8, back(0.7, 0.9)),
        ],
        (LAND_BROOD, Role::Housing) => vec![
            (Scenery(Glowcap), 2.4, front(-0.9, 1.0)),
            (Scenery(Glowcap), 1.6, front(-0.4, 1.8)),
            (Scenery(Glowcap), 2.8, front(0.5, 1.3)),
            (Scenery(Glowcap), 1.8, front(1.2, 2.1)),
            (Scenery(Glowcap), 2.2, back(0.2, 0.9)),
        ],
        (LAND_BROOD, _) => vec![
            (Scenery(Glowcap), 2.6, front(-1.1, 1.0)),
            (Scenery(Glowcap), 1.8, front(-0.8, 1.6)),
            (Scenery(Glowcap), 2.4, back(0.9, 1.1)),
            (Scenery(Glowcap), 1.6, back(-0.6, 0.9)),
        ],
        // Rows of headstones, at the heads of the graves `fg_concord` draws,
        // with a way to the door between them.
        (LAND_CONCORD, Role::Housing) => {
            let mut rows = Vec::new();
            for out in [1.0, 2.7] {
                for k in [0, 1, 3, 4] {
                    let along = (k as f32 - 2.0) * 0.5;
                    rows.push((Headstone, 1.3, front(along, out)));
                }
            }
            rows
        }
        (LAND_CONCORD, Role::Economy | Role::Tech) => vec![
            (Scenery(BoneRibs), 0.97, front(-1.25, 1.4)),
            (Scenery(BoneRibs), 0.83, back(0.8, 1.3)),
            (Grave(1), 0.55, back(-0.7, 0.8)),
        ],
        (LAND_CONCORD, _) => vec![
            (Torch, 1.0, front(-0.6, 1.1)),
            (Torch, 1.0, front(0.6, 1.1)),
            (Headstone, 1.51, front(-1.1, 1.3)),
            (Headstone, 1.51, front(1.1, 1.3)),
            (Headstone, 1.3, back(-0.7, 0.9)),
            (Headstone, 1.15, back(-0.2, 1.0)),
            (Headstone, 1.37, back(0.3, 0.9)),
            (Grave(1), 0.55, back(0.9, 0.9)),
        ],
        (LAND_CHOIR, _) => vec![
            (Shard(0), 6.2, front(-1.15, 0.8)),
            (Shard(1), 4.5, front(-1.0, 1.2)),
            (Shard(2), 3.2, front(-1.3, 1.3)),
            (Shard(1), 5.5, back(1.0, 0.9)),
            (Shard(0), 3.7, back(0.75, 1.2)),
            (Shard(2), 4.7, back(-0.9, 0.8)),
        ],
        _ => Vec::new(),
    }
}

/// What stands about the finished building `look` on land of `kind`, its door
/// looking `facing`. `ground` gives the height, `free` says a place is dry and
/// clear of buildings; a thing on a slope or in the way is left out.
pub fn about(
    look: &Look,
    kind: u8,
    facing: Vec2,
    ground: impl Fn(Vec2) -> f32,
    free: impl Fn(Vec2) -> bool,
) -> Vec<Placed> {
    let half = (look.max - look.min) / 2.0;
    let side = facing.perp();
    let (deep, wide) = (half.dot(facing.abs()), half.dot(side.abs()));
    let things = if look.finished {
        kept(kind, look.role)
    } else {
        Vec::new()
    };
    things
        .into_iter()
        .enumerate()
        .filter_map(move |(k, (thing, scale, spot))| {
            let own = |n: u32| hash(look, SALT + 4 * k as u32 + n);
            // One in eight is missing, and none is quite in line but the
            // graves and the torches.
            let neat = matches!(thing, Thing::Headstone | Thing::Torch);
            if own(0) < 0.12 {
                return None;
            }
            let stray = if neat { 0.08 } else { 0.35 };
            let way = if spot.back { -facing } else { facing };
            // (Things past a corner keep their distance on a wide front.)
            let along = spot.along.clamp(-1.0, 1.0) * wide
                + (spot.along - spot.along.clamp(-1.0, 1.0)) * 2.5;
            let at = look.centre()
                + way * (deep + spot.out)
                + side * (along + (own(1) - 0.5) * 2.0 * stray)
                + way * (own(2) - 0.5) * stray;
            let turn = if neat { 0.06 } else { 0.5 };
            let turned = match thing {
                Thing::Shard(_) => own(3) * std::f32::consts::TAU,
                _ => (own(3) - 0.5) * turn,
            };
            let placed = Placed {
                thing,
                at,
                facing: Vec2::from_angle(turned).rotate(way),
                scale: scale * (0.85 + 0.3 * own(1)),
            };
            (stands(at, &ground) && free(at)).then_some(placed)
        })
        .collect()
}

/// Whether the ground at `at` is level enough to stand a thing on.
pub fn stands(at: Vec2, ground: impl Fn(Vec2) -> f32) -> bool {
    let middle = ground(at);
    [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y]
        .into_iter()
        .all(|d| (ground(at + d * 0.5) - middle).abs() <= LEVEL)
}

/// What stands on `tile` of land of `kind` where it is `cover`ed and thins
/// towards `out` (not of any length): one tile in some at the land's edge.
pub fn at_edge(tile: (i32, i32), kind: u8, cover: f32, out: Vec2) -> Option<Placed> {
    let own = |salt: u32| {
        let seed = (tile.0 as u32).wrapping_mul(0x9E37_79B1) ^ salt.wrapping_mul(0x85EB_CA6B);
        crate::spread_hash(seed, tile.1 as usize, 7) * 0.5 + 0.5
    };
    // Its own place in the edge, so they come and go one by one.
    let from = EDGE.0 + 0.25 * own(5);
    if cover < from || cover > EDGE.1 || own(1) >= EDGE_SHARE {
        return None;
    }
    let (thing, scale) = match kind {
        LAND_BROOD => (Thing::Scenery(Model::Glowcap), 1.9),
        LAND_CHOIR => (Thing::Shard((own(2) * 2.99) as u8), 5.0),
        LAND_CONCORD if own(2) < 0.6 => (Thing::Headstone, 1.2),
        LAND_CONCORD => (Thing::Scenery(Model::BoneRibs), 0.85),
        LAND_CLANS => (Thing::Scenery(Model::WattleFence), 0.8),
        _ => return None,
    };
    // A hurdle runs along the edge; the rest stand as they will.
    let facing = if kind == LAND_CLANS {
        out.try_normalize()?
    } else {
        Vec2::from_angle(own(3) * std::f32::consts::TAU)
    };
    let grown = ((cover - from) / 0.12).clamp(0.3, 1.0);
    Some(Placed {
        thing,
        at: Vec2::new(tile.0 as f32 + own(4), tile.1 as f32 + own(6)),
        facing,
        scale: scale * (0.7 + 0.6 * own(3)) * grown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::siege::{Stuff, Style};
    use gc_sim::structures::StructureHandle;

    fn look(role: Role, finished: bool) -> Look {
        Look {
            handle: StructureHandle {
                index: 3,
                generation: 0,
            },
            min: Vec2::new(10.0, 10.0),
            max: Vec2::new(14.0, 13.0),
            base: 0.0,
            top: 4.0,
            model: None,
            lift: 0.0,
            facing: Vec2::Y,
            owner: 0,
            colour: [200; 3],
            stuff: Stuff {
                style: Style::Timber,
                colours: [[0; 4]; 3],
                dust: [0; 4],
            },
            role,
            finished,
            hp: 1.0,
            building: 0,
            takes_fire: true,
            part: crate::ambient::town::Part::None,
        }
    }

    const KINDS: [u8; 4] = [LAND_BROOD, LAND_CLANS, LAND_CHOIR, LAND_CONCORD];
    const WORKED: [Role; 5] = [
        Role::Main,
        Role::Housing,
        Role::Economy,
        Role::Production,
        Role::Tech,
    ];

    #[test]
    fn every_faction_s_yards_are_furnished_close_to_the_walls_and_not_against_them() {
        for kind in KINDS {
            let mut any = 0;
            for role in WORKED {
                let l = look(role, true);
                for p in about(&l, kind, Vec2::Y, |_| 1.0, |_| true) {
                    let gap = l.gap(p.at);
                    assert!(gap > CLEAR && gap < 6.0, "{p:?}: {gap}");
                    any += 1;
                }
                assert_eq!(
                    about(&look(role, false), kind, Vec2::Y, |_| 1.0, |_| true).len(),
                    0
                );
                assert_eq!(about(&l, kind, Vec2::Y, |_| 1.0, |_| false).len(), 0);
                // On a steep slope nothing stands.
                assert_eq!(about(&l, kind, Vec2::Y, |p| p.x, |_| true).len(), 0);
            }
            assert!(any >= 10, "{kind}: {any}");
        }
        assert_eq!(
            about(
                &look(Role::Wall, true),
                LAND_CLANS,
                Vec2::Y,
                |_| 1.0,
                |_| true
            )
            .len(),
            0
        );
    }

    #[test]
    fn hurdles_stand_between_the_fields_and_not_across_one_another() {
        let crop = |p: Vec2| Some(crate::fields::at(p)).filter(|f| f.inside > 0.3);
        let hurdle = |at| Placed {
            thing: Thing::Scenery(Model::WattleFence),
            at,
            facing: Vec2::Y,
            scale: 0.8,
        };
        let all: Vec<Placed> = (0..400)
            .map(|k| hurdle(Vec2::new((k % 20) as f32 * 1.7, (k / 20) as f32 * 1.7)))
            .collect();
        let moved: Vec<Placed> = (all.iter()).filter_map(|p| p.off_the_crops(crop)).collect();
        assert!(moved.len() > 200, "{}", moved.len());
        for p in &moved {
            assert!(p.ends().iter().all(|&e| crop(e).is_none()), "{p:?}");
        }
        assert_eq!(all[0].off_the_crops(|_| None).unwrap().at, all[0].at);
        let (a, across) = (
            hurdle(Vec2::ZERO),
            Placed {
                facing: Vec2::X,
                ..hurdle(Vec2::new(0.3, 0.3))
            },
        );
        assert!(a.crosses(&across) && !a.crosses(&hurdle(Vec2::X * 4.0)));
    }

    #[test]
    fn few_stand_along_an_edge_and_none_well_inside_or_out() {
        for kind in KINDS {
            let count = |cover: f32| {
                (0..100)
                    .flat_map(|y| (0..100).map(move |x| (x, y)))
                    .filter(|&t| at_edge(t, kind, cover, Vec2::X).is_some())
                    .count()
            };
            assert!((400..1000).contains(&count(0.7)), "{}", count(0.7));
            assert_eq!((count(0.2), count(1.0)), (0, 0));
        }
    }
}
