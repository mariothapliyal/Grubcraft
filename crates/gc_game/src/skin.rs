//! Where a shot or a ram meets a building: the surface of the building
//! models themselves, in place of the box round them. A house in the middle
//! of its yard is struck on its walls, not in the air over the fence.

use gc_assets::model::{LODS, Models, POSITION_SCALE};
use glam::{Vec2, Vec3};

/// Models lower than this (tiles) are struck as their box: rubble, floors.
const LEAST_TOP: f32 = 0.8;

/// Triangles that lie together share a box this many at a time, so a shot
/// tries only those near its way.
const TOGETHER: usize = 8;
/// How far past its triangles a box reaches, in a model's own steps, so that
/// rounding never leaves one out.
const SLACK: f32 = 8.0;

type Triangle = [[i16; 3]; 3];

/// By model: the surface of its coarsest true mesh, for the still ones that
/// stand up.
#[derive(Default)]
pub struct Skins(Vec<Skin>);

#[derive(Default)]
struct Skin {
    triangles: Box<[Triangle]>,
    /// The least and most of each [`TOGETHER`] triangles in turn.
    boxes: Box<[[[i16; 3]; 2]]>,
}

impl Skin {
    fn new(mut triangles: Box<[Triangle]>) -> Skin {
        gather(&mut triangles);
        let boxes = triangles.chunks(TOGETHER).map(bounds).collect();
        Skin { triangles, boxes }
    }

    /// The triangles that the way `way` from `start` may cross, and any that
    /// share a box with them.
    fn near(&self, start: Vec3, way: Vec3) -> impl Iterator<Item = &Triangle> {
        let over = way.recip();
        (self.boxes.iter().zip(self.triangles.chunks(TOGETHER)))
            .filter(move |([least, most], _)| {
                let [least, most] = [least, most].map(|p| Vec3::from(p.map(f32::from)));
                let a = (least - SLACK - start) * over;
                let b = (most + SLACK - start) * over;
                let (enters, leaves) = (a.min(b).max_element(), a.max(b).min_element());
                enters.max(0.0) <= leaves.min(1.0)
            })
            .flat_map(|(_, triangles)| triangles)
    }
}

/// The least and most of the corners of `triangles`.
fn bounds(triangles: &[Triangle]) -> [[i16; 3]; 2] {
    let (mut least, mut most) = ([i16::MAX; 3], [i16::MIN; 3]);
    for p in triangles.iter().flatten() {
        for i in 0..3 {
            least[i] = least[i].min(p[i]);
            most[i] = most[i].max(p[i]);
        }
    }
    [least, most]
}

/// Put `triangles` in an order that keeps those near each other together:
/// halved across their longest side, again and again.
fn gather(triangles: &mut [Triangle]) {
    if triangles.len() <= TOGETHER {
        return;
    }
    let [least, most] = bounds(triangles).map(|p| p.map(i32::from));
    let longest = (0..3).max_by_key(|&i| most[i] - least[i]).unwrap_or(0);
    let half = (triangles.len() / 2).next_multiple_of(TOGETHER);
    triangles.select_nth_unstable_by_key(half, |t| {
        t.iter().map(|p| i32::from(p[longest])).sum::<i32>()
    });
    let (a, b) = triangles.split_at_mut(half);
    gather(a);
    gather(b);
}

impl Skins {
    /// The surfaces of `models`; `top` is how tall each stands.
    pub fn new(models: &Models<'_>, top: impl Fn(usize) -> f32) -> Skins {
        let of = |m: usize| {
            let r = &models.models[m];
            if !r.is_still() || top(m) < LEAST_TOP {
                return Skin::default();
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
            Skin::new(
                (mesh.unwrap_or_default().chunks_exact(3))
                    .map(|t| [0, 1, 2].map(|k| vertices[usize::from(t[k])].pos))
                    .collect(),
            )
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
        let first = first_crossed(start, way, self.0.get(model)?.near(start, way))?;
        Some(from.lerp(to, first))
    }

    /// How many bytes the surfaces take.
    #[cfg(test)]
    fn bytes(&self) -> usize {
        (self.0.iter())
            .map(|s| size_of_val(&*s.triangles) + size_of_val(&*s.boxes))
            .sum()
    }
}

/// How far along `way` from `start` (0 to 1) the first of `triangles` in it is
/// crossed.
fn first_crossed<'a>(
    start: Vec3,
    way: Vec3,
    triangles: impl Iterator<Item = &'a Triangle>,
) -> Option<f32> {
    triangles
        .filter_map(|t| crossing(start, way, t.map(|p| Vec3::from(p.map(f32::from)))))
        .min_by(f32::total_cmp)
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
    use crate::buildings::{Looks, Table};

    fn drawn() -> (Models<'static>, Looks) {
        let models = crate::models::load().unwrap();
        let looks = Looks::new(&Table::new(&crate::data::load()), &models);
        (models, looks)
    }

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
        let (models, looks) = drawn();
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

    #[test]
    fn a_shot_lands_where_trying_every_triangle_would_land_it() {
        let (models, looks) = drawn();
        let skins = Skins::new(&models, |m| looks.top(m));
        let mut struck = 0;
        for (m, skin) in skins.0.iter().enumerate() {
            for (from, to) in shots(m, &looks, 24) {
                let (start, way) = (from * POSITION_SCALE, (to - from) * POSITION_SCALE);
                let every = first_crossed(start, way, skin.triangles.iter());
                let near = first_crossed(start, way, skin.near(start, way));
                assert_eq!(near, every, "model {m}, from {from} to {to}");
                struck += usize::from(every.is_some());
            }
        }
        assert!(struck > 1000, "{struck}");
    }

    /// How long the shots of twenty regiments at one building take:
    /// `cargo test --release -p gc_game twenty_regiments -- --ignored --nocapture`
    #[test]
    #[ignore = "a timing, to be read"]
    fn twenty_regiments_volley_at_each_building() {
        let (models, looks) = drawn();
        let start = std::time::Instant::now();
        let skins = Skins::new(&models, |m| looks.top(m));
        println!("made in {:?}, {} bytes", start.elapsed(), skins.bytes());
        let mut rows = Vec::new();
        for m in 0..models.models.len() {
            if skins.0[m].triangles.is_empty() {
                continue;
            }
            let shots = shots(m, &looks, 120 * 20);
            let start = std::time::Instant::now();
            let hits = (shots.iter())
                .filter(|&&(from, to)| skins.hit(m, Vec2::ZERO, Vec2::Y, from, to).is_some())
                .count();
            let ms = start.elapsed().as_secs_f64() * 1000.0 / 20.0;
            rows.push((
                ms,
                skins.0[m].triangles.len(),
                hits,
                models.models[m].name().to_owned(),
            ));
        }
        rows.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (ms, n, hits, name) in rows.iter().take(12) {
            println!("{ms:.3} ms  {n} triangles  {hits} hits  {name}");
        }
        let all: f64 = rows.iter().map(|r| r.0).sum();
        println!("{:.3} ms mean of {}", all / rows.len() as f64, rows.len());
    }

    /// `n` shots from all round at building `model`, some past it and some
    /// straight along the map.
    fn shots(model: usize, looks: &Looks, n: usize) -> Vec<(Vec3, Vec3)> {
        let (reach, top) = (looks.reach(model), looks.top(model));
        let roll = |i: usize, k: u32| {
            let h = (i as u32 ^ (model as u32) << 16).wrapping_mul(0x9E37_79B9)
                ^ k.wrapping_mul(0x85EB_CA6B);
            let h = (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D);
            ((h ^ h >> 12).wrapping_mul(0x297A_2D39) >> 16) as f32 / 65536.0
        };
        (0..n)
            .map(|i| {
                let turn = roll(i, 1) * 4.0;
                let turn = if i % 4 == 0 { turn.floor() } else { turn };
                let out = Vec2::from_angle(turn * std::f32::consts::FRAC_PI_2);
                let edge = out * reach + out.perp() * (roll(i, 2) - 0.5) * reach;
                let to = edge - out * reach * 2.0;
                let y = 0.3 + top * roll(i, 3);
                (Vec3::new(edge.x, y, edge.y), Vec3::new(to.x, y - 0.3, to.y))
            })
            .collect()
    }
}
