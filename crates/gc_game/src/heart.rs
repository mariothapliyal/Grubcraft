//! How the Titan's Heart looks and beats: its model's clip, the colour of its
//! veins and how brightly they glow, from the battle's [`HeartView`] alone.

use gc_render::{BEACON_HIGHLIGHT, SoldierInstance};
use gc_sim::{HeartPace, HeartView};
use glam::Vec3;

use crate::Party;
use crate::buildings;
use crate::models::{self, Action, Pose};

/// The model's name in the pack (`assets-src/buildings/landmarks.ron`).
pub const MODEL: &str = "Titan Heart";
/// The veins' colour before the Heart opens: dried blood.
const SHUT_COLOR: [u8; 3] = [70, 38, 42];
/// The veins' colour while it is open and nobody's: blood red.
const OPEN_COLOR: [u8; 3] = [185, 24, 28];
/// Seconds of the model's Idle and Cheer clips, one beat each.
const SLOW: f32 = 1.5;
const FAST: f32 = 0.75;
/// A contested Heart beats once and catches for the rest of this long.
const STUTTER: f32 = 1.3;
/// How far its light reaches at night, in tiles.
const LIGHT_REACH: f32 = 9.0;

/// One moment of the Heart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beat {
    /// The clip and the seconds into it.
    pub action: Action,
    pub seconds: f32,
    /// The veins' colour.
    pub color: [u8; 3],
    /// How brightly they shine, 0 (not at all) to 1.
    pub lit: f32,
}

/// The swell of a double thump `phase` (0 to 1) of the way through a clip,
/// as the model's clips move (`design/landmarks/source/heart.py`).
fn thump(phase: f32) -> f32 {
    let one = |at: f32| {
        let d = (phase - at + 0.5).rem_euclid(1.0) - 0.5;
        (-(d / 0.09).powi(2)).exp()
    };
    (one(0.1) + 0.55 * one(0.34)).min(1.0)
}

/// The Heart `time` seconds in.
pub fn beat(heart: &HeartView, parties: &[Party], time: f32) -> Beat {
    let color = match heart.held {
        Some(_) => buildings::heart_color(heart, parties),
        None => OPEN_COLOR,
    };
    let (action, seconds, low, swing) = match (heart.open, heart.held, heart.pace) {
        (false, ..) => {
            return Beat {
                action: Action::Idle,
                seconds: time * 0.35,
                color: SHUT_COLOR,
                lit: 0.0,
            };
        }
        (true, None, _) => (Action::Idle, time, 0.2, 0.45),
        (true, Some(_), HeartPace::Counting) => (Action::Cheer, time, 0.45, 0.55),
        (true, Some(_), HeartPace::Contested) => {
            let caught = (time / STUTTER).floor() * FAST + (time % STUTTER).min(FAST);
            (Action::Cheer, caught, 0.3, 0.6)
        }
        (true, Some(_), HeartPace::Slipping) => (Action::Idle, time * 0.7, 0.1, 0.25),
    };
    let length = if action == Action::Cheer { FAST } else { SLOW };
    Beat {
        action,
        seconds,
        color,
        lit: low + swing * thump((seconds / length).fract()),
    }
}

impl Beat {
    /// The model's instance standing at `at` (tiles, `y` the ground).
    pub fn instance(&self, at: Vec3, pose: Pose) -> SoldierInstance {
        let [r, g, b] = self.color;
        SoldierInstance {
            pos: [at.x, at.z],
            facing: [0.0, 1.0],
            frames: pose.rows,
            flags: models::pose_flags(pose, BEACON_HIGHLIGHT, false),
            // A beacon's last byte is how brightly its team parts shine.
            color: [r, g, b, (self.lit * 255.0).round() as u8],
            scale: 1.0,
            ..Default::default()
        }
    }

    /// Its light at night: where, in what colour (the veins' hue at full
    /// brightness), how wide and how strong.
    pub fn light(&self, at: Vec3) -> Option<(Vec3, [u8; 3], f32, f32)> {
        let most = self.color.into_iter().max().unwrap_or(0).max(1);
        let hue = self
            .color
            .map(|c| (u16::from(c) * 255 / u16::from(most)) as u8);
        (self.lit > 0.0).then(|| (at + Vec3::Y * 4.6, hue, LIGHT_REACH, self.lit * 1.5))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(open: bool, held: bool, pace: HeartPace) -> HeartView {
        HeartView {
            at: Default::default(),
            unlock: 100,
            open,
            held: held.then_some((0, 0)),
            pace,
        }
    }

    #[test]
    fn a_shut_heart_is_dark_and_a_held_one_beats_fast() {
        let shut = beat(&view(false, false, HeartPace::Counting), &[], 3.0);
        assert_eq!((shut.lit, shut.color), (0.0, SHUT_COLOR));
        assert_eq!(shut.light(Vec3::ZERO), None);
        let open = beat(&view(true, false, HeartPace::Counting), &[], 3.0);
        assert_eq!(open.action, Action::Idle);
        assert!(open.lit > 0.0);
        let held = beat(&view(true, true, HeartPace::Counting), &[], 3.0);
        assert_eq!(held.action, Action::Cheer);
    }

    #[test]
    fn a_contested_heart_catches_and_a_slipping_one_weakens() {
        let contested = view(true, true, HeartPace::Contested);
        let caught = |t| beat(&contested, &[], t).seconds;
        assert_eq!(caught(FAST + 0.1), caught(STUTTER - 0.05));
        let most = |pace| {
            (0..100)
                .map(|k| beat(&view(true, true, pace), &[], k as f32 * 0.05).lit)
                .fold(0.0, f32::max)
        };
        assert!(most(HeartPace::Slipping) < most(HeartPace::Counting) / 2.0);
    }
}
