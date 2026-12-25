//! The sun's shadow map: a depth image of the map as the sun sees it, over
//! the part of the map in view, drawn before each frame and read by every
//! sunlit surface.

use glam::camera::rh::{proj::directx::orthographic, view::look_at_mat4};
use glam::{Mat4, Vec3, Vec4, Vec4Swizzles};

/// Texels per side of the shadow map (8 MB at 16 bits).
pub const SHADOW_SIZE: u32 = 2048;
pub const SHADOW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth16Unorm;
/// Pushes casters slightly away from the sun so lit surfaces don't shadow
/// themselves.
pub const SHADOW_BIAS: wgpu::DepthBiasState = wgpu::DepthBiasState {
    constant: 2,
    slope_scale: 2.0,
    clamp: 0.0,
};
/// Shadows reach this far from the camera, in tiles: past the far corners
/// of the view at the camera's widest zoom (260 tiles out at 55°, whose
/// far corners are about 390 tiles away).
pub const SHADOW_RANGE: f32 = 400.0;
/// The covered square's side is rounded up to this many tiles, so its
/// texel size changes in steps as the view zooms rather than every frame.
const SIDE_STEP: f32 = 16.0;
/// Shadows fade out over the outer part of the map past this fraction of
/// its half-width (`sunlight` in `shaders/world.wgsl`); the square is
/// padded so that what the camera sees stays inside it.
pub const SHADOW_FADE: f32 = 0.95;

/// The sun's view and projection, and the size of one shadow texel in
/// tiles, covering what `view_proj` shows of a map `map_size` tiles across
/// whose ground lies between 0 and `max_height`, out to `range` tiles from
/// the camera, in a map `texels` a side. `sun` points toward the sun.
pub fn sun_view_proj(
    view_proj: Mat4,
    sun: Vec3,
    map_size: f32,
    max_height: f32,
    range: f32,
    texels: u32,
) -> (Mat4, f32) {
    // The ground the view can show: along each corner's ray, from where it
    // comes down to the highest ground to where it meets the lowest (or the
    // shadow range, if nearer).
    let inv = view_proj.inverse();
    let at = |x: f32, y: f32, z: f32| {
        let p = inv * Vec4::new(x, y, z, 1.0);
        p.xyz() / p.w
    };
    let mut seen = [Vec3::ZERO; 8];
    for (i, (x, y)) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        let near = at(x, y, 0.0);
        let ray = at(x, y, 1.0) - near;
        let mut end = (range / ray.length()).min(1.0);
        let mut start = 0.0;
        if ray.y < 0.0 {
            end = end.min(-near.y / ray.y);
            start = ((max_height - near.y) / ray.y).max(0.0);
        }
        let end = end.max(0.0);
        seen[i] = near + ray * start.min(end);
        seen[i + 4] = near + ray * end;
    }
    // A fixed orientation, so moving the view only slides the covered
    // square, and sliding it by whole texels keeps shadow edges still.
    let up = if sun.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
    let view = look_at_mat4(sun, Vec3::ZERO, up);
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for p in seen {
        let v = view.transform_point3(p);
        lo = lo.min(v);
        hi = hi.max(v);
    }
    let extent = (hi.x - lo.x).max(hi.y - lo.y) / SHADOW_FADE;
    let side = (extent / SIDE_STEP).ceil().max(1.0) * SIDE_STEP;
    let texel = side / texels as f32;
    let snap = |v: f32| (v / texel).floor() * texel;
    let left = snap((lo.x + hi.x - side) * 0.5);
    let bottom = snap((lo.y + hi.y - side) * 0.5);
    // Depth covers the whole map, so hills outside the view still cast.
    let (mut near, mut far) = (f32::MAX, f32::MIN);
    for i in 0..8 {
        let corner = Vec3::new(
            if i & 1 == 0 { 0.0 } else { map_size },
            if i & 2 == 0 { 0.0 } else { max_height },
            if i & 4 == 0 { 0.0 } else { map_size },
        );
        let d = -view.transform_point3(corner).z;
        near = near.min(d);
        far = far.max(d);
    }
    let proj = orthographic(
        left,
        left + side,
        bottom,
        bottom + side,
        near - 1.0,
        far + 1.0,
    );
    (proj * view, texel)
}

/// The near cascade (Ultra): a second shadow map over a small square round
/// where the camera looks, drawn again each frame, so a soldier's shadow is
/// built of texels a fiftieth of a tile across and not a fifth. Its square
/// is `NEAR_SIDE_MIN` to `NEAR_SIDE_MAX` tiles across, as the camera's
/// distance from what it looks at asks (rounded up to `NEAR_STEP` so its
/// texels change in steps as the view zooms), and the same
/// `SHADOW_SIZE` texels a side as the far map.
pub const NEAR_SIDE_MIN: f32 = 24.0;
pub const NEAR_SIDE_MAX: f32 = 40.0;
const NEAR_STEP: f32 = 4.0;
/// The near cascade is not drawn when the camera is farther than this from
/// what it looks at, in tiles: its square would be a sliver of the view.
pub const NEAR_REACH: f32 = 220.0;
/// The share of the near square's half-width over which it gives way to
/// the far map, so the seam is a blend and not an edge (the shaders'
/// `NEAR_BLEND`).
#[cfg(test)]
pub const NEAR_BLEND: f32 = 0.1;

/// The bytes of a map `side` texels a side (16 bits a texel).
pub fn map_bytes(side: u32) -> u64 {
    u64::from(side) * u64::from(side) * 2
}

/// The near square's side for a camera `zoom` tiles from what it looks at.
pub fn near_side(zoom: f32) -> f32 {
    ((zoom * 0.7 / NEAR_STEP).ceil() * NEAR_STEP).clamp(NEAR_SIDE_MIN, NEAR_SIDE_MAX)
}

/// Where on the ground (x, z in tiles) the near square is centred: round
/// the point the camera looks at, or, for a ride or first person, a little
/// ahead of the eye along the way it faces on the ground (`ride`, which the
/// game says: a ride's `zoom` is the strategy camera's nearest, 14 tiles, so
/// the distance cannot tell the two apart). `forward` is the view's
/// direction (any length); `zoom` the distance to what is looked at.
pub fn near_centre(eye: Vec3, forward: Vec3, zoom: f32, side: f32, ride: bool) -> glam::Vec2 {
    let flat = glam::Vec2::new(forward.x, forward.z).normalize_or_zero();
    if ride {
        return glam::Vec2::new(eye.x, eye.z) + flat * side * 0.3;
    }
    let f = forward.normalize_or_zero();
    // Where the looking line meets the ground at the focus's distance.
    let at = eye + f * zoom;
    glam::Vec2::new(at.x, at.z)
}

/// The near cascade's view and projection and its texel's size in tiles:
/// a square `side` tiles across round the ground point `centre` (x, z) at
/// height `ground`, in the sun's orientation (the far map's, so the two
/// share depth), slid by whole texels so a shadow edge stays still while
/// the view pans.
pub fn near_view_proj(
    centre: glam::Vec2,
    ground: f32,
    side: f32,
    sun: Vec3,
    map_size: f32,
    max_height: f32,
) -> (Mat4, f32) {
    let up = if sun.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
    let view = look_at_mat4(sun, Vec3::ZERO, up);
    let texel = side / SHADOW_SIZE as f32;
    let snap = |v: f32| (v / texel).floor() * texel;
    let c = view.transform_point3(Vec3::new(centre.x, ground, centre.y));
    let left = snap(c.x - side * 0.5);
    let bottom = snap(c.y - side * 0.5);
    let (near, far) = depth_span(&view, map_size, max_height);
    let proj = orthographic(
        left,
        left + side,
        bottom,
        bottom + side,
        near - 1.0,
        far + 1.0,
    );
    (proj * view, texel)
}

/// How deep, in tiles, the sun's maps reach: from the map's nearest corner
/// to its farthest (as the sun sees them), a tile either side. Both maps
/// have it, whatever their square.
pub fn depth_range(sun: Vec3, map_size: f32, max_height: f32) -> f32 {
    let up = if sun.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
    let (near, far) = depth_span(&look_at_mat4(sun, Vec3::ZERO, up), map_size, max_height);
    far - near + 2.0
}

fn depth_span(view: &Mat4, map_size: f32, max_height: f32) -> (f32, f32) {
    let (mut near, mut far) = (f32::MAX, f32::MIN);
    for i in 0..8 {
        let corner = Vec3::new(
            if i & 1 == 0 { 0.0 } else { map_size },
            if i & 2 == 0 { 0.0 } else { max_height },
            if i & 4 == 0 { 0.0 } else { map_size },
        );
        let d = -view.transform_point3(corner).z;
        near = near.min(d);
        far = far.max(d);
    }
    (near, far)
}

/// How much of a pixel's shadow comes from the near map: 1 well inside its
/// square, falling to 0 at the square's edge over the outer `NEAR_BLEND` of
/// its half-width (`edge` is the larger of |x| and |y| of the pixel in the
/// near map's clip space). The shaders' cascade pick, as the tests read it.
#[cfg(test)]
pub fn near_weight(edge: f32) -> f32 {
    let t = ((edge - (1.0 - NEAR_BLEND)) / NEAR_BLEND).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// The most a shadow's soft edge reaches, in shadow texels, and the least
/// (under a quarter of the fixed edge's reach, so a soldier's foot is
/// sharper than the old map could make it).
#[cfg(test)]
pub const PENUMBRA_MAX: f32 = 8.0;
#[cfg(test)]
pub const PENUMBRA_MIN: f32 = 0.8;
/// The tallest caster the blocker search looks for, in tiles.
#[cfg(test)]
pub const BLOCKER_REACH: f32 = 24.0;

/// The radius, in shadow texels, a shadow's edge is filtered over where the
/// blocker is `blocker` tiles nearer the sun than the surface: the sun's
/// apparent radius (`sun_size`, a tangent) times that distance, over the
/// texel's size in tiles, clamped to `PENUMBRA_MIN..=PENUMBRA_MAX`.
#[cfg(test)]
pub fn penumbra_texels(sun_size: f32, blocker: f32, texel: f32) -> f32 {
    (sun_size * blocker.max(0.0) / texel).clamp(PENUMBRA_MIN, PENUMBRA_MAX)
}

/// How far the blocker search reaches, in texels: what the widest edge a
/// `BLOCKER_REACH` caster makes asks for, in the same clamp.
#[cfg(test)]
pub fn search_texels(sun_size: f32, texel: f32) -> f32 {
    penumbra_texels(sun_size, BLOCKER_REACH, texel).max(2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::camera::rh::proj::directx::perspective;

    fn camera(focus: Vec3) -> Mat4 {
        let eye = focus + Vec3::new(0.0, 90.0, 63.0);
        perspective(0.6, 1.6, 1.0, 600.0) * look_at_mat4(eye, focus, Vec3::Y)
    }

    #[test]
    fn the_shadow_map_covers_the_view_and_the_map_depth() {
        let focus = Vec3::new(200.0, 0.0, 200.0);
        // Under every look, the low suns included.
        for preset in crate::LookPreset::ALL {
            let sun = preset.look().sun_dir();
            let (m, _) = sun_view_proj(camera(focus), sun, 512.0, 40.0, SHADOW_RANGE, SHADOW_SIZE);
            for p in [
                focus,
                focus + Vec3::new(30.0, 0.0, 10.0),
                focus + Vec3::new(-30.0, 20.0, -20.0),
            ] {
                let c = m.project_point3(p);
                assert!(
                    c.x.abs() < 1.0 && c.y.abs() < 1.0,
                    "{} {p} → {c}",
                    preset.name()
                );
                assert!((0.0..1.0).contains(&c.z), "{} {p} → {c}", preset.name());
            }
            // Higher points are nearer the sun.
            let low = m.project_point3(focus).z;
            let high = m.project_point3(focus + Vec3::Y * 10.0).z;
            assert!(high < low, "{}", preset.name());
        }
    }

    #[test]
    fn the_widest_zoom_keeps_what_it_sees_clear_of_the_fade() {
        // The game camera at its widest: 260 tiles out at 55°, 35° high.
        let focus = Vec3::new(256.0, 0.0, 256.0);
        let (pitch, fov) = (55f32.to_radians(), 35f32.to_radians());
        let eye = focus + Vec3::new(0.0, pitch.sin(), pitch.cos()) * 260.0;
        let view_proj =
            perspective(fov, 16.0 / 9.0, 1.0, 1080.0) * look_at_mat4(eye, focus, Vec3::Y);
        let (m, _) = sun_view_proj(
            view_proj,
            crate::Look::default().sun_dir(),
            512.0,
            40.0,
            SHADOW_RANGE,
            SHADOW_SIZE,
        );
        let inv = view_proj.inverse();
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            // Where the corner's ray meets the ground, and the highest ground.
            let near = inv.project_point3(Vec3::new(x, y, 0.0));
            let ray = inv.project_point3(Vec3::new(x, y, 1.0)) - near;
            for h in [0.0, 40.0] {
                let p = near + ray * ((h - near.y) / ray.y);
                let c = m.project_point3(p);
                assert!(c.x.abs().max(c.y.abs()) <= SHADOW_FADE + 1e-3, "{p} → {c}");
            }
        }
    }

    #[test]
    fn panning_moves_the_map_by_whole_texels() {
        let sun = crate::Look::default().sun_dir();
        let a = Vec3::new(200.0, 0.0, 200.0);
        let b = a + Vec3::new(3.37, 0.0, 1.91);
        let (ma, ta) = sun_view_proj(camera(a), sun, 512.0, 40.0, SHADOW_RANGE, SHADOW_SIZE);
        let (mb, tb) = sun_view_proj(camera(b), sun, 512.0, 40.0, SHADOW_RANGE, SHADOW_SIZE);
        assert_eq!(ta, tb);
        // A fixed world point lands on the same sub-texel spot in both.
        let p = Vec3::new(210.0, 5.0, 190.0);
        let texels = |m: Mat4| {
            let c = m.project_point3(p);
            (glam::Vec2::new(c.x, c.y) * 0.5 + 0.5) * SHADOW_SIZE as f32
        };
        let d = texels(ma) - texels(mb);
        assert!((d - d.round()).abs().max_element() < 1e-2, "{d}");
    }

    #[test]
    fn the_near_map_costs_eight_mebibytes() {
        assert_eq!(map_bytes(SHADOW_SIZE), 8 << 20);
        assert_eq!(
            map_bytes(SHADOW_SIZE),
            u64::from(SHADOW_SIZE)
                * u64::from(SHADOW_SIZE)
                * u64::from(SHADOW_FORMAT.block_copy_size(None).unwrap())
        );
    }

    #[test]
    fn the_near_side_steps_with_the_zoom_and_stays_in_its_range() {
        assert_eq!(near_side(0.0), NEAR_SIDE_MIN);
        assert_eq!(near_side(10.0), NEAR_SIDE_MIN);
        assert_eq!(near_side(500.0), NEAR_SIDE_MAX);
        let mut last = 0.0;
        for z in 0..300 {
            let side = near_side(z as f32);
            assert!(side >= last && side % NEAR_STEP == 0.0, "{z} {side}");
            last = side;
        }
    }

    #[test]
    fn the_near_square_is_centred_on_the_focus_or_ahead_of_the_eye() {
        let eye = Vec3::new(100.0, 30.0, 100.0);
        let down = Vec3::new(0.0, -0.8, -0.6);
        let c = near_centre(eye, down, 50.0, 40.0, false);
        assert!((c - glam::Vec2::new(100.0, 70.0)).length() < 1e-3, "{c}");
        // A ride: ahead of the eye along the ground, by 0.3 of the side, at
        // the zoom the game passes for it (the strategy camera's nearest, 14
        // tiles, which is not a "close" zoom to the renderer).
        let level = Vec3::new(1.0, -0.05, 0.0);
        let side = near_side(14.0);
        assert_eq!(side, NEAR_SIDE_MIN);
        let c = near_centre(Vec3::new(10.0, 2.0, 20.0), level, 14.0, side, true);
        assert!(
            (c - glam::Vec2::new(10.0 + 0.3 * side, 20.0)).length() < 1e-3,
            "{c}"
        );
        // The strategy camera at the same zoom looks along its ray instead.
        let c = near_centre(Vec3::new(10.0, 2.0, 20.0), level, 14.0, side, false);
        assert!((c - glam::Vec2::new(24.0, 20.0)).length() < 0.1, "{c}");
        // Straight down: no direction on the ground, so under the eye.
        let c = near_centre(Vec3::new(10.0, 2.0, 20.0), -Vec3::Y, 3.0, 24.0, true);
        assert!((c - glam::Vec2::new(10.0, 20.0)).length() < 1e-3, "{c}");
    }

    #[test]
    fn the_near_map_covers_its_square_and_keeps_the_far_maps_depth() {
        let sun = crate::LookPreset::GoldenHour.look().sun_dir();
        let centre = glam::Vec2::new(200.0, 180.0);
        let (m, texel) = near_view_proj(centre, 3.0, 40.0, sun, 512.0, 40.0);
        assert_eq!(texel, 40.0 / SHADOW_SIZE as f32);
        // The point it was fitted on is inside, and near the middle.
        let c = m.project_point3(Vec3::new(centre.x, 3.0, centre.y));
        assert!(c.x.abs() < 0.1 && c.y.abs() < 0.1, "{c}");
        assert!((0.0..1.0).contains(&c.z));
        // A tile away is a few percent of the way across; 30 tiles is out.
        let e = m.project_point3(Vec3::new(centre.x + 1.0, 3.0, centre.y));
        assert!((e - c).truncate().length() < 0.15);
        let far = m.project_point3(Vec3::new(centre.x + 30.0, 3.0, centre.y));
        assert!(far.x.abs().max(far.y.abs()) > 1.0, "{far}");
        // The same depth range as the far map's (the sun's orientation is
        // the same), so a depth means the same height above in both.
        let (f, _) = sun_view_proj(
            camera(Vec3::new(200.0, 0.0, 200.0)),
            sun,
            512.0,
            40.0,
            SHADOW_RANGE,
            SHADOW_SIZE,
        );
        let p = Vec3::new(210.0, 5.0, 190.0);
        assert!((m.project_point3(p).z - f.project_point3(p).z).abs() < 1e-5);
        let range = depth_range(sun, 512.0, 40.0);
        let up = m.project_point3(p + sun * 10.0).z - m.project_point3(p).z;
        assert!((up * range + 10.0).abs() < 0.05, "{up} {range}");
    }

    #[test]
    fn the_near_map_moves_by_whole_texels() {
        let sun = crate::Look::default().sun_dir();
        let a = glam::Vec2::new(200.0, 200.0);
        let b = a + glam::Vec2::new(3.37, 1.91);
        let (ma, ta) = near_view_proj(a, 2.0, 32.0, sun, 512.0, 40.0);
        let (mb, tb) = near_view_proj(b, 2.0, 32.0, sun, 512.0, 40.0);
        assert_eq!(ta, tb);
        let p = Vec3::new(210.0, 5.0, 190.0);
        let texels = |m: Mat4| {
            let c = m.project_point3(p);
            (glam::Vec2::new(c.x, c.y) * 0.5 + 0.5) * SHADOW_SIZE as f32
        };
        let d = texels(ma) - texels(mb);
        assert!((d - d.round()).abs().max_element() < 1e-2, "{d}");
    }

    #[test]
    fn the_cascade_blend_runs_from_the_near_map_to_the_far_over_the_outer_band() {
        assert_eq!(near_weight(0.0), 1.0);
        assert_eq!(near_weight(1.0 - NEAR_BLEND), 1.0);
        assert_eq!(near_weight(1.0), 0.0);
        assert_eq!(near_weight(1.5), 0.0);
        let mut last = 1.0;
        for i in 0..=100 {
            let w = near_weight(0.8 + 0.002 * i as f32);
            assert!(w <= last + 1e-6 && (0.0..=1.0).contains(&w));
            last = w;
        }
        assert!((near_weight(1.0 - NEAR_BLEND / 2.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_penumbra_radius_scales_with_the_blocker_and_is_clamped() {
        let texel = 40.0 / SHADOW_SIZE as f32;
        // A soldier's height of caster under the real sun: the sharpest.
        assert_eq!(penumbra_texels(0.0047, 0.4, texel), PENUMBRA_MIN);
        // A tall tree under a cloud deck: the widest.
        assert_eq!(penumbra_texels(0.07, 24.0, texel), PENUMBRA_MAX);
        // In between it grows with the distance, linearly.
        let a = penumbra_texels(0.012, 6.0, texel);
        let b = penumbra_texels(0.012, 9.0, texel);
        assert!(
            a > PENUMBRA_MIN && b < PENUMBRA_MAX && (b / a - 1.5).abs() < 1e-4,
            "{a} {b}"
        );
        // The far map's texels are ten times the size: the same shadow is
        // a tenth as many of them, so mostly the floor.
        assert_eq!(penumbra_texels(0.012, 6.0, texel * 10.0), PENUMBRA_MIN);
        // Never below the floor or above the ceiling, nor for a blocker
        // that is not nearer the sun.
        assert_eq!(penumbra_texels(0.012, -3.0, texel), PENUMBRA_MIN);
        assert!(search_texels(0.012, texel) >= 2.0 && search_texels(0.07, texel) <= PENUMBRA_MAX);
    }
}
