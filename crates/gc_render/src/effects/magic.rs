//! What flies round the hero abilities and faction powers: lights, bursts,
//! fires and smoke in the colours of the one who casts. The shapes they stand
//! on are the renderer's [`crate::Sigil`]s and [`crate::Ribbon`]s.

use glam::Vec3;

use super::{Effects, Glow, fading};
use crate::particles::{Particle, Shape, flags};

impl Effects {
    /// Lights as big as `size` rising off a disc of `spread` round `pos`,
    /// `amount` of them, `up` tiles a second at first.
    pub fn spirits(
        &mut self,
        pos: Vec3,
        spread: f32,
        color: [u8; 3],
        amount: f32,
        (size, up): (f32, f32),
    ) {
        for _ in 0..self.count(amount) {
            let at = self.rng.disc() * spread;
            let up = up * self.rng.between(0.5, 1.2);
            let size = size * self.rng.between(0.6, 1.2);
            self.out.push(Particle {
                pos: pos + Vec3::new(at.x, 0.1, at.y),
                vel: Vec3::new(self.rng.between(-0.3, 0.3), up, self.rng.between(-0.3, 0.3)),
                life: self.rng.between(0.9, 2.0),
                size: [size, size * 0.3],
                drag: 0.7,
                shape: Shape::Glow,
                flags: flags::ADDITIVE | flags::FLICKER | flags::WIND,
                seed: self.rng.byte(),
                ..fading(color, 255)
            });
        }
    }

    /// Streaks of light thrown out from `pos` in all directions at about
    /// `speed` tiles a second.
    pub fn starburst(&mut self, pos: Vec3, color: [u8; 3], amount: f32, speed: f32) {
        for _ in 0..self.count(amount) {
            let mut dir = self.rng.direction();
            dir.y = dir.y.abs() * 0.8 + 0.1;
            let vel = dir * speed * self.rng.between(0.45, 1.1);
            self.out.push(Particle {
                pos,
                vel,
                life: self.rng.between(0.4, 0.9),
                size: [0.09, 0.03],
                gravity: 6.0,
                drag: 1.6,
                shape: Shape::Streak,
                flags: flags::STRETCH | flags::ADDITIVE,
                seed: self.rng.byte(),
                ..fading(color, 255)
            });
        }
    }

    /// A fire of another colour than fire's burning at `pos` for this frame:
    /// a fox's blue, a ghost's green. It lights what is round it.
    pub fn witchfire(&mut self, pos: Vec3, size: f32, color: [u8; 3], strength: f32) {
        self.glow(Glow {
            pos: pos + Vec3::Y * (0.3 + size * 0.5),
            color,
            radius: 2.0 + size * 3.5,
            strength: (size * 1.8 * strength).min(1.3),
            needs_dark: true,
            seed: None,
            placed: false,
        });
        self.sheet_witchfire(pos, size, color, (255.0 * strength.clamp(0.0, 1.0)) as u8);
    }

    /// Smoke or spores in a colour of their own hanging over a disc of
    /// `spread` round `pos`: `amount` puffs, each about `size` tiles across.
    pub fn miasma(&mut self, pos: Vec3, spread: f32, color: [u8; 3], amount: f32, size: f32) {
        self.sheet_miasma(pos, spread, color, amount, size);
    }

    /// Slime or water bursting up in a crown about `size` tiles across.
    pub fn slime(&mut self, pos: Vec3, color: [u8; 3], size: f32) {
        self.sheet_slime(pos, color, size);
    }
}
