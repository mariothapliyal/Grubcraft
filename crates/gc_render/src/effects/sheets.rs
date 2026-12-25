//! The recipes made of the battle effects' picture sheets
//! (`particles/battle_fx.rs`): one big animated picture where the plain recipes
//! throw a handful of puffs. Each stands in for the recipe of `effects.rs`
//! that calls it, when [`Effects::set_sheets`] has turned them on; sparks,
//! chips, embers and motes stay the small particles they were.

use gc_assets::effects::{FRAMES, SHEETS};
use glam::{Vec2, Vec3};

use super::{Effects, SOOTY, mix};
use crate::particles::{Particle, Shape, flags};

/// How long a running fire's picture goes on after a frame that asked for
/// it, in seconds: longer than a slow frame.
const HOLD: f32 = 0.3;
/// How bright a burst's flames are: hot at the heart, not white all over.
const BURST_LIGHT: f32 = 0.7;
/// The same of a fire's.
const FIRE_LIGHT: f32 = 0.78;
/// Wet drops, foam-white.
const WATER: [u8; 3] = [205, 220, 226];
const ACID: [u8; 3] = [118, 178, 34];

/// A great cloud of dust is darker than the loose grains the colour is for.
fn dusty(tint: [u8; 3]) -> [u8; 3] {
    tint.map(|c| (f32::from(c) * 0.78) as u8)
}

/// A sheet's particle: `half` its picture's side in tiles, played `slow`
/// times as long as it was made.
fn sheet(shape: Shape, pos: Vec3, half: f32, tint: [u8; 3], alpha: u8, slow: f32) -> Particle {
    let made = shape.sheet().map_or(1.0, |i| FRAMES as f32 / SHEETS[i].fps);
    Particle {
        pos,
        life: made * slow,
        size: [half, half],
        color: [tint[0], tint[1], tint[2], alpha],
        shape,
        // Smoke's own light is the fire it rises from, which dust has not.
        light: match shape {
            Shape::DustMarch | Shape::DustCharge | Shape::DustCollapse => 0.0,
            _ => 1.0,
        },
        ..Particle::default()
    }
}

/// A number from 0 to 255 for a place, the same every frame.
fn seed_of(pos: Vec3) -> u8 {
    let (x, z) = ((pos.x * 8.0).round() as i32, (pos.z * 8.0).round() as i32);
    (crate::particles::hash(x, z, 5) * 255.0) as u8
}

impl Effects {
    /// Draw the big effects from picture sheets (where the renderer has
    /// them: [`crate::Renderer::effect_sheets`]).
    pub fn set_sheets(&mut self, on: bool) {
        self.sheets = on;
    }

    pub fn sheets(&self) -> bool {
        self.sheets
    }

    fn sheet(&mut self, p: Particle) {
        let seed = self.rng.byte();
        self.out.push(Particle { seed, ..p });
    }

    /// Ask for a looping sheet for another moment. It comes and goes softly,
    /// and asked for every frame it is one picture that plays on.
    fn keep(&mut self, p: Particle) {
        if self.density > 0.0 {
            let fire = matches!(p.shape, Shape::FireSmall | Shape::FireBuilding);
            self.out.push(Particle {
                life: HOLD,
                light: if fire { FIRE_LIGHT } else { p.light },
                seed: seed_of(p.pos),
                ..p
            });
        }
    }

    pub(super) fn sheet_footstep(&mut self, pos: Vec3, dir: Vec2, hard: f32, tint: [u8; 3]) {
        // A puff hides several men's feet.
        for _ in 0..self.count(0.3) {
            let half = self.rng.between(0.45, 0.65) * hard;
            let tint = self.jitter(dusty(tint), 0.1);
            let slow = self.rng.between(0.8, 1.1);
            self.sheet(Particle {
                vel: Vec3::new(dir.x, 0.0, dir.y) * -0.15,
                size: [half * 0.8, half * 1.35],
                drag: 1.0,
                flags: flags::WIND,
                ..sheet(Shape::DustMarch, pos, half, tint, 170, slow)
            });
        }
    }

    pub(super) fn sheet_dust(&mut self, pos: Vec3, radius: f32, amount: f32, tint: [u8; 3]) {
        for _ in 0..self.count(amount * 0.22) {
            let ring = self.rng.disc();
            let half = radius * self.rng.between(0.5, 0.75);
            let tint = self.jitter(dusty(tint), 0.1);
            let slow = self.rng.between(1.0, 1.5);
            self.sheet(Particle {
                vel: Vec3::new(ring.x, 0.0, ring.y) * (radius * 0.8),
                size: [half * 0.75, half * 1.25],
                drag: 2.0,
                flags: flags::WIND,
                ..sheet(
                    Shape::DustCharge,
                    pos + Vec3::new(ring.x, 0.0, ring.y) * (radius * 0.45),
                    half,
                    tint,
                    225,
                    slow,
                )
            });
        }
    }

    /// The dust men throw up as they fall on each other, out to `radius`: a
    /// low, thin skirt of it in many small puffs, so that the fight shows.
    pub(super) fn sheet_battle_dust(&mut self, pos: Vec3, radius: f32, amount: f32, tint: [u8; 3]) {
        for _ in 0..self.count(amount * 0.45) {
            let ring = self.rng.disc();
            let out = Vec3::new(ring.x, 0.0, ring.y);
            let half = self.rng.between(0.35, 0.6) * (0.7 + 0.2 * radius);
            let tint = self.jitter(tint, 0.08);
            let slow = self.rng.between(1.0, 1.7);
            self.sheet(Particle {
                vel: out * (radius * 0.6),
                size: [half * 0.6, half * 1.4],
                drag: 1.6,
                flags: flags::WIND,
                ..sheet(Shape::DustMarch, pos + out * radius, half, tint, 105, slow)
            });
        }
    }

    pub(super) fn sheet_dust_burst(&mut self, pos: Vec3, radius: f32, amount: f32, tint: [u8; 3]) {
        if self.density <= 0.0 {
            return;
        }
        // A building's worth is one great cloud with small ones round it.
        if radius >= 1.9 && amount >= 10.0 {
            let half = radius * 1.5;
            self.sheet(Particle {
                size: [half * 0.85, half * 1.2],
                ..sheet(Shape::DustCollapse, pos, half, dusty(tint), 235, 1.4)
            });
        }
        self.sheet_dust(pos, radius, amount.max(4.6), tint);
    }

    pub(super) fn sheet_smoke(&mut self, pos: Vec3, size: f32, dark: f32, dt: f32) {
        let sooty = dark >= SOOTY;
        let half = if sooty { 1.0 + 2.4 * size } else { 3.2 * size };
        let shade = mix(190.0, 62.0, dark) as u8;
        let tint = [shade, shade.saturating_sub(3), shade.saturating_sub(7)];
        self.keep(Particle {
            light: if sooty { 0.35 } else { 0.0 },
            ..sheet(
                Shape::SmokeColumn,
                pos,
                half,
                tint,
                mix(120.0, 245.0, dark.min(1.0)) as u8,
                1.0,
            )
        });
        // What the column sheds at its head goes off on the wind.
        let shed = if sooty { 0.7 } else { 0.25 };
        for _ in 0..self.count(shed * dt) {
            let tint = self.jitter(tint, 0.08);
            let lift = self.rng.between(1.35, 1.6);
            let (spin, slow) = (self.spin(1), self.rng.between(2.4, 3.2));
            self.sheet(Particle {
                vel: Vec3::new(0.35, 0.55, 0.25),
                size: [half * 0.45, half * 1.05],
                drag: 0.3,
                flags: flags::WIND,
                spin,
                light: 0.0,
                ..sheet(
                    Shape::SmokePuff,
                    pos + Vec3::new(half * 0.35, half * lift, half * 0.25),
                    half,
                    tint,
                    mix(60.0, 150.0, dark.min(1.0)) as u8,
                    slow,
                )
            });
        }
    }

    pub(super) fn sheet_flames(&mut self, pos: Vec3, size: f32) {
        let white = [255; 3];
        if size >= 0.55 {
            self.keep(sheet(Shape::FireBuilding, pos, size * 2.1, white, 255, 1.0));
            // Its own sparks only over the greatest: they are as big a picture
            // again, for little.
            if size >= 1.0 {
                self.keep(sheet(Shape::EmberSheet, pos, size * 1.9, white, 255, 1.0));
            }
        } else {
            self.keep(sheet(Shape::FireSmall, pos, size * 2.0, white, 255, 1.0));
        }
    }

    pub(super) fn sheet_witchfire(&mut self, pos: Vec3, size: f32, tint: [u8; 3], alpha: u8) {
        if self.sheets {
            let (shape, half) = if size >= 0.9 {
                (Shape::FireBuilding, 2.1)
            } else {
                (Shape::FireSmall, 2.0)
            };
            self.keep(sheet(shape, pos, size * half, tint, alpha, 1.0));
        }
    }

    pub(super) fn sheet_miasma(
        &mut self,
        pos: Vec3,
        spread: f32,
        tint: [u8; 3],
        amount: f32,
        size: f32,
    ) {
        if !self.sheets {
            return;
        }
        for _ in 0..self.count(amount) {
            let at = self.rng.disc() * spread;
            // (Wide and thin, so many run into one cloud.)
            let half = size * self.rng.between(0.6, 0.95);
            let tint = self.jitter(tint, 0.12);
            let (spin, slow) = (self.spin(1), self.rng.between(1.3, 2.0));
            self.sheet(Particle {
                vel: Vec3::new(at.x, 0.5, at.y) * 0.12,
                size: [half * 0.6, half * 1.3],
                drag: 0.5,
                lift: 0.05,
                spin,
                light: 0.0,
                ..sheet(
                    Shape::SmokePuff,
                    pos + Vec3::new(at.x, half * 0.45, at.y),
                    half,
                    tint,
                    125,
                    slow,
                )
            });
        }
    }

    pub(super) fn sheet_slime(&mut self, pos: Vec3, tint: [u8; 3], size: f32) {
        if self.sheets && self.density > 0.0 {
            // (Deep in colour and wet, not a lamp: the rings and veins glow.)
            let deep = tint.map(|c| (u16::from(c) * 9 / 20) as u8);
            self.sheet(Particle {
                light: 0.06,
                ..sheet(Shape::SplashAcid, pos, size * 0.6, deep, 230, 0.8)
            });
        }
    }

    pub(super) fn sheet_ground_fire(&mut self, pos: Vec3, half: f32, strength: f32, dt: f32) {
        let k = strength.min(1.0);
        let alpha = (255.0 * k) as u8;
        // A few fires that together cover the pool, always in the same
        // places.
        let turn = f32::from(seed_of(pos)) * 0.0246;
        for i in 0..3 {
            let out = Vec2::from_angle(turn + i as f32 * 2.094) * half * 0.5;
            self.keep(sheet(
                Shape::FireSmall,
                pos + Vec3::new(out.x, 0.0, out.y),
                half * (0.75 + 0.15 * i as f32),
                [255; 3],
                alpha,
                1.0,
            ));
        }
        self.sheet_smoke(pos + Vec3::Y * half * 0.4, half * 0.4 * k, 0.55, dt);
    }

    /// A pool of acid: a wet stain that spits, not a lamp.
    pub(super) fn sheet_acid(&mut self, pos: Vec3, half: f32, strength: f32, dt: f32) {
        self.acid_stain(pos, half, [74, 104, 22], (215.0 * strength) as u8, dt);
        self.motes(pos, half, [170, 240, 60], half * half * 0.2 * strength * dt);
        for _ in 0..self.count(half * half * 4.0 * 0.7 * strength * dt) {
            let at = self.rng.disc() * half * 0.8;
            let size = self.rng.between(0.35, 0.7);
            self.sheet(Particle {
                light: 0.18,
                ..sheet(
                    Shape::SplashAcid,
                    pos + Vec3::new(at.x, 0.0, at.y),
                    size,
                    ACID,
                    (240.0 * strength.min(1.0)) as u8,
                    1.0,
                )
            });
        }
    }

    /// A burst of fire on what a rocket or a fire-pot struck at `pos`, about
    /// `size` tiles across.
    pub(super) fn sheet_rocket(&mut self, pos: Vec3, size: f32) {
        self.sheet(Particle {
            size: [size * 0.6, size * 0.9],
            lift: 0.3,
            light: BURST_LIGHT,
            ..sheet(Shape::BurstRocket, pos, size, [92, 84, 78], 240, 1.0)
        });
    }

    pub(super) fn sheet_blast(&mut self, pos: Vec3, reach: f32) {
        self.sheet_dust(pos, reach * 0.8, 10.0, [120, 100, 80]);
        self.sheet(Particle {
            light: BURST_LIGHT,
            ..sheet(
                Shape::BurstFirepot,
                pos,
                reach * 1.15,
                [92, 84, 78],
                250,
                1.1,
            )
        });
        self.sheet_rocket(pos + Vec3::Y * (reach * 0.45), reach * 0.9);
    }

    /// The smoke a burning shot leaves, for `dt` seconds.
    pub(super) fn sheet_trail(&mut self, pos: Vec3, dt: f32) {
        for _ in 0..self.count(14.0 * dt) {
            let slow = self.rng.between(0.6, 0.9);
            let half = self.rng.between(0.3, 0.45);
            self.sheet(Particle {
                size: [0.12, half],
                lift: 0.15,
                drag: 1.0,
                flags: flags::WIND,
                light: 0.8,
                ..sheet(Shape::SmokePuff, pos, half, [110, 112, 116], 190, slow)
            });
        }
    }

    /// The jet of a wound at `pos`, thrown along `dir`.
    pub(super) fn sheet_blood(&mut self, pos: Vec3, dir: Vec3, tint: [u8; 3], amount: f32) {
        let half = (0.23 * amount.sqrt()).clamp(0.45, 1.1);
        self.sheet(Particle {
            vel: dir.normalize_or(Vec3::X) * 0.5,
            gravity: 1.2,
            flags: flags::STRETCH,
            light: 0.0,
            ..sheet(Shape::BloodHit, pos, half, tint, 255, 0.7)
        });
    }

    /// Crystal breaking at `pos`.
    pub(super) fn sheet_glass(&mut self, pos: Vec3, dir: Vec3, amount: f32) {
        let half = (0.2 * amount.sqrt()).clamp(0.4, 1.8);
        self.sheet(Particle {
            vel: dir.normalize_or_zero() * 0.6,
            drag: 1.0,
            light: 0.3,
            ..sheet(Shape::GlassBreak, pos, half, [132, 180, 208], 215, 0.8)
        });
    }

    /// Something going into the water at `pos` (on its surface), throwing up
    /// a crown about `size` tiles across. Nothing without the sheets.
    pub fn splash(&mut self, pos: Vec3, size: f32) {
        if self.sheets {
            for _ in 0..self.count(1.0) {
                self.sheet(Particle {
                    light: 0.0,
                    ..sheet(Shape::SplashWater, pos, size * 0.6, WATER, 235, 1.0)
                });
            }
        }
    }

    /// The water a wading soldier's leg throws ahead of it.
    pub fn wade(&mut self, pos: Vec3, dir: Vec2, speed: f32) {
        if self.sheets {
            for _ in 0..self.count(1.0) {
                let half = self.rng.between(0.3, 0.42) + 0.1 * speed.min(3.0);
                self.sheet(Particle {
                    vel: Vec3::new(dir.x, 0.0, dir.y) * (speed * 0.4),
                    light: 0.0,
                    ..sheet(Shape::SprayWater, pos, half, WATER, 200, 0.9)
                });
            }
            // Now and then a crown stands up round the leg, most for a horse
            // or a charge.
            if self.chance((speed - 1.0) * 0.15) {
                self.splash(pos, 0.3 + 0.2 * speed.min(4.0));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names in the pack and the shapes in the game are in one order.
    #[test]
    fn every_sheet_has_its_shape() {
        let named = [
            (Shape::FireSmall, "fire-small"),
            (Shape::FireBuilding, "fire-building"),
            (Shape::EmberSheet, "embers"),
            (Shape::SmokeColumn, "smoke-column"),
            (Shape::SmokePuff, "smoke-puff"),
            (Shape::DustMarch, "dust-march"),
            (Shape::DustCharge, "dust-charge"),
            (Shape::DustCollapse, "dust-collapse"),
            (Shape::BurstRocket, "burst-rocket"),
            (Shape::BurstFirepot, "burst-firepot"),
            (Shape::SplashWater, "splash-water"),
            (Shape::SprayWater, "spray-water"),
            (Shape::SplashAcid, "splash-acid"),
            (Shape::BloodHit, "blood-hit"),
            (Shape::GlassBreak, "glass-break"),
        ];
        assert_eq!(named.len(), SHEETS.len());
        for (i, (shape, name)) in named.into_iter().enumerate() {
            assert_eq!(shape.sheet(), Some(i));
            assert_eq!(SHEETS[i].name, name);
        }
        assert_eq!(Shape::Fireball1.sheet(), None);
    }

    /// A burning house is a few pictures that play on, not a stream of puffs.
    #[test]
    fn dust_does_not_glow() {
        let mut fx = Effects::new(3);
        fx.set_sheets(true);
        for _ in 0..40 {
            fx.footstep(Vec3::ZERO, Vec2::X, 3.0, [140, 110, 80]);
            fx.battle_dust(Vec3::ZERO, 2.0, 9.0, [140, 110, 80]);
            fx.dust_burst(Vec3::ZERO, 3.0, 20.0, [140, 110, 80]);
        }
        let dust = fx.take();
        assert!(!dust.is_empty());
        assert!(dust.iter().all(|p| p.light == 0.0));
    }

    #[test]
    fn a_house_fire_is_a_few_pictures() {
        let mut fx = Effects::new(7);
        fx.set_tier(crate::Tier::Ultra);
        fx.set_sheets(true);
        for _ in 0..600 {
            fx.smoke(Vec3::ZERO, 1.0, 0.85, 1.0 / 60.0);
            fx.flames(Vec3::ZERO, 1.0, 1.0 / 60.0);
        }
        let shed = (fx.take().iter())
            .filter(|p| !SHEETS[p.shape.sheet().unwrap()].loops)
            .count();
        assert!((2..=16).contains(&shed), "{shed} puffs in ten seconds");
    }
}
