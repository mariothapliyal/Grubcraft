//! [`Lan`]: hosting and joining over the local network, the lobby protocol,
//! and the host-sequenced lockstep turns of a match.

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs};
use std::time::{Duration, Instant};

use gc_sim::steering::Gait;
use gc_sim::{Command, PlayerCommand, PlayerId};
use gc_ui::lobby::{
    COLORS, DEFAULT_AI_LEVEL, DiscoveredGame, LobbySettings, LobbyState, MAX_ARMY, MAX_PLAYERS,
    MatchStart, NetError, NetEvent, Network, OnDrop, Profile, Slot, SlotEdit, SlotKind, apply_edit,
    plays_with, swap_sides,
};

use crate::crypt::{Cipher, KeyPair};
use crate::joincode;
use crate::kit::{
    self, Burst, CHAT_BURST, CHAT_WINDOW, Hold, HoldView, PAUSE_LONGEST, PAUSES_EACH, PING_BURST,
    PING_WINDOW, PingKind, VOTE_AGAIN_AFTER, VOTE_TIME, Vote, VoteView, clean_chat, name_of,
};
use crate::link::Link;
use crate::net::{Net, Socket, Udp};
use crate::proto::{
    Beacon, Kind, LobbyWire, MAX_MESSAGE, MAX_PACKET, Msg, NO_HURRY, NOBODY, PROTOCOL, header,
    read_header, short_name,
};
use crate::wire::{Reader, Writer, command_size};

/// The port a host listens on. A second game hosted on the same machine
/// takes the next one, up to [`PORTS`] of them.
pub const DEFAULT_PORT: u16 = 47_820;
pub const PORTS: u16 = 4;

/// One lockstep turn: one simulation tick.
pub const TURN: Duration = Duration::from_millis(1000 / gc_sim::TICKS_PER_SECOND as u64);

/// Turns between a command reaching the host and being simulated
/// everywhere (docs/11-networking.md, "Input delay") when a match starts:
/// 100 ms. From then on it follows how much the measured round trips
/// vary, between [`MIN_DELAY`] and [`MAX_DELAY`].
pub const INPUT_DELAY: u32 = 2;
pub const MIN_DELAY: u32 = 1;
pub const MAX_DELAY: u32 = 8;
/// Added to the most uneven link's jitter when choosing the delay, for the
/// host's own frame and the receiver's.
const DELAY_MARGIN: Duration = Duration::from_millis(10);
/// The delay is looked at again every this many turns (a second).
const DELAY_EVERY: u32 = 20;
/// It goes up a turn as soon as it is too short, and down a turn only
/// after being longer than needed this many looks in a row.
const DELAY_LOWER_AFTER: u32 = 3;

/// Players send the host a state hash every this many ticks.
pub const HASH_EVERY: u32 = 10;
/// The host keeps its own hashes for this many checks, so it can compare
/// a joiner's (a rejoiner's may be far behind). Desync reports keep each
/// system's hashes as far back (`gc_replay::SYSTEM_TRAIL`).
pub const HASHES_KEPT: usize = 256;

/// A player silent this long has lost the connection.
pub const PLAYER_TIMEOUT: Duration = Duration::from_secs(3);
/// Turns in a row a rejoining machine plays without falling behind before
/// it counts as caught up (two seconds).
pub const CAUGHT_UP_TURNS: u32 = 2 * gc_sim::TICKS_PER_SECOND;

/// A host silent this long has gone.
pub const HOST_TIMEOUT: Duration = Duration::from_secs(5);
/// With "Pause and wait", how long a match waits for a player who lost
/// the connection to come back, and a joiner for the host.
pub const RECONNECT_WAIT: Duration = Duration::from_secs(90);
/// How long the host waits for everyone to build their world.
pub const LOAD_TIMEOUT: Duration = Duration::from_secs(60);
/// How long Join waits for the host to answer.
pub const JOIN_TIMEOUT: Duration = Duration::from_secs(3);

const LOBBY_KEEPALIVE: Duration = Duration::from_millis(200);
const MATCH_KEEPALIVE: Duration = TURN;
const QUERY_EVERY: Duration = Duration::from_secs(1);
/// A joiner repeats its key until the host answers.
const HI_EVERY: Duration = Duration::from_millis(100);
const DISCOVERED_FOR: Duration = Duration::from_secs(3);
/// Joiners the host keeps keys for before they are let in; more Hi
/// packets are ignored until some are dropped.
const MAX_WAITING: usize = 8;
/// Wrong-password answers one address gets per GUESS_WINDOW; past that
/// its guesses go unanswered and it gets no new key exchange.
const MAX_GUESSES: usize = 5;
const GUESS_WINDOW: Duration = Duration::from_secs(60);
/// Commands per turn bundle are capped so a bundle fits a packet; the rest
/// go in the next turn.
const MAX_BUNDLE_BYTES: usize = 900;
/// The largest command a joiner may send: it has to fit a turn's message on
/// its own, whatever goes round it.
const MAX_COMMAND_BYTES: usize = MAX_MESSAGE - 16;
/// The most of a joiner's reason for not loading that the others are told.
const MAX_WHY_BYTES: usize = 200;
/// The most packets, and socket errors in a row, one [`Lan::pump`] takes: a
/// socket that keeps failing, or a flood, must not hold up the game.
const MAX_PUMP_PACKETS: usize = 4096;
const MAX_PUMP_ERRORS: usize = 32;
/// The most discovery packets, socket errors in a row, and tracked LAN games
/// one [`Lan::find`] takes: a beacon flood must not stall the Join screen or
/// grow memory without bound.
const MAX_FIND_PACKETS: usize = 256;
const MAX_FIND_ERRORS: usize = 32;
const MAX_FOUND_GAMES: usize = 64;
/// Most commands one joiner may have waiting for a turn; more are dropped.
/// A group order is one command per regiment, so this holds 16 orders to a
/// whole army, more than anyone gives while a match is paused for a player.
const MAX_QUEUED_ORDERS: usize = 16 * MAX_ARMY;
/// The turns come due on the host's clock whether or not its own game keeps
/// up, so that a hitch there (a second's worth of thinking, say) stops
/// nobody else: up to this many turns ahead of it. Then they wait for it,
/// and carry on from when it moves again.
const MAX_HOST_LAG: u32 = 20;
/// A host's game behind for longer than this is slow, not hitching. The
/// turns then keep no further ahead of it than [`SLOW_HOST_LAG`] until it
/// has caught up, or its orders would come that much later all match. (Any
/// closer, and a host that draws few frames a second, playing several turns
/// in each, would find too few of them ready and slow everyone down.)
const HITCH_LONGEST: Duration = Duration::from_secs(2);
const SLOW_HOST_LAG: u32 = 8;
/// A joiner without a turn for this long is told what it waits for.
const STARVED_AFTER: Duration = Duration::from_secs(1);
/// A player with more messages than this waiting (one catching up on a
/// whole match after rejoining) gets several packets a round, up to
/// [`CATCH_UP_BURST`].
const CATCH_UP_BACKLOG: usize = 32;
const CATCH_UP_BURST: usize = 24;
/// Bursts are at least this far apart (and a round trip), so the other
/// side's acknowledgement (sent at least every [`MATCH_KEEPALIVE`]) comes
/// back before the next.
const BURST_GAP: Duration = Duration::from_millis(60);

/// A joiner catches up as fast as it can once this many turns more than
/// the input delay are waiting (a rejoin, or a stall).
const CATCH_UP_AFTER: u32 = 8;
/// Every this many turns (two seconds) a joiner looks at the fewest turns
/// it had waiting meanwhile, and plays all but [`SPARE_KEPT`] of them (or
/// what the delay sets aside, if more) at twice the pace.
const SPARE_EVERY: u32 = 40;
const SPARE_KEPT: u32 = 1;
/// More spare turns than this waiting go at twice the pace at once,
/// without waiting for the next look.
const BACKLOG: u32 = 2;

/// What this machine runs, for the version gate and the map check.
#[derive(Clone, Debug)]
pub struct Identity {
    /// Shown in the lobby; must match the host's.
    pub version: String,
    /// Hash of the game data; a joiner whose data differs is refused.
    pub data_hash: u64,
    /// The fingerprint of the map a match with these settings and this
    /// many players is played on (its walkable ground), so a joiner whose
    /// map came out differently finds out before the match, not as a
    /// desync. The host works it out when the match starts.
    pub map_hash: fn(&LobbySettings, usize) -> u64,
}

/// Things that happen during a match, for the game to show.
#[derive(Clone, Debug, PartialEq)]
pub enum MatchEvent {
    /// A chat line from `player` (this machine's own lines too), for their
    /// team or for everyone.
    Chat {
        player: PlayerId,
        from: String,
        team: bool,
        text: String,
    },
    /// An ally (or this machine's player) pinged a point on the map, in
    /// tiles.
    Ping {
        player: PlayerId,
        from: String,
        kind: PingKind,
        at: [f32; 2],
    },
    /// On the host: a person pinged, whichever team they are on. For the
    /// computer players on their side, which think here and may answer
    /// ([`Lan::speak`]); never to show.
    Called {
        player: PlayerId,
        kind: PingKind,
        at: [f32; 2],
    },
    /// A line to show the players ("Alex lost connection").
    Notice(String),
    /// A player's world no longer matches the host's from `tick`; time to
    /// save a desync report (the game saves its recording of the match).
    Desync { tick: u32 },
    /// The match is over for this machine (host gone, kicked).
    Ended(String),
    /// The host took everyone back to the lobby for the next round of a
    /// Siege played on both sides; the lobby ([`Network::lobby`]) has it.
    Reopened,
}

/// The host's map, as a joiner must reproduce it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostMap {
    pub seed: u64,
    pub map_hash: u64,
}

struct Peer {
    addr: SocketAddr,
    /// Their public key and the host's answer to it, kept to answer a
    /// repeated Hi the same way.
    their_key: [u8; 32],
    host_key: [u8; 32],
    /// Secured from the start (the keys come before the link).
    link: Link,
    /// The lobby slot this player holds; `None` while being turned away.
    slot: Option<usize>,
    /// Their player number in the match, once it starts.
    player: Option<PlayerId>,
    name: String,
    loaded: bool,
    /// When the connection went quiet, while the match waits for them.
    lost_at: Option<Instant>,
    /// Lost or left; nothing more is sent or taken.
    gone: bool,
    /// Rejoined after a restart and still replaying the match: their
    /// machine has not yet reported a state hash that matches the host's at
    /// or past this tick (the turns the host had closed when they came
    /// back). The computer keeps
    /// their side until then (see [`Lan::uncommanded`]).
    catch_up_to: Option<u32>,
    /// Forget this peer at this time (after a refusal or a goodbye has had
    /// a chance to arrive).
    drop_at: Option<Instant>,
}

impl Peer {
    /// Connected: neither gone nor lost.
    fn active(&self) -> bool {
        !self.gone && self.lost_at.is_none()
    }

    /// Whether their place in the match is theirs alone at `now`. A machine
    /// still loading has [`LOAD_TIMEOUT`] before the match goes on without
    /// it, but one that went quiet may have crashed or been closed: its
    /// player can come back at once, not a minute later.
    fn holds_place(&self, now: Instant) -> bool {
        let quiet = now.saturating_duration_since(self.link.last_heard) > PLAYER_TIMEOUT;
        self.active() && (self.loaded || !quiet)
    }
}

struct HostGame {
    /// When turn `go_from` began, on a clock that has run since; `None`
    /// until everyone has loaded.
    go_at: Option<Instant>,
    go_from: u32,
    /// A saved match gone on with ([`Lan::resume`]) stands from this turn
    /// until everyone who played it is back, or the host carries on.
    gathering: Option<u32>,
    started_at: Instant,
    host_loaded: bool,
    /// Turns that have come due.
    clock: u32,
    /// Turns handed to this machine's simulation, never more than `clock`.
    handed: u32,
    /// Since when this machine's simulation has been behind the clock.
    behind_since: Option<Instant>,
    /// The next turn to close; turns below it are closed.
    next_close: u32,
    /// The input delay, in turns.
    delay: u32,
    /// Looks in a row that found the delay longer than needed.
    lower_votes: u32,
    /// Who the match is paused for, if anyone (as sent to the players).
    waiting_for: String,
    /// Every bundle closed so far, by turn: this machine simulates them
    /// from `handed`, and a player who rejoins after a restart gets them
    /// all.
    history: Vec<Vec<PlayerCommand>>,
    /// The match as it started, to tell a player who rejoins.
    start: MatchStart,
    /// The fingerprint of its map ([`Identity::map_hash`]).
    map_hash: u64,
    /// Each player's lobby slot.
    slots: Vec<usize>,
    /// The address each human player plays from, and the pass each was sent
    /// with the start: only that computer, or whoever has the pass, may take
    /// their place back after a restart.
    ips: Vec<Option<IpAddr>>,
    passes: Vec<u128>,
    /// Commands waiting for a turn, in arrival order.
    inbox: VecDeque<PlayerCommand>,
    /// This machine's state hashes, oldest first.
    hashes: VecDeque<(u32, u64)>,
    /// Players' hashes not yet compared: (player, tick, hash).
    theirs: Vec<(PlayerId, u32, u64)>,
    desynced: Vec<PlayerId>,
    kit: HostKit,
}

/// The host's side of the match kit ([`crate::kit`]).
struct HostKit {
    /// The host's own player.
    me: PlayerId,
    names: Vec<String>,
    players: Vec<KitPlayer>,
    /// The pause under way, if any.
    hold: Option<Hold>,
    /// Open surrender votes, by team.
    votes: Vec<(u8, Vote)>,
    /// Teams that have surrendered.
    surrendered: Vec<u8>,
}

/// One player, as the match kit keeps them.
struct KitPlayer {
    team: u8,
    human: bool,
    chat: Burst,
    pings: Burst,
    pauses_used: u8,
    /// When they may call another surrender vote.
    vote_again: Option<Instant>,
}

impl HostKit {
    fn new(start: &MatchStart) -> HostKit {
        HostKit {
            me: start.local_player as PlayerId,
            names: start.players.iter().map(|s| s.name.clone()).collect(),
            players: (start.players.iter())
                .map(|s| KitPlayer {
                    team: s.team,
                    human: s.kind == SlotKind::Human,
                    chat: Burst::default(),
                    pings: Burst::default(),
                    pauses_used: 0,
                    vote_again: None,
                })
                .collect(),
            hold: None,
            votes: Vec::new(),
            surrendered: Vec::new(),
        }
    }

    /// `player`'s lobby team; `None` for no such player.
    fn team(&self, player: PlayerId) -> Option<u8> {
        self.players.get(usize::from(player)).map(|k| k.team)
    }

    fn pauses_left(&self, player: PlayerId) -> u8 {
        (self.players.get(usize::from(player)))
            .map_or(0, |k| PAUSES_EACH.saturating_sub(k.pauses_used))
    }
}

struct Host {
    /// Empty for none.
    password: String,
    /// How friends reach this lobby, for the lobby screen.
    invite: Option<joincode::Invite>,
    /// Recent wrong passwords: from where, and when.
    guesses: Vec<(IpAddr, Instant)>,
    lobby: LobbyState,
    peers: Vec<Peer>,
    sent: Option<LobbyWire>,
    game: Option<HostGame>,
}

struct ClientGame {
    map: HostMap,
    me: PlayerId,
    delay: u32,
    on_drop: OnDrop,
    /// Paused by the host while someone reconnects: who, and until when
    /// (`None`: for as long as it takes, a saved match's players gathering).
    wait: Option<(String, Option<Instant>)>,
    /// The match kit as the host tells it: names by player, a
    /// player's pause, this player's pauses left and its team's vote.
    names: Vec<String>,
    hold: Option<Hold>,
    pauses_left: u8,
    vote: Option<Vote>,
    chat: Burst,
    pings: Burst,
    /// Turn bundles received and not yet simulated, in turn order.
    ready: VecDeque<Vec<PlayerCommand>>,
    /// What has come of a turn too big for one message.
    partial: Vec<PlayerCommand>,
    next_turn: u32,
    /// When the next turn is due on this machine's clock; `None` until the
    /// first turn arrives, and after a turn came late (the clock then
    /// starts again from when it does).
    due: Option<Instant>,
    /// Since when a turn has been due and not here.
    starved: Option<Instant>,
    /// The fewest turns waiting after one was played, over the last
    /// `looked` turns played on time.
    spare: u32,
    looked: u32,
    /// Spare turns to play at twice the pace, moving the clock earlier.
    rush: u32,
    outbox: Vec<PlayerCommand>,
    /// Joined a match already under way (a rejoin after a restart), and
    /// still replaying it: the turns in a row played so far without being
    /// behind. `None` once this machine has kept up for
    /// [`CAUGHT_UP_TURNS`] turns in a row (the turns arrive in bursts, so
    /// a replay outrunning a burst for a moment isn't caught up yet), and
    /// from the start for a player who joined in the lobby.
    rejoining: Option<u32>,
}

struct Client {
    host: SocketAddr,
    keys: KeyPair,
    password: String,
    hi_sent: Option<Instant>,
    /// Secured once the host has answered our key; until then we only
    /// send that key.
    link: Link,
    slot: Option<usize>,
    lobby: Option<LobbyState>,
    game: Option<ClientGame>,
}

enum Role {
    Idle,
    Host(Box<Host>),
    Client(Box<Client>),
}

/// LAN play for the menus ([`Network`]) and for the match (turns in,
/// orders out).
pub struct Lan {
    id: Identity,
    /// The clock and sockets it runs on.
    net: Box<dyn Net>,
    socket: Option<Box<dyn Socket>>,
    role: Role,
    /// When a join began, while it waits for the host's answer.
    joining_since: Option<Instant>,
    /// The Join screen's socket and what it has heard.
    finder: Option<Box<dyn Socket>>,
    last_query: Option<Instant>,
    found: Vec<(DiscoveredGame, u16, Instant)>,
    games: Vec<DiscoveredGame>,
    events: Vec<NetEvent>,
    match_events: Vec<MatchEvent>,
    /// This machine's way back into the last match it joined
    /// ([`Network::pass`]).
    pass: Option<u128>,
}

impl Lan {
    pub fn new(id: Identity) -> Lan {
        Lan::on(id, Box::new(Udp))
    }

    /// A machine on `net` instead of real UDP and the wall clock (tests use
    /// a [`MemoryNet`](crate::net::MemoryNet)).
    pub fn on(id: Identity, net: Box<dyn Net>) -> Lan {
        Lan {
            id,
            net,
            socket: None,
            role: Role::Idle,
            joining_since: None,
            finder: None,
            last_query: None,
            found: Vec::new(),
            games: Vec::new(),
            events: Vec::new(),
            match_events: Vec::new(),
            pass: None,
        }
    }

    /// The port this machine's game socket is on, if any.
    pub fn port(&self) -> Option<u16> {
        self.socket
            .as_ref()
            .and_then(|s| s.local_addr().ok())
            .map(|a| a.port())
    }

    /// Whether a networked match is under way.
    pub fn in_match(&self) -> bool {
        match &self.role {
            Role::Host(h) => h.game.is_some(),
            Role::Client(c) => c.game.is_some(),
            Role::Idle => false,
        }
    }

    pub fn is_host(&self) -> bool {
        matches!(self.role, Role::Host(_))
    }

    /// A joiner's view of the host's map, to check against its own before
    /// saying it has loaded.
    pub fn host_map(&self) -> Option<HostMap> {
        match &self.role {
            Role::Client(c) => c.game.as_ref().map(|g| g.map),
            _ => None,
        }
    }

    /// Tell the host this machine's world is built (or why it couldn't be).
    pub fn loaded(&mut self, result: Result<(), String>) {
        match &mut self.role {
            Role::Host(h) => {
                if let Some(g) = &mut h.game {
                    g.host_loaded = true;
                }
            }
            Role::Client(c) => {
                c.link.send(&Msg::Loaded {
                    error: result.err(),
                });
            }
            Role::Idle => {}
        }
        self.flush(self.net.now(), true);
    }

    /// While the match waits for players to load, what it waits for.
    pub fn waiting(&self) -> Option<String> {
        let now = self.net.now();
        match &self.role {
            Role::Host(h) => {
                let g = h.game.as_ref()?;
                if g.gathering.is_some() && g.go_at.is_some() {
                    let code = h.invite.as_ref().map_or(String::new(), |i| {
                        format!(". They join with the code {}", i.code)
                    });
                    return Some(format!("Paused: waiting for {}{code}", g.waiting_for));
                }
                if !g.waiting_for.is_empty() {
                    let left = reconnect_left(&h.peers, now);
                    return Some(format!(
                        "Paused: waiting for {} to reconnect ({} s)",
                        g.waiting_for,
                        left.as_secs()
                    ));
                }
                if g.go_at.is_some() {
                    return None;
                }
                let names: Vec<&str> = h
                    .peers
                    .iter()
                    .filter(|p| p.player.is_some() && !p.loaded && !p.gone)
                    .map(|p| p.name.as_str())
                    .collect();
                Some(if names.is_empty() {
                    "Starting...".into()
                } else {
                    format!("Waiting for {} to load...", names.join(", "))
                })
            }
            Role::Client(c) => {
                let g = c.game.as_ref()?;
                let quiet = now.saturating_duration_since(c.link.last_heard);
                if quiet > Duration::from_secs(1) {
                    let left = client_timeout(c).saturating_sub(quiet).as_secs();
                    return Some(if g.no_turn_yet() {
                        format!("Waiting for the host to load ({left} s)")
                    } else {
                        format!("Lost contact with the host, trying to reconnect ({left} s)")
                    });
                }
                if let Some((who, until)) = &g.wait {
                    let Some(until) = until else {
                        return Some(format!("Paused: waiting for {who}"));
                    };
                    let left = until.saturating_duration_since(now);
                    return Some(format!(
                        "Paused: waiting for {who} to reconnect ({} s)",
                        left.as_secs()
                    ));
                }
                if g.no_turn_yet() {
                    return Some("Waiting for the other players...".into());
                }
                // It answers, but its game has stopped or can't keep up.
                let starved = g.starved.filter(|_| g.hold.is_none())?;
                (now.saturating_duration_since(starved) > STARVED_AFTER)
                    .then(|| "Waiting for the host's computer...".into())
            }
            Role::Idle => None,
        }
    }

    /// One line on the connection, for the overlay.
    pub fn status(&self) -> Option<String> {
        let ms = |l: &Link| {
            l.rtt()
                .map_or("?".to_string(), |d| d.as_millis().to_string())
        };
        match &self.role {
            Role::Host(h) => {
                let peers: Vec<String> = h
                    .peers
                    .iter()
                    .filter(|p| p.slot.is_some() && !p.gone)
                    .map(|p| format!("{} {} ms", p.name, ms(&p.link)))
                    .collect();
                Some(format!(
                    "hosting on port {}, delay {} ms{}{}",
                    self.port().unwrap_or(0),
                    h.game.as_ref().map_or(INPUT_DELAY, |g| g.delay) * TURN.as_millis() as u32,
                    if peers.is_empty() { "" } else { ": " },
                    peers.join(", ")
                ))
            }
            Role::Client(c) => Some(format!(
                "joined {}, round trip {} ms{}",
                c.host,
                ms(&c.link),
                c.game.as_ref().map_or(String::new(), |g| format!(
                    ", delay {} ms, {} turns ahead",
                    g.delay * TURN.as_millis() as u32,
                    g.ready.len()
                ))
            )),
            Role::Idle => None,
        }
    }

    /// Orders from this machine (its player, and the host's AI players) for
    /// a coming turn. The host keeps the player numbers given; a joiner's
    /// orders are always its own player's.
    pub fn submit(&mut self, commands: impl IntoIterator<Item = PlayerCommand>) {
        let send = match &mut self.role {
            Role::Host(h) => {
                if let Some(g) = &mut h.game {
                    for c in commands {
                        coalesce_steer(&mut g.inbox, &c);
                        g.inbox.push_back(c);
                    }
                }
                false
            }
            Role::Client(c) => c.game.as_mut().is_some_and(|g| {
                let me = g.me;
                g.outbox.extend(
                    commands
                        .into_iter()
                        .map(|c| PlayerCommand { player: me, ..c }),
                );
                !g.outbox.is_empty()
            }),
            Role::Idle => false,
        };
        // A joiner's orders go to the host now, not with the next frame's
        // pump.
        if send {
            let now = self.net.now();
            self.flush(now, false);
        }
    }

    /// The next turn to simulate, when one is due. Call until it returns
    /// `None` each frame (it paces itself to 20 turns a second, catching up
    /// when behind).
    pub fn next_turn(&mut self, now: Instant) -> Option<Turn> {
        let turn = match &mut self.role {
            Role::Host(h) => host_turn(h, now),
            Role::Client(c) => {
                let g = c.game.as_mut()?;
                client_turn(g, now)
            }
            Role::Idle => None,
        };
        if turn.is_some() {
            self.flush(now, false);
        }
        turn
    }

    /// Whether this machine is more than a few turns behind the host (it
    /// rejoined, or stalled): the game may then run more turns a frame.
    pub fn catching_up(&self) -> bool {
        match &self.role {
            Role::Client(c) => c.game.as_ref().is_some_and(ClientGame::behind),
            _ => false,
        }
    }

    /// While this machine replays a match it rejoined after a restart: the
    /// turns played so far and all the turns received (it grows as the
    /// match goes on and the rest of the history arrives), for a progress
    /// bar. `None` otherwise, and once it has kept up for
    /// [`CAUGHT_UP_TURNS`] turns (a later stall doesn't bring it back).
    pub fn rejoin_progress(&self) -> Option<(u32, u32)> {
        match &self.role {
            Role::Client(c) => c
                .game
                .as_ref()
                // One that is level with the others while the match stands
                // has nothing to show.
                .filter(|g| g.rejoining.is_some() && !(g.wait.is_some() && g.is_level()))
                .map(|g| (g.next_turn, g.next_turn + g.ready.len() as u32)),
            _ => None,
        }
    }

    /// The input delay the host has set, in turns, during a match.
    pub fn input_delay(&self) -> Option<u32> {
        match &self.role {
            Role::Host(h) => h.game.as_ref().map(|g| g.delay),
            Role::Client(c) => c.game.as_ref().map(|g| g.delay),
            Role::Idle => None,
        }
    }

    /// Whether the host is holding the match for someone to reconnect
    /// (it can [`Lan::carry_on`] without them).
    pub fn paused_for_player(&self) -> bool {
        match &self.role {
            Role::Host(h) => h.game.as_ref().is_some_and(|g| !g.waiting_for.is_empty()),
            _ => false,
        }
    }

    /// The host stops waiting for the players who lost the connection:
    /// the match carries on and their regiments stand and defend.
    pub fn carry_on(&mut self) {
        let now = self.net.now();
        let Role::Host(h) = &mut self.role else {
            return;
        };
        if let Some(g) = &mut h.game
            && g.gathering.take().is_some()
        {
            let text = format!("Carrying on without {}.", g.waiting_for);
            self.tell_everyone(text);
        }
        let Role::Host(h) = &self.role else { return };
        let lost: Vec<usize> = (0..h.peers.len())
            .filter(|&i| h.peers[i].lost_at.is_some() && !h.peers[i].gone)
            .collect();
        for i in lost {
            let text = format!("Carrying on without {}.", h_name(&self.role, i));
            self.peer_gone(i, text, now);
        }
        self.update_wait(now);
        self.flush(now, false);
    }

    /// The people's places in the match that nobody commands now, in player
    /// order (host only; empty elsewhere): their player left or lost the
    /// connection for good (not while the match waits for them), or
    /// rejoined after a restart and is still catching up. The host's game
    /// lets the computer play these sides, and gives each back once it
    /// leaves this list (docs/11-networking.md, "Disconnects and
    /// rejoining").
    pub fn uncommanded(&self) -> Vec<PlayerId> {
        let Role::Host(h) = &self.role else {
            return Vec::new();
        };
        let Some(g) = &h.game else {
            return Vec::new();
        };
        if g.gathering.is_some() {
            return Vec::new();
        }
        // One the match waits for still has their side.
        g.away(&h.peers, |p| !p.gone && p.catch_up_to.is_none())
            .map(|i| i as PlayerId)
            .collect()
    }

    /// The host, once a Siege played on both sides has its verdict: end
    /// the match and take everyone back to the lobby for round 2, with
    /// `settings` and every side swapped ([`swap_sides`]). The other
    /// players are told and get the new lobby; whoever left during the
    /// match is played by the computer. Returns false (and does nothing)
    /// outside a networked match this machine hosts.
    pub fn next_round(&mut self, settings: LobbySettings) -> bool {
        let Role::Host(h) = &mut self.role else {
            return false;
        };
        if h.game.take().is_none() {
            return false;
        }
        h.lobby.settings = settings;
        for p in &mut h.peers {
            p.player = None;
            p.loaded = false;
            p.lost_at = None;
            p.catch_up_to = None;
            if let Some(slot) = p.slot
                && !p.gone
            {
                p.link.send(&Msg::Reopen { slot: slot as u8 });
            }
        }
        let held: Vec<usize> = (h.peers.iter())
            .filter(|p| !p.gone)
            .filter_map(|p| p.slot)
            .collect();
        round_two(&mut h.lobby, |i| held.contains(&i));
        h.sent = None;
        self.sync_lobby();
        self.flush(self.net.now(), true);
        true
    }

    /// Round 2 of a Siege played on both sides on this machine alone (a
    /// match against the computer, so no lobby stayed open): host a lobby
    /// with `settings` and round 1's `players` in their places, every side
    /// swapped, as [`Lan::next_round`] leaves one.
    pub fn host_next_round(
        &mut self,
        me: &Profile,
        settings: LobbySettings,
        players: &[Slot],
    ) -> Result<(), NetError> {
        self.host(me, settings, "")?;
        let Role::Host(h) = &mut self.role else {
            return Ok(());
        };
        for (slot, s) in h.lobby.slots.iter_mut().zip(players) {
            if slot.kind == SlotKind::Human {
                // The host keeps their own place, with round 1's side,
                // faction, colour and army, so both rounds are alike.
                slot.team = s.team;
                slot.faction = s.faction;
                slot.color = s.color;
                slot.army.clone_from(&s.army);
            } else {
                *slot = s.clone();
            }
        }
        round_two(&mut h.lobby, |i| i == 0);
        Ok(())
    }

    /// Go on over the network with a saved match this machine's player was
    /// in: `start` as its recording has it, and every turn it recorded. This
    /// machine hosts it whoever did before. It stands a moment after where it
    /// stopped until everyone who played it is here (they join as any game,
    /// by the name they had) or the host carries on ([`Lan::carry_on`]);
    /// from then on it is like any other match.
    pub fn resume(
        &mut self,
        me: &Profile,
        start: &MatchStart,
        turns: Vec<Vec<PlayerCommand>>,
        password: &str,
    ) -> Result<(), NetError> {
        let map_hash = (self.id.map_hash)(&start.settings, start.players.len());
        self.host(me, start.settings.clone(), password)?;
        let now = self.net.now();
        let Role::Host(h) = &mut self.role else {
            return Ok(());
        };
        for (slot, s) in h.lobby.slots.iter_mut().zip(&start.players) {
            slot.clone_from(s);
        }
        h.lobby.local_slot = start.local_player;
        let slots = (0..start.players.len()).collect();
        let mut g = HostGame::new(start.clone(), slots, map_hash, now);
        g.handed = turns.len() as u32;
        g.clock = g.handed;
        g.next_close = g.handed;
        g.history = turns;
        // Past the next state hash, so that everyone's can be checked
        // against this machine's before the match goes on.
        g.gathering = Some((g.handed / HASH_EVERY + 1) * HASH_EVERY);
        h.game = Some(g);
        self.update_wait(now);
        Ok(())
    }

    /// A notice for every player in the match and this machine (host only):
    /// "The computer is playing Alex's side", say.
    pub fn announce(&mut self, text: String) {
        if self.is_host() {
            self.tell_everyone(text);
        }
    }

    /// This machine's state hash after `tick` ticks. Call after every tick;
    /// only every [`HASH_EVERY`]th is used.
    pub fn record_hash(&mut self, tick: u32, hash: u64) {
        if !tick.is_multiple_of(HASH_EVERY) {
            return;
        }
        match &mut self.role {
            Role::Host(h) => {
                if let Some(g) = &mut h.game {
                    g.hashes.push_back((tick, hash));
                    if g.hashes.len() > HASHES_KEPT {
                        g.hashes.pop_front();
                    }
                }
                self.compare_hashes();
            }
            Role::Client(c) => c.link.send(&Msg::Hash { tick, hash }),
            Role::Idle => {}
        }
    }

    /// Things that happened in the match since the last call.
    pub fn match_events(&mut self) -> Vec<MatchEvent> {
        std::mem::take(&mut self.match_events)
    }

    /// Receive everything waiting, deal with silence, let the host's turns
    /// come due and send what is to go. Call often:
    /// [`Shared`](crate::Shared) does during a match, however long the
    /// game's frames take.
    pub fn pump(&mut self, now: Instant) {
        let mut buf = [0u8; 2048];
        let (mut packets, mut errors) = (0, 0);
        while let Some(socket) = &self.socket
            && packets < MAX_PUMP_PACKETS
            && errors < MAX_PUMP_ERRORS
        {
            match socket.recv_from(&mut buf) {
                Ok((n, from)) => {
                    (packets, errors) = (packets + 1, 0);
                    let packet = buf[..n].to_vec();
                    self.on_packet(&packet, from, now);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                // ICMP "port unreachable" from a peer that left shows up as
                // an error on some systems; silence handles it.
                Err(_) => errors += 1,
            }
        }
        self.check_silence(now);
        if let Role::Host(h) = &mut self.role {
            run_clock(h, now);
        }
        self.flush(now, false);
        self.find(now);
    }

    fn send_raw(&mut self, bytes: &[u8], to: SocketAddr) {
        if let Some(s) = &self.socket {
            let _ = s.send_to(bytes, to);
        }
    }

    /// Send a packet on every link with something new, or quiet too long.
    /// `all` sends on every link at once.
    fn flush(&mut self, now: Instant, all: bool) {
        let mut out: Vec<(Vec<u8>, SocketAddr)> = Vec::new();
        match &mut self.role {
            Role::Host(h) => {
                let keepalive = if h.game.is_some() {
                    MATCH_KEEPALIVE
                } else {
                    LOBBY_KEEPALIVE
                };
                for p in h.peers.iter_mut().filter(|p| !p.gone) {
                    let due = due_packets(&mut p.link, now, all, keepalive);
                    out.extend(due.into_iter().map(|b| (b, p.addr)));
                }
            }
            Role::Client(c) => {
                if let Some(g) = &mut c.game {
                    for msg in orders_messages(&mut g.outbox) {
                        c.link.send(&msg);
                    }
                }
                let keepalive = if c.game.is_some() {
                    MATCH_KEEPALIVE
                } else {
                    LOBBY_KEEPALIVE
                };
                if c.link.is_secure() {
                    out.extend(
                        due_packets(&mut c.link, now, all, keepalive)
                            .into_iter()
                            .map(|b| (b, c.host)),
                    );
                } else if all || c.hi_sent.is_none_or(|t| now - t >= HI_EVERY) {
                    c.hi_sent = Some(now);
                    out.push((key_packet(Kind::Hi, &c.keys.public), c.host));
                }
            }
            Role::Idle => {}
        }
        for (bytes, to) in out {
            self.send_raw(&bytes, to);
        }
    }

    fn on_packet(&mut self, packet: &[u8], from: SocketAddr, now: Instant) {
        let mut r = Reader::new(packet);
        let Some((protocol, kind)) = read_header(&mut r) else {
            return;
        };
        if protocol != PROTOCOL {
            // Tell a joiner on another protocol which build we run, in the
            // one packet every version understands.
            if self.is_host() && (kind == Kind::Link as u8 || kind == Kind::Hi as u8) {
                let mut w = Writer::new();
                header(&mut w, Kind::WrongProtocol);
                w.str(&self.id.version);
                self.send_raw(&w.buf, from);
            }
            return;
        }
        match kind {
            k if k == Kind::Query as u8 => {
                if let Some(beacon) = self.beacon() {
                    let mut w = Writer::new();
                    header(&mut w, Kind::Beacon);
                    beacon.write(&mut w);
                    self.send_raw(&w.buf, from);
                }
            }
            k if k == Kind::Link as u8 => self.on_link(packet, from, now),
            k if k == Kind::Hi as u8 => {
                if let Some(key) = r.array()
                    && r.is_empty()
                {
                    self.on_hi(key, from, now);
                }
            }
            k if k == Kind::KeyReply as u8 => {
                if let Role::Client(c) = &mut self.role
                    && c.host == from
                    && !c.link.is_secure()
                    && let Some(key) = r.array()
                {
                    match Cipher::new(&c.keys, key, false, &c.password) {
                        Some(cipher) => {
                            c.link.secure(cipher);
                            self.flush(now, true);
                        }
                        None => self.lose_host("The host's key was not valid.".into()),
                    }
                }
            }
            k if k == Kind::WrongPassword as u8 => {
                if let Role::Client(c) = &self.role
                    && c.host == from
                    && c.lobby.is_none()
                {
                    let locked = r.bool().unwrap_or(true);
                    let why = match (locked, c.password.is_empty()) {
                        (true, true) => "That game needs a password: type it in the Password box.",
                        (true, false) => "Wrong password.",
                        (false, _) => "That game has no password: clear the Password box.",
                    };
                    self.lose_host(why.into());
                }
            }
            k if k == Kind::WrongProtocol as u8 => {
                // Plain and unsigned, so only heeded before the host has
                // answered our key: after that it has spoken our protocol.
                if let Role::Client(c) = &self.role
                    && c.host == from
                    && !c.link.is_secure()
                {
                    let theirs = r.str().unwrap_or_default();
                    let why = format!(
                        "The host is on build {theirs}, you are on {}. Use the same build.",
                        self.id.version
                    );
                    self.lose_host(why);
                }
            }
            _ => {}
        }
    }

    fn beacon(&self) -> Option<Beacon> {
        let Role::Host(h) = &self.role else {
            return None;
        };
        let host = &h.lobby.slots[h.lobby.local_slot];
        let gathering = h.game.as_ref().is_some_and(|g| g.gathering.is_some());
        Some(Beacon {
            host: host.name.clone(),
            map: h.lobby.settings.map_name().to_string(),
            players: h.lobby.slots.iter().filter(|s| s.occupied()).count() as u8,
            max_players: MAX_PLAYERS as u8,
            version: self.id.version.clone(),
            playing: h.game.is_some() && !gathering,
            saved: gathering,
            locked: !h.password.is_empty(),
        })
    }

    /// A joiner's key: answer with ours, and keep the keys for their link.
    fn on_hi(&mut self, theirs: [u8; 32], from: SocketAddr, now: Instant) {
        let Role::Host(h) = &mut self.role else {
            return;
        };
        let known = h.peers.iter().position(|p| p.addr == from);
        // An address out of wrong-password guesses gets no key exchange to
        // guess with, unless it holds a place in the match (a player whose
        // game restarted, rejoining).
        let has_place = known.is_some_and(|i| h.peers[i].player.is_some());
        if !has_place && h.out_of_guesses(from.ip(), now) {
            return;
        }
        let reply_key = match known {
            Some(i) if h.peers[i].their_key == theirs => h.peers[i].host_key,
            // A new key from someone already in: a restarted game on the
            // same port. They can join again once their old place is freed.
            Some(i) if h.peers[i].slot.is_some() && h.peers[i].holds_place(now) => return,
            _ => {
                match known {
                    // A lost player's place stays theirs (and the match
                    // waits) until this newcomer proves to be them.
                    Some(i) if h.peers[i].player.is_some() && !h.peers[i].gone => {
                        h.peers[i].addr = SocketAddr::from(([0, 0, 0, 0], 0));
                    }
                    Some(i) => {
                        h.peers.remove(i);
                    }
                    None => {}
                }
                let waiting = h.peers.iter().filter(|p| p.slot.is_none() && !p.gone);
                if waiting.count() >= MAX_WAITING {
                    return;
                }
                let Some(mine) = KeyPair::new() else { return };
                let Some(cipher) = Cipher::new(&mine, theirs, true, &h.password) else {
                    return;
                };
                let mut link = Link::new(now);
                link.secure(cipher);
                h.peers.push(Peer {
                    addr: from,
                    their_key: theirs,
                    host_key: mine.public,
                    link,
                    slot: None,
                    player: None,
                    name: String::new(),
                    loaded: false,
                    lost_at: None,
                    gone: false,
                    catch_up_to: None,
                    drop_at: Some(now + Duration::from_secs(5)),
                });
                mine.public
            }
        };
        self.send_raw(&key_packet(Kind::KeyReply, &reply_key), from);
    }

    fn on_link(&mut self, packet: &[u8], from: SocketAddr, now: Instant) {
        match &mut self.role {
            Role::Host(h) => {
                // Links begin with a key exchange: strangers are ignored.
                let Some(index) = h.peers.iter().position(|p| p.addr == from) else {
                    return;
                };
                let Some(msgs) = h.peers[index].link.receive(packet, now) else {
                    // A joiner whose first packet we can't open typed a
                    // different password. Forget their keys, and answer
                    // only a few guesses a minute from one address.
                    let peer = &mut h.peers[index];
                    if peer.slot.is_some() || peer.gone || peer.link.is_proven() {
                        return;
                    }
                    peer.gone = true;
                    peer.drop_at = Some(now + Duration::from_secs(2));
                    let ip = from.ip();
                    if h.out_of_guesses(ip, now) {
                        return;
                    }
                    // Without a password there is nothing to guess.
                    if !h.password.is_empty() {
                        h.guesses.push((ip, now));
                    }
                    let mut w = Writer::new();
                    header(&mut w, Kind::WrongPassword);
                    w.bool(!h.password.is_empty());
                    self.send_raw(&w.buf, from);
                    return;
                };
                if h.peers[index].gone {
                    return;
                }
                for msg in msgs {
                    self.host_message(index, msg, now);
                }
                self.sync_lobby();
            }
            Role::Client(c) => {
                if c.host != from {
                    return;
                }
                if !c.link.is_secure() {
                    return;
                }
                let Some(msgs) = c.link.receive(packet, now) else {
                    return;
                };
                for msg in msgs {
                    self.client_message(msg);
                }
            }
            Role::Idle => {}
        }
    }

    fn host_message(&mut self, index: usize, msg: Msg, now: Instant) {
        let version = self.id.version.clone();
        let data_hash = self.id.data_hash;
        let Role::Host(h) = &mut self.role else {
            return;
        };
        match msg {
            Msg::Hello {
                version: theirs,
                data_hash: their_data,
                name,
                faction,
                color,
                pass,
            } => {
                if h.peers[index].slot.is_some() {
                    return;
                }
                if h.game.is_some() && plays_with(&theirs, &version) && their_data == data_hash {
                    let name = short_name(name.trim());
                    if self.rejoin(index, &name, pass, now) {
                        return;
                    }
                }
                let Role::Host(h) = &mut self.role else {
                    return;
                };
                let refuse = if h.game.is_some() {
                    Some(h.no_place())
                } else if their_data != data_hash && plays_with(&theirs, &version) {
                    // Different rules are let in and held at the lobby's
                    // version line; the same rules with different data would
                    // start and desync at once.
                    Some("Your game data differs from the host's. Use the same build.".into())
                } else {
                    None
                };
                let free = (0..MAX_PLAYERS).find(|&i| h.lobby.slots[i].kind == SlotKind::Open);
                let peer = &mut h.peers[index];
                match (refuse, free) {
                    (Some(reason), _) => peer.link.send(&Msg::Refuse { reason }),
                    (None, None) => peer.link.send(&Msg::Refuse {
                        reason: "That lobby is full.".into(),
                    }),
                    (None, Some(slot)) => {
                        let name = short_name(name.trim());
                        let name = if name.is_empty() {
                            format!("Player {}", slot + 1)
                        } else {
                            name
                        };
                        peer.slot = Some(slot);
                        peer.name.clone_from(&name);
                        peer.drop_at = None;
                        let taken: Vec<u8> = h
                            .lobby
                            .slots
                            .iter()
                            .filter(|s| s.occupied())
                            .map(|s| s.color)
                            .collect();
                        let color = if taken.contains(&(color % COLORS)) {
                            (0..COLORS).find(|c| !taken.contains(c)).unwrap_or(0)
                        } else {
                            color % COLORS
                        };
                        h.lobby.slots[slot] = Slot {
                            kind: SlotKind::Human,
                            name,
                            faction,
                            color,
                            team: slot as u8,
                            ready: false,
                            version: short_name(&theirs),
                            ai_level: DEFAULT_AI_LEVEL,
                            army: Vec::new(),
                        };
                        peer.link.send(&Msg::Welcome { slot: slot as u8 });
                    }
                }
            }
            Msg::Edit { slot, edit } => {
                if h.game.is_none()
                    && let Some(mine) = h.peers[index].slot
                {
                    apply_edit(&mut h.lobby, mine, false, slot as usize, edit);
                }
            }
            Msg::Loaded { error } => {
                // Only from a player still loading: afterwards it could end
                // their part in a match under way at will.
                if h.game.is_none() || h.peers[index].player.is_none() || h.peers[index].loaded {
                    return;
                }
                match error {
                    None => h.peers[index].loaded = true,
                    Some(why) => {
                        // Every player is told, so it must fit a message.
                        let cut = (0..=MAX_WHY_BYTES).rev().find(|&i| why.is_char_boundary(i));
                        let why = &why[..cut.unwrap_or_default()];
                        let text = format!("{} could not start: {why}", h.peers[index].name);
                        self.peer_gone(index, text, now);
                    }
                }
            }
            Msg::Orders { commands } => {
                let peer = &h.peers[index];
                let catching_up = peer.catch_up_to.is_some();
                if let (Some(g), Some(player)) = (&mut h.game, peer.player) {
                    // The host raises every army and sets out the
                    // deployment; a joiner only orders its own regiments.
                    // Every machine would apply the sandbox's spawning,
                    // removing and tuning alike, so nothing would flag it.
                    let mut queued = g.inbox.iter().filter(|c| c.player == player).count();
                    for c in commands
                        .into_iter()
                        .filter(|c| c.command.is_player_order())
                        .filter(|c| command_size(c) <= MAX_COMMAND_BYTES)
                        // A catching-up client steers a world seconds
                        // behind; its steering would fight the mind that
                        // covers the side (docs/46 section 8).
                        .filter(|c| !(catching_up && is_steering(&c.command)))
                        .map(|c| PlayerCommand { player, ..c })
                    {
                        // A steer that replaces one still waiting adds no
                        // order to the queue, so a steady stream of them
                        // never crowds real orders out of it.
                        if coalesce_steer(&mut g.inbox, &c) {
                            g.inbox.push_back(c);
                        } else if queued < MAX_QUEUED_ORDERS {
                            g.inbox.push_back(c);
                            queued += 1;
                        }
                    }
                }
            }
            Msg::Hash { tick, hash } => {
                let player = h.peers[index].player;
                if let (Some(g), Some(player)) = (&mut h.game, player) {
                    // A machine playing a saved match through says one for
                    // every stretch of it, long before the first that counts.
                    let counts = g.gathering.is_none_or(|from| tick >= from);
                    if counts && g.theirs.len() < 1024 {
                        g.theirs.push((player, tick, hash));
                    }
                    self.compare_hashes();
                }
            }
            Msg::Bye { .. } => {
                let text = format!("{} left.", h.peers[index].name);
                self.peer_gone(index, text, now);
            }
            Msg::Chat { team, text } => {
                if let Some(player) = h.peers[index].player {
                    self.kit_chat(player, team, &text, now);
                }
            }
            Msg::Ping { kind, x, y } => {
                if let (Some(player), Some(kind)) = (h.peers[index].player, PingKind::from_u8(kind))
                {
                    self.kit_called(player, kind, kit::from_wire(x, y), now);
                }
            }
            Msg::Surrender { yes } => {
                if let Some(player) = h.peers[index].player {
                    self.kit_surrender(player, yes, now);
                }
            }
            Msg::Pause { on } => {
                if let Some(player) = h.peers[index].player {
                    self.kit_pause(player, on, now);
                }
            }
            // Only the host sends the rest.
            _ => {}
        }
    }

    fn client_message(&mut self, msg: Msg) {
        let Role::Client(c) = &mut self.role else {
            return;
        };
        match msg {
            Msg::Welcome { slot } => c.slot = Some(slot as usize),
            Msg::Lobby(w) => {
                let w = *w;
                if let Some(slot) = c.slot {
                    c.lobby = Some(LobbyState {
                        slots: w.slots,
                        settings: w.settings,
                        local_slot: slot,
                        is_host: false,
                        host_version: w.host_version,
                    });
                }
            }
            Msg::Refuse { reason } => self.lose_host(reason),
            Msg::Start {
                map_hash,
                settings,
                players,
                you,
                input_delay,
                pass,
                id,
            } => {
                if c.game.is_some() {
                    return;
                }
                self.pass = (pass != 0).then_some(pass);
                let seed = settings.map_seed;
                c.game = Some(ClientGame {
                    map: HostMap { seed, map_hash },
                    me: you,
                    delay: u32::from(input_delay),
                    on_drop: settings.on_drop,
                    wait: None,
                    names: players.iter().map(|s| s.name.clone()).collect(),
                    hold: None,
                    pauses_left: PAUSES_EACH,
                    vote: None,
                    chat: Burst::default(),
                    pings: Burst::default(),
                    ready: VecDeque::new(),
                    partial: Vec::new(),
                    next_turn: 0,
                    due: None,
                    starved: None,
                    spare: u32::MAX,
                    looked: 0,
                    rush: 0,
                    outbox: Vec::new(),
                    // A rejoiner gets the start without a lobby place
                    // first (no Welcome): the match is already under way.
                    rejoining: c.slot.is_none().then_some(0),
                });
                self.events.push(NetEvent::Started(MatchStart {
                    settings,
                    players,
                    local_player: you as usize,
                    seed: Some(seed),
                    id,
                }));
            }
            Msg::Bundle {
                turn,
                commands,
                more,
            } => {
                if let Some(g) = &mut c.game {
                    // The stream is ordered; the check guards against a
                    // host bug rather than the network.
                    if turn == g.next_turn + g.ready.len() as u32 {
                        g.partial.extend(commands);
                        if !more {
                            g.ready.push_back(std::mem::take(&mut g.partial));
                        }
                    }
                }
            }
            Msg::Notice { text } => {
                if c.game.is_some() {
                    self.match_events.push(MatchEvent::Notice(text));
                }
            }
            Msg::Bye { reason } => self.lose_host(reason),
            Msg::Delay { turns } => {
                if let Some(g) = &mut c.game {
                    g.delay = u32::from(turns);
                }
            }
            Msg::Wait { who, seconds } => {
                if let Some(g) = &mut c.game {
                    let until = (seconds != NO_HURRY)
                        .then(|| self.net.now() + Duration::from_secs(u64::from(seconds)));
                    if who.is_empty() && g.wait.is_some() && g.is_level() {
                        // It stood where the match stood: it is level with it.
                        g.rejoining = None;
                    }
                    g.wait = (!who.is_empty()).then_some((who, until));
                }
            }
            Msg::Desync { tick } if c.game.is_some() => {
                self.match_events.push(MatchEvent::Desync { tick });
            }
            Msg::Said { from, team, text } => {
                if let (Some(g), Some(text)) = (&c.game, clean_chat(&text)) {
                    self.match_events.push(MatchEvent::Chat {
                        player: from,
                        from: name_of(&g.names, from),
                        team,
                        text,
                    });
                }
            }
            Msg::Pinged { from, kind, x, y } => {
                if let (Some(g), Some(kind)) = (&c.game, PingKind::from_u8(kind)) {
                    self.match_events.push(MatchEvent::Ping {
                        player: from,
                        from: name_of(&g.names, from),
                        kind,
                        at: kit::from_wire(x, y),
                    });
                }
            }
            Msg::Vote {
                by,
                yes,
                needed,
                seconds,
            } => {
                let now = self.net.now();
                if let Some(g) = &mut c.game {
                    g.vote = (by != NOBODY).then(|| Vote {
                        by,
                        yes,
                        needed,
                        until: now + Duration::from_secs(u64::from(seconds)),
                    });
                }
            }
            Msg::Reopen { slot } => {
                if c.game.take().is_some() {
                    c.slot = Some(usize::from(slot));
                    self.match_events.push(MatchEvent::Reopened);
                }
            }
            Msg::Hold {
                who,
                seconds,
                yours,
            } => {
                let now = self.net.now();
                if let Some(g) = &mut c.game {
                    g.pauses_left = yours;
                    g.hold = (who != NOBODY).then(|| Hold {
                        player: who,
                        until: now + Duration::from_secs(u64::from(seconds)),
                    });
                }
            }
            _ => {}
        }
    }

    /// The host is gone or turned us away: back to idle, telling whoever
    /// is listening (the menus, or the match).
    fn lose_host(&mut self, why: String) {
        let Role::Client(c) = &self.role else {
            return;
        };
        // A rejoin whose start came in this same pump has not been
        // reported yet: [`Lan::joining`] says why it ended.
        if c.game.is_some() && self.joining_since.is_none() {
            self.match_events.push(MatchEvent::Ended(why));
        } else {
            self.events.push(NetEvent::Left(why));
        }
        self.role = Role::Idle;
        self.socket = None;
    }

    /// A player whose game restarted joins the match again in their old
    /// place: the one human place named `name` that nobody holds now (its
    /// player lost connection or left). They are sent the match's start
    /// and every turn so far, and catch up from the first. Returns false
    /// when there is no such place.
    fn rejoin(&mut self, index: usize, name: &str, pass: u128, now: Instant) -> bool {
        let Role::Host(h) = &mut self.role else {
            return false;
        };
        let Some(g) = &mut h.game else { return false };
        let ip = h.peers[index].addr.ip();
        // The host never rejoins. A place is taken back from the computer
        // that held it, under the name it had (an empty name was "Player N"
        // in the lobby), or from anywhere by the pass sent with the start:
        // theirs alone, so nobody waits for the old connection to time out.
        // A saved match knows no computers yet, only names.
        let vacant = |i: usize| {
            !(h.peers.iter()).any(|p| p.holds_place(now) && p.player == Some(i as PlayerId))
        };
        let named = |i: usize| {
            let s = &g.start.players[i];
            if name.is_empty() {
                g.slots
                    .get(i)
                    .is_some_and(|slot| s.name == format!("Player {}", slot + 1))
            } else {
                s.name == name
            }
        };
        let from_there = |i: usize| g.ips.get(i).is_some_and(|at| at.is_none_or(|a| a == ip));
        let found = g
            .others()
            .find(|&i| pass != 0 && g.passes.get(i) == Some(&pass))
            .or_else(|| g.others().find(|&i| named(i) && from_there(i) && vacant(i)))
            .or_else(|| {
                // Someone who has changed their name since: there is no
                // doubt which place is theirs when only one is left.
                let taken =
                    |i: usize| (h.peers.iter()).any(|p| !p.gone && p.player == Some(i as PlayerId));
                let mut left = g.others().filter(|&i| !taken(i));
                let only = left.next().filter(|_| left.next().is_none());
                only.filter(|_| g.gathering.is_some())
            });
        let Some(player) = found else {
            return false;
        };
        // From now on, theirs from this computer.
        if let Some(at) = g.ips.get_mut(player) {
            *at = Some(ip);
        }
        // The new game is judged afresh: one that goes out of sync again
        // replaying is reported again, and nothing the old one sent is
        // compared with it.
        g.desynced.retain(|&d| usize::from(d) != player);
        g.theirs.retain(|&(p, ..)| usize::from(p) != player);
        // Whoever held it before (a lost connection) is let go quietly.
        for p in &mut h.peers {
            if p.player == Some(player as PlayerId) && !p.gone {
                p.gone = true;
                p.lost_at = None;
                p.slot = None;
                p.drop_at = Some(now);
            }
        }
        let peer = &mut h.peers[index];
        peer.slot = g.slots.get(player).copied();
        peer.player = Some(player as PlayerId);
        peer.name.clone_from(&g.start.players[player].name);
        peer.drop_at = None;
        // It builds its world first, and says when it has.
        peer.loaded = false;
        peer.catch_up_to = Some(g.gathering.unwrap_or(g.history.len() as u32));
        peer.link.send(&g.start_msg(player as PlayerId));
        for (turn, commands) in g.history.iter().enumerate() {
            for bundle in bundles(turn as u32, commands) {
                peer.link.send(&bundle);
            }
        }
        let name = peer.name.clone();
        let back = if g.gathering.is_some() {
            "is here"
        } else {
            "rejoined"
        };
        self.tell_everyone(format!("{name} {back} and is catching up."));
        // A pause under way: the rejoiner hears of it.
        if let Role::Host(h) = &mut self.role
            && let Some(g) = &h.game
        {
            g.kit
                .send_hold(&mut h.peers, |p| p == player as PlayerId, now);
        }
        self.update_wait(now);
        // Still waiting for someone else: say so, as the others were told.
        if let Role::Host(h) = &mut self.role
            && let Some(g) = &h.game
            && !g.waiting_for.is_empty()
        {
            let seconds = g.wait_left(&h.peers, now);
            let who = g.waiting_for.clone();
            h.peers[index].link.send(&Msg::Wait { who, seconds });
        }
        true
    }

    /// A player left or lost the connection: free their slot in the lobby,
    /// or tell everyone in a match (their regiments stand and defend).
    fn peer_gone(&mut self, index: usize, text: String, now: Instant) {
        let Role::Host(h) = &mut self.role else {
            return;
        };
        let peer = &mut h.peers[index];
        if peer.gone {
            return;
        }
        peer.gone = true;
        peer.drop_at = Some(now + Duration::from_secs(2));
        let slot = peer.slot.take();
        if h.game.is_none() {
            if let Some(s) = slot {
                h.lobby.slots[s] = Slot::open(s);
            }
            return;
        }
        self.tell_everyone(text);
    }

    /// A notice for every player and this machine.
    fn tell_everyone(&mut self, text: String) {
        if let Role::Host(h) = &mut self.role {
            for p in h.peers.iter_mut().filter(|p| !p.gone) {
                p.link.send(&Msg::Notice { text: text.clone() });
            }
        }
        self.match_events.push(MatchEvent::Notice(text));
    }

    /// Pause the match while anyone is reconnecting, and carry on (from
    /// now, without rushing) once nobody is; tell the players either way.
    fn update_wait(&mut self, now: Instant) {
        let Role::Host(h) = &mut self.role else {
            return;
        };
        let who = if let Some(g) = &h.game
            && g.gathering.is_some()
        {
            // Everyone who played it, until their machines have caught up.
            let here = |p: &Peer| p.active() && p.catch_up_to.is_none();
            (g.away(&h.peers, here)
                .map(|i| g.start.players[i].name.as_str()))
            .collect::<Vec<_>>()
            .join(", ")
        } else {
            (h.peers.iter())
                .filter(|p| p.lost_at.is_some() && !p.gone)
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let Some(g) = &mut h.game else { return };
        let gathered = who.is_empty() && g.gathering.take().is_some();
        if who == g.waiting_for {
            return;
        }
        let seconds = g.wait_left(&h.peers, now);
        if who.is_empty() && g.kit.hold.is_none() {
            g.restart_turns(now);
        }
        g.waiting_for.clone_from(&who);
        for p in h.peers.iter_mut().filter(|p| !p.gone) {
            p.link.send(&Msg::Wait {
                who: who.clone(),
                seconds,
            });
        }
        if gathered {
            self.tell_everyone("Everyone is here: the match goes on.".into());
        }
    }

    fn check_silence(&mut self, now: Instant) {
        match &mut self.role {
            Role::Host(h) => {
                h.peers
                    .retain(|p| p.drop_at.is_none_or(|t| now < t) || (p.slot.is_some() && !p.gone));
                // Once the match is under way, "Pause and wait" holds it for
                // a player who goes quiet instead of playing on without them.
                // A saved match waits for everyone anyway.
                let wait = h.game.as_ref().is_some_and(|g| {
                    let waits = h.lobby.settings.on_drop == OnDrop::Wait;
                    g.go_at.is_some() && (waits || g.gathering.is_some())
                });
                let mut silent = Vec::new();
                let mut lost = Vec::new();
                let mut back = Vec::new();
                for (i, p) in h.peers.iter_mut().enumerate() {
                    if p.gone || p.slot.is_none() {
                        continue;
                    }
                    // A machine building its world sends nothing: it
                    // has the longer limit until it says it has loaded.
                    let limit = if p.player.is_some() && !p.loaded {
                        LOAD_TIMEOUT
                    } else {
                        PLAYER_TIMEOUT
                    };
                    let quiet = now - p.link.last_heard > limit;
                    if !(wait && p.player.is_some()) {
                        if quiet {
                            silent.push(i);
                        }
                    } else if let Some(t) = p.lost_at {
                        if !quiet {
                            p.lost_at = None;
                            back.push(i);
                        } else if now - t > RECONNECT_WAIT {
                            silent.push(i);
                        }
                    } else if quiet {
                        p.lost_at = Some(now);
                        lost.push(i);
                    }
                }
                let late: Vec<usize> = match &h.game {
                    Some(g)
                        if g.go_at.is_none()
                            && g.gathering.is_none()
                            && now - g.started_at > LOAD_TIMEOUT =>
                    {
                        (0..h.peers.len())
                            .filter(|&i| h.peers[i].player.is_some() && !h.peers[i].loaded)
                            .collect()
                    }
                    _ => Vec::new(),
                };
                for (list, what) in [
                    (lost, "lost connection. Waiting for them to come back."),
                    (back, "is back."),
                ] {
                    for i in list {
                        let text = format!("{} {what}", h_name(&self.role, i));
                        self.tell_everyone(text);
                    }
                }
                for i in silent {
                    let text = format!("{} lost connection.", h_name(&self.role, i));
                    self.peer_gone(i, text, now);
                }
                for i in late {
                    let text = format!("{} took too long to load.", h_name(&self.role, i));
                    self.peer_gone(i, text, now);
                }
                self.update_wait(now);
                self.kit_tick(now);
                self.sync_lobby();
                if let Role::Host(h) = &mut self.role {
                    start_turns(h, now);
                }
            }
            Role::Client(c) => {
                if now - c.link.last_heard > client_timeout(c) {
                    self.lose_host("Lost connection to the host.".into());
                }
            }
            Role::Idle => {}
        }
    }

    /// Send the lobby to everyone if it changed.
    fn sync_lobby(&mut self) {
        let Role::Host(h) = &mut self.role else {
            return;
        };
        if h.game.is_some() {
            return;
        }
        // A human whose slot the host gave away is turned out.
        let now = self.net.now();
        for p in h.peers.iter_mut().filter(|p| !p.gone) {
            if let Some(s) = p.slot
                && h.lobby.slots[s].kind != SlotKind::Human
            {
                p.slot = None;
                p.gone = true;
                p.drop_at = Some(now + Duration::from_secs(2));
                p.link.send(&Msg::Bye {
                    reason: "The host gave your place to someone else.".into(),
                });
                // Gone peers get no more packets: send this one now.
                let bytes = p.link.packet(now);
                if let Some(s) = &self.socket {
                    let _ = s.send_to(&bytes, p.addr);
                }
            }
        }
        let wire = LobbyWire {
            slots: h.lobby.slots.clone(),
            settings: h.lobby.settings.clone(),
            host_version: h.lobby.host_version.clone(),
        };
        if h.sent.as_ref() == Some(&wire) {
            return;
        }
        for p in h.peers.iter_mut().filter(|p| p.slot.is_some() && !p.gone) {
            p.link.send(&Msg::Lobby(Box::new(wire.clone())));
        }
        h.sent = Some(wire);
    }

    fn compare_hashes(&mut self) {
        let Role::Host(h) = &mut self.role else {
            return;
        };
        let Some(g) = &mut h.game else { return };
        let oldest = g.hashes.front().map_or(0, |&(t, _)| t);
        let (mut found, mut matched) = (Vec::new(), Vec::new());
        g.theirs.retain(|&(player, tick, hash)| {
            if tick < oldest {
                return false;
            }
            match g.hashes.iter().find(|&&(t, _)| t == tick) {
                Some(&(_, mine)) => {
                    if mine != hash && !g.desynced.contains(&player) {
                        found.push((player, tick));
                    } else if mine == hash {
                        matched.push((player, tick));
                    }
                    false
                }
                None => true,
            }
        });
        // A rejoiner has caught up once their world matches the host's at
        // or past the turn they came back at: only then is their side
        // theirs again (one that went out of sync replaying stays covered).
        for (player, tick) in matched {
            for p in h.peers.iter_mut().filter(|p| p.player == Some(player)) {
                if p.catch_up_to.is_some_and(|t| tick >= t) {
                    p.catch_up_to = None;
                }
            }
        }
        for (player, tick) in found {
            g.desynced.push(player);
            let name = h
                .peers
                .iter()
                .find(|p| p.player == Some(player))
                .map_or("A player", |p| p.name.as_str())
                .to_string();
            let text = format!("{name} is out of sync with the host (turn {tick}).");
            for p in h.peers.iter_mut().filter(|p| !p.gone) {
                p.link.send(&Msg::Notice { text: text.clone() });
                p.link.send(&Msg::Desync { tick });
            }
            self.match_events.push(MatchEvent::Notice(text));
            self.match_events.push(MatchEvent::Desync { tick });
        }
    }

    /// The Join screen's search: ask every host on the network, and on this
    /// machine, to describe its lobby.
    fn find(&mut self, now: Instant) {
        if self.finder.is_none() {
            return;
        }
        if self.last_query.is_none_or(|t| now - t >= QUERY_EVERY) {
            self.last_query = Some(now);
            let mut w = Writer::new();
            header(&mut w, Kind::Query);
            let finder = self.finder.as_ref().unwrap();
            for port in DEFAULT_PORT..DEFAULT_PORT + PORTS {
                for ip in [Ipv4Addr::BROADCAST, Ipv4Addr::LOCALHOST] {
                    let _ = finder.send_to(&w.buf, SocketAddrV4::new(ip, port).into());
                }
            }
        }
        self.found
            .retain(|(_, _, t)| now.saturating_duration_since(*t) < DISCOVERED_FOR);
        let mut buf = [0u8; MAX_PACKET];
        let finder = self.finder.as_ref().unwrap();
        let (mut packets, mut errors) = (0, 0);
        while packets < MAX_FIND_PACKETS && errors < MAX_FIND_ERRORS {
            let (n, from) = match finder.recv_from(&mut buf) {
                Ok(got) => {
                    (packets, errors) = (packets + 1, 0);
                    got
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => {
                    errors += 1;
                    continue;
                }
            };
            let mut r = Reader::new(&buf[..n]);
            let Some((protocol, kind)) = read_header(&mut r) else {
                continue;
            };
            if protocol != PROTOCOL || kind != Kind::Beacon as u8 {
                continue;
            }
            let Some(b) = Beacon::read(&mut r) else {
                continue;
            };
            let port = from.port();
            let game = DiscoveredGame {
                host: b.host,
                map: b.map,
                players: b.players,
                max_players: b.max_players,
                version: b.version,
                locked: b.locked,
                playing: b.playing,
                saved: b.saved,
                address: from.to_string(),
            };
            // The same host heard on loopback and on the network is one game.
            let same = |g: &DiscoveredGame, p: u16| {
                g.address == game.address || (g.host == game.host && p == port)
            };
            self.found.retain(|(g, p, _)| !same(g, *p));
            if self.found.len() < MAX_FOUND_GAMES {
                self.found.push((game, port, now));
            }
        }
        self.found
            .sort_by(|a, b| a.0.host.cmp(&b.0.host).then(a.0.address.cmp(&b.0.address)));
        self.games = self.found.iter().map(|(g, _, _)| g.clone()).collect();
    }

    fn bind_host(&self) -> Result<Box<dyn Socket>, NetError> {
        for port in DEFAULT_PORT..DEFAULT_PORT + PORTS {
            if let Ok(s) = self.net.bind(port) {
                return Ok(s);
            }
        }
        Err(NetError::Unavailable(format!(
            "Could not open a network port ({DEFAULT_PORT} to {}): is another program using them?",
            DEFAULT_PORT + PORTS - 1
        )))
    }
}

/// The match kit ([`crate::kit`]): chat, pings, surrender votes and
/// pauses, for the game to offer during a match. Each does nothing outside
/// a match.
impl Lan {
    /// Say `text` to this player's team (`team`) or to everyone. The line
    /// comes back at once as a [`MatchEvent::Chat`], as the others get it.
    pub fn chat(&mut self, team: bool, text: &str) {
        let now = self.net.now();
        match &mut self.role {
            Role::Host(h) => {
                let me = h.me();
                self.kit_chat(me, team, text, now);
            }
            Role::Client(c) => {
                let Some(g) = &mut c.game else { return };
                let Some(text) = clean_chat(text) else { return };
                if !g.chat.allow(now, CHAT_BURST, CHAT_WINDOW) {
                    return;
                }
                c.link.send(&Msg::Chat {
                    team,
                    text: text.clone(),
                });
                self.match_events.push(MatchEvent::Chat {
                    player: g.me,
                    from: name_of(&g.names, g.me),
                    team,
                    text,
                });
            }
            Role::Idle => {}
        }
        self.flush(now, false);
    }

    /// Ping a point on the map (in tiles) for this player's allies. It
    /// comes back at once as a [`MatchEvent::Ping`].
    pub fn ping(&mut self, kind: PingKind, at: [f32; 2]) {
        let now = self.net.now();
        match &mut self.role {
            Role::Host(h) => {
                let me = h.me();
                self.kit_called(me, kind, at, now);
            }
            Role::Client(c) => {
                let Some(g) = &mut c.game else { return };
                if !g.pings.allow(now, PING_BURST, PING_WINDOW) {
                    return;
                }
                let (x, y) = kit::to_wire(at);
                c.link.send(&Msg::Ping {
                    kind: kind as u8,
                    x,
                    y,
                });
                self.match_events.push(MatchEvent::Ping {
                    player: g.me,
                    from: name_of(&g.names, g.me),
                    kind,
                    at: kit::from_wire(x, y),
                });
            }
            Role::Idle => {}
        }
        self.flush(now, false);
    }

    /// On the host: computer player `from` tells its team `text`, and may
    /// ping a place with it. The mind that stands in for a person who
    /// dropped out says nothing in their name.
    pub fn speak(&mut self, from: PlayerId, text: &str, ping: Option<(PingKind, [f32; 2])>) {
        let now = self.net.now();
        let Role::Host(h) = &self.role else { return };
        let person =
            |g: &HostGame| (g.kit.players.get(usize::from(from))).is_none_or(|player| player.human);
        if h.game.as_ref().is_none_or(person) {
            return;
        }
        self.kit_chat(from, true, text, now);
        if let Some((kind, at)) = ping {
            self.kit_ping(from, kind, at, now);
        }
        self.flush(now, false);
    }

    /// Call this player's team's surrender vote, or vote in it (`yes`
    /// false votes it down). The team surrenders when every human player
    /// on it still connected has said yes.
    pub fn surrender(&mut self, yes: bool) {
        let now = self.net.now();
        match &mut self.role {
            Role::Host(h) => {
                let me = h.me();
                self.kit_surrender(me, yes, now);
            }
            Role::Client(c) if c.game.is_some() => c.link.send(&Msg::Surrender { yes }),
            _ => {}
        }
        self.flush(now, false);
    }

    /// Pause the match, or carry on when it is paused (the player who
    /// paused can at once, anyone else after [`kit::RESUME_AFTER`]). Each
    /// player has [`PAUSES_EACH`] pauses, of up to [`PAUSE_LONGEST`] each.
    pub fn toggle_pause(&mut self) {
        let now = self.net.now();
        match &mut self.role {
            Role::Host(h) => {
                let on = h.game.as_ref().is_some_and(|g| g.kit.hold.is_none());
                let me = h.me();
                self.kit_pause(me, on, now);
            }
            Role::Client(c) => {
                if let Some(g) = &c.game {
                    let on = g.hold.is_none();
                    c.link.send(&Msg::Pause { on });
                }
            }
            Role::Idle => {}
        }
        self.flush(now, false);
    }

    /// The pause under way, if a player paused the match.
    pub fn hold(&self) -> Option<HoldView> {
        let now = self.net.now();
        let (hold, names, me) = match &self.role {
            Role::Host(h) => {
                let g = h.game.as_ref()?;
                (g.kit.hold?, &g.kit.names, g.kit.me)
            }
            Role::Client(c) => {
                let g = c.game.as_ref()?;
                (g.hold?, &g.names, g.me)
            }
            Role::Idle => return None,
        };
        Some(HoldView {
            who: name_of(names, hold.player),
            left: hold.until.saturating_duration_since(now),
            can_resume: hold.can_resume(me, now),
        })
    }

    /// How many pauses this machine's player has left, during a match.
    pub fn pauses_left(&self) -> Option<u8> {
        match &self.role {
            Role::Host(h) => h.game.as_ref().map(|g| g.kit.pauses_left(g.kit.me)),
            Role::Client(c) => c.game.as_ref().map(|g| g.pauses_left),
            Role::Idle => None,
        }
    }

    /// This machine's team's surrender vote, while one is open.
    pub fn surrender_vote(&self) -> Option<VoteView> {
        let now = self.net.now();
        match &self.role {
            Role::Host(h) => {
                let g = h.game.as_ref()?;
                let team = g.kit.team(g.kit.me)?;
                let (_, v) = g.kit.votes.iter().find(|(t, _)| *t == team)?;
                Some(v.view(&g.kit.names, g.kit.me, now))
            }
            Role::Client(c) => {
                let g = c.game.as_ref()?;
                Some(g.vote?.view(&g.names, g.me, now))
            }
            Role::Idle => None,
        }
    }

    /// The host's match, its peers and this machine's events, borrowed
    /// apart, for the match kit's host side.
    fn host_parts(&mut self) -> Option<(&mut HostGame, &mut Vec<Peer>, &mut Vec<MatchEvent>)> {
        let Role::Host(h) = &mut self.role else {
            return None;
        };
        let g = h.game.as_mut()?;
        Some((g, &mut h.peers, &mut self.match_events))
    }

    /// Host: send player `from`'s chat line to whoever it is for.
    fn kit_chat(&mut self, from: PlayerId, team: bool, text: &str, now: Instant) {
        let Some((g, peers, events)) = self.host_parts() else {
            return;
        };
        let (Some(theirs), Some(text)) = (g.kit.team(from), clean_chat(text)) else {
            return;
        };
        if !g.kit.players[usize::from(from)].chat.allow(
            now,
            CHAT_BURST + slack(from, g.kit.me),
            CHAT_WINDOW,
        ) {
            return;
        }
        let hears = |p: PlayerId| !team || g.kit.team(p) == Some(theirs);
        let msg = Msg::Said {
            from,
            team,
            text: text.clone(),
        };
        send_where(peers, &msg, |p| p != from && hears(p));
        if hears(g.kit.me) {
            events.push(MatchEvent::Chat {
                player: from,
                from: name_of(&g.kit.names, from),
                team,
                text,
            });
        }
    }

    /// Host: a person pinged. Their allies see it, and the computer players
    /// among them hear of it.
    fn kit_called(&mut self, player: PlayerId, kind: PingKind, at: [f32; 2], now: Instant) {
        if self.kit_ping(player, kind, at, now) {
            (self.match_events).push(MatchEvent::Called { player, kind, at });
        }
    }

    /// Host: show player `from`'s ping to its allies, unless it has sent too
    /// many. Whether it went out.
    fn kit_ping(&mut self, from: PlayerId, kind: PingKind, at: [f32; 2], now: Instant) -> bool {
        let Some((g, peers, events)) = self.host_parts() else {
            return false;
        };
        let Some(team) = g.kit.team(from) else {
            return false;
        };
        if !g.kit.players[usize::from(from)].pings.allow(
            now,
            PING_BURST + slack(from, g.kit.me),
            PING_WINDOW,
        ) {
            return false;
        }
        let (x, y) = kit::to_wire(at);
        let kind_u8 = kind as u8;
        let msg = Msg::Pinged {
            from,
            kind: kind_u8,
            x,
            y,
        };
        send_where(peers, &msg, |p| p != from && g.kit.team(p) == Some(team));
        if g.kit.team(g.kit.me) == Some(team) {
            events.push(MatchEvent::Ping {
                player: from,
                from: name_of(&g.kit.names, from),
                kind,
                at: kit::from_wire(x, y),
            });
        }
        true
    }

    /// Host: player `from` calls its team's surrender vote or votes in it.
    fn kit_surrender(&mut self, from: PlayerId, yes: bool, now: Instant) {
        let Some((g, peers, events)) = self.host_parts() else {
            return;
        };
        let Some(team) = g.kit.team(from) else { return };
        if g.go_at.is_none() || g.kit.surrendered.contains(&team) {
            return;
        }
        if g.gathering.is_some() {
            // Nobody answers for those who are still on their way.
            let text = "You can't surrender before everyone is back.";
            notify(g.kit.me, peers, events, |p| p == from, text);
            return;
        }
        let name = name_of(&g.kit.names, from);
        match (g.kit.votes.iter().position(|(t, _)| *t == team), yes) {
            (None, false) => return,
            (None, true) => {
                if let Some(at) = g.kit.players[usize::from(from)].vote_again
                    && now < at
                {
                    let text = format!(
                        "You can call another surrender vote in {} s.",
                        at.saturating_duration_since(now).as_secs() + 1
                    );
                    notify(g.kit.me, peers, events, |p| p == from, &text);
                    return;
                }
                g.kit.votes.push((
                    team,
                    Vote {
                        by: from,
                        yes: 1 << from,
                        needed: 0,
                        until: now + VOTE_TIME,
                    },
                ));
                let text = format!("{name} asks to surrender.");
                notify(
                    g.kit.me,
                    peers,
                    events,
                    |p| g.kit.team(p) == Some(team),
                    &text,
                );
            }
            (Some(i), true) => g.kit.votes[i].1.yes |= 1 << from,
            (Some(_), false) => {
                let why = format!("{name} voted not to surrender.");
                g.kit.end_vote(peers, events, team, &why, now);
                return;
            }
        }
        self.settle_votes(now, Some(team));
    }

    /// Host: count each open vote again (players may have left): pass the
    /// ones every human still in the match on the team has said yes to, end
    /// the ones with nobody left to vote, and tell the teams how the rest stand
    /// (`touched`, whose vote just changed, always).
    fn settle_votes(&mut self, now: Instant, touched: Option<u8>) {
        let Some((g, peers, events)) = self.host_parts() else {
            return;
        };
        // The host is always here; joiners until they leave for
        // good. A joiner who lost connection still counts, so nobody's
        // yes is taken for granted while they're reconnecting.
        let here = (peers.iter().filter(|p| !p.gone))
            .filter_map(|p| p.player)
            .fold(1u8 << g.kit.me, |m, p| m | 1 << p);
        let mut passed = Vec::new();
        let mut changed = Vec::new();
        let mut empty = Vec::new();
        for (team, vote) in &mut g.kit.votes {
            let humans = (g.kit.players.iter().enumerate())
                .filter(|(p, k)| k.team == *team && k.human && here & (1 << p) != 0)
                .fold(0u8, |m, (p, _)| m | 1 << p);
            let before = (vote.yes, vote.needed);
            vote.yes &= humans;
            vote.needed = humans.count_ones() as u8;
            if humans == 0 {
                // Everyone on the team has left the match.
                empty.push(*team);
            } else if vote.yes == humans {
                passed.push(*team);
            } else if (vote.yes, vote.needed) != before || touched == Some(*team) {
                changed.push(*team);
            }
        }
        for team in changed {
            g.kit.send_votes(peers, team, now);
        }
        for team in empty {
            let why = "The surrender vote ended: nobody on the team is left to answer it.";
            g.kit.end_vote(peers, events, team, why, now);
        }
        for team in passed {
            g.kit.votes.retain(|(t, _)| *t != team);
            g.kit.surrendered.push(team);
            let players: Vec<PlayerId> = (0..g.kit.players.len() as PlayerId)
                .filter(|&p| g.kit.team(p) == Some(team))
                .collect();
            // Everyone on the team concedes, in the next turn closed.
            g.inbox.extend(players.iter().map(|&player| PlayerCommand {
                player,
                command: Command::Concede,
            }));
            let names: Vec<String> = (players.iter())
                .map(|&p| name_of(&g.kit.names, p))
                .collect();
            g.kit.send_votes(peers, team, now);
            let text = format!("{} surrendered.", names.join(" and "));
            notify(g.kit.me, peers, events, |_| true, &text);
        }
    }

    /// Host: player `from` pauses the match (`on`) or carries on.
    fn kit_pause(&mut self, from: PlayerId, on: bool, now: Instant) {
        let Some((g, peers, events)) = self.host_parts() else {
            return;
        };
        if g.kit.team(from).is_none() {
            return;
        }
        let name = name_of(&g.kit.names, from);
        if !on {
            if g.kit.hold.is_some_and(|hold| hold.can_resume(from, now)) {
                g.release_hold(peers, events, &format!("{name} carried on."), now);
            }
            return;
        }
        if g.go_at.is_none() || g.kit.hold.is_some() || !g.waiting_for.is_empty() {
            return;
        }
        if g.kit.pauses_left(from) == 0 {
            let text = "You have no pauses left in this match.";
            notify(g.kit.me, peers, events, |p| p == from, text);
            return;
        }
        g.kit.players[usize::from(from)].pauses_used += 1;
        g.kit.hold = Some(Hold {
            player: from,
            until: now + PAUSE_LONGEST,
        });
        let left = g.kit.pauses_left(from);
        g.kit.send_hold(peers, |_| true, now);
        let text = format!(
            "{name} paused the match ({left} pause{} left).",
            if left == 1 { "" } else { "s" }
        );
        notify(g.kit.me, peers, events, |_| true, &text);
    }

    /// Host, every pump: pauses and votes that ran out, and votes whose
    /// voters left.
    fn kit_tick(&mut self, now: Instant) {
        let Some((g, peers, events)) = self.host_parts() else {
            return;
        };
        if g.kit.hold.is_some_and(|hold| now >= hold.until) {
            g.release_hold(peers, events, "The pause ran out: carrying on.", now);
        }
        if g.kit.votes.is_empty() {
            return;
        }
        let late: Vec<u8> = (g.kit.votes.iter())
            .filter(|(_, v)| now >= v.until)
            .map(|(t, _)| *t)
            .collect();
        for team in late {
            g.kit
                .end_vote(peers, events, team, "The surrender vote ran out.", now);
        }
        self.settle_votes(now, None);
    }
}

impl HostGame {
    /// End the pause and carry on from now, without rushing.
    fn release_hold(
        &mut self,
        peers: &mut [Peer],
        events: &mut Vec<MatchEvent>,
        why: &str,
        now: Instant,
    ) {
        if self.kit.hold.take().is_none() {
            return;
        }
        if self.waiting_for.is_empty() {
            self.restart_turns(now);
        }
        self.kit.send_hold(peers, |_| true, now);
        notify(self.kit.me, peers, events, |_| true, why);
    }

    /// Turns carry on from `now`: none piled up while the match stood.
    fn restart_turns(&mut self, now: Instant) {
        if self.go_at.is_some() {
            (self.go_at, self.go_from) = (Some(now), self.clock);
        }
    }
}

impl HostKit {
    /// A team's vote fails; its caller waits to call another.
    fn end_vote(
        &mut self,
        peers: &mut [Peer],
        events: &mut Vec<MatchEvent>,
        team: u8,
        why: &str,
        now: Instant,
    ) {
        let Some(i) = self.votes.iter().position(|(t, _)| *t == team) else {
            return;
        };
        let (_, vote) = self.votes.remove(i);
        if let Some(k) = self.players.get_mut(usize::from(vote.by)) {
            k.vote_again = Some(now + VOTE_AGAIN_AFTER);
        }
        self.send_votes(peers, team, now);
        notify(self.me, peers, events, |p| self.team(p) == Some(team), why);
    }

    /// Tell a team's joiners how its vote stands.
    fn send_votes(&self, peers: &mut [Peer], team: u8, now: Instant) {
        let msg = match self.votes.iter().find(|(t, _)| *t == team) {
            Some((_, v)) => Msg::Vote {
                by: v.by,
                yes: v.yes,
                needed: v.needed,
                seconds: v.until.saturating_duration_since(now).as_secs() as u16,
            },
            None => Msg::Vote {
                by: NOBODY,
                yes: 0,
                needed: 0,
                seconds: 0,
            },
        };
        send_where(peers, &msg, |p| self.team(p) == Some(team));
    }

    /// Tell the joiners `to` picks the pause as it stands, and their
    /// pauses left.
    fn send_hold(&self, peers: &mut [Peer], to: impl Fn(PlayerId) -> bool, now: Instant) {
        let (who, seconds) = self.hold.map_or((NOBODY, 0), |hold| {
            let left = hold.until.saturating_duration_since(now);
            (hold.player, left.as_secs() as u16)
        });
        for peer in peers.iter_mut().filter(|p| !p.gone) {
            if let Some(p) = peer.player.filter(|&p| to(p)) {
                peer.link.send(&Msg::Hold {
                    who,
                    seconds,
                    yours: self.pauses_left(p),
                });
            }
        }
    }
}

/// One more than a joiner's own limit lets through, on the host: a
/// joiner's lines can arrive bunched up, and the joiner has already shown
/// them as said. The host's own player gets no slack.
fn slack(from: PlayerId, host: PlayerId) -> usize {
    usize::from(from != host)
}

/// Send `msg` to every connected player `to` picks.
fn send_where(peers: &mut [Peer], msg: &Msg, to: impl Fn(PlayerId) -> bool) {
    for peer in peers.iter_mut().filter(|p| !p.gone) {
        if peer.player.is_some_and(&to) {
            peer.link.send(msg);
        }
    }
}

/// A notice for the players `to` picks, the `host`'s own included.
fn notify(
    host: PlayerId,
    peers: &mut [Peer],
    events: &mut Vec<MatchEvent>,
    to: impl Fn(PlayerId) -> bool,
    text: &str,
) {
    let msg = Msg::Notice { text: text.into() };
    send_where(peers, &msg, &to);
    if to(host) {
        events.push(MatchEvent::Notice(text.into()));
    }
}

/// A Hi or KeyReply packet: the header and a public key.
fn key_packet(kind: Kind, key: &[u8; 32]) -> Vec<u8> {
    let mut w = Writer::new();
    header(&mut w, kind);
    w.buf.extend_from_slice(key);
    w.buf
}

fn h_name(role: &Role, index: usize) -> String {
    match role {
        Role::Host(h) => h.peers[index].name.clone(),
        _ => String::new(),
    }
}

/// A first-person command (docs/46): `Steer`, `Strike` or `Guard`.
fn is_steering(command: &Command) -> bool {
    matches!(
        command,
        Command::Steer { .. } | Command::Strike { .. } | Command::Guard { .. }
    )
}

/// Drop the `Steer` waiting in `inbox` that `new` (a `Steer` for the same
/// regiment from the same player) makes stale, and say whether there was
/// one (docs/46 5.6). The caller then queues `new` at the back, so it keeps
/// its place among the player's later orders.
///
/// Only the player's latest waiting command qualifies, and only when it is
/// a `Steer` for that regiment that is not a `Dodge` (a one-shot, which a
/// newer steer must not swallow): dropping a `Steer` from before a
/// `Strike`, `Guard` or `Cast` would change what those find when they are
/// applied. Nor does a closing `Stop` replace a waiting walking `Steer`: that
/// one may be the first steer that makes the hero take command, and the `Stop`
/// alone would not.
fn coalesce_steer(inbox: &mut VecDeque<PlayerCommand>, new: &PlayerCommand) -> bool {
    let Command::Steer {
        regiment,
        gait: new_gait,
        ..
    } = new.command
    else {
        return false;
    };
    let Some(at) = inbox.iter().rposition(|c| c.player == new.player) else {
        return false;
    };
    match inbox[at].command {
        Command::Steer {
            regiment: old,
            gait,
            ..
        } if old == regiment
            && gait != Gait::Dodge
            && (new_gait != Gait::Stop || gait == Gait::Stop) =>
        {
            inbox.remove(at);
            true
        }
        _ => false,
    }
}

/// Split commands into batches that each fit a packet.
fn batches(commands: impl IntoIterator<Item = PlayerCommand>) -> Vec<Vec<PlayerCommand>> {
    let mut batches: Vec<Vec<PlayerCommand>> = Vec::new();
    let mut bytes = 0;
    for c in commands {
        let n = command_size(&c);
        match batches.last_mut() {
            Some(last) if bytes + n <= MAX_BUNDLE_BYTES => {
                bytes += n;
                last.push(c);
            }
            _ => {
                bytes = n;
                batches.push(vec![c]);
            }
        }
    }
    batches
}

/// Queued orders as messages that each fit a packet.
fn orders_messages(outbox: &mut Vec<PlayerCommand>) -> Vec<Msg> {
    (batches(outbox.drain(..)).into_iter())
        .map(|commands| Msg::Orders { commands })
        .collect()
}

/// A turn as messages that each fit a packet: one, but for a turn played
/// on one machine alone, which had no such limit ([`Lan::resume`]).
fn bundles(turn: u32, commands: &[PlayerCommand]) -> impl Iterator<Item = Msg> {
    let mut batches = batches(commands.iter().cloned());
    if batches.is_empty() {
        batches.push(Vec::new());
    }
    let last = batches.len() - 1;
    (batches.into_iter().enumerate()).map(move |(i, commands)| Msg::Bundle {
        turn,
        commands,
        more: i < last,
    })
}

/// Once everyone has loaded, begin: close the first turns (the first holds
/// every army's deployment).
fn start_turns(h: &mut Host, now: Instant) {
    let Some(g) = &mut h.game else { return };
    if g.go_at.is_some() || !g.host_loaded {
        return;
    }
    // (Nobody has to be there for a saved match to come up on the host: it
    // stands until they are.)
    let waiting = g.gathering.is_none()
        && (h.peers.iter()).any(|p| p.player.is_some() && !p.loaded && !p.gone);
    if waiting {
        return;
    }
    (g.go_at, g.go_from) = (Some(now), g.clock);
    for turn in g.next_close..g.clock + g.delay {
        close_turn(h, turn);
    }
}

/// A number nobody can guess, for a pass; 0, which opens nothing, if the system has no
/// randomness to give.
fn new_pass() -> u128 {
    let mut bytes = [0; 16];
    if getrandom::fill(&mut bytes).is_err() {
        return 0;
    }
    u128::from_le_bytes(bytes)
}

impl Host {
    /// The host's own player.
    fn me(&self) -> PlayerId {
        self.game.as_ref().map_or(0, |g| g.kit.me)
    }

    /// Why someone who asks to join a match under way can't.
    fn no_place(&self) -> String {
        match &self.game {
            Some(g) if g.gathering.is_some() => format!(
                "That is a saved match, waiting for {}. Play under the name you had in it to take your place.",
                g.waiting_for
            ),
            _ => "That game has already started.".into(),
        }
    }

    /// Whether `ip` has used up its wrong passwords for now: its guesses go
    /// unanswered, and it gets no key exchange to guess with.
    fn out_of_guesses(&mut self, ip: IpAddr, now: Instant) -> bool {
        self.guesses.retain(|&(_, at)| now < at + GUESS_WINDOW);
        self.guesses.iter().filter(|&&(g, _)| g == ip).count() >= MAX_GUESSES
    }
}

/// Take commands from the inbox for `turn` and send the bundle to everyone.
fn close_turn(h: &mut Host, turn: u32) {
    let Some(g) = &mut h.game else { return };
    let mut commands = Vec::new();
    let mut bytes = 0;
    while let Some(c) = g.inbox.front() {
        let n = command_size(c);
        if bytes + n > MAX_BUNDLE_BYTES && !commands.is_empty() {
            break;
        }
        bytes += n;
        commands.extend(g.inbox.pop_front());
    }
    for p in h.peers.iter_mut().filter(|p| p.player.is_some() && !p.gone) {
        for bundle in bundles(turn, &commands) {
            p.link.send(&bundle);
        }
    }
    g.history.push(commands);
    g.next_close = turn + 1;
}

/// Look at the round trips again and move the input delay a turn toward
/// what the most uneven link needs (docs/11-networking.md, "Input delay").
fn adapt_delay(h: &mut Host) {
    let Some(g) = &mut h.game else { return };
    let worst = h
        .peers
        .iter()
        .filter(|p| p.player.is_some() && p.active())
        // Only how uneven the trips are: a joiner's clock starts when the
        // first turns arrive, so the trip itself is behind it already, and
        // only a turn slower than those eats into its buffer.
        .filter_map(|p| p.link.rtt().map(|_| p.link.jitter() * 2))
        .max();
    let Some(worst) = worst else { return };
    let wanted = ((worst + DELAY_MARGIN).as_nanos().div_ceil(TURN.as_nanos()) as u32)
        .clamp(MIN_DELAY, MAX_DELAY);
    let before = g.delay;
    if wanted > g.delay {
        g.delay += 1;
        g.lower_votes = 0;
    } else if wanted < g.delay {
        g.lower_votes += 1;
        if g.lower_votes >= DELAY_LOWER_AFTER {
            g.delay -= 1;
            g.lower_votes = 0;
        }
    } else {
        g.lower_votes = 0;
    }
    if g.delay != before {
        for p in h.peers.iter_mut().filter(|p| !p.gone) {
            p.link.send(&Msg::Delay {
                turns: g.delay as u8,
            });
        }
    }
}

impl HostGame {
    /// The match `start`, about to begin.
    fn new(start: MatchStart, slots: Vec<usize>, map_hash: u64, now: Instant) -> HostGame {
        let players = start.players.len();
        HostGame {
            go_at: None,
            go_from: 0,
            gathering: None,
            started_at: now,
            host_loaded: false,
            clock: 0,
            handed: 0,
            behind_since: None,
            next_close: 0,
            delay: INPUT_DELAY,
            lower_votes: 0,
            waiting_for: String::new(),
            history: Vec::new(),
            map_hash,
            slots,
            ips: vec![None; players],
            passes: (0..players).map(|_| new_pass()).collect(),
            inbox: VecDeque::new(),
            hashes: VecDeque::new(),
            theirs: Vec::new(),
            desynced: Vec::new(),
            kit: HostKit::new(&start),
            start,
        }
    }

    /// The match's start as player `you` is told it, with the input delay
    /// as it is now.
    fn start_msg(&self, you: PlayerId) -> Msg {
        Msg::Start {
            map_hash: self.map_hash,
            settings: self.start.settings.clone(),
            players: self.start.players.clone(),
            you,
            input_delay: self.delay as u8,
            pass: self.passes.get(usize::from(you)).copied().unwrap_or(0),
            id: self.start.id,
        }
    }

    /// The people's places in the match but the host's.
    fn others(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.start.players.len())
            .filter(|&i| i != usize::from(self.kit.me))
            .filter(|&i| self.start.players[i].kind == SlotKind::Human)
    }

    /// Those whose player is not `here`.
    fn away<'a>(
        &'a self,
        peers: &'a [Peer],
        here: impl Fn(&Peer) -> bool + 'a,
    ) -> impl Iterator<Item = usize> + 'a {
        self.others()
            .filter(move |&i| !(peers.iter()).any(|p| p.player == Some(i as PlayerId) && here(p)))
    }

    /// How many seconds more the match waits for someone, as the players
    /// are told it.
    fn wait_left(&self, peers: &[Peer], now: Instant) -> u16 {
        if self.gathering.is_some() {
            NO_HURRY
        } else {
            reconnect_left(peers, now).as_secs() as u16
        }
    }
}

/// How long the match will wait for the first of the lost players.
fn reconnect_left(peers: &[Peer], now: Instant) -> Duration {
    peers
        .iter()
        .filter(|p| !p.gone)
        .filter_map(|p| p.lost_at)
        .map(|t| RECONNECT_WAIT.saturating_sub(now.saturating_duration_since(t)))
        .min()
        .unwrap_or_default()
}

/// One turn of a match, handed out to be simulated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    /// Everyone's orders, in the order they are given.
    pub orders: Vec<PlayerCommand>,
    /// When it was due, a little before the frame that asked for it: what
    /// is drawn moves by this clock, or marching would stutter with the
    /// frames.
    pub due: Instant,
}

/// Let the turns that have come due on the host's clock come due, closing
/// the ones they set off. They don't wait for this machine's simulation
/// unless it is far behind ([`MAX_HOST_LAG`]).
fn run_clock(h: &mut Host, now: Instant) {
    loop {
        let Some(g) = &mut h.game else { return };
        // (A saved match gone on with plays on to where it stands.)
        let stands = g.gathering.is_none_or(|from| g.clock >= from);
        if (!g.waiting_for.is_empty() && stands) || g.kit.hold.is_some() {
            return;
        }
        let Some(go) = g.go_at else { return };
        if now < go + TURN * (g.clock - g.go_from) {
            return;
        }
        // (The turn that came due last is only just being asked for.)
        if g.clock > g.handed + 1 {
            g.behind_since.get_or_insert(now);
        }
        let slow =
            (g.behind_since).is_some_and(|t| now.saturating_duration_since(t) > HITCH_LONGEST);
        let ahead = if slow { SLOW_HOST_LAG } else { MAX_HOST_LAG };
        if g.clock >= g.handed + ahead {
            // Carry on from when it moves again rather than rush everyone.
            g.restart_turns(now);
            return;
        }
        g.clock += 1;
        if g.clock.is_multiple_of(DELAY_EVERY) {
            adapt_delay(h);
        }
        // Close turns up to the delay ahead. When the delay has just
        // shortened none closes this turn; when it has lengthened an extra
        // (empty) one does.
        while let Some(g) = &h.game
            && g.next_close < g.clock + g.delay
        {
            close_turn(h, g.next_close);
        }
    }
}

/// The next turn for the host's own simulation, if one has come due.
fn host_turn(h: &mut Host, now: Instant) -> Option<Turn> {
    run_clock(h, now);
    let g = h.game.as_mut()?;
    if g.handed >= g.clock {
        return None;
    }
    let go = g.go_at?;
    let due = match g.handed.checked_sub(g.go_from) {
        Some(since) => go + TURN * since,
        // Due before the clock was last set going again.
        None => (go.checked_sub(TURN * (g.go_from - g.handed))).unwrap_or(go),
    };
    let orders = g.history.get(g.handed as usize).cloned()?;
    g.handed += 1;
    if g.handed == g.clock {
        g.behind_since = None;
    }
    Some(Turn {
        orders,
        due: due.min(now),
    })
}

/// How long a joiner waits on a silent host before giving up. Until the
/// first turn arrives the host may still be building its world, which takes
/// it off the network, so it has as long as anyone has to load.
fn client_timeout(c: &Client) -> Duration {
    let Some(g) = &c.game else {
        return HOST_TIMEOUT;
    };
    let limit = if g.on_drop == OnDrop::Wait {
        RECONNECT_WAIT
    } else {
        HOST_TIMEOUT
    };
    if g.no_turn_yet() {
        limit.max(LOAD_TIMEOUT)
    } else {
        limit
    }
}

/// What `link` should send now: while it has a long backlog (a player
/// catching up on a whole match, or the hashes of one) and the other side
/// is answering, a burst once a round trip; else a packet when there is
/// news or the keepalive is due.
fn due_packets(link: &mut Link, now: Instant, all: bool, keepalive: Duration) -> Vec<Vec<u8>> {
    let answering = now - link.last_heard < Duration::from_secs(1);
    if answering && link.backlog() > CATCH_UP_BACKLOG && !all {
        let round = link.rtt().unwrap_or(BURST_GAP).max(BURST_GAP);
        if now - link.last_sent >= round {
            link.packets(now, CATCH_UP_BURST)
        } else {
            Vec::new()
        }
    } else if all || link.fresh || now - link.last_sent >= keepalive {
        vec![link.packet(now)]
    } else {
        Vec::new()
    }
}

impl ClientGame {
    /// Nothing has come from the host since the match's start: it may still
    /// be building its world.
    fn no_turn_yet(&self) -> bool {
        self.next_turn == 0 && self.ready.is_empty()
    }

    /// Far more turns waiting than a slow or uneven network accounts for
    /// (a rejoin, or this machine stalled): catch up as fast as it can.
    fn behind(&self) -> bool {
        self.ready.len() as u32 > self.delay + CATCH_UP_AFTER
    }

    /// No more turns waiting than the host hands out ahead of time.
    fn is_level(&self) -> bool {
        self.ready.len() as u32 <= self.delay + 1
    }

    /// Spare turns kept against a slow one: a turn, or what the host's
    /// delay sets aside for an uneven link.
    fn spare_kept(&self) -> u32 {
        SPARE_KEPT.max(self.delay.saturating_sub(1))
    }

    /// Start a new look at the fewest turns waiting.
    fn reset_spare(&mut self) {
        self.spare = u32::MAX;
        self.looked = 0;
    }
}

/// The next turn on a joiner, by its own clock: one every [`TURN`] while
/// turns are waiting. The clock is a jitter buffer. It starts when the
/// first turns arrive, moves later when a turn comes late (so the next
/// ones, as slow, come in time), and earlier when turns have been waiting
/// longer than needed for [`SPARE_EVERY`] turns (so a network that got
/// faster, or a stall caught up, doesn't keep this machine further behind
/// the host than it needs to be: docs/11-networking.md, "Order lag").
fn client_turn(g: &mut ClientGame, now: Instant) -> Option<Turn> {
    if g.ready.is_empty() {
        // A turn due and none here: it is late, and the clock starts
        // again when it comes.
        if g.due.is_some_and(|due| now >= due) {
            g.due = None;
            g.starved = Some(now);
        }
        return None;
    }
    g.starved = None;
    let late = g.due.is_none();
    let due = *g.due.get_or_insert(now);
    if now < due && !g.behind() {
        return None;
    }
    // After a stall, don't rush the turns that piled up on the clock.
    let stalled = now > due + TURN * 2;
    if now < due {
        // Far behind: as fast as it can, and the clock stays, so it moves
        // a turn earlier.
    } else {
        let base = if stalled { now } else { due };
        // Spare turns play at twice the pace, so the clock moves earlier
        // half a turn at a time, at most one turn a frame.
        let step = if g.rush > 0 { TURN / 2 } else { TURN };
        g.rush = g.rush.saturating_sub(1);
        g.due = Some(base + step);
    }
    g.next_turn += 1;
    let orders = g.ready.pop_front()?;
    let waiting = g.ready.len() as u32;
    let extra = waiting.saturating_sub(g.spare_kept());
    if late || stalled {
        // Turns that came in a burst are spare already.
        g.rush = extra;
        g.reset_spare();
    } else if extra > BACKLOG {
        // A backlog (a stall caught up, the end of a rejoin): off at once.
        g.rush = g.rush.max(extra);
    } else {
        g.spare = g.spare.min(waiting);
        g.looked += 1;
        if g.looked >= SPARE_EVERY {
            g.rush = g.spare.saturating_sub(g.spare_kept());
            g.reset_spare();
        }
    }
    if let Some(kept_up) = g.rejoining {
        let kept_up = if !g.is_level() { 0 } else { kept_up + 1 };
        g.rejoining = (kept_up < CAUGHT_UP_TURNS).then_some(kept_up);
    }
    let due = if stalled { now } else { due.min(now) };
    Some(Turn { orders, due })
}

impl Lan {
    /// Begin joining `target` without waiting: [`Lan::joining`] says how it
    /// went. (The menus' [`Network::join`] waits for the answer.)
    pub fn start_join(
        &mut self,
        me: &Profile,
        target: &str,
        password: &str,
    ) -> Result<(), NetError> {
        let target = target.trim();
        if target.is_empty() {
            return Err(NetError::BadAddress("Type an address or join code".into()));
        }
        let addr = parse_address(target)?;
        self.leave();
        let socket = self
            .net
            .bind(0)
            .map_err(|e| NetError::Unavailable(format!("Network error: {e}")))?;
        self.socket = Some(socket);
        let start = self.net.now();
        let keys = KeyPair::new()
            .ok_or_else(|| NetError::Unavailable("No randomness for a secure link".into()))?;
        let mut link = Link::new(start);
        link.send(&Msg::Hello {
            version: self.id.version.clone(),
            data_hash: self.id.data_hash,
            name: short_name(&me.name),
            faction: me.faction,
            color: me.color,
            pass: me.pass,
        });
        self.role = Role::Client(Box::new(Client {
            host: addr,
            keys,
            password: password.trim().to_string(),
            hi_sent: None,
            link,
            slot: None,
            lobby: None,
            game: None,
        }));
        self.joining_since = Some(start);
        Ok(())
    }

    /// While a join started by [`Lan::start_join`] waits, talk to the host
    /// and say how it went: `None` while there is no answer yet.
    pub fn joining(&mut self) -> Option<Result<(), NetError>> {
        let start = self.joining_since?;
        let now = self.net.now();
        self.flush(now, false);
        self.pump(now);
        let done = match &self.role {
            // A player rejoining a match in progress gets its start.
            Role::Client(c) if c.lobby.is_some() || c.game.is_some() => Ok(()),
            Role::Client(c) if now - start > JOIN_TIMEOUT => {
                let addr = c.host;
                self.leave();
                Err(NetError::Refused(format!(
                    "No answer from {addr}. Is a game hosted there, on the same network and build?"
                )))
            }
            Role::Client(_) => return None,
            _ => {
                let why = self.events.iter().rev().find_map(|e| match e {
                    NetEvent::Left(why) => Some(why.clone()),
                    NetEvent::Started(_) => None,
                });
                self.events.clear();
                Err(NetError::Refused(why.unwrap_or_else(|| "Refused".into())))
            }
        };
        self.joining_since = None;
        Some(done)
    }
}

/// A lobby made ready for round 2 of a Siege played on both sides: a
/// human place nobody `held` now is the computer's, every side swaps
/// ([`swap_sides`]), and the other people say again that they are ready.
fn round_two(lobby: &mut LobbyState, held: impl Fn(usize) -> bool) {
    let host = lobby.local_slot;
    for i in (0..MAX_PLAYERS).filter(|&i| i != host) {
        if lobby.slots[i].kind == SlotKind::Human && !held(i) {
            apply_edit(lobby, host, true, i, SlotEdit::Kind(SlotKind::Ai));
        }
    }
    swap_sides(&mut lobby.slots);
    for (i, s) in lobby.slots.iter_mut().enumerate() {
        if s.kind == SlotKind::Human {
            s.ready = i == host;
        }
    }
}

impl Network for Lan {
    fn host(
        &mut self,
        me: &Profile,
        settings: LobbySettings,
        password: &str,
    ) -> Result<(), NetError> {
        self.leave();
        let socket = self.bind_host()?;
        let port = socket.local_addr().map_or(DEFAULT_PORT, |a| a.port());
        let invite = joincode::invite(port, joincode::tailscale_ip(), joincode::local_ip());
        let mut slots: [Slot; MAX_PLAYERS] = std::array::from_fn(Slot::open);
        slots[0] = Slot {
            kind: SlotKind::Human,
            name: short_name(&me.name),
            faction: me.faction,
            color: me.color % COLORS,
            team: 0,
            ready: true,
            version: self.id.version.clone(),
            ai_level: DEFAULT_AI_LEVEL,
            army: Vec::new(),
        };
        self.socket = Some(socket);
        self.role = Role::Host(Box::new(Host {
            password: password.trim().to_string(),
            invite,
            guesses: Vec::new(),
            lobby: LobbyState {
                slots,
                settings,
                local_slot: 0,
                is_host: true,
                host_version: self.id.version.clone(),
            },
            peers: Vec::new(),
            sent: None,
            game: None,
        }));
        Ok(())
    }

    fn discovered(&mut self) -> &[DiscoveredGame] {
        if matches!(self.role, Role::Idle) && self.finder.is_none() {
            self.finder = self.net.bind(0).ok();
        }
        self.find(self.net.now());
        &self.games
    }

    fn invite(&self) -> Option<(&str, &str)> {
        match &self.role {
            Role::Host(h) => h
                .invite
                .as_ref()
                .map(|i| (i.text.as_str(), i.code.as_str())),
            _ => None,
        }
    }

    fn join(&mut self, me: &Profile, target: &str, password: &str) -> Result<(), NetError> {
        self.start_join(me, target, password)?;
        // Wait for the host's answer: the lobby, or a refusal.
        loop {
            if let Some(done) = self.joining() {
                return done;
            }
            self.net.sleep(Duration::from_millis(5));
        }
    }

    fn lobby(&self) -> Option<&LobbyState> {
        match &self.role {
            Role::Host(h) => Some(&h.lobby),
            Role::Client(c) => c.lobby.as_ref(),
            Role::Idle => None,
        }
    }

    fn edit_slot(&mut self, slot: usize, edit: SlotEdit) {
        match &mut self.role {
            Role::Host(h) if h.game.is_none() => {
                let host = h.lobby.local_slot;
                apply_edit(&mut h.lobby, host, true, slot, edit);
            }
            Role::Client(c) if c.game.is_none() => {
                c.link.send(&Msg::Edit {
                    slot: slot as u8,
                    edit,
                });
            }
            _ => return,
        }
        self.sync_lobby();
        self.flush(self.net.now(), false);
    }

    fn edit_settings(&mut self, mut settings: LobbySettings) {
        if let Role::Host(h) = &mut self.role
            && h.game.is_none()
        {
            settings.keep_rounds_from(&h.lobby.settings);
            h.lobby.settings = settings;
            self.sync_lobby();
        }
    }

    fn start_match(&mut self) -> Result<MatchStart, NetError> {
        let map_hash = self.id.map_hash;
        let Role::Host(h) = &mut self.role else {
            return Err(NetError::Refused("Only the host starts the match".into()));
        };
        if h.game.is_some() {
            return Err(NetError::Refused("The match has already started".into()));
        }
        if let Some(why) = h.lobby.start_blocker() {
            return Err(NetError::Refused(why));
        }
        // With nobody else on the network, the match runs on this machine
        // alone, with no input delay, and the lobby closes (nobody could
        // join a match it will never start).
        if !h.peers.iter().any(|p| p.slot.is_some() && !p.gone) {
            let start = h.lobby.match_start(None);
            self.leave();
            return Ok(start);
        }
        // The world is seeded with the map seed, so the lobby's settings
        // are all a joiner needs to make the same battle.
        let mut start = h.lobby.match_start(Some(h.lobby.settings.map_seed));
        start.id = new_pass() as u64;
        let slots = (0..MAX_PLAYERS).filter(|&i| h.lobby.slots[i].occupied());
        let mut g = HostGame::new(
            start.clone(),
            slots.collect(),
            map_hash(&start.settings, start.players.len()),
            self.net.now(),
        );
        for p in h.peers.iter_mut().filter(|p| !p.gone) {
            let Some(slot) = p.slot else { continue };
            let you = g.slots.iter().position(|&s| s == slot).unwrap_or(0) as PlayerId;
            p.player = Some(you);
            if let Some(ip) = g.ips.get_mut(usize::from(you)) {
                *ip = Some(p.addr.ip());
            }
            p.link.send(&g.start_msg(you));
        }
        h.game = Some(g);
        self.flush(self.net.now(), true);
        Ok(start)
    }

    fn pass(&self) -> Option<u128> {
        self.pass
    }

    fn leave(&mut self) {
        let now = self.net.now();
        match &mut self.role {
            Role::Host(h) => {
                let reason = if h.game.is_some() {
                    "The host left the match."
                } else {
                    "The host closed the lobby."
                };
                for p in h.peers.iter_mut().filter(|p| !p.gone) {
                    p.link.send(&Msg::Bye {
                        reason: reason.into(),
                    });
                }
            }
            Role::Client(c) => c.link.send(&Msg::Bye {
                reason: "left".into(),
            }),
            Role::Idle => {}
        }
        // Goodbyes are not waited on: send them twice in case one is lost.
        self.flush(now, true);
        self.flush(now, true);
        self.role = Role::Idle;
        self.joining_since = None;
        self.socket = None;
        self.finder = None;
        self.last_query = None;
        self.found.clear();
        self.games.clear();
        // Nothing from this session carries over into the next.
        self.events.clear();
        self.match_events.clear();
    }

    fn poll(&mut self) -> Vec<NetEvent> {
        self.pump(self.net.now());
        std::mem::take(&mut self.events)
    }
}

impl Drop for Lan {
    /// Quitting the game says goodbye, so the others hear at once rather
    /// than after a silence.
    fn drop(&mut self) {
        if !matches!(self.role, Role::Idle) {
            self.leave();
        }
    }
}

/// `ip:port`, a join code, or an IP or host name on the default port.
fn parse_address(target: &str) -> Result<SocketAddr, NetError> {
    if let Ok(a) = target.parse::<SocketAddr>() {
        return Ok(a);
    }
    if let Some(a) = joincode::decode(target) {
        return Ok(a);
    }
    if let Ok(ip) = target.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, DEFAULT_PORT));
    }
    let with_port = if target.contains(':') {
        target.to_string()
    } else {
        format!("{target}:{DEFAULT_PORT}")
    };
    with_port
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.find(std::net::SocketAddr::is_ipv4))
        .ok_or_else(|| {
            NetError::BadAddress(format!(
                "\"{target}\" is not an address or join code. Type the code the host's lobby shows, or their IP, like 192.168.1.20."
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_parse() {
        assert_eq!(
            parse_address("192.168.1.20").unwrap(),
            "192.168.1.20:47820".parse().unwrap()
        );
        assert_eq!(
            parse_address("10.0.0.2:5000").unwrap(),
            "10.0.0.2:5000".parse().unwrap()
        );
        assert!(matches!(
            parse_address("not an address!"),
            Err(NetError::BadAddress(_))
        ));
    }

    fn hero(index: u32) -> gc_sim::RegimentHandle {
        gc_sim::RegimentHandle {
            index,
            generation: 1,
        }
    }

    fn steer(player: PlayerId, index: u32, gait: Gait, seq: u8) -> PlayerCommand {
        PlayerCommand {
            player,
            command: Command::Steer {
                regiment: hero(index),
                move_heading: gc_fixed::Angle(1),
                face: gc_fixed::Angle(2),
                gait,
                seq,
            },
        }
    }

    fn queue(inbox: &mut VecDeque<PlayerCommand>, c: PlayerCommand) {
        coalesce_steer(inbox, &c);
        inbox.push_back(c);
    }

    fn seqs(inbox: &VecDeque<PlayerCommand>) -> Vec<u8> {
        inbox
            .iter()
            .filter_map(|c| match c.command {
                Command::Steer { seq, .. } => Some(seq),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_newer_steer_replaces_the_one_waiting() {
        let mut inbox = VecDeque::new();
        queue(&mut inbox, steer(1, 5, Gait::Walk, 1));
        queue(&mut inbox, steer(1, 5, Gait::Sprint, 2));
        queue(&mut inbox, steer(1, 5, Gait::Sprint, 3));
        assert_eq!(seqs(&inbox), [3]);
        // Another hero, another player: each keeps its own.
        queue(&mut inbox, steer(1, 6, Gait::Walk, 4));
        queue(&mut inbox, steer(2, 5, Gait::Walk, 5));
        assert_eq!(seqs(&inbox), [3, 4, 5]);
    }

    #[test]
    fn a_stop_never_replaces_a_waiting_walking_steer() {
        let mut inbox = VecDeque::new();
        queue(&mut inbox, steer(1, 5, Gait::Walk, 1));
        queue(&mut inbox, steer(1, 5, Gait::Stop, 2));
        assert_eq!(
            seqs(&inbox),
            [1, 2],
            "the walk may be the one taking command"
        );
        // A Stop is still replaced by what follows it, and by another Stop.
        queue(&mut inbox, steer(1, 5, Gait::Stop, 3));
        assert_eq!(seqs(&inbox), [1, 3]);
        queue(&mut inbox, steer(1, 5, Gait::Walk, 4));
        assert_eq!(seqs(&inbox), [1, 4]);
    }

    #[test]
    fn a_steer_never_swallows_what_came_between_or_a_dodge() {
        let mut inbox = VecDeque::new();
        queue(&mut inbox, steer(1, 5, Gait::Walk, 1));
        queue(
            &mut inbox,
            PlayerCommand {
                player: 1,
                command: Command::Guard {
                    regiment: hero(5),
                    up: true,
                },
            },
        );
        queue(&mut inbox, steer(1, 5, Gait::Walk, 2));
        assert_eq!(seqs(&inbox), [1, 2]);
        // Another player's order in between does not matter.
        let mut inbox = VecDeque::new();
        queue(&mut inbox, steer(1, 5, Gait::Dodge, 1));
        queue(&mut inbox, steer(1, 5, Gait::Walk, 2));
        assert_eq!(seqs(&inbox), [1, 2], "a dodge is kept");
        queue(&mut inbox, steer(2, 9, Gait::Walk, 3));
        queue(&mut inbox, steer(1, 5, Gait::Walk, 4));
        assert_eq!(seqs(&inbox), [1, 3, 4]);
    }

    #[test]
    fn orders_split_to_fit_packets() {
        let c = PlayerCommand {
            player: 1,
            command: gc_sim::Command::RemoveRegiment {
                regiment: gc_sim::RegimentHandle {
                    index: 1000,
                    generation: 3,
                },
            },
        };
        let mut outbox = vec![c; 500];
        let msgs = orders_messages(&mut outbox);
        assert!(msgs.len() > 1);
        assert!(outbox.is_empty());
        let total: usize = msgs
            .iter()
            .map(|m| {
                assert!(m.encode().len() <= crate::proto::MAX_MESSAGE);
                match m {
                    Msg::Orders { commands } => commands.len(),
                    _ => 0,
                }
            })
            .sum();
        assert_eq!(total, 500);
    }

    struct MockFinderState {
        now: Instant,
        inbox: VecDeque<std::io::Result<(Vec<u8>, SocketAddr)>>,
        reads: usize,
        always_error: bool,
    }

    struct MockFinderNet(std::sync::Arc<std::sync::Mutex<MockFinderState>>);

    struct MockFinderSocket(std::sync::Arc<std::sync::Mutex<MockFinderState>>);

    impl Net for MockFinderNet {
        fn now(&self) -> Instant {
            self.0.lock().unwrap().now
        }

        fn sleep(&self, _d: Duration) {}

        fn bind(&self, _port: u16) -> std::io::Result<Box<dyn Socket>> {
            Ok(Box::new(MockFinderSocket(std::sync::Arc::clone(&self.0))))
        }
    }

    impl Socket for MockFinderSocket {
        fn send_to(&self, bytes: &[u8], _to: SocketAddr) -> std::io::Result<usize> {
            Ok(bytes.len())
        }

        fn recv_from(&self, buf: &mut [u8]) -> std::io::Result<(usize, SocketAddr)> {
            let mut st = self.0.lock().unwrap();
            if st.always_error {
                st.reads += 1;
                return Err(std::io::Error::new(
                    ErrorKind::ConnectionReset,
                    "simulated icmp error",
                ));
            }
            let Some(next) = st.inbox.pop_front() else {
                return Err(std::io::Error::from(ErrorKind::WouldBlock));
            };
            st.reads += 1;
            match next {
                Ok((pkt, from)) => {
                    let n = pkt.len().min(buf.len());
                    buf[..n].copy_from_slice(&pkt[..n]);
                    Ok((n, from))
                }
                Err(e) => Err(e),
            }
        }

        fn local_addr(&self) -> std::io::Result<SocketAddr> {
            Ok(SocketAddr::V4(SocketAddrV4::new(
                Ipv4Addr::LOCALHOST,
                50000,
            )))
        }
    }

    fn build_beacon_packet(host: &str, players: u8) -> Vec<u8> {
        let mut w = Writer::new();
        header(&mut w, Kind::Beacon);
        Beacon {
            host: host.to_string(),
            map: "Meadow".to_string(),
            players,
            max_players: 4,
            version: "test".to_string(),
            locked: false,
            playing: false,
            saved: false,
        }
        .write(&mut w);
        w.buf
    }

    fn test_identity() -> Identity {
        Identity {
            version: "test".to_string(),
            data_hash: 1,
            map_hash: |_, _| 1,
        }
    }

    #[test]
    fn find_bounds_packets_and_tracked_games_under_flood() {
        let mut inbox = VecDeque::with_capacity(5000);
        for i in 0..5000 {
            let pkt = build_beacon_packet(&format!("host-{i:04}"), 1);
            let from = SocketAddr::V4(SocketAddrV4::new(
                Ipv4Addr::new(192, 0, 2, 1),
                10000 + i as u16,
            ));
            inbox.push_back(Ok((pkt, from)));
        }
        let state = std::sync::Arc::new(std::sync::Mutex::new(MockFinderState {
            now: Instant::now(),
            inbox,
            reads: 0,
            always_error: false,
        }));
        let mut lan = Lan::on(
            test_identity(),
            Box::new(MockFinderNet(std::sync::Arc::clone(&state))),
        );

        let games = lan.discovered();
        let packets_read = state.lock().unwrap().reads;

        assert!(packets_read <= MAX_FIND_PACKETS);
        assert_eq!(packets_read, MAX_FIND_PACKETS);
        assert!(games.len() <= MAX_FOUND_GAMES);
        assert_eq!(games.len(), MAX_FOUND_GAMES);
        assert!(!games.is_empty());
    }

    #[test]
    fn find_refreshes_tracked_games_at_capacity_and_expires_stale() {
        let start = Instant::now();
        let state = std::sync::Arc::new(std::sync::Mutex::new(MockFinderState {
            now: start,
            inbox: VecDeque::new(),
            reads: 0,
            always_error: false,
        }));
        {
            let mut st = state.lock().unwrap();
            for i in 0..MAX_FOUND_GAMES {
                let pkt = build_beacon_packet(&format!("host-{i:03}"), 1);
                let from = SocketAddr::V4(SocketAddrV4::new(
                    Ipv4Addr::new(192, 0, 2, 1),
                    20000 + i as u16,
                ));
                st.inbox.push_back(Ok((pkt, from)));
            }
        }
        let mut lan = Lan::on(
            test_identity(),
            Box::new(MockFinderNet(std::sync::Arc::clone(&state))),
        );
        assert_eq!(lan.discovered().len(), MAX_FOUND_GAMES);

        // Advance time within DISCOVERED_FOR, refresh host-000 (same addr) and
        // host-001 (loopback dedup), and send a brand-new host that must be
        // skipped while at capacity.
        {
            let mut st = state.lock().unwrap();
            st.now = start + DISCOVERED_FOR - Duration::from_secs(1);
            st.inbox.push_back(Ok((
                build_beacon_packet("host-000", 3),
                SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 1), 20000)),
            )));
            st.inbox.push_back(Ok((
                build_beacon_packet("host-001", 2),
                SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 20001)),
            )));
            st.inbox.push_back(Ok((
                build_beacon_packet("host-overflow", 1),
                SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 2), 30000)),
            )));
        }
        let games = lan.discovered();
        assert_eq!(games.len(), MAX_FOUND_GAMES);
        let h0 = games.iter().find(|g| g.host == "host-000").unwrap();
        assert_eq!(h0.players, 3);
        let h1 = games.iter().find(|g| g.host == "host-001").unwrap();
        assert_eq!(h1.players, 2);
        assert_eq!(h1.address, "127.0.0.1:20001");
        assert!(games.iter().all(|g| g.host != "host-overflow"));

        // Advance past DISCOVERED_FOR from `start` so unrefreshed entries expire
        // before inserting a new host.
        {
            let mut st = state.lock().unwrap();
            st.now = start + DISCOVERED_FOR;
            st.inbox.push_back(Ok((
                build_beacon_packet("host-new", 1),
                SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 3), 30001)),
            )));
        }
        let games = lan.discovered();
        assert_eq!(games.len(), 3);
        assert!(games.iter().any(|g| g.host == "host-000"));
        assert!(games.iter().any(|g| g.host == "host-001"));
        assert!(games.iter().any(|g| g.host == "host-new"));
    }

    #[test]
    fn find_stops_after_max_consecutive_errors() {
        let state = std::sync::Arc::new(std::sync::Mutex::new(MockFinderState {
            now: Instant::now(),
            inbox: VecDeque::new(),
            reads: 0,
            always_error: true,
        }));
        let mut lan = Lan::on(
            test_identity(),
            Box::new(MockFinderNet(std::sync::Arc::clone(&state))),
        );

        let games = lan.discovered();
        assert!(games.is_empty());
        assert_eq!(state.lock().unwrap().reads, MAX_FIND_ERRORS);
    }
}
