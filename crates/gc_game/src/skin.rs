//! Where a shot or a ram meets a building: the surface of the building
//! models themselves, in place of the box round them. A house in the middle
//! of its yard is struck on its walls, not in the air over the fence.

use gc_assets::model::{LODS, Models, POSITION_SCALE};
use glam::{Vec2, Vec3};

/// Models lower than this (tiles) are struck as their box: rubble, floors.
const LEAST_TOP: f32 = 0.8;

type Triangle = [[i16; 3]; 3];

/// By model: the triangles of its coarsest true mesh, for the still ones
/// that stand up.
#[derive(Default)]
pub struct Skins(Vec<Box<[Triangle]>>);

impl Skins {
    /// The surfaces of `models`; `top` is how tall each stands.
    pub fn new(models: &Models<'_>, top: impl Fn(usize) -> f32) -> Skins {
        let of = |m: usize| -> Box<[Triangle]> {
            let r = &models.models[m];
            if !r.is_still() || top(m) < LEAST_TOP {
                return Box::default();
            }
            let vertices = &models.vertices[r.first_vertex as usize..][..r.vertex_count as usize];
            // The farthest levels may be pictures of the model on crossed
            // cards, which have no walls.
            let mesh = (0..LODS)
                .rev()
                .map(|lod| {
                    let [first, count] = r.lods[lod];
                    &models.indices[first as usize..][..count as usize]
                })
                .find(|mesh| mesh.iter().all(|&i| !vertices[usize::from(i)].is_coarse()));
            (mesh.unwrap_or_default().chunks_exact(3))
                .map(|t| [0, 1, 2].map(|k| vertices[usize::from(t[k])].pos))
                .collect()
        };
        Skins((0..models.models.len()).map(of).collect())
    }

    /// The first point of `model` met on the way from `from` to `to`, the
    /// model standing at `centre` with its front toward `front`. Points are
    /// on the map, their y above the model's floor.
    pub fn hit(
        &self,
        model: usize,
        centre: Vec2,
        front: Vec2,
        from: Vec3,
        to: Vec3,
    ) -> Option<Vec3> {
        let left = Vec2::new(front.y, -front.x);
        let local = |p: Vec3| {
            let on = Vec2::new(p.x, p.z) - centre;
            Vec3::new(on.dot(left), p.y, on.dot(front)) * POSITION_SCALE
        };
        let (start, way) = (local(from), local(to) - local(from));
        let first = (self.0.get(model)?.iter())
            .filter_map(|t| crossing(start, way, t.map(|p| Vec3::from(p.map(f32::from)))))
            .min_by(f32::total_cmp)?;
        Some(from.lerp(to, first))
    }

    /// How many bytes the surfaces take.
    #[cfg(test)]
    fn bytes(&self) -> usize {
        self.0.iter().map(|t| std::mem::size_of_val(&**t)).sum()
    }
}

/// How far along `way` from `start` (0 to 1) the triangle is crossed, from
/// either side.
fn crossing(start: Vec3, way: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let (ab, ac) = (b - a, c - a);
    let p = way.cross(ac);
    let det = ab.dot(p);
    if det.abs() < 1e-6 {
        return None;
    }
    let s = start - a;
    let u = s.dot(p) / det;
    let q = s.cross(ab);
    let v = way.dot(q) / det;
    let t = ac.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&t)).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_triangle_is_crossed_from_either_side_and_not_beside_it() {
        let t = [Vec3::ZERO, Vec3::X * 4.0, Vec3::Y * 4.0];
        let at = |x, y, from: f32| crossing(Vec3::new(x, y, from), Vec3::Z * -2.0 * from, t);
        assert_eq!(at(1.0, 1.0, 2.0), Some(0.5));
        assert_eq!(at(1.0, 1.0, -2.0), Some(0.5));
        assert_eq!(at(3.0, 3.0, 2.0), None);
    }

    #[test]
    fn a_hall_is_struck_on_its_own_walls_however_it_is_turned() {
        let models = crate::models::load().unwrap();
        let looks = crate::buildings::Looks::new(
            &crate::buildings::Table::new(&crate::data::load()),
            &models,
        );
        let skins = Skins::new(&models, |m| looks.top(m));
        assert!(skins.bytes() < 24 << 20, "{} bytes", skins.bytes());
        let hall = models.by_name("Clan Hall").unwrap();
        let centre = Vec2::new(30.0, 40.0);
        for front in [Vec2::Y, Vec2::X, Vec2::NEG_Y] {
            let from = centre + front * 20.0;
            let at = |p: Vec2| Vec3::new(p.x, 1.0, p.y);
            let hit = (skins.hit(hall, centre, front, at(from), at(centre))).unwrap();
            let far = Vec2::new(hit.x, hit.z).distance(centre);
            assert!(far > 0.5 && far <= looks.reach(hall), "{far}");
            // Past it, nothing.
            let side = front.perp() * 30.0;
            let missed = skins.hit(hall, centre, front, at(from + side), at(centre + side));
            assert_eq!(missed, None);
        }
    }
}
