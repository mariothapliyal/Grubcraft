//! Where the Clans' fields lie: `fg_field` and the test in `fg_clans`
//! (faction_ground.wgsl) once more, for what stands between them
//! (`ambient::yards`). The two must agree: change both.

use glam::{FloatExt, Vec2};

/// How far apart the fields' middles lie, in tiles (`FG_FIELD`).
const SPACING: f32 = 6.4;
/// Land covered this much or less has no field, nor has land with its middle
/// this near a building, in tiles, and this share of the parcels lie fallow.
pub(crate) const COVERED: f32 = 0.4;
pub(crate) const CLEAR_OF_WALLS: f32 = 2.6;
pub(crate) const FALLOW: f32 = 0.12;

/// The parcel round a place.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub mid: Vec2,
    /// How far inside its nearest edge the place is, in tiles.
    pub inside: f32,
    /// The way to that edge.
    pub out: Vec2,
    /// Its own number, 0 to 1.
    pub pick: f32,
}

/// `hash2` in world.wgsl.
fn hash2(p: Vec2) -> f32 {
    let q = (p * Vec2::new(0.1031, 0.1030)).fract_gl();
    let r = q + q.dot(Vec2::new(q.y + 33.33, q.x + 33.33));
    ((r.x + r.y) * r.x).fract_gl()
}

/// The parcel at `at`: the ground nearer its middle than any other's.
pub fn at(at: Vec2) -> Field {
    let p = at / SPACING;
    let cell = p.floor();
    let (mut first, mut second) = ((f32::MAX, Vec2::ZERO, cell), (f32::MAX, Vec2::ZERO));
    for i in 0..9 {
        let c = cell + Vec2::new((i % 3) as f32 - 1.0, (i / 3) as f32 - 1.0);
        let stray = Vec2::new(
            hash2(c + Vec2::new(7.0, 3.0)),
            hash2(c + Vec2::new(41.0, 19.0)),
        );
        let m = c + 0.5 + 0.72 * (stray - 0.5);
        let d = p.distance_squared(m);
        if d < first.0 {
            second = (first.0, first.1);
            first = (d, m, c);
        } else if d < second.0 {
            second = (d, m);
        }
    }
    let between = second.1 - first.1;
    Field {
        mid: first.1 * SPACING,
        inside: (second.0 - first.0) / (2.0 * between.length().max(0.01)) * SPACING,
        out: between.normalize_or_zero(),
        pick: hash2(first.2 + Vec2::new(29.0, 53.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_ends_where_its_edge_is_said_to_be() {
        let mut corners = 0;
        for k in 0..2000 {
            let p = Vec2::new(k as f32 * 0.37 + 5.0, (k * 7 % 400) as f32 * 0.9);
            let f = at(p);
            assert!(f.inside >= 0.0 && (0.0..1.0).contains(&f.pick), "{f:?}");
            let edge = at(p + f.out * f.inside);
            // (In a corner a third field may begin first: no crop stands this
            // near its edge, see `LandView::field_at`.)
            assert!(edge.inside < 0.3, "{p}: {edge:?}");
            corners += usize::from(edge.inside >= 0.02);
        }
        assert!(corners < 100, "{corners}");
    }

    /// The numbers here are the shader's.
    #[test]
    fn the_shader_lays_the_same_fields() {
        let shader = include_str!("../../gc_render/src/shaders/faction_ground.wgsl");
        for line in [
            format!("const FG_FIELD: f32 = {SPACING:?};"),
            format!(
                "if at.r > {COVERED:?} && at.b * 63.75 > {CLEAR_OF_WALLS:?} && field.pick > {FALLOW:?} {{"
            ),
            "let m = c + 0.5 + 0.72 * (vec2<f32>(hash2(c + vec2<f32>(7.0, 3.0)), hash2(c + vec2<f32>(41.0, 19.0))) - 0.5);".into(),
            "hash2(c1 + vec2<f32>(29.0, 53.0))".into(),
            "smoothstep(2.2, 3.4, dist)".into(),
        ] {
            assert!(shader.contains(&line), "{line}");
        }
    }
}
