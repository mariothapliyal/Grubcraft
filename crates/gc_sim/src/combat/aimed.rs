//! Blows a player aims by hand with a steered hero (see [`crate::steering`]).

use gc_fixed::{Angle, Fx, Pcg32};

use crate::combat::block::{Block, Side};
use crate::combat::duel::step_up;
use crate::combat::melee::{carry, disorder_percent, heart_percent, hit_percent, roll, struck_on};
use crate::combat::round::man_pos;
use crate::combat::{BATTLE_PACE_PERCENT, Blow, CHARGE_TICKS, Combat, LET_GO, Outcome, REACH};
use crate::nav::Nav;
use crate::regiments::{RegimentHandle, Regiments};
use crate::steering::{Power, Steering};
use crate::terrain::Terrain;
use crate::vision::{OFF_GUARD_DAMAGE_PERCENT, Vision};
use crate::{Stances, UnitStats, formation, steering, tricks, veterancy};

impl Combat {
    /// The aimed blows of the last tick that struck nobody: (striker,
    /// aim), for [`super::Event::Whiff`].
    pub(crate) fn whiffs(&self) -> &[(RegimentHandle, Angle)] {
        &self.whiffs
    }

    /// The blows the steered heroes wound up that land now, in slot order
    /// (see [`crate::steering`]).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn aimed_blows(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
        terrain: &Terrain,
        vision: &Vision,
        nav: &Nav,
        steering: &mut Steering,
        tick: u32,
        rng: &mut Pcg32,
    ) {
        // Each resolved blow is spent, so the next due one is next.
        while let Some((i, p)) = steering.next_due(regs, tick) {
            let crouch = steering.crouching(regs, i, tick);
            let hit = if !regs.alive[i]
                || regs.models[i] == 0
                || regs.cannot_act(i)
                || regs.breaking_out(i)
            {
                false
            } else if units[regs.unit[i] as usize].range.raw() > 0
                && !Self::in_contact(regs, units, stances, i)
            {
                // An aimed shot is from standing or crouching only: a hero
                // that has begun to walk, sprint or dodge loses the wound-up
                // shot (Mario, 2026-11-29: no shooting on the move).
                if steering.walking(regs, i, tick) {
                    self.whiff(regs, i, p.aim);
                    false
                } else {
                    self.aimed_volley(regs, units, stances, terrain, vision, i, p, crouch, tick)
                }
            } else if steering.guarding(regs, i, tick) {
                // Guard up: no blow, whatever was wound up before it.
                false
            } else {
                let found = Self::soldier_under(regs, units, stances, i, p.aim);
                match found {
                    Some((j, slot)) => self.aimed_blow(
                        regs, units, terrain, vision, nav, steering, tick, rng, i, j, slot, p.power,
                    ),
                    None => {
                        self.whiff(regs, i, p.aim);
                        false
                    }
                }
            };
            steering.spent(regs, i, tick, hit);
        }
    }

    pub(super) fn whiff(&mut self, regs: &Regiments, i: usize, aim: Angle) {
        if self.tell {
            self.whiffs.push((regs.handle(i), aim));
        }
    }

    /// The enemy soldier hero slot `i`'s blow at `aim` finds: of the
    /// regiments in contact with it, the soldier whose place is nearest
    /// the aim line, within the hero's radius plus [`REACH`] plus half a
    /// tile ([`Fx::HALF`]) of its middle and 40 degrees of the aim. Ties go to the lower regiment slot, then soldier.
    pub(crate) fn soldier_under(
        regs: &Regiments,
        units: &[UnitStats],
        stances: &Stances,
        i: usize,
        aim: Angle,
    ) -> Option<(usize, u16)> {
        let me = Block::of(regs, units, i);
        let limit = (me.radius() + REACH + Fx::HALF).raw() as u64;
        let way = aim.to_vec();
        let mut best: Option<(u64, usize, u16)> = None;
        for j in 0..regs.alive.len() {
            if j == i
                || !regs.alive[j]
                || regs.models[j] == 0
                || !regs.fights(stances, i, j)
                || !regs.meet(i, j)
            {
                continue;
            }
            let them = Block::of(regs, units, j);
            let held = regs.foe(i) == Some(j) && me.touches(&them, LET_GO);
            if !held && !me.touches(&them, REACH) {
                continue;
            }
            for k in 0..regs.models[j] {
                let d = man_pos(regs, units, j, k) - me.centre;
                if d.length_sq_raw() > limit * limit {
                    continue;
                }
                let (dx, dy) = (i64::from(d.x.raw()), i64::from(d.y.raw()));
                let (wx, wy) = (i64::from(way.x.raw()), i64::from(way.y.raw()));
                let along = dx * wx + dy * wy;
                let across = (dx * wy - dy * wx).abs();
                // Within 40 degrees of the aim (tan 40 is 0.8391).
                if along <= 0 || across * 10_000 > along * 8_391 {
                    continue;
                }
                let key = (across as u64, j, k);
                if best.is_none_or(|b| key < b) {
                    best = Some(key);
                }
            }
        }
        best.map(|(_, j, k)| (j, k))
    }

    /// Hero slot `i`'s blow lands on soldier `slot` of regiment `j`: the
    /// regular melee blow's chance and damage (hit, the side struck, the
    /// level and rank bonuses, a hero's exposure, a winded swing), times
    /// the power, rolled on the combat stream. Whether it wounded.
    #[allow(clippy::too_many_arguments)]
    fn aimed_blow(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        terrain: &Terrain,
        vision: &Vision,
        nav: &Nav,
        steering: &mut Steering,
        tick: u32,
        rng: &mut Pcg32,
        i: usize,
        j: usize,
        slot: u16,
        power: Power,
    ) -> bool {
        let attacker = &units[regs.unit[i] as usize];
        let defender = &units[regs.unit[j] as usize];
        let (me, them) = (Block::of(regs, units, i), Block::of(regs, units, j));
        let side = them.side_facing(me.centre);
        let defence =
            defender.melee_defence_in(regs.formation[j], side == Side::Front, regs.still(j))
                + regs.defence_shift(j, defender);
        let attack = i32::from(attacker.melee_attack) + regs.attack_bonus(i);
        let hit = hit_percent(attack, defence) as u32;
        let charge = 100
            + u128::from(regs.charge_bonus[i]) * u128::from(regs.charge[i])
                / u128::from(CHARGE_TICKS);
        let heart = u128::from(heart_percent(regs.morale_state[i]));
        let mut room = u128::from(attacker.weapon_room_percent(regs.formation[i]));
        if regs.stride[i].winded() {
            room = room * u128::from(crate::regiments::WINDED_BLOW_PERCENT) / 100;
        }
        let mut ground = terrain.melee_percent(regs.position[i], regs.position[j]);
        if side == Side::Front && terrain.sheltered(regs.owner[j], regs.position[j]) {
            ground = ground * crate::fieldworks::COVER_MELEE_PERCENT / 100;
        }
        let (shaken, exposed) = (
            100 - disorder_percent(regs.disorder[i]),
            100 + disorder_percent(regs.disorder[j]),
        );
        let mut landed = (u128::from(attacker.melee_damage)
            * u128::from(tricks::side_percent(defender, regs.lore_of(j), side))
            * charge
            * heart
            * room
            * 256
            / (100 * 100 * 100 * 100)) as u64
            * ground
            / 100
            * shaken
            / 100
            * exposed
            / 100;
        if vision.off_guard(i) {
            landed = landed * OFF_GUARD_DAMAGE_PERCENT / 100;
        }
        if regs.led[i] && attacker.morale == 0 {
            landed = landed * crate::generals::DRIVEN_PERCENT / 100;
        }
        landed = landed * BATTLE_PACE_PERCENT / 100;
        landed = landed * veterancy::damage_percent(regs, i) / 100;
        landed = landed * regs.lore_of(j).taken() / 100;
        if regs.hero_level[j] > 0 {
            landed = landed * crate::heroes::HERO_EXPOSED_PERCENT / 100;
        }
        let heavy = power == Power::Heavy;
        if heavy {
            landed = landed * steering::HEAVY_PERCENT / 100;
        }
        // A raised guard, worn by the damage it turned (after the heavy
        // blow's extra: docs/46 6.4).
        if regs.hero_level[j] > 0 && steering.blocks(regs, j, tick, regs.position[i]) {
            let blocked = landed - landed * steering::GUARD_MELEE_PERCENT / 100;
            landed -= blocked;
            steering.wear(regs, j, tick, blocked * u64::from(hit) / 100);
        }
        struck_on(regs, j, side);
        let ranks_before = formation::ranks(regs.files[j], regs.models[j]);
        let outcome = if rng.below(100) >= hit {
            Outcome::Parried
        } else {
            let damage = carry(regs, j, roll(landed, rng));
            match regs.wound(j, slot, damage.min(u64::from(u16::MAX)) as u16) {
                0 if damage == 0 => Outcome::Parried,
                0 => Outcome::Wounded,
                men => {
                    veterancy::credit(regs, units, i, regs.unit[j], men, false);
                    // A hero's kills strike fear into the ranks it cuts,
                    // a heavy blow's twice over.
                    let shock = crate::heroes::HERO_SHOCK * if heavy { 2 } else { 1 };
                    crate::morale::shake(
                        regs,
                        j,
                        shock.saturating_mul(men as i16),
                        crate::morale::WHY_HERO,
                    );
                    Outcome::Killed { men: men as u8 }
                }
            }
        };
        step_up(regs, units, nav, j, ranks_before);
        if self.tell {
            self.blows.offer(Blow {
                striker: regs.handle(i),
                striker_slot: 0,
                target: regs.handle(j),
                target_slot: slot as u8,
                outcome,
            });
        }
        outcome != Outcome::Parried
    }
}
