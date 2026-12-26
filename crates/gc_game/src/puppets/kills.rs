//! Kill moves and duels: who strikes whom, how, and how the other takes it.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

use gc_sim::combat::CHARGE_TICKS;
use gc_sim::{Challenge, TICKS_PER_SECOND};
use glam::Vec2;

use crate::puppets::fallen::Hit;
use crate::puppets::men::{Block, Dent, Head, Move};
use crate::puppets::{
    BLOW_AT, DUEL_GAP, FALL_GLANCE_SECONDS, FINISH_GAP, NONE, PAIR_BUCKET_BITS, Puppets, SLOTS,
    STAGGER_SECONDS, SWING_SECONDS, TOLD_KEEP, mix, roll,
};

pub(super) const FALL_GLANCE_REACH: f32 = 2.5;

const FALL_GLANCE_IN: f32 = 0.15;

const FALL_GLANCE_OUT: f32 = 0.5;

pub(super) const FALL_GLANCE_DOWN: f32 = 0.2;

/// How far a blow taken snaps a man's head back (radians, by what it did
/// to him), how much of that it turns aside, and when through the move it
/// is furthest.
pub(super) const HEAD_FLINCH_STAGGER: f32 = 0.45;

const HEAD_FLINCH_BLOCK: f32 = 0.22;

const HEAD_FLINCH_PARRY: f32 = 0.14;

const HEAD_FLINCH_ASIDE: f32 = 0.5;

pub(super) const HEAD_FLINCH_PEAK: f32 = 0.15;

pub(super) const HEAD_FLINCH_ENDS: f32 = 0.6;

/// Duel pairs: a front-rank soldier looks for an enemy within this reach, in
/// tiles, and keeps him until he is this far away.
pub(super) const DUEL_REACH: f32 = 2.6;

pub(super) const DUEL_KEEP: f32 = 3.4;

/// Choosing a new man, the soldiers already fighting him make him seem
/// further away by this much times their number squared, in tiles squared,
/// so men spread along the enemy line and only gang up two (or three) on
/// one where their line overlaps his.
pub(super) const CROWD: f32 = 1.6;

pub(super) const DUEL_RATE: f32 = 0.8;

/// The same as fractions of a pair's round of blows.
const SWING_ROUND: f32 = SWING_SECONDS * DUEL_RATE;

const BLOW_ROUND: f32 = SWING_ROUND * BLOW_AT;

/// How long a parry or shield block, a stagger and a knockdown (falling,
/// lying and getting up) last, in seconds.
const PARRY_SECONDS: f32 = 0.4;

const DOWN_SECONDS: f32 = 1.8;

/// For each class of mass a heavy striker has over his man (a big swinging
/// blade counts one class heavier), the chance a blow he blocks crushes
/// through and knocks him down.
const CRUSH_PER_CLASS: f32 = 0.25;

/// For each class of mass a heavy charging regiment has over its foe, the
/// chance its impact knocks a man off his feet; a man left standing
/// staggers this often.
const KNOCKDOWN_PER_CLASS: f32 = 0.4;

const CHARGE_STAGGER: f32 = 0.5;

/// A charge that ploughs into the ranks knocks the men it hits off their
/// feet, whatever their weight, and this share of the men either side of
/// them (the rest stagger); the line dents back by up to this many rank
/// spacings where it went in, the front rank most.
const PLOUGH_KNOCKDOWN: f32 = 0.3;

const DENT_RANKS: f32 = 1.5;

/// Soldiers who pair off while their regiment has more than this many ticks
/// of charge bonus left (within 0.6 s of the charge hitting home) deliver
/// its impact.
const IMPACT_TICKS: u16 = CHARGE_TICKS - 12;

/// How hard a blow shoves its man back, in tiles per second.
const STAGGER_SHOVE: f32 = 0.8;

const DOWN_SHOVE: f32 = 2.4;

/// Regiments this far apart, centre to centre, are never paired.
pub(super) const DUEL_REGIMENT_RANGE: f32 = 24.0;

/// The winning champion cheers this long before he walks back, in seconds.
pub(super) const CHEER_SECONDS: f32 = 2.5;

/// A matched kill, as the puppets play it: its length in seconds (both
/// halves play together, at their own speed), how far through it the blow
/// lands, and how far apart the two men stand, in tiles. The moves
/// themselves stay with whoever draws them, under the same index.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KillTiming {
    pub seconds: f32,
    pub contact: f32,
    pub reach: f32,
}

/// The matched kills each pair of unit types can play, by their index in
/// one table of [`KillTiming`]s, and each unit type's finisher.
#[derive(Default)]
pub struct Kills {
    timing: Vec<KillTiming>,
    /// The indices each pair of unit types picks among, in runs.
    choices: Vec<u16>,
    /// Per (killer's unit, victim's unit), where its run of choices starts
    /// and how long it is.
    by_units: HashMap<(u16, u16), (u32, u16)>,
    /// Per unit type with a move made for striking down at a man on the
    /// ground, how far from him its men stand to strike (tiles) and how
    /// long the move is (seconds; its blow lands at `BLOW_AT` of it).
    finishers: Vec<Option<(f32, f32)>>,
    /// Per unit type and look ([`super::Soldier::look`]), where a man of it lying
    /// dead has his chest from his position (`x` to his left, `y` ahead
    /// along the facing he fell with), for a finisher to strike at.
    chests: Vec<Vec<Option<Vec2>>>,
    /// Per unit type, how much further from his foe (tiles) a man of it
    /// stands in a duel than its gap says: as far forward as he is drawn
    /// onto his feet, so two men's bodies keep the distance the gaps were
    /// tuned to when he was drawn behind his position.
    stand_offs: Vec<f32>,
    /// Largest entry in `stand_offs`, so the melee pairing grid can size its
    /// cells to cover the widest possible duel reach.
    max_stand_off: f32,
}

impl Kills {
    /// No unit types play any of the kills `timing` holds, yet.
    pub fn new(timing: Vec<KillTiming>) -> Kills {
        Kills {
            timing,
            ..Kills::default()
        }
    }

    /// A man of unit `killer` may play the kills `ids` on one of unit
    /// `victim`.
    pub fn add(&mut self, killer: u16, victim: u16, ids: &[u16]) {
        let Ok(n) = u16::try_from(ids.len()) else {
            return;
        };
        if n > 0 {
            let first = self.choices.len() as u32;
            self.choices.extend_from_slice(ids);
            self.by_units.insert((killer, victim), (first, n));
        }
    }

    /// Men of unit `unit` finish a man on the ground with a move made for
    /// it, `seconds` long, standing `reach` tiles from him.
    pub fn add_finisher(&mut self, unit: u16, reach: f32, seconds: f32) {
        let u = usize::from(unit);
        if self.finishers.len() <= u {
            self.finishers.resize(u + 1, None);
        }
        self.finishers[u] = Some((reach, seconds));
    }

    /// Men of unit `unit` lying dead have their chests at `by_look[look]`
    /// from their position, `x` to the left and `y` ahead along the facing
    /// they fell with.
    pub fn add_chests(&mut self, unit: u16, by_look: Vec<Option<Vec2>>) {
        let u = usize::from(unit);
        if self.chests.len() <= u {
            self.chests.resize(u + 1, Vec::new());
        }
        self.chests[u] = by_look;
    }

    /// Men of unit `unit` stand `tiles` further from their foe in a duel
    /// (see [`Kills::stand_off`]).
    pub fn add_stand_off(&mut self, unit: u16, tiles: f32) {
        let u = usize::from(unit);
        if self.stand_offs.len() <= u {
            self.stand_offs.resize(u + 1, 0.0);
        }
        self.stand_offs[u] = tiles;
        self.max_stand_off = self.max_stand_off.max(tiles);
    }

    /// How much further from his foe than his gap a man of unit `unit`
    /// stands in a duel: as far forward as he is drawn onto his feet.
    pub(crate) fn stand_off(&self, unit: u16) -> f32 {
        self.stand_offs
            .get(usize::from(unit))
            .copied()
            .unwrap_or(0.0)
    }

    /// The stand-offs of two men of units `a` and `b` together.
    fn stand_offs(&self, a: u16, b: u16) -> f32 {
        self.stand_off(a) + self.stand_off(b)
    }

    /// Where a man of unit `unit` and look `look` lying dead has his chest
    /// from his position, if known.
    fn chest(&self, unit: u16, look: u8) -> Option<Vec2> {
        *self.chests.get(usize::from(unit))?.get(usize::from(look))?
    }

    /// The finisher men of unit `unit` strike down with, if they have one:
    /// its reach and length.
    pub(super) fn finisher(&self, unit: u16) -> Option<(f32, f32)> {
        self.finishers.get(usize::from(unit)).copied().flatten()
    }

    /// How far from a man on the ground one of unit `unit` stands to finish
    /// him: his finisher's reach, else [`FINISH_GAP`] for the bent swing (and
    /// his stand-off, [`Kills::stand_off`]).
    pub(crate) fn finish_gap(&self, unit: u16) -> f32 {
        self.finisher(unit)
            .map_or(FINISH_GAP + self.stand_off(unit), |(reach, _)| reach)
    }

    /// The kill `roll` (0 to 1) picks for a man of `killer` on one of
    /// `victim`, if they have any.
    pub(crate) fn pick(&self, killer: u16, victim: u16, roll: f32) -> Option<(u16, KillTiming)> {
        let &(first, n) = self.by_units.get(&(killer, victim))?;
        let nth = ((roll * f32::from(n)) as u16).min(n - 1);
        let id = self.choices[first as usize + usize::from(nth)];
        Some((id, *self.timing.get(usize::from(id))?))
    }
}

/// A killing blow a puppet is dealing (while his act is [`Act::Kill`]).
#[derive(Clone, Copy, Debug)]
pub(super) struct Killing {
    /// Where the man he is killing stood: he steps in to strike there,
    /// whoever fills the gap, this far from it.
    pub(super) spot: Vec2,
    pub(super) gap: f32,
    /// The matched kill the two play, if any, and its timing.
    pub(super) pair: Option<(u16, KillTiming)>,
    /// Finishing a man lying at his feet: he stands over him and strikes
    /// down.
    pub(super) finish: bool,
    /// He was in the front rank when it began, and is drawn onto its
    /// distance (motion warping); one behind strikes from his place.
    pub(super) front: bool,
    /// The way from the spot he strikes from, if set (a general coming in
    /// beside his man); else from wherever he is.
    pub(super) from: Vec2,
    /// Finishing with a move made for it: its length (seconds), and the
    /// seed that picks which of his finishers.
    pub(super) strike: Option<(f32, u32)>,
}

impl Killing {
    pub(super) const NONE: Killing = Killing {
        spot: Vec2::ZERO,
        gap: 0.0,
        pair: None,
        finish: false,
        front: false,
        from: Vec2::ZERO,
        strike: None,
    };
}

/// He bends to it over this share of his killing blow, and straightens
/// over this last share.
const STOOP_IN: f32 = 0.3;

const STOOP_OUT: f32 = 0.25;

/// How far a man finishing one on the ground bends to it, `f` of the way
/// through his killing blow.
pub(super) fn stoop(f: f32) -> f32 {
    (f / STOOP_IN).min((1.0 - f) / STOOP_OUT).clamp(0.0, 1.0)
}

/// How a man flinches from a blow he is taking (`act`, `f` through it): his
/// head snaps back and aside, furthest early on, and comes back as he
/// recovers. `aside` (-1 to 1) picks which way.
pub(super) fn flinch(act: Act, f: f32, aside: f32) -> Head {
    let back = match act {
        Act::Stagger => HEAD_FLINCH_STAGGER,
        Act::Block => HEAD_FLINCH_BLOCK,
        Act::Parry => HEAD_FLINCH_PARRY,
        _ => return Head::default(),
    };
    let weight = (f / HEAD_FLINCH_PEAK)
        .min((HEAD_FLINCH_ENDS - f) / (HEAD_FLINCH_ENDS - HEAD_FLINCH_PEAK))
        .clamp(0.0, 1.0);
    Head {
        yaw: back * HEAD_FLINCH_ASIDE * aside * weight,
        pitch: -back * weight,
    }
}

/// Where a man at `pos` facing `facing` means to look `since` seconds after
/// a comrade fell at `at`, `late` seconds slow to react: turned his way
/// and a little down, eased in and out, and not at all once he is out of
/// reach, behind him or at his very feet.
pub(super) fn fall_glance(pos: Vec2, facing: Vec2, at: Vec2, since: f32, late: f32) -> Head {
    let since = since - late;
    let ease = (since / FALL_GLANCE_IN).min((FALL_GLANCE_SECONDS - since) / FALL_GLANCE_OUT);
    if ease <= 0.0 {
        return Head::default();
    }
    let to = at - pos;
    let d = to.length();
    let ahead = to.dot(facing) / d.max(1e-3);
    let weight = ease
        .min((FALL_GLANCE_REACH - d) * 2.0)
        .min((d - 0.3) / 0.3)
        .min((ahead + 0.2) / 0.4)
        .min(1.0);
    if weight <= 0.0 {
        return Head::default();
    }
    let left = Vec2::new(facing.y, -facing.x);
    Head {
        yaw: to
            .dot(left)
            .atan2(to.dot(facing))
            .clamp(-FRAC_PI_2, FRAC_PI_2)
            * weight,
        pitch: FALL_GLANCE_DOWN * weight,
    }
}

/// What a blow did to a soldier, or the killing blow he is dealing, which
/// overrides his usual round of swings until it ends. Later variants
/// outrank earlier ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Act {
    None,
    Parry,
    Block,
    Stagger,
    Down,
    Kill,
}

impl Act {
    pub(super) fn seconds(self) -> f32 {
        match self {
            Act::None => 0.0,
            Act::Parry | Act::Block => PARRY_SECONDS,
            Act::Stagger => STAGGER_SECONDS,
            Act::Down => DOWN_SECONDS,
            Act::Kill => SWING_SECONDS + KILL_HOLD,
        }
    }

    /// Whether it knocks him out of his next swing.
    pub(super) fn reels(self) -> bool {
        matches!(self, Act::Stagger | Act::Down)
    }
}

/// A killer holds his follow-through this long, in seconds, before he
/// looks for a new man.
pub(super) const KILL_HOLD: f32 = 0.3;

/// A general takes the killing blow of a man of his own regiment who kills
/// within this many tiles of him, stepping through the ranks to deal it,
/// and brandishes his weapon this many seconds after.
pub(super) const HERO_REACH: f32 = 2.5;

const HERO_REST: f32 = 4.0;

/// How far through a swing a held follow-through stands: its last frame.
pub(super) const HELD: f32 = 0.999;

/// How far through his swing a man is who is `f` of the way through his
/// killing blow: the swing, then its follow-through, held (a swing at 1.0
/// would start over).
pub(super) fn kill_swing(f: f32) -> f32 {
    (f * Act::Kill.seconds() / SWING_SECONDS).min(HELD)
}

/// A champion's moves at a moment of his duel: what he is doing outside his
/// swings, as [`Puppets::acting`] gives it, and his swing (how far through
/// it, and which of his swings it is).
type DuelMoves = (Option<(Act, f32)>, Option<(f32, f32)>);

/// The champions' duel the simulation called, as the puppets play it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Duel {
    pub(super) challenge: Challenge,
    /// Where they fight.
    pub(super) spot: Vec2,
    /// The puppet each side sent out, or `NONE` (none to send, or fallen).
    pub(super) champion: [u32; 2],
    /// The simulation's time, in ticks (interpolated between them).
    pub(super) now: f32,
    /// The matched kill the winner ends it with, if the two have one that
    /// fits between champions (see [`CHAMPION_REACH`]).
    kill: Option<(u16, KillTiming)>,
}

/// The longest matched kill champions play, in tiles of reach: the winner
/// steps back from the spot to it, and a spear's would take him too far.
const CHAMPION_REACH: f32 = 1.6;

impl Duel {
    /// Whether champion `side` is out between the lines: until the duel is
    /// abandoned, the loser falls, they part, or the winner has cheered.
    fn out(&self, side: usize) -> bool {
        let c = &self.challenge;
        let ends = c.ends() as f32;
        c.abandoned.is_none()
            && match c.winner {
                Some(w) if w as usize == side => {
                    self.now < ends + self.tail() + CHEER_SECONDS * TICKS_PER_SECOND as f32
                }
                // He falls when the simulation takes him (see `fall`).
                Some(_) => self.now < ends + TICKS_PER_SECOND as f32,
                None => self.now < ends,
            }
    }

    /// What champion `side` is doing now, by the rolled duel, as a soldier
    /// in a melee duel would: reeling from each of the other's blows that
    /// lands and parrying (or, with a shield, blocking) the rest, and his
    /// own swing on each of his beats (how far through it, and which of his
    /// swings it is).
    pub(super) fn moves(&self, side: usize, shield: bool) -> DuelMoves {
        let c = &self.challenge;
        let (mut act, mut swing) = (None, None);
        let since_meet = self.now - c.meet as f32;
        if since_meet < 0.0 || self.now >= c.ends() as f32 || self.killing().is_some() {
            return (act, swing);
        }
        let beat = (since_meet / gc_sim::champions::BEAT_TICKS as f32) as u8;
        // A blow's moves last less than the two beats between one man's
        // swings, so only the beats either side of this one matter.
        for b in beat.saturating_sub(1)..=beat.saturating_add(1) {
            if !c.swings(b) {
                continue;
            }
            // Seconds since the blow of beat `b` landed (negative before).
            let since = (self.now - c.blow_tick(b) as f32) / TICKS_PER_SECOND as f32;
            if b as usize % 2 == side {
                let at = since / SWING_SECONDS + BLOW_AT;
                if (0.0..1.0).contains(&at) {
                    swing = Some((at, f32::from(b / 2)));
                }
            } else {
                let a = match () {
                    _ if c.lands(b) => Act::Stagger,
                    _ if shield => Act::Block,
                    _ => Act::Parry,
                };
                let f = since / a.seconds();
                if (0.0..1.0).contains(&f) {
                    act = Some((a, f));
                }
            }
        }
        (act, swing)
    }

    /// Whether champion `side` has won and is cheering, once his kill has
    /// played out.
    pub(super) fn cheering(&self, side: usize) -> bool {
        self.won(side) && self.now >= self.challenge.ends() as f32 + self.tail()
    }

    /// Whether champion `side` wins the duel.
    pub(super) fn won(&self, side: usize) -> bool {
        self.challenge.winner == Some(side as u8)
    }

    /// Seconds until the duel's last blow lands (negative after).
    pub(super) fn blow_in(&self) -> f32 {
        (self.challenge.ends() as f32 - self.now) / TICKS_PER_SECOND as f32
    }

    /// The matched kill the duel ends in, once it has begun: which, its
    /// timing and how far through it the two are (1 and on once played).
    pub(super) fn kill_begun(&self) -> Option<(u16, KillTiming, f32)> {
        let (pair, k) = self.kill.filter(|_| self.challenge.abandoned.is_none())?;
        let at = k.contact - self.blow_in() / k.seconds;
        (at >= 0.0).then_some((pair, k, at))
    }

    /// The matched kill the duel ends in, while it plays: which, its timing
    /// and how far through it the two are (it ends held on its last frame).
    /// It starts its contact's share of its length before the killing blow
    /// lands, so the blow meets the man as the simulation has it.
    pub(super) fn killing(&self) -> Option<(u16, KillTiming, f32)> {
        self.kill_begun().filter(|&(_, _, at)| at < 1.0)
    }

    /// Ticks the winner's matched kill plays on after its blow lands.
    fn tail(&self) -> f32 {
        self.kill.map_or(0.0, |(_, k)| {
            (1.0 - k.contact) * k.seconds * TICKS_PER_SECOND as f32
        })
    }

    /// Champion `side`'s half of the matched kill, while it plays.
    pub(super) fn kill_move(&self, side: usize) -> Option<Move> {
        let (pair, _, at) = self.killing()?;
        // Not without the man who plays the other half.
        if self.champion[1 - side] == NONE {
            return None;
        }
        Some(if self.won(side) {
            Move::Kill { pair, at }
        } else {
            Move::Killed { pair, at }
        })
    }
}

impl Puppets {
    /// Pair the fighting ranks of regiments in melee (the front rank, and
    /// the second too for spears) with enemy front-rank soldiers across the
    /// line, from last frame's positions, and play out the blows that land
    /// this frame. A soldier keeps his man while the man stands within
    /// reach. A new man is the nearest, counting each soldier already
    /// fighting him as a little further off, so men spread along the enemy
    /// line and gang up two on one where their line overlaps his. `hostile`
    /// says whether two players fight. Call once a frame, before the
    /// updates.
    pub fn pair(&mut self, hostile: impl Fn(u8, u8) -> bool) {
        let mut fighting = core::mem::take(&mut self.fighting);
        fighting.clear();
        for r in 0..self.owner.len() {
            if self.live(r) && self.engaged[r] {
                fighting.push(r as u32);
                self.paired[r] = true;
            } else if self.paired[r] {
                self.partner[r * SLOTS..(r + 1) * SLOTS].fill(NONE);
                self.paired[r] = false;
            }
        }
        // First the pairs that hold, so everyone choosing a new man knows
        // who is already taken.
        let mut any_unpaired = false;
        for &a in &fighting {
            let a = a as usize;
            let band = self.band(a);
            for k in 0..SLOTS {
                let i = a * SLOTS + k;
                let j = self.partner[i];
                if k >= band || j == NONE || !self.can_duel(a, j as usize, self.pos[i], &hostile) {
                    self.partner[i] = NONE;
                    if k < band {
                        any_unpaired = true;
                    }
                } else {
                    self.mark(j as usize);
                }
            }
        }
        // A tiny margin over the maximum duel reach ensures float rounding at
        // cell boundaries never places a reachable foe two cells away.
        let inv_cell = 1.0 / ((DUEL_REACH + 2.0 * self.kills.max_stand_off) * (1.0 + 1e-4));
        if any_unpaired {
            self.build_pair_grid(&fighting, inv_cell);
        }
        for &a in &fighting {
            let a = a as usize;
            let impact = self.charge[a] > IMPACT_TICKS;
            for k in 0..self.band(a) {
                let i = a * SLOTS + k;
                if self.partner[i] == NONE {
                    let foe = self.nearest_foe(a, self.pos[i], inv_cell, &hostile);
                    self.partner[i] = foe;
                    if foe != NONE {
                        self.mark(foe as usize);
                        if impact {
                            self.charge_home(i, foe as usize);
                        }
                    }
                }
                self.strike(i);
            }
        }
        if any_unpaired {
            self.clear_pair_grid();
        }
        // Counted afresh next frame.
        for &a in &fighting {
            let a = a as usize;
            self.marked[a * SLOTS..(a + 1) * SLOTS].fill(0);
        }
        self.fighting = fighting;
    }

    /// Grid cell of world position `p` for melee pairing.
    fn pair_cell_of(p: Vec2, inv_cell: f32) -> (i32, i32) {
        (
            (p.x * inv_cell).floor() as i32,
            (p.y * inv_cell).floor() as i32,
        )
    }

    /// Hash bucket of melee pairing grid cell `(cx, cy)`.
    fn pair_bucket(cx: i32, cy: i32) -> usize {
        let h = (cx as u32).wrapping_mul(0x9E37_79B1) ^ (cy as u32).wrapping_mul(0x85EB_CA77);
        (h >> (32 - PAIR_BUCKET_BITS)) as usize
    }

    /// File every front-rank soldier of `fighting` into the intrusive spatial
    /// hash so [`Puppets::nearest_foe`] only checks the 3x3 cell neighbourhood.
    fn build_pair_grid(&mut self, fighting: &[u32], inv_cell: f32) {
        for &b in fighting {
            let b = b as usize;
            for j in b * SLOTS..b * SLOTS + self.front(b) {
                let cell = Self::pair_cell_of(self.pos[j], inv_cell);
                let bucket = Self::pair_bucket(cell.0, cell.1);
                if self.pair_head[bucket] == NONE {
                    self.pair_touched.push(bucket as u16);
                }
                self.pair_cell[j] = cell;
                self.pair_next[j] = self.pair_head[bucket];
                self.pair_head[bucket] = j as u32;
            }
        }
    }

    /// Empty only the hash buckets filled by [`Puppets::build_pair_grid`].
    fn clear_pair_grid(&mut self) {
        for &bucket in &self.pair_touched {
            self.pair_head[usize::from(bucket)] = NONE;
        }
        self.pair_touched.clear();
    }

    /// Follow the champions' duel, if the simulation has called one; `now`
    /// is its time in ticks, interpolated. Each side sends out the man in
    /// the middle of its regiment's front rank. Call once a frame, before
    /// the updates.
    pub fn champions(&mut self, challenge: Option<&Challenge>, now: f32) {
        let Some(&challenge) = challenge else {
            (self.duel, self.duel_over) = (None, None);
            return;
        };
        if self.duel_over == Some(challenge.called) {
            return;
        }
        let duel = match self.duel {
            Some(d) => Duel {
                challenge,
                now,
                ..d
            },
            None => Duel {
                challenge,
                spot: crate::from_fx_vec(challenge.spot),
                champion: challenge.champions.map(|h| {
                    let r = h.index as usize;
                    if self.owner[r] != Some(h) || self.models[r] == 0 {
                        return NONE;
                    }
                    (r * SLOTS + self.front(r) / 2) as u32
                }),
                now,
                kill: None,
            },
        };
        // The winner ends it with a matched kill if the two have one.
        let duel = match (self.duel, challenge.winner) {
            (None, Some(w)) if !duel.champion.contains(&NONE) => {
                let unit = |side: usize| self.unit[challenge.champions[side].index as usize];
                let roll = mix(challenge.called, 0, 0, 18);
                let w = usize::from(w);
                Duel {
                    kill: (self.kills)
                        .pick(unit(w), unit(1 - w), roll)
                        .filter(|&(_, k)| {
                            // Within the reach of two men drawn where the
                            // bake put them (see `Kills::stand_off`).
                            k.reach <= CHAMPION_REACH + self.kills.stand_offs(unit(w), unit(1 - w))
                        }),
                    ..duel
                }
            }
            _ => duel,
        };
        // Once neither is out between the lines, the puppets are done with it.
        if duel.out(0) || duel.out(1) {
            self.duel = Some(duel);
        } else {
            self.duel = None;
            self.duel_over = Some(challenge.called);
        }
    }

    /// Regiment `r`'s champion while he is out between the lines: the
    /// duel, his side and his puppet.
    pub(super) fn champion_of(&self, r: usize) -> Option<(Duel, usize, usize)> {
        let d = self.duel?;
        let side = d
            .challenge
            .champions
            .iter()
            .position(|h| h.index as usize == r)?;
        let i = d.champion[side];
        (i != NONE && d.out(side)).then_some((d, side, i as usize))
    }

    /// Where champion `side` stands to fight: beside the spot, on his own
    /// side of it.
    /// The winner of a duel ending in a matched kill stands at its reach
    /// (warped onto it as he winds up).
    pub(super) fn stance(&self, d: &Duel, side: usize) -> Vec2 {
        let [a, b] = d.challenge.champions.map(|h| self.centre[h.index as usize]);
        let toward_b = (b - a).normalize_or(Vec2::Y);
        let [ra, rb] = d.challenge.champions.map(|h| h.index as usize);
        let half = toward_b * ((DUEL_GAP + self.stand_offs(ra, rb)) / 2.0);
        let stand = [d.spot - half, d.spot + half];
        match d.kill_begun() {
            Some((_, k, _)) if d.won(side) => {
                let them = match d.champion[1 - side] {
                    NONE => stand[1 - side],
                    other => self.pos[other as usize],
                };
                them + (stand[side] - them).normalize_or(half * (2.0 * side as f32 - 1.0)) * k.reach
            }
            _ => stand[side],
        }
    }

    /// The nearest front-rank soldier of a nearby hostile fighting regiment
    /// within reach of `me`, those others already fight seeming further off
    /// (`CROWD`), or `NONE`. Ties break by the smaller soldier index so bucket
    /// order never changes partner selection.
    fn nearest_foe(
        &self,
        a: usize,
        me: Vec2,
        inv_cell: f32,
        hostile: &impl Fn(u8, u8) -> bool,
    ) -> u32 {
        let (cx, cy) = Self::pair_cell_of(me, inv_cell);
        let reg_range_sq = DUEL_REGIMENT_RANGE * DUEL_REGIMENT_RANGE;
        let mut best = (NONE, f32::INFINITY);
        for dy in -1..=1 {
            let ny = cy.wrapping_add(dy);
            for dx in -1..=1 {
                let cell = (cx.wrapping_add(dx), ny);
                let mut cur = self.pair_head[Self::pair_bucket(cell.0, cell.1)];
                while cur != NONE {
                    let j = cur as usize;
                    cur = self.pair_next[j];
                    if self.pair_cell[j] != cell {
                        continue;
                    }
                    let b = j / SLOTS;
                    if b == a
                        || !hostile(self.player[a], self.player[b])
                        || self.centre[a].distance_squared(self.centre[b]) > reg_range_sq
                    {
                        continue;
                    }
                    // Men who stand further apart reach further for a man.
                    let reach = (DUEL_REACH + self.stand_offs(a, b)).powi(2);
                    let d = me.distance_squared(self.pos[j]);
                    if d >= reach {
                        continue;
                    }
                    let m = f32::from(self.marked[j]);
                    let score = d + CROWD * m * m;
                    let ju = j as u32;
                    if score < best.1 || (score == best.1 && ju < best.0) {
                        best = (ju, score);
                    }
                }
            }
        }
        best.0
    }

    /// Where puppet `i`, dueling puppet `j`, is at time `t` in his rounds of
    /// blows, one swing a round: the whole part counts rounds, the fraction
    /// is how much of this one has gone. A pair keeps half a round out of
    /// step.
    pub(super) fn beat(i: usize, j: usize, t: f32) -> f32 {
        let (lo, hi) = (i.min(j), i.max(j));
        let half = if i == lo { 0.0 } else { 0.5 };
        t * DUEL_RATE + roll(lo, hi, 0, 0) + half
    }

    /// How far through a swing puppet `i` is at `beat`, or `None` between
    /// swings or when a blow has knocked him out of this one.
    pub(super) fn swing(&self, i: usize, beat: f32) -> Option<f32> {
        let gone = beat.fract();
        let began = self.time - gone / DUEL_RATE;
        let at = gone / SWING_ROUND;
        (at < 1.0 && self.reeling[i] <= began).then_some(at)
    }

    /// The matched kill puppet `i` is playing, if he is dealing a killing
    /// blow with one.
    pub(super) fn pair_of(&self, i: usize) -> Option<(u16, KillTiming)> {
        if self.act[i].0 != Act::Kill {
            return None;
        }
        self.killing[i].pair
    }

    /// The timing of the move puppet `i`'s killing blow plays, if not his
    /// swing: a matched kill, or a finisher made for it.
    pub(super) fn kill_timing(&self, i: usize) -> Option<KillTiming> {
        if self.act[i].0 != Act::Kill {
            return None;
        }
        let k = &self.killing[i];
        k.pair
            .map(|(_, t)| t)
            .or(k.strike.map(|(seconds, _)| KillTiming {
                seconds,
                contact: BLOW_AT,
                reach: k.gap,
            }))
    }

    /// Seconds until puppet `i`'s killing blow, `f` of the way through,
    /// lands: none or less once it has, and he is only following through,
    /// and may be struck, or strike again.
    pub(super) fn kill_lands_in(&self, i: usize, f: f32) -> f32 {
        match self.kill_timing(i) {
            Some(k) => (k.contact - f) * k.seconds,
            None => (BLOW_AT - kill_swing(f)) * SWING_SECONDS,
        }
    }

    /// What puppet `i` is doing outside his round of swings, and how far
    /// through it he is.
    pub(super) fn acting(&self, i: usize) -> Option<(Act, f32)> {
        let (act, at) = self.act[i];
        if act == Act::None {
            return None;
        }
        let seconds = self.kill_timing(i).map_or(act.seconds(), |k| k.seconds);
        let f = (self.time - at) / seconds;
        (0.0..1.0).contains(&f).then_some((act, f))
    }

    /// If puppet `i`'s swing landed on his man since last frame, it gets
    /// through and staggers him, or a heavier striker crushes through his
    /// guard and knocks him down, or he parries it or takes it on his
    /// shield. When the simulation told his last blow lately, it is played
    /// as it came out: a wound gets through (or crushes through), anything
    /// else is parried or blocked. Else it rolls the simulation's odds.
    fn strike(&mut self, i: usize) {
        let j = self.partner[i];
        if j == NONE || matches!(self.acting(i), Some((Act::Kill, _))) {
            return;
        }
        let j = j as usize;
        let beat = Self::beat(i, j, self.time);
        let blow = (beat - BLOW_ROUND).floor();
        let landed = blow > (beat - self.dt * DUEL_RATE - BLOW_ROUND).floor();
        if !landed || self.swing(i, beat).is_none() {
            return;
        }
        let blow = blow as i32 as u32;
        let (me, them) = (self.fighter[i / SLOTS], self.fighter[j / SLOTS]);
        let defence = if self.on_front(j / SLOTS, self.centre[i / SLOTS]) {
            them.defence
        } else {
            them.flank_defence
        };
        let crushes = || roll(i, j, blow, 2) < CRUSH_PER_CLASS * me.outweighs(&them, true);
        let guard = if them.shield { Act::Block } else { Act::Parry };
        let told = self.told[i].take().filter(|&(t, _, at)| {
            t == j as u32 && self.time - at <= TOLD_KEEP && at > self.filled[j]
        });
        let act = match told {
            // The simulation's blow: a wound gets through (a heavier man's
            // crushing through to knock him down), anything else is turned.
            Some((_, false, _)) => guard,
            Some(_) if crushes() => Act::Down,
            Some(_) => Act::Stagger,
            None if roll(i, j, blow, 1) < me.lands(defence) => Act::Stagger,
            None if crushes() => Act::Down,
            None => guard,
        };
        self.suffer(j, i, act);
    }

    /// Whether `from` lies off regiment `r`'s front rather than its flanks
    /// or rear, by the simulation's rule: the side of the block facing it.
    fn on_front(&self, r: usize, from: Vec2) -> bool {
        let d = from - self.centre[r];
        let along = d.dot(self.heading[r]);
        let across = d.perp_dot(self.heading[r]);
        along >= 0.0 && along * self.half[r].x >= across.abs() * self.half[r].y
    }

    /// How regiment `r`'s ranks dent in from the charge that ploughed into
    /// it, in its own frame (x along its right, y toward its rear): None
    /// when nothing ploughs it or the charger isn't on screen.
    pub(super) fn dent(&self, r: usize, block: &Block, right: Vec2) -> Option<Dent> {
        let by = block
            .ploughed_by
            .filter(|_| block.ploughed > 0.0 && !block.routing)?;
        let b = by.index as usize;
        if self.owner.get(b) != Some(&Some(by)) || !self.live(b) {
            return None;
        }
        let to = self.centre[b] - block.centre;
        let from = Vec2::new(to.dot(right), -to.dot(block.facing));
        let push = (-from).normalize_or(Vec2::Y);
        let half = self.half[r];
        let extent = (half.x * push.x).abs() + (half.y * push.y).abs();
        Some(Dent {
            from,
            push,
            half: self.half[b].x + block.file_spacing,
            near: from.length() - extent,
            span: 2.0 * extent.max(0.1),
            depth: DENT_RANKS * block.rank_spacing * block.ploughed,
        })
    }

    /// Puppet `i`'s charge hits home on `j`: a heavier charger may knock him
    /// off his feet, and may stagger him if not.
    fn charge_home(&mut self, i: usize, j: usize) {
        let (me, them) = (self.fighter[i / SLOTS], self.fighter[j / SLOTS]);
        let b = j / SLOTS;
        if self.ploughed_by[b].is_some() && self.ploughed_by[b] == self.owner[i / SLOTS] {
            // Driven through by this charge: he goes down whatever his
            // weight, and the men either side of him in his rank stagger or
            // fall too.
            self.suffer(j, i, Act::Down);
            let (k, files) = (j % SLOTS, usize::from(self.files[b]));
            let left = (k % files > 0).then(|| k - 1);
            let right = (k % files + 1 < files).then_some(k + 1);
            for n in [left, right].into_iter().flatten() {
                if n < usize::from(self.models[b]) {
                    let n = b * SLOTS + n;
                    let act = if roll(i, n, 0, 4) < PLOUGH_KNOCKDOWN {
                        Act::Down
                    } else {
                        Act::Stagger
                    };
                    self.suffer(n, i, act);
                }
            }
            return;
        }
        let knock = KNOCKDOWN_PER_CLASS * me.outweighs(&them, false);
        let r = roll(i, j, 0, 3);
        if r < knock {
            self.suffer(j, i, Act::Down);
        } else if r < knock + (1.0 - knock) * CHARGE_STAGGER {
            self.suffer(j, i, Act::Stagger);
        }
    }

    /// Puppet `j` takes `act` from puppet `from`'s blow, unless he is already
    /// in the middle of something stronger or lying down; a stagger or
    /// knockdown shoves him back.
    pub(super) fn suffer(&mut self, j: usize, from: usize, act: Act) {
        if self.acting(j).is_some_and(|(now, f)| {
            (now > act || now == Act::Down)
                && !(now == Act::Kill && self.kill_lands_in(j, f) <= 0.0)
        }) {
            return;
        }
        self.act[j] = (act, self.time);
        let hit = match act {
            Act::Parry => Some(Hit::Parried),
            Act::Block => Some(Hit::Blocked),
            Act::Stagger => Some(Hit::Wounded),
            Act::Down => Some(Hit::Crushed),
            Act::None | Act::Kill => None,
        };
        if let Some(hit) = hit {
            self.impact(self.time, from, j, hit);
        }
        if act.reels() {
            self.reeling[j] = self.time + act.seconds();
        }
        let shove = match act {
            Act::Stagger => STAGGER_SHOVE,
            Act::Down => DOWN_SHOVE,
            _ => return,
        };
        self.vel[j] += (self.pos[j] - self.pos[from]).normalize_or_zero() * shove;
    }

    /// The general who deals `killer`'s killing blow on `victim`: his
    /// regiment's (or the killer himself, if he is the general), standing
    /// within [`HERO_REACH`] of the man, free to strike and rested since
    /// his last.
    pub(super) fn hero_for(&self, killer: usize, victim: usize) -> Option<usize> {
        let kr = killer / SLOTS;
        let g = usize::from(self.general[kr]);
        let gi = kr * SLOTS + g;
        (g < usize::from(self.models[kr])
            && self.acting(gi).is_none()
            && self.brandish[gi] + HERO_REST <= self.time
            && self.champion_of(kr).is_none_or(|(.., c)| c != gi)
            && self.pos[gi].distance_squared(self.pos[victim]) <= HERO_REACH * HERO_REACH)
            .then_some(gi)
    }

    /// Where a man of regiment `kr` strikes at `victim`: where he stands,
    /// or, finishing him `lying` with a move made for it, his chest (where
    /// his model lies it, which for most is behind his feet).
    pub(super) fn strike_spot(&self, kr: usize, victim: usize, lying: bool) -> Vec2 {
        let (pos, facing) = (self.pos[victim], self.facing[victim]);
        let chest = (lying && self.kills.finisher(self.unit[kr]).is_some())
            .then(|| {
                let unit = self.unit[victim / SLOTS];
                self.kills.chest(unit, self.looks[victim])
            })
            .flatten();
        chest.map_or(pos, |c| {
            pos + facing * c.y + Vec2::new(facing.y, -facing.x) * c.x
        })
    }

    /// How far apart a man of regiment `r` and one of `block` stand to
    /// fight: the mean of their gaps, and each one's stand-off
    /// ([`Kills::stand_off`]).
    pub(super) fn duel_gap(&self, r: usize, block: &Block) -> f32 {
        (self.fighter[r].gap() + block.fighter.gap()) / 2.0
            + self.kills.stand_offs(self.unit[r], block.unit)
    }

    /// The stand-offs of regiments `a` and `b`'s men together
    /// ([`Kills::stand_off`]): how much further apart they stand in a duel.
    pub(super) fn stand_offs(&self, a: usize, b: usize) -> f32 {
        self.kills.stand_offs(self.unit[a], self.unit[b])
    }

    /// How many of regiment `r`'s soldiers stand in its front rank.
    pub(super) fn front(&self, r: usize) -> usize {
        (self.files[r] as usize).min(self.models[r] as usize)
    }

    /// How many of regiment `r`'s soldiers stand in its fighting ranks: the
    /// front one, and the second too for spears.
    pub(super) fn band(&self, r: usize) -> usize {
        let ranks = if self.fighter[r].reach { 2 } else { 1 };
        (self.front(r) * ranks).min(self.models[r] as usize)
    }

    /// Whether the soldier at `me` in regiment `a` can go on fighting puppet
    /// `j`: still standing in the front rank of a nearby enemy fighting
    /// regiment, and within reach.
    fn can_duel(&self, a: usize, j: usize, me: Vec2, hostile: &impl Fn(u8, u8) -> bool) -> bool {
        let b = j / SLOTS;
        b != a
            && self.paired[b]
            && hostile(self.player[a], self.player[b])
            && self.centre[a].distance_squared(self.centre[b])
                <= DUEL_REGIMENT_RANGE * DUEL_REGIMENT_RANGE
            && j % SLOTS < self.front(b)
            && me.distance_squared(self.pos[j]) <= (DUEL_KEEP + self.stand_offs(a, b)).powi(2)
    }
}
