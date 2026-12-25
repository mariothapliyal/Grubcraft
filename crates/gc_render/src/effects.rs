//! Effect recipes: how dust, smoke, fire, sparks, debris and the factions'
//! wounds are made from [`Particle`]s. [`Effects`] is a list of particles
//! being collected: call a recipe wherever something happens, then hand the
//! list to [`crate::Renderer::spawn_particles`] once a frame
//! (`Effects::take`). Recipes are cheap to call and thin themselves with
//! [`Effects::set_density`], which the Graphics preset sets, so a caller
//! never has to ask whether there is room.
//!
//! Positions are tiles, `y` up, as in the renderer; soldiers stand about
//! 0.95 tiles tall. Randomness comes from a small generator of its own
//! ([`Rng`]), not the simulation's: effects are only a picture, so they
//! may differ between machines and must never change a match.

use glam::{Vec2, Vec3};

mod ambient;
mod magic;
mod sheets;

use crate::Tier;
use crate::look::Weather;
use crate::particles::{Particle, Shape, flags};
use crate::trample::{Stamp, StampKind};

/// A small, fast pseudo-random generator for effects (xorshift32).
#[derive(Clone, Debug)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Rng {
        Rng(seed.max(1))
    }

    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// 0 up to (not including) 1.
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / (1 << 24) as f32
    }

    pub fn between(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }

    /// A random direction on the sphere.
    pub fn direction(&mut self) -> Vec3 {
        let z = self.between(-1.0, 1.0);
        let a = self.between(0.0, std::f32::consts::TAU);
        let r = (1.0 - z * z).sqrt();
        Vec3::new(r * a.cos(), z, r * a.sin())
    }

    /// A random point in the unit disc.
    pub fn disc(&mut self) -> Vec2 {
        let a = self.between(0.0, std::f32::consts::TAU);
        let r = self.unit().sqrt();
        Vec2::new(r * a.cos(), r * a.sin())
    }

    fn byte(&mut self) -> u8 {
        (self.next() >> 24) as u8
    }
}

/// Whose wound it is, which decides what a blow throws up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitStyle {
    /// Blood: Ember Clans and Iron Concord soldiers.
    Flesh,
    /// Yellow-green ichor: the Brood.
    Ichor,
    /// Glittering crystal shards: the Choir.
    Crystal,
    /// Pale ghost-light: the Concord's summoned dead.
    Ghost,
    /// Glowing embers and ash.
    Ember,
}

/// A list of particles being collected, with a generator and a density.
#[derive(Clone, Debug)]
pub struct Effects {
    out: Vec<Particle>,
    /// Places that gave light this frame (lamps, flames), for the game to
    /// turn into point lights at night.
    glows: Vec<Glow>,
    /// Short bursts of light and shock, for the tiers that draw them.
    flashes: Vec<Flash>,
    /// Places giving off heat this frame, for the haze over them.
    heats: Vec<Heat>,
    /// Marks on the ground this frame (trample, blood, char), for the tiers
    /// that keep them.
    stamps: Vec<Stamp>,
    rng: Rng,
    /// The chances the marks take (a stream of its own, so the particles
    /// are the same whether or not the marks are kept).
    mark_rng: Rng,
    density: f32,
    /// Which looks the recipes make (see [`Effects::set_tier`]).
    tier: Tier,
    /// Which tier's share of ground marks to keep (`tier`'s by default; a
    /// caller whose recipes stay plain can set this alone).
    marks: Tier,
    /// Whether the big effects are drawn from picture sheets
    /// (`effects/sheets.rs`).
    sheets: bool,
}

/// A burst of light that rises and dies away in a fraction of a second: a
/// round landing, a charge, a spell, a clash of steel (the game turns them
/// into short point lights on Ultra only, and into a shock ring on High and
/// Ultra where `shock` is more than zero).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flash {
    pub pos: Vec3,
    /// sRGB.
    pub color: [u8; 3],
    /// How far its light reaches, in tiles.
    pub radius: f32,
    /// How bright it is at the top of its rise, 0 to about 3.
    pub strength: f32,
    /// How long it lasts, in seconds of effects time.
    pub life: f32,
    /// How far in tiles a ring of shocked air runs out from it in its life,
    /// 0 for none.
    pub shock: f32,
}

/// A place that gives off heat: the air over it shimmers (High and Ultra).
/// Reported each frame it burns, as a [`Glow`] is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heat {
    pub pos: Vec3,
    /// How wide the shimmer is, in tiles.
    pub radius: f32,
    /// 0 to 1.
    pub strength: f32,
}

/// The `dark` of [`Effects::smoke`] from which the smoke counts as a fire's.
const SOOTY: f32 = 0.5;
/// The most flashes and heats kept between two takes.
const MAX_FLASHES: usize = 48;
const MAX_HEATS: usize = 64;
/// The most ground stamps kept between two takes.
const MAX_STAMPS: usize = 1536;

/// A place that shines: a lit window, a fire. Recorded by [`Effects::lamp`]
/// and [`Effects::flames`] whenever they are called (a frame at a time), so
/// the game can keep a light up for as long as the thing burns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    pub pos: Vec3,
    /// sRGB, as the particles' colour.
    pub color: [u8; 3],
    /// How far its light reaches, in tiles.
    pub radius: f32,
    /// How bright it is, 0 to about 1.5.
    pub strength: f32,
    /// Whether it should be scaled by how dark it is: a fire is, a lit
    /// window already is (it is only reported at dusk).
    pub needs_dark: bool,
    /// A steady number to flicker by, for a light that moves (a regiment's:
    /// the game's default is made from the place, which would change every
    /// frame of a march); `None` for the place's own.
    pub seed: Option<u8>,
    /// The caller has already seen to it that the viewer sees the thing that
    /// shines (a regiment `World::sees` reports is drawn even where the
    /// fog's own circles do not reach), so the tile check is skipped.
    pub placed: bool,
}

/// The most glows kept between two [`Effects::take_glows`], so a caller that
/// never takes them does not grow a list for ever.
const MAX_GLOWS: usize = 256;

impl Default for Effects {
    fn default() -> Effects {
        Effects::new(0x5eed_f00d)
    }
}

/// Dust: warm tan, a little lighter than the ground it was kicked from.
pub const DUST: [u8; 3] = [196, 172, 134];
/// The Brood's ichor: yellow-green.
pub const ICHOR: [u8; 3] = [150, 190, 40];
/// The Concord's ghost-light: pale green-white.
pub const GHOST: [u8; 3] = [150, 235, 235];

impl Effects {
    pub fn new(seed: u32) -> Effects {
        Effects {
            out: Vec::new(),
            glows: Vec::new(),
            flashes: Vec::new(),
            heats: Vec::new(),
            stamps: Vec::new(),
            rng: Rng::new(seed),
            mark_rng: Rng::new(seed ^ 0x9e37_79b9),
            density: 1.0,
            tier: Tier::Standard,
            marks: Tier::Standard,
            sheets: false,
        }
    }

    /// How much of every effect to spawn: 1 for all of it, down to 0 for
    /// none. Counts are thinned at random, so half density halves a crowd of
    /// small puffs and still sometimes makes a single spark.
    pub fn set_density(&mut self, density: f32) {
        self.density = density.clamp(0.0, 1.0);
    }

    /// Which looks to make: Standard keeps the plain recipes; High swaps the
    /// fire for fewer, bigger tongues drawn as blackbody light and makes the
    /// smoke bigger and fewer; Ultra adds flashes of light.
    pub fn set_tier(&mut self, tier: Tier) {
        self.tier = tier;
        self.marks = tier;
    }

    fn rich(&self) -> bool {
        self.tier != Tier::Standard
    }

    /// Hand over the flashes recorded since the last call (none on Standard;
    /// on High only those with a shock ring).
    pub fn take_flashes(&mut self) -> Vec<Flash> {
        std::mem::take(&mut self.flashes)
    }

    /// Keep ground marks for `tier` without changing the recipes of the
    /// particles (the siege's effects stay as they are).
    pub fn set_marks_tier(&mut self, tier: Tier) {
        self.marks = tier;
    }

    /// Whether ground marks are kept at all (not on Standard).
    pub fn marks_on(&self) -> bool {
        self.marks != Tier::Standard
    }

    /// A chance of `p` for a mark: always false, and no draw made, when
    /// marks are not kept, so Standard's effects are exactly what they were.
    pub fn mark_chance(&mut self, p: f32) -> bool {
        self.marks_on() && self.mark_rng.unit() < p
    }

    /// A number from `lo` to `hi` for a mark (the middle when none is kept).
    pub fn mark_between(&mut self, lo: f32, hi: f32) -> f32 {
        if self.marks_on() {
            self.mark_rng.between(lo, hi)
        } else {
            (lo + hi) * 0.5
        }
    }

    /// Hand over the ground marks recorded since the last call (none on
    /// Standard). The caller keeps only those the viewer sees.
    pub fn take_stamps(&mut self) -> Vec<Stamp> {
        std::mem::take(&mut self.stamps)
    }

    /// Mark the ground at `pos` (its tile on the map), heading `dir`, `size`
    /// tiles across, at a strength that varies a little by chance. Kept on
    /// High and Ultra only, and High keeps half of them (its map has half the
    /// texels a tile, and a march is thick with feet).
    pub fn stamp(&mut self, kind: StampKind, pos: Vec3, dir: Vec2, size: f32) {
        if self.marks == Tier::Standard {
            return;
        }
        let strength = self.mark_rng.between(0.65, 1.0);
        self.stamp_with(kind, pos, dir, size, strength);
    }

    /// [`Effects::stamp`] at a given strength (0 to 1).
    pub fn stamp_with(&mut self, kind: StampKind, pos: Vec3, dir: Vec2, size: f32, strength: f32) {
        let keep = match self.marks {
            Tier::Standard => return,
            Tier::High => 0.5,
            Tier::Ultra => 1.0,
        };
        // Blood and char are rarer and read at a glance; only the many small
        // marks of a march and a melee are thinned.
        let thin = matches!(kind, StampKind::Foot | StampKind::Churn);
        if self.stamps.len() >= MAX_STAMPS || (thin && self.mark_rng.unit() >= keep) {
            return;
        }
        self.stamps.push(Stamp {
            kind,
            pos: [pos.x, pos.z],
            dir: dir.to_array(),
            size,
            strength,
        });
    }

    /// Hand over the heat recorded since the last call (none on Standard).
    pub fn take_heats(&mut self) -> Vec<Heat> {
        std::mem::take(&mut self.heats)
    }

    /// A burst of light at `pos` (kept on Ultra, and on High where it has a
    /// shock ring), `radius` tiles round, at
    /// `strength` (0 to about 3), lasting `life` seconds, and a ring of
    /// shocked air running `shock` tiles out if that is above zero.
    pub fn flash(
        &mut self,
        pos: Vec3,
        color: [u8; 3],
        radius: f32,
        strength: f32,
        life: f32,
        shock: f32,
    ) {
        // High keeps the flash only for its shock ring; Ultra lights with it.
        if !self.rich()
            || (self.tier != Tier::Ultra && shock <= 0.0)
            || self.flashes.len() >= MAX_FLASHES
        {
            return;
        }
        // Two within half a tile of each other are the one.
        if self
            .flashes
            .iter()
            .any(|f| f.pos.distance_squared(pos) < 0.25 && f.radius >= radius)
        {
            return;
        }
        self.flashes.push(Flash {
            pos,
            color,
            radius,
            strength,
            life,
            shock,
        });
    }

    /// Record that the air over `pos` is hot (High and Ultra).
    fn heat(&mut self, pos: Vec3, radius: f32, strength: f32) {
        if !self.rich() {
            return;
        }
        if let Some(same) = self
            .heats
            .iter_mut()
            .find(|h| h.pos.distance_squared(pos) < 0.36)
        {
            if strength > same.strength {
                *same = Heat {
                    pos,
                    radius,
                    strength,
                };
            }
        } else if self.heats.len() < MAX_HEATS {
            self.heats.push(Heat {
                pos,
                radius,
                strength,
            });
        }
    }

    /// Hand over the particles collected, leaving the list empty.
    pub fn take(&mut self) -> Vec<Particle> {
        std::mem::take(&mut self.out)
    }

    /// Hand over the glows recorded since the last call.
    pub fn take_glows(&mut self) -> Vec<Glow> {
        std::mem::take(&mut self.glows)
    }

    /// Record a glow. One within half a tile of one already recorded this
    /// frame is the same light (a squad chopping at a tree reports the same
    /// flame once each): the stronger one stays, so a crowd cannot fill the
    /// list and crowd out the lamps.
    fn glow(&mut self, glow: Glow) {
        if let Some(same) = self
            .glows
            .iter_mut()
            .find(|g| g.pos.distance_squared(glow.pos) < 0.25)
        {
            if glow.strength > same.strength {
                *same = glow;
            }
        } else if self.glows.len() < MAX_GLOWS {
            self.glows.push(glow);
        }
    }

    /// How many particles are collected so far, to pass to
    /// [`Effects::age_since`].
    pub fn mark(&self) -> usize {
        self.out.len()
    }

    /// Make the particles collected since `mark` that much older, as if they
    /// had begun `age` seconds ago: to show an effect part-way through.
    pub fn age_since(&mut self, mark: usize, age: f32) {
        for p in &mut self.out[mark..] {
            p.age += age;
        }
    }

    /// True with probability `p`: for effects that happen at a rate (a
    /// foot every so often) rather than in a number. It does not thin by
    /// the density; the recipe it gates does.
    pub fn chance(&mut self, p: f32) -> bool {
        self.rng.unit() < p
    }

    /// A count of `n` thinned by the density.
    fn count(&mut self, n: f32) -> u32 {
        let scaled = n * self.density;
        scaled.floor() as u32 + u32::from(self.rng.unit() < scaled.fract())
    }

    fn puff(&mut self) -> Shape {
        Shape::PUFFS[(self.rng.next() % 4) as usize]
    }

    fn spin(&mut self, most: i8) -> i8 {
        let most = f32::from(most);
        self.rng.between(-most, most) as i8
    }

    fn jitter(&mut self, c: [u8; 3], by: f32) -> [u8; 3] {
        let k = 1.0 + self.rng.between(-by, by);
        c.map(|v| (f32::from(v) * k).clamp(0.0, 255.0) as u8)
    }

    // ------------------------------------------------------------ dust

    /// The dust a soldier's foot kicks up at `pos`, moving along `dir`
    /// (unit, on the ground plane) at `speed` tiles a second: a small puff
    /// that hangs behind him. Call it for some of the walking soldiers each
    /// frame; faster feet throw more.
    pub fn footstep(&mut self, pos: Vec3, dir: Vec2, speed: f32, color: [u8; 3]) {
        let hard = (speed / 3.0).clamp(0.6, 1.6);
        if self.sheets {
            return self.sheet_footstep(pos, dir, hard, color);
        }
        for _ in 0..self.count(1.0) {
            let behind = -dir * (speed * 0.12);
            let drift = self.rng.disc() * 0.12;
            let c = self.jitter(color, 0.12);
            let shape = self.puff();
            let (seed, spin) = (self.rng.byte(), self.spin(4));
            self.out.push(Particle {
                pos: pos + Vec3::new(0.0, 0.05, 0.0),
                vel: Vec3::new(
                    behind.x + drift.x,
                    self.rng.between(0.12, 0.3),
                    behind.y + drift.y,
                ),
                life: self.rng.between(1.4, 2.4),
                size: [0.14 * hard, self.rng.between(0.6, 0.9) * hard],
                drag: 1.6,
                lift: 0.07,
                shape,
                flags: flags::SOFT | flags::WIND,
                spin,
                seed,
                ..fading(c, (150.0 * hard).min(255.0) as u8)
            });
        }
    }

    /// A burst of dust at `pos` that rolls outward: a charge hitting home, a
    /// building falling, a heavy foot coming down. `radius` is how far it
    /// reaches in tiles, `amount` roughly how many puffs (before density).
    pub fn dust_burst(&mut self, pos: Vec3, radius: f32, amount: f32, color: [u8; 3]) {
        if self.sheets {
            return self.sheet_dust_burst(pos, radius, amount, color);
        }
        self.dust_cloud(pos, radius, amount, color);
        // A thin shock ring on the ground for the first moment.
        if self.density > 0.0 && amount >= 3.0 {
            let pale = brighten(color, 1.15);
            self.out.push(Particle {
                pos: pos + Vec3::new(0.0, 0.08, 0.0),
                life: 0.55,
                size: [radius * 0.25, radius * 1.3],
                color: [pale[0], pale[1], pale[2], 120],
                color_end: [color[0], color[1], color[2], 0],
                shape: Shape::Ring,
                flags: flags::SOFT,
                seed: self.rng.byte(),
                ..Particle::default()
            });
        }
    }

    /// A ring that widens from `pos` to `reach` tiles across and fades,
    /// glowing: a song, a shock.
    pub fn ring(&mut self, pos: Vec3, color: [u8; 3], reach: f32) {
        if self.density > 0.0 {
            self.out.push(Particle {
                pos,
                life: 0.9,
                size: [reach * 0.2, reach],
                shape: Shape::Ring,
                flags: flags::ADDITIVE,
                seed: self.rng.byte(),
                ..fading(color, 150)
            });
        }
    }

    /// Burning ground over the square of half-width `half` round `pos`, for
    /// `dt` seconds, at `strength` (0 to 1; a dying fire is weaker): low
    /// flames and embers scattered over it, a little smoke, and one light.
    pub fn ground_fire(&mut self, pos: Vec3, half: f32, strength: f32, dt: f32) {
        if strength <= 0.0 {
            return;
        }
        // A burning pool chars the ground it covers, a patch at a time.
        if self.mark_chance(dt * 2.5 * strength) {
            let d = self.mark_rng.disc() * half * 0.6;
            self.stamp_with(
                StampKind::Scorch,
                pos + Vec3::new(d.x, 0.0, d.y),
                Vec2::X,
                half * 0.55,
                0.45 * strength.min(1.0),
            );
        }
        self.glow(Glow {
            pos: pos + Vec3::Y * 0.5,
            color: [255, 140, 50],
            radius: 2.0 + half * 2.0,
            strength: strength.min(1.0) * 1.2,
            needs_dark: true,
            seed: None,
            placed: false,
        });
        let area = half * half * 4.0;
        self.heat(pos + Vec3::Y * 0.4, half + 0.8, strength.min(1.0) * 0.8);
        if self.sheets {
            self.sheet_ground_fire(pos, half, strength, dt);
            self.embers(pos, half, area * 0.5 * strength * dt);
            return;
        }
        if self.rich() {
            self.tongues(pos, half, 0.22..0.4, area * 1.3 * strength * dt, 0.06);
        }
        let flames = if self.rich() {
            0.0
        } else {
            area * 2.2 * strength * dt
        };
        for _ in 0..self.count(flames) {
            let at = Vec2::new(self.rng.between(-half, half), self.rng.between(-half, half));
            let size = self.rng.between(0.25, 0.45);
            let shape = if self.rng.unit() < 0.5 {
                Shape::Glow
            } else {
                self.puff()
            };
            let (seed, spin) = (self.rng.byte(), self.spin(6));
            self.out.push(Particle {
                pos: pos + Vec3::new(at.x, 0.05, at.y),
                vel: Vec3::new(0.0, self.rng.between(0.5, 1.2), 0.0),
                life: self.rng.between(0.5, 0.9),
                size: [size, size * 0.2],
                color: [255, 176, 62, 190],
                color_end: [255, 48, 8, 0],
                drag: 1.0,
                lift: 1.2,
                shape,
                flags: flags::ADDITIVE | flags::FLICKER,
                spin,
                seed,
                ..Particle::default()
            });
        }
        for _ in 0..self.count(area * 0.3 * strength * dt) {
            let at = Vec2::new(self.rng.between(-half, half), self.rng.between(-half, half));
            let shape = self.puff();
            self.out.push(Particle {
                pos: pos + Vec3::new(at.x, 0.5, at.y),
                vel: Vec3::new(0.0, self.rng.between(0.4, 0.8), 0.0),
                life: self.rng.between(1.2, 2.0),
                size: [0.5, 0.9],
                drag: 0.6,
                shape,
                flags: flags::SOFT | flags::WIND,
                seed: self.rng.byte(),
                ..fading([70, 64, 60], 70)
            });
        }
        self.embers(pos, half, area * 0.5 * strength * dt);
    }

    /// A pool of acid on the square of half-width `half` round `pos`, for
    /// `dt` seconds, at `strength` (0 to 1): a flat, glowing, sickly green
    /// patch on the ground with a few bubbles rising.
    pub fn acid_pool(&mut self, pos: Vec3, half: f32, strength: f32, dt: f32) {
        if strength <= 0.0 {
            return;
        }
        if self.sheets {
            return self.sheet_acid(pos, half, strength, dt);
        }
        let area = half * half * 4.0;
        self.acid_stain(pos, half, [120, 190, 30], (150.0 * strength) as u8, dt);
        for _ in 0..self.count(area * 1.5 * dt) {
            let at = Vec2::new(self.rng.between(-half, half), self.rng.between(-half, half));
            self.out.push(Particle {
                pos: pos + Vec3::new(at.x, 0.06, at.y),
                life: 0.7,
                size: [self.rng.between(0.5, 0.8), 0.4],
                shape: Shape::Glow,
                flags: flags::ADDITIVE | flags::FLICKER,
                seed: self.rng.byte(),
                ..fading([150, 230, 40], (90.0 * strength) as u8)
            });
        }
        self.motes(pos, half, [170, 240, 60], area * 0.4 * strength * dt);
    }

    /// Wide flat blobs that overlap into a patch, each living about as long
    /// as the gap between frames needs to keep it unbroken.
    fn acid_stain(&mut self, pos: Vec3, half: f32, [r, g, b]: [u8; 3], alpha: u8, dt: f32) {
        for _ in 0..self.count(half * half * 20.0 * dt) {
            let at = Vec2::new(self.rng.between(-half, half), self.rng.between(-half, half));
            let shape = self.puff();
            self.out.push(Particle {
                pos: pos + Vec3::new(at.x, 0.04, at.y),
                life: 0.7,
                size: [self.rng.between(0.7, 1.0), self.rng.between(0.6, 0.9)],
                color: [r, g, b, alpha],
                color_end: [r / 4 * 3, g / 4 * 3, b / 4 * 3, 0],
                shape,
                flags: flags::GROUND | flags::SOFT,
                seed: self.rng.byte(),
                ..Particle::default()
            });
        }
    }

    /// A blast tower's round coming down at `pos`: a burst of fire, a
    /// shock ring, dust and a few embers.
    pub fn blast(&mut self, pos: Vec3, reach: f32) {
        if !self.sheets {
            self.dust_burst(pos, reach * 0.6, 8.0, [120, 100, 80]);
            self.ring(pos + Vec3::Y * 0.1, [255, 160, 70], reach);
        }
        self.flash(
            pos + Vec3::Y * 0.6,
            [255, 170, 80],
            reach * 2.6 + 1.5,
            3.0,
            0.55,
            reach * 1.6,
        );
        self.heat(pos + Vec3::Y * 0.6, reach * 0.9, 1.0);
        if self.sheets {
            self.sheet_blast(pos, reach);
            self.embers(pos, reach * 0.4, 14.0);
            return;
        }
        if self.rich() {
            self.fireballs(pos, reach);
            self.embers(pos, reach * 0.4, 8.0);
            return;
        }
        for _ in 0..self.count(10.0) {
            let dir = self.rng.disc();
            self.out.push(Particle {
                pos: pos + Vec3::Y * 0.2,
                vel: Vec3::new(dir.x * 2.0, self.rng.between(0.5, 2.0), dir.y * 2.0),
                life: self.rng.between(0.35, 0.7),
                size: [reach * 0.3, reach * 0.08],
                color: [255, 190, 80, 220],
                color_end: [255, 50, 10, 0],
                drag: 2.0,
                shape: Shape::Glow,
                flags: flags::ADDITIVE,
                seed: self.rng.byte(),
                ..Particle::default()
            });
        }
        self.embers(pos, reach * 0.4, 8.0);
    }

    /// A soft glow that rises from `pos` and fades: a mended wall.
    pub fn glow_puff(&mut self, pos: Vec3, color: [u8; 3]) {
        for _ in 0..self.count(1.0) {
            self.out.push(Particle {
                pos,
                vel: Vec3::new(0.0, 0.7, 0.0),
                life: 1.1,
                size: [0.3, 0.12],
                drag: 1.2,
                shape: Shape::Glow,
                flags: flags::ADDITIVE,
                seed: self.rng.byte(),
                ..fading(color, 170)
            });
        }
    }

    /// Dust under men who meet or are struck at `pos`, out to `radius`.
    pub fn battle_dust(&mut self, pos: Vec3, radius: f32, amount: f32, color: [u8; 3]) {
        if self.sheets {
            return self.sheet_battle_dust(pos, radius, amount, color);
        }
        self.dust_burst(pos, radius, amount, color);
    }

    /// Puffs of dust rolling outward from `pos` like [`Effects::dust_burst`],
    /// without its ring on the ground: for dust off a wall, in the air.
    pub fn dust_cloud(&mut self, pos: Vec3, radius: f32, amount: f32, color: [u8; 3]) {
        if self.sheets {
            return self.sheet_dust(pos, radius, amount, color);
        }
        for _ in 0..self.count(amount) {
            let ring = self.rng.disc();
            let out = ring.normalize_or_zero() * self.rng.between(0.3, 1.0);
            let c = self.jitter(color, 0.15);
            let shape = self.puff();
            let (seed, spin) = (self.rng.byte(), self.spin(5));
            self.out.push(Particle {
                pos: pos + Vec3::new(ring.x, 0.1, ring.y) * (radius * 0.3),
                vel: Vec3::new(out.x, self.rng.between(0.15, 0.6), out.y) * (radius * 1.1),
                life: self.rng.between(1.6, 3.0),
                size: [radius * 0.2, radius * self.rng.between(0.6, 0.95)],
                drag: 2.2,
                lift: 0.12,
                shape,
                flags: flags::SOFT | flags::WIND,
                spin,
                seed,
                ..fading(c, 200)
            });
        }
    }

    // ------------------------------------------------------------ smoke and fire

    /// The flag that makes a bright particle fire (blackbody light) where the
    /// tier draws it, and nothing on Standard.
    fn fire_flag(&self) -> u8 {
        if self.rich() { flags::FIRE } else { 0 }
    }

    /// `rate` flame tongues a second-share (already times `dt`) rising from
    /// the square of half-width `spread` round `pos`, each as tall as a quad
    /// of radius `radius` (a tongue fills a little under it) and starting
    /// `lift_off` above the ground. High and Ultra: few and big, hot at the
    /// foot, torn off at the tip, drawn as blackbody light.
    fn tongues(
        &mut self,
        pos: Vec3,
        spread: f32,
        radius: std::ops::Range<f32>,
        amount: f32,
        lift_off: f32,
    ) {
        for _ in 0..self.count(amount) {
            let at = Vec2::new(
                self.rng.between(-spread, spread),
                self.rng.between(-spread, spread),
            );
            let r = self.rng.between(radius.start, radius.end);
            let shape = Shape::TONGUES[(self.rng.next() % 4) as usize];
            let seed = self.rng.byte();
            self.out.push(Particle {
                pos: pos + Vec3::new(at.x, r * 0.9 + lift_off, at.y),
                vel: Vec3::new(0.0, self.rng.between(0.3, 0.8), 0.0),
                life: self.rng.between(0.55, 1.0),
                size: [r, r * 0.55],
                color: [255, 232, 70, 235],
                color_end: [255, 60, 0, 0],
                drag: 1.0,
                lift: 1.1,
                shape,
                flags: flags::ADDITIVE | flags::FIRE | flags::FLICKER,
                seed,
                ..Particle::default()
            });
        }
    }

    /// A blast's fire (High and Ultra): a white-hot flash, lumpy fireballs
    /// that roll up and cool through orange and red, and a few tongues.
    /// Together they cover a little more of the screen than Standard's ten
    /// glows (`high_fire_covers_no_more_screen_than_standards`): every pixel
    /// of fire runs the ramp, so the cost is the area, not the count.
    fn fireballs(&mut self, pos: Vec3, reach: f32) {
        for _ in 0..self.count(2.0) {
            let seed = self.rng.byte();
            self.out.push(Particle {
                pos: pos + Vec3::Y * (reach * 0.2),
                life: self.rng.between(0.14, 0.22),
                size: [reach * 0.35, reach * 0.6],
                color: [255, 200, 130, 200],
                color_end: [255, 150, 0, 0],
                drag: 1.0,
                shape: Shape::Glow,
                flags: flags::ADDITIVE | flags::FIRE,
                seed,
                ..Particle::default()
            });
        }
        for _ in 0..self.count(3.0) {
            let dir = self.rng.disc();
            let shape = Shape::FIREBALLS[(self.rng.next() % 2) as usize];
            let seed = self.rng.byte();
            let r = reach * self.rng.between(0.25, 0.4);
            let spin = self.spin(4);
            self.out.push(Particle {
                pos: pos + Vec3::new(dir.x, 0.0, dir.y) * (reach * 0.25) + Vec3::Y * (r * 0.5),
                vel: Vec3::new(dir.x * 1.6, self.rng.between(0.8, 2.2), dir.y * 1.6),
                life: self.rng.between(0.5, 0.85),
                size: [r * 0.7, r * 1.15],
                color: [255, 225, 80, 240],
                color_end: [255, 40, 0, 0],
                drag: 2.2,
                lift: 0.6,
                shape,
                flags: flags::ADDITIVE | flags::FIRE,
                spin,
                seed,
                ..Particle::default()
            });
        }
        self.tongues(pos, reach * 0.35, reach * 0.22..reach * 0.35, 1.5, 0.0);
    }

    /// Smoke rising from `pos` for `dt` seconds of burning: call it every
    /// frame (`dt` the frame time). `size` is the fire's radius in tiles
    /// (a house fire is about 1) and `dark` how black it is, 0 to 1.
    pub fn smoke(&mut self, pos: Vec3, size: f32, dark: f32, dt: f32) {
        if self.sheets {
            return self.sheet_smoke(pos, size, dark, dt);
        }
        // High and Ultra: half the puffs, each bigger (the billow shader
        // erodes them into wisps), lit orange from within while they are
        // young.
        //
        // Smoke that comes of a fire (`dark` from `SOOTY` up: burning
        // buildings, trees and ground fire) keeps the dense column Standard
        // draws: near-black soot at its foot that greys and thins into wisps
        // with height, opaque while the shader's erosion (gentler for it,
        // `particles.wgsl`) leaves the body whole. Its puffs cover about the
        // area Standard's do (7.5 of 1.35 times the radius against 14).
        let sooty = self.rich() && dark >= SOOTY;
        let (rate, big, born) = if sooty {
            (7.5, 1.35, flags::EMBER | flags::SOFT | flags::SOOT)
        } else if self.rich() {
            (7.0, 1.35, flags::EMBER | flags::SOFT)
        } else {
            (14.0, 1.0, 0)
        };
        for _ in 0..self.count(rate * size * dt) {
            let at = self.rng.disc() * (size * 0.5);
            let k = self.rng.between(0.8, 1.15);
            let shade = (k * mix(205.0, 95.0, dark)).min(255.0) as u8;
            // Soot: charcoal at the foot, ash-grey at the top.
            let (foot, top) = (
                (k * mix(78.0, 38.0, dark)).min(255.0) as u8,
                (k * mix(175.0, 108.0, dark)).min(255.0) as u8,
            );
            let shape = self.puff();
            let (seed, spin) = (self.rng.byte(), self.spin(3));
            let (color, color_end) = if sooty {
                (
                    [foot, foot.saturating_sub(1), foot.saturating_sub(3), 255],
                    [top, top, top, 0],
                )
            } else {
                (
                    [
                        shade,
                        shade.saturating_sub(2),
                        shade.saturating_sub(5),
                        if big > 1.0 { 215 } else { 170 },
                    ],
                    [shade, shade, shade, 0],
                )
            };
            self.out.push(Particle {
                // Soot is born a flame's height up, so the tongues at the
                // fire's foot show under the column.
                pos: pos + Vec3::new(at.x, if sooty { size * 0.4 } else { 0.0 }, at.y),
                vel: Vec3::new(0.0, self.rng.between(0.7, 1.4), 0.0),
                life: self.rng.between(3.5, 6.0),
                size: [size * 0.3 * big, size * self.rng.between(1.1, 1.9) * big],
                color,
                color_end,
                drag: 0.7,
                lift: 0.35,
                shape,
                flags: flags::WIND | born,
                spin,
                seed,
                ..Particle::default()
            });
        }
    }

    /// Flames licking up from `pos` for `dt` seconds. Pair it with
    /// [`Effects::smoke`] and a few [`Effects::embers`].
    pub fn flames(&mut self, pos: Vec3, size: f32, dt: f32) {
        self.glow(Glow {
            pos: pos + Vec3::Y * (0.3 + size * 0.5),
            color: [255, 150, 60],
            radius: 2.5 + size * 4.0,
            strength: (size * 2.0).min(1.5),
            needs_dark: true,
            seed: None,
            placed: false,
        });
        self.heat(
            pos + Vec3::Y * (0.5 + size),
            size * 1.3 + 0.4,
            (size * 1.6).min(1.0),
        );
        if self.sheets {
            return self.sheet_flames(pos, size);
        }
        if self.rich() {
            self.tongues(
                pos,
                size * 0.5,
                size * 0.6..size * 0.85,
                7.0 * size * dt,
                0.05,
            );
            return;
        }
        for _ in 0..self.count(40.0 * size * dt) {
            let at = self.rng.disc() * (size * 0.6);
            let shape = if self.rng.unit() < 0.5 {
                Shape::Glow
            } else {
                self.puff()
            };
            let (seed, spin) = (self.rng.byte(), self.spin(6));
            self.out.push(Particle {
                pos: pos + Vec3::new(at.x, 0.05, at.y),
                vel: Vec3::new(0.0, self.rng.between(0.5, 1.2), 0.0),
                life: self.rng.between(0.5, 1.0),
                size: [size * self.rng.between(0.3, 0.45), size * 0.08],
                color: [255, 176, 62, 190],
                color_end: [255, 48, 8, 0],
                drag: 1.0,
                lift: 1.6,
                shape,
                flags: flags::ADDITIVE | flags::FLICKER,
                spin,
                seed,
                ..Particle::default()
            });
        }
    }

    /// A torch held at `pos` for `dt` seconds: a small licking flame. It has
    /// no light of its own (a whole regiment's torches are one
    /// [`Effects::regiment_light`]), so a crowd of torches cannot fill the list.
    pub fn torch(&mut self, pos: Vec3, dt: f32) {
        if self.rich() {
            self.tongues(pos, 0.01, 0.065..0.095, 3.0 * dt, 0.0);
            return;
        }
        for _ in 0..self.count(7.0 * dt) {
            let at = self.rng.disc() * 0.015;
            let (seed, spin) = (self.rng.byte(), self.spin(6));
            self.out.push(Particle {
                pos: pos + Vec3::new(at.x, 0.0, at.y),
                vel: Vec3::new(0.0, self.rng.between(0.15, 0.4), 0.0),
                life: self.rng.between(0.3, 0.6),
                size: [self.rng.between(0.08, 0.12), 0.02],
                color: [255, 176, 62, 210],
                color_end: [255, 60, 10, 0],
                drag: 1.0,
                lift: 0.8,
                shape: Shape::Glow,
                flags: flags::ADDITIVE | flags::FLICKER,
                spin,
                seed,
                ..Particle::default()
            });
        }
    }

    /// The light a regiment (one the viewer sees) gives off at night (its
    /// torches, or the Brood's own glow), shining from `pos`: `color` (sRGB),
    /// as wide as `radius` tiles, `strength` of a bright fire (0 to about
    /// 1.5), flickering by `seed`.
    pub fn regiment_light(
        &mut self,
        pos: Vec3,
        color: [u8; 3],
        radius: f32,
        strength: f32,
        seed: u8,
    ) {
        self.glow(Glow {
            pos,
            color,
            radius,
            strength,
            needs_dark: true,
            seed: Some(seed),
            placed: true,
        });
    }

    /// A fire's light from `pos`, `radius` tiles round, at `strength` (0 to
    /// about 1.5), shining only in the dark: for a fire with no flames of
    /// its own big enough to light the ground round it, such as a burning
    /// building's.
    pub fn fire_light(&mut self, pos: Vec3, radius: f32, strength: f32) {
        self.heat(pos, radius * 0.4, (strength * 0.7).min(1.0));
        self.glow(Glow {
            pos,
            color: [255, 140, 50],
            radius,
            strength,
            needs_dark: true,
            seed: None,
            placed: false,
        });
    }

    /// Sparks of ash and ember that float up and away from a fire at `pos`,
    /// glowing orange and going out.
    pub fn embers(&mut self, pos: Vec3, spread: f32, amount: f32) {
        for _ in 0..self.count(amount) {
            let at = self.rng.disc() * spread;
            let up = self.rng.between(0.6, 1.8);
            self.out.push(Particle {
                pos: pos + Vec3::new(at.x, 0.1, at.y),
                vel: Vec3::new(self.rng.between(-0.4, 0.4), up, self.rng.between(-0.4, 0.4)),
                life: self.rng.between(1.8, 4.0),
                size: [0.035, 0.015],
                color: [255, 150, 50, 255],
                color_end: [200, 40, 10, 0],
                drag: 0.5,
                lift: 0.5,
                shape: Shape::Glow,
                flags: flags::ADDITIVE | flags::FLICKER | flags::WIND | self.fire_flag(),
                seed: self.rng.byte(),
                ..Particle::default()
            });
        }
    }

    // ------------------------------------------------------------ blows

    /// Sparks flying from steel on steel at `pos`, mostly along `dir` (unit,
    /// any plane).
    pub fn sparks(&mut self, pos: Vec3, dir: Vec3, amount: f32) {
        for _ in 0..self.count(amount) {
            let v = (dir.normalize_or_zero() * 0.6 + self.rng.direction()).normalize_or_zero()
                * self.rng.between(2.5, 6.5);
            self.out.push(Particle {
                pos,
                vel: v,
                life: self.rng.between(0.25, 0.55),
                size: [0.05, 0.02],
                color: [255, 238, 170, 255],
                color_end: [255, 110, 30, 0],
                gravity: 9.0,
                drag: 0.9,
                shape: Shape::Streak,
                // Plain light, as Standard draws it: through the fire ramp a spark
                // turned orange and its tail was torn off short, and a spark is
                // how a player sees where the melee is.
                flags: flags::STRETCH | flags::ADDITIVE,
                seed: self.rng.byte(),
                ..Particle::default()
            });
        }
        if amount >= 4.0 {
            self.flash(pos, [255, 214, 140], 1.4, 1.4, 0.16, 0.0);
        }
    }

    /// Chips and clods thrown up at `pos`: stone, earth, splinters. They
    /// fall, skid and come to rest on the ground, then fade.
    pub fn debris(&mut self, pos: Vec3, color: [u8; 3], amount: f32, power: f32) {
        for _ in 0..self.count(amount) {
            let flat = self.rng.disc() * self.rng.between(0.5, 1.0);
            let c = self.jitter(color, 0.3);
            let s = self.rng.between(0.04, 0.09);
            let spin = self.spin(60);
            self.out.push(Particle {
                pos,
                vel: Vec3::new(flat.x, self.rng.between(0.8, 2.0), flat.y) * (power * 2.0),
                life: self.rng.between(1.4, 2.6),
                size: [s, s],
                gravity: 11.0,
                drag: 0.35,
                shape: Shape::Shard,
                flags: flags::GROUND,
                spin,
                seed: self.rng.byte(),
                ..fading(c, 255)
            });
        }
    }

    /// Chips knocked off a wall at `pos` and flung back along `back` (unit,
    /// on the ground plane, toward whoever struck it): stone, splinters,
    /// bone. They fall, skid and come to rest, then fade. `size` is the
    /// biggest chip's width in tiles.
    pub fn chips(&mut self, pos: Vec3, back: Vec2, color: [u8; 3], amount: f32, size: f32) {
        for _ in 0..self.count(amount) {
            let aside = Vec2::new(-back.y, back.x) * self.rng.between(-1.4, 1.4);
            let out = back * self.rng.between(0.6, 2.6) + aside;
            let c = self.jitter(color, 0.25);
            let s = size * self.rng.between(0.4, 1.0);
            let spin = self.spin(60);
            self.out.push(Particle {
                pos,
                vel: Vec3::new(out.x, self.rng.between(1.2, 3.4), out.y),
                life: self.rng.between(1.8, 3.4),
                size: [s, s * 0.8],
                gravity: 11.0,
                drag: 0.3,
                shape: Shape::Shard,
                flags: flags::GROUND,
                spin,
                seed: self.rng.byte(),
                ..fading(c, 255)
            });
        }
    }

    /// The smoke and glow a fire-pot leaves behind it in flight, for `dt`
    /// seconds: call it every frame with the pot's position.
    pub fn trail(&mut self, pos: Vec3, dt: f32) {
        if self.sheets {
            self.sheet_trail(pos, dt);
        }
        let puffs = if self.sheets { 0.0 } else { 34.0 * dt };
        for _ in 0..self.count(puffs) {
            let at = self.rng.disc() * 0.06;
            let shade = self.rng.between(70.0, 120.0) as u8;
            let shape = self.puff();
            let (seed, spin) = (self.rng.byte(), self.spin(3));
            self.out.push(Particle {
                pos: pos + Vec3::new(at.x, 0.0, at.y),
                vel: Vec3::new(0.0, self.rng.between(0.1, 0.4), 0.0),
                life: self.rng.between(0.9, 1.6),
                size: [0.07, self.rng.between(0.22, 0.34)],
                color: [shade, shade, shade, 150],
                color_end: [shade, shade, shade, 0],
                drag: 1.2,
                lift: 0.15,
                shape,
                flags: flags::WIND,
                spin,
                seed,
                ..Particle::default()
            });
        }
        if self.rich() {
            // Fewer, bigger, white-hot at the pot: a streak of fire.
            self.tongues(pos, 0.02, 0.06..0.1, 4.0 * dt, 0.0);
        }
        let glows = if self.rich() { 5.0 } else { 16.0 };
        for _ in 0..self.count(glows * dt) {
            self.out.push(Particle {
                pos,
                vel: Vec3::new(0.0, self.rng.between(0.0, 0.3), 0.0),
                life: self.rng.between(0.2, 0.4),
                size: if self.rich() {
                    [0.14, 0.05]
                } else {
                    [0.12, 0.04]
                },
                color: [255, 170, 60, 220],
                color_end: [255, 60, 10, 0],
                shape: Shape::Glow,
                flags: flags::ADDITIVE | flags::FLICKER | self.fire_flag(),
                seed: self.rng.byte(),
                ..Particle::default()
            });
        }
    }

    /// Drops thrown from a wound at `pos` along `dir`.
    pub fn spray(&mut self, pos: Vec3, dir: Vec3, color: [u8; 3], amount: f32) {
        let mut drops = amount;
        if self.sheets && amount >= 3.0 && self.density > 0.0 {
            self.sheet_blood(pos, dir, color, amount);
            drops *= 0.4;
        }
        for _ in 0..self.count(drops) {
            let v = (dir.normalize_or_zero() + self.rng.direction() * 0.6).normalize_or_zero()
                * self.rng.between(1.2, 3.4);
            self.out.push(Particle {
                pos,
                vel: v,
                life: self.rng.between(0.35, 0.7),
                size: [0.05, 0.03],
                gravity: 9.0,
                drag: 0.6,
                shape: Shape::Streak,
                flags: flags::STRETCH,
                seed: self.rng.byte(),
                ..fading(color, 255)
            });
        }
    }

    /// Glittering crystal shards from a Choir soldier hit at `pos`.
    pub fn shards(&mut self, pos: Vec3, dir: Vec3, amount: f32) {
        let mut loose = amount;
        if self.sheets && amount >= 4.0 && self.density > 0.0 {
            self.sheet_glass(pos, dir, amount);
            loose *= 0.4;
        }
        for _ in 0..self.count(loose) {
            let v = (dir.normalize_or_zero() * 0.7 + self.rng.direction()).normalize_or_zero()
                * self.rng.between(1.0, 3.2);
            let tint = self.rng.between(0.0, 1.0);
            let s = self.rng.between(0.03, 0.06);
            let spin = self.spin(70);
            self.out.push(Particle {
                pos,
                vel: v + Vec3::Y * 0.8,
                life: self.rng.between(0.7, 1.4),
                size: [s, s * 0.6],
                color: [
                    mix(150.0, 235.0, tint) as u8,
                    mix(215.0, 190.0, tint) as u8,
                    255,
                    255,
                ],
                color_end: [120, 160, 255, 0],
                gravity: 6.0,
                drag: 0.8,
                shape: Shape::Shard,
                flags: flags::ADDITIVE | flags::FLICKER,
                spin,
                seed: self.rng.byte(),
                ..Particle::default()
            });
        }
    }

    /// Floating points of light: pale ghost-light round the dead, fireflies,
    /// pollen. They rise slowly, wander on the wind and flicker.
    pub fn motes(&mut self, centre: Vec3, spread: f32, color: [u8; 3], amount: f32) {
        for _ in 0..self.count(amount) {
            let at = self.rng.disc() * spread;
            self.out.push(Particle {
                pos: centre + Vec3::new(at.x, self.rng.between(0.0, 0.6), at.y),
                vel: Vec3::new(
                    self.rng.between(-0.15, 0.15),
                    self.rng.between(0.1, 0.4),
                    self.rng.between(-0.15, 0.15),
                ),
                life: self.rng.between(2.0, 3.8),
                size: [0.05, 0.03],
                drag: 0.6,
                lift: 0.05,
                shape: Shape::Glow,
                flags: flags::ADDITIVE | flags::FLICKER | flags::WIND,
                seed: self.rng.byte(),
                ..fading(color, 200)
            });
        }
    }

    /// Specks of pollen and dust hanging in the light over a disc of
    /// `radius` round `centre` (a place on the map, with `ground` giving the
    /// height of the land), `amount` of them: warm, tiny, drifting up
    /// and with the wind for several seconds, each flickering as it turns
    /// to the sun. They make the air visible when the camera is low.
    pub fn light_motes(
        &mut self,
        centre: Vec2,
        radius: f32,
        amount: f32,
        ground: impl Fn(Vec2) -> f32,
    ) {
        for _ in 0..self.count(amount) {
            let at = centre + self.rng.disc() * radius;
            self.out.push(Particle {
                pos: Vec3::new(at.x, ground(at) + self.rng.between(0.1, 1.8), at.y),
                vel: Vec3::new(
                    self.rng.between(-0.08, 0.08),
                    self.rng.between(0.02, 0.12),
                    self.rng.between(-0.08, 0.08),
                ),
                life: self.rng.between(5.0, 8.0),
                size: if crate::real::on() {
                    [0.02, 0.014]
                } else {
                    [0.09, 0.06]
                },
                drag: 0.8,
                shape: Shape::Glow,
                flags: flags::ADDITIVE | flags::FLICKER | flags::WIND,
                seed: self.rng.byte(),
                ..fading([255, 228, 170], if crate::real::on() { 120 } else { 230 })
            });
        }
    }

    /// Rain or snow falling over a disc of `radius` round `centre` (a place
    /// on the map, `ground` giving the land's height), `amount` of drops or
    /// flakes. Each begins up to `FALL_HEIGHT` tiles over the ground and is
    /// gone before it reaches it (a drop is a streak along its fall, a flake
    /// a soft speck that sways on the wind). Clear weather and fog drop
    /// nothing.
    pub fn precipitation(
        &mut self,
        weather: Weather,
        centre: Vec2,
        radius: f32,
        amount: f32,
        wind: Vec2,
        ground: impl Fn(Vec2) -> f32,
    ) {
        // A gale has no more business here than a breeze: a drop's lean stays
        // within what a replay's wind byte can say sensibly.
        let wind = wind.clamp_length_max(MAX_WIND);
        for _ in 0..self.count(amount) {
            // Where the drop lands; it starts upwind so the slant carries it
            // there and the disc stays evenly covered.
            let at = centre + self.rng.disc() * radius;
            let low = ground(at);
            match weather {
                Weather::Rain => {
                    // Slanted by the wind, and falling fast.
                    let fall = self.rng.between(10.0, 13.0);
                    let top = self.rng.between(0.6, 1.0) * FALL_HEIGHT;
                    let life = (top - 0.1) / fall;
                    let drift = wind * RAIN_DRIFT;
                    let from = at - drift * life;
                    self.out.push(Particle {
                        pos: Vec3::new(from.x, low + top, from.y),
                        vel: Vec3::new(drift.x, -fall, drift.y),
                        life,
                        size: [0.03, 0.03],
                        shape: Shape::Streak,
                        flags: flags::STRETCH,
                        seed: self.rng.byte(),
                        ..fading([196, 212, 232], 150)
                    });
                }
                Weather::Snow => {
                    let fall = self.rng.between(1.1, 1.9);
                    // Gone before the ring's longest life (8 s) cuts it short.
                    let top = (self.rng.between(0.4, 1.0) * FALL_HEIGHT).min(fall * 7.4);
                    let life = (top - 0.1) / fall;
                    let drift = wind * SNOW_DRIFT
                        + Vec2::new(self.rng.between(-0.3, 0.3), self.rng.between(-0.3, 0.3));
                    let from = at - drift * life;
                    self.out.push(Particle {
                        pos: Vec3::new(from.x, low + top, from.y),
                        vel: Vec3::new(drift.x, -fall, drift.y),
                        life,
                        size: [0.075, 0.06],
                        spin: self.rng.byte() as i8,
                        shape: Shape::Glow,
                        seed: self.rng.byte(),
                        ..fading([240, 244, 250], 215)
                    });
                }
                Weather::Clear | Weather::Fog => return,
            }
        }
    }

    /// Rain striking the ground: `amount` of small rings spreading over
    /// the land of a disc of `radius` round `centre`, each gone in a moment.
    pub fn splashes(
        &mut self,
        centre: Vec2,
        radius: f32,
        amount: f32,
        ground: impl Fn(Vec2) -> f32,
    ) {
        for _ in 0..self.count(amount) {
            let at = centre + self.rng.disc() * radius;
            let reach = self.rng.between(0.07, 0.12);
            self.out.push(Particle {
                pos: Vec3::new(at.x, ground(at) + 0.03, at.y),
                life: self.rng.between(0.2, 0.32),
                size: [0.012, reach],
                color: [214, 226, 240, 150],
                color_end: [214, 226, 240, 0],
                shape: Shape::Ring,
                seed: self.rng.byte(),
                ..Particle::default()
            });
        }
    }

    /// Mist lying on the water: `amount` of big, slow, pale puffs close
    /// over the places of the disc of `radius` round `centre` where `wet`
    /// holds (a river, a fen's pools and their banks), tinted `tint` (the
    /// look's own air, so it is dark at night and gold at dusk) and
    /// drifting a little with `wind`. Each try that falls on dry land
    /// makes nothing, so `amount` is how many places are tried.
    pub fn mist(
        &mut self,
        centre: Vec2,
        radius: f32,
        amount: f32,
        (tint, wind): ([u8; 3], Vec2),
        ground: impl Fn(Vec2) -> f32,
        wet: impl Fn(Vec2) -> bool,
    ) {
        for _ in 0..self.count(amount) {
            let at = centre + self.rng.disc() * radius;
            if !wet(at) {
                continue;
            }
            let c = self.jitter(tint, 0.06);
            let shape = self.puff();
            let (seed, spin) = (self.rng.byte(), self.spin(2));
            let drift = wind.clamp_length_max(MAX_WIND) * 0.08;
            self.out.push(Particle {
                pos: Vec3::new(at.x, ground(at) + self.rng.between(0.2, 0.7), at.y),
                vel: Vec3::new(
                    drift.x + self.rng.between(-0.05, 0.05),
                    0.0,
                    drift.y + self.rng.between(-0.05, 0.05),
                ),
                life: self.rng.between(6.0, 7.8),
                size: [self.rng.between(1.6, 2.4), self.rng.between(3.0, 4.2)],
                shape,
                flags: 0,
                spin,
                seed,
                ..fading(c, 120)
            });
        }
    }

    /// A bolt of lightning at a random place of the disc of `radius` round
    /// `centre` that `fits` (somewhere worth striking: on the map, in view),
    /// `top` tiles tall (see [`Effects::bolt`]). A dozen tries are made;
    /// the answer is whether one fit and the bolt was drawn.
    pub fn lightning(
        &mut self,
        centre: Vec2,
        radius: f32,
        top: f32,
        width: f32,
        ground: impl Fn(Vec2) -> f32,
        fits: impl Fn(Vec2) -> bool,
    ) -> bool {
        for _ in 0..12 {
            let at = centre + self.rng.disc() * radius;
            if fits(at) {
                self.bolt(Vec3::new(at.x, ground(at), at.y), top, width);
                return true;
            }
        }
        false
    }

    /// A bolt of lightning from the cloud over `ground` (a point on the
    /// land, `top` tiles above it) down to it: a jagged line of glowing
    /// points that pulls toward the strike and flares and fades in a
    /// third of a second, one branch off its middle, and a flash where it
    /// lands. `width` is the line's radius in tiles (a bolt seen from far
    /// up has to be wider to be seen).
    pub fn bolt(&mut self, ground: Vec3, top: f32, width: f32) {
        // Draws a path and gives back the point halfway along it.
        let path = |this: &mut Effects, from: Vec3, to: Vec3, steps: u32, wander: f32| -> Vec3 {
            let mut at = from;
            let mut halfway = from;
            for i in 0..steps {
                if i == steps / 2 {
                    halfway = at;
                }
                let left = (steps - i) as f32;
                // A step toward the end, and a sideways stumble.
                let mut next = at + (to - at) / left;
                if i + 1 < steps {
                    next.x += this.rng.between(-wander, wander);
                    next.z += this.rng.between(-wander, wander);
                }
                // Points along the step so the line has no gaps.
                for k in 0..BOLT_POINTS {
                    let pos = at.lerp(next, k as f32 / BOLT_POINTS as f32);
                    this.out.push(Particle {
                        pos,
                        life: this.rng.between(0.28, 0.4),
                        size: [width * 1.8, width * 1.2],
                        color: [214, 226, 255, 255],
                        color_end: [150, 175, 255, 0],
                        shape: Shape::Glow,
                        flags: flags::ADDITIVE,
                        seed: this.rng.byte(),
                        ..Particle::default()
                    });
                }
                at = next;
            }
            halfway
        };
        let high = ground
            + Vec3::new(
                self.rng.between(-4.0, 4.0),
                top,
                self.rng.between(-4.0, 4.0),
            );
        // A branch off the middle, reaching down and out.
        let fork = path(self, high, ground, 22, top * 0.03);
        let end = fork
            + Vec3::new(
                self.rng.between(-1.0, 1.0) * top * 0.25,
                -top * 0.3,
                self.rng.between(-1.0, 1.0) * top * 0.25,
            );
        path(self, fork, end, 8, top * 0.03);
        // The flash where it lands.
        self.out.push(Particle {
            pos: ground + Vec3::Y * 0.3,
            life: 0.45,
            size: [width * 6.0, width * 14.0],
            color: [200, 215, 255, 200],
            color_end: [150, 175, 255, 0],
            shape: Shape::Glow,
            flags: flags::ADDITIVE | flags::SOFT,
            seed: self.rng.byte(),
            ..Particle::default()
        });
    }

    /// A burning shot struck at `pos`: flames that flare up there for a
    /// moment, embers and dark smoke.
    pub fn fire_hit(&mut self, pos: Vec3) {
        if self.sheets {
            self.embers(pos, 0.2, 7.0);
            self.sheet_rocket(pos, 1.1);
            return;
        }
        self.flames(pos, 0.35, 0.4);
        self.embers(pos, 0.2, 7.0);
        self.smoke(pos, 0.4, 0.9, 0.3);
    }

    /// What a blow throws up at `pos`, flying along `dir`: sparks when it
    /// rang on armour (`armoured`), then the faction's wound. `power` is 1
    /// for an ordinary blow, more for a crushing one.
    pub fn hit(&mut self, pos: Vec3, dir: Vec3, style: HitStyle, armoured: bool, power: f32) {
        if armoured {
            self.sparks(pos, dir, 6.0 * power);
        }
        match style {
            HitStyle::Flesh => self.spray(pos, dir, [150, 20, 18], 7.0 * power),
            HitStyle::Ichor => {
                self.spray(pos, dir, ICHOR, 8.0 * power);
                self.motes(pos, 0.15, [190, 230, 80], 2.0 * power);
            }
            HitStyle::Crystal => self.shards(pos, dir, 8.0 * power),
            HitStyle::Ghost => self.motes(pos, 0.2, GHOST, 6.0 * power),
            HitStyle::Ember => {
                self.embers(pos, 0.15, 8.0 * power);
                self.sparks(pos, dir, 3.0 * power);
            }
        }
    }
}

/// A particle that fades to nothing from `rgb` at opacity `alpha`, to build
/// the rest of it on.
fn fading(rgb: [u8; 3], alpha: u8) -> Particle {
    Particle {
        color: [rgb[0], rgb[1], rgb[2], alpha],
        color_end: [rgb[0], rgb[1], rgb[2], 0],
        ..Particle::default()
    }
}

/// Glowing points to a step of a lightning bolt's path.
const BOLT_POINTS: u32 = 8;

/// How far rain and snow lean with the wind: tiles a second of sideways
/// travel for each tile a second of wind (a rain drop is fast, so the wind
/// bends its path more than it moves it).
const RAIN_DRIFT: f32 = 2.5;
const SNOW_DRIFT: f32 = 1.5;
/// The strongest wind (tiles a second) rain and snow lean to; the
/// simulation's own winds stay inside it.
const MAX_WIND: f32 = 2.0;

/// How high above the ground rain and snow begin to fall, in tiles.
pub const FALL_HEIGHT: f32 = 14.0;

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn brighten(c: [u8; 3], k: f32) -> [u8; 3] {
    c.map(|v| (f32::from(v) * k).min(255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The marks draw their chances from a stream of their own: the particles
    /// are the same whether marks are kept or not, and Standard draws nothing
    /// for them.
    #[test]
    fn marks_do_not_change_the_particles() {
        let run = |tier| {
            let mut fx = Effects::new(7);
            fx.set_tier(Tier::Standard);
            fx.set_marks_tier(tier);
            let p = Vec3::new(10.0, 2.0, 10.0);
            for _ in 0..40 {
                fx.stamp(StampKind::Foot, p, Vec2::X, 0.3);
                let _ = fx.mark_chance(0.5);
                fx.ground_fire(p, 1.0, 1.0, 0.5);
                fx.footstep(p, Vec2::X, 3.0, DUST);
                fx.dust_burst(p, 2.0, 12.0, DUST);
            }
            (fx.take(), fx.take_stamps().len())
        };
        let (plain, none) = run(Tier::Standard);
        let (marked, some) = run(Tier::Ultra);
        assert_eq!(none, 0);
        assert!(some > 0);
        assert_eq!(plain.len(), marked.len());
        assert!(
            plain
                .iter()
                .zip(&marked)
                .all(|(a, b)| a.pos == b.pos && a.vel == b.vel)
        );
    }

    fn all_recipes(fx: &mut Effects) {
        let p = Vec3::new(10.0, 2.0, 10.0);
        fx.footstep(p, Vec2::X, 3.0, DUST);
        fx.dust_burst(p, 2.0, 12.0, DUST);
        fx.dust_cloud(p, 1.0, 6.0, DUST);
        fx.smoke(p, 1.0, 0.8, 0.5);
        fx.flames(p, 1.0, 0.5);
        fx.embers(p, 0.5, 10.0);
        fx.sparks(p, Vec3::X, 10.0);
        fx.debris(p, [120, 110, 100], 10.0, 1.0);
        fx.chips(p, Vec2::X, [120, 110, 100], 10.0, 0.1);
        fx.trail(p, 0.5);
        fx.torch(p, 0.5);
        fx.ground_fire(p, 1.0, 1.0, 0.5);
        fx.blast(p, 2.0);
        fx.spray(p, Vec3::X, [150, 20, 20], 10.0);
        fx.shards(p, Vec3::X, 10.0);
        fx.motes(p, 1.0, [150, 230, 230], 10.0);
        fx.light_motes(Vec2::new(10.0, 10.0), 5.0, 10.0, |_| 2.0);
        for style in [
            HitStyle::Flesh,
            HitStyle::Ichor,
            HitStyle::Crystal,
            HitStyle::Ghost,
            HitStyle::Ember,
        ] {
            fx.hit(p, Vec3::X, style, true, 1.0);
        }
    }

    #[test]
    fn every_recipe_makes_sane_particles() {
        for tier in [Tier::Standard, Tier::High, Tier::Ultra] {
            let mut fx = Effects::new(7);
            fx.set_tier(tier);
            all_recipes(&mut fx);
            let particles = fx.take();
            assert!(particles.len() > 100);
            assert!(fx.take().is_empty());
            for p in &particles {
                assert!(p.pos.is_finite() && p.vel.is_finite(), "{p:?}");
                assert!(p.life > 0.05 && p.life < 10.0, "{p:?}");
                assert!(p.size[0] > 0.0 && p.size[1] > 0.0, "{p:?}");
                assert!(p.drag >= 0.0 && p.gravity >= 0.0, "{p:?}");
                // Everything fades out by its end.
                assert_eq!(p.color_end[3], 0, "{p:?}");
            }
        }
    }

    #[test]
    fn density_thins_and_zero_makes_nothing() {
        let count = |density: f32| {
            let mut fx = Effects::new(3);
            fx.set_density(density);
            for _ in 0..200 {
                fx.sparks(Vec3::ZERO, Vec3::X, 4.0);
            }
            fx.take().len()
        };
        assert_eq!(count(0.0), 0);
        let (full, half) = (count(1.0), count(0.5));
        assert_eq!(full, 800);
        assert!((350..450).contains(&half), "half density made {half}");
    }

    #[test]
    fn the_same_seed_makes_the_same_particles() {
        let run = || {
            let mut fx = Effects::new(99);
            all_recipes(&mut fx);
            fx.take()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn the_generator_covers_its_range() {
        let mut rng = Rng::new(1);
        let samples: Vec<f32> = (0..1000).map(|_| rng.unit()).collect();
        assert!(samples.iter().all(|v| (0.0..1.0).contains(v)));
        let mean = samples.iter().sum::<f32>() / 1000.0;
        assert!((0.45..0.55).contains(&mean), "mean {mean}");
        assert!((rng.direction().length() - 1.0).abs() < 1e-4);
        assert!(rng.disc().length() <= 1.0);
    }

    fn fall(weather: Weather, amount: f32) -> Vec<Particle> {
        let mut fx = Effects::default();
        fx.precipitation(
            weather,
            Vec2::new(50.0, 50.0),
            10.0,
            amount,
            Vec2::ZERO,
            |_| 3.0,
        );
        fx.take()
    }

    #[test]
    fn rain_and_snow_fall_and_clear_air_and_fog_do_not() {
        assert!(fall(Weather::Rain, 200.0).len() >= 190);
        assert!(fall(Weather::Snow, 200.0).len() >= 190);
        assert!(fall(Weather::Clear, 200.0).is_empty());
        assert!(fall(Weather::Fog, 200.0).is_empty());
    }

    #[test]
    fn drops_and_flakes_are_gone_before_they_reach_the_ground() {
        for weather in [Weather::Rain, Weather::Snow] {
            for p in fall(weather, 300.0) {
                assert!(p.vel.y < 0.0);
                let end = p.pos.y + p.vel.y * p.life;
                assert!(end >= 3.0, "{weather:?}: ends at {end}");
                assert!(p.pos.y <= 3.0 + FALL_HEIGHT);
                assert!(p.life > 0.0 && p.life <= 8.0, "{weather:?}: {}", p.life);
                // It lands inside the disc it was asked for.
                let land = Vec2::new(p.pos.x + p.vel.x * p.life, p.pos.z + p.vel.z * p.life);
                assert!(land.distance(Vec2::new(50.0, 50.0)) <= 10.01);
            }
        }
    }

    #[test]
    fn splashes_are_short_rings_on_the_ground_inside_the_disc() {
        let mut fx = Effects::default();
        fx.splashes(Vec2::new(50.0, 50.0), 8.0, 200.0, |_| 3.0);
        let splashes = fx.take();
        assert!(splashes.len() >= 190);
        for p in splashes {
            assert_eq!(p.shape, Shape::Ring);
            assert!(p.life < 0.4 && p.pos.y > 3.0 && p.pos.y < 3.1);
            assert!(p.size[1] > p.size[0], "a splash spreads");
            assert!(Vec2::new(p.pos.x, p.pos.z).distance(Vec2::new(50.0, 50.0)) <= 8.01);
        }
    }

    #[test]
    fn the_wind_leans_rain_and_snow_its_way() {
        let fall = |weather, wind| {
            let mut fx = Effects::default();
            fx.precipitation(weather, Vec2::ZERO, 10.0, 200.0, wind, |_| 0.0);
            let drops = fx.take();
            assert!(drops.len() >= 190, "{weather:?}");
            drops
        };
        let lean = |drops: &[Particle], along: fn(&Particle) -> f32| {
            drops.iter().map(|p| along(p) / -p.vel.y).sum::<f32>() / drops.len() as f32
        };
        let x: fn(&Particle) -> f32 = |p| p.vel.x;
        let z: fn(&Particle) -> f32 = |p| p.vel.z;
        for weather in [Weather::Rain, Weather::Snow] {
            let calm = fall(weather, Vec2::ZERO);
            let east = fall(weather, Vec2::new(1.0, 0.0));
            let west = fall(weather, Vec2::new(-1.0, 0.0));
            let south = fall(weather, Vec2::new(0.0, 1.0));
            assert!(lean(&east, x) > lean(&calm, x) + 0.05, "{weather:?}");
            assert!(lean(&west, x) < lean(&calm, x) - 0.05, "{weather:?}");
            assert!(lean(&south, z) > lean(&calm, z) + 0.05, "{weather:?}");
            assert!(lean(&south, x).abs() < 0.1, "{weather:?}");
            // Snow is no longer pushed by anything but the simulation's wind.
            assert!(calm.iter().all(|p| p.flags & flags::WIND == 0));
        }
        // A lobby's rain wind (10, 4 sixteenths) is the slant it always had.
        let mut fx = Effects::default();
        fx.precipitation(
            Weather::Rain,
            Vec2::ZERO,
            10.0,
            50.0,
            Vec2::new(0.625, 0.25),
            |_| 0.0,
        );
        let drops = fx.take();
        assert!(!drops.is_empty());
        assert!(drops.iter().all(|p| (p.vel.x - 1.5625).abs() < 1e-3));
    }

    #[test]
    fn mist_lies_low_over_wet_ground_only() {
        let mut fx = Effects::default();
        let wet = |p: Vec2| p.x < 50.0;
        fx.mist(
            Vec2::new(50.0, 50.0),
            20.0,
            400.0,
            ([200, 210, 220], Vec2::new(2.0, 0.0)),
            |_| 2.0,
            wet,
        );
        let puffs = fx.take();
        assert!(puffs.len() > 100 && puffs.len() < 300, "{}", puffs.len());
        for p in &puffs {
            assert!(p.pos.x < 50.0);
            assert!(p.pos.y > 2.0 && p.pos.y < 2.8, "{}", p.pos.y);
            assert!(p.life <= 8.0);
            assert!(p.size[1] > p.size[0] && p.size[1] >= 3.0, "it spreads");
            assert!(p.vel.x > 0.08, "it drifts downwind");
        }
    }

    #[test]
    fn a_slanted_fall_still_lands_inside_the_disc() {
        for weather in [Weather::Rain, Weather::Snow] {
            let mut fx = Effects::default();
            fx.precipitation(
                weather,
                Vec2::new(20.0, 20.0),
                10.0,
                300.0,
                Vec2::new(1.5, -1.0),
                |_| 0.0,
            );
            let drops = fx.take();
            assert!(drops.len() >= 280);
            for p in drops {
                // Where it would land, if it were left to fall.
                let t = p.pos.y / -p.vel.y;
                let land = Vec2::new(p.pos.x + p.vel.x * t, p.pos.z + p.vel.z * t);
                assert!(land.distance(Vec2::new(20.0, 20.0)) <= 10.5, "{weather:?}");
            }
        }
    }

    #[test]
    fn a_gale_leans_no_further_than_the_cap() {
        let mut fx = Effects::default();
        fx.precipitation(
            Weather::Rain,
            Vec2::ZERO,
            10.0,
            100.0,
            Vec2::new(8.0, 0.0),
            |_| 0.0,
        );
        let drops = fx.take();
        assert!(!drops.is_empty());
        assert!(
            drops
                .iter()
                .all(|p| p.vel.x <= MAX_WIND * RAIN_DRIFT + 1e-3)
        );
    }

    #[test]
    fn a_bolt_runs_from_the_cloud_to_the_ground_and_flashes_where_it_lands() {
        let mut fx = Effects::default();
        fx.bolt(Vec3::new(30.0, 2.0, 40.0), 40.0, 0.2);
        let parts = fx.take();
        assert!(parts.len() > 200 && parts.len() < 300, "{}", parts.len());
        assert!(
            parts
                .iter()
                .all(|p| p.life <= 0.5 && p.flags & flags::ADDITIVE != 0)
        );
        let top = parts.iter().map(|p| p.pos.y).fold(0.0, f32::max);
        assert!(top > 38.0, "{top}");
        // The line comes down into the strike.
        assert!(parts.iter().filter(|p| p.pos.y < 3.0).count() >= 2);
        let flash = parts.last().unwrap();
        assert!(flash.size[1] > 1.5 && (flash.pos.x - 30.0).abs() < 1e-3);
        // Nothing underground.
        assert!(parts.iter().all(|p| p.pos.y > 1.9));
        // The branch leaves the main line rather than hanging in the air:
        // every point has another within a step of it.
        let step = 40.0 / 22.0 * 1.5;
        for (i, p) in parts[..parts.len() - 1].iter().enumerate() {
            let near = parts
                .iter()
                .enumerate()
                .any(|(j, q)| i != j && q.pos.distance(p.pos) < step / BOLT_POINTS as f32 * 2.5);
            assert!(near, "point {i} floats alone");
        }
    }

    #[test]
    fn the_bolt_the_disc_picks_stands_on_the_land_it_strikes() {
        let mut fx = Effects::default();
        let slope = |p: Vec2| p.x * 0.5;
        for _ in 0..20 {
            assert!(fx.lightning(Vec2::new(40.0, 40.0), 20.0, 30.0, 0.1, slope, |_| true));
        }
        let parts = fx.take();
        // Each flash (the last particle of a bolt) sits on its own ground.
        for flash in parts.chunks(parts.len() / 20).map(|c| c.last().unwrap()) {
            assert!((flash.pos.y - 0.3 - slope(Vec2::new(flash.pos.x, flash.pos.z))).abs() < 1e-3);
        }
    }

    #[test]
    fn a_strike_only_lands_where_it_fits_and_is_skipped_when_nowhere_does() {
        let mut fx = Effects::default();
        let east = |p: Vec2| p.x > 45.0;
        for _ in 0..20 {
            assert!(fx.lightning(Vec2::new(40.0, 40.0), 20.0, 30.0, 0.1, |_| 0.0, east));
        }
        for p in fx.take().iter().filter(|p| p.size[1] > 1.0) {
            assert!(p.pos.x > 45.0, "{}", p.pos.x);
        }
        assert!(!fx.lightning(Vec2::new(40.0, 40.0), 20.0, 30.0, 0.1, |_| 0.0, |_| false));
        assert!(fx.take().is_empty());
    }

    #[test]
    fn a_thin_graphics_density_thins_the_fall() {
        let mut fx = Effects::default();
        fx.set_density(0.25);
        fx.precipitation(Weather::Rain, Vec2::ZERO, 10.0, 400.0, Vec2::ZERO, |_| 0.0);
        let n = fx.take().len();
        assert!((60..=140).contains(&n), "{n}");
    }

    #[test]
    fn lamps_and_flames_record_a_glow_each_time_and_it_is_handed_over_once() {
        let mut fx = Effects::default();
        fx.lamp(Vec3::new(5.0, 1.0, 5.0), [255, 200, 120], 0.13, 0.5, 0.016);
        fx.flames(Vec3::new(8.0, 1.0, 8.0), 0.5, 0.016);
        let glows = fx.take_glows();
        assert_eq!(glows.len(), 2);
        assert_eq!(glows[0].strength, 0.5);
        assert!(!glows[0].needs_dark && glows[1].needs_dark);
        assert!(glows[1].pos.y > 1.0, "a fire's light is above its base");
        assert!(glows[1].radius > glows[0].radius);
        assert!(fx.take_glows().is_empty());
    }

    #[test]
    fn a_torch_is_a_flame_with_no_light_of_its_own_and_a_regiments_light_is_one_glow() {
        let mut fx = Effects::default();
        for _ in 0..200 {
            fx.torch(Vec3::new(3.0, 1.0, 3.0), 0.1);
        }
        assert!(fx.take().len() > 100, "a torch burns with flame particles");
        assert!(
            fx.take_glows().is_empty(),
            "a crowd of torches adds no lights"
        );
        for _ in 0..30 {
            fx.regiment_light(Vec3::new(3.0, 1.5, 3.0), [255, 160, 70], 7.0, 0.8, 9);
        }
        let glows = fx.take_glows();
        assert_eq!(glows.len(), 1);
        assert!(glows[0].needs_dark && glows[0].radius == 7.0);
    }

    #[test]
    fn a_caller_that_never_takes_glows_does_not_grow_the_list() {
        let mut fx = Effects::default();
        for i in 0..10_000 {
            fx.flames(Vec3::new(i as f32, 0.0, 0.0), 0.4, 0.016);
        }
        assert!(fx.take_glows().len() <= 256);
    }

    #[test]
    fn a_crowd_at_one_flame_is_one_glow_and_cannot_crowd_out_a_lamp() {
        let mut fx = Effects::default();
        for _ in 0..300 {
            fx.flames(Vec3::new(5.0, 0.0, 5.0), 0.2, 0.016);
        }
        fx.flames(Vec3::new(5.1, 0.0, 5.0), 0.5, 0.016);
        fx.lamp(
            Vec3::new(20.0, 1.0, 20.0),
            [255, 200, 120],
            0.13,
            1.0,
            0.016,
        );
        let glows = fx.take_glows();
        assert_eq!(glows.len(), 2);
        assert_eq!(glows[0].strength, 1.0, "the stronger flame stayed");
        assert!(!glows[1].needs_dark);
    }

    fn made(tier: Tier, recipe: impl Fn(&mut Effects)) -> Vec<Particle> {
        let mut fx = Effects::new(11);
        fx.set_tier(tier);
        recipe(&mut fx);
        fx.take()
    }

    #[test]
    fn standard_makes_the_plain_fire_and_nothing_new() {
        let p = Vec3::new(10.0, 2.0, 10.0);
        let all = |fx: &mut Effects| {
            for _ in 0..40 {
                all_recipes(fx);
            }
        };
        let mut fx = Effects::new(5);
        all(&mut fx);
        for p in fx.take() {
            assert_eq!(p.flags & (flags::FIRE | flags::EMBER), 0, "{p:?}");
            assert!((p.shape as u8) < 8, "{p:?}");
        }
        assert!(fx.take_flashes().is_empty() && fx.take_heats().is_empty());
        let _ = p;
    }

    #[test]
    fn high_and_ultra_make_fewer_bigger_fire_that_the_shader_ramps() {
        let p = Vec3::new(10.0, 2.0, 10.0);
        let flames = |fx: &mut Effects| {
            for _ in 0..30 {
                fx.flames(p, 1.0, 1.0 / 30.0);
            }
        };
        let std = made(Tier::Standard, flames);
        let high = made(Tier::High, flames);
        assert!(high.len() < std.len(), "{} {}", high.len(), std.len());
        assert!(
            high.iter()
                .all(|q| q.flags & flags::FIRE != 0 && q.flags & flags::ADDITIVE != 0)
        );
        assert!(high.iter().any(|q| Shape::TONGUES.contains(&q.shape)));
        let mean = |v: &[Particle]| v.iter().map(|q| q.size[0]).sum::<f32>() / v.len() as f32;
        assert!(mean(&high) > mean(&std));
        // A fire particle's colour is its heat: green starts high and cools.
        assert!(high.iter().all(|q| q.color[1] > q.color_end[1]));
    }

    /// The screen a fire covers, in tile-seconds (each particle's quad,
    /// 4 r^2 averaged over its shrinking, times its life), made in `secs`
    /// seconds of a recipe at 30 frames a second.
    fn covered(tier: Tier, secs: f32, recipe: impl Fn(&mut Effects, f32)) -> f32 {
        let mut total = 0.0;
        for seed in 1..=40 {
            let mut fx = Effects::new(seed);
            fx.set_tier(tier);
            for _ in 0..(secs * 30.0) as usize {
                recipe(&mut fx, 1.0 / 30.0);
            }
            total += fx
                .take()
                .iter()
                .filter(|q| q.flags & flags::ADDITIVE != 0 && q.shape != Shape::Streak)
                .map(|q| {
                    let (a, b) = (q.size[0], q.size[1]);
                    q.life * 4.0 * (a * a + a * b + b * b) / 3.0
                })
                .sum::<f32>();
        }
        total / 40.0 / secs
    }

    #[test]
    fn high_fire_covers_no_more_screen_than_standards() {
        let p = Vec3::new(10.0, 2.0, 10.0);
        type Recipe<'a> = (&'a str, &'a dyn Fn(&mut Effects, f32));
        let recipes: [Recipe; 6] = [
            ("flames 1", &|fx, dt| fx.flames(p, 1.0, dt)),
            ("flames 0.5", &|fx, dt| fx.flames(p, 0.5, dt)),
            ("ground fire", &|fx, dt| fx.ground_fire(p, 1.0, 1.0, dt)),
            ("torch", &|fx, dt| fx.torch(p, dt)),
            ("trail", &|fx, dt| fx.trail(p, dt)),
            ("blasts", &|fx, _| fx.blast(p, 2.0)),
        ];
        let mut bad = Vec::new();
        for (name, recipe) in recipes {
            // A blast goes off once a frame here: 30 a second, as a measure.
            let secs = 3.0;
            let std = covered(Tier::Standard, secs, recipe);
            for tier in [Tier::High, Tier::Ultra] {
                let rich = covered(tier, secs, recipe);
                eprintln!(
                    "{name} {tier:?}: {rich:.2} against {std:.2} = {:.2}",
                    rich / std
                );
                if rich > std * 1.25 || rich < std * 0.4 {
                    bad.push(format!("{name} {tier:?}: {rich} against {std}"));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn the_smoke_of_high_is_fewer_bigger_and_born_in_the_fire() {
        let smoke = |fx: &mut Effects| {
            for _ in 0..30 {
                fx.smoke(Vec3::ZERO, 1.0, 0.8, 1.0 / 30.0);
            }
        };
        let (std, high) = (made(Tier::Standard, smoke), made(Tier::High, smoke));
        assert!(high.len() < std.len());
        assert!(high.iter().all(|q| q.flags & flags::EMBER != 0));
        assert!(std.iter().all(|q| q.flags & flags::EMBER == 0));
    }

    #[test]
    fn a_fires_smoke_is_dark_and_dense_and_ordinary_smoke_is_not() {
        let smoke = |dark: f32| {
            made(Tier::High, |fx: &mut Effects| {
                for _ in 0..60 {
                    fx.smoke(Vec3::ZERO, 1.0, dark, 1.0 / 30.0);
                }
            })
        };
        let (fire, hearth) = (smoke(0.85), smoke(0.05));
        assert!(!fire.is_empty() && !hearth.is_empty());
        for p in &fire {
            assert_ne!(p.flags & flags::SOOT, 0, "{p:?}");
            assert_eq!(p.flags & flags::ADDITIVE, 0);
            // Charcoal at the foot, lighter and thinner with height, and
            // opaque where it is born.
            assert!(p.color[0] < 90 && p.color_end[0] > p.color[0] + 30, "{p:?}");
            assert_eq!(p.color[3], 255);
        }
        assert!(hearth.iter().all(|p| p.flags & flags::SOOT == 0));
        // Fire soot is born about 0.4 of the puff's size above the ground
        // (size is 1.0 here); hearth and Standard smoke are born on it.
        assert!(
            fire.iter().all(|p| (p.pos.y - 0.4).abs() < 1e-4),
            "{:?}",
            fire.iter().map(|p| p.pos.y).collect::<Vec<_>>()
        );
        assert!(hearth.iter().all(|p| p.pos.y == 0.0));
        // No more cover than Standard's column: count times radius squared.
        let cover =
            |v: &[Particle]| -> f32 { v.iter().map(|p| p.size[1] * p.size[1]).sum::<f32>() };
        let std = made(Tier::Standard, |fx: &mut Effects| {
            for _ in 0..60 {
                fx.smoke(Vec3::ZERO, 1.0, 0.85, 1.0 / 30.0);
            }
        });
        assert!(
            cover(&fire) <= cover(&std) * 1.25,
            "{} {}",
            cover(&fire),
            cover(&std)
        );
        // Standard's output is unchanged: born on the ground, even for fire.
        assert!(!std.is_empty() && std.iter().all(|p| p.pos.y == 0.0));
    }

    #[test]
    fn flashes_are_ultras_and_a_shock_ring_is_highs_too() {
        let at = Vec3::new(4.0, 1.0, 4.0);
        let blast = |tier| {
            let mut fx = Effects::new(2);
            fx.set_tier(tier);
            fx.blast(at, 2.0);
            fx.take_flashes()
        };
        assert!(blast(Tier::Standard).is_empty());
        let high = blast(Tier::High);
        assert_eq!(high.len(), 1);
        assert!(high[0].shock > 0.0);
        // High keeps a flash only for its ring; a spark's flash is Ultra's.
        let sparks = |tier| {
            let mut fx = Effects::new(2);
            fx.set_tier(tier);
            fx.sparks(at, Vec3::X, 6.0);
            fx.take_flashes().len()
        };
        assert_eq!(sparks(Tier::High), 0);
        assert_eq!(sparks(Tier::Ultra), 1);
    }

    #[test]
    fn fires_report_their_heat_and_close_ones_are_one_source() {
        let mut fx = Effects::new(2);
        fx.set_tier(Tier::High);
        fx.flames(Vec3::new(3.0, 0.0, 3.0), 1.0, 0.1);
        fx.flames(Vec3::new(3.2, 0.0, 3.0), 0.5, 0.1);
        fx.flames(Vec3::new(9.0, 0.0, 3.0), 0.8, 0.1);
        let heats = fx.take_heats();
        assert_eq!(heats.len(), 2);
        assert!(heats.iter().all(|h| h.strength > 0.0 && h.radius > 0.0));
    }
}
