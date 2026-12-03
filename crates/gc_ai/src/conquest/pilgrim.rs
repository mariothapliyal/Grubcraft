//! The Pilgrim: one regiment the Marshal lends out to take neutral Shrines
//! (docs/47-the-reach-lives.md, stage 4, "Computer players"). A level that
//! creeps (Veteran and up), once a few of its army's regiments wait at the
//! rally point, sends the one nearest the nearest Shrine within [`REACH`]
//! of the rally point that it doesn't hold and no rival army stands by,
//! and so takes the Shrines on its side of the map and retakes those it
//! loses. The regiment attack-moves onto the Shrine, stands there until it
//! is taken, and goes back to the army; it is not part of the army while it
//! is out, and comes back when the army needs it.
//!
//! With Titan Events on it runs one more errand the same way: to a hermit's
//! hollow within [`REACH`], while a Tremor is to come that nobody has told
//! its side of, to pay the hermit for the place (the Marshal then marches
//! there a minute before the beacon).

use gc_sim::sites::{HERMIT_GRUB, SiteKind};
use gc_sim::{RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::Sense;
use crate::orders::{ROUTINE, Want};
use crate::perception::{Seen, v2};

/// None is sent before this tick.
const FIRST: u32 = 120 * TICKS_PER_SECOND;
/// Regiments waiting at the rally point before one goes.
const MIN_WAITING: usize = 2;
/// Shrines further than this from the rally point are not its side's,
/// tiles.
const REACH: f32 = 90.0;
/// A Shrine with a rival regiment seen this near is left alone, tiles.
const CLEAR: f32 = 20.0;
/// The walk there and the taking: twice the way at a walk and this.
const SLACK_SECS: u32 = 60;
/// Ticks between trips.
const COOLDOWN: u32 = 20 * TICKS_PER_SECOND;
/// The group of its moves (the Creeper's is `u32::MAX - 11`).
const GROUP: u32 = u32::MAX - 12;

/// What a trip is for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Errand {
    /// Taking Shrine `k`.
    Shrine(usize),
    /// Asking the hermit where the next Tremor opens.
    Hermit,
}

/// Where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Idle {
        next: u32,
    },
    /// On `errand` at `at`, given up at `ends`.
    Out {
        errand: Errand,
        at: Vec2,
        ends: u32,
    },
}

impl Default for Phase {
    fn default() -> Self {
        Phase::Idle { next: FIRST }
    }
}

#[derive(Default)]
pub struct Pilgrim {
    regiment: Option<RegimentHandle>,
    phase: Phase,
    /// Shrines it has taken (for the tests and the lens).
    taken: u32,
}

impl Pilgrim {
    /// The regiment it has taken: the army leaves it alone.
    pub fn regiments(&self) -> &[RegimentHandle] {
        self.regiment.as_slice()
    }

    /// Shrines it has taken.
    pub fn taken(&self) -> u32 {
        self.taken
    }

    /// Keep the trip up to date; what is new, for the journal. `waiting`
    /// are the army's regiments at the rally point with nothing to do;
    /// `recall` is set when the army needs them back.
    pub fn update(
        &mut self,
        s: &Sense,
        waiting: &[&Seen],
        rally: Option<Vec2>,
        recall: bool,
    ) -> Vec<String> {
        let mut notes = Vec::new();
        if !s.plan.creeps {
            return notes;
        }
        match self.phase {
            Phase::Out { errand, at, ends } => {
                let done = match errand {
                    Errand::Shrine(k) => {
                        let holder = s.world.shrines().get(k).and_then(|v| v.holder);
                        let ours = holder.is_some_and(|h| !s.view.rival(s.party, h));
                        if ours {
                            self.taken += 1;
                            notes.push(format!("Took the Shrine at ({:.0}, {:.0})", at.x, at.y));
                        }
                        ours
                    }
                    Errand::Hermit => {
                        let told = s.world.titan().told(s.party);
                        if told {
                            notes.push("The hermit told us where the next Tremor opens".into());
                        }
                        told || !wants_word(s)
                    }
                };
                let alive = self.regiment.is_some_and(|h| s.view.get(h).is_some());
                if done || !alive || recall || s.now >= ends {
                    self.regiment = None;
                    self.phase = Phase::Idle {
                        next: s.now + COOLDOWN,
                    };
                }
            }
            Phase::Idle { next } if s.now >= next && !recall && waiting.len() >= MIN_WAITING => {
                let Some(rally) = rally else {
                    return notes;
                };
                let rivals: Vec<Vec2> = (s.view.regiments.iter())
                    .filter(|r| s.view.rival(s.party, r.owner))
                    .map(|r| r.pos)
                    .collect();
                let shrines = (s.world.shrines().iter().enumerate())
                    .filter(|(_, v)| v.holder.is_none_or(|h| s.view.rival(s.party, h)))
                    .map(|(k, v)| (Errand::Shrine(k), v2(v.at)));
                let word = wants_word(s);
                let hermits = (s.world.sites().iter())
                    .filter(|v| word && v.setup.kind == SiteKind::Hermit)
                    .map(|v| (Errand::Hermit, v2(v.setup.at)));
                let wanted = (shrines.chain(hermits))
                    .filter(|&(_, at)| at.distance(rally) <= REACH)
                    .filter(|&(_, at)| rivals.iter().all(|r| r.distance(at) > CLEAR))
                    .min_by(|a, b| a.1.distance(rally).total_cmp(&b.1.distance(rally)));
                let Some((errand, at)) = wanted else {
                    self.phase = Phase::Idle {
                        next: s.now + COOLDOWN,
                    };
                    return notes;
                };
                let Some(r) = (waiting.iter())
                    .min_by(|a, b| a.pos.distance(at).total_cmp(&b.pos.distance(at)))
                else {
                    return notes;
                };
                let pace = s.slowest(std::iter::once(*r));
                let walk = (2.0 * r.pos.distance(at) / pace) as u32;
                self.regiment = Some(r.handle);
                self.phase = Phase::Out {
                    errand,
                    at,
                    ends: s.now + (walk + SLACK_SECS) * TICKS_PER_SECOND,
                };
                let what = match errand {
                    Errand::Shrine(_) => "take the Shrine",
                    Errand::Hermit => "ask the hermit",
                };
                notes.push(format!(
                    "Sending a regiment to {what} at ({:.0}, {:.0})",
                    at.x, at.y
                ));
            }
            Phase::Idle { .. } => {}
        }
        notes
    }

    /// Its regiment's orders.
    pub fn steer(&self, s: &Sense, wants: &mut Vec<Want>) {
        if let (Phase::Out { at, .. }, Some(h)) = (self.phase, self.regiment) {
            wants.push(s.go(h, at, true, ROUTINE, GROUP));
        }
    }
}

/// Whether a hermit's word is worth buying: a Tremor is to come that
/// nobody has told this side of, and it can pay.
fn wants_word(s: &Sense) -> bool {
    let titan = s.world.titan();
    titan.on()
        && !titan.told(s.party)
        && titan.seeps().any(|v| v.opens.is_some())
        && s.world.bank(s.party).is_some_and(|b| b.grub >= HERMIT_GRUB)
}
