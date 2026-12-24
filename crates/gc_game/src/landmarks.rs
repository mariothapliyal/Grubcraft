//! The small models that stand at the marks on a Conquest map: the Shrine,
//! a building's rally pennant and the frontier sites. A pack without a model
//! leaves that mark as its ring (and the Shrine and the rally flag as
//! boxes). None of them blocks the ground.

use gc_render::{BEACON_HIGHLIGHT, SoldierInstance, TONE_NEUTRAL};
use gc_sim::sites::SiteKind;
use glam::{Vec2, Vec3};

use crate::Running;
use crate::color_of;
use crate::from_fx_vec;
use crate::models::{self, Action, Pose};
use crate::site_marks;

/// The models' names in the pack (`assets-src/buildings/landmarks.ron`).
pub const SHRINE: &str = "Shrine Stone";
pub const PENNANT: &str = "Rally Pennant";
const WAYSTATION: &str = "Waystation Ruin";
const CRATES: &str = "Waystation Crates";
const BARROW: &str = "Relic Barrow";
const HOLLOW: &str = "Hermit Hollow";
const SCAR: &str = "Titan Scar";

/// The crystal and carvings of a Shrine nobody holds: dull stone.
const UNHELD: [u8; 3] = [72, 70, 74];
/// The hermit's fire, and its embers once the hermit is paid.
const FIRE: [u8; 3] = [255, 135, 30];
/// The faint glow down a Titan scar: a wound's ember.
const WOUND: [u8; 3] = [225, 62, 30];
/// Team parts of a site that is taken: cold.
const COLD: [u8; 3] = [52, 46, 42];

/// The marks' models, each if the pack has it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Landmarks {
    pub shrine: Option<usize>,
    pub pennant: Option<usize>,
    waystation: Option<usize>,
    crates: Option<usize>,
    barrow: Option<usize>,
    hollow: Option<usize>,
    scar: Option<usize>,
}

impl Landmarks {
    pub fn new(by_name: impl Fn(&str) -> Option<usize>) -> Landmarks {
        Landmarks {
            shrine: by_name(SHRINE),
            pennant: by_name(PENNANT),
            waystation: by_name(WAYSTATION),
            crates: by_name(CRATES),
            barrow: by_name(BARROW),
            hollow: by_name(HOLLOW),
            scar: by_name(SCAR),
        }
    }

    /// The model at a site of `kind`, if it has one. A lost caravan is its
    /// own regiment and has none.
    fn site(&self, kind: SiteKind) -> Option<usize> {
        match kind {
            SiteKind::Waystation => self.waystation,
            SiteKind::Barrow => self.barrow,
            SiteKind::Hermit => self.hollow,
            SiteKind::Scar => self.scar,
            SiteKind::Caravan => None,
        }
    }
}

/// How a site's team parts look: their colour and how brightly they shine.
fn site_glow(kind: SiteKind, taken: bool, time: f32) -> ([u8; 3], f32) {
    if taken {
        return (COLD, 0.0);
    }
    let breath = (time * 1.7).sin();
    match kind {
        SiteKind::Hermit => {
            let flicker = (time * 9.0).sin() * (time * 13.7).sin();
            (FIRE, 0.75 + 0.2 * flicker)
        }
        SiteKind::Scar => (WOUND, 0.3 + 0.15 * breath),
        _ => (site_marks::mark_color(kind, false), 0.5 + 0.1 * breath),
    }
}

/// An instance of a model whose team parts give off `colour`, `lit` from
/// 0 to 1.
pub fn lit_instance(at: Vec2, pose: Pose, colour: [u8; 3], lit: f32) -> SoldierInstance {
    let [r, g, b] = colour;
    SoldierInstance {
        pos: at.to_array(),
        facing: [0.0, 1.0],
        frames: pose.rows,
        flags: models::pose_flags(pose, BEACON_HIGHLIGHT, false),
        color: [r, g, b, (lit.clamp(0.0, 1.0) * 255.0).round() as u8],
        scale: 1.0,
        ..Default::default()
    }
}

impl Running {
    /// The marks' models (after `Art::begin`): every Shrine, the pennants of
    /// the selected buildings and the sites the viewer has found.
    pub(crate) fn push_landmarks(&mut self) {
        let Some(art) = &mut self.art else {
            return;
        };
        let marks = art.landmarks;
        let time = self.puppets.time();
        let hm = &self.heightmap;
        let mut put =
            |model: Option<usize>, at: Vec2, instance: &dyn Fn(Pose) -> SoldierInstance| {
                let Some(model) = model else {
                    return;
                };
                let spot = art.place(
                    model,
                    1.0,
                    Vec3::new(at.x, hm.drawn_height(at.x, at.y), at.y),
                );
                let pose = art.clips.pose(model, Action::Idle, time);
                if let (Some(spot), Some(pose)) = (spot, pose) {
                    art.buckets.push(model, spot, instance(pose));
                }
            };
        // A Shrine stands where its ring is, seen or not; who holds it shows
        // only while it is in sight.
        for sh in self.world.shrines() {
            let at = from_fx_vec(sh.at);
            let holder = (sh.holder).filter(|_| self.reveal_all || self.fog.sees_at(at));
            let (colour, lit) = match holder {
                Some(p) => (color_of(&self.parties, p), 0.7 + 0.15 * (time * 1.3).sin()),
                None => (UNHELD, 0.0),
            };
            put(marks.shrine, at, &|pose| {
                lit_instance(at, pose, colour, lit)
            });
        }
        let colour = color_of(&self.parties, self.sandbox.side);
        for &h in self.selected.structures() {
            let Some(at) = self.world.production().and_then(|p| p.rally_of(h)) else {
                continue;
            };
            let at = from_fx_vec(at);
            put(marks.pennant, at, &|pose| {
                let [r, g, b] = colour;
                SoldierInstance {
                    pos: at.to_array(),
                    facing: [0.0, 1.0],
                    frames: pose.rows,
                    flags: models::pose_flags(pose, 0, false),
                    color: [r, g, b, TONE_NEUTRAL],
                    scale: 1.0,
                    ..Default::default()
                }
            });
        }
        let (side, all) = (self.sandbox.side, self.reveal_all);
        for (k, s) in self.world.sites().iter().enumerate() {
            if !site_marks::shown(s, side, all) {
                continue;
            }
            let kind = s.setup.kind;
            let at = from_fx_vec(s.setup.at);
            let taken = self.settled_sites.get(k) == Some(&true);
            let (colour, lit) = site_glow(kind, taken, time);
            put(marks.site(kind), at, &|pose| {
                lit_instance(at, pose, colour, lit)
            });
            if kind == SiteKind::Waystation && !taken {
                put(marks.crates, at, &|pose| {
                    lit_instance(at, pose, colour, lit)
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pack_holds_every_marks_model() {
        let models = models::load().unwrap();
        let marks = Landmarks::new(|name| models.by_name(name));
        assert!(marks.shrine.is_some() && marks.pennant.is_some() && marks.crates.is_some());
        for kind in SiteKind::ALL {
            assert_eq!(marks.site(kind).is_none(), kind == SiteKind::Caravan);
        }
    }

    #[test]
    fn a_taken_site_is_dark_and_an_untaken_one_glows() {
        for kind in SiteKind::ALL {
            assert_eq!(site_glow(kind, true, 2.0), (COLD, 0.0));
            assert!(site_glow(kind, false, 2.0).1 > 0.0);
        }
    }
}
