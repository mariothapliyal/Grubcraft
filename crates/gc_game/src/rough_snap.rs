//! Walls and ground nobody can walk (docs/26-fortifications.md, "Drawn
//! walls"): a cliff or deep water. An end drawn near it snaps to the last
//! tile the wall can go up on beside it, so no way is left round the end,
//! and an end that stops a few tiles short says so. None of this knows the
//! world: `wall_tool` says what each tile is.

use glam::Vec2;

use crate::ring_tool::Tile;
use crate::wall_tool::SNAP_REACH;

/// The most open tiles between a wall's end and a cliff or water that are
/// still worth a word.
pub const MAX_GAP: i32 = 4;

/// What one tile is to a wall being drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// The wall can go up there (perhaps once it is cleared).
    Open,
    /// Soldiers walk there, but the wall can't go up (a ford, say).
    Walk,
    /// Nobody walks there: a cliff, or deep water (`water`).
    Blocked { water: bool },
    /// Something is built there.
    Built,
}

/// The tiles within `r` tiles (either way) of `t`.
fn around(t: Tile, r: i32) -> impl Iterator<Item = Tile> {
    (t.1 - r..=t.1 + r).flat_map(move |y| (t.0 - r..=t.0 + r).map(move |x| (x, y)))
}

fn centre(t: Tile) -> Vec2 {
    Vec2::new(t.0 as f32 + 0.5, t.1 as f32 + 0.5)
}

fn blocked(g: Ground) -> bool {
    matches!(g, Ground::Blocked { .. })
}

/// The tile an end drawn at ground point `p` snaps to when a cliff or deep
/// water is within [`SNAP_REACH`] of it: the open tile touching that ground
/// nearest the mouse (one touching by a side before one by a corner). `None`
/// with no such ground in reach.
pub fn cliff_snap(p: Vec2, ground: &dyn Fn(Tile) -> Ground) -> Option<Tile> {
    let under = (p.x.floor() as i32, p.y.floor() as i32);
    let reach = SNAP_REACH.ceil() as i32 + 1;
    let near = around(under, reach).any(|t| {
        let low = Vec2::new(t.0 as f32, t.1 as f32);
        p.clamp(low, low + Vec2::ONE).distance(p) <= SNAP_REACH && blocked(ground(t))
    });
    if !near {
        return None;
    }
    around(under, reach)
        .filter(|&t| centre(t).distance(p) <= SNAP_REACH + 1.0 && ground(t) == Ground::Open)
        .filter_map(|t| {
            let by_side = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|&(x, y)| blocked(ground((t.0 + x, t.1 + y))));
            let touches = by_side || around(t, 1).any(|n| blocked(ground(n)));
            touches.then(|| (centre(t).distance(p), !by_side, t))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)))
        .map(|(_, _, t)| t)
}

/// The gap a soldier can walk through between the end `end` of a wall and
/// the cliff or water ahead of or beside it, the wall coming from `other`:
/// how many tiles, and whether it is water. `None` if the end is closed (it
/// touches such ground, or something built) or nothing is within
/// [`MAX_GAP`] tiles.
pub fn gap_to_rough(
    end: Tile,
    other: Tile,
    ground: &dyn Fn(Tile) -> Ground,
) -> Option<(u32, bool)> {
    let here = ground(end);
    if blocked(here) || around(end, 1).any(|t| t != end && ground(t) == Ground::Built) {
        return None;
    }
    // An end on ground the wall can't go up on leaves that tile open too.
    let own = i32::from(here == Ground::Walk);
    if own == 0 && around(end, 1).any(|t| blocked(ground(t))) {
        return None;
    }
    let out = (end.0 - other.0, end.1 - other.1);
    around(end, MAX_GAP + 1)
        .filter(|&t| (t.0 - end.0) * out.0 + (t.1 - end.1) * out.1 >= 0)
        .filter_map(|t| {
            let Ground::Blocked { water } = ground(t) else {
                return None;
            };
            let (dx, dy) = (t.0 - end.0, t.1 - end.1);
            let steps = dx.abs().max(dy.abs());
            let gap = steps - 1 + own;
            if !(1..=MAX_GAP).contains(&gap) {
                return None;
            }
            // The way between must be walkable.
            let at = |k: i32| {
                let f = k as f32 / steps as f32;
                (
                    end.0 + (dx as f32 * f).round() as i32,
                    end.1 + (dy as f32 * f).round() as i32,
                )
            };
            let clear = (1..steps).all(|k| matches!(ground(at(k)), Ground::Open | Ground::Walk));
            clear.then_some((gap, dx * dx + dy * dy, t, water))
        })
        .min_by_key(|&(gap, far, t, _)| (gap, far, t))
        .map(|(gap, _, _, water)| (gap as u32, water))
}

/// The hint's words for a gap of `tiles`; `how` closes it.
pub fn gap_words(tiles: u32, water: bool, how: &str) -> String {
    let word = if tiles == 1 { "tile" } else { "tiles" };
    let to = if water { "water" } else { "cliff" };
    format!("Gap of {tiles} {word} to the {to}: {how} to close it")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cliff over every tile from column 20 on.
    fn cliff(t: Tile) -> Ground {
        if t.0 >= 20 {
            Ground::Blocked { water: false }
        } else {
            Ground::Open
        }
    }

    #[test]
    fn an_end_near_a_cliff_snaps_to_the_tile_against_it() {
        // A tile and a half short, on the cliff's edge and just over it.
        for x in [18.6, 19.5, 20.4] {
            assert_eq!(
                cliff_snap(Vec2::new(x, 10.5), &cliff),
                Some((19, 10)),
                "{x}"
            );
        }
    }

    #[test]
    fn open_ground_far_from_a_cliff_is_left_alone() {
        assert_eq!(cliff_snap(Vec2::new(18.4, 10.5), &cliff), None);
        assert_eq!(cliff_snap(Vec2::new(5.5, 10.5), &cliff), None);
        assert_eq!(cliff_snap(Vec2::new(5.5, 5.5), &|_| Ground::Open), None);
    }

    #[test]
    fn a_snap_takes_only_tiles_the_wall_can_go_up_on() {
        // A ford along column 19: the last buildable tile is short of it,
        // and doesn't touch the water, so there is nothing to snap to.
        let ford = |t: Tile| match t.0 {
            19 => Ground::Walk,
            20.. => Ground::Blocked { water: true },
            _ => Ground::Open,
        };
        assert_eq!(cliff_snap(Vec2::new(19.4, 10.5), &ford), None);
        // A lone rock met by its corner only still has tiles beside it.
        let rock = |t: Tile| {
            if t == (10, 10) {
                cliff((30, 0))
            } else {
                Ground::Open
            }
        };
        let got = cliff_snap(Vec2::new(11.6, 11.6), &rock);
        assert_eq!(got, Some((11, 11)));
    }

    #[test]
    fn an_end_short_of_a_cliff_tells_the_gap() {
        assert_eq!(gap_to_rough((17, 10), (5, 10), &cliff), Some((2, false)));
        assert_eq!(gap_to_rough((18, 10), (5, 10), &cliff), Some((1, false)));
        // Touching it, by a side or a corner, leaves none.
        assert_eq!(gap_to_rough((19, 10), (5, 10), &cliff), None);
        // Too far to matter, or behind the end.
        assert_eq!(gap_to_rough((14, 10), (5, 10), &cliff), None);
        assert_eq!(gap_to_rough((17, 10), (19, 10), &cliff), None);
        assert_eq!(
            gap_words(2, false, "drag on"),
            "Gap of 2 tiles to the cliff: drag on to close it"
        );
        assert!(gap_words(1, true, "drag on").starts_with("Gap of 1 tile to the water"));
    }

    #[test]
    fn an_end_joined_to_something_built_has_no_gap() {
        let walled = |t: Tile| {
            if t == (17, 11) {
                Ground::Built
            } else {
                cliff(t)
            }
        };
        assert_eq!(gap_to_rough((17, 10), (5, 10), &walled), None);
        // A wall standing across the way closes it too.
        let across = |t: Tile| if t.0 == 19 { Ground::Built } else { cliff(t) };
        assert_eq!(gap_to_rough((17, 10), (5, 10), &across), None);
    }
}
