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

use std::borrow::Cow;
use std::collections::HashMap;

use gc_sim::structures::{StructureHandle, StructureView};
use gc_sim::{PlayerId, World};
use glam::Vec2;

use crate::Running;
use crate::buildings::{Table, covers, shown_to};

/// How a moat's tile lies: what is in it, and whether a causeway covers it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moat {
    pub wet: bool,
    pub covered: bool,
    /// Full, and under ice.
    pub iced: bool,
}

/// Every dug tile of a moat as it lies now.
pub fn moats(world: &World) -> HashMap<(i32, i32), Moat> {
    let mut all: HashMap<_, _> = (world.channels())
        .map(|(tile, wet, covered)| {
            let iced = false;
            (tile, Moat { wet, covered, iced })
        })
        .collect();
    for tile in world.iced_channels() {
        let moat: &mut Moat = all.entry(tile).or_default();
        (moat.wet, moat.iced) = (true, true);
    }
    all
}

/// What the viewer knows of a building that its view does not say.
#[derive(Clone, Copy, Default)]
struct More {
    moat: Moat,
    /// It needs power and has none.
    dropped: bool,
    /// It was in sight at the look before, too.
    steady: bool,
}

/// The buildings the viewer is shown, as the viewer knows them.
#[derive(Clone, Default)]
pub struct Known {
    all: Vec<StructureView>,
    /// Which of them are in sight, or ones whose news the viewer always has.
    live: Vec<bool>,
    more: Vec<More>,
    /// How many of them still stand; the rest, at the end, are gone.
    standing: usize,
    /// By building slot, where the one that stands there is in `all`.
    slots: Vec<Option<u32>>,
    /// Whom `all` is for, and whether everything is shown.
    of: Option<(PlayerId, bool)>,
    /// The list before this one, kept for its room.
    last: Vec<StructureView>,
    was_live: Vec<bool>,
    last_more: Vec<More>,
    /// The tick they were last looked at on.
    tick: u32,
}

impl Known {
    pub fn reset(&mut self) {
        *self = Known::default();
    }

    /// Look again, every frame: `side`'s buildings, its allies' and those
    /// its side has in sight as they stand, the rest as they were. With
    /// `reveal` everything is shown as it stands.
    pub fn look(&mut self, world: &World, table: &Table, side: PlayerId, reveal: bool) {
        std::mem::swap(&mut self.all, &mut self.last);
        std::mem::swap(&mut self.live, &mut self.was_live);
        std::mem::swap(&mut self.more, &mut self.last_more);
        self.all.clear();
        self.live.clear();
        self.more.clear();
        let tick = world.tick_count();
        let ticks = tick.saturating_sub(self.tick);
        self.tick = tick;
        // What another side saw, or was shown whole, is not what this one
        // last saw.
        if self.of != Some((side, reveal)) {
            self.last.clear();
            self.of = Some((side, reveal));
        }
        let Some(structures) = world.structures() else {
            self.slots.clear();
            self.standing = 0;
            return;
        };
        let (last, slots, stood) = (&self.last, &self.slots, self.standing);
        let before = |h| place(last, slots, stood, h).map(|k| (last[k], self.last_more[k]));
        let moats = moats(world);
        // Each is looked for as often as the simulation looks, in turn.
        let due = |slot: u32| {
            let since = slot.wrapping_add(tick) % gc_sim::vision::SIGHT_EVERY;
            u64::from(since) < u64::from(ticks)
        };
        let shown = shown_to(table, side, reveal);
        for s in structures.iter().filter(shown) {
            let live = reveal
                || match place(last, slots, stood, s.handle) {
                    Some(k) if !due(s.handle.index) => self.was_live[k],
                    _ => world.sees_building(side, &s),
                };
            let was = place(last, slots, stood, s.handle);
            let now = || More {
                moat: moats.get(&s.tile).copied().unwrap_or_default(),
                dropped: world.powered(s.handle) == Some(false),
                steady: live && was.is_some_and(|k| self.was_live[k]),
            };
            let old = if live { None } else { before(s.handle) };
            let (view, more) = old.unwrap_or_else(|| (s, now()));
            self.all.push(view);
            self.live.push(live);
            self.more.push(More {
                steady: live && more.steady,
                ..more
            });
        }
        let standing = self.all.len();
        if !reveal {
            for s in structures.missed(side) {
                let (view, more) = before(s.handle).unwrap_or((s, More::default()));
                self.all.push(view);
                self.live.push(false);
                self.more.push(More {
                    steady: false,
                    ..more
                });
            }
        }
        self.standing = standing;
        self.slots.fill(None);
        for (k, s) in self.all[..standing].iter().enumerate() {
            let slot = s.handle.index as usize;
            if self.slots.len() <= slot {
                self.slots.resize(slot + 1, None);
            }
            self.slots[slot] = Some(k as u32);
        }
    }

    fn place(&self, h: StructureHandle) -> Option<usize> {
        place(&self.all, &self.slots, self.standing, h)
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

    /// Whether a building shown stands over `p`.
    pub fn covers(&self, p: Vec2) -> bool {
        self.all.iter().any(|b| covers(b, p))
    }

    /// Whether building `h` is shown as it stands now.
    pub fn is_live(&self, h: StructureHandle) -> bool {
        self.place(h).is_some_and(|k| self.live[k])
    }

    /// Whether building `h` is in sight and was at the look before, so that
    /// what changed about it changed before the viewer's eyes.
    pub fn is_steady(&self, h: StructureHandle) -> bool {
        self.place(h).is_some_and(|k| self.more[k].steady)
    }

    /// Whether building `h` stands without the power it needs, as far as the
    /// viewer knows.
    pub fn is_dropped(&self, h: StructureHandle) -> bool {
        self.place(h).is_some_and(|k| self.more[k].dropped)
    }

    /// How moat tile `h` lies, as far as the viewer knows.
    pub fn moat(&self, h: StructureHandle) -> Moat {
        self.place(h)
            .map_or_else(Moat::default, |k| self.more[k].moat)
    }

    /// Building `h` as the viewer knows it, if it is shown.
    pub fn get(&self, h: StructureHandle) -> Option<StructureView> {
        self.place(h).map(|k| self.all[k])
    }
}

/// Where building `h` is in `all`, whose first `standing` are found by their
/// slot and the few after them one by one.
fn place(
    all: &[StructureView],
    slots: &[Option<u32>],
    standing: usize,
    h: StructureHandle,
) -> Option<usize> {
    let slot = slots.get(h.index as usize).copied().flatten();
    slot.map(|k| k as usize)
        .filter(|&k| all.get(k).is_some_and(|s| s.handle == h))
        .or_else(|| {
            let gone = all.get(standing..)?;
            Some(standing + gone.iter().position(|s| s.handle == h)?)
        })
}

impl Running {
    /// Bring what the viewer knows of the buildings up to date, after the
    /// ticks of a frame.
    pub(crate) fn look_at_buildings(&mut self) {
        let gone_before: Vec<StructureHandle> = self.known.gone().map(|s| s.handle).collect();
        let side = self.sandbox.side;
        (self.known).look(&self.world, &self.buildings, side, self.reveal_all);
        // Found out: nothing of it is left to draw.
        for h in gone_before {
            if self.known.get(h).is_none() {
                self.siege.forget(h);
            }
        }
    }

    /// The buildings drawn on the field: those the viewer is shown, and on
    /// a Siege's opening flight all of them (see [`Running::walls_revealed`]).
    pub(crate) fn field_buildings(&self) -> Cow<'_, [StructureView]> {
        if self.reveal_all || !self.walls_revealed() {
            return Cow::Borrowed(&self.known.all);
        }
        let shown = shown_to(&self.buildings, self.sandbox.side, true);
        (self.world.structures().into_iter())
            .flat_map(gc_sim::Structures::iter)
            .filter(shown)
            .collect::<Vec<_>>()
            .into()
    }

    /// Whether building `h` is gone and the viewer doesn't know.
    pub(crate) fn unaware_of(&self, h: StructureHandle) -> bool {
        (self.world.structures()).is_some_and(|all| all.remembers(self.sandbox.side, h))
    }
}
