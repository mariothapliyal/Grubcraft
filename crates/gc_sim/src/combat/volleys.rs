//! Arrows, bolts and shells: picking a target, loosing, and the volleys in
//! flight.

use alloc::vec::Vec;

use gc_fixed::{Fx, FxVec2};

use crate::combat::block::Block;
use crate::combat::melee::{heart_percent, steadied};
use crate::combat::{Combat, MAX_VOLLEYS, MISSILE_SPEED, SHOT_MOST, SHOT_SCALE};
use crate::events::{Event, Shooter, VolleyId};
use crate::regiments::{RegimentHandle, Regiments};
use crate::room::Room;
use crate::steering::{Aimed, Power};
use crate::structures::{StructureHandle, TowerShot};
use crate::terrain::Terrain;
use crate::vision::Vision;
use crate::{PlayerId, Stances, UnitStats, tricks, veterancy};

/// Room for the tower hits of a tick: every volley landing at once could
/// be a tower's, and blasts splash a few more (past this a splash goes
/// untold to the towers' quirks, though it still hurts).
const TOWER_HITS: usize = 2 * MAX_VOLLEYS;

#[derive(Clone)]
pub(super) struct Volleys {
    pub(super) alive: Vec<bool>,
    pub(super) owner: Vec<PlayerId>,
    pub(super) target: Vec<RegimentHandle>,
    /// Who loosed it. Which regiment only earns it its kills and is told to
    /// viewers, so it isn't hashed; a tower's volley is aimed
    /// shot by shot and earns a Tollgate its toll, so towers are hashed.
    pub(super) shooter: Vec<Shooter>,
    pub(super) from: Vec<FxVec2>,
    pub(super) aim: Vec<FxVec2>,
    pub(super) launch: Vec<u32>,
    pub(super) impact: Vec<u32>,
    pub(super) shots: Vec<u16>,
    /// In 1/256 hit points, as [`Shot::damage`].
    pub(super) damage: Vec<u32>,
    pub(super) accuracy: Vec<u8>,
    /// What a tower loosed (arrows for every regiment's volley).
    pub(super) kind: Vec<TowerShot>,
    /// What the regiment that loosed it does besides ([`UnitStats::tricks`]):
    /// a salvo bursts and acid sticks though its shooters fell meanwhile.
    pub(super) tricks: Vec<u64>,
    pub(super) free: Vec<u32>,
}

/// A tower volley that came down on a regiment this tick: what it did, for
/// the tower's quirks (see [`crate::towers`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct TowerHit {
    pub tower: StructureHandle,
    pub target: RegimentHandle,
    /// Where it was aimed.
    pub at: FxVec2,
    /// Soldiers it killed, and hit points it took.
    pub lost: u16,
    pub hp: u32,
    /// Whether this is the regiment it was loosed at, not one beside it
    /// that a blast splashed.
    pub aimed: bool,
}

/// A volley about to be loosed (see [`Combat::loose`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shot {
    pub shooter: Shooter,
    pub owner: PlayerId,
    pub from: FxVec2,
    pub shots: u16,
    /// What each shot that lands takes, in 1/[`SHOT_SCALE`] hit points: a
    /// light arrow gains from a veteran's rank as a heavy ball does.
    pub damage: u32,
    /// Percent of shots that land.
    pub accuracy: u8,
    /// What it is (arrows for any regiment's).
    pub kind: TowerShot,
    /// The shooter's [`UnitStats::tricks`] (none for a tower).
    pub tricks: u64,
}

/// One volley in flight, for presentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VolleyView {
    pub id: VolleyId,
    /// The regiment or tower that loosed it (it may have fallen since).
    pub shooter: Shooter,
    pub owner: PlayerId,
    pub from: FxVec2,
    pub aim: FxVec2,
    pub launch_tick: u32,
    pub impact_tick: u32,
    pub shots: u16,
    /// What it is: arrows, or a tower's bolt or blast.
    pub kind: TowerShot,
}

/// What each shot of regiment `i`'s next volley does (see
/// [`Shot::damage`]), for its rank and its side's weapons.
pub(super) fn shot_damage(regs: &Regiments, stats: &UnitStats, i: usize) -> u32 {
    let damage = u64::from(stats.missile_damage) * u64::from(SHOT_SCALE);
    (damage * veterancy::missile_percent(regs, i) / 100).min(SHOT_MOST) as u32
}

impl Combat {
    /// The volleys loosed in the last tick: (volley, shooter, target).
    pub(crate) fn loosed(&self) -> &[(VolleyId, Shooter, RegimentHandle)] {
        &self.loosed
    }

    /// The tower volleys that came down in the last tick, one for each
    /// regiment they fell on.
    pub(crate) fn tower_hits(&self) -> &[TowerHit] {
        &self.tower_hits
    }

    /// Tell the towers of `hit`, while there is room (always, once
    /// [`Combat::reserve_towers`] has kept it; a tick never allocates).
    pub(super) fn push_hit(&mut self, hit: TowerHit) {
        self.tower_hits.offer(hit);
    }

    /// Keep room for the tower hits a tick can have: a match with
    /// buildings calls this once, so a field battle's heap holds none.
    pub(crate) fn reserve_towers(&mut self) {
        self.tower_hits = Room::of(TOWER_HITS);
    }

    /// Loose `shot` at regiment slot `j`: it flies at [`MISSILE_SPEED`] to
    /// where the target will stand when it lands, if it keeps on as it
    /// moved this tick (archers lead a marching block). False when every
    /// volley is in flight.
    pub(crate) fn loose(&mut self, regs: &Regiments, j: usize, shot: Shot, tick: u32) -> bool {
        let Some(v) = self.volleys.free.pop() else {
            return false;
        };
        let v = v as usize;
        let now = regs.position[j];
        let ahead = ((now - shot.from).length().raw() / MISSILE_SPEED.raw()).max(1);
        let aim = now + regs.moved(j) * Fx::from_int(ahead);
        let flight = ((aim - shot.from).length().raw() / MISSILE_SPEED.raw()).max(1) as u32;
        let target = regs.handle(j);
        self.loosed.push((
            VolleyId {
                slot: v as u32,
                launch_tick: tick,
            },
            shot.shooter,
            target,
        ));
        let vs = &mut self.volleys;
        vs.alive[v] = true;
        vs.shooter[v] = shot.shooter;
        vs.owner[v] = shot.owner;
        vs.target[v] = target;
        vs.from[v] = shot.from;
        vs.aim[v] = aim;
        vs.launch[v] = tick;
        vs.impact[v] = tick + flight;
        vs.shots[v] = shot.shots;
        vs.damage[v] = shot.damage;
        vs.accuracy[v] = shot.accuracy;
        vs.kind[v] = shot.kind;
        vs.tricks[v] = shot.tricks;
        true
    }

    /// The volleys that came down in the last tick, as events.
    pub(crate) fn landed(&self) -> &[Event] {
        &self.landed
    }

    /// Volleys in flight, in pool order.
    pub fn volleys(&self) -> impl Iterator<Item = VolleyView> + '_ {
        let v = &self.volleys;
        (0..MAX_VOLLEYS)
            .filter(|&i| v.alive[i])
            .map(|i| VolleyView {
                id: VolleyId {
                    slot: i as u32,
                    launch_tick: v.launch[i],
                },
                shooter: v.shooter[i],
                owner: v.owner[i],
                from: v.from[i],
                aim: v.aim[i],
                launch_tick: v.launch[i],
                impact_tick: v.impact[i],
                shots: v.shots[i],
                kind: v.kind[i],
            })
    }

    /// The damage a shot of the newest volley in the air carries, for tests.
    #[cfg(test)]
    pub(crate) fn newest_volley_damage(&self) -> Option<u32> {
        let v = &self.volleys;
        (0..v.alive.len())
            .filter(|&k| v.alive[k])
            .max_by_key(|&k| v.launch[k])
            .map(|k| v.damage[k])
    }

    /// Ticks until regiment `i` looses its next volley: its unit's reload,
    /// quicker through a Castle Wall's loopholes and for the inspired.
    pub(super) fn volley_reload(regs: &Regiments, stats: &UnitStats, i: usize) -> u16 {
        let reload = if regs.loophole[i] {
            // Shooting through a Castle Wall's loopholes.
            let percent = 100 + crate::twists::LOOPHOLE_PERCENT;
            (u32::from(stats.reload_ticks) * 100 / u32::from(percent)) as u16
        } else {
            stats.reload_ticks
        };
        let reload = regs.lore_of(i).reload(reload);
        regs.inspired_reload(i, reload).max(1)
    }

    /// A ranged hero's `Strike` out of melee: one volley at the visible
    /// enemy regiment under the aim in range (the one nearest along it),
    /// as its automatic volley is loosed, a heavy or crouched one truer.
    /// Whether it was loosed.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn aimed_volley(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
        terrain: &Terrain,
        vision: &Vision,
        i: usize,
        p: Aimed,
        crouch: bool,
        tick: u32,
    ) -> bool {
        let stats = &units[regs.unit[i] as usize];
        if regs.reload[i] > 0 {
            self.whiff(regs, i, p.aim);
            return false;
        }
        let (me, owner) = (regs.position[i], regs.owner[i]);
        let way = p.aim.to_vec();
        let (wx, wy) = (i64::from(way.x.raw()), i64::from(way.y.raw()));
        let mut best: Option<(i64, usize)> = None;
        for j in 0..regs.alive.len() {
            if j == i
                || !regs.alive[j]
                || regs.models[j] == 0
                || !regs.fights(stances, i, j)
                || !vision.sees(owner, j, regs.owner[j])
                || vision.holds_fire(regs.owner[j], i, owner)
                || !terrain.in_range(vision.reach_at(stats.range, j), me, regs.position[j])
            {
                continue;
            }
            let d = regs.position[j] - me;
            let (dx, dy) = (i64::from(d.x.raw()), i64::from(d.y.raw()));
            let along = (dx * wx + dy * wy) >> 16;
            let across = ((dx * wy - dy * wx) >> 16).abs();
            let radius = i64::from(Block::of(regs, units, j).radius().raw());
            if along > 0 && across <= radius && best.is_none_or(|b| (along, j) < b) {
                best = Some((along, j));
            }
        }
        let Some((_, j)) = best else {
            self.whiff(regs, i, p.aim);
            return false;
        };
        let base = (u64::from(stats.accuracy)
            * heart_percent(regs.morale_state[i])
            * regs.spores_percent(i)
            / (100 * 100)) as u8;
        let accuracy = if p.power == Power::Heavy {
            steadied(base, true)
        } else {
            steadied(base, crouch)
        };
        // A Split Beam's charged volley (see `abilities`), as the automatic
        // one's.
        let damage = u64::from(shot_damage(regs, stats, i)) * regs.beam_percent(i) / 100;
        let shot = Shot {
            shooter: Shooter::Regiment(regs.handle(i)),
            owner,
            from: me,
            shots: regs.models[i],
            damage: damage.min(SHOT_MOST) as u32,
            accuracy,
            kind: TowerShot::Arrows,
            tricks: tricks::of_shot(stats, regs.hero_level[i] > 0),
        };
        if !self.loose(regs, j, shot, tick) {
            return false;
        }
        regs.volleys_up[i] = regs.volleys_up[i].saturating_sub(1);
        regs.reload[i] = Self::volley_reload(regs, stats, i);
        true
    }

    /// The enemy a ranged regiment shoots: the one it was told to attack if
    /// in range, else the nearest in range (a creep only once it fights).
    /// Only enemies its side can see;
    /// and while hidden from an enemy, it holds its fire at that enemy
    /// unless ordered to shoot it (docs/20-ambushes.md).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pick_target(
        &self,
        regs: &Regiments,
        units: &[UnitStats],
        stances: &Stances,
        terrain: &Terrain,
        vision: &Vision,
        i: usize,
        range: Fx,
    ) -> Option<usize> {
        let me = regs.position[i];
        let owner = regs.owner[i];
        // Further at a target in torchlight (see [`Vision::reach_at`]).
        let range_at = |j: usize| vision.reach_at(range, j);
        // Rockets can't be laid on what is close (see `tricks`).
        let salvo = units[regs.unit[i] as usize].has(tricks::SALVO);
        let too_close =
            |j: usize| salvo && Block::of(regs, units, j).distance_to(me) < tricks::SALVO_NEAREST;
        if let Some(j) = regs.attack_target[i].and_then(|t| regs.resolve(t))
            && !too_close(j)
            && (regs.position[j] - me).length() <= terrain.range(range_at(j), me, regs.position[j])
            && vision.sees(owner, j, regs.owner[j])
        {
            return Some(j);
        }
        // The nearest; but for rockets, which burst on friends too, first the
        // nearest nobody is locked with.
        let mut best: Option<(bool, u64, usize)> = None;
        // Look as far as high ground could carry, then check each.
        let reach = terrain.reach(vision.reach_any(range));
        self.near_enemies(me, reach, owner, |j| {
            if !regs.alive[j]
                || !regs.fights(stances, i, j)
                || !vision.sees(owner, j, regs.owner[j])
                // A hidden archer holds its fire at enemies who can't see it
                // for cover (being out of their sight in fog of war is not
                // hiding).
                || vision.holds_fire(regs.owner[j], i, owner)
                // The world's parties (creeps) are left be until they fight
                // or are ordered on: an army passing a sleeping camp
                // doesn't shoot it awake.
                || (stances.is_world(regs.owner[j])
                    && regs.engaged[j].is_none()
                    && regs.attack_target[j].is_none())
                || too_close(j)
            {
                return;
            }
            let d = (regs.position[j] - me).length_sq_raw();
            let key = (salvo && regs.engaged[j].is_some(), d, j);
            if terrain.in_range(range_at(j), me, regs.position[j]) && best.is_none_or(|b| key < b) {
                best = Some(key);
            }
        });
        best.map(|(.., j)| j)
    }
}
