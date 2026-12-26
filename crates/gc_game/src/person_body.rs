//! The hero's own body round the eye, and the way back from his head to a
//! camera behind him (docs/46, 4.2 and 4.7).
//!
//! In first person he is drawn as anyone else is, a little behind the eye so
//! that it looks out of his face; the camera's near plane cuts away what is
//! nearer than his chest and arms, so nothing of his head shows. A blow that
//! bends him forward would take his head out in front of the eye, so his body
//! hangs from his head while he strikes. Pulled back,
//! the camera comes in rather than stand inside a hill, a house or a tree.

use glam::{Vec2, Vec3};

use gc_sim::structures::Role;

use crate::Running;
use crate::ambient::town::Part;
use crate::camera::{CLEAR_AGAIN, CLEAR_GAP};
use crate::person_feel::wrap;

/// How a hero's eye sits in his model, in heights of the model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    /// How high the eye is.
    pub up: f32,
    /// How far the eye is in front of where he stands.
    pub ahead: f32,
    /// How far his body reaches behind where he stands.
    pub behind: f32,
    /// How far his body may face from where the eye looks, in radians: past
    /// that he is drawn turning with it.
    pub turns: f32,
}

const fn head(up: f32, ahead: f32, behind: f32) -> Head {
    Head {
        up,
        ahead,
        behind,
        turns: 0.6,
    }
}

/// Every hero's, from his model standing idle (the front of the head, a
/// little over its middle).
const HEADS: [(&str, Head); 12] = [
    // The horse under him turns less readily than a man.
    (
        "The Daimyo",
        Head {
            up: 0.94,
            ahead: 0.1,
            behind: 0.3,
            turns: 1.0,
        },
    ),
    ("The Ronin", head(0.9, 0.12, 0.2)),
    ("The Onmyoji", head(0.8, 0.11, 0.2)),
    ("The Queen-in-Waiting", head(0.85, 0.4, 1.0)),
    // It goes on all fours, its head well out in front: seen over the snout.
    ("The Devourer", head(0.8, 0.55, 1.2)),
    ("The Whisperer", head(0.8, 0.2, 0.55)),
    ("The Maestro", head(0.82, 0.12, 0.2)),
    ("The Refractor", head(0.83, 0.12, 0.3)),
    ("The Hollow Bell", head(0.8, 0.12, 0.25)),
    ("The Magnate", head(0.86, 0.13, 0.15)),
    ("The Undertaker", head(0.83, 0.13, 0.15)),
    ("The Usurer", head(0.8, 0.16, 0.2)),
];

/// The head of the hero called `name`; a man's for anyone else.
pub fn head_of(name: &str) -> Head {
    (HEADS.iter().find(|(n, _)| *n == name)).map_or(head(0.9, 0.1, 0.2), |(_, h)| *h)
}

/// Whether `name` is a hero's.
pub fn is_hero(name: &str) -> bool {
    HEADS.iter().any(|(n, _)| *n == name)
}

/// Which way a body facing `body` is drawn when its eye looks along `yaw`:
/// no more than `most` radians from it.
pub fn turned(body: Vec2, yaw: f32, most: f32) -> Vec2 {
    let off = wrap(body.to_angle() - yaw);
    Vec2::from_angle(yaw + off.clamp(-most, most))
}

/// Something the camera can't stand in: upright, from the ground to `top`
/// (a height of the world), and round or square in plan.
#[derive(Clone, Copy, Debug)]
enum Solid {
    Round { at: Vec2, radius: f32, top: f32 },
    Square { min: Vec2, max: Vec2, top: f32 },
}

impl Solid {
    fn holds(&self, p: Vec3) -> bool {
        let q = Vec2::new(p.x, p.z);
        match *self {
            Solid::Round { at, radius, top } => {
                p.y < top && q.distance_squared(at) < radius * radius
            }
            Solid::Square { min, max, top } => {
                p.y < top && q.cmpge(min).all() && q.cmple(max).all()
            }
        }
    }
}

/// Whether a building stops the camera: not what he walks over or through,
/// or the view would jump as he came off it.
fn stands_in_the_way(role: Role, part: Part) -> bool {
    use Role::*;
    let walked = matches!(
        role,
        Bridge | Stakes | Barricade | Trap | Dam | Ramp | Bank | Channel
    );
    !walked && part != Part::Gate
}

/// How far back from the head at `eye_at(0.0)` the eye may hang, up to
/// `most` tiles, tried every `STEP`: `None` if all of it is free. What holds
/// the head itself is not in the way: he stands in a doorway.
fn free_way(
    most: f32,
    eye_at: impl Fn(f32) -> Vec3,
    solids: &[Solid],
    ground: impl Fn(Vec2) -> f32,
) -> Option<f32> {
    const STEP: f32 = 0.2;
    /// The ground is kept this far under the eye, in tiles.
    const OVER: f32 = 0.2;
    let head = eye_at(0.0);
    let steps = (most / STEP).ceil() as u32;
    let blocked = |out: f32| {
        let p = eye_at(out.min(most));
        p.y < ground(Vec2::new(p.x, p.z)) + OVER
            || solids.iter().any(|s| s.holds(p) && !s.holds(head))
    };
    let hit = (1..=steps).find(|&k| blocked(k as f32 * STEP))? as f32 * STEP;
    // Closer than a step, or the view would come in by steps.
    let (mut free, mut shut) = (hit - STEP, hit);
    for _ in 0..4 {
        let mid = (free + shut) * 0.5;
        *(if blocked(mid) { &mut shut } else { &mut free }) = mid;
    }
    Some(free)
}

/// The eye would hang `rest` tiles back and is free for `free` of them: come
/// in to this side of a trunk or rock it would be in, if that leaves it
/// `least` back. One it only looks past is let be, or a walk in the woods
/// would throw the view in and out.
fn beside(
    free: Option<f32>,
    rest: f32,
    least: f32,
    eye_at: impl Fn(f32) -> Vec3,
    things: &[Solid],
) -> Option<f32> {
    const STEP: f32 = 0.05;
    let mut out = free.map_or(rest, |f| (f - CLEAR_GAP).min(rest));
    let mut moved = false;
    while things.iter().any(|s| s.holds(eye_at(out))) {
        out -= STEP;
        moved = true;
        if out < least + CLEAR_AGAIN {
            return free;
        }
    }
    if moved { Some(out + CLEAR_GAP) } else { free }
}

/// His own body round the eye this frame.
#[derive(Clone, Copy, Debug)]
pub struct OwnBody {
    eye: Vec2,
    yaw: f32,
    head: Head,
    height: f32,
}

impl OwnBody {
    /// Where he is drawn and which way he faces, when he would face `facing`.
    pub fn pose(&self, facing: Vec2) -> (Vec2, Vec2) {
        let facing = turned(facing, self.yaw, self.head.turns);
        (self.eye - facing * self.head.ahead * self.height, facing)
    }
}

/// Where a body at `pos` facing `facing` is drawn, and how much higher, for
/// its head to stay where it is as he stands idle, when his move has taken it
/// `gone` from there (model space: `x` to his left, `y` up, `z` ahead).
pub fn hung_from_head(pos: Vec2, facing: Vec2, gone: Vec3) -> (Vec2, f32) {
    let left = Vec2::new(facing.y, -facing.x);
    (pos - left * gone.x - facing * gone.z, -gone.y)
}

impl Running {
    /// How the hero held has his head.
    pub(crate) fn head_of_unit(&self, unit: gc_sim::UnitId) -> Head {
        (self.units.names.get(usize::from(unit))).map_or_else(|| head_of(""), |name| head_of(name))
    }

    /// How tall the model of `unit` is, in tiles.
    pub(crate) fn model_height(&self, unit: gc_sim::UnitId) -> Option<f32> {
        let model = (self.units.models.get(usize::from(unit)).copied()).flatten()?;
        Some(self.art.as_ref()?.sizes[model].height)
    }

    /// The body of the hero `h`, whose eye the view is at.
    pub(crate) fn own_body(&self, h: gc_sim::RegimentHandle) -> Option<OwnBody> {
        let unit = self.world.regiments.get(h)?.unit;
        Some(OwnBody {
            eye: self.take_eye()?,
            yaw: self.ride.as_ref()?.camera.yaw(),
            head: self.head_of_unit(unit),
            height: self.model_height(unit)?,
        })
    }

    /// Bring a view that is pulled back in to this side of what is behind
    /// the hero.
    pub(crate) fn clear_boom(&mut self, dt: f32) {
        let Some(camera) = (self.ride.as_ref()).map(|r| &r.camera) else {
            return;
        };
        let out = camera.boom();
        if out <= 0.0 {
            return;
        }
        let flat = |p: Vec3| Vec2::new(p.x, p.z);
        let (a, b) = (flat(camera.hung(0.0)), flat(camera.hung(out)));
        // Trees and rocks reach this far past where they stand.
        let (lo, hi) = (a.min(b) - 2.0, a.max(b) + 2.0);
        let hm = &self.heightmap;
        let walls: Vec<Solid> = (self.siege.looks())
            .filter(|l| stands_in_the_way(l.role, l.part))
            .filter(|l| l.min.cmple(hi).all() && l.max.cmpge(lo).all())
            .map(|l| Solid::Square {
                min: l.min,
                max: l.max,
                top: l.base + l.top,
            })
            .collect();
        let things: Vec<Solid> = (self.scenery.solids_in(lo, hi))
            .map(|(at, radius, height)| Solid::Round {
                at,
                radius,
                top: hm.height_at(at.x, at.y) + height,
            })
            .collect();
        let free = free_way(out, |o| camera.hung(o), &walls, |p| hm.surface_at(p.x, p.y));
        let (rest, least) = camera.rest();
        let free = beside(free, rest, least, |o| camera.hung(o), &things);
        if let Some(ride) = &mut self.ride {
            ride.camera.keep_clear(dt, free);
            ride.camera.settle_floor(|p| hm.surface_at(p.x, p.y));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, PI};

    #[test]
    fn a_body_bent_forward_hangs_back_from_its_head() {
        // Facing east, his head gone half a tile ahead, a little to his left
        // (north, as y runs south) and down.
        let gone = Vec3::new(0.1, -0.3, 0.5);
        let (pos, up) = hung_from_head(Vec2::new(4.0, 4.0), Vec2::X, gone);
        assert!(pos.abs_diff_eq(Vec2::new(3.5, 4.1), 1e-5), "{pos}");
        assert_eq!(up, 0.3);
    }

    #[test]
    fn what_he_walks_over_or_through_does_not_stop_the_camera() {
        assert!(stands_in_the_way(Role::Main, Part::None));
        assert!(stands_in_the_way(Role::Wall, Part::None));
        assert!(!stands_in_the_way(Role::Wall, Part::Gate));
        assert!(!stands_in_the_way(Role::Bridge, Part::None));
        assert!(!stands_in_the_way(Role::Bank, Part::None));
    }

    #[test]
    fn every_hero_has_a_head() {
        let real = crate::headless::Real::load();
        let heroes: Vec<&str> = (real.data.conquest_units.iter())
            .filter(|u| crate::roster::hero_type(u) != gc_ai::army::HeroType::No)
            .map(gc_data::ConquestUnitRecord::name)
            .collect();
        assert_eq!(heroes.len(), HEADS.len(), "{heroes:?}");
        for name in heroes {
            assert!(HEADS.iter().any(|(n, _)| *n == name), "{name}");
        }
    }

    #[test]
    fn a_body_lags_the_eye_only_so_far() {
        let near = |a: Vec2, angle: f32| a.distance(Vec2::from_angle(angle)) < 1e-4;
        assert!(
            near(turned(Vec2::X, 0.3, 0.6), 0.0),
            "within reach: as he is"
        );
        assert!(near(turned(Vec2::X, FRAC_PI_2, 0.6), FRAC_PI_2 - 0.6));
        assert!(near(turned(Vec2::X, -FRAC_PI_2, 0.6), 0.6 - FRAC_PI_2));
        // Over the seam at half a turn he goes the short way.
        assert!(near(turned(Vec2::from_angle(3.0), -3.0, 0.1), -3.0 - 0.1));
        assert!(near(turned(Vec2::X, PI, 0.0), PI));
    }

    #[test]
    fn a_wall_close_behind_never_lets_third_person_flash_up() {
        use crate::camera::{FollowCamera, RideTarget};
        let hero = RideTarget {
            centre: Vec2::ZERO,
            facing: Vec2::X,
            depth: 0.0,
        };
        // (How far behind him the wall is, and whether there is room.)
        for (gap, room) in [(0.4, false), (0.65, false), (0.9, true), (2.0, true)] {
            let mut cam = FollowCamera::in_person(hero, 1.4, 75.0, |_| 0.0);
            cam.set_back(2.4);
            let wall = Solid::Square {
                min: Vec2::new(-gap - 1.0, -5.0),
                max: Vec2::new(-gap, 5.0),
                top: 9.0,
            };
            let mut changes = 0;
            let mut was = false;
            for _ in 0..240 {
                cam.update(1.0 / 60.0, hero, |_| 0.0);
                let free = free_way(cam.boom(), |o| cam.hung(o), &[wall], |_| 0.0);
                cam.keep_clear(1.0 / 60.0, free);
                changes += u32::from(cam.is_third_person() != was);
                was = cam.is_third_person();
                assert!(cam.eye().x > -gap, "in the wall: {}", cam.eye());
            }
            assert_eq!((was, changes), (room, u32::from(room)), "{gap}");
        }
    }

    #[test]
    fn a_tree_only_stops_an_eye_that_would_be_in_it() {
        let back = |out: f32| Vec3::new(-out, 1.5, 0.0);
        let tree = |x: f32| Solid::Round {
            at: Vec2::new(-x, 0.0),
            radius: 0.4,
            top: 60.0,
        };
        let go = |free, x| beside(free, 4.0, 0.5, back, &[tree(x)]);
        assert_eq!(go(None, 2.0), None, "looked past");
        let eye = go(None, 4.0).expect("in the way") - CLEAR_GAP;
        assert!((3.5..=3.6).contains(&eye), "{eye}");
        assert_eq!(go(Some(3.0), 4.0), Some(3.0), "the wall is nearer");
        let eye = go(Some(3.0), 2.75).expect("in the way") - CLEAR_GAP;
        assert!((2.2..=2.35).contains(&eye), "{eye}");
        assert_eq!(beside(None, 0.9, 0.5, back, &[tree(0.9)]), None, "no room");
    }

    #[test]
    fn the_way_back_stops_at_what_is_in_it() {
        let back = |out: f32| Vec3::new(-out, 1.5, 0.0);
        let flat = |_: Vec2| 0.0;
        let free = |solids: &[Solid]| free_way(4.0, back, solids, flat);
        assert_eq!(free(&[]), None);
        let wall = |x: f32, top: f32| Solid::Square {
            min: Vec2::new(x - 1.0, -3.0),
            max: Vec2::new(x, 3.0),
            top,
        };
        let short = free(&[wall(-2.0, 3.0)]).expect("a wall");
        assert!((1.7..2.0).contains(&short), "short of it: {short}");
        assert_eq!(free(&[wall(-2.0, 1.0)]), None, "over it");
        assert_eq!(free(&[wall(0.5, 3.0)]), None, "he is in it");
        let tree = Solid::Round {
            at: Vec2::new(-3.0, 0.1),
            radius: 0.4,
            top: 6.0,
        };
        let short = free(&[tree]).expect("a tree");
        assert!((2.3..2.65).contains(&short), "{short}");
        // A bank rising behind him.
        let short = free_way(4.0, back, &[], |p| -p.x).expect("a bank");
        assert!((1.0..1.35).contains(&short), "{short}");
        // Something beside the straight way, on the way the eye takes.
        let over = |out: f32| Vec3::new(-out, 1.5, 0.4);
        let post = Solid::Round {
            at: Vec2::new(-3.0, 0.6),
            radius: 0.3,
            top: 6.0,
        };
        assert!(free_way(4.0, over, &[post], flat).is_some());
    }
}
