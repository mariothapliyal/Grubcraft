//! Who fights whom and who commands whom: the one hostility test every
//! rule asks (docs/18-ai.md, engine hook 1), and the one command-authority
//! test every order asks (hook 2).
//!
//! Parties on the same team are allies: their regiments don't fight each
//! other, can't be ordered to attack each other, and count as friends for
//! morale. Everyone else is hostile. The teams are filled from the lobby's
//! when the match starts and stay fixed for the match, so like the map they
//! are setup data rather than hashed state. Later they grow into the
//! relations ledger, where stances change during play.
//!
//! Each party commands its own army until it hands it to an ally
//! ([`crate::Command::HandOver`]): then the ally gives its orders, until the
//! party takes it back. That is how a teammate (or the host's computer
//! player) takes over for a player who dropped out, and later how a hired
//! company takes orders. Who commands whom changes during play, so it is
//! hashed.

use alloc::vec::Vec;

use crate::{GRUBFOLK, MAX_PARTIES, MAX_PLAYERS, PlayerId, StateHasher, TITAN_SPAWN};

/// Parties' teams and commanders, and the tests that read them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stances {
    /// Team of each party, by party id. A party past the end has no team:
    /// it is hostile to everyone but itself. Empty means every party fights
    /// every other, which is what tests and the sandbox use.
    team: Vec<u8>,
    /// Who commands each party's army, by party id; empty until the first
    /// hand-over, and a party past the end commands its own.
    commander: Vec<PlayerId>,
    /// Worked out from the teams once, for the hottest tests: by party,
    /// the parties it fights as a bitmask; and the world's parties.
    foes: [u8; MAX_PARTIES],
    world: u8,
    /// By band (see [`Stances::fights`]), the players its regiments fight,
    /// as a bitmask; set by the relations ledger as hamlets' stances change,
    /// so hashed. Band 0 is no band.
    band_foes: [u8; MAX_BANDS],
}

/// The most bands a match holds (band 0 is none): a hamlet's garrison is
/// one, and later a mercenary company.
pub const MAX_BANDS: usize = 32;

impl Default for Stances {
    fn default() -> Stances {
        Stances::from_teams(&[])
    }
}

impl Stances {
    /// `teams[p]` is party `p`'s team; parties with the same number are allies.
    pub fn from_teams(teams: &[u8]) -> Stances {
        let world = if !teams.is_empty() && teams.len() <= MAX_PLAYERS {
            (1 << TITAN_SPAWN) | (1 << GRUBFOLK)
        } else {
            0
        };
        let mut foes = [0u8; MAX_PARTIES];
        for (a, f) in foes.iter_mut().enumerate() {
            for b in 0..MAX_PARTIES {
                let both_world = world >> a & 1 == 1 && world >> b & 1 == 1;
                let enemies = match (teams.get(a), teams.get(b)) {
                    (Some(x), Some(y)) => x != y,
                    _ => true,
                };
                if a != b && !both_world && enemies {
                    *f |= 1 << b;
                }
            }
        }
        Stances {
            team: teams.to_vec(),
            commander: Vec::new(),
            foes,
            world,
            band_foes: [0; MAX_BANDS],
        }
    }

    /// Whether `a`'s regiments fight `b`'s.
    pub fn hostile(&self, a: PlayerId, b: PlayerId) -> bool {
        match self.foes.get(usize::from(a)) {
            Some(&f) if usize::from(b) < MAX_PARTIES => f >> b & 1 == 1,
            _ => a != b,
        }
    }

    /// Whether regiment `a` (of party `a_owner`, in band `a_band`) and
    /// regiment `b` fight: their parties are hostile and, where one is a
    /// world regiment in a band, that band is hostile to the other's party.
    /// The test every rule between two regiments asks; [`Stances::hostile`]
    /// is for parties (orders, sight, buildings).
    pub fn fights(&self, a_owner: PlayerId, a_band: u8, b_owner: PlayerId, b_band: u8) -> bool {
        self.hostile(a_owner, b_owner)
            && self.band_lets(a_owner, a_band, b_owner)
            && self.band_lets(b_owner, b_band, a_owner)
    }

    /// Whether a regiment of `owner`'s in `band` may fight `other`'s: yes
    /// without a band (or outside the world), else as the band's mask says.
    fn band_lets(&self, owner: PlayerId, band: u8, other: PlayerId) -> bool {
        band == 0
            || !self.is_world(owner)
            || (self.band_foes.get(usize::from(band))).is_some_and(|&m| m >> other & 1 == 1)
    }

    /// Whether `a` and `b` are on one side: the same party, or teammates.
    /// The world's parties are no one's allies but their own (a Neutral
    /// garrison neither fights a player nor takes their heals).
    pub fn allied(&self, a: PlayerId, b: PlayerId) -> bool {
        a == b || (!self.hostile(a, b) && self.is_world(a) == self.is_world(b))
    }

    /// The players band `band` fights, as a bitmask.
    pub fn band_foes(&self, band: u8) -> u8 {
        self.band_foes.get(usize::from(band)).copied().unwrap_or(0)
    }

    /// Band `band` fights `player` from now, or stops.
    pub(crate) fn set_band_foe(&mut self, band: u8, player: PlayerId, on: bool) {
        if let Some(m) = self.band_foes.get_mut(usize::from(band))
            && usize::from(player) < MAX_PARTIES
        {
            if on {
                *m |= 1 << player;
            } else {
                *m &= !(1 << player);
            }
        }
    }

    /// Whether `b` is a rival of `a`: hostile, and a player rather than
    /// one of the world's parties. Towers, the camps and the computer
    /// players' plans go by it.
    pub fn rival(&self, a: PlayerId, b: PlayerId) -> bool {
        self.hostile(a, b) && !self.is_world(b)
    }

    /// Whether `party` is one of the world's own (the Titan-spawn or the
    /// Grubfolk, [`crate::TITAN_SPAWN`] and [`crate::GRUBFOLK`]): in a match
    /// whose lobby listed at most [`crate::MAX_PLAYERS`] players, the party
    /// slots past them. They are hostile to every player and never to each
    /// other. Without a team table (tests, the bare sandbox) there are none.
    pub fn is_world(&self, party: PlayerId) -> bool {
        party < 8 && self.world >> party & 1 == 1
    }

    /// The players, as a bitmask of party ids: the lobby's (every party
    /// below [`MAX_PARTIES`] without a team table). Victory counts only
    /// these.
    pub fn players_mask(&self) -> u8 {
        match self.team.len() {
            0 => u8::MAX,
            n => ((1u16 << n.min(MAX_PARTIES)) - 1) as u8,
        }
    }

    /// The players who can meet a hamlet or be asked by one: never the
    /// world's parties.
    pub(crate) fn real_players(&self) -> u8 {
        (0..MAX_PARTIES as PlayerId)
            .filter(|&p| self.players_mask() >> p & 1 == 1 && !self.is_world(p))
            .fold(0, |m, p| m | 1 << p)
    }

    /// The party whose orders `party`'s regiments take: itself, unless it
    /// handed them to an ally.
    pub fn commander(&self, party: PlayerId) -> PlayerId {
        self.commander
            .get(usize::from(party))
            .copied()
            .unwrap_or(party)
    }

    /// Whether `player` may order a regiment of `owner`'s.
    pub fn can_command(&self, player: PlayerId, owner: PlayerId) -> bool {
        self.commander(owner) == player
    }

    /// `party` hands its army to `to`, or takes it back (`to` is itself).
    /// Refused for a party the sim has no room for, or one it fights.
    pub(crate) fn hand_over(&mut self, party: PlayerId, to: PlayerId) -> bool {
        let fits = |p: PlayerId| usize::from(p) < MAX_PARTIES;
        if !fits(party)
            || !fits(to)
            || self.hostile(party, to)
            || self.is_world(party)
            || self.is_world(to)
        {
            return false;
        }
        if self.commander.is_empty() {
            self.commander = (0..MAX_PARTIES as PlayerId).collect();
        }
        self.commander[usize::from(party)] = to;
        true
    }

    /// Every army handed to a party in the bitmask `out` goes back to its
    /// owner, so a party that is out commands nothing.
    pub(crate) fn take_back_from(&mut self, out: u8) {
        for (p, c) in self.commander.iter_mut().enumerate() {
            if out & (1 << *c) != 0 {
                *c = p as PlayerId;
            }
        }
    }

    /// Hash the bands' foes, then who commands whom (nothing while every
    /// party commands its own).
    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        for &m in &self.band_foes {
            h.u8(m);
        }
        let handed = (self.commander.iter().enumerate()).any(|(p, &c)| usize::from(c) != p);
        if handed {
            for &c in &self.commander {
                h.u8(c);
            }
        }
    }

    /// Team of each party, as given at the start of the match.
    pub fn teams(&self) -> &[u8] {
        &self.team
    }

    /// Bit `s` is set when a party whose id is `s` modulo `slots` may hold
    /// regiments `party`'s don't fight: itself, its allies and the
    /// Grubfolk (a Neutral garrison is made way for like a friend), and for
    /// the Grubfolk every slot. The combat grid files regiments by
    /// `owner % slots`, so a search for friends only visits these.
    pub(crate) fn friend_slots(&self, party: PlayerId, slots: usize) -> u32 {
        let mut mask = 1 << (party as usize % slots);
        if self.is_world(GRUBFOLK) {
            if party == GRUBFOLK {
                return u32::MAX >> (32 - slots.min(32));
            }
            mask |= 1 << (GRUBFOLK as usize % slots);
        }
        if let Some(&mine) = self.team.get(party as usize) {
            for (p, &t) in self.team.iter().enumerate() {
                if t == mine {
                    mask |= 1 << (p % slots);
                }
            }
        }
        mask
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_teams_everyone_fights_everyone_else() {
        let s = Stances::default();
        assert!(!s.hostile(2, 2));
        assert!(s.hostile(0, 1));
        assert!(s.hostile(7, 200));
        assert_eq!(s.friend_slots(3, 8), 1 << 3);
    }

    #[test]
    fn teammates_are_allies() {
        // Two against two: players 0 and 2 against 1 and 3.
        let s = Stances::from_teams(&[0, 1, 0, 1]);
        assert!(!s.hostile(0, 2));
        assert!(!s.hostile(3, 1));
        assert!(s.hostile(0, 1));
        assert!(s.hostile(2, 3));
        // A party the lobby didn't list is on its own.
        assert!(s.hostile(0, 9));
        assert!(s.hostile(9, 0));
        assert_eq!(s.friend_slots(0, 8), 0b1000_0101);
        assert_eq!(s.friend_slots(9, 8), 0b1000_0010);
    }

    #[test]
    fn the_world_parties_fight_every_player_and_not_each_other() {
        let s = Stances::from_teams(&[0, 1, 0, 1]);
        assert!(s.is_world(TITAN_SPAWN) && s.is_world(GRUBFOLK));
        assert!(!s.is_world(3));
        assert!(!s.hostile(TITAN_SPAWN, GRUBFOLK));
        assert!(s.hostile(TITAN_SPAWN, 0) && s.hostile(1, GRUBFOLK));
        assert_eq!(s.friend_slots(TITAN_SPAWN, 8), 0b1100_0000);
        assert_eq!(s.friend_slots(GRUBFOLK, 8), 0xFF);
        assert_eq!(s.friend_slots(0, 8), 0b1000_0101);
        assert_eq!(s.players_mask(), 0b1111);
        // Eight listed parties leave no room for the world; nor do none.
        let eight = Stances::from_teams(&[0, 1, 2, 3, 4, 5, 6, 7]);
        assert!(!eight.is_world(TITAN_SPAWN));
        assert!(eight.hostile(TITAN_SPAWN, GRUBFOLK));
        assert_eq!(eight.players_mask(), u8::MAX);
        assert!(Stances::default().hostile(TITAN_SPAWN, GRUBFOLK));
        assert_eq!(Stances::default().players_mask(), u8::MAX);
    }

    #[test]
    fn a_party_hands_its_army_to_an_ally_and_takes_it_back() {
        let mut s = Stances::from_teams(&[0, 1, 0, 1]);
        assert!(s.can_command(0, 0));
        assert!(!s.can_command(2, 0));
        let hash = |s: &Stances| {
            let mut h = StateHasher::new();
            s.hash_into(&mut h);
            h.finish()
        };
        let untouched = hash(&s);
        assert_eq!(untouched, hash(&Stances::default()));
        // Not to an enemy, nor to a party past the table.
        assert!(!s.hand_over(0, 1));
        assert!(!s.hand_over(0, MAX_PARTIES as PlayerId));
        assert!(s.hand_over(0, 2));
        assert!(s.can_command(2, 0));
        assert!(!s.can_command(0, 0));
        assert_eq!(s.commander(0), 2);
        assert_ne!(hash(&s), untouched);
        assert!(s.hand_over(0, 0));
        assert!(s.can_command(0, 0));
        assert_eq!(hash(&s), untouched);
    }

    #[test]
    fn armies_handed_to_a_party_that_is_out_go_back() {
        let mut s = Stances::from_teams(&[0, 1, 0, 1]);
        assert!(s.hand_over(0, 2));
        assert!(s.hand_over(1, 3));
        s.take_back_from(1 << 2);
        assert_eq!(s.commander(0), 0);
        assert_eq!(s.commander(1), 3);
    }
}
