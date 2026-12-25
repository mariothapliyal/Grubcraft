//! Where a mind dams the river (docs/39-water-engine.md, sections 10 and
//! 11), and mending a dam of its own that broke.
//!
//! A dam is worth its price for what it drowns, what it lets go, and what
//! it leaves dry below it: a moat over a ford near its hall; a flood kept in
//! hand above the fords on the enemy's side; a road bared over the deep
//! river, where no ford or bridge leads to the enemy; an enemy's moat fed
//! below it, run dry.

use gc_sim::moats::DRY_LOW;
use gc_sim::rivers::Rivers;
use gc_sim::structures::Role;
use gc_sim::{Command, TICKS_PER_SECOND};
use glam::Vec2;

use super::damwork::{MOAT_REACH, MOAT_SHARE, WEAPON_REACH, WEAPON_SHARE, ford_middle};
use super::engineer::{Order, tile_mid};
use super::{Look, Steward};
use crate::conquest::Sense;
use crate::conquest::spymaster;
use crate::river::{self, RiverUse, below_dam};

/// A crossing is on the way to the enemy if going by it is at most this
/// many times the straight way.
const DETOUR: f32 = 1.25;
/// What each further use of a dam is worth, in tiles nearer home.
const USE_WORTH: f32 = 24.0;
/// How often it looks whether a dam of its own wants mending, how long the
/// order has to show, and how many times it orders it.
const MEND_EVERY: u32 = 5 * TICKS_PER_SECOND;
const MEND_WAIT: u32 = 20 * TICKS_PER_SECOND;
const MEND_TRIES: u8 = 4;
/// It mends no dam with an enemy regiment known this near the gap, tiles.
const MEND_CLEAR: f32 = 25.0;

/// The stretches of river worth damming from `home` against an enemy at
/// `enemy`, best first.
pub(super) fn dam_sites(s: &Sense, home: Vec2, enemy: Vec2) -> Vec<usize> {
    let rivers = s.world.flood().rivers();
    let way = home.distance(enemy);
    let moat_reach = MOAT_REACH.min(MOAT_SHARE * way);
    let weapon_reach = WEAPON_REACH.min(WEAPON_SHARE * way);
    let wants_road = no_way_over(s, rivers, home, enemy);
    let intakes = moat_intakes(s, rivers);
    let mut sites: Vec<(f32, usize)> = Vec::new();
    for st in 0..rivers.stretches() {
        if rivers.dams().iter().any(|d| d.stretch() == st) {
            continue;
        }
        let ford = (rivers.ford_groups())
            .find(|&(b, _)| b == st)
            .map(|(_, fords)| ford_middle(fords));
        let at = ford.unwrap_or_else(|| tile_mid(rivers.middle(st)));
        let d = at.distance(home);
        // A moat: a ford near its hall, on the way the enemy comes.
        let moat = ford.is_some() && d <= moat_reach && (at - home).dot(enemy - home) > 0.0;
        if !moat && d > weapon_reach {
            continue;
        }
        let reach = rivers.reach_at(rivers.middle(st).0, rivers.middle(st).1);
        let reach = reach.unwrap_or(0);
        // Its other uses: a flood for the enemy's side (a Warlord's), a
        // road, a moat run dry.
        let floods = ford.is_some()
            && s.river >= RiverUse::Masters
            && floods_their_side(rivers, st, home, enemy);
        let road = wants_road && bares_a_road(s, rivers, (st, reach), home, enemy);
        let drains = !intakes.is_empty()
            && (intakes.iter()).all(|&t| rivers.would_lower(st, reach, t) >= DRY_LOW);
        let uses = [moat, floods, road, drains].iter().filter(|&&u| u).count();
        if uses == 0 {
            continue;
        }
        // Any moat comes first.
        let base = if moat { d } else { d + MOAT_REACH };
        sites.push((base - USE_WORTH * (uses - 1) as f32, st));
    }
    sites.sort_by(|a, b| a.0.total_cmp(&b.0));
    sites.into_iter().map(|(_, st)| st).collect()
}

/// Whether a dam on stretch `st` would let a flood down on the enemy's
/// side: a ford below it nearer `enemy` than `home`.
fn floods_their_side(rivers: &Rivers, st: usize, home: Vec2, enemy: Vec2) -> bool {
    let below = below_dam(rivers, st);
    (rivers.ford_groups())
        .filter(|&(b, _)| b != st && below.contains(&b))
        .any(|(_, fords)| {
            let at = ford_middle(fords);
            at.distance(enemy) < at.distance(home)
        })
}

/// Whether tile `t` lies on the way from `home` to `enemy` (see [`DETOUR`]).
fn on_way(t: (i32, i32), home: Vec2, enemy: Vec2) -> bool {
    let p = tile_mid(t);
    p.distance(home) + p.distance(enemy) <= DETOUR * home.distance(enemy)
}

/// Whether deep river lies between `home` and `enemy` with no ford, bared
/// bed or bridge on the way over it.
fn no_way_over(s: &Sense, rivers: &Rivers, home: Vec2, enemy: Vec2) -> bool {
    let steps = home.distance(enemy).ceil().max(1.0) as i32;
    let across = (0..=steps).any(|k| {
        let p = home.lerp(enemy, k as f32 / steps as f32);
        s.terrain.water(p) && s.terrain.blocked(p)
    });
    if !across {
        return false;
    }
    let ways = river::ways_over(rivers);
    let wade = ways.iter().flat_map(|g| &g.1).map(|&(y, x)| (x, y));
    let bridges = (s.world.structures().into_iter())
        .flat_map(|st| st.iter().map(move |v| (st, v)))
        .filter(|(st, v)| {
            v.finished()
                && (st.buildings().get(usize::from(v.building)))
                    .is_some_and(|b| b.role == Role::Bridge)
        })
        .map(|(_, v)| v.tile);
    !(wade.chain(bridges)).any(|t| on_way(t, home, enemy))
}

/// Whether a dam at `reach` of stretch `st` would bare the deep river from
/// bank to bank somewhere on the way to the enemy.
fn bares_a_road(
    s: &Sense,
    rivers: &Rivers,
    (st, reach): (usize, u16),
    home: Vec2,
    enemy: Vec2,
) -> bool {
    // (As `Rivers::would_bare` lists them, row by row.)
    let bare: Vec<(i32, i32)> = (rivers.would_bare(st, reach).into_iter())
        .map(|(x, y)| (y, x))
        .collect();
    let wades = |(x, y): (i32, i32)| bare.binary_search(&(y, x)).is_ok();
    (bare.iter().map(|&(y, x)| (x, y)))
        .filter(|&t| on_way(t, home, enemy))
        .any(|t| river::leads_over(s.terrain, t, wades))
}

/// The river tiles the seen moats of its enemies are fed from; none if a
/// lake feeds any (no dam runs that dry).
fn moat_intakes(s: &Sense, rivers: &Rivers) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for (x, y) in spymaster::enemy_channels(s) {
        if !s.world.channel_fed(x, y) {
            continue;
        }
        for t in s.world.channel_sources(x, y) {
            if rivers.reach_at(t.0, t.1).is_none() {
                return Vec::new();
            }
            out.push(t);
        }
    }
    out
}

/// When it may look next whether a dam wants mending, and its orders for
/// one so far: the dam's middle, how many, and when the last went.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Mendwork {
    next: u32,
    tried: Option<((i32, i32), u8, u32)>,
}

impl Steward {
    /// Send a worker to mend a dam of its own that broke, once the flood it
    /// let go has run off, no enemy it knows of is near, and with `spare`
    /// Grub and `marrow` for the tiles that fell.
    pub(super) fn mend_dam(
        &mut self,
        s: &Sense,
        look: &Look,
        (spare, marrow): (u32, u32),
    ) -> Option<Order> {
        let rivers = s.world.flood().rivers();
        if s.river < RiverUse::Uses || rivers.broken_dams().is_empty() || s.now < self.mendwork.next
        {
            return None;
        }
        self.mendwork.next = s.now + MEND_EVERY;
        if rivers.running() {
            return None;
        }
        let st = s.world.structures()?;
        for d in rivers.broken_dams().iter().filter(|d| d.owner() == s.party) {
            let tries = match self.mendwork.tried {
                Some((at, tries, sent)) if at == d.at() => {
                    if tries >= MEND_TRIES || s.now < sent + MEND_WAIT {
                        continue;
                    }
                    tries
                }
                _ => 0,
            };
            let Some(tile) = (d.tiles().iter().copied()).find(|&h| st.get(h).is_some()) else {
                continue;
            };
            let Some(m) = s.world.dam_mending(s.party, tile) else {
                continue;
            };
            let safe = |&t: &(i32, i32)| {
                spymaster::enemy_army(s).all(|r| r.pos.distance(tile_mid(t)) > MEND_CLEAR)
            };
            if m.refused.is_some() || m.grub > spare || m.marrow > marrow || !m.gap.iter().all(safe)
            {
                continue;
            }
            let w = self.builder_at(s, look, d.at())?;
            self.mendwork.tried = Some((d.at(), tries + 1, s.now));
            let order = Command::Construct {
                regiment: w,
                structure: tile,
            };
            return Some((order, Some(w)));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conquest::testbed::{Bed, CHANNEL, ENEMY, FOOT, HOME, Land, RIVER, WORKER};
    use crate::difficulty::Difficulty;
    use crate::orders::Hands;

    /// A Steward at home with its economy up and running.
    fn steward() -> Steward {
        Steward {
            home: Some(HOME),
            ..Steward::new()
        }
    }

    #[test]
    fn a_dam_bares_a_road_where_no_ford_leads_over() {
        let mut bed = Bed::new(Land::default());
        bed.regiment(0, WORKER, (48, 34));
        bed.look();
        let s = bed.sense(Difficulty::General);
        assert!(!dam_sites(&s, HOME, ENEMY).is_empty(), "a road");
        let mut st = steward();
        let look = st.look(&s).unwrap();
        let order = st.dam(&s, &look, HOME, (5000, 5000));
        assert!(
            matches!(order, Some((Command::DrawLine { .. }, Some(_)))),
            "{order:?}"
        );
        // A bridge already leads over: no use for one.
        let mut bed = Bed::new(Land::default());
        let across = ((48, RIVER.start - 2), (48, RIVER.end + 1));
        bed.line(0, crate::conquest::testbed::BRIDGE, across, 3);
        let s = bed.sense(Difficulty::General);
        assert!(dam_sites(&s, HOME, ENEMY).is_empty());
    }

    #[test]
    fn a_dam_runs_a_moat_fed_below_it_dry() {
        let mut bed = Bed::new(Land::default());
        // A bridge, so a road is no reason for one.
        let across = ((40, RIVER.start - 2), (40, RIVER.end + 1));
        bed.line(0, crate::conquest::testbed::BRIDGE, across, 3);
        bed.line(1, CHANNEL, ((60, RIVER.end + 6), (60, RIVER.end)), 1);
        assert!(bed.world.channels().any(|(_, wet, _)| wet), "fills");
        // Unseen, it says nothing; seen, it is worth a dam above.
        let s = bed.sense(Difficulty::General);
        assert!(!moat_intakes(&s, s.world.flood().rivers()).is_empty());
        assert!(!dam_sites(&s, HOME, ENEMY).is_empty());
        // Fed above the dam it would not run dry.
        let mut bed = Bed::new(Land::default());
        bed.line(0, crate::conquest::testbed::BRIDGE, across, 3);
        bed.line(1, CHANNEL, ((20, RIVER.end + 6), (20, RIVER.end)), 1);
        assert!(dam_sites(&bed.sense(Difficulty::General), HOME, ENEMY).is_empty());
    }

    #[test]
    fn the_spillway_stays_shut_while_its_own_army_crosses_the_bared_bed() {
        let mut bed = Bed::new(Land::default());
        bed.dam_at(0, 20);
        let mut waited = 0;
        while !bed.world.flood().rivers().dam_loaded(0) {
            bed.run(10);
            waited += 10;
            assert!(waited < 1200, "never loaded");
        }
        assert!(bed.world.flood().rivers().bared(50, 45));
        for x in [48, 52, 56, 60] {
            bed.regiment(1, FOOT, (x, 45));
        }
        let opens = |bed: &Bed| {
            let s = bed.sense(Difficulty::General);
            let mut st = steward();
            let look = st.look(&s).unwrap();
            let mut clicks = Hands::new(0, 0, 60, 3.0);
            clicks.refresh(s.now);
            st.work_the_dams(&s, &mut clicks, &look).is_some()
        };
        assert!(opens(&bed), "on an army on the bed");
        // Three of its own on their way over it, still on the bank.
        let men = [66, 70, 74].map(|x| bed.regiment(0, FOOT, (x, 38)));
        assert!(opens(&bed));
        let over = crate::perception::to_fx_vec(Vec2::new(70.5, 60.5));
        for regiment in men {
            bed.order(
                0,
                Command::MoveTo {
                    regiment,
                    target: over,
                    facing: None,
                    files: 0,
                    pace: gc_fixed::Fx::ZERO,
                    brigade: 0,
                },
            );
        }
        bed.run(1);
        assert!(!opens(&bed), "{:?}", bed.world.route(men[0]));
    }

    #[test]
    fn a_broken_dam_is_mended_when_no_enemy_is_near() {
        let mut bed = Bed::new(Land::default());
        bed.dam_at(0, 40);
        bed.breach((40, 45));
        assert_eq!(bed.world.flood().rivers().broken_dams().len(), 1);
        while bed.world.flood().rivers().running() {
            bed.run(5);
        }
        let mends = |bed: &Bed, spare| {
            let s = bed.sense(Difficulty::General);
            let mut st = steward();
            let look = st.look(&s).unwrap();
            st.mend_dam(&s, &look, (spare, 0))
        };
        assert!(mends(&bed, 5).is_none(), "too dear");
        let order = mends(&bed, 5000);
        let Some((order @ Command::Construct { .. }, Some(_))) = order else {
            panic!("{order:?}");
        };
        bed.regiment(1, FOOT, (44, 52));
        assert!(mends(&bed, 5000).is_none(), "an enemy at the gap");
        assert!(bed.order(0, order), "and the world takes it");
        assert!(bed.world.flood().rivers().broken_dams().is_empty());
    }
}
