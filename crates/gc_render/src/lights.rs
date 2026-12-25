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

/// Cells a side of the grid that says which lights reach where.
pub(crate) const CELLS: usize = 16;

/// Which of the first [`MAX_LIGHTS`] lights reach each cell of a square grid
/// laid over them all, so a fragment visits only those: a battle's fires cost
/// more than half the frame when every fragment tried every light. The
/// area is the grid's corner (tiles) and cells per tile on each axis; each
/// cell is two words of bits, two cells to a vector, rows along z. A cell may
/// name a light that falls just short of it, never miss one that reaches it.
pub(crate) fn cells(lights: &[PointLight]) -> ([f32; 4], [[u32; 4]; CELLS * CELLS / 2]) {
    let mut bits = [[0; 4]; CELLS * CELLS / 2];
    let lights = &lights[..lights.len().min(MAX_LIGHTS)];
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    // A little over the radius, for the rounding on either side.
    let reach = |l: &PointLight| l.radius.max(0.01) + 0.05;
    for l in lights {
        for (k, at) in [l.pos.x, l.pos.z].into_iter().enumerate() {
            lo[k] = lo[k].min(at - reach(l));
            hi[k] = hi[k].max(at + reach(l));
        }
    }
    if lights.is_empty() {
        return ([0.0; 4], bits);
    }
    let per = [0, 1].map(|k| CELLS as f32 / (hi[k] - lo[k]));
    for (i, l) in lights.iter().enumerate() {
        let span = |k: usize, at: f32| {
            let cell = |v: f32| (((v - lo[k]) * per[k]).max(0.0) as usize).min(CELLS - 1);
            cell(at - reach(l))..=cell(at + reach(l))
        };
        for z in span(1, l.pos.z) {
            for x in span(0, l.pos.x) {
                let c = z * CELLS + x;
                bits[c / 2][2 * (c % 2) + i / 32] |= 1 << (i % 32);
            }
        }
    }
    ([lo[0], lo[1], per[0], per[1]], bits)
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

    /// Every light that reaches a point is named by the point's cell, as the
    /// shader looks it up (`lights_at`).
    #[test]
    fn a_cell_names_every_light_that_reaches_it() {
        let mut roll = 7u32;
        let mut next = |most: f32| {
            roll = roll.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (roll >> 8) as f32 / 16_777_216.0 * most
        };
        for count in [1, 5, MAX_LIGHTS] {
            let lights: Vec<PointLight> = (0..count)
                .map(|_| PointLight {
                    pos: Vec3::new(400.0 + next(90.0), 3.0, next(70.0)),
                    radius: 1.0 + next(12.0),
                    color: [1.0; 3],
                    seed: 0,
                })
                .collect();
            let (area, bits) = cells(&lights);
            let mut named = 0;
            for _ in 0..4000 {
                let at = Vec3::new(380.0 + next(130.0), 3.0, next(110.0) - 20.0);
                let cx = (at.x - area[0]) * area[2];
                let cz = (at.z - area[1]) * area[3];
                let side = CELLS as f32;
                let inside = cx >= 0.0 && cz >= 0.0 && cx < side && cz < side;
                for (i, l) in lights.iter().enumerate() {
                    let c = if inside {
                        cz as usize * CELLS + cx as usize
                    } else {
                        0
                    };
                    let on = inside && bits[c / 2][2 * (c % 2) + i / 32] >> (i % 32) & 1 == 1;
                    named += usize::from(on);
                    assert!(on || at.distance(l.pos) >= l.radius, "light {i} missed");
                }
            }
            assert!(named > 0);
        }
        assert_eq!(cells(&[]).0, [0.0; 4]);
    }
}
