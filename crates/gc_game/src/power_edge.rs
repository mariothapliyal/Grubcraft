//! The outline of what the Choir's fields of power cover, for the realistic
//! look: fields that overlap are drawn as one, round the outside, so a player
//! sees where there is power and not a tangle of rings.

use gc_render::Sigil;
use gc_sim::power::FieldView;
use glam::Vec2;

/// Places round a field's edge where it is first tried for being covered.
const TRIES: usize = 96;
/// Halvings of the way between two of them to find just where that changes.
const HALVINGS: usize = 8;

/// A field as drawn: its middle, half its footprint, and how far past that it
/// reaches, in tiles.
#[derive(Clone, Copy)]
struct Field {
    mid: Vec2,
    foot: Vec2,
    reach: f32,
}

impl Field {
    fn new(f: &FieldView) -> Field {
        let [x, y, w, d] = f.foot.map(|v| v as f32);
        let foot = Vec2::new(w, d) * 0.5;
        Field {
            mid: Vec2::new(x, y) + foot,
            foot,
            reach: f.reach as f32,
        }
    }

    /// Whether it covers `p`; a place on its very edge if it goes `first`.
    fn covers(&self, p: Vec2, first: bool) -> bool {
        let out = ((p - self.mid).abs() - self.foot).max(Vec2::ZERO);
        out.length() < self.reach + if first { 1e-3 } else { -1e-3 }
    }

    fn near(&self, other: &Field) -> bool {
        let gap = (self.mid - other.mid).abs() - self.foot - other.foot;
        gap.max_element() < self.reach + other.reach
    }
}

/// The parts of `fields[of]`'s edge that no other field of its owner covers,
/// each from where to where round it, 0 to 1 (and on past 1).
pub fn open_edge(fields: &[FieldView], of: usize) -> Vec<Vec2> {
    let me = Field::new(&fields[of]);
    let near: Vec<_> = (fields.iter().enumerate())
        .filter(|&(i, f)| i != of && f.owner == fields[of].owner)
        .map(|(i, f)| (Field::new(f), i < of))
        .filter(|(f, _)| f.near(&me))
        .collect();
    let covered = |t: f32| {
        let p = me.mid + Sigil::field_edge(me.foot, me.reach, t.fract());
        // (Where two edges run together, the first draws both.)
        near.iter().any(|(f, first)| f.covers(p, *first))
    };
    let tried: Vec<bool> = (0..TRIES)
        .map(|i| covered(i as f32 / TRIES as f32))
        .collect();
    let Some(first) = tried.iter().position(|&c| c) else {
        return vec![Vec2::new(0.0, 1.0)];
    };
    // From a covered place all the way round to it again.
    let mut parts = Vec::new();
    let mut from = 0.0;
    for i in first..first + TRIES {
        let (was, is) = (tried[i % TRIES], tried[(i + 1) % TRIES]);
        if was == is {
            continue;
        }
        let (mut a, mut b) = (i as f32 / TRIES as f32, (i + 1) as f32 / TRIES as f32);
        for _ in 0..HALVINGS {
            let mid = (a + b) * 0.5;
            *(if covered(mid) == was { &mut a } else { &mut b }) = mid;
        }
        if was {
            from = b;
        } else {
            parts.push(Vec2::new(from, a));
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(owner: u8, x: i32, y: i32) -> FieldView {
        FieldView {
            owner,
            building: gc_sim::StructureHandle {
                index: x as u32,
                generation: 0,
            },
            foot: [x, y, 3, 2],
            reach: 6,
        }
    }

    #[test]
    fn fields_that_overlap_are_drawn_as_one_outline() {
        let whole = vec![Vec2::new(0.0, 1.0)];
        // Apart, or another's: each its own ring.
        assert_eq!(open_edge(&[field(0, 0, 0), field(0, 40, 0)], 0), whole);
        assert_eq!(open_edge(&[field(0, 0, 0), field(1, 5, 0)], 0), whole);
        // Side by side: each keeps its outer part, and the parts meet.
        for at in [[7, 0], [0, 7], [-6, 5], [4, -8]] {
            let pair = [field(0, 0, 0), field(0, at[0], at[1])];
            let ends = [0, 1].map(|of| {
                let parts = open_edge(&pair, of);
                assert_eq!(parts.len(), 1);
                let (me, part) = (Field::new(&pair[of]), parts[0]);
                assert!(part.y > part.x && part.y - part.x < 1.0);
                [part.x, part.y].map(|t| me.mid + Sigil::field_edge(me.foot, me.reach, t.fract()))
            });
            assert!(ends[0][0].distance(ends[1][1]) < 0.05, "{ends:?}");
            assert!(ends[0][1].distance(ends[1][0]) < 0.05, "{ends:?}");
        }
        // A smaller field whose edge runs along a larger one's for a way:
        // drawn once.
        let mut flush = [field(0, 0, 0), field(0, 1, 4)];
        (flush[0].foot, flush[0].reach) = ([0, 0, 4, 4], 8);
        (flush[1].foot, flush[1].reach) = ([1, 4, 2, 2], 6);
        assert_eq!(open_edge(&flush, 0), whole);
        assert!(open_edge(&flush, 1).is_empty());
        flush.swap(0, 1);
        let long = |of| -> f32 { open_edge(&flush, of).iter().map(|p| p.y - p.x).sum() };
        assert!(long(0) > 0.0 && long(1) < 1.0);
        // In the midst of others: none of it.
        let mut many = vec![field(0, 0, 0)];
        many.extend(
            [
                [-5, 0],
                [5, 0],
                [0, -5],
                [0, 5],
                [4, 4],
                [-4, 4],
                [4, -4],
                [-4, -4],
            ]
            .map(|[x, y]| field(0, x, y)),
        );
        assert!(open_edge(&many, 0).is_empty());
    }
}
