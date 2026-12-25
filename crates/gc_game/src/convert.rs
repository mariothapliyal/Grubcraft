//! Numbers, angles and where a regiment is drawn: fixed-point and vector
//! conversions, poses between two ticks, dotted lines and wheel rows.

use gc_render::BoxInstance;
use gc_sim::{MoraleState, RegimentHandle, World};
use glam::Vec2;
use winit::event::MouseScrollDelta;
use winit::keyboard::KeyCode;

use crate::{MAX_ROUTE_DOTS, ROUTE_DOT, ROUTE_DOT_SPACING, scenery};

pub(crate) fn mb(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

pub(crate) fn to_fx(v: f32) -> gc_fixed::Fx {
    gc_fixed::Fx::from_raw((v * 65536.0) as i32)
}

pub(crate) fn fx_to_f32(v: gc_fixed::Fx) -> f32 {
    v.raw() as f32 / 65536.0
}

/// What the director sees of the field: where the regiments in melee are, and
/// where every regiment is, those the viewer sees.
pub(crate) fn see_the_field(
    world: &World,
    side: gc_sim::PlayerId,
    reveal: bool,
) -> (Vec<Vec2>, Vec<Vec2>) {
    let (mut melee, mut everyone) = (Vec::new(), Vec::new());
    for r in world.regiments.iter() {
        if r.morale == MoraleState::Shattered || !(reveal || world.sees(side, r.handle)) {
            continue;
        }
        let at = from_fx_vec(r.position);
        if r.engaged {
            melee.push(at);
        }
        everyone.push(at);
    }
    (melee, everyone)
}

pub(crate) fn from_fx_vec(v: gc_fixed::FxVec2) -> Vec2 {
    Vec2::new(fx_to_f32(v.x), fx_to_f32(v.y))
}

pub(crate) fn fx_vec(v: Vec2) -> gc_fixed::FxVec2 {
    gc_fixed::FxVec2::new(to_fx(v.x), to_fx(v.y))
}

/// A stable value in [-1, 1) per volley, arrow and axis.
pub(crate) fn spread_hash(seed: u32, k: usize, axis: u32) -> f32 {
    let mut x = seed ^ (k as u32).wrapping_mul(0x85EB_CA6B) ^ axis.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x >> 8) as f32 / (1u32 << 23) as f32 - 1.0
}

/// The number on a digit key, for control groups.
pub(crate) fn digit(code: KeyCode) -> Option<usize> {
    const DIGITS: [KeyCode; 10] = [
        KeyCode::Digit0,
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
    ];
    DIGITS.iter().position(|&d| d == code)
}

/// The standard a regiment in this morale state plants, if any.
pub(crate) fn banner_model(m: MoraleState) -> Option<scenery::Model> {
    match m {
        MoraleState::Steady => None,
        MoraleState::Wavering => Some(scenery::Model::BannerWavering),
        MoraleState::Routing => Some(scenery::Model::BannerRouting),
        MoraleState::Shattered => Some(scenery::Model::BannerShattered),
    }
}

pub(crate) fn drawn_pose(
    prev_positions: &[Option<(RegimentHandle, Vec2, Vec2)>],
    alpha: f32,
    r: &gc_sim::RegimentView,
) -> (Vec2, Vec2) {
    pose_between(
        prev_positions[r.handle.index as usize],
        r.handle,
        (from_fx_vec(r.position), angle_vec(r.facing)),
        alpha,
    )
}

/// Dots from `from` to `to` (neither end included) in `color`, counted in
/// `dots`; false once [`MAX_ROUTE_DOTS`] are down.
pub(crate) fn push_dots(
    instances: &mut Vec<BoxInstance>,
    from: Vec2,
    to: Vec2,
    color: [u8; 4],
    dots: &mut usize,
) -> bool {
    let leg = to - from;
    let steps = (leg.length() / ROUTE_DOT_SPACING) as usize;
    for s in 1..=steps {
        if *dots == MAX_ROUTE_DOTS {
            return false;
        }
        *dots += 1;
        instances.push(BoxInstance {
            pos: (from + leg * (s as f32 / (steps + 1) as f32)).to_array(),
            facing: [0.0, 1.0],
            size: ROUTE_DOT,
            color,
            lift: 0.0,
        });
    }
    true
}

/// A dot every [`ROUTE_DOT_SPACING`] along the line through `points`, at
/// most [`MAX_ROUTE_DOTS`].
pub(crate) fn push_line_dots(instances: &mut Vec<BoxInstance>, points: &[Vec2], color: [u8; 4]) {
    let (mut at, mut dots) = (ROUTE_DOT_SPACING, 0);
    for w in points.windows(2) {
        let leg = w[1] - w[0];
        let len = leg.length();
        while at <= len {
            if dots == MAX_ROUTE_DOTS {
                return;
            }
            dots += 1;
            instances.push(BoxInstance {
                pos: (w[0] + leg * (at / len)).to_array(),
                facing: [0.0, 1.0],
                size: ROUTE_DOT,
                color,
                lift: 0.0,
            });
            at += ROUTE_DOT_SPACING;
        }
        at -= len;
    }
}

/// Just the position of [`drawn_pose`], for the many callers that need no
/// facing (the minimap runs it over every regiment each frame).
pub(crate) fn drawn_position(
    prev_positions: &[Option<(RegimentHandle, Vec2, Vec2)>],
    alpha: f32,
    r: &gc_sim::RegimentView,
) -> Vec2 {
    let cur = from_fx_vec(r.position);
    match prev_positions[r.handle.index as usize] {
        Some((h, prev, _)) if h == r.handle => prev.lerp(cur, alpha),
        _ => cur,
    }
}

/// What a new season brings, for the message line
/// (docs/32-changing-land.md, "Seasons").
pub(crate) fn season_news(season: gc_sim::sky::Season) -> &'static str {
    use gc_sim::sky::Season;
    match season {
        Season::Spring => "Spring: Grub comes in as usual again, and any ice thaws",
        Season::Summer => "Summer: the woods are dry and catch fire easily",
        Season::Autumn => "Autumn: the harvest is in, and Grub comes in faster",
        Season::Winter => {
            "Winter: Grub comes in slower, and the shallows freeze over unless in flood: troops march across the ice"
        }
    }
}

/// Where a regiment is drawn, and which way it faces: `alpha` of the way
/// from its previous tick to the current one. A regiment with no record of
/// the previous tick (just spawned, or the slot was reused) is drawn where
/// it is. Picking, routes and the minimap use this too, so they agree with
/// what the player sees.
fn pose_between(
    prev: Option<(RegimentHandle, Vec2, Vec2)>,
    handle: RegimentHandle,
    (cur, cur_facing): (Vec2, Vec2),
    alpha: f32,
) -> (Vec2, Vec2) {
    match prev {
        // Set down elsewhere (Phase Shift), it is there at once.
        Some((h, prev, _)) if h == handle && prev.distance(cur) > crate::puppets::SET_DOWN => {
            (cur, cur_facing)
        }
        // A block that faced about this tick (its facing flipped, where a
        // turn moves it a few degrees) shows its new facing at once.
        Some((h, prev, prev_facing)) if h == handle => (
            prev.lerp(cur, alpha),
            if prev_facing.dot(cur_facing) < -0.5 {
                cur_facing
            } else {
                prev_facing.lerp(cur_facing, alpha).normalize_or(cur_facing)
            },
        ),
        _ => (cur, cur_facing),
    }
}

/// Unit vector for a simulation angle (0 = +x, a quarter turn = +y).
pub(crate) fn angle_vec(a: gc_fixed::Angle) -> Vec2 {
    Vec2::from_angle(f32::from(a.0) / 65536.0 * std::f32::consts::TAU)
}

/// How far the wheel turned, in rows (up is positive).
pub(crate) fn wheel_lines(delta: &MouseScrollDelta) -> f32 {
    match delta {
        MouseScrollDelta::LineDelta(_, y) => *y,
        MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
    }
}

/// Whole rows to scroll down for this wheel turn. A trackpad sends fractions
/// of a row: `rest` collects them until they add up.
pub(crate) fn wheel_rows(rest: &mut f32, delta: &MouseScrollDelta) -> i32 {
    *rest -= wheel_lines(delta);
    let rows = rest.trunc();
    *rest -= rows;
    rows as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    const HANDLE: RegimentHandle = RegimentHandle {
        index: 3,
        generation: 1,
    };

    #[test]
    fn a_regiment_is_aimed_at_where_it_is_drawn() {
        let prev = Some((HANDLE, Vec2::new(10.0, 0.0), Vec2::X));
        let now = (Vec2::new(12.0, 0.0), Vec2::X);
        assert_eq!(pose_between(prev, HANDLE, now, 0.0).0, Vec2::new(10.0, 0.0));
        assert_eq!(pose_between(prev, HANDLE, now, 0.5).0, Vec2::new(11.0, 0.0));
        assert_eq!(pose_between(prev, HANDLE, now, 1.0).0, Vec2::new(12.0, 0.0));
    }

    #[test]
    fn a_reused_slot_is_drawn_where_it_is() {
        let other = RegimentHandle {
            generation: 2,
            ..HANDLE
        };
        let prev = Some((other, Vec2::new(99.0, 99.0), Vec2::Y));
        let now = (Vec2::new(12.0, 0.0), Vec2::X);
        assert_eq!(pose_between(prev, HANDLE, now, 0.5), now);
        assert_eq!(pose_between(None, HANDLE, now, 0.5), now);
        // Nor does one set down across the map slide there.
        let far = Some((HANDLE, Vec2::new(60.0, 0.0), Vec2::X));
        assert_eq!(pose_between(far, HANDLE, now, 0.5), now);
    }
}
