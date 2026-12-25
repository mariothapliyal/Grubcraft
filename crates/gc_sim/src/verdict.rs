//! Who won: one ruling, made by the simulation itself every tick, so the
//! game, the golden replays, the computer players' test harnesses and every
//! machine in a network match agree on it (review fix R5).
//!
//! A side wins by **holding the field**: it still has regiments fighting,
//! and none of its enemies' fighting regiments are in its sight, for
//! [`HOLD_TICKS`] in a row (looked at once a second). Enemies it can't see
//! only keep the battle going while they have a third of its strength
//! ([`SURVIVORS`]). Allies share the hold. Once decided, the verdict stands
//! for the rest of the match; the battle itself goes on.
//! When both sides have been fielded and nobody is left to hold it, not
//! even one running, for as long (or [`EMPTY_TICKS`] with none but the
//! broken), nobody won ([`Win::Draw`]).
//!
//! Conquest is won otherwise (docs/06-game-modes.md, "Victory conditions"),
//! by whichever of these the lobby turned on ([`Victories`]):
//! - **Annihilation:** a player with no main building left has
//!   [`EXILE_TICKS`] to lay one, or is out: their regiments and buildings
//!   leave the field. The countdown waits while one is going up and ends
//!   when one is finished. When everyone left (those who have had a main
//!   building, and any other with an army) is on one side, that side wins;
//!   when the last of them are put out together, nobody does
//!   ([`Win::Draw`]).
//! - **Titan's Heart:** from [`HEART_UNLOCK_TICKS`] (scaled by tempo), a
//!   side with regiments within [`HEART_REACH`] tiles of the Heart and no
//!   enemy there holds it; [`HEART_HOLD_TICKS`] of holding wins. The count
//!   waits while enemies stand there too and runs back while none of the
//!   side's own do ([`HeartPace`]); an enemy who takes it starts afresh.
//!   In a match with Titan Events the Titan **wakes** late on: from each
//!   of [`HEART_WAKES`] a shorter hold wins.
//!
//! In any match a side can also **surrender** ([`crate::Command::Concede`],
//! given by each of its players once a team's vote passes): once every
//! party still in the match that hasn't conceded is on one side, that side
//! wins ([`Win::Surrender`]).

use gc_fixed::{Fx, FxVec2};

use crate::hash::StateHasher;
use crate::regiments::Regiments;
use crate::stances::Stances;
use crate::vision::Vision;
use crate::{MAX_PARTIES, PlayerId, TICKS_PER_SECOND};

/// How long a side must hold the field to win.
pub const HOLD_TICKS: u32 = 10 * TICKS_PER_SECOND;
/// How long a Field Battle lasts with nobody on either side standing, but
/// some still running, who may yet rally.
pub const EMPTY_TICKS: u32 = 60 * TICKS_PER_SECOND;
/// How long a Conquest player with no main building has to lay one.
pub const EXILE_TICKS: u32 = 90 * TICKS_PER_SECOND;
/// When the Titan's Heart can first be held, at Standard tempo: minute 20.
pub const HEART_UNLOCK_TICKS: u32 = 20 * 60 * TICKS_PER_SECOND;
/// How long the Heart must be held, all told, to win.
pub const HEART_HOLD_TICKS: u32 = 3 * 60 * TICKS_PER_SECOND;
/// The Titan wakes: from each of these ticks into the battle (at Standard
/// tempo, scaled as the unlock is), holding the Heart this long wins. Only
/// with the Titan Events on.
pub const HEART_WAKES: [(u32, u32); 2] = [
    (30 * 60 * TICKS_PER_SECOND, 2 * 60 * TICKS_PER_SECOND),
    (36 * 60 * TICKS_PER_SECOND, 60 * TICKS_PER_SECOND),
];
/// How near the Heart (in tiles) a regiment holds or contests it.
pub const HEART_REACH: Fx = Fx::from_int(6);

/// How a match was won.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Win {
    /// A side held the field.
    Field,
    /// Every enemy is out of a Conquest match.
    Annihilation,
    /// A side held the Titan's Heart.
    Heart,
    /// The last players in a Conquest match were put out together, the last
    /// regiments of a Field Battle fell together, or everyone conceded:
    /// nobody won (the verdict's holder is the lowest of them).
    Draw,
    /// Every enemy of the holder's side surrendered.
    Surrender,
    /// A Siege's attackers held its last objective (see [`crate::siege`]).
    Keep,
    /// A Siege's defenders held out until the clock ran out.
    Clock,
}

impl Win {
    pub fn from_u8(v: u8) -> Option<Win> {
        [
            Win::Field,
            Win::Annihilation,
            Win::Heart,
            Win::Draw,
            Win::Surrender,
            Win::Keep,
            Win::Clock,
        ]
        .get(usize::from(v))
        .copied()
    }
}

/// How a match was decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// The party holding the field, the last standing or holding the
    /// Heart when it was decided (its allies won too). See
    /// [`Verdict::winner`] for one that may be a draw.
    pub holder: PlayerId,
    /// The tick it was decided on, counted from the start of the match.
    pub tick: u32,
    pub by: Win,
}

impl Verdict {
    /// The holder, unless nobody won.
    pub fn winner(&self) -> Option<PlayerId> {
        (self.by != Win::Draw).then_some(self.holder)
    }
}

/// The parties with a main building finished (`built`) and with one going
/// up (`rising`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Mains {
    pub(crate) built: u8,
    pub(crate) rising: u8,
}

/// Which victories a Conquest match is played for. With neither, it never
/// ends (the sandbox).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Victories {
    pub annihilation: bool,
    pub heart: bool,
}

impl Victories {
    pub const BOTH: Victories = Victories {
        annihilation: true,
        heart: true,
    };

    /// Whether the match is played for any victory at all.
    pub fn any(self) -> bool {
        self.annihilation || self.heart
    }
}

/// The Titan's Heart as the game shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeartView {
    /// Its middle, in tiles.
    pub at: FxVec2,
    /// The battle tick it can first be held.
    pub unlock: u32,
    /// Whether that tick has come.
    pub open: bool,
    /// The party holding it and the tick it has held it since, all told
    /// (later than when it took it, by what was lost), while one does.
    pub held: Option<(PlayerId, u32)>,
    /// What that hold is doing.
    pub pace: HeartPace,
    /// How long it must be held now, all told, to win.
    pub hold: u32,
}

impl HeartView {
    /// Whether the Titan has begun to wake (see [`HEART_WAKES`]).
    pub fn woken(&self) -> bool {
        self.hold < HEART_HOLD_TICKS
    }
}

/// How a hold on the Titan's Heart is going. One regiment that gets a foot
/// on it for a second doesn't undo minutes of holding: it stops the clock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeartPace {
    /// The holder's side is there alone: counting up.
    #[default]
    Counting,
    /// Enemies stand there too: the count waits.
    Contested,
    /// None of the holder's side is there: it runs back as fast as it ran
    /// up, even while others fight over the place.
    Slipping,
}

/// Conquest's rulings (see the module docs).
#[derive(Clone, Debug)]
pub(crate) struct Throne {
    victories: Victories,
    /// The Heart's middle and unlock tick, if the map has one and it counts.
    heart: Option<(FxVec2, u32)>,
    held: Option<(PlayerId, u32)>,
    pace: HeartPace,
    /// The ticks into the battle of [`HEART_WAKES`], if the Titan wakes.
    wakes: Option<[u32; HEART_WAKES.len()]>,
    /// How long the Heart must be held, as of the last look. It follows
    /// from the battle's clock, so it isn't hashed.
    hold: u32,
    /// Parties that have had a main building: only they can be put out.
    had_main: u8,
    /// Parties put out.
    out: u8,
    /// Parties whose countdown waits on a main building going up.
    paused: u8,
    /// The tick each party lost its last main building, while it has none.
    exiled: [Option<u32>; MAX_PARTIES],
}

impl Throne {
    /// The rulings for a match played for `victories`, with the Heart at
    /// `heart` unlocking at `HEART_UNLOCK_TICKS` scaled by `percent`, and
    /// whether the Titan `wakes` late in it.
    pub(crate) fn new(
        victories: Victories,
        heart: Option<FxVec2>,
        percent: u32,
        wakes: bool,
    ) -> Throne {
        let scale = |t: u32| (u64::from(t) * u64::from(percent) / 100) as u32;
        Throne {
            victories,
            heart: (heart.filter(|_| victories.heart)).map(|at| (at, scale(HEART_UNLOCK_TICKS))),
            held: None,
            pace: HeartPace::default(),
            wakes: wakes.then(|| HEART_WAKES.map(|(from, _)| scale(from))),
            hold: HEART_HOLD_TICKS,
            had_main: 0,
            out: 0,
            paused: 0,
            exiled: [None; MAX_PARTIES],
        }
    }

    /// The Titan stirs, `battle` ticks into the battle: a shorter hold wins
    /// from now on. Whoever holds the Heart has no longer left to wait than
    /// before, but doesn't win by it there and then.
    fn wake(&mut self, now: u32, battle: u32) {
        let hold = (self.wakes.iter().flatten())
            .zip(HEART_WAKES)
            .filter(|&(&from, _)| battle >= from)
            .map(|(_, (_, hold))| hold)
            .min()
            .unwrap_or(HEART_HOLD_TICKS);
        if hold == self.hold {
            return;
        }
        if let Some((_, since)) = &mut self.held {
            let left = (*since + self.hold).saturating_sub(now).min(hold);
            *since = (now + left).saturating_sub(hold);
        }
        self.hold = hold;
    }

    /// Whether the rulings want to know who has a main building.
    pub(crate) fn counts_mains(&self) -> bool {
        self.victories.annihilation
    }

    /// The Heart `battle` ticks into the battle.
    pub(crate) fn heart(&self, battle: u32) -> Option<HeartView> {
        self.heart.map(|(at, unlock)| HeartView {
            at,
            unlock,
            open: battle >= unlock,
            held: self.held,
            pace: self.pace,
            hold: self.hold,
        })
    }

    /// The parties with fighting regiments at the Heart, `battle` ticks
    /// into the battle: none before it unlocks.
    fn at_heart(&self, regs: &Regiments, battle: u32) -> u8 {
        let Some((at, unlock)) = self.heart else {
            return 0;
        };
        if battle < unlock {
            return 0;
        }
        let reach = u64::from(HEART_REACH.raw().unsigned_abs()).pow(2);
        (0..regs.alive.len())
            .filter(|&i| fighting(regs, i) && (regs.position[i] - at).length_sq_raw() <= reach)
            .fold(0u8, |m, i| m | 1 << regs.owner[i])
    }

    /// The tick `party` is out unless it lays a main building first, while
    /// it has none and isn't out yet (not while one is going up).
    pub(crate) fn exiled(&self, party: PlayerId) -> Option<u32> {
        if self.paused & (1 << party) != 0 {
            return None;
        }
        let since = self.exiled.get(usize::from(party)).copied().flatten()?;
        Some(since + EXILE_TICKS)
    }

    /// Whether `party` is out. Asked of any number an order may carry, so
    /// one that is no party's is never out.
    pub(crate) fn is_out(&self, party: PlayerId) -> bool {
        usize::from(party) < MAX_PARTIES && self.out & (1 << party) != 0
    }

    /// The parties that are out, as a bitmask.
    pub(crate) fn out_mask(&self) -> u8 {
        self.out
    }

    /// One look, at tick `now` (`battle` ticks into the battle), given the
    /// parties with a main building (`mains`). Returns the parties put out
    /// now, and the verdict if this decides the match.
    fn update(
        &mut self,
        regs: &Regiments,
        mains: Mains,
        stances: &Stances,
        now: u32,
        battle: u32,
    ) -> (u8, Option<Verdict>) {
        let Mains { built, rising } = mains;
        let mut put_out = 0;
        if self.victories.annihilation {
            self.had_main |= built | rising;
            self.paused = 0;
            for p in parties(self.had_main & !self.out) {
                let (p, bit) = (usize::from(p), 1u8 << p);
                if built & bit != 0 {
                    self.exiled[p] = None;
                } else if rising & bit != 0 {
                    // Its countdown, if running, waits on the one going up:
                    // calling that off doesn't start it over.
                    if let Some(since) = &mut self.exiled[p] {
                        *since += TICKS_PER_SECOND;
                        self.paused |= bit;
                    }
                } else {
                    let since = *self.exiled[p].get_or_insert(now);
                    if now - since >= EXILE_TICKS {
                        self.exiled[p] = None;
                        put_out |= bit;
                    }
                }
            }
            self.out |= put_out;
        }
        if self.heart.is_some() {
            self.wake(now, battle);
            let at_heart = self.at_heart(regs, battle) & !self.out & stances.players_mask();
            let alone = one_side(at_heart, stances);
            let defended =
                (self.held).is_some_and(|(p, _)| parties(at_heart).any(|q| !stances.hostile(p, q)));
            self.pace = match alone {
                Some(_) => HeartPace::Counting,
                None if defended => HeartPace::Contested,
                None => HeartPace::Slipping,
            };
            self.held = match (self.held, alone) {
                // Allies share a hold, even when the first of them is out.
                (Some((p, since)), Some(h)) if !stances.hostile(p, h) => {
                    Some((if self.is_out(p) { h } else { p }, since))
                }
                (_, Some(h)) => Some((h, now)),
                // (It is looked at once a second.)
                (Some((p, since)), None) => {
                    let lost = match self.pace {
                        HeartPace::Slipping => 2 * TICKS_PER_SECOND,
                        _ => TICKS_PER_SECOND,
                    };
                    // One put out leaves its hold to an ally, if it has one.
                    let heir = if self.is_out(p) {
                        parties(self.had_main & !self.out).find(|&q| !stances.hostile(p, q))
                    } else {
                        Some(p)
                    };
                    heir.map(|p| (p, since + lost))
                        .filter(|&(_, since)| since < now)
                }
                (None, None) => None,
            };
            if let Some((holder, since)) = self.held
                && now - since >= self.hold
            {
                return (
                    put_out,
                    Some(Verdict {
                        holder,
                        tick: now,
                        by: Win::Heart,
                    }),
                );
            }
        }
        // Once someone is out, the match ends when everyone left is friends:
        // those who have had a main building, and any other with an army.
        if self.out == 0 {
            return (put_out, None);
        }
        let armies = (0..regs.alive.len())
            .filter(|&i| regs.alive[i] && regs.models[i] > 0)
            .fold(0u8, |m, i| m | 1 << regs.owner[i])
            & stances.players_mask();
        let left = (self.had_main | armies) & !self.out;
        let verdict = match one_side(left, stances) {
            Some(holder) => Some(Verdict {
                holder,
                tick: now,
                by: Win::Annihilation,
            }),
            // The last of them were put out together.
            None if left == 0 => Some(Verdict {
                holder: put_out.trailing_zeros() as PlayerId,
                tick: now,
                by: Win::Draw,
            }),
            None => None,
        };
        (put_out, verdict)
    }

    fn hash_into(&self, h: &mut StateHasher) {
        match self.held {
            Some((p, since)) => {
                h.u8(1);
                h.u8(p);
                h.u32(since);
            }
            None => h.u8(0),
        }
        h.u8(self.pace as u8);
        h.u8(self.had_main);
        h.u8(self.out);
        h.u8(self.paused);
        for e in self.exiled {
            h.u32(e.unwrap_or(u32::MAX));
        }
    }
}

/// The lowest of the parties in `mask`, if there are any and none of them
/// is another's enemy.
pub(crate) fn one_side(mask: u8, stances: &Stances) -> Option<PlayerId> {
    let first = parties(mask).next()?;
    parties(mask)
        .all(|p| parties(mask).all(|q| !stances.hostile(p, q)))
        .then_some(first)
}

/// The parties in `mask`, lowest first.
pub(crate) fn parties(mask: u8) -> impl Iterator<Item = PlayerId> + Clone {
    (0..MAX_PARTIES as PlayerId).filter(move |&p| mask & (1 << p) != 0)
}

/// Whether regiment `i` is still fighting: not broken, not wiped out.
fn fighting(regs: &Regiments, i: usize) -> bool {
    regs.fit(i)
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Judge {
    /// The party holding the field and the tick it took it, while one does.
    held: Option<(PlayerId, u32)>,
    /// Parties that have had a regiment standing on the field, and the tick
    /// since when nobody has.
    fielded: u8,
    empty: Option<u32>,
    decided: Option<Verdict>,
    /// Conquest's rulings, which take the place of holding the field.
    throne: Option<Throne>,
    /// Parties that have surrendered.
    conceded: u8,
}

impl Judge {
    pub(crate) fn verdict(&self) -> Option<Verdict> {
        self.decided
    }

    /// Decide the match by another ruling (a Siege's, see
    /// [`crate::siege`]), unless it is decided already.
    pub(crate) fn decide(&mut self, verdict: Verdict) {
        self.decided = self.decided.or(Some(verdict));
    }

    /// Play the match by Conquest's rulings from now on.
    pub(crate) fn conquest(&mut self, throne: Throne) {
        self.throne = Some(throne);
    }

    pub(crate) fn throne(&self) -> Option<&Throne> {
        self.throne.as_ref()
    }

    /// Conquest's once-a-second look after tick `now` has been played
    /// (`battle` ticks into the battle; see [`Throne::update`]), asking
    /// `mains` for the parties with a main building only if the rulings
    /// need them. Returns the parties put out.
    pub(crate) fn update_conquest(
        &mut self,
        regs: &Regiments,
        mains: impl FnOnce() -> Mains,
        stances: &Stances,
        now: u32,
        battle: u32,
    ) -> u8 {
        let Some(throne) = &mut self.throne else {
            return 0;
        };
        if self.decided.is_some() || !now.is_multiple_of(TICKS_PER_SECOND) {
            return 0;
        }
        let mains = if throne.counts_mains() {
            mains()
        } else {
            Mains::default()
        };
        let (out, verdict) = throne.update(regs, mains, stances, now, battle);
        self.decided = verdict;
        out
    }

    /// Look at the field after tick `now` has been played.
    pub(crate) fn update(
        &mut self,
        regs: &Regiments,
        stances: &Stances,
        vision: &Vision,
        now: u32,
    ) {
        // Once a second is plenty for a ruling that needs ten. Conquest
        // has its own rulings.
        if self.decided.is_some() || self.throne.is_some() || !now.is_multiple_of(TICKS_PER_SECOND)
        {
            return;
        }
        self.held = match (self.held, holding_the_field(regs, stances, vision)) {
            // Allies take turns being the first regiment standing.
            (Some((p, since)), Some(h)) if !stances.hostile(p, h) => Some((p, since)),
            (_, Some(h)) => Some((h, now)),
            (_, None) => None,
        };
        if let Some((holder, since)) = self.held
            && now - since >= HOLD_TICKS
        {
            self.decided = Some(Verdict {
                holder,
                tick: now,
                by: Win::Field,
            });
        }
        self.look_for_a_draw(regs, stances, now);
    }

    /// Whether the last of both sides fell together, or ran and never
    /// rallied: nobody is left to hold the field.
    fn look_for_a_draw(&mut self, regs: &Regiments, stances: &Stances, now: u32) {
        let (mut standing, mut running) = (0u8, false);
        for i in 0..regs.alive.len() {
            if fighting(regs, i) {
                standing |= 1 << regs.owner[i];
            } else {
                running |= regs.alive[i] && regs.models[i] > 0;
            }
        }
        self.fielded |= standing & stances.players_mask();
        if standing != 0 || self.fielded == 0 || one_side(self.fielded, stances).is_some() {
            self.empty = None;
            return;
        }
        let since = *self.empty.get_or_insert(now);
        if now - since >= if running { EMPTY_TICKS } else { HOLD_TICKS } {
            self.decided = self.decided.or(Some(Verdict {
                holder: self.fielded.trailing_zeros() as PlayerId,
                tick: now,
                by: Win::Draw,
            }));
        }
    }

    /// Party `party` surrenders (see the module docs). Refused once the
    /// match is decided, for a party that already has, or one that is out.
    pub(crate) fn concede(&mut self, party: PlayerId) -> bool {
        if usize::from(party) >= MAX_PARTIES {
            return false;
        }
        let bit = 1u8 << party;
        if self.decided.is_some()
            || self.conceded & bit != 0
            || self.throne.as_ref().is_some_and(|t| t.is_out(party))
        {
            return false;
        }
        self.conceded |= bit;
        true
    }

    /// Whether `party` has surrendered.
    pub(crate) fn has_conceded(&self, party: PlayerId) -> bool {
        1u8.checked_shl(party.into())
            .is_some_and(|bit| self.conceded & bit != 0)
    }

    /// After a surrender, look at who is left, after tick `now`: the
    /// parties with an army, or a main building in Conquest, that are
    /// neither out nor have conceded. When they are all friends they win;
    /// when nobody is left (everyone conceded) it is a draw.
    pub(crate) fn update_surrender(&mut self, regs: &Regiments, stances: &Stances, now: u32) {
        if self.conceded == 0 || self.decided.is_some() {
            return;
        }
        let armies = (0..regs.alive.len())
            .filter(|&i| regs.alive[i] && regs.models[i] > 0)
            .fold(0u8, |m, i| m | 1 << regs.owner[i])
            & stances.players_mask();
        let (mains, out) = self.throne.as_ref().map_or((0, 0), |t| (t.had_main, t.out));
        let present = (armies | mains) & !out;
        let left = present & !self.conceded;
        self.decided = match one_side(left, stances) {
            Some(holder) => Some(Verdict {
                holder,
                tick: now,
                by: Win::Surrender,
            }),
            None if left == 0 => Some(Verdict {
                holder: self.conceded.trailing_zeros() as PlayerId,
                tick: now,
                by: Win::Draw,
            }),
            None => None,
        };
    }

    /// Nobody holds the field while the armies deploy.
    pub(crate) fn deploying(&mut self) {
        self.held = None;
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        match self.held {
            Some((p, since)) => {
                h.u8(1);
                h.u8(p);
                h.u32(since);
            }
            None => h.u8(0),
        }
        match self.decided {
            Some(v) => {
                h.u8(1);
                h.u8(v.holder);
                h.u32(v.tick);
                h.u8(v.by as u8);
            }
            None => h.u8(0),
        }
        if let Some(t) = &self.throne {
            t.hash_into(h);
        }
        h.u8(self.conceded);
        h.u8(self.fielded);
        h.u32(self.empty.map_or(0, |t| t + 1));
    }
}

/// Enemies out of sight are survivors, not an army, when the side holding
/// the field has more than this many times their hit points.
const SURVIVORS: u64 = 3;

/// The hit points of the regiments still fighting of the parties in `mask`.
fn strength(regs: &Regiments, mask: u8) -> u64 {
    (0..regs.alive.len())
        .filter(|&i| fighting(regs, i) && mask & (1 << regs.owner[i]) != 0)
        .map(|i| u64::from(regs.hp_left(i)))
        .sum()
}

/// The party holding the field, if one is: it has regiments still fighting
/// (not broken, not wiped out) and sees none of its enemies' fighting
/// regiments. It must also have one not hidden from its enemies, so
/// survivors rallying in a wood don't drag a battle on; two armies out of
/// each other's sight are still facing each other, and so are two armies
/// hidden from each other only by the dark or a hill. An army standing in a
/// wood is still in the battle too, seen or not (see [`SURVIVORS`]). With no enemy
/// left standing at all, hiding doesn't matter. Among allies that qualify,
/// the lowest-numbered party is named.
pub(crate) fn holding_the_field(
    regs: &Regiments,
    stances: &Stances,
    vision: &Vision,
) -> Option<PlayerId> {
    // Parties with regiments fighting, and those with one in the open.
    let (mut standing, mut shown) = (0u8, 0u8);
    // The world's own parties hold nothing (docs/47).
    let players = stances.players_mask();
    for i in (0..regs.alive.len()).filter(|&i| fighting(regs, i)) {
        let bit = (1u8 << regs.owner[i]) & players;
        standing |= bit;
        if !vision.hidden(i, regs.owner[i]) {
            shown |= bit;
        }
    }
    parties(standing).find(|&p| {
        let foes = parties(standing)
            .filter(|&q| stances.hostile(p, q))
            .fold(0u8, |m, q| m | 1 << q);
        if foes == 0 {
            return true;
        }
        shown & (1 << p) != 0
            && !(0..regs.alive.len()).any(|i| {
                fighting(regs, i)
                    && foes & (1 << regs.owner[i]) != 0
                    && vision.on_field(p, i, regs.owner[i])
            })
            && strength(regs, foes) * SURVIVORS < strength(regs, standing & !foes)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(j: &Judge) -> u64 {
        let mut h = StateHasher::new();
        j.hash_into(&mut h);
        h.finish()
    }

    #[test]
    fn the_ruling_is_part_of_the_state() {
        let none = Judge::default();
        let held = Judge {
            held: Some((0, 5)),
            ..Judge::default()
        };
        let later = Judge {
            held: Some((0, 6)),
            ..Judge::default()
        };
        let won = Judge {
            held: Some((0, 5)),
            decided: Some(Verdict {
                holder: 0,
                tick: 205,
                by: Win::Field,
            }),
            ..Judge::default()
        };
        let hashes = [hash(&none), hash(&held), hash(&later), hash(&won)];
        for (i, a) in hashes.iter().enumerate() {
            assert!(!hashes[i + 1..].contains(a), "{hashes:x?}");
        }
    }
}
