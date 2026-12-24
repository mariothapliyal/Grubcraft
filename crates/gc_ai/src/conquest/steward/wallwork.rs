//! The Steward's part in holding a wall (docs/26-fortifications.md,
//! "Holding a wall, and losing it"): workers patch what is worn, gaps
//! first, while no enemy is close (Veteran and up; under fire only a gap
//! nobody else holds), and a barricade goes up inside a hole enemies are
//! coming for (General and up).
//!
//! A Brood's walls heal by themselves, and its Gnawers can't mend: it does
//! neither. A Siege's works have their own menders (see
//! [`super::siegework`]).

use gc_sim::breaches::Wear;
use gc_sim::structures::{GATE, GROWN, LINE, Role, StructureHandle};
use gc_sim::{Command, RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::engineer::{Order, across, tile_mid, upright};
use super::{Look, Mine, Steward};
use crate::conquest::Sense;
use crate::conquest::spymaster::foes_in_sight as foes;
use crate::conquest::walls::{self, Hole, Holes};
use crate::orders::Hands as Clicks;

/// How often it looks for worn walls.
const LOOK_EVERY: u32 = 5 * TICKS_PER_SECOND;
/// A piece with less than this of its hit points, percent, is mended.
const MEND_BELOW: u32 = 75;
/// The most workers at it at once, and how long one sent has to begin.
const MENDERS: usize = 2;
const SENT_FOR: u32 = 30 * TICKS_PER_SECOND;
/// The same for one sent under fire, who doesn't run till he is done.
const BRAVE_FOR: u32 = 3 * TICKS_PER_SECOND;
/// How long a barricade ordered behind a hole has to stand, or the hole is
/// seen to again.
const PLUG_BY: u32 = 40 * TICKS_PER_SECOND;
/// With an enemy this near, nobody mends, tiles; but a gap with none of its
/// own fighters this near is patched all the same.
const FOES_NEAR: f32 = 10.0;
const HELD_NEAR: f32 = 8.0;
/// How far a worker goes to a gap under fire, and to a barricade, tiles.
const HANDS_REACH: f32 = 30.0;
/// The barricade behind a hole: how far inside, whichever fits first (behind
/// the spears there, or behind their archers too); how many tiles each side of its middle; and how
/// near the enemy must be for it, tiles, and not nearer.
const INSIDE: [f32; 2] = [6.0, 11.0];
const HALF: i32 = 2;
const COMING: f32 = 30.0;
const TOO_LATE: f32 = 6.0;

/// What it is doing about its walls.
#[derive(Clone, Debug, Default)]
pub(super) struct Wallwork {
    next_look: u32,
    /// Pieces it sent a worker to, who, and when; and whether under fire.
    sent: Vec<(StructureHandle, RegimentHandle, u32, bool)>,
    /// The holes, and those it has barricaded, and when.
    holes: Holes,
    plugged: Vec<((i32, i32), u32)>,
}

impl Wallwork {
    /// Whether worker `h` patches a gap under fire: he doesn't run.
    pub(super) fn stays(&self, h: RegimentHandle) -> bool {
        self.sent.iter().any(|w| w.1 == h && w.3)
    }
}

impl Steward {
    /// Send workers to mend its worn walls and gates. What it decided, for
    /// the journal.
    pub(super) fn tend_walls(
        &mut self,
        s: &Sense,
        clicks: &mut Clicks,
        look: &Look,
    ) -> Option<String> {
        if !walls::uses(s) || s.now < self.wallwork.next_look || !clicks.free() {
            return None;
        }
        self.wallwork.next_look = s.now + LOOK_EVERY;
        // A worker used up by what it starts can't mend.
        if s.kit.worker().is_none_or(|w| w.unit.consumed) {
            return None;
        }
        let at_it = |h: StructureHandle| {
            (look.workers.iter()).any(|w| s.world.building_target(w.handle) == Some(h))
        };
        let reaction = s.reaction;
        (self.wallwork.sent).retain(|&(h, w, since, fire)| match fire {
            true => s.now < since + reaction + BRAVE_FOR || s.world.building_target(w) == Some(h),
            false => s.now < since + reaction + SENT_FOR,
        });
        let wall = |m: &&Mine| {
            let line = m.stats.role == Role::Wall && m.stats.flags & LINE != 0;
            (line || m.stats.flags & GATE != 0) && m.stats.flags & GROWN == 0
        };
        let mut worn: Vec<&Mine> = (look.mine.iter())
            .filter(wall)
            .filter(|m| m.finished() && m.hp_percent() < MEND_BELOW)
            .collect();
        if worn.is_empty() {
            return None;
        }
        let busy = worn.iter().filter(|m| at_it(m.view.handle)).count();
        if busy >= MENDERS {
            return None;
        }
        worn.retain(|m| {
            let h = m.view.handle;
            !at_it(h) && !self.is_busy(h) && !self.wallwork.sent.iter().any(|w| w.0 == h)
        });
        worn.sort_by_key(|m| (m.view.wear != Wear::Gap, m.hp_percent()));
        let near = |p: Vec2, reach: f32| foes(s).any(|f| f.pos.distance(p) <= reach);
        let held = |p: Vec2| look.army.iter().any(|r| r.pos.distance(p) <= HELD_NEAR);
        let (m, w, fire) = worn.into_iter().find_map(|m| {
            let at = m.at();
            if !near(at, FOES_NEAR) {
                return Some((m, self.builder(s, look, at)?, false));
            }
            if m.view.wear != Wear::Gap || held(at) {
                return None;
            }
            Some((m, self.hand_near(s, look, at)?, true))
        })?;
        let order = Command::Construct {
            regiment: w,
            structure: m.view.handle,
        };
        if !clicks.give(s.now, order) {
            return None;
        }
        self.sent.push((w, s.now));
        (self.wallwork.sent).push((m.view.handle, w, s.now, fire));
        Some(match m.view.wear {
            Wear::Gap => "A gap in our wall: sending a worker to patch it".to_string(),
            _ => format!(
                "Our wall is down to {}%: sending a worker to mend it",
                m.hp_percent()
            ),
        })
    }

    /// The nearest free worker to `at`, enemies there or not.
    fn hand_near(&self, s: &Sense, look: &Look, at: Vec2) -> Option<RegimentHandle> {
        (look.workers.iter())
            .filter(|w| self.free(s, w) && w.pos.distance(at) <= HANDS_REACH)
            .min_by(|a, b| a.pos.distance(at).total_cmp(&b.pos.distance(at)))
            .map(|w| w.handle)
    }

    /// A barricade across the way in behind a hole in its wall enemies are
    /// coming for, once for each, with `spare` Grub.
    pub(super) fn plug_hole(
        &mut self,
        s: &Sense,
        look: &Look,
        home: Vec2,
        spare: u32,
    ) -> Option<Order> {
        if !walls::masters(s) {
            return None;
        }
        let holes = self.wallwork.holes.look(s, &walls::own(s), home);
        let b = s.kit.works(Role::Barricade)?;
        let n = 2 * HALF + 1;
        // (One never begun, or knocked down since, no longer counts.)
        let stands = |t: (i32, i32)| {
            let near = |m: &Mine| m.at().distance(tile_mid(t)) <= INSIDE[1] + n as f32;
            (look.mine.iter()).any(|m| m.stats.role == Role::Barricade && near(m))
        };
        (self.wallwork.plugged).retain(|&(t, when)| {
            holes.iter().any(|h| h.tile == t) && (s.now < when + PLUG_BY || stands(t))
        });
        if holes.is_empty() {
            return None;
        }
        if spare < u32::from(b.stats.cost_grub) * n as u32 {
            return None;
        }
        // (One barricade does for all it stands behind.)
        let plugged = |h: &&Hole| {
            (self.wallwork.plugged.iter()).any(|&(t, _)| tile_mid(t).distance(h.at) <= n as f32)
        };
        let threat = |h: &Hole| {
            (foes(s).map(|f| f.pos.distance(h.at)))
                .min_by(f32::total_cmp)
                .filter(|d| (TOO_LATE..=COMING).contains(d))
        };
        let (_, hole) = (holes.iter())
            .filter(|h| !plugged(h))
            .filter_map(|h| Some((threat(h)?, h)))
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        let (from, to) = (INSIDE.iter())
            .map(|&d| across(hole.at - hole.out * d, upright(hole.out), HALF))
            .find(|&(from, to)| {
                s.world
                    .wall_fits(s.party, b.id, from, to)
                    .is_ok_and(|t| t.len() as i32 == n && t.iter().all(|t| t.fits.is_ok()))
            })?;
        let w = self.hand_near(s, look, hole.at)?;
        self.wallwork.plugged.push((hole.tile, s.now));
        let order = Command::BuildWall {
            regiment: Some(w),
            building: b.id,
            from: (from.0 as i16, from.1 as i16),
            to: (to.0 as i16, to.1 as i16),
        };
        Some((order, Some(w)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conquest::testbed::{BARRICADE, Bed, FOOT, HOME, Land, SPEAR, STONE, WORKER};
    use crate::difficulty::Difficulty;
    use gc_sim::gates::GateMode;

    const ROW: i32 = 36;

    fn steward() -> Steward {
        Steward {
            home: Some(HOME),
            ..Steward::new()
        }
    }

    /// A walled town with a gap at (40, [`ROW`]) and a worker at home.
    fn gapped() -> (Bed, RegimentHandle) {
        let mut bed = Bed::new(Land::default());
        bed.wall_across(0, STONE, ROW, 47);
        bed.wear_down(1, (40, ROW), (40, 40), Wear::Gap);
        let w = bed.regiment(0, WORKER, (44, 32));
        bed.run(1);
        (bed, w)
    }

    /// What a fresh Steward of `level` orders about its worn walls, and its
    /// Steward.
    fn tend(bed: &Bed, level: Difficulty) -> (Vec<Command>, Steward) {
        let s = bed.sense(level);
        let mut st = steward();
        let look = st.look(&s).unwrap();
        let mut clicks = Clicks::new(0, 0, 60, 3.0);
        clicks.refresh(s.now);
        st.shelter(&s, &mut clicks, &look);
        let mut runs = Vec::new();
        clicks.release(s.now, &mut runs);
        st.ran.clear();
        st.tend_walls(&s, &mut clicks, &look);
        let mut out = Vec::new();
        clicks.release(s.now, &mut out);
        (out.into_iter().map(|c| c.command).collect(), st)
    }

    #[test]
    fn a_worker_patches_a_gap_and_only_under_fire_if_nobody_holds_it() {
        let (mut bed, worker) = gapped();
        let gap = bed.at((40, ROW)).unwrap();
        let patch = vec![Command::Construct {
            regiment: worker,
            structure: gap,
        }];
        assert!(tend(&bed, Difficulty::Recruit).0.is_empty());
        let (orders, st) = tend(&bed, Difficulty::Veteran);
        assert_eq!(orders, patch);
        assert!(!st.wallwork.stays(worker));
        // An enemy close by: only with no fighters of its own to hold it.
        let foe = bed.regiment(1, FOOT, (40, 42));
        let (orders, st) = tend(&bed, Difficulty::Veteran);
        assert_eq!(orders, patch);
        assert!(st.wallwork.stays(worker));
        let own = bed.regiment(0, SPEAR, (40, 31));
        assert!(tend(&bed, Difficulty::Veteran).0.is_empty());
        for regiment in [foe, own] {
            assert!(bed.order(0, Command::RemoveRegiment { regiment }));
        }
        // It is walled up again.
        assert!(bed.order(0, patch[0]));
        bed.run(60);
        let st = bed.world.structures().unwrap();
        assert!(st.get(gap).unwrap().wear < Wear::Gap);
    }

    #[test]
    fn a_general_bars_the_way_in_behind_a_hole() {
        let (mut bed, worker) = gapped();
        let plug = |bed: &Bed, level: Difficulty, spare: u32| {
            let s = bed.sense(level);
            let mut st = steward();
            let look = st.look(&s).unwrap();
            let first = st.plug_hole(&s, &look, HOME, spare);
            // Once is enough.
            assert!(st.plug_hole(&s, &look, HOME, spare).is_none() || first.is_none());
            first
        };
        assert!(plug(&bed, Difficulty::General, 5000).is_none(), "no threat");
        bed.regiment(1, FOOT, (40, 54));
        assert!(plug(&bed, Difficulty::Veteran, 5000).is_none());
        assert!(plug(&bed, Difficulty::General, 10).is_none(), "too dear");
        let (order, hand) = plug(&bed, Difficulty::General, 5000).unwrap();
        assert_eq!(hand, Some(worker));
        let Command::BuildWall {
            building, from, to, ..
        } = order
        else {
            panic!("{order:?}")
        };
        assert_eq!((building, from, to), (BARRICADE, (38, 30), (42, 30)));
        assert!(bed.order(0, order));
        bed.run(40);
        assert!((38..=42).all(|x| bed.at((x, 30)).is_some()));
    }

    #[test]
    fn a_gate_shut_behind_men_falling_back_is_opened_again() {
        let mut bed = Bed::new(Land::default());
        let gate = bed.wall_across(0, STONE, ROW, 47);
        let mut st = steward();
        let mut tend = |bed: &Bed| {
            let s = bed.sense(Difficulty::General);
            let look = st.look(&s).unwrap();
            let mut clicks = Clicks::new(0, 0, 60, 3.0);
            clicks.refresh(s.now);
            st.set_gates(&s, &mut clicks, &look, &[]);
            let mut out = Vec::new();
            clicks.release(s.now, &mut out);
            out.into_iter().map(|c| c.command).collect::<Vec<_>>()
        };
        let set = |mode| Command::SetGate {
            structure: gate,
            mode,
        };
        assert!(bed.order(0, set(GateMode::Auto)));
        assert!(tend(&bed).is_empty());
        assert!(bed.order(0, set(GateMode::Locked)));
        assert_eq!(tend(&bed), vec![set(GateMode::Auto)]);
        // One a player locked before it took over is left alone.
        st = steward();
        let s = bed.sense(Difficulty::General);
        let look = st.look(&s).unwrap();
        let mut clicks = Clicks::new(0, 0, 60, 3.0);
        clicks.refresh(s.now);
        st.set_gates(&s, &mut clicks, &look, &[]);
        assert!(st.locked.is_empty());
    }
}
