//! What to attack, and with what odds.

use gc_sim::TICKS_PER_SECOND;
use gc_sim::economy::SUPPLY_LIMIT;
use gc_sim::structures::Role;
use glam::Vec2;

use crate::conquest::marshal::threat::centroid;
use crate::conquest::marshal::wall_men::dam_to_break;
use crate::conquest::marshal::{FIRST_WAVE, Goal, Marshal, ODDS_NEEDED, PUSH_ODDS};
use crate::conquest::sovereign::PushPhase;
use crate::conquest::spymaster::Sighted;
use crate::conquest::{Sense, sovereign, spymaster};
use crate::perception::{Seen, v2};
use crate::personality::Personality;

const ODDS_CAUTION: f32 = 0.3;

/// What each minute an attack is overdue takes off the odds it needs.
const ODDS_PER_MINUTE: f32 = 0.15;

/// Tiles of distance that cost as much as 1 of odds, when choosing whom to
/// attack.
const ODDS_PER_DISTANCE: f32 = 400.0;

/// What going for the enemy its Sovereign chose is worth, in odds.
const FOCUS_BONUS: f32 = 0.3;

/// Supply short of its ceiling that counts as capped.
const CAP_SLACK: u32 = 8;

/// A start counts as looked at once a regiment comes this near it.
const SCOUTED: f32 = 14.0;

/// A personality that likes ambushes this much (0 to 100) attacks into
/// heavy Gut Fog; the rest wait for it to drift off.
const FOG_AMBUSHER: u8 = 50;

const PER_MINUTE: f32 = 2.5;

const BIGGEST_WAVE: f32 = 70.0;

/// The supply in fighters it waits for before setting out: a wave that
/// grows with the game and shrinks with aggression.
fn usual_wave(s: &Sense, persona: &Personality) -> f32 {
    let minutes = s.now as f32 / (60.0 * TICKS_PER_SECOND as f32);
    let boldness = 1.1 - 0.2 * persona.aggression();
    ((FIRST_WAVE + PER_MINUTE * minutes) * boldness * s.plan.pace.wave).min(BIGGEST_WAVE)
}

/// Whether its supply is used up to within a regiment or so of the most it
/// can ever have: waiting for a bigger army gains nothing. (Short of
/// housing is not that: every level marched on hopeless odds, with
/// whatever it had, each time it came near the supply its houses held.)
pub(super) fn capped(s: &Sense) -> bool {
    s.world
        .bank(s.party)
        .is_some_and(|b| b.supply_used + CAP_SLACK >= supply_ceiling(s, b).max(1))
}

/// Whether its supply (workers too) is four fifths of the limit or more:
/// its army is near as big as it gets, and out on an attack it goes to
/// hold the Heart, which wins,
/// rather than hunt about the map for bases. Full armies marching from one
/// far start to another left games of four undecided.
pub(super) fn near_limit(s: &Sense) -> bool {
    (s.world.bank(s.party)).is_some_and(|b| b.supply_used >= supply_ceiling(s, b) * 4 / 5)
}

/// The most supply it can ever field: [`SUPPLY_LIMIT`], or in a Siege its
/// own cap, which its holdings raise past that.
pub(in crate::conquest) fn supply_ceiling(s: &Sense, b: gc_sim::economy::Bank) -> u32 {
    if s.world.siege_view().is_some() {
        b.supply_cap
    } else {
        SUPPLY_LIMIT
    }
}

/// Where to raid: the nearest enemy main building it has seen, as
/// breaking those is what wins.
pub(super) fn raid_target(buildings: Vec<Sighted>, s: &Sense, from: Vec2) -> Option<Vec2> {
    let mains = buildings.into_iter().filter(|b| b.role == Role::Main);
    nearest(focused(s, mains.collect()), from)
}

/// The buildings of the enemy its Sovereign goes for first, if it has
/// seen any; else all of them.
fn focused(s: &Sense, mut buildings: Vec<Sighted>) -> Vec<Sighted> {
    if let Some(f) = s.focus
        && buildings.iter().any(|b| b.owner == f)
    {
        buildings.retain(|b| b.owner == f);
    }
    buildings
}

/// Where the building nearest `from` stands.
pub(super) fn nearest(buildings: Vec<Sighted>, from: Vec2) -> Option<Vec2> {
    buildings
        .into_iter()
        .map(|b| b.at)
        .min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))
}

impl Marshal {
    /// Where to attack: the enemy building it knows of nearest `from`,
    /// else the nearest enemy start it hasn't looked at.
    pub(super) fn target(&mut self, s: &Sense, from: Vec2) -> Option<Vec2> {
        if let Some(at) = nearest(focused(s, self.open_buildings(s)), from) {
            return Some(at);
        }
        let home = s.view.regiments.iter().filter(|r| r.owner == s.party);
        // Look at starts as regiments pass them.
        for (i, &st) in s.kit.starts.iter().enumerate() {
            if !self.scouted.contains(&i) && home.clone().any(|r| r.pos.distance(st) <= SCOUTED) {
                self.scouted.push(i);
            }
        }
        // Its own and its friends' starts have their buildings on them.
        let friendly: Vec<Vec2> = s.world.structures().map_or(Vec::new(), |st| {
            st.iter()
                .filter(|v| !s.view.rival(s.party, v.owner))
                .map(|v| v2(v.centre()))
                .collect()
        });
        s.kit
            .starts
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.scouted.contains(i))
            .map(|(_, &p)| p)
            .filter(|p| friendly.iter().all(|f| f.distance(*p) > SCOUTED * 2.0))
            .min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))
    }

    /// Where to attack with a wave that is ready, if anywhere, `waited`
    /// minutes after it was due, and the journal line saying why.
    /// A level that weighs the odds goes for the enemy it has the best odds
    /// against, and sets out only when the odds are good enough for its
    /// caution (or its supply is full, and waiting gains nothing). It
    /// never goes before its wave is full, however good they look: it knows
    /// only the enemies it has seen, and went at a whole army with four
    /// regiments. The others go at the nearest enemy building.
    pub(super) fn attack_plan(
        &mut self,
        s: &Sense,
        persona: &Personality,
        army: &[&Seen],
        waited: f32,
    ) -> Option<(Vec2, String)> {
        let from = centroid(army);
        let full = capped(s);
        if let Some(at) = dam_to_break(s, from) {
            let note = "Breaking their dam: its flood runs onto their town".to_string();
            return Some((at, note));
        }
        let odds = if s.plan.weighs_odds {
            self.best_odds(s, army, from)
        } else {
            None
        };
        let pushing = s.push_phase() == PushPhase::Due;
        let what = if pushing { "Timing push" } else { "Attacking" };
        // Into heavy Gut Fog only an ambusher goes, a timing push, or an
        // army at its fullest: the rest wait for it to drift off.
        let fog = s.world.gut_fog();
        let shy = s.world.fog()
            && fog.banks().len() >= usize::from(gc_sim::gut_fog::HEAVY_BANKS)
            && persona.doctrines.ambush < FOG_AMBUSHER
            && !pushing
            && !full;
        let clear = |t: &Vec2| !shy || !fog.covers(crate::perception::to_fx_vec(*t));
        let Some((t, margin)) = odds else {
            // It doesn't weigh odds, or knows nothing of theirs to weigh:
            // the nearest building it knows of, or look for them.
            return (self.target(s, from))
                .filter(clear)
                .map(|t| (t, format!("{what} with {} regiments", army.len())));
        };
        if !clear(&t) {
            return None;
        }
        // The longer an attack is due, the worse the odds it takes, down to
        // the worst its level does: an army that waits at home for ever is
        // no opponent at any level.
        let needed = (ODDS_NEEDED + ODDS_CAUTION * persona.caution() - ODDS_PER_MINUTE * waited)
            .max(s.plan.pace.worst_odds);
        // A push goes unless the odds are hopeless.
        let go = margin >= needed || full || pushing && margin >= PUSH_ODDS;
        go.then(|| {
            (
                t,
                format!("{what} with {} regiments: odds {margin:+.2}", army.len()),
            )
        })
    }

    /// The enemy building to attack with the best odds: for each enemy it
    /// knows a building of, the nearest such building, scored by how a
    /// fight against that enemy's whole army would go, less a little for
    /// distance.
    fn best_odds(&mut self, s: &Sense, army: &[&Seen], from: Vec2) -> Option<(Vec2, f32)> {
        let mut nearest: Vec<(u8, Vec2)> = Vec::new();
        let seen = self.open_buildings(s);
        // Only enemies whose army it has seen: odds against an army it
        // knows nothing of would be a guess.
        for b in &seen {
            if spymaster::army_of(s, b.owner).next().is_none() {
                continue;
            }
            match nearest.iter_mut().find(|(o, _)| *o == b.owner) {
                Some((_, at)) if at.distance(from) > b.at.distance(from) => *at = b.at,
                Some(_) => {}
                None => nearest.push((b.owner, b.at)),
            }
        }
        let weighed: Vec<(u8, Vec2, f32)> = nearest
            .into_iter()
            .map(|(o, at)| {
                let theirs = spymaster::likely_army(s, o);
                let margin = spymaster::odds_at(s, army.iter().copied(), theirs, at, &seen);
                (o, at, margin)
            })
            .collect();
        // Keep the odds for the lens.
        for &(o, _, margin) in &weighed {
            match self.odds.iter_mut().find(|(owner, ..)| *owner == o) {
                Some(kept) => *kept = (o, margin, s.now),
                None => self.odds.push((o, margin, s.now)),
            }
        }
        // The enemy its Sovereign goes for first scores higher: the others
        // must be much weaker to be worth turning aside for.
        weighed
            .into_iter()
            .map(|(o, at, margin)| {
                let focus = if s.focus == Some(o) { FOCUS_BONUS } else { 0.0 };
                (
                    at,
                    margin,
                    margin + focus - at.distance(from) / ODDS_PER_DISTANCE,
                )
            })
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(at, margin, _)| (at, margin))
    }

    /// The supply it waits for before setting out: the usual wave, or its
    /// opening's smaller first wave until it has attacked once.
    pub(super) fn wave_size(&self, s: &Sense, persona: &Personality) -> f32 {
        let usual = usual_wave(s, persona);
        match s.plan.early.first_wave.filter(|_| !self.attacked) {
            Some(w) => usual.min(f32::from(w)),
            None => usual,
        }
    }

    /// What the army is waiting for or doing beyond what its goal says, in
    /// a few words, for the AI lens; `push` is its Sovereign's timing push.
    pub fn plan_note(&self, now: u32, push: Option<u32>) -> Option<String> {
        let wave = self.wave;
        match self.goal {
            Goal::Gather if sovereign::push_phase(push, now) == PushPhase::Arming => {
                push.map(|t| {
                    format!(
                        "holding back to arm for its timing push at {}",
                        crate::lens::clock(t)
                    )
                })
            }
            Goal::Gather if now < self.regroup_until => Some(format!(
                "regrouping after a costly attack, {}s more",
                (self.regroup_until - now).div_ceil(TICKS_PER_SECOND)
            )),
            Goal::Gather => wave.map(|(have, want, ready)| {
                if ready && have < want {
                    format!("supply is full at {have}: waiting for a target or better odds")
                } else if ready {
                    format!("wave of {want} supply is ready: waiting for a target or better odds")
                } else {
                    format!("gathering until its wave is ready: {have} of {want} supply")
                }
            }),
            Goal::Attack(_) if now < self.raid_until => {
                Some("raiding enemy main buildings, leaving the Heart alone".to_string())
            }
            Goal::Heart(_) => self.contesting_since.map(|t| {
                format!(
                    "has fought for the Heart for {} min",
                    (now - t) / (60 * TICKS_PER_SECOND)
                )
            }),
            _ => None,
        }
    }
}
