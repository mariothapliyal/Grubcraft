//! The buildings the viewer is shown (docs/20-ambushes.md, "Buildings as last
//! seen"). In fog of war an enemy's building that the viewer has seen stays
//! on the field, the minimap and under the mouse just as it was last seen:
//! its damage, how far built it is, whether its gate stands open. That it was
//! mended, or has fallen, shows once the viewer sees the spot again.
//!
//! Everything that draws, lists or picks buildings for the viewer goes by
//! this list, not by [`gc_sim::Structures::iter`], which is how things really
//! are. Presentation only: which buildings are gone without the viewer
//! knowing is the simulation's to say ([`gc_sim::Structures::missed`]).

use std::collections::HashMap;

use gc_sim::structures::{StructureHandle, StructureView};
use gc_sim::{PlayerId, World};
use glam::Vec2;

use crate::Running;
use crate::buildings::{Table, covers, shown_to};

/// The buildings the viewer is shown, as the viewer knows them.
#[derive(Clone, Default)]
pub struct Known {
    all: Vec<StructureView>,
    /// Where each stands in `all`.
    at: HashMap<StructureHandle, usize>,
    /// Those in sight, or whose news the viewer always has, are marked.
    live: Vec<bool>,
    /// How many of them still stand; the rest, at the end, are gone.
    standing: usize,
    /// Whom `all` is for, and whether everything is shown.
    of: Option<(PlayerId, bool)>,
}

impl Known {
    pub fn reset(&mut self) {
        *self = Known::default();
    }

    /// Look again, every frame: `side`'s buildings, its allies' and those
    /// `sees` finds a tile of in sight as they stand, the rest as they were.
    /// With `reveal` everything is shown as it stands.
    pub fn look(
        &mut self,
        world: &World,
        table: &Table,
        side: PlayerId,
        reveal: bool,
        sees: impl Fn((i32, i32)) -> bool,
    ) {
        let Some(structures) = world.structures() else {
            self.reset();
            return;
        };
        // What another side saw, or was shown whole, is not what this one
        // last saw.
        let last = if self.of == Some((side, reveal)) {
            std::mem::take(&mut self.all)
        } else {
            Vec::new()
        };
        let at = std::mem::take(&mut self.at);
        self.reset();
        self.of = Some((side, reveal));
        let before = |h| at.get(&h).and_then(|&k| last.get(k)).copied();
        let shown = shown_to(table, side, reveal);
        for s in structures.iter().filter(|s| shown(s)) {
            let live = reveal || world.stances().allied(side, s.owner) || {
                let (x, y) = s.tile;
                let (w, d) = (i32::from(s.width), i32::from(s.depth));
                (y..y + d).any(|y| (x..x + w).any(|x| sees((x, y))))
            };
            let view = if live { None } else { before(s.handle) };
            self.push(view.unwrap_or(s), live);
        }
        self.standing = self.all.len();
        if !reveal {
            for s in structures.missed(side) {
                self.push(before(s.handle).unwrap_or(s), false);
            }
        }
    }

    fn push(&mut self, s: StructureView, live: bool) {
        self.at.insert(s.handle, self.all.len());
        self.all.push(s);
        self.live.push(live);
    }

    /// Every building shown, each once.
    pub fn iter(&self) -> impl Iterator<Item = StructureView> + Clone + '_ {
        self.all.iter().copied()
    }

    /// Those shown as they stand now, not from memory.
    pub fn in_sight(&self) -> impl Iterator<Item = StructureView> + '_ {
        (self.iter().zip(&self.live)).filter_map(|(s, &live)| live.then_some(s))
    }

    /// Those that still stand.
    pub fn standing(&self) -> impl Iterator<Item = StructureView> + '_ {
        self.all[..self.standing].iter().copied()
    }

    /// Those that are gone without the viewer knowing.
    pub fn gone(&self) -> impl Iterator<Item = StructureView> + '_ {
        self.all[self.standing..].iter().copied()
    }

    /// Whether the footprint of one of those takes in some of `[x, y, w, d]`
    /// (tiles).
    pub fn gone_over(&self, [x, y, w, d]: [i32; 4]) -> bool {
        self.gone().any(|b| {
            let (bw, bd) = (i32::from(b.width), i32::from(b.depth));
            b.tile.0 < x + w && x < b.tile.0 + bw && b.tile.1 < y + d && y < b.tile.1 + bd
        })
    }

    /// Whether a building shown stands over `p`.
    pub fn covers(&self, p: Vec2) -> bool {
        self.all.iter().any(|b| covers(b, p))
    }

    /// Whether building `h` is shown as it stands now.
    pub fn is_live(&self, h: StructureHandle) -> bool {
        self.at.get(&h).is_some_and(|&k| self.live[k])
    }

    /// Building `h` as the viewer knows it, if it is shown.
    pub fn get(&self, h: StructureHandle) -> Option<StructureView> {
        self.at.get(&h).map(|&k| self.all[k])
    }
}

impl Running {
    /// Bring what the viewer knows of the buildings up to date, after the
    /// ticks of a frame.
    pub(crate) fn look_at_buildings(&mut self) {
        let fog = &self.fog;
        let gone_before: Vec<StructureHandle> = self.known.gone().map(|s| s.handle).collect();
        self.known.look(
            &self.world,
            &self.buildings,
            self.sandbox.side,
            self.reveal_all,
            |tile| fog.sees_tile(tile),
        );
        // Found out: nothing of it is left to draw.
        for h in gone_before {
            if self.known.get(h).is_none() {
                self.siege.forget(h);
            }
        }
    }

    /// The buildings drawn on the field: those the viewer is shown, and on
    /// a Siege's opening flight all of them (see [`Running::walls_revealed`]).
    pub(crate) fn field_buildings(&self) -> Vec<StructureView> {
        if self.reveal_all || !self.walls_revealed() {
            return self.known.iter().collect();
        }
        let shown = shown_to(&self.buildings, self.sandbox.side, true);
        (self.world.structures().into_iter())
            .flat_map(gc_sim::Structures::iter)
            .filter(shown)
            .collect()
    }

    /// Whether building `h` is gone and the viewer doesn't know.
    pub(crate) fn unaware_of(&self, h: StructureHandle) -> bool {
        (self.world.structures())
            .is_some_and(|all| all.get(h).is_none() && all.recall(self.sandbox.side, h).is_some())
    }
}
