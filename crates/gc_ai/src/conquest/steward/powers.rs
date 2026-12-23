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
//! the price of the dearest of the others is put by.

use gc_sim::structures::HONOR;
use gc_sim::{Command, Meter, PowerEffect, PowerTarget, RegimentHandle};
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

impl Steward {
    /// Use one of its faction's powers, if one is worth it now.
    pub(super) fn powers(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look, army: &Errand) {
        if s.plan.powers == Powers::Never {
            return;
        }
        let powers = s.world.powers();
        let mine = |p: usize| matches!(powers[p].meter, Meter::Honor | Meter::Resonance);
        if !(0..powers.len()).any(|p| mine(p) && ready(s, p)) {
            return;
        }
        let find = |want: fn(&PowerEffect) -> bool| {
            (0..powers.len()).find(|&p| mine(p) && want(&powers[p].effect) && ready(s, p))
        };
        let cast = |clicks: &mut Clicks, power: usize, target: PowerTarget| {
            clicks.give(s.now, use_power(power, target))
        };
        let in_battle = army.battle.is_some();
        if s.plan.powers == Powers::All {
            if let Some(p) = find(|e| matches!(e, PowerEffect::Shift { .. }))
                && shift(s, clicks, look, army, p)
            {
                return;
            }
            if let (Some(p), Some(_)) = (
                find(|e| matches!(e, PowerEffect::Steadfast { .. })),
                army.battle,
            ) && let Some(at) = banner(look, powers[p].effect)
                && cast(clicks, p, PowerTarget::Point(to_fx_vec(at)))
            {
                return;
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
                return;
            }
        }
        let Some(bank) = s.world.bank(s.party) else {
            return;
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
            return;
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
                return;
            }
        }
        if let Some(p) = find(|e| matches!(e, PowerEffect::Grant { .. }))
            && !in_battle
            && spare(p)
        {
            cast(clicks, p, PowerTarget::Caster);
        }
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

/// `power` on each of `rs`, given in one click: the first pays for all.
fn give_to_all(
    s: &Sense,
    clicks: &mut Clicks,
    power: usize,
    rs: &[RegimentHandle],
    target: impl Fn(RegimentHandle) -> PowerTarget,
) -> bool {
    let Some((&first, rest)) = rs.split_first() else {
        return false;
    };
    if !clicks.give(s.now, use_power(power, target(first))) {
        return false;
    }
    for &r in rest {
        clicks.push(s.now, use_power(power, target(r)));
    }
    true
}

/// Where the army is needed at once, if it is: the buildings it defends,
/// or home from a lost fight.
fn needed_at(army: &Errand) -> Option<Vec2> {
    match army.goal {
        Goal::Defend(at) | Goal::Withdraw(at) => Some(at),
        _ => None,
    }
}

/// Its regiments out with the army.
fn out<'a>(look: &'a Look, army: &'a Errand) -> impl Iterator<Item = &'a Seen> {
    (look.army.iter().copied()).filter(|r| army.out.contains(&r.handle))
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
    let from = match army.goal {
        Goal::Withdraw(_) => SHIFT_BEATEN,
        _ => SHIFT_FROM,
    };
    // Only one that saves the walk: the building is nearer where they are
    // needed than they are.
    let mut far: Vec<&Seen> = out(look, army)
        .filter(|r| !r.broken() && r.pos.distance(at) > there.distance(at) + from)
        .collect();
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
