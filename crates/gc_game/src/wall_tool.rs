//! The wall tool (docs/26-fortifications.md, "Drawn walls"; docs/08-ui-ux.md):
//! a worker draws a wall from one tile to another. The first click sets the
//! start, the ghost follows the mouse, and the next click sends the order
//! and starts the next piece from that end, so the wall bends. The rules,
//! prices and the check are the simulation's (`Command::BuildWall`,
//! `World::wall_plan`); this is the picking of the two ends and the ghost.
//!
//! Two modes sit on top of that, switched with keys while the tool is armed.
//! `B` plans the wall as a blueprint (`Command::PlanWall`, `World::blueprint`):
//! nothing is paid and no worker is named; workers set to the plans pay for
//! each tile as they reach it. `O` draws a ring instead: each click adds a
//! corner, and clicking the first corner again (or Enter) orders every side
//! of the closed loop (see `ring_tool` for the cutting). Your own planned
//! tiles are drawn as faint blue slabs, and a right-click on one sends the
//! selected workers to work the plans; Ctrl+right-click drops its line.
//!
//! Press and drag instead of clicking and the tool draws a smooth curve
//! (`drawn_tool` has the points; the check and the orders are the
//! simulation's `Command::DrawLine` and `Command::PlanLine`): the ghost
//! follows the mouse and letting go sends the order. Shift keeps the
//! straight lines and the 15 degree steps. In ring mode a drag closes into
//! a smooth loop.
//!
//! An end also snaps to a cliff or deep water (`rough_snap`), and the hint
//! says so when an end stops a few tiles short of one. A ring shows where a
//! gate and towers would suit (`ring_tool`); `T` hides them.
//!
//! A bridge (docs/26-fortifications.md, "Bridges") is drawn with the same
//! tool: dragged from bank to bank it bends gently and has no corners, and a
//! click on each bank draws it straight (turned to the nearer axis). `[` and
//! `]` choose how wide it is. No blueprints, no ring, and it snaps to the
//! ends of your own bridges rather than to walls, towers and gates.

use std::collections::HashSet;

use gc_sim::blueprints::MAX_PLANS;
use gc_sim::drawn::{BRIDGE_WIDTHS, DrawnPath, STANDARD};
use gc_sim::rivers::dams::DAM_WIDTHS;
use gc_sim::structures::{GATE, Role};
use gc_sim::walls::{Line, MAX_WALL_TILES, WallTile};
use gc_sim::{BuildingId, BuildingStats, Command, Refusal};
use glam::Vec2;
use winit::keyboard::KeyCode;

use crate::buildings::{self, Fit};
use crate::convert::{fx_to_f32, fx_vec};
use crate::drawn_tool::{self, Drag, centre_half};
use crate::hud::Armed;
use crate::ring_tool::{self, GateAsk, GateSpot, Piece, Tile, TowerAsk};
use crate::rough_snap::{self, Ground};
use crate::{Running, color_of, from_fx_vec};

/// A seep or vein this near a main building of yours (in tiles) is one the
/// ring suggests a gate on the way to; and how many of them it looks at.
const GATE_ROUTE_REACH: f32 = 45.0;
const GATE_ROUTES: usize = 4;
/// A bridge or ford this near a ring's middle (in tiles) is a way the town
/// uses, so a gate faces it.
const GATE_CROSSING_REACH: f32 = 60.0;

/// How near, in tiles, the mouse must be to a wall end, tower or gate for
/// the wall to start or end on it.
pub const SNAP_REACH: f32 = 1.5;
/// The step of the angle lock (Shift), in degrees.
pub const ANGLE_STEP: f32 = 15.0;

/// A place a wall likes to start or end: a block of tiles `[x, y, w, d]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub rect: [i32; 4],
    /// The wall may end on a tile of the block itself (a wall end or a
    /// gate, which joins it); else only on a tile beside it (a tower).
    pub joins: bool,
}

/// How far point `p` is from the block `rect`, in tiles (0 inside it).
fn distance_to(p: Vec2, [x, y, w, d]: [i32; 4]) -> f32 {
    let nearest = Vec2::new(
        p.x.clamp(x as f32, (x + w) as f32),
        p.y.clamp(y as f32, (y + d) as f32),
    );
    nearest.distance(p)
}

/// The tile a wall starts or ends on for the mouse at ground point `p`: the
/// tile under it, unless an anchor is within [`SNAP_REACH`], then a tile
/// of the nearest one (the tile of it nearest the mouse; for a tower, the
/// tile beside it nearest the mouse).
pub fn snap_tile(p: Vec2, anchors: &[Anchor]) -> (i32, i32) {
    let under = (p.x.floor() as i32, p.y.floor() as i32);
    let Some(a) = anchors
        .iter()
        .map(|a| (distance_to(p, a.rect), a))
        .filter(|&(d, _)| d <= SNAP_REACH)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, a)| a)
    else {
        return under;
    };
    let [x, y, w, d] = a.rect;
    if a.joins {
        return (under.0.clamp(x, x + w - 1), under.1.clamp(y, y + d - 1));
    }
    // The ring of tiles round the block; the one nearest the mouse.
    let mut best = (f32::MAX, under);
    for ty in y - 1..=y + d {
        for tx in x - 1..=x + w {
            let inside = (x..x + w).contains(&tx) && (y..y + d).contains(&ty);
            if inside {
                continue;
            }
            let dist = Vec2::new(tx as f32 + 0.5, ty as f32 + 0.5).distance(p);
            if dist < best.0 {
                best = (dist, (tx, ty));
            }
        }
    }
    best.1
}

/// [`snap_tile`], and with no anchor in reach, a cliff or deep water: see
/// [`rough_snap::cliff_snap`]. `ground` is `None` when that is off.
pub fn snap_point(p: Vec2, anchors: &[Anchor], ground: Option<&dyn Fn(Tile) -> Ground>) -> Tile {
    if anchors.iter().any(|a| distance_to(p, a.rect) <= SNAP_REACH) {
        return snap_tile(p, anchors);
    }
    ground
        .and_then(|g| rough_snap::cliff_snap(p, g))
        .unwrap_or_else(|| snap_tile(p, &[]))
}

/// `to` with the line from `from` turned to the nearest multiple of
/// [`ANGLE_STEP`] degrees, as long as it was.
pub fn lock_angle(from: (i32, i32), to: (i32, i32)) -> (i32, i32) {
    let v = Vec2::new((to.0 - from.0) as f32, (to.1 - from.1) as f32);
    let len = v.length();
    if len < 0.5 {
        return to;
    }
    let step = ANGLE_STEP.to_radians();
    let angle = (v.y.atan2(v.x) / step).round() * step;
    (
        from.0 + (angle.cos() * len).round() as i32,
        from.1 + (angle.sin() * len).round() as i32,
    )
}

/// `to` moved onto the axis the line from `from` runs nearer to, so a bridge
/// is always straight (a tie goes along x).
pub fn axis_lock(from: (i32, i32), to: (i32, i32)) -> (i32, i32) {
    if (to.0 - from.0).abs() >= (to.1 - from.1).abs() {
        (to.0, from.1)
    } else {
        (from.0, to.1)
    }
}

/// `to` pulled in along the line from `from` so a wall between them covers
/// at most [`MAX_WALL_TILES`] tiles.
pub fn clamp_end(from: (i32, i32), to: (i32, i32)) -> (i32, i32) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let most = MAX_WALL_TILES as i32 - 1;
    let far = dx.abs().max(dy.abs());
    if far <= most {
        return to;
    }
    let scale = most as f32 / far as f32;
    (
        from.0 + (dx as f32 * scale).round() as i32,
        from.1 + (dy as f32 * scale).round() as i32,
    )
}

/// How a planned tile sits on the ground; `open` is how one that fits is
/// drawn (the side's colour for a wall, pale blue for a blueprint). With
/// `waits` (a wall a worker builds: see [`Sandbox::wall_waits`]) a tile
/// under something growing shows as ground to clear and one someone
/// stands on as planned; any other tile that can't go up is left out, in
/// red.
fn fit_of(tile: &WallTile, open: Fit, waits: bool) -> Fit {
    match tile.fits {
        Ok(()) => open,
        Err(Refusal::Overgrown) if waits => Fit::Overgrown,
        Err(why) if waits && gc_sim::walls::passing(why) => Fit::Planned,
        Err(_) => Fit::Refused,
    }
}

/// What ordering a line whose tiles are `plan` would do: how many go up
/// (or are planned) and how many are left out, or why nothing is ordered:
/// none of it can go up, or it is a bridge (`whole`) and some of it can't.
fn outcome(plan: &[WallTile], waits: bool, whole: bool) -> Result<(usize, usize), Refusal> {
    let goes = |t: &&WallTile| match t.fits {
        Ok(()) => true,
        Err(why) => waits && gc_sim::walls::passing(why),
    };
    let n = plan.iter().filter(goes).count();
    let out = plan.len() - n;
    match plan.iter().find(|t| !goes(t)).and_then(|t| t.fits.err()) {
        Some(why) if n == 0 || whole => Err(why),
        _ => Ok((n, out)),
    }
}

/// The hint's words for the tiles of `plan` that wait as plans.
fn waiting(plan: &[WallTile], waits: bool) -> &'static str {
    let has = |why| waits && plan.iter().any(|t| t.fits == Err(why));
    match (has(Refusal::Overgrown), has(Refusal::Crowded)) {
        (true, _) => ", ground to clear first",
        (false, true) => ", some once the way is clear",
        (false, false) => "",
    }
}

/// The hint's words for tiles left out of a line.
fn left_out(out: usize) -> String {
    if out == 0 {
        String::new()
    } else {
        format!(", {out} left out (red)")
    }
}

/// What the wall tool is set to while it is armed (`hud.wall_mode`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WallMode {
    /// Plan the wall as a blueprint instead of ordering a worker to build it.
    pub blueprint: bool,
    /// Drawing a ring, with the corners clicked so far; `None` is the line
    /// tool.
    pub ring: Option<Vec<Tile>>,
    /// A bridge's width: which of [`BRIDGE_WIDTHS`].
    pub width: usize,
    /// The ring's gate and tower suggestions are turned off.
    pub no_spots: bool,
}

impl Default for WallMode {
    fn default() -> Self {
        WallMode {
            blueprint: false,
            ring: None,
            width: BRIDGE_WIDTHS
                .iter()
                .position(|&w| w == STANDARD)
                .unwrap_or(0),
            no_spots: false,
        }
    }
}

impl WallMode {
    /// The width a bridge is drawn, in tiles.
    pub fn bridge_width(&self) -> u8 {
        BRIDGE_WIDTHS[self.width.min(BRIDGE_WIDTHS.len() - 1)]
    }

    /// The width a deck is drawn: a bridge's, or for a dam (`dam`) the
    /// widest of [`DAM_WIDTHS`] the choice allows.
    pub fn deck_width(&self, dam: bool) -> u8 {
        let widths = deck_widths(dam);
        widths[self.width.min(widths.len() - 1)]
    }

    /// The name of the width chosen for a deck (a dam's if `dam`).
    fn deck_width_name(&self, dam: bool) -> &'static str {
        width_name(self.width.min(deck_widths(dam).len() - 1))
    }
}

/// The widths a deck may be drawn: a dam's (`dam`) or a bridge's.
fn deck_widths(dam: bool) -> &'static [u8] {
    if dam { &DAM_WIDTHS } else { &BRIDGE_WIDTHS }
}

/// A deck in a word: "dam" (`dam`) or "bridge".
fn deck_word(dam: bool) -> &'static str {
    if dam { "dam" } else { "bridge" }
}

/// A dam's floodplain on the ghost: blue; and a building of yours it would
/// drown: red.
const DAM_FLOODED: [u8; 4] = [70, 140, 235, 110];
const DAM_DROWNS: [u8; 4] = [235, 50, 40, 190];

/// What a drag preview was worked out from; while it stays the same, so
/// does the preview.
#[derive(Clone, Debug, PartialEq, Eq)]
struct DragKey {
    path: DrawnPath,
    width: u8,
    blueprint: bool,
    building: BuildingId,
    tick: u32,
}

/// What a dam being drawn would flood once full: the floodplain and your
/// buildings that would drown, as blocks of tiles `[x, y, w, d]` (none
/// when it is refused). While its key stays the same, so does it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DamFlood {
    key: (BuildingId, [i32; 4], u8, u32),
    flooded: Vec<[i32; 4]>,
    drowns: Vec<[i32; 4]>,
}

/// Tiles `(x, y)` joined into blocks: a run down one column is one block.
fn column_blocks(tiles: &[(i32, i32)]) -> Vec<[i32; 4]> {
    let mut sorted = tiles.to_vec();
    sorted.sort_unstable();
    let mut out: Vec<[i32; 4]> = Vec::new();
    for (x, y) in sorted {
        match out.last_mut() {
            Some(b) if b[0] == x && b[1] + b[3] == y && b[3] < 255 => b[3] += 1,
            _ => out.push([x, y, 1, 1]),
        }
    }
    out
}

/// What the tool shows for a drag as it would be ordered now: the
/// simulation's check of the curve and the tiles to draw, each with the
/// line it lies along.
pub struct DragPreview {
    pub piece: Piece,
    /// Each tile to draw: how it fits, its chord of the path, and its
    /// piece of the wall as it would stand joined to the walls there.
    ghost: Vec<(Tile, Fit, [i32; 4], Option<buildings::WallPiece>)>,
    key: DragKey,
}

/// A name for the bridge width at place `index` of [`BRIDGE_WIDTHS`].
pub fn width_name(index: usize) -> &'static str {
    ["Narrow", "Standard", "Wide"][index.min(2)]
}

/// What the ring preview was worked out from; while it stays the same, so
/// does the preview.
#[derive(Clone, Debug, PartialEq, Eq)]
struct RingKey {
    corners: Vec<Tile>,
    closing: bool,
    blueprint: bool,
    no_spots: bool,
    building: BuildingId,
    tick: u32,
}

/// What the tool shows for the ring as it would be ordered now: the corners
/// clicked and the one under the mouse, closed.
pub struct RingPreview {
    pub pieces: Vec<Piece>,
    /// How many tiles the sendable pieces lay, each once.
    pub laid: usize,
    /// Where gates would suit (drawn, not placed).
    pub gates: Vec<GateSpot>,
    /// Where towers would cover the wall, by their north-west tiles (drawn,
    /// not placed).
    pub towers: Vec<Tile>,
    /// A click now would close the ring.
    pub closing: bool,
    key: RingKey,
}

impl Running {
    /// The tile the wall being drawn goes on from, once its start is
    /// clicked (in a ring, the last corner).
    fn wall_from(&self) -> Option<(i32, i32)> {
        match (&self.hud.wall_mode.ring, self.hud.armed) {
            (Some(ring), Some(Armed::Wall(..))) => ring.last().copied(),
            (None, Some(Armed::Wall(_, from))) => from,
            _ => None,
        }
    }

    /// Whether the wall tool is armed with a bridge or a dam (a deck).
    fn bridge_armed(&self) -> bool {
        matches!(self.hud.armed, Some(Armed::Wall(b, _)) if self.buildings.is_deck(b))
    }

    /// Whether the wall tool is armed with a dam.
    fn dam_armed(&self) -> bool {
        matches!(self.hud.armed, Some(Armed::Wall(b, _)) if self.buildings.is_dam(b))
    }

    /// The role of the building the wall tool is armed with.
    fn armed_role(&self) -> Option<Role> {
        let Some(Armed::Wall(b, _)) = self.hud.armed else {
            return None;
        };
        self.buildings.stats.get(usize::from(b)).map(|s| s.role)
    }

    /// The places a wall of yours likes to end on: the ends of your own
    /// walls, your towers and your gates; for a bridge, stakes or a
    /// barricade, the ends of your own works of that kind.
    fn wall_anchors(&self) -> Vec<Anchor> {
        let Some(all) = self.world.structures() else {
            return Vec::new();
        };
        let side = self.sandbox.side;
        // Walls, bridges and each field work snap to their own.
        let kind = |role: Role| match role {
            Role::Bridge
            | Role::Dam
            | Role::Ramp
            | Role::Stakes
            | Role::Barricade
            | Role::Bank
            | Role::Channel => role,
            _ => Role::Wall,
        };
        let armed = kind(self.armed_role().unwrap_or(Role::Wall));
        let mut out = Vec::new();
        for s in all.iter().filter(|s| s.owner == side) {
            let Some(stats) = self.buildings.stats.get(usize::from(s.building)) else {
                continue;
            };
            if kind(stats.role) != armed {
                continue;
            }
            let rect = [s.tile.0, s.tile.1, i32::from(s.width), i32::from(s.depth)];
            let drawn = s.drawing.and_then(|id| self.world.drawing(id));
            if let Some(d) = drawn {
                // A drawn curve: its two end tiles.
                let (a, b) = d.path.ends();
                for end in [a, b] {
                    if s.tile == end {
                        out.push(Anchor { rect, joins: true });
                    }
                }
            } else if let Some([x0, y0, x1, y1]) = s.line {
                // Each end once, from the tile that is the end.
                for end in [(x0, y0), (x1, y1)] {
                    if s.tile == end {
                        out.push(Anchor { rect, joins: true });
                    }
                }
            } else if stats.flags & GATE != 0 {
                out.push(Anchor { rect, joins: true });
            } else if stats.role == Role::Defence {
                out.push(Anchor { rect, joins: false });
            }
        }
        // The ends of your planned lines, too (blueprints are walls only).
        for p in (self.world.plans().iter()).filter(|p| p.owner == side && armed == Role::Wall) {
            let [x0, y0, x1, y1] = p.line.map(i32::from);
            if p.tile == (x0, y0) || p.tile == (x1, y1) {
                out.push(Anchor {
                    rect: [p.tile.0, p.tile.1, 1, 1],
                    joins: true,
                });
            }
        }
        out
    }

    /// The tile the mouse picks for an end of the wall.
    fn wall_tile_now(&self, anchors: &[Anchor]) -> Option<(i32, i32)> {
        let at = self.ground_under_cursor()?;
        let tiles = self.heightmap.tiles as i32;
        let (x, y) = if self.input.shift && self.wall_from().is_some() {
            (at.x.floor() as i32, at.y.floor() as i32)
        } else {
            self.snap_at(at, anchors)
        };
        Some((x.clamp(0, tiles - 1), y.clamp(0, tiles - 1)))
    }

    /// Whether the tool's line is one that closes a way on the ground (a
    /// wall, stakes or a barricade), which snaps to cliffs and water.
    fn meets_rough(&self) -> bool {
        !matches!(
            self.armed_role(),
            Some(Role::Bridge | Role::Dam | Role::Ramp) | None
        )
    }

    /// What tile `t` is to a line of `building`.
    fn line_ground(&self, building: BuildingId, t: Tile) -> Ground {
        let max = self.heightmap.tiles as i32;
        if !(0..max).contains(&t.0) || !(0..max).contains(&t.1) {
            return Ground::Walk;
        }
        let side = self.sandbox.side;
        let built =
            self.built_at(t) || (self.world.plans().iter()).any(|p| p.owner == side && p.tile == t);
        if built {
            return Ground::Built;
        }
        // Nobody walks there if no part of the tile can be stood on.
        let nav = self.world.nav();
        let at = |x: f32, y: f32| fx_vec(Vec2::new(t.0 as f32 + x, t.1 as f32 + y));
        let stand = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)]
            .iter()
            .any(|&(x, y)| nav.standable(side, at(x, y)));
        if !stand {
            let water = self.world.terrain().wet(at(0.5, 0.5));
            return Ground::Blocked { water };
        }
        match self.world.wall_ground(side, building, t) {
            Ok(()) | Err(Refusal::Overgrown) => Ground::Open,
            Err(_) => Ground::Walk,
        }
    }

    /// Whether a building stands on tile `t` (another side's traps, which
    /// are hidden, aside).
    fn built_at(&self, (x, y): Tile) -> bool {
        let side = self.sandbox.side;
        self.world.structures().is_some_and(|all| {
            all.iter().any(|s| {
                (s.tile.0..s.tile.0 + i32::from(s.width)).contains(&x)
                    && (s.tile.1..s.tile.1 + i32::from(s.depth)).contains(&y)
                    && (s.owner == side || !self.buildings.is_trap(s.building))
            })
        })
    }

    /// The tile picked for an end at ground point `at`: an anchor's, else a
    /// tile against a cliff or water in reach, else the one under it. Shift
    /// turns the cliffs off.
    fn snap_at(&self, at: Vec2, anchors: &[Anchor]) -> Tile {
        let Some(Armed::Wall(building, _)) = self.hud.armed else {
            return snap_tile(at, anchors);
        };
        let ground = |t| self.line_ground(building, t);
        let on = !self.input.shift && self.meets_rough();
        snap_point(
            at,
            anchors,
            on.then_some(&ground as &dyn Fn(Tile) -> Ground),
        )
    }

    /// The hint's words if an end of `line` stops a few tiles short of a
    /// cliff or water; `how` closes it.
    fn gap_hint(&self, building: BuildingId, line: [i32; 4], how: &str) -> Option<String> {
        let [x0, y0, x1, y1] = line;
        let (a, b) = ((x0, y0), (x1, y1));
        if a == b || !self.meets_rough() {
            return None;
        }
        let ground = |t| self.line_ground(building, t);
        [(b, a), (a, b)]
            .iter()
            .filter_map(|&(end, other)| rough_snap::gap_to_rough(end, other, &ground))
            .min_by_key(|g| g.0)
            .map(|(tiles, water)| rough_snap::gap_words(tiles, water, how))
    }

    /// The two ends of the wall as it would be drawn now: the start
    /// (or the tile under the mouse, before there is one) and the end.
    fn wall_ends_now(&self) -> Option<((i32, i32), (i32, i32))> {
        let anchors = self.wall_anchors();
        let tile = self.wall_tile_now(&anchors)?;
        let Some(from) = self.wall_from() else {
            return Some((tile, tile));
        };
        let to = if self.dam_armed() {
            // A dam goes square across the flow, at any angle (Shift keeps
            // it on an axis).
            if self.input.shift {
                axis_lock(from, tile)
            } else {
                tile
            }
        } else if self.bridge_armed() {
            // Only straight lines cross water.
            axis_lock(from, tile)
        } else if self.input.shift {
            lock_angle(from, tile)
        } else {
            tile
        };
        let max = self.heightmap.tiles as i32 - 1;
        // A ring's sides are cut to fit; a line stops short.
        let to = if self.hud.wall_mode.ring.is_some() {
            to
        } else {
            clamp_end(from, to)
        };
        Some((from, (to.0.clamp(0, max), to.1.clamp(0, max))))
    }

    /// The simulation's check of a wall from `from` to `to`: as drawn by a
    /// worker, or as a blueprint.
    fn wall_check(
        &self,
        building: BuildingId,
        blueprint: bool,
        from: Tile,
        to: Tile,
    ) -> Result<Vec<WallTile>, Refusal> {
        let side = self.sandbox.side;
        if self.buildings.is_deck(building) {
            let line = self.bridge_click_line(building, from, to);
            return self.world.line_plan(side, building, &line);
        }
        let mut plan = if blueprint {
            self.world.blueprint(side, building, from, to)
        } else {
            self.world.wall_plan(side, building, from, to)
        }?;
        // A building the viewer doesn't know is gone still takes up its
        // ground.
        for t in &mut plan {
            if self.known.gone_over([t.tile.0, t.tile.1, 1, 1]) {
                t.fits = Err(Refusal::Built);
            }
        }
        Ok(plan)
    }

    /// The bridge a click on each bank draws: straight, as wide as chosen.
    fn bridge_click_line(&self, building: BuildingId, from: Tile, to: Tile) -> Line {
        let width = self
            .hud
            .wall_mode
            .deck_width(self.buildings.is_dam(building));
        Line::drawn(DrawnPath::straight(from, to), width)
    }

    /// The press that may start a drag: the tile it is on (snapped to your
    /// own works, as a click is).
    pub fn begin_wall_drag(&mut self) {
        if !matches!(self.hud.armed, Some(Armed::Wall(..))) {
            return;
        }
        let Some(at) = self.ground_under_cursor() else {
            return;
        };
        let max = self.heightmap.tiles as i32 - 1;
        let t = self.snap_at(at, &self.wall_anchors());
        self.hud.wall_drag = Some(Drag::new((t.0.clamp(0, max), t.1.clamp(0, max))));
    }

    /// The path `drag` draws with the mouse where it is: a curve through the
    /// points dropped (a loop in ring mode), or with Shift a straight line
    /// in 15 degree steps. None until it has travelled far enough to be a
    /// drag.
    fn drag_path(&self, drag: &Drag) -> Option<DrawnPath> {
        if !drag.live {
            return None;
        }
        let at = self.ground_under_cursor()?;
        let max = self.heightmap.tiles as i32 - 1;
        let end = if self.input.shift {
            (at.x.floor() as i32, at.y.floor() as i32)
        } else {
            self.snap_at(at, &self.wall_anchors())
        };
        let end = (end.0.clamp(0, max), end.1.clamp(0, max));
        let start = (i32::from(drag.raw[0].0) / 2, i32::from(drag.raw[0].1) / 2);
        let ring = self.hud.wall_mode.ring.is_some();
        let bridge = self.bridge_armed();
        let path = if self.dam_armed() {
            // A dam is straight: two points, no bends.
            let to = if self.input.shift {
                axis_lock(start, end)
            } else {
                end
            };
            if to == start {
                return None;
            }
            DrawnPath::straight(start, to)
        } else if self.input.shift && !ring {
            let to = if bridge {
                axis_lock(start, end)
            } else {
                clamp_end(start, lock_angle(start, end))
            };
            let to = (to.0.clamp(0, max), to.1.clamp(0, max));
            if to == start {
                return None;
            }
            DrawnPath::straight(start, to)
        } else {
            drawn_tool::path(&drag.raw, centre_half(end), ring, !bridge)?
        };
        Some(path)
    }

    /// The simulation's check of the drag as it would be ordered now, with
    /// the tiles to draw. `old` is the last frame's, kept while nothing it
    /// was worked out from has changed.
    fn drag_preview(&self, building: BuildingId, old: Option<DragPreview>) -> Option<DragPreview> {
        let drag = self.hud.wall_drag.as_ref()?;
        let path = self.drag_path(drag)?;
        let bridge = self.bridge_armed();
        let width = if bridge {
            self.hud.wall_mode.deck_width(self.dam_armed())
        } else {
            1
        };
        let blueprint = self.hud.wall_mode.blueprint;
        let key = DragKey {
            path,
            width,
            blueprint,
            building,
            // Rebuilt once a second: the ground changes slowly enough.
            tick: self.world.tick_count() / gc_sim::TICKS_PER_SECOND,
        };
        if let Some(old) = old.filter(|o| o.key == key) {
            return Some(old);
        }
        let line = Line::drawn(path, width);
        let side = self.sandbox.side;
        let plan = if blueprint {
            self.world.line_blueprint(side, building, &line)
        } else {
            self.world.line_plan(side, building, &line)
        };
        let curve = path.curve();
        let chord = |t| curve.chord(t).map(i32::from);
        let open = if blueprint { Fit::Blueprint } else { Fit::Open };
        let waits = self.wall_waits(building, blueprint);
        let ghost: Vec<(Tile, Fit)> = match &plan {
            Ok(tiles) => (tiles.iter())
                .map(|t| (t.tile, fit_of(t, open, waits)))
                .collect(),
            // Far too long or not a path at all: no tiles to show in red.
            Err(_)
                if path.check().is_err()
                    || curve.length()
                        > 4 * gc_sim::walls::MAX_DRAWN_TILES as i64
                            * i64::from(gc_sim::drawn::SUB) =>
            {
                Vec::new()
            }
            Err(_) => {
                let tiles = if bridge {
                    curve.band(width)
                } else {
                    path.wall_tiles()
                };
                tiles.into_iter().map(|t| (t, Fit::Refused)).collect()
            }
        };
        // What you see is what goes up: each tile's piece as the finished
        // wall will show it, joined to the walls and gates standing.
        let tiles: Vec<Tile> = ghost.iter().map(|g| g.0).collect();
        let shapes = match self.buildings.line_kind(building) {
            Some(kind) => self.wall_lines.ghost(side, kind, &path, &tiles),
            None => Vec::new(),
        };
        let ghost = (ghost.into_iter().enumerate())
            .map(|(k, (tile, fit))| {
                let piece = shapes
                    .get(k)
                    .and_then(|s| s.as_ref())
                    .map(crate::wall_lines::Shape::piece);
                (tile, fit, chord(tile), piece)
            })
            .collect();
        let (a, b) = path.ends();
        Some(DragPreview {
            piece: Piece {
                line: [a.0, a.1, b.0, b.1],
                plan,
                waits,
            },
            ghost,
            key,
        })
    }

    /// Whether a line of `building` ordered now keeps its tiles that can't
    /// go up yet (someone stands there, something grows there) as plans a
    /// worker clears and builds after: a blueprint, or a wall a worker
    /// builds. A grown wall, a bridge and field works leave them out.
    fn wall_waits(&self, building: BuildingId, blueprint: bool) -> bool {
        blueprint
            || (self.buildings.line_kind(building) == Some(crate::wall_lines::Kind::Wall)
                && !self.buildings.is_grown(building))
    }

    fn wall_preview(&self, building: BuildingId) -> Option<Piece> {
        let (from, to) = self.wall_ends_now()?;
        Some(Piece {
            line: [from.0, from.1, to.0, to.1],
            plan: self.wall_check(building, self.hud.wall_mode.blueprint, from, to),
            waits: self.wall_waits(building, self.hud.wall_mode.blueprint),
        })
    }

    /// The sides of a ring through `corners`, cut into orders: each
    /// side's own price is left to `order_ring`, which asks for the whole.
    fn ring_pieces(&self, building: BuildingId, blueprint: bool, corners: &[Tile]) -> Vec<Piece> {
        let side = self.sandbox.side;
        // A ring is bought whole, so a drawn side is checked for tier and
        // ground only; `order_ring` prices the lot and checks the room.
        let check = |from, to| {
            if blueprint {
                self.world.blueprint(side, building, from, to)
            } else {
                self.world.wall_fits(side, building, from, to)
            }
        };
        ring_tool::ring_pieces(corners, &check, self.wall_waits(building, blueprint))
    }

    /// Whether a click now would close the ring: it has three corners and
    /// the mouse is on the first.
    fn closes_ring(&self) -> bool {
        let Some(ring) = self.hud.wall_mode.ring.as_ref().filter(|r| r.len() >= 3) else {
            return false;
        };
        self.ground_under_cursor()
            .is_some_and(|at| at.distance(buildings::centre_of(ring[0], 1, 1)) <= SNAP_REACH)
    }

    /// The straight runs from each main building of yours to its nearest
    /// seeps and veins, which a ring crosses where a gate would help.
    fn gate_routes(&self) -> Vec<(Vec2, Vec2)> {
        let (Some(all), Some(economy)) = (self.world.structures(), self.world.economy()) else {
            return Vec::new();
        };
        let side = self.sandbox.side;
        let mains: Vec<Vec2> = (all.iter())
            .filter(|s| s.owner == side)
            .filter(|s| {
                (self.buildings.stats.get(usize::from(s.building)))
                    .is_some_and(|b| b.role == Role::Main)
            })
            .map(|s| buildings::centre_of(s.tile, s.width, s.depth))
            .collect();
        let mut routes: Vec<(f32, Vec2, Vec2)> = economy
            .nodes()
            .filter(|n| n.left > 0)
            .filter_map(|n| {
                let at = from_fx_vec(n.at);
                (mains.iter())
                    .map(|&m| (m.distance(at), m, at))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
            })
            .filter(|r| r.0 <= GATE_ROUTE_REACH)
            .collect();
        routes.sort_by(|a, b| a.0.total_cmp(&b.0));
        routes
            .into_iter()
            .take(GATE_ROUTES)
            .map(|(_, from, to)| (from, to))
            .collect()
    }

    /// The bridge or ford nearest `middle` that the town would use, else
    /// the middle of the map.
    fn way_out(&self, middle: Vec2) -> Vec2 {
        let side = self.sandbox.side;
        let bridges = (self.world.structures().into_iter())
            .flat_map(gc_sim::structures::Structures::iter)
            .filter(|s| s.owner == side)
            .filter(|s| self.buildings.is_bridge(s.building))
            .map(|s| s.tile);
        (self.world.flood().fords())
            .chain(bridges)
            .map(|t| buildings::centre_of(t, 1, 1))
            .map(|p| (p.distance(middle), p))
            .filter(|&(d, _)| d <= GATE_CROSSING_REACH)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(Vec2::splat(self.heightmap.tiles as f32 / 2.0), |(_, p)| p)
    }

    /// Whether a tower of type `tower` could stand on `[x, y, w, d]`, going
    /// by the ground: what stands or grows there now can be moved off, and
    /// the price is not looked at.
    fn tower_fits(&self, wall: BuildingId, tower: BuildingId, [x, y, w, d]: [i32; 4]) -> bool {
        let side = self.sandbox.side;
        match self.world.can_lay(side, tower, (x, y), 0) {
            Ok(()) | Err(Refusal::Overgrown | Refusal::Crowded) => true,
            // The check stops at the price before it looks at the ground.
            Err(Refusal::Price) => (y..y + d).all(|y| {
                (x..x + w).all(|x| {
                    !self.built_at((x, y))
                        && matches!(
                            self.world.wall_ground(side, wall, (x, y)),
                            Ok(()) | Err(Refusal::Overgrown)
                        )
                })
            }),
            Err(_) => false,
        }
    }

    /// Where gates and towers would suit the ring through `corners`, whose
    /// wall lays `walls` (with `planned`, the tiles that wait).
    fn ring_spots(
        &self,
        building: BuildingId,
        corners: &[Tile],
        walls: &HashSet<Tile>,
    ) -> (Vec<GateSpot>, Vec<Tile>) {
        let ring = ring_tool::ring_loop(corners);
        let side = self.sandbox.side;
        let mine = || {
            (self.world.structures().into_iter())
                .flat_map(gc_sim::structures::Structures::iter)
                .filter(move |s| s.owner == side)
        };
        // A ring that already has a gate of yours in it needs none.
        let gated = mine()
            .filter(|s| self.buildings.is_gate(s.building))
            .any(|s| {
                ring.iter().any(|t| {
                    (s.tile.0..s.tile.0 + i32::from(s.width)).contains(&t.0)
                        && (s.tile.1..s.tile.1 + i32::from(s.depth)).contains(&t.1)
                })
            });
        let mut gates = Vec::new();
        let mut gate_tiles = Vec::new();
        if let Some(gate) = self.buildings.gate_for(building)
            && let Some(stats) = self.buildings.stats.get(usize::from(gate))
            && !gated
        {
            let middle = corners
                .iter()
                .map(|&t| buildings::centre_of(t, 1, 1))
                .sum::<Vec2>()
                / corners.len() as f32;
            gates = ring_tool::gate_spots(&GateAsk {
                ring: &ring,
                corners,
                walls,
                routes: &self.gate_routes(),
                facing: self.way_out(middle),
                long: usize::from(stats.width.max(stats.depth)),
                long_along_x: stats.width >= stats.depth,
            });
            for spot in &gates {
                let (w, d) = stats.size(spot.turn);
                let (x, y) = buildings::tile_for(buildings::centre_of(spot.tile, 1, 1), w, d);
                for y in y..y + i32::from(d) {
                    gate_tiles.extend((x..x + i32::from(w)).map(|x| (x, y)));
                }
            }
        }
        let mut towers = Vec::new();
        if let Some(tower) = self.buildings.tower_for(building)
            && let Some(stats) = self.buildings.stats.get(usize::from(tower))
            && let Some(attack) = stats.attack
        {
            let range = fx_to_f32(attack.range);
            // The wall that no tower of yours reaches yet.
            let standing: Vec<(Vec2, f32)> = mine()
                .filter_map(|s| {
                    let reach = self.buildings.stats.get(usize::from(s.building))?.attack?;
                    let at = buildings::centre_of(s.tile, s.width, s.depth);
                    Some((at, fx_to_f32(reach.range)))
                })
                .collect();
            let bare: Vec<Tile> = (ring.iter().copied())
                .filter(|t| walls.contains(t))
                .filter(|&t| {
                    let at = buildings::centre_of(t, 1, 1);
                    standing.iter().all(|&(p, r)| p.distance(at) > r)
                })
                .collect();
            let (w, d) = stats.size(0);
            towers = ring_tool::tower_spots(
                &TowerAsk {
                    ring: &ring,
                    corners,
                    bare: &bare,
                    gates: &gate_tiles,
                    range,
                    size: (i32::from(w), i32::from(d)),
                },
                &|rect| self.tower_fits(building, tower, rect),
            );
        }
        (gates, towers)
    }

    /// The ring as it would be ordered now. `old` is the last frame's, kept
    /// as it is while nothing it was worked out from has changed.
    fn ring_preview(&self, building: BuildingId, old: Option<RingPreview>) -> Option<RingPreview> {
        let points = self.hud.wall_mode.ring.as_ref()?;
        let (_, cursor) = self.wall_ends_now()?;
        let closing = self.closes_ring();
        let mut corners = points.clone();
        if !closing && corners.last() != Some(&cursor) {
            corners.push(cursor);
        }
        let blueprint = self.hud.wall_mode.blueprint;
        let key = RingKey {
            corners,
            closing,
            blueprint,
            no_spots: self.hud.wall_mode.no_spots,
            building,
            // Rebuilt once a second: the ground changes slowly enough.
            tick: self.world.tick_count() / gc_sim::TICKS_PER_SECOND,
        };
        if let Some(old) = old.filter(|o| o.key == key) {
            return Some(old);
        }
        let pieces = self.ring_pieces(building, blueprint, &key.corners);
        let laid = ring_tool::laid_tiles(&pieces, blueprint);
        let (gates, towers) = if key.corners.len() >= 3 && !key.no_spots {
            // Towers cover the tiles that wait as well.
            let walls = ring_tool::laid_tiles(&pieces, true);
            self.ring_spots(building, &key.corners, &walls)
        } else {
            (Vec::new(), Vec::new())
        };
        Some(RingPreview {
            pieces,
            laid: laid.len(),
            gates,
            towers,
            closing,
            key,
        })
    }

    /// Choose the wall tool for `building`.
    pub fn arm_wall(&mut self, building: BuildingId) {
        self.hud.wall_mode = WallMode::default();
        self.hud.armed = Some(Armed::Wall(building, None));
    }

    /// A key while the wall tool is armed: `B` switches between building and
    /// planning blueprints, `O` between lines and the ring, and Enter closes
    /// a ring. Whether the key was the tool's.
    pub fn wall_key(&mut self, code: KeyCode) -> bool {
        let Some(Armed::Wall(building, _)) = self.hud.armed else {
            return false;
        };
        let (ramp, field) = (
            self.buildings.is_ramp(building),
            self.buildings.is_fieldwork(building),
        );
        if (ramp || field) && matches!(code, KeyCode::KeyB | KeyCode::KeyO) {
            let (what, lines) = if ramp {
                ("A ramp is", "drawn from its foot to its top")
            } else {
                ("Field works are", "drawn as lines")
            };
            self.refuse(if code == KeyCode::KeyB {
                format!("{what} built by workers at once: no blueprints.")
            } else {
                format!("{what} {lines}: no rings.")
            });
            return true;
        }
        if matches!(code, KeyCode::BracketLeft | KeyCode::BracketRight) {
            if !self.buildings.is_deck(building) {
                return false;
            }
            let dam = self.buildings.is_dam(building);
            let last = deck_widths(dam).len() - 1;
            let now = self.hud.wall_mode.width;
            self.hud.wall_mode.width = if code == KeyCode::BracketLeft {
                now.saturating_sub(1)
            } else {
                (now + 1).min(last)
            };
            let w = self.hud.wall_mode.deck_width(dam);
            self.tell(format!(
                "{} width: {}, {w} tiles across. [ narrower, ] wider.",
                if dam { "Dam" } else { "Bridge" },
                self.hud.wall_mode.deck_width_name(dam)
            ));
            return true;
        }
        if self.buildings.is_deck(building) && matches!(code, KeyCode::KeyB | KeyCode::KeyO) {
            let what = deck_word(self.buildings.is_dam(building));
            self.refuse(if code == KeyCode::KeyB {
                format!("A {what} is built by workers at once: it has no blueprints.")
            } else {
                format!("A {what} goes from bank to bank: no rings.")
            });
            return true;
        }
        match code {
            KeyCode::KeyB => {
                if self.buildings.is_grown(building) {
                    self.refuse("A grown wall takes no worker, so it has no blueprints.".into());
                } else {
                    let on = !self.hud.wall_mode.blueprint;
                    self.hud.wall_mode.blueprint = on;
                    self.tell(if on {
                        "Blueprints: nothing is paid until a worker builds each tile. B goes back."
                            .into()
                    } else {
                        "Building: a worker is sent and the wall is paid for at once.".into()
                    });
                }
            }
            KeyCode::KeyO => {
                let on = self.hud.wall_mode.ring.is_none();
                self.hud.wall_mode.ring = on.then(Vec::new);
                self.hud.armed = Some(Armed::Wall(building, None));
                self.tell(if on {
                    "Ring: click each corner, then the first one again (or Enter) to close it."
                        .into()
                } else {
                    "Lines: click where the wall starts.".into()
                });
            }
            KeyCode::KeyT => {
                if self.hud.wall_mode.ring.is_none() {
                    return false;
                }
                let off = !self.hud.wall_mode.no_spots;
                self.hud.wall_mode.no_spots = off;
                self.tell(if off {
                    "Gate and tower spots hidden. T shows them.".into()
                } else {
                    "Gold spots show where a gate and towers would suit. T hides them.".into()
                });
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if self.hud.wall_mode.ring.is_none() {
                    return false;
                }
                self.order_ring(building);
            }
            _ => return false,
        }
        true
    }

    /// The ghost of the wall: one tile before it has a start, then every
    /// tile of the line (or of the ring, with the gates it suggests). This
    /// also works out the preview for the frame, which the hint reads too.
    pub fn push_wall_ghost(&mut self) {
        let Some(Armed::Wall(id, _)) = self.hud.armed else {
            self.hud.wall_preview = None;
            self.hud.ring_preview = None;
            self.hud.wall_drag = None;
            self.hud.drag_preview = None;
            self.hud.dam_flood = None;
            self.hud.wall_mode = WallMode::default();
            return;
        };
        // A drag follows the mouse while the button is held.
        let at = self.ground_under_cursor();
        if self.input.left_down.is_none() {
            self.hud.wall_drag = None;
        } else if let (Some(drag), Some(at)) = (self.hud.wall_drag.as_mut(), at) {
            drag.advance(at);
        }
        let old = self.hud.drag_preview.take();
        self.hud.drag_preview = self.drag_preview(id, old);
        self.push_dam_flood(id);
        let colour = color_of(&self.parties, self.sandbox.side);
        let hm = &self.heightmap;
        let ground = |x, z| hm.surface_at(x, z);
        let blueprint = self.hud.wall_mode.blueprint;
        let open = if blueprint { Fit::Blueprint } else { Fit::Open };
        let look = self.buildings.wall_look(id, false);
        let waits = self.wall_waits(id, blueprint);
        if let Some(drag) = &self.hud.drag_preview {
            self.hud.wall_preview = None;
            self.hud.ring_preview = None;
            for &(tile, fit, line, piece) in &drag.ghost {
                buildings::push_wall_ghost(
                    line,
                    look,
                    std::iter::once((tile, fit, piece)),
                    colour,
                    ground,
                    &mut self.instances,
                );
            }
            return;
        }
        if self.hud.wall_mode.ring.is_some() {
            self.hud.wall_preview = None;
            let old = self.hud.ring_preview.take();
            self.hud.ring_preview = self.ring_preview(id, old);
            let Some(ring) = &self.hud.ring_preview else {
                return;
            };
            // The corners and joins are shared by two pieces: drawn once.
            let mut drawn = HashSet::new();
            for piece in &ring.pieces {
                let tiles = ghost_tiles(piece, open, waits)
                    .into_iter()
                    .filter(|&(t, _)| drawn.insert(t))
                    .map(|(t, fit)| (t, fit, None));
                buildings::push_wall_ghost(
                    piece.line,
                    look,
                    tiles,
                    colour,
                    ground,
                    &mut self.instances,
                );
            }
            let gate = self.buildings.gate_for(id);
            let tower = self.buildings.tower_for(id);
            let gates = (ring.gates.iter()).map(|g| {
                let at = buildings::centre_of(g.tile, 1, 1);
                (gate, Some(at), (0, 0), g.turn)
            });
            let towers = ring.towers.iter().map(|&t| (tower, None, t, 0));
            for (kind, at, tile, turn) in gates.chain(towers) {
                let Some(stats) = kind.and_then(|b| self.buildings.stats.get(usize::from(b)))
                else {
                    continue;
                };
                let (w, d) = stats.size(turn);
                let tile = at.map_or(tile, |at| buildings::tile_for(at, w, d));
                buildings::push_ghost(
                    stats,
                    tile,
                    turn,
                    Fit::Suggested,
                    colour,
                    false,
                    ground,
                    &mut self.instances,
                );
            }
            return;
        }
        self.hud.ring_preview = None;
        self.hud.wall_preview = self.wall_preview(id);
        let Some(piece) = &self.hud.wall_preview else {
            return;
        };
        buildings::push_wall_ghost(
            piece.line,
            look,
            (ghost_tiles(piece, open, waits).into_iter()).map(|(t, fit)| (t, fit, None)),
            colour,
            ground,
            &mut self.instances,
        );
    }

    /// While a dam is being drawn: work out what its reservoir would flood
    /// (once a second, or when the line changes) and ghost it: the
    /// floodplain in blue, your buildings that would drown in red.
    fn push_dam_flood(&mut self, id: BuildingId) {
        let line = if !self.buildings.is_dam(id) {
            None
        } else if let Some(drag) = &self.hud.drag_preview {
            Some(drag.piece.line)
        } else if self.wall_from().is_some() {
            self.wall_ends_now().map(|(a, b)| [a.0, a.1, b.0, b.1])
        } else {
            None
        };
        let Some(line @ [x0, y0, x1, y1]) = line.filter(|l| l[..2] != l[2..]) else {
            self.hud.dam_flood = None;
            return;
        };
        let width = self.hud.wall_mode.deck_width(true);
        let tick = self.world.tick_count() / gc_sim::TICKS_PER_SECOND;
        let key = (id, line, width, tick);
        if self.hud.dam_flood.as_ref().is_none_or(|d| d.key != key) {
            let path = DrawnPath::straight((x0, y0), (x1, y1));
            let side = self.sandbox.side;
            let made = self.world.dam_preview(side, id, &Line::drawn(path, width));
            let (flooded, drowns) = made.map_or_else(
                |_| (Vec::new(), Vec::new()),
                |p| (column_blocks(&p.flooded), self.footprints(&p.drowns)),
            );
            self.hud.dam_flood = Some(DamFlood {
                key,
                flooded,
                drowns,
            });
        }
        let Some(flood) = &self.hud.dam_flood else {
            return;
        };
        let hm = &self.heightmap;
        let ground = |x, z| hm.surface_at(x, z);
        for &area in &flood.flooded {
            buildings::push_plate(area, DAM_FLOODED, ground, &mut self.instances);
        }
        for &area in &flood.drowns {
            buildings::push_plate(area, DAM_DROWNS, ground, &mut self.instances);
        }
    }

    /// The footprints of the structures `handles`, as blocks of tiles.
    fn footprints(&self, handles: &[gc_sim::StructureHandle]) -> Vec<[i32; 4]> {
        let Some(all) = self.world.structures() else {
            return Vec::new();
        };
        (handles.iter())
            .filter_map(|&h| all.get(h))
            .map(|s| [s.tile.0, s.tile.1, i32::from(s.width), i32::from(s.depth)])
            .collect()
    }

    /// Your own planned tiles, as faint blue slabs along the lines they were
    /// planned in. Only yours: another side's plans are never drawn.
    pub fn push_plan_ghosts(&mut self) {
        if !self.conquest_match() || self.watching.is_some() {
            return;
        }
        let side = self.sandbox.side;
        let colour = color_of(&self.parties, side);
        let hm = &self.heightmap;
        let ground = |x, z| hm.surface_at(x, z);
        for p in self.world.plans().iter().filter(|p| p.owner == side) {
            buildings::push_wall_ghost(
                p.line.map(i32::from),
                self.buildings.wall_look(p.building, false),
                std::iter::once((p.tile, Fit::Planned, None)),
                colour,
                ground,
                &mut self.instances,
            );
        }
    }

    /// The line of the planned tile of yours under the mouse, if there is
    /// one: the ray through the mouse against each tile's slab (so a click
    /// on the slab's top finds it, not the ground behind it), then the
    /// tile of the ground under the mouse.
    pub fn plan_under_cursor(&self) -> Option<[i16; 4]> {
        let side = self.sandbox.side;
        let plans = || self.world.plans().iter().filter(move |p| p.owner == side);
        if let Some((origin, dir)) = self.cursor_ray() {
            let hm = &self.heightmap;
            let ground = |x, z| hm.surface_at(x, z);
            let hit = plans()
                .filter_map(|p| {
                    let (x, z) = (p.tile.0 as f32, p.tile.1 as f32);
                    let low = ground(x + 0.5, z + 0.5) - 0.3;
                    let high = low + 0.3 + self.buildings.wall_look(p.building, false).height;
                    let (min, max) = (
                        glam::Vec3::new(x, low, z),
                        glam::Vec3::new(x + 1.0, high, z + 1.0),
                    );
                    buildings::ray_box(origin, dir, min, max).map(|t| (t, p.line))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, line)) = hit {
                return Some(line);
            }
        }
        let at = self.ground_under_cursor()?;
        let tile = (at.x.floor() as i32, at.y.floor() as i32);
        plans().find(|p| p.tile == tile).map(|p| p.line)
    }

    /// The click while the wall tool is armed: the first sets the start;
    /// the next sends the order (or plans the wall), and the wall goes on
    /// from its end. In a ring, each click is a corner.
    pub fn finish_walling(&mut self, building: BuildingId) {
        if let Some(mut drag) = self.hud.wall_drag.take() {
            if let Some(at) = self.ground_under_cursor() {
                drag.advance(at);
            }
            if drag.live {
                return self.finish_drag(building, &drag);
            }
        }
        self.hud.drag_preview = None;
        if self.hud.wall_mode.ring.is_some() {
            return self.click_ring(building);
        }
        let Some((from, to)) = self.wall_ends_now() else {
            return;
        };
        if self.wall_from().is_none() {
            self.hud.armed = Some(Armed::Wall(building, Some(from)));
            return;
        }
        let blueprint = self.hud.wall_mode.blueprint;
        let plan = match self.wall_check(building, blueprint, from, to) {
            Ok(plan) => plan,
            Err(why) => return self.refuse(self.why_now(building, why).into()),
        };
        if plan.is_empty() {
            self.refuse(if blueprint {
                "Those tiles are already walled or planned.".into()
            } else {
                "Your walls already stand there.".into()
            });
            return;
        }
        let waits = self.wall_waits(building, blueprint);
        if let Err(why) = outcome(&plan, waits, self.buildings.builds_out(building)) {
            return self.refuse(self.why_now(building, why).into());
        }
        if self.buildings.is_deck(building) {
            // Bridges and dams are always drawn lines, as wide as chosen.
            let Some(w) = self.nearest_worker(buildings::centre_of(from, 1, 1)) else {
                return;
            };
            let line = self.bridge_click_line(building, from, to);
            self.orders([Command::DrawLine {
                regiment: Some(w),
                building,
                path: line.path,
                width: line.width,
            }]);
            self.hud.armed = Some(Armed::Wall(building, None));
            return;
        }
        // The tool keeps both ends within the map, so these fit.
        let (from16, to16) = ((from.0 as i16, from.1 as i16), (to.0 as i16, to.1 as i16));
        if blueprint {
            // Planning needs no worker, and none is named.
            self.orders([Command::PlanWall {
                building,
                from: from16,
                to: to16,
            }]);
            self.hud.armed = Some(Armed::Wall(building, Some(to)));
            return;
        }
        // A wall grown along veins (the Brood's) takes no worker.
        let regiment = if self.buildings.is_grown(building) {
            None
        } else {
            let Some(w) = self.nearest_worker(buildings::centre_of(from, 1, 1)) else {
                return;
            };
            Some(w)
        };
        self.orders([Command::BuildWall {
            regiment,
            building,
            from: from16,
            to: to16,
        }]);
        // A wall goes on from its end with the next click; a ramp is whole.
        let goes_on = !self.buildings.builds_out(building);
        self.hud.armed = Some(Armed::Wall(building, goes_on.then_some(to)));
    }

    /// The button is let go after a drag: check the curve and send it (or
    /// plan it as a blueprint). In ring mode it is a loop.
    fn finish_drag(&mut self, building: BuildingId, drag: &Drag) {
        let Some(path) = self.drag_path(drag) else {
            return self.refuse("Drag a little further to draw it.".into());
        };
        let ring = self.hud.wall_mode.ring.is_some();
        let bridge = self.buildings.is_deck(building);
        let width = if bridge {
            self.hud
                .wall_mode
                .deck_width(self.buildings.is_dam(building))
        } else {
            1
        };
        let blueprint = self.hud.wall_mode.blueprint;
        let line = Line::drawn(path, width);
        let side = self.sandbox.side;
        let plan = if blueprint {
            self.world.line_blueprint(side, building, &line)
        } else {
            self.world.line_plan(side, building, &line)
        };
        match plan {
            Err(why) => return self.refuse(self.why_now(building, why).into()),
            Ok(plan) => {
                if plan.is_empty() {
                    return self.refuse(if blueprint {
                        "Those tiles are already walled or planned.".into()
                    } else {
                        "Your walls already stand there.".into()
                    });
                }
                let waits = self.wall_waits(building, blueprint);
                if let Err(why) = outcome(&plan, waits, self.buildings.builds_out(building)) {
                    return self.refuse(self.why_now(building, why).into());
                }
            }
        }
        let (a, b) = path.ends();
        if blueprint {
            self.orders([Command::PlanLine { building, path }]);
        } else {
            let regiment = if self.buildings.is_grown(building) {
                None
            } else {
                let Some(w) = self.nearest_worker(buildings::centre_of(a, 1, 1)) else {
                    return;
                };
                Some(w)
            };
            self.orders([Command::DrawLine {
                regiment,
                building,
                path,
                width,
            }]);
        }
        // An open wall goes on from its end with the next click.
        let goes_on = !ring && !self.buildings.builds_out(building) && !path.closed();
        self.hud.armed = Some(Armed::Wall(building, goes_on.then_some(b)));
        if ring {
            self.hud.wall_mode.ring = Some(Vec::new());
        }
        self.hud.drag_preview = None;
    }

    /// A click while drawing a ring: the first corner again closes and
    /// orders it; any other adds a corner.
    fn click_ring(&mut self, building: BuildingId) {
        let Some((_, to)) = self.wall_ends_now() else {
            return;
        };
        if self.closes_ring() {
            return self.order_ring(building);
        }
        if let Some(ring) = &mut self.hud.wall_mode.ring
            && ring.last() != Some(&to)
        {
            ring.push(to);
        }
    }

    /// Order the closed ring: one command per piece that can go (a worker
    /// draws every piece, or the pieces are planned as blueprints), leaving
    /// out what can't. The tool stays on, ready for the next ring.
    fn order_ring(&mut self, building: BuildingId) {
        let Some(corners) = self.hud.wall_mode.ring.clone() else {
            return;
        };
        if corners.len() < 3 {
            return self.refuse("A ring needs at least three corners.".into());
        }
        let blueprint = self.hud.wall_mode.blueprint;
        let pieces = self.ring_pieces(building, blueprint, &corners);
        let sendable = pieces.iter().filter(|p| p.sendable()).count();
        if sendable == 0 {
            let why = match (pieces.is_empty(), pieces.iter().find_map(Piece::why)) {
                (true, _) => Refusal::Rough,
                (false, Some(why)) => why,
                (false, None) => {
                    return self.refuse("Your walls already stand there.".into());
                }
            };
            return self.refuse(buildings::why(why).into());
        }
        // A blueprint plans the tiles that wait as well.
        let tiles = ring_tool::laid_tiles(&pieces, blueprint).len();
        if blueprint {
            let side = self.sandbox.side;
            let planned = self
                .world
                .plans()
                .iter()
                .filter(|p| p.owner == side)
                .count();
            if planned + tiles > MAX_PLANS {
                return self.refuse(format!(
                    "A side can plan at most {MAX_PLANS} tiles at once."
                ));
            }
        } else if let Some(stats) = self.buildings.stats.get(usize::from(building)) {
            let (grub, marrow) = wall_price(stats, tiles as u32);
            let bank = self.world.bank(self.sandbox.side);
            if bank.is_some_and(|b| b.grub < grub || b.marrow < marrow) {
                return self.refuse(format!(
                    "You can't afford the whole ring: it costs {}.",
                    buildings::price_text(grub, marrow)
                ));
            }
        }
        // Every piece names the same worker, the one nearest where it starts.
        let worker = if blueprint || self.buildings.is_grown(building) {
            None
        } else {
            let first = pieces
                .iter()
                .find(|p| p.sendable())
                .map_or(corners[0], |p| (p.line[0], p.line[1]));
            let Some(w) = self.nearest_worker(buildings::centre_of(first, 1, 1)) else {
                return self.refuse("Select a worker to build the ring.".into());
            };
            Some(w)
        };
        let commands = ring_tool::ring_commands(&pieces, building, blueprint, worker);
        self.orders(commands);
        self.hud.wall_mode.ring = Some(Vec::new());
        let left_out = pieces.iter().filter(|p| p.red()).count();
        let what = if blueprint { "planned" } else { "ordered" };
        let mut line = format!("Ring {what}: {tiles} tiles in {sendable} pieces");
        if left_out > 0 {
            line.push_str(&format!(", {left_out} left out (red)"));
        }
        self.tell(line);
    }

    /// `why` in words, for a bridge when one is armed (the wall words for
    /// rough ground and a crooked line don't fit it).
    fn why_now(&self, building: BuildingId, why: Refusal) -> &'static str {
        if self.buildings.is_dam(building) {
            dam_why(why)
        } else if self.buildings.is_bridge(building) {
            bridge_why(why)
        } else if self.buildings.is_fieldwork(building) {
            fieldwork_why(why)
        } else {
            buildings::why(why)
        }
    }

    /// The line shown while drawing a wall: the start to choose, or the
    /// length and price of the wall (or why it can't go up).
    pub fn wall_hint(&self) -> Option<String> {
        let Some(Armed::Wall(id, from)) = self.hud.armed else {
            return None;
        };
        let blueprint = self.hud.wall_mode.blueprint;
        if let Some(drag) = &self.hud.drag_preview {
            return self.drag_hint(id, &drag.piece);
        }
        if let Some(ring) = &self.hud.wall_mode.ring {
            let Some(preview) = self.hud.ring_preview.as_ref().filter(|_| !ring.is_empty()) else {
                return Some(ring_start_hint(blueprint));
            };
            let stats = self.buildings.stats.get(usize::from(id))?;
            let tiles = preview.laid;
            let (grub, marrow) = wall_price(stats, tiles as u32);
            let red = preview.pieces.iter().filter(|p| p.red()).count();
            return Some(ring_hint(
                tiles,
                (!blueprint)
                    .then(|| buildings::price_text(grub, marrow))
                    .as_deref(),
                red,
                ring.len() >= 3,
                preview.closing,
                Spots {
                    gates: preview.gates.len(),
                    towers: preview.towers.len(),
                    hidden: self.hud.wall_mode.no_spots,
                },
            ));
        }
        let bridge = self.buildings.is_deck(id);
        if from.is_none() {
            return Some(if self.buildings.is_dam(id) {
                dam_start_hint(self.hud.wall_mode.deck_width(true))
            } else if bridge {
                bridge_start_hint(self.hud.wall_mode.bridge_width())
            } else if self.buildings.is_fieldwork(id) {
                fieldwork_start_hint(self.buildings.name(id))
            } else {
                start_hint(blueprint)
            });
        }
        let stats = self.buildings.stats.get(usize::from(id))?;
        let Piece { plan, .. } = self.hud.wall_preview.as_ref()?;
        let plan = match plan {
            Ok(plan) => plan,
            Err(why) => return Some(self.why_now(id, *why).into()),
        };
        let waits = self.wall_waits(id, blueprint);
        let (n, out) = match outcome(plan, waits, self.buildings.builds_out(id)) {
            Ok(counts) => counts,
            Err(why) => return Some(self.why_now(id, why).into()),
        };
        // Only what goes up now is paid for now.
        let now = plan.iter().filter(|t| t.fits.is_ok()).count();
        let (grub, marrow) = wall_price(stats, now as u32);
        let price = (!blueprint).then(|| buildings::price_text(grub, marrow));
        let clear = format!("{}{}", waiting(plan, waits), left_out(out));
        let grown = self.buildings.is_grown(id);
        let line = self.hud.wall_preview.as_ref()?.line;
        if let Some(gap) = self.gap_hint(id, line, "click nearer") {
            return Some(gap_line(n, price.as_deref(), &clear, &gap));
        }
        Some(hint_line(n, price.as_deref(), &clear, grown))
    }

    /// The line shown while a curve is dragged: its length and price, or
    /// why it can't go up.
    fn drag_hint(&self, id: BuildingId, piece: &Piece) -> Option<String> {
        let stats = self.buildings.stats.get(usize::from(id))?;
        let plan = match &piece.plan {
            Ok(plan) => plan,
            Err(why) => return Some(self.why_now(id, *why).into()),
        };
        let blueprint = self.hud.wall_mode.blueprint;
        let waits = self.wall_waits(id, blueprint);
        let (n, out) = match outcome(plan, waits, self.buildings.builds_out(id)) {
            Ok(counts) => counts,
            Err(why) => return Some(self.why_now(id, why).into()),
        };
        // Only what goes up now is paid for now.
        let now = plan.iter().filter(|t| t.fits.is_ok()).count();
        let (grub, marrow) = wall_price(stats, now as u32);
        let price = (!blueprint).then(|| buildings::price_text(grub, marrow));
        let clear = format!("{}{}", waiting(plan, waits), left_out(out));
        if let Some(gap) = self.gap_hint(id, piece.line, "drag on") {
            return Some(gap_line(n, price.as_deref(), &clear, &gap));
        }
        let dam = self.buildings.is_dam(id);
        let bridge = self.buildings.is_deck(id).then(|| {
            (
                deck_word(dam),
                self.hud.wall_mode.deck_width_name(dam),
                self.hud.wall_mode.deck_width(dam),
            )
        });
        Some(drag_hint_line(
            n,
            price.as_deref(),
            &clear,
            self.buildings.is_grown(id),
            bridge,
        ))
    }

    /// A line for the status bar while some of the selected workers are
    /// working your planned walls.
    pub fn plans_hint(&self) -> Option<String> {
        let n = self
            .selected_workers()
            .filter(|&h| self.world.works_plans(h))
            .count();
        (n > 0).then(|| {
            format!(
                "{n} {} working your planned walls - any other order sends {} elsewhere",
                buildings::plural(n, "worker is", "workers are"),
                buildings::plural(n, "it", "them"),
            )
        })
    }
}

/// What `n` tiles of the wall `stats` cost, as (Grub, Marrow).
fn wall_price(stats: &BuildingStats, n: u32) -> (u32, u32) {
    (
        u32::from(stats.cost_grub) * n,
        u32::from(stats.cost_marrow) * n,
    )
}

/// The tiles of a checked line to draw, each with how it sits. A line that
/// only crosses your own walls plans no tile: show where it lies. A line
/// that can't be planned is all red.
fn ghost_tiles(piece: &Piece, open: Fit, waits: bool) -> Vec<(Tile, Fit)> {
    match &piece.plan {
        Ok(plan) => (plan.iter())
            .map(|t| (t.tile, fit_of(t, open, waits)))
            .collect(),
        Err(_) => {
            let [x0, y0, x1, y1] = piece.line;
            (gc_sim::walls::wall_tiles((x0, y0), (x1, y1)).unwrap_or_default())
                .into_iter()
                .map(|t| (t, Fit::Refused))
                .collect()
        }
    }
}

/// The hint before a bridge has a start; `width` is the width chosen.
fn bridge_start_hint(width: u8) -> String {
    let index = BRIDGE_WIDTHS.iter().position(|&w| w == width).unwrap_or(0);
    format!(
        "Drag a bridge from bank to bank, or click both banks - [ ] width: {}, {width} - right-click or Esc to stop",
        width_name(index)
    )
}

/// The hint while a curve is dragged: what it covers and costs, and how to
/// let go. `price` is `None` for a blueprint; `bridge` is the width's name
/// and size.
fn drag_hint_line(
    n: usize,
    price: Option<&str>,
    clear: &str,
    grown: bool,
    bridge: Option<(&str, &str, u8)>,
) -> String {
    let tiles = buildings::plural(n, "tile", "tiles");
    let head = match bridge {
        Some((what, name, w)) => format!("{name} {what}, {w} wide: {n} {tiles}"),
        None => format!("{n} {tiles}"),
    };
    let cost = match price {
        Some(price) => format!(", {price}"),
        None => ", paid as workers build them".into(),
    };
    let then = if price.is_none() {
        "let go to plan"
    } else if grown {
        "let go: it grows on its own"
    } else {
        "let go to build"
    };
    format!("{head}{cost}{clear} - {then} - Shift for straight - right-click to stop")
}

/// The hint before a dam has a start; `width` is the width chosen.
fn dam_start_hint(width: u8) -> String {
    let index = DAM_WIDTHS.iter().position(|&w| w == width).unwrap_or(0);
    format!(
        "Click both banks to draw a dam straight across a river - [ ] width: {}, {width} - right-click or Esc to stop",
        width_name(index)
    )
}

/// A refusal in a dam's words.
fn dam_why(why: Refusal) -> &'static str {
    match why {
        Refusal::Rough => "A dam needs dry land at both ends and a river between them.",
        Refusal::Built => "Something is already built or bridged there.",
        other => buildings::why(other),
    }
}

/// A refusal in a bridge's words.
fn bridge_why(why: Refusal) -> &'static str {
    match why {
        Refusal::Rough => "A bridge needs dry land at both ends and some water between them.",
        Refusal::Built => "Something is already built or bridged there.",
        other => buildings::why(other),
    }
}

/// The hint before a field work (`name`) has a start.
fn fieldwork_start_hint(name: &str) -> String {
    format!(
        "Drag the {name} along a curve, or click where it starts and bends - right-click or Esc to stop"
    )
}

/// A refusal in the words of field works.
fn fieldwork_why(why: Refusal) -> &'static str {
    match why {
        Refusal::Rough => "Field works can't go on water or rough ground.",
        Refusal::Built => "Something is already built there.",
        other => buildings::why(other),
    }
}

/// The hint before a line has a start.
fn start_hint(blueprint: bool) -> String {
    if blueprint {
        "Blueprint: drag a curve or click corners - Shift: straight - B builds instead, O ring - right-click or Esc to stop"
    } else {
        "Drag a curve or click corners - Shift: straight - B plans a blueprint, O ring - right-click or Esc to stop"
    }
    .into()
}

/// The hint before a ring has a first corner.
fn ring_start_hint(blueprint: bool) -> String {
    let what = if blueprint { "Ring blueprint" } else { "Ring" };
    format!(
        "{what}: click each corner, or drag round for a smooth loop - O goes back to lines - right-click or Esc to stop"
    )
}

/// The hint while an end stops short of a cliff or water: `price` is `None`
/// for a blueprint.
fn gap_line(n: usize, price: Option<&str>, clear: &str, gap: &str) -> String {
    let tiles = buildings::plural(n, "tile", "tiles");
    let cost = price.unwrap_or("paid as workers build them");
    format!("{n} {tiles}, {cost}{clear} - {gap}")
}

/// How many places a ring suggests, or that they are hidden.
#[derive(Clone, Copy, Debug, Default)]
struct Spots {
    gates: usize,
    towers: usize,
    hidden: bool,
}

impl Spots {
    /// The hint's words for them; nothing with none to show.
    fn words(self) -> String {
        if self.hidden {
            return " - T shows gate and tower spots".into();
        }
        let gates = buildings::plural(self.gates, "gate", "gates");
        let towers = buildings::plural(self.towers, "tower", "towers");
        let list = match (self.gates, self.towers) {
            (0, 0) => return String::new(),
            (g, 0) => format!("{g} {gates}"),
            (0, t) => format!("{t} {towers}"),
            (g, t) => format!("{g} {gates}, {t} {towers}"),
        };
        format!(" - gold: {list} to build after, T hides")
    }
}

/// The hint while a ring is drawn: its size and price (or that blueprints
/// are paid as workers build), the sides left out, and how to close it.
///
/// `price` is `None` for a blueprint.
fn ring_hint(
    tiles: usize,
    price: Option<&str>,
    red: usize,
    closable: bool,
    closing: bool,
    spots: Spots,
) -> String {
    let word = buildings::plural(tiles, "tile", "tiles");
    let mut line = match price {
        None => format!("Ring blueprint: {tiles} {word}, paid as workers build them"),
        Some(price) => format!("Ring: {tiles} {word}, {price}"),
    };
    if red > 0 {
        let pieces = buildings::plural(red, "piece", "pieces");
        line.push_str(&format!(" - {red} red {pieces} won't go"));
    }
    let spots = if closable {
        spots.words()
    } else {
        String::new()
    };
    line.push_str(if closing {
        " - click to close the ring"
    } else if closable {
        " - first corner or Enter closes"
    } else {
        " - click the next corner"
    });
    line.push_str(&spots);
    line
}

/// The hint while a wall is drawn: a worker builds most walls, a grown one
/// grows on its own, and a blueprint is paid for as workers build it.
///
/// `price` is `None` for a blueprint.
fn hint_line(n: usize, price: Option<&str>, clear: &str, grown: bool) -> String {
    let tiles = buildings::plural(n, "tile", "tiles");
    let Some(price) = price else {
        return format!(
            "Blueprint: {n} {tiles}{clear}, paid as workers build them - click to plan and go on - right-click to finish"
        );
    };
    let then = if grown {
        "grows on its own - click to go on"
    } else {
        "click to build and go on"
    };
    format!("{n} {tiles}, {price}{clear} - {then} - right-click to finish")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile_anchor(x: i32, y: i32) -> Anchor {
        Anchor {
            rect: [x, y, 1, 1],
            joins: true,
        }
    }

    #[test]
    fn a_line_goes_up_but_for_what_can_never_stand() {
        let tile = |x: i32, fits| WallTile { tile: (x, 0), fits };
        let plan = [
            tile(0, Ok(())),
            tile(1, Err(Refusal::Overgrown)),
            tile(2, Err(Refusal::Crowded)),
            tile(3, Err(Refusal::Rough)),
        ];
        // A wall a worker builds: the tree and the soldier only wait, the
        // rock is left out.
        assert_eq!(outcome(&plan, true, false), Ok((3, 1)));
        assert_eq!(fit_of(&plan[1], Fit::Open, true), Fit::Overgrown);
        assert_eq!(fit_of(&plan[2], Fit::Open, true), Fit::Planned);
        assert_eq!(fit_of(&plan[3], Fit::Open, true), Fit::Refused);
        assert_eq!(waiting(&plan, true), ", ground to clear first");
        assert_eq!(left_out(1), ", 1 left out (red)");
        // A wall that grows on its own leaves them all out.
        assert_eq!(outcome(&plan, false, false), Ok((1, 3)));
        assert_eq!(fit_of(&plan[1], Fit::Open, false), Fit::Refused);
        assert_eq!(waiting(&plan, false), "");
        // A bridge is all or nothing, and a line with nothing to go up
        // says why.
        assert_eq!(outcome(&plan, false, true), Err(Refusal::Overgrown));
        assert_eq!(outcome(&plan[3..], true, false), Err(Refusal::Rough));
        assert_eq!(outcome(&plan[..1], true, false), Ok((1, 0)));
    }

    #[test]
    fn a_grown_wall_hint_names_no_worker() {
        let grown = hint_line(3, Some("30 Grub"), "", true);
        assert!(grown.contains("grows on its own"), "{grown}");
        assert!(!grown.contains("build"), "{grown}");
        let built = hint_line(3, Some("30 Grub"), "", false);
        assert!(built.contains("click to build and go on"), "{built}");
    }

    #[test]
    fn a_blueprint_hint_names_no_price_and_says_workers_pay() {
        let plan = hint_line(12, None, "", false);
        assert!(plan.contains("paid as workers build"), "{plan}");
        assert!(!plan.contains("120 Grub"), "{plan}");
        let ring = ring_hint(40, None, 0, true, false, Spots::default());
        assert!(
            ring.contains("paid as workers build") && !ring.contains("400"),
            "{ring}"
        );
        let built = ring_hint(40, Some("400 Grub"), 2, true, false, Spots::default());
        assert!(
            built.contains("400 Grub") && built.contains("2 red pieces"),
            "{built}"
        );
        assert!(
            ring_hint(3, Some("30 Grub"), 0, false, false, Spots::default())
                .contains("next corner")
        );
    }

    #[test]
    fn hints_fit_on_one_line() {
        // The bar is about a hundred and fifty characters wide at the
        // smallest window.
        for line in [
            start_hint(false),
            start_hint(true),
            bridge_start_hint(4),
            dam_start_hint(4),
            drag_hint_line(
                32,
                Some("320 Grub, 100 Marrow"),
                ", ground to clear",
                false,
                Some(("bridge", "Standard", 4)),
            ),
            drag_hint_line(32, None, ", ground to clear", true, None),
            fieldwork_start_hint("Coffin Barricade"),
            fieldwork_start_hint("Shard Stakes"),
            ring_start_hint(true),
            hint_line(32, Some("320 Grub, 100 Marrow"), ", ground to clear", false),
            hint_line(32, None, ", ground to clear", false),
            ring_hint(
                300,
                Some("3000 Grub, 100 Marrow"),
                12,
                true,
                false,
                Spots {
                    gates: 2,
                    towers: 12,
                    hidden: false,
                },
            ),
            gap_line(
                32,
                Some("320 Grub, 100 Marrow"),
                ", ground to clear first, 3 left out (red)",
                &rough_snap::gap_words(4, true, "click nearer"),
            ),
        ] {
            assert!(line.len() <= 150, "{} chars: {line}", line.len());
            assert!(line.is_ascii(), "{line}");
        }
    }

    #[test]
    fn the_width_keys_run_over_the_widths() {
        let mode = WallMode::default();
        assert_eq!(mode.bridge_width(), STANDARD);
        for (i, &w) in BRIDGE_WIDTHS.iter().enumerate() {
            let m = WallMode {
                width: i,
                ..WallMode::default()
            };
            assert_eq!(m.bridge_width(), w);
            assert!(!width_name(i).is_empty());
        }
    }

    #[test]
    fn a_bridge_end_is_turned_onto_the_nearer_axis() {
        let from = (10, 10);
        assert_eq!(axis_lock(from, (20, 12)), (20, 10));
        assert_eq!(axis_lock(from, (8, 3)), (10, 3));
        assert_eq!(axis_lock(from, (14, 14)), (14, 10));
        assert_eq!(axis_lock(from, from), from);
        for dx in -9..=9 {
            for dy in -9..=9 {
                let (x, y) = axis_lock(from, (10 + dx, 10 + dy));
                assert!(x == 10 || y == 10, "{dx},{dy}");
            }
        }
    }

    #[test]
    fn open_ground_picks_the_tile_under_the_mouse() {
        assert_eq!(snap_tile(Vec2::new(10.7, 20.2), &[]), (10, 20));
        let far = [tile_anchor(30, 30)];
        assert_eq!(snap_tile(Vec2::new(10.7, 20.2), &far), (10, 20));
    }

    #[test]
    fn a_wall_end_in_reach_takes_the_wall() {
        let ends = [tile_anchor(12, 20)];
        // A tile and a half from the end: still snaps.
        assert_eq!(snap_tile(Vec2::new(10.6, 20.5), &ends), (12, 20));
        // Beyond reach does not.
        assert_eq!(snap_tile(Vec2::new(9.0, 20.5), &ends), (9, 20));
    }

    #[test]
    fn the_nearest_anchor_wins() {
        let ends = [tile_anchor(12, 20), tile_anchor(10, 21)];
        assert_eq!(snap_tile(Vec2::new(11.0, 21.0), &ends), (10, 21));
    }

    #[test]
    fn a_gate_is_joined_on_the_tile_nearest_the_mouse() {
        let gate = [Anchor {
            rect: [20, 20, 3, 1],
            joins: true,
        }];
        assert_eq!(snap_tile(Vec2::new(22.4, 21.6), &gate), (22, 20));
        assert_eq!(snap_tile(Vec2::new(19.0, 20.5), &gate), (20, 20));
    }

    #[test]
    fn a_tower_is_met_on_the_tile_beside_it() {
        let tower = [Anchor {
            rect: [20, 20, 2, 2],
            joins: false,
        }];
        // Never one of its own tiles.
        for p in [
            Vec2::new(21.0, 21.0),
            Vec2::new(20.1, 20.1),
            Vec2::new(19.4, 22.0),
            Vec2::new(23.0, 23.0),
        ] {
            let (x, y) = snap_tile(p, &tower);
            let inside = (20..22).contains(&x) && (20..22).contains(&y);
            assert!(!inside, "{p:?} gave {x},{y}");
        }
        assert_eq!(snap_tile(Vec2::new(18.9, 20.5), &tower), (19, 20));
        assert_eq!(snap_tile(Vec2::new(21.5, 23.4), &tower), (21, 22));
    }

    #[test]
    fn a_wall_end_wins_over_a_cliff() {
        let cliff = |t: Tile| {
            if t.0 >= 20 {
                Ground::Blocked { water: false }
            } else {
                Ground::Open
            }
        };
        let ends = [tile_anchor(18, 11)];
        let p = Vec2::new(19.4, 10.5);
        assert_eq!(snap_point(p, &ends, Some(&cliff)), (18, 11));
        // With no anchor, the cliff; with snapping off, the tile under it.
        assert_eq!(
            snap_point(Vec2::new(18.6, 10.5), &[], Some(&cliff)),
            (19, 10)
        );
        assert_eq!(snap_point(Vec2::new(18.6, 10.5), &[], None), (18, 10));
    }

    #[test]
    fn a_rings_spots_are_named_with_their_key() {
        let spots = Spots {
            gates: 1,
            towers: 4,
            hidden: false,
        };
        let line = ring_hint(80, Some("800 Grub"), 0, true, false, spots);
        assert!(
            line.contains("800 Grub") && line.contains("1 gate, 4 towers"),
            "{line}"
        );
        assert!(line.ends_with("T hides"), "{line}");
        let hidden = Spots {
            hidden: true,
            ..spots
        };
        assert!(hidden.words().contains("T shows"));
        assert_eq!(Spots::default().words(), "");
    }

    #[test]
    fn the_angle_lock_goes_to_fifteen_degree_steps() {
        let from = (10, 10);
        // Flat stays flat, however it wobbles.
        assert_eq!(lock_angle(from, (20, 11)), (20, 10));
        assert_eq!(lock_angle(from, (10, 4)), (10, 4));
        // A true diagonal is kept.
        assert_eq!(lock_angle(from, (16, 16)), (16, 16));
        // 30 degrees from flat: 10 tiles out lands on 8.7 across, 5 down.
        let (x, y) = lock_angle(from, (19, 16));
        let angle = ((y - 10) as f32).atan2((x - 10) as f32).to_degrees();
        assert!((angle - 30.0).abs() < 4.0, "{angle}");
        // The start itself has no angle.
        assert_eq!(lock_angle(from, from), from);
    }

    #[test]
    fn every_locked_angle_is_near_a_step() {
        let from = (30, 30);
        for dx in -20..=20 {
            for dy in -20..=20 {
                if dx * dx + dy * dy < 100 {
                    continue;
                }
                let (x, y) = lock_angle(from, (30 + dx, 30 + dy));
                let angle = ((y - 30) as f32).atan2((x - 30) as f32).to_degrees();
                let off = (angle / ANGLE_STEP - (angle / ANGLE_STEP).round()).abs() * ANGLE_STEP;
                // Rounding to whole tiles blurs it by a little.
                assert!(off < 3.5, "{dx},{dy} -> {x},{y}: {angle}");
            }
        }
    }

    #[test]
    fn a_long_wall_stops_at_the_most_tiles() {
        let from = (10, 10);
        assert_eq!(clamp_end(from, (30, 10)), (30, 10));
        let last = 10 + MAX_WALL_TILES as i32 - 1;
        assert_eq!(clamp_end(from, (last, 10)), (last, 10));
        assert_eq!(clamp_end(from, (last + 5, 10)), (last, 10));
        assert_eq!(clamp_end(from, (10, 10 - 100)), (10, 10 - (last - 10)));
        for to in [(200, 77), (-90, 40), (10, 500), (-60, -60)] {
            let end = clamp_end(from, to);
            let tiles = gc_sim::walls::wall_tiles(from, end);
            assert!(tiles.is_some_and(|t| t.len() <= MAX_WALL_TILES), "{to:?}");
        }
        // The direction survives the shortening.
        let (x, y) = clamp_end(from, (110, 60));
        assert!((((y - 10) as f32 / (x - 10) as f32) - 0.5).abs() < 0.05);
    }
}
