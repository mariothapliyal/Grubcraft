//! Aiming an ability with the crosshair (docs/46, 6.6). The pure half: a
//! point the crosshair finds is clamped to the ability's reach, and a
//! regiment beyond it is told how far, since the sim refuses (and says
//! nothing of) a cast out of reach for a hero its player steers; it never
//! walks to cast.

use glam::Vec2;

/// Tiles kept inside the range when clamping: the eye leads the sim's hero
/// by the steers in flight, and the sim measures from where it has the hero.
pub const REACH_MARGIN: f32 = 0.5;

/// The point to cast at: `at` itself if the hero at `hero` reaches it, else
/// the point on the line to it as far as `range` tiles reach (less
/// [`REACH_MARGIN`]), so a crosshair on far ground casts at the edge of
/// reach, along the aimed line (a dash goes as far as it can).
pub fn point_in_reach(hero: Vec2, at: Vec2, range: u8) -> Vec2 {
    let reach = (f32::from(range) - REACH_MARGIN).max(0.0);
    let to = at - hero;
    let d = to.length();
    if d <= reach || d <= f32::EPSILON {
        at
    } else {
        hero + to * (reach / d)
    }
}

/// How far a target at `at` is past the hero's reach (the sim's own test:
/// a distance of at most `range`), in whole tiles rounded up; `None` when it
/// is in reach. No margin here: a regiment the sim would take is not refused.
pub fn out_by(hero: Vec2, at: Vec2, range: u8) -> Option<u32> {
    let over = hero.distance(at) - f32::from(range);
    (over > 0.0).then(|| over.ceil() as u32)
}

/// What is said for a regiment out of reach.
pub fn too_far_text(name: &str, by: u32) -> String {
    format!("{name}: {by} tiles out of reach")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_in_reach_is_cast_where_it_is() {
        let hero = Vec2::new(10.0, 10.0);
        let at = Vec2::new(15.0, 10.0);
        assert_eq!(point_in_reach(hero, at, 10), at);
        // Exactly at the edge, less the margin.
        let edge = Vec2::new(19.5, 10.0);
        assert_eq!(point_in_reach(hero, edge, 10), edge);
    }

    #[test]
    fn a_far_point_is_clamped_along_the_aimed_line() {
        // The Ronin's Dash, range 10, aimed 30 tiles off to the north-east.
        let hero = Vec2::new(5.0, 5.0);
        let dir = Vec2::new(3.0, 4.0).normalize();
        let at = hero + dir * 30.0;
        let p = point_in_reach(hero, at, 10);
        assert!((p.distance(hero) - 9.5).abs() < 1e-4);
        assert!((p - hero).normalize().distance(dir) < 1e-4);
        // The Devourer's Burrow, range 16.
        assert!((point_in_reach(hero, at, 16).distance(hero) - 15.5).abs() < 1e-4);
        // The sim's own check (distance <= range) is met with room to spare.
        assert!(p.distance(hero) <= 10.0);
    }

    #[test]
    fn a_point_on_the_hero_or_a_range_of_nothing_is_safe() {
        let hero = Vec2::new(2.0, 2.0);
        assert_eq!(point_in_reach(hero, hero, 10), hero);
        assert_eq!(point_in_reach(hero, Vec2::new(9.0, 2.0), 0), hero);
        assert!(point_in_reach(hero, Vec2::new(f32::MAX / 4.0, 0.0), 10).is_finite());
    }

    #[test]
    fn a_regiment_out_of_reach_is_told_how_far() {
        let hero = Vec2::ZERO;
        assert_eq!(out_by(hero, Vec2::new(16.0, 0.0), 16), None);
        assert_eq!(out_by(hero, Vec2::new(15.5, 0.0), 16), None);
        assert_eq!(out_by(hero, Vec2::new(20.0, 0.0), 16), Some(4));
        assert_eq!(out_by(hero, Vec2::new(16.2, 0.0), 16), Some(1));
        assert_eq!(
            too_far_text("Fire Storm", 5),
            "Fire Storm: 5 tiles out of reach"
        );
    }
}
