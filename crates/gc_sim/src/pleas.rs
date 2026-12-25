//! Pleas: hamlets that ask a player for help (docs/56-pleas.md).
//!
//! A hamlet a player has met, that counts them Neutral or better, may ask
//! them for one thing at a time ([`PleaKind`]). Doing it is the answer:
//! there is nothing to accept, and letting a plea lapse costs nothing.
//!
//! - **Who asks.** Once a second, from [`FIRST_SECS`] to [`LAST_SECS`], a
//!   player with no plea open and none for [`GAP_SECS`] is asked by the
//!   first hamlet with a trouble, looking from another hamlet each time.
//!   Each player's plea is their own: two may be asked for the same thing,
//!   and whoever does it first is thanked.
//! - **Seed grain.** Clear the named creep camp. The hamlet's grain then
//!   lies there for [`GRAIN_SECS`]: left alone, the hamlet fetches it and
//!   sends a Militia regiment, its fee and first [`FREE_SECS`] of upkeep
//!   paid; kept ([`crate::Command::KeepGrain`]), it is [`GRAIN_GRUB`] and
//!   the hamlet remembers a robbery.
//! - **Guard us.** Stand on the green for [`GUARD_SECS`] in all. The hamlet
//!   then trades at its Friendly prices for [`FAVOUR_SECS`].
//! - **Lean winter.** Give any gift: it counts twice.
//! - **Break the toll.** A rival has stood by the hamlet for
//!   [`TOLL_SECS`]: be there with none of them left. The hamlet tells where
//!   that rival's nearest main building is, a rumour for nothing.
//!
//! Every answer but a robbery is remembered as [`Deed::Answered`]. A sack,
//! or a hamlet turning Wary or worse, ends its pleas with no blame. None in a
//! Siege. Allies may answer for each other; the thanks go to whoever was
//! asked. Fixed in size, and in the state hash once anything has been asked.

use gc_fixed::FxVec2;

use crate::camps::Mood;
use crate::events::Event;
use crate::generals::near;
use crate::hamlets::{
    Hire, MAX_CONTRACTS, MAX_HAMLETS, RUMOUR_SECS, Refused, Rumour, SACK_TILES, band_of,
    held_against,
};
use crate::relations::{Deed, Stance};
use crate::{MAX_PARTIES, PlayerId, StateHasher, TICKS_PER_SECOND, World};

/// Nobody asks before this, or after [`LAST_SECS`].
pub const FIRST_SECS: u32 = 120;
pub const LAST_SECS: u32 = 900;
/// Between one plea's end and the player's next.
pub const GAP_SECS: u32 = 90;
/// A camp named for its grain is this near the hamlet, tiles.
pub const CAMP_TILES: i32 = 40;
/// Before [`BIG_CAMP_SECS`] a camp named has at most this many regiments.
pub const SMALL_CAMP: usize = 3;
pub const BIG_CAMP_SECS: u32 = 300;
/// How long the grain lies at a cleared camp, and what it is worth kept.
pub const GRAIN_SECS: u32 = 20;
pub const GRAIN_GRUB: u32 = 100;
/// The first upkeep of the Militia sent falls due after this long.
pub const FREE_SECS: u32 = 180;
/// Paid in place of a Militia that can't come (no supply, no room), or of
/// showing the base of a rival who has none.
pub const THANKS_GRUB: u32 = 60;
/// How long the green must be stood on in all, and who frightens a hamlet:
/// a player it is Hostile to, or a waking camp, this near (tiles).
pub const GUARD_SECS: u32 = 60;
pub const FEAR_TILES: i32 = 40;
/// How long a hamlet trades at Friendly prices for its guard.
pub const FAVOUR_SECS: u32 = 180;
/// The most hamlets that can owe a player at once: guards end at least
/// [`GAP_SECS`] and [`GUARD_SECS`] apart.
const FAVOURS: usize = FAVOUR_SECS.div_ceil(GAP_SECS + GUARD_SECS) as usize;
/// Marrow this much dearer than usual, in percent, is a lean winter.
pub const LEAN_PERCENT: i32 = 125;
/// A rival takes toll standing this near a hamlet for this long.
pub const TOLL_TILES: i32 = 12;
pub const TOLL_SECS: u32 = 60;

/// What a hamlet asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum PleaKind {
    /// Clear the camp that took its seed grain.
    SeedGrain,
    /// Stand guard on its green.
    Guard,
    /// Give it something to eat.
    LeanWinter,
    /// Drive off a rival taking toll of it.
    Toll,
}

impl PleaKind {
    pub const ALL: [PleaKind; 4] = [
        PleaKind::SeedGrain,
        PleaKind::Guard,
        PleaKind::LeanWinter,
        PleaKind::Toll,
    ];

    /// The second it may first be asked.
    pub const fn from_secs(self) -> u32 {
        match self {
            PleaKind::SeedGrain => FIRST_SECS,
            PleaKind::Guard => 240,
            PleaKind::LeanWinter => 300,
            PleaKind::Toll => 420,
        }
    }

    /// How long there is to do it: more where there is a march to it.
    pub const fn lasts_secs(self) -> u32 {
        match self {
            PleaKind::SeedGrain | PleaKind::Guard => 180,
            PleaKind::LeanWinter | PleaKind::Toll => 120,
        }
    }
}

/// How a plea ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PleaEnd {
    /// Done, and thanked for.
    Answered,
    /// The player kept the grain.
    Kept,
    /// Its time ran out, somebody else did it, or the hamlet was sacked or
    /// turned from the player: nothing gained or lost.
    Lapsed,
}

/// A plea a player has open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plea {
    pub kind: PleaKind,
    pub hamlet: u8,
    /// The camp's number (seed grain) or the rival's (a toll), else 0.
    pub about: u8,
    /// Where to go: the camp's post, else the hamlet's middle.
    pub at: FxVec2,
    /// The tick it ends; with the grain found, the tick the hamlet has
    /// fetched it.
    pub until: u32,
    /// Seconds stood guard.
    pub stood: u8,
    /// The camp is cleared and the grain lies there.
    pub grain: bool,
}

/// Every player's plea.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pleas {
    open: [Option<Plea>; MAX_PARTIES],
    /// The tick each may next be asked from.
    next: [u32; MAX_PARTIES],
    /// How many each has been asked: whose turn it is among the hamlets.
    asked: [u8; MAX_PARTIES],
    /// The hamlets each trades at for Friendly prices, and until which tick.
    favour: [[Option<(u8, u32)>; FAVOURS]; MAX_PARTIES],
    /// For each hamlet, how many seconds each player's army has stood by
    /// it without a break, up to [`TOLL_SECS`].
    stood_by: [[u8; MAX_PARTIES]; MAX_HAMLETS],
}

impl Default for Pleas {
    fn default() -> Pleas {
        Pleas {
            open: [None; MAX_PARTIES],
            next: [0; MAX_PARTIES],
            asked: [0; MAX_PARTIES],
            favour: [[None; FAVOURS]; MAX_PARTIES],
            stood_by: [[0; MAX_PARTIES]; MAX_HAMLETS],
        }
    }
}

impl Pleas {
    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        // Nothing asked yet: a short match hashes as before there were any.
        if self.asked == [0; MAX_PARTIES] {
            return;
        }
        for p in 0..MAX_PARTIES {
            h.u8(self.asked[p]);
            h.u32(self.next[p]);
            match self.open[p] {
                Some(x) => {
                    h.u8(x.kind as u8);
                    h.u8(x.hamlet);
                    h.u8(x.about);
                    h.i32(x.at.x.raw());
                    h.i32(x.at.y.raw());
                    h.u32(x.until);
                    h.u8(x.stood);
                    h.u8(u8::from(x.grain));
                }
                None => h.u8(u8::MAX),
            }
            for f in self.favour[p] {
                let (k, until) = f.unwrap_or((u8::MAX, 0));
                h.u8(k);
                h.u32(until);
            }
        }
        for row in &self.stood_by {
            for &s in row {
                h.u8(s);
            }
        }
    }

    pub(crate) fn of(&self, p: PlayerId) -> Option<Plea> {
        self.open.get(usize::from(p)).copied().flatten()
    }
    /// Whether hamlet `k` trades with `p` at its Friendly prices.
    pub(crate) fn favours(&self, k: usize, p: PlayerId) -> bool {
        self.favour_until(k, p).is_some()
    }

    fn favour_until(&self, k: usize, p: PlayerId) -> Option<u32> {
        let theirs = self.favour.get(usize::from(p))?;
        (theirs.iter().flatten())
            .find(|&&(at, _)| usize::from(at) == k)
            .map(|&(_, until)| until)
    }

    /// Hamlet `k` owes `p` its Friendly prices until `until`.
    pub(crate) fn owe(&mut self, k: u8, p: PlayerId, until: u32) {
        let theirs = &mut self.favour[usize::from(p)];
        // In place of its last one, or a free one, or the first to end.
        let slot = (theirs.iter_mut())
            .min_by_key(|f| f.map_or(1, |(at, until)| if at == k { 0 } else { until.max(2) }));
        if let Some(slot) = slot {
            *slot = Some((k, until));
        }
    }
}

impl World {
    /// The plea `player` has open, if one is.
    pub fn plea(&self, player: PlayerId) -> Option<Plea> {
        self.hamlets.pleas.of(player)
    }

    /// Until which tick hamlet `k` trades with `player` at Friendly prices
    /// for the guard they stood, if it does.
    pub fn favour(&self, k: usize, player: PlayerId) -> Option<u32> {
        self.hamlets.pleas.favour_until(k, player)
    }

    /// A second goes by for the pleas (after the hamlets' stances settled).
    pub(crate) fn tend_pleas(&mut self) {
        let second = self.tick / TICKS_PER_SECOND;
        // (The first is asked, and the first toll taken, no sooner.)
        if self.siege.is_some() || second < FIRST_SECS {
            return;
        }
        let players = self.stances.real_players();
        self.count_tolls(players);
        for p in (0..MAX_PARTIES as PlayerId).filter(|p| players >> p & 1 == 1) {
            let pleas = &mut self.hamlets.pleas;
            let of = usize::from(p);
            for f in &mut pleas.favour[of] {
                f.take_if(|&mut (_, until)| self.tick >= until);
            }
            if pleas.open[of].is_some() {
                self.follow_plea(p);
            } else if second < LAST_SECS && self.tick >= pleas.next[of] {
                self.ask(p);
            }
        }
    }

    /// Whose regiments, that fight (no workers, no siege engines) and
    /// aren't broken, stand within `tiles` of `at`, as a bitmask.
    fn armies_by(&self, at: FxVec2, tiles: i32) -> u8 {
        let regs = &self.regiments;
        let engine = |unit: crate::UnitId| {
            (self.roster.get(usize::from(unit)))
                .is_some_and(|u| u.engine.is_some() || u.breaker.is_engine())
        };
        (0..regs.alive.len())
            .filter(|&r| regs.fit(r) && near(regs.position[r], at, tiles))
            .filter(|&r| !self.combat.civil_unit(regs.unit[r]) && !engine(regs.unit[r]))
            .fold(0, |m, r| m | 1 << regs.owner[r])
    }

    fn count_tolls(&mut self, players: u8) {
        for k in 0..self.hamlets.list.len().min(MAX_HAMLETS) {
            let there = players & self.armies_by(self.hamlets.list[k].setup.at, TOLL_TILES);
            for (q, stood) in self.hamlets.pleas.stood_by[k].iter_mut().enumerate() {
                *stood = match there >> q & 1 {
                    1 => (*stood + 1).min(TOLL_SECS as u8),
                    _ => 0,
                };
            }
        }
    }

    /// Ask `p` for the first thing any hamlet is troubled by, if one is.
    fn ask(&mut self, p: PlayerId) {
        let of = usize::from(p);
        let n = self.hamlets.list.len();
        // (A player with no main building left has nothing to give.)
        let lives = (self.conquest.as_ref())
            .is_some_and(|c| c.structures.main_near(p, FxVec2::ZERO).is_some());
        if !lives {
            return;
        }
        let first = usize::from(self.hamlets.pleas.asked[of]) + of;
        let found = (0..n).map(|d| (first + d) % n).find_map(|k| {
            let h = &self.hamlets.list[k];
            let asks = h.standing()
                && h.known >> p & 1 == 1
                && self.hamlets.ledger.stance(k, p) >= Stance::Neutral;
            // The most pressing first.
            (PleaKind::ALL.iter().rev())
                .filter(|_| asks)
                .find_map(|&kind| Some((k, kind, self.trouble(p, k, kind)?)))
        });
        let Some((k, kind, (about, at))) = found else {
            return;
        };
        let plea = Plea {
            kind,
            hamlet: k as u8,
            about,
            at,
            until: self.tick + kind.lasts_secs() * TICKS_PER_SECOND,
            stood: 0,
            grain: false,
        };
        let pleas = &mut self.hamlets.pleas;
        pleas.asked[of] = pleas.asked[of].saturating_add(1);
        pleas.open[of] = Some(plea);
        (self.hamlets.services.told).push(Event::PleaMade { player: p, plea });
    }

    /// Whether hamlet `k` has cause to ask `p` for `kind` now: whom or what
    /// it is about, and where.
    fn trouble(&self, p: PlayerId, k: usize, kind: PleaKind) -> Option<(u8, FxVec2)> {
        let second = self.tick / TICKS_PER_SECOND;
        if second < kind.from_secs() {
            return None;
        }
        let h = &self.hamlets.list[k];
        let middle = h.setup.at;
        match kind {
            PleaKind::SeedGrain => {
                let most = match second < BIG_CAMP_SECS {
                    true => SMALL_CAMP,
                    false => usize::MAX,
                };
                (self.camps.list.iter().enumerate())
                    .filter(|(_, c)| {
                        c.takeable()
                            && !c.setup.boss
                            && c.setup.creeps.iter().flatten().count() <= most
                            && near(c.setup.at, middle, CAMP_TILES)
                            && self.nearer_home(p, c.setup.at)
                            && self.nav.joined(p, middle, c.setup.at)
                    })
                    .min_by_key(|(n, c)| ((c.setup.at - middle).length_sq_raw(), *n))
                    .map(|(n, c)| (n as u8, c.setup.at))
            }
            PleaKind::Guard => {
                // (Not of an ally of theirs: that is for them to settle.)
                let foes = self.stances.band_foes(band_of(k));
                let there = self.armies_by(middle, FEAR_TILES) & foes;
                let afraid = (0..MAX_PARTIES as PlayerId)
                    .any(|q| there >> q & 1 == 1 && self.stances.rival(p, q))
                    || (self.camps.list.iter())
                        .any(|c| c.mood == Mood::Awake && near(c.setup.at, middle, FEAR_TILES));
                afraid.then_some((0, middle))
            }
            PleaKind::LeanWinter => {
                let base = h.setup.kind.base_price();
                let dear = h.price * 100 >= base * LEAN_PERCENT;
                let snow = self.sky.weather().kind == crate::sky::WeatherKind::Snow;
                (dear || snow).then_some((0, middle))
            }
            PleaKind::Toll => (0..MAX_PARTIES as PlayerId)
                .filter(|&q| self.stances.rival(p, q))
                .find(|&q| u32::from(self.hamlets.pleas.stood_by[k][usize::from(q)]) >= TOLL_SECS)
                .map(|q| (q, middle)),
        }
    }

    /// Whether `at` is nearer a main building of `p`'s than any rival's.
    fn nearer_home(&self, p: PlayerId, at: FxVec2) -> bool {
        let Some(c) = &self.conquest else {
            return false;
        };
        let away = |q| {
            c.structures
                .nearest_main(q, at)
                .map(|f| (crate::structures::footprint_centre(f) - at).length_sq_raw())
        };
        away(p).is_some_and(|ours| {
            (0..MAX_PARTIES as PlayerId)
                .filter(|&q| self.stances.rival(p, q))
                .all(|q| away(q).is_none_or(|theirs| ours < theirs))
        })
    }

    /// A second goes by for the plea `p` has open.
    fn follow_plea(&mut self, p: PlayerId) {
        let of = usize::from(p);
        let Some(mut plea) = self.hamlets.pleas.open[of] else {
            return;
        };
        let k = usize::from(plea.hamlet);
        let h = &self.hamlets.list[k];
        if !h.standing() || self.hamlets.ledger.stance(k, p) < Stance::Neutral || self.is_out(p) {
            return self.end_plea(p, PleaEnd::Lapsed);
        }
        let ours = |q: PlayerId| self.stances.allied(p, q);
        // (Nobody the hamlet fights stands guard for it.)
        let feared = self.stances.band_foes(band_of(k));
        let we_stand = |tiles| {
            let there = self.armies_by(plea.at, tiles) & !feared;
            (0..MAX_PARTIES as PlayerId).any(|q| there >> q & 1 == 1 && ours(q))
        };
        let done = match plea.kind {
            // Fetched when its time is up.
            PleaKind::SeedGrain if plea.grain => self.tick >= plea.until,
            PleaKind::SeedGrain => {
                let c = &self.camps.list[usize::from(plea.about)];
                if c.mood == Mood::Cleared {
                    if !c.cleared_by.is_some_and(ours) {
                        return self.end_plea(p, PleaEnd::Lapsed);
                    }
                    plea.grain = true;
                    plea.until = self.tick + GRAIN_SECS * TICKS_PER_SECOND;
                    (self.hamlets.services.told).push(Event::GrainFound { player: p, plea });
                }
                false
            }
            PleaKind::Guard => {
                if we_stand(SACK_TILES) {
                    plea.stood += 1;
                }
                u32::from(plea.stood) >= GUARD_SECS
            }
            // Answered by the gift itself (see [`World::gift_eases`]).
            PleaKind::LeanWinter => false,
            PleaKind::Toll => {
                self.hamlets.pleas.stood_by[k][usize::from(plea.about)] == 0 && we_stand(TOLL_TILES)
            }
        };
        self.hamlets.pleas.open[of] = Some(plea);
        if done {
            self.end_plea(p, PleaEnd::Answered);
        } else if self.tick >= plea.until {
            self.end_plea(p, PleaEnd::Lapsed);
        }
    }

    /// The plea `p` has open ends so, with its thanks if it was answered.
    fn end_plea(&mut self, p: PlayerId, end: PleaEnd) {
        let pleas = &mut self.hamlets.pleas;
        let Some(plea) = pleas.open[usize::from(p)].take() else {
            return;
        };
        pleas.next[usize::from(p)] = self.tick + GAP_SECS * TICKS_PER_SECOND;
        (self.hamlets.services.told).push(Event::PleaEnded {
            player: p,
            plea,
            end,
        });
        if end != PleaEnd::Answered {
            return;
        }
        let k = usize::from(plea.hamlet);
        (self.hamlets.ledger).remember_with_kin(k, p, Deed::Answered, Deed::KinAnswered);
        match plea.kind {
            PleaKind::SeedGrain => {
                if !self.militia_comes(p, k)
                    && let Some(c) = &mut self.conquest
                {
                    c.economy.refund(p, THANKS_GRUB, 0);
                }
            }
            PleaKind::Guard => {
                let until = self.tick + FAVOUR_SECS * TICKS_PER_SECOND;
                self.hamlets.pleas.owe(plea.hamlet, p, until);
            }
            // The gift counted twice already.
            PleaKind::LeanWinter => {}
            PleaKind::Toll => {
                let hall = (self.conquest.as_ref())
                    .and_then(|c| c.structures.nearest_main(plea.about, plea.at));
                if let Some(f) = hall {
                    self.hear_rumour(Rumour {
                        owner: p,
                        at: crate::structures::footprint_centre(f),
                        until: self.tick + RUMOUR_SECS * TICKS_PER_SECOND,
                    });
                } else if let Some(c) = &mut self.conquest {
                    c.economy.refund(p, THANKS_GRUB, 0);
                }
            }
        }
    }

    /// The Militia hamlet `k` sends `p` for its grain; `false` if none can
    /// come (no supply for it, no room, an enemy on the green).
    fn militia_comes(&mut self, p: PlayerId, k: usize) -> bool {
        let kind = Hire::Militia;
        let at = self.hamlets.list[k].setup.at;
        let supply = u32::from(kind.rule().supply);
        let room =
            (self.conquest.as_ref()).is_some_and(|c| c.has_supply(&self.regiments, p, supply));
        if !room
            || self.hamlets.services.contracts.len() >= MAX_CONTRACTS
            || held_against(&self.regiments, &self.stances, at, p)
        {
            return false;
        }
        let upkeep = self.hamlets.upkeep_for(k, p, kind);
        let due = self.tick + FREE_SECS * TICKS_PER_SECOND;
        self.mercenary_comes(p, k, kind, upkeep, due)
    }

    /// `player` gave hamlet `k` a gift: whether it asked them or an ally of
    /// theirs for one, which this answers.
    pub(crate) fn gift_eases(&mut self, player: PlayerId, k: usize) -> bool {
        let mut eased = false;
        for p in 0..MAX_PARTIES as PlayerId {
            let asked = (self.hamlets.pleas.of(p))
                .is_some_and(|x| x.kind == PleaKind::LeanWinter && usize::from(x.hamlet) == k);
            if asked && self.stances.allied(p, player) {
                eased = true;
                self.end_plea(p, PleaEnd::Answered);
            }
        }
        eased
    }

    /// Whether `player` may keep the grain a hamlet asked them for: the
    /// camp is cleared and the hamlet hasn't fetched it yet.
    pub fn grain_check(&self, player: PlayerId) -> Result<u32, Refused> {
        match self.plea(player) {
            Some(x) if x.grain => Ok(GRAIN_GRUB),
            _ => Err(Refused::NoneLeft),
        }
    }

    /// [`crate::Command::KeepGrain`].
    pub(crate) fn keep_grain(&mut self, player: PlayerId) -> bool {
        let (Ok(grub), Some(plea)) = (self.grain_check(player), self.plea(player)) else {
            return false;
        };
        if let Some(c) = &mut self.conquest {
            c.economy.refund(player, grub, 0);
        }
        (self.hamlets.ledger).remember(usize::from(plea.hamlet), player, Deed::Robbed, 1);
        self.end_plea(player, PleaEnd::Kept);
        true
    }
}
