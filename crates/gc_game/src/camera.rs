//! The two cameras: the bird's-eye RTS camera (a set pitch that the unit
//! viewer tilts, turns all the way round, zoom by distance) and the ride-with-the-banner
//! camera that follows one regiment from just above head height. See
//! docs/08-ui-ux.md#camera.

use crate::buildings::ray_box;
use crate::land::smooth;
use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};
use glam::{Mat4, Vec2, Vec3, Vec4Swizzles};

/// How steeply the bird's-eye camera looks down from its default distance
/// and further out.
const PITCH: f32 = 55.0 * std::f32::consts::PI / 180.0;
/// How steeply it looks down at its closest zoom: nearer the horizon, so
/// the scene reads as a diorama seen at eye level and the sky starts to
/// show. In between, the tilt follows the zoom.
const CLOSE_PITCH: f32 = 30.0 * std::f32::consts::PI / 180.0;
const FOV_Y: f32 = 35.0 * std::f32::consts::PI / 180.0;
pub const MIN_DISTANCE: f32 = 14.0;
pub const MAX_DISTANCE: f32 = 260.0;
/// Where the bird's-eye camera starts, and where it comes back to after a ride.
pub const DEFAULT_DISTANCE: f32 = 110.0;

/// Where the player is "standing" in the world, for sound: a ground position,
/// the direction of their right ear, and how far out they are zoomed (which
/// widens what they hear).
#[derive(Clone, Copy, Debug)]
pub struct Listener {
    pub position: Vec2,
    pub right: Vec2,
    pub distance: f32,
}

#[derive(Clone, Debug)]
pub struct RtsCamera {
    /// Ground point the camera looks at, in tiles.
    pub focus: Vec2,
    /// Height of the ground under the focus (smoothed by the caller).
    pub focus_height: f32,
    pub distance: f32,
    /// How steeply the camera looks down, in radians. The battlefield view
    /// follows the zoom (`pitch_for`; zoom with `set_distance`);
    /// the unit viewer sets it itself.
    pub pitch: f32,
    /// Rotation away from the default north-facing view, in radians.
    pub yaw: f32,
    /// The view Home returns to: north (zero), or towards the enemy for a
    /// player who starts in the north.
    pub home_yaw: f32,
    pub map_size: f32,
    pub aspect: f32,
}

impl RtsCamera {
    pub fn new(map_size: f32, focus: Vec2) -> RtsCamera {
        RtsCamera {
            focus,
            focus_height: 0.0,
            distance: DEFAULT_DISTANCE,
            pitch: Self::pitch_for(DEFAULT_DISTANCE),
            yaw: 0.0,
            home_yaw: 0.0,
            map_size,
            aspect: 16.0 / 9.0,
        }
    }

    /// How steeply to look down from `distance`: `CLOSE_PITCH` at the
    /// closest zoom, easing out to `PITCH` at the default distance.
    fn pitch_for(distance: f32) -> f32 {
        let t = ((distance - MIN_DISTANCE) / (DEFAULT_DISTANCE - MIN_DISTANCE)).clamp(0.0, 1.0);
        CLOSE_PITCH + (PITCH - CLOSE_PITCH) * t * t * (3.0 - 2.0 * t)
    }

    /// Look down at the full battlefield angle whatever the zoom, for the
    /// showroom, which frames its models from the usual pitch.
    pub fn level_pitch(&mut self) {
        self.pitch = PITCH;
    }

    /// Move to `distance` from the focus (within the zoom range), tilting
    /// with it.
    pub fn set_distance(&mut self, distance: f32) {
        self.distance = distance.clamp(MIN_DISTANCE, MAX_DISTANCE);
        self.pitch = Self::pitch_for(self.distance);
    }

    fn offset_dir(&self) -> Vec3 {
        let (s, c) = self.yaw.sin_cos();
        Vec3::new(s * self.pitch.cos(), self.pitch.sin(), c * self.pitch.cos())
    }

    /// The direction the camera looks.
    pub fn forward(&self) -> Vec3 {
        -self.offset_dir()
    }

    pub fn eye(&self) -> Vec3 {
        self.target() + self.offset_dir() * self.distance
    }

    fn target(&self) -> Vec3 {
        Vec3::new(self.focus.x, self.focus_height, self.focus.y)
    }

    pub fn view_proj(&self) -> Mat4 {
        let view = look_at_mat4(self.eye(), self.target(), Vec3::Y);
        // Close up (the unit viewer) the near plane comes in so a model's
        // nearest edge is not cut; from battlefield heights it stays at 1.
        let near = (self.distance * 0.1).clamp(0.05, 1.0);
        let proj = perspective(FOV_Y, self.aspect, near, self.distance * 3.0 + 300.0);
        proj * view
    }

    /// The world-space ray through a point of the screen.
    pub fn ray_through(&self, ndc: Vec2) -> (Vec3, Vec3) {
        unproject(self.view_proj().inverse(), ndc)
    }

    /// This camera as a film shot, for a film to end on it.
    pub fn film(&self) -> FilmShot {
        FilmShot {
            eye: self.eye(),
            target: self.target(),
            fov_y: FOV_Y,
        }
    }

    /// The directions that are right and up on the screen.
    pub fn screen_axes(&self) -> (Vec3, Vec3) {
        let back = self.offset_dir();
        let right = Vec3::Y.cross(back).normalize();
        (right, back.cross(right))
    }

    /// How many pixels tall something 1 tile tall shows, 1 tile from the
    /// eye, on a viewport `height` pixels tall (divide by the distance for
    /// anything further).
    pub fn pixel_scale(&self, height: f32) -> f32 {
        height / (2.0 * (FOV_Y * 0.5).tan())
    }

    /// How far from the focus the camera must be, at its current focus,
    /// height and turn, for every point in `points` to fall inside the
    /// middle `fill` of the window (1 is edge to edge).
    pub fn fit_distance(&self, points: impl IntoIterator<Item = Vec3>, fill: f32) -> f32 {
        let back = self.offset_dir();
        let (right, up) = self.screen_axes();
        let half = (FOV_Y * 0.5).tan() * fill;
        points.into_iter().fold(0.0, |need: f32, p| {
            // The point across the screen, up it, and how much nearer the
            // eye than the focus it lies.
            let q = p - self.target();
            let nearer = q.dot(back);
            need.max(q.dot(right).abs() / (half * self.aspect) + nearer)
                .max(q.dot(up).abs() / half + nearer)
        })
    }

    /// Pan in screen-relative directions; `dx`/`dy` in screen fractions.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let (s, c) = self.yaw.sin_cos();
        let right = Vec2::new(c, -s);
        let forward = Vec2::new(-s, -c);
        let scale = self.distance * 0.9;
        self.focus += (right * dx + forward * dy) * scale;
        self.focus = self.focus.clamp(Vec2::ZERO, Vec2::splat(self.map_size));
    }

    /// Turn the view, all the way round if asked. `yaw` stays within half a
    /// turn of `home_yaw`, so anything easing home goes the short way.
    pub fn rotate(&mut self, radians: f32) {
        if radians.is_finite() {
            self.turn_to(self.yaw + radians);
        }
    }

    fn turn_to(&mut self, yaw: f32) {
        self.yaw = self.home_yaw + wrap_angle(yaw - self.home_yaw);
    }

    pub fn reset_rotation(&mut self) {
        self.yaw = self.home_yaw;
    }

    /// Make "forward" on screen point along `forward` on the ground, and
    /// turn there.
    pub fn face(&mut self, forward: Vec2) {
        self.home_yaw = if forward.length_squared() > 0.0 {
            (-forward.x).atan2(-forward.y)
        } else {
            0.0
        };
        self.yaw = self.home_yaw;
    }

    /// Where sounds are heard from: the ground point looked at, widening
    /// as the camera pulls back.
    pub fn listener(&self) -> Listener {
        Listener {
            position: self.focus,
            right: Vec2::new(self.yaw.cos(), -self.yaw.sin()),
            distance: self.distance,
        }
    }

    /// Come back from a ride: look at `focus` from the normal distance, turned
    /// the way the ride was looking (`looking`, on the ground), so the picture
    /// does not spin on the way out.
    pub fn resume_from_ride(&mut self, focus: Vec2, ground: f32, looking: Vec2) {
        self.focus = focus.clamp(Vec2::ZERO, Vec2::splat(self.map_size));
        self.focus_height = ground;
        self.set_distance(DEFAULT_DISTANCE);
        // The eye sits at `+(sin yaw, cos yaw)` from the focus, so it looks
        // along `-(sin yaw, cos yaw)`.
        if looking.length_squared() > 1e-6 {
            self.turn_to((-looking.x).atan2(-looking.y));
        } else {
            self.yaw = self.home_yaw;
        }
    }
}

/// The time constants the bird's-eye view follows its goal with, in seconds.
const PAN_EASE: f32 = 0.06;
const ZOOM_EASE: f32 = 0.08;
/// A jump further than this many view distances (about a screen) cuts.
const GLIDE_REACH: f32 = 1.0;
/// A ray flatter than this has no steady ground point to zoom about.
const ANCHOR_MIN_FALL: f32 = 0.08;

/// The ground point a zoom holds still, and where on screen it is held.
#[derive(Clone, Copy, Debug)]
struct Anchor {
    /// Normalised device coordinates.
    ndc: Vec2,
    ground: Vec3,
}

/// The weight of the bird's-eye camera: where keys, edges, the wheel and
/// jumps have asked the view to be, and the view following it. It holds
/// nothing while the view is at rest, so whatever else sets the camera (the
/// director, a saved match, the viewer) need only [`Glide::stop`] it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Glide {
    focus: Option<Vec2>,
    distance: Option<f32>,
    anchor: Option<Anchor>,
}

/// One step of following a goal that moved at `speed` over the step, with
/// time constant `tau`: exact for a steady speed, so the frame rate does not
/// change where the view is. Returns the new place.
fn follow(at: f32, from: f32, to: f32, speed: f32, tau: f32, dt: f32) -> f32 {
    if tau <= 0.0 {
        return to;
    }
    to - speed * tau + (at - from + speed * tau) * (-dt / tau).exp()
}

impl Glide {
    /// Let go: the camera stays where it is.
    pub fn stop(&mut self) {
        *self = Glide::default();
    }

    /// Whether a zoom is still holding a point under the pointer.
    #[cfg(test)]
    pub fn holding(&self) -> bool {
        self.anchor.is_some()
    }

    /// Where the zoom is going.
    pub fn distance_goal(&self, cam: &RtsCamera) -> f32 {
        self.distance.unwrap_or(cam.distance)
    }

    /// Move the view straight away by `delta` tiles (a drag), goal and all.
    pub fn drag(&mut self, cam: &mut RtsCamera, dx: f32, dy: f32) {
        let before = cam.focus;
        cam.pan(dx, dy);
        let moved = cam.focus - before;
        if let Some(goal) = &mut self.focus {
            *goal += moved;
        }
        if let Some(a) = &mut self.anchor {
            a.ground += Vec3::new(moved.x, 0.0, moved.y);
        }
    }

    /// Ask for a zoom to `factor` times the distance, holding `anchor` (a
    /// point of the screen and the ground there) if one is given, else
    /// about the middle.
    pub fn zoom(&mut self, cam: &RtsCamera, factor: f32, anchor: Option<(Vec2, Vec3)>) {
        if !factor.is_finite() {
            return;
        }
        let to = (self.distance_goal(cam) * factor).clamp(MIN_DISTANCE, MAX_DISTANCE);
        self.distance = Some(to);
        self.anchor = anchor
            .filter(|&(ndc, _)| cam.ray_through(ndc).1.y < -ANCHOR_MIN_FALL)
            .map(|(ndc, ground)| Anchor { ndc, ground });
        // The held point says where the focus goes.
        if self.anchor.is_some() {
            self.focus = None;
        }
    }

    /// Look at `p`: glide there if it is less than a screen away, else cut.
    /// Returns true for a cut.
    pub fn look_at(&mut self, cam: &mut RtsCamera, p: Vec2, smooth: bool) -> bool {
        let p = p.clamp(Vec2::ZERO, Vec2::splat(cam.map_size));
        let cut = !smooth || p.distance(cam.focus) > cam.distance * GLIDE_REACH;
        self.anchor = None;
        if cut {
            cam.focus = p;
            self.focus = None;
        } else {
            self.focus = Some(p);
        }
        cut
    }

    /// Follow the goals for `dt` seconds while the keys and edges push at
    /// `push` (screen fractions a second, right and up). With `smooth` off
    /// the view is at its goal at once.
    pub fn advance(&mut self, cam: &mut RtsCamera, push: Vec2, dt: f32, smooth: bool) {
        let dt = dt.max(0.0);
        let before = cam.focus;
        if push != Vec2::ZERO || self.focus.is_some() {
            let from = self.focus.unwrap_or(cam.focus);
            let mut ahead = cam.clone();
            ahead.focus = from;
            ahead.pan(push.x * dt, push.y * dt);
            let to = ahead.focus;
            let speed = if dt > 0.0 {
                (to - from) / dt
            } else {
                Vec2::ZERO
            };
            let tau = if smooth { PAN_EASE } else { 0.0 };
            cam.focus = Vec2::new(
                follow(cam.focus.x, from.x, to.x, speed.x, tau, dt),
                follow(cam.focus.y, from.y, to.y, speed.y, tau, dt),
            )
            .clamp(Vec2::ZERO, Vec2::splat(cam.map_size));
            let there = push == Vec2::ZERO && cam.focus.distance(to) < cam.distance * 1e-4;
            if there {
                cam.focus = to;
            }
            self.focus = (!there).then_some(to);
        }
        if let Some(a) = &mut self.anchor {
            let moved = cam.focus - before;
            a.ground += Vec3::new(moved.x, 0.0, moved.y);
        }
        if let Some(to) = self.distance {
            let tau = if smooth { ZOOM_EASE } else { 0.0 };
            // In proportion, so zooming in and out feel alike.
            let at = follow(cam.distance.ln(), to.ln(), to.ln(), 0.0, tau, dt).exp();
            let there = (at / to - 1.0).abs() < 1e-4;
            cam.set_distance(if there { to } else { at });
            self.distance = (!there).then_some(to);
        }
    }

    /// Put the held ground point back under its place on screen: after
    /// [`Glide::advance`] and the ground's height under the view are set.
    /// `still` says the height has come to rest; a finished zoom then lets
    /// go of the point.
    pub fn settle(&mut self, cam: &mut RtsCamera, still: bool) {
        let Some(a) = self.anchor else {
            return;
        };
        let (origin, dir) = cam.ray_through(a.ndc);
        if dir.y < -ANCHOR_MIN_FALL {
            let hit = origin + dir * ((a.ground.y - origin.y) / dir.y);
            let shift = Vec2::new(a.ground.x - hit.x, a.ground.z - hit.z);
            cam.focus = (cam.focus + shift).clamp(Vec2::ZERO, Vec2::splat(cam.map_size));
        }
        if still && self.distance.is_none() {
            self.anchor = None;
        }
    }
}

/// Whichever camera is in use this frame: the bird's-eye one, or the ride
/// camera on a viewport of the given aspect ratio. Everything that must
/// follow the view (picking, culling, shadows, the minimap, sound) asks this
/// instead of knowing which one it is.
#[derive(Clone, Copy)]
pub enum ActiveCamera<'a> {
    Rts(&'a RtsCamera),
    Ride(&'a FollowCamera, f32),
    Film(FilmShot, f32),
}

impl ActiveCamera<'_> {
    pub fn view_proj(self) -> Mat4 {
        match self {
            Self::Rts(c) => c.view_proj(),
            Self::Ride(c, aspect) => c.view_proj(aspect),
            Self::Film(c, aspect) => c.view_proj(aspect),
        }
    }

    pub fn eye(self) -> Vec3 {
        match self {
            Self::Rts(c) => c.eye(),
            Self::Ride(c, _) => c.eye(),
            Self::Film(c, _) => c.eye,
        }
    }

    /// The direction the camera looks.
    pub fn forward(self) -> Vec3 {
        match self {
            Self::Rts(c) => c.forward(),
            Self::Ride(c, _) => c.forward(),
            Self::Film(c, _) => c.forward(),
        }
    }

    /// World-space ray (origin on the near plane, unit direction) through a
    /// point given in normalised device coordinates.
    pub fn ray(self, ndc: Vec2) -> (Vec3, Vec3) {
        unproject(self.view_proj().inverse(), ndc)
    }

    /// Where sounds are heard from.
    pub fn listener(self) -> Listener {
        match self {
            Self::Rts(c) => c.listener(),
            Self::Ride(c, _) => c.listener(),
            Self::Film(c, _) => c.listener(),
        }
    }

    /// How wide the view is, for sizing marks that must stay readable: the
    /// zoom distance (a ride is as close as the bird's-eye camera gets).
    pub fn zoom_distance(self) -> f32 {
        match self {
            Self::Rts(c) => c.distance,
            Self::Ride(..) => MIN_DISTANCE,
            Self::Film(c, _) => c.view().1,
        }
    }

    pub fn pixel_scale(self, height: f32) -> f32 {
        match self {
            Self::Rts(c) => c.pixel_scale(height),
            Self::Ride(c, _) => c.pixel_scale(height),
            Self::Film(c, _) => height / (2.0 * (c.fov_y * 0.5).tan()),
        }
    }

    /// The height of the ground under the view, for working out where things
    /// at ground level are on screen.
    pub fn ground_plane(self) -> f32 {
        match self {
            Self::Rts(c) => c.focus_height,
            Self::Ride(c, _) => c.ground(),
            Self::Film(c, _) => c.target.y,
        }
    }

    /// The ground point and zoom distance to draw the scenery for.
    pub fn scenery_view(self) -> (Vec2, f32) {
        match self {
            Self::Rts(c) => (c.focus, c.distance),
            Self::Ride(c, _) => c.scenery_view(),
            Self::Film(c, _) => c.view(),
        }
    }
}

/// A free camera for films (a Siege's opening): an eye, what it looks at
/// and its field of view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilmShot {
    pub eye: Vec3,
    pub target: Vec3,
    /// Vertical, radians.
    pub fov_y: f32,
}

/// The far end of what a film shot draws, in tiles.
const FILM_FAR: f32 = 1500.0;

impl FilmShot {
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let view = look_at_mat4(self.eye, self.target, Vec3::Y);
        perspective(self.fov_y, aspect, 0.5, FILM_FAR) * view
    }

    pub fn forward(&self) -> Vec3 {
        (self.target - self.eye).normalize_or(Vec3::NEG_Z)
    }

    /// The ground the shot is about, and how far off it is seen from.
    pub fn view(&self) -> (Vec2, f32) {
        let at = Vec2::new(self.target.x, self.target.z);
        let far = self.eye.distance(self.target);
        (at, far.clamp(MIN_DISTANCE, MAX_DISTANCE))
    }

    pub fn listener(&self) -> Listener {
        let forward = self.forward();
        let ahead = Vec2::new(forward.x, forward.z).normalize_or(Vec2::NEG_Y);
        let (position, distance) = self.view();
        Listener {
            position,
            right: Vec2::new(-ahead.y, ahead.x),
            distance,
        }
    }
}

/// The world-space ray through a point given in normalised device
/// coordinates, from the inverse of the camera's `view_proj` (invert once to
/// take several rays through one camera).
pub fn unproject(inv: Mat4, ndc: Vec2) -> (Vec3, Vec3) {
    let near = inv * ndc.extend(0.0).extend(1.0);
    let far = inv * ndc.extend(1.0).extend(1.0);
    let near = near.xyz() / near.w;
    let far = far.xyz() / far.w;
    (near, (far - near).normalize())
}

/// How far the eye floats above the ground under it, in tiles. Soldiers are
/// 1.1 to 1.6 tall, so this is a little over head height: low enough to feel
/// the press of the line, high enough to see over the ranks ahead.
const RIDE_EYE_HEIGHT: f32 = 2.5;
/// The eye never goes closer than this to the ground under it, however the
/// smoothing lags behind a ridge.
const RIDE_MIN_CLEARANCE: f32 = 0.6;
/// How far the eye hangs behind the block's rear rank, in tiles.
const RIDE_BEHIND_REAR: f32 = 2.5;
/// Looking this far below the horizon puts the regiment in the lower half of
/// the picture with the enemy line and the sky above it.
const RIDE_PITCH: f32 = 12.0 * std::f32::consts::PI / 180.0;
/// Wider than the bird's-eye lens: close up, it gives the feeling of speed
/// and of being surrounded.
const RIDE_FOV_Y: f32 = 55.0 * std::f32::consts::PI / 180.0;
/// Near and far planes. There is a horizon to see, so the far plane
/// reaches past the haze (by 1,200 tiles it hides 95% of the ground) and
/// past the biggest map's diagonal (896 tiles a side: about 1,270), so the
/// ground fades out rather than stopping at an edge.
const RIDE_NEAR: f32 = 0.5;
const RIDE_FAR: f32 = 1300.0;
/// How far from the eye the sun's shadow map reaches while riding, in
/// tiles. The bird's-eye camera spreads the map's texels over what it sees
/// (up to 400 tiles out); a low camera sees a long strip of ground, so
/// spreading them over all of it would blur the shadows of the soldiers
/// beside you. Past this the ground is simply lit.
pub const RIDE_SHADOW_RANGE: f32 = 100.0;
/// Easing speeds, per second (the view closes `1 - e^-rate` of the gap per
/// second). Position follows briskly; turning is lazier so a block pivoting
/// on the spot swings the view round rather than snapping it; height is the
/// same as the bird's-eye camera's.
const RIDE_MOVE_RATE: f32 = 4.0;
const RIDE_TURN_RATE: f32 = 2.5;
const RIDE_GROUND_RATE: f32 = 6.0;
/// Scenery for the ride is drawn round a point this far ahead of the eye, as
/// if the bird's-eye camera were this far out (trees to 70 + 1.6 times it).
const RIDE_SCENERY_AHEAD: f32 = 40.0;
const RIDE_SCENERY_DISTANCE: f32 = 60.0;

/// How far the eye hangs behind the block's centre: half its depth and the
/// gap behind the rear rank.
fn back_for(target: RideTarget) -> f32 {
    target.depth * 0.5 + RIDE_BEHIND_REAR
}

/// What the ride camera follows, as the renderer draws it this frame.
#[derive(Clone, Copy, Debug)]
pub struct RideTarget {
    /// Centre of the block, in tiles.
    pub centre: Vec2,
    /// Unit vector of the way the block faces.
    pub facing: Vec2,
    /// Front-to-rear depth of the block, in tiles.
    pub depth: f32,
}

/// A camera that rides behind one regiment. It keeps a smoothed copy of the
/// regiment's position and heading and hangs the eye behind that, so a block
/// that turns, shoves or gives ground moves the view gently instead of
/// jerking it. Normal play never touches it.
#[derive(Clone, Copy, Debug)]
pub struct FollowCamera {
    anchor: Vec2,
    /// Heading in the map plane, radians from +x towards +y (the sim's angle).
    heading: f32,
    /// Distance from the anchor back to the eye, in tiles.
    back: f32,
    /// Smoothed ground height under the eye.
    ground: f32,
    /// Lowest the eye may be: true ground under it plus the clearance.
    floor: f32,
    /// How the view is set up: behind a block (the ride) or at a hero's own
    /// eye (docs/46).
    view: ViewKind,
}

/// What a `FollowCamera` shows.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ViewKind {
    /// Behind and above a regiment, heading eased from its facing.
    Behind,
    /// At the eye of the regiment's one man, looking where the mouse says.
    InPerson(InPerson),
}

/// How the first-person view is carried, apart from where the mouse says it
/// looks: the feel layer's bob, sway, kick and sprint widening, and the fall
/// of a dead hero's eye (`person_feel`). Presentation only: it moves what is
/// drawn, never the heading the hero's blows and steers are aimed along.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewTrim {
    /// Radians turned round the map (positive towards +y).
    pub yaw: f32,
    /// Radians up.
    pub pitch: f32,
    /// Tiles the eye is raised (negative: lowered).
    pub lift: f32,
    /// Radians added to the vertical field of view.
    pub fov: f32,
}

/// A first-person view: the mouse owns where it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
struct InPerson {
    /// The feel layer's carry of the view.
    trim: ViewTrim,
    /// Looking up (positive) or down, radians.
    pitch: f32,
    /// Height of the eye above the ground, in tiles.
    height: f32,
    /// Vertical field of view, radians.
    fov_y: f32,
    /// How far the eye hangs back from the head along the view, in tiles
    /// (the wheel pulls it out into third person), eased towards `orbit_goal`.
    orbit: f32,
    orbit_goal: f32,
    /// How far back [`FollowCamera::flip`] goes: where the wheel last had it.
    orbit_last: f32,
    /// How far back the eye may hang before something is in the way, tiles.
    clear: f32,
    /// Nearer than this is inside the hero: the view is at his eye instead.
    least: f32,
    /// How high his feet are, if not on the ground: up on a deck or a wall.
    feet: Option<f32>,
}

/// First person looks no further up or down than this, short of straight.
pub const EYE_PITCH_LIMIT: f32 = 80.0 * std::f32::consts::PI / 180.0;
/// The first-person fields of view settings may choose, degrees (vertical).
pub const EYE_FOV_RANGE: (f32, f32) = (55.0, 100.0);
/// First person's near plane. The hero's own body is drawn round the eye:
/// this is far enough out that none of his head is, and near enough that his
/// arms and chest are.
const EYE_NEAR: f32 = 0.27;
/// And third person's, where a wall may be close behind.
const THIRD_NEAR: f32 = 0.1;
/// Furthest the wheel pulls the hero's view back, in tiles.
pub const ORBIT_MAX: f32 = 14.0;
/// One wheel notch pulls the view this far, in tiles.
const ORBIT_STEP: f32 = 0.9;
/// The wheel leaves a hero no nearer than this seen from behind, in tiles.
const ORBIT_THIRD: f32 = 0.45;
/// How fast the view eases to where the wheel put it, per second.
const ORBIT_RATE: f32 = 9.0;
/// How far behind the hero third person starts, in heights of the eye, and at
/// the least in shares of the nearest it may be.
const ORBIT_START: f32 = 1.7;
const ORBIT_START_OVER: f32 = 1.4;
/// Pulled back, the eye stands over the hero's right shoulder, so he is not
/// under the crosshair: this far to the side and up, in heights of the eye,
/// once it is `SHOULDER_FULL` heights back.
const SHOULDER_SIDE: f32 = 0.3;
const SHOULDER_UP: f32 = 0.12;
const SHOULDER_FULL: f32 = 1.2;
/// The eye stops this far short of what is behind it, in tiles.
pub const CLEAR_GAP: f32 = 0.25;
/// Brought in as far as the hero's own eye, the view goes back out only once
/// there is this much more room than it needs, in tiles.
pub const CLEAR_AGAIN: f32 = 0.3;
/// How fast the eye goes back out once the way is free, per second.
const CLEAR_RATE: f32 = 3.0;

impl FollowCamera {
    /// Start exactly on the target (no swoop in from somewhere else).
    pub fn new(target: RideTarget, ground_at: impl Fn(Vec2) -> f32) -> FollowCamera {
        let mut cam = FollowCamera {
            anchor: target.centre,
            heading: heading_of(target.facing),
            back: back_for(target),
            ground: 0.0,
            floor: 0.0,
            view: ViewKind::Behind,
        };
        let g = ground_at(cam.eye_xz());
        cam.ground = g;
        cam.floor = g + RIDE_MIN_CLEARANCE;
        cam
    }

    /// Start at the eye of the regiment's man, `height` tiles above the
    /// ground, looking along its facing, on a lens of `fov_deg` degrees
    /// (vertical, clamped to the settings' range).
    pub fn in_person(
        target: RideTarget,
        height: f32,
        fov_deg: f32,
        ground_at: impl Fn(Vec2) -> f32,
    ) -> FollowCamera {
        let mut cam = FollowCamera::new(target, ground_at);
        cam.back = 0.0;
        cam.view = ViewKind::InPerson(InPerson {
            trim: ViewTrim::default(),
            pitch: 0.0,
            height,
            fov_y: fov_deg.clamp(EYE_FOV_RANGE.0, EYE_FOV_RANGE.1).to_radians(),
            orbit: 0.0,
            orbit_goal: 0.0,
            orbit_last: height * ORBIT_START,
            clear: ORBIT_MAX,
            least: ORBIT_THIRD,
            feet: None,
        });
        cam
    }

    /// Whether the view is at a hero's eye.
    pub fn is_in_person(&self) -> bool {
        matches!(self.view, ViewKind::InPerson(_))
    }

    /// The hero reaches `behind` tiles back from where he stands: third
    /// person keeps out of him.
    pub fn keep_out_of(&mut self, behind: f32) {
        if let ViewKind::InPerson(p) = &mut self.view {
            p.least = behind.max(ORBIT_THIRD);
            p.orbit_last = p.orbit_last.max(p.least * ORBIT_START_OVER);
        }
    }

    /// The hero's feet are this high (a height of the world). The view
    /// starts at the first, and eases to the next.
    pub fn stand_at(&mut self, feet: f32) {
        if let ViewKind::InPerson(p) = &mut self.view
            && p.feet.replace(feet).is_none()
        {
            self.ground = feet;
        }
    }

    /// The wheel: positive `notches` pull the view back out of the hero's
    /// head into third person, negative ones bring it back in (and the last
    /// of the way snaps to the eye). Does nothing behind a block.
    pub fn pull_back(&mut self, notches: f32) {
        if let ViewKind::InPerson(p) = self.view {
            let goal = p.orbit_goal + notches * ORBIT_STEP;
            self.set_back(if notches < 0.0 && goal < p.least {
                0.0
            } else {
                goal
            });
        }
    }

    /// Hang the view `back` tiles behind the hero (0: at its eye), easing
    /// there. Does nothing behind a block.
    pub fn set_back(&mut self, back: f32) {
        if let ViewKind::InPerson(p) = &mut self.view {
            if back < ORBIT_THIRD {
                p.orbit_goal = 0.0;
            } else {
                p.orbit_goal = back.clamp(p.least, ORBIT_MAX);
                p.orbit_last = p.orbit_goal;
            }
        }
    }

    /// Change between the hero's own eye and third person, as far back as it
    /// last was. Does nothing behind a block.
    pub fn flip(&mut self) {
        if let ViewKind::InPerson(p) = &mut self.view {
            p.orbit_goal = if p.orbit_goal > 0.0 {
                0.0
            } else {
                p.orbit_last
            };
        }
    }

    /// How far back the view is asked to hang, in tiles (0: at the eye).
    pub fn back_goal(&self) -> f32 {
        match self.view {
            ViewKind::InPerson(p) => p.orbit_goal,
            ViewKind::Behind => 0.0,
        }
    }

    /// Whether third person is what was asked for (the view may still be on
    /// its way there, or held in by a wall).
    pub fn wants_third_person(&self) -> bool {
        self.back_goal() > 0.0
    }

    /// How far back it matters to know what is in the way, in tiles: past
    /// where the eye hangs or is going, by the room `keep_clear` asks for.
    /// Zero at the eye.
    pub fn boom(&self) -> f32 {
        match self.view {
            ViewKind::InPerson(p) if p.orbit > 0.0 => {
                p.orbit.max(p.orbit_goal) + CLEAR_GAP + CLEAR_AGAIN
            }
            _ => 0.0,
        }
    }

    /// How far back the eye hangs with nothing in the way, and the nearest it
    /// may, in tiles.
    pub fn rest(&self) -> (f32, f32) {
        match self.view {
            ViewKind::InPerson(p) => (p.orbit, p.least),
            ViewKind::Behind => (0.0, 0.0),
        }
    }

    /// Where the eye is once it hangs `out` tiles back from the hero's head.
    pub fn hung(&self, out: f32) -> Vec3 {
        let head = Vec3::new(
            self.anchor.x,
            self.ground + self.eye_height(),
            self.anchor.y,
        );
        head + self.hang(out)
    }

    /// The way back from the hero's head is free for `free` tiles, or all of
    /// it (`None`): come in at once to stay on this side of what is there, as
    /// far as his own eye if there is no room behind him, and go back out
    /// gently.
    pub fn keep_clear(&mut self, dt: f32, free: Option<f32>) {
        if let ViewKind::InPerson(p) = &mut self.view {
            let free = free.map_or(ORBIT_MAX, |f| f - CLEAR_GAP);
            let shut = p.clear < p.least;
            p.clear = if free < p.least + if shut { CLEAR_AGAIN } else { 0.0 } {
                0.0
            } else if free < p.clear {
                free
            } else {
                let from = p.clear.max(p.least);
                from + (free - from) * (1.0 - (-dt.max(0.0) * CLEAR_RATE).exp())
            };
        }
    }

    /// From the head to the eye, hung `out` tiles back: along the view, and
    /// over the right shoulder.
    fn hang(&self, out: f32) -> Vec3 {
        let ViewKind::InPerson(p) = self.view else {
            return Vec3::ZERO;
        };
        let over = p.height * smooth(0.0, p.height * SHOULDER_FULL, out);
        let f = self.forward_xz();
        let level = -f * out * p.pitch.cos() + Vec2::new(-f.y, f.x) * over * SHOULDER_SIDE;
        let up = over * SHOULDER_UP - out * p.pitch.sin();
        Vec3::new(level.x, up, level.y)
    }

    /// Whether the hero is being seen from behind rather than from its eye.
    pub fn is_third_person(&self) -> bool {
        self.is_in_person() && self.orbit_out() > 0.0
    }

    /// Carry the view by `trim` from now on (replacing the last). Does
    /// nothing behind a block.
    pub fn set_trim(&mut self, trim: ViewTrim) {
        if let ViewKind::InPerson(p) = &mut self.view {
            p.trim = trim;
        }
    }

    /// The eye's height above the ground in first person, in tiles.
    pub fn eye_height(&self) -> f32 {
        match self.view {
            ViewKind::InPerson(p) => p.height,
            ViewKind::Behind => RIDE_EYE_HEIGHT,
        }
    }

    fn trim(&self) -> ViewTrim {
        match self.view {
            ViewKind::InPerson(p) => p.trim,
            ViewKind::Behind => ViewTrim::default(),
        }
    }

    /// Turn the view by the mouse: `yaw` radians round the map (positive
    /// turns towards +y, the sim's angle) and `pitch` radians up. Does
    /// nothing behind a block.
    pub fn look(&mut self, yaw: f32, pitch: f32) {
        if let ViewKind::InPerson(p) = &mut self.view {
            self.heading = wrap_angle(self.heading + yaw);
            p.pitch = (p.pitch + pitch).clamp(-EYE_PITCH_LIMIT, EYE_PITCH_LIMIT);
        }
    }

    /// Ease towards `target` over `dt` seconds. Frame-rate independent: two
    /// half-length steps land in the same place as one whole one.
    pub fn update(&mut self, dt: f32, target: RideTarget, ground_at: impl Fn(Vec2) -> f32) {
        let ease = |rate: f32| 1.0 - (-dt.max(0.0) * rate).exp();
        if self.is_in_person() {
            // The eye is the man's own: exactly where he is drawn, looking
            // where the mouse says.
            self.anchor = target.centre;
            if let ViewKind::InPerson(p) = &mut self.view {
                p.orbit += (p.orbit_goal - p.orbit) * ease(ORBIT_RATE);
                if (p.orbit - p.orbit_goal).abs() < 0.01 {
                    p.orbit = p.orbit_goal;
                }
            }
        } else {
            self.anchor += (target.centre - self.anchor) * ease(RIDE_MOVE_RATE);
            let want = heading_of(target.facing);
            self.heading += wrap_angle(want - self.heading) * ease(RIDE_TURN_RATE);
            self.back += (back_for(target) - self.back) * ease(RIDE_MOVE_RATE);
        }
        // The head stands on the ground under the man; the floor is the ground
        // under the eye (the two differ once the wheel has pulled the view back).
        let g = match self.view {
            ViewKind::InPerson(p) => p.feet.unwrap_or_else(|| ground_at(self.anchor)),
            ViewKind::Behind => ground_at(self.eye_xz()),
        };
        self.ground += (g - self.ground) * ease(RIDE_GROUND_RATE);
        self.settle_floor(ground_at);
    }

    /// Take the floor from the ground under where the eye is now.
    pub fn settle_floor(&mut self, ground_at: impl Fn(Vec2) -> f32) {
        self.floor = ground_at(self.eye_xz()) + RIDE_MIN_CLEARANCE;
    }

    /// The smoothed point the view is built around (for coming back out).
    pub fn anchor(&self) -> Vec2 {
        self.anchor
    }

    /// The way the camera looks round the map, in radians from +x towards
    /// +y (the sim's angle).
    pub fn yaw(&self) -> f32 {
        self.heading
    }

    /// Unit vector of the way the camera looks, in the map plane.
    pub fn forward_xz(&self) -> Vec2 {
        Vec2::from_angle(self.heading)
    }

    fn eye_xz(&self) -> Vec2 {
        let hang = self.hang(self.orbit_out());
        self.anchor - self.forward_xz() * self.back + Vec2::new(hang.x, hang.z)
    }

    /// How far the eye hangs back from the head (zero except in person).
    fn orbit_out(&self) -> f32 {
        let ViewKind::InPerson(p) = self.view else {
            return 0.0;
        };
        let out = p.orbit.min(p.clear);
        if out < p.least { 0.0 } else { out }
    }

    pub fn eye(&self) -> Vec3 {
        let xz = self.eye_xz();
        let height = match self.view {
            ViewKind::Behind => RIDE_EYE_HEIGHT,
            ViewKind::InPerson(p) => p.height,
        };
        let trim = self.trim();
        let y = self.ground + height + trim.lift + self.hang(self.orbit_out()).y;
        // A fallen eye may go below the usual clearance, down to the grass.
        let floor = if trim.lift < 0.0 {
            self.floor - RIDE_MIN_CLEARANCE + 0.2
        } else {
            self.floor
        };
        Vec3::new(xz.x, y.max(floor), xz.y)
    }

    /// How high the ground is under the eye (smoothed), for working out
    /// where things at ground level are on screen.
    pub fn ground(&self) -> f32 {
        self.ground
    }

    /// How many pixels tall something 1 tile tall shows, 1 tile from the
    /// eye, on a viewport `height` pixels tall (as `RtsCamera::pixel_scale`).
    pub fn pixel_scale(&self, height: f32) -> f32 {
        height / (2.0 * (self.fov_y() * 0.5).tan())
    }

    fn fov_y(&self) -> f32 {
        match self.view {
            ViewKind::Behind => RIDE_FOV_Y,
            ViewKind::InPerson(p) => (p.fov_y + p.trim.fov).clamp(0.2, 2.6),
        }
    }

    fn pitch(&self) -> f32 {
        match self.view {
            ViewKind::Behind => -RIDE_PITCH,
            ViewKind::InPerson(p) => p.pitch,
        }
    }

    /// The ground point and "zoom distance" to draw the scenery for: trees
    /// are drawn round a point well ahead of the eye, out to the horizon's
    /// worth that a camera pulled back to `RIDE_SCENERY_DISTANCE` would show.
    pub fn scenery_view(&self) -> (Vec2, f32) {
        (
            self.eye_xz() + self.forward_xz() * RIDE_SCENERY_AHEAD,
            RIDE_SCENERY_DISTANCE,
        )
    }

    /// The direction the camera looks.
    pub fn forward(&self) -> Vec3 {
        let trim = self.trim();
        let f = Vec2::from_angle(self.heading + trim.yaw);
        let pitch = (self.pitch() + trim.pitch).clamp(-1.55, 1.55);
        Vec3::new(f.x * pitch.cos(), pitch.sin(), f.y * pitch.cos())
    }

    /// The view and projection matrix on a viewport of this `aspect` ratio.
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let eye = self.eye();
        let view = look_at_mat4(eye, eye + self.forward(), Vec3::Y);
        let near = match self.view {
            ViewKind::Behind => RIDE_NEAR,
            ViewKind::InPerson(_) if self.is_third_person() => THIRD_NEAR,
            ViewKind::InPerson(_) => EYE_NEAR,
        };
        let proj = perspective(self.fov_y(), aspect, near, RIDE_FAR);
        proj * view
    }

    pub fn listener(&self) -> Listener {
        let f = self.forward_xz();
        Listener {
            position: self.eye_xz(),
            right: Vec2::new(-f.y, f.x),
            // The ride listens as if zoomed fully in: the fight is loud and
            // close.
            distance: MIN_DISTANCE,
        }
    }
}

/// Where a ray first meets a block of soldiers, as a distance along `dir`.
///
/// The block is an upright box: `half` is half its extent along (`facing`,
/// across it), in tiles, and it spans `low..high` in height. From a low
/// camera a ray aimed at a soldier lands on the ground far behind the block
/// (a ray 3 degrees below the horizon travels 18 tiles to fall one soldier's
/// height), so picking by ground point alone would miss it; this picks the
/// body instead.
pub fn ray_hits_block(
    origin: Vec3,
    dir: Vec3,
    centre: Vec2,
    facing: Vec2,
    half: Vec2,
    (low, high): (f32, f32),
) -> Option<f32> {
    // Into the block's own frame: x along its facing, z across it.
    let across_axis = Vec2::new(-facing.y, facing.x);
    let local = |v: Vec2| Vec2::new(v.dot(facing), v.dot(across_axis));
    let o = local(Vec2::new(origin.x, origin.z) - centre);
    let d = local(Vec2::new(dir.x, dir.z));
    ray_box(
        Vec3::new(o.x, origin.y, o.y),
        Vec3::new(d.x, dir.y, d.y),
        Vec3::new(-half.x, low, -half.y),
        Vec3::new(half.x, high, half.y),
    )
}

/// Heading angle of a facing vector (the sim's convention: 0 is +x, a quarter
/// turn is +y). A zero vector faces +x.
fn heading_of(facing: Vec2) -> f32 {
    if facing.length_squared() > 1e-6 {
        facing.y.atan2(facing.x)
    } else {
        0.0
    }
}

/// An angle difference folded into -pi..pi, so turns take the short way round.
pub(crate) fn wrap_angle(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    a - tau * (a / tau).round()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far, in pixels of a 1280x720 window, `p` shows from `ndc`.
    fn off_by(cam: &RtsCamera, p: Vec3, ndc: Vec2) -> f32 {
        let clip = cam.view_proj() * p.extend(1.0);
        ((clip.xy() / clip.w - ndc) * Vec2::new(640.0, 360.0)).length()
    }

    #[test]
    fn zooming_holds_the_ground_under_the_pointer() {
        for (ndc, factor) in [
            (Vec2::new(0.6, 0.5), 0.5),
            (Vec2::new(-0.8, -0.6), 0.4),
            (Vec2::new(0.3, -0.2), 1.9),
        ] {
            let mut cam = RtsCamera::new(512.0, Vec2::splat(256.0));
            cam.focus_height = 2.0;
            cam.yaw = 0.3;
            let (o, d) = cam.ray_through(ndc);
            let ground = o + d * ((3.5 - o.y) / d.y);
            let mut glide = Glide::default();
            glide.zoom(&cam, factor, Some((ndc, ground)));
            for frame in 0..90 {
                glide.advance(&mut cam, Vec2::ZERO, 1.0 / 60.0, true);
                // The ground under the view rises as it goes.
                cam.focus_height += (4.0 - cam.focus_height) * 0.1;
                let still = (cam.focus_height - 4.0).abs() < 0.01;
                glide.settle(&mut cam, still);
                let off = off_by(&cam, ground, ndc);
                assert!(off < 1.0, "frame {frame}: {off} px");
            }
            assert!(!glide.holding());
            assert!((cam.distance - DEFAULT_DISTANCE * factor).abs() < 0.1);
        }
    }

    #[test]
    fn the_ease_does_not_depend_on_the_frame_rate() {
        let run = |fps: u32| {
            let mut cam = RtsCamera::new(512.0, Vec2::splat(256.0));
            let mut glide = Glide::default();
            glide.zoom(&cam, 0.5, None);
            let mut seen = Vec::new();
            // Half a second of a held key, then let go, sampled each sixth.
            for frame in 0..fps {
                let push = if frame < fps / 2 { Vec2::X } else { Vec2::ZERO };
                // The pan's reach follows the distance, so hold it first.
                glide.advance(&mut cam, push, 1.0 / fps as f32, true);
                if (frame + 1) % (fps / 6) == 0 {
                    seen.push((cam.focus, cam.distance));
                }
            }
            seen
        };
        for (i, (a, b)) in run(30).iter().zip(run(144)).enumerate() {
            assert!((a.1 - b.1).abs() < 0.01, "{i}: {} {}", a.1, b.1);
        }
        let pan = |fps: u32| {
            let mut cam = RtsCamera::new(512.0, Vec2::splat(256.0));
            let mut glide = Glide::default();
            let mut seen = Vec::new();
            for frame in 0..fps {
                let push = if frame < fps / 2 { Vec2::X } else { Vec2::ZERO };
                glide.advance(&mut cam, push, 1.0 / fps as f32, true);
                if (frame + 1) % (fps / 6) == 0 {
                    seen.push(cam.focus);
                }
            }
            seen
        };
        for (i, (a, b)) in pan(30).iter().zip(pan(144)).enumerate() {
            assert!(a.distance(b) < 0.01, "{i}: {a} {b}");
        }
    }

    #[test]
    fn a_short_jump_glides_and_a_long_one_cuts() {
        let mut cam = RtsCamera::new(512.0, Vec2::splat(256.0));
        let mut glide = Glide::default();
        assert!(!glide.look_at(&mut cam, Vec2::new(300.0, 256.0), true));
        assert_eq!(cam.focus, Vec2::splat(256.0));
        glide.advance(&mut cam, Vec2::ZERO, 0.06, true);
        assert!(cam.focus.x > 256.0 && cam.focus.x < 300.0);
        glide.advance(&mut cam, Vec2::ZERO, 2.0, true);
        assert_eq!(cam.focus, Vec2::new(300.0, 256.0));
        assert!(glide.look_at(&mut cam, Vec2::new(20.0, 20.0), true));
        assert_eq!(cam.focus, Vec2::new(20.0, 20.0));
        assert!(glide.look_at(&mut cam, Vec2::new(30.0, 20.0), false));
    }

    #[test]
    fn screen_axes_are_perpendicular_to_each_other_and_the_view() {
        let mut cam = RtsCamera::new(256.0, Vec2::ZERO);
        for (yaw, pitch) in [(0.0, 0.4), (1.0, 1.2), (-2.0, 0.05)] {
            cam.yaw = yaw;
            cam.pitch = pitch;
            let (right, up) = cam.screen_axes();
            let back = -cam.forward();
            assert!(right.dot(up).abs() < 1e-5);
            assert!(right.dot(back).abs() < 1e-5);
            assert!(up.dot(back).abs() < 1e-5);
            assert!(up.y > 0.0, "up is up");
        }
        // Turned to the default, right is east.
        cam.yaw = 0.0;
        assert!((cam.screen_axes().0 - Vec3::X).length() < 1e-5);
    }

    #[test]
    fn centre_ray_hits_focus() {
        let cam = RtsCamera::new(256.0, Vec2::new(100.0, 120.0));
        let (o, d) = ActiveCamera::Rts(&cam).ray(Vec2::ZERO);
        let t = -o.y / d.y;
        let hit = o + d * t;
        assert!(
            (hit.x - 100.0).abs() < 0.01 && (hit.z - 120.0).abs() < 0.01,
            "{hit}"
        );
    }

    #[test]
    fn zooming_in_tilts_the_view_toward_the_horizon() {
        let mut cam = RtsCamera::new(256.0, Vec2::ZERO);
        assert_eq!(cam.pitch, PITCH);
        cam.set_distance(cam.distance * 1000.0);
        assert_eq!(cam.pitch, PITCH);
        let mut last = cam.pitch;
        for _ in 0..40 {
            cam.set_distance(cam.distance * 0.9);
            assert!(cam.pitch <= last + 1e-6);
            last = cam.pitch;
        }
        assert!((cam.pitch - CLOSE_PITCH).abs() < 1e-5);
        assert_eq!(cam.distance, MIN_DISTANCE);
    }

    #[test]
    fn zoom_is_clamped() {
        let mut cam = RtsCamera::new(256.0, Vec2::ZERO);
        cam.set_distance(cam.distance * 1000.0);
        assert_eq!(cam.distance, MAX_DISTANCE);
        let mut glide = Glide::default();
        glide.zoom(&cam, f32::NAN, None);
        assert_eq!(glide.distance_goal(&cam), MAX_DISTANCE);
    }

    #[test]
    fn the_view_turns_all_the_way_round() {
        use std::f32::consts::{PI, TAU};
        for home in [Vec2::NEG_Y, Vec2::Y] {
            let mut cam = RtsCamera::new(256.0, Vec2::splat(128.0));
            cam.face(home);
            let start = cam.forward();
            // A quarter, a half and three quarters round, then back where it
            // began, never more than half a turn from home.
            for quarter in 1..=4 {
                cam.rotate(TAU / 4.0);
                assert!((cam.yaw - cam.home_yaw).abs() <= PI + 1e-5);
                let turned = Vec2::new(start.x, start.z)
                    .rotate(Vec2::from_angle(-TAU / 4.0 * quarter as f32));
                let now = cam.forward();
                assert!(Vec2::new(now.x, now.z).distance(turned) < 1e-4, "{quarter}");
            }
        }
    }

    #[test]
    fn facing_south_turns_the_view_round() {
        let mut cam = RtsCamera::new(256.0, Vec2::new(128.0, 128.0));
        cam.face(Vec2::Y);
        // The eye sits north of the focus, looking south.
        assert!(cam.eye().z < 128.0);
        // Panning "up" the screen moves the view south.
        cam.pan(0.0, 0.1);
        assert!(cam.focus.y > 128.0);
        cam.rotate(1.0);
        cam.reset_rotation();
        assert_eq!(cam.yaw, cam.home_yaw);
        cam.face(Vec2::NEG_Y);
        assert_eq!(cam.yaw, 0.0);
    }

    #[test]
    fn pixel_scale_gives_the_projected_size() {
        let cam = RtsCamera::new(256.0, Vec2::ZERO);
        let expected = 760.0 / (2.0 * 17.5_f32.to_radians().tan());
        let scale = cam.pixel_scale(760.0);
        assert!((scale - expected).abs() < 0.01, "{scale} vs {expected}");
    }

    /// The ray through `ndc` of a ride camera on a 1.6 aspect screen.
    fn ray(cam: &FollowCamera, ndc: Vec2) -> (Vec3, Vec3) {
        ActiveCamera::Ride(cam, 1.6).ray(ndc)
    }

    fn flat(_: Vec2) -> f32 {
        3.0
    }

    fn target(centre: Vec2, facing: Vec2) -> RideTarget {
        RideTarget {
            centre,
            facing,
            depth: 3.0,
        }
    }

    #[test]
    fn ride_eye_sits_behind_the_rear_rank_and_above_head_height() {
        let t = target(Vec2::new(100.0, 100.0), Vec2::X);
        let cam = FollowCamera::new(t, flat);
        let eye = cam.eye();
        // Facing +x: behind is smaller x, same z. Half the depth plus the gap.
        assert!(
            (eye.x - (100.0 - 1.5 - RIDE_BEHIND_REAR)).abs() < 1e-4,
            "{eye}"
        );
        assert!((eye.z - 100.0).abs() < 1e-4);
        assert!((eye.y - (3.0 + RIDE_EYE_HEIGHT)).abs() < 1e-4);
        const { assert!(RIDE_EYE_HEIGHT > 1.6, "above the tallest soldier's head") };
    }

    #[test]
    fn in_person_eye_is_at_the_mans_own_position_and_height() {
        let t = target(Vec2::new(100.0, 60.0), Vec2::X);
        let mut cam = FollowCamera::in_person(t, 1.4, 75.0, flat);
        assert!(cam.is_in_person());
        let eye = cam.eye();
        assert!(
            (eye.x - 100.0).abs() < 1e-4 && (eye.z - 60.0).abs() < 1e-4,
            "{eye}"
        );
        assert!((eye.y - (3.0 + 1.4)).abs() < 1e-4);
        // It follows the man exactly, with no easing.
        let moved = target(Vec2::new(103.0, 61.0), Vec2::X);
        cam.update(0.016, moved, flat);
        let eye = cam.eye();
        assert!(
            (eye.x - 103.0).abs() < 1e-4 && (eye.z - 61.0).abs() < 1e-4,
            "{eye}"
        );
    }

    #[test]
    fn in_person_looks_where_the_mouse_says_not_where_the_man_faces() {
        let t = target(Vec2::new(50.0, 50.0), Vec2::X);
        let mut cam = FollowCamera::in_person(t, 1.4, 75.0, flat);
        cam.look(std::f32::consts::FRAC_PI_2, 0.0);
        // The man still faces +x; the view now looks along +y.
        cam.update(1.0, t, flat);
        let f = cam.forward();
        assert!(f.x.abs() < 1e-4 && (f.z - 1.0).abs() < 1e-4, "{f}");
    }

    #[test]
    fn the_wheel_pulls_a_hero_view_back_into_third_person_and_in_again() {
        let t = target(Vec2::new(50.0, 50.0), Vec2::X);
        let mut cam = FollowCamera::in_person(t, 1.4, 75.0, flat);
        let head = cam.eye();
        assert!(!cam.is_third_person());
        cam.pull_back(5.0);
        for _ in 0..200 {
            cam.update(0.05, t, flat);
        }
        assert!(cam.is_third_person());
        let out = cam.eye();
        assert!(out.x < head.x - 3.0, "the eye hangs behind the hero");
        cam.pull_back(-20.0);
        for _ in 0..200 {
            cam.update(0.05, t, flat);
        }
        assert!(!cam.is_third_person(), "scrolled all the way in is the eye");
        assert!((cam.eye() - head).length() < 0.01);
    }

    /// A hero's view, settled `back` tiles behind him.
    fn settled(back: f32) -> (FollowCamera, RideTarget) {
        let t = target(Vec2::new(50.0, 50.0), Vec2::X);
        let mut cam = FollowCamera::in_person(t, 1.4, 75.0, flat);
        cam.set_back(back);
        settle(&mut cam, t);
        (cam, t)
    }

    fn settle(cam: &mut FollowCamera, t: RideTarget) {
        for _ in 0..200 {
            cam.update(0.05, t, flat);
        }
    }

    #[test]
    fn one_key_changes_between_first_and_third_person() {
        let (mut cam, t) = settled(0.0);
        cam.flip();
        assert!(cam.wants_third_person());
        settle(&mut cam, t);
        assert!(cam.is_third_person(), "never pulled back before");
        cam.pull_back(2.0);
        let far = cam.back_goal();
        cam.flip();
        assert!(!cam.wants_third_person());
        settle(&mut cam, t);
        assert!(!cam.is_third_person());
        cam.flip();
        assert_eq!(cam.back_goal(), far, "as far back as it last was");
    }

    #[test]
    fn third_person_leaves_the_hero_to_the_left_of_the_crosshair() {
        let (cam, t) = settled(3.0);
        let to_hero = t.centre - Vec2::new(cam.eye().x, cam.eye().z);
        let ahead = cam.forward_xz();
        // Facing +X with +Z to the south, his right hand is +Z.
        assert!(ahead.x > 0.9 && to_hero.y < -0.3, "{to_hero:?}");
        assert!(to_hero.x > 2.5);
    }

    #[test]
    fn a_wall_brings_third_person_in_at_once_and_lets_it_out_gently() {
        let (mut cam, _) = settled(4.0);
        let far = cam.eye();
        assert!((cam.hung(4.0) - far).length() < 1e-4);
        cam.keep_clear(0.016, Some(2.0));
        let near = cam.eye();
        assert!(near.x > far.x + 2.0, "{near}");
        cam.keep_clear(0.016, None);
        assert!(cam.eye().x > far.x + 1.5, "gently");
        for _ in 0..200 {
            cam.keep_clear(0.05, None);
        }
        assert!((cam.eye() - far).length() < 0.01);
    }

    #[test]
    fn with_no_room_behind_him_the_view_is_the_heros_own_and_does_not_flicker() {
        let (mut cam, t) = settled(4.0);
        cam.keep_out_of(1.2);
        cam.keep_clear(0.016, Some(1.3));
        assert!(!cam.is_third_person() && cam.wants_third_person());
        assert!((cam.eye().x - t.centre.x).abs() < 1e-4, "at the eye itself");
        cam.keep_clear(0.016, Some(1.5));
        assert!(!cam.is_third_person(), "only just room: he stays");
        cam.keep_clear(0.016, Some(2.5));
        assert!(cam.is_third_person());
        assert!(t.centre.x - cam.eye().x >= 1.2, "never inside him");
        // One notch out of the head is out of him too, and one in is back.
        cam.set_back(0.0);
        cam.pull_back(1.0);
        assert_eq!(cam.back_goal(), 1.2);
        cam.pull_back(-1.0);
        assert_eq!(cam.back_goal(), 0.0);
    }

    #[test]
    fn a_hero_up_on_a_deck_is_seen_from_there_and_the_bank_behind_stays_low() {
        let (mut cam, t) = settled(0.0);
        cam.stand_at(5.0);
        settle(&mut cam, t);
        assert!((cam.eye().y - 6.4).abs() < 0.01, "{}", cam.eye());
        // Looking up from behind, the eye may sink below the deck, to the
        // ground there.
        cam.set_back(6.0);
        cam.look(0.0, 1.0);
        settle(&mut cam, t);
        assert!(cam.eye().y < 5.0, "{}", cam.eye());
    }

    #[test]
    fn in_person_pitch_is_clamped_short_of_straight_up_or_down() {
        let t = target(Vec2::new(50.0, 50.0), Vec2::X);
        let mut cam = FollowCamera::in_person(t, 1.4, 75.0, flat);
        cam.look(0.0, 10.0);
        assert!((cam.forward().y - EYE_PITCH_LIMIT.sin()).abs() < 1e-5);
        cam.look(0.0, -20.0);
        assert!((cam.forward().y + EYE_PITCH_LIMIT.sin()).abs() < 1e-5);
    }

    #[test]
    fn in_person_field_of_view_is_clamped_to_what_settings_allow() {
        let t = target(Vec2::new(50.0, 50.0), Vec2::X);
        let wide = FollowCamera::in_person(t, 1.4, 500.0, flat);
        let narrow = FollowCamera::in_person(t, 1.4, 1.0, flat);
        let scale = |cam: &FollowCamera| cam.pixel_scale(1000.0);
        let want = |deg: f32| 1000.0 / (2.0 * (deg.to_radians() * 0.5).tan());
        assert!((scale(&wide) - want(EYE_FOV_RANGE.1)).abs() < 0.01);
        assert!((scale(&narrow) - want(EYE_FOV_RANGE.0)).abs() < 0.01);
    }

    #[test]
    fn looking_does_nothing_behind_a_block() {
        let t = target(Vec2::new(50.0, 50.0), Vec2::X);
        let mut cam = FollowCamera::new(t, flat);
        let before = cam.forward();
        cam.look(1.0, 0.5);
        assert_eq!(cam.forward(), before);
    }

    #[test]
    fn ride_eye_stays_above_ground_even_on_a_sudden_ridge() {
        let mut cam = FollowCamera::new(target(Vec2::new(50.0, 50.0), Vec2::X), flat);
        // The ground under the eye jumps up 10 tiles; the smoothed height has
        // not caught up yet, but the eye must not be under the terrain.
        let ridge = |_: Vec2| 13.0;
        cam.update(0.016, target(Vec2::new(50.0, 50.0), Vec2::X), ridge);
        assert!(
            cam.eye().y >= 13.0 + RIDE_MIN_CLEARANCE - 1e-4,
            "{}",
            cam.eye()
        );
        // And it keeps the clearance while it settles.
        for _ in 0..600 {
            cam.update(0.016, target(Vec2::new(50.0, 50.0), Vec2::X), ridge);
            assert!(cam.eye().y >= 13.0 + RIDE_MIN_CLEARANCE - 1e-4);
        }
        assert!((cam.eye().y - (13.0 + RIDE_EYE_HEIGHT)).abs() < 0.01);
    }

    #[test]
    fn ride_follows_a_marching_block_and_converges() {
        let mut cam = FollowCamera::new(target(Vec2::ZERO, Vec2::Y), flat);
        let goal = target(Vec2::new(30.0, -20.0), Vec2::new(1.0, 1.0).normalize());
        for _ in 0..600 {
            cam.update(0.016, goal, flat);
        }
        assert!(cam.anchor().distance(goal.centre) < 0.01);
        assert!(cam.forward_xz().distance(goal.facing) < 0.01);
    }

    #[test]
    fn ride_damping_does_not_depend_on_frame_rate() {
        let goal = target(Vec2::new(10.0, 5.0), Vec2::new(0.0, -1.0));
        let start = target(Vec2::ZERO, Vec2::X);
        let mut coarse = FollowCamera::new(start, flat);
        let mut fine = FollowCamera::new(start, flat);
        coarse.update(0.2, goal, flat);
        for _ in 0..20 {
            fine.update(0.01, goal, flat);
        }
        assert!(coarse.anchor().distance(fine.anchor()) < 1e-3);
        assert!(coarse.forward_xz().distance(fine.forward_xz()) < 1e-3);
    }

    #[test]
    fn ride_turns_the_short_way_round() {
        // From facing just past -x (heading near +pi) to just before it
        // (heading near -pi) is a tiny turn, not nearly a full circle.
        let a = Vec2::from_angle(3.0);
        let b = Vec2::from_angle(-3.0);
        let mut cam = FollowCamera::new(target(Vec2::ZERO, a), flat);
        cam.update(0.016, target(Vec2::ZERO, b), flat);
        assert!(cam.forward_xz().dot(a) > 0.99, "{}", cam.forward_xz());
    }

    #[test]
    fn ride_ray_through_screen_centre_hits_the_ground_ahead() {
        let t = target(Vec2::new(100.0, 100.0), Vec2::X);
        let cam = FollowCamera::new(t, flat);
        let (o, d) = ray(&cam, Vec2::ZERO);
        assert!(d.y < 0.0, "looks down");
        let hit = o + d * ((3.0 - o.y) / d.y);
        // In front of the block (further along +x than its centre), on its line.
        assert!(hit.x > 100.0, "{hit}");
        assert!((hit.z - 100.0).abs() < 0.01);
        // About 12 degrees down from 2 tiles up: a bit under 10 tiles away.
        let ahead = hit.x - cam.eye().x;
        assert!(
            (ahead - RIDE_EYE_HEIGHT / RIDE_PITCH.tan()).abs() < 0.05,
            "{ahead}"
        );
    }

    #[test]
    fn ride_ray_right_of_centre_lands_to_the_blocks_right() {
        let cam = FollowCamera::new(target(Vec2::new(100.0, 100.0), Vec2::X), flat);
        let (o, d) = ray(&cam, Vec2::new(0.5, -0.3));
        let hit = o + d * ((3.0 - o.y) / d.y);
        // Facing +x with +y up, +z is the right-hand side.
        assert!(hit.z > 100.0, "{hit}");
    }

    #[test]
    fn ride_listener_is_the_eye_with_the_right_ear_to_the_right() {
        let cam = FollowCamera::new(target(Vec2::new(100.0, 100.0), Vec2::X), flat);
        let l = cam.listener();
        assert!((l.position.x - cam.eye().x).abs() < 1e-4);
        assert!(l.right.distance(Vec2::Y) < 1e-4, "{}", l.right);
        assert_eq!(l.distance, MIN_DISTANCE);
        // Same convention as the bird's-eye camera: looking north, right is +x.
        let rts = RtsCamera::new(256.0, Vec2::ZERO).listener();
        let north = FollowCamera::new(target(Vec2::ZERO, Vec2::new(0.0, -1.0)), flat);
        assert!(north.listener().right.distance(rts.right) < 1e-4);
    }

    #[test]
    fn coming_back_looks_the_way_the_ride_did() {
        let mut cam = RtsCamera::new(256.0, Vec2::ZERO);
        for looking in [Vec2::NEG_Y, Vec2::X, Vec2::Y, Vec2::NEG_X] {
            cam.resume_from_ride(Vec2::new(40.0, 40.0), 2.0, looking);
            let (_, d) = ActiveCamera::Rts(&cam).ray(Vec2::ZERO);
            let ahead = Vec2::new(d.x, d.z).normalize();
            assert!(ahead.distance(looking) < 1e-3, "{looking}: {ahead}");
        }
        assert_eq!(cam.distance, DEFAULT_DISTANCE);
        assert_eq!(cam.focus, Vec2::new(40.0, 40.0));
        // A pan clamps the focus to the map.
        cam.resume_from_ride(Vec2::new(-5.0, 999.0), 0.0, Vec2::ZERO);
        assert_eq!(cam.focus, Vec2::new(0.0, 256.0));
        assert_eq!(cam.yaw, 0.0);
    }

    #[test]
    fn a_low_ray_picks_the_block_it_passes_through_not_the_ground_behind() {
        let cam = FollowCamera::new(target(Vec2::new(100.0, 100.0), Vec2::X), flat);
        let (o, d) = ray(&cam, Vec2::ZERO);
        let ground_hit = o + d * ((3.0 - o.y) / d.y);
        // A block a few tiles ahead of the eye, standing 3..4.95 high. The ray
        // goes through its body well before it reaches the ground.
        let centre = Vec2::new(o.x + 4.0, o.z);
        let hit = |c: Vec2| ray_hits_block(o, d, c, Vec2::X, Vec2::new(1.0, 2.0), (3.0, 4.95));
        assert!(hit(centre).is_some());
        // Picking by the ground point would have been more than the pick
        // radius away from the block's edge.
        assert!(ground_hit.x - (centre.x + 1.0) > 1.5, "{ground_hit}");
        // A block off to the side is missed; one behind the camera is missed.
        assert!(hit(centre + Vec2::new(0.0, 20.0)).is_none());
        assert!(hit(Vec2::new(o.x - 30.0, o.z)).is_none());
    }

    #[test]
    fn ray_block_hit_distance_is_where_the_ray_enters_the_box() {
        // Straight along +x at mid height into a 4 by 4 block centred 10 away.
        let t = ray_hits_block(
            Vec3::new(0.0, 3.5, 0.0),
            Vec3::X,
            Vec2::new(10.0, 0.0),
            Vec2::X,
            Vec2::new(2.0, 2.0),
            (3.0, 4.0),
        );
        assert!((t.unwrap() - 8.0).abs() < 1e-4);
        // Too high: passes over.
        let over = ray_hits_block(
            Vec3::new(0.0, 5.0, 0.0),
            Vec3::X,
            Vec2::new(10.0, 0.0),
            Vec2::X,
            Vec2::new(2.0, 2.0),
            (3.0, 4.0),
        );
        assert!(over.is_none());
    }

    #[test]
    fn ride_view_reaches_across_the_map() {
        // A point on the far side of the map (about 360 tiles away) is
        // inside the clip volume at the screen centre height.
        let cam = FollowCamera::new(target(Vec2::new(10.0, 128.0), Vec2::X), flat);
        let p = cam.view_proj(1.6) * glam::Vec4::new(250.0, 3.0, 128.0, 1.0);
        let ndc = p.xyz() / p.w;
        assert!(ndc.z > 0.0 && ndc.z < 1.0, "{ndc}");
    }
}
