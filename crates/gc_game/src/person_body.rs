//! The hero's own body round the eye, and the way back from his head to a
//! camera behind him (docs/46, 4.2 and 4.7).
//!
//! In first person he is drawn as anyone else is, a little behind the eye so
//! that it looks out of his face; the camera's near plane cuts away what is
//! nearer than his chest and arms, so nothing of his head shows. Pulled back,
//! the camera comes in rather than stand inside a hill, a house or a tree.

use glam::{Vec2, Vec3};

use gc_sim::structures::Role;

use crate::Running;
use crate::ambient::town::Part;
use crate::camera::wrap_angle;

/// How a hero's eye sits in his model, in heights of the model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    /// How high the eye is.
    pub up: f32,
    /// How far the eye is in front of where he stands.
    pub ahead: f32,
    /// How far his body may face from where the eye looks, in radians: past
    /// that he is drawn turning with it.
    pub turns: f32,
}

const fn head(up: f32, ahead: f32) -> Head {
    Head {
        up,
        ahead,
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
            turns: 1.0,
        },
    ),
    ("The Ronin", head(0.9, 0.12)),
    ("The Onmyoji", head(0.8, 0.11)),
    ("The Queen-in-Waiting", head(0.75, 0.3)),
    // It goes on all fours, its head well out in front: seen over the snout.
    ("The Devourer", head(0.8, 0.55)),
    ("The Whisperer", head(0.8, 0.15)),
    ("The Maestro", head(0.82, 0.12)),
    ("The Refractor", head(0.83, 0.12)),
    ("The Hollow Bell", head(0.8, 0.12)),
    ("The Magnate", head(0.86, 0.13)),
    ("The Undertaker", head(0.83, 0.13)),
    ("The Usurer", head(0.8, 0.16)),
];

/// The head of the hero called `name`; a man's for anyone else.
pub fn head_of(name: &str) -> Head {
    (HEADS.iter().find(|(n, _)| *n == name)).map_or(head(0.9, 0.1), |(_, h)| *h)
}

/// Which way a body facing `body` is drawn when its eye looks along `yaw`:
/// no more than `most` radians from it.
pub fn turned(body: Vec2, yaw: f32, most: f32) -> Vec2 {
    let off = wrap_angle(body.to_angle() - yaw);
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

/// The share of the way from `head` to `eye` that is free, tried every
/// `STEP` tiles. What holds the head itself is not in the way: he stands in
/// a gate, or brushes past a tree.
fn free_share(head: Vec3, eye: Vec3, solids: &[Solid], ground: impl Fn(Vec2) -> f32) -> f32 {
    const STEP: f32 = 0.2;
    /// The ground is kept this far under the eye, in tiles.
    const OVER: f32 = 0.2;
    let way = eye - head;
    let steps = (way.length() / STEP).ceil().max(1.0);
    for k in 1..=steps as u32 {
        let share = k as f32 / steps;
        let p = head + way * share;
        let buried = p.y < ground(Vec2::new(p.x, p.z)) + OVER;
        if buried || solids.iter().any(|s| s.holds(p) && !s.holds(head)) {
            return (k - 1) as f32 / steps;
        }
    }
    1.0
}

impl Running {
    /// How the hero held has his head.
    pub(crate) fn head_of_unit(&self, unit: gc_sim::UnitId) -> Head {
        (self.units.names.get(usize::from(unit))).map_or_else(|| head_of(""), |name| head_of(name))
    }

    /// Bring a view that is pulled back in to this side of what is behind
    /// the hero.
    pub(crate) fn clear_boom(&mut self, dt: f32) {
        let Some((head, eye)) = self.ride.as_ref().and_then(|r| r.camera.boom()) else {
            return;
        };
        let (a, b) = (Vec2::new(head.x, head.z), Vec2::new(eye.x, eye.z));
        // Trees and rocks reach this far past the tile they stand on.
        let (lo, hi) = (a.min(b) - 2.0, a.max(b) + 2.0);
        let mut solids: Vec<Solid> = (self.siege.looks())
            .filter(|l| stands_in_the_way(l.role, l.part))
            .filter(|l| l.min.cmple(hi).all() && l.max.cmpge(lo).all())
            .map(|l| Solid::Square {
                min: l.min,
                max: l.max,
                top: l.base + l.top,
            })
            .collect();
        let hm = &self.heightmap;
        for z in lo.y.floor() as i32..=hi.y.floor() as i32 {
            for x in lo.x.floor() as i32..=hi.x.floor() as i32 {
                solids.extend((self.scenery.solid((x, z))).map(|(at, radius, height)| {
                    Solid::Round {
                        at,
                        radius,
                        top: hm.height_at(at.x, at.y) + height,
                    }
                }));
            }
        }
        let share = free_share(head, eye, &solids, |p| hm.surface_at(p.x, p.y));
        if let Some(ride) = &mut self.ride {
            ride.camera.keep_clear(dt, share);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, PI};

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
        for (name, _) in HEADS {
            // Panics for a name that is no unit's.
            real.unit(name);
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
    fn the_way_back_stops_at_what_is_in_it() {
        let (head, eye) = (Vec3::new(0.0, 1.5, 0.0), Vec3::new(-4.0, 1.5, 0.0));
        let flat = |_: Vec2| 0.0;
        assert_eq!(free_share(head, eye, &[], flat), 1.0);
        let wall = |x: f32, top: f32| Solid::Square {
            min: Vec2::new(x - 1.0, -3.0),
            max: Vec2::new(x, 3.0),
            top,
        };
        let share = free_share(head, eye, &[wall(-2.0, 3.0)], flat);
        assert!((0.4..0.5).contains(&share), "short of it: {share}");
        assert_eq!(free_share(head, eye, &[wall(-2.0, 1.0)], flat), 1.0, "over");
        assert_eq!(free_share(head, eye, &[wall(0.5, 3.0)], flat), 1.0, "in it");
        let tree = Solid::Round {
            at: Vec2::new(-3.0, 0.1),
            radius: 0.4,
            top: 6.0,
        };
        let share = free_share(head, eye, &[tree], flat);
        assert!((0.55..0.66).contains(&share), "{share}");
        // A bank rising behind him.
        let share = free_share(head, eye, &[], |p| -p.x);
        assert!((0.2..0.34).contains(&share), "{share}");
    }
}
