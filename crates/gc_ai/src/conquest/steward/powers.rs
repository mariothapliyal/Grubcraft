//! The powers of the Clans' Honor and the Choir's Resonance
//! (docs/18-ai.md, "Steward"); the Concord's contracts are in
//! [`super::meters`].
//!
//! What each is for, by its effect rather than its faction, the most
//! pressing first:
//! - **Shift** (Phase Shift): an army far from home steps back to its
//!   nearest building of the kind when enemies are at its buildings, or
//!   when it is beaten.
//! - **Steadfast** (Banner of the Ancestors): over the most of its
//!   regiments in melee, once enough of them are shaken.
//! - **Summon** (Ancestral Return): at a Shrine near a battle.
//! - **March** (Forced March): on the way to defend or home from a lost
//!   fight, and on the last stretch to what it attacks.
//! - **Haste** (Overclock): its strongest regiment in a battle, or a
//!   building at work.
//! - **Grant** (Rice Tax): between battles.
//!
//! The last three wait, but for a march where the army is needed, until
//! the price of the dearest other power it could use is put by (but for
//! one so dear that both together are more than it can hold). It uses one
//! at a time, once it sees what the last one cost, and none where an enemy
//! Bell Tower has just silenced them.

use gc_sim::structures::HONOR;
use gc_sim::{Command, Meter, PowerEffect, PowerTarget, RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::super::Sense;
use super::super::marshal::{Errand, Goal};
use super::super::spymaster;
use super::super::strategy::Powers;
use super::{Clicks, Look, Steward};
use crate::perception::{Seen, to_fx_vec};

/// An army this much further from the fight it is needed in than its
/// building is steps there, in tiles: some 15 s of walking saved.
const SHIFT_FROM: f32 = 35.0;
/// A beaten one steps home from nearer: it leaves its pursuers behind.
const SHIFT_BEATEN: f32 = 20.0;
/// The most regiments it sends in one step: more find no room round the
/// building.
const SHIFT_MOST: usize = 16;
/// A forced march starts with this far still to go, in tiles: nearer, the
/// army is there before it pays; further, it runs out on the way.
const MARCH_FROM: f32 = 25.0;
const MARCH_TO: f32 = 60.0;
/// The fewest regiments worth a power on the whole army.
const FEWEST: usize = 3;
/// A battle this near a Shrine is worth a summons there, in tiles: the
/// ghosts are there in 25 s and have 35 s left to fight.
const SUMMON_NEAR: f32 = 75.0;
/// A regiment in melee with this little morale left counts as shaken.
const SHAKEN: u8 = 45;
/// Shaken regiments of those the banner would cover that make it worth it.
const SHAKEN_FEWEST: usize = 2;
/// Regiments queued at a building worth hurrying: with one, it is done
/// before the haste is.
const BUSY: usize = 2;
/// Past its reaction time, how long a power it ordered may take to show in
/// its meter.
const LANDS: u32 = TICKS_PER_SECOND / 2;

impl Steward {
    /// Use one of its faction's powers, if one is worth it now.
    pub(super) fn powers(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look, army: &Errand) {
        if s.plan.powers == Powers::Never || s.now < self.next_power {
            return;
        }
        if self.use_powers(s, clicks, look, army) {
            self.next_power = s.now + s.reaction + LANDS;
        }
    }

    /// [`Steward::powers`], once it is due; whether it used one.
    fn use_powers(&self, s: &Sense, clicks: &mut Clicks, look: &Look, army: &Errand) -> bool {
        let powers = s.world.powers();
        let mine = |p: usize| matches!(powers[p].meter, Meter::Honor | Meter::Resonance);
        if !(0..powers.len()).any(|p| mine(p) && ready(s, p)) {
            return false;
        }
        let find = |want: fn(&PowerEffect) -> bool| {
            (0..powers.len()).find(|&p| mine(p) && want(&powers[p].effect) && ready(s, p))
        };
        let cast = |clicks: &mut Clicks, power: usize, target: PowerTarget| {
            !s.world.power_silenced(s.party, target) && clicks.give(s.now, use_power(power, target))
        };
        let in_battle = army.battle.is_some();
        if s.plan.powers == Powers::All {
            if let Some(p) = find(|e| matches!(e, PowerEffect::Shift { .. }))
                && shift(s, clicks, look, army, p)
            {
                return true;
            }
            if let (Some(p), Some(_)) = (
                find(|e| matches!(e, PowerEffect::Steadfast { .. })),
                army.battle,
            ) && let Some(at) = banner(look, powers[p].effect)
                && cast(clicks, p, PowerTarget::Point(to_fx_vec(at)))
            {
                return true;
            }
            if let (Some(p), Some(at)) = (
                find(|e| matches!(e, PowerEffect::Summon { .. })),
                army.battle,
            ) && let Some(shrine) = (look.mine.iter())
                .filter(|m| m.finished() && m.stats.flags & HONOR != 0)
                .filter(|m| m.at().distance(at) <= SUMMON_NEAR)
                .filter(|m| (s.world).can_summon_at(s.party, p as u8, m.view.handle))
                .min_by(|a, b| a.at().distance(at).total_cmp(&b.at().distance(at)))
                && cast(clicks, p, PowerTarget::Structure(shrine.view.handle))
            {
                return true;
            }
        }
        let Some(bank) = s.world.bank(s.party) else {
            return false;
        };
        // What it puts by for the army: the dearest power of the meter it
        // could use at its tier (a summons only with a Shrine to summon
        // at), while that is worth waiting for.
        let shrine = (look.mine.iter()).any(|m| m.finished() && m.stats.flags & HONOR != 0);
        let kept = |p: usize| {
            (0..powers.len())
                .filter(|&q| q != p && powers[q].meter == powers[p].meter)
                .filter(|&q| powers[q].tier <= look.tier)
                .filter(|&q| shrine || !matches!(powers[q].effect, PowerEffect::Summon { .. }))
                .filter(|&q| {
                    s.plan.powers == Powers::All
                        || matches!(powers[q].effect, PowerEffect::March { .. })
                })
                .filter(|&q| powers[q].effect != PowerEffect::NotBuilt)
                .map(|q| u32::from(powers[q].cost))
                .filter(|&c| c + u32::from(powers[p].cost) <= MOST_METER)
                .max()
                .unwrap_or(0)
        };
        let spare = |p: usize| {
            let has = match powers[p].meter {
                Meter::Resonance => bank.resonance,
                _ => bank.honor,
            };
            has >= u32::from(powers[p].cost) + kept(p)
        };
        if let Some(p) = find(|e| matches!(e, PowerEffect::March { .. }))
            && !in_battle
            && (spare(p) || needed_at(army).is_some())
            && let Some(going) = hurrying(look, army)
            && give_to_all(s, clicks, p, &going, PowerTarget::Regiment)
        {
            return true;
        }
        if let Some(p) = find(|e| matches!(e, PowerEffect::Haste { .. }))
            && spare(p)
        {
            let fighter = army.battle.and_then(|_| strongest(s, look));
            let busy = || {
                (look.mine.iter())
                    .filter(|m| m.finished())
                    .map(|m| (self.queued_at(s, m.view.handle), m.view.handle))
                    .filter(|&(n, _)| n >= BUSY)
                    .max_by_key(|&(n, h)| (n, std::cmp::Reverse(h.index)))
                    .map(|(_, h)| h)
            };
            let target = match fighter {
                Some(r) if s.plan.powers == Powers::All => Some(PowerTarget::Regiment(r)),
                _ => busy().map(PowerTarget::Structure),
            };
            if let Some(target) = target
                && cast(clicks, p, target)
            {
                return true;
            }
        }
        if let Some(p) = find(|e| matches!(e, PowerEffect::Grant { .. }))
            && !in_battle
            && spare(p)
        {
            return cast(clicks, p, PowerTarget::Caster);
        }
        false
    }

    fn queued_at(&self, s: &Sense, h: gc_sim::structures::StructureHandle) -> usize {
        (s.world.production()).map_or(0, |p| self.queued(p, h))
    }
}

/// Honor and Resonance stop here.
const MOST_METER: u32 = 100;

fn ready(s: &Sense, power: usize) -> bool {
    s.world.can_use_power(s.party, power as u8).is_ok()
}

fn use_power(power: usize, target: PowerTarget) -> Command {
    Command::UsePower {
        power: power as u8,
        target,
    }
}

/// `power` on each of `rs` (but those where powers are silenced), given in
/// one click: the first pays for all.
fn give_to_all(
    s: &Sense,
    clicks: &mut Clicks,
    power: usize,
    rs: &[RegimentHandle],
    target: impl Fn(RegimentHandle) -> PowerTarget,
) -> bool {
    let mut on = (rs.iter().map(|&r| target(r))).filter(|&t| !s.world.power_silenced(s.party, t));
    let Some(first) = on.next() else {
        return false;
    };
    if !clicks.give(s.now, use_power(power, first)) {
        return false;
    }
    for t in on {
        clicks.push(s.now, use_power(power, t));
    }
    true
}

/// Where the army is needed at once, if it is: the buildings it defends,
/// an ally that called for help, or home from a lost fight.
fn needed_at(army: &Errand) -> Option<Vec2> {
    match army.goal {
        Goal::Defend(at) | Goal::Aid(at) | Goal::Withdraw(at) => Some(at),
        _ => None,
    }
}

/// Its regiments out with the army.
fn out<'a>(look: &'a Look, army: &'a Errand) -> impl Iterator<Item = &'a Seen> {
    (look.army.iter().copied()).filter(|r| army.out.contains(&r.handle))
}

/// Those out with the army whom a step to the building `there` saves a long
/// walk to `at`.
fn far_off<'a>(look: &'a Look, army: &'a Errand, at: Vec2, there: Vec2) -> Vec<&'a Seen> {
    let from = match army.goal {
        Goal::Withdraw(_) => SHIFT_BEATEN,
        _ => SHIFT_FROM,
    };
    out(look, army)
        .filter(|r| !r.broken() && r.pos.distance(at) > there.distance(at) + from)
        .collect()
}

/// Step those far from where they are needed to its building nearest there.
fn shift(s: &Sense, clicks: &mut Clicks, look: &Look, army: &Errand, power: usize) -> bool {
    let PowerEffect::Shift { to } = s.world.powers()[power].effect else {
        return false;
    };
    let Some(at) = needed_at(army) else {
        return false;
    };
    let Some((there, building)) = (look.mine.iter())
        .filter(|m| m.finished() && m.view.building == to)
        .map(|m| (m.at(), m.view.handle))
        .min_by(|a, b| a.0.distance(at).total_cmp(&b.0.distance(at)))
    else {
        return false;
    };
    let mut far = far_off(look, army, at, there);
    if far.len() < FEWEST {
        return false;
    }
    far.sort_by(|a, b| {
        (s.kit.supply_of([*b]).total_cmp(&s.kit.supply_of([*a])))
            .then(a.handle.index.cmp(&b.handle.index))
    });
    let far: Vec<RegimentHandle> = far.iter().take(SHIFT_MOST).map(|r| r.handle).collect();
    give_to_all(s, clicks, power, &far, |regiment| PowerTarget::Shift {
        regiment,
        to: building,
    })
}

/// Where the banner covers most of its shaken regiments in melee.
fn banner(look: &Look, effect: PowerEffect) -> Option<Vec2> {
    let PowerEffect::Steadfast { tiles } = effect else {
        return None;
    };
    let reach = f32::from(tiles);
    let fighting: Vec<&&Seen> = look.army.iter().filter(|r| r.engaged).collect();
    let shaken = |r: &Seen| r.shaken() || r.morale_points < SHAKEN;
    (fighting.iter())
        .map(|r| {
            let near = fighting.iter().filter(|f| f.pos.distance(r.pos) <= reach);
            (near.clone().filter(|f| shaken(f)).count(), near.count(), r)
        })
        .filter(|&(shaken, all, _)| shaken >= SHAKEN_FEWEST && all >= FEWEST)
        .max_by_key(|&(shaken, all, r)| (shaken, all, std::cmp::Reverse(r.handle.index)))
        .map(|(_, _, r)| r.pos)
}

/// The regiments to force-march, if the army is on the last stretch to
/// what it attacks or hurrying to where it is needed.
fn hurrying(look: &Look, army: &Errand) -> Option<Vec<RegimentHandle>> {
    let (at, longest) = match (needed_at(army), army.goal) {
        (Some(at), _) => (at, f32::MAX),
        (None, Goal::Attack(at) | Goal::Heart(at)) => (at, MARCH_TO),
        _ => return None,
    };
    let going: Vec<&Seen> = out(look, army).filter(|r| r.moving && !r.engaged).collect();
    if going.len() < FEWEST {
        return None;
    }
    let off = crate::captain::helpers::centroid(&going).distance(at);
    (MARCH_FROM..=longest)
        .contains(&off)
        .then(|| going.iter().map(|r| r.handle).collect())
}

/// Its regiment in the fight with the most to hurry: in melee, or a
/// shooter with an enemy in range.
fn strongest(s: &Sense, look: &Look) -> Option<RegimentHandle> {
    let foes: Vec<Vec2> = spymaster::enemy_army(s).map(|r| r.pos).collect();
    (look.army.iter())
        .filter(|r| {
            let range = s.view.unit(r).range;
            r.engaged || range > 0.0 && foes.iter().any(|f| f.distance(r.pos) <= range)
        })
        .max_by(|a, b| {
            let worth = |r: &Seen| s.kit.supply_of([r]) * r.strength();
            (worth(a).total_cmp(&worth(b))).then(b.handle.index.cmp(&a.handle.index))
        })
        .map(|r| r.handle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(army: &[Seen]) -> Look<'_> {
        Look {
            mine: Vec::new(),
            workers: Vec::new(),
            army: army.iter().collect(),
            caravans: Vec::new(),
            at_node: Vec::new(),
            served: Vec::new(),
            tier: 1,
        }
    }

    fn errand(goal: Goal, out: &[RegimentHandle]) -> Errand<'_> {
        Errand {
            goal,
            battle: None,
            out,
        }
    }

    /// A row of four `off` tiles from where they go, the last of them not
    /// out with the army.
    fn row(off: f32) -> (Vec<Seen>, Vec<RegimentHandle>) {
        let army: Vec<Seen> = (0..4u8)
            .map(|i| Seen {
                moving: true,
                ..Seen::stub(u32::from(i), off, 0.0)
            })
            .collect();
        let out = army[..3].iter().map(|r| r.handle).collect();
        (army, out)
    }

    #[test]
    fn those_far_off_are_stepped_home_a_beaten_one_from_nearer() {
        let (army, out) = row(30.0);
        let far = |goal, there: f32| {
            far_off(
                &look(&army),
                &errand(goal, &out),
                Vec2::ZERO,
                Vec2::new(there, 0.0),
            )
            .len()
        };
        assert_eq!(far(Goal::Withdraw(Vec2::ZERO), 5.0), 3);
        assert_eq!(far(Goal::Defend(Vec2::ZERO), 5.0), 0);
        // The building is hardly nearer than they are.
        assert_eq!(far(Goal::Withdraw(Vec2::ZERO), 15.0), 0);
    }

    #[test]
    fn an_army_marches_hard_on_the_last_stretch_and_all_the_way_home() {
        let going = |off, goal| {
            let (army, out) = row(off);
            hurrying(&look(&army), &errand(goal, &out)).map(|rs| rs.len())
        };
        let at = Vec2::ZERO;
        assert_eq!(going(MARCH_TO - 1.0, Goal::Attack(at)), Some(3));
        assert_eq!(going(MARCH_TO + 1.0, Goal::Attack(at)), None);
        assert_eq!(going(MARCH_FROM - 1.0, Goal::Attack(at)), None);
        assert_eq!(going(MARCH_TO + 90.0, Goal::Defend(at)), Some(3));
        assert_eq!(going(40.0, Goal::Gather), None);
        // Two are too few to be worth it.
        let (army, out) = row(40.0);
        let two = errand(Goal::Attack(at), &out[..2]);
        assert_eq!(hurrying(&look(&army), &two), None);
    }
}
