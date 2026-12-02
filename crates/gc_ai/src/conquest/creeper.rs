//! The Creeper: a party the Marshal lends out to clear creep camps
//! (docs/47-the-reach-lives.md, stage 1, "Computer players"). A level
//! that creeps ([`super::strategy::Strategy::creeps`]), once its army has
//! a few regiments waiting at the rally point with nothing to do, sends
//! them (and its heroes among them) at the nearest camp they would beat
//! cheaply by the battle estimator, a camp's creeps it hasn't seen
//! reckoned at full strength. They attack-move onto the camp's post, and
//! once it is cleared its heroes walk over the prize it dropped. The party
//! goes back to the army when the camp is cleared and looted, when it has
//! lost too many, after too long, or when the army needs it (defending
//! home, a timing push). Like the raiders it is not part of the army while
//! it is out.

use gc_sim::camps::{CampView, Mood};
use gc_sim::{RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::Sense;
use crate::estimator::{Approach, Force, estimate};
use crate::orders::{Act, ROUTINE, Want};
use crate::perception::{Seen, fx, v2};

/// No party is sent before this tick.
const FIRST: u32 = 150 * TICKS_PER_SECOND;
/// Regiments waiting at the rally point before a party goes.
const MIN_PARTY: usize = 3;
/// Ticks between one party's end and the next.
const COOLDOWN: u32 = 45 * TICKS_PER_SECOND;
/// The estimate it wants before it goes: a clear win, losing at most this
/// share of its soldiers.
const WIN_MARGIN: f32 = 0.35;
const MOST_LOST: f32 = 0.25;
/// It gives up once down to this share of the soldiers it set out with.
const GIVE_UP_SHARE: f32 = 0.6;
/// Camps further than this from the rally point are not worth the walk,
/// tiles.
const REACH: f32 = 110.0;
/// A creep it remembers this near a camp's post is that camp's, tiles.
const CAMP_NEAR: f32 = 14.0;
/// An item lying this near the cleared camp's post is its prize, tiles.
const PRIZE_NEAR: f32 = 16.0;
/// Seconds of walking a trip is given, beyond twice the way there, and the
/// time it gives a hero to pick the prize up.
const TRIP_SLACK: u32 = 60;
const LOOT_SECONDS: u32 = 40;
/// The group of its moves (the raiders' is `u32::MAX - 10`).
const GROUP: u32 = u32::MAX - 11;

/// Where the party is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// None out; the next not before the tick given.
    Idle { next: u32 },
    /// Going for camp number `camp` at `at`, given up on at `ends`, having
    /// set out with `started_with` soldiers.
    Out {
        camp: usize,
        at: Vec2,
        ends: u32,
        started_with: u32,
    },
    /// Its heroes walking over the prize at `at`, until `ends` at the
    /// latest.
    Looting { at: Vec2, ends: u32 },
}

impl Default for Phase {
    fn default() -> Self {
        Phase::Idle { next: 0 }
    }
}

#[derive(Default)]
pub struct Creeper {
    regiments: Vec<RegimentHandle>,
    phase: Phase,
    /// Camps set out for and camps it cleared (for the tests and the lens).
    trips: u32,
    cleared: u32,
}

impl Creeper {
    /// The regiments it has taken: the army leaves them alone.
    pub fn regiments(&self) -> &[RegimentHandle] {
        &self.regiments
    }

    /// Camps it has set out for, and cleared.
    pub fn trips(&self) -> u32 {
        self.trips
    }

    pub fn cleared(&self) -> u32 {
        self.cleared
    }

    /// Keep the party and its plan up to date; what is new, for the
    /// journal. `waiting` are the army's regiments standing at the rally
    /// point with nothing to do; `recall` is set when the army needs its
    /// regiments back.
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
        self.regiments.retain(|h| s.view.get(*h).is_some());
        let out = !matches!(self.phase, Phase::Idle { .. });
        if out && self.regiments.is_empty() {
            notes.push("The creeping party is lost".to_string());
            self.end(s.now);
        } else if out && recall {
            notes.push("Creepers called back to the army".to_string());
            self.end(s.now);
        }
        match self.phase {
            Phase::Idle { next } => {
                if !recall && s.now >= FIRST && s.now >= next {
                    self.take(s, waiting, rally, &mut notes);
                }
            }
            Phase::Out {
                camp,
                at,
                ends,
                started_with,
            } => {
                let Some(view) = s.world.camps().nth(camp) else {
                    self.end(s.now);
                    return notes;
                };
                if view.mood == Mood::Cleared {
                    if view.cleared_by == Some(s.party) {
                        self.cleared += 1;
                        notes.push(format!("Creep camp at ({:.0}, {:.0}) cleared", at.x, at.y));
                    }
                    match self.prize(s, at) {
                        Some(p) if self.has_hero(s) => {
                            self.phase = Phase::Looting {
                                at: p,
                                ends: s.now + LOOT_SECONDS * TICKS_PER_SECOND,
                            };
                        }
                        _ => self.end(s.now),
                    }
                } else if (self.soldiers(s) as f32) < GIVE_UP_SHARE * started_with as f32
                    || s.now >= ends
                    || view.master.is_some()
                {
                    notes.push("The creeps were too much: creepers back to the army".to_string());
                    self.end(s.now);
                }
            }
            Phase::Looting { at, ends } => {
                let lying = s
                    .world
                    .items_on_ground()
                    .any(|d| v2(d.at).distance(at) < 1.0);
                if !lying || s.now >= ends {
                    self.end(s.now);
                }
            }
        }
        notes
    }

    /// The party is over: its regiments go back to the army.
    fn end(&mut self, now: u32) {
        self.regiments.clear();
        self.phase = Phase::Idle {
            next: now + COOLDOWN,
        };
    }

    /// Send the regiments waiting at the rally point at the best camp, if
    /// there are enough of them and one is worth it.
    fn take(&mut self, s: &Sense, waiting: &[&Seen], rally: Option<Vec2>, notes: &mut Vec<String>) {
        if waiting.len() < MIN_PARTY {
            return;
        }
        let from = rally.unwrap_or(waiting[0].pos);
        let Some((camp, at)) = choose(s, waiting, from) else {
            return;
        };
        self.regiments = waiting.iter().map(|r| r.handle).collect();
        let pace = (waiting.iter())
            .map(|r| s.view.pace(r))
            .fold(f32::MAX, f32::min)
            .clamp(0.5, 50.0);
        let walk = (from.distance(at) / pace) as u32 * 2 + TRIP_SLACK;
        self.phase = Phase::Out {
            camp,
            at,
            ends: s.now + walk * TICKS_PER_SECOND,
            started_with: self.soldiers(s),
        };
        self.trips += 1;
        notes.push(format!(
            "Clearing the creep camp at ({:.0}, {:.0}) with {} regiments",
            at.x,
            at.y,
            self.regiments.len()
        ));
    }

    fn members<'a>(&'a self, s: &'a Sense) -> impl Iterator<Item = &'a Seen> + 'a {
        self.regiments.iter().filter_map(|h| s.view.get(*h))
    }

    fn soldiers(&self, s: &Sense) -> u32 {
        self.members(s).map(|r| u32::from(r.models)).sum()
    }

    fn has_hero(&self, s: &Sense) -> bool {
        self.members(s).any(|r| s.world.hero_of(r.handle).is_some())
    }

    /// The item lying by the camp at `at`, if one is.
    fn prize(&self, s: &Sense, at: Vec2) -> Option<Vec2> {
        (s.world.items_on_ground())
            .map(|d| v2(d.at))
            .filter(|p| p.distance(at) <= PRIZE_NEAR)
            .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
    }

    /// The party's orders now, if one is out.
    pub fn steer(&self, s: &Sense, wants: &mut Vec<Want>) {
        match self.phase {
            Phase::Idle { .. } => {}
            Phase::Out { at, .. } => {
                let to = s
                    .terrain
                    .nearest_walkable(at, 6.0)
                    .unwrap_or_else(|| s.terrain.clamp(at, 2.0));
                for &h in &self.regiments {
                    wants.push(Want {
                        regiment: h,
                        act: Act::Move {
                            to,
                            facing: None,
                            pace: 0.0,
                            hunt: true,
                        },
                        priority: ROUTINE,
                        group: GROUP,
                    });
                }
            }
            Phase::Looting { at, .. } => {
                for r in self.members(s) {
                    if s.world.hero_of(r.handle).is_some() {
                        wants.push(s.walk(r.handle, at, ROUTINE, GROUP));
                    }
                }
            }
        }
    }

    /// A few plain words on what it is doing, for the AI lens.
    pub fn note(&self) -> String {
        match self.phase {
            Phase::Idle { .. } => format!("none out, {} camps cleared", self.cleared),
            Phase::Out { at, .. } => format!(
                "{} regiments clearing the camp at ({:.0}, {:.0})",
                self.regiments.len(),
                at.x,
                at.y
            ),
            Phase::Looting { at, .. } => {
                format!("picking up the prize at ({:.0}, {:.0})", at.x, at.y)
            }
        }
    }
}

/// The camp nearest `from`, within [`REACH`], that `party` would clear
/// cheaply: its number and post.
fn choose(s: &Sense, party: &[&Seen], from: Vec2) -> Option<(usize, Vec2)> {
    let ours = Force::of(s.view, party.iter().copied());
    (s.world.camps().enumerate())
        .filter(|(_, c)| matches!(c.mood, Mood::Asleep | Mood::Home) && c.master.is_none())
        .map(|(k, c)| (k, c, v2(c.at)))
        .filter(|&(_, _, at)| at.distance(from) <= REACH)
        .filter(|(_, c, at)| {
            let creeps = camp_creeps(s, c, *at, party[0]);
            let e = estimate(&ours, &Force::of(s.view, creeps.iter()), Approach::CONTACT);
            e.margin >= WIN_MARGIN && e.ours_lost <= MOST_LOST
        })
        .min_by(|a, b| a.2.distance(from).total_cmp(&b.2.distance(from)))
        .map(|(k, _, at)| (k, at))
}

/// Camp `c`'s creeps as it reckons them: those it has seen by the post,
/// or, seen none, every creep the camp was laid out with at full strength
/// (built on `like`, one of its own, for the fields that don't matter).
fn camp_creeps(s: &Sense, c: &CampView, at: Vec2, like: &Seen) -> Vec<Seen> {
    let seen: Vec<Seen> = (s.view.regiments.iter().chain(s.view.last_seen()))
        .filter(|r| s.view.is_world(r.owner) && r.pos.distance(at) <= CAMP_NEAR)
        .copied()
        .collect();
    if !seen.is_empty() {
        return seen;
    }
    (c.creeps.iter().flatten())
        .filter_map(|&unit| {
            let stats = s.view.units.get(usize::from(unit))?.stats;
            let (w, d) = stats.block_size_in(like.formation, stats.files, stats.models);
            Some(Seen {
                owner: gc_sim::TITAN_SPAWN,
                unit,
                pos: at,
                width: fx(w),
                depth: fx(d),
                files: stats.files,
                models: stats.models,
                full: stats.models,
                engaged: false,
                moving: false,
                ..*like
            })
        })
        .collect()
}
