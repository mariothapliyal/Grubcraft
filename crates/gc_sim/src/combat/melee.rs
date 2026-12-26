//! Blows struck and volleys landed once everyone has moved, and what a hit
//! does.

use gc_fixed::{Angle, Fx, FxVec2, Pcg32};

use crate::combat::block::{Block, Side};
use crate::combat::duel::{Fight, crowded_out, duel, step_up, strikers};
use crate::combat::round::men_under;
use crate::combat::volleys::{Shot, TowerHit, shot_damage};
use crate::combat::{
    BATTLE_PACE_PERCENT, CHARGE_TICKS, Combat, DISORDER_PERCENT, DISORDER_TICKS, LET_GO,
    MAX_VOLLEYS, REACH, SHOT_MOST, STRIKE_INTERVAL, VOLLEY_PACE_PERCENT, Whose, placement,
};
use crate::events::{Event, Shooter, VolleyId};
use crate::morale::{MoraleState, SHOCK_FLANK, SHOCK_REAR, WAVERING_DAMAGE_PERCENT};
use crate::nav::Nav;
use crate::regiments::{RegimentHandle, Regiments, Strike};
use crate::steering::Steering;
use crate::structures::TowerShot;
use crate::terrain::Terrain;
use crate::towers::{
    BLAST_DENSITY_MAX, BLAST_SPLASH, BOLT_BIG_PERCENT, MAX_SPLASHED, SPLASH_PERCENT, big_to_bolt,
};
use crate::vision::{OFF_GUARD_DAMAGE_PERCENT, Vision};
use crate::{PlayerId, Stances, UnitStats, formation, steering, tricks, veterancy};

/// Ground covered per soldier in a "normal" block (0.8 × 0.8 tiles); denser
/// blocks take more arrow hits, looser ones fewer.
const REFERENCE_AREA_PER_SOLDIER: i64 = (Fx::ONE.raw() as i64 * 64) / 100;

/// A regiment losing the exchange by up to this share of the blows
/// traded, in percent (weighted by mass), holds its ground; losing by
/// [`DRIVEN_AT`] or more it gives ground at full pace.
const HOLDS_WITHIN: i64 = 20;

const DRIVEN_AT: i64 = 60;

/// How fast regiment `i` should be driven back, in percent of
/// [`super::GIVE_GROUND`], by the exchange so far: nothing while it holds its own
/// (or until both sides have struck, when nobody knows who is winning), all
/// of it once it is losing badly.
fn driven(regs: &Regiments, i: usize) -> u8 {
    let (dealt, taken) = (i64::from(regs.pressing[i]), i64::from(regs.pressed[i]));
    if regs.engaged[i].is_none() || dealt == 0 || taken == 0 {
        return 0;
    }
    let losing_by = 100 * (taken - dealt) / (taken + dealt);
    ((losing_by - HOLDS_WITHIN) * 100 / (DRIVEN_AT - HOLDS_WITHIN)).clamp(0, 100) as u8
}

/// What a volley that comes down is, for the damage it does.
pub(super) struct Fall {
    pub(super) owner: PlayerId,
    pub(super) from: FxVec2,
    pub(super) aim: FxVec2,
    pub(super) shots: u16,
    pub(super) damage: u32,
    pub(super) accuracy: u8,
    /// A tower's shots are aimed one by one.
    pub(super) tower: bool,
    pub(super) kind: TowerShot,
    /// See [`Shot::tricks`].
    pub(super) tricks: u64,
}

/// `accuracy` with a steady aim's ten more points (to at most 95), if
/// `steady`.
pub(super) fn steadied(accuracy: u8, steady: bool) -> u8 {
    if !steady {
        return accuracy;
    }
    let more = (u32::from(accuracy) + steering::STEADY_ACCURACY).min(steering::MAX_ACCURACY);
    u32::from(accuracy).max(more) as u8
}

/// How much worse, in percent, a regiment this far out of order fights:
/// [`DISORDER_PERCENT`] at full disorder, fading as it re-forms.
pub(super) fn disorder_percent(disorder: u8) -> u64 {
    // A longer disorder (a fast charge stopped on braced points) lasts
    // longer, not harder.
    DISORDER_PERCENT * u64::from(disorder.min(DISORDER_TICKS)) / u64::from(DISORDER_TICKS)
}

/// Percent chance a melee blow with `attack` lands on a soldier with
/// `defence` (docs/05-combat.md).
pub fn hit_percent(attack: i32, defence: i32) -> i32 {
    (50 + attack - defence).clamp(10, 90)
}

/// Percent of its usual damage a regiment deals in this state of mind.
pub fn heart_percent(state: MoraleState) -> u64 {
    match state {
        MoraleState::Wavering => WAVERING_DAMAGE_PERCENT,
        _ => 100,
    }
}

/// The damage `fall` does to regiment `j` (its block `block`), in 1/256
/// hit points before the roll, and the side it comes from. A regiment's
/// volley falls on the block, so a packed one takes more; a tower's
/// arrows and bolts are aimed one by one, and its blasts fall on packed
/// blocks harder still. Arrows from the front mostly glance off a shield
/// wall; a bolt or blast doesn't. Trees catch some of whatever is loosed
/// into or out of a wood. A bolt hits big soldiers harder and goes no
/// deeper than a file.
pub(super) fn falls_on(
    regs: &Regiments,
    units: &[UnitStats],
    terrain: &Terrain,
    j: usize,
    block: &Block,
    fall: &Fall,
) -> (u64, Side) {
    let packed = || {
        let area = i64::from((block.half_width * block.half_depth).raw()) * 4;
        i64::from(regs.models[j]) * REFERENCE_AREA_PER_SOLDIER * 100 / area.max(1)
    };
    let density = match (fall.tower, fall.kind) {
        (true, TowerShot::Blast) => packed().clamp(25, BLAST_DENSITY_MAX) as u64,
        (true, _) => 100,
        (false, _) => packed().clamp(25, 125) as u64,
    };
    let side = block.side_facing(fall.from);
    let shields = match fall.kind {
        TowerShot::Arrows => regs.formation[j].arrow_percent(side == Side::Front),
        _ => 100,
    };
    // Judged where the shots were aimed, as the shots on screen are.
    let trees = terrain.through_trees(fall.from, fall.aim);
    let (stats, lore) = (&units[regs.unit[j] as usize], regs.lore_of(j));
    let big = big_to_bolt(stats);
    let bolt_percent = if fall.kind == TowerShot::Bolt && big {
        BOLT_BIG_PERCENT
    } else {
        100
    };
    let timber = match fall.kind {
        TowerShot::Arrows => tricks::arrow_percent(fall.tricks, stats),
        _ => 100,
    };
    let expected = u64::from(fall.shots)
        * u64::from(fall.accuracy)
        * density
        * u64::from(fall.damage)
        * tricks::side_percent(stats, lore, side)
        * lore.taken()
        / (100 * 100 * 100 * 100)
        * shields
        * trees
        / (100 * 100)
        * VOLLEY_PACE_PERCENT
        / 100
        * bolt_percent
        * timber
        / (100 * 100);
    // A bolt runs down one file and stops.
    let expected = if fall.kind == TowerShot::Bolt {
        let file = u64::from(formation::ranks(regs.files[j], regs.models[j]))
            * u64::from(stats.hp_per_model)
            * 256
            * bolt_percent
            / 100;
        expected.min(file)
    } else {
        expected
    };
    // A wall's parapet covers those on it, not those still on their
    // ladders; nor are those behind a barricade of their own side's.
    let expected = if regs.on_wall[j] && !regs.climber[j] {
        expected * u64::from(regs.wall_cover[j]) / 100
    } else if terrain.sheltered(regs.owner[j], regs.position[j]) {
        expected * crate::fieldworks::COVER_ARROW_PERCENT / 100
    } else {
        expected
    };
    (expected, side)
}

/// Apply `expected` damage (in 1/256 hit points) to regiment `j`, rolled
/// within ±25%, landing on its `side`; the soldiers lost, and the hit
/// points taken. When a rank empties the block steps forward half a rank,
/// so its front stays where it was (the rear thins; the front rank holds),
/// unless that would step it onto blocked ground.
fn deal(
    regs: &mut Regiments,
    units: &[UnitStats],
    nav: &Nav,
    j: usize,
    expected: u64,
    side: Side,
    rng: &mut Pcg32,
) -> (u16, u32) {
    struck_on(regs, j, side);
    let whole = carry(regs, j, roll(expected, rng));
    let ranks_before = formation::ranks(regs.files[j], regs.models[j]);
    let taken = regs.take_damage_hp(j, whole.min(u64::from(u32::MAX)) as u32);
    step_up(regs, units, nav, j, ranks_before);
    taken
}

/// Regiment `j` takes `hp` of a hero ability's damage (see
/// [`crate::abilities`]): back ranks first, no dice and no armour, the
/// block stepping up as a rank empties. The soldiers lost.
pub(crate) fn hurt(regs: &mut Regiments, units: &[UnitStats], nav: &Nav, j: usize, hp: u32) -> u16 {
    let ranks_before = formation::ranks(regs.files[j], regs.models[j]);
    let (lost, _) = regs.take_damage_hp(j, hp);
    step_up(regs, units, nav, j, ranks_before);
    lost
}

/// Marks regiment `j` as struck on `side`, for its next morale check.
pub(super) fn struck_on(regs: &mut Regiments, j: usize, side: Side) {
    regs.shock[j] |= match side {
        Side::Front => 0,
        Side::Flank => SHOCK_FLANK,
        Side::Rear => SHOCK_REAR,
    };
}

/// `expected` damage rolled ±25% on the combat random stream.
pub(super) fn roll(expected: u64, rng: &mut Pcg32) -> u64 {
    expected * (192 + u64::from(rng.below(129))) / 256
}

/// Adds `rolled` (1/256 hit points) to regiment `j`'s carried fraction and
/// returns the whole hit points it makes, keeping the rest.
pub(super) fn carry(regs: &mut Regiments, j: usize, rolled: u64) -> u64 {
    let total = rolled + u64::from(regs.damage_carry[j]);
    regs.damage_carry[j] = (total % 256) as u16;
    total / 256
}

impl Combat {
    /// Blows, volleys and deaths, after everyone has moved this tick.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn after_move(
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
        self.loosed.clear();
        self.whiffs.clear();
        self.landed.clear();
        self.blows.clear();
        self.tower_hits.clear();
        // A regiment's sides have room again on its turn: each of its foes
        // has one turn in between (see `strikers`).
        for i in 0..regs.alive.len() {
            if (tick + i as u32).is_multiple_of(STRIKE_INTERVAL) {
                regs.room_taken[i] = [0; 4];
            }
        }
        // Melee.
        for i in 0..regs.alive.len() {
            if !regs.alive[i] {
                continue;
            }
            regs.charge[i] = regs.charge[i].saturating_sub(1);
            regs.ploughed[i] = regs.ploughed[i].saturating_sub(1);
            // A hasted regiment reloads faster and has extra turns (see
            // [`crate::powers`]).
            regs.reload[i] = regs.reload[i].saturating_sub(regs.steps(i));
            // Each regiment strikes on its turn, once a second. Spears and
            // pikes that have just met their foe strike at once instead, and
            // then sit out their next turn, so lines that touch and part
            // again don't earn them extra blows.
            let on_turn =
                (tick + i as u32).is_multiple_of(STRIKE_INTERVAL) || regs.extra_turn(i, tick);
            let rhythm = regs.strike[i];
            if on_turn || rhythm == Strike::Early {
                regs.strike[i] = Strike::Turn;
            }
            let Some(j) = regs.foe(i) else {
                continue;
            };
            // A steered hero's blows are the ones its player aims (below).
            if steering.aims(regs, i, tick) {
                continue;
            }
            let strikes = match rhythm {
                Strike::Turn => on_turn,
                Strike::Early => true,
                Strike::Rest => false,
            };
            // A cocoon takes blows and strikes none; nor does a regiment a
            // hero's ability has stunned.
            if !strikes || regs.models[i] == 0 || regs.cannot_act(i) {
                continue;
            }
            if !on_turn {
                regs.strike[i] = Strike::Rest;
            }
            let attacker = &units[regs.unit[i] as usize];
            let defender = &units[regs.unit[j] as usize];
            let me = Block::of(regs, units, i);
            let them = Block::of(regs, units, j);
            // A parting blow lands on a foe pulling out of a lock however
            // far apart the locked lines had drifted.
            let reach = if rhythm == Strike::Early && regs.falling_back[j] > 0 {
                LET_GO
            } else {
                REACH
            };
            if !me.touches(&them, reach) {
                // Locked but drifted apart: closing up, out of reach (and
                // if that gets it nowhere, going round, see `crowded_out`).
                crowded_out(regs, nav, i, j, &me, &them);
                continue;
            }
            // At the head of a ladder the fight is head on, and only a few
            // wide (see `crate::manning`).
            let ladder = regs.climber[i] || regs.climber[j];
            let (my_side, side) = if ladder {
                (Side::Front, Side::Front)
            } else {
                (me.side_facing(them.centre), them.side_facing(me.centre))
            };
            // Over a siege tower the head is wider (see `siege_kit`).
            let head =
                ladder.then(|| crate::siege_kit::head_front(regs.towered[i] || regs.towered[j]));
            let strikers = strikers(regs, units, nav, i, j, &them, my_side, side, head);
            // Hardly anyone can reach (its foe's side is full, or only a
            // corner meets it) for a few turns: it looks for a better side
            // (see `open_side`); nobody at all, it waits.
            if strikers.whole * 4 < regs.files[i].min(regs.models[i]) {
                crowded_out(regs, nav, i, j, &me, &them);
            } else {
                regs.crowded[i] = 0;
            }
            if strikers.count == 0 {
                continue;
            }
            // Soldiers who strike, in percent of a soldier.
            let fighters = strikers.fighters_percent();
            // Not marching: a disciplined regiment holds its ground (see
            // `UnitStats::melee_defence_in`).
            let defence =
                defender.melee_defence_in(regs.formation[j], side == Side::Front, regs.still(j))
                    + regs.defence_shift(j, defender);
            // A hero's ability may inspire it (see `abilities`).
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
            // What one soldier's blow that lands does, in 1/256 hit points.
            // In u128: the extra factors would overflow u64 for big blows.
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
            // Caught off guard by an ambush.
            if vision.off_guard(i) {
                landed = landed * OFF_GUARD_DAMAGE_PERCENT / 100;
            }
            // Undead driven on by their general (see `generals`; `led` is
            // from the tick before, as generals update after combat).
            if regs.led[i] && attacker.morale == 0 {
                landed = landed * crate::generals::DRIVEN_PERCENT / 100;
            }
            // Over a siege tower climbers fight at full strength, and
            // spears have no edge on them (see `siege_kit`).
            if regs.climber[i] && !regs.towered[i] {
                landed = landed * crate::manning::LADDER_DAMAGE_PERCENT / 100;
            } else if regs.climber[j] && !regs.towered[j] && attacker.reach {
                landed = landed * crate::manning::REACH_VS_LADDER_PERCENT / 100;
            }
            // What its blows are made for (see `tricks`).
            let (hero, broken) = (regs.hero_level[i] > 0, regs.morale_state[j].broken());
            landed = landed * tricks::blow_percent(attacker, hero, defender, broken) / 100;
            landed = landed * BATTLE_PACE_PERCENT / 100;
            // Even a blow that can't wound shoves, by the weight of all the
            // blows the regiment strikes.
            let expected = landed * fighters * u64::from(hit) / (100 * 100);
            let shove = expected
                .max(1)
                .saturating_mul(attacker.mass.heft())
                .min(u64::from(u32::MAX)) as u32;
            regs.pressing[i] = regs.pressing[i].saturating_add(shove);
            regs.pressed[j] = regs.pressed[j].saturating_add(shove);
            // A veteran's blows cut deeper (see [`veterancy`]); they push
            // no harder. A ram's or siege tower's wound no one, nor in a
            // Siege a wall-breaker's (see `siege_kit`), but another siege
            // weapon: two that meet would stand locked for good.
            let mut landed = landed * veterancy::damage_percent(regs, i) / 100;
            landed = landed * regs.lore_of(j).taken() / 100;
            let for_walls = attacker.has(tricks::ENGINE) && attacker.range == Fx::ZERO;
            if !defender.has(tricks::ENGINE) && (for_walls || self.engine(regs, i).is_some()) {
                landed = 0;
            }
            // A hero stands out in the press: more blows find it than its
            // one-man frontage lets through (they push it no harder).
            if regs.hero_level[j] > 0 {
                landed = landed * crate::heroes::HERO_EXPOSED_PERCENT / 100;
                // A raised guard turns half of what comes at its front.
                if steering.blocks(regs, j, tick, regs.position[i]) {
                    let blocked = landed - landed * steering::GUARD_MELEE_PERCENT / 100;
                    landed -= blocked;
                    steering.wear(
                        regs,
                        j,
                        tick,
                        blocked * fighters * u64::from(hit) / (100 * 100),
                    );
                }
            }
            let blows = (self.tell).then_some(&mut self.blows);
            duel(
                regs,
                units,
                nav,
                Fight {
                    i,
                    j,
                    side,
                    hit,
                    landed,
                },
                &strikers,
                rng,
                blows,
            );
        }

        // The blows the heroes a player steers have wound up, in slot order,
        // after everyone's own: the one place their rolls are drawn.
        self.aimed_blows(
            regs, units, stances, terrain, vision, nav, steering, tick, rng,
        );

        // Who is winning each melee, read once a second on each regiment's
        // turn, after its blow: then both sides have struck exactly once
        // since the last reading, so the side that struck last doesn't look
        // ahead. Only the last few seconds' blows count.
        for i in 0..regs.alive.len() {
            if !regs.alive[i] || !(tick + i as u32).is_multiple_of(STRIKE_INTERVAL) {
                continue;
            }
            regs.pressing[i] -= regs.pressing[i].div_ceil(8);
            regs.pressed[i] -= regs.pressed[i].div_ceil(8);
            regs.giving[i] = driven(regs, i);
        }

        // Ranged regiments standing still loose volleys at the nearest enemy
        // in range (or the one they were told to attack).
        for i in 0..regs.alive.len() {
            if !regs.alive[i] || regs.engaged[i].is_some() || regs.reload[i] > 0 {
                continue;
            }
            let stats = &units[regs.unit[i] as usize];
            if stats.range.raw() <= 0
                || regs.target[i].is_some()
                || regs.models[i] == 0
                || regs.morale_state[i].broken()
                || regs.cannot_act(i)
                // A steered hero on the move shoots nothing of its own accord,
                // nor while it winds up the shot it aims (a heavy one waits
                // 0.6 s: the automatic volley would spend the reload first).
                || steering.walking(regs, i, tick)
                || steering.winding(regs, i)
            {
                continue;
            }
            // Up on a wall it shoots further, and along the wall's whole
            // length without turning (not from the head of a ladder).
            let mut range = stats.range;
            if stats.has(tricks::ROOT) && regs.dug_in(i) {
                range += tricks::ROOT_RANGE;
            }
            if regs.on_wall[i] && !regs.climber[i] {
                range = range * crate::manning::WALL_RANGE_PERCENT / 100;
            }
            // A siege engine shoots only at buildings (see `siege_kit`).
            if self.engine(regs, i).is_some() {
                continue;
            }
            let Some(j) = self.pick_target(regs, units, stances, terrain, vision, i, range) else {
                continue;
            };
            let to = regs.position[j] - regs.position[i];
            let want = Angle::of_vec(to);
            if !regs.on_wall[i] && i32::from(regs.facing[i].delta_to(want)).abs() > 0x2000 {
                regs.target_facing[i] = Some(want);
                continue;
            }
            let shot = Shot {
                shooter: Shooter::Regiment(regs.handle(i)),
                owner: regs.owner[i],
                from: regs.position[i],
                shots: regs.models[i],
                damage: shot_damage(regs, stats, i),
                accuracy: steadied(
                    (u64::from(stats.accuracy)
                        * heart_percent(regs.morale_state[i])
                        * regs.spores_percent(i)
                        / (100 * 100)) as u8,
                    steering.crouching(regs, i, tick),
                ),
                kind: TowerShot::Arrows,
                tricks: tricks::of_shot(stats, regs.hero_level[i] > 0),
            };
            // A Split Beam's charged volley (see `abilities`), and what its
            // shot is made for (see `tricks`).
            let beam = regs.beam_percent(i)
                * tricks::volley_percent(stats, &units[regs.unit[j] as usize])
                / 100;
            let shot = Shot {
                damage: (u64::from(shot.damage) * beam / 100).min(SHOT_MOST) as u32,
                ..shot
            };
            if !self.loose(regs, j, shot, tick) {
                continue;
            }
            regs.volleys_up[i] = regs.volleys_up[i].saturating_sub(1);
            regs.reload[i] = Self::volley_reload(regs, stats, i);
        }

        // Volleys landing this tick.
        self.sacs.clear();
        for v in 0..MAX_VOLLEYS {
            let vs = &mut self.volleys;
            if !vs.alive[v] || vs.impact[v] > tick {
                continue;
            }
            vs.alive[v] = false;
            vs.free.push(v as u32);
            let landed = |lost| Event::Landed {
                volley: VolleyId {
                    slot: v as u32,
                    launch_tick: vs.launch[v],
                },
                target: vs.target[v],
                at: vs.aim[v],
                lost,
                kind: vs.kind[v],
            };
            // A sac hatches wherever it comes down, on someone or not.
            if vs.tricks[v] & tricks::LARVA_SAC != 0 && self.sacs.len() < tricks::SACS_MOST {
                self.sacs.push((vs.owner[v], vs.aim[v]));
            }
            let Some(j) = regs.resolve(vs.target[v]) else {
                if self.tell {
                    self.landed.push(landed(0));
                }
                continue;
            };
            let block = Block::of(regs, units, j);
            // The target walked out from under the arrows.
            if (block.centre - vs.aim[v]).length() > block.radius() + Fx::ONE {
                if self.tell {
                    self.landed.push(landed(0));
                }
                continue;
            }
            let tower = vs.shooter[v].tower();
            let (owner, at) = (vs.owner[v], vs.aim[v]);
            let fall = Fall {
                owner,
                from: vs.from[v],
                aim: at,
                shots: vs.shots[v],
                damage: vs.damage[v],
                accuracy: vs.accuracy[v],
                tower: tower.is_some(),
                kind: vs.kind[v],
                tricks: vs.tricks[v],
            };
            // It falls on the men under it: those who walked out from
            // under it, or ran apart, are missed.
            let under = men_under(regs, units, j, &block, at);
            if under == 0 {
                if self.tell {
                    self.landed.push(landed(0));
                }
                continue;
            }
            let (mut expected, side) = falls_on(regs, units, terrain, j, &block, &fall);
            expected = expected * u64::from(under) / u64::from(regs.models[j].max(1));
            // A raised guard turns some of what comes at its front.
            if steering.blocks(regs, j, tick, fall.from) {
                let kept = expected * steering::GUARD_MISSILE_PERCENT / 100;
                steering.wear(regs, j, tick, expected - kept);
                expected = kept;
            }
            let victim = regs.unit[j];
            let (lost, hp) = deal(regs, units, nav, j, expected, side, rng);
            if lost > 0
                && let Some(k) = vs.shooter[v].regiment().and_then(|h| regs.resolve(h))
            {
                veterancy::credit(regs, units, k, victim, lost, true);
            }
            if self.tell {
                self.landed.push(landed(lost));
            }
            // What it leaves behind, and who else it bursts on.
            if hp > 0 {
                tricks::hit_by(regs, j, fall.tricks);
            }
            if let Some(reach) = tricks::burst_reach(fall.tricks) {
                self.burst(regs, units, stances, terrain, nav, j, (&fall, reach), rng);
            }
            let Some(t) = tower else {
                continue;
            };
            let hit = |target, (lost, hp), aimed| TowerHit {
                tower: t,
                target,
                at,
                lost,
                hp,
                aimed,
            };
            self.push_hit(hit(regs.handle(j), (lost, hp), true));
            if fall.kind != TowerShot::Blast {
                continue;
            }
            // A blast splashes the enemy regiments beside its target, the
            // nearest first.
            let reach = block.radius() + BLAST_SPLASH + self.max_radius;
            let mut beside = [(u64::MAX, 0usize, block); MAX_SPLASHED];
            let mut n = 0;
            let place = placement!(regs, stances);
            // (Volleys are a party's: garrisons, the only bands, carry no bows.)
            self.each_near(&place, block.centre, reach, Whose::Foes(owner, 0), |k| {
                // (One at a wall's foot doesn't splash those up on it.)
                if k == j || regs.models[k] == 0 || regs.on_wall[k] != regs.on_wall[j] {
                    return;
                }
                let theirs = Block::of(regs, units, k);
                if !theirs.touches(&block, BLAST_SPLASH) {
                    return;
                }
                let d = (regs.position[k] - block.centre).length_sq_raw();
                let entry = (d, k, theirs);
                if n < MAX_SPLASHED {
                    beside[n] = entry;
                    n += 1;
                } else if let Some(far) = beside.iter_mut().max_by_key(|e| (e.0, e.1))
                    && (d, k) < (far.0, far.1)
                {
                    *far = entry;
                }
            });
            for &(_, k, ref block) in &beside[..n] {
                let (expected, side) = falls_on(regs, units, terrain, k, block, &fall);
                let dealt = deal(
                    regs,
                    units,
                    nav,
                    k,
                    expected * SPLASH_PERCENT / 100,
                    side,
                    rng,
                );
                self.push_hit(hit(regs.handle(k), dealt, false));
            }
        }

        // The fallen.
        for i in 0..regs.alive.len() {
            if regs.alive[i] && regs.models[i] == 0 {
                regs.despawn(RegimentHandle {
                    index: i as u32,
                    generation: regs.generation[i],
                });
            }
        }
    }

    /// A salvo that came down on regiment `j` bursts over everyone within
    /// `burst` of where it was aimed, friend or foe, for
    /// [`tricks::SALVO_PERCENT`] of what it would do aimed at them.
    #[allow(clippy::too_many_arguments)]
    fn burst(
        &self,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
        terrain: &Terrain,
        nav: &Nav,
        j: usize,
        (fall, burst): (&Fall, Fx),
        rng: &mut Pcg32,
    ) {
        let spot = Block::square(fall.aim, Fx::ONE / 2, Fx::ONE / 2);
        let mut beside = [0usize; tricks::BURST_MOST];
        let mut n = 0;
        let owner = fall.owner;
        for whose in [Whose::Foes(owner, 0), Whose::Friends(owner)] {
            let place = placement!(regs, stances);
            let reach = burst + spot.radius() + self.max_radius;
            self.each_near(&place, fall.aim, reach, whose, |k| {
                if n < tricks::BURST_MOST
                    && k != j
                    && regs.models[k] > 0
                    && Block::of(regs, units, k).touches(&spot, burst)
                {
                    beside[n] = k;
                    n += 1;
                }
            });
        }
        for &k in &beside[..n] {
            let block = Block::of(regs, units, k);
            let (expected, side) = falls_on(regs, units, terrain, k, &block, fall);
            let expected = expected * tricks::SALVO_PERCENT / 100;
            let (_, hp) = deal(regs, units, nav, k, expected, side, rng);
            if hp > 0 {
                tricks::hit_by(regs, k, fall.tricks);
            }
        }
    }

    /// Whether hero slot `i` is in melee contact: locked with a foe, or
    /// with an enemy block touching its own (see [`crate::Command::Strike`]).
    pub(crate) fn in_contact(
        regs: &Regiments,
        units: &[UnitStats],
        stances: &Stances,
        i: usize,
    ) -> bool {
        if regs.engaged[i].is_some() {
            return true;
        }
        let me = Block::of(regs, units, i);
        (0..regs.alive.len()).any(|j| {
            j != i
                && regs.alive[j]
                && regs.models[j] > 0
                && regs.fights(stances, i, j)
                && regs.meet(i, j)
                && me.touches(&Block::of(regs, units, j), REACH)
        })
    }

    /// Whether regiment `i`, stepping to `at`, would be out of touch with
    /// its foe `j`: further than [`REACH`] from its block. (Not [`LET_GO`]:
    /// a foe that is left behind within it presses back in and closes up
    /// at its own pace, so a hero walking away would never get out of
    /// reach; the break-out is what lets it go.)
    pub(crate) fn parts_from(
        &self,
        regs: &Regiments,
        units: &[UnitStats],
        i: usize,
        j: usize,
        at: FxVec2,
    ) -> bool {
        !Block::at(regs, units, i, at).touches(&self.blocks[j], REACH)
    }
}
