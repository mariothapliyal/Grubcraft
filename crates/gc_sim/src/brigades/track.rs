//! The way a brigade marches: its bends, and points along it.

use gc_fixed::{Fx, FxVec2};

use crate::brigades::{LOOK, MIN_LEAD, Phase, QUARTER, right_of};

/// Points kept of a brigade's track: the way ahead as far as it has been
/// searched, and the way behind as far back as its tail.
const TRACK: usize = 40;

/// How far behind where it was searched from a track begins, in tiles
/// (see [`Brigade::lead_in`]).
const LEAD_IN: Fx = Fx::from_int(30);

#[derive(Clone, Copy)]
pub(super) struct Brigade {
    /// 0: free.
    pub(super) number: u16,
    /// An attack-move.
    pub(super) hunt: bool,
    pub(super) phase: Phase,
    /// Members have joined or been sent somewhere else since it last
    /// looked.
    pub(super) changed: bool,
    /// Standing while a member fights (see [`super::HUNT_NEAR`]).
    pub(super) halted: bool,
    /// Ticks it has had one member only since the last joined.
    pub(super) alone: u8,
    /// The middle of where its members were sent when the track was
    /// searched for, and now.
    pub(super) goal: FxVec2,
    pub(super) centre: FxVec2,
    /// The way it faces as it arrives: places are told off along and
    /// across this.
    pub(super) ahead: FxVec2,
    /// Tiles a tick over the ground: the slowest its members go at the
    /// pace they were ordered (a column quicker, see `Regiments::carried`).
    pub(super) pace: Fx,
    /// How far along the track the anchor is, and how fast it went last
    /// tick.
    pub(super) arc: Fx,
    pub(super) speed: Fx,
    /// How far along the track its hindmost member is.
    pub(super) tail: Fx,
    pub(super) len: u8,
    /// The track stops short of the goal.
    pub(super) partial: bool,
    pub(super) track: [FxVec2; TRACK],
    /// How far along the track each point is.
    pub(super) cum: [Fx; TRACK],
}

impl Brigade {
    pub(super) const FREE: Brigade = Brigade {
        number: 0,
        hunt: false,
        phase: Phase::Gathering,
        changed: false,
        halted: false,
        alone: 0,
        goal: FxVec2::ZERO,
        centre: FxVec2::ZERO,
        ahead: FxVec2::ZERO,
        pace: Fx::ZERO,
        arc: Fx::ZERO,
        speed: Fx::ZERO,
        tail: Fx::ZERO,
        len: 0,
        partial: false,
        track: [FxVec2::ZERO; TRACK],
        cum: [Fx::ZERO; TRACK],
    };

    pub(super) fn total(&self) -> Fx {
        self.cum[self.len as usize - 1]
    }

    /// Whether the anchor has come to the end of the track.
    pub(super) fn arrived(&self) -> bool {
        // (A brigade waiting for its track to be searched again has none.)
        self.len >= 2 && !self.partial && self.arc >= self.total()
    }

    /// Where the way that was found begins (what is left of it): before
    /// that the track is only its lead-in.
    pub(super) fn start(&self) -> Fx {
        self.cum[0].max(Fx::ZERO)
    }

    /// Add `p` to the end of the track (not a point on top of the last);
    /// false when there is no room.
    pub(super) fn push(&mut self, p: FxVec2) -> bool {
        let n = self.len as usize;
        if n == 0 {
            self.track[0] = p;
            self.cum[0] = Fx::ZERO;
            self.len = 1;
            return true;
        }
        let d = (p - self.track[n - 1]).length();
        if d < QUARTER {
            return true;
        }
        if n == TRACK {
            return false;
        }
        self.track[n] = p;
        self.cum[n] = self.cum[n - 1] + d;
        self.len += 1;
        true
    }

    /// The leg of the track `arc` along it lies on (the first or the last
    /// past either end): the point it starts from.
    fn leg(&self, arc: Fx) -> usize {
        let n = self.len as usize;
        let mut k = 0;
        while k + 2 < n && self.cum[k + 1] <= arc {
            k += 1;
        }
        k
    }

    /// The point `arc` along the track and the way the track runs there;
    /// past either end, straight on.
    pub(super) fn at(&self, arc: Fx) -> (FxVec2, FxVec2) {
        let k = self.leg(arc);
        let len = self.cum[k + 1] - self.cum[k];
        let d = self.track[k + 1] - self.track[k];
        let dir = FxVec2::new(d.x / len, d.y / len);
        (self.track[k] + dir * (arc - self.cum[k]), dir)
    }

    /// The point `arc` along the track, and the way the track runs about
    /// there (over a few tiles, so a row wheels round a corner instead of
    /// snapping to the new way).
    pub(super) fn at_smooth(&self, arc: Fx) -> (FxVec2, FxVec2) {
        let (p, dir) = self.at(arc);
        let d = self.at(arc + MIN_LEAD).0 - self.at(arc - MIN_LEAD).0;
        let run = d.normalized();
        (p, if run == FxVec2::ZERO { dir } else { run })
    }

    /// The place `side` to the right of the track at `arc`.
    pub(super) fn lane(&self, arc: Fx, side: Fx) -> FxVec2 {
        let (p, dir) = self.at_smooth(arc);
        p + right_of(dir) * side
    }

    /// How far to the right of the track at `arc` the point `p` is.
    pub(super) fn across(&self, arc: Fx, p: FxVec2) -> Fx {
        let (at, dir) = self.at(arc);
        (p - at).dot(right_of(dir))
    }

    /// How far along the track the point of it nearest `p` is, looking
    /// only between `lo` and `hi` along it (a track that doubles back
    /// round a river has points near `p` that are a long way on).
    pub(super) fn project(&self, p: FxVec2, lo: Fx, hi: Fx) -> Fx {
        let n = self.len as usize;
        let mut best = (u64::MAX, lo.max(self.cum[0]));
        for k in 0..n - 1 {
            let (a0, a1) = (self.cum[k], self.cum[k + 1]);
            let len = a1 - a0;
            // Past either end the track runs straight on.
            let t_lo = if k == 0 {
                lo - a0
            } else {
                (lo - a0).max(Fx::ZERO)
            };
            let t_hi = if k + 2 == n {
                hi - a0
            } else {
                (hi - a0).min(len)
            };
            if t_lo > t_hi {
                continue;
            }
            let d = self.track[k + 1] - self.track[k];
            let dir = FxVec2::new(d.x / len, d.y / len);
            let t = (p - self.track[k]).dot(dir).clamp(t_lo, t_hi);
            let off = (p - (self.track[k] + dir * t)).length_sq_raw();
            if off < best.0 {
                best = (off, a0 + t);
            }
        }
        best.1
    }

    /// Face the way the track comes in to its end (over its last few
    /// tiles), or from as far as it has been searched toward the goal.
    pub(super) fn set_frame(&mut self) {
        let end = self.track[self.len as usize - 1];
        let d = if self.partial {
            self.centre - end
        } else {
            end - self.at((self.total() - LOOK).max(self.start())).0
        };
        let run = d.normalized();
        self.ahead = if run == FxVec2::ZERO {
            self.at(self.total()).1
        } else {
            run
        };
    }

    /// Begin the track [`LEAD_IN`] behind where it was searched from, in
    /// line with the way it sets out over its first few tiles: members
    /// standing behind that one are on the track too (how far along it
    /// they are is measured against the way the body is going, not the
    /// first step of the search, which may be a step aside to clear a
    /// bank).
    pub(super) fn lead_in(&mut self) {
        let n = self.len as usize;
        let start = self.track[0];
        let run = (self.at(self.cum[0] + LOOK).0 - start).normalized();
        if run == FxVec2::ZERO {
            return;
        }
        if n == TRACK {
            // No room: the far end is searched for again further on.
            self.len -= 1;
            self.partial = true;
        }
        let n = self.len as usize;
        self.track.copy_within(0..n, 1);
        self.cum.copy_within(0..n, 1);
        self.track[0] = start - run * LEAD_IN;
        self.cum[0] = self.cum[1] - LEAD_IN;
        self.len += 1;
    }

    /// Forget the track behind `arc`, keeping a point before it.
    pub(super) fn drop_behind(&mut self, arc: Fx) {
        let n = self.len as usize;
        let mut k = 0;
        while k + 2 < n && self.cum[k + 1] < arc {
            k += 1;
        }
        if k > 0 {
            self.track.copy_within(k..n, 0);
            self.cum.copy_within(k..n, 0);
            self.len -= k as u8;
        }
    }

    /// End the track at `arc` along it (between its ends).
    pub(super) fn cut(&mut self, arc: Fx) {
        let k = self.leg(arc);
        if arc - self.cum[k] < QUARTER {
            // At a point of the track (where it was cut before, the
            // anchor not having moved since): it ends at that point,
            // with no leg too short to run any way.
            self.len = k as u8 + 1;
            return;
        }
        let p = self.at(arc).0;
        self.track[k + 1] = p;
        self.cum[k + 1] = arc;
        self.len = k as u8 + 2;
    }
}
