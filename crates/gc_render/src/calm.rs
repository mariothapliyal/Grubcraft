//! Where the maps the ground is drawn from are the same from tile to tile.
//!
//! The ground looks its fog, its marks and its habitat up a little aside, by
//! noise, so that their edges wander instead of running straight from tile to
//! tile. Where every tile in reach is the same there is no edge, and wherever
//! it looked it would find what is under it: the shader leaves the noise out
//! there (`calm_at` in world.wgsl), and the picture is the same. That is most
//! of the ground, most of the time.

/// The tiles in reach are all as much in view.
pub(crate) const FOG: u8 = 1;
/// They bear the same marks, or none.
pub(crate) const MARKS: u8 = 2;
/// They have the same habitat.
pub(crate) const LOOK: u8 = 4;

/// How many tiles aside each is looked up, with the one beyond that the
/// texture's filter blends in: 1.95 tiles (`veil_alive`), 1.05 and 1.7
/// (`ground_material`).
const REACH: [(u8, usize); 3] = [(FOG, 3), (MARKS, 2), (LOOK, 3)];

/// The fog map's texels: how much each tile is in view, and what is calm
/// about it.
pub(crate) struct Calm {
    side: usize,
    pub texels: Vec<[u8; 2]>,
    /// Scratch: 1 where a tile differs from the next east or south of it.
    edges: Vec<u8>,
    near: Vec<u8>,
}

impl Calm {
    /// Every tile in view, none marked.
    pub fn new(tiles: u32, look: &[[u8; 4]]) -> Calm {
        let side = tiles as usize;
        let mut calm = Calm {
            side,
            texels: vec![[255, FOG | MARKS | LOOK]; side * side],
            edges: Vec::new(),
            near: Vec::new(),
        };
        calm.set(LOOK, look);
        calm
    }

    /// How much each tile is in view, or `None` for all of it.
    pub fn set_fog(&mut self, seen: Option<&[u8]>) {
        for (i, texel) in self.texels.iter_mut().enumerate() {
            texel[0] = seen.map_or(255, |s| s[i]);
        }
        self.set(FOG, seen.unwrap_or_default());
    }

    /// The `values` of the map `of`, one a tile; none where it is the same
    /// all over.
    pub fn set<T: PartialEq>(&mut self, of: u8, values: &[T]) {
        let side = self.side;
        if values.len() != side * side {
            self.texels.iter_mut().for_each(|t| t[1] |= of);
            return;
        }
        let reach = (REACH.iter().find(|(k, _)| *k == of)).map_or(0, |(_, reach)| *reach);
        self.edges.clear();
        self.edges.resize(side * side, 0);
        for (y, row) in values.chunks_exact(side).enumerate() {
            let edges = &mut self.edges[y * side..][..side];
            for (e, pair) in edges.iter_mut().zip(row.windows(2)) {
                *e = u8::from(pair[0] != pair[1]);
            }
            if let Some(below) = values.get((y + 1) * side..(y + 2) * side) {
                for ((e, a), b) in edges.iter_mut().zip(row).zip(below) {
                    *e |= u8::from(a != b);
                }
            }
        }
        // Whether there is one within reach: along the rows, then down them.
        self.near.clear();
        self.near.resize(side * side, 0);
        for (row, near) in (self.edges.chunks_exact(side)).zip(self.near.chunks_exact_mut(side)) {
            for by in 0..=reach.min(side - 1) {
                let rest = side - by;
                (near[..rest].iter_mut().zip(&row[by..])).for_each(|(n, e)| *n |= e);
                (near[by..].iter_mut().zip(&row[..rest])).for_each(|(n, e)| *n |= e);
            }
        }
        for (y, texels) in self.texels.chunks_exact_mut(side).enumerate() {
            let edges = &mut self.edges[..side];
            edges.fill(0);
            for y in y.saturating_sub(reach)..=(y + reach).min(side - 1) {
                let row = &self.near[y * side..][..side];
                edges.iter_mut().zip(row).for_each(|(e, n)| *e |= n);
            }
            for (t, e) in texels.iter_mut().zip(edges) {
                t[1] = t[1] & !of | if *e == 0 { of } else { 0 };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_is_calm_when_all_in_reach_are_the_same() {
        const SIDE: usize = 17;
        let mut calm = Calm::new(SIDE as u32, &[]);
        let mut seen = vec![140u8; SIDE * SIDE];
        seen[8 * SIDE + 8] = 255;
        seen[3] = 0;
        calm.set_fog(Some(&seen));
        for (i, [value, bits]) in calm.texels.iter().enumerate() {
            let (x, y) = (i % SIDE, i / SIDE);
            assert_eq!(*value, seen[i]);
            assert_eq!(bits & (MARKS | LOOK), MARKS | LOOK);
            let near = |a: usize| a.saturating_sub(3)..=(a + 3).min(SIDE - 1);
            let all = near(y).all(|y| near(x).all(|x| seen[y * SIDE + x] == *value));
            // (Never where one differs; it may miss one just out of reach.)
            assert!(all || bits & FOG == 0, "{x}, {y}");
            let wide = |a: usize| a.saturating_sub(4)..=(a + 4).min(SIDE - 1);
            let all = wide(y).all(|y| wide(x).all(|x| seen[y * SIDE + x] == *value));
            assert!(!all || bits & FOG != 0, "{x}, {y}");
        }
        calm.set_fog(None);
        assert!(calm.texels.iter().all(|t| *t == [255, FOG | MARKS | LOOK]));
    }
}
