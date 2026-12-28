//! Drawing fog of war on the ground (docs/08-ui-ux.md, "Fog of war").
//!
//! The simulation says where the viewer's side looks round from
//! (`World::looks`). A few times a second this works out the ground each
//! look shows, hills and woods in the way and all (`Terrain::survey`), and
//! turns them into a grid with one byte a tile for the renderer, which
//! blurs the edges: [`IN_SIGHT`] where the
//! side sees now, [`EXPLORED`] where it has seen before, [`UNEXPLORED`]
//! where it has not. What has been seen is remembered here only; it is not
//! part of the match and is forgotten when a new one starts.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gc_render::Renderer;
use gc_sim::lines::Look;
use gc_sim::terrain::Terrain;
use gc_sim::{PlayerId, World};
use glam::Vec2;

/// The grid's byte for a tile in sight now.
pub const IN_SIGHT: u8 = 255;
/// How much of the ground shows on a tile seen before but not in sight now.
pub const EXPLORED: u8 = 140;
/// ... and on a tile never seen.
pub const UNEXPLORED: u8 = 51;
/// The grid is redrawn this often.
const EVERY: Duration = Duration::from_millis(250);

#[derive(Clone, Default)]
pub struct FogView {
    canvas: Canvas,
    /// `World::looks`, kept to save allocating.
    looks: Vec<Look>,
    /// When the grid was last drawn, and for which side.
    last: Option<(Instant, PlayerId)>,
    /// The renderer was last given no ground fog though the grid stands.
    hidden: bool,
    mist: Mist,
}

/// How often the soft fog is moved on, and how long it takes to come most of
/// the way to where the side's sight now ends.
const MIST_EVERY: Duration = Duration::from_millis(50);
const MIST_SECONDS: f32 = 0.35;
/// How the soft fog spreads a tile's light over its neighbours, on either
/// side of it: the edge is about five tiles from clear to dark.
const MIST_SPREAD: [u32; 7] = [1, 6, 15, 20, 15, 6, 1];

/// The fog of war as it is drawn: the grid with its edges spread soft, easing
/// after it, so a regiment's sight opens and closes like mist. Only a picture:
/// what is in sight is the grid's to say.
#[derive(Clone, Default)]
struct Mist {
    tiles: usize,
    prev: Vec<u8>,
    goal: Vec<u8>,
    shown: Vec<u8>,
    room: Vec<u32>,
    /// Half-open `(x0, y0, x1, y1)` bounding box of tiles where `shown` may
    /// still differ from `goal`.
    active: Option<(usize, usize, usize, usize)>,
    last: Option<Instant>,
}

impl Mist {
    /// Set out for `grid`, a map `tiles` across; be there at once if `now`.
    fn aim(&mut self, grid: &[u8], tiles: usize, now: bool) {
        if tiles == 0 {
            self.tiles = 0;
            self.prev.clear();
            self.room.clear();
            self.goal.clear();
            self.shown.clear();
            self.active = None;
            return;
        }
        let n = tiles * tiles;
        debug_assert_eq!(grid.len(), n);
        let reach = MIST_SPREAD.len() / 2;
        let full = now
            || self.tiles != tiles
            || self.prev.len() != n
            || self.room.len() != n
            || self.goal.len() != n
            || self.shown.len() != n;

        let (dx0, dy0, dx1, dy1) = if full {
            self.tiles = tiles;
            self.prev.clear();
            self.prev.extend_from_slice(grid);
            self.room.resize(n, 0);
            self.goal.resize(n, 0);
            (0, 0, tiles, tiles)
        } else {
            let (mut x0, mut y0, mut x1, mut y1) = (tiles, tiles, 0, 0);
            for (y, (prev_row, cur_row)) in self
                .prev
                .chunks_exact_mut(tiles)
                .zip(grid.chunks_exact(tiles))
                .enumerate()
            {
                if prev_row == cur_row {
                    continue;
                }
                let mut row_x0 = tiles;
                let mut row_x1 = 0;
                for (x, (p, &c)) in prev_row.iter_mut().zip(cur_row).enumerate() {
                    if *p != c {
                        *p = c;
                        row_x0 = row_x0.min(x);
                        row_x1 = x + 1;
                    }
                }
                x0 = x0.min(row_x0);
                x1 = x1.max(row_x1);
                y0 = y0.min(y);
                y1 = y + 1;
            }
            if y0 >= y1 {
                return;
            }
            (x0, y0, x1, y1)
        };

        let last = tiles - 1;
        let hx0 = dx0.saturating_sub(reach);
        let hx1 = (dx1 + reach).min(tiles);
        let vy0 = dy0.saturating_sub(reach);
        let vy1 = (dy1 + reach).min(tiles);

        const W0: u32 = MIST_SPREAD[0];
        const W1: u32 = MIST_SPREAD[1];
        const W2: u32 = MIST_SPREAD[2];
        const W3: u32 = MIST_SPREAD[3];
        const W4: u32 = MIST_SPREAD[4];
        const W5: u32 = MIST_SPREAD[5];
        const W6: u32 = MIST_SPREAD[6];
        const WHOLE: u32 = {
            let s = W0 + W1 + W2 + W3 + W4 + W5 + W6;
            s * s
        };
        const HALF: u32 = WHOLE / 2;

        // Horizontal 7-tap pass on dirty rows expanded horizontally by `reach`.
        let mid0 = hx0.max(reach).min(hx1);
        let mid1 = hx1.min(tiles.saturating_sub(reach)).max(mid0);
        for y in dy0..dy1 {
            let base = y * tiles;
            let row = &grid[base..base + tiles];
            let out = &mut self.room[base..base + tiles];
            for x in hx0..mid0 {
                let get = |i: usize| u32::from(row[i.min(last)]);
                out[x] = W0 * get(x.saturating_sub(3))
                    + W1 * get(x.saturating_sub(2))
                    + W2 * get(x.saturating_sub(1))
                    + W3 * u32::from(row[x])
                    + W4 * get(x + 1)
                    + W5 * get(x + 2)
                    + W6 * get(x + 3);
            }
            if mid0 < mid1 {
                for (dst, w) in out[mid0..mid1]
                    .iter_mut()
                    .zip(row[mid0 - reach..mid1 + reach].windows(7))
                {
                    *dst = W0 * u32::from(w[0])
                        + W1 * u32::from(w[1])
                        + W2 * u32::from(w[2])
                        + W3 * u32::from(w[3])
                        + W4 * u32::from(w[4])
                        + W5 * u32::from(w[5])
                        + W6 * u32::from(w[6]);
                }
            }
            for x in mid1..hx1 {
                let get = |i: usize| u32::from(row[i.min(last)]);
                out[x] = W0 * get(x.saturating_sub(3))
                    + W1 * get(x.saturating_sub(2))
                    + W2 * get(x.saturating_sub(1))
                    + W3 * u32::from(row[x])
                    + W4 * get(x + 1)
                    + W5 * get(x + 2)
                    + W6 * get(x + 3);
            }
        }

        // Vertical 7-tap pass, row-major over the dirty rectangle expanded in both axes.
        for y in vy0..vy1 {
            let r0 = &self.room[y.saturating_sub(3) * tiles..][..tiles];
            let r1 = &self.room[y.saturating_sub(2) * tiles..][..tiles];
            let r2 = &self.room[y.saturating_sub(1) * tiles..][..tiles];
            let r3 = &self.room[y * tiles..][..tiles];
            let r4 = &self.room[(y + 1).min(last) * tiles..][..tiles];
            let r5 = &self.room[(y + 2).min(last) * tiles..][..tiles];
            let r6 = &self.room[(y + 3).min(last) * tiles..][..tiles];
            let dst = &mut self.goal[y * tiles..][..tiles];
            for x in hx0..hx1 {
                let sum = W0 * r0[x]
                    + W1 * r1[x]
                    + W2 * r2[x]
                    + W3 * r3[x]
                    + W4 * r4[x]
                    + W5 * r5[x]
                    + W6 * r6[x];
                dst[x] = ((sum + HALF) / WHOLE) as u8;
            }
        }

        if now || self.shown.len() != self.goal.len() {
            self.shown.clone_from(&self.goal);
            self.active = None;
        } else {
            self.active = Some(match self.active {
                Some((ax0, ay0, ax1, ay1)) => {
                    (ax0.min(hx0), ay0.min(vy0), ax1.max(hx1), ay1.max(vy1))
                }
                None => (hx0, vy0, hx1, vy1),
            });
        }
    }

    /// `dt` seconds on; whether anything moved.
    fn ease(&mut self, dt: f32) -> bool {
        let Some((ax0, ay0, ax1, ay1)) = self.active else {
            return false;
        };
        let tiles = self.tiles;
        let share = 1.0 - (-dt / MIST_SECONDS).exp();
        let mut moved = false;
        let (mut nx0, mut ny0, mut nx1, mut ny1) = (tiles, tiles, 0, 0);
        for y in ay0..ay1 {
            let base = y * tiles;
            let shown_row = &mut self.shown[base + ax0..base + ax1];
            let goal_row = &self.goal[base + ax0..base + ax1];
            if shown_row == goal_row {
                continue;
            }
            let mut row_x0 = tiles;
            let mut row_x1 = 0;
            for (i, (shown, &goal)) in shown_row.iter_mut().zip(goal_row).enumerate() {
                if *shown != goal {
                    let left = f32::from(goal) - f32::from(*shown);
                    // (At least a step, or it would never quite get there.)
                    let step = (left * share).abs().max(1.0).copysign(left);
                    *shown = (f32::from(*shown) + step).round() as u8;
                    moved = true;
                    if *shown != goal {
                        let x = ax0 + i;
                        if row_x0 == tiles {
                            row_x0 = x;
                        }
                        row_x1 = x + 1;
                    }
                }
            }
            if row_x0 < row_x1 {
                nx0 = nx0.min(row_x0);
                nx1 = nx1.max(row_x1);
                ny0 = ny0.min(y);
                ny1 = y + 1;
            }
        }
        self.active = (ny0 < ny1).then_some((nx0, ny0, nx1, ny1));
        moved
    }
}

/// `side`'s bit in the marks of who has seen what.
fn bit(side: PlayerId) -> u8 {
    1 << side.min(7)
}

/// Which sides have seen something a fight left lying (a body, a spent
/// arrow, a torn standard), a bit each. Once seen it is remembered, as
/// buildings are: your dead don't vanish when the last regiment that stood
/// among them falls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SeenBy(u8);

impl SeenBy {
    /// Look at it for `side`; `in_sight` says whether the side sees the spot
    /// now, and is only asked while it has not seen the thing yet.
    pub fn look(&mut self, side: PlayerId, in_sight: impl FnOnce() -> bool) {
        if !self.by(side) && in_sight() {
            self.0 |= bit(side);
        }
    }

    /// Whether `side` has seen it.
    pub fn by(self, side: PlayerId) -> bool {
        self.0 & bit(side) != 0
    }
}

/// The grid and what has been seen on it.
#[derive(Clone, Default)]
struct Canvas {
    /// Tiles a side; 0 before the first update.
    tiles: usize,
    /// Per tile, the sides that have seen it at some point this match, a
    /// bit each (so taking command of another side shows what it has seen).
    explored: Vec<u8>,
    /// What the renderer is given.
    grid: Vec<u8>,
    /// What each look showed when it was last worked out, by where it
    /// looked from: most of a side stands still from one redraw to the
    /// next.
    shown: HashMap<Spot, Shown>,
    /// The ground those were worked out on (`Terrain::changes`).
    ground: u64,
    /// Cleared-tile sequence number matching `ground` (`Terrain::cleared_count`).
    cleared_seq: u64,
    /// Scratch buffer for newly cleared tiles returned by `Terrain::cleared_since`.
    cleared_buf: Vec<(i32, i32)>,
    /// Room for `Terrain::survey`.
    ray: Vec<(i32, i32)>,
    /// Room for one look's tiles, all false between looks.
    fresh: Vec<bool>,
}

/// Where a look is from, to the quarter tile, its reach in quarter tiles
/// and its eyes.
type Spot = (i32, i32, i32, Option<i32>);

#[derive(Clone, Default)]
struct Shown {
    /// The tiles, by index in the grid.
    tiles: Vec<u32>,
    /// A look since the last redraw was from here.
    used: bool,
}

/// Quarter tiles as `Fx` raw bits.
const QUARTER: i32 = 1 << 14;

impl FogView {
    /// Forget what has been seen, for a new match.
    pub fn reset(&mut self) {
        self.canvas.explored.fill(0);
        self.last = None;
    }

    /// Whether the viewer sees `tile` now: always when there is no fog (or
    /// it has not been drawn yet), else when the side saw it as of the last
    /// redraw.
    pub fn sees_tile(&self, tile: (i32, i32)) -> bool {
        if self.last.is_none() {
            return true;
        }
        // Off the map there is no ground to see.
        self.canvas.lit(tile).unwrap_or(false)
    }

    /// The grid as last drawn, a byte a tile; `None` when there is no fog.
    pub fn grid(&self) -> Option<&[u8]> {
        (self.last.is_some() && self.canvas.tiles > 0).then_some(&self.canvas.grid)
    }

    /// The side the fog was last drawn for; `None` when it is not drawn.
    pub fn side(&self) -> Option<PlayerId> {
        self.last.map(|(_, side)| side)
    }

    /// Whether the last [`FogView::look`] saw the ground at `at`, in tiles.
    pub fn saw(&self, at: Vec2) -> bool {
        (self.canvas.lit((at.x.floor() as i32, at.y.floor() as i32))).unwrap_or(false)
    }

    /// Whether the viewer sees the ground at `at`, in tiles, now (see
    /// [`FogView::sees_tile`]).
    pub fn sees_at(&self, at: Vec2) -> bool {
        self.sees_tile((at.x.floor() as i32, at.y.floor() as i32))
    }

    /// Draw the ground for `side` if the match is in fog and it is
    /// `viewing` through its eyes, else without fog. Call it every frame;
    /// it only redraws a few times a second. `soft` spreads its
    /// edges.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        now: Instant,
        renderer: &mut Renderer,
        world: &World,
        side: PlayerId,
        tiles: u32,
        viewing: bool,
        soft: bool,
    ) {
        if !(viewing && world.fog()) {
            renderer.set_fog(None);
            self.last = None;
            return;
        }
        if self
            .last
            .is_some_and(|(t, s)| s == side && now.duration_since(t) < EVERY)
        {
            if soft {
                self.drift(now, renderer);
            }
            return;
        }
        // (Another side's sight, or a new match's, is there at once.)
        let same = self.side() == Some(side) && self.mist.last.is_some();
        self.last = Some((now, side));
        self.look(world, side, tiles);
        if !soft {
            self.mist.last = None;
            renderer.set_fog(Some(&self.canvas.grid));
            return;
        }
        self.mist.aim(&self.canvas.grid, tiles as usize, !same);
        if same {
            self.drift(now, renderer);
        } else {
            self.mist.last = Some(now);
            renderer.set_fog(Some(&self.mist.shown));
        }
    }

    /// Move the soft fog on.
    fn drift(&mut self, now: Instant, renderer: &mut Renderer) {
        let dt = (self.mist.last).map_or(EVERY, |t| now.saturating_duration_since(t));
        if self.hidden || dt < MIST_EVERY {
            return;
        }
        self.mist.last = Some(now);
        if self.mist.ease(dt.as_secs_f32()) {
            renderer.set_fog(Some(&self.mist.shown));
        }
    }

    /// After [`FogView::update`]: leave the ground fog undrawn, or draw it
    /// again. What the side sees is kept either way, for what shows only in
    /// sight.
    pub fn draw_ground(&mut self, renderer: &mut Renderer, drawn: bool) {
        if !drawn {
            renderer.set_fog(None);
            self.hidden = true;
        } else if std::mem::take(&mut self.hidden) {
            let soft = self.last.is_some() && self.mist.last.is_some();
            renderer.set_fog(if soft {
                Some(&self.mist.shown)
            } else {
                self.grid()
            });
        }
    }

    /// See what `side` sees in `world`, on a map `tiles` across, and
    /// remember it.
    pub fn look(&mut self, world: &World, side: PlayerId, tiles: u32) {
        world.looks(side, &mut self.looks);
        self.canvas
            .paint(tiles as usize, side, world.terrain(), &self.looks);
    }
}

impl Canvas {
    /// Whether `tile` was in sight when last painted; `None` off the grid.
    fn lit(&self, (x, y): (i32, i32)) -> Option<bool> {
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        (x < self.tiles && y < self.tiles).then(|| self.grid[y * self.tiles + x] == IN_SIGHT)
    }

    /// Fill `grid` for a map `tiles` across with what `side`'s `looks` show
    /// of `ground`, and remember it.
    fn paint(&mut self, tiles: usize, side: PlayerId, ground: &Terrain, looks: &[Look]) {
        if self.tiles != tiles {
            self.tiles = tiles;
            self.explored.clear();
            self.explored.resize(tiles * tiles, 0);
            self.grid.clear();
            self.grid.resize(tiles * tiles, 0);
            self.shown.clear();
            self.ground = ground.changes();
            self.cleared_seq = ground.cleared_count();
        }
        // Trees felled or burnt since open the view: evict only cached looks
        // whose sight circle reaches a newly cleared tile, falling back to a
        // full clear if the bounded log overflowed or reset.
        if self.ground != ground.changes() {
            if let Some(seq) =
                ground.cleared_since(self.ground, self.cleared_seq, &mut self.cleared_buf)
            {
                let cleared = std::mem::take(&mut self.cleared_buf);
                self.evict_cleared(&cleared);
                self.cleared_buf = cleared;
                self.cleared_seq = seq;
            } else {
                self.shown.clear();
                self.cleared_seq = ground.cleared_count();
            }
            self.ground = ground.changes();
        }
        self.grid.fill(0);
        for look in looks {
            let quarter = |v: gc_fixed::Fx| v.raw().div_euclid(QUARTER);
            let (x, y, r) = (quarter(look.at.x), quarter(look.at.y), quarter(look.reach));
            let ray = &mut self.ray;
            let shown = self.shown.entry((x, y, r, look.eyes)).or_insert_with(|| {
                let whole = |q: i32| gc_fixed::Fx::from_raw(q * QUARTER);
                let from = Look {
                    at: gc_fixed::FxVec2::new(whole(x), whole(y)),
                    reach: whole(r),
                    eyes: look.eyes,
                };
                let mut lit = Vec::new();
                let grid = &mut self.fresh;
                grid.resize(tiles * tiles, false);
                ground.survey(&from, tiles as i32, ray, |x, y| {
                    let t = y as usize * tiles + x as usize;
                    if !std::mem::replace(&mut grid[t], true) {
                        lit.push(t as u32);
                    }
                });
                for &t in &lit {
                    grid[t as usize] = false;
                }
                Shown {
                    tiles: lit,
                    used: true,
                }
            });
            shown.used = true;
            for &t in &shown.tiles {
                self.grid[t as usize] = IN_SIGHT;
            }
        }
        // What nobody looks from any more is dropped.
        self.shown.retain(|_, s| std::mem::take(&mut s.used));
        let bit = bit(side);
        for (cell, seen) in self.grid.iter_mut().zip(&mut self.explored) {
            if *cell == IN_SIGHT {
                *seen |= bit;
            } else {
                *cell = if *seen & bit != 0 {
                    EXPLORED
                } else {
                    UNEXPLORED
                };
            }
        }
    }

    /// Evict cached `shown` looks whose sight circle reaches any of `cleared`.
    fn evict_cleared(&mut self, cleared: &[(i32, i32)]) {
        if cleared.is_empty() {
            return;
        }
        self.shown.retain(|&(qx, qy, qr, eyes), _| {
            if eyes.is_none() {
                return true;
            }
            let (cx, cy) = (qx.div_euclid(4), qy.div_euclid(4));
            let dr_sq = i64::from(qr) * i64::from(qr);
            !cleared.iter().any(|&(tx, ty)| {
                if tx == cx && ty == cy {
                    return true;
                }
                let dx = i64::from(4 * tx + 2 - qx);
                let dy = i64::from(4 * ty + 2 - qy);
                dx * dx + dy * dy <= dr_sq
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_fixed::{Fx, FxVec2};

    /// A look from a point, in tiles, that no hill stops.
    fn look(x: f32, y: f32, r: f32) -> Look {
        let fx = |v: f32| Fx::from_raw((v * 65536.0) as i32);
        Look {
            at: FxVec2::new(fx(x), fx(y)),
            reach: fx(r),
            eyes: None,
        }
    }

    impl Canvas {
        fn show(&mut self, side: PlayerId, looks: &[Look]) {
            self.paint(8, side, &Terrain::new(&gc_sim::Ground::FLAT, 8), looks);
        }
    }

    #[test]
    fn a_circle_lights_the_tiles_whose_centres_it_holds() {
        let mut f = Canvas::default();
        f.show(0, &[look(4.0, 4.0, 1.0)]);
        // Centres (3.5, 3.5) and the like are 0.71 away; (2.5, 3.5) is 1.58.
        let lit: Vec<usize> = (0..64).filter(|&i| f.grid[i] == 255).collect();
        assert_eq!(lit, vec![27, 28, 35, 36]);
        assert_eq!(f.grid[0], UNEXPLORED);
    }

    #[test]
    fn the_soft_fog_spreads_the_edge_and_eases_after_it() {
        let mut m = Mist::default();
        let half: Vec<u8> = (0..256).map(|i| if i % 16 < 8 { 255 } else { 0 }).collect();
        m.aim(&half, 16, true);
        let row = m.shown[..16].to_vec();
        assert!(row.is_sorted_by(|a, b| a >= b), "{row:?}");
        assert_eq!((row[0], row[4], row[11], row[15]), (255, 255, 0, 0));
        assert!((120..=180).contains(&row[7]) && (75..=135).contains(&row[8]));
        // It is on its way for a while, and gets there.
        m.aim(&[0; 256], 16, false);
        assert!(m.ease(0.1) && (128..255).contains(&m.shown[0]));
        while m.ease(0.1) {}
        assert_eq!(m.shown, m.goal);
    }

    #[test]
    fn a_tile_is_lit_only_while_in_sight() {
        let mut f = Canvas::default();
        assert_eq!(f.lit((0, 0)), None, "nothing painted yet");
        f.show(0, &[look(4.0, 4.0, 1.0)]);
        assert_eq!((f.lit((3, 3)), f.lit((0, 0))), (Some(true), Some(false)));
        assert_eq!((f.lit((-1, 3)), f.lit((8, 3))), (None, None));
        // Seen before is not seen now.
        f.show(0, &[]);
        assert_eq!(f.lit((3, 3)), Some(false));
    }

    #[test]
    fn what_lies_on_the_field_is_remembered_by_each_side_that_saw_it() {
        let mut body = SeenBy::default();
        body.look(0, || false);
        assert!(!body.by(0));
        body.look(0, || true);
        body.look(0, || unreachable!("already seen"));
        assert!(body.by(0) && !body.by(1));
        body.look(1, || true);
        assert!(body.by(0) && body.by(1));
    }

    #[test]
    fn what_was_seen_is_remembered() {
        let mut f = Canvas::default();
        f.show(0, &[look(4.0, 4.0, 1.0)]);
        f.show(0, &[look(1.0, 1.0, 1.0)]);
        assert_eq!(f.grid[0], 255);
        assert_eq!(f.grid[27], EXPLORED);
        assert_eq!(f.grid[63], UNEXPLORED);
        f.explored.fill(0);
        f.show(0, &[]);
        assert!(f.grid.iter().all(|&v| v == UNEXPLORED));
    }

    #[test]
    fn circles_off_the_edge_are_clipped() {
        let mut f = Canvas::default();
        f.show(
            0,
            &[
                look(-10.0, 4.0, 3.0),
                look(20.0, 4.0, 3.0),
                look(7.5, 7.5, 100.0),
            ],
        );
        assert!(f.grid.iter().all(|&v| v == 255));
    }

    #[test]
    fn each_side_remembers_its_own() {
        let mut f = Canvas::default();
        f.show(0, &[look(4.0, 4.0, 1.0)]);
        f.show(1, &[]);
        assert_eq!(f.grid[27], UNEXPLORED, "side 1 never saw it");
        f.show(0, &[]);
        assert_eq!(f.grid[27], EXPLORED);
    }

    /// Reference full-map 7-tap binomial blur matching the original `Mist::aim`.
    fn mist_reference(grid: &[u8], tiles: usize) -> Vec<u8> {
        let reach = MIST_SPREAD.len() / 2;
        let spread = |at: usize, value: &dyn Fn(usize) -> u32| -> u32 {
            (MIST_SPREAD.iter().enumerate())
                .map(|(k, w)| w * value((at + k).saturating_sub(reach).min(tiles - 1)))
                .sum()
        };
        let mut room = Vec::with_capacity(tiles * tiles);
        for row in grid.chunks_exact(tiles) {
            room.extend((0..tiles).map(|x| spread(x, &|x| u32::from(row[x]))));
        }
        let whole: u32 = MIST_SPREAD.iter().sum::<u32>().pow(2);
        let mut goal = Vec::with_capacity(tiles * tiles);
        for y in 0..tiles {
            goal.extend((0..tiles).map(|x| {
                let sum = spread(y, &|y| room[y * tiles + x]);
                ((sum + whole / 2) / whole) as u8
            }));
        }
        goal
    }

    #[test]
    fn incremental_mist_blur_and_ease_match_full_reference() {
        for tiles in [1usize, 2, 3, 5, 7, 16, 32] {
            let mut m = Mist::default();
            let mut grid: Vec<u8> = (0..tiles * tiles)
                .map(|i| match (i * 17 + i / tiles * 31) % 3 {
                    0 => UNEXPLORED,
                    1 => EXPLORED,
                    _ => IN_SIGHT,
                })
                .collect();
            m.aim(&grid, tiles, true);
            assert_eq!(m.goal, mist_reference(&grid, tiles), "initial {tiles}");
            assert_eq!(m.shown, m.goal);
            assert!(!m.ease(0.05), "already converged after now=true");

            // Mutate corners, edges (within 3 tiles of borders), and interior.
            let spots = [
                (0, 0),
                (tiles - 1, 0),
                (0, tiles - 1),
                (tiles - 1, tiles - 1),
                (tiles / 2, tiles / 2),
                (1.min(tiles - 1), 2.min(tiles - 1)),
            ];
            for &(x, y) in &spots {
                grid[y * tiles + x] = if grid[y * tiles + x] == IN_SIGHT {
                    UNEXPLORED
                } else {
                    IN_SIGHT
                };
                m.aim(&grid, tiles, false);
                assert_eq!(
                    m.goal,
                    mist_reference(&grid, tiles),
                    "incremental ({x}, {y}) on {tiles}"
                );
                // No-op re-aim must not break anything.
                m.aim(&grid, tiles, false);
                assert_eq!(m.goal, mist_reference(&grid, tiles));
                // Partial ease and then ease to convergence.
                let _ = m.ease(0.05);
            }
            while m.ease(0.05) {}
            assert_eq!(m.shown, m.goal);
            assert!(!m.ease(0.05));
        }

        // Map resize forces a full recomputation cleanly.
        let mut m = Mist::default();
        let small = vec![UNEXPLORED; 8 * 8];
        m.aim(&small, 8, true);
        let mut big = vec![EXPLORED; 16 * 16];
        big[0] = IN_SIGHT;
        m.aim(&big, 16, false);
        assert_eq!(m.goal, mist_reference(&big, 16));
        assert_eq!(m.shown, m.goal);
    }

    #[test]
    fn selective_eviction_drops_only_looks_reaching_cleared_tiles() {
        let mut c = Canvas::default();
        let terrain = Terrain::new(&gc_sim::Ground::FLAT, 64);
        let fx = |v: f32| Fx::from_raw((v * 65536.0) as i32);
        let near = Look {
            at: FxVec2::new(fx(10.5), fx(10.5)),
            reach: fx(6.0),
            eyes: Some(gc_sim::lines::EYES),
        };
        let far = Look {
            at: FxVec2::new(fx(50.5), fx(50.5)),
            reach: fx(6.0),
            eyes: Some(gc_sim::lines::EYES),
        };
        let omniscient = Look {
            at: FxVec2::new(fx(10.5), fx(10.5)),
            reach: fx(6.0),
            eyes: None,
        };
        c.paint(64, 0, &terrain, &[near, far, omniscient]);
        assert_eq!(c.shown.len(), 3);

        // Clearing a tile at (13, 10) is within `near`'s radius 6, outside `far`,
        // and ignored by `omniscient` (eyes == None).
        c.evict_cleared(&[(13, 10)]);
        assert_eq!(c.shown.len(), 2);
        let key = |l: &Look| {
            (
                l.at.x.raw().div_euclid(QUARTER),
                l.at.y.raw().div_euclid(QUARTER),
                l.reach.raw().div_euclid(QUARTER),
                l.eyes,
            )
        };
        assert!(!c.shown.contains_key(&key(&near)));
        assert!(c.shown.contains_key(&key(&far)));
        assert!(c.shown.contains_key(&key(&omniscient)));
    }
}
