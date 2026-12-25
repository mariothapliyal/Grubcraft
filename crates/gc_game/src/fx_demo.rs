//! `--fx-demo` and `--fx-still`: every particle effect at the camera's focus,
//! to look at. Twelve stations 1.3 tiles apart along x: fires, smoke and
//! motes run all the time, and the one-shots go off together every few
//! seconds. The demo plays at a quarter speed so a spark can be seen; the
//! still gallery stops time and sets the whole show out afresh every frame,
//! each effect at several ages, for a picture.

use gc_render::{DUST, Effects, HitStyle, StampKind};
use glam::{Vec2, Vec3};

/// Seconds (of effects time) between the one-shots.
const EVERY: f32 = 1.5;
/// How fast the live demo plays against game time.
const SPEED: f32 = 0.25;
const STATION: f32 = 1.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Live,
    Still,
    /// `--marks-demo`: a scripted set of marks on the ground at the focus
    /// (marching files, a melee with blood, char), laid once.
    Marks,
}

pub struct Demo {
    mode: Mode,
    clock: f32,
    next: f32,
    laid: bool,
}

impl Demo {
    pub fn new(mode: Mode) -> Demo {
        Demo {
            mode,
            clock: 0.0,
            next: 0.0,
            laid: false,
        }
    }

    /// Whether each frame's particles replace the last frame's.
    pub fn is_still(&self) -> bool {
        self.mode == Mode::Still
    }

    /// How fast effects run against game time.
    pub fn time_scale(&self) -> f32 {
        match self.mode {
            Mode::Live => SPEED,
            Mode::Still => 0.0,
            Mode::Marks => 1.0,
        }
    }

    /// Set off this frame's effects, `dt` seconds of effects time on.
    pub fn play(&mut self, fx: &mut Effects, dt: f32, focus: Vec2, ground: &impl Fn(Vec2) -> f32) {
        if self.mode == Mode::Marks {
            if !self.laid {
                self.laid = true;
                lay_marks(fx, focus, ground);
            }
            return;
        }
        self.clock += dt;
        let burst = self.clock >= self.next;
        if burst {
            self.next = self.clock + EVERY;
        }
        let at = |i: usize, row: f32, dy: f32| {
            let p = focus + Vec2::new((i as f32 - 5.5) * STATION, row);
            Vec3::new(p.x, ground(p) + dy, p.y)
        };
        match self.mode {
            Mode::Live => {
                running(fx, |i| at(i, 0.0, 0.0), dt);
                if burst {
                    // Rows part-way through their lives, so the nearer ones
                    // show each effect later.
                    for (row, age) in [(-1.6, 0.9), (0.0, 0.35), (1.6, 0.1)] {
                        let mark = fx.mark();
                        one_shots(fx, |i, dy| at(i, row, dy));
                        fx.age_since(mark, age);
                    }
                }
            }
            Mode::Marks => {}
            Mode::Still => {
                for (row, age) in [(-1.2, 0.12), (0.0, 0.35), (1.2, 0.8), (2.4, 1.5)] {
                    let mark = fx.mark();
                    one_shots(fx, |i, dy| at(i, row, dy));
                    fx.age_since(mark, age);
                }
                // The running effects as streams already flowing, behind.
                let step = 0.1;
                for k in 0..40 {
                    let mark = fx.mark();
                    running(fx, |i| at(i, -3.0, 0.0), step);
                    fx.age_since(mark, k as f32 * step);
                }
            }
        }
    }
}

/// The marks of a fight laid out once for stills (`--marks-demo`): files of
/// soldiers marching past (north: two passes, south: one lighter), a melee
/// with blood to the east, scorch to the west, and a lone track.
fn lay_marks(fx: &mut Effects, focus: Vec2, ground: &impl Fn(Vec2) -> f32) {
    let mut seed = 0x2545_f491_u32;
    let mut roll = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216.0
    };
    let at = |p: Vec2| Vec3::new(p.x, ground(p), p.y);
    // Files marching east: nine files, a stride every half tile, three passes.
    for pass in 0..3 {
        for file in 0..9 {
            let z = -7.0 + file as f32 * 0.45 + (roll() - 0.5) * 0.1;
            for step in 0..46 {
                let x = -12.0 + step as f32 * 0.5 + (roll() - 0.5) * 0.15;
                if pass == 2 && file % 2 == 1 {
                    continue;
                }
                fx.stamp(StampKind::Foot, at(focus + Vec2::new(x, z)), Vec2::X, 0.24);
            }
        }
    }
    // A lone, lighter track further south, for snow and rain.
    for step in 0..40 {
        let x = -10.0 + step as f32 * 0.55;
        fx.stamp(
            StampKind::Foot,
            at(focus + Vec2::new(x, 7.5)),
            Vec2::X,
            0.25,
        );
        fx.stamp(
            StampKind::Foot,
            at(focus + Vec2::new(x + 0.2, 7.9)),
            Vec2::X,
            0.25,
        );
    }
    // The melee: churn all over a patch, blood in it, the dead lying thick.
    let melee = focus + Vec2::new(6.0, 1.5);
    for _ in 0..260 {
        let d = Vec2::new(roll() - 0.5, roll() - 0.5) * 7.0;
        if d.length() < 3.5 {
            let dir = Vec2::from_angle(roll() * std::f32::consts::TAU);
            fx.stamp_with(
                StampKind::Churn,
                at(melee + d),
                dir,
                0.4 + roll() * 0.2,
                0.8,
            );
        }
    }
    for _ in 0..90 {
        let d = Vec2::new(roll() - 0.5, roll() - 0.5) * 6.0;
        if d.length() < 3.0 {
            let dir = Vec2::from_angle(roll() * std::f32::consts::TAU);
            fx.stamp(StampKind::Blood, at(melee + d), dir, 0.25 + roll() * 0.3);
        }
    }
    // Char: a burnt pool and two smaller fires.
    let burnt = focus + Vec2::new(-6.0, 1.0);
    for (off, size) in [
        (Vec2::ZERO, 2.2),
        (Vec2::new(2.5, 1.0), 1.1),
        (Vec2::new(-2.0, 2.0), 1.4),
    ] {
        fx.stamp_with(StampKind::Scorch, at(burnt + off), Vec2::X, size, 0.9);
        fx.stamp_with(StampKind::Scorch, at(burnt + off), Vec2::X, size * 0.6, 0.7);
    }
}

/// The effects that run all the time, at stations 2, 3, 7, 10 and 11.
fn running(fx: &mut Effects, at: impl Fn(usize) -> Vec3, dt: f32) {
    fx.smoke(at(2), 1.0, 0.85, dt);
    fx.flames(at(2), 1.0, dt);
    fx.embers(at(3), 0.7, 14.0 * dt);
    fx.smoke(at(7), 1.6, 0.3, dt);
    fx.motes(at(10), 0.8, [150, 235, 235], 8.0 * dt);
    // Past the first twelve: a pool of burning ground, a field of torches,
    // a fire-pot's trail and a big blaze, then (in `one_shots`) a blast.
    fx.ground_fire(at(12), 1.0, 1.0, dt);
    for k in 0..4 {
        let mut p = at(13);
        p.x += k as f32 * 0.22 - 0.33;
        fx.torch(p, dt);
    }
    fx.trail(at(15), dt);
    fx.flames(at(16), 0.9, dt);
    fx.smoke(at(16), 0.9, 0.9, dt);
    fx.embers(at(16), 0.6, 10.0 * dt);
    fx.acid_pool(at(18), 1.0, 1.0, dt);
}

/// The effects that go off once, at stations 0 and 1 and 4 to 9.
fn one_shots(fx: &mut Effects, at: impl Fn(usize, f32) -> Vec3) {
    // A column of soldiers marching past: eight steps along a line.
    for k in 0..8 {
        let mut p = at(0, 0.0);
        p.x += k as f32 * 0.2 - 0.7;
        fx.footstep(p, Vec2::X, 3.0, DUST);
    }
    fx.dust_burst(at(1, 0.0), 1.4, 14.0, DUST);
    let (chest, dir) = (0.7, Vec3::new(1.0, 0.3, 0.0));
    fx.hit(at(4, chest), dir, HitStyle::Flesh, true, 1.0);
    fx.hit(at(5, chest), dir, HitStyle::Ichor, false, 1.0);
    fx.hit(at(6, chest), dir, HitStyle::Crystal, false, 1.0);
    fx.hit(at(7, chest), dir, HitStyle::Ghost, false, 1.0);
    fx.hit(at(8, chest), dir, HitStyle::Ember, true, 1.0);
    fx.debris(at(9, 0.2), [110, 104, 96], 14.0, 1.0);
    fx.blast(at(14, 0.0), 2.0);
    fx.fire_hit(at(17, 0.6));
    fx.shards(at(19, 0.5), Vec3::Y, 24.0);
    fx.splash(at(20, 0.0), 1.2);
    fx.wade(at(21, 0.0), Vec2::X, 2.5);
}
