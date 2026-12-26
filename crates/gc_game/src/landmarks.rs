//! The small models that stand at the marks on a Conquest map: the Shrine,
//! a building's rally pennant and the frontier sites. A pack without a model
//! leaves that mark as its ring (and the Shrine and the rally flag as
//! boxes). None of them blocks the ground.

use gc_render::{BEACON_HIGHLIGHT, SoldierInstance, TONE_NEUTRAL};
use gc_sim::TICKS_PER_SECOND;
use gc_sim::sites::SiteKind;
use gc_sim::titan::BEACON_SECS;
use glam::{Vec2, Vec3};
use std::sync::OnceLock;

use crate::Running;
use crate::buildings::node_fill;
use crate::color_of;
use crate::from_fx_vec;
use crate::models::{self, Action, Pose};
use crate::site_marks;
use crate::titan_ui::{BEACON, SEEP_RED};

/// The models' names in the pack (`assets-src/buildings/landmarks.ron`).
pub const SHRINE: &str = "Shrine Stone";
pub const PENNANT: &str = "Rally Pennant";
const WAYSTATION: &str = "Waystation Ruin";
const CRATES: &str = "Waystation Crates";
const BARROW: &str = "Relic Barrow";
const HOLLOW: &str = "Hermit Hollow";
const SCAR: &str = "Titan Scar";
/// A Bloodseep under its seal, and with the seal broken. Without them the
/// place is a ring, then a Grub seep.
const SEEP: &str = "Bloodseep";
const SEEP_OPEN: &str = "Bloodseep Open";

/// The crystal and carvings of a Shrine nobody holds: dull stone.
const UNHELD: [u8; 3] = [72, 70, 74];
/// The hermit's fire, and its embers once the hermit is paid.
const FIRE: [u8; 3] = [255, 135, 30];
/// The faint glow down a Titan scar: a wound's ember.
const WOUND: [u8; 3] = [225, 62, 30];
/// How far the light of a Bloodseep reaches, tiles, and the glows one upon
/// another in the pillar over a coming one.
const SPILL_LIGHT: f32 = 8.0;
const PILLAR: usize = 9;
/// How many times its model's size a Titan scar lies: a wound some six tiles
/// long, that fills the ground a regiment claims it from.
const SCAR_SIZE: f32 = 2.4;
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
    /// The Bloodseep, sealed and open: both or neither.
    seeps: Option<[usize; 2]>,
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
            seeps: by_name(SEEP).zip(by_name(SEEP_OPEN)).map(|(a, b)| [a, b]),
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

/// What a Bloodseep's place shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spill {
    /// A Tremor is coming: its seal comes up out of the ground, this many
    /// seconds ago.
    Rising(f32),
    /// The Tremor broke it open this many seconds ago, and it is this full
    /// ([`node_fill`]; 0 once dry).
    Open(f32, f32),
}

/// How deep the seal starts under the ground (tiles), and the seconds it
/// takes to come up.
const SEAL_DEEP: f32 = 1.7;
const SEAL_RISES: f32 = 4.0;

impl Spill {
    /// Its glow's colour, how bright it is and how high it stands, at `time`
    /// (in seconds of the match).
    fn look(self, time: f32) -> ([u8; 3], f32, f32) {
        match self {
            Spill::Rising(since) => {
                let up = (since / SEAL_RISES).clamp(0.0, 1.0);
                // It throbs faster as the minute runs out, from one beat in
                // three seconds to three in two.
                let lit = 0.6 + 0.4 * (since * (2.0 + since * 0.06)).sin();
                (BEACON, lit, -SEAL_DEEP * (1.0 - up) * (1.0 - up))
            }
            Spill::Open(_, 0.0) => (COLD, 0.0, 0.0),
            Spill::Open(_, full) => (SEEP_RED, full * (0.55 + 0.2 * (time * 1.9).sin()), 0.0),
        }
    }
}

impl Running {
    /// Whether the pack has the Bloodseep's own models, which stand in place
    /// of the amber pillar over a coming one and the Grub seep of an open one.
    pub(crate) fn own_seeps(&self) -> bool {
        (self.art.as_ref()).is_some_and(|art| art.landmarks.seeps.is_some())
    }

    /// The Bloodseeps the viewer knows of, and what each shows; none without
    /// models to show it.
    fn spills(&self) -> Vec<(Vec2, Spill)> {
        if !self.own_seeps() {
            return Vec::new();
        }
        let tick = self.world.tick_count();
        let titan = self.world.titan();
        // `GC_SPILL=rising` or `open`, a dev knob for screenshots: every
        // Bloodseep is, from the start.
        static KNOB: OnceLock<Option<bool>> = OnceLock::new();
        let knob = KNOB.get_or_init(|| Some(std::env::var("GC_SPILL").ok()? == "rising"));
        if let Some(rising) = knob {
            let time = self.puppets.time();
            let spill = if *rising {
                Spill::Rising(time)
            } else {
                Spill::Open(time, 1.0)
            };
            return titan.seeps().map(|s| (from_fx_vec(s.at), spill)).collect();
        }
        let coming = self.coming_seep(tick);
        // Seconds from tick `t` to what is drawn now.
        let since = |t: u32| (tick as f32 + self.alpha - t as f32) / TICKS_PER_SECOND as f32;
        (titan.seeps().filter(|_| titan.on()))
            .filter_map(|s| {
                let spill = match s.opened_at {
                    Some(t) => {
                        let mut nodes = self
                            .world
                            .economy()
                            .into_iter()
                            .flat_map(gc_sim::Economy::nodes);
                        let node = nodes.find(|n| n.index == s.node);
                        let full = node.filter(|n| n.left > 0).map_or(0.0, |n| node_fill(&n));
                        Spill::Open(since(t), full)
                    }
                    // (A hermit's word comes before the beacon: the ground
                    // stirs only from the beacon's minute on.)
                    None => {
                        let t = s.opens.filter(|_| coming == Some(s.node))?;
                        Spill::Rising((since(t) + BEACON_SECS as f32).max(0.0))
                    }
                };
                Some((from_fx_vec(s.at), spill))
            })
            .collect()
    }

    /// The light, sparks and steam of the Bloodseeps on screen, for `dt`
    /// seconds: a pillar of sparks over one to come, that shows from across
    /// the field, and red light and steam over an open one.
    pub(crate) fn tend_spills(&mut self, dt: f32, cull: &gc_render::Cull) {
        if dt <= 0.0 {
            return;
        }
        let time = self.puppets.time();
        for (at, spill) in self.spills() {
            let foot = Vec3::new(at.x, self.heightmap.drawn_height(at.x, at.y), at.y);
            if !cull.in_view(foot + Vec3::Y * 4.0, 10.0) {
                continue;
            }
            let (colour, lit, _) = spill.look(time);
            let fx = &mut self.effects;
            fx.regiment_light(foot + Vec3::Y * 1.4, colour, SPILL_LIGHT, lit * 1.6, 0);
            match spill {
                Spill::Rising(since) => {
                    for k in 0..PILLAR {
                        let up = 0.8 + k as f32 * 0.8;
                        let thin = 1.0 - k as f32 / PILLAR as f32;
                        fx.lamp(foot + Vec3::Y * up, colour, 1.1 * thin, lit * thin, dt);
                    }
                    fx.cinders(foot + Vec3::Y * 0.6, 1.3, 26.0 * dt);
                    fx.hearth(foot + Vec3::Y * 0.3, 1.2, dt);
                    if since > 0.0 && since < SEAL_RISES {
                        fx.heave(foot, 2.4, dt);
                    }
                }
                Spill::Open(_, 0.0) => {}
                Spill::Open(since, full) => {
                    if since < 1.5 {
                        fx.heave(foot, 3.0, dt * 2.0);
                    }
                    fx.cinders(foot + Vec3::Y * 0.4, 0.9, 5.0 * full * dt);
                    fx.hearth(foot + Vec3::Y * 0.4, 0.9 * full, dt * 0.7);
                }
            }
        }
    }

    /// The marks' models (after `Art::begin`): every Shrine, the pennants of
    /// the selected buildings and the sites the viewer has found.
    pub(crate) fn push_landmarks(&mut self) {
        let spills = self.spills();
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
                let Some(pose) = art.clips.pose(model, Action::Idle, time) else {
                    return;
                };
                let instance = instance(pose);
                let foot = Vec3::new(at.x, hm.drawn_height(at.x, at.y), at.y);
                if let Some(spot) = art.place(model, instance.scale, foot) {
                    art.buckets.push(model, spot, instance);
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
        for (at, spill) in spills {
            let model = (marks.seeps).map(|[sealed, open]| match spill {
                Spill::Rising(_) => sealed,
                Spill::Open(..) => open,
            });
            let scale = match spill {
                Spill::Rising(_) => 1.0,
                Spill::Open(_, full) => full.max(0.55),
            };
            let (colour, lit, lift) = spill.look(time);
            put(model, at, &|pose| SoldierInstance {
                lift,
                scale,
                ..lit_instance(at, pose, colour, lit)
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
            let scale = if kind == SiteKind::Scar {
                SCAR_SIZE
            } else {
                1.0
            };
            put(marks.site(kind), at, &|pose| SoldierInstance {
                scale,
                ..lit_instance(at, pose, colour, lit)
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
    fn a_seal_comes_up_and_stays_up() {
        let lift = |since| Spill::Rising(since).look(1.0).2;
        assert_eq!(lift(0.0), -SEAL_DEEP);
        assert!(lift(1.0) < lift(2.0) && lift(2.0) < 0.0);
        assert_eq!((lift(SEAL_RISES), lift(50.0)), (0.0, 0.0));
    }

    #[test]
    fn a_seal_throbs_faster_but_never_flickers() {
        let beat = |since: f32| {
            let lit = |k: u32| Spill::Rising(since + k as f32 / 60.0).look(2000.0).1;
            (0..60)
                .map(|k| (lit(k + 1) - lit(k)).abs())
                .fold(0.0, f32::max)
        };
        assert!(beat(50.0) > beat(1.0));
        assert!(beat(59.0) < 0.07, "{}", beat(59.0));
    }

    #[test]
    fn a_dry_bloodseep_is_dark() {
        assert_eq!(Spill::Open(90.0, 0.0).look(3.0), (COLD, 0.0, 0.0));
        assert!(Spill::Open(90.0, 0.4).look(3.0).1 < Spill::Open(90.0, 1.0).look(3.0).1);
    }

    #[test]
    fn a_taken_site_is_dark_and_an_untaken_one_glows() {
        for kind in SiteKind::ALL {
            assert_eq!(site_glow(kind, true, 2.0), (COLD, 0.0));
            assert!(site_glow(kind, false, 2.0).1 > 0.0);
        }
    }
}
