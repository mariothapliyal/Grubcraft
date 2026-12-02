//! Point lights: lamps, torches and fires that light the ground and the
//! figures round them at night. A frame has at most [`MAX_LIGHTS`] of them,
//! the nearest ones the game picks; they are uniforms read by every lit
//! surface in `world.wgsl` (`local_lights`), so there is no extra pass and
//! no cost at all in daylight, when the list is empty. They do not cast
//! shadows. Render only: the game decides what is lit from what the viewer
//! sees.

use glam::Vec3;

/// The lights Standard and High draw, and the most in one frame (Ultra's):
/// `world.wgsl` holds `2 * BASE_LIGHTS` vectors in `Globals.lights`, and the
/// High and Ultra text the rest in `Globals.lights_extra`, after everything
/// else, where the Standard struct stops short of it.
pub const BASE_LIGHTS: usize = 24;
pub const MAX_LIGHTS: usize = 40;

/// One light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointLight {
    /// Where it shines from (tiles, `y` up).
    pub pos: Vec3,
    /// How far it reaches, in tiles; the light falls to nothing there.
    pub radius: f32,
    /// Its colour times its strength, HDR (a surface facing it takes this
    /// much light at the middle; about 1.7 is a sunlit white).
    pub color: [f32; 3],
    /// Varies how it flickers, 0 to 255.
    pub seed: u8,
}

/// The lights as the shader reads them: for each, its position and radius,
/// then its colour and seed. The first `BASE_LIGHTS` and the rest.
pub(crate) fn pack(
    lights: &[PointLight],
) -> (
    [[f32; 4]; 2 * BASE_LIGHTS],
    [[f32; 4]; 2 * (MAX_LIGHTS - BASE_LIGHTS)],
) {
    let mut base = [[0.0; 4]; 2 * BASE_LIGHTS];
    let mut extra = [[0.0; 4]; 2 * (MAX_LIGHTS - BASE_LIGHTS)];
    for (i, l) in lights.iter().take(MAX_LIGHTS).enumerate() {
        let slots = if i < BASE_LIGHTS {
            &mut base[2 * i..2 * i + 2]
        } else {
            &mut extra[2 * (i - BASE_LIGHTS)..2 * (i - BASE_LIGHTS) + 2]
        };
        slots[0] = [l.pos.x, l.pos.y, l.pos.z, l.radius.max(0.01)];
        slots[1] = [l.color[0], l.color[1], l.color[2], f32::from(l.seed)];
    }
    (base, extra)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lights_pack_in_pairs_and_the_extras_are_dropped() {
        let one = PointLight {
            pos: Vec3::new(1.0, 2.0, 3.0),
            radius: 4.0,
            color: [1.0, 0.5, 0.25],
            seed: 9,
        };
        let (base, extra) = pack(&[one; MAX_LIGHTS + 5]);
        assert_eq!(base[0], [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(base[1], [1.0, 0.5, 0.25, 9.0]);
        assert_eq!(base[2 * BASE_LIGHTS - 1][3], 9.0);
        // The lights past the base are the extra array's, and only to forty.
        assert_eq!(extra[0], [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(extra[2 * (MAX_LIGHTS - BASE_LIGHTS) - 1][3], 9.0);
        assert_eq!(pack(&[]).0[0], [0.0; 4]);
        let few = pack(&[one; BASE_LIGHTS]);
        assert_eq!(few.1[0], [0.0; 4]);
    }

    #[test]
    fn the_shader_holds_as_many_lights_as_the_renderer_sends() {
        let shader = include_str!("shaders/world.wgsl");
        assert!(
            shader.contains(&format!("lights: array<vec4<f32>, {}>", 2 * BASE_LIGHTS)),
            "world.wgsl's light array must hold 2 * BASE_LIGHTS vectors"
        );
        assert!(
            shader.contains(&format!(
                "lights_extra: array<vec4<f32>, {}>",
                2 * (MAX_LIGHTS - BASE_LIGHTS)
            )),
            "world.wgsl's extra lights must hold 2 * (MAX_LIGHTS - BASE_LIGHTS) vectors"
        );
        assert!(
            shader.contains(&format!("i < {BASE_LIGHTS}u")),
            "world.wgsl's light loops must split at BASE_LIGHTS"
        );
    }
}
