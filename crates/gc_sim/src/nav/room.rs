//! How much room there is on the ground at a point, and where a block fits.

use gc_fixed::{Angle, Fx, FxVec2};

use crate::PlayerId;
use crate::nav::grid::Grid;
use crate::nav::search::find;
use crate::nav::{BLOCKED, CELLS_PER_TILE, CLEAR_CAP, Nav, SNAP_GOAL, STEEP, grid_for, through};
use crate::structures::Refusal;

/// How far (cells) to look for ground that isn't steep for a regiment
/// ordered onto a steep slope (see [`Nav::settle`]).
const SNAP_STEEP: i32 = 24;

impl Nav {
    /// Whether a regiment of `party`'s may have its centre at `p` (always
    /// true with no map).
    pub fn walkable(&self, party: PlayerId, p: FxVec2) -> bool {
        self.grid_of(party)
            .is_none_or(|g| g.open_cell(g.cell_at(p)))
    }

    /// Whether a soldier of `party`'s may stand at `p`: on the map, off deep
    /// water, cliffs and buildings but for gates open to it (always true
    /// with no map).
    pub fn standable(&self, party: PlayerId, p: FxVec2) -> bool {
        self.grid_of(party).is_none_or(|g| {
            let side = Fx::from_ratio(g.side, CELLS_PER_TILE);
            let on_map = p.x >= Fx::ZERO && p.y >= Fx::ZERO && p.x < side && p.y < side;
            on_map && g.cost[g.cell_at(p) as usize] != BLOCKED
        })
    }

    /// Whether a finished bridge spans the ground under `p`, on the
    /// ground `party` walks (never with no map).
    pub(crate) fn on_bridge(&self, party: PlayerId, p: FxVec2) -> bool {
        self.grid_of(party).is_some_and(|g| g.bridged_at(p))
    }

    /// Whether a regiment of `party`'s at `p` has open ground all round
    /// for at least `tiles` (always true with no map): nothing blocked that
    /// near. `tiles` is at most half [`CLEAR_CAP`].
    pub fn open_around(&self, party: PlayerId, p: FxVec2, tiles: i32) -> bool {
        debug_assert!(tiles * CELLS_PER_TILE <= i32::from(CLEAR_CAP));
        self.grid_of(party)
            .is_none_or(|g| i32::from(g.clear[g.cell_at(p) as usize]) >= tiles * CELLS_PER_TILE)
    }

    /// How far a block centred at `centre` and facing `facing` can spread
    /// to either side before reaching blocked ground: the least room
    /// either side along each line across the block at the offsets
    /// `lines` (tiles ahead of the centre; behind when negative), up to
    /// `reach`. A line that starts on blocked ground (the rear of a block
    /// hanging over the water) doesn't count. A line that starts on a
    /// bridge ends at water (`wet`, which a deck isn't) as at blocked
    /// ground, so a block crossing one keeps to its deck rather than wading
    /// a ford beside it; where the deck meets the bank it doesn't end.
    /// Measured in quarter tiles, on the ground `party` walks.
    pub(crate) fn room_across(
        &self,
        party: PlayerId,
        centre: FxVec2,
        facing: Angle,
        reach: Fx,
        lines: &[Fx],
        wet: impl Fn(FxVec2) -> bool,
    ) -> Fx {
        let Some(g) = self.grid_of(party) else {
            return reach;
        };
        let [right, left] = Nav::room_each_side(g, centre, facing, reach, lines, true, wet);
        right.min(left)
    }

    /// Half the width of the ground across `p` square to `facing`, out to
    /// `reach` either side (see [`Nav::room_across`]): half the room to the
    /// right and to the left. What a block passing through there in its
    /// middle has either side of its centre (a gate, a bridge's deck),
    /// wherever on that line `p` lies.
    pub(crate) fn half_width_across(
        &self,
        party: PlayerId,
        p: FxVec2,
        facing: Angle,
        reach: Fx,
        wet: impl Fn(FxVec2) -> bool,
    ) -> Fx {
        let [right, left] = self.room_sides(party, p, facing, reach, wet);
        (right + left) / 2
    }

    /// The room right and left of `centre` across the way `facing`, out
    /// to `reach` (see [`Nav::room_across`]): how wide the ground is for a
    /// row marching through there.
    pub(crate) fn room_sides(
        &self,
        party: PlayerId,
        centre: FxVec2,
        facing: Angle,
        reach: Fx,
        wet: impl Fn(FxVec2) -> bool,
    ) -> [Fx; 2] {
        let Some(g) = self.grid_of(party) else {
            return [reach; 2];
        };
        Nav::room_each_side(g, centre, facing, reach, &[Fx::ZERO], false, wet)
    }

    /// A way from `from` to `to` for a body of `party`'s wanting `berth`,
    /// searched now (as [`find`]): for a brigade's track (see
    /// [`crate::brigades`]), once for all its regiments. The work comes
    /// out of this tick's budget for routes. `None` with no map or no way.
    pub(crate) fn track(
        &mut self,
        party: PlayerId,
        from: FxVec2,
        to: FxVec2,
        berth: u8,
        out: &mut [FxVec2],
    ) -> Option<(usize, bool)> {
        let grid = grid_for(&self.grids, &self.view, party)?;
        let before = core::mem::take(&mut self.search.work);
        let found = find(grid, &mut self.search, from, to, berth, out)
            .map(|f| through(grid, &self.passages, from, out, f));
        self.owed += core::mem::replace(&mut self.search.work, before);
        found
    }

    /// [`Nav::room_across`] on the right and on the left, each the least
    /// along the lines. `least`: only the least of the two is wanted, so
    /// neither side looks further than the other has room.
    fn room_each_side(
        g: &Grid,
        centre: FxVec2,
        facing: Angle,
        reach: Fx,
        lines: &[Fx],
        least: bool,
        wet: impl Fn(FxVec2) -> bool,
    ) -> [Fx; 2] {
        // Steps to blocked ground from the cell under `p` (0 on it or off
        // the map).
        let side = Fx::from_ratio(g.side, CELLS_PER_TILE);
        let clear_at = |p: FxVec2| {
            if p.x < Fx::ZERO || p.y < Fx::ZERO || p.x >= side || p.y >= side {
                0
            } else {
                g.clear[g.cell_at(p) as usize]
            }
        };
        let mut room = [reach; 2];
        let ahead = facing.to_vec();
        let right = facing.wrapping_add(Angle::QUARTER).to_vec();
        let quarter = Fx::from_ratio(1, 4);
        for &a in lines {
            let base = centre + ahead * a;
            if clear_at(base) == 0 {
                continue;
            }
            let deck = g.bridged_at(base);
            for (k, side) in [right, FxVec2::ZERO - right].into_iter().enumerate() {
                let mut d = quarter;
                while d < if least { room[0].min(room[1]) } else { room[k] } {
                    let at = base + side * d;
                    let clear = clear_at(at);
                    if clear == 0 || (deck && wet(at)) {
                        // The edge lies somewhere in the last quarter.
                        room[k] = d - quarter;
                        break;
                    }
                    // Every point within `clear - 1` cells of this one is
                    // on firm ground too, so the probes in between (a cell
                    // less, for rounding) needn't look: two a cell. On a
                    // deck, whose edge isn't in `clear`, every quarter.
                    d += if deck {
                        quarter
                    } else {
                        quarter * (2 * (i32::from(clear) - 2)).max(1)
                    };
                }
            }
        }
        room
    }

    /// Where a block wanting `berth` (see [`Regiments::berth`]) ordered to
    /// stand at `p` should stand: `p` if the block fits there, else the
    /// nearest ground within the shortfall of it, in plain sight, where it
    /// does fit, so a block sent to the water's edge stands back from it
    /// instead of hanging over it (and `p` if there is no such ground). `p`
    /// on ground too close to blocked ground for a regiment's centre first
    /// becomes the nearest that isn't (as a route would take it). Always
    /// `p` with no map.
    ///
    /// Never onto a steep slope (a mountain's face, where blocks would
    /// stand strung out up the side): onto the nearest ground that isn't
    /// steep instead, within [`SNAP_STEEP`].
    ///
    /// Only to ground where the block fits: in a narrows the roomiest spot
    /// is one spot for everyone sent near it, and blocks ordered apart
    /// would end up on top of each other. On the ground `party` walks.
    pub(crate) fn settle(&self, party: PlayerId, p: FxVec2, berth: u8) -> FxVec2 {
        let Some(g) = self.grid_of(party) else {
            return p;
        };
        let work = &mut 0;
        let mut c = g.cell_at(p);
        if !g.open_cell(c) {
            match g.nearest_open(c, None, SNAP_GOAL, work) {
                Some(open) => c = open,
                None => return p,
            }
        }
        // Not on a mountain's steep face: no block stands in order on
        // it. The nearest ground that isn't steep (the summit's top, the
        // foot of the slope or a ledge), if there is some near.
        let open = c;
        if g.ground[c as usize] == STEEP {
            let area = Some(g.area.get(c as usize));
            // In plain sight of it, so never the plateau above a cliff
            // beside it or the ravine below.
            // The nearest where the whole block fits, so it isn't strung
            // out in a file along the foot of a cliff; else the nearest.
            let flat = |n: u32| g.ground[n as usize] != STEEP && g.line_open(c, n, &mut 0);
            let roomy = |n: u32| g.clear[n as usize] >= berth && flat(n);
            if let Some(n) = (g.nearest_open_where(c, area, SNAP_STEEP, work, roomy))
                .or_else(|| g.nearest_open_where(c, area, SNAP_STEEP, work, flat))
            {
                c = n;
            }
        }
        match g.fitting(c, berth, work) {
            // Not back onto the face it was moved off.
            Some(fit) if c != open && g.ground[fit as usize] == STEEP => g.centre(c),
            Some(fit) if fit != g.cell_at(p) => g.centre(fit),
            // Moved off a steep face, though it doesn't fit there.
            None if c != open => g.centre(c),
            _ => p,
        }
    }

    /// Whether `p` is on a steep slope, where no block stands in order
    /// (see [`Nav::settle`]); never with no map.
    pub(crate) fn steep(&self, party: PlayerId, p: FxVec2) -> bool {
        self.grid_of(party)
            .is_some_and(|g| g.ground[g.cell_at(p) as usize] == STEEP)
    }

    /// Whether a block of `party`'s wanting `berth` fits with its centre
    /// at `p`: the ground there is that far from blocked ground (always
    /// true with no map).
    pub(crate) fn fits(&self, party: PlayerId, p: FxVec2, berth: u8) -> bool {
        self.grid_of(party)
            .is_none_or(|g| g.clear[g.cell_at(p) as usize] >= berth)
    }

    /// Whether the centre of a regiment of `party`'s could walk the
    /// straight line from `from` to `to` (always true with no map).
    pub fn clear_line(&self, party: PlayerId, from: FxVec2, to: FxVec2) -> bool {
        self.grid_of(party)
            .is_none_or(|g| g.line_open(g.cell_at(from), g.cell_at(to), &mut 0))
    }

    /// Whether a building could stand on the tiles `x..x + w` × `y..y + d`:
    /// all on the map, on ground a regiment could walk on, with no building
    /// on them (always, with no map). Thicket stands on its tiles too (see
    /// [`Nav::standing`]), and is cleared before a building goes up, and a
    /// gate replaces its owner's wall tiles, so `spare` says how many of the
    /// things standing on a tile will be gone by then. One that `leans` (a
    /// tile of a drawn line) needs only some of its ground to be walkable:
    /// it goes right up to a cliff or the water, and shuts the strip of
    /// bank there.
    pub(crate) fn footing(
        &self,
        tiles: [i32; 4],
        leans: bool,
        spare: impl Fn(i32, i32) -> u8,
    ) -> Result<(), Refusal> {
        // Buildings and thicket stand on every side's grid alike.
        let Some(g) = self.base() else {
            return Ok(());
        };
        let [x0, y0, x1, y1] = g.cells(tiles).ok_or(Refusal::OffMap)?;
        let cells = || (y0..y1).flat_map(move |cy| (x0..x1).map(move |cx| (cx, cy)));
        let at = |(cx, cy)| g.idx(cx, cy) as usize;
        let rough = |c| g.ground[at(c)] == BLOCKED;
        let off = if leans {
            cells().all(rough)
        } else {
            cells().any(rough)
        };
        if off || cells().any(|c| g.is_flooded(at(c))) {
            return Err(Refusal::Rough);
        }
        // Nothing is built on a bridge.
        if cells().any(|c| g.is_bridged(at(c))) {
            return Err(Refusal::Built);
        }
        let gone = |(cx, cy)| spare(cx / CELLS_PER_TILE, cy / CELLS_PER_TILE);
        if cells().any(|c| g.built[at(c)] > 0 && g.built[at(c)] > gone(c)) {
            return Err(Refusal::Built);
        }
        Ok(())
    }

    /// Whether a bridge could be laid on the tile `(x, y)`: on the map,
    /// with nothing built or bridged there (always, with no map). Water is
    /// what it spans; whether the tile is water or bank the caller checks.
    pub(crate) fn deck_footing(&self, x: i32, y: i32) -> Result<(), Refusal> {
        let Some(g) = self.base() else {
            return Ok(());
        };
        let [x0, y0, x1, y1] = g.cells([x, y, 1, 1]).ok_or(Refusal::OffMap)?;
        let cells = (y0..y1).flat_map(move |cy| (x0..x1).map(move |cx| (cx, cy)));
        for (cx, cy) in cells {
            let c = g.idx(cx, cy) as usize;
            if g.built[c] > 0 || g.is_bridged(c) {
                return Err(Refusal::Built);
            }
        }
        Ok(())
    }

    /// Whether any cell of the tile `(x, y)` is ground the map gave as
    /// blocked (deep water, under the water line), whatever stands there
    /// (never off the map, nor with no map).
    pub(crate) fn deep_ground(&self, x: i32, y: i32) -> bool {
        self.any_ground(x, y, |cost| cost == BLOCKED)
    }

    /// Whether the map's own cost of any cell of the tile `(x, y)` is one
    /// `pick` takes (never off the map, nor with no map).
    fn any_ground(&self, x: i32, y: i32, pick: impl Fn(u8) -> bool) -> bool {
        let Some(g) = self.base() else {
            return false;
        };
        let Some([x0, y0, x1, y1]) = g.cells([x, y, 1, 1]) else {
            return false;
        };
        (y0..y1).any(|cy| (x0..x1).any(|cx| pick(g.ground[g.idx(cx, cy) as usize])))
    }

    /// Whether any cell of the tile `(x, y)` is ground a regiment could
    /// walk on, buildings and floods aside (never off the map, nor with no
    /// map).
    pub(crate) fn walkable_ground(&self, x: i32, y: i32) -> bool {
        self.any_ground(x, y, |cost| cost != BLOCKED)
    }
}
