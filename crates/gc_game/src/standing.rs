//! How high what stands on the map is drawn: on the ground, a bridge's deck,
//! an earth bank, in a ditch, on a river's ice or wading in its water.
//!
//! The renderer stands every figure, box and prop it is given on its own
//! base, the ground or just under the water it knows of
//! ([`Standing::base`], `ground_at` in world.wgsl). [`Standing::lift`] is
//! what to add to that; [`Standing::height`] is for what is given a height
//! of its own.

use gc_sim::terrain::HEIGHT_UNITS;
use glam::Vec2;

use crate::bridge_span::Decks;
use crate::ditch_kit::Ditches;
use crate::fx_vec;
use crate::river_watch::RiverPicture;

/// How far under the water line the renderer stands what is in the water,
/// tiles.
const WADING: f32 = 0.05;

/// The [`Standing`] of a running match, borrowing only the parts it reads
/// (`Running::standing` borrows it all).
macro_rules! standing {
    ($running:expr) => {
        crate::standing::Standing {
            world: &$running.world,
            map: &$running.heightmap,
            decks: &$running.decks,
            ditches: &$running.ditches,
            rivers: &$running.river_picture,
        }
    };
}

#[derive(Clone, Copy)]
pub struct Standing<'a> {
    pub world: &'a gc_sim::World,
    pub map: &'a gc_map::Map,
    pub decks: &'a Decks,
    pub ditches: &'a Ditches,
    pub rivers: &'a RiverPicture,
}

impl Standing<'_> {
    /// Where the renderer stands things at `p` before any lift.
    pub fn base(&self, p: Vec2) -> f32 {
        let (bed, line, [up, _]) = self.water(p);
        bed.max(line + up - WADING)
    }

    /// How high what stands at `p` is drawn.
    pub fn height(&self, p: Vec2) -> f32 {
        self.base(p) + self.lift(p)
    }

    /// How far over the renderer's base what stands at `p` is drawn.
    pub fn lift(&self, p: Vec2) -> f32 {
        self.ditches.stand(p) + self.flat_lift(p)
    }

    /// The same, but over banks and ditches as if they weren't there: for
    /// what lies flat across them.
    pub fn flat_lift(&self, p: Vec2) -> f32 {
        match self.decks.top_at(p) {
            Some(top) => (top - self.base(p)).max(0.0),
            None => self.afloat(p),
        }
    }

    /// How high the water at `p` is drawn, or would be over dry ground.
    pub fn water_surface(&self, p: Vec2) -> f32 {
        let (_, line, [up, low]) = self.water(p);
        line + up - low
    }

    /// How far over the renderer's base the water line plane there is that
    /// it draws a dam on (or the ground, where that is higher).
    pub fn plane_lift(&self, p: Vec2) -> f32 {
        let (bed, line, [up, _]) = self.water(p);
        bed.max(line + up) - bed.max(line + up - WADING)
    }

    /// Whether what stands at `p` is on ice that bears it (or on ground of a
    /// frozen map), not in the water or a hole: shallows freeze at once, a
    /// deep river only once its ice is thick.
    pub fn on_ice(&self, p: Vec2) -> bool {
        let tile = p.floor().as_ivec2();
        let (terrain, ice) = (self.world.terrain(), self.world.flood().ice());
        terrain.frozen()
            && (!ice.freezes(tile.x, tile.y) || ice.bears(tile.x, tile.y))
            && !ice.broken(tile.x, tile.y)
            && !terrain.on_deck(fx_vec(p))
    }

    /// Whether any water on the map bears, or lies lower than, what the
    /// renderer's base has it at.
    pub fn afloat_anywhere(&self) -> bool {
        self.world.terrain().frozen() || self.rivers.runs_low()
    }

    /// Up onto the ice, or down with the water of a river that runs low.
    fn afloat(&self, p: Vec2) -> f32 {
        // (Every man drawn asks, and most maps have neither.)
        if !self.afloat_anywhere() {
            return 0.0;
        }
        let (bed, line, [up, low]) = self.water(p);
        let surface = line + up - low;
        let under = if self.on_ice(p) { 0.0 } else { WADING };
        bed.max(surface - under) - bed.max(line + up - WADING)
    }

    /// The ground at `p`, the water's line there before the rivers move, and
    /// how far the river there is drawn over that and under it.
    fn water(&self, p: Vec2) -> (f32, f32, [f32; 2]) {
        let t = self.world.terrain();
        // A flood or low water of the whole map.
        let moved = t.water_line() - i32::from(t.water_level());
        let line = self.map.water_at(p.x, p.y) + moved as f32 / HEIGHT_UNITS as f32;
        (self.map.height_at(p.x, p.y), line, self.rivers.drawn_at(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Real;
    use crate::river_watch::tests::{WINTER, hard_winter};
    use crate::stress::arena::{self, Arena};

    const TILES: u32 = 144;
    /// In the middle of the river, and well away from it.
    const DEEP: Vec2 = Vec2::new(63.5, 40.5);
    const LAND: Vec2 = Vec2::new(20.5, 40.5);

    fn river() -> Arena {
        let mut land = Arena::new(TILES);
        land.shelving_river(60..66, 0..TILES as i32, 3);
        land.flowing(arena::SOUTH);
        land
    }

    /// Runs `check` on what stands on `land` as `world` has it now.
    fn standing(land: &Arena, world: &gc_sim::World, check: impl Fn(Standing<'_>)) {
        check(Standing {
            world,
            map: land.map(),
            decks: &Decks::default(),
            ditches: &Ditches::default(),
            rivers: &RiverPicture::of(world, TILES),
        });
    }

    #[test]
    fn men_stand_on_thick_ice_not_a_rivers_depth_over_it() {
        let (real, land) = (Real::load(), river());
        let mut w = land.world_under(&real, 7, 0, hard_winter());
        let line = land.map().water_at(DEEP.x, DEEP.y);
        assert!(line - land.map().height_at(DEEP.x, DEEP.y) > 0.3, "deep");
        standing(&land, &w, |s| {
            assert_eq!(s.base(DEEP), line - WADING);
            assert_eq!((s.lift(DEEP), s.lift(LAND)), (0.0, 0.0));
        });
        let mut thin = false;
        while !w.flood().ice().thick() {
            assert!(w.tick_count() < WINTER, "never froze");
            w.tick(&[]);
            if w.terrain().frozen() && !w.flood().ice().thick() && !thin {
                thin = true;
                standing(&land, &w, |s| {
                    assert!(!s.on_ice(DEEP), "thin ice bears none");
                });
            }
        }
        assert!(thin);
        standing(&land, &w, |s| {
            assert!(s.on_ice(DEEP));
            assert!((s.height(DEEP) - line).abs() < 0.01, "{}", s.height(DEEP));
            assert!((s.lift(DEEP) - WADING).abs() < 0.01, "{}", s.lift(DEEP));
            assert_eq!(s.lift(LAND), 0.0);
        });
    }

    #[test]
    fn men_wade_in_a_low_river_where_it_is_drawn() {
        let (real, land) = (Real::load(), river());
        let mut w = land.world(&real, 7, 1_000);
        arena::put_up(&mut w, 0, &[(real.building("Castle Keep"), (20, 8), 0)]);
        arena::raise_dam(&real, &mut w, 55..=70, 26, (52, 27)).expect("full");
        let map = land.map();
        let line = map.water_at(DEEP.x, DEEP.y);
        standing(&land, &w, |s| {
            let low = s.rivers.drawn_at(DEEP)[1];
            assert!(low > 0.5, "{low}");
            let want = (line - low - WADING).max(map.height_at(DEEP.x, DEEP.y));
            assert!((s.height(DEEP) - want).abs() < 1e-4);
            assert_eq!(s.lift(LAND), 0.0);
        });
    }
}
