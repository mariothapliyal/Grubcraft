//! Drawn walls (docs/26-fortifications.md, "Drawn walls").
//!
//! A wall building ([`LINE`]) is drawn as a straight line from one tile to
//! another at any angle, [`Command::BuildWall`](crate::Command::BuildWall).
//! Each tile of the line is a building of its own, with its own hit points,
//! so a breach is local, and the line is a staircase of tiles in the
//! walking grid. Two tiles that only touch at a corner still seal the way:
//! a step across a corner needs both cells beside it open. Its stats are
//! for one tile, so its price, hit points and build time are per tile.
//!
//! Tiles where one of the player's own walls or gates already stands are
//! left out, so lines join and cross. The whole line is refused if any of
//! the rest can't be built (see [`Conquest::wall_plan`]); the worker that
//! lays it builds it tile by tile from the end nearer it, going on each
//! time to the next unfinished tile of its side's walls beside it (see
//! [`Structures::next_wall_tile`]).
//!
//! A Brood wall ([`GROWN`]) is grown, not built: it takes no worker, goes
//! only where its owner's root-veins reach, and every tile of it grows at
//! once on its own. A tile its veins no longer reach withers
//! ([`WITHER_PER_SECOND`]) until it dies.

use crate::blueprints::Plan;
use crate::conquest::{Conquest, overgrown, overlaps};
use crate::drawn::{self, DrawnPath};
use crate::nav::Nav;
use crate::regiments::Regiments;
use crate::structures::{
    BuildingId, BuildingStats, GATE, GROWN, LINE, Refusal, Role, StructureHandle, Structures, Work,
};
use crate::terrain::Terrain;
use crate::{PlayerId, Vec};

/// The most tiles a wall drawn in one order covers.
pub const MAX_WALL_TILES: usize = 32;

/// Hit points a second a Brood wall tile off its owner's veins loses.
pub const WITHER_PER_SECOND: u32 = 10;

/// How near, in tiles, a worker that finishes a tile of wall looks for the
/// next to build.
const CARRY_ON: i32 = 2;

/// The most tiles one order raises a level (see [`Conquest::wall_level`]).
pub const MAX_RAISE_TILES: usize = 128;

/// The tiles of a wall drawn from tile `from` to tile `to`, both included,
/// in order: a line from centre to centre, a tile wide (8-connected, so a
/// diagonal is a staircase of tiles meeting at corners). `None` when it
/// would cover more than [`MAX_WALL_TILES`].
pub fn wall_tiles(from: (i32, i32), to: (i32, i32)) -> Option<Vec<(i32, i32)>> {
    let steps = (to.0 - from.0).abs().max((to.1 - from.1).abs());
    if steps as usize >= MAX_WALL_TILES {
        return None;
    }
    Some(line_steps(from, to).collect())
}

/// The tiles of a line from tile `from` to tile `to`, both included, in
/// order, as [`wall_tiles`] draws it but however long.
pub fn line_steps(from: (i32, i32), to: (i32, i32)) -> impl Iterator<Item = (i32, i32)> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let steps = dx.abs().max(dy.abs());
    // Rounded to the nearest tile, halves away from the start, so the same
    // two ends always give the same tiles.
    let at = move |k: i32, d: i32| {
        if steps == 0 {
            return 0;
        }
        let n = 2 * k * d;
        let q = (n.abs() + steps) / (2 * steps);
        q * n.signum()
    };
    (0..=steps).map(move |k| (from.0 + at(k, dx), from.1 + at(k, dy)))
}

/// One tile of a planned wall: where, and whether it can go up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WallTile {
    pub tile: (i32, i32),
    pub fits: Result<(), Refusal>,
}

impl Structures {
    /// The footprints of `owner`'s own drawn tiles of `role` (walls and
    /// gates, stakes, barricades) that touch the box `area`.
    fn own_walls_in(&self, owner: PlayerId, role: Role, area: [i32; 4]) -> Vec<[i32; 4]> {
        self.own_in(owner, LINE | GATE, area)
            .filter(|&i| self.stats_of(i).role == role)
            .map(|i| self.footprint(i))
            .collect()
    }

    /// The slots of `owner`'s own buildings with any of `flags` that touch
    /// the box `area`.
    pub(crate) fn own_in(
        &self,
        owner: PlayerId,
        flags: u16,
        area: [i32; 4],
    ) -> impl Iterator<Item = usize> + '_ {
        self.standing().filter(move |&i| {
            self.owner_of(i) == owner
                && self.flags_of(i) & flags != 0
                && overlaps(self.footprint(i), area)
        })
    }

    /// Building slot `i` is a tile of a drawn wall.
    pub(crate) fn is_line(&self, i: usize) -> bool {
        self.flags_of(i) & LINE != 0
    }

    /// The pieces of wall joined to wall slot `i` into `out`, `i` first:
    /// those `keep` takes (drawn tiles, or a gatehouse among them) that
    /// touch `i` edge or corner, and those touching them, at most `max`,
    /// nearest first by the order they join. Each piece is looked at once,
    /// as it leaves `others` (scratch: the candidates).
    pub(crate) fn stretch(
        &self,
        i: usize,
        keep: impl Fn(usize) -> bool,
        max: usize,
        out: &mut Vec<usize>,
        others: &mut Vec<([i32; 4], usize)>,
    ) {
        out.clear();
        out.push(i);
        others.clear();
        others.extend(
            (self.standing())
                .filter(|&j| j != i && keep(j))
                .map(|j| (self.footprint(j), j)),
        );
        let mut k = 0;
        while k < out.len() && out.len() < max {
            let foot = self.footprint(out[k]);
            k += 1;
            let mut o = 0;
            while o < others.len() && out.len() < max {
                let (other, j) = others[o];
                if crate::veins::foot_reaches(foot, other, 0) {
                    // Keeps the order of the rest, so the stretch is the
                    // same every run.
                    others.remove(o);
                    out.push(j);
                } else {
                    o += 1;
                }
            }
        }
    }

    /// Whether wall slot `j` has work left for a builder: unfinished, or
    /// going up a level by hand.
    pub(crate) fn wall_work_left(&self, j: usize) -> bool {
        !self.finished(j) || (self.upgrading(j) && self.by_hand(j))
    }

    /// The next tile of `owner`'s walls (or bridges, after a bridge tile)
    /// to build after slot `i`: the nearest with work left (see
    /// [`Structures::wall_work_left`]) within [`CARRY_ON`] tiles of it,
    /// those drawn in the same drawing first, then the lowest slot; failing
    /// that the nearest within [`MAX_WALL_TILES`], so a builder at the end
    /// of one line goes back for the rest of the wall. A bridge tile out
    /// over the water is next only once a builder can reach it.
    pub(crate) fn next_wall_tile(&self, owner: PlayerId, i: usize) -> Option<usize> {
        let [x, y, _, _] = self.footprint(i);
        let role = self.stats_of(i).role;
        let bridge = self.stats_of(i).builds_out();
        self.standing()
            .filter(|&j| {
                j != i
                    && self.owner_of(j) == owner
                    && self.is_line(j)
                    && self.stats_of(j).role == role
                    && self.wall_work_left(j)
            })
            .filter_map(|j| {
                let [jx, jy, _, _] = self.footprint(j);
                let gap = (jx - x).abs().max((jy - y).abs());
                // The reach check last: it looks round the deck.
                if gap > MAX_WALL_TILES as i32 || bridge && !self.reachable_deck(j) {
                    return None;
                }
                let far = gap > CARRY_ON;
                Some((far, !far && self.drawing[j] != self.drawing[i], gap, j))
            })
            .min()
            .map(|(.., j)| j)
    }

    /// Lay foundations for `owner`'s wall building `building` on each tile
    /// of `plan`, laid along drawing `drawing` (see [`crate::drawn`]), each
    /// with the line it runs along and whether it is on dry ground
    /// (`place`), and stamp them into the walking grid at once. The first and last tiles
    /// laid, or `None`, with nothing laid, when the plan is empty or the
    /// pool hasn't room; the caller has checked each tile.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn found_wall(
        &mut self,
        owner: PlayerId,
        building: BuildingId,
        plan: &[WallTile],
        drawing: u32,
        place: impl Fn((i32, i32)) -> ([i16; 4], bool),
        nav: &mut Nav,
        regs: &Regiments,
    ) -> Option<(StructureHandle, StructureHandle)> {
        if plan.is_empty() || self.free_slots() < plan.len() {
            return None;
        }
        let mut ends = None;
        let grown = self.buildings()[usize::from(building)].flags & GROWN != 0;
        for t in plan {
            let i = self.take_slot(owner, building, t.tile, 0).expect("room");
            self.lay_foundation(i);
            (self.line[i], self.ashore[i]) = place(t.tile);
            self.drawing[i] = drawing;
            self.growing[i] = grown;
            let h = self.handle(i);
            ends = Some(ends.map_or((h, h), |(first, _)| (first, h)));
        }
        let b = self.buildings()[usize::from(building)];
        // A ramp's ground is shut by its site already (see `crate::ramps`).
        if !b.walked_through() && !b.is_ramp() {
            let feet: Vec<[i32; 4]> = plan.iter().map(|t| [t.tile.0, t.tile.1, 1, 1]).collect();
            nav.set_built_all(&feet, true, regs);
        }
        ends
    }

    /// One tick: each tile of a Brood wall its owner's veins don't reach
    /// withers, and falls when it has no hit points left. The tiles of a
    /// cut-off wall fall together, so they come down in one change to the
    /// walking grid (the list is made only when some fall).
    pub(crate) fn wither(&mut self, nav: &mut Nav, regs: &Regiments) {
        let mut falling = Vec::new();
        for i in 0..self.line.len() {
            if !self.stands(i) || !self.cut_off(i) {
                continue;
            }
            if self.wear(i, WITHER_PER_SECOND) {
                falling.push(self.handle(i));
            }
        }
        if !falling.is_empty() {
            self.fallen.extend_from_slice(&falling);
            self.despawn_all(&falling, nav, regs);
        }
    }
}

/// The longest a drawn wall may be, in tiles of its own.
pub const MAX_DRAWN_TILES: usize = 96;

/// The longest a drawn bridge may be along its centre line, in tiles.
pub const MAX_BRIDGE_LENGTH: i64 = 32;

/// What a line is drawn as: the path and, for a bridge, its width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub path: DrawnPath,
    /// A bridge's width across in tiles (see [`drawn::BRIDGE_WIDTHS`]);
    /// ignored for walls.
    pub width: u8,
    /// Drawn with the old two-end order (`Command::BuildWall`): a bridge
    /// turns to the side it fits on.
    pub old: bool,
}

impl Line {
    /// The straight line from tile `from` to tile `to`, as
    /// `Command::BuildWall` draws it.
    pub fn straight(from: (i32, i32), to: (i32, i32)) -> Line {
        Line {
            path: DrawnPath::straight(from, to),
            width: drawn::OLD_WIDTH,
            old: true,
        }
    }

    /// A line drawn along `path` (`Command::DrawLine`), a bridge `width`
    /// tiles across.
    pub fn drawn(path: DrawnPath, width: u8) -> Line {
        Line {
            path,
            width,
            old: false,
        }
    }
}

/// The tiles a line covers and how each is laid.
pub(crate) struct Laying {
    pub stats: BuildingStats,
    pub tiles: Vec<WallTile>,
    /// The path the tiles were found along (a bridge drawn the old way
    /// may have moved to its other side).
    pub path: DrawnPath,
    /// A ramp's row across its foot, where its builders start (see
    /// [`crate::ramps::RampSetup::foot_row`]); `None` for other works.
    pub foot: Option<Vec<(i32, i32)>>,
    pub width: u8,
}

impl Laying {
    /// The line tile `t` runs along and whether it is on dry ground.
    pub(crate) fn placer<'a>(
        &'a self,
        terrain: &'a Terrain,
    ) -> impl Fn((i32, i32)) -> ([i16; 4], bool) + 'a {
        let curve = self.path.curve();
        let bridge = self.stats.is_deck();
        let foot = self.foot.as_deref();
        move |t| {
            let mut line = curve.chord(t);
            // A bridge tile on the higher side of the way it was drawn
            // runs back, so each side's rail is on its outer edge (as the
            // two lanes of a bridge drawn straight always have).
            if bridge && curve.higher_side(t) {
                line = [line[2], line[3], line[0], line[1]];
            }
            // A ramp's builders start on the row across its foot.
            if let Some(foot) = foot {
                return (line, foot.contains(&t));
            }
            (line, !terrain.tile_under_water(t.0, t.1))
        }
    }
}

impl Conquest {
    /// The tiles of a wall of type `building` `player` would draw along
    /// `line`, leaving out those its own walls and gates already stand on,
    /// each with whether it can go up there. Refused as a whole for a
    /// building that isn't a drawn wall, a line too long or bent too
    /// sharply, or one its owner may not lay now (tier, or the price of all
    /// of what can go up now).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn wall_plan(
        &self,
        player: PlayerId,
        building: BuildingId,
        line: &Line,
        nav: &Nav,
        regs: &Regiments,
        terrain: &Terrain,
    ) -> Result<Laying, Refusal> {
        let laying = self.wall_fits(player, building, line, nav, regs, terrain)?;
        if self.structures.free_slots() < laying.tiles.len() {
            return Err(Refusal::NoRoom);
        }
        // Only what goes up now is paid for now (a bridge is all or none).
        let n = laying.tiles.iter().filter(|t| t.fits.is_ok()).count() as u32;
        let b = laying.stats;
        if !self.economy.can_afford(
            player,
            u32::from(b.cost_grub) * n,
            u32::from(b.cost_marrow) * n,
        ) {
            return Err(Refusal::Price);
        }
        Ok(laying)
    }

    /// [`Conquest::wall_plan`] as a blueprint (see [`crate::blueprints`]):
    /// the tiles not yet walled or planned, each with whether it could go up
    /// now, the price and room left out. Refused as well for a grown wall,
    /// which needs no worker to plan for.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn blueprint(
        &self,
        player: PlayerId,
        building: BuildingId,
        line: &Line,
        nav: &Nav,
        regs: &Regiments,
        terrain: &Terrain,
    ) -> Result<Laying, Refusal> {
        let mut laying = self.wall_fits(player, building, line, nav, regs, terrain)?;
        let b = laying.stats;
        // Nor for a bridge or field work: blueprints are for walls.
        if b.flags & GROWN != 0 || b.role != Role::Wall {
            return Err(Refusal::Unknown);
        }
        laying
            .tiles
            .retain(|t| !self.blueprints.planned(player, t.tile));
        if self.blueprints.room(player) < laying.tiles.len() {
            return Err(Refusal::NoRoom);
        }
        Ok(laying)
    }

    /// [`Conquest::wall_plan`] without the price or room: the tiles not
    /// yet walled, each with whether it could go up now, for a wall
    /// `player` may lay at all.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn wall_fits(
        &self,
        player: PlayerId,
        building: BuildingId,
        line: &Line,
        nav: &Nav,
        regs: &Regiments,
        terrain: &Terrain,
    ) -> Result<Laying, Refusal> {
        self.may_build(player, building)?;
        self.wall_line(player, building, line, nav, regs, terrain)
    }

    /// The tiles of a wall of type `building` drawn along `line` that
    /// `player`'s own walls and gates don't already stand on, each with
    /// whether it could go up now.
    #[allow(clippy::too_many_arguments)]
    fn wall_line(
        &self,
        player: PlayerId,
        building: BuildingId,
        line: &Line,
        nav: &Nav,
        regs: &Regiments,
        terrain: &Terrain,
    ) -> Result<Laying, Refusal> {
        let b = *self
            .structures
            .buildings()
            .get(usize::from(building))
            .ok_or(Refusal::Unknown)?;
        if b.flags & LINE == 0 {
            return Err(Refusal::Unknown);
        }
        let path = line.path;
        // The old order's two ends may be one tile: a wall a tile long.
        if !line.old {
            path.check()?;
        }
        if b.is_deck() {
            return self.bridge_line(player, b, line, nav, terrain);
        }
        if b.is_ramp() {
            return self.ramp_line(player, b, line);
        }
        let tiles = if line.old {
            // The old order keeps its old length.
            let (from, to) = path.ends();
            wall_tiles(from, to).ok_or(Refusal::Unknown)?
        } else {
            let curve = path.curve();
            if !curve.bends_gently() {
                return Err(Refusal::Crooked);
            }
            // Far too long to be worth laying out tile by tile (a diagonal
            // has a tile for every 1.42 tiles of length at worst).
            if curve.length() > 2 * MAX_DRAWN_TILES as i64 * i64::from(drawn::SUB) {
                return Err(Refusal::Unknown);
            }
            let tiles = path.wall_tiles();
            if tiles.len() > MAX_DRAWN_TILES {
                return Err(Refusal::Unknown);
            }
            tiles
        };
        let area = tiles_area(&tiles);
        let own = self.structures.own_walls_in(player, b.role, area);
        let plan: Vec<WallTile> = tiles
            .into_iter()
            .filter(|&t| !own.iter().any(|&foot| overlaps(foot, [t.0, t.1, 1, 1])))
            .map(|tile| WallTile {
                tile,
                fits: self.wall_tile_fits(player, building, tile, nav, regs, terrain),
            })
            .collect();
        Ok(Laying {
            stats: b,
            tiles: plan,
            path,
            foot: None,
            width: 1,
        })
    }

    /// Whether a tile of wall `building` can go up at `tile` for `player`
    /// now, going by the ground alone.
    pub(crate) fn wall_tile_fits(
        &self,
        player: PlayerId,
        building: BuildingId,
        tile: (i32, i32),
        nav: &Nav,
        regs: &Regiments,
        terrain: &Terrain,
    ) -> Result<(), Refusal> {
        self.wall_tile_ground(player, building, tile, nav, Some(regs), terrain)
    }

    /// [`Conquest::wall_tile_fits`], whoever stands there with no `regs`
    /// (see [`Conquest::check_ground`]).
    pub(crate) fn wall_tile_ground(
        &self,
        player: PlayerId,
        building: BuildingId,
        tile: (i32, i32),
        nav: &Nav,
        regs: Option<&Regiments>,
        terrain: &Terrain,
    ) -> Result<(), Refusal> {
        self.check_ground(&[], building, tile, 0, nav, regs, terrain)?;
        if (self.structures).missed_on(player, [tile.0, tile.1, 1, 1]) {
            return Err(Refusal::Built);
        }
        self.powered(player, building, tile, 0)?;
        self.rooted(player, building, tile, 0)?;
        if overgrown(terrain, [tile.0, tile.1, 1, 1]) {
            return Err(Refusal::Overgrown);
        }
        Ok(())
    }

    /// Worker slot `r`, `player`'s, lays a wall of type `building` along
    /// `line` (see [`Conquest::wall_plan`]), pays for all of it and goes to
    /// build the tile nearest it; a wall grown along veins takes no worker
    /// (`r` is `None`) and grows on its own. Tiles that can't go up are
    /// left out, but for a wall's that only wait (see [`passing`]): those
    /// are planned, and the worker works the plans after. Refused if
    /// nothing can go up or wait, and for a bridge if any tile can't go
    /// up. The line is kept for the rest of the match (see
    /// [`crate::drawn::Drawing`]).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn lay_wall(
        &mut self,
        player: PlayerId,
        r: Option<usize>,
        building: BuildingId,
        line: &Line,
        nav: &mut Nav,
        regs: &mut Regiments,
        terrain: &Terrain,
    ) -> bool {
        let Some(&stats) = self.structures.buildings().get(usize::from(building)) else {
            return false;
        };
        // A grown wall takes no worker; any other a worker that isn't used
        // up on the building it starts, which would leave the rest unbuilt
        // (nobody is used up on a bridge or field work: see `BuildingStats::spares_builder`).
        let worker = match (r, stats.flags & GROWN != 0) {
            (None, true) => None,
            (Some(r), false)
                if self.is_builder(r, regs)
                    || (stats.spares_builder() && self.unit(regs.unit[r]).worker) =>
            {
                Some(r)
            }
            _ => return false,
        };
        let Ok(laying) = self.wall_plan(player, building, line, nav, regs, terrain) else {
            return false;
        };
        // A bridge is laid whole or not at all. Of any other line, what
        // fits goes up now; a wall's tiles that someone stands on or
        // something grows on wait as plans (see [`crate::blueprints`]),
        // the worker clearing and building them in turn; the rest (rock,
        // water, a building in the way) is left out.
        if stats.builds_out() && laying.tiles.iter().any(|t| t.fits.is_err()) {
            return false;
        }
        let waits = worker.is_some_and(|r| self.is_builder(r, regs)) && stats.role == Role::Wall;
        let now: Vec<WallTile> = (laying.tiles.iter().copied())
            .filter(|t| t.fits.is_ok())
            .collect();
        let room = if waits {
            self.blueprints.room(player)
        } else {
            0
        };
        let later: Vec<(i32, i32)> = (laying.tiles.iter())
            .filter(|t| t.fits.is_err_and(passing) && !self.blueprints.planned(player, t.tile))
            .take(room)
            .map(|t| t.tile)
            .collect();
        if (now.is_empty() && later.is_empty()) || self.structures.free_slots() < now.len() {
            return false;
        }
        // Only a line that is laid is remembered.
        let drawing = self
            .structures
            .drawings
            .add(player, laying.path, laying.width);
        let place = laying.placer(terrain);
        let ends = self
            .structures
            .found_wall(player, building, &now, drawing, &place, nav, regs);
        let n = now.len() as u32;
        self.economy.spend(
            player,
            u32::from(stats.cost_grub) * n,
            u32::from(stats.cost_marrow) * n,
        );
        // Tiles drawn over the player's own blueprint are no longer planned.
        if !self.blueprints.plans().is_empty() {
            let tiles: Vec<(i32, i32)> = now.iter().map(|t| t.tile).collect();
            self.blueprints.drop_tiles(player, &tiles);
        }
        for &tile in &later {
            self.blueprints.add(Plan {
                owner: player,
                building,
                tile,
                line: place(tile).0,
                drawing,
                clears: 0,
            });
        }
        let Some(r) = worker else {
            // Grown: every tile grows on its own.
            return true;
        };
        // It works the plans after: this line's, and those an earlier
        // line of the same wall (a ring's other sides) left it on.
        let hired = self.blueprints.workers().contains(&regs.handle(r));
        self.stop_work(r);
        if hired || !later.is_empty() {
            self.blueprints.hire(regs.handle(r));
        }
        let Some((a, b)) = ends else {
            // Nothing to build yet: it starts on the plans.
            return true;
        };
        // The worker starts at the end nearer it and works along (a
        // bridge from the bank: see `Structures::reachable_deck`).
        let here = regs.position[r];
        let s = &self.structures;
        let gap = |h: &StructureHandle| {
            let c = s.centre(h.index as usize) - here;
            c.x.abs().max(c.y.abs())
        };
        let mut first = if gap(&b) < gap(&a) { b } else { a };
        if stats.builds_out() && !s.reachable_deck(first.index as usize) {
            first = if first == a { b } else { a };
        }
        self.structures.send(regs, r, first, Work::Build);
        true
    }
}

/// Whether a wall tile refused for `why` only waits: whoever stands there
/// will move on, and what grows there can be cleared.
pub fn passing(why: Refusal) -> bool {
    matches!(why, Refusal::Crowded | Refusal::Overgrown)
}

/// The box of tiles (`[x, y, width, depth]`) `tiles` lie in.
pub(crate) fn tiles_area(tiles: &[(i32, i32)]) -> [i32; 4] {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &(x, y) in tiles {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    if tiles.is_empty() {
        return [0; 4];
    }
    [x0, y0, x1 - x0 + 1, y1 - y0 + 1]
}

/// What raising a stretch of wall a level would do (see
/// [`Conquest::wall_level`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WallRaise {
    /// The next level's building type.
    pub to: BuildingId,
    /// How many tiles go up.
    pub tiles: usize,
    /// What raising them all costs.
    pub grub: u32,
    pub marrow: u32,
    /// Whether the side can pay for it now.
    pub afford: bool,
}

impl Conquest {
    /// Whether regiment slot `r` can build: a worker that isn't used up
    /// on the first building it starts.
    pub(crate) fn is_builder(&self, r: usize, regs: &Regiments) -> bool {
        let kind = self.unit(regs.unit[r]);
        kind.worker && !kind.consumed
    }

    /// What raising `player`'s wall tile `h` a level would do, with the
    /// slots of the tiles it raises (the stretch of the same wall joined to
    /// `h`, finished and not already going up, at most
    /// [`MAX_RAISE_TILES`], nearest first by the order they join), or why
    /// it can't. Not being able to pay isn't a refusal here: see
    /// [`WallRaise::afford`].
    pub(crate) fn wall_level(
        &self,
        player: PlayerId,
        h: StructureHandle,
    ) -> Result<(WallRaise, Vec<usize>), Refusal> {
        let s = &self.structures;
        let i = s.owned(h, player).ok_or(Refusal::Unknown)?;
        let from = s.kind_of(i);
        if !s.is_line(i) {
            return Err(Refusal::Unknown);
        }
        let to = s.upgrade_of(from).ok_or(Refusal::Unknown)?;
        let b = s.buildings()[usize::from(to)];
        if s.tier_of(player) < b.tier.max(1) {
            return Err(Refusal::Tier);
        }
        if !s.finished(i) || s.upgrading(i) {
            return Err(Refusal::Busy);
        }
        // The stretch: tiles of the same wall touching edge or corner.
        let ready = |j: usize| s.owner_of(j) == player && s.kind_of(j) == from;
        let ready = |j: usize| ready(j) && s.finished(j) && !s.upgrading(j);
        let mut stretch = Vec::new();
        s.stretch(i, ready, MAX_RAISE_TILES, &mut stretch, &mut Vec::new());
        let n = stretch.len() as u32;
        let (grub, marrow) = (u32::from(b.cost_grub) * n, u32::from(b.cost_marrow) * n);
        let raise = WallRaise {
            to,
            tiles: stretch.len(),
            grub,
            marrow,
            afford: self.economy.can_afford(player, grub, marrow),
        };
        Ok((raise, stretch))
    }

    /// Lay a finished wall of type `building` (any level) for `owner`
    /// along the straight line from `from` to `to`, at `percent` of its hit
    /// points: a Siege map's (see [`crate::siege`]), so neither tier nor
    /// price is asked. Tiles where it can't stand (rock, water, woods, a
    /// building in the way) are left out. Given `woods`, it lays nothing
    /// and lists there the tiles only woods keep it off, for the caller to
    /// clear first.
    pub(crate) fn lay_finished_wall(
        &mut self,
        owner: PlayerId,
        building: BuildingId,
        (from, to): ((i32, i32), (i32, i32)),
        percent: u32,
        (nav, regs, terrain): (&mut Nav, &Regiments, &Terrain),
        mut woods: Option<&mut Vec<(i32, i32)>>,
    ) {
        // One drawn line is at most [`MAX_WALL_TILES`] long: a longer one
        // is laid in lengths.
        let steps: Vec<(i32, i32)> = line_steps(from, to).collect();
        if steps.len() >= MAX_WALL_TILES {
            let ends: Vec<(i32, i32)> = (steps.iter().step_by(MAX_WALL_TILES - 2).copied())
                .chain(core::iter::once(to))
                .collect();
            for w in ends.windows(2).filter(|w| w[0] != w[1]) {
                let ground = (&mut *nav, regs, terrain);
                let woods = woods.as_deref_mut();
                self.lay_finished_wall(owner, building, (w[0], w[1]), percent, ground, woods);
            }
            return;
        }
        let line = Line::straight(from, to);
        if let Some(woods) = woods {
            if let Ok(laying) = self.wall_line(owner, building, &line, nav, regs, terrain) {
                let wooded = laying
                    .tiles
                    .iter()
                    .filter(|t| t.fits == Err(Refusal::Overgrown));
                woods.extend(wooded.map(|t| t.tile));
            }
            return;
        }
        self.lay_finished_line(owner, building, &line, percent, (nav, regs, terrain));
    }

    /// Lay `line` of `owner`'s drawn building `building` finished at
    /// `percent` of its hit points, free, as one drawing: every tile whose
    /// ground lets it (the veins and power come later). Whether any went up.
    pub(crate) fn lay_finished_line(
        &mut self,
        owner: PlayerId,
        building: BuildingId,
        line: &Line,
        percent: u32,
        (nav, regs, terrain): (&mut Nav, &Regiments, &Terrain),
    ) -> bool {
        let Ok(laying) = self.wall_line(owner, building, line, nav, regs, terrain) else {
            return false;
        };
        // The map's veins and power come with its other works, all laid
        // before the first tick works either out: only the ground counts.
        let now: Vec<WallTile> = (laying.tiles.iter().copied())
            .filter(|t| matches!(t.fits, Ok(()) | Err(Refusal::NoVeins | Refusal::Unpowered)))
            .collect();
        if now.is_empty() || self.structures.free_slots() < now.len() {
            return false;
        }
        let drawing = (self.structures.drawings).add(owner, laying.path, laying.width);
        let place = laying.placer(terrain);
        if (self.structures)
            .found_wall(owner, building, &now, drawing, &place, nav, regs)
            .is_none()
        {
            return false;
        }
        let s = &mut self.structures;
        let tiles: Vec<usize> = (s.standing())
            .filter(|&i| s.drawing[i] == drawing)
            .collect();
        for i in tiles {
            s.finish_whole(i, percent);
        }
        true
    }

    /// `player` raises the stretch of wall joined to tile `h` a level (see
    /// [`Conquest::wall_level`]), paying for every tile now. A drawn
    /// wall's tiles go up as builders work them, so worker slot `r`, if
    /// named, goes to the tile `h` and works along; a grown wall's (the
    /// Brood's) grow on their own and take no worker. Refused if the side
    /// can't pay, or for a worker that isn't a builder.
    pub(crate) fn raise_wall(
        &mut self,
        player: PlayerId,
        h: StructureHandle,
        r: Option<usize>,
        regs: &mut Regiments,
    ) -> bool {
        let Ok((raise, stretch)) = self.wall_level(player, h) else {
            return false;
        };
        if !raise.afford {
            return false;
        }
        let by_hand = self.structures.by_hand(stretch[0]);
        if r.is_some_and(|r| !by_hand || !self.is_builder(r, regs)) {
            return false;
        }
        self.economy.spend(player, raise.grub, raise.marrow);
        for &j in &stretch {
            self.structures.start_upgrade(j, raise.to);
        }
        if let Some(r) = r {
            self.stop_work(r);
            self.structures.send(regs, r, h, Work::Build);
        }
        true
    }
}
