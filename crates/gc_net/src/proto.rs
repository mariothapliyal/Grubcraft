//! What travels between machines: the packet framing and every message of
//! the lobby and the match (docs/11-networking.md, "Session flow").
//!
//! A packet is a 4-byte header (`GC`, protocol, kind) and then either a
//! discovery query, a discovery beacon, or a link packet carrying reliable
//! messages (see [`crate::link`]).

use gc_sim::PlayerCommand;
use gc_ui::lobby::{
    Budget, Faction, FogSetting, GameMode, LobbySettings, MAX_ARMY, MAX_PLAYERS, MapSize, OnDrop,
    RoundOne, SiegeClock, SiegeFortress, Slot, SlotEdit, SlotKind, Tempo, TimeOfDay, Victory,
    WeatherSetting, YearSetting, maps_for,
};
use gc_ui::omens::OmenSetting;

use crate::wire::{Reader, Writer, read_player_commands, write_player_commands};

/// Bumped whenever any message changes shape. Machines on different
/// protocols cannot talk; the joiner is told which build the host runs.
// scripts/rules-bump.py reads and sets this line as written.
pub const PROTOCOL: u8 = 75;

const MAGIC: [u8; 2] = *b"GC";

/// Packets stay under this size, which crosses any network unfragmented.
pub const MAX_PACKET: usize = 1200;

/// The largest single message; a link packet's header fits beside it.
pub const MAX_MESSAGE: usize = 1100;

/// Names longer than this are cut, so lobby messages stay small.
pub const MAX_NAME: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// "Any games here?", broadcast by the Join screen.
    Query = 0,
    /// A host's answer to a query.
    Beacon = 1,
    /// Reliable messages between a host and one of its players.
    Link = 2,
    /// A host that cannot speak the joiner's protocol says so, in a form
    /// every protocol version reads: the host's build as a string.
    WrongProtocol = 3,
    /// A joiner's public key, to begin securing the link
    /// ([`crate::crypt`]).
    Hi = 4,
    /// The host's public key in answer.
    KeyReply = 5,
    /// The host could not open a joiner's packets: the password differs.
    /// Carries whether the lobby has a password.
    WrongPassword = 6,
}

/// Bytes in a packet header: `GC`, the protocol and the kind.
pub const HEADER_LEN: usize = 4;

pub fn header(w: &mut Writer, kind: Kind) {
    w.buf.extend_from_slice(&MAGIC);
    w.u8(PROTOCOL);
    w.u8(kind as u8);
}

/// Checks the magic and returns the packet's protocol and kind.
pub fn read_header(r: &mut Reader) -> Option<(u8, u8)> {
    if r.take(2)? != MAGIC {
        return None;
    }
    Some((r.u8()?, r.u8()?))
}

/// What a host says about its lobby to the Join screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beacon {
    pub host: String,
    pub map: String,
    pub players: u8,
    pub max_players: u8,
    pub version: String,
    /// Whether the match has started (then it can't be joined).
    pub playing: bool,
    /// Whether it is a saved match waiting for those who played it.
    pub saved: bool,
    /// Whether joining needs a password.
    pub locked: bool,
}

impl Beacon {
    pub fn write(&self, w: &mut Writer) {
        w.str(&self.host);
        w.str(&self.map);
        w.u8(self.players);
        w.u8(self.max_players);
        w.str(&self.version);
        w.bool(self.playing);
        w.bool(self.saved);
        w.bool(self.locked);
    }

    pub fn read(r: &mut Reader) -> Option<Beacon> {
        Some(Beacon {
            host: r.str()?,
            map: r.str()?,
            players: r.u8()?,
            max_players: r.u8()?,
            version: r.str()?,
            playing: r.bool()?,
            saved: r.bool()?,
            locked: r.bool()?,
        })
    }
}

/// The lobby as the host sends it: everything but who is reading it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LobbyWire {
    pub slots: [Slot; MAX_PLAYERS],
    pub settings: LobbySettings,
    pub host_version: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    /// Joiner → host: who I am.
    Hello {
        version: String,
        data_hash: u64,
        name: String,
        faction: Faction,
        color: u8,
        /// The [`Msg::Start`] pass of the match I want back into, or 0.
        pass: u128,
    },
    /// Host → joiner: you're in, in this slot.
    Welcome { slot: u8 },
    /// Host → joiner: you can't join (full, playing, different data).
    Refuse { reason: String },
    /// Host → everyone: the lobby changed.
    Lobby(Box<LobbyWire>),
    /// Player → host: change a slot (checked by the host).
    Edit { slot: u8, edit: SlotEdit },
    /// Host → everyone: the match begins. `players` are the occupied slots
    /// in order; `you` is the reader's position among them. Every machine
    /// builds the same map and world from the settings' map seed;
    /// `map_hash` lets each check its map came out identical to the host's.
    Start {
        map_hash: u64,
        settings: LobbySettings,
        players: Vec<Slot>,
        you: u8,
        input_delay: u8,
        /// The reader's way back into their place, from any address.
        pass: u128,
        /// Names the match ([`gc_ui::lobby::MatchStart::id`]).
        id: u64,
    },
    /// Player → host: my world is built (or why it could not be).
    Loaded { error: Option<String> },
    /// Host → everyone: the commands for one turn, in the order to apply them.
    /// With `more`, the turn has others too, in the next one of these.
    Bundle {
        turn: u32,
        commands: Vec<PlayerCommand>,
        more: bool,
    },
    /// Player → host: my orders, to be put in a coming turn.
    Orders { commands: Vec<PlayerCommand> },
    /// Player → host: my world's state hash after `tick` ticks.
    Hash { tick: u32, hash: u64 },
    /// Host → everyone: something to show the players.
    Notice { text: String },
    /// Either way: I'm leaving, and why.
    Bye { reason: String },
    /// Host → everyone: orders now land this many turns after they reach
    /// the host (it adapts to the slowest connection).
    Delay { turns: u8 },
    /// Host → everyone: the match is paused while `who` reconnects, for
    /// at most `seconds` more ([`NO_HURRY`]: for as long as it takes). An
    /// empty `who` means it carries on.
    Wait { who: String, seconds: u16 },
    /// Host → everyone: a player's world stopped matching the host's at
    /// `tick`; everyone saves a desync report.
    Desync { tick: u32 },
    /// Player → host: a chat line, for my team or for everyone.
    Chat { team: bool, text: String },
    /// Host → the players it is for: player `from` said this.
    Said { from: u8, team: bool, text: String },
    /// Player → host: a ping of `kind` ([`crate::PingKind`]) at a point on
    /// the map, in sixteenths of a tile.
    Ping { kind: u8, x: u32, y: u32 },
    /// Host → the pinger's allies: player `from` pinged there.
    Pinged { from: u8, kind: u8, x: u32, y: u32 },
    /// Player → host: start my team's surrender vote, or vote in it.
    Surrender { yes: bool },
    /// Host → a team: its surrender vote as it stands. `by` is the player
    /// who called it ([`NOBODY`] once it is over), `yes` the players who
    /// have said yes (a bit each), `needed` how many must, and `seconds`
    /// how long is left.
    Vote {
        by: u8,
        yes: u8,
        needed: u8,
        seconds: u16,
    },
    /// Player → host: pause the match (`on`), or carry on.
    Pause { on: bool },
    /// Host → everyone: the match is paused by player `who` ([`NOBODY`]
    /// when it carries on) for at most `seconds` more; the reader has
    /// `yours` pauses left.
    Hold { who: u8, seconds: u16, yours: u8 },
    /// Host → player: the match is over and everyone is back in the lobby
    /// for the next round (a Siege played on both sides), the reader in
    /// lobby slot `slot`. The new lobby follows.
    Reopen { slot: u8 },
}

/// A player number that is nobody: no vote, no pause.
pub const NOBODY: u8 = u8::MAX;
/// [`Msg::Wait`]'s seconds when the match waits for as long as it takes.
pub const NO_HURRY: u16 = u16::MAX;

fn write_pass(w: &mut Writer, pass: u128) {
    w.u64(pass as u64);
    w.u64((pass >> 64) as u64);
}

fn read_pass(r: &mut Reader) -> Option<u128> {
    Some(u128::from(r.u64()?) | u128::from(r.u64()?) << 64)
}

fn write_slot(w: &mut Writer, s: &Slot) {
    w.u8(match s.kind {
        SlotKind::Open => 0,
        SlotKind::Human => 1,
        SlotKind::Ai => 2,
    });
    w.str(&s.name);
    w.u8(s.faction.index() as u8);
    w.u8(s.color);
    w.u8(s.team);
    w.bool(s.ready);
    w.str(&s.version);
    w.u8(s.ai_level);
    write_army(w, &s.army);
}

fn write_army(w: &mut Writer, army: &[u16]) {
    w.var(army.len() as u64);
    for &u in army {
        w.var(u64::from(u));
    }
}

fn read_army(r: &mut Reader) -> Option<Vec<u16>> {
    let n: usize = r.var_as()?;
    if n > MAX_ARMY {
        return None;
    }
    (0..n).map(|_| r.var_as()).collect()
}

fn read_faction(r: &mut Reader) -> Option<Faction> {
    Faction::from_u8(r.u8()?)
}

/// Which slot of the lobby a message is about.
fn read_seat(r: &mut Reader) -> Option<u8> {
    r.u8().filter(|&s| usize::from(s) < MAX_PLAYERS)
}

fn read_slot(r: &mut Reader) -> Option<Slot> {
    Some(Slot {
        kind: match r.u8()? {
            0 => SlotKind::Open,
            1 => SlotKind::Human,
            2 => SlotKind::Ai,
            _ => return None,
        },
        // The host cuts these; a changed host's might not be.
        name: short_name(&r.str()?),
        faction: read_faction(r)?,
        color: r.u8()?,
        team: r.u8().filter(|&t| usize::from(t) < MAX_PLAYERS)?,
        ready: r.bool()?,
        version: short_name(&r.str()?),
        ai_level: r.u8()?,
        army: read_army(r)?,
    })
}

fn write_settings(w: &mut Writer, s: &LobbySettings) {
    w.var(s.map as u64);
    w.u64(s.map_seed);
    w.u8(GameMode::ALL.iter().position(|&m| m == s.mode).unwrap_or(0) as u8);
    w.u8(Tempo::ALL.iter().position(|&t| t == s.tempo).unwrap_or(0) as u8);
    w.u8(OnDrop::ALL
        .iter()
        .position(|&d| d == s.on_drop)
        .unwrap_or(0) as u8);
    w.u8(Budget::ALL.iter().position(|&b| b == s.budget).unwrap_or(0) as u8);
    w.bool(s.champions);
    w.u8(Victory::ALL
        .iter()
        .position(|&v| v == s.victory)
        .unwrap_or(0) as u8);
    w.u8(MapSize::ALL
        .iter()
        .position(|&z| z == s.map_size)
        .unwrap_or(0) as u8);
    w.u8(TimeOfDay::ALL
        .iter()
        .position(|&t| t == s.time_of_day)
        .unwrap_or(0) as u8);
    w.u8(WeatherSetting::ALL
        .iter()
        .position(|&t| t == s.weather)
        .unwrap_or(0) as u8);
    w.u8(YearSetting::ALL
        .iter()
        .position(|&y| y == s.seasons)
        .unwrap_or(0) as u8);
    w.bool(s.titan_events);
    w.u8(FogSetting::ALL
        .iter()
        .position(|&f| f == s.gut_fog)
        .unwrap_or(0) as u8);
    w.u8(OmenSetting::ALL
        .iter()
        .position(|&o| o == s.omen)
        .unwrap_or(0) as u8);
    w.u8(SiegeClock::ALL
        .iter()
        .position(|&c| c == s.siege_clock)
        .unwrap_or(0) as u8);
    w.u8(SiegeFortress::ALL
        .iter()
        .position(|&f| f == s.siege_fortress)
        .unwrap_or(0) as u8);
    w.bool(s.play_both);
    // Round 1's result: none (round 1), or the keep not taken or its
    // time, then who attacked and how many played.
    match s.first_round {
        None => w.u8(0),
        Some(r) => {
            match r.keep {
                None => w.u8(1),
                Some(secs) => {
                    w.u8(2);
                    w.var(u64::from(secs));
                }
            }
            w.u8(r.attackers);
            w.u8(r.players);
        }
    }
}

fn read_settings(r: &mut Reader) -> Option<LobbySettings> {
    Some(LobbySettings {
        map: r.var_as()?,
        map_seed: r.u64()?,
        mode: *GameMode::ALL.get(r.u8()? as usize)?,
        tempo: *Tempo::ALL.get(r.u8()? as usize)?,
        on_drop: *OnDrop::ALL.get(r.u8()? as usize)?,
        budget: *Budget::ALL.get(r.u8()? as usize)?,
        champions: r.bool()?,
        victory: *Victory::ALL.get(r.u8()? as usize)?,
        map_size: *MapSize::ALL.get(r.u8()? as usize)?,
        time_of_day: *TimeOfDay::ALL.get(r.u8()? as usize)?,
        weather: *WeatherSetting::ALL.get(r.u8()? as usize)?,
        seasons: *YearSetting::ALL.get(r.u8()? as usize)?,
        titan_events: r.bool()?,
        gut_fog: *FogSetting::ALL.get(r.u8()? as usize)?,
        omen: *OmenSetting::ALL.get(r.u8()? as usize)?,
        siege_clock: *SiegeClock::ALL.get(r.u8()? as usize)?,
        siege_fortress: *SiegeFortress::ALL.get(r.u8()? as usize)?,
        play_both: r.bool()?,
        first_round: match r.u8()? {
            0 => None,
            tag @ (1 | 2) => Some(RoundOne {
                keep: if tag == 2 { Some(r.var_as()?) } else { None },
                attackers: r.u8()?,
                players: r.u8()?,
            }),
            _ => return None,
        },
    })
}

fn write_edit(w: &mut Writer, e: &SlotEdit) {
    match *e {
        SlotEdit::Faction(f) => {
            w.u8(0);
            w.u8(f.index() as u8);
        }
        SlotEdit::Color(c) => {
            w.u8(1);
            w.u8(c);
        }
        SlotEdit::Team(t) => {
            w.u8(2);
            w.u8(t);
        }
        SlotEdit::Ready(b) => {
            w.u8(3);
            w.bool(b);
        }
        SlotEdit::Kind(k) => {
            w.u8(4);
            w.u8(match k {
                SlotKind::Open => 0,
                SlotKind::Human => 1,
                SlotKind::Ai => 2,
            });
        }
        SlotEdit::AiLevel(l) => {
            w.u8(5);
            w.u8(l);
        }
        SlotEdit::Army(ref army) => {
            w.u8(6);
            write_army(w, army);
        }
    }
}

fn read_edit(r: &mut Reader) -> Option<SlotEdit> {
    Some(match r.u8()? {
        0 => SlotEdit::Faction(read_faction(r)?),
        1 => SlotEdit::Color(r.u8()?),
        2 => SlotEdit::Team(r.u8()?),
        3 => SlotEdit::Ready(r.bool()?),
        4 => SlotEdit::Kind(match r.u8()? {
            0 => SlotKind::Open,
            1 => SlotKind::Human,
            2 => SlotKind::Ai,
            _ => return None,
        }),
        5 => SlotEdit::AiLevel(r.u8()?),
        6 => SlotEdit::Army(read_army(r)?),
        _ => return None,
    })
}

impl Msg {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::new();
        match self {
            Msg::Hello {
                version,
                data_hash,
                name,
                faction,
                color,
                pass,
            } => {
                w.u8(0);
                w.str(version);
                w.u64(*data_hash);
                w.str(name);
                w.u8(faction.index() as u8);
                w.u8(*color);
                write_pass(&mut w, *pass);
            }
            Msg::Welcome { slot } => {
                w.u8(1);
                w.u8(*slot);
            }
            Msg::Refuse { reason } => {
                w.u8(2);
                w.str(reason);
            }
            Msg::Lobby(l) => {
                w.u8(3);
                for s in &l.slots {
                    write_slot(&mut w, s);
                }
                write_settings(&mut w, &l.settings);
                w.str(&l.host_version);
            }
            Msg::Edit { slot, edit } => {
                w.u8(4);
                w.u8(*slot);
                write_edit(&mut w, edit);
            }
            Msg::Start {
                map_hash,
                settings,
                players,
                you,
                input_delay,
                pass,
                id,
            } => {
                w.u8(5);
                w.u64(*map_hash);
                write_settings(&mut w, settings);
                w.var(players.len() as u64);
                for s in players {
                    write_slot(&mut w, s);
                }
                w.u8(*you);
                w.u8(*input_delay);
                write_pass(&mut w, *pass);
                w.u64(*id);
            }
            Msg::Loaded { error } => {
                w.u8(6);
                match error {
                    None => w.bool(false),
                    Some(e) => {
                        w.bool(true);
                        w.str(e);
                    }
                }
            }
            Msg::Bundle {
                turn,
                commands,
                more,
            } => {
                w.u8(7);
                w.var(u64::from(*turn));
                w.bool(*more);
                write_player_commands(&mut w, commands);
            }
            Msg::Orders { commands } => {
                w.u8(8);
                write_player_commands(&mut w, commands);
            }
            Msg::Hash { tick, hash } => {
                w.u8(9);
                w.var(u64::from(*tick));
                w.u64(*hash);
            }
            Msg::Notice { text } => {
                w.u8(10);
                w.str(text);
            }
            Msg::Bye { reason } => {
                w.u8(11);
                w.str(reason);
            }
            Msg::Delay { turns } => {
                w.u8(12);
                w.u8(*turns);
            }
            Msg::Wait { who, seconds } => {
                w.u8(13);
                w.str(who);
                w.var(u64::from(*seconds));
            }
            Msg::Desync { tick } => {
                w.u8(14);
                w.var(u64::from(*tick));
            }
            Msg::Chat { team, text } => {
                w.u8(15);
                w.bool(*team);
                w.str(text);
            }
            Msg::Said { from, team, text } => {
                w.u8(16);
                w.u8(*from);
                w.bool(*team);
                w.str(text);
            }
            Msg::Ping { kind, x, y } => {
                w.u8(17);
                w.u8(*kind);
                w.var(u64::from(*x));
                w.var(u64::from(*y));
            }
            Msg::Pinged { from, kind, x, y } => {
                w.u8(18);
                w.u8(*from);
                w.u8(*kind);
                w.var(u64::from(*x));
                w.var(u64::from(*y));
            }
            Msg::Surrender { yes } => {
                w.u8(19);
                w.bool(*yes);
            }
            Msg::Vote {
                by,
                yes,
                needed,
                seconds,
            } => {
                w.u8(20);
                w.u8(*by);
                w.u8(*yes);
                w.u8(*needed);
                w.var(u64::from(*seconds));
            }
            Msg::Pause { on } => {
                w.u8(21);
                w.bool(*on);
            }
            Msg::Hold {
                who,
                seconds,
                yours,
            } => {
                w.u8(22);
                w.u8(*who);
                w.var(u64::from(*seconds));
                w.u8(*yours);
            }
            Msg::Reopen { slot } => {
                w.u8(23);
                w.u8(*slot);
            }
        }
        w.buf
    }

    pub fn decode(bytes: &[u8]) -> Option<Msg> {
        let mut r = Reader::new(bytes);
        let msg = match r.u8()? {
            0 => Msg::Hello {
                version: r.str()?,
                data_hash: r.u64()?,
                name: r.str()?,
                faction: read_faction(&mut r)?,
                color: r.u8()?,
                pass: read_pass(&mut r)?,
            },
            1 => Msg::Welcome {
                slot: read_seat(&mut r)?,
            },
            2 => Msg::Refuse { reason: r.str()? },
            3 => Msg::Lobby(Box::new(LobbyWire {
                slots: (0..MAX_PLAYERS)
                    .map(|_| read_slot(&mut r))
                    .collect::<Option<Vec<_>>>()?
                    .try_into()
                    .ok()?,
                settings: read_settings(&mut r)?,
                host_version: r.str()?,
            })),
            4 => Msg::Edit {
                slot: read_seat(&mut r)?,
                edit: read_edit(&mut r)?,
            },
            5 => {
                let map_hash = r.u64()?;
                // A lobby may list a map another build lacks (the version
                // line stops it starting); a match must be on one we have.
                let settings = read_settings(&mut r).filter(|s| s.map < maps_for(s.mode).len())?;
                let n = r.var_as::<usize>()?;
                if n > settings.max_players() {
                    return None;
                }
                let mut players = Vec::with_capacity(n);
                for _ in 0..n {
                    players.push(read_slot(&mut r)?);
                }
                Msg::Start {
                    map_hash,
                    settings,
                    you: r.u8().filter(|&you| usize::from(you) < players.len())?,
                    players,
                    input_delay: r.u8()?,
                    pass: read_pass(&mut r)?,
                    id: r.u64()?,
                }
            }
            6 => Msg::Loaded {
                error: if r.bool()? { Some(r.str()?) } else { None },
            },
            7 => Msg::Bundle {
                turn: r.var_as()?,
                more: r.bool()?,
                commands: read_player_commands(&mut r)?,
            },
            8 => Msg::Orders {
                commands: read_player_commands(&mut r)?,
            },
            9 => Msg::Hash {
                tick: r.var_as()?,
                hash: r.u64()?,
            },
            10 => Msg::Notice { text: r.str()? },
            11 => Msg::Bye { reason: r.str()? },
            12 => Msg::Delay { turns: r.u8()? },
            13 => Msg::Wait {
                who: r.str()?,
                seconds: r.var_as()?,
            },
            14 => Msg::Desync { tick: r.var_as()? },
            15 => Msg::Chat {
                team: r.bool()?,
                text: r.str()?,
            },
            16 => Msg::Said {
                from: r.u8()?,
                team: r.bool()?,
                text: r.str()?,
            },
            17 => Msg::Ping {
                kind: r.u8()?,
                x: r.var_as()?,
                y: r.var_as()?,
            },
            18 => Msg::Pinged {
                from: r.u8()?,
                kind: r.u8()?,
                x: r.var_as()?,
                y: r.var_as()?,
            },
            19 => Msg::Surrender { yes: r.bool()? },
            20 => Msg::Vote {
                by: r.u8()?,
                yes: r.u8()?,
                needed: r.u8()?,
                seconds: r.var_as()?,
            },
            21 => Msg::Pause { on: r.bool()? },
            22 => Msg::Hold {
                who: r.u8()?,
                seconds: r.var_as()?,
                yours: r.u8()?,
            },
            23 => Msg::Reopen {
                slot: read_seat(&mut r)?,
            },
            _ => return None,
        };
        r.is_empty().then_some(msg)
    }
}

/// `name` cut to [`MAX_NAME`] bytes on a character boundary.
pub fn short_name(name: &str) -> String {
    let mut end = name.len().min(MAX_NAME);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_fixed::{Angle, Fx, FxVec2};
    use gc_sim::{Command, RegimentHandle};
    use gc_ui::lobby::{CONQUEST_MAPS, MAPS};

    fn round_trip(m: Msg) {
        let bytes = m.encode();
        assert!(bytes.len() <= MAX_MESSAGE);
        assert_eq!(Msg::decode(&bytes), Some(m.clone()), "{m:?}");
        // Cut short, it is rejected rather than misread.
        if !bytes.is_empty() {
            assert_eq!(Msg::decode(&bytes[..bytes.len() - 1]), None, "{m:?}");
        }
        // Damaged anywhere, it never panics (it may still read as
        // something: links check what arrives, not this).
        for i in 0..bytes.len() {
            for flip in [0x01, 0x80, 0xff] {
                let mut bad = bytes.clone();
                bad[i] ^= flip;
                let _ = Msg::decode(&bad);
            }
        }
    }

    #[test]
    fn garbage_never_panics() {
        let mut seed = 0x9e37_79b9u32;
        for len in 0..400 {
            let bytes: Vec<u8> = (0..len)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    seed as u8
                })
                .collect();
            let _ = Msg::decode(&bytes);
            let _ = Beacon::read(&mut Reader::new(&bytes));
            let _ = read_header(&mut Reader::new(&bytes));
        }
    }

    #[test]
    fn every_message_round_trips() {
        let mut slots: [Slot; MAX_PLAYERS] = std::array::from_fn(Slot::open);
        slots[0] = Slot {
            kind: SlotKind::Human,
            name: "Mario".into(),
            ready: true,
            version: "0.1.0 abc".into(),
            ..Slot::open(0)
        };
        slots[2].kind = SlotKind::Ai;
        // The biggest armies, the longest names and builds, all six slots
        // full: still one message.
        for (i, s) in slots.iter_mut().enumerate() {
            s.army = (0..MAX_ARMY as u16).map(|u| u * 300 + i as u16).collect();
            s.name = "é".repeat(MAX_NAME / 2);
            s.version = "v".repeat(MAX_NAME);
        }
        let grand = LobbySettings {
            budget: Budget::GrandBattle,
            ..LobbySettings::default()
        };
        round_trip(Msg::Hello {
            version: "0.1.0".into(),
            data_hash: 0xdead_beef_0123_4567,
            name: "Alex".into(),
            faction: Faction::Choir,
            color: 3,
            pass: u128::MAX - 5,
        });
        round_trip(Msg::Welcome { slot: 2 });
        round_trip(Msg::Refuse {
            reason: "full".into(),
        });
        round_trip(Msg::Lobby(Box::new(LobbyWire {
            slots: slots.clone(),
            settings: grand.clone(),
            host_version: "0.1.0".into(),
        })));
        for edit in [
            SlotEdit::Faction(Faction::Brood),
            SlotEdit::Color(2),
            SlotEdit::Team(1),
            SlotEdit::Ready(true),
            SlotEdit::Kind(SlotKind::Ai),
            SlotEdit::AiLevel(2),
            SlotEdit::Army(vec![0, 4, 4, 1000]),
        ] {
            let bytes = Msg::Edit { slot: 1, edit }.encode();
            // SlotEdit has no PartialEq; compare the bytes.
            assert_eq!(Msg::decode(&bytes).map(|m| m.encode()), Some(bytes));
        }
        // Places and maps out of range are refused, so a bad host can't
        // send a joiner indexing past the lobby's lists.
        let refused = [
            Msg::Welcome {
                slot: MAX_PLAYERS as u8,
            },
            Msg::Reopen {
                slot: MAX_PLAYERS as u8,
            },
            Msg::Reopen { slot: u8::MAX },
            Msg::Start {
                map_hash: 0,
                settings: grand.clone(),
                players: slots[..2].to_vec(),
                you: 2,
                input_delay: 2,
                pass: 1 << 90,
                id: 1 << 60,
            },
            Msg::Start {
                map_hash: 0,
                settings: LobbySettings {
                    map: MAPS.len(),
                    ..grand.clone()
                },
                players: slots.to_vec(),
                you: 1,
                input_delay: 2,
                pass: 1 << 90,
                id: 1 << 60,
            },
            Msg::Start {
                map_hash: 0,
                settings: LobbySettings {
                    mode: GameMode::Conquest,
                    map: CONQUEST_MAPS.len(),
                    ..grand.clone()
                },
                players: slots.to_vec(),
                you: 1,
                input_delay: 2,
                pass: 1 << 90,
                id: 1 << 60,
            },
            // More players than Ribcage Pass has starts.
            Msg::Start {
                map_hash: 0,
                settings: LobbySettings {
                    mode: GameMode::Conquest,
                    map: 0,
                    ..grand.clone()
                },
                players: slots[..3].to_vec(),
                you: 1,
                input_delay: 2,
                pass: 1 << 90,
                id: 1 << 60,
            },
        ];
        for m in refused {
            assert_eq!(Msg::decode(&m.encode()), None, "{m:?}");
        }
        round_trip(Msg::Start {
            map_hash: u64::MAX,
            settings: LobbySettings {
                mode: GameMode::Conquest,
                map: 1,
                tempo: Tempo::Epic,
                victory: Victory::Heart,
                ..grand.clone()
            },
            players: slots[..4].to_vec(),
            you: 1,
            input_delay: 2,
            pass: 1 << 90,
            id: 9,
        });
        round_trip(Msg::Start {
            map_hash: u64::MAX,
            settings: grand,
            players: slots.to_vec(),
            you: 1,
            input_delay: 2,
            pass: 1 << 90,
            id: 9,
        });
        round_trip(Msg::Loaded { error: None });
        round_trip(Msg::Loaded {
            error: Some("map".into()),
        });
        round_trip(Msg::Bundle {
            turn: 123_456,
            more: true,
            commands: vec![PlayerCommand {
                player: 1,
                command: Command::MoveTo {
                    regiment: RegimentHandle {
                        index: 5,
                        generation: 1,
                    },
                    target: FxVec2 {
                        x: Fx::from_raw(100),
                        y: Fx::from_raw(-100),
                    },
                    facing: Some(Angle(9)),
                    files: 8,
                    pace: Fx::ZERO,
                    brigade: 0,
                },
            }],
        });
        round_trip(Msg::Orders { commands: vec![] });
        round_trip(Msg::Hash { tick: 10, hash: 99 });
        round_trip(Msg::Notice { text: "hi".into() });
        round_trip(Msg::Delay { turns: 3 });
        round_trip(Msg::Wait {
            who: "Alex".into(),
            seconds: 90,
        });
        round_trip(Msg::Desync { tick: 1230 });
        round_trip(Msg::Chat {
            team: true,
            text: "flank left".into(),
        });
        round_trip(Msg::Said {
            from: 2,
            team: false,
            text: "gg".into(),
        });
        round_trip(Msg::Ping {
            kind: 1,
            x: 4096,
            y: 77,
        });
        round_trip(Msg::Pinged {
            from: 3,
            kind: 4,
            x: 0,
            y: 9000,
        });
        round_trip(Msg::Surrender { yes: false });
        round_trip(Msg::Vote {
            by: 1,
            yes: 0b101,
            needed: 3,
            seconds: 30,
        });
        round_trip(Msg::Pause { on: true });
        round_trip(Msg::Hold {
            who: NOBODY,
            seconds: 0,
            yours: 2,
        });
        round_trip(Msg::Reopen { slot: 3 });
        round_trip(Msg::Bye {
            reason: "bye".into(),
        });
    }

    #[test]
    fn the_settings_carry_which_victories_count() {
        for victory in Victory::ALL {
            let settings = LobbySettings {
                mode: GameMode::Conquest,
                victory,
                ..LobbySettings::default()
            };
            let mut w = Writer::new();
            write_settings(&mut w, &settings);
            // The victory comes before the map size and the light; a
            // stranger's is refused.
            let mut r = Reader::new(&w.buf);
            assert_eq!(read_settings(&mut r), Some(settings));
            assert!(r.is_empty());
            let mut bad = w.buf.clone();
            let at = bad.len() - 12;
            bad[at] = Victory::ALL.len() as u8;
            assert_eq!(read_settings(&mut Reader::new(&bad)), None);
        }
    }

    #[test]
    fn the_settings_carry_the_time_of_day() {
        for time_of_day in TimeOfDay::ALL {
            let settings = LobbySettings {
                time_of_day,
                ..LobbySettings::default()
            };
            let mut w = Writer::new();
            write_settings(&mut w, &settings);
            let mut r = Reader::new(&w.buf);
            assert_eq!(read_settings(&mut r), Some(settings));
            assert!(r.is_empty());
            // The light is tenth from the end; a stranger's is
            // refused.
            let mut bad = w.buf.clone();
            let at = bad.len() - 10;
            bad[at] = TimeOfDay::ALL.len() as u8;
            assert_eq!(read_settings(&mut Reader::new(&bad)), None);
        }
    }

    #[test]
    fn the_settings_carry_the_weather() {
        for weather in WeatherSetting::ALL {
            let settings = LobbySettings {
                weather,
                ..LobbySettings::default()
            };
            let mut w = Writer::new();
            write_settings(&mut w, &settings);
            let mut r = Reader::new(&w.buf);
            assert_eq!(read_settings(&mut r), Some(settings));
            assert!(r.is_empty());
            // The weather is ninth from the end; a stranger's is refused.
            let mut bad = w.buf.clone();
            let at = bad.len() - 9;
            bad[at] = WeatherSetting::ALL.len() as u8;
            assert_eq!(read_settings(&mut Reader::new(&bad)), None);
        }
    }

    #[test]
    fn the_settings_carry_the_seasons() {
        for seasons in YearSetting::ALL {
            let settings = LobbySettings {
                mode: GameMode::Conquest,
                seasons,
                ..LobbySettings::default()
            };
            let mut w = Writer::new();
            write_settings(&mut w, &settings);
            let mut r = Reader::new(&w.buf);
            assert_eq!(read_settings(&mut r), Some(settings));
            assert!(r.is_empty());
            // The seasons are eighth from the end; a stranger's is refused.
            let mut bad = w.buf.clone();
            let at = bad.len() - 8;
            bad[at] = YearSetting::ALL.len() as u8;
            assert_eq!(read_settings(&mut Reader::new(&bad)), None);
        }
    }

    #[test]
    fn the_settings_carry_the_omen() {
        for omen in OmenSetting::ALL {
            let sent = LobbySettings {
                omen,
                ..LobbySettings::default()
            };
            let mut w = Writer::new();
            write_settings(&mut w, &sent);
            assert_eq!(read_settings(&mut Reader::new(&w.buf)), Some(sent));
        }
    }

    #[test]
    fn the_settings_carry_titan_events_and_gut_fog() {
        for titan_events in [true, false] {
            for gut_fog in FogSetting::ALL {
                let settings = LobbySettings {
                    mode: GameMode::Conquest,
                    titan_events,
                    gut_fog,
                    ..LobbySettings::default()
                };
                let mut w = Writer::new();
                write_settings(&mut w, &settings);
                let mut r = Reader::new(&w.buf);
                assert_eq!(read_settings(&mut r), Some(settings));
                assert!(r.is_empty());
                // The fog is sixth from the end; a stranger's is refused.
                let mut bad = w.buf.clone();
                let at = bad.len() - 6;
                bad[at] = FogSetting::ALL.len() as u8;
                assert_eq!(read_settings(&mut Reader::new(&bad)), None);
            }
        }
    }

    #[test]
    fn the_settings_carry_the_siege_clock_and_play_both_sides() {
        let one = |keep| {
            Some(RoundOne {
                keep,
                attackers: 0b101,
                players: 5,
            })
        };
        let rounds = [
            (false, None),
            (true, None),
            (true, one(None)),
            (true, one(Some(437))),
            (true, one(Some(100_000))),
        ];
        for siege_clock in SiegeClock::ALL {
            for siege_fortress in SiegeFortress::ALL {
                for (play_both, first_round) in rounds {
                    let settings = LobbySettings {
                        mode: GameMode::Siege,
                        siege_clock,
                        siege_fortress,
                        play_both,
                        first_round,
                        ..LobbySettings::default()
                    };
                    let mut w = Writer::new();
                    write_settings(&mut w, &settings);
                    let mut r = Reader::new(&w.buf);
                    assert_eq!(read_settings(&mut r), Some(settings));
                    assert!(r.is_empty());
                }
            }
        }
        // Cut short, with a stranger's clock or a stranger's round, the
        // settings are refused.
        let settings = LobbySettings {
            first_round: one(Some(437)),
            ..LobbySettings::default()
        };
        let mut w = Writer::new();
        write_settings(&mut w, &settings);
        let short = &w.buf[..w.buf.len() - 1];
        assert_eq!(read_settings(&mut Reader::new(short)), None);
        // Who attacked and how many, two bytes of seconds, the round's tag
        // and Play both sides: the fortress is seventh from the end and the
        // clock eighth.
        let mut bad = w.buf.clone();
        let at = bad.len() - 8;
        bad[at] = SiegeClock::ALL.len() as u8;
        assert_eq!(read_settings(&mut Reader::new(&bad)), None);
        let mut bad = w.buf.clone();
        let at = bad.len() - 7;
        bad[at] = SiegeFortress::ALL.len() as u8;
        assert_eq!(read_settings(&mut Reader::new(&bad)), None);
        let mut bad = w.buf.clone();
        let at = bad.len() - 5;
        bad[at] = 3;
        assert_eq!(read_settings(&mut Reader::new(&bad)), None);
    }

    #[test]
    fn an_oversized_army_is_refused() {
        let mut w = Writer::new();
        w.var(MAX_ARMY as u64 + 1);
        for _ in 0..=MAX_ARMY {
            w.var(0);
        }
        assert_eq!(read_army(&mut Reader::new(&w.buf)), None);
    }

    #[test]
    fn names_are_cut_on_a_character_boundary() {
        assert_eq!(short_name("Mario"), "Mario");
        let long = "é".repeat(20);
        let cut = short_name(&long);
        assert!(cut.len() <= MAX_NAME);
        assert_eq!(cut, "é".repeat(12));
    }

    #[test]
    fn a_lobby_with_long_names_is_read_with_them_cut() {
        let long = Slot {
            name: "n".repeat(400),
            version: "v".repeat(400),
            ..Slot::open(0)
        };
        let mut w = Writer::new();
        write_slot(&mut w, &long);
        let read = read_slot(&mut Reader::new(&w.buf)).expect("a slot");
        assert_eq!(read.name, "n".repeat(MAX_NAME));
        assert_eq!(read.version, "v".repeat(MAX_NAME));
    }

    #[test]
    fn reopen_rejects_out_of_bounds_slots() {
        assert_eq!(Msg::decode(&[23, MAX_PLAYERS as u8]), None);
        assert_eq!(Msg::decode(&[23, u8::MAX]), None);
        for slot in 0..MAX_PLAYERS as u8 {
            round_trip(Msg::Reopen { slot });
        }
    }
}
