//! Walls: whose are to be knocked down, and who mans its own.

use gc_sim::RegimentHandle;
use gc_sim::nav::Load;
use gc_sim::structures::{Role, StructureHandle};
use glam::Vec2;

use crate::conquest::marshal::heart::last_stand;
use crate::conquest::marshal::siege::{besiegers, outer_walls, siege_engine};
use crate::conquest::marshal::threat::{centroid, walk_ticks};
use crate::conquest::marshal::{
    AT_TARGET, CLIMB_GRACE, CLIMBERS_SHARE, Goal, MAN_EARLY, Marshal, THINK_TICKS, WALL_GRACE,
};
use crate::conquest::spymaster::Sighted;
use crate::conquest::storm::Storm;
use crate::conquest::{Sense, march_load, moats, spymaster, walls};
use crate::orders::{Act, Want};
use crate::perception::{Class, Seen, v2};

/// How far from a foot regiment an enemy holding a raised wall is climbed
/// to on ladders, in tiles.
const CLIMB_REACH: f32 = 14.0;

/// Enemies this near home are met from its raised walls, in tiles: up to
/// [`WALL_MEN`] of its archers (or foot) man the stretch nearest them,
/// within [`MAN_REACH`] of them.
const MAN_HOME: f32 = 30.0;

const MAN_REACH: f32 = 16.0;

const WALL_MEN: usize = 2;

/// The most a General keeps on walls wide enough for two ranks; how many
/// tiles nearer the enemy a stretch by a gate counts as; and how far apart
/// two stretches are best manned, tiles.
const RANKS_MOST: usize = 4;

const RANKS_EVERY: u32 = 3;

const GATE_WORTH: f32 = 6.0;

pub(super) const STRETCH: f32 = 12.0;

/// How far from its army a mind goes to break an enemy dam, tiles.
const DAM_ATTACK_REACH: f32 = 70.0;

/// For a General or Warlord, a seen enemy dam within [`DAM_ATTACK_REACH`]
/// of `from`, a third full or more, whose flood would come down on seen
/// enemy buildings on the floodplain below and on none of its own: the
/// seen tile of it over the river nearest `from`.
pub(super) fn dam_to_break(s: &Sense, from: Vec2) -> Option<Vec2> {
    let rivers = s.world.flood().rivers();
    if s.river < crate::river::RiverUse::Uses || rivers.dams().is_empty() {
        return None;
    }
    let full: Vec<_> = (rivers.dams().iter().enumerate())
        .filter(|&(k, d)| {
            // Whoever works it (in a Siege, a dam's holding's holder).
            s.world
                .dam_worker(k)
                .is_some_and(|p| s.view.rival(s.party, p))
                && d.holding()
                && rivers.dam_level(k) >= gc_sim::rivers::dams::DAM_CREST / 3
        })
        .map(|(_, d)| d)
        .collect();
    if full.is_empty() {
        return None;
    }
    let seen = spymaster::enemy_sighted(s);
    let st = s.world.structures()?;
    let tile = |p: Vec2| (p.x.floor() as i32, p.y.floor() as i32);
    let on_plain = |below: &[usize], (x, y): (i32, i32)| {
        rivers.on_floodplain(x, y) && (rivers.stretch_at(x, y)).is_some_and(|t| below.contains(&t))
    };
    let far = |p: &Vec2| p.distance(from);
    (full.into_iter())
        .filter_map(|d| {
            let near = (seen.iter())
                .filter(|b| d.tiles().contains(&b.handle) && s.terrain.water(b.at))
                .map(|b| b.at)
                .min_by(|a, b| far(a).total_cmp(&far(b)))
                .filter(|p| far(p) <= DAM_ATTACK_REACH)?;
            let below = crate::river::below_dam(rivers, d.stretch());
            let theirs =
                (seen.iter()).any(|b| !spymaster::is_works(b.role) && on_plain(&below, tile(b.at)));
            let ours = st
                .iter()
                .any(|v| v.owner == s.party && on_plain(&below, v.tile));
            (theirs && !ours).then_some(near)
        })
        .min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// Where each enemy regiment it sees on a wall stands, with the first
/// wall tile it holds: what its foot climb to.
pub(super) fn enemy_walls_held(s: &Sense) -> Vec<(Vec2, StructureHandle)> {
    s.view
        .regiments
        .iter()
        .filter(|r| s.view.rival(s.party, r.owner) && s.world.on_wall(r.handle))
        .filter_map(|r| Some((r.pos, *s.world.wall_tiles(r.handle).first()?)))
        .collect()
}

impl Marshal {
    /// At the target: every regiment goes for one of the nearest enemy
    /// buildings, towers first, spread over the few nearest.
    /// On a raid, main buildings next.
    pub(super) fn knock_down(&mut self, s: &Sense, going: &[&Seen], at: Vec2, raiding: bool) {
        if self.fills_moat(s, going, at) {
            return;
        }
        // (A besieger's are off about their own work: see `siege_works`.)
        let striking: Vec<StructureHandle> = (s.view.regiments.iter())
            .filter(|r| r.owner == s.party && siege_engine(s, r))
            .filter_map(|r| s.world.siege_target(r.handle))
            .collect();
        let engines = going.iter().any(|r| march_load(s, r) == Load::Engine);
        let rest = self.siege_works(s, going, at);
        let going = &rest[..];
        let mut targets = spymaster::enemy_sighted(s);
        // Come to break a dam: its tiles over the river and nothing else.
        let water = |t: &Sighted| t.role == Role::Dam && s.terrain.water(t.at);
        let breaking = targets.iter().any(|t| water(t) && t.at.distance(at) <= 1.5);
        // Walls and barricades in the way are knocked down too; a bridge is
        // anyone's to cross, stakes are walked through, a dam is broken only
        // on purpose, and an earth bank or a channel keeps nobody it
        // matters to knock down out (a moat is filled in, see `super::super::moats`).
        targets.retain(|t| {
            t.at.distance(at) <= AT_TARGET * 2.0
                && if breaking {
                    water(t)
                } else {
                    !matches!(
                        t.role,
                        Role::Bridge | Role::Stakes | Role::Dam | Role::Bank | Role::Channel
                    )
                }
        });
        if targets.is_empty() {
            return;
        }
        // Behind a moat, only the gate: its causeway leads there.
        let moat = match s.river >= crate::river::RiverUse::Times {
            true => moats::full_moats(s, false),
            false => Default::default(),
        };
        let mid = centroid(going);
        let near_side = |p: Vec2, gate: bool| gate || moats::first_on_way(&moat, mid, p).is_none();
        let by_causeway = !moat.is_empty() && targets.iter().any(|t| t.gate);
        if by_causeway {
            targets.retain(|t| near_side(t.at, t.gate));
        }
        // Towers first, then a gate by the target (it opens the way in),
        // then the buildings themselves; wall and barricade tiles only
        // when nothing else stands near.
        targets.sort_by(|a, b| {
            let key = |t: &Sighted| {
                let d = t.at.distance(at);
                (
                    t.role != Role::Defence,
                    !(t.gate && d <= AT_TARGET),
                    matches!(t.role, Role::Wall | Role::Barricade),
                    raiding && t.role != Role::Main,
                    d as i32,
                )
            };
            key(a).cmp(&key(b))
        });
        let mut storm = match breaking {
            true => None,
            false => Storm::at(s, at, AT_TARGET * 2.0),
        };
        if let Some(storm) = &mut storm {
            storm.engines = match s.besieging() {
                true => storm.walls.iter().any(|p| striking.contains(&p.handle)),
                false => engines,
            };
            if by_causeway {
                storm.walls.retain(|p| near_side(p.at, p.gate));
            }
        }
        if storm.is_none() {
            targets.truncate(3);
        }
        // No climbers among fewer than CLIMBERS_SHARE regiments. (Where a
        // gate can be opened from above, they go up by it instead.)
        let by_gate = storm.as_ref().is_some_and(Storm::shut);
        let held = if going.len() >= CLIMBERS_SHARE && !by_gate {
            enemy_walls_held(s)
        } else {
            Vec::new()
        };
        let mut climbers = 0;
        for (k, r) in going.iter().enumerate() {
            if r.engaged {
                continue;
            }
            // Foot near an enemy holding a raised wall go up it on ladders,
            // a share of them at most; they keep at it while they may.
            if climbers < going.len() / CLIMBERS_SHARE
                && self.may_go_up(s, r.handle)
                && let Some(&(_, tile)) = held
                    .iter()
                    .filter(|(p, _)| p.distance(r.pos) <= CLIMB_REACH)
                    .min_by(|a, b| a.0.distance(r.pos).total_cmp(&b.0.distance(r.pos)))
                && s.world.climb_check(r.handle, tile).is_ok()
            {
                climbers += 1;
                self.send_up(s, r.handle, tile);
                continue;
            }
            if let Some(storm) = &storm {
                self.storm(s, storm, (k, r), &targets, (&mut climbers, going.len()));
                continue;
            }
            // Keep at one it has already been sent to while it stands; one
            // that has stopped may be sent again.
            let current = s.world.siege_target(r.handle);
            if current.is_none() {
                self.orders.forget_landed(r.handle, s.now);
            }
            let t = match current.filter(|h| targets.iter().any(|t| t.handle == *h)) {
                Some(h) => h,
                None => targets[k % targets.len()].handle,
            };
            self.wants.push(Want {
                regiment: r.handle,
                act: Act::Siege(t),
                priority: 2,
                group: 0,
            });
        }
    }

    /// Who `army` sends up its walls against enemies at `threat`, for tests.
    #[cfg(test)]
    pub(super) fn ranks(
        &mut self,
        s: &Sense,
        army: &[&Seen],
        threat: Vec2,
    ) -> Vec<(RegimentHandle, Vec2)> {
        self.find_wall_men(s, army, threat);
        let at = |t| v2(s.world.structures().unwrap().get(t).unwrap().centre());
        (self.manning.iter().map(|m| (m.0, at(m.1)))).collect()
    }

    /// What an attack at `at` would have `going` do, for tests.
    #[cfg(test)]
    pub(in crate::conquest) fn knocks_down(
        &mut self,
        s: &Sense,
        going: &[&Seen],
        at: Vec2,
    ) -> Vec<Want> {
        self.knock_down(s, going, at, false);
        std::mem::take(&mut self.wants)
    }

    /// Against enemies near home, send up to [`WALL_MEN`] archers (or foot
    /// where it has none) onto its raised walls nearest them, and keep
    /// them there while the enemies stay; when they go, the men come down
    /// with the rest of the army's orders.
    pub(super) fn man_walls(&mut self, s: &Sense, army: &[&Seen], home: Option<Vec2>) {
        let threat = match (self.goal, home) {
            (Goal::Defend(at), Some(home)) if at.distance(home) <= MAN_HOME => Some(at),
            _ => None,
        };
        // (A Siege's defender has walls far from its hall, and mans them
        // before the storm is at them. A last stand needs everyone.)
        let near = match last_stand(s) {
            Some(_) => Vec::new(),
            None => besiegers(s),
        };
        self.besieged = !near.is_empty();
        // With none in sight it posts men all the same: the storm is sure
        // to come, and men sent once it shows arrive in the fight for the
        // wall and never get up.
        let post = match last_stand(s) {
            Some(_) => None,
            None => outer_walls(s),
        };
        self.posted = self.besieged || post.is_some();
        let threat = threat.or_else(|| near.first().copied()).or(post);
        let Some(threat) = threat else {
            self.manning.clear();
            return;
        };
        // Men whose tile has fallen, who broke, or who never got up are
        // let go (the last kept off walls till the fight ends).
        // (Round a whole fortress the way up is longer.)
        let grace = if self.posted { CLIMB_GRACE } else { WALL_GRACE };
        let late = s.now.saturating_sub(grace * gc_sim::TICKS_PER_SECOND);
        let structures = s.world.structures();
        // Those up where the attackers have gone from are free for the
        // stretch they went to.
        let idle = |at: Vec2| {
            !near.is_empty() && near.iter().all(|p| p.distance(at) > MAN_EARLY + STRETCH)
        };
        let mut dropped = Vec::new();
        self.manning.retain(|&(h, tile, since)| {
            let keep = army.iter().any(|r| r.handle == h && !r.broken())
                && (structures.and_then(|st| st.get(tile))).is_some_and(|v| !idle(v2(v.centre())))
                && (since > late || s.world.on_wall(h));
            if !keep && since <= late && !s.world.on_wall(h) {
                dropped.push(h);
            }
            keep
        });
        self.off_walls.extend(dropped);
        // (With some up already, the ranks are filled up now and then.)
        let looks = match walls::uses(s) && !self.manning.is_empty() {
            true => {
                self.manning.len() < RANKS_MOST && (s.now / THINK_TICKS).is_multiple_of(RANKS_EVERY)
            }
            false => self.manning.len() < WALL_MEN,
        };
        if looks {
            self.find_wall_men(s, army, threat);
        }
        let held = |h| self.wallwatch.holds(h);
        for &(regiment, tile, _) in self.manning.iter().filter(|m| !held(m.0)) {
            self.wants.push(Want {
                regiment,
                act: Act::Man(tile),
                priority: 3,
                group: 0,
            });
        }
    }

    /// Send more of `army` onto its raised walls nearest `threat`, up to
    /// [`WALL_MEN`].
    fn find_wall_men(&mut self, s: &Sense, army: &[&Seen], threat: Vec2) {
        if walls::uses(s) {
            self.find_ranks(s, army, threat);
            return;
        }
        let Some(st) = s.world.structures() else {
            return;
        };
        let table = st.buildings();
        let mut walls: Vec<(f32, StructureHandle)> = st
            .iter()
            .filter(|v| v.owner == s.party && v.finished())
            .filter(|v| {
                table
                    .get(usize::from(v.building))
                    .is_some_and(|b| b.role == Role::Wall)
            })
            .map(|v| (v2(v.centre()).distance(threat), v.handle))
            .filter(|&(d, _)| d <= MAN_REACH)
            .collect();
        walls.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Archers first, then foot; never one already in a fight.
        let mut men: Vec<&Seen> = army
            .iter()
            .copied()
            .filter(|r| !r.engaged && !self.mans(r.handle) && !self.off_walls.contains(&r.handle))
            .collect();
        men.sort_by_key(|r| s.view.unit(r).class != Class::Ranged);
        for r in men {
            if self.manning.len() >= WALL_MEN {
                break;
            }
            let free = walls
                .iter()
                .map(|w| w.1)
                .filter(|t| !self.manning.iter().any(|m| m.1 == *t))
                .find(|&t| s.world.man_check(r.handle, t).is_ok());
            if let Some(t) = free {
                self.manning.push((r.handle, t, s.now));
            }
        }
    }

    /// [`Marshal::find_wall_men`] for one who knows walls: the stretches by
    /// a gate first, none where the wall was lost a while ago, and on one
    /// wide enough for two ranks a regiment of foot before the archers.
    fn find_ranks(&mut self, s: &Sense, army: &[&Seen], threat: Vec2) {
        let own = walls::own(s);
        let reach = match s.defending() {
            true => MAN_EARLY,
            false => MAN_REACH,
        };
        let mut stretches: Vec<(f32, &walls::Piece)> = (own.iter())
            .filter(|p| p.walkway && p.at.distance(threat) <= reach)
            .filter(|p| !self.wallwatch.lost(p.at, s.now))
            .map(|p| {
                let by = |g: &walls::Piece| g.gate && walls::touch(g.foot, p.foot);
                let gate = if own.iter().any(by) { GATE_WORTH } else { 0.0 };
                (p.at.distance(threat) - gate, p)
            })
            .collect();
        stretches.sort_by(|a, b| a.0.total_cmp(&b.0));
        let wide = stretches.iter().any(|p| p.1.wide);
        let most = match wide && walls::masters(s) {
            true => RANKS_MOST,
            false => WALL_MEN,
        };
        let shoots = |h| (s.view.get(h)).is_some_and(|r| s.view.unit(r).class == Class::Ranged);
        let mut men: Vec<&Seen> = (army.iter().copied())
            .filter(|r| !r.engaged && !self.mans(r.handle) && !self.off_walls.contains(&r.handle))
            .collect();
        if men.is_empty() || self.manning.len() >= most {
            return;
        }
        men.sort_by(|a, b| a.pos.distance(threat).total_cmp(&b.pos.distance(threat)));
        // Stretches a little way apart first, then whatever is left.
        for apart in [STRETCH, 0.5] {
            for (_, p) in &stretches {
                let clear = |m: &(RegimentHandle, StructureHandle, u32)| {
                    m.1 == p.handle
                        || (own.iter().find(|q| q.handle == m.1))
                            .is_none_or(|q| q.at.distance(p.at) >= apart)
                };
                if !self.manning.iter().all(clear) {
                    continue;
                }
                for ranged in [true, false] {
                    if self.manning.len() >= most {
                        return;
                    }
                    let here = || self.manning.iter().filter(|m| m.1 == p.handle);
                    let full = match p.wide {
                        true => here().any(|m| shoots(m.0) == ranged),
                        false => here().next().is_some(),
                    };
                    if full {
                        continue;
                    }
                    let fits = |r: &&Seen| {
                        shoots(r.handle) == ranged && s.world.man_check(r.handle, p.handle).is_ok()
                    };
                    if let Some(k) = men.iter().position(fits) {
                        let r = men.remove(k);
                        let since = s.now + walk_ticks(r.pos.distance(p.at));
                        self.manning.push((r.handle, p.handle, since));
                    }
                }
            }
        }
    }
}
