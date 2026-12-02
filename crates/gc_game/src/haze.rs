//! The air that bends the picture: the shimmer over a fire and the ring a
//! blast pushes out (High and Ultra; docs/31-surface-detail.md, "Graphics
//! stage 4"). The effects report hot places each frame the way glows are
//! reported, and blasts as flashes with a `shock`; this keeps a ring
//! running while it expands, picks the twelve that matter most to the
//! camera and hands them to the renderer as [`Distortion`]s. Presentation
//! only: nothing here touches the simulation, and the caller has kept only
//! what the viewer sees.

use gc_render::{Distortion, Flash, Heat, MAX_DISTORTIONS};
use glam::Vec2;

/// The most rings alive at once.
const MOST_RINGS: usize = 16;
/// A shimmer is this much of itself under the reduced-shake setting (the
/// picture moves less, and never sharply); a ring, which moves the whole
/// picture outward in a blow, is dropped.
const CALM: f32 = 0.35;
/// The most rings drawn at once, of the twelve places: a barrage cannot push
/// every fire's shimmer out of the list, so the shimmer does not come and go
/// with each volley.
const RING_SLOTS: usize = 6;
/// The shimmer is no stronger than this where the camera is far (the
/// strategy view), where a pixel of it would be a tile.
const FAR_FADE: (f32, f32) = (70.0, 140.0);

struct Ring {
    flash: Flash,
    age: f32,
}

#[derive(Default)]
pub struct Haze {
    rings: Vec<Ring>,
}

impl Haze {
    pub fn clear(&mut self) {
        self.rings.clear();
    }

    /// Start a ring for each of these flashes that has a shock.
    pub fn add(&mut self, flashes: impl IntoIterator<Item = Flash>) {
        for flash in flashes.into_iter().filter(|f| f.shock > 0.0) {
            if self.rings.len() < MOST_RINGS {
                self.rings.push(Ring { flash, age: 0.0 });
            }
        }
    }

    /// The sources to draw after `dt` more seconds: `heats` are the hot
    /// places the viewer sees now, the camera looks at `focus` from
    /// `distance` tiles, and `calm` is the reduced-shake setting.
    pub fn frame(
        &mut self,
        dt: f32,
        heats: &[Heat],
        focus: Vec2,
        distance: f32,
        calm: bool,
    ) -> Vec<Distortion> {
        for ring in &mut self.rings {
            ring.age += dt.max(0.0);
        }
        self.rings.retain(|r| r.age < r.flash.life);
        let calm = if calm { CALM } else { 1.0 };
        let far = 1.0 - ((distance - FAR_FADE.0) / (FAR_FADE.1 - FAR_FADE.0)).clamp(0.0, 1.0);
        let mut rings: Vec<(f32, Distortion)> = Vec::new();
        let drawn = if calm < 1.0 { &[][..] } else { &self.rings[..] };
        for r in drawn {
            let t = (r.age / r.flash.life).clamp(0.0, 1.0);
            let reach = r.flash.shock * (1.0 - (1.0 - t) * (1.0 - t));
            let at = Vec2::new(r.flash.pos.x, r.flash.pos.z);
            rings.push((
                at.distance_squared(focus),
                Distortion {
                    pos: r.flash.pos,
                    radius: reach.max(0.2),
                    amount: (1.0 - t).powf(1.5) * calm,
                    ring: true,
                },
            ));
        }
        // The rings nearest the camera first, and only the room they are
        // allowed; they are brief and say where it happened.
        rings.sort_by(|a, b| a.0.total_cmp(&b.0));
        rings.truncate(RING_SLOTS);
        let mut out = rings;
        let mut shimmer: Vec<(f32, Distortion)> = Vec::new();
        if far > 0.0 {
            for h in heats {
                let at = Vec2::new(h.pos.x, h.pos.z);
                shimmer.push((
                    at.distance_squared(focus),
                    Distortion {
                        pos: h.pos,
                        radius: h.radius,
                        amount: h.strength.clamp(0.0, 1.0) * calm * far,
                        ring: false,
                    },
                ));
            }
        }
        shimmer.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.extend(shimmer);
        out.truncate(MAX_DISTORTIONS);
        out.into_iter().map(|(_, d)| d).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn blast() -> Flash {
        Flash {
            pos: Vec3::new(10.0, 1.0, 10.0),
            color: [255, 170, 80],
            radius: 6.0,
            strength: 3.0,
            life: 0.5,
            shock: 3.0,
        }
    }

    fn heat(x: f32) -> Heat {
        Heat {
            pos: Vec3::new(x, 1.0, 0.0),
            radius: 1.0,
            strength: 0.8,
        }
    }

    #[test]
    fn a_ring_runs_out_and_dies_away() {
        let mut haze = Haze::default();
        haze.add([blast()]);
        let early = haze.frame(0.05, &[], Vec2::ZERO, 40.0, false);
        let late = haze.frame(0.3, &[], Vec2::ZERO, 40.0, false);
        assert!(early[0].ring && late[0].ring);
        assert!(late[0].radius > early[0].radius);
        assert!(late[0].amount < early[0].amount);
        assert!(haze.frame(0.5, &[], Vec2::ZERO, 40.0, false).is_empty());
    }

    #[test]
    fn a_flash_without_a_shock_makes_no_ring() {
        let mut haze = Haze::default();
        haze.add([Flash {
            shock: 0.0,
            ..blast()
        }]);
        assert!(haze.frame(0.0, &[], Vec2::ZERO, 40.0, false).is_empty());
    }

    #[test]
    fn at_most_twelve_and_the_nearest_to_the_camera() {
        let mut haze = Haze::default();
        let heats: Vec<Heat> = (0..30).map(|i| heat(i as f32 * 3.0)).collect();
        let sent = haze.frame(0.0, &heats, Vec2::ZERO, 40.0, false);
        assert_eq!(sent.len(), MAX_DISTORTIONS);
        assert!(sent.iter().all(|d| d.pos.x <= 33.0));
        assert!(sent.iter().all(|d| !d.ring));
    }

    #[test]
    fn a_barrage_leaves_room_for_the_fires() {
        let mut haze = Haze::default();
        haze.add((0..12).map(|i| Flash {
            pos: Vec3::new(i as f32, 1.0, 0.0),
            ..blast()
        }));
        let heats: Vec<Heat> = (0..12).map(|i| heat(i as f32)).collect();
        let sent = haze.frame(0.0, &heats, Vec2::ZERO, 40.0, false);
        assert_eq!(sent.len(), MAX_DISTORTIONS);
        assert_eq!(sent.iter().filter(|d| d.ring).count(), RING_SLOTS);
        assert_eq!(
            sent.iter().filter(|d| !d.ring).count(),
            MAX_DISTORTIONS - RING_SLOTS
        );
    }

    #[test]
    fn reduced_shake_drops_the_rings_and_calms_the_shimmer() {
        let mut haze = Haze::default();
        haze.add([blast()]);
        let sent = haze.frame(0.0, &[heat(1.0)], Vec2::ZERO, 40.0, true);
        assert_eq!(sent.len(), 1);
        assert!(!sent[0].ring);
    }

    #[test]
    fn reduced_shake_calms_it_and_a_far_camera_drops_the_shimmer() {
        let mut haze = Haze::default();
        let full = haze.frame(0.0, &[heat(1.0)], Vec2::ZERO, 40.0, false)[0].amount;
        let calm = haze.frame(0.0, &[heat(1.0)], Vec2::ZERO, 40.0, true)[0].amount;
        assert!(calm < full * 0.5);
        assert!(
            haze.frame(0.0, &[heat(1.0)], Vec2::ZERO, 200.0, false)
                .is_empty()
        );
    }
}
