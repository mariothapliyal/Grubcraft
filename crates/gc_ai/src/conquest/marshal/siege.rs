//! Sieges: the ring round a fortress, the engines and where they stand, the
//! ramp, the storm, and the defenders riding out.

use gc_sim::siege_kit::Engine;
use gc_sim::structures::{Role, StructureHandle};
use gc_sim::{RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use crate::conquest::marshal::aims::capped;
use crate::conquest::marshal::heart::rival_taking;
use crate::conquest::marshal::threat::{centroid, is_foe, march_at, no_nearer_since};
use crate::conquest::marshal::wall_men::enemy_walls_held;
use crate::conquest::marshal::{
    CLIMB_GRACE, CLIMBERS_SHARE, ENGAGE, FIRST_WAVE, HEART_SCREEN, MAN_EARLY, Marshal, ODDS_NEEDED,
    PRESSING, PUSH_ODDS, WALL_GRACE, ally_fighter, ground,
};
use crate::conquest::moats::Way;
use crate::conquest::spymaster::{Sighted, WORKS_REACH, fights, friendly, unit_of};
use crate::conquest::steward::siegework;
use crate::conquest::storm::Storm;
use crate::conquest::{Sense, spymaster, walls};
use crate::orders::{Act, Want, siege_group};
use crate::perception::{Class, Seen, v2};

/// The share of its supply cap a besieger storms held ground with, and the
/// most minutes it gathers for that.
const STORM_SHARE: f32 = 0.6;

const STORM_PATIENCE: f32 = 3.0;

/// The most sent up by a gate to open it from inside, and how long they may
/// take over it, seconds.
const CLIMBERS_MOST: usize = 3;

/// How far from a docked siege tower foot are sent over it, in tiles.
const FOLLOW_REACH: f32 = 30.0;

/// How far a siege engine marching on a fortification may get ahead of the
/// nearest of its army's other regiments, in tiles: it keeps behind their
/// front (an engine hurts no regiment, so alone it is easy prey).
const ESCORT_LEAD: f32 = 6.0;

/// Within this many tiles of its fortification (or its range, if longer)
/// an engine goes on to it whether its army is near or not.
const ESCORT_FREE: f32 = 20.0;

/// How near a siege engine goes to a fortification it has not seen yet,
/// tiles: inside any unit's sight.
const SIGHTING: f32 = 8.0;

/// How near the wall tile it was sent to a siege tower stands once it is
/// at it, and how far from one it could not dock at it tries the next,
/// tiles.
const AT_DOCK: f32 = 6.0;

const DOCK_APART: f32 = 3.0;

/// How long it leaves such a tile be.
const DOCK_AGAIN: u32 = 120 * TICKS_PER_SECOND;

/// A besieger sets out once this share of its army's fighters, and of each
/// ally's, stand gathered within [`GATHER_REACH`] tiles of where most of
/// them are (or are at the ground already), or after [`super::GATHER_MOST`]
/// waiting: armies that went one at a time were beaten one at a time.
const GATHERED: f32 = 0.7;

const GATHER_REACH: f32 = 30.0;

/// Fighters this near the ground, in tiles, are up at it (standing off
/// from it, or in it).
const AT_GROUND: f32 = STAND_NEAREST + 20.0;

/// A Siege's defender sallies with up to [`SALLY_RIDERS`] of its fast
/// regiments against an enemy siege engine or worker within [`SALLY_REACH`]
/// tiles of its line with no enemy fighter within [`SALLY_GUARD`] of it,
/// for [`SALLY_MOST`] at most: an engine hurts no regiment, so alone it is
/// easy prey.
const SALLY_RIDERS: usize = 2;

const SALLY_REACH: f32 = 60.0;

const SALLY_GUARD: f32 = 16.0;

const SALLY_MOST: u32 = 40 * TICKS_PER_SECOND;

/// An ally's fighters this near walled ground a besieger means to storm
/// count in the fight's odds, in tiles: standing off from it, or in it.
const ALLY_REACH: f32 = 80.0;

/// How a besieger's army goes at the ground it fights for (see
/// [`Marshal::siege_approach`]).
pub(super) enum Approach {
    Hold,
    StandOff(Vec2),
    /// `covered`: a tower stands that reaches the ground itself.
    Storm {
        covered: bool,
    },
}

/// The longest a besieger stands off from walled ground before it storms
/// the works anyway: the clock runs for the defenders.
const INVEST_MOST: u32 = 150 * TICKS_PER_SECOND;

/// How near the place it stands off at a regiment counts as come up to
/// storm with the rest, in tiles.
const MUSTERED: f32 = 24.0;

/// How near walled ground its siege kit must be for a besieger to stand
/// off and wait for it, in tiles.
const KIT_REACH: f32 = 120.0;

/// How long a storm's middle comes no nearer the ground before it knocks
/// down the works in its way.
const STORM_HELD: u32 = 20 * TICKS_PER_SECOND;

/// How near the top of a ramp site a besieger's ground must be for it to
/// hold the site's foot for a ramp, in tiles.
const RAMP_GROUND: f32 = 70.0;

/// How far beyond a tower's reach it stands off, in tiles.
const STAND_CLEAR: f32 = 6.0;

/// The nearest it stands off to the ground, in tiles: beyond where the
/// defenders standing on it would come out to fight ([`ENGAGE`]).
const STAND_NEAREST: f32 = ENGAGE + 4.0;

/// Whether `r` is by the works of the ground at `at`.
fn by_works(r: &Seen, at: Vec2) -> bool {
    r.pos.distance(at) <= WORKS_REACH
}

/// Where a besieger stands off from walled ground at `at` (see
/// [`Marshal::siege_approach`]): the nearest walkable spot on the way back
/// towards `from` that is out of every tower's reach among `works` and at
/// least [`STAND_NEAREST`] from the ground.
fn stand_off_spot(s: &Sense, works: &[Sighted], at: Vec2, from: Vec2) -> Option<Vec2> {
    let back = (from - at).normalize_or_zero();
    if back == Vec2::ZERO {
        return None;
    }
    let length = from.distance(at).max(STAND_NEAREST + 40.0);
    let clear = |p: Vec2| works.iter().all(|t| !t.reaches(p, STAND_CLEAR));
    let mut d = STAND_NEAREST;
    while d <= length {
        let p = at + back * d;
        if clear(p) && s.terrain.walkable(p) {
            return Some(s.terrain.clamp(p, 2.0));
        }
        d += 2.0;
    }
    None
}

/// Whether it takes an army home from a fight it is losing. A besieger
/// never does: its war chest makes up what it loses, the clock runs against
/// it, and its slow engines would turn for home with the army. (An attack
/// that has cost it too much gathers again at its front.)
pub(super) fn draws_off(s: &Sense) -> bool {
    s.plan.draws_off && !s.besieging()
}

/// The supply a besieger storms its next ground with, `waited` minutes
/// after it might have gone (see [`Marshal::decide`]): its level's share
/// of [`STORM_SHARE`].
pub(super) fn besieging_wave(s: &Sense, waited: f32) -> f32 {
    let gathers = waited < STORM_PATIENCE && siege_ground(s).is_some_and(|h| h.holder.is_some());
    let Some(bank) = s.world.bank(s.party).filter(|_| gathers) else {
        return FIRST_WAVE;
    };
    (STORM_SHARE * s.plan.pace.wave * bank.supply_cap as f32).max(FIRST_WAVE)
}

/// The ground its side holds in a Siege.
pub(super) fn held_ground<'a>(
    s: &'a Sense,
) -> impl Iterator<Item = &'a gc_sim::siege::Holding> + Clone {
    (s.world.holdings().iter()).filter(|h| h.kind.is_ground() && friendly(s, h.holder))
}

/// The holding a Siege's army fights for now. An attacker holding the
/// last objective stays there; else it turns back for ground of its own
/// the defenders are taking back (past the first act), the furthest in
/// first; else it goes for the first holding its side doesn't hold, act
/// by act (the last objective last), within an act open ground first and
/// then the nearest. A defender goes to take back what the
/// attackers hold, the last objective first, then the holding furthest in.
pub(super) fn siege_ground<'a>(s: &Sense<'a>) -> Option<&'a gc_sim::siege::Holding> {
    let siege = s.world.siege_view()?;
    let holdings = s.world.holdings();
    if siege.attacks(s.party) {
        (holdings.iter().find(|h| h.last && friendly(s, h.holder)))
            .or_else(|| {
                (holdings.iter())
                    .filter(|h| rival_taking(s, h) && h.act > 1)
                    .max_by_key(|h| h.act)
            })
            .or_else(|| {
                // Within an act, open ground before the defenders' own,
                // then the nearest its army: a dam deep in their lines
                // waits till the act's open ground is taken.
                let (sum, n) = (s.view.regiments.iter())
                    .filter(|r| r.owner == s.party)
                    .fold((Vec2::ZERO, 0.0), |(p, n), r| (p + r.pos, n + 1.0));
                let from = (n > 0.0).then(|| sum / n);
                let far = |h: &gc_sim::siege::Holding| from.map_or(0.0, |f| v2(h.at).distance(f));
                (holdings.iter())
                    .filter(|h| !friendly(s, h.holder))
                    .min_by(|a, b| {
                        (a.last, a.act, a.holder.is_some())
                            .cmp(&(b.last, b.act, b.holder.is_some()))
                            .then_with(|| far(a).total_cmp(&far(b)))
                    })
            })
    } else {
        // A defender holds the first act to delay, not to the death: what
        // the attackers take of it stays theirs (docs/48, "Computer
        // players"), and the army keeps to the works behind.
        let first = holdings.iter().map(|h| h.act).min().unwrap_or(0);
        (holdings.iter())
            .filter(|h| h.holder.is_some() && !h.locked && !friendly(s, h.holder))
            .filter(|h| h.act > first || h.last)
            .max_by_key(|h| (h.last, h.act))
    }
}

/// Whether a besieger's army and each ally's are gathered to set out for
/// the ground at `at` together (see [`GATHERED`]): most of each army's
/// fighters at the rally point `rally` (or up at the ground already, an
/// ally's attack to join), not strung out along the road back from
/// refilling or a lost fight, nor still off on an attack of their own.
/// Allies count once their side holds ground, and so shares a rally point
/// (see [`siege_rally`]); before that each gathers by its own home.
pub(super) fn together(s: &Sense, army: &[&Seen], at: Vec2, rally: Vec2) -> bool {
    let gathered = |rs: &[&Seen]| {
        let near = (rs.iter())
            .filter(|r| r.pos.distance(rally) <= GATHER_REACH || r.pos.distance(at) <= AT_GROUND)
            .count();
        near as f32 >= GATHERED * rs.len() as f32
    };
    let own: Vec<&Seen> = (army.iter().copied())
        .filter(|r| !siege_engine(s, r))
        .collect();
    if !gathered(&own) {
        return false;
    }
    if siege_rally(s).is_none() {
        return true;
    }
    let mut allies: Vec<&Seen> = (s.view.regiments.iter())
        .filter(|r| ally_fighter(s, r))
        .collect();
    allies.sort_by_key(|r| r.owner);
    allies.chunk_by(|a, b| a.owner == b.owner).all(gathered)
}

/// Where its own buildings going up stand (each tile of a siege ramp's).
fn going_up<'a>(s: &Sense<'a>) -> impl Iterator<Item = Vec2> + use<'a> {
    let party = s.party;
    (s.world.structures().into_iter())
        .flat_map(gc_sim::structures::Structures::iter)
        .filter(move |v| v.owner == party && !v.finished())
        .map(|v| v2(v.centre()))
}

/// Where the army gathers in a Siege (docs/48, stage 5): at the front,
/// not at home, so what it trains joins it there. An attacker gathers at
/// the holding its side holds nearest the ground it fights for next (its
/// forward camp) that is clear of the fortress's works, or at a camp on
/// the road there when that is far off (see
/// [`siegework::camp_on_the_way`]); a defender at its line, the holding of
/// the innermost acts' outermost it still holds (the first act is left to
/// delay with its forts), the one nearest the attackers. `None` before an
/// attacker holds anything, or outside a Siege.
pub(super) fn siege_rally(s: &Sense) -> Option<Vec2> {
    let siege = s.world.siege_view()?;
    let holdings = s.world.holdings();
    let held = || held_ground(s);
    let nearest = |to: Vec2| {
        move |a: &&gc_sim::siege::Holding, b: &&gc_sim::siege::Holding| {
            v2(a.at).distance(to).total_cmp(&v2(b.at).distance(to))
        }
    };
    let at = if siege.attacks(s.party) {
        let next = v2(ground(s)?.at);
        let clear = held().filter(|h| siegework::clear_of_works(s, v2(h.at)));
        let held = v2(clear
            .min_by(nearest(next))
            .or_else(|| held().min_by(nearest(next)))?
            .at);
        let camp = siegework::camp_on_the_way(s, held, next).unwrap_or(held);
        return Some(s.terrain.clamp(camp, 4.0));
    } else {
        let first = holdings.iter().map(|h| h.act).min()?;
        let foes: Vec<&Seen> = (s.view.regiments.iter()).filter(|r| is_foe(s, r)).collect();
        let toward = if foes.is_empty() {
            super::super::nearest_other_start(s, v2(holdings.first()?.at))?
        } else {
            centroid(&foes)
        };
        let inner = held().filter(|h| h.act > first);
        let line = inner.clone().map(|h| h.act).min()?;
        inner.filter(|h| h.act == line).min_by(nearest(toward))?.at
    };
    Some(s.terrain.clamp(v2(at), 4.0))
}

/// Whether `r` is a siege engine of a Siege's attacker (see
/// [`Marshal::siege_works`]): it hurts no regiment, so it keeps out of
/// battles.
pub(super) fn siege_engine(s: &Sense, r: &Seen) -> bool {
    s.kit.unit(r.unit).is_some_and(|k| k.unit.engine.is_some()) && s.besieging()
}

/// Whether `r` is a siege tower.
fn siege_tower(s: &Sense, r: &Seen) -> bool {
    (s.kit.unit(r.unit)).is_some_and(|k| k.unit.engine == Some(Engine::Tower))
}

/// For a Siege's defender who knows walls, where the attackers' fighters
/// within [`MAN_EARLY`] of a walkway of its own are, the nearest first.
pub(super) fn besiegers(s: &Sense) -> Vec<Vec2> {
    if !s.defending() || !walls::uses(s) {
        return Vec::new();
    }
    let own = walls::own(s);
    let mut near: Vec<(f32, Vec2)> = (s.view.regiments.iter())
        .filter(|r| s.view.rival(s.party, r.owner) && fights(s, r) && !r.broken())
        .filter_map(|r| {
            let d = (own.iter().filter(|p| p.walkway))
                .map(|p| p.at.distance(r.pos))
                .min_by(f32::total_cmp)?;
            (d <= MAN_EARLY).then_some((d, r.pos))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.into_iter().map(|n| n.1).collect()
}

/// For a Siege's defender who knows walls, the ground whose walls it mans
/// before it has seen anyone: that of the earliest act its side still
/// holds, among those with a walkway of its own within [`MAN_EARLY`].
pub(super) fn outer_walls(s: &Sense) -> Option<Vec2> {
    if !s.defending() || !walls::uses(s) {
        return None;
    }
    let own = walls::own(s);
    let walled = |at: Vec2| (own.iter()).any(|p| p.walkway && p.at.distance(at) <= MAN_EARLY);
    (s.world.holdings().iter())
        .filter(|h| friendly(s, h.holder) && walled(v2(h.at)))
        .min_by_key(|h| (h.last, h.act))
        .map(|h| v2(h.at))
}

impl Marshal {
    /// Where a moat with no way over it lies before `at`, a regiment fills a
    /// place in and the rest wait (see [`super::super::moats`]): whether it does.
    pub(super) fn fills_moat(&mut self, s: &Sense, going: &[&Seen], at: Vec2) -> bool {
        let way = self.moats.steer(s, going, at, &mut self.wants);
        let Way::Filling { crew, hold, ahead } = way else {
            return false;
        };
        let rest: Vec<&Seen> = (going.iter().copied())
            .filter(|r| r.handle != crew)
            .collect();
        march_at(s, &rest, hold, ahead, &mut self.wants, 3, true, PRESSING);
        true
    }

    /// One regiment's part in an attack on a walled town (see [`super::storm`]):
    /// up the wall by its gate, if there is room among the climbers, else
    /// at what it can get to.
    pub(super) fn storm(
        &mut self,
        s: &Sense,
        storm: &Storm,
        (k, r): (usize, &Seen),
        targets: &[Sighted],
        (climbers, of): (&mut usize, usize),
    ) {
        let Some(want) = storm.order(s, (k, r), targets) else {
            return;
        };
        // (Up already on its way: it keeps to it while it may.)
        let at_wall = match want.act {
            Act::Siege(t) => storm.walls.iter().any(|p| p.handle == t),
            _ => false,
        };
        if at_wall
            && *climbers + storm.up < ((of + storm.up) / CLIMBERS_SHARE).min(CLIMBERS_MOST)
            && self.may_go_up(s, r.handle)
        {
            let on_way = match self.orders.last(r.handle) {
                Some(Act::Climb(t)) => s.world.climb_check(r.handle, t).is_ok().then_some(t),
                _ => None,
            };
            if let Some(tile) = on_way.or_else(|| storm.climb(s, r)) {
                *climbers += 1;
                self.send_up(s, r.handle, tile);
                return;
            }
        }
        if let Act::Siege(_) = want.act
            && s.world.siege_target(r.handle).is_none()
        {
            self.orders.forget_landed(r.handle, s.now);
        }
        self.wants.push(want);
    }

    /// Whether regiment `h` may be sent up a wall to climb: not one given
    /// up on, nor one sent up long ago that is still not there (that one
    /// is given up on now).
    pub(super) fn may_go_up(&mut self, s: &Sense, h: RegimentHandle) -> bool {
        if self.off_walls.contains(&h) {
            return false;
        }
        // One that got up is timed afresh if sent again.
        self.climbing.retain(|c| !s.world.on_wall(c.0));
        let grace = if walls::uses(s) {
            CLIMB_GRACE
        } else {
            WALL_GRACE
        };
        let late = s.now.saturating_sub(grace * gc_sim::TICKS_PER_SECOND);
        let stuck = self
            .climbing
            .iter()
            .any(|&(c, since)| c == h && since <= late);
        if stuck {
            self.climbing.retain(|c| c.0 != h);
            self.off_walls.push(h);
        }
        !stuck
    }

    /// A Siege attacker's siege kit at work on the fortifications within
    /// [`WORKS_REACH`] of `at` (docs/48, "The siege kit"): each siege
    /// tower goes to dock at the raised wall tile nearest it (one its
    /// enemies man first) and keeps at it, and up to
    /// [`gc_sim::siege_kit::TOWER_REGIMENTS`] foot near a docked one go over it; each ram
    /// goes for the gate nearest it (else a wall, else a tower); each
    /// wall-breaker for the tower
    /// nearest it, else a wall (it stands off by itself). What of `going`
    /// is left for the rest of the army's orders: all of it outside a
    /// Siege, or for a defender.
    pub(super) fn siege_works<'a>(
        &mut self,
        s: &Sense,
        going: &[&'a Seen],
        at: Vec2,
    ) -> Vec<&'a Seen> {
        if !s.besieging() || !going.iter().any(|r| siege_engine(s, r)) {
            return going.to_vec();
        }
        // The works by the ground the army fights for, else by the first
        // walled holding its side has still to take: slow engines set off
        // for the walls while the army fights for open ground.
        // A besieger knows the fortress it marches on, fog or no fog.
        // (Never its drawn works, bridges, dams or hidden traps.)
        let (fortified, buildings): (Vec<Sighted>, Vec<Sighted>) =
            (spymaster::enemy_structures(s, false).into_iter())
                .filter(|t| {
                    matches!(
                        t.role,
                        Role::Wall
                            | Role::Defence
                            | Role::Main
                            | Role::Outpost
                            | Role::Housing
                            | Role::Economy
                            | Role::Production
                            | Role::Tech
                            | Role::Heroes
                    )
                })
                .partition(|t| matches!(t.role, Role::Wall | Role::Defence));
        let mut ahead: Vec<_> = (s.world.holdings().iter())
            .filter(|h| !friendly(s, h.holder))
            .collect();
        ahead.sort_by_key(|h| (h.last, h.act));
        // The fortifications by the ground first; with none left by any
        // ground still to take, the defenders' other buildings there (their
        // halls and barracks: every main building down puts them out).
        let works = [&fortified, &buildings]
            .into_iter()
            .find_map(|of| {
                std::iter::once(at)
                    .chain(ahead.iter().map(|h| v2(h.at)))
                    .map(|p| -> Vec<&Sighted> {
                        (of.iter())
                            .filter(|t| t.at.distance(p) <= WORKS_REACH)
                            .collect()
                    })
                    .find(|w| !w.is_empty())
            })
            .unwrap_or_default();
        if works.is_empty() {
            return going.to_vec();
        }
        // A tower that got to its tile and has no dock there found the
        // ground before it fouled (a moat, stakes, rubble): it tries
        // another, not beside it.
        self.no_dock.retain(|t| s.now < t.1);
        for r in going.iter().filter(|r| siege_tower(s, r) && !r.engaged) {
            if walls::uses(s)
                && let Some(Act::Climb(t)) = self.orders.landed(r.handle, s.now)
                && s.world.dock_of(r.handle).is_none()
                && !self.no_dock.iter().any(|n| n.0 == t)
                && works
                    .iter()
                    .any(|w| w.handle == t && w.at.distance(r.pos) <= AT_DOCK)
            {
                self.no_dock.push((t, s.now + DOCK_AGAIN));
            }
        }
        let fouled: Vec<Vec2> = (works.iter())
            .filter(|w| self.no_dock.iter().any(|n| n.0 == w.handle))
            .map(|w| w.at)
            .collect();
        let manned = enemy_walls_held(s);
        let nearest = |from: Vec2, keep: &dyn Fn(&Sighted) -> bool| {
            (works.iter().copied())
                .filter(|t| keep(t))
                .min_by(|a, b| a.at.distance(from).total_cmp(&b.at.distance(from)))
        };
        let weakest_tower = || {
            (works.iter().copied())
                .filter(|t| t.role == Role::Defence)
                .min_by_key(|t| t.hp)
        };
        let mut rest = Vec::with_capacity(going.len());
        let mut docked = Vec::new();
        let escorts: Vec<Vec2> = (going.iter())
            .filter(|r| !siege_engine(s, r))
            .map(|r| r.pos)
            .collect();
        // A tower left standing that shoots at ground its side has taken,
        // or at a building or ramp it is putting up, kills what comes up
        // behind the army (workers above all): its breakers see to those
        // first, while the army is about.
        let kept: Vec<Vec2> = held_ground(s)
            .map(|h| v2(h.at))
            .chain(going_up(s))
            .collect();
        let harrying = || {
            (fortified.iter())
                .filter(|t| t.role == Role::Defence && kept.iter().any(|&p| t.reaches(p, 0.0)))
                .filter(|t| escorts.iter().any(|p| p.distance(t.at) <= WORKS_REACH))
                .min_by_key(|t| t.hp)
        };
        for &r in going {
            let engine = s.kit.unit(r.unit).and_then(|k| k.unit.engine);
            let target = match engine {
                None => {
                    rest.push(r);
                    continue;
                }
                Some(Engine::Tower) => match s.world.dock_of(r.handle) {
                    // Sent to a tile already: it keeps at it, wherever the
                    // army's fight has moved on to.
                    Some((tile, done)) => {
                        let at = works.iter().copied().find(|t| t.handle == tile);
                        if done {
                            docked.push((r.handle, tile, at.map_or(r.pos, |t| t.at)));
                        }
                        let Some(at) = at else {
                            continue;
                        };
                        Some(at)
                    }
                    // A raised wall tile: one seen that it may dock at,
                    // its enemies on it first; else an unseen wall to go
                    // and look at.
                    None => {
                        let may = |t: &Sighted| {
                            t.seen
                                && fouled.iter().all(|f| f.distance(t.at) > DOCK_APART)
                                && s.world.climb_check(r.handle, t.handle).is_ok()
                        };
                        let held = |t: &Sighted| manned.iter().any(|m| m.1 == t.handle) && may(t);
                        let unseen = |t: &Sighted| !t.seen && t.role == Role::Wall;
                        nearest(r.pos, &held)
                            .or_else(|| nearest(r.pos, &may))
                            .or_else(|| nearest(r.pos, &unseen))
                    }
                },
                // A ram goes for a gate, then (its roof shrugging off their
                // arrows) the towers, the weakest first with the
                // wall-breakers, then the walls.
                Some(Engine::Ram) => nearest(r.pos, &|t| t.gate)
                    .or_else(weakest_tower)
                    .or_else(|| nearest(r.pos, &|t| t.role == Role::Wall))
                    .or_else(|| nearest(r.pos, &|_| true)),
                // The wall-breakers shoot together at the weakest tower,
                // which falls before it is mended, then the next.
                Some(Engine::Breaker) => harrying()
                    .or_else(weakest_tower)
                    .or_else(|| nearest(r.pos, &|t| t.role == Role::Wall))
                    .or_else(|| nearest(r.pos, &|_| true)),
            };
            // It keeps behind its army's front on the way; one not seen yet
            // is gone up to till it is.
            // A wall-breaker shoots from within its range.
            let free = (s.world.units().get(usize::from(r.unit)))
                .map_or(0.0, |u| crate::perception::fx(u.range) - 2.0)
                .max(ESCORT_FREE);
            let behind = |t: &Sighted| {
                let gap = r.pos.distance(t.at);
                let front = (escorts.iter())
                    .map(|p| p.distance(t.at))
                    .min_by(f32::total_cmp)?;
                (gap > free && gap < front - ESCORT_LEAD)
                    .then(|| t.at + (r.pos - t.at).normalize_or_zero() * (front - ESCORT_LEAD))
            };
            let act = target.map(|t| match (engine, behind(t)) {
                (_, Some(to)) => Act::Move {
                    to: s.terrain.clamp(to, 2.0),
                    facing: None,
                    pace: 0.0,
                    hunt: false,
                },
                _ if !t.seen => Act::Move {
                    to: s
                        .terrain
                        .clamp(t.at + (r.pos - t.at).normalize_or_zero() * SIGHTING, 2.0),
                    facing: None,
                    pace: 0.0,
                    hunt: false,
                },
                (Some(Engine::Tower), _) => Act::Climb(t.handle),
                _ => Act::Siege(t.handle),
            });
            match act {
                Some(act) if !r.engaged => {
                    // One whose job has stopped (a dock dropped, a siege
                    // given up) may be sent again.
                    let stopped = match act {
                        Act::Climb(_) => s.world.dock_of(r.handle).is_none(),
                        Act::Siege(_) => s.world.siege_target(r.handle).is_none(),
                        _ => false,
                    };
                    if stopped {
                        self.orders.forget_landed(r.handle, s.now);
                    }
                    self.wants.push(Want {
                        regiment: r.handle,
                        act,
                        priority: 2,
                        group: match act {
                            Act::Siege(t) => siege_group(t),
                            _ => 0,
                        },
                    });
                }
                Some(_) => {}
                None => rest.push(r),
            }
        }
        // Foot over each docked tower while it has room, those already sent
        // to it first, then the nearest.
        for (tower, tile, by) in docked {
            let mut foot: Vec<&Seen> = (rest.iter().copied())
                .filter(|r| !r.engaged && r.pos.distance(by) <= FOLLOW_REACH)
                .filter(|r| s.world.climb_check(r.handle, tile).is_ok())
                .filter(|r| self.may_go_up(s, r.handle))
                .collect();
            let fresh = |r: &Seen| self.orders.last(r.handle) != Some(Act::Climb(tile));
            foot.sort_by(|a, b| {
                (fresh(a).cmp(&fresh(b)))
                    .then_with(|| a.pos.distance(by).total_cmp(&b.pos.distance(by)))
            });
            foot.truncate(usize::from(s.world.dock_room(tower)));
            for r in foot {
                self.send_up(s, r.handle, tile);
                rest.retain(|o| o.handle != r.handle);
            }
        }
        rest
    }

    /// Send regiment `h` up onto wall tile `tile`, noting when it set off.
    pub(super) fn send_up(&mut self, s: &Sense, h: RegimentHandle, tile: StructureHandle) {
        if !self.climbing.iter().any(|c| c.0 == h) {
            self.climbing.push((h, s.now));
        }
        self.wants.push(Want {
            regiment: h,
            act: Act::Climb(tile),
            priority: 2,
            group: 0,
        });
    }

    /// Whether regiment `h` is one it keeps on its walls, or behind a hole
    /// in them.
    pub(super) fn mans(&self, h: RegimentHandle) -> bool {
        self.manning.iter().any(|m| m.0 == h) || self.wallwatch.holds(h)
    }

    /// A Siege's defender sends riders out from its line at `line`
    /// against an enemy siege engine or worker nobody guards (see
    /// [`SALLY_RIDERS`]), and brings them back once it falls, is guarded,
    /// draws off or they have been out long enough. A line for the
    /// journal when it sends them.
    pub(super) fn sally(&mut self, s: &Sense, army: &[&Seen], line: Vec2) -> Option<String> {
        if !s.defending() {
            self.sallies.clear();
            return None;
        }
        let rival = |r: &Seen| s.view.rival(s.party, r.owner) && !r.broken();
        let guards: Vec<Vec2> = (s.view.regiments.iter())
            .filter(|g| rival(g) && fights(s, g))
            .map(|g| g.pos)
            .collect();
        let prey = |r: &Seen| {
            rival(r)
                && r.pos.distance(line) <= SALLY_REACH
                && !fights(s, r)
                && guards.iter().all(|g| g.distance(r.pos) > SALLY_GUARD)
        };
        let out_of_time = self.sallies.iter().any(|x| s.now >= x.2 + SALLY_MOST);
        // Riders on the walls, refilling or out on an attack are not free.
        let busy: Vec<RegimentHandle> = (army.iter().map(|r| r.handle))
            .filter(|&h| self.mans(h) || self.mending.contains(&h) || self.out.contains(&h))
            .collect();
        let free = |h: RegimentHandle| !busy.contains(&h);
        let before = self.sallies.len();
        self.sallies.retain(|&(rider, target, since)| {
            s.now < since + SALLY_MOST
                && free(rider)
                && army.iter().any(|r| r.handle == rider && !r.broken())
                && s.view.get(target).is_some_and(|t| t.models > 0 && prey(t))
        });
        if out_of_time && before > 0 && self.sallies.is_empty() {
            self.sally_rest = s.now + SALLY_MOST;
        }
        let mut note = None;
        if self.sallies.is_empty()
            && s.now >= self.sally_rest
            && let Some(target) = (s.view.regiments.iter())
                .filter(|r| prey(r))
                .min_by(|a, b| a.pos.distance(line).total_cmp(&b.pos.distance(line)))
        {
            let mut riders: Vec<&Seen> = (army.iter().copied())
                .filter(|r| s.view.unit(r).class == Class::Shock && !r.engaged)
                .filter(|r| free(r.handle))
                .collect();
            riders.sort_by(|a, b| {
                (a.pos.distance(target.pos)).total_cmp(&b.pos.distance(target.pos))
            });
            for r in riders.iter().take(SALLY_RIDERS) {
                self.sallies.push((r.handle, target.handle, s.now));
            }
            let n = self.sallies.len();
            if n > 0 {
                let worker = unit_of(s, target).is_some_and(|u| u.worker);
                note = Some(format!(
                    "Sallying with {n} {} against an unguarded enemy {}",
                    if n == 1 { "rider" } else { "riders" },
                    if worker { "worker" } else { "siege engine" }
                ));
            }
        }
        for &(rider, target, _) in &self.sallies {
            self.wants.push(Want {
                regiment: rider,
                act: Act::Attack(target),
                priority: PRESSING,
                group: 0,
            });
        }
        note
    }

    /// Where a besieger goes to hold a ramp site's foot (docs/48, "The
    /// siege kit"), if it must: its ground at `at` stands up on a height
    /// near the map's ramp sites, and no ramp of its side stands finished
    /// on any of them. The site it picked before while that one's foot is
    /// still the place; else the one whose foot the fewest enemy towers
    /// reach, the nearest the army among those. Not once some of the army
    /// is up on the ground (by a road, say), nor past [`INVEST_MOST`] at
    /// one foot: defenders on the rim can keep a ramp from ever going up.
    pub(super) fn ramp_foot(&mut self, s: &Sense, going: &[&Seen], at: Vec2) -> Option<Vec2> {
        if going.iter().any(|r| r.pos.distance(at) <= HEART_SCREEN) {
            return None;
        }
        let sites = s.world.ramp_sites();
        let siege = s.world.siege_view()?;
        let structures = s.world.structures()?;
        let table = structures.buildings();
        let opened = |k: usize| {
            let tiles = s.world.ramp_site_tiles(k);
            let built = (structures.iter())
                .filter(|v| siege.attacks(v.owner) && v.finished())
                .filter(|v| table[usize::from(v.building)].is_ramp())
                .filter(|v| {
                    let c = v2(v.centre());
                    tiles.contains(&(c.x.floor() as i32, c.y.floor() as i32))
                })
                .count();
            !tiles.is_empty() && built >= tiles.len()
        };
        let up = |k: usize| {
            let site = &sites[k];
            let (foot, top) = (v2(site.foot_point()), v2(site.top_point()));
            let (low, high) = (s.terrain.height(foot), s.terrain.height(top));
            high > low
                && s.terrain.height(at) >= (low + high) / 2.0
                && top.distance(at) <= RAMP_GROUND
        };
        let near: Vec<usize> = (0..sites.len()).filter(|&k| up(k)).collect();
        if near.is_empty() || near.iter().any(|&k| opened(k)) {
            self.ramp_site = None;
            return None;
        }
        let towers = spymaster::enemy_structures(s, false);
        let covered = |p: Vec2| (towers.iter()).filter(|t| t.reaches(p, 0.0)).count();
        let mid = centroid(going);
        let (k, since) = self
            .ramp_site
            .filter(|(k, _)| near.contains(k))
            .or_else(|| {
                let k = near.iter().copied().min_by(|&a, &b| {
                    let (fa, fb) = (v2(sites[a].foot_point()), v2(sites[b].foot_point()));
                    (covered(fa).cmp(&covered(fb)))
                        .then_with(|| fa.distance(mid).total_cmp(&fb.distance(mid)))
                })?;
                Some((k, s.now))
            })?;
        self.ramp_site = Some((k, since));
        (s.now < since + INVEST_MOST).then(|| v2(sites[k].foot_point()))
    }

    /// Whether a besieger storming walled ground at `at` is held up short
    /// of it: it has come no nearer for [`STORM_HELD`] (a fight on
    /// the way isn't being held up).
    pub(super) fn storm_held_up(&mut self, s: &Sense, going: &[&Seen], at: Vec2) -> bool {
        if going.is_empty() {
            return false;
        }
        // (By its nearest: more coming up behind move the middle back.)
        let d = match walls::uses(s) {
            true => (going.iter().map(|r| r.pos.distance(at))).fold(f32::MAX, f32::min),
            false => centroid(going).distance(at),
        };
        let fighting = self.battle.is_some();
        s.now >= no_nearer_since(&mut self.approach, at, d, fighting, s.now) + STORM_HELD
    }

    /// How a besieger's army goes at the ground at `at` (docs/48, stage
    /// 5). Ground with no enemy works near it, or that some of the army
    /// has got into, it holds. Walled ground it stands off from, out of
    /// its towers' reach, while its siege kit knocks the towers and walls
    /// about; it storms the works once the fight there looks good enough
    /// (the towers that still stand counted in), or its supply is full and
    /// the odds aren't hopeless, or it has stood off [`INVEST_MOST`].
    pub(super) fn siege_approach(&mut self, s: &Sense, going: &[&Seen], at: Vec2) -> Approach {
        // What it waits on its kit for is the towers that reach the
        // ground: bare walls it marches up to and knocks down if they hold
        // it up (see `hold_heart`).
        let works: Vec<Sighted> = (spymaster::enemy_structures(s, false).into_iter())
            .filter(|t| t.reaches(at, STAND_CLEAR))
            .collect();
        // Its allies storm with it: once one of theirs is in, it goes in
        // too, and their fighters near count in the fight's odds.
        let allies: Vec<&Seen> = (s.view.regiments.iter())
            .filter(|r| ally_fighter(s, r) && r.pos.distance(at) <= ALLY_REACH)
            .collect();
        let inside = (going.iter().chain(&allies)).any(|r| r.pos.distance(at) <= HEART_SCREEN);
        if works.is_empty() || inside || going.is_empty() {
            self.standing_off = false;
            return Approach::Hold;
        }
        // Its patience is counted from when it first stood off from this
        // ground, through any fight or regrouping since.
        let since = match self.invest_clock {
            Some((g, since)) if g == at => since,
            _ => s.now,
        };
        self.invest_clock = Some((at, since));
        // A tower it has seen standing that reaches the ground itself: a
        // storm knocks it down before it stands on the ground under it.
        let storm = Approach::Storm {
            covered: works.iter().any(|t| t.seen && t.reaches(at, 0.0)),
        };
        // Standing off is waiting for its siege kit: with none on the way
        // it has nothing to wait for.
        let kit = (s.view.regiments.iter())
            .any(|r| r.owner == s.party && siege_engine(s, r) && r.pos.distance(at) <= KIT_REACH);
        let waited = !kit || s.now >= since + INVEST_MOST;
        let good_odds = || {
            let theirs: Vec<&Seen> = (s.view.regiments.iter())
                .filter(|r| is_foe(s, r) && !r.broken() && r.pos.distance(at) <= WORKS_REACH)
                .collect();
            let ours = going.iter().chain(&allies).copied();
            let odds = spymaster::odds_at(s, ours, theirs, at, &works);
            odds >= ODDS_NEEDED || capped(s) && odds >= PUSH_ODDS
        };
        let from = self.rally.unwrap_or_else(|| centroid(going));
        let Some(spot) = stand_off_spot(s, &works, at, from) else {
            self.standing_off = false;
            return storm;
        };
        // It storms together: once half of it is up by the works (a few at
        // a time, they die under the towers), and then for as long as any
        // of it is there.
        let up = (going.iter())
            .filter(|r| by_works(r, at) || r.pos.distance(spot) <= MUSTERED)
            .count();
        let together = !walls::uses(s)
            || self.mustered == Some(at) && up > 0
            || 2 * up >= going.len()
            || s.now >= since + 2 * INVEST_MOST;
        if together && (waited || good_odds()) {
            self.standing_off = false;
            self.mustered = Some(at);
            return storm;
        }
        self.mustered = None;
        self.standing_off = true;
        Approach::StandOff(spot)
    }
}
