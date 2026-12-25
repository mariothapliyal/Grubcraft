//! Where the camera looks: the bird's-eye camera's update, riding with a
//! regiment, the director, and the film's pace.

use gc_sim::{MoraleState, PlayerCommand};
use glam::{Vec2, Vec3};

use crate::camera::{FollowCamera, RideTarget};
use crate::convert::{drawn_pose, from_fx_vec, fx_to_f32, see_the_field};
use crate::{
    COMMANDER_IN, COMMANDER_OUT, EDGE_SCROLL_PX, KEY_TURN_RATE, Ride, Running, camera, eye_nudge,
    ground_of,
};

impl Running {
    /// Ground height for the cameras: the terrain, or the water's surface
    /// where it is deeper than the bed.
    pub(crate) fn ground_at(&self, p: Vec2) -> f32 {
        ground_of(&self.heightmap, p)
    }

    /// Y: start riding with the first selected regiment still on the field,
    /// or come back out if already riding. Does nothing with no selection.
    pub(crate) fn toggle_ride(&mut self) {
        if self.ride.is_some() {
            self.leave_ride();
            return;
        }
        self.director.stop();
        if !self.match_started || self.menu_open || self.showroom.is_some() || self.viewer.is_some()
        {
            return;
        }
        let regiments = &self.world.regiments;
        let Some(r) = self
            .selected
            .regiments()
            .iter()
            .filter_map(|&h| regiments.get(h))
            .find(|r| r.morale != MoraleState::Shattered)
        else {
            return;
        };
        let target = self.ride_target(&r);
        let camera = FollowCamera::new(target, |p| self.ground_at(p));
        self.ride = Some(Ride {
            regiment: r.handle,
            camera,
        });
    }

    /// F8: the director camera takes over the view, or gives it back.
    pub(crate) fn toggle_director(&mut self) {
        if self.director.is_on() {
            self.director.stop();
            self.tell("Director camera off.".to_string());
            return;
        }
        if !self.match_started || self.menu_open || self.showroom.is_some() || self.viewer.is_some()
        {
            return;
        }
        self.leave_ride();
        self.hands.glide.stop();
        self.director.start(&self.camera);
        self.tell(
            "Director camera on: it follows the fight. Move the view, or press {Director}, to take over."
                .to_string(),
        );
    }

    /// Back to the bird's-eye camera, over the regiment we were riding with
    /// (or where the view last was, if it is gone), at the normal distance.
    /// Does nothing when not riding.
    pub(crate) fn leave_ride(&mut self) {
        let Some(ride) = self.ride.take() else {
            return;
        };
        self.hands.glide.stop();
        if ride.camera.is_in_person() {
            self.fx.back = ride.camera.back_goal();
        }
        // The hero is told to stop where it stands (unless it is gone), and
        // nothing of first person may stay down behind it.
        if let Some(h) = self.steer_in.live_hero()
            && self.world.regiments.get(h).is_some()
        {
            let mut closing = Vec::new();
            self.steer_in.finish(ride.camera.yaw(), &mut closing);
            let player = self.sandbox.side;
            self.human_orders.extend(
                closing
                    .into_iter()
                    .map(|command| PlayerCommand { player, command }),
            );
        }
        self.steer_in.reset();
        self.person_buttons_reset();
        self.person_lead = Vec2::ZERO;
        // No carry of the view, damage marker or fall goes on past the
        // ride (the fallen hero stays, for its panel's revive timer).
        self.fx.reset_view();
        let focus = self
            .world
            .regiments
            .position(ride.regiment)
            .map_or(ride.camera.anchor(), from_fx_vec);
        // The bird's-eye camera follows the land, not the water's surface.
        let ground = self.heightmap.height_at(focus.x, focus.y);
        self.camera
            .resume_from_ride(focus, ground, ride.camera.forward_xz());
    }

    /// What the ride camera should follow: where the renderer draws the
    /// regiment this frame.
    pub(crate) fn ride_target(&self, r: &gc_sim::RegimentView) -> RideTarget {
        let (centre, facing) = drawn_pose(&self.prev_positions, self.alpha, r);
        let stats = &self.units.stats[r.unit as usize];
        let (_, depth) = stats.block_size_in(r.formation, r.files, r.models);
        RideTarget {
            centre,
            facing,
            depth: fx_to_f32(depth),
        }
    }

    /// Move the ride camera towards its regiment. Drops back to the normal
    /// camera if the regiment is gone or has shattered; a routing one is
    /// still followed.
    pub(crate) fn update_ride(&mut self, dt: f32) {
        let Some(handle) = self.ride.as_ref().map(|ride| ride.regiment) else {
            return;
        };
        // The hero fell: the view waits at its eye, then lifts.
        if self.fx.fall.is_some() {
            self.update_fall(dt);
            return self.clear_boom(dt);
        }
        let mut target = self
            .world
            .regiments
            .get(handle)
            .filter(|r| r.morale != MoraleState::Shattered)
            .map(|r| (self.ride_target(&r), r));
        // A hero's eye is where the keys have taken it, ahead of the sim.
        if self.in_person()
            && let Some((t, r)) = &mut target
        {
            let eye = self.predicted_eye(r, t.centre);
            t.centre = eye + eye_nudge();
            self.person_feel(dt, eye, r.engaged);
            self.fx.eye_target = Some(*t);
        }
        // A hero's regiment is gone because it died: the eye falls with it.
        if target.is_none() && self.in_person() && self.hero_has_fallen() {
            self.begin_fall();
            self.update_fall(dt);
            return self.clear_boom(dt);
        }
        let target = target.map(|(t, _)| t);
        // (Fallen, he is gone, and the view stays where they were.)
        let feet = target.map(|t| self.hero_feet(handle, t.centre));
        let heightmap = &self.heightmap;
        match (target, &mut self.ride) {
            (Some(target), Some(ride)) => {
                if let Some(feet) = feet {
                    ride.camera.stand_at(feet);
                }
                ride.camera.update(dt, target, |p| ground_of(heightmap, p));
            }
            _ => self.leave_ride(),
        }
        self.clear_boom(dt);
    }

    pub(crate) fn update_camera(&mut self, dt: f32) {
        // The showroom's camera stays on the models, whatever the window or
        // the player does.
        if let Some(room) = &self.showroom {
            self.hands.glide.stop();
            let heightmap = &self.heightmap;
            room.aim(&mut self.camera, |p| heightmap.height_at(p.x, p.y));
            return;
        }
        // A Siege's opening has the camera to itself: the battlefield view
        // waits at the viewer's base, and nothing held moves it.
        if self.opening.is_some() && !self.menu_open {
            self.advance_opening(dt);
            self.hands.glide.stop();
            self.input.turn = [false; 2];
            self.input.arrows = [false; 4];
            self.commander = false;
            return;
        }
        // A Siege's title ages in the frames that draw it.
        // `GC_OPENING_AT` holds it too, for screenshots.
        let held = self.opening_held.is_some() && self.titles.settled();
        if !held && !self.paused {
            self.titles.advance(dt);
        }
        // The unit viewer's camera orbits the model on show.
        if let Some(viewer) = &mut self.viewer {
            self.hands.glide.stop();
            viewer.update(dt, &mut self.camera);
            return;
        }
        if self.director.is_on() && !self.menu_open {
            // (Riding stops it: `toggle_ride`.)
            let (world, side, reveal) = (&self.world, self.sandbox.side, self.reveal_all);
            self.director
                .step(dt, &mut self.camera, || see_the_field(world, side, reveal));
        }
        if self.menu_open && !self.match_started {
            // A slow sway behind the main menu.
            self.camera.yaw = 0.3 * (self.started.elapsed().as_secs_f32() * 0.12).sin();
        }
        if self.menu_open {
            // The menu eats key releases; don't resume with a key stuck down.
            self.input.turn = [false; 2];
            self.input.arrows = [false; 4];
        } else {
            let [l, r] = self.input.turn;
            // Turning is a move of the view: back to the map.
            if l != r {
                self.camera_mut()
                    .rotate((f32::from(u8::from(r)) - f32::from(u8::from(l))) * KEY_TURN_RATE * dt);
            }
        }
        let mut dx = 0.0;
        let mut dy = 0.0;
        let [up, down, left, right] = if self.menu_open {
            [false; 4]
        } else {
            self.input.arrows
        };
        if up {
            dy += 1.0;
        }
        if down {
            dy -= 1.0;
        }
        if left {
            dx -= 1.0;
        }
        if right {
            dx += 1.0;
        }
        let edges = self.menu.settings().edge_scroll;
        if let (Some(c), true, false) = (self.input.cursor, self.input.focused, self.menu_open)
            && edges
        {
            let size = self.window.inner_size();
            if c.x <= EDGE_SCROLL_PX {
                dx -= 1.0;
            }
            if c.x >= f64::from(size.width) - EDGE_SCROLL_PX {
                dx += 1.0;
            }
            if c.y <= EDGE_SCROLL_PX {
                dy += 1.0;
            }
            // During a match the foot scrolls between the islands, not on
            // them.
            if c.y >= f64::from(size.height) - EDGE_SCROLL_PX && !self.hud_wants_mouse() {
                dy -= 1.0;
            }
        }
        let settings = self.menu.settings();
        let (smooth, speed) = (settings.smooth_camera, settings.pan_speed_factor());
        let push = Vec2::new(dx, dy) * 1.2 * speed;
        if push != Vec2::ZERO {
            // A move of the view is the player taking over.
            self.camera_mut();
        }
        if self.director.is_on() || self.menu_open || self.ride.is_some() {
            self.hands.glide.stop();
        }
        self.hands.glide.advance(&mut self.camera, push, dt, smooth);
        // Riding with a regiment is a close view whatever the bird's-eye
        // camera's distance was: soldiers stay.
        let limit = if self.commander {
            COMMANDER_OUT
        } else {
            COMMANDER_IN
        };
        let commander = self.ride.is_none() && self.camera.distance > limit;
        if commander != self.commander {
            self.commander = commander;
            self.sandbox.dirty = true;
        }
        // Follow the ground smoothly so the view doesn't jolt over ridges.
        let ground = self
            .heightmap
            .height_at(self.camera.focus.x, self.camera.focus.y);
        let k = 1.0 - (-dt * 6.0).exp();
        self.camera.focus_height += (ground - self.camera.focus_height) * k;
        let still = (ground - self.camera.focus_height).abs() < 0.01;
        self.hands.glide.settle(&mut self.camera, still);
    }

    /// The wheel or a pinch: zoom to `factor` times the distance, holding
    /// the ground under the pointer. Over the bar, a panel or the sky it
    /// zooms about the middle.
    pub(crate) fn zoom_at_pointer(&mut self, factor: f32) {
        self.camera_mut();
        let ground = (!self.hud_wants_mouse())
            .then(|| self.ground_under_cursor())
            .flatten();
        let anchor = self.input.cursor.zip(ground).map(|(c, p)| {
            let size = self.window.inner_size();
            let ndc = Vec2::new(
                (c.x as f32 / size.width as f32) * 2.0 - 1.0,
                1.0 - (c.y as f32 / size.height as f32) * 2.0,
            );
            let y = self.heightmap.surface_at(p.x, p.y);
            (ndc, Vec3::new(p.x, y, p.y))
        });
        self.hands.glide.zoom(&self.camera, factor, anchor);
    }

    /// A drag or a two-finger scroll: the view moves with the hand, at once.
    pub(crate) fn drag_view(&mut self, dx: f32, dy: f32) {
        self.camera_mut();
        self.hands.glide.drag(&mut self.camera, dx, dy);
    }

    /// Put the view on `p` at once, for setting a match out.
    pub(crate) fn cut_to(&mut self, p: Vec2) {
        self.hands.glide.stop();
        let focus = p.clamp(Vec2::ZERO, Vec2::splat(self.camera.map_size));
        let height = self.heightmap.height_at(focus.x, focus.y);
        let camera = self.camera_mut();
        camera.focus = focus;
        camera.focus_height = height;
    }

    /// Ctrl+Shift+F2 to F5: keep this view as saved view `k`.
    pub(crate) fn save_view(&mut self, k: usize) {
        let (focus, distance) = self.view_focus();
        self.hands.views[k] = Some((focus, distance, self.camera.yaw));
        self.tell(format!("View saved. Shift+F{} comes back to it.", k + 2));
    }

    /// Shift+F2 to F5: go to saved view `k`.
    pub(crate) fn go_to_view(&mut self, k: usize) {
        let Some((focus, distance, yaw)) = self.hands.views[k] else {
            self.refuse(format!(
                "No view saved there: Ctrl+Shift+F{} saves one.",
                k + 2
            ));
            return;
        };
        self.camera_mut().yaw = yaw;
        self.look_at(focus);
        let factor = distance / self.hands.glide.distance_goal(&self.camera);
        self.hands.glide.zoom(&self.camera, factor, None);
    }

    /// How fast the director slows a replay for a big moment; a live match
    /// always runs at its own pace.
    pub(crate) fn film_pace(&self) -> f32 {
        if self.watching.is_some() {
            self.director.pace()
        } else {
            1.0
        }
    }

    /// Where the view in use is looking and how far it is from the ground:
    /// the bird's-eye camera's focus, or a little ahead of a ride.
    pub(crate) fn view_focus(&self) -> (Vec2, f32) {
        if let Some(shot) = self.opening_shot() {
            return shot.view();
        }
        match &self.ride {
            Some(ride) => {
                let (eye, forward) = (ride.camera.eye(), ride.camera.forward());
                (
                    Vec2::new(eye.x + forward.x * 8.0, eye.z + forward.z * 8.0),
                    camera::MIN_DISTANCE,
                )
            }
            None => (self.camera.focus, self.camera.distance),
        }
    }

    /// How far the eye is above the ground under it, in tiles.
    pub(crate) fn eye_height(&self) -> f32 {
        let eye = match (self.opening_shot(), &self.ride) {
            (Some(shot), _) => shot.eye,
            (None, Some(ride)) => ride.camera.eye(),
            (None, None) => self.camera.eye(),
        };
        eye.y - self.heightmap.height_at(eye.x, eye.z)
    }

    /// The way the camera looks over the map, as a unit vector.
    pub(crate) fn view_heading(&self) -> Vec2 {
        match &self.ride {
            Some(ride) => ride.camera.forward_xz(),
            None => {
                let forward = self.camera.forward();
                Vec2::new(forward.x, forward.z).normalize_or(Vec2::Y)
            }
        }
    }
}
