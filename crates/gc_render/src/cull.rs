//! What a frame can leave out: what the camera and the sun do not see.

use glam::{Mat4, Vec3, Vec4};

use crate::shadows::SHADOW_SIZE;
use crate::{covered, shadows};

/// How far under the lowest ground in view a shadow may still be seen, in
/// tiles: the ground's relief, and water's bed below a bank.
pub(super) const FLOOR_MARGIN: f32 = 1.0;
/// Texels of the sun's map a shadow's soft edge can reach past its caster.
pub(super) const SOFT_TEXELS: f32 = 8.0;

/// How far a shadow can run: down the light to the lowest ground in view.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sweep {
    /// Toward the sun (unit length).
    pub toward_sun: Vec3,
    /// The lowest ground a shadow could be seen on, in tiles.
    pub floor: f32,
    /// How far past a caster's own width its shadow's soft edge reaches.
    pub soft: f32,
}

/// The least the sun stands above the horizon for a shadow's run, so a sun
/// on it does not ask for an endless one.
pub(super) const MIN_SUN_HEIGHT: f32 = 0.02;

impl Sweep {
    /// Whether the shadow of a sphere of `radius` around `center` can touch
    /// `planes`: the shadow runs from the sphere along the light down to the
    /// floor, a capsule, and it is outside only when one plane has both ends
    /// behind it.
    pub(super) fn reaches(&self, planes: &[Vec4; 6], center: Vec3, radius: f32) -> bool {
        let radius = radius + self.soft;
        let height = (center.y + radius - self.floor).max(0.0);
        let end = center - self.toward_sun * (height / self.toward_sun.y.max(MIN_SUN_HEIGHT));
        planes.iter().all(|p| {
            let d = |at: Vec3| p.truncate().dot(at) + p.w;
            d(center).max(d(end)) >= -radius
        })
    }
}

/// What a frame draws, for leaving out the soldiers nobody would see: the
/// camera's view less what the interface covers and, with shadows on, what
/// can cast a shadow into it (a soldier outside the screen can still be
/// seen by his shadow). Also the camera's whole view, for sounds and effects
/// that should start under the interface too (`in_view`).
#[derive(Clone, Copy, Debug)]
pub struct Cull {
    camera: [Vec4; 6],
    /// What opaque interface hides, each a wedge from the eye.
    covered: [Option<[Vec4; 5]>; CULL_RECTS],
    sun: Option<SunCull>,
}

/// The sun's side of a [`Cull`].
#[derive(Clone, Copy, Debug)]
struct SunCull {
    /// The sun's shadow map, past which nothing casts.
    planes: [Vec4; 6],
    /// Where shadows can land, if casters are tested against the view; none
    /// to keep all the map holds (the old test).
    sweep: Option<Sweep>,
}

/// The most covered rectangles a [`Cull`] knows.
const CULL_RECTS: usize = 2;

/// Where a figure is seen ([`Cull::shown`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// The camera sees it.
    Screen,
    /// Only its shadow is seen: it is posed and drawn into the sun's map
    /// alone.
    ShadowOnly,
    /// Nothing of it is.
    Hidden,
}

impl Cull {
    /// Sees everything; for before the first frame.
    pub const EVERYTHING: Cull = Cull {
        camera: [Vec4::new(0.0, 0.0, 0.0, 1.0); 6],
        covered: [None; CULL_RECTS],
        sun: None,
    };

    /// `camera` is the camera's view; `sun` the sun's map and, to test
    /// casters against the view, how far their shadows run.
    pub(super) fn new(camera: Mat4, sun: Option<(Mat4, Option<Sweep>)>) -> Cull {
        // A broken matrix (a window with no size yet) draws everything
        // rather than nothing.
        if !camera.is_finite() || sun.is_some_and(|(m, _)| !m.is_finite()) {
            return Cull::EVERYTHING;
        }
        Cull {
            camera: unit_planes(frustum_planes(camera)),
            covered: [None; CULL_RECTS],
            sun: sun.map(|(m, sweep)| SunCull {
                planes: unit_planes(frustum_planes(m)),
                sweep,
            }),
        }
    }

    /// The cull a renderer would make, without one, for measuring: a camera
    /// seen through `view_proj` under a sun toward `toward_sun`, on a map
    /// `map_size` tiles across whose ground lies between `floor` and
    /// `max_height`. Without `sweep`, the old test.
    pub fn measuring(
        view_proj: Mat4,
        toward_sun: Vec3,
        map_size: f32,
        floor: f32,
        max_height: f32,
        sweep: bool,
    ) -> Cull {
        let (sun, texel) = shadows::sun_view_proj(
            view_proj,
            toward_sun,
            map_size,
            max_height,
            shadows::SHADOW_RANGE,
            SHADOW_SIZE,
        );
        let sweep = sweep.then_some(Sweep {
            toward_sun,
            floor: floor - FLOOR_MARGIN,
            soft: texel * SOFT_TEXELS,
        });
        Cull::new(view_proj, Some((sun, sweep)))
    }

    /// This cull with `hidden`, in the pixels of a world drawn at `size`,
    /// covered too.
    pub(super) fn beside(
        mut self,
        view_proj: Mat4,
        hidden: &[covered::Pixels],
        size: (u32, u32),
    ) -> Cull {
        if view_proj.is_finite() {
            for (c, &r) in self.covered.iter_mut().zip(hidden) {
                *c = Some(covered::wedge(view_proj, r, size));
            }
        }
        self
    }

    /// Whether a sphere of `radius` around `center` touches the camera's
    /// whole view, the part under the interface too: for sounds, and for
    /// effects that may rise into what is drawn.
    pub fn in_view(&self, center: Vec3, radius: f32) -> bool {
        inside(&self.camera, center, radius)
    }

    /// Whether a sphere of `radius` around `center` touches the camera's
    /// view (not only the sun's), and not all of it is under the interface.
    pub fn on_screen(&self, center: Vec3, radius: f32) -> bool {
        self.in_view(center, radius)
            && !(self.covered.iter().flatten())
                .any(|w| w.iter().all(|p| p.truncate().dot(center) + p.w >= radius))
    }

    /// Where a caster within `radius` of `center` is seen. With the sweep
    /// off (the old test) all the sun's map holds counts as on screen.
    pub fn shown(&self, center: Vec3, radius: f32) -> Shown {
        if self.on_screen(center, radius) {
            return Shown::Screen;
        }
        match &self.sun {
            Some(sun) if inside(&sun.planes, center, radius) => match &sun.sweep {
                Some(s) if s.reaches(&self.camera, center, radius) => Shown::ShadowOnly,
                Some(_) => Shown::Hidden,
                None => Shown::Screen,
            },
            _ => Shown::Hidden,
        }
    }

    /// Whether a sphere of `radius` around `center` touches what is drawn,
    /// or casts a shadow on it.
    pub fn sees(&self, center: Vec3, radius: f32) -> bool {
        self.shown(center, radius) != Shown::Hidden
    }
}

/// Whether a sphere of `radius` around `center` touches what `planes` hold.
pub(super) fn inside(planes: &[Vec4; 6], center: Vec3, radius: f32) -> bool {
    planes
        .iter()
        .all(|p| p.truncate().dot(center) + p.w >= -radius)
}

pub(super) fn frustum_planes(view_proj: Mat4) -> [Vec4; 6] {
    let r0 = view_proj.row(0);
    let r1 = view_proj.row(1);
    let r2 = view_proj.row(2);
    let r3 = view_proj.row(3);
    // wgpu clip space: x,y in [-w, w], z in [0, w].
    [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2]
}

/// `planes` scaled so each normal has length one, which makes the distance
/// to a plane a distance in tiles.
pub(super) fn unit_planes(planes: [Vec4; 6]) -> [Vec4; 6] {
    planes.map(|p| {
        let len = p.truncate().length();
        if len > 0.0 { p / len } else { p }
    })
}

pub(super) fn aabb_visible(planes: &[Vec4; 6], min: Vec3, max: Vec3) -> bool {
    planes.iter().all(|p| {
        // The box corner furthest along the plane normal.
        let v = Vec3::new(
            if p.x >= 0.0 { max.x } else { min.x },
            if p.y >= 0.0 { max.y } else { min.y },
            if p.z >= 0.0 { max.z } else { min.z },
        );
        p.truncate().dot(v) + p.w >= 0.0
    })
}
