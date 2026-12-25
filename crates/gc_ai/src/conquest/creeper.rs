//! The Creeper: a party the Marshal lends out to clear creep camps
//! (docs/47-the-reach-lives.md, stage 1, "Computer players"). A level
//! that creeps ([`super::strategy::Strategy::creeps`]), once its army has
//! a few regiments waiting at the rally point with nothing to do, sends
//! them (and its heroes among them) at the nearest camp they would beat
//! cheaply by the battle estimator (the one a hamlet asks it to clear first:
//! `gc_sim::pleas`; it leaves the hamlet its grain), a camp's creeps it hasn't seen
//! reckoned at full strength. They attack-move onto the camp's post, and
//! once it is cleared its heroes walk over the prize it dropped. The party
//! goes back to the army when the camp is cleared and looted, when it has
//! lost too many, after too long, or when the army needs it (defending
//! home, a timing push). Like the raiders it is not part of the army while
//! it is out.
//!
//! A level that raids ([`super::strategy::Strategy::raids`]), with no camp worth it, may send the party to sack a
//! hamlet instead (docs/47, stage 2, "Computer players"): one it has met,
//! standing, not Friendly to it and not the market it trades at, whose
//! garrison the party beats cheaply, with no rival army seen within
//! [`RAID_CLEAR`] of it. The party attacks the garrison, then holds the
//! green until the hamlet is sacked.

use gc_sim::camps::{CampView, Mood};
use gc_sim::pleas::PleaKind;
use gc_sim::{RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::Sense;
use crate::estimator::{Approach, Force, estimate};
use crate::orders::{Act, ROUTINE, Want};
use crate::perception::{Seen, fx, v2};
use gc_sim::relations::Stance;

/// No party is sent before this tick.
const FIRST: u32 = 150 * TICKS_PER_SECOND;
/// Regiments waiting at the rally point before a party goes.
const MIN_PARTY: usize = 3;
/// Ticks between one party's end and the next.
const COOLDOWN: u32 = 45 * TICKS_PER_SECOND;
/// Ticks before it looks again when no camp was worth it.
const RETRY: u32 = 10 * TICKS_PER_SECOND;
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
/// A hamlet with a rival army seen this near is not raided, tiles.
const RAID_CLEAR: f32 = 40.0;
/// Time for a sack beyond the walk: the fight and holding the green.
const RAID_SECONDS: u32 = 90;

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
    /// Sacking hamlet number `hamlet` at `at`.
    Raiding {
        hamlet: usize,
        at: Vec2,
        ends: u32,
        started_with: u32,
    },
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
    /// Hamlets it has sacked.
    sacked: u32,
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

    /// Hamlets it has sacked.
    pub fn sacked(&self) -> u32 {
        self.sacked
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
                let Some(view) = s.view.camps().get(camp).copied() else {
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
            Phase::Raiding {
                hamlet,
                at,
                ends,
                started_with,
            } => {
                let Some(h) = s.world.hamlets().nth(hamlet) else {
                    self.end(s.now);
                    return notes;
                };
                if h.ruined || h.razed {
                    // Its sacker it counts Hostile; another's sack leaves it
                    // only Wary of this party.
                    if s.world.hamlet_stance(hamlet, s.party) == Stance::Hostile {
                        self.sacked += 1;
                        notes.push(format!("Hamlet at ({:.0}, {:.0}) sacked", at.x, at.y));
                    } else {
                        notes.push("Someone else sacked the hamlet first".to_string());
                    }
                    self.end(s.now);
                } else if (self.soldiers(s) as f32) < GIVE_UP_SHARE * started_with as f32
                    || s.now >= ends
                {
                    notes.push("The hamlet held: raiders back to the army".to_string());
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
            if let Some((hamlet, at)) = choose_raid(s, waiting, from) {
                self.regiments = waiting.iter().map(|r| r.handle).collect();
                let pace = s.slowest(waiting.iter().copied());
                let walk = (from.distance(at) / pace) as u32 + RAID_SECONDS;
                self.phase = Phase::Raiding {
                    hamlet,
                    at,
                    ends: s.now + walk * TICKS_PER_SECOND,
                    started_with: self.soldiers(s),
                };
                notes.push(format!(
                    "Sacking the hamlet at ({:.0}, {:.0}) with {} regiments",
                    at.x,
                    at.y,
                    self.regiments.len()
                ));
                return;
            }
            // Nothing worth it: look again a little later.
            self.phase = Phase::Idle {
                next: s.now + RETRY,
            };
            return;
        };
        self.regiments = waiting.iter().map(|r| r.handle).collect();
        let pace = s.slowest(waiting.iter().copied());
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
                for &h in &self.regiments {
                    wants.push(s.go(h, at, true, ROUTINE, GROUP));
                }
            }
            Phase::Looting { at, .. } => {
                for r in self.members(s) {
                    if s.world.hero_of(r.handle).is_some() {
                        wants.push(s.walk(r.handle, at, ROUTINE, GROUP));
                    }
                }
            }
            Phase::Raiding { hamlet, at, .. } => {
                // The garrison while it stands by the green, then the green.
                let guard = (s.world.hamlets().nth(hamlet))
                    .and_then(|h| h.garrison)
                    .and_then(|g| s.world.regiments.get(g))
                    .filter(|g| !g.morale.broken() && v2(g.position).distance(at) <= LEASH);
                for &h in &self.regiments {
                    wants.push(match guard {
                        Some(g) => Want {
                            regiment: h,
                            act: Act::Attack(g.handle),
                            priority: ROUTINE,
                            group: GROUP,
                        },
                        None => s.go(h, at, true, ROUTINE, GROUP),
                    });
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
            Phase::Raiding { at, .. } => format!(
                "{} regiments sacking the hamlet at ({:.0}, {:.0})",
                self.regiments.len(),
                at.x,
                at.y
            ),
        }
    }
}

/// The camp a hamlet asks for, else the one nearest `from`, within [`REACH`], that `party` would clear
/// cheaply: its number and post.
fn choose(s: &Sense, party: &[&Seen], from: Vec2) -> Option<(usize, Vec2)> {
    let ours = Force::of(s.view, party.iter().copied());
    let mut near: Vec<(usize, CampView, Vec2)> = (s.view.camps().iter().copied().enumerate())
        .filter(|(_, c)| c.takeable())
        .map(|(k, c)| (k, c, v2(c.at)))
        .filter(|&(_, _, at)| at.distance(from) <= REACH)
        .collect();
    let asked = (s.world.plea(s.party))
        .filter(|p| p.kind == PleaKind::SeedGrain)
        .map(|p| usize::from(p.about));
    near.sort_by(|a, b| {
        ((Some(a.0) != asked).cmp(&(Some(b.0) != asked)))
            .then(a.2.distance(from).total_cmp(&b.2.distance(from)))
    });
    // The best first: the battle estimate is the dear part.
    near.into_iter()
        .find(|(_, c, at)| {
            let creeps = camp_creeps(s, c, *at, party[0]);
            let e = estimate(&ours, &Force::of(s.view, creeps.iter()), Approach::CONTACT);
            e.margin >= WIN_MARGIN && e.ours_lost <= MOST_LOST
        })
        .map(|(k, _, at)| (k, at))
}

/// A garrison strayed this far from its hamlet is no longer guarding it.
const LEASH: f32 = gc_sim::hamlets::LEASH_TILES as f32;

/// The market `s.party` trades at: the nearest hamlet to its first main
/// building it has met, standing and not Hostile (see [`super::steward`]'s
/// Envoy). The raiding party spares the same one.
pub fn market(s: &Sense) -> Option<usize> {
    let structures = s.world.structures()?;
    let table = structures.buildings();
    let home = (structures.iter())
        .filter(|v| v.owner == s.party)
        .find(|v| {
            (table.get(usize::from(v.building)))
                .is_some_and(|b| b.role == gc_sim::structures::Role::Main)
        })
        .map(|v| v2(v.centre()))?;
    met_hamlets(s)
        .filter(|&(_, _, stance)| stance != Stance::Hostile)
        .min_by(|a, b| a.1.distance(home).total_cmp(&b.1.distance(home)))
        .map(|(k, _, _)| k)
}

/// The standing hamlets `s.party` has met: number, middle and how it counts
/// them.
pub(crate) fn met_hamlets<'a>(s: &'a Sense) -> impl Iterator<Item = (usize, Vec2, Stance)> + 'a {
    (s.world.hamlets().enumerate())
        .filter(|(_, h)| h.known >> s.party & 1 == 1 && !h.ruined && !h.razed)
        .map(|(k, h)| (k, v2(h.at), s.world.hamlet_stance(k, s.party)))
}

/// The hamlet nearest `from`, within [`REACH`], that `party` would sack
/// cheaply, if its level raids hamlets (see the module docs).
fn choose_raid(s: &Sense, party: &[&Seen], from: Vec2) -> Option<(usize, Vec2)> {
    if !s.plan.raids {
        return None;
    }
    let ours = Force::of(s.view, party.iter().copied());
    // Its market, a hamlet asking for its help and one that owes it for a
    // guard.
    let asks = s.world.plea(s.party).map(|p| usize::from(p.hamlet));
    let market = market(s);
    let spared = |k| Some(k) == market || Some(k) == asks || s.world.favour(k, s.party).is_some();
    // A rival army (seen now or last seen) near enough to punish a raid.
    let rival_near = |at: Vec2| {
        (s.view.regiments.iter().chain(s.view.last_seen())).any(|r| {
            s.view.rival(s.party, r.owner)
                && !r.broken()
                && !s.kit.all_workers.contains(&r.unit)
                && r.pos.distance(at) <= RAID_CLEAR
        })
    };
    // Its guard on watch (within its leash of the green), if any.
    let guard_of = |k: usize, at: Vec2| {
        (s.world.hamlets().nth(k))
            .and_then(|h| h.garrison)
            .and_then(|g| s.world.regiments.get(g))
            .filter(|g| v2(g.position).distance(at) <= LEASH)
    };
    let beaten = |k: usize, at: Vec2| {
        let guard = guard_of(k, at)
            .and_then(|g| synth(s, g.unit, at, party[0], gc_sim::GRUBFOLK, Some(g.models)));
        let e = estimate(&ours, &Force::of(s.view, guard.iter()), Approach::CONTACT);
        e.margin >= WIN_MARGIN && e.ours_lost <= MOST_LOST
    };
    met_hamlets(s)
        .filter(|&(k, at, stance)| {
            stance != Stance::Friendly
                // Only a Hostile hamlet can be sacked; attacking its guard
                // makes it so, and with no guard there is nothing to attack.
                && (stance == Stance::Hostile || guard_of(k, at).is_some())
                && !spared(k)
                && at.distance(from) <= REACH
                && !rival_near(at)
                && beaten(k, at)
        })
        .min_by(|a, b| a.1.distance(from).total_cmp(&b.1.distance(from)))
        .map(|(k, at, _)| (k, at))
}

/// A regiment of `unit` at `at` as it reckons one it can't see, at full
/// strength or `models` (built on `like`, one of its own, for the fields
/// that don't matter).
fn synth(
    s: &Sense,
    unit: gc_sim::UnitId,
    at: Vec2,
    like: &Seen,
    owner: gc_sim::PlayerId,
    models: Option<u16>,
) -> Option<Seen> {
    let stats = s.view.units.get(usize::from(unit))?.stats;
    let models = models.unwrap_or(stats.models);
    let (w, d) = stats.block_size_in(like.formation, stats.files, models);
    Some(Seen {
        owner,
        unit,
        pos: at,
        width: fx(w),
        depth: fx(d),
        files: stats.files,
        models,
        full: stats.models,
        health: f32::from(models) / f32::from(stats.models.max(1)),
        engaged: false,
        moving: false,
        ..*like
    })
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
        .filter_map(|&unit| synth(s, unit, at, like, gc_sim::TITAN_SPAWN, None))
        .collect()
}
