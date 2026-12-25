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

use gc_assets::model::Models;
use gc_render::{ChannelWater, GroundCut};
use gc_sim::structures::StructureView;
use glam::{IVec2, Vec2};

use crate::ambient::caravans::near_segment;
use crate::bridge_kit::Piece;
use crate::wall_kit::{BROKEN_BELOW, SLACK, look_name, pick};
use crate::wall_lines::{Joint, Shape};

/// A bank's section: its crest, flat this far from its middle line, then
/// down to the ground.
const BANK_CREST: f32 = 0.5;
const BANK_FLAT: f32 = 0.18;
const BANK_FOOT: f32 = 0.58;
/// A moat's section: its bed, flat this far from its middle line, then up to
/// the ground; and how far down its ice lies.
const BED: f32 = 0.5;
const BED_FLAT: f32 = 0.24;
const BED_EDGE: f32 = 0.56;
const ICE_DOWN: f32 = 0.12;
/// How far short of where a moat stops its cut does, whose round end reaches
/// that far on: or a bare hole would lie past the end of its model.
const STOP_SHORT: f32 = 0.5;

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
    /// Full of water, open or frozen.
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
        let dry = |look: &str| match look {
            "" => models.by_name(name),
            _ => models.by_name(&look_name(name, look)),
        };
        // Of a bank there is the one.
        let both = |look: &str| {
            let d = dry(look)?;
            Some([d, dry(format!("{look} Full").trim_start()).unwrap_or(d)])
        };
        let wide = || {
            Some(Wide {
                side: both("Side")?,
                middle: both("Middle")?,
                side_end: [both("Side End")?, both("Side End B")?],
                middle_end: both("Middle End")?,
                causeway: dry("Causeway")?,
                causeway_side: dry("Causeway Side")?,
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
    /// a full one shows the pieces with their own. They lie along the
    /// `ground`, its height at a point.
    pub fn pieces(
        &self,
        s: &StructureView,
        shape: &Shape,
        dug: Dug,
        sheet: bool,
        ground: impl Fn(Vec2) -> f32,
        out: &mut Vec<Piece>,
    ) {
        let first = out.len();
        let dug = Dug {
            wet: dug.wet && sheet,
            ..dug
        };
        self.span(s, (shape.from, shape.to), shape.ends, dug, out);
        for (from, to, ends) in shape.arm_spans() {
            // An arm starts at the tile's own point, in the open.
            let ends = [Joint::Bare, ends[1]];
            let dug = Dug {
                open: [false; 2],
                mouth: [false; 2],
                ..dug
            };
            self.span(s, (from, to), ends, dug, out);
        }
        // Down the slope of the ground, so that a run has no steps in it.
        for p in &mut out[first..] {
            let [back, on] = [-0.5, 0.5].map(|k| ground(p.at + p.facing * k));
            p.pitch = (on - back).atan();
            p.lift += (on + back) / 2.0 - ground(p.at);
        }
    }

    fn span(
        &self,
        s: &StructureView,
        (from, to): (Vec2, Vec2),
        ends: [Joint; 2],
        dug: Dug,
        out: &mut Vec<Piece>,
    ) {
        let (dir, len) = ((to - from).normalize_or(Vec2::X), from.distance(to));
        let stops = [0, 1].map(|i| ends[i] == Joint::Stop && !dug.mouth[i]);
        let (model, facing) = self.look(s, dir, stops, dug);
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
                self.look(s, dir, [false; 2], dug)
            };
            out.push(Piece {
                model,
                at: from + dir * along,
                facing,
                lift: OVERLAP_LIFT * k as f32,
                pitch: 0.0,
                bend: None,
            });
        }
    }

    /// The model of a piece along `dir`, closed where it `stops`, and the way
    /// it faces.
    fn look(&self, s: &StructureView, dir: Vec2, stops: [bool; 2], dug: Dug) -> (usize, Vec2) {
        let full = usize::from(dug.wet);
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
                [false, true] if closed => return (w.side_end[1][full], facing),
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

/// A finished moat tile shown, and its piece of its line.
pub struct Moat {
    pub tile: (i32, i32),
    /// Full of water, open or frozen.
    pub wet: bool,
    pub iced: bool,
    /// Under a gate's causeway.
    pub covered: bool,
    pub shape: Shape,
}

/// The moats dug and the banks thrown up now.
#[derive(Default)]
pub struct Ditches {
    /// What it was all worked out for.
    key: u64,
    dug: HashMap<(i32, i32), Dug>,
    /// By tile, the ditches that reach over it, each with how far down a man
    /// in it stands.
    beds: HashMap<(i32, i32), Vec<(GroundCut, f32)>>,
    /// The tiles the banks and ditches reach over, the least and the most.
    reach: Option<(IVec2, IVec2)>,
    /// By tile, the crests of the banks that reach over it.
    banks: HashMap<(i32, i32), Vec<(Vec2, Vec2)>>,
}

impl Ditches {
    /// Whether `key`, of all that these are worked out from, has changed.
    pub fn stale(&mut self, key: u64) -> bool {
        key != std::mem::replace(&mut self.key, key)
    }

    /// Work them out again from the finished `moats` shown and the pieces of
    /// the finished banks shown. `river` says whether water lies at a place.
    pub fn settle(
        &mut self,
        moats: &[Moat],
        banks: impl Iterator<Item = Shape>,
        river: impl Fn(Vec2) -> bool,
    ) {
        let by_tile: HashMap<_, _> = moats.iter().map(|m| (m.tile, &m.shape)).collect();
        self.dug = (moats.iter())
            .map(|m| {
                let shape = &m.shape;
                let (dir, mid) = way(shape);
                let left = Vec2::new(dir.y, -dir.x);
                let open = [left, -left].map(|side| beside(&by_tile, mid, dir, side));
                let mouth = [shape.from - dir * 0.6, shape.to + dir * 0.6].map(&river);
                let dug = Dug {
                    wet: m.wet,
                    covered: m.covered,
                    open,
                    mouth,
                };
                (m.tile, dug)
            })
            .collect();
        self.banks.clear();
        self.beds.clear();
        self.reach = None;
        for shape in banks {
            let arms = shape.arms.iter().map(|&(a, b, _)| (a, b));
            for (a, b) in std::iter::once((shape.from, shape.to)).chain(arms) {
                for tile in self.reached(a, b, BANK_FOOT) {
                    self.banks.entry(tile).or_default().push((a, b));
                }
            }
        }
        for (m, cut) in self.cut(moats) {
            let down = if m.iced { ICE_DOWN } else { BED };
            for tile in self.reached(cut.from.into(), cut.to.into(), BED_EDGE) {
                self.beds.entry(tile).or_default().push((cut, down));
            }
        }
    }

    /// The tiles within `by` of the line `a` to `b`, noted in `reach`.
    fn reached(&mut self, a: Vec2, b: Vec2, by: f32) -> impl Iterator<Item = (i32, i32)> + use<> {
        let min = (a.min(b) - by).floor().as_ivec2();
        let max = (a.max(b) + by).floor().as_ivec2();
        let (least, most) = self.reach.unwrap_or((min, max));
        self.reach = Some((least.min(min), most.max(max)));
        (min.y..=max.y).flat_map(move |y| (min.x..=max.x).map(move |x| (x, y)))
    }

    /// How moat tile `tile` stands (a finished one shown).
    pub fn dug(&self, tile: (i32, i32)) -> Dug {
        self.dug.get(&tile).copied().unwrap_or_default()
    }

    /// The ground to cut for each of `moats`. A causeway lies on the ground
    /// as it is.
    fn cut<'a>(&self, moats: &'a [Moat]) -> Vec<(&'a Moat, GroundCut)> {
        let causeways: Vec<Vec2> = (moats.iter().filter(|m| m.covered))
            .flat_map(|m| [m.shape.from, m.shape.to])
            .collect();
        let square = |p: Vec2| causeways.iter().any(|c| c.distance(p) < SLACK);
        (moats.iter().filter(|m| !m.covered))
            .flat_map(|m| {
                let cut = |from: Vec2, to: Vec2, open, stops: [bool; 2]| {
                    let square = [from, to].map(square);
                    // (A hair is left of a lone one, for its way.)
                    let short = STOP_SHORT.min(from.distance(to) * 0.49);
                    let dir = (to - from).normalize_or_zero();
                    let [a, b] = [0, 1].map(|i| match stops[i] && !square[i] {
                        true => dir * short,
                        false => Vec2::ZERO,
                    });
                    GroundCut {
                        from: (from + a).to_array(),
                        to: (to - b).to_array(),
                        open,
                        square,
                    }
                };
                let dug = self.dug(m.tile);
                let stops = [0, 1].map(|i| m.shape.ends[i] == Joint::Stop && !dug.mouth[i]);
                let main = cut(m.shape.from, m.shape.to, dug.open, stops);
                let arms = (m.shape.arms.iter())
                    .map(|&(a, b, joint)| cut(a, b, [false; 2], [false, joint == Joint::Stop]));
                let all: Vec<_> = std::iter::once(main).chain(arms).collect();
                all.into_iter().map(move |cut| (m, cut))
            })
            .collect()
    }

    /// The ground to cut for `moats`, and the water in them, for the
    /// renderer.
    pub fn cuts(&self, moats: &[Moat]) -> (Vec<GroundCut>, Vec<ChannelWater>) {
        let cuts = self.cut(moats).into_iter().map(|(_, cut)| cut).collect();
        let water = (moats.iter())
            .filter(|m| m.wet && !m.covered)
            .filter_map(|m| {
                Some(ChannelWater {
                    tile: [m.tile.0.try_into().ok()?, m.tile.1.try_into().ok()?],
                    full: 1.0,
                    iced: m.iced,
                })
            })
            .collect();
        (cuts, water)
    }

    /// How far above the ground a man stands at `p`: on a bank, on its slope
    /// or crest; in a ditch, under it, on its bed or its ice.
    pub fn stand(&self, p: Vec2) -> f32 {
        let at = p.floor().as_ivec2();
        // (Every man drawn asks, and hardly any is near one.)
        let near = |(least, most): (IVec2, IVec2)| at.clamp(least, most) == at;
        if !self.reach.is_some_and(near) {
            return 0.0;
        }
        let tile = (at.x, at.y);
        let up = (self.banks.get(&tile).into_iter().flatten())
            .map(|&(a, b)| {
                let down = (near_segment(p, a, b) - BANK_FLAT) / (BANK_FOOT - BANK_FLAT);
                BANK_CREST * (1.0 - down.clamp(0.0, 1.0))
            })
            .fold(0.0, f32::max);
        let down = (self.beds.get(&tile).into_iter().flatten())
            .map(|&(cut, deep)| {
                let out = (cut.distance(p.x, p.y) - BED_FLAT) / (BED_EDGE - BED_FLAT);
                (BED * (1.0 - out.clamp(0.0, 1.0))).min(deep)
            })
            .fold(0.0, f32::max);
        up - down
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
                    && (0.6..1.2).contains(&off.dot(side))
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
            moats.extend([2, 3].map(|y| Moat {
                tile: (x, y),
                wet: true,
                iced: false,
                covered: x == 4,
                shape: along(x, y as f32 + 0.5),
            }));
        }
        let mut d = Ditches::default();
        d.settle(&moats, std::iter::empty(), |p| p.x < 0.0);
        // Along +x a piece's own side is -y, north; the other line is south.
        assert_eq!(d.dug((2, 2)).open, [false, true]);
        assert_eq!(d.dug((2, 3)).open, [true, false]);
        assert_eq!(d.dug((0, 2)).mouth, [true, false]);
        let (cuts, water) = d.cuts(&moats);
        assert_eq!((cuts.len(), water.len()), (8, 8), "none under the causeway");
        // The ditch ends square there, and a man in it stands on its bed.
        let ends: Vec<_> = cuts.iter().map(|c| c.square).collect();
        assert_eq!(ends.iter().filter(|e| **e == [false, true]).count(), 2);
        assert_eq!(ends.iter().filter(|e| **e == [false; 2]).count(), 6);
        let at = |x, y| d.stand(Vec2::new(x, y));
        assert_eq!(
            (at(2.5, 2.5), at(2.5, 3.0), at(3.99, 2.5)),
            (-BED, -BED, -BED)
        );
        assert_eq!((at(4.1, 2.5), at(2.5, 1.9)), (0.0, 0.0));
    }

    #[test]
    fn a_moat_is_cut_no_further_than_its_model() {
        let shape = |ends| Shape {
            ends,
            ..along(2, 2.5)
        };
        let ends_of = |ends, river: fn(Vec2) -> bool| {
            let moats = [Moat {
                tile: (2, 2),
                wet: true,
                iced: false,
                covered: false,
                shape: shape(ends),
            }];
            let mut d = Ditches::default();
            d.settle(&moats, std::iter::empty(), river);
            let cut = d.cuts(&moats).0[0];
            (cut.from[0], cut.to[0])
        };
        use Joint::{Bare, Stop};
        assert_eq!(ends_of([Stop, Bare], |_| false), (2.49, 3.0));
        assert_eq!(ends_of([Bare, Bare], |_| false), (2.0, 3.0));
        let (a, b) = ends_of([Stop, Stop], |_| false);
        assert!(a < b && a > 2.4 && b < 2.6, "a lone one is round");
        // Where it runs out into the river it goes on.
        assert_eq!(ends_of([Stop, Bare], |p| p.x < 2.0), (2.0, 3.0));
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
