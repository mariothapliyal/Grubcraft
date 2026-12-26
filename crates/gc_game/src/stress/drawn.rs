//! The soldiers of a scenario as the game draws them, frame by frame,
//! without a window: where the simulation places a man is not always where
//! he is seen, as he walks to his place in his own time.

use glam::Vec2;

use gc_sim::{RegimentHandle, World};

use crate::block_stance::{block_of, stance_of};
use crate::convert::angle_vec;
use crate::puppets::Puppets;
use crate::watch::firm_ground;
use crate::{UnitTable, from_fx_vec, fx_vec};

/// Frames drawn a simulation tick (60 a second to the sim's 20).
const FRAMES_PER_TICK: u32 = 3;
const FRAME: f32 = 1.0 / 60.0;

pub(super) struct Drawn {
    puppets: Puppets,
    units: UnitTable,
    /// Where each man was drawn last, broken regiments left out.
    men: Vec<(RegimentHandle, Vec2)>,
}

impl Drawn {
    pub(super) fn new(world: &World) -> Drawn {
        let regiments = (world.regiments.iter())
            .map(|r| r.handle.index as usize + 1)
            .max()
            .unwrap_or(0);
        Drawn {
            puppets: Puppets::new(regiments, crate::MAX_CORPSES),
            units: UnitTable::of(crate::data::load().units.iter(), None),
            men: Vec::new(),
        }
    }

    /// Draw the frames of the tick `world` has just been through.
    pub(super) fn tick(&mut self, world: &World) {
        for blow in world.blows() {
            self.puppets.struck(blow);
        }
        for _ in 0..FRAMES_PER_TICK {
            self.frame(world);
        }
        drop(self.puppets.drain_impacts());
        drop(self.puppets.drain_lodged());
    }

    fn frame(&mut self, world: &World) {
        let (puppets, men) = (&mut self.puppets, &mut self.men);
        men.clear();
        puppets.advance(FRAME);
        puppets.pair(|a, b| world.hostile(a, b));
        for r in world.regiments.iter() {
            let (pos, facing) = (from_fx_vec(r.position), angle_vec(r.facing));
            let stats = &self.units.stats[r.unit as usize];
            let block = block_of(&r, stats, pos, facing, 0, stance_of(world, &r, stats));
            puppets.faced_about(r.handle, r.abouts);
            puppets.set_bodies(r.handle, world.men_off_slot(r.handle).map(from_fx_vec));
            let line = world.winding(r.handle).iter().copied();
            puppets.wind_along(r.handle, line.map(from_fx_vec));
            puppets.set_watched(r.handle, true);
            let ground = firm_ground(world.nav(), r.owner, pos, puppets.extent(&block));
            let broken = r.morale.broken();
            puppets.update_on(
                &block,
                r.owner,
                FRAME,
                ground,
                crate::puppets::Stand::ground,
                |s, _| {
                    if !broken {
                        men.push((r.handle, s.pos));
                    }
                },
            );
        }
    }

    /// How many men are drawn further than `by` tiles from any ground they
    /// can stand on.
    pub(super) fn off_ground(&self, world: &World, by: f32) -> u32 {
        let nav = world.nav();
        let near = [Vec2::ZERO, Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y];
        (self.men.iter())
            .filter(|(h, p)| {
                let owner = world.regiments.get(*h).map(|r| r.owner);
                owner.is_some_and(|owner| {
                    near.iter()
                        .all(|&d| !nav.standable(owner, fx_vec(p + d * by)))
                })
            })
            .count() as u32
    }

    /// How many men are drawn further than `by` tiles from the places the
    /// simulation gives them.
    pub(super) fn astray(&self, world: &World, by: f32) -> u32 {
        let mut men = self.men.iter();
        let mut astray = 0;
        for r in world.regiments.iter().filter(|r| !r.morale.broken()) {
            for place in world.men_at(r.handle) {
                let drawn = men.next().filter(|(h, _)| *h == r.handle);
                astray += u32::from(drawn.is_none_or(|(_, p)| p.distance(from_fx_vec(place)) > by));
            }
        }
        astray
    }
}
