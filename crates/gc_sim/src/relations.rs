//! The relations ledger (docs/18-ai.md, "Relations"; docs/47, stage 2;
//! engine hook 7, first half): what each hamlet thinks of each player.
//!
//! - **Memories.** What a player did to a hamlet is remembered as one
//!   memory per kind of deed per pair, in a fixed pool of
//!   [`MAX_MEMORIES`]. Repeats add to it up to the kind's cap; each fades
//!   by half over the kind's half-life ([`rule`]), and one faded to almost
//!   nothing is forgotten. With the pool full, the faintest is forgotten
//!   to make room.
//! - **Liking and trust** are a starting value plus every memory, so the
//!   parley panel can always say why.
//! - **Stance** follows liking, with a gap of [`GAP`] so it doesn't flicker:
//!   Friendly from +30, Neutral from 0, Wary below 0, Hostile from -30. A
//!   hamlet stays Hostile to a player its garrison is fighting.
//! - **Kin.** Every hamlet is kin to every other: an attack on one makes the
//!   rest Wary of the attacker for about ten minutes.
//!
//! The table of deeds is a rules table here (like `items` and
//! `abilities`): it is part of the rules, so a change to it is a rules
//! change, not a data change. Players' stances to each other stay the
//! lobby's teams. Stances are worked out once a second, at one point in
//! the tick, and set the hamlets' bands' foes (see
//! [`crate::stances::Stances::fights`]). Everything is reserved when the
//! match starts and hashed.

use alloc::vec::Vec;

use crate::{MAX_PARTIES, PlayerId, StateHasher};

/// The most memories a match holds.
pub const MAX_MEMORIES: usize = 512;
/// What every hamlet starts out thinking of every player.
pub const START_LIKING: i32 = 10;
pub const START_TRUST: i32 = 50;
/// How far past a stance's line liking must go before the stance changes.
pub const GAP: i32 = 5;
/// Memories are kept in 256ths of a point.
const ONE: i32 = 256;

/// A kind of deed a player did to a hamlet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Deed {
    /// Traded at its market.
    Traded,
    /// Gave it a gift (scaled by the gift's size, see [`Ledger::gift`]).
    Gift,
    /// Cleared a creep camp near it.
    Creeps,
    /// Word from a kin hamlet that creeps near it were cleared.
    KinCreeps,
    /// Attacked its garrison.
    Attacked,
    /// Word from a kin hamlet that it was attacked.
    KinAttacked,
    /// Sacked it.
    Raided,
    /// Rescued a Grubfolk caravan beset by creeps (word reaches every
    /// hamlet, see [`crate::sites`]).
    Rescued,
    /// Robbed a Grubfolk caravan.
    Robbed,
    /// Paid a mercenary company's upkeep on time (see [`crate::companies`]).
    PaidUpkeep,
    /// Paid a company's upkeep a minute late.
    PaidLate,
    /// Left a company unpaid twice over, so it walked.
    BrokeContract,
    /// Word from a kin company that the player broke a contract.
    KinBroke,
    /// Did what it asked (see [`crate::pleas`]).
    Answered,
    /// Word from a kin hamlet of an answer.
    KinAnswered,
}

impl Deed {
    pub const ALL: [Deed; 15] = [
        Deed::Traded,
        Deed::Gift,
        Deed::Creeps,
        Deed::KinCreeps,
        Deed::Attacked,
        Deed::KinAttacked,
        Deed::Raided,
        Deed::Rescued,
        Deed::Robbed,
        Deed::PaidUpkeep,
        Deed::PaidLate,
        Deed::BrokeContract,
        Deed::KinBroke,
        Deed::Answered,
        Deed::KinAnswered,
    ];
}

/// What one deed does: to liking and trust each time, the most its memory
/// can hold of each (as far from zero), and its half-life in seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    pub liking: i32,
    pub trust: i32,
    pub liking_cap: i32,
    pub trust_cap: i32,
    pub half_secs: u32,
}

/// The table of deeds (docs/18's first-pass values).
pub const fn rule(deed: Deed) -> Rule {
    const fn r(liking: i32, trust: i32, liking_cap: i32, trust_cap: i32, half_secs: u32) -> Rule {
        Rule {
            liking,
            trust,
            liking_cap,
            trust_cap,
            half_secs,
        }
    }
    match deed {
        Deed::Traded => r(2, 1, 30, 15, 300),
        // Per 20 Grub given.
        Deed::Gift => r(1, 0, 25, 0, 180),
        Deed::Creeps => r(5, 0, 15, 0, 300),
        Deed::KinCreeps => r(2, 0, 6, 0, 300),
        Deed::Attacked => r(-50, -10, 100, 30, 600),
        Deed::KinAttacked => r(-25, 0, 25, 0, 240),
        Deed::Raided => r(-80, -40, 100, 60, 1800),
        Deed::Rescued => r(15, 5, 30, 15, 600),
        Deed::Robbed => r(-20, -10, 40, 30, 900),
        // A company's: a cheat leaves the cheated one Hostile and its kin
        // dearer (but still for hire) for a long while.
        Deed::PaidUpkeep => r(1, 3, 15, 30, 600),
        Deed::PaidLate => r(-5, -10, 20, 30, 600),
        Deed::BrokeContract => r(-60, -40, 100, 60, 1800),
        Deed::KinBroke => r(-12, -15, 24, 30, 1800),
        Deed::Answered => r(12, 8, 30, 25, 600),
        Deed::KinAnswered => r(3, 0, 9, 0, 300),
    }
}

/// What a hamlet's units do about a player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Stance {
    /// Its garrison fights the player's regiments; no trade.
    Hostile,
    /// Trades dearer.
    Wary,
    #[default]
    Neutral,
    /// Trades cheaper.
    Friendly,
}

impl Stance {
    /// The stance liking `liking` gives with none before it.
    fn fresh(liking: i32) -> Stance {
        match liking {
            l if l >= FRIENDLY_FROM => Stance::Friendly,
            l if l >= 0 => Stance::Neutral,
            l if l > -30 => Stance::Wary,
            _ => Stance::Hostile,
        }
    }

    /// The stance liking `liking` gives, coming from stance `was`.
    pub fn from_liking(liking: i32, was: Stance) -> Stance {
        let fresh = Stance::fresh(liking);
        if fresh == was {
            return was;
        }
        // The line `was` must be crossed by the gap: the one above it on
        // the way up, below it on the way down.
        let lines = [-30, 0, FRIENDLY_FROM];
        let past = if fresh > was {
            liking >= lines[was as usize] + GAP
        } else {
            liking < lines[was as usize - 1] - GAP
        };
        if past { fresh } else { was }
    }
}

/// The liking a hamlet turns Friendly at (and [`GAP`] past it coming up).
pub const FRIENDLY_FROM: i32 = 30;

/// A liking from its memories' sum (in 256ths), -100 to 100, that began
/// `warmth` above [`START_LIKING`].
fn liking_of(warmth: i32, sum: i32) -> i32 {
    (START_LIKING + warmth + sum / ONE).clamp(-100, 100)
}

/// Each deed's fading a second, in 65536ths: half over its half-life,
/// times 1 - ln 2 / half a second (ln 2 = 45426 / 65536).
const KEEP: [i64; Deed::ALL.len()] = {
    let mut keep = [0; Deed::ALL.len()];
    let mut k = 0;
    while k < Deed::ALL.len() {
        let half = rule(Deed::ALL[k]).half_secs;
        let half = if half == 0 { 1 } else { half };
        keep[k] = 65536 - (45426 / half) as i64;
        k += 1;
    }
    keep
};

/// One memory: hamlet `of` remembers `deed` by player `about`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Memory {
    of: u8,
    about: PlayerId,
    deed: Deed,
    /// In 256ths of a point.
    liking: i32,
    trust: i32,
}

impl Memory {
    fn wrong(&self) -> bool {
        self.liking < 0
    }
}

/// What a hamlet thinks of a player, for the screen and the computer
/// players.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opinion {
    pub stance: Stance,
    pub liking: i32,
    pub trust: i32,
    /// The two memories that weigh most, heaviest first.
    pub reasons: [Option<(Deed, i32)>; 2],
}

/// The ledger: every hamlet's memories of and stance to every player.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ledger {
    memories: Vec<Memory>,
    /// Stance of hamlet `h` to player `p`, at `h * MAX_PARTIES + p`.
    stances: Vec<Stance>,
    hamlets: usize,
    /// How far above [`START_LIKING`] every hamlet starts out (0 but for
    /// an Omen, see [`crate::omens`]). It is gone while the hamlet
    /// remembers a wrong, so an attack makes an old friend an enemy too.
    warmth: i32,
}

impl Ledger {
    /// A ledger for `hamlets` hamlets that start out liking every player
    /// `start` ([`START_LIKING`] but for an Omen), everything reserved.
    pub(crate) fn new(hamlets: usize, start: i32) -> Ledger {
        let start = start.clamp(-100, 100);
        let stance = Stance::fresh(start);
        Ledger {
            memories: Vec::with_capacity(MAX_MEMORIES),
            stances: alloc::vec![stance; hamlets * MAX_PARTIES],
            hamlets,
            warmth: start - START_LIKING,
        }
    }

    pub fn hamlets(&self) -> usize {
        self.hamlets
    }

    /// Hamlet `h`'s stance to player `p`.
    pub fn stance(&self, h: usize, p: PlayerId) -> Stance {
        (self.stances.get(h * MAX_PARTIES + usize::from(p)))
            .copied()
            .unwrap_or(Stance::Neutral)
    }

    /// Hamlet `h`'s liking of player `p`, -100 to 100.
    pub fn liking(&self, h: usize, p: PlayerId) -> i32 {
        let wronged = self.of(h, p).any(Memory::wrong);
        let warmth = if wronged { 0 } else { self.warmth };
        liking_of(warmth, self.of(h, p).map(|m| m.liking).sum())
    }

    /// Hamlet `h`'s trust in player `p`, 0 to 100.
    pub fn trust(&self, h: usize, p: PlayerId) -> i32 {
        let sum: i32 = self.of(h, p).map(|m| m.trust).sum();
        (START_TRUST + sum / ONE).clamp(0, 100)
    }

    /// What hamlet `h` thinks of player `p`, and why.
    pub fn opinion(&self, h: usize, p: PlayerId) -> Opinion {
        let mut reasons: [Option<(Deed, i32)>; 2] = [None; 2];
        for m in self.of(h, p) {
            let r = (m.deed, m.liking / ONE);
            if r.1 == 0 {
                continue;
            }
            let weight = |x: Option<(Deed, i32)>| x.map_or(0, |(_, l)| l.abs());
            if r.1.abs() > weight(reasons[0]) {
                reasons = [Some(r), reasons[0]];
            } else if r.1.abs() > weight(reasons[1]) {
                reasons[1] = Some(r);
            }
        }
        Opinion {
            stance: self.stance(h, p),
            liking: self.liking(h, p),
            trust: self.trust(h, p),
            reasons,
        }
    }

    fn of(&self, h: usize, p: PlayerId) -> impl Iterator<Item = &Memory> {
        (self.memories.iter()).filter(move |m| usize::from(m.of) == h && m.about == p)
    }

    /// Whether hamlet `h` still remembers `deed` by player `p`.
    pub fn remembers(&self, h: usize, p: PlayerId, deed: Deed) -> bool {
        self.of(h, p).any(|m| m.deed == deed)
    }

    /// Hamlet `h` remembers `deed` by player `p`, `times` over (a gift of
    /// 60 Grub is three times one of 20).
    pub(crate) fn remember(&mut self, h: usize, p: PlayerId, deed: Deed, times: i32) {
        if h >= self.hamlets || usize::from(p) >= MAX_PARTIES || times == 0 {
            return;
        }
        let r = rule(deed);
        let add =
            |v: i32, step: i32, cap: i32| (v + step * times * ONE).clamp(-cap * ONE, cap * ONE);
        let found = (self.memories.iter_mut())
            .find(|m| usize::from(m.of) == h && m.about == p && m.deed == deed);
        if let Some(m) = found {
            m.liking = add(m.liking, r.liking, r.liking_cap);
            m.trust = add(m.trust, r.trust, r.trust_cap);
            return;
        }
        if self.memories.len() == MAX_MEMORIES {
            // Forget the faintest, the oldest among equals.
            let faintest = (self.memories.iter().enumerate())
                .min_by_key(|(k, m)| (m.liking.abs() + m.trust.abs(), *k))
                .map(|(k, _)| k);
            if let Some(k) = faintest {
                self.memories.remove(k);
            }
        }
        self.memories.push(Memory {
            of: h as u8,
            about: p,
            deed,
            liking: add(0, r.liking, r.liking_cap),
            trust: add(0, r.trust, r.trust_cap),
        });
    }

    /// Hamlet `h` was wronged by `p` with `deed`; every other hamlet hears
    /// of it as `kin`.
    pub(crate) fn remember_with_kin(&mut self, h: usize, p: PlayerId, deed: Deed, kin: Deed) {
        self.remember(h, p, deed, 1);
        for k in (0..self.hamlets).filter(|&k| k != h) {
            self.remember(k, p, kin, 1);
        }
    }

    /// Every hamlet remembers `p`'s `deed`.
    pub(crate) fn remember_all(&mut self, p: PlayerId, deed: Deed) {
        for k in 0..self.hamlets {
            self.remember(k, p, deed, 1);
        }
    }

    /// A second goes by: every memory fades, and one faded to under half a
    /// point of each is forgotten.
    pub(crate) fn fade(&mut self) {
        for m in &mut self.memories {
            let keep = KEEP[m.deed as usize];
            let fade = |v: i32| (i64::from(v) * keep / 65536) as i32;
            m.liking = fade(m.liking);
            m.trust = fade(m.trust);
        }
        self.memories
            .retain(|m| m.liking.abs() >= ONE / 2 || m.trust.abs() >= ONE / 2);
    }

    /// Work out every stance afresh from liking; `holds(h, p)` keeps hamlet
    /// `h` Hostile to `p` while it is fighting `p`. Calls `set(h, p, stance)`
    /// for each that changed.
    pub(crate) fn settle(
        &mut self,
        players: u8,
        holds: impl Fn(usize, PlayerId) -> bool,
        mut set: impl FnMut(usize, PlayerId, Stance),
    ) {
        // Every (hamlet, player)'s liking summed in one pass over the
        // memories, on the stack.
        let mut sums = [(0i32, false); crate::hamlets::MAX_HAMLETS * MAX_PARTIES];
        for m in &self.memories {
            if let Some(s) = sums.get_mut(usize::from(m.of) * MAX_PARTIES + usize::from(m.about)) {
                s.0 += m.liking;
                s.1 |= m.wrong();
            }
        }
        for h in 0..self.hamlets {
            for p in (0..MAX_PARTIES as PlayerId).filter(|p| players >> p & 1 == 1) {
                let was = self.stance(h, p);
                let (sum, wronged) = sums
                    .get(h * MAX_PARTIES + usize::from(p))
                    .copied()
                    .unwrap_or_default();
                let warmth = if wronged { 0 } else { self.warmth };
                let mut now = Stance::from_liking(liking_of(warmth, sum), was);
                if was == Stance::Hostile && now != Stance::Hostile && holds(h, p) {
                    now = Stance::Hostile;
                }
                if now != was {
                    self.stances[h * MAX_PARTIES + usize::from(p)] = now;
                    set(h, p, now);
                }
            }
        }
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        h.u32(self.memories.len() as u32);
        for m in &self.memories {
            h.u8(m.of);
            h.u8(m.about);
            h.u8(m.deed as u8);
            h.i32(m.liking);
            h.i32(m.trust);
        }
        for &s in &self.stances {
            h.u8(s as u8);
        }
        // A match with no Omen hashes as it did before there were any.
        if self.warmth != 0 {
            h.i32(self.warmth);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An Omen's hamlets start out Friendly and stay so: with nothing to
    /// remember, no deed fades.
    #[test]
    fn a_ledger_of_old_friends_stays_friendly() {
        let mut l = Ledger::new(2, 35);
        assert_eq!((l.liking(1, 0), l.stance(1, 0)), (35, Stance::Friendly));
        for _ in 0..3600 {
            l.fade();
            l.settle(0b11, |_, _| false, |h, p, s| panic!("{h} {p} {s:?}"));
        }
        l.remember_with_kin(0, 1, Deed::Attacked, Deed::KinAttacked);
        l.settle(0b11, |_, _| false, |_, _, _| {});
        // As without the Omen: the friendship is over.
        assert_eq!((l.stance(0, 1), l.liking(0, 1)), (Stance::Hostile, -40));
        assert_eq!((l.stance(1, 1), l.liking(1, 1)), (Stance::Wary, -15));
        assert_eq!(l.stance(0, 0), Stance::Friendly);
    }

    #[test]
    fn stances_change_only_past_the_gap() {
        assert_eq!(Stance::from_liking(10, Stance::Neutral), Stance::Neutral);
        assert_eq!(Stance::from_liking(32, Stance::Neutral), Stance::Neutral);
        assert_eq!(Stance::from_liking(35, Stance::Neutral), Stance::Friendly);
        assert_eq!(Stance::from_liking(28, Stance::Friendly), Stance::Friendly);
        assert_eq!(Stance::from_liking(24, Stance::Friendly), Stance::Neutral);
        assert_eq!(Stance::from_liking(-3, Stance::Neutral), Stance::Neutral);
        assert_eq!(Stance::from_liking(-6, Stance::Neutral), Stance::Wary);
        assert_eq!(Stance::from_liking(-40, Stance::Neutral), Stance::Hostile);
        assert_eq!(Stance::from_liking(-28, Stance::Hostile), Stance::Hostile);
        assert_eq!(Stance::from_liking(-24, Stance::Hostile), Stance::Wary);
        assert_eq!(Stance::from_liking(40, Stance::Hostile), Stance::Friendly);
    }

    #[test]
    fn an_attack_makes_the_hamlet_hostile_and_its_kin_wary_for_about_ten_minutes() {
        let mut l = Ledger::new(3, START_LIKING);
        l.remember_with_kin(0, 1, Deed::Attacked, Deed::KinAttacked);
        let mut changed = Vec::new();
        l.settle(0b11, |_, _| false, |h, p, s| changed.push((h, p, s)));
        assert!(changed.contains(&(0, 1, Stance::Hostile)));
        assert!(changed.contains(&(1, 1, Stance::Wary)));
        assert_eq!(l.stance(2, 0), Stance::Neutral, "other players untouched");
        let wary_for = (1..3600)
            .find(|_| {
                l.fade();
                l.settle(0b11, |_, _| false, |_, _, _| {});
                l.stance(1, 1) != Stance::Wary
            })
            .unwrap();
        assert!((420..900).contains(&wary_for), "kin wary for {wary_for} s");
        assert_ne!(l.stance(0, 1), Stance::Friendly);
    }

    #[test]
    fn trade_memories_add_up_to_a_cap_and_fade() {
        let mut l = Ledger::new(1, START_LIKING);
        for _ in 0..40 {
            l.remember(0, 0, Deed::Traded, 1);
        }
        assert_eq!(l.liking(0, 0), START_LIKING + 30);
        l.settle(1, |_, _| false, |_, _, _| {});
        assert_eq!(l.stance(0, 0), Stance::Friendly);
        for _ in 0..300 {
            l.fade();
        }
        let half = l.liking(0, 0) - START_LIKING;
        assert!((14..=16).contains(&half), "{half} after one half-life");
        let o = l.opinion(0, 0);
        assert_eq!(o.reasons[0].map(|r| r.0), Some(Deed::Traded));
    }

    #[test]
    fn a_hamlet_fighting_a_player_stays_hostile() {
        let mut l = Ledger::new(1, START_LIKING);
        l.remember(0, 0, Deed::Attacked, 1);
        l.settle(1, |_, _| false, |_, _, _| {});
        for _ in 0..3000 {
            l.fade();
        }
        l.settle(1, |_, _| true, |_, _, _| {});
        assert_eq!(l.stance(0, 0), Stance::Hostile);
        l.settle(1, |_, _| false, |_, _, _| {});
        assert_ne!(l.stance(0, 0), Stance::Hostile);
    }

    #[test]
    fn the_faintest_memory_is_forgotten_when_the_pool_is_full() {
        let mut l = Ledger::new(16, START_LIKING);
        for h in 0..16 {
            for p in 0..6 {
                for d in Deed::ALL {
                    l.remember(h, p, d, 1);
                }
            }
        }
        assert_eq!(l.memories.len(), MAX_MEMORIES);
        assert_eq!(l.memories.capacity(), MAX_MEMORIES);
    }
}
