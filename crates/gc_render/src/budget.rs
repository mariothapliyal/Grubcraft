//! What gives way when a frame asks for more soldiers than the skinning
//! budget holds. Plain numbers, no GPU, so the order can be tested.
//!
//! Figures are first drawn coarser and only then left out, and in both the
//! dead give way before the living and the living before buildings and
//! walls, the farthest first. A figure seen only by its shadow gives way
//! before any on screen. Runs are thinned and not cut whole, so a regiment
//! grows sparse rather than vanishing, and the same men are left out from
//! one frame to the next, so nobody blinks.

use gc_assets::model::LODS;

/// What a batch of figures is, which says how readily it gives way: the last
/// first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Figure {
    /// A building, wall, engine or other still model.
    Still,
    Living,
    Dead,
}

/// A run of one model at one level, as the budget sees it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Load {
    pub figure: Figure,
    pub on_screen: bool,
    /// How far the run is from the eye, to take the farthest first.
    pub far: f32,
    /// The level the caller asked for: the finer, the nearer the men are.
    pub asked: usize,
    /// The level it is drawn at; [`fit`] may coarsen it.
    pub lod: usize,
    /// How many figures it has; [`fit`] may thin it.
    pub n: usize,
    /// Vertices a figure at each level.
    pub len: [usize; LODS],
    pub bones: usize,
}

impl Load {
    /// Lower gives way first.
    fn rank(&self) -> u8 {
        match (self.figure, self.on_screen) {
            (Figure::Dead, false) => 0,
            (Figure::Living, false) => 1,
            (Figure::Dead, true) => 2,
            (Figure::Living, true) => 3,
            (Figure::Still, _) => 4,
        }
    }

    fn vertices(&self) -> usize {
        self.len[self.lod] * self.n
    }
}

/// What a set of runs poses.
#[derive(Clone, Copy)]
struct Total {
    vertices: usize,
    bones: usize,
}

/// Coarsen and thin `loads` until they pose at most `vertices` vertices and
/// `bones` bone matrices; returns how many figures were left out. `order` is
/// scratch, kept by the caller so a frame allocates nothing.
pub(crate) fn fit(
    loads: &mut [Load],
    order: &mut Vec<u32>,
    vertices: usize,
    bones: usize,
) -> usize {
    let mut total = Total {
        vertices: loads.iter().map(Load::vertices).sum(),
        bones: loads.iter().map(|l| l.bones * l.n).sum(),
    };
    let fits = |t: Total| t.vertices <= vertices && t.bones <= bones;
    if fits(total) {
        return 0;
    }
    order.clear();
    order.extend(0..loads.len() as u32);
    // By who gives way first, and the farthest of each first.
    order.sort_unstable_by(|&a, &b| {
        let (a, b) = (&loads[a as usize], &loads[b as usize]);
        a.rank().cmp(&b.rank()).then(b.far.total_cmp(&a.far))
    });
    let groups = |loads: &[Load], from: usize| {
        let rank = loads[order[from] as usize].rank();
        from + order[from..]
            .iter()
            .take_while(|&&i| loads[i as usize].rank() == rank)
            .count()
    };

    // Coarser first: nothing is left out while something can be drawn with
    // fewer vertices. Within a group the coarsest levels step down before
    // the finer ones, so the nearest keep their detail longest, and every
    // run steps down once before any does twice.
    let mut from = 0;
    while from < order.len() && total.vertices > vertices {
        let to = groups(loads, from);
        for lod in (1..LODS).flat_map(|_| (0..LODS - 1).rev()) {
            for &i in &order[from..to] {
                if total.vertices <= vertices {
                    break;
                }
                let l = &mut loads[i as usize];
                if l.lod == lod {
                    total.vertices -= l.vertices();
                    l.lod += 1;
                    total.vertices += l.vertices();
                }
            }
        }
        from = to;
    }

    let mut left_out = 0;
    let mut from = 0;
    while from < order.len() && !fits(total) {
        let to = groups(loads, from);
        // Halve the runs asked at the coarsest level, then those and the
        // next finer, and so on to the nearest men; then halve them all in
        // turn while halving gives anything, and take what is left of this
        // group before touching the next.
        let stages = (0..LODS).rev().map(|finest| (finest, true, false));
        for (finest, halving, again) in stages.chain([(0, true, true), (0, false, false)]) {
            let mut took = true;
            while took && !fits(total) {
                took = false;
                for &i in &order[from..to] {
                    if fits(total) {
                        break;
                    }
                    let l = &mut loads[i as usize];
                    if l.asked < finest {
                        continue;
                    }
                    let need = (total.vertices.saturating_sub(vertices))
                        .div_ceil(l.len[l.lod].max(1))
                        .max((total.bones.saturating_sub(bones)).div_ceil(l.bones.max(1)));
                    let cut = need.min(if halving { l.n / 2 } else { l.n });
                    l.n -= cut;
                    total.vertices -= cut * l.len[l.lod];
                    total.bones -= cut * l.bones;
                    left_out += cut;
                    took |= again && cut > 0;
                }
            }
        }
        from = to;
    }
    left_out
}

/// Leave in `run` the `n` figures a thinned run draws: those of the lowest
/// `key`, in no order. The key is each figure's own, so the same ones are
/// drawn next frame, when others have joined the run or left it and `n` has
/// moved a little.
pub(crate) fn thin<T, K: Ord>(run: &mut Vec<T>, n: usize, key: impl FnMut(&T) -> K) {
    if n < run.len() {
        run.select_nth_unstable_by_key(n, key);
        run.truncate(n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(figure: Figure, far: f32, lod: usize, n: usize) -> Load {
        Load {
            figure,
            on_screen: true,
            far,
            asked: lod,
            lod,
            n,
            len: [800, 400, 200, 100],
            bones: 20,
        }
    }

    fn posed(loads: &[Load]) -> usize {
        loads.iter().map(Load::vertices).sum()
    }

    fn run(loads: &mut [Load], vertices: usize) -> usize {
        fit(loads, &mut Vec::new(), vertices, usize::MAX)
    }

    #[test]
    fn a_frame_that_fits_is_left_alone() {
        let mut loads = [load(Figure::Living, 1.0, 0, 10)];
        assert_eq!(run(&mut loads, 8_000), 0);
        assert_eq!((loads[0].lod, loads[0].n), (0, 10));
    }

    #[test]
    fn the_dead_coarsen_first_then_the_farthest_living_and_buildings_last() {
        let all = [
            load(Figure::Still, 90.0, 2, 10),
            load(Figure::Living, 10.0, 2, 10),
            load(Figure::Living, 50.0, 2, 10),
            load(Figure::Dead, 5.0, 2, 10),
        ];
        let lods = |vertices| {
            let mut loads = all;
            assert_eq!(run(&mut loads, vertices), 0);
            loads.map(|l| l.lod)
        };
        // 8,000 asked; each run stepped down saves 1,000.
        assert_eq!(lods(7_000), [2, 2, 2, 3]);
        assert_eq!(lods(6_000), [2, 2, 3, 3]);
        assert_eq!(lods(5_000), [2, 3, 3, 3]);
        assert_eq!(lods(4_000), [3, 3, 3, 3]);
    }

    #[test]
    fn the_farthest_living_coarsen_before_the_nearest() {
        let mut loads = [
            load(Figure::Living, 5.0, 0, 10),
            load(Figure::Living, 80.0, 2, 10),
        ];
        run(&mut loads, 9_000);
        assert_eq!(loads.map(|l| l.lod), [0, 3]);
    }

    #[test]
    fn a_run_thins_evenly_before_any_is_cut_whole_and_the_dead_go_first() {
        let all = [
            load(Figure::Still, 90.0, 3, 10),
            load(Figure::Living, 10.0, 3, 100),
            load(Figure::Living, 50.0, 3, 100),
            load(Figure::Dead, 5.0, 3, 100),
        ];
        let counts = |vertices| {
            let mut loads = all;
            let out = run(&mut loads, vertices);
            assert!(posed(&loads) <= vertices);
            let left: usize = loads.iter().map(|l| l.n).sum();
            assert_eq!(out + left, 310);
            loads.map(|l| l.n)
        };
        // 31,000 asked at 100 a figure: the dead go first, halved then the
        // rest.
        assert_eq!(counts(26_000), [10, 100, 100, 50]);
        assert_eq!(counts(21_000), [10, 100, 100, 0]);
        // Then the living, the far run halved before the near is touched,
        // and neither gone while the other is whole.
        assert_eq!(counts(16_000), [10, 100, 50, 0]);
        assert_eq!(counts(11_000), [10, 50, 50, 0]);
        // Buildings are the last.
        assert_eq!(counts(1_000), [10, 0, 0, 0]);
        assert_eq!(counts(500), [5, 0, 0, 0]);
    }

    #[test]
    fn shadow_only_figures_give_way_before_any_on_screen() {
        let mut loads = [
            load(Figure::Living, 10.0, 3, 10),
            load(Figure::Dead, 10.0, 3, 10),
        ];
        loads[0].on_screen = false;
        run(&mut loads, 1_000);
        assert_eq!(loads.map(|l| l.n), [0, 10]);
    }

    #[test]
    fn the_bone_budget_thins_too() {
        let mut loads = [load(Figure::Living, 1.0, 3, 100)];
        assert_eq!(fit(&mut loads, &mut Vec::new(), usize::MAX, 1_000), 50);
    }

    #[test]
    fn nobody_is_left_out_while_he_can_be_drawn_coarser() {
        let mut loads = [
            load(Figure::Living, 5.0, 0, 10),
            load(Figure::Living, 30.0, 1, 10),
        ];
        // 12,000 asked, and 2,000 is the least they can be drawn with.
        assert_eq!(run(&mut loads, 2_000), 0);
        assert_eq!(loads.map(|l| l.lod), [3, 3]);
    }

    #[test]
    fn the_nearest_men_are_the_last_to_be_thinned() {
        let all = [
            load(Figure::Living, 5.0, 0, 16),
            load(Figure::Living, 30.0, 2, 160),
            load(Figure::Living, 80.0, 3, 160),
        ];
        // All drawn at the last level, 100 vertices each: 33,600.
        let counts = |vertices| {
            let mut loads = all;
            run(&mut loads, vertices);
            assert!(posed(&loads) <= vertices);
            loads.map(|l| l.n)
        };
        assert_eq!(counts(25_600), [16, 160, 80]);
        assert_eq!(counts(13_600), [16, 80, 40]);
        assert_eq!(counts(4_600), [16, 20, 10]);
    }

    #[test]
    fn the_same_men_are_left_out_as_the_run_changes() {
        let key = |man: &u32| man.wrapping_mul(0x9E37_79B9);
        let drawn = |men: std::ops::Range<u32>, n| {
            let mut run: Vec<u32> = men.collect();
            thin(&mut run, n, key);
            assert_eq!(run.len(), n);
            run.sort_unstable();
            run
        };
        let before = drawn(0..200, 100);
        // Two men leave, three join, and there is room for four fewer.
        let after = drawn(2..203, 96);
        let stayed = after.iter().filter(|m| before.contains(m)).count();
        assert!(stayed >= 93, "{stayed} of {}", after.len());
        // They are spread over the run.
        for quarter in 0..4 {
            let of = before.iter().filter(|&&m| m / 50 == quarter).count();
            assert!((20..=30).contains(&of), "{of} in quarter {quarter}");
        }
        assert_eq!(drawn(0..5, 5).len(), 5);
    }
}
