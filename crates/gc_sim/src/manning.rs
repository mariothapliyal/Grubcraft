//! Manning the walls (docs/26-fortifications.md, "Manning the walls"): a
//! regiment sent onto its side's wall of level 2 or 3, or its gatehouse,
//! walks to the nearest stair (a tower or gate joined to the wall, or an
//! end of it), climbs, and spreads along the walkway in one rank, facing
//! out. A gatehouse is part of the walkway of the raised wall it touches,
//! with room for three soldiers.
//!
//! Up there it is off the walking grid ([`crate::regiments`] `on_wall`):
//! the wall holds it where it stands, melee from the ground can't reach
//! it (nor it the ground), its shooters reach [`WALL_RANGE_PERCENT`] as
//! far and arrows at it do [`WALL_COVER_PERCENT`] of their damage. Any
//! other order brings it down at the foot it climbed from. When a tile it
//! holds falls (or a Choir wall under it loses power) the whole regiment
//! comes down with it into the breach, hurt and in disorder.
//!
//! Foot and archers of an enemy can climb a walkway on ladders
//! ([`LADDER_TICKS`]). Where a defender holds the tile they climbed to,
//! they fight it at the ladder head ([`Regiments`] `climber`): head on, at
//! most [`LADDER_FRONT`] wide, dealing [`LADDER_DAMAGE_PERCENT`] of their
//! damage and taking [`REACH_VS_LADDER_PERCENT`] from spears. Once no
//! defender holds it they spread along the walkway like a regiment
//! manning it, facing in, fight on along it (see [`along`]), and come
//! down inside the walls.

pub mod along;
pub mod withdraw;

use crate::Formation;
use crate::breaches::{BARE_COVER_PERCENT, Wear};
use crate::combat::Block;
use crate::conquest::Conquest;
use crate::nav::Nav;
use crate::regiments::{RegimentHandle, Regiments};
use crate::stances::Stances;
use crate::structures::BuildingId;
use crate::structures::{Refusal, StructureHandle, Work, footprint_centre};
use crate::terrain::Terrain;
use crate::veins::foot_reaches;
use crate::{PlayerId, StateHasher, TICKS_PER_SECOND, UnitStats, Vec};
use gc_fixed::{Angle, Fx, FxVec2};

/// How far shooters on a wall reach, in percent of their range on the
/// ground.
pub const WALL_RANGE_PERCENT: i32 = 120;
/// What arrows do to those on a wall, in percent of their damage.
pub const WALL_COVER_PERCENT: u64 = 50;
/// The most wall tiles one regiment holds.
pub const MAX_HELD: usize = 24;
/// The most regiments on (or making for) the walls at once, every side
/// together.
pub const MAX_HOLDS: usize = 256;
/// Ticks a regiment takes to climb at the foot of the wall.
pub const CLIMB_TICKS: u16 = 3 * TICKS_PER_SECOND as u16;
/// Ticks a regiment takes to climb an enemy's wall on ladders.
pub const LADDER_TICKS: u16 = 3 * CLIMB_TICKS;
/// The most soldiers a side fights with at the head of a ladder.
pub const LADDER_FRONT: u16 = 3;
/// What climbers' blows do at the head of a ladder, in percent.
pub const LADDER_DAMAGE_PERCENT: u64 = 50;
/// What spears and pikes do to climbers, in percent.
pub const REACH_VS_LADDER_PERCENT: u64 = 150;
/// Hit points each soldier on a tile that falls loses.
pub const FALL_HP: u32 = 10;
/// How far each of two ranks on a wide wall stands from its middle.
const RANK_STEP: Fx = Fx::from_raw(1 << 14);
/// How far along a wall a regiment looks for its stair, in tiles.
const STAIR_TILES: usize = 128;
/// The most siege towers at, or making for, the walls at once.
pub(crate) const MAX_DOCKS: usize = 32;

/// Where a regiment sent onto a wall is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Walking to the stair (its [`Work::Man`] job), or to the foot of an
    /// enemy's wall ([`Work::Climb`]).
    Going,
    /// Climbing at the foot: ticks left.
    Climbing(u16),
    /// Up on the walkway.
    Holding,
}

/// One regiment on, or making for, a wall.
#[derive(Clone, Copy, Debug)]
struct Hold {
    regiment: RegimentHandle,
    phase: Phase,
    /// Climbing an enemy's wall on ladders, rather than its own.
    ladder: bool,
    /// The tile it was sent to: it spreads out from there.
    tile: StructureHandle,
    /// Where it stood to climb, and comes down to.
    foot: FxVec2,
    /// Where it was when sent: it faces away from there on the wall.
    from: FxVec2,
    /// Its formation and frontage before it climbed, back when it comes
    /// down.
    formation: Formation,
    frontage: u16,
    /// The pieces it holds, the first `held` of them, and the footprint
    /// of each (to come down where one fell).
    held: u8,
    tiles: [StructureHandle; MAX_HELD],
    at: [[i16; 4]; MAX_HELD],
    /// Going over this docked siege tower rather than up ladders (see
    /// [`crate::siege_kit`]).
    tower: Option<RegimentHandle>,
    /// Fighting along the wall for the first piece it holds, which an enemy
    /// still stands on (see [`along`]).
    along: bool,
    /// Ticks since it last took a step along the wall, or a piece last
    /// changed hands in its fight.
    clock: u16,
    /// The piece it was sent to along the walkway.
    goal: Option<StructureHandle>,
    /// Whether it shoots, and so stands behind a melee regiment on a wall
    /// wide enough for both (see [`crate::Structures::wide`]).
    shoots: bool,
}

/// Where a siege tower sent to a wall is (see [`crate::siege_kit`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DockPhase {
    /// Pushed to the foot of the wall (its [`Work::Climb`] job).
    Going,
    /// At the wall, docking: ticks left.
    Docking(u16),
    /// Docked: foot may go over it.
    Docked,
}

/// A siege tower at, or making for, an enemy's raised wall.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Dock {
    pub(crate) tower: RegimentHandle,
    pub(crate) tile: StructureHandle,
    pub(crate) phase: DockPhase,
    /// Regiments that have gone over it.
    pub(crate) over: u8,
}

/// The regiments on the walls (see the module docs).
#[derive(Clone, Debug, Default)]
pub(crate) struct Manning {
    holds: Vec<Hold>,
    /// Siege towers sent to walls (see [`crate::siege_kit`]).
    pub(crate) docks: Vec<Dock>,
    /// Scratch for [`Conquest::walkway_stretch`], kept so a tick never
    /// allocates.
    stretch: Vec<usize>,
    others: Vec<([i32; 4], usize)>,
    /// Those falling back from a wall (see [`withdraw`]).
    leaving: Vec<withdraw::Withdrawal>,
    /// Scratch for [`Conquest::held_against`], and for those pushed off a
    /// wall in a tick.
    foes: Vec<StructureHandle>,
    off: Vec<RegimentHandle>,
}

impl Manning {
    /// Room for every hold, and scratch for a match of `structures`
    /// buildings.
    pub(crate) fn new(structures: usize) -> Manning {
        Manning {
            holds: Vec::with_capacity(MAX_HOLDS),
            docks: Vec::with_capacity(MAX_DOCKS),
            stretch: Vec::with_capacity(STAIR_TILES),
            others: Vec::with_capacity(structures),
            leaving: Vec::new(),
            foes: Vec::with_capacity(structures),
            off: Vec::with_capacity(MAX_HOLDS),
        }
    }

    /// The hold of regiment slot `r`, if it has one.
    fn find(&self, r: usize) -> Option<usize> {
        self.holds
            .iter()
            .position(|h| h.regiment.index as usize == r)
    }

    /// Whether hold `k`'s regiment has room on wall slot handle `t`: no one
    /// holds it, or on a `wide` one (see [`crate::Structures::wide`]) only one of
    /// its own side of the other kind, shooters behind melee or in front
    /// of them.
    fn has_room(&self, t: StructureHandle, k: usize, wide: bool, regs: &Regiments) -> bool {
        let me = &self.holds[k];
        let owner = regs.owner[me.regiment.index as usize];
        let mut there = (self.holds.iter().enumerate())
            .filter(|&(n, h)| n != k && h.tiles[..usize::from(h.held)].contains(&t))
            .map(|(_, h)| h);
        match (there.next(), there.next()) {
            (None, _) => true,
            (Some(h), None) => {
                wide && h.shoots != me.shoots && regs.owner[h.regiment.index as usize] == owner
            }
            _ => false,
        }
    }

    /// The regiment slot holding wall slot handle `t` against hold `k`'s
    /// (another's, hostile to it), if any.
    fn defender(
        &self,
        t: StructureHandle,
        k: usize,
        regs: &Regiments,
        stances: &Stances,
    ) -> Option<usize> {
        let me = regs.owner[self.holds[k].regiment.index as usize];
        (self.holds.iter().enumerate())
            .filter(|&(n, h)| n != k && h.tiles[..usize::from(h.held)].contains(&t))
            .filter_map(|(_, h)| Some((h.shoots, regs.resolve(h.regiment)?)))
            .filter(|&(_, j)| regs.fights_party(stances, me, j))
            // The front rank before the shooters behind it.
            .min_by_key(|&(shoots, _)| shoots)
            .map(|(_, j)| j)
    }

    /// Each regiment slot standing on wall slot handle `t` and how many of
    /// its soldiers stand on that piece (they spread over the pieces they
    /// hold by their room).
    pub(crate) fn men_on<'a>(
        &'a self,
        t: StructureHandle,
        regs: &'a Regiments,
    ) -> impl Iterator<Item = (usize, u16)> + 'a {
        self.holds.iter().filter_map(move |o| {
            let held = usize::from(o.held);
            let f = o.tiles[..held].iter().position(|&h| h == t)?;
            let r = regs.resolve(o.regiment)?;
            Some((r, on_piece(o, f, regs.models[r]) as u16))
        })
    }

    /// Each regiment slot up on a walkway, with the pieces it holds and how
    /// many of its soldiers stand on each.
    pub(crate) fn holding<'a>(
        &'a self,
        regs: &'a Regiments,
    ) -> impl Iterator<Item = (usize, impl Iterator<Item = (StructureHandle, u16)> + 'a)> + 'a {
        let up = self.holds.iter().filter(|o| o.phase == Phase::Holding);
        up.filter_map(|o| {
            let r = regs.resolve(o.regiment)?;
            let pieces = o.tiles[..usize::from(o.held)].iter().zip(&o.at);
            let models = usize::from(regs.models[r]);
            let room = |a: &[i16; 4]| piece_room(a.map(i32::from));
            let total: usize = (o.at[..usize::from(o.held)].iter()).map(room).sum();
            // (As `on_piece` counts them.)
            let mut before = 0;
            Some((
                r,
                pieces.map(move |(&t, at)| {
                    let up_to = before + room(at);
                    let men = models * up_to / total - models * before / total;
                    before = up_to;
                    (t, men as u16)
                }),
            ))
        })
    }

    /// The tiles regiment `h` holds, if it is on a wall.
    pub(crate) fn tiles_of(&self, h: RegimentHandle) -> &[StructureHandle] {
        self.holds
            .iter()
            .find(|o| o.regiment == h && o.phase == Phase::Holding)
            .map_or(&[], |o| &o.tiles[..usize::from(o.held)])
    }

    pub(crate) fn hash_into(&self, regs: &Regiments, h: &mut StateHasher) {
        for o in &self.holds {
            if regs.resolve(o.regiment).is_none() {
                continue;
            }
            h.u32(o.regiment.index);
            h.u16(o.regiment.generation);
            match o.phase {
                Phase::Going => h.u8(0),
                Phase::Climbing(t) => {
                    h.u8(1);
                    h.u16(t);
                }
                Phase::Holding => h.u8(2),
            }
            h.u8(u8::from(o.ladder) | u8::from(o.along) << 1);
            h.u16(o.clock);
            if let Some(g) = o.goal {
                h.u32(g.index);
                h.u16(g.generation);
            }
            h.u32(o.tile.index);
            h.u16(o.tile.generation);
            h.i32(o.foot.x.raw());
            h.i32(o.foot.y.raw());
            h.i32(o.from.x.raw());
            h.i32(o.from.y.raw());
            h.u8(o.formation as u8);
            h.u16(o.frontage);
            h.u8(o.held);
            for t in &o.tiles[..usize::from(o.held)] {
                h.u32(t.index);
                h.u16(t.generation);
            }
            for foot in &o.at[..usize::from(o.held)] {
                for &v in foot {
                    h.u16(v as u16);
                }
            }
            match o.tower {
                Some(t) => {
                    h.u8(1);
                    h.u32(t.index);
                    h.u16(t.generation);
                }
                None => h.u8(0),
            }
        }
        for l in &self.leaving {
            l.hash_into(h);
        }
        h.u32(self.docks.len() as u32);
        for d in &self.docks {
            h.u32(d.tower.index);
            h.u16(d.tower.generation);
            h.u32(d.tile.index);
            h.u16(d.tile.generation);
            match d.phase {
                DockPhase::Going => h.u8(0),
                DockPhase::Docking(t) => {
                    h.u8(1);
                    h.u16(t);
                }
                DockPhase::Docked => h.u8(2),
            }
            h.u8(d.over);
        }
    }
}

impl Conquest {
    /// Whether regiment slot `r`, `player`'s, may go onto wall tile `h`,
    /// and the tile's slot: `player`'s finished wall with a walkway (level
    /// 2 or 3), powered if it needs power, and a regiment that mans walls
    /// (see [`crate::ConquestUnit::mans_walls`]), steady and not fighting.
    pub(crate) fn man_check(
        &self,
        player: PlayerId,
        r: usize,
        regs: &Regiments,
        h: StructureHandle,
    ) -> Result<usize, Refusal> {
        let i = self.structures.usable(h, player).ok_or(Refusal::Unknown)?;
        self.walkway_check(i, r, regs)
    }

    /// Whether regiment slot `r` may go onto wall slot `i`, whoever's it
    /// is: a finished wall with a walkway, powered if it needs power, and
    /// a regiment that mans walls, steady and not fighting. `i` if so.
    fn walkway_check(&self, i: usize, r: usize, regs: &Regiments) -> Result<usize, Refusal> {
        if !self.unit(regs.unit[r]).mans_walls {
            return Err(Refusal::Unknown);
        }
        self.onto_wall_check(i, r, regs)?;
        if self.manning.find(r).is_none() && self.manning.holds.len() >= MAX_HOLDS {
            return Err(Refusal::NoRoom);
        }
        Ok(i)
    }

    /// `player` sends regiment slot `r` onto wall tile `h` (see
    /// [`Conquest::man_check`]): off whatever wall it was on, it goes to
    /// the nearest stair to climb.
    pub(crate) fn man_wall(
        &mut self,
        player: PlayerId,
        r: usize,
        h: StructureHandle,
        regs: &mut Regiments,
        units: &[UnitStats],
        nav: &Nav,
    ) -> bool {
        if self.man_check(player, r, regs, h).is_err() {
            return false;
        }
        if !self.go_along(r, h, regs) {
            self.set_off(r, h, false, None, regs, units, nav);
        }
        true
    }

    /// Regiment slot `r` sets off for wall tile `h` (checked): off
    /// whatever wall it was on, it leaves its work and walks to the
    /// nearest stair, or for `ladder`s to the tile itself, a hold going.
    #[allow(clippy::too_many_arguments)]
    fn set_off(
        &mut self,
        r: usize,
        h: StructureHandle,
        ladder: bool,
        tower: Option<RegimentHandle>,
        regs: &mut Regiments,
        units: &[UnitStats],
        nav: &Nav,
    ) {
        if let Some(k) = self.manning.find(r) {
            let foot = self.manning.holds[k].foot;
            self.come_down(k, foot, regs, units, nav);
        }
        self.stop_work(r);
        let (to, work) = match self.structures.resolve(h) {
            Some(i) if !ladder => (self.stair(i, regs.position[r]), Work::Man),
            Some(_) => (h, Work::Climb),
            None => return,
        };
        self.structures.send(regs, r, to, work);
        // (An order, as any other, lifts Hold.)
        regs.hold[r] = false;
        self.manning.holds.push(Hold {
            regiment: regs.handle(r),
            phase: Phase::Going,
            ladder,
            tile: h,
            foot: regs.position[r],
            from: regs.position[r],
            formation: regs.formation[r],
            frontage: regs.frontage[r],
            held: 0,
            tiles: [h; MAX_HELD],
            at: [[0; 4]; MAX_HELD],
            tower,
            along: false,
            clock: 0,
            goal: None,
            shoots: units[usize::from(regs.unit[r])].range > Fx::ZERO,
        });
    }

    /// Whether regiment slot `r` may climb wall tile `h` on ladders, and
    /// the tile's slot: as [`Conquest::man_check`], but anyone's wall (the
    /// caller checks the owner is hostile, and seen).
    pub(crate) fn climb_check(
        &self,
        r: usize,
        regs: &Regiments,
        h: StructureHandle,
    ) -> Result<usize, Refusal> {
        let i = self.structures.resolve(h).ok_or(Refusal::Unknown)?;
        if self.unit(regs.unit[r]).engine == Some(crate::siege_kit::Engine::Tower) {
            return self.dock_check(i, r, regs);
        }
        self.walkway_check(i, r, regs)
    }

    /// [`Conquest::climb_check`] of wall tile `h`, which is gone without
    /// regiment slot `r`'s side knowing: answered as the side last knew it,
    /// so that asking doesn't tell. Sent up it, the regiment marches there.
    pub(crate) fn climb_remembered(
        &self,
        r: usize,
        regs: &Regiments,
        h: StructureHandle,
    ) -> Result<(), Refusal> {
        use crate::structures::{GATE, Role};
        let s = &self.structures;
        let v = (s.recall(regs.owner[r], h)).ok_or(Refusal::Unknown)?;
        let stats = &s.buildings()[usize::from(v.building)];
        let unit = self.unit(regs.unit[r]);
        let tower = unit.engine == Some(crate::siege_kit::Engine::Tower);
        if tower && !s.in_siege() {
            return Err(Refusal::NoBuildings);
        }
        let wall = stats.role == Role::Wall || stats.flags & GATE != 0;
        if !(tower || unit.mans_walls) || !wall {
            return Err(Refusal::Unknown);
        }
        if stats.upgrades_from.is_none() {
            return Err(Refusal::NoWalkway);
        }
        if !v.finished() || regs.morale_state[r].broken() || regs.engaged[r].is_some() {
            return Err(Refusal::Busy);
        }
        Ok(())
    }

    /// Regiment slot `r` goes to climb enemy wall tile `h` on ladders (see
    /// [`Conquest::climb_check`]), off whatever wall it was on.
    pub(crate) fn climb_wall(
        &mut self,
        r: usize,
        h: StructureHandle,
        regs: &mut Regiments,
        units: &[UnitStats],
        nav: &Nav,
    ) -> bool {
        if self.climb_check(r, regs, h).is_err() {
            return false;
        }
        if self.unit(regs.unit[r]).engine == Some(crate::siege_kit::Engine::Tower) {
            self.send_tower(r, h, regs, units, nav);
            return true;
        }
        if self.go_along(r, h, regs) {
            return true;
        }
        // Over a docked siege tower of its side near that tile, if one has
        // room left (see `siege_kit`).
        let tower = self.tower_for(r, h, regs);
        self.set_off(r, h, true, tower, regs, units, nav);
        true
    }

    /// The docked siege tower of regiment slot `r`'s side whose tile is
    /// within [`crate::siege_kit::TOWER_REACH_TILES`] of wall tile `h` and
    /// that has room for one more regiment to go over, if any.
    fn tower_for(&self, r: usize, h: StructureHandle, regs: &Regiments) -> Option<RegimentHandle> {
        use crate::siege_kit::{TOWER_REACH_TILES, TOWER_REGIMENTS};
        let s = &self.structures;
        let foot = s.footprint(s.resolve(h)?);
        let me = regs.owner[r];
        self.manning.docks.iter().find_map(|d| {
            let t = regs.resolve(d.tower)?;
            let at = s.resolve(d.tile)?;
            let going = (self.manning.holds.iter())
                .filter(|o| o.tower == Some(d.tower) && o.phase != Phase::Holding)
                .count();
            let room = usize::from(d.over) + going < usize::from(TOWER_REGIMENTS);
            // Only its owner's own regiments go over it (so a Phase Arch
            // carries the Choir's foot alone).
            let ours = regs.owner[t] == me;
            (d.phase == DockPhase::Docked
                && room
                && ours
                && foot_reaches(s.footprint(at), foot, TOWER_REACH_TILES as u8))
            .then_some(d.tower)
        })
    }

    /// What manning a wall and docking at one share: wall slot `i` is a
    /// finished wall piece with a walkway, powered if it needs power, and
    /// regiment slot `r` is steady and not fighting.
    fn onto_wall_check(&self, i: usize, r: usize, regs: &Regiments) -> Result<(), Refusal> {
        let s = &self.structures;
        if !s.wall_piece(i) {
            return Err(Refusal::Unknown);
        }
        if !s.walkway(i) {
            return Err(Refusal::NoWalkway);
        }
        if !s.finished(i) {
            return Err(Refusal::Busy);
        }
        if !s.powered(i) {
            return Err(Refusal::Unpowered);
        }
        if regs.morale_state[r].broken() || regs.engaged[r].is_some() {
            return Err(Refusal::Busy);
        }
        Ok(())
    }

    /// Whether siege tower slot `r` may dock at wall slot `i` (see
    /// [`crate::siege_kit`]): in a Siege, a finished raised wall or
    /// gatehouse, powered if it needs power, and a tower steady and not
    /// fighting. `i` if so.
    fn dock_check(&self, i: usize, r: usize, regs: &Regiments) -> Result<usize, Refusal> {
        let s = &self.structures;
        if !s.in_siege() {
            return Err(Refusal::NoBuildings);
        }
        self.onto_wall_check(i, r, regs)?;
        let mine = self
            .manning
            .docks
            .iter()
            .any(|d| d.tower.index as usize == r);
        if !mine && self.manning.docks.len() >= MAX_DOCKS {
            return Err(Refusal::NoRoom);
        }
        Ok(i)
    }

    /// Siege tower slot `r` (checked) is pushed to wall tile `h` to dock,
    /// off whatever it was doing.
    fn send_tower(
        &mut self,
        r: usize,
        h: StructureHandle,
        regs: &mut Regiments,
        units: &[UnitStats],
        nav: &Nav,
    ) {
        if let Some(k) = self.manning.find(r) {
            let foot = self.manning.holds[k].foot;
            self.come_down(k, foot, regs, units, nav);
        }
        self.manning.docks.retain(|d| d.tower.index as usize != r);
        self.stop_work(r);
        self.structures.send(regs, r, h, Work::Climb);
        self.manning.docks.push(Dock {
            tower: regs.handle(r),
            tile: h,
            phase: DockPhase::Going,
            over: 0,
        });
    }

    /// One tick of the siege towers sent to walls: one at the foot of its
    /// wall docks if the ground before it is clear, a docking one counts
    /// down, and one given another order, broken, or whose wall fell is
    /// gone from the wall (see [`crate::siege_kit`]).
    fn work_docks(&mut self, regs: &Regiments, terrain: &Terrain) {
        let (s, docks) = (&self.structures, &mut self.manning.docks);
        docks.retain_mut(|d| {
            let Some(r) = regs.resolve(d.tower) else {
                return false;
            };
            let Some(i) = s.resolve(d.tile) else {
                return false;
            };
            if regs.morale_state[r].broken() || regs.engaged[r].is_some() {
                return false;
            }
            match d.phase {
                DockPhase::Going => {
                    if s.climbed.contains(&d.tower) {
                        let wall =
                            crate::structures::nearest_point(s.footprint(i), regs.position[r]);
                        if !crate::siege_kit::clear_to_dock(terrain, regs.position[r], wall) {
                            return false;
                        }
                        d.phase = DockPhase::Docking(crate::siege_kit::DOCK_TICKS);
                        true
                    } else {
                        s.job_of(regs, r).is_some_and(|(_, w)| w == Work::Climb)
                    }
                }
                _ if regs.target[r].is_some() || s.job_of(regs, r).is_some() => false,
                DockPhase::Docking(left) => {
                    let left = left.saturating_sub(regs.steps(r));
                    d.phase = if left == 0 {
                        DockPhase::Docked
                    } else {
                        DockPhase::Docking(left)
                    };
                    true
                }
                DockPhase::Docked => true,
            }
        });
    }

    /// The walkway joined to wall slot `i` (its owner's, or in a Siege its
    /// side's, finished and powered), into
    /// the scratch list, which is taken: give it back with
    /// [`Conquest::give_back`].
    fn walkway_stretch(&mut self, i: usize) -> Vec<usize> {
        self.stretch_but(i, &[])
    }

    /// [`Conquest::walkway_stretch`] as far as the pieces in `but` cut it.
    fn stretch_but(&mut self, i: usize, but: &[StructureHandle]) -> Vec<usize> {
        let (s, m) = (&self.structures, &mut self.manning);
        let owner = s.owner_of(i);
        let walk = |j: usize| s.walkable_by(j, owner) && !but.contains(&s.handle(j));
        s.stretch(i, walk, STAIR_TILES, &mut m.stretch, &mut m.others);
        core::mem::take(&mut m.stretch)
    }

    /// [`Conquest::walkway_stretch`] from piece `h`, for asking from outside
    /// a tick.
    pub(crate) fn walkway_from(&self, h: StructureHandle) -> Vec<StructureHandle> {
        let s = &self.structures;
        let Some(i) = s.resolve(h) else {
            return Vec::new();
        };
        let (owner, mut out) = (s.owner_of(i), Vec::new());
        let walk = |j: usize| s.walkable_by(j, owner);
        s.stretch(i, walk, STAIR_TILES, &mut out, &mut Vec::new());
        out.into_iter().map(|j| s.handle(j)).collect()
    }

    fn give_back(&mut self, stretch: Vec<usize>) {
        self.manning.stretch = stretch;
    }

    /// The building nearest `here` to climb wall slot `i` from: a finished
    /// tower or gate of its owner's (or side's) touching the stretch of walkway it is
    /// on, or an end of that stretch; failing both (a closed ring), `i`.
    fn stair(&mut self, i: usize, here: FxVec2) -> StructureHandle {
        let stretch = self.walkway_stretch(i);
        let s = &self.structures;
        let owner = s.owner_of(i);
        let mut best: Option<(Fx, usize)> = None;
        let mut consider = |j: usize| {
            let gap = (s.centre(j) - here).length();
            if best.is_none_or(|(g, b)| (gap, j) < (g, b)) {
                best = Some((gap, j));
            }
        };
        // Towers and gates joined to the wall.
        for j in s.standing() {
            if s.shares(s.owner_of(j), owner)
                && s.finished(j)
                && (s.is_tower(j) || s.is_gate(j))
                && (stretch.iter()).any(|&t| foot_reaches(s.footprint(j), s.footprint(t), 0))
            {
                consider(j);
            }
        }
        // The ends of the stretch: tiles touching at most one other of it.
        for &t in &stretch {
            let touching = (stretch.iter())
                .filter(|&&o| o != t && foot_reaches(s.footprint(o), s.footprint(t), 0))
                .count();
            if touching <= 1 {
                consider(t);
            }
        }
        let stair = s.handle(best.map_or(i, |(_, j)| j));
        self.give_back(stretch);
        stair
    }

    /// Before anyone moves this tick: a regiment on a wall that was given
    /// another order (to move, attack a building, fall back or work) comes
    /// down at its foot first, so it plans its way from there (as does a
    /// melee one sent to attack a regiment on the ground); one that broke
    /// runs from there. A regiment climbing that was given another order
    /// (an attack too) stays on the ground. Read after the orders, rather than by
    /// each order, so no kind of order (a power's, say) leaves one up.
    pub(crate) fn release_held(&mut self, regs: &mut Regiments, units: &[UnitStats], nav: &Nav) {
        self.manning
            .holds
            .retain(|o| regs.resolve(o.regiment).is_some());
        let mut k = 0;
        while k < self.manning.holds.len() {
            let (regiment, phase, foot) = {
                let o = &self.manning.holds[k];
                (o.regiment, o.phase, o.foot)
            };
            let r = regiment.index as usize;
            let ordered =
                regs.target[r].is_some() || regs.falling_back[r] > 0 || self.has_job(regs, r);
            let attack = regs.attack_target[r].and_then(|t| regs.resolve(t));
            // Up there, only shooters can strike at a regiment below.
            let melee = units[regs.unit[r] as usize].range.raw() == 0;
            let reach_down = attack.is_some_and(|j| melee && !regs.on_wall[j]);
            match phase {
                Phase::Holding if ordered || reach_down || regs.morale_state[r].broken() => {
                    self.come_down(k, foot, regs, units, nav);
                }
                Phase::Climbing(_) if ordered || attack.is_some() => {
                    self.manning.holds.remove(k);
                }
                _ => k += 1,
            }
        }
    }

    /// One tick of the regiments on the walls, after the buildings: those
    /// at the foot of their stair climb, those done climbing spread along
    /// the walkway, and those whose tiles fell come down with them.
    pub(crate) fn man_walls(
        &mut self,
        regs: &mut Regiments,
        units: &[UnitStats],
        nav: &Nav,
        stances: &Stances,
        terrain: &Terrain,
        tick: u32,
    ) {
        self.work_docks(regs, terrain);
        let mut off = core::mem::take(&mut self.manning.off);
        off.clear();
        self.manning
            .holds
            .retain(|o| regs.resolve(o.regiment).is_some());
        let mut k = 0;
        while k < self.manning.holds.len() {
            let (regiment, phase, ladder) = {
                let o = &self.manning.holds[k];
                (o.regiment, o.phase, o.ladder)
            };
            let r = regiment.index as usize;
            let work = if ladder { Work::Climb } else { Work::Man };
            match phase {
                Phase::Going => {
                    // Over a docked siege tower it climbs as up a stair; near
                    // a Phase Arch it phases on from where it stands.
                    let dock = (self.manning.holds[k].tower)
                        .and_then(|t| self.manning.docks.iter().find(|d| d.tower == t))
                        .filter(|d| d.phase == DockPhase::Docked)
                        .copied();
                    let phases = |d: &Dock| {
                        (regs.resolve(d.tower)).is_some_and(|t| {
                            self.unit(regs.unit[t]).kit_twist == crate::siege_kit::KitTwist::Phases
                        })
                    };
                    let phased = dock.is_some_and(|d| {
                        phases(&d)
                            && self
                                .structures
                                .resolve(self.manning.holds[k].tile)
                                .is_some_and(|i| {
                                    crate::veins::within(
                                        self.structures.footprint(i),
                                        regs.position[r],
                                        crate::siege_kit::PHASE_TILES,
                                    )
                                })
                    });
                    if phased {
                        self.structures.stop(r);
                        regs.target[r] = None;
                    }
                    if phased || self.structures.climbed.contains(&regiment) {
                        let hold = &mut self.manning.holds[k];
                        if dock.is_none() {
                            // The tower is gone: up the ladders after all.
                            hold.tower = None;
                        }
                        hold.phase = Phase::Climbing(match (ladder, dock) {
                            (true, None) => LADDER_TICKS,
                            _ => CLIMB_TICKS,
                        });
                        hold.foot = regs.position[r];
                    } else if self
                        .structures
                        .job_of(regs, r)
                        .is_none_or(|(_, w)| w != work)
                    {
                        // Given another order, routed, or no way there.
                        self.manning.holds.remove(k);
                        continue;
                    }
                }
                Phase::Climbing(left) => {
                    if regs.engaged[r].is_some() || regs.morale_state[r].broken() {
                        // Caught at the foot: it fights where it stands.
                        self.manning.holds.remove(k);
                        continue;
                    }
                    let left = left.saturating_sub(regs.steps(r));
                    if left > 0 {
                        self.manning.holds[k].phase = Phase::Climbing(left);
                        k += 1;
                        continue;
                    }
                    let up = if ladder {
                        self.top(k, r, regs, units, stances)
                    } else {
                        self.mount(k, r, regs, stances)
                    };
                    if !up {
                        // No room left on that wall.
                        self.manning.holds.remove(k);
                        continue;
                    }
                    // Another regiment over its siege tower.
                    if let Some(t) = self.manning.holds[k].tower
                        && let Some(d) = self.manning.docks.iter_mut().find(|d| d.tower == t)
                    {
                        d.over = d.over.saturating_add(1);
                    }
                }
                Phase::Holding => {
                    let s = &self.structures;
                    let o = &self.manning.holds[k];
                    let held = &o.tiles[..usize::from(o.held)];
                    if held.is_empty() {
                        // Pushed off its last piece this tick: see `push_off`.
                        k += 1;
                        continue;
                    }
                    let fell = held
                        .iter()
                        .position(|&t| s.resolve(t).is_none_or(|j| !s.powered(j)));
                    let gap = |&t: &StructureHandle| s.resolve(t).is_some_and(|j| s.gapped[j]);
                    if fell.is_none() && held.iter().any(gap) {
                        self.leave_gaps(k, r, regs, &mut off);
                        k += 1;
                        continue;
                    }
                    let bare = held
                        .iter()
                        .filter(|t| s.wear_of(t.index as usize) == Wear::Bare);
                    let bare = bare.count() as u64;
                    let all = held.len() as u64;
                    let cover =
                        (WALL_COVER_PERCENT * (all - bare) + BARE_COVER_PERCENT * bare) / all;
                    regs.wall_cover[r] = cover as u8;
                    if let Some(f) = fell {
                        self.fall(k, r, f, regs, units, nav);
                        continue;
                    }
                    // Its own side's Castle Wall under every soldier gives its
                    // shooters loopholes (see [`crate::twists`]); a wall
                    // raised under it does too.
                    // (A gatehouse joined to it doesn't take them away.)
                    let ours =
                        |t: &StructureHandle| s.shares(s.owner_of(t.index as usize), regs.owner[r]);
                    let loophole = |t: &StructureHandle| s.loopholes(t.index as usize);
                    let gate = |t: &StructureHandle| s.is_gate(t.index as usize);
                    regs.loophole[r] = !regs.climber[r]
                        && held.iter().all(|t| ours(t) && (loophole(t) || gate(t)))
                        && held.iter().any(loophole);
                    if regs.climber[r]
                        && regs.engaged[r].is_none()
                        && (self.manning.defender(o.tile, k, regs, stances)).is_none()
                    {
                        // No one holds the ladder head now: onto the wall.
                        if self.manning.holds[k].along {
                            self.win_piece(k, r, regs);
                        } else {
                            self.take_the_wall(k, r, regs, stances);
                        }
                    }
                    if self.along(k, r, regs, units, stances, nav, &mut off) {
                        continue;
                    }
                }
            }
            k += 1;
        }
        self.push_off(off, regs, units, nav);
        if tick.is_multiple_of(TICKS_PER_SECOND) {
            self.winch_gates(regs, stances);
            self.shut_behind(regs, tick);
        }
    }

    /// Hold `k`'s regiment, slot `r`, at the top of its ladders: it fights
    /// whoever holds the tile it climbed to from the ladder head (one tile
    /// out from the wall, facing in, a few wide), or, if no one does,
    /// takes the wall. False if the wall is gone, or full.
    fn top(
        &mut self,
        k: usize,
        r: usize,
        regs: &mut Regiments,
        units: &[UnitStats],
        stances: &Stances,
    ) -> bool {
        let (tile, foot) = (self.manning.holds[k].tile, self.manning.holds[k].foot);
        let s = &self.structures;
        let Some(i) = s.resolve(tile).filter(|&i| s.walkway(i) && s.powered(i)) else {
            return false;
        };
        let Some(j) = self.manning.defender(tile, k, regs, stances) else {
            return self.take_the_wall(k, r, regs, stances);
        };
        let centre = s.centre(i);
        let out = Angle::of_vec(foot - centre);
        let foot_print = s.footprint(i).map(|v| v as i16);
        let hold = &mut self.manning.holds[k];
        hold.phase = Phase::Holding;
        hold.held = 1;
        hold.tiles[0] = tile;
        hold.at[0] = foot_print;
        // Over a siege tower the head is wider (see `siege_kit`).
        let towered = hold.tower.is_some();
        let front = crate::siege_kit::head_front(towered);
        regs.formation[r] = Formation::Line;
        regs.braced[r] = false;
        regs.hold[r] = false;
        regs.end_run(r);
        regs.leave_fight(r);
        let head = centre + out.to_vec();
        regs.place(regs.handle(r), head, out.wrapping_add(Angle::HALF), front);
        // Up against the defender's front (on the side it climbed), where
        // the tile is beyond the end of the defender's block, at that end.
        let (them, me) = (Block::of(regs, units, j), Block::of(regs, units, r));
        let along = (head - them.centre).dot(them.right);
        let along = along.clamp(-them.half_width, them.half_width);
        let side = if (foot - them.centre).dot(them.forward) < Fx::ZERO {
            them.forward * -Fx::ONE
        } else {
            them.forward
        };
        let gap = them.half_depth + me.half_depth;
        regs.position[r] = them.centre + them.right * along + side * gap;
        regs.facing[r] = Angle::of_vec(side * -Fx::ONE);
        regs.on_wall[r] = true;
        regs.climber[r] = true;
        regs.towered[r] = towered;
        true
    }

    /// Hold `k`'s climbers, slot `r`, with no one holding the tile they
    /// climbed to, spread along the walkway from it as a regiment manning
    /// it would, facing in, and will come down inside the walls. False if
    /// there is no room (they stay as they were).
    fn take_the_wall(
        &mut self,
        k: usize,
        r: usize,
        regs: &mut Regiments,
        stances: &Stances,
    ) -> bool {
        let hold = self.manning.holds[k];
        let s = &self.structures;
        let Some(i) = s.resolve(hold.tile) else {
            return false;
        };
        // The inside: across the wall as drawn from the foot of its ladders
        // (or, climbed at an end along the wall, from where it was sent).
        let centre = s.centre(i);
        let climb = hold.foot - centre;
        let n = s.across(i, FxVec2::new(climb.y, climb.x * -Fx::ONE));
        let mut side = (hold.foot - centre).dot(n);
        if side == Fx::ZERO {
            side = (hold.from - centre).dot(n);
        }
        let o = &mut self.manning.holds[k];
        o.held = 0;
        o.foot = if side < Fx::ZERO {
            centre + n
        } else {
            centre - n
        };
        // It faces away from its ladders: in.
        o.from = hold.foot;
        if !self.mount(k, r, regs, stances) {
            self.manning.holds[k] = hold;
            return false;
        }
        regs.climber[r] = false;
        regs.towered[r] = false;
        true
    }

    /// Hold `k`'s regiment, slot `r`, done climbing, takes up to one tile a
    /// soldier of the walkway it was sent to (a gatehouse three), out from
    /// that tile along the wall, and stands on them in one rank facing out. False if every
    /// tile near there is held already, or the wall is gone.
    fn mount(&mut self, k: usize, r: usize, regs: &mut Regiments, stances: &Stances) -> bool {
        let tile = self.manning.holds[k].tile;
        let Some(i) = (self.structures.resolve(tile)).filter(|&i| self.structures.walkway(i))
        else {
            return false;
        };
        // Not past a piece an enemy holds.
        let foes = self.held_against(k, regs, stances);
        let stretch = self.stretch_but(i, &foes);
        self.give_back_foes(foes);
        let s = &self.structures;
        let want = usize::from(regs.models[r]).clamp(1, MAX_HELD);
        let mut tiles = [tile; MAX_HELD];
        let mut at = [[0; 4]; MAX_HELD];
        // Pieces held, and soldiers they have room for in one rank.
        let (mut held, mut room) = (0, 0);
        for &j in &stretch {
            let t = s.handle(j);
            if room < want && self.manning.has_room(t, k, s.wide(j), regs) {
                // One soldier a tile along it (three on a gatehouse).
                let foot = s.footprint(j);
                tiles[held] = t;
                at[held] = foot.map(|v| v as i16);
                held += 1;
                room += piece_room(foot);
            }
        }
        self.give_back(stretch);
        if held == 0 {
            return false;
        }
        let hold = &mut self.manning.holds[k];
        hold.phase = Phase::Holding;
        hold.held = held as u8;
        hold.tiles = tiles;
        hold.at = at;
        self.stand(k, r, regs);
        true
    }

    /// Hold `k`'s regiment, slot `r`, stands on the pieces it holds, in one
    /// rank facing out. Told to Hold, it goes on holding there.
    fn stand(&mut self, k: usize, r: usize, regs: &mut Regiments) {
        let Hold {
            tiles,
            at,
            held,
            from,
            shoots,
            ..
        } = self.manning.holds[k];
        let held = usize::from(held);
        let room: usize = (at[..held].iter())
            .map(|a| piece_room(a.map(i32::from)))
            .sum();
        let s = &self.structures;
        let i = tiles[0].index as usize;
        // Stand at the middle of the tiles (each piece weighed by its room,
        // summed from the first so it can't overflow), facing away from
        // where it was sent from (the foot is often on the wall's own
        // line), square to the wall as drawn.
        let first = s.centre(tiles[0].index as usize);
        let mut sum = FxVec2::ZERO;
        for (t, foot) in tiles[..held].iter().zip(&at) {
            let weight = Fx::from_int(piece_room(foot.map(i32::from)) as i32);
            sum += (s.centre(t.index as usize) - first) * weight;
        }
        let n = Fx::from_int(room as i32);
        let middle = first + FxVec2::new(sum.x / n, sum.y / n);
        // Along the wall: from the first tile held to the last (the
        // furthest out along it), or as the wall was drawn, or along a
        // gatehouse held alone.
        let ([ax, ay, _, _], [bx, by, _, _]) = (at[0], at[held - 1]);
        let [x0, y0, x1, y1] = s.line[i];
        let [_, _, w, d] = s.footprint(i);
        let (dx, dy) = match ((bx - ax, by - ay), (x1 - x0, y1 - y0)) {
            ((0, 0), (0, 0)) if w > d => (1, 0),
            ((0, 0), (0, 0)) => (0, 1),
            ((0, 0), line) => line,
            (d, _) => d,
        };
        let mut out = FxVec2::from_ints(-i32::from(dy), i32::from(dx));
        if out == FxVec2::ZERO {
            out = FxVec2::from_ints(0, 1);
        }
        if (middle - from).dot(out) < Fx::ZERO {
            out = out * -Fx::ONE;
        }
        regs.formation[r] = Formation::Line;
        regs.braced[r] = false;
        regs.end_run(r);
        regs.leave_fight(r);
        // On a wide wall the front rank stands at the parapet, and shooters
        // behind it.
        let facing = Angle::of_vec(out);
        let middle = match (s.wide(i), shoots) {
            (false, _) => middle,
            (true, false) => middle + facing.to_vec() * RANK_STEP,
            (true, true) => middle - facing.to_vec() * RANK_STEP,
        };
        regs.place(regs.handle(r), middle, facing, room as u16);
        regs.on_wall[r] = true;
    }

    /// Hold `k`'s regiment comes down off the wall to `at` (on the ground
    /// by the wall), and the hold is gone. Its order, if it was given one,
    /// stands, and it takes back the shape it had before it climbed, the
    /// width a column or wedge kept to form up at on leaving it included.
    fn come_down(
        &mut self,
        k: usize,
        at: FxVec2,
        regs: &mut Regiments,
        units: &[UnitStats],
        nav: &Nav,
    ) {
        let Some(r) = self.let_go(k, regs) else {
            return;
        };
        let at = nav.settle(regs.tread(r), at, regs.berth(units, r));
        regs.jump_to(r, at);
    }

    /// Regiment slot `r` has been taken off to somewhere else (Phase
    /// Shift): it is no longer on a wall, on its way up one, or its
    /// holder.
    pub(crate) fn leave_wall(&mut self, regs: &mut Regiments, r: usize) {
        if let Some(k) = self.manning.find(r) {
            self.let_go(k, regs);
        }
    }

    /// Hold `k` is gone; its regiment's slot, if it stood on the wall, now
    /// in the shape it had before it climbed and still where it was.
    fn let_go(&mut self, k: usize, regs: &mut Regiments) -> Option<usize> {
        let o = self.manning.holds.remove(k);
        let r = regs.resolve(o.regiment)?;
        if !regs.on_wall[r] {
            return None;
        }
        regs.on_wall[r] = false;
        regs.climber[r] = false;
        regs.towered[r] = false;
        regs.loophole[r] = false;
        // A column (or wedge) still keeps the width it stood at before it
        // narrowed, and setting its frontage back must not record the
        // narrowed width as the one to widen out to on leaving the column.
        // A line drawn for it up there is kept too (see
        // `Regiments::order`), for any shape: it is the width it was asked
        // for since.
        let kept = regs.width_kept[r];
        regs.formation[r] = o.formation;
        let own = o.formation.own_frontage();
        regs.set_frontage(r, regs.kept_or(r, o.frontage));
        regs.width_kept[r] = if own { kept } else { 0 };
        Some(r)
    }

    /// Tile `f` of hold `k`'s regiment (slot `r`) fell, or lost the power
    /// that held it up: the regiment comes down into the breach, every
    /// soldier who stood on that tile hurt by the fall, and all of it in
    /// disorder.
    fn fall(
        &mut self,
        k: usize,
        r: usize,
        f: usize,
        regs: &mut Regiments,
        units: &[UnitStats],
        nav: &Nav,
    ) {
        let o = self.manning.holds[k];
        let on_it = on_piece(&o, f, regs.models[r]);
        let breach = match self.structures.resolve(o.tiles[f]) {
            // Fallen: its ground is free now.
            None => footprint_centre(o.at[f].map(i32::from)),
            // Without power the wall stands open: down at the foot.
            Some(_) => o.foot,
        };
        self.come_down(k, breach, regs, units, nav);
        regs.wound_last(r, on_it, FALL_HP);
        regs.disorder(r);
        if regs.models[r] == 0 {
            regs.despawn(o.regiment);
        }
    }
}

/// How many of a hold's `models` soldiers stand on its held piece `f`:
/// they spread over the pieces by their room.
fn on_piece(o: &Hold, f: usize, models: u16) -> usize {
    let room = |n: usize| piece_room(o.at[n].map(i32::from));
    let before: usize = (0..f).map(room).sum();
    let total: usize = (0..usize::from(o.held)).map(room).sum::<usize>().max(1);
    let models = usize::from(models);
    models * (before + room(f)) / total - models * before / total
}

/// How many soldiers stand on a piece of walkway with footprint `foot` in
/// one rank: one a tile along it (three on a gatehouse).
fn piece_room(foot: [i32; 4]) -> usize {
    foot[2].max(foot[3]).max(1) as usize
}

impl crate::structures::Structures {
    /// Whether building slot `i` is a drawn wall or a gate with a walkway
    /// to stand on: a level above the first (one that upgrades from
    /// another), a gatehouse for a gate.
    pub(crate) fn walkway(&self, i: usize) -> bool {
        (self.is_line(i) || self.is_gate(i))
            && self.stats_of(i).upgrades_from.is_some()
            && !self.gapped[i]
    }

    /// Whether `player`'s regiments can stand on building slot `i`: a wall
    /// piece of its side's with a walkway, finished, and powered if it needs
    /// power.
    pub(crate) fn walkable_by(&self, i: usize, player: PlayerId) -> bool {
        self.shares(self.owner_of(i), player)
            && self.walkway(i)
            && self.finished(i)
            && self.powered(i)
    }

    /// Whether men can stand on finished piece `h` of a wall now, and in two
    /// ranks.
    pub fn standing_room(&self, h: StructureHandle) -> (bool, bool) {
        (self
            .resolve(h)
            .filter(|&i| self.walkway(i) && self.powered(i)))
        .map_or((false, false), |i| (true, self.wide(i)))
    }

    /// Whether wall slot `i`'s walkway is wide enough for two ranks: a wall
    /// of the third level, or a gatehouse.
    pub(crate) fn wide(&self, i: usize) -> bool {
        let from = |b: BuildingId| self.buildings()[usize::from(b)].upgrades_from;
        self.walkway(i) && (self.is_gate(i) || from(self.kind_of(i)).and_then(from).is_some())
    }
}
