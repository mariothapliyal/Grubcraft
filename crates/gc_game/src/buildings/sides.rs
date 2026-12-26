//! Which side of a wall is out, and the pieces a wall is joined from.

use gc_sim::structures::Role;
use gc_sim::{PlayerId, StructureView, World};
use glam::Vec2;

use crate::buildings::centre_of;
use crate::buildings::lines::{WallPiece, wall_piece};
use crate::buildings::table::Table;
use crate::wall_lines::{Shape, WallLines};

/// Where wall tile `s`'s kit pieces are laid: the middle of its piece of
/// the line, the way it runs and how long it is; a tile with no line, a
/// tile at its centre running east.
pub fn kit_piece(s: &StructureView) -> (Vec2, Vec2, f32) {
    own_piece(s).map_or((centre_of(s.tile, 1, 1), Vec2::X, 1.0), |p| {
        (p.centre, p.dir, p.len)
    })
}

/// The piece of its line tile `s` shows going by its own line alone (see
/// [`wall_piece`]).
pub fn own_piece(s: &StructureView) -> Option<WallPiece> {
    s.line.and_then(|line| wall_piece(line, s.tile))
}

/// The piece of its wall, stakes or barricade tile `s` shows, with what
/// stands at its ends and any further arms (see [`crate::wall_lines`]):
/// joined to its neighbours as `lines` has it. `None` for a tile `lines`
/// does not know (a bridge, a tile out of sight).
pub fn joined_piece<'a>(
    table: &Table,
    lines: &'a WallLines,
    s: &StructureView,
) -> Option<&'a Shape> {
    lines.shape(s, table.line_kind(s.building)?)
}

/// Which side of each drawn wall is outside its owner's fort, worked out
/// once a drawing and kept: a kit wall's front, and the walkway men on a
/// Stone Wall stand on, go by it. It reads every hall (main building or
/// outpost) whether or not the viewer has seen it, so a wall faces the same
/// way on every screen and never turns as the fog lifts; and it reads those
/// the viewer doesn't know are gone.
pub struct WallSides<'a> {
    world: &'a World,
    halls: Vec<(PlayerId, Vec2)>,
    /// Drawing id, and whether its inside is on the left of the way it
    /// was drawn (`None`: its owner has no hall).
    known: Vec<(u32, Option<bool>)>,
}

impl<'a> WallSides<'a> {
    /// `gone` are the buildings gone without the viewer knowing.
    pub fn new(
        world: &'a World,
        table: &Table,
        gone: impl Iterator<Item = StructureView>,
    ) -> WallSides<'a> {
        let halls = (world.structures().into_iter())
            .flat_map(gc_sim::Structures::iter)
            .chain(gone)
            .filter(|s| {
                (table.stats.get(usize::from(s.building)))
                    .is_some_and(|st| matches!(st.role, Role::Main | Role::Outpost))
            })
            .map(|s| (s.owner, centre_of(s.tile, s.width, s.depth)))
            .collect();
        WallSides {
            world,
            halls,
            known: Vec::new(),
        }
    }

    /// The way out of the fort at wall tile `s`, whose piece of the line
    /// has its middle at `centre` and runs along `dir` (the way the line
    /// was drawn): square to it. `None` when its owner has no hall.
    pub fn out(&mut self, s: &StructureView, centre: Vec2, dir: Vec2) -> Option<Vec2> {
        let left = Vec2::new(-dir.y, dir.x);
        let inside_left = match s.drawing {
            Some(id) => match self.known.iter().find(|k| k.0 == id) {
                Some(k) => k.1,
                None => {
                    let side = (self.world.drawing(id))
                        .and_then(|d| inside_left(&d.path, self.nearest_hall(d.owner, centre)?));
                    self.known.push((id, side));
                    side
                }
            },
            // Not laid along a drawing: by the tile's own line.
            None => {
                let to_hall = self.nearest_hall(s.owner, centre)? - centre;
                let d = left.dot(to_hall);
                (d.abs() > 1e-3).then_some(d > 0.0)
            }
        }?;
        Some(if inside_left { -left } else { left })
    }

    fn nearest_hall(&self, owner: PlayerId, near: Vec2) -> Option<Vec2> {
        (self.halls.iter())
            .filter(|h| h.0 == owner)
            .map(|h| h.1)
            .min_by(|a, b| {
                a.distance_squared(near)
                    .total_cmp(&b.distance_squared(near))
            })
    }
}

/// Whether the inside of drawn line `path` is on the left of the way it was
/// drawn: for a closed loop, the side its middle is on; for an open line,
/// the side `hall` is on where the line passes nearest it. `None` if it
/// can't tell (the hall right on the line).
pub fn inside_left(path: &gc_sim::drawn::DrawnPath, hall: Vec2) -> Option<bool> {
    let sub = gc_sim::drawn::SUB as f32;
    let pts: Vec<Vec2> = (path.samples().iter())
        .map(|p| Vec2::new(p.x as f32, p.y as f32) / sub)
        .collect();
    if pts.len() < 2 {
        return None;
    }
    let cross = |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x;
    if path.closed() {
        let area: f32 = pts.windows(2).map(|w| cross(w[0], w[1])).sum();
        return (area.abs() > 1e-3).then_some(area > 0.0);
    }
    let k = (0..pts.len()).min_by(|&a, &b| {
        pts[a]
            .distance_squared(hall)
            .total_cmp(&pts[b].distance_squared(hall))
    })?;
    let (a, b) = if k + 1 < pts.len() {
        (pts[k], pts[k + 1])
    } else {
        (pts[k - 1], pts[k])
    };
    let c = cross(b - a, hall - pts[k]);
    (c.abs() > 1e-3).then_some(c > 0.0)
}
