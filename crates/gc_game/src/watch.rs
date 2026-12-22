//! What the frame works out once for a whole regiment, so that it need not
//! for every man of it: whether anyone can see its men at all, and whether
//! the ground round them is open.

use gc_render::Cull;
use gc_sim::PlayerId;
use glam::{Vec2, Vec3};

use crate::art::Size;
use crate::fx_vec;

/// How far past a regiment's men (tiles) the view is looked for before its
/// puppets are left unwatched, so they are whole again before they show: men
/// at a wall are drawn up to 2.4 tiles forward of their places, and a slope
/// stands some higher than the middle of their block.
const WATCH_MARGIN: f32 = 3.0;
/// The farthest [`gc_sim::nav::Nav::open_around`] looks, in tiles.
const OPEN_LOOK_TILES: i32 = 16;

/// Where soldiers of `owner`'s block centred at `centre`, its men within
/// `extent` of it, may stand: ground in plain sight of the centre (not up a
/// cliff or down a ravine beside it), unless the centre itself is off firm
/// ground (wading out of a flood), when any firm ground will do. On open
/// ground one look answers for every man of the block.
pub fn firm_ground(
    nav: &gc_sim::nav::Nav,
    owner: PlayerId,
    centre: Vec2,
    extent: f32,
) -> impl Fn(Vec2) -> bool {
    let tiles = (extent.ceil() as i32 + 1).min(OPEN_LOOK_TILES);
    let at = fx_vec(centre);
    // Nothing within `tiles` of the centre is blocked.
    let open = nav.open_around(owner, at, tiles);
    let sighted = open || nav.standable(owner, at);
    // Short by a tile, as the look is by whole cells.
    let near = (tiles - 1) as f32;
    move |p: Vec2| {
        (open && p.distance_squared(centre) <= near * near) || {
            let p = fx_vec(p);
            nav.standable(owner, p) && (!sighted || nav.clear_line(owner, at, p))
        }
    }
}

/// Whether the camera, or the sun by their shadows, can see any of the men
/// of a block at `pos` standing `up` high, each as big as `body` and within
/// `extent` of the middle, with [`WATCH_MARGIN`] to spare.
pub fn in_sight(cull: &Cull, pos: Vec2, up: f32, extent: f32, body: Size) -> bool {
    let middle = Vec3::new(pos.x, up + body.middle, pos.y);
    cull.sees(middle, extent + body.reach + WATCH_MARGIN)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::camera::rh::{proj::directx::perspective, view::look_at_mat4};

    /// No man who would be drawn is in a block left unwatched, however tall
    /// he is and wherever in his block he stands.
    #[test]
    fn a_man_who_shows_is_in_a_block_that_is_watched() {
        let eye = Vec3::new(100.0, 25.0, 130.0);
        let view = perspective(0.61, 1.7, 1.0, 1080.0)
            * look_at_mat4(eye, Vec3::new(100.0, 0.0, 112.0), Vec3::Y);
        let sun = gc_render::LookPreset::GoldenHour.look().sun_dir();
        let cull = Cull::measuring(view, sun, 256.0, 0.0, 8.0, true);
        let (mut shown, mut unwatched) = (0, 0);
        for body in [Size::soldier(1.2, 1.3), Size::soldier(3.3, 3.5)] {
            for (x, y) in (0..80).flat_map(|x| (0..80).map(move |y| (x, y))) {
                let block = Vec2::new(60.0 + x as f32, 70.0 + y as f32);
                let extent = 4.0;
                let watched = in_sight(&cull, block, 0.0, extent, body);
                unwatched += u32::from(!watched);
                for way in 0..16 {
                    let man = block + Vec2::from_angle(way as f32 * 0.4) * extent;
                    let at = Vec3::new(man.x, body.middle, man.y);
                    if cull.sees(at, body.reach) {
                        shown += 1;
                        assert!(watched, "{block} {man} {body:?}");
                    }
                }
            }
        }
        assert!(shown > 1000 && unwatched > 1000, "{shown} {unwatched}");
    }
}
