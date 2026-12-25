//! Single deeds, each with its own sound: a hero's ability, bells, water and
//! ice breaking loose, trees coming down and prizes won.

use super::{PRI_ARROWS, PRI_BLOWS, PRI_CRY, PRI_MORALE, Sounds, Voice};
use crate::buildings::centre_of;
use crate::from_fx_vec;
use gc_audio::SoundId;
use gc_sim::events::Event;
use gc_sim::rivers::Stage;
use gc_sim::{PlayerId, RegimentHandle, TICKS_PER_SECOND, UnitId, World};
use glam::Vec2;

/// A hero's ability carries this far (of the hearing range).
const CAST_REACH: f32 = 1.4;
/// A prize's drum.
const DRUM_GAIN: f32 = 0.4;
/// Ticks between trees heard felled, and between their axes.
const FELL_GAP: u32 = TICKS_PER_SECOND * 2 / 5;

/// Whether `e` is a prize for `viewer`: something taken or cleared by his
/// side, or a hamlet raised where he sees it.
fn prize(e: &Event, viewer: PlayerId, sees: &impl Fn(Vec2) -> bool) -> bool {
    match *e {
        Event::ItemTaken { owner, .. } => owner == viewer,
        Event::CampCleared { by, .. } => by == Some(viewer),
        Event::ShrineTaken { by, .. } | Event::HoldingTaken { by, .. } => by == viewer,
        Event::HamletRaised { at, .. } => sees(from_fx_vec(at)),
        _ => false,
    }
}

impl Sounds {
    /// The deeds of the tick just played.
    pub(super) fn deeds(
        &mut self,
        world: &World,
        heard: bool,
        (viewer, commands): (PlayerId, bool),
        shown: &impl Fn(RegimentHandle) -> bool,
        sees: &impl Fn(Vec2) -> bool,
        voice: &impl Fn(UnitId) -> Option<Voice>,
    ) {
        if !heard {
            return;
        }
        self.hushed = false;
        let mut won = false;
        // Water breaking loose is heard everywhere, and once: only the
        // loudest of the tick (its gain and speed).
        let mut flood = (0.0f32, 1.0f32);
        let mut rush = |gain, speed| {
            if gain > flood.0 {
                flood = (gain, speed);
            }
        };
        for e in world.events() {
            won |= commands && prize(e, viewer, sees);
            match *e {
                Event::Cast { hero, at, .. } => {
                    let faction = (world.regiments.get(hero))
                        .filter(|_| shown(hero))
                        .and_then(|r| voice(r.unit));
                    if let Some(v) = faction {
                        let id = SoundId::cast(v.faction.index() as u8);
                        self.play_at(id, from_fx_vec(at), 1.0, CAST_REACH, PRI_CRY);
                    }
                }
                Event::IceBroke { at } if sees(centre_of(at, 1, 1)) => {
                    self.play_at(SoundId::Splash, centre_of(at, 1, 1), 1.0, 1.4, PRI_MORALE);
                }
                // Told to everyone.
                Event::DamBurst { at, .. } => {
                    self.play_at(SoundId::Collapse, centre_of(at, 1, 1), 1.0, 2.5, PRI_MORALE);
                    rush(0.6, 0.9);
                }
                // The rivers going down is a softer, slower sound.
                Event::Flooded { closed: true } => rush(0.8, 1.0),
                Event::Flooded { closed: false } => rush(0.4, 0.8),
                Event::GreatFlood { .. } => rush(0.85, 0.75),
                Event::FlashFlood { stage } => match stage {
                    Stage::Coming => rush(0.35, 0.8),
                    Stage::Here => rush(0.7, 1.0),
                    Stage::Gone => {}
                },
                _ => {}
            }
        }
        if flood.0 > 0.0 {
            let (gain, speed) = flood;
            self.emit(SoundId::FloodRush, gain, 0.0, PRI_MORALE, 0.2, speed, 0.0);
        }
        if won {
            let id = SoundId::WarDrum;
            self.emit(id, DRUM_GAIN, 0.0, PRI_MORALE, 0.0, 1.0, 0.0);
        }
    }

    /// A tree the viewer sees being felled at `at`: the axe's last bite, or
    /// (`down`) the crash as it lands.
    pub fn felled(&mut self, at: Vec2, down: bool) {
        if !self.live || self.paused || !self.heard {
            return;
        }
        self.hushed = false;
        let tick = self.tick;
        if !self.in_earshot(at, 1.0) || !self.felling[usize::from(down)].admit(tick, FELL_GAP, 1) {
            return;
        }
        if down {
            self.play_at(SoundId::Timber, at, 0.7, 1.2, PRI_BLOWS);
        } else {
            self.play_at(SoundId::Chop, at, 0.6, 1.0, PRI_ARROWS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_your_side_takes_is_a_prize() {
        let at = gc_fixed::FxVec2::ZERO;
        let unseen = |_: Vec2| false;
        let shrine = Event::ShrineTaken {
            shrine: 0,
            by: 1,
            from: None,
        };
        assert!(prize(&shrine, 1, &unseen) && !prize(&shrine, 0, &unseen));
        let camp = Event::CampCleared {
            camp: 0,
            by: None,
            at,
        };
        assert!(!prize(&camp, 0, &unseen));
        let raised = Event::HamletRaised { hamlet: 0, at };
        assert!(!prize(&raised, 0, &unseen));
        assert!(prize(&raised, 0, &|_| true));
    }
}
