//! Moats and earth banks as models (docs/39-water-engine.md, sections 12 and
//! 13): which piece of its kit each tile of a drawn line shows, the ground
//! the renderer cuts away for a moat and the water it lays in it, and how
//! high a man walking over a bank stands.
//!
//! The pieces keep their authored positions: 1 tile = 1 unit, a straight one
//! a tile long along the model's +z, the bank's crest [`BANK_CREST`] high and
//! the moat's bed half a tile down. A moat dug two or three lines wide leaves
//! the walls between its lines off.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use gc_assets::model::Models;
use gc_render::{ChannelWater, GroundCut};
use gc_sim::structures::StructureView;
use glam::Vec2;

use crate::bridge_kit::Piece;
use crate::wall_kit::{BROKEN_BELOW, SLACK, pick};
use crate::wall_lines::{Joint, Shape};

/// A bank's section: its crest, flat this far from its middle line, then
/// down to the ground.
const BANK_CREST: f32 = 0.5;
const BANK_FLAT: f32 = 0.18;
const BANK_FOOT: f32 = 0.58;

/// How much higher the second of two pieces that overlap lies, so that they
/// never fight.
const OVERLAP_LIFT: f32 = 0.004;

/// The looks a moat or a bank has. A bank has no sides left off.
#[derive(Clone, Debug)]
pub struct DitchKit {
    /// Each look dry, then full of water (the same twice for a bank).
    straight: [usize; 2],
    end: [usize; 2],
    lone: [usize; 2],
    damaged: [usize; 2],
    going_up: [usize; 2],
    /// A second straight one, for a change (a bank's).
    other: Option<usize>,
    wide: Option<Wide>,
}

/// The looks of a line of a moat dug beside another, and of its causeway.
#[derive(Clone, Debug)]
struct Wide {
    /// Open to +x.
    side: [usize; 2],
    middle: [usize; 2],
    /// Closed at +z: open to +x, and to -x.
    side_end: [[usize; 2]; 2],
    middle_end: [usize; 2],
    causeway: usize,
    /// Its deck cut at +x.
    causeway_side: usize,
}

/// How one tile of a moat stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dug {
    /// Full of open water.
    pub wet: bool,
    /// Under a gate's causeway.
    pub covered: bool,
    /// Another line is dug beside it: to the side `(dir.y, -dir.x)` of its
    /// way `dir` (a piece's +x), and to the other.
    pub open: [bool; 2],
    /// It runs out into the river there: at its start, at its end.
    pub mouth: [bool; 2],
}

impl DitchKit {
    /// The kit of the line called `name`, if the pack has all of it.
    pub fn new(models: &Models<'_>, name: &str) -> Option<DitchKit> {
        let one = |n: &str| models.by_name(n);
        let dry = |look: &str| one(format!("{name} {look}").trim_end());
        // Of a bank there is the one.
        let both = |look: &str| {
            let d = dry(look)?;
            let full = format!("{name} {look}");
            Some([d, one(&format!("{} Full", full.trim_end())).unwrap_or(d)])
        };
        // Not every faction's has the last few: the nearest it has.
        let wide = || {
            let (side, middle) = (both("Side")?, both("Middle")?);
            let causeway = dry("Causeway")?;
            Some(Wide {
                side,
                middle,
                side_end: [
                    both("Side End").unwrap_or(side),
                    both("Side End B").unwrap_or(side),
                ],
                middle_end: both("Middle End").unwrap_or(middle),
                causeway,
                causeway_side: dry("Causeway Side").unwrap_or(causeway),
            })
        };
        Some(DitchKit {
            straight: both("")?,
            end: both("End")?,
            lone: both("Lone")?,
            damaged: both("Damaged")?,
            going_up: [dry("Stage1")?, dry("Stage2")?],
            other: dry("B"),
            wide: wide(),
        })
    }

    /// The straight piece (for its height).
    pub fn run(&self) -> usize {
        self.straight[0]
    }

    /// The pieces of tile `s`, whose line's piece is `shape`, added to
    /// `out`. `sheet`: the renderer lays no water of its own in a moat, so
    /// a full one shows the pieces with their own.
    pub fn pieces(
        &self,
        s: &StructureView,
        shape: &Shape,
        dug: Dug,
        sheet: bool,
        out: &mut Vec<Piece>,
    ) {
        let full = usize::from(dug.wet && sheet);
        self.span(s, shape.from, shape.to, shape.ends, dug, full, out);
        for (from, to, ends) in shape.arm_spans() {
            // An arm starts at the tile's own point, in the open.
            let ends = [Joint::Bare, ends[1]];
            let dug = Dug {
                open: [false; 2],
                mouth: [false; 2],
                ..dug
            };
            self.span(s, from, to, ends, dug, full, out);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn span(
        &self,
        s: &StructureView,
        from: Vec2,
        to: Vec2,
        ends: [Joint; 2],
        dug: Dug,
        full: usize,
        out: &mut Vec<Piece>,
    ) {
        let (dir, len) = ((to - from).normalize_or(Vec2::X), from.distance(to));
        let stops = [0, 1].map(|i| ends[i] == Joint::Stop && !dug.mouth[i]);
        let (model, facing) = self.look(s, dir, stops, dug, full);
        // Two of them, end to end with the joints, over a slanting tile.
        let count = if len > 1.0 + SLACK { 2 } else { 1 };
        for k in 0..count {
            let along = if count == 1 {
                len / 2.0
            } else {
                0.5 + (len - 1.0) * k as f32
            };
            // Only the one at the stop is closed there.
            let stop = stops[1] && k + 1 == count || stops[0] && k == 0;
            let (model, facing) = if count == 1 || stop || stops == [false; 2] {
                (model, facing)
            } else {
                self.look(s, dir, [false; 2], dug, full)
            };
            out.push(Piece {
                model,
                at: from + dir * along,
                facing,
                lift: OVERLAP_LIFT * k as f32,
                pitch: 0.0,
            });
        }
    }

    /// The model of a piece along `dir`, closed where it `stops`, and the way
    /// it faces.
    fn look(
        &self,
        s: &StructureView,
        dir: Vec2,
        stops: [bool; 2],
        dug: Dug,
        full: usize,
    ) -> (usize, Vec2) {
        if !s.finished() {
            return (self.going_up[usize::from(s.built_percent >= 50)], dir);
        }
        // Closed at the model's +z.
        let facing = if stops[0] && !stops[1] { -dir } else { dir };
        let closed = stops[0] || stops[1];
        // Which of the model's sides, +x then -x, are open.
        let open = if facing == dir {
            dug.open
        } else {
            [dug.open[1], dug.open[0]]
        };
        let toward_open = if open[0] { facing } else { -facing };
        if let Some(w) = &self.wide {
            if dug.covered {
                return match open {
                    [a, b] if a != b => (w.causeway_side, toward_open),
                    _ => (w.causeway, facing),
                };
            }
            match open {
                [true, true] if closed => return (w.middle_end[full], facing),
                [true, true] => return (w.middle[full], facing),
                [true, false] if closed => return (w.side_end[0][full], facing),
                [false, true] if closed && w.side_end[1] != w.side => {
                    return (w.side_end[1][full], facing);
                }
                [true, false] | [false, true] => return (w.side[full], toward_open),
                [false, false] => {}
            }
        }
        let model = if stops == [true; 2] {
            self.lone
        } else if closed {
            self.end
        } else if s.hp * 100 / s.max_hp.max(1) < BROKEN_BELOW {
            self.damaged
        } else if let Some(other) = self.other.filter(|_| pick(s.tile, 0, 3) == 0) {
            [other; 2]
        } else {
            self.straight
        };
        (model[full], facing)
    }
}

/// The moats dug and the banks thrown up now.
#[derive(Default)]
pub struct Ditches {
    /// What it was all worked out for.
    key: u64,
    dug: HashMap<(i32, i32), Dug>,
    /// By tile, the crests of the banks that reach over it.
    banks: HashMap<(i32, i32), Vec<(Vec2, Vec2)>>,
}

impl Ditches {
    /// Whether `state`, all that these are worked out from, has changed.
    pub fn stale(&mut self, state: impl Hash) -> bool {
        let mut h = DefaultHasher::new();
        state.hash(&mut h);
        let key = h.finish();
        key != std::mem::replace(&mut self.key, key)
    }

    /// Work them out again from the finished moat tiles shown (whether each
    /// is full and covered, and its piece of its line) and the pieces of the
    /// finished banks shown. `river` says whether water lies at a place.
    pub fn settle(
        &mut self,
        moats: &[((i32, i32), bool, bool, Shape)],
        banks: impl Iterator<Item = Shape>,
        river: impl Fn(Vec2) -> bool,
    ) {
        let by_tile: HashMap<_, _> = moats.iter().map(|m| (m.0, &m.3)).collect();
        self.dug = (moats.iter())
            .map(|&(tile, wet, covered, ref shape)| {
                let (dir, mid) = way(shape);
                let left = Vec2::new(dir.y, -dir.x);
                let open = [left, -left].map(|side| beside(&by_tile, mid, dir, side));
                let mouth = [shape.from - dir * 0.6, shape.to + dir * 0.6].map(&river);
                let dug = Dug {
                    wet,
                    covered,
                    open,
                    mouth,
                };
                (tile, dug)
            })
            .collect();
        self.banks.clear();
        for shape in banks {
            let arms = shape.arms.iter().map(|&(a, b, _)| (a, b));
            for (a, b) in std::iter::once((shape.from, shape.to)).chain(arms) {
                let min = (a.min(b) - BANK_FOOT).floor().as_ivec2();
                let max = (a.max(b) + BANK_FOOT).floor().as_ivec2();
                for y in min.y..=max.y {
                    for x in min.x..=max.x {
                        self.banks.entry((x, y)).or_default().push((a, b));
                    }
                }
            }
        }
    }

    /// How moat tile `tile` stands (a finished one shown).
    pub fn dug(&self, tile: (i32, i32)) -> Dug {
        self.dug.get(&tile).copied().unwrap_or_default()
    }

    /// The ground to cut for `moats`, and the water in them, for the
    /// renderer. A causeway lies on the ground as it is.
    pub fn cuts(
        &self,
        moats: &[((i32, i32), bool, bool, Shape)],
    ) -> (Vec<GroundCut>, Vec<ChannelWater>) {
        let open_air = || moats.iter().filter(|m| !m.2);
        let cuts = open_air()
            .flat_map(|(tile, _, _, shape)| {
                let main = GroundCut {
                    from: shape.from.to_array(),
                    to: shape.to.to_array(),
                    open: self.dug(*tile).open,
                };
                let arms = shape.arms.iter().map(|&(a, b, _)| GroundCut {
                    from: a.to_array(),
                    to: b.to_array(),
                    open: [false; 2],
                });
                std::iter::once(main).chain(arms)
            })
            .collect();
        let water = open_air()
            .filter(|m| m.1)
            .filter_map(|&((x, y), ..)| {
                Some(ChannelWater {
                    tile: [x.try_into().ok()?, y.try_into().ok()?],
                    full: 1.0,
                })
            })
            .collect();
        (cuts, water)
    }

    /// How far above the ground a man stands at `p`: on a bank, on its slope
    /// or crest.
    pub fn stand(&self, p: Vec2) -> f32 {
        if self.banks.is_empty() {
            return 0.0;
        }
        let at = p.floor().as_ivec2();
        (self.banks.get(&(at.x, at.y)).into_iter().flatten())
            .map(|&(a, b)| {
                let ab = b - a;
                let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
                let far = p.distance(a + ab * t);
                let down = (far - BANK_FLAT) / (BANK_FOOT - BANK_FLAT);
                BANK_CREST * (1.0 - down.clamp(0.0, 1.0))
            })
            .fold(0.0, f32::max)
    }
}

/// The way a tile's piece runs, and its middle.
fn way(shape: &Shape) -> (Vec2, Vec2) {
    let dir = (shape.to - shape.from).normalize_or(Vec2::X);
    (dir, (shape.from + shape.to) / 2.0)
}

/// Whether another line of a moat runs along the one at `mid` (its way
/// `dir`) on its `side`, about a tile off.
fn beside(moats: &HashMap<(i32, i32), &Shape>, mid: Vec2, dir: Vec2, side: Vec2) -> bool {
    let at = (mid + side).floor().as_ivec2();
    (-1..=1).any(|dy| {
        (-1..=1).any(|dx| {
            moats.get(&(at.x + dx, at.y + dy)).is_some_and(|shape| {
                let (d, m) = way(shape);
                let off = m - mid;
                d.dot(dir).abs() > 0.8
                    && off.dot(dir).abs() < 0.75
                    && (0.6..1.35).contains(&off.dot(side))
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn along(x: i32, y: f32) -> Shape {
        Shape {
            from: Vec2::new(x as f32, y),
            to: Vec2::new(x as f32 + 1.0, y),
            ends: [Joint::Bare; 2],
            arms: Vec::new(),
        }
    }

    #[test]
    fn lines_dug_side_by_side_open_to_each_other() {
        let mut moats = Vec::new();
        for x in 0..5 {
            moats.push(((x, 2), true, x == 4, along(x, 2.5)));
            moats.push(((x, 3), true, x == 4, along(x, 3.5)));
        }
        let mut d = Ditches::default();
        d.settle(&moats, std::iter::empty(), |p| p.x < 0.0);
        // Along +x a piece's own side is -y, north; the other line is south.
        assert_eq!(d.dug((2, 2)).open, [false, true]);
        assert_eq!(d.dug((2, 3)).open, [true, false]);
        assert_eq!(d.dug((0, 2)).mouth, [true, false]);
        let (cuts, water) = d.cuts(&moats);
        assert_eq!((cuts.len(), water.len()), (8, 8), "none under the causeway");
    }

    #[test]
    fn a_man_goes_up_a_bank_and_down_again() {
        let mut d = Ditches::default();
        assert_eq!(d.stand(Vec2::ONE), 0.0);
        d.settle(&[], (0..5).map(|x| along(x, 2.5)), |_| false);
        let at = |y: f32| d.stand(Vec2::new(2.3, y));
        assert_eq!((at(2.5), at(2.65)), (BANK_CREST, BANK_CREST));
        assert!(at(2.8) < BANK_CREST && at(2.8) > at(2.95));
        assert_eq!(at(3.2), 0.0);
        // Its foot lies over the edge of the next tile.
        assert!(at(3.05) > 0.0);
    }
}
