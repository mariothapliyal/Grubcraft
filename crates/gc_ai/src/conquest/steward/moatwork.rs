//! A moat before the town's gate (docs/39-water-engine.md, section 13).
//!
//! A mind with a closed ring, stone either side of its gate, and Grub to
//! spare digs a channel two tiles wide across the ring's front, with a feed
//! one tile wide from an end of it to the nearest river or lake. The gate's
//! own way over it is the simulation's: the water runs under a causeway
//! there. What a worker stood on, or an enemy filled in, is dug again a few
//! times.

use gc_sim::structures::Role;
use gc_sim::walls::Line;
use gc_sim::{BuildingId, Command, TICKS_PER_SECOND};
use glam::Vec2;

use super::dikework::{lines_of, still_to_lay};
use super::engineer::{Order, RICH};
use super::{Look, Steward};
use crate::conquest::floodland::holds_floods;
use crate::conquest::{Sense, placing};
use crate::cost::{Planner, timed};
use crate::ringwork::Door;
use crate::river::RiverUse;

/// How often it looks whether a moat is wanted or wants mending, and how
/// many times it digs.
const LOOK_EVERY: u32 = 60 * TICKS_PER_SECOND;
const TRIES: u8 = 4;
/// How far out from the gate the inner of its two rows may run, tiles:
/// nearest first (well inside the reach of the gate's causeway).
const OUT: [i32; 4] = [3, 4, 5, 6];
/// How far to either side of the gate it runs, tiles: widest first.
const HALF: [i32; 2] = [9, 6];
/// The longest feed, and the most tiles in all.
const FEED_MOST: i32 = 30;
const MOST: usize = 72;

/// The channel it is digging, and when it looks next.
#[derive(Clone, Debug, Default)]
pub(super) struct Moatwork {
    next: u32,
    lines: Vec<Line>,
    tries: u8,
}

impl Steward {
    /// The next line of the moat, once `spare` Grub piles up (twice as much
    /// for a bold mind) and its ring stands.
    pub(super) fn moat(
        &mut self,
        s: &Sense,
        look: &Look,
        (spare, marrow): (u32, u32),
    ) -> Option<Order> {
        let rich = if s.caution > 0.5 { RICH } else { 2 * RICH };
        if s.river < RiverUse::Uses || spare < rich {
            return None;
        }
        let b = s.kit.works(Role::Channel)?;
        if self.moatwork.lines.is_empty() {
            if s.now < self.moatwork.next || self.moatwork.tries >= TRIES {
                return None;
            }
            self.moatwork.next = s.now + LOOK_EVERY;
            let door = self.engineer.door()?;
            // (Frozen, no water runs into it to see.)
            if !s.world.walled_town(s.party)
                || s.world.flood().ice().thick()
                || !door.beside().iter().all(|&t| stone_at(look, t))
            {
                return None;
            }
            let lanes = self.work_lanes(s, look);
            self.moatwork.lines = timed(Planner::Ring, || lay_moat(s, b.id, door, &lanes))?;
            self.moatwork.tries += 1;
        }
        while let Some(&line) = self.moatwork.lines.first() {
            let tiles = s.world.line_fits(s.party, b.id, &line).unwrap_or_default();
            let n = tiles.iter().filter(|t| t.fits.is_ok()).count() as u32;
            if n > 0 {
                let grub = u32::from(b.stats.cost_grub) * n;
                if spare < grub + RICH / 2 || marrow < u32::from(b.stats.cost_marrow) * n {
                    return None;
                }
                let w = self.builder_at(s, look, line.path.ends().0)?;
                self.moatwork.lines.remove(0);
                let order = Command::DrawLine {
                    regiment: Some(w),
                    building: b.id,
                    path: line.path,
                    width: line.width,
                };
                return Some((order, Some(w)));
            }
            self.moatwork.lines.remove(0);
        }
        None
    }
}

/// Whether a finished wall past its first level stands at `tile`.
fn stone_at(look: &Look, tile: (i32, i32)) -> bool {
    (look.mine.iter()).any(|m| m.view.tile == tile && m.finished() && holds_floods(&m.stats))
}

/// The moat before `door` with the fewest tiles still to dig, its front
/// first and its feed last, so nobody digs in the water; `None` where no
/// water is near enough, the ground won't take it, or it is all dug.
fn lay_moat(
    s: &Sense,
    channel: BuildingId,
    door: Door,
    lanes: &[(Vec2, Vec2)],
) -> Option<Vec<Line>> {
    let (ox, oy) = door.out;
    // The tile `k` along the wall from the gate's middle and `d` out.
    let at = |k: i32, d: i32| {
        let (mx, my) = door.step(d);
        (mx + oy.abs() * k, my + ox.abs() * k)
    };
    let fed = |t: (i32, i32)| s.world.channel_fed(t.0, t.1);
    // From the front's end on along the wall, or on out from it, up to the
    // first tile water would run into.
    let feed = |step: &dyn Fn(i32) -> (i32, i32)| -> Option<Vec<(i32, i32)>> {
        let n = (1..=FEED_MOST).find(|&n| fed(step(n)))?;
        Some((1..=n).map(step).collect())
    };
    let clear =
        |&(x, y): &(i32, i32)| !(lanes.iter()).any(|&(a, b)| placing::crosses([x, y, 1, 1], a, b));
    for half in HALF {
        let mut best: Option<(usize, Vec<Line>)> = None;
        for d in OUT {
            let row = |d: i32| (-half..=half).map(|k| at(k, d)).collect::<Vec<_>>();
            let (inner, outer) = (row(d), row(d + 1));
            let feeds = if inner.iter().chain(&outer).any(|&t| fed(t)) {
                vec![Vec::new()]
            } else {
                let ways = [-1, 1].into_iter().flat_map(|side| {
                    let end = side * half;
                    [
                        feed(&|n| at(end + side * n, d)),
                        feed(&|n| at(end, d + 1 + n)),
                    ]
                });
                ways.flatten().collect()
            };
            for run in feeds {
                let n = inner.len() + outer.len() + run.len();
                let all = inner.iter().chain(&outer).chain(&run);
                if n > MOST || !all.into_iter().all(clear) {
                    continue;
                }
                let lines: Vec<Line> = ([&inner, &outer, &run].into_iter())
                    .flat_map(|r| lines_of(r))
                    .collect();
                if let Some(n) = still_to_lay(s, channel, &lines)
                    && best.as_ref().is_none_or(|b| n < b.0)
                {
                    best = Some((n, lines));
                }
            }
        }
        if let Some((n, lines)) = best {
            return (n > 0).then_some(lines);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conquest::testbed::{Bed, GATEHOUSE, HOME, Land, PALISADE, STONE, WORKER};
    use crate::difficulty::Difficulty;

    /// A town ringed in timber, its gate toward the river.
    fn ringed() -> Bed {
        let mut bed = Bed::new(Land::default());
        let gate = gc_sim::Command::SpawnStructure {
            building: GATEHOUSE,
            tile: (47, 36),
            turn: 1,
        };
        assert!(bed.order(0, gate));
        for line in [
            ((46, 36), (40, 36)),
            ((50, 36), (56, 36)),
            ((40, 35), (40, 21)),
            ((56, 35), (56, 21)),
            ((40, 20), (56, 20)),
        ] {
            bed.line(0, PALISADE, line, 1);
        }
        assert!(bed.world.walled_town(0));
        bed
    }

    #[test]
    fn a_rich_town_behind_stone_digs_a_moat_the_river_fills() {
        let mut bed = ringed();
        let hands = [44, 48, 52].map(|x| bed.regiment(0, WORKER, (x, 32)));
        let mut st = Steward {
            home: Some(HOME),
            ..Steward::new()
        };
        {
            // Its works laid out, with nothing to spend on them.
            let s = bed.sense(Difficulty::General);
            let look = st.look(&s).unwrap();
            st.wall(&s, &look, HOME, 0);
            assert!(st.engineer.door().is_some());
            assert!(st.moat(&s, &look, (3000, 0)).is_none(), "timber yet");
        }
        // The ring is one stretch: all of it goes up.
        let raise = Command::RaiseWall {
            structure: bed.at((46, 36)).unwrap(),
            regiment: Some(hands[0]),
        };
        assert!(bed.order(0, raise));
        bed.run(150);
        for t in [(46, 36), (50, 36)] {
            let kind = bed.at(t).and_then(|h| bed.world.structures()?.get(h));
            assert_eq!(kind.map(|v| v.building), Some(STONE));
        }
        let s = bed.sense(Difficulty::Veteran);
        let look = st.look(&s).unwrap();
        assert!(
            st.moat(&s, &look, (3000, 0)).is_none(),
            "a Veteran digs none"
        );
        let s = bed.sense(Difficulty::General);
        st.moatwork.next = 0;
        assert!(st.moat(&s, &look, (RICH - 1, 0)).is_none(), "not rich");
        for _ in 0..70 {
            let s = bed.sense(Difficulty::General);
            let look = st.look(&s).unwrap();
            if let Some((order, _)) = st.moat(&s, &look, (3000, 0)) {
                bed.order(0, order);
            }
            bed.run(5);
        }
        let dug: Vec<_> = bed.world.channels().collect();
        assert!(dug.len() >= 26 && dug.len() <= MOST, "{}", dug.len());
        assert!(dug.iter().all(|c| c.1), "all full: {dug:?}");
        assert!(dug.iter().any(|c| c.2), "the gate's way over it");
        // Both rows run right across the front.
        let rows: Vec<i32> = (OUT.iter())
            .map(|d| 36 + d)
            .filter(|&y| (42..=54).all(|x| dug.iter().any(|c| c.0 == (x, y))))
            .collect();
        assert!(!rows.is_empty(), "{dug:?}");
        let more = |y: i32| (42..=54).all(|x| dug.iter().any(|c| c.0 == (x, y)));
        assert!(more(rows[0] + 1));
        assert!(st.moatwork.tries <= 3);
    }
}
