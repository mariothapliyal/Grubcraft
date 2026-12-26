//! What towers and war machines throw, in the realistic look, by faction: the
//! Clans' rockets and fire-pots, the Concord's bone shot, the Brood's gobs of
//! acid and the Choir's glass, each with its model, the band it draws behind it
//! in the air and the way it bursts. Without it (the painted look, or a weak
//! machine) the boxes and arrows of before are drawn.
//!
//! Only a picture: the simulation knows arrows, bolts and blasts.

use gc_data::Faction;
use gc_render::{Band, Effects, Ribbon, StampKind};
use gc_sim::structures::TowerShot;
use glam::{Vec2, Vec3};

use crate::art::Art;
use crate::props::{self, Prop};
use crate::spells::{ACID, GHOST, GLASS, ICE};

type Rgb = [u8; 3];

const BONE: Rgb = [214, 204, 178];

/// One kind of shot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Missile {
    /// An ordinary arrow: of these a volley is drawn, and they stick.
    #[default]
    Arrow,
    /// A tower's great bolt.
    Bolt,
    /// The Brood's, a barbed spine.
    Harpoon,
    Rocket,
    FirePot,
    Stone,
    Bone,
    Acid,
    Glass,
    /// The small shot of Brood and Choir soldiers.
    Spit,
    Splinter,
}

impl Missile {
    pub const ALL: [Missile; 11] = [
        Missile::Arrow,
        Missile::Bolt,
        Missile::Harpoon,
        Missile::Rocket,
        Missile::FirePot,
        Missile::Stone,
        Missile::Bone,
        Missile::Acid,
        Missile::Glass,
        Missile::Spit,
        Missile::Splinter,
    ];

    /// What a regiment of `faction` shoots: a war machine (`heavy`), which
    /// throws fire if it `burns`, or soldiers.
    pub fn of(faction: Faction, heavy: bool, burns: bool) -> Missile {
        match (faction, heavy) {
            (Faction::EmberClans, true) if burns => Missile::Rocket,
            (Faction::EmberClans, true) => Missile::Stone,
            (Faction::CarrionConcord, true) => Missile::Bone,
            (Faction::Brood, true) => Missile::Acid,
            (Faction::Choir, true) => Missile::Glass,
            (Faction::Brood, false) => Missile::Spit,
            (Faction::Choir, false) => Missile::Splinter,
            _ => Missile::Arrow,
        }
    }

    /// What a tower of `faction` shoots.
    pub fn of_tower(faction: Faction, shot: TowerShot) -> Missile {
        match (shot, faction) {
            (TowerShot::Arrows, _) => Missile::of(faction, false, false),
            (TowerShot::Bolt, Faction::Choir) | (TowerShot::Blast, Faction::Choir) => {
                Missile::Glass
            }
            (TowerShot::Bolt, Faction::Brood) => Missile::Harpoon,
            (TowerShot::Bolt, _) => Missile::Bolt,
            (TowerShot::Blast, Faction::EmberClans) => Missile::FirePot,
            (TowerShot::Blast, _) => Missile::of(faction, true, true),
        }
    }

    /// The name of its model.
    pub fn model(self) -> &'static str {
        match self {
            Missile::Arrow => "Shots",
            Missile::Bolt => "Shots Ballista Bolt",
            Missile::Harpoon => "Shots Harpoon",
            Missile::Rocket => "Shots Rocket",
            Missile::FirePot => "Shots Fire Pot",
            Missile::Stone => "Shots Stone",
            Missile::Bone => "Shots Bone Shot",
            Missile::Acid | Missile::Spit => "Shots Acid Glob",
            Missile::Glass | Missile::Splinter => "Shots Glass Shard",
        }
    }

    /// How much larger than its model it is drawn: a war machine's shot is
    /// seen from as high as its target is.
    pub fn scale(self) -> f32 {
        match self {
            Missile::Arrow | Missile::Bolt | Missile::Harpoon => 1.0,
            Missile::Rocket => 1.7,
            Missile::FirePot | Missile::Stone | Missile::Bone => 1.4,
            Missile::Acid | Missile::Glass => 1.8,
            Missile::Spit => 0.45,
            Missile::Splinter => 0.6,
        }
    }

    /// Whether many are drawn for a volley and stick where they fall.
    pub fn is_light(self) -> bool {
        matches!(self, Missile::Arrow | Missile::Spit | Missile::Splinter)
    }

    /// Whether it is a tower's great bolt, of whatever make.
    pub fn is_bolt(self) -> bool {
        matches!(self, Missile::Bolt | Missile::Harpoon)
    }

    /// Whether it leaves arrows standing where it fell.
    pub fn sticks(self) -> bool {
        self == Missile::Arrow
    }

    /// Whether it points along its way, not tumbling as it goes.
    pub fn points(self) -> bool {
        !matches!(self, Missile::Stone | Missile::Bone | Missile::FirePot)
    }

    /// How many of a war machine's `shots` are drawn.
    pub fn drawn(self, shots: u16) -> usize {
        match self {
            Missile::Bolt | Missile::Harpoon | Missile::FirePot => 1,
            Missile::Rocket => usize::from(shots).clamp(1, 6),
            _ => usize::from(shots).clamp(1, 3),
        }
    }

    /// The band behind it: its kind, half its width, its colours, how many
    /// seconds of the way it covers, and how bright it is.
    #[allow(clippy::type_complexity)]
    fn wake(self) -> Option<(Band, f32, (Rgb, Rgb), f32, f32)> {
        Some(match self {
            Missile::Rocket => (
                Band::Pillar,
                0.36,
                ([255, 96, 20], [255, 214, 130]),
                0.16,
                1.0,
            ),
            Missile::FirePot => (
                Band::Pillar,
                0.4,
                ([255, 84, 16], [255, 196, 96]),
                0.13,
                0.9,
            ),
            Missile::Stone => (
                Band::Wisp,
                0.3,
                ([150, 140, 126], [186, 178, 164]),
                0.3,
                0.55,
            ),
            Missile::Bone => (Band::Wisp, 0.36, (GHOST, [186, 255, 214]), 0.42, 0.9),
            Missile::Acid => (Band::Wisp, 0.4, (ACID, [206, 255, 96]), 0.34, 0.95),
            Missile::Glass => (Band::Beam, 0.24, (ICE, GLASS), 0.3, 0.95),
            Missile::Bolt | Missile::Harpoon => (
                Band::Wisp,
                0.12,
                ([200, 196, 188], [230, 228, 220]),
                0.2,
                0.45,
            ),
            _ => return None,
        })
    }

    /// Draw it as `model`, `t` (0 to 1) of the way along `place`, over
    /// `ground`: `dir` is where it was shot, and `turn` how far it has
    /// tumbled if it does.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        self,
        art: &mut Art,
        model: usize,
        place: impl Fn(f32) -> Vec3,
        t: f32,
        ground: impl Fn(Vec2) -> f32,
        dir: Vec2,
        turn: f32,
    ) {
        let (here, a, b) = (place(t), place(t - 0.02), place(t + 0.02));
        let at = Vec2::new(here.x, here.z);
        let along = Vec2::new(b.x - a.x, b.z - a.z);
        let (facing, pitch) = if self.points() {
            (along.normalize_or(dir), (b.y - a.y).atan2(along.length()))
        } else {
            (Vec2::from_angle(turn), 0.0)
        };
        let floor = ground(at);
        let prop = Prop {
            facing,
            pitch,
            lift: here.y - floor,
            scale: self.scale(),
            ..Prop::at(at)
        };
        props::put(art, model, prop, floor);
    }

    /// What it draws and drops behind it this frame. `place` is where it is
    /// any seconds before now, on its way.
    pub fn fly(
        self,
        fx: &mut Effects,
        place: impl Fn(f32) -> Vec3,
        now: f32,
        dt: f32,
    ) -> Option<Ribbon> {
        let (head, (band, half, (color, heart), covers, strength)) = (place(0.0), self.wake()?);
        // (Shed all along what it flew this frame, or a quick one leaves
        // beads.)
        const STEPS: u8 = 4;
        let dt = dt / f32::from(STEPS);
        for k in 0..STEPS {
            let at = place(f32::from(k) * dt);
            match self {
                Missile::Rocket | Missile::FirePot => fx.trail(at, dt * 2.5),
                Missile::Acid => fx.spray(at, Vec3::NEG_Y, gc_render::ICHOR, 22.0 * dt),
                Missile::Bone => fx.motes(at, 0.15, GHOST, 16.0 * dt),
                Missile::Glass => fx.spirits(at, 0.1, ICE, 18.0 * dt, (0.08, 0.2)),
                _ => {}
            }
        }
        let tail = place(covers);
        // How far the middle of the way stands off the straight line.
        let bend = place(covers * 0.5) - (head + tail) * 0.5;
        // (A flame's tail thins away behind it, as a shaft of light does.)
        let (from, to) = match band {
            Band::Pillar => (head, tail),
            _ => (tail, head),
        };
        (tail.distance(head) > 0.1).then_some(Ribbon {
            from,
            to,
            bend,
            half,
            band,
            color,
            heart,
            age: now % 600.0,
            grow: 1.0,
            strength,
            seed: 0,
        })
    }

    /// The war machine at `at` lets go of it along `dir`.
    pub fn launch(self, fx: &mut Effects, at: Vec3, dir: Vec2) {
        let out = Vec3::new(dir.x, 0.5, dir.y);
        match self {
            Missile::Rocket => {
                fx.flash(at, [255, 176, 88], 6.0, 2.4, 0.3, 2.0);
                fx.sparks(at, -out, 16.0);
                fx.dust_cloud(at - out * 0.6, 1.0, 5.0, [172, 164, 154]);
            }
            Missile::Glass => {
                fx.flash(at, GLASS, 5.0, 1.8, 0.3, 0.0);
                fx.starburst(at, ICE, 10.0, 3.0);
            }
            Missile::Acid => {
                fx.spray(at, out, gc_render::ICHOR, 14.0);
                fx.miasma(at, 0.5, [104, 128, 58], 2.0, 0.9);
            }
            Missile::Bone => {
                fx.motes(at, 0.4, GHOST, 12.0);
                fx.dust_cloud(at, 0.7, 2.0, [150, 146, 136]);
            }
            Missile::Stone => fx.dust_cloud(at, 0.7, 2.0, [168, 156, 136]),
            _ => {}
        }
    }

    /// It comes down at `at`, on a building's wall (`wall`) or on the ground
    /// among men, `size` 1 for a whole shot and less for one of several.
    pub fn burst(self, fx: &mut Effects, at: Vec3, wall: bool, size: f32) {
        let up = at + Vec3::Y * 0.4;
        let mark = |fx: &mut Effects, kind, across, deep| {
            if !wall {
                fx.stamp_with(kind, at, Vec2::X, across * size, deep);
            }
        };
        match self {
            Missile::Rocket => {
                mark(fx, StampKind::Scorch, 1.1, 0.85);
                fx.blast(at, 1.7 * size);
                fx.starburst(up, [255, 190, 96], 16.0 * size, 7.0);
            }
            Missile::FirePot => {
                mark(fx, StampKind::Scorch, 1.4, 0.95);
                fx.blast(at, 2.2 * size);
                fx.starburst(up, [255, 150, 60], 24.0 * size, 8.0);
                fx.dust_burst(at, 1.3 * size, 6.0, [120, 100, 80]);
            }
            Missile::Stone => {
                mark(fx, StampKind::Churn, 1.2, 1.0);
                fx.dust_burst(at, 1.7 * size, 9.0, [168, 156, 136]);
                fx.debris(up, [128, 120, 108], 26.0 * size, 1.5);
            }
            Missile::Bone => {
                mark(fx, StampKind::Churn, 1.2, 1.0);
                fx.flash(up, GHOST, 10.0 * size, 3.2, 0.6, 3.0);
                fx.debris(up, BONE, 34.0 * size, 1.9);
                fx.miasma(at, 1.4 * size, [92, 124, 100], 6.0, 1.8);
                fx.spirits(at, 1.4 * size, GHOST, 30.0 * size, (0.18, 2.8));
            }
            Missile::Acid => {
                mark(fx, StampKind::Scorch, 1.3, 0.7);
                fx.flash(up, ACID, 9.0 * size, 3.0, 0.6, 0.0);
                fx.starburst(up, ACID, 18.0 * size, 5.0);
                fx.slime(at, ACID, 3.8 * size);
                fx.spray(up, Vec3::Y, gc_render::ICHOR, 44.0 * size);
                fx.miasma(at, 1.5 * size, [118, 138, 62], 6.0, 1.8);
            }
            Missile::Glass => {
                mark(fx, StampKind::Scorch, 0.9, 0.5);
                fx.flash(up, GLASS, 8.0 * size, 2.8, 0.4, 3.0);
                fx.shards(up, Vec3::Y, 30.0 * size);
                fx.starburst(up, ICE, 26.0 * size, 7.0);
            }
            Missile::Spit => fx.spray(at, Vec3::Y, gc_render::ICHOR, 6.0 * size),
            Missile::Splinter => fx.shards(at, Vec3::Y, 4.0 * size),
            Missile::Arrow | Missile::Bolt | Missile::Harpoon => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_factions_war_machines_throw_their_own() {
        let thrown: Vec<_> = (Faction::ALL.iter())
            .map(|&f| Missile::of(f, true, false))
            .collect();
        for (k, m) in thrown.iter().enumerate() {
            assert!(!m.is_light() && !thrown[..k].contains(m), "{m:?} twice");
        }
    }

    #[test]
    fn a_wake_runs_back_along_the_way() {
        let mut fx = Effects::new(3);
        let place = |ago: f32| Vec3::new(10.0 - 13.0 * ago, 2.0, 4.0);
        for m in Missile::ALL {
            let wake = m.fly(&mut fx, place, 1.0, 0.016);
            assert_eq!(wake.is_none(), m.is_light(), "{m:?}");
            if let Some(w) = wake {
                // (A pillar tapers from the head; the rest run up to it.)
                let (head, tail) = match w.band {
                    Band::Pillar => (w.from, w.to),
                    _ => (w.to, w.from),
                };
                assert_eq!(head, place(0.0));
                assert!(tail.x < head.x && w.bend.length() < 1e-3);
            }
        }
    }
}
