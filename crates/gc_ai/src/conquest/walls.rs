//! Walls as a mind reads them (docs/26-fortifications.md, "Holding a wall,
//! and losing it"): the pieces of a side's walls and gates, which join up,
//! what can be reached past them, and the holes in a mind's own.
//!
//! A Recruit knows nothing of all this and does as it always did. A Veteran
//! climbs by the gate, goes for the weak tile, mans both ranks and holds a
//! hole in its wall; a General or Warlord also takes a stretch back, bars a
//! hole with a barricade and falls back from a wall that is lost.

use std::collections::BTreeMap;

use gc_sim::breaches::Wear;
use gc_sim::nav::tread;
use gc_sim::structures::{BuildingStats, GATE, LINE, Role, StructureHandle, StructureView};
use gc_sim::{RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::{Sense, march_load};
use crate::perception::{Seen, to_fx_vec, v2};
use crate::river::RiverUse;

/// How long it goes on minding a hole where a wall stood, ticks.
const MINDED: u32 = 180 * TICKS_PER_SECOND;

/// Whether the mind knows the plainer uses of walls (Veteran and up). (A
/// level's skill with walls goes with its skill with rivers.)
pub fn uses(s: &Sense) -> bool {
    s.river >= RiverUse::Times
}

/// Whether it knows them all (General and Warlord).
pub fn masters(s: &Sense) -> bool {
    s.river >= RiverUse::Uses
}

/// A finished piece of a wall, or a gate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub handle: StructureHandle,
    pub foot: [i32; 4],
    pub at: Vec2,
    pub gate: bool,
    /// A gate standing open to everyone.
    pub open: bool,
    /// Men can stand on it, and in two ranks.
    pub walkway: bool,
    pub wide: bool,
    pub wear: Wear,
    /// Its hit points left.
    pub hp: u32,
}

impl Piece {
    /// The tile in its middle.
    fn middle(&self) -> (i32, i32) {
        let [x, y, w, d] = self.foot;
        (x + w / 2, y + d / 2)
    }
}

/// Whether `b` is a piece of a drawn wall, or a gate.
fn is_wall(b: &BuildingStats) -> bool {
    b.flags & GATE != 0 || (b.role == Role::Wall && b.flags & LINE != 0)
}

/// The finished wall pieces and gates `keep` picks.
pub fn pieces(s: &Sense, keep: impl Fn(&StructureView) -> bool) -> Vec<Piece> {
    let Some(st) = s.world.structures() else {
        return Vec::new();
    };
    let table = st.buildings();
    // (By its type first: most buildings are no wall.)
    (st.iter().chain(st.missed(s.party)))
        .filter_map(|v| {
            Some((
                table.get(usize::from(v.building)).filter(|b| is_wall(b))?,
                v,
            ))
        })
        .filter(|(_, v)| v.finished() && keep(v))
        .map(|(b, v)| {
            let (walkway, wide) = st.standing_room(v.handle);
            Piece {
                handle: v.handle,
                foot: foot_of(&v),
                at: v2(v.centre()),
                gate: b.flags & GATE != 0,
                open: v.open,
                walkway,
                wide,
                wear: v.wear,
                hp: v.hp,
            }
        })
        .collect()
}

/// Its own.
pub fn own(s: &Sense) -> Vec<Piece> {
    pieces(s, |v| v.owner == s.party)
}

/// Its enemies' it has seen.
pub fn enemy(s: &Sense) -> Vec<Piece> {
    pieces(s, |v| s.view.rival(s.party, v.owner) && v.seen_by(s.party))
}

fn foot_of(v: &StructureView) -> [i32; 4] {
    [v.tile.0, v.tile.1, i32::from(v.width), i32::from(v.depth)]
}

/// Whether footprints `a` and `b` touch, edge or corner.
pub fn touch(a: [i32; 4], b: [i32; 4]) -> bool {
    a[0] <= b[0] + b[2] && b[0] <= a[0] + a[2] && a[1] <= b[1] + b[3] && b[1] <= a[1] + a[3]
}

/// The pieces of `all` men could walk to along the wall from those of
/// `held`, by their places in `all`, nearest first.
pub fn along(all: &[Piece], held: &[StructureHandle]) -> Vec<usize> {
    let mut at: BTreeMap<(i32, i32), usize> = BTreeMap::new();
    for (i, p) in all.iter().enumerate().filter(|(_, p)| p.walkway) {
        let [x, y, w, d] = p.foot;
        for t in (y..y + d).flat_map(|y| (x..x + w).map(move |x| (x, y))) {
            at.insert(t, i);
        }
    }
    let mut out: Vec<usize> = (0..all.len())
        .filter(|&i| all[i].walkway && held.contains(&all[i].handle))
        .collect();
    let mut seen = vec![false; all.len()];
    out.iter().for_each(|&i| seen[i] = true);
    let mut k = 0;
    while let Some(&i) = out.get(k) {
        k += 1;
        let [x, y, w, d] = all[i].foot;
        for t in (y - 1..=y + d).flat_map(|y| (x - 1..=x + w).map(move |x| (x, y))) {
            if let Some(&j) = at.get(&t)
                && !seen[j]
            {
                seen[j] = true;
                out.push(j);
            }
        }
    }
    out
}

/// Whether regiment `r` could walk to beside footprint `foot`: foot by a
/// gap in a wall too, heavies and engines by none.
pub fn reaches(s: &Sense, r: &Seen, foot: [i32; 4]) -> bool {
    let who = tread(s.party, march_load(s, r));
    let [x, y, w, d] = foot.map(|v| v as f32);
    let (mx, my) = (x + w / 2.0, y + d / 2.0);
    let from = to_fx_vec(r.pos);
    let nav = s.world.nav();
    [
        (x - 0.5, my),
        (x + w + 0.5, my),
        (mx, y - 0.5),
        (mx, y + d + 0.5),
    ]
    .into_iter()
    .map(|(x, y)| to_fx_vec(Vec2::new(x, y)))
    .any(|p| nav.walkable(who, p) && nav.joined(who, from, p))
}

/// The footprint of structure `h`, if it stands for all its side knows.
pub fn foot(s: &Sense, h: StructureHandle) -> Option<[i32; 4]> {
    Some(foot_of(&s.world.structures()?.recall(s.party, h)?))
}

/// Whether regiment `h` stands on an enemy's wall.
pub fn on_enemy_wall(s: &Sense, h: RegimentHandle) -> bool {
    s.world.on_wall(h)
        && (s.world.wall_tiles(h).first())
            .and_then(|&t| s.world.structures()?.owner(t))
            .is_some_and(|o| s.view.rival(s.party, o))
}

/// Whether regiment `h` stands on a wall of its own side's.
pub fn on_own_wall(s: &Sense, h: RegimentHandle) -> bool {
    s.world.on_wall(h) && !on_enemy_wall(s, h)
}

/// A hole in its own wall: a gap, or where a piece fell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
    pub tile: (i32, i32),
    pub at: Vec2,
    /// Away from the town, straight through it.
    pub out: Vec2,
    /// It has fallen altogether.
    pub breach: bool,
}

/// The holes in its own wall, and the pieces it remembers standing.
#[derive(Clone, Debug, Default)]
pub struct Holes {
    /// Each wall tile and each gate's middle one, whether the wall there runs mostly east and west,
    /// and when it was last seen sound or a gap.
    stood: BTreeMap<(i32, i32), (bool, u32)>,
}

impl Holes {
    /// The holes in the wall made of `own` pieces round `home` now.
    pub fn look(&mut self, s: &Sense, own: &[Piece], home: Vec2) -> Vec<Hole> {
        if own.is_empty() && self.stood.is_empty() {
            return Vec::new();
        }
        let sorted: std::collections::BTreeSet<(i32, i32)> = (own.iter())
            .flat_map(|p| {
                let [x, y, w, d] = p.foot;
                (y..y + d).flat_map(move |y| (x..x + w).map(move |x| (x, y)))
            })
            .collect();
        // (The ground of what is going up is no way in.)
        let building: Vec<[i32; 4]> = (s.world.structures().into_iter())
            .flat_map(|st| st.iter().map(move |v| (st, v)))
            .filter(|(_, v)| v.owner == s.party && !v.finished())
            .filter(|(st, v)| is_wall(&st.buildings()[usize::from(v.building)]))
            .map(|(_, v)| foot_of(&v))
            .collect();
        let going_up = |(tx, ty): (i32, i32)| {
            (building.iter())
                .any(|&[x, y, w, d]| (x..x + w).contains(&tx) && (y..y + d).contains(&ty))
        };
        let level = |(x, y): (i32, i32)| {
            let near = |dx: i32, dy: i32| u8::from(sorted.contains(&(x + dx, y + dy)));
            near(1, 0) + near(-1, 0) >= near(0, 1) + near(0, -1)
        };
        // (One seen standing keeps the lie it had with its neighbours up.)
        for p in own {
            let ([_, _, w, d], t) = (p.foot, p.middle());
            let lie = match self.stood.get(&t) {
                Some(o) => o.0,
                None if p.gate => w >= d,
                None => level(t),
            };
            self.stood.insert(t, (lie, s.now));
        }
        let now = s.now;
        self.stood.retain(|_, o| now < o.1 + MINDED);
        let mut out: Vec<Hole> = Vec::new();
        for p in own.iter().filter(|p| p.wear == Wear::Gap) {
            let t = p.middle();
            out.push(hole(t, self.stood.get(&t).is_none_or(|o| o.0), home, false));
        }
        for (&t, &(lie, seen)) in &self.stood {
            if seen < now && !sorted.contains(&t) && !going_up(t) {
                out.push(hole(t, lie, home, true));
            }
        }
        out
    }
}

fn hole(tile: (i32, i32), level: bool, home: Vec2, breach: bool) -> Hole {
    let at = crate::river::tile_mid(tile);
    let axis = if level { Vec2::Y } else { Vec2::X };
    let out = if (at - home).dot(axis) >= 0.0 {
        axis
    } else {
        -axis
    };
    Hole {
        tile,
        at,
        out,
        breach,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conquest::testbed::{Bed, HOME, Land, PALISADE, STONE};
    use crate::difficulty::Difficulty;
    use gc_sim::Command;

    #[test]
    fn a_fallen_gate_is_a_hole_and_ground_being_built_on_is_none() {
        let mut bed = Bed::new(Land::default());
        bed.wall_across(0, STONE, 36, 47);
        let mut holes = Holes::default();
        let mut look = |bed: &Bed| {
            let s = bed.sense(Difficulty::General);
            holes.look(&s, &own(&s), HOME)
        };
        assert!(look(&bed).is_empty());
        bed.breach((47, 36));
        let found = look(&bed);
        let [h] = found[..] else { panic!("{found:?}") };
        assert!(h.breach && h.tile == (48, 36) && h.out == Vec2::Y, "{h:?}");
        // Walled up again: no hole from the day its ground is laid out.
        let w = bed.regiment(0, crate::conquest::testbed::WORKER, (48, 32));
        let wall = Command::BuildWall {
            regiment: Some(w),
            building: PALISADE,
            from: (47, 36),
            to: (49, 36),
        };
        assert!(bed.order(0, wall));
        assert!(
            !own(&bed.sense(Difficulty::General))
                .iter()
                .any(|p| p.foot[..2] == [48, 36])
        );
        assert!(look(&bed).is_empty());
    }
}
