//! Buildings remembered after they are gone (docs/20-ambushes.md, "Buildings
//! as last seen"). In fog of war a party keeps an enemy building in mind once
//! it has seen it. When that building falls, is called off or is built over
//! where the party can't see it, the party isn't told: the building stays in
//! its memory until one of its side sees the spot again.
//!
//! A remembered building can be ordered against like a standing one: the
//! regiment marches there, and learns it is gone when it sees the place.
//! [`Structures::known`] and [`Structures::recall`] are how a party should be
//! shown buildings; [`Structures::iter`] is how things really are.

use alloc::vec::Vec;

use crate::PlayerId;
use crate::hash::StateHasher;
use crate::structures::{StructureHandle, StructureView, Structures};

/// The most buildings remembered after they are gone, all parties together.
/// Past it the oldest is forgotten.
pub(crate) const MOST: usize = 256;

/// The buildings that are gone and still remembered, oldest first. Each is as
/// it was when it went, whole, and its `seen` holds the parties that don't
/// know yet.
#[derive(Clone, Default)]
pub(crate) struct Remembered {
    list: Vec<StructureView>,
    /// How many at the end went since the parties last looked.
    fresh: usize,
}

impl Remembered {
    /// Room for them all, so that nothing is allocated in a tick.
    pub(crate) fn reserve(&mut self) {
        self.list = Vec::with_capacity(MOST);
    }

    fn find(&self, h: StructureHandle) -> Option<&StructureView> {
        self.list.iter().find(|v| v.handle == h)
    }

    fn add(&mut self, gone: StructureView) {
        if self.list.len() >= MOST {
            self.list.remove(0);
        }
        self.list.push(gone);
        self.fresh = (self.fresh + 1).min(self.list.len());
    }

    /// Whether anything is remembered at all.
    pub(crate) fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Every party looks again: `sees(view, fresh)` gives the parties that
    /// see where the building stood, `fresh` if it went since the last look.
    /// Those know now that it is gone.
    pub(crate) fn look(&mut self, mut sees: impl FnMut(&StructureView, bool) -> u8) {
        let old = self.list.len() - self.fresh;
        self.fresh = 0;
        let mut k = 0;
        self.list.retain_mut(|v| {
            v.seen &= !sees(v, k >= old);
            k += 1;
            v.seen != 0
        });
    }

    /// The parties in `mask` know now that building `h` is gone.
    fn forget(&mut self, h: StructureHandle, mask: u8) {
        if let Some(v) = self.list.iter_mut().find(|v| v.handle == h) {
            v.seen &= !mask;
        }
    }

    /// The sides in `out` are out of the match, which everyone is told.
    pub(crate) fn forget_sides(&mut self, out: u8) {
        self.list.retain(|v| out & (1 << v.owner) == 0);
        self.fresh = self.fresh.min(self.list.len());
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        // (Nothing while there are none, as in every match without fog.)
        if self.list.is_empty() {
            return;
        }
        h.u32(self.list.len() as u32);
        h.u32(self.fresh as u32);
        for v in &self.list {
            h.u32(v.handle.index);
            h.u16(v.handle.generation);
            h.u8(v.owner);
            h.u16(v.building);
            h.i32(v.tile.0);
            h.i32(v.tile.1);
            h.u8(v.turn);
            h.u8(v.built_percent);
            h.u8(v.seen);
        }
    }
}

impl Structures {
    /// The buildings `party` knows of, each once: those standing that it has
    /// seen (its own always), and those gone that it doesn't know are.
    pub fn known(&self, party: PlayerId) -> impl Iterator<Item = StructureView> + '_ {
        (self.iter().filter(move |v| v.seen_by(party))).chain(self.missed(party))
    }

    /// The buildings that are gone without `party` knowing.
    pub fn missed(&self, party: PlayerId) -> impl Iterator<Item = StructureView> + '_ {
        (self.remembered.list.iter().copied()).filter(move |v| v.seen_by(party))
    }

    /// Where building `h` stands, or stood if someone still remembers it. Ask
    /// only about one a party was told of already.
    pub fn place_of(&self, h: StructureHandle) -> Option<gc_fixed::FxVec2> {
        (self.get(h))
            .or_else(|| self.remembered.find(h).copied())
            .map(|v| v.centre())
    }

    /// Building `h` as `party` knows of it: standing, or gone without its
    /// knowing (see [`Structures::known`]).
    pub fn recall(&self, party: PlayerId, h: StructureHandle) -> Option<StructureView> {
        (self.get(h))
            .or_else(|| self.remembered.find(h).copied())
            .filter(|v| v.seen_by(party))
    }

    /// Building slot `i` is about to go: those who have seen it keep it in
    /// mind (see [`Remembered::look`], which leaves out who sees it go).
    pub(crate) fn keep_in_mind(&mut self, i: usize) {
        if !self.in_fog() {
            return;
        }
        let gone = self.view(i);
        // Its owner knows.
        let seen = gone.seen & !(1 << gone.owner);
        if seen != 0 {
            self.remembered.add(StructureView {
                seen,
                hp: gone.max_hp,
                upgrading: None,
                wear: crate::breaches::Wear::Sound,
                ..gone
            });
        }
    }

    /// Whether `party` remembers building `h`, which is gone.
    pub(crate) fn remembers(&self, party: PlayerId, h: StructureHandle) -> bool {
        self.remembered.find(h).is_some_and(|v| v.seen_by(party))
    }

    /// `party`'s regiment stands where building `h` was: its side knows now.
    pub(crate) fn found_gone(&mut self, party: PlayerId, h: StructureHandle) {
        let side = (0..crate::MAX_PARTIES as PlayerId)
            .filter(|&p| self.shares(party, p))
            .fold(0u8, |m, p| m | 1 << p);
        self.remembered.forget(h, side);
    }
}
