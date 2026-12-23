//! How the Marshal answers an ally's call (see [`calls`](super::super::calls)):
//! it weighs what is asked against what it is about and what it knows of
//! the enemy there, says yes or no, and goes.

use glam::Vec2;

use super::super::Sense;
use super::super::calls::{Ask, Call, Say, Sign};
use super::super::spymaster::{self, Sighted, WORKS_REACH, enemy_buildings};
use super::{
    AT_TARGET, BATTLE_REACH, DRAWING_OFF, FIRST_WAVE, Goal, HeartNow, Marshal, ally_fighter,
    centroid, centroid_of, cost_too_much, dares_retake, ground_name_at, heart_alarm,
    heart_comes_first, heart_holder, holds_ground, last_stand, we_hold_heart,
};
use crate::captain::Ctx;
use crate::perception::{Seen, v2};

/// An "Attack here" this near an enemy building means that building, tiles.
const MEANS: f32 = 30.0;
/// The supply in fighters it wants before it goes anywhere for an ally.
const LEAST: f32 = 8.0;
/// The odds it takes for an attack its ally asks for: a little worse than
/// for one of its own, since the ally means to come too.
const ATTACK_ODDS: f32 = -0.1;
/// The odds it takes to stand by an ally in trouble.
const HELP_ODDS: f32 = -0.4;
/// The enemies this near where its ally wants help are what it is up
/// against there, tiles.
const TROUBLE: f32 = 35.0;
/// It doesn't set out for an ally's side, or for open ground, further off
/// than this, seconds at its slowest regiment's pace: it would come too
/// late.
const HELP_WITHIN: f32 = 120.0;

/// What it says to a call and, if yes, what the army is for from now on:
/// nothing new for a look, or when it is about that already.
type Yes = (Say, Option<Goal>);

impl Marshal {
    /// Weigh `call` with `army` (worth `have` supply), say yes or no and,
    /// if yes, go.
    pub(super) fn answer(&mut self, c: &mut Ctx, s: &Sense, army: &[&Seen], have: f32, call: Call) {
        let call = Call {
            at: s.terrain.clamp(call.at, 2.0),
            ..call
        };
        let yes = self.weigh(s, army, have, call).and_then(|(say, goal)| {
            if goal.is_some() && !self.calls.may_turn(s.now) {
                return Err(Say::Enough);
            }
            Ok((say, goal))
        });
        let (say, goal) = match yes {
            Ok(yes) => yes,
            Err(no) => {
                self.calls.answer((s.party, s.now), c.persona, &no, None);
                return;
            }
        };
        let sign = match call.ask {
            Ask::Attack => Sign::Attack,
            Ask::Look | Ask::Help => Sign::OnMyWay,
        };
        let at = goal.and_then(Goal::place).unwrap_or(call.at);
        self.calls
            .answer((s.party, s.now), c.persona, &say, Some((sign, at)));
        if call.ask == Ask::Look {
            return;
        }
        let Some(goal) = goal else {
            self.calls.hold(s.now);
            return;
        };
        c.journal.note(
            s.now,
            format!(
                "Our ally calls: {} at ({:.0}, {:.0})",
                match call.ask {
                    Ask::Attack => "attacking",
                    _ => "going to help",
                },
                at.x,
                at.y
            ),
        );
        self.calls.turn(s.now);
        self.goal = goal;
        match goal {
            // It minds the Heart again, raid or no raid.
            Goal::Heart(_) => (self.attacked, self.raid_until) = (true, 0),
            Goal::Attack(_) => self.attacked = true,
            _ => {}
        }
        // Those out already keep their tally: what they have lost counts on.
        if self.out.is_empty() {
            self.set_out_with = 0;
        }
        for r in army {
            if !self.out.contains(&r.handle) && !self.guard.contains(&r.handle) {
                self.out.push(r.handle);
                self.set_out_with += u32::from(r.models);
            }
        }
    }

    /// Yes or no to `call`.
    fn weigh(&mut self, s: &Sense, army: &[&Seen], have: f32, call: Call) -> Result<Yes, Say> {
        let at = call.at;
        if call.ask == Ask::Look {
            let spare = army.len() > 1 && !self.waiting(army).is_empty();
            return if self.scout.go_and_see(s, at, spare) {
                Ok((Say::Looking, None))
            } else {
                Err(Say::NobodyToSend)
            };
        }
        if let Some(stand) = last_stand(s) {
            return if stand.distance(at) <= BATTLE_REACH {
                Ok((Say::Coming(army.len()), None))
            } else {
                Err(Say::First(ground_name_at(s, stand)))
            };
        }
        if let Goal::Defend(on) = self.goal {
            return if on.distance(at) <= TROUBLE {
                Ok((Say::Coming(army.len()), None))
            } else {
                Err(Say::OwnGates)
            };
        }
        if matches!(self.goal, Goal::Withdraw(_)) || s.now < self.regroup_until {
            return Err(Say::Beaten);
        }
        if have < LEAST {
            return Err(Say::TooFew(army.len()));
        }
        match call.ask {
            Ask::Attack => self.weigh_attack(s, army, at),
            _ => self.weigh_help(s, army, have, at),
        }
    }

    fn weigh_attack(&self, s: &Sense, army: &[&Seen], at: Vec2) -> Result<Yes, Say> {
        let n = army.len();
        let heart = HeartNow::see(s, false);
        // In a Siege one ground is taken after the other: the one meant is
        // the nearest still to take.
        if s.world.siege_view().is_some() {
            let Some(next) = heart.to_take else {
                return Err(Say::Holding("our ground".into()));
            };
            let meant = (s.world.holdings().iter())
                .map(|h| v2(h.at))
                .filter(|&h| h == next || !holds_ground(s, h))
                .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)));
            return if meant != Some(next) || next.distance(at) > WORKS_REACH {
                Err(Say::First(ground_name_at(s, next)))
            } else if self.is_about(Goal::Heart(next)) {
                Ok((Say::Attacking(n), None))
            } else if !dares_retake(s, army, next) {
                Err(Say::TooStrong(n))
            } else {
                Ok((Say::Attacking(n), Some(Goal::Heart(next))))
            };
        }
        let on_heart = heart.to_take.filter(|h| h.distance(at) <= AT_TARGET);
        // An attack under way would turn for the Heart: so it says.
        if heart.to_take.is_some() && on_heart.is_none() && heart_comes_first(s, heart) {
            return Err(Say::First("the Heart".into()));
        }
        let seen = enemy_buildings(s);
        let nearest = |of: &[Sighted]| {
            (of.iter().map(|b| b.at))
                .filter(|b| b.distance(at) <= MEANS)
                .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
        };
        let meant = nearest(&self.open_buildings(s));
        // (On open ground it goes there, and fights what it meets.)
        let goal = match (on_heart, meant) {
            (Some(h), _) => Goal::Heart(h),
            (None, Some(b)) => Goal::Attack(b),
            // One it gave up on lately, finding no way to it.
            (None, None) if nearest(&seen).is_some() => return Err(Say::NoWay),
            (None, None) => Goal::Aid(at),
        };
        if self.is_about(goal) {
            return Ok((Say::Attacking(n), None));
        }
        if matches!(goal, Goal::Aid(_)) && too_far(s, army, at) {
            return Err(Say::TooFar);
        }
        let at = goal.place().unwrap_or(at);
        let odds = odds_there(s, army, at, &seen);
        if !s.plan.weighs_odds || odds >= ATTACK_ODDS {
            return Ok((Say::Attacking(n), Some(goal)));
        }
        let towers = (seen.iter()).filter(|b| b.reaches(at, 0.0)).count();
        Err(
            if towers > 0 && odds_there(s, army, at, &[]) >= ATTACK_ODDS {
                Say::Towers(towers)
            } else {
                Say::TooStrong(n)
            },
        )
    }

    fn weigh_help(&self, s: &Sense, army: &[&Seen], have: f32, at: Vec2) -> Result<Yes, Say> {
        let coming = Say::Coming(army.len());
        let siege = s.world.siege_view().is_some();
        if let Goal::Heart(on) = self.goal {
            // As good as there: it stays on its ground.
            if on.distance(at) <= BATTLE_REACH {
                return Ok((coming, None));
            }
            // What it stands on wins the match.
            let name = if siege {
                ground_name_at(s, on)
            } else {
                "the Heart".into()
            };
            let held = if siege {
                holds_ground(s, on)
            } else {
                we_hold_heart(s)
            };
            if held {
                return Err(Say::Holding(name));
            }
            if centroid(army).distance(on) <= BATTLE_REACH {
                return Err(Say::First(name));
            }
        }
        if heart_calls(s, have) {
            return Err(Say::First("the Heart".into()));
        }
        // On its attack there, it is in the fight already.
        let in_it = matches!(self.goal, Goal::Attack(on) if on.distance(at) <= TROUBLE);
        if in_it || self.is_about(Goal::Aid(at)) {
            return Ok((coming, None));
        }
        if too_far(s, army, at) {
            return Err(Say::TooFar);
        }
        if s.plan.weighs_odds && odds_there(s, army, at, &enemy_buildings(s)) < HELP_ODDS {
            return Err(Say::TooStrong(army.len()));
        }
        Ok((coming, Some(Goal::Aid(at))))
    }

    /// Whether it is on errand `to` already. Asked for it again, it carries
    /// on: how the fight there goes is weighed as it goes.
    fn is_about(&self, to: Goal) -> bool {
        std::mem::discriminant(&self.goal) == std::mem::discriminant(&to)
            && (self.goal.place().zip(to.place())).is_some_and(|(a, b)| a.distance(b) <= AT_TARGET)
    }

    /// It stands by its ally at `at`: whether that is over (they are safe,
    /// or it has cost too much), and it goes home.
    pub(super) fn stand_by(
        &mut self,
        c: &mut Ctx,
        s: &Sense,
        army: &[&Seen],
        rally: Vec2,
        (at, left): (Vec2, u32),
    ) {
        let lost = self.fight_is_lost(s, army);
        if cost_too_much(&self.out, left, self.set_out_with) {
            self.fall_back(
                c,
                s,
                rally,
                "Helping our ally has cost too much: falling back",
            );
        } else if lost {
            self.fall_back(c, s, rally, DRAWING_OFF);
        } else {
            let there = centroid_of(s.view, &self.out).is_some_and(|p| p.distance(at) <= AT_TARGET);
            let enemies = trouble(s, at).next().is_some();
            let heart = heart_calls(s, s.kit.supply_of(army.iter().copied()));
            if heart || self.calls.done(s.now, there, enemies) {
                let note = if heart {
                    "They have the Heart: leaving our ally"
                } else {
                    "Done with our ally's call: going home"
                };
                c.journal.note(s.now, note.to_string());
                self.goal = Goal::Gather;
                self.out.clear();
            }
        }
    }

    /// Setting out on an attack of its own at `at`, it tells its allies.
    pub(super) fn tell_allies(&mut self, c: &Ctx, s: &Sense, at: Vec2) {
        let say = Say::SettingOut(self.out.len());
        self.calls
            .tell((s.party, s.now), c.persona, &say, Some((Sign::Attack, at)));
    }
}

/// Whether an enemy has held the Titan's Heart long enough that an army
/// worth `have` supply goes to stop it before anything else.
fn heart_calls(s: &Sense, have: f32) -> bool {
    s.world.siege_view().is_none() && have >= FIRST_WAVE && heart_alarm(s, heart_holder(s))
}

/// Whether `at` is further from `army` than [`HELP_WITHIN`].
fn too_far(s: &Sense, army: &[&Seen], at: Vec2) -> bool {
    let pace = (army.iter().map(|r| s.view.pace(r))).fold(f32::MAX, f32::min);
    centroid(army).distance(at) > HELP_WITHIN * pace
}

/// The enemies it knows of about `at`.
fn trouble<'a>(s: &'a Sense, at: Vec2) -> impl Iterator<Item = &'a Seen> + 'a {
    spymaster::enemy_army(s).filter(move |r| spymaster::may_be_within(s, r, at, TROUBLE))
}

/// How a fight at `at` would go for `army` and its allies' men about there,
/// under the towers among `seen`.
fn odds_there(s: &Sense, army: &[&Seen], at: Vec2, seen: &[Sighted]) -> f32 {
    let friends = (s.view.regiments.iter())
        .filter(|r| ally_fighter(s, r) && r.pos.distance(at) <= BATTLE_REACH);
    let ours = army.iter().copied().chain(friends);
    spymaster::odds_at(s, ours, trouble(s, at), at, seen)
}
