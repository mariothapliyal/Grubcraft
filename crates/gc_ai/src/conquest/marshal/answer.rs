//! How the Marshal answers an ally's call (see [`calls`](super::super::calls)):
//! it weighs what is asked against what it is about and what it knows of
//! the enemy there, says yes or no, and goes.

use glam::Vec2;

use super::super::Sense;
use super::super::calls::{Ask, Call, Say, Sign};
use super::super::spymaster::{self, Sighted, WORKS_REACH, enemy_buildings};
use super::{
    AT_TARGET, BATTLE_REACH, DRAWING_OFF, Goal, HeartNow, Marshal, ally_fighter, centroid,
    centroid_of, cost_too_much, ground_name_at, last_stand,
};
use crate::captain::Ctx;
use crate::perception::Seen;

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
/// It doesn't set out to help further off than this, seconds at its
/// slowest regiment's pace: it would come too late.
const HELP_WITHIN: f32 = 120.0;

impl Marshal {
    /// Weigh `call` with `army` (worth `have` supply), say yes or no and,
    /// if yes, go.
    pub(super) fn answer(&mut self, c: &mut Ctx, s: &Sense, army: &[&Seen], have: f32, call: Call) {
        let (say, goal) = match self.weigh(s, army, have, call) {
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
        let at = goal.map_or(call.at, |g| g.place().unwrap_or(call.at));
        self.calls
            .answer((s.party, s.now), c.persona, &say, Some((sign, at)));
        let Some(goal) = goal else { return };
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
        self.calls.hold(s.now);
        self.goal = goal;
        self.gather_since = None;
        self.out = army.iter().map(|r| r.handle).collect();
        self.set_out_with = army.iter().map(|r| u32::from(r.models)).sum();
    }

    /// Yes, and what the army is for from now on (nothing new for a look),
    /// or no, and why.
    fn weigh(
        &mut self,
        s: &Sense,
        army: &[&Seen],
        have: f32,
        call: Call,
    ) -> Result<(Say, Option<Goal>), Say> {
        let at = s.terrain.clamp(call.at, 2.0);
        if call.ask == Ask::Look {
            return if self.scout.go_and_see(s, at, army.len() > 1) {
                Ok((Say::Looking, None))
            } else {
                Err(Say::NobodyToSend)
            };
        }
        if last_stand(s).is_some() || matches!(self.goal, Goal::Defend(_)) {
            return Err(Say::OwnGates);
        }
        if matches!(self.goal, Goal::Withdraw(_)) {
            return Err(Say::Beaten);
        }
        if have < LEAST {
            return Err(Say::TooFew(army.len()));
        }
        match call.ask {
            Ask::Attack => self.weigh_attack(s, army, at),
            _ => self.weigh_help(s, army, at),
        }
    }

    fn weigh_attack(
        &self,
        s: &Sense,
        army: &[&Seen],
        at: Vec2,
    ) -> Result<(Say, Option<Goal>), Say> {
        if s.now < self.regroup_until {
            return Err(Say::Beaten);
        }
        let n = army.len();
        // In a Siege one ground is taken after the other.
        if s.world.siege_view().is_some() {
            return match HeartNow::see(s, false).to_take {
                Some(g) if g.distance(at) <= WORKS_REACH => {
                    Ok((Say::Attacking(n), Some(Goal::Heart(g))))
                }
                Some(g) => Err(Say::First(ground_name_at(s, g))),
                None => Err(Say::OwnGates),
            };
        }
        let seen = enemy_buildings(s);
        let meant = (seen.iter().map(|b| b.at))
            .filter(|b| b.distance(at) <= MEANS)
            .min_by(|a, b| a.distance(at).total_cmp(&b.distance(at)));
        // (On open ground it goes there, and fights what it meets.)
        let goal = meant.map_or(Goal::Aid(at), Goal::Attack);
        let at = meant.unwrap_or(at);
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

    fn weigh_help(&self, s: &Sense, army: &[&Seen], at: Vec2) -> Result<(Say, Option<Goal>), Say> {
        // What it stands on wins the match: it stays, unless it is as good
        // as there.
        let far = centroid(army).distance(at);
        if let Goal::Heart(on) = self.goal
            && on.distance(at) > BATTLE_REACH
        {
            return Err(Say::Holding(super::ground_name(s, "the Heart")));
        }
        let pace = (army.iter().map(|r| s.view.pace(r))).fold(f32::MAX, f32::min);
        if far > HELP_WITHIN * pace {
            return Err(Say::TooFar);
        }
        if s.plan.weighs_odds && odds_there(s, army, at, &[]) < HELP_ODDS {
            return Err(Say::TooStrong(army.len()));
        }
        Ok((Say::Coming(army.len()), Some(Goal::Aid(at))))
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
            if self.calls.done(s.now, there, enemies) {
                c.journal
                    .note(s.now, "Our ally is safe: going home".to_string());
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
