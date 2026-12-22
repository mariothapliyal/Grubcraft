//! Drawing off from a fight that is lost (docs/18-ai.md, "Marshal").
//!
//! A beaten army goes home while there is an army to take home: those in
//! melee back out of it in good order, the rest march at their own pace,
//! and nobody turns to fight till they are back at the rally point, where
//! new regiments and the works of home stand with them. It is the
//! [`super::marshal`]'s to call off an attack; this says when a fight is
//! lost and who is ordered what on the way.

use gc_sim::TICKS_PER_SECOND;
use glam::Vec2;

use super::Sense;
use super::spymaster::{self, Sighted};
use crate::orders::{Act, Want};
use crate::perception::Seen;

/// Odds of the fight it is in (from the estimator, -1 to +1) at which a
/// commander gives it up, and how much sooner a fully cautious one does.
const LOST: f32 = -0.6;
const LOST_CAUTION: f32 = 0.25;
/// The odds stay that bad this long before it does: one volley or a flank
/// for a moment is no defeat.
const SURE_TICKS: u32 = 4 * TICKS_PER_SECOND;
/// Those this near the rally point, in tiles, are home.
const HOME: f32 = 20.0;
/// Longest an army is on its way home before those left go back to being
/// ordered like the rest.
const LONGEST: u32 = 150 * TICKS_PER_SECOND;
/// Above every routine march: getting out can't wait on attention.
const URGENT: u8 = 4;
/// The orders to back out of melee, and those to march home, given as one
/// each (see [`Want::group`]; below the attack groups' numbers nothing
/// else uses these).
const BACK_OUT: u32 = 0x2000_0000;
const GO_HOME: u32 = 0x2000_0001;

/// How an army's fight is going, and since when it has been going home.
#[derive(Clone, Copy, Debug, Default)]
pub struct Withdrawal {
    losing_since: Option<u32>,
    since: u32,
}

impl Withdrawal {
    /// Whether the fight at `at` between `ours` and `theirs` (and the enemy
    /// towers among `seen` that reach it) is lost, and has been for a
    /// while.
    pub fn lost<'a>(
        &mut self,
        s: &Sense,
        ours: impl IntoIterator<Item = &'a Seen>,
        theirs: impl IntoIterator<Item = &'a Seen>,
        at: Vec2,
        seen: &[Sighted],
    ) -> bool {
        let margin = spymaster::odds_at(s, ours, theirs, at, seen);
        if margin > LOST + LOST_CAUTION * s.caution {
            self.losing_since = None;
            return false;
        }
        s.now >= *self.losing_since.get_or_insert(s.now) + SURE_TICKS
    }

    /// Not in a fight it could be losing.
    pub fn at_ease(&mut self) {
        self.losing_since = None;
    }

    /// The army turns for home.
    pub fn start(&mut self, now: u32) {
        *self = Withdrawal {
            losing_since: None,
            since: now,
        };
    }

    /// Whether it has been on its way home too long.
    pub fn over(&self, now: u32) -> bool {
        now >= self.since + LONGEST
    }
}

/// Whether `r` is back at `rally`.
pub fn home(r: &Seen, rally: Vec2) -> bool {
    r.pos.distance(rally) <= HOME
}

/// The orders that take `going` home to `rally`.
pub fn steer(s: &Sense, going: &[&Seen], rally: Vec2, wants: &mut Vec<Want>) {
    for r in going {
        // Backing out of its fight: left to it, still facing the enemy.
        if r.falling_back {
            continue;
        }
        wants.push(if r.engaged {
            Want {
                regiment: r.handle,
                act: Act::FallBack,
                priority: URGENT,
                group: BACK_OUT,
            }
        } else {
            s.walk(r.handle, rally, URGENT, GO_HOME)
        });
    }
}
