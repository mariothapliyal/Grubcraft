//! The Pilgrim: one regiment the Marshal lends out to take neutral Shrines
//! (docs/47-the-reach-lives.md, stage 4, "Computer players"). A level that
//! creeps (Veteran and up), once a few of its army's regiments wait at the
//! rally point, sends the one nearest the nearest Shrine within [`REACH`]
//! of the rally point that it doesn't hold and no rival army stands by,
//! and so takes the Shrines on its side of the map and retakes those it
//! loses. The regiment attack-moves onto the Shrine, stands there until it
//! is taken, and goes back to the army; it is not part of the army while it
//! is out, and comes back when the army needs it (not against a small raid).
//!
//! With Titan Events on it runs one more errand the same way: to a hermit's
//! hollow within [`REACH`], while a Tremor is to come that nobody has told
//! its side of, to pay the hermit for the place (the Marshal then marches
//! there a minute before the beacon).
//!
//! A hamlet that asks for a guard (`gc_sim::pleas`) is an errand too: it
//! stands on the green until the hamlet has thanked it. One that a rival
//! took toll of it goes to once the rival has walked off.
//!
//! Fallen standards (`gc_sim::standards`) are errands too, and come first:
//! one of its side's, or an enemy's it sees lying, is fetched, and
//! whoever waits at the rally point with one brings it home.

use gc_sim::pleas::PleaKind;
use gc_sim::sites::{HERMIT_GRUB, SiteKind};
use gc_sim::{RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::{Sense, spymaster};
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
/// How near its regiments and buildings an enemy's standard is seen lying,
/// tiles.
const STANDARD_SEEN: f32 = 24.0;
/// How far before a hall's middle a bearer comes: clear of its walls, and
/// near enough to be home.
const HALL_FRONT: f32 = 7.0;
/// The group of its moves (the Creeper's is `u32::MAX - 11`).
const GROUP: u32 = u32::MAX - 12;

/// What a trip is for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Errand {
    /// Taking Shrine `k`.
    Shrine(usize),
    /// Asking the hermit where the next Tremor opens.
    Hermit,
    /// Answering the hamlet that asks for it.
    Plea,
    /// Taking up the standard lying there.
    Standard,
    /// Bringing the one it carries home.
    Home,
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
    /// The end of the plea it last went to: one trip each.
    helped: Option<u32>,
}

impl Pilgrim {
    /// The regiment it has taken: the army leaves it alone.
    pub fn regiments(&self) -> &[RegimentHandle] {
        self.regiment.as_slice()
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
                    Errand::Plea => s.world.plea(s.party).is_none_or(|p| v2(p.at) != at),
                    Errand::Standard => {
                        let taken = self.regiment.is_some_and(|h| carries(s, h));
                        if taken {
                            notes.push("Took up a fallen standard".into());
                        }
                        taken || lying(s, |p| p.distance(at) < 1.0).next().is_none()
                    }
                    Errand::Home => {
                        let gone = self.regiment.is_none_or(|h| !carries(s, h));
                        if gone {
                            notes.push("A fallen standard is home".into());
                        }
                        gone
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
            Phase::Idle { next } if s.now >= next && !recall && !waiting.is_empty() => {
                let Some(rally) = rally else {
                    return notes;
                };
                // One who has a standard brings it home, even alone.
                let bearer = waiting.iter().find(|r| carries(s, r.handle));
                if let Some(r) = bearer
                    && let Some(at) = hall_near(s, r.pos)
                {
                    self.send(s, r, Errand::Home, at);
                    notes.push("Bringing a fallen standard home".into());
                    return notes;
                }
                if waiting.len() < MIN_WAITING {
                    return notes;
                }
                let shrines = (s.world.shrines().iter().enumerate())
                    .filter(|(_, v)| v.holder.is_none_or(|h| s.view.rival(s.party, h)))
                    .map(|(k, v)| (Errand::Shrine(k), v2(v.at)));
                let word = wants_word(s);
                let hermits = (s.world.sites().iter())
                    .filter(|v| word && v.setup.kind == SiteKind::Hermit)
                    .map(|v| (Errand::Hermit, v2(v.setup.at)));
                let standards =
                    lying(s, |at| at.distance(rally) <= REACH).map(|at| (Errand::Standard, at));
                let plea = (s.world.plea(s.party))
                    .filter(|p| match p.kind {
                        PleaKind::Guard => true,
                        // Nor is the rival there as far as it knows.
                        PleaKind::Toll => !(s.view.last_seen()).any(|r| {
                            s.view.rival(s.party, r.owner) && r.pos.distance(v2(p.at)) <= CLEAR
                        }),
                        PleaKind::SeedGrain | PleaKind::LeanWinter => false,
                    })
                    .filter(|p| self.helped != Some(p.until))
                    .map(|p| (Errand::Plea, v2(p.at)));
                // A standard rots, a hamlet asks for a few minutes; a
                // Shrine stays where it is.
                let later = |e: Errand| match e {
                    Errand::Standard | Errand::Home => 0,
                    Errand::Plea => 1,
                    Errand::Shrine(_) | Errand::Hermit => 2,
                };
                let wanted = (standards.chain(plea).chain(shrines).chain(hermits))
                    .filter(|&(_, at)| at.distance(rally) <= REACH)
                    .filter(|&(_, at)| spymaster::fighters_near(s, &[at], CLEAR).next().is_none())
                    .min_by(|a, b| {
                        (later(a.0).cmp(&later(b.0)))
                            .then(a.1.distance(rally).total_cmp(&b.1.distance(rally)))
                    });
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
                self.send(s, r, errand, at);
                let what = match errand {
                    Errand::Shrine(_) => "take the Shrine",
                    Errand::Hermit => "ask the hermit",
                    Errand::Plea => "stand by the hamlet that asks for us",
                    Errand::Standard | Errand::Home => "take up the standard",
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

    /// `r` sets out on `errand` to `at`.
    fn send(&mut self, s: &Sense, r: &Seen, errand: Errand, at: Vec2) {
        let pace = s.slowest(std::iter::once(r));
        let walk = (2.0 * r.pos.distance(at) / pace) as u32;
        // A hamlet's plea has its own end.
        let ends = match errand {
            Errand::Plea => s.world.plea(s.party).map(|p| p.until),
            _ => None,
        };
        self.helped = ends.or(self.helped);
        self.regiment = Some(r.handle);
        self.phase = Phase::Out {
            errand,
            at,
            ends: ends.unwrap_or(s.now + (walk + SLACK_SECS) * TICKS_PER_SECOND),
        };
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
        && s.world.beacon_at(s.now).is_none()
        && s.world.bank(s.party).is_some_and(|b| b.grub >= HERMIT_GRUB)
}

/// Whether regiment `h` carries a fallen standard.
fn carries(s: &Sense, h: RegimentHandle) -> bool {
    (s.world.standards()).is_some_and(|all| all.carried_by(h).is_some())
}

/// Where standards lie, of those spots `wanted`, that its side knows of:
/// its own, and those its eyes are near.
fn lying(s: &Sense, wanted: impl Fn(Vec2) -> bool) -> impl Iterator<Item = Vec2> {
    (s.world.lying_standards())
        .map(|f| (f.owner, v2(f.at)))
        .filter(move |&(_, at)| wanted(at))
        .filter(|&(owner, at)| {
            owner == s.party || s.eyes().any(|e| e.distance(at) <= STANDARD_SEEN)
        })
        .map(|(_, at)| at)
}

/// Before the nearest of its main and training buildings to `from`, where a
/// standard is home.
fn hall_near(s: &Sense, from: Vec2) -> Option<Vec2> {
    let structures = s.world.structures()?;
    let table = structures.buildings();
    let hall = (structures.iter())
        .filter(|v| v.owner == s.party && v.finished())
        .filter(|v| {
            (table.get(usize::from(v.building)))
                .is_some_and(|b| gc_sim::standards::takes_home(b.role))
        })
        .map(|v| v2(v.centre()))
        .min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))?;
    Some(hall + (from - hall).normalize_or_zero() * HALL_FRONT)
}
