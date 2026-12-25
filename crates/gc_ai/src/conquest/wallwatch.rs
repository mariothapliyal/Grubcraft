//! Holding its own walls (docs/26-fortifications.md, "Holding a wall, and
//! losing it"): the Marshal's part in it.
//!
//! - **A hole.** With enemies about a gap in its wall, or where a piece of
//!   it fell, spears stand on Hold a little way behind it facing out, with
//!   archers behind them (Veteran and up).
//! - **Enemies up by a gate.** Wall men, else foot from the reserve, go and
//!   fight them along the wall before they have it winched open (General
//!   and up).
//! - **A wall that is lost.** Its men fall back at one order, in good
//!   order, and nobody is sent back up there for a while (General and up).
//!
//! It looks every [`LOOK_EVERY`] ticks; with no walls it does nothing.

use gc_sim::breaches::Wear;
use gc_sim::manning::withdraw::Refuge;
use gc_sim::nav::Load;
use gc_sim::structures::StructureHandle;
use gc_sim::{Command, RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::spymaster::{fights, foes_in_sight};
use super::walls::{self, Hole, Holes, Piece};
use super::{Sense, march_load};
use crate::orders::{Act, Orders, Want};
use crate::perception::{Class, Seen};

/// How often it looks its walls over.
const LOOK_EVERY: u32 = 2 * TICKS_PER_SECOND;
/// Enemies this near a hole are a threat to it, tiles.
const THREAT: f32 = 22.0;
/// How far off those who go to hold one may be, tiles.
const POST_REACH: f32 = 40.0;
/// How many holes it holds at once, and how far apart two are to count as
/// two, tiles.
const HOLES: usize = 2;
const HOLES_APART: f32 = 8.0;
/// How far behind a hole's middle the spears' front stands, and the
/// archers' middle, tiles. (Nearer, a block narrows to a column to fit the
/// hole.)
const SPEARS_BACK: f32 = 2.5;
const ARCHERS_BACK: f32 = 8.0;
/// How long a post is kept once its hole is shut or the enemy is gone.
const POST_KEPT: u32 = 10 * TICKS_PER_SECOND;
/// How long a Hold it ordered has to show.
const HOLD_WAIT: u32 = 3 * TICKS_PER_SECOND;
/// One worn below this share of its soldiers holds nothing.
const FIT: f32 = 0.35;
/// A piece this near one of its gates is by it, tiles.
const BY_GATE: f32 = 8.0;
/// How many go to take a stretch by a gate back, how far off they may be,
/// tiles.
const RETAKERS: usize = 2;
const RETAKE_REACH: f32 = 30.0;
/// How long one has to get up before it is sent again.
const AGAIN: u32 = 20 * TICKS_PER_SECOND;
/// Fighters this near a wall's men are in the fight for it, tiles.
const FIGHT: f32 = 25.0;
/// A hole or worn piece this near its men endangers them, tiles.
const NEAR_MEN: f32 = 6.0;
/// How many times its supply the enemy's must be for it to leave a wall
/// that is seized, holed, and failing.
const SEIZED: f32 = 1.0;
const HOLED: f32 = 1.5;
const FAILING: f32 = 3.0;
/// How long those falling back are left to it, and how long nobody is sent
/// up within how many tiles of where the wall was lost.
const FALLING_BACK: u32 = 40 * TICKS_PER_SECOND;
const LOST_FOR: u32 = 90 * TICKS_PER_SECOND;
const LOST_REACH: f32 = 14.0;
/// Its orders' priority.
const PRIORITY: u8 = 4;

/// A regiment's place behind a hole.
#[derive(Clone, Copy, Debug)]
struct Post {
    regiment: RegimentHandle,
    /// The hole's tile, and when it was last threatened.
    hole: (i32, i32),
    since: u32,
    to: Vec2,
    face: Vec2,
    archers: bool,
    /// When it was last told to hold.
    told: Option<u32>,
}

/// The Marshal's watch over its walls.
#[derive(Clone, Debug, Default)]
pub struct Wallwatch {
    next_look: u32,
    holes: Holes,
    posts: Vec<Post>,
    /// Regiments sent to take back a stretch by a gate, the piece each goes
    /// for, and when it was sent.
    retaking: Vec<(RegimentHandle, StructureHandle, u32)>,
    /// Regiments falling back, and till when they are left to it.
    leaving: Vec<(RegimentHandle, u32)>,
    /// Where a wall was lost, and till when nobody goes up there.
    lost: Vec<(Vec2, u32)>,
}

impl Wallwatch {
    /// Whether it has regiment `h` in hand.
    pub fn holds(&self, h: RegimentHandle) -> bool {
        self.posts.iter().any(|p| p.regiment == h)
            || self.retaking.iter().any(|r| r.0 == h)
            || self.leaving.iter().any(|l| l.0 == h)
    }

    /// Whether regiment `h` is falling back from a wall.
    pub fn falls_back(&self, h: RegimentHandle) -> bool {
        self.leaving.iter().any(|l| l.0 == h)
    }

    /// Whether the wall at `p` was lost a short while ago.
    pub fn lost(&self, p: Vec2, now: u32) -> bool {
        (self.lost.iter()).any(|&(at, until)| now < until && at.distance(p) <= LOST_REACH)
    }

    /// Those done falling back who stand on a wall of their own: they man
    /// it from here on.
    pub fn back(&mut self, s: &Sense) -> Vec<(RegimentHandle, StructureHandle)> {
        let now = s.now;
        let done = (self.leaving.iter())
            .filter(|l| now >= l.1 && walls::on_own_wall(s, l.0))
            .filter_map(|l| Some((l.0, *s.world.wall_tiles(l.0).first()?)))
            .collect();
        self.leaving.retain(|l| now < l.1);
        done
    }

    /// Look the walls round `home` over and choose who of `army` does what
    /// about them. What it decided, for the journal.
    pub fn look(
        &mut self,
        s: &Sense,
        army: &[&Seen],
        home: Option<Vec2>,
        orders: &mut Orders,
    ) -> Vec<String> {
        let mut notes = Vec::new();
        let Some(home) = home else { return notes };
        if !walls::uses(s) || s.now < self.next_look {
            return notes;
        }
        self.next_look = s.now + LOOK_EVERY;
        self.lost.retain(|l| s.now < l.1);
        let own = walls::own(s);
        let holes = self.holes.look(s, &own, home);
        if own.is_empty() && holes.is_empty() {
            self.posts.clear();
            self.retaking.clear();
            return notes;
        }
        let foes: Vec<&Seen> = foes_in_sight(s).collect();
        if walls::masters(s) {
            self.leave(s, &own, &holes, &foes, orders, &mut notes);
            self.take_back(s, &own, &foes, army, &mut notes);
        }
        self.hold(s, &holes, &foes, army, &mut notes);
        notes
    }

    /// Fall back from a wall that is lost.
    fn leave(
        &mut self,
        s: &Sense,
        own: &[Piece],
        holes: &[Hole],
        foes: &[&Seen],
        orders: &mut Orders,
        notes: &mut Vec<String>,
    ) {
        if foes.is_empty() {
            return;
        }
        let friends: Vec<&Seen> = (s.view.regiments.iter())
            .filter(|o| !s.view.rival(s.party, o.owner) && !s.view.hostile(s.party, o.owner))
            .filter(|o| fights(s, o) && !o.broken())
            .collect();
        for r in s.view.regiments.iter().filter(|r| r.owner == s.party) {
            if self.leaving.iter().any(|l| l.0 == r.handle) || !walls::on_own_wall(s, r.handle) {
                continue;
            }
            let held = s.world.wall_tiles(r.handle);
            let stood: Vec<&Piece> = own.iter().filter(|p| held.contains(&p.handle)).collect();
            let Some(first) = stood.first() else {
                continue;
            };
            let near = |p: Vec2| stood.iter().any(|q| q.at.distance(p) <= NEAR_MEN);
            let about = |r: &&&Seen| stood.iter().any(|q| q.at.distance(r.pos) <= FIGHT);
            let up = |g: &Piece| foes.iter().any(|f| stands_by(s, own, f, g));
            // How many times its own strength the enemy's must be.
            let odds = if own.iter().any(|g| g.gate && g.open && near(g.at) && up(g)) {
                SEIZED
            } else if holes.iter().any(|h| near(h.at)) {
                HOLED
            } else if (own.iter()).any(|p| p.wear >= Wear::Bare && !p.gate && near(p.at)) {
                FAILING
            } else {
                continue;
            };
            let theirs = s.kit.supply_of(foes.iter().filter(about).copied());
            let ours = s.kit.supply_of(friends.iter().filter(about).copied());
            if theirs < odds * ours {
                continue;
            }
            let Some((men, refuge)) = s.world.fall_back_from(s.party, first.handle) else {
                continue;
            };
            let structure = first.handle;
            if !orders.give(s.now, Command::LeaveWall { structure }) {
                return;
            }
            let until = s.now + FALLING_BACK;
            for &m in &men {
                if let Some(m) = s.view.get(m) {
                    self.lost.push((m.pos, s.now + LOST_FOR));
                }
                self.posts.retain(|p| p.regiment != m);
                self.retaking.retain(|t| t.0 != m);
                self.leaving.retain(|l| l.0 != m);
                self.leaving.push((m, until));
            }
            let to = match refuge {
                Refuge::Wall(_) => "the next wall",
                Refuge::Keep(_) => "the keep",
            };
            notes.push(format!("The wall is lost: falling back to {to}"));
        }
    }

    /// Send foot against enemies up on its wall by one of its gates.
    fn take_back(
        &mut self,
        s: &Sense,
        own: &[Piece],
        foes: &[&Seen],
        army: &[&Seen],
        notes: &mut Vec<String>,
    ) {
        let was = self.retaking.len();
        // The piece by a gate the first of them holds.
        let seized = (foes.iter())
            .filter(|f| s.world.on_wall(f.handle))
            .find_map(|f| {
                let held = s.world.wall_tiles(f.handle);
                (own.iter().filter(|p| held.contains(&p.handle)))
                    .flat_map(|p| own.iter().filter(|g| g.gate).map(move |g| (p, g)))
                    .filter(|(p, g)| p.at.distance(g.at) <= BY_GATE)
                    .min_by(|a, b| {
                        let d = |(p, g): &(&Piece, &Piece)| p.at.distance(g.at);
                        d(a).total_cmp(&d(b))
                    })
            });
        let Some((piece, _)) = seized else {
            self.retaking.clear();
            return;
        };
        let taken: Vec<StructureHandle> = (foes.iter())
            .flat_map(|f| s.world.wall_tiles(f.handle).iter().copied())
            .collect();
        // (On the ground still, one goes up the nearest stretch of the same
        // wall nobody else holds, and from there along it.)
        let way = walls::along(own, &[piece.handle]);
        let up = (way.iter().map(|&i| own[i].handle)).find(|h| !taken.contains(h));
        let goes_for = |r: &Seen| {
            if walls::on_own_wall(s, r.handle) {
                Some(piece.handle)
            } else {
                up
            }
        };
        let fit = |r: &Seen| r.strength() >= FIT && !r.broken();
        (self.retaking).retain(|t| s.view.get(t.0).is_some_and(fit));
        for t in &mut self.retaking {
            if let Some(to) = s.view.get(t.0).and_then(goes_for) {
                t.1 = to;
            }
        }
        // Wall men first, then the nearest.
        let mut men: Vec<&Seen> = (army.iter().copied())
            .filter(|r| r.pos.distance(piece.at) <= RETAKE_REACH && !r.engaged && fit(r))
            .filter(|r| s.view.unit(r).class != Class::Ranged)
            .filter(|r| !self.leaving.iter().any(|l| l.0 == r.handle))
            .filter(|r| !self.retaking.iter().any(|t| t.0 == r.handle))
            .collect();
        men.sort_by(|a, b| {
            (!walls::on_own_wall(s, a.handle))
                .cmp(&!walls::on_own_wall(s, b.handle))
                .then_with(|| (a.pos.distance(piece.at)).total_cmp(&b.pos.distance(piece.at)))
        });
        for r in men {
            if self.retaking.len() >= RETAKERS {
                break;
            }
            let Some(to) = goes_for(r) else { continue };
            if s.world.man_check(r.handle, to).is_ok() {
                self.posts.retain(|p| p.regiment != r.handle);
                self.retaking.push((r.handle, to, s.now));
            }
        }
        if was == 0 && !self.retaking.is_empty() {
            notes.push("Enemies on our wall by the gate: up to throw them off".to_string());
        }
    }

    /// Keep spears and archers behind the holes enemies are near.
    fn hold(
        &mut self,
        s: &Sense,
        holes: &[Hole],
        foes: &[&Seen],
        army: &[&Seen],
        notes: &mut Vec<String>,
    ) {
        if holes.is_empty() && self.posts.is_empty() {
            return;
        }
        let threat = |h: &Hole| {
            (foes.iter().map(|f| f.pos.distance(h.at)))
                .filter(|&d| d <= THREAT)
                .min_by(f32::total_cmp)
        };
        // The most pressing: one held already, then the nearest an enemy.
        let mut pressing: Vec<(bool, f32, &Hole)> = (holes.iter())
            .filter_map(|h| {
                let held = self.posts.iter().any(|p| p.hole == h.tile);
                Some((!held, threat(h)?, h))
            })
            .collect();
        pressing.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        let mut now: Vec<&Hole> = Vec::new();
        for (_, _, h) in pressing {
            if now.len() < HOLES && now.iter().all(|o| o.at.distance(h.at) >= HOLES_APART) {
                now.push(h);
            }
        }
        for p in &mut self.posts {
            if now.iter().any(|h| h.tile == p.hole) {
                p.since = s.now;
            }
        }
        (self.posts).retain(|p| {
            s.now < p.since + POST_KEPT
                && (s.view.get(p.regiment)).is_some_and(|r| r.strength() >= FIT && !r.broken())
        });
        let each = if walls::masters(s) { 2 } else { 1 };
        for h in now {
            let new = !self.posts.iter().any(|p| p.hole == h.tile);
            for archers in [false, true] {
                self.fill(s, h, archers, each, army);
            }
            if new && self.posts.iter().any(|p| p.hole == h.tile) {
                let what = if h.breach { "breach" } else { "gap" };
                notes.push(format!("A {what} in our wall: spears behind it"));
            }
        }
    }

    /// Find those still wanting for `each` places behind hole `h`.
    fn fill(&mut self, s: &Sense, h: &Hole, archers: bool, each: usize, army: &[&Seen]) {
        let there = (self.posts.iter())
            .filter(|p| p.hole == h.tile && p.archers == archers)
            .count();
        if there >= each {
            return;
        }
        let kind = |r: &Seen| match s.view.unit(r).class {
            Class::Ranged => archers,
            // (No ram, nor a monster that fills the way itself.)
            Class::Line => !archers && fights(s, r) && march_load(s, r) == Load::Foot,
            Class::Shock => false,
        };
        let mut men: Vec<&Seen> = (army.iter().copied())
            .filter(|r| kind(r) && !r.engaged && r.strength() >= FIT && !s.world.on_wall(r.handle))
            .filter(|r| r.pos.distance(h.at) <= POST_REACH && !self.holds(r.handle))
            .collect();
        men.sort_by(|a, b| {
            let other = |r: &Seen| !archers && !s.view.unit(r).stats.reach;
            (other(a).cmp(&other(b)))
                .then_with(|| a.pos.distance(h.at).total_cmp(&b.pos.distance(h.at)))
        });
        let side = Vec2::new(-h.out.y, h.out.x);
        for (k, r) in men.into_iter().take(each - there).enumerate() {
            // The first right behind it, the second beside him.
            let beside = match (each, archers, there + k) {
                (1, ..) | (_, false, 0) => 0.0,
                (_, true, 0) => -0.5 * r.width - 0.5,
                (_, true, _) => 0.5 * r.width + 0.5,
                (_, false, _) => r.width + 0.5,
            };
            let back = if archers {
                ARCHERS_BACK
            } else {
                SPEARS_BACK + 0.5 * r.depth
            };
            let to = s.terrain.clamp(h.at - h.out * back + side * beside, 2.0);
            self.posts.push(Post {
                regiment: r.handle,
                hole: h.tile,
                since: s.now,
                to,
                // (The one beside turns in on it.)
                face: match beside == 0.0 || archers {
                    true => h.out,
                    false => (h.at + h.out - to).normalize_or(h.out),
                },
                archers,
                told: None,
            });
        }
    }

    /// The orders of those it has in hand.
    pub fn steer(&mut self, s: &Sense, wants: &mut Vec<Want>, orders: &mut Orders) {
        for p in &mut self.posts {
            let Some(r) = s.view.get(p.regiment) else {
                continue;
            };
            let off = r.pos.distance(p.to);
            // (Pushed back a little, it holds where it is.)
            if r.engaged || r.hold && off <= 5.0 {
                continue;
            }
            if off <= 2.5 && !r.moving && !p.archers {
                if p.told.is_none_or(|t| s.now >= t + HOLD_WAIT) {
                    let hold = Command::Hold {
                        regiment: p.regiment,
                        on: true,
                    };
                    if orders.give(s.now, hold) {
                        p.told = Some(s.now);
                    }
                }
                continue;
            }
            wants.push(Want {
                regiment: p.regiment,
                act: Act::Move {
                    to: p.to,
                    facing: Some(p.face),
                    pace: 0.0,
                    hunt: false,
                },
                priority: PRIORITY,
                group: 0,
            });
        }
        for (regiment, piece, sent) in &mut self.retaking {
            let (regiment, piece) = (*regiment, *piece);
            // (One still not up after a while is sent again: it may have
            // been turned back.)
            if s.world.on_wall(regiment) {
                *sent = s.now;
            } else if s.now >= *sent + AGAIN {
                *sent = s.now;
                orders.forget_landed(regiment, s.now);
            }
            wants.push(Want {
                regiment,
                act: Act::Man(piece),
                priority: PRIORITY,
                group: 0,
            });
        }
    }
}

/// Whether enemy `f` stands on a piece of `own` touching gate `g`.
fn stands_by(s: &Sense, own: &[Piece], f: &Seen, g: &Piece) -> bool {
    s.world.on_wall(f.handle) && {
        let held = s.world.wall_tiles(f.handle);
        (own.iter().filter(|p| held.contains(&p.handle))).any(|p| walls::touch(p.foot, g.foot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conquest::testbed::{ARCHER, Bed, CASTLE, FOOT, HOME, Land, SPEAR, STONE};
    use crate::difficulty::Difficulty;

    /// The wall's row, before player 0's hall, and its gate's first column.
    const ROW: i32 = 36;
    const GATE_X: i32 = 47;

    /// A watch with the orders it gives.
    struct Post0 {
        watch: Wallwatch,
        orders: Orders,
        notes: Vec<String>,
        wants: Vec<Want>,
    }

    impl Post0 {
        fn new() -> Post0 {
            Post0 {
                watch: Wallwatch::default(),
                orders: Orders::new(0, 1, 600),
                notes: Vec::new(),
                wants: Vec::new(),
            }
        }

        /// Watch for `seconds` with every regiment player 0 has.
        fn run(&mut self, bed: &mut Bed, seconds: u32, level: Difficulty) {
            for t in 0..seconds * TICKS_PER_SECOND {
                let mut out = Vec::new();
                {
                    let s = bed.sense(level);
                    if t % TICKS_PER_SECOND == 0 {
                        let army: Vec<&Seen> = (s.view.regiments.iter())
                            .filter(|r| r.owner == 0 && !r.broken())
                            .collect();
                        let notes = self.watch.look(&s, &army, Some(HOME), &mut self.orders);
                        self.notes.extend(notes);
                        self.wants.clear();
                        self.watch.steer(&s, &mut self.wants, &mut self.orders);
                        self.orders.decide(s.view, &mut self.wants);
                    }
                    self.orders.release(s.now, &mut out);
                }
                bed.play(&out);
            }
        }
    }

    #[test]
    fn spears_stand_on_hold_behind_a_gap_with_archers_behind_them() {
        let mut bed = Bed::new(Land::default());
        bed.wall_across(0, STONE, ROW, GATE_X);
        let foot = bed.regiment(0, FOOT, (36, 26));
        let spear = bed.regiment(0, SPEAR, (58, 26));
        let archer = bed.regiment(0, ARCHER, (30, 22));
        bed.run(1);
        let mut w = Post0::new();
        w.run(&mut bed, 3, Difficulty::Veteran);
        // A hole nobody comes near, or none, keeps nobody.
        assert!(![foot, spear, archer].iter().any(|&h| w.watch.holds(h)));
        bed.wear_down(1, (40, ROW), (40, 40), Wear::Gap);
        w.run(&mut bed, 3, Difficulty::Veteran);
        assert!(![foot, spear, archer].iter().any(|&h| w.watch.holds(h)));
        bed.regiment(1, FOOT, (40, 54));
        let mut idle = Post0::new();
        idle.run(&mut bed, 3, Difficulty::Recruit);
        assert!(idle.watch.posts.is_empty() && idle.notes.is_empty());
        w.run(&mut bed, 25, Difficulty::Veteran);
        assert!(w.watch.holds(spear) && w.watch.holds(archer) && !w.watch.holds(foot));
        let r = bed.view.get(spear).unwrap();
        let front = r.pos.y + 0.5 * r.depth;
        assert!((r.pos.x - 40.5).abs() < 1.5, "{r:?}");
        assert!(
            (ROW as f32 - 3.5..ROW as f32 - 0.5).contains(&front),
            "{r:?}"
        );
        assert!(r.hold && r.facing.y > 0.9, "{r:?}");
        assert!(bed.view.get(archer).unwrap().pos.y < r.pos.y - 2.0);
        // Its men are let go when the threat has.
        let foe = (bed.view.regiments.iter()).find(|r| r.owner == 1).unwrap();
        let regiment = foe.handle;
        assert!(bed.order(1, Command::RemoveRegiment { regiment }));
        w.run(&mut bed, 14, Difficulty::Veteran);
        assert!(!w.watch.holds(spear));
    }

    #[test]
    fn a_fallen_tile_is_a_hole_two_regiments_hold() {
        let mut bed = Bed::new(Land::default());
        bed.wall_across(0, STONE, ROW, GATE_X);
        let men = [(36, 26), (58, 26)].map(|at| bed.regiment(0, SPEAR, at));
        bed.regiment(1, FOOT, (40, 54));
        bed.run(1);
        let mut w = Post0::new();
        w.run(&mut bed, 3, Difficulty::General);
        assert!(w.watch.posts.is_empty());
        bed.breach((40, ROW));
        w.run(&mut bed, 4, Difficulty::General);
        assert!(men.iter().all(|&h| w.watch.holds(h)));
        assert!(
            w.notes.iter().any(|n| n.contains("breach")),
            "{:?}",
            w.notes
        );
    }

    /// Enemy foot climb the wall at `x` and hold it.
    fn climbed(bed: &mut Bed, x: i32) -> RegimentHandle {
        let regiment = bed.regiment(1, FOOT, (x, ROW + 4));
        let structure = bed.at((x, ROW)).unwrap();
        assert!(bed.order(
            1,
            Command::Climb {
                regiment,
                structure
            }
        ));
        for _ in 0..60 {
            if bed.world.on_wall(regiment) {
                return regiment;
            }
            bed.run(1);
        }
        panic!("never up");
    }

    #[test]
    fn foot_go_up_against_climbers_by_the_gate() {
        let mut bed = Bed::new(Land::default());
        let gate = bed.wall_across(0, STONE, ROW, GATE_X);
        let men = [(36, 26), (58, 26), (30, 26)].map(|at| bed.regiment(0, SPEAR, at));
        bed.run(1);
        let foe = climbed(&mut bed, 44);
        let mut w = Post0::new();
        w.run(&mut bed, 1, Difficulty::Veteran);
        assert!(w.watch.retaking.is_empty(), "a General's");
        let mut w = Post0::new();
        // (The climbers beat the first man for man and drop stones on those
        // waiting below, so it takes a second regiment.)
        w.run(&mut bed, 90, Difficulty::General);
        assert!(w.notes.iter().any(|n| n.contains("throw them off")));
        assert!(
            !bed.world.on_wall(foe),
            "{:?} {:?}",
            bed.view
                .get(foe)
                .map(|r| (r.pos, r.models, r.engaged, r.morale)),
            men.map(|h| bed.view.get(h).map(|r| (
                r.pos,
                r.models,
                bed.world.on_wall(h),
                r.engaged
            )))
        );
        assert!(!bed.world.structures().unwrap().get(gate).unwrap().open);
        assert!(men.iter().any(|&h| bed.world.on_wall(h)));
    }

    #[test]
    fn men_leave_a_wall_that_is_lost_and_nobody_goes_back_up() {
        let mut bed = Bed::new(Land::default());
        bed.wall_across(0, CASTLE, ROW, GATE_X);
        let man = bed.regiment(0, SPEAR, (40, 30));
        let structure = bed.at((40, ROW)).unwrap();
        let up = Command::ManWall {
            regiment: man,
            structure,
        };
        assert!(bed.order(0, up));
        bed.run(20);
        assert!(bed.world.on_wall(man));
        // One enemy is no reason to go, nor three at a sound wall.
        for x in [36, 44, 52] {
            bed.regiment(1, FOOT, (x, 54));
        }
        let mut w = Post0::new();
        w.run(&mut bed, 5, Difficulty::General);
        assert!(!w.watch.falls_back(man) && bed.world.on_wall(man));
        // (He takes up 24 tiles, from 23.)
        bed.breach((20, ROW));
        let mut v = Post0::new();
        v.run(&mut bed, 1, Difficulty::Veteran);
        assert!(!v.watch.falls_back(man), "a General's");
        w.run(&mut bed, 5, Difficulty::General);
        assert!(w.watch.falls_back(man), "{:?}", w.notes);
        assert!(!bed.world.on_wall(man));
        let s = bed.sense(Difficulty::General);
        assert!(w.watch.lost(Vec2::new(44.5, 36.5), s.now));
        assert!(!w.watch.lost(Vec2::new(90.5, 36.5), s.now));
    }
}
