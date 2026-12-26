//! Taking a walled town (docs/26-fortifications.md, "Holding a wall, and
//! losing it"): who climbs where, what those up on the wall do, and what the
//! rest of the attack goes for while the ring is shut and once it isn't.
//!
//! - **Up by the gate.** Climbers go up a stretch near a shut gate, one
//!   nobody holds where there is one, and along it to the piece touching the
//!   gate, and stay there: it is winched open while they hold it.
//! - **The weak tile.** With the ring shut, blows go where the least is left
//!   to knock down, a gate counting as half: a hole already begun is
//!   finished.
//! - **In.** What a regiment can walk to inside comes before any wall. Foot
//!   go in by a gap; heavies, monsters and engines don't fit one and are
//!   never sent through it: engines knock on at the wall and the rest wait
//!   a little way off for a breach, a gate or a ramp (with no engines they
//!   knock it wider themselves).

use gc_sim::RegimentHandle;
use gc_sim::breaches::Wear;
use gc_sim::nav::Load;
use gc_sim::structures::{Role, StructureHandle};
use glam::Vec2;

use super::fordwatch::hold_at;
use super::spymaster::Sighted;
use super::walls::{self, Piece};
use super::{Sense, march_load};
use crate::orders::{Act, Want};
use crate::perception::Seen;

/// A piece this near a shut gate is by it, tiles.
const BY_GATE: f32 = 12.0;
/// How far off its climbers a stretch may be, tiles.
const CLIMB_REACH: f32 = 20.0;
/// How many tiles further off a stretch an enemy holds counts as.
const HELD_WORSE: f32 = 10.0;
/// Hit points a tile of walking to a wall is worth.
const HP_A_TILE: f32 = 12.0;
/// How far short of a gap those who don't fit wait, tiles.
const WAIT_BACK: f32 = 9.0;
/// Its orders' priority: as the rest of an attack's.
const PRIORITY: u8 = 2;

/// The walls before an attack.
pub struct Storm {
    pub walls: Vec<Piece>,
    /// The pieces enemies of its stand on.
    held: Vec<StructureHandle>,
    /// How many regiments of its own are up on them.
    pub up: usize,
    /// Whether siege engines came along, to make a hole wider.
    pub engines: bool,
    /// Where the attack is on, and how far from there the walls go: what
    /// lies further out is no way in.
    at: Vec2,
    ring: f32,
}

impl Storm {
    /// The enemy walls within `reach` of `at` it has seen; `None` for a
    /// Recruit, or where there are none.
    pub fn at(s: &Sense, at: Vec2, reach: f32) -> Option<Storm> {
        if !walls::uses(s) {
            return None;
        }
        let mut walls = walls::enemy(s);
        walls.retain(|p| p.at.distance(at) <= reach);
        if walls.is_empty() {
            return None;
        }
        let held = (s.view.regiments.iter())
            .filter(|r| s.view.rival(s.party, r.owner) && s.world.on_wall(r.handle))
            .flat_map(|r| s.world.wall_tiles(r.handle).iter().copied())
            .collect();
        let up = (s.view.regiments.iter())
            .filter(|r| r.owner == s.party && on_one_of(s, &walls, r.handle))
            .count();
        let ring = (walls.iter().map(|p| p.at.distance(at))).fold(0.0, f32::max);
        Some(Storm {
            walls,
            held,
            up,
            engines: false,
            at,
            ring,
        })
    }

    /// The gates that still shut it out.
    fn shut_gates(&self) -> impl Iterator<Item = &Piece> + Clone {
        self.walls.iter().filter(|p| p.gate && !p.open)
    }

    /// Whether a gate shuts it out.
    pub fn shut(&self) -> bool {
        self.shut_gates().next().is_some()
    }

    /// Where `r` should climb, best first: by a shut gate, where no enemy
    /// stands if it can be.
    pub fn climb(&self, s: &Sense, r: &Seen) -> Option<StructureHandle> {
        let mut best: Vec<(f32, &Piece)> = (self.walls.iter())
            .filter(|p| p.walkway && !p.gate && p.at.distance(r.pos) <= CLIMB_REACH)
            .filter_map(|p| {
                let gate = (self.shut_gates().map(|g| g.at.distance(p.at)))
                    .filter(|&d| d <= BY_GATE)
                    .min_by(f32::total_cmp)?;
                let held = if self.held.contains(&p.handle) {
                    HELD_WORSE
                } else {
                    0.0
                };
                Some((gate + held + 0.5 * p.at.distance(r.pos), p))
            })
            .collect();
        best.sort_by(|a, b| a.0.total_cmp(&b.0));
        (best.into_iter())
            .find(|(_, p)| {
                s.world.climb_check(r.handle, p.handle).is_ok() && walls::reaches(s, r, p.foot)
            })
            .map(|(_, p)| p.handle)
    }

    /// The wall or gate `r` should strike at: the one with the least left
    /// that it can get to, a gate counting as half.
    pub fn weakest(&self, s: &Sense, r: &Seen) -> Option<StructureHandle> {
        let cost = |p: &&Piece| {
            let hp = p.hp as f32 * if p.gate { 0.5 } else { 1.0 };
            hp + HP_A_TILE * p.at.distance(r.pos)
        };
        // (A gap is through already, for foot; what doesn't fit widens it.)
        let mut best: Option<(f32, &Piece)> = None;
        for p in self.walls.iter().filter(|p| !(p.gate && p.open)) {
            let c = cost(&p);
            if best.is_none_or(|b| c < b.0) && walls::reaches(s, r, p.foot) {
                best = Some((c, p));
            }
        }
        best.map(|b| b.1.handle)
    }

    /// What `r`, `k`th of those at it, should do about `targets` (best
    /// first), if the walls have a say.
    pub fn order(&self, s: &Sense, (k, r): (usize, &Seen), targets: &[Sighted]) -> Option<Want> {
        let want = |act| Want {
            regiment: r.handle,
            act,
            priority: PRIORITY,
            group: 0,
        };
        let inside: Vec<&Sighted> = (targets.iter())
            .filter(|t| !t.gate && !matches!(t.role, Role::Wall | Role::Barricade))
            .filter(|t| t.at.distance(self.at) <= self.ring)
            .filter(|t| walls::foot(s, t.handle).is_some_and(|f| walls::reaches(s, r, f)))
            .take(3)
            .collect();
        if !inside.is_empty() {
            let current = s.world.siege_target(r.handle);
            let on = inside.iter().find(|t| Some(t.handle) == current);
            let t = on.unwrap_or(&inside[k % inside.len()]);
            return Some(want(Act::Siege(t.handle)));
        }
        if self.engines && march_load(s, r) == Load::Heavy {
            // The gap foot are going in by: it stands clear of it while the
            // engines knock it wider. (With none, it does that itself.)
            let gap = (self.walls.iter().filter(|p| p.wear == Wear::Gap))
                .min_by(|a, b| a.at.distance(r.pos).total_cmp(&b.at.distance(r.pos)));
            if let Some(gap) = gap {
                let back = (r.pos - gap.at).normalize_or(Vec2::Y);
                let spot = gap.at + back * WAIT_BACK;
                let mut w = want(Act::Siege(gap.handle));
                let at = s.terrain.nearest_walkable(spot, 4.0).unwrap_or(r.pos);
                hold_at(&mut w, at, -back);
                return Some(w);
            }
        }
        // (Behind barricades: through those.)
        let blocked = || {
            let reached =
                |t: &&Sighted| walls::foot(s, t.handle).is_some_and(|f| walls::reaches(s, r, f));
            targets.iter().find(reached).map(|t| t.handle)
        };
        (self.weakest(s, r).or_else(blocked)).map(|h| want(Act::Siege(h)))
    }
}

/// Whether regiment `h` stands on one of `walls`.
fn on_one_of(s: &Sense, walls: &[Piece], h: RegimentHandle) -> bool {
    let held = s.world.wall_tiles(h);
    s.world.on_wall(h) && walls.iter().any(|p| held.contains(&p.handle))
}

/// The orders of those of `going` up on an enemy's wall within `reach` of
/// `at`: along it to the piece touching the nearest gate they can walk to,
/// unless a friend is there already, and there they stay. What is left of
/// `going` is for the rest of the attack.
pub fn up_there<'a>(
    s: &Sense,
    going: &[&'a Seen],
    (at, reach): (Vec2, f32),
    wants: &mut Vec<Want>,
) -> Vec<&'a Seen> {
    if !walls::uses(s) || !going.iter().any(|r| s.world.on_wall(r.handle)) {
        return going.to_vec();
    }
    let mut all = walls::enemy(s);
    all.retain(|p| p.at.distance(at) <= reach);
    let (up, rest): (Vec<&Seen>, Vec<&Seen>) =
        (going.iter().copied()).partition(|r| on_one_of(s, &all, r.handle));
    // The pieces its own side has, or is on its way to.
    let mut taken: Vec<StructureHandle> = (s.view.regiments.iter())
        .filter(|r| !s.view.rival(s.party, r.owner) && s.world.on_wall(r.handle))
        .flat_map(|r| s.world.wall_tiles(r.handle).iter().copied())
        .collect();
    let gates: Vec<&Piece> = all.iter().filter(|p| p.gate).collect();
    let by_gate = |p: &Piece| gates.iter().any(|g| walls::touch(g.foot, p.foot));
    for r in up.into_iter().filter(|r| !r.engaged && !r.broken()) {
        let held = s.world.wall_tiles(r.handle);
        // (By one already, it winches.)
        if (all.iter()).any(|p| held.contains(&p.handle) && by_gate(p)) {
            continue;
        }
        let way = walls::along(&all, held);
        let next = way.into_iter().map(|i| &all[i]).find(|p| by_gate(p));
        if let Some(p) = next.filter(|p| !taken.contains(&p.handle)) {
            taken.push(p.handle);
            wants.push(Want {
                regiment: r.handle,
                act: Act::Climb(p.handle),
                priority: PRIORITY + 1,
                group: 0,
            });
        }
    }
    rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conquest::marshal::Marshal;
    use crate::conquest::spymaster;
    use crate::conquest::testbed::{
        Bed, CASTLE, ENGINE, FOOT, GATEHOUSE, HEAVY, Land, SPEAR, STONE,
    };
    use crate::difficulty::Difficulty;
    use gc_sim::Command;

    /// The wall's row, its gate's first column, and where the attack is on.
    const ROW: i32 = 64;
    const GATE_X: i32 = 47;
    const AT: Vec2 = Vec2::new(48.5, 72.5);

    fn walled(building: u16) -> (Bed, StructureHandle) {
        let mut bed = Bed::new(Land::default());
        let gate = bed.wall_across(1, building, ROW, GATE_X);
        assert!(bed.world.structures().unwrap().buildings()[usize::from(GATEHOUSE)].flags > 0);
        (bed, gate)
    }

    /// What an attack at [`AT`] by `hs` has each do.
    fn sent(bed: &Bed, hs: &[RegimentHandle], level: Difficulty) -> Vec<Act> {
        let s = bed.sense(level);
        let going: Vec<&Seen> = hs.iter().filter_map(|&h| s.view.get(h)).collect();
        let wants = Marshal::new(0, 4, 100).knocks_down(&s, &going, AT);
        (hs.iter())
            .filter_map(|h| wants.iter().find(|w| w.regiment == *h).map(|w| w.act))
            .collect()
    }

    fn at(bed: &Bed, act: Act) -> Vec2 {
        let (Act::Siege(t) | Act::Climb(t)) = act else {
            panic!("{act:?}")
        };
        let v = bed.world.structures().unwrap().get(t).unwrap();
        crate::perception::v2(v.centre())
    }

    #[test]
    fn climbers_go_up_by_the_gate_and_open_it() {
        let (mut bed, gate) = walled(STONE);
        let foot: Vec<_> = (0..4)
            .map(|i| bed.regiment(0, FOOT, (34 + 6 * i, 56)))
            .collect();
        bed.run(1);
        let acts = sent(&bed, &foot, Difficulty::Veteran);
        let up: Vec<_> = (acts.iter())
            .filter(|a| matches!(a, Act::Climb(_)))
            .collect();
        assert_eq!(up.len(), 2, "{acts:?}");
        for a in up {
            assert!(at(&bed, *a).distance(Vec2::new(48.5, 64.5)) <= BY_GATE);
        }
        // Up at the far end of the walkway, one goes along to the gate.
        // (A regiment takes up 24 tiles of it.)
        let far = bed.at((20, ROW)).unwrap();
        let climb = Command::Climb {
            regiment: foot[0],
            structure: far,
        };
        assert!(bed.order(0, climb));
        for _ in 0..60 {
            if bed.world.on_wall(foot[0]) {
                break;
            }
            bed.run(1);
        }
        assert!(bed.world.on_wall(foot[0]));
        let mut wants = Vec::new();
        {
            let s = bed.sense(Difficulty::Veteran);
            let going: Vec<&Seen> = foot.iter().filter_map(|&h| s.view.get(h)).collect();
            assert_eq!(up_there(&s, &going, (AT, 40.0), &mut wants).len(), 3);
            let mut none = Vec::new();
            let s = bed.sense(Difficulty::Recruit);
            assert_eq!(up_there(&s, &going, (AT, 40.0), &mut none).len(), 4);
        }
        let [want] = wants[..] else {
            panic!("{wants:?}")
        };
        let to = at(&bed, want.act);
        assert!(
            (to.x - 46.5).abs() < 0.1 || (to.x - 50.5).abs() < 0.1,
            "{to}"
        );
        let Act::Climb(structure) = want.act else {
            panic!("{want:?}")
        };
        assert!(bed.order(
            0,
            Command::Climb {
                regiment: foot[0],
                structure
            }
        ));
        bed.run(40);
        let open = |bed: &Bed| bed.world.structures().unwrap().get(gate).unwrap().open;
        assert!(open(&bed));
        // It stays, and the rest go in after the hall.
        let mut wants = Vec::new();
        let s = bed.sense(Difficulty::Veteran);
        let going: Vec<&Seen> = foot.iter().filter_map(|&h| s.view.get(h)).collect();
        assert_eq!(up_there(&s, &going, (AT, 40.0), &mut wants).len(), 3);
        assert!(wants.is_empty(), "{wants:?}");
        for a in sent(&bed, &foot[1..], Difficulty::Veteran) {
            assert!(at(&bed, a).y > 78.0, "{a:?}");
        }
    }

    #[test]
    fn foot_go_in_by_a_gap_and_what_does_not_fit_waits_or_knocks_on() {
        let (mut bed, _) = walled(STONE);
        // Worn, but no gap: everyone goes for that tile rather than a
        // sound one or the gate as near.
        bed.wear_down(0, (42, ROW), (42, 60), Wear::Bare);
        let foot = bed.regiment(0, SPEAR, (45, 56));
        let heavy = bed.regiment(0, HEAVY, (39, 54));
        let engine = bed.regiment(0, ENGINE, (50, 54));
        bed.run(1);
        {
            let s = bed.sense(Difficulty::Veteran);
            let storm = Storm::at(&s, AT, 40.0).unwrap();
            let t = storm.weakest(&s, s.view.get(foot).unwrap());
            assert_eq!(t, bed.at((42, ROW)));
        }
        bed.wear_down(0, (42, ROW), (42, 60), Wear::Gap);
        bed.run(1);
        let acts = sent(&bed, &[foot, heavy, engine], Difficulty::Veteran);
        assert!(at(&bed, acts[0]).y > 78.0, "{acts:?}");
        assert!(matches!(acts[1], Act::Move { .. }), "{acts:?}");
        let Act::Siege(_) = acts[2] else {
            panic!("{acts:?}")
        };
        assert!((at(&bed, acts[2]).y - 64.5).abs() < 0.1);
        // With no engine to do it, it knocks the gap wider itself.
        let alone = sent(&bed, &[foot, heavy], Difficulty::Veteran);
        assert_eq!(alone[1], Act::Siege(bed.at((42, ROW)).unwrap()));
        // A Recruit makes nothing of any of it.
        let s = bed.sense(Difficulty::Recruit);
        assert!(Storm::at(&s, AT, 40.0).is_none());
        assert!(!spymaster::enemy_sighted(&s).is_empty());
    }

    #[test]
    fn held_stretches_are_climbed_last() {
        let (mut bed, _) = walled(CASTLE);
        let man = bed.regiment(1, SPEAR, (44, 68));
        let structure = bed.at((44, ROW)).unwrap();
        assert!(bed.order(
            1,
            Command::ManWall {
                regiment: man,
                structure
            }
        ));
        bed.run(20);
        assert!(bed.world.on_wall(man));
        let r = bed.regiment(0, FOOT, (44, 56));
        bed.run(1);
        let s = bed.sense(Difficulty::Veteran);
        let storm = Storm::at(&s, AT, 40.0).unwrap();
        let t = storm.climb(&s, s.view.get(r).unwrap()).unwrap();
        assert!(!storm.held.contains(&t));
        assert!(at(&bed, Act::Climb(t)).x > 49.0);
    }
}
