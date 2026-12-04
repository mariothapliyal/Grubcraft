//! Neutral Shrines (docs/47-the-reach-lives.md, stage 4, "Neutral
//! Shrines"): the map's standing stones, held by whoever takes them.
//!
//! - **Taking one.** A side's standing (unbroken) regiments within
//!   [`CAPTURE_TILES`] of a Shrine, with no regiment of a side hostile to
//!   them as near, for [`CAPTURE_SECS`], take it. Regiments count, not
//!   soldiers: one is as good as ten, and a contested Shrine doesn't turn.
//!   The clock starts again when the takers leave or another side starts.
//! - **Holding one** gives its holder sight [`crate::hamlets::RUMOUR_TILES`]
//!   round it, their regiments within [`AURA_TILES`] out of a fight regain
//!   morale [`AURA_MORALE`] a second faster, and a Clans holder earns Honor
//!   from it as from an Ancestor Shrine. A Shrine is held until another
//!   side takes it.
//!
//! Decided once a second; everything is reserved when the match starts and
//! hashed.

use alloc::vec::Vec;
use gc_fixed::FxVec2;

use crate::events::Event;
use crate::generals::near;
use crate::{MAX_PARTIES, PlayerId, StateHasher, TICKS_PER_SECOND};

/// The most Shrines a match keeps.
pub const MAX_SHRINES: usize = 8;
/// Regiments this near a Shrine take or contest it, tiles.
pub const CAPTURE_TILES: i32 = 5;
/// How long a side must stand at a Shrine to take it, seconds.
pub const CAPTURE_SECS: u8 = 20;
/// A holder's regiments this near their Shrine take heart from it, tiles.
pub const AURA_TILES: i32 = 12;
/// What they regain on top each second out of a fight: half the usual
/// recovery, in the morale scale's tenths.
pub const AURA_MORALE: i16 = 15;

/// The parties with a fit regiment within [`CAPTURE_TILES`] of `at` that
/// `counts` (the regiment's slot and owner), as a mask.
pub(crate) fn presence(
    regs: &crate::regiments::Regiments,
    at: FxVec2,
    counts: impl Fn(usize, PlayerId) -> bool,
) -> u8 {
    let mut present = 0u8;
    for i in 0..regs.alive.len() {
        let p = regs.owner[i];
        if regs.fit(i) && near(regs.position[i], at, CAPTURE_TILES) && counts(i, p) {
            present |= crate::events::owner_bit(p);
        }
    }
    present
}

/// A capture point's second, a Shrine's or a Siege holding's: the one side
/// there (no side hostile to it there too) takes it in [`CAPTURE_SECS`],
/// unless it or a friend holds it already; contested, the taking waits;
/// left, it stops. Who took it, and from whom, when it is taken.
pub(crate) fn capture(
    holder: &mut Option<PlayerId>,
    taking: &mut Option<(PlayerId, u8)>,
    present: u8,
    stances: &crate::stances::Stances,
) -> Option<(PlayerId, Option<PlayerId>)> {
    let taker = crate::verdict::one_side(present, stances);
    let held_by_them = |p: PlayerId| holder.is_some_and(|h| !stances.hostile(h, p));
    match taker {
        Some(p) if !held_by_them(p) => {
            let secs = match *taking {
                Some((q, secs)) if q == p => secs + 1,
                _ => 1,
            };
            if secs >= CAPTURE_SECS {
                let from = holder.replace(p);
                *taking = None;
                return Some((p, from));
            }
            *taking = Some((p, secs));
        }
        // Contested, it waits.
        None if present != 0 => {}
        _ => *taking = None,
    }
    None
}

/// A Shrine in play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shrine {
    pub at: FxVec2,
    /// Who holds it.
    pub holder: Option<PlayerId>,
    /// Who is taking it, and for how many seconds so far.
    pub taking: Option<(PlayerId, u8)>,
}

/// The match's Shrines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shrines {
    pub(crate) list: Vec<Shrine>,
}

impl Shrines {
    pub(crate) fn lay_out(at: &[FxVec2]) -> Shrines {
        Shrines {
            list: (at.iter().take(MAX_SHRINES))
                .map(|&at| Shrine {
                    at,
                    holder: None,
                    taking: None,
                })
                .collect(),
        }
    }

    /// How many Shrines each player holds.
    pub(crate) fn held(&self) -> [u32; MAX_PARTIES] {
        let mut held = [0; MAX_PARTIES];
        for s in &self.list {
            if let Some(n) = s.holder.and_then(|p| held.get_mut(usize::from(p))) {
                *n += 1;
            }
        }
        held
    }

    /// The held Shrines as watch posts: (holder, where).
    pub(crate) fn watches(&self) -> impl Iterator<Item = (PlayerId, FxVec2)> + '_ {
        (self.list.iter()).filter_map(|s| Some((s.holder?, s.at)))
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        if self.list.is_empty() {
            return;
        }
        h.u32(self.list.len() as u32);
        for s in &self.list {
            h.u8(s.holder.unwrap_or(u8::MAX));
            let (p, secs) = s.taking.unwrap_or((u8::MAX, 0));
            h.u8(p);
            h.u8(secs);
        }
    }
}

impl crate::World {
    /// The match's Shrines.
    pub fn shrines(&self) -> &[Shrine] {
        &self.shrines.list
    }

    /// A second goes by at the Shrines (see the module docs).
    pub(crate) fn tend_shrines(&mut self) {
        if self.shrines.list.is_empty() || !self.tick.is_multiple_of(TICKS_PER_SECOND) {
            return;
        }
        for k in 0..self.shrines.list.len() {
            self.tend_shrine(k);
        }
        self.shrine_auras();
    }

    /// Shrine `k`'s second.
    fn tend_shrine(&mut self, k: usize) {
        let stances = &self.stances;
        let shrine = &mut self.shrines.list[k];
        let present = presence(&self.regiments, shrine.at, |_, p| {
            !stances.is_world(p) && usize::from(p) < MAX_PARTIES
        });
        let taken = capture(&mut shrine.holder, &mut shrine.taking, present, stances);
        if let Some((by, from)) = taken {
            (self.events).hamlet(Event::ShrineTaken {
                shrine: k as u8,
                by,
                from,
            });
        }
    }

    /// The holders' regiments near their Shrines, out of a fight, take
    /// heart.
    fn shrine_auras(&mut self) {
        if self.shrines.list.iter().all(|s| s.holder.is_none()) {
            return;
        }
        for i in 0..self.regiments.alive.len() {
            let regs = &self.regiments;
            if !regs.fit(i) || regs.engaged[i].is_some() || regs.bled[i] > 0 {
                continue;
            }
            let (owner, at) = (regs.owner[i], regs.position[i]);
            let heartened = (self.shrines.list.iter())
                .any(|s| s.holder == Some(owner) && near(s.at, at, AURA_TILES));
            if heartened {
                crate::morale::lift(&mut self.regiments, i, AURA_MORALE);
            }
        }
    }
}
