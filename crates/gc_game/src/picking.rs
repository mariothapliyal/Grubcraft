//! What is under the cursor: the ground, buildings, regiments and banners.

use gc_sim::{PlayerId, RegimentHandle, StructureHandle, StructureView};
use glam::{Vec2, Vec3};

use crate::camera::{ActiveCamera, RtsCamera};
use crate::convert::{banner_model, drawn_pose, drawn_position, fx_to_f32};
use crate::standing::Standing;
use crate::{
    ATTACK_PICK_TILES, BANNER_LIFT, BANNER_SIZE, COMMANDER_IN, COMMANDER_POLE, MIN_BOX_PIXELS,
    RIDE_PICK_HEIGHT, RIDE_PICK_MARGIN, Running, buildings, camera, puppets,
};

/// The height a map click looks down from, above any ground.
const MAP_AIM_HEIGHT: f32 = 100.0;

impl Running {
    /// The ray through the mouse, from whichever camera is in use.
    pub(crate) fn cursor_ray(&self) -> Option<(Vec3, Vec3)> {
        // A click on a map points straight down at its spot, so everything
        // picked under the cursor is picked there.
        if let Some(at) = self.hud.map_aim {
            return Some((Vec3::new(at.x, MAP_AIM_HEIGHT, at.y), Vec3::NEG_Y));
        }
        // A grabbed mouse looks through the middle of the screen.
        if self.look_grabbed {
            return Some(self.active_camera().ray(Vec2::ZERO));
        }
        let cursor = self.input.cursor?;
        let size = self.window.inner_size();
        let ndc = Vec2::new(
            (cursor.x as f32 / size.width as f32) * 2.0 - 1.0,
            1.0 - (cursor.y as f32 / size.height as f32) * 2.0,
        );
        Some(self.active_camera().ray(ndc))
    }

    /// The camera in use: the ride camera while riding, else the bird's-eye
    /// one.
    pub(crate) fn active_camera(&self) -> ActiveCamera<'_> {
        if let Some(shot) = self.opening_shot() {
            return ActiveCamera::Film(shot, self.camera.aspect);
        }
        match &self.ride {
            Some(ride) => ActiveCamera::Ride(&ride.camera, self.camera.aspect),
            None => ActiveCamera::Rts(&self.camera),
        }
    }

    /// Whether every building is drawn: with the fog lifted, and on a
    /// Siege's opening flight, which shows the stronghold the story is about.
    pub(crate) fn walls_revealed(&self) -> bool {
        self.reveal_all || self.opening.is_some()
    }

    /// The opening flight's camera, while it flies.
    pub(crate) fn opening_shot(&self) -> Option<crate::camera::FilmShot> {
        (self.opening.as_ref()).map(|o| o.shot(&self.heightmap, &self.camera))
    }

    /// The bird's-eye camera, for moving the view: any move of it takes the
    /// view back from the director and from a ride first.
    pub(crate) fn camera_mut(&mut self) -> &mut RtsCamera {
        self.director.stop();
        // A hero's eye is not the bird's-eye camera's to take.
        if !self.in_person() {
            self.leave_ride();
        }
        &mut self.camera
    }

    /// The map point under the mouse, found by marching the camera ray over
    /// the CPU copy of the heightmap.
    pub(crate) fn ground_under_cursor(&self) -> Option<Vec2> {
        let (origin, dir) = self.cursor_ray()?;
        let hit = origin + dir * self.ground_along(origin, dir)?;
        let n = self.heightmap.tiles as f32;
        let inside = (0.0..=n).contains(&hit.x) && (0.0..=n).contains(&hit.z);
        inside.then(|| Vec2::new(hit.x, hit.z))
    }

    /// How far along the ray from `origin` (along `dir`) it meets the
    /// ground or the water, found by marching over the CPU copy of the
    /// heightmap; None if it never comes down within 2,000 tiles.
    fn ground_along(&self, origin: Vec3, dir: Vec3) -> Option<f32> {
        let mut t = 0.0;
        let step = 0.5;
        let mut prev_t = 0.0;
        for _ in 0..4000 {
            let p = origin + dir * t;
            let ground = self.heightmap.surface_at(p.x, p.z);
            if p.y <= ground {
                // Refine between the last point above ground and this one.
                let (mut lo, mut hi) = (prev_t, t);
                for _ in 0..16 {
                    let mid = (lo + hi) * 0.5;
                    let q = origin + dir * mid;
                    let g = self.heightmap.surface_at(q.x, q.z);
                    if q.y <= g { hi = mid } else { lo = mid }
                }
                return Some(hi);
            }
            prev_t = t;
            t += step;
        }
        None
    }

    /// The building the mouse is over whose owner `accept` allows.
    pub(crate) fn building_under_cursor(
        &self,
        accept: impl Fn(PlayerId) -> bool,
    ) -> Option<StructureHandle> {
        self.pick_building(|s| accept(s.owner))
    }

    /// The nearest building the mouse is over that `accept` allows.
    pub(crate) fn pick_building(
        &self,
        accept: impl Fn(&StructureView) -> bool,
    ) -> Option<StructureHandle> {
        let ray = self.cursor_ray()?;
        let hm = &self.heightmap;
        let shown = buildings::shown_to(&self.buildings, self.sandbox.side, self.reveal_all);
        buildings::pick(
            &self.world,
            &self.buildings,
            |x, z| hm.surface_at(x, z),
            ray,
            |s| shown(s) && accept(s),
            &self.decks,
        )
    }

    /// An enemy building of the side you command, under the mouse.
    pub(crate) fn enemy_building_under_cursor(&self) -> Option<StructureHandle> {
        let side = self.sandbox.side;
        self.building_under_cursor(|o| self.world.hostile(side, o))
    }

    /// The screen rectangle of a left-drag in progress (min, max), once the
    /// mouse has moved far enough for it to be a drag.
    pub(crate) fn selection_box(&self) -> Option<(Vec2, Vec2)> {
        let a = self.input.left_down?;
        let b = self.input.cursor?;
        let (a, b) = (
            Vec2::new(a.x as f32, a.y as f32),
            Vec2::new(b.x as f32, b.y as f32),
        );
        let d = (a - b).abs();
        (d.x.max(d.y) >= MIN_BOX_PIXELS).then(|| (a.min(b), a.max(b)))
    }

    /// Fill `self.boxed` with your regiments whose centres are inside a
    /// screen rectangle.
    pub(crate) fn regiments_in_box(&mut self, (lo, hi): (Vec2, Vec2)) {
        self.boxed.clear();
        let size = self.window.inner_size();
        let view_proj = self.active_camera().view_proj();
        for r in self
            .world
            .regiments
            .iter()
            .filter(|r| r.owner == self.sandbox.side)
        {
            let p = drawn_position(&self.prev_positions, self.alpha, &r);
            let ground = self.heightmap.height_at(p.x, p.y);
            let clip = view_proj * glam::Vec4::new(p.x, ground + 0.5, p.y, 1.0);
            if clip.w <= 0.0 {
                continue;
            }
            let ndc = clip.truncate() / clip.w;
            let screen = Vec2::new(
                (ndc.x * 0.5 + 0.5) * size.width as f32,
                (0.5 - ndc.y * 0.5) * size.height as f32,
            );
            if screen.cmpge(lo).all() && screen.cmple(hi).all() {
                self.boxed.push(r.handle);
            }
        }
    }

    /// The regiment whose body the mouse ray passes through: one of your
    /// side's (`own`) or one your side can see that is not. Only while
    /// riding: from the low camera a click on a soldier lands on ground far
    /// behind it, so the ground point is a poor guide.
    pub(crate) fn body_under_cursor(&self, own: bool) -> Option<RegimentHandle> {
        let ridden = self.ride.as_ref()?.regiment;
        let (origin, dir) = self.cursor_ray()?;
        // A block hidden behind a ridge is not under the mouse.
        let reach = self.ground_along(origin, dir).unwrap_or(f32::INFINITY);
        let side = self.sandbox.side;
        self.world
            .regiments
            .iter()
            // The eye is inside the ridden block's box: it would take every click.
            .filter(|r| r.handle != ridden && (r.owner == side) == own)
            // Orders can only name regiments your side can see.
            .filter(|r| own || self.world.sees(side, r.handle))
            .filter_map(|r| {
                let stats = &self.units.stats[r.unit as usize];
                let (width, depth) = stats.block_size_in(r.formation, r.files, r.models);
                let (centre, facing) = drawn_pose(&self.prev_positions, self.alpha, &r);
                let ground = self.ground_at(centre);
                let half = Vec2::new(fx_to_f32(depth), fx_to_f32(width)) * 0.5
                    + Vec2::splat(RIDE_PICK_MARGIN);
                camera::ray_hits_block(
                    origin,
                    dir,
                    centre,
                    facing,
                    half,
                    (ground - 0.2, ground + RIDE_PICK_HEIGHT),
                )
                .filter(|&t| t <= reach + RIDE_PICK_MARGIN)
                .map(|t| (r.handle, t))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(h, _)| h)
    }

    /// The enemy regiment under the mouse: the one the ray passes through
    /// (riding), else the one nearest the ground point.
    pub fn enemy_under_cursor(&self) -> Option<RegimentHandle> {
        self.body_under_cursor(false)
            .or_else(|| self.ground_under_cursor().and_then(|p| self.enemy_at(p)))
    }

    /// The regiment, of any side your side can see, whose block holds the
    /// mouse's ground point; the nearest centre if blocks overlap.
    pub fn regiment_containing_cursor(&self) -> Option<RegimentHandle> {
        let side = self.sandbox.side;
        let p = self.ground_under_cursor()?;
        self.world
            .regiments
            .iter()
            .filter(|r| r.owner == side || self.world.sees(side, r.handle))
            .filter_map(|r| {
                let stats = &self.units.stats[r.unit as usize];
                let (width, depth) = stats.block_size_in(r.formation, r.files, r.models);
                let (at, facing) = drawn_pose(&self.prev_positions, self.alpha, &r);
                let to = p - at;
                let ahead = to.dot(facing).abs() - fx_to_f32(depth) / 2.0;
                let across = to.perp_dot(facing).abs() - fx_to_f32(width) / 2.0;
                (ahead.max(across) <= 0.0).then_some((r.handle, to.length_squared()))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(h, _)| h)
    }

    /// The enemy regiment whose block is under (or within a step of) `p`.
    pub(crate) fn enemy_at(&self, p: Vec2) -> Option<RegimentHandle> {
        self.world
            .regiments
            .iter()
            .filter(|r| r.owner != self.sandbox.side)
            // Orders can only name regiments your side can see.
            .filter(|r| self.world.sees(self.sandbox.side, r.handle))
            .filter_map(|r| {
                let stats = &self.units.stats[r.unit as usize];
                let (width, depth) = stats.block_size_in(r.formation, r.files, r.models);
                let (at, facing) = drawn_pose(&self.prev_positions, self.alpha, &r);
                let to = p - at;
                let ahead = to.dot(facing).abs() - fx_to_f32(depth) / 2.0;
                let across = to.perp_dot(facing).abs() - fx_to_f32(width) / 2.0;
                let outside = ahead.max(across);
                (outside <= ATTACK_PICK_TILES).then_some((r.handle, outside))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(h, _)| h)
    }

    /// One of your regiments under the mouse: the one the ray passes through
    /// (riding), else the nearest to the ground point within `reach` tiles.
    pub(crate) fn own_regiment_at_cursor(&self, reach: f32) -> Option<RegimentHandle> {
        self.body_under_cursor(true).or_else(|| {
            self.ground_under_cursor()
                .and_then(|p| self.nearest_own(p, reach))
        })
    }

    /// How much flags and banners grow as the Commander View pulls back, so
    /// they stay readable.
    pub(crate) fn banner_zoom(&self) -> f32 {
        if self.commander {
            (self.camera.distance / COMMANDER_IN).max(1.0)
        } else {
            1.0
        }
    }

    /// Where regiment `h`'s soldiers stand on the wall it mans: on a kit
    /// wall with a walkway (the Ember Stone Wall), on the walkway's deck
    /// behind it, inside the fort; on another kit wall, on its runs' top;
    /// else on the wall's top (see `buildings::wall_slots`). Ladders still
    /// lean on the wall itself (`buildings::ladder_props`).
    pub(crate) fn manned_slots(&self, h: gc_sim::RegimentHandle) -> Vec<puppets::WallSlot> {
        let Some(structures) = self.world.structures() else {
            return Vec::new();
        };
        let looks = self.art.as_ref().map(|a| &a.looks);
        let mut sides = buildings::WallSides::new(&self.world, &self.buildings);
        (self.world.wall_tiles(h).iter())
            .filter_map(|&t| structures.get(t))
            .map(|s| {
                let lines = &self.wall_lines;
                buildings::manned_slot(&self.buildings, looks, &mut sides, lines, &s)
            })
            .collect()
    }

    /// The top of kit wall tile `s`'s runs, where ladders against it reach
    /// (`None` for any other building: its slab's stand height).
    pub(crate) fn kit_top(&self, s: &StructureView) -> Option<f32> {
        let art = self.art.as_ref()?;
        Some(art.looks.top(art.looks.wall_kit_for(s.building)?.run()))
    }

    /// How high what stands on the map is drawn.
    pub(crate) fn standing(&self) -> Standing<'_> {
        standing!(self)
    }

    /// How far up a regiment's marks sit: the wall top (or deck) it stands
    /// on, else the ground.
    pub(crate) fn mark_lift(&self, r: &gc_sim::RegimentView) -> f32 {
        if r.on_wall {
            self.puppets.wall_top(r.handle)
        } else {
            0.0
        }
    }

    /// The world point just over a regiment's banner (the Commander View's
    /// flag pole), where the HUD hangs its plate or order tab: clear of the
    /// standard a shaken one has planted.
    pub(crate) fn banner_top(&self, r: &gc_sim::RegimentView) -> Vec3 {
        let p = drawn_position(&self.prev_positions, self.alpha, r);
        // Over a bridge or a frozen river, clear of its deck or ice too.
        let foot = self.standing().height(p);
        let lift = if self.commander {
            COMMANDER_POLE[1] * self.banner_zoom() + 1.0
        } else {
            let banner = BANNER_LIFT + self.mark_lift(r) + BANNER_SIZE[1] + 0.6;
            let standard = banner_model(r.morale)
                .filter(|_| !self.world.is_worker(r.handle))
                .map_or(0.0, |m| self.scenery.height_of(m) + 0.3);
            banner.max(standard)
        };
        Vec3::new(p.x, foot + lift, p.y)
    }

    fn nearest_own(&self, p: Vec2, radius: f32) -> Option<RegimentHandle> {
        self.world
            .regiments
            .iter()
            .filter(|r| r.owner == self.sandbox.side)
            .map(|r| {
                let at = drawn_position(&self.prev_positions, self.alpha, &r);
                (r.handle, at.distance(p))
            })
            .filter(|(_, d)| *d <= radius)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(h, _)| h)
    }
}
