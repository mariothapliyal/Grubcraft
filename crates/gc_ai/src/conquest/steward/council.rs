//! The Steward and the war council of a Siege (docs/48-siege.md, "The war
//! council"): it calls the great moves its war chest can pay for when they
//! would do something, digs down to a mine under its walls and walks its
//! idle regiments out from under stones and arrows on their way. The army
//! is paid for first by the way of things: only what training leaves in
//! the chest ever comes to a move's price.

use gc_fixed::Fx;
use gc_sim::council::{self, Move, UnderWay};
use gc_sim::structures::Role;
use gc_sim::{Command, Refusal, TICKS_PER_SECOND};
use glam::Vec2;

use super::super::Sense;
use super::super::spymaster::{fights, friendly};
use super::{Clicks, Steward};
use crate::perception::{Seen, to_fx_vec, v2};

/// Enemies this many together, in regiments, are worth stones or arrows.
const CLUMP: usize = 3;
/// No regiment of its side within this of where its stones fall, beyond
/// their circle, in tiles.
const OWN_CLEAR: f32 = 3.0;
/// Its army is up at a ground with this many regiments within this many
/// tiles of it: time for the great assault, and for stones on its works.
const UP: usize = 3;
const UP_REACH: f32 = 30.0;
/// Hit points' worth of damage standing round a point that calls masons.
const MASONS_WORTH: u32 = 900;
/// A host is called with less than this share of the supply cap in the
/// field after a ring fell, or with more than this one, when a host is the
/// only way left to turn the chest into men: at once by an attacker, by a
/// defender with the chest this many times its price.
const THIN: f32 = 0.6;
const FULL: f32 = 0.9;
const RICH: u32 = 2;
/// It keeps the council for a siege that has begun: none this early.
const OPENS_SECS: u32 = 150;
/// How many regiments it sends to dig at a mine, from how far.
const DIGGERS: usize = 2;
const DIGGERS_FROM: f32 = 60.0;

impl Steward {
    /// One think's worth of the war council: at most one move called.
    pub(super) fn sit_in_council(&mut self, s: &Sense, clicks: &mut Clicks) {
        let Some(siege) = s.world.siege_view() else {
            return;
        };
        answer_council(s, clicks);
        if s.world.battle_ticks() < OPENS_SECS * TICKS_PER_SECOND {
            return;
        }
        let attacks = siege.attacks(s.party);
        // A host it wants comes first, and it saves up for one.
        let host = if attacks {
            Move::FreshHost
        } else {
            Move::Townsfolk
        };
        let wants_host = aim(s, host).is_some();
        if wants_host && s.world.may_call(s.party, host) == Err(Refusal::Price) {
            return;
        }
        let call = [host]
            .into_iter()
            .chain(council::ALL.into_iter().filter(|&m| m != host))
            .filter(|m| m.attackers() == attacks && s.world.may_call(s.party, *m).is_ok())
            // Not over one of its side's just like it.
            .filter_map(|m| Some((m, aim(s, m)?)))
            .find(|&(m, at)| {
                let at = to_fx_vec(at);
                s.world.council_aim(s.party, m, at).is_some() && !doubled(s, m, v2(at))
            });
        if let Some((what, at)) = call {
            let order = Command::Council {
                what: what as u8,
                at: to_fx_vec(at),
            };
            clicks.give(s.now, order);
        }
    }
}

/// Whether its side has the same move under way about `at` already.
fn doubled(s: &Sense, what: Move, at: Vec2) -> bool {
    (s.world.council_under_way().iter())
        .any(|u| u.what == what && friendly(s, Some(u.by)) && v2(u.at).distance(at) <= 12.0)
}

fn foes<'a>(s: &'a Sense) -> impl Iterator<Item = &'a Seen> {
    (s.view.regiments.iter()).filter(|r| s.view.rival(s.party, r.owner) && s.fights_at_all(r))
}

fn friends<'a>(s: &'a Sense) -> impl Iterator<Item = &'a Seen> {
    (s.view.regiments.iter()).filter(|r| friendly(s, Some(r.owner)))
}

impl Sense<'_> {
    /// Whether `r` fights, or is a siege engine: no worker or trader.
    fn fights_at_all(&self, r: &Seen) -> bool {
        (self.world.conquest_units().get(usize::from(r.unit)))
            .is_some_and(|u| !u.worker && !u.trades())
    }
}

/// The grounds of the Siege still fought over: an attacker's to take, a
/// defender's to keep, those of the act being fought for first.
fn grounds(s: &Sense) -> Vec<Vec2> {
    let mut to: Vec<_> = (s.world.holdings().iter())
        .filter(|h| h.kind.is_ground() && !h.locked)
        .filter(|h| s.defending() || !friendly(s, h.holder))
        .collect();
    to.sort_by_key(|h| (h.last, h.act));
    to.into_iter().map(|h| v2(h.at)).collect()
}

/// Where to aim `what` to do some good now, if anywhere.
fn aim(s: &Sense, what: Move) -> Option<Vec2> {
    let circle = council::BARRAGE_TILES as f32;
    // The enemy standing thickest: the middle regiment of the most.
    let clump = |least: usize| {
        let foes: Vec<Vec2> = foes(s).filter(|r| !r.moving).map(|r| r.pos).collect();
        (foes.iter())
            .map(|&at| (foes.iter().filter(|p| p.distance(at) <= circle).count(), at))
            .filter(|&(n, _)| n >= least)
            .max_by_key(|&(n, _)| n)
            .map(|(_, at)| at)
    };
    let up = |at: Vec2| -> Vec<&Seen> {
        friends(s)
            .filter(|r| !r.broken() && fights(s, r) && r.pos.distance(at) <= UP_REACH)
            .collect()
    };
    match what {
        Move::Bombardment => {
            let clear = |at: &Vec2| friends(s).all(|r| r.pos.distance(*at) > circle + OWN_CLEAR);
            clump(CLUMP).filter(clear).or_else(|| {
                let ground = grounds(s).into_iter().find(|&g| up(g).len() >= UP)?;
                works(s, ground).into_iter().find(clear)
            })
        }
        Move::Mine => {
            // Under the wall between its army and the ground it fights
            // for, where no enemy foot stands ready to dig.
            let ground = grounds(s).into_iter().find(|&g| up(g).len() >= UP)?;
            let from = middle(&up(ground))?;
            (walls(s).into_iter())
                .filter(|w| w.distance(ground) <= UP_REACH && w.distance(from) <= UP_REACH)
                .filter(|w| {
                    let dig = council::COUNTERMINE_TILES as f32 + 2.0;
                    foes(s).all(|r| r.pos.distance(*w) > dig)
                })
                .min_by(|a, b| {
                    let far = |w: &Vec2| w.distance(ground) + w.distance(from);
                    far(a).total_cmp(&far(b))
                })
        }
        Move::GreatAssault => {
            let ground = grounds(s).into_iter().find(|&g| up(g).len() >= UP)?;
            let ours = up(ground);
            let met = ours.iter().filter(|r| r.engaged).count() >= 2;
            met.then(|| middle(&ours))?
        }
        Move::FreshHost | Move::Townsfolk => {
            let bank = s.world.bank(s.party)?;
            let fielded = bank.supply_used as f32 / bank.supply_cap.max(1) as f32;
            let (thin, full) = (fielded < THIN, fielded > FULL);
            let rich = bank.grub >= RICH * what.cost().0;
            // The defenders first keep theirs for when a ring has fallen
            // and their army is spent, or the keep itself is in danger.
            let fallen = s.world.siege_view()?.acts_fallen > 0;
            let pressed = (s.world.holdings().iter())
                .any(|h| h.last && (!friendly(s, h.holder) || h.taking.is_some()));
            let call = if s.defending() {
                thin && fallen || pressed || full && rich
            } else {
                full || thin && fallen
            };
            call.then_some(Vec2::ZERO)
        }
        Move::ArrowStorm => clump(CLUMP),
        Move::Masons => {
            let hurt: Vec<(Vec2, u32)> = (s.world.structures()?.iter())
                .filter(|v| friendly(s, Some(v.owner)) && v.finished() && v.hp < v.max_hp)
                .filter(|v| {
                    matches!(
                        s.world.structures().unwrap().buildings()[usize::from(v.building)].role,
                        Role::Wall | Role::Defence
                    )
                })
                .map(|v| (v2(v.centre()), v.max_hp - v.hp))
                .collect();
            let reach = council::MASONS_TILES as f32;
            (hurt.iter())
                .map(|&(at, _)| {
                    let round = hurt.iter().filter(|h| h.0.distance(at) <= reach);
                    (round.map(|h| h.1).sum::<u32>(), at)
                })
                .filter(|&(worth, _)| worth >= MASONS_WORTH)
                .max_by_key(|&(worth, _)| worth)
                .map(|(_, at)| at)
        }
        Move::StandFast => grounds(s).into_iter().find_map(|g| {
            let ours: Vec<&Seen> = friends(s)
                .filter(|r| fights(s, r) && r.pos.distance(g) <= UP_REACH)
                .collect();
            let bad = (ours.iter()).filter(|r| r.broken() || r.engaged && r.morale_points < 40);
            (bad.count() >= 2).then(|| middle(&ours))?
        }),
    }
}

fn middle(rs: &[&Seen]) -> Option<Vec2> {
    let sum: Vec2 = rs.iter().map(|r| r.pos).sum();
    (!rs.is_empty()).then(|| sum / rs.len() as f32)
}

/// The enemy's towers, gates and walls about `ground`, towers first, the
/// nearest first.
fn works(s: &Sense, ground: Vec2) -> Vec<Vec2> {
    let Some(st) = s.world.structures() else {
        return Vec::new();
    };
    let mut of: Vec<(bool, f32, Vec2)> = (st.iter())
        .filter(|v| s.view.rival(s.party, v.owner))
        .filter_map(|v| {
            let role = st.buildings()[usize::from(v.building)].role;
            let at = v2(v.centre());
            let far = at.distance(ground);
            (matches!(role, Role::Wall | Role::Defence) && far <= UP_REACH).then_some((
                role == Role::Wall,
                far,
                at,
            ))
        })
        .collect();
    of.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    of.into_iter().map(|w| w.2).collect()
}

/// The middles of the enemy's wall pieces.
fn walls(s: &Sense) -> Vec<Vec2> {
    let Some(st) = s.world.structures() else {
        return Vec::new();
    };
    (st.iter())
        .filter(|v| s.view.rival(s.party, v.owner) && v.finished())
        .filter(|v| st.buildings()[usize::from(v.building)].role == Role::Wall)
        .map(|v| v2(v.centre()))
        .collect()
}

/// What it does about the enemy's moves under way: regiments of its own
/// standing where stones or arrows are about to fall walk clear, and a
/// couple of the nearest foot go to dig at a mine.
fn answer_council(s: &Sense, clicks: &mut Clicks) {
    let own = || {
        (s.view.regiments.iter()).filter(|r| {
            r.owner == s.party && !r.broken() && !r.engaged && !s.world.on_wall(r.handle)
        })
    };
    let go = |clicks: &mut Clicks, r: &Seen, to: Vec2| {
        let order = Command::MoveTo {
            regiment: r.handle,
            target: to_fx_vec(s.terrain.clamp(to, 2.0)),
            facing: None,
            files: 0,
            pace: Fx::ZERO,
            brigade: 0,
        };
        clicks.give(s.now, order);
    };
    for u in s.world.council_under_way() {
        let at = v2(u.at);
        match u.what {
            Move::Bombardment | Move::ArrowStorm => {
                // (Its own side's stones fall on it as well.)
                let arrows = u.what == Move::ArrowStorm;
                if arrows && friendly(s, Some(u.by)) || !coming(s, u) {
                    continue;
                }
                let clear = council::BARRAGE_TILES as f32 + 4.0;
                for r in own().filter(|r| !r.moving && r.pos.distance(at) < clear - 2.0) {
                    let out = (r.pos - at).try_normalize().unwrap_or(Vec2::X);
                    go(clicks, r, at + out * clear);
                }
            }
            Move::Mine if !friendly(s, Some(u.by)) => {
                let digs = |r: &&Seen| {
                    (s.world.conquest_units().get(usize::from(r.unit)))
                        .is_some_and(|k| k.mans_walls)
                };
                let there = council::COUNTERMINE_TILES as f32;
                let mut near: Vec<&Seen> = own()
                    .filter(digs)
                    .filter(|r| r.pos.distance(at) <= DIGGERS_FROM)
                    .collect();
                near.sort_by(|a, b| a.pos.distance(at).total_cmp(&b.pos.distance(at)));
                if near.first().is_some_and(|r| r.pos.distance(at) < there) {
                    continue;
                }
                for r in near.into_iter().take(DIGGERS) {
                    go(clicks, r, at);
                }
            }
            _ => {}
        }
    }
}

/// Whether what `u` throws has yet to fall.
fn coming(s: &Sense, u: &UnderWay) -> bool {
    s.now < u.since + council::WARN_SECS * TICKS_PER_SECOND
}
