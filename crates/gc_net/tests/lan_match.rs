//! Several machines in one process on a network inside it
//! ([`MemoryNet`]), on a clock the test moves a millisecond at a time:
//! joining a lobby, starting a match, and playing it in lockstep through
//! lost, late, doubled and reordered packets, every world ending identical.
//! Every run plays out the same way. `udp.rs` checks the real sockets.

use std::net::SocketAddr;
use std::time::Duration;

use gc_fixed::{Angle, Fx, FxVec2};
use gc_net::net::{MemoryNet, Net};
use gc_net::proto::{HEADER_LEN, Kind, header};
use gc_net::wire::Writer;
use gc_net::{HASH_EVERY, INPUT_DELAY, Identity, Lan, MIN_DELAY, MatchEvent, PingKind, TURN, kit};
use gc_replay::{Recorder, Replay};
use gc_sim::scenario::{DRILL_UNITS, Drill};
use gc_sim::steering::{Gait, Power};
use gc_sim::{Capacities, Command, MatchSetup, PlayerCommand, RegimentHandle, World};
use gc_ui::lobby::{
    DiscoveredGame, LobbySettings, MAX_PLAYERS, MatchStart, NetError, NetEvent, Network, OnDrop,
    Profile, SlotEdit, SlotKind,
};

mod common;

use common::{STEP, address, id, join, join_with, lan, lan_as, pass, profile, settle};

const SEED: u64 = 0x6772_7562;

const SETUP: MatchSetup = MatchSetup {
    seed: SEED,
    capacities: Capacities { regiments: 1536 },
    units: &DRILL_UNITS,
    map_tiles: 256,
    nav: &[],
    teams: &[],
    ground: gc_sim::Ground::FLAT,
    champions: false,
    sky: gc_sim::Sky::STILL,
    generals: true,
};

/// `n` machines' worlds, each recorded the way the game records a match.
fn machines(n: usize) -> (Vec<World>, Vec<Recorder>) {
    let worlds: Vec<World> = (0..n).map(|_| World::new(&SETUP)).collect();
    let recorders = worlds
        .iter()
        .map(|w| Recorder::new(&SETUP, w, "LAN test").checkpoint_every(HASH_EVERY))
        .collect();
    (worlds, recorders)
}

fn drill(players: u8) -> Drill {
    let mut d = Drill::new(SEED);
    d.regiments_per_player = 20;
    d.players = players;
    d
}

/// A match under way between `lans`, each playing the drill for its own
/// players (`mine[i]`) on its own copy of the world.
struct Match {
    net: MemoryNet,
    lans: Vec<Lan>,
    worlds: Vec<World>,
    /// What each machine played, as it would save it for a desync report.
    recorders: Vec<Recorder>,
    drills: Vec<Drill>,
    mine: Vec<Vec<u8>>,
    /// The most regiments each player has had on the host's field.
    peak: Vec<usize>,
    cmds: Vec<PlayerCommand>,
    /// The match as each machine was told it.
    starts: Vec<MatchStart>,
}

impl Match {
    /// Host a lobby on `net`, let `names` join and get ready, fill `ai`
    /// slots with computer players, and start.
    fn on(net: &MemoryNet, names: &[&str], ai: &[usize], on_drop: OnDrop) -> Match {
        Match::teamed(net, names, ai, on_drop, &[])
    }

    /// As [`Match::on`], with slot `i` on team `teams[i]`.
    fn teamed(
        net: &MemoryNet,
        names: &[&str],
        ai: &[usize],
        on_drop: OnDrop,
        teams: &[u8],
    ) -> Match {
        let (mut lans, mine, players, starts) = Match::started(net, names, ai, on_drop, teams);
        for l in &mut lans {
            l.loaded(Ok(()));
        }
        Match {
            starts,
            ..Match::playing(net, lans, mine, players)
        }
    }

    /// As [`Match::on`], with no machine yet saying it has loaded.
    fn unloaded(net: &MemoryNet, names: &[&str], ai: &[usize], on_drop: OnDrop) -> Match {
        let (lans, mine, players, starts) = Match::started(net, names, ai, on_drop, &[]);
        Match {
            starts,
            ..Match::playing(net, lans, mine, players)
        }
    }

    /// The lobby filled and the match started: the machines, each one's
    /// players and how many the drill fields.
    fn started(
        net: &MemoryNet,
        names: &[&str],
        ai: &[usize],
        on_drop: OnDrop,
        teams: &[u8],
    ) -> (Vec<Lan>, Vec<Vec<u8>>, u8, Vec<MatchStart>) {
        let mut host = lan(net);
        host.host(
            &profile("Mario"),
            LobbySettings {
                on_drop,
                ..LobbySettings::default()
            },
            "",
        )
        .unwrap();
        let mut lans = vec![host];
        for name in names {
            let mut l = lan(net);
            join(net, &mut l, name, &mut lans[0]).unwrap();
            lans.push(l);
        }
        for &slot in ai {
            lans[0].edit_slot(slot, SlotEdit::Kind(SlotKind::Ai));
        }
        // Each human picks their own team; the host picks the AI's.
        for (slot, &team) in teams.iter().enumerate() {
            let editor = if slot <= names.len() { slot } else { 0 };
            let mine = lans[editor].lobby().unwrap().local_slot;
            let slot = if editor == 0 { slot } else { mine };
            lans[editor].edit_slot(slot, SlotEdit::Team(team));
        }
        for l in &mut lans[1..] {
            let me = l.lobby().unwrap().local_slot;
            l.edit_slot(me, SlotEdit::Ready(true));
        }
        settle(net, &mut lans.iter_mut().collect::<Vec<_>>());
        let start = lans[0].start_match().unwrap();
        assert_eq!(start.seed, Some(SEED));
        settle(net, &mut lans.iter_mut().collect::<Vec<_>>());
        let mut mine = vec![vec![0u8]];
        let mut starts = vec![start.clone()];
        mine[0].extend((names.len() + 1..start.players.len()).map(|p| p as u8));
        for l in &mut lans[1..] {
            match l.poll().as_slice() {
                [NetEvent::Started(s)] => {
                    mine.push(vec![s.local_player as u8]);
                    starts.push(s.clone());
                }
                other => panic!("{other:?}"),
            }
            assert_eq!(l.host_map().unwrap().map_hash, 7);
        }
        // The drill fields four players unless the match has more.
        let players = start.players.len().max(4) as u8;
        (lans, mine, players, starts)
    }

    fn start(names: &[&str], ai: &[usize], on_drop: OnDrop) -> Match {
        Match::on(&MemoryNet::new(SEED), names, ai, on_drop)
    }

    /// `lans`, their match started and loaded, play it.
    fn playing(net: &MemoryNet, lans: Vec<Lan>, mine: Vec<Vec<u8>>, players: u8) -> Match {
        let n = lans.len();
        let (worlds, recorders) = machines(n);
        let mut m = Match {
            net: net.clone(),
            lans,
            worlds,
            recorders,
            drills: (0..n).map(|_| drill(players)).collect(),
            mine,
            peak: vec![0; usize::from(players)],
            cmds: Vec::new(),
            starts: Vec::new(),
        };
        // The armies, ordered before the first turn.
        for i in 0..n {
            m.order(i);
        }
        m
    }

    /// Machine `i`'s orders for its own players. As in the game, the host
    /// raises every army.
    fn order(&mut self, i: usize) {
        self.drills[i].commands_for(&self.worlds[i], &mut self.cmds);
        let mine = &self.mine[i];
        self.lans[i].submit(self.cmds.drain(..).filter(|c| {
            if c.command.is_player_order() {
                mine.contains(&c.player)
            } else {
                i == 0
            }
        }));
    }

    /// Machine `i` plays a turn and gives its orders for the next.
    fn play(&mut self, i: usize, orders: &[PlayerCommand]) {
        self.recorders[i].tick(&mut self.worlds[i], orders);
        // The recorder hashes as often as the host compares.
        if let Some(hash) = self.recorders[i].hash_now() {
            self.lans[i].record_hash(self.worlds[i].tick_count(), hash);
        }
        if i == 0 {
            for (p, peak) in self.peak.iter_mut().enumerate() {
                let n = (self.worlds[0].regiments.iter())
                    .filter(|r| usize::from(r.owner) == p)
                    .count();
                *peak = (*peak).max(n);
            }
        }
        self.order(i);
    }

    /// Run every machine except `away` (cut off from the network and not
    /// playing) for `time` at most, or until every running world reaches
    /// `until` ticks.
    fn run(&mut self, away: &[usize], until: u32, time: Duration) {
        let end = self.net.now() + time;
        let running: Vec<usize> = (0..self.lans.len()).filter(|i| !away.contains(i)).collect();
        for (i, l) in self.lans.iter().enumerate() {
            self.net.cut(l.port().unwrap(), away.contains(&i));
        }
        while self.net.now() < end && running.iter().any(|&i| self.worlds[i].tick_count() < until) {
            self.net.advance(STEP);
            for &i in &running {
                let now = self.net.now();
                self.lans[i].pump(now);
                while self.worlds[i].tick_count() < until
                    && let Some(turn) = self.lans[i].next_turn(now).map(|t| t.orders)
                {
                    self.play(i, &turn);
                }
            }
        }
        for l in &self.lans {
            self.net.cut(l.port().unwrap(), false);
        }
    }

    /// Run every machine for `time` while the host's game is busy and takes
    /// a turn only every `rest` (its network still goes on). The longest any
    /// joiner went without a turn.
    fn run_busy(&mut self, time: Duration, rest: Duration) -> Duration {
        let end = self.net.now() + time;
        let mut free = self.net.now() + rest;
        let mut last = vec![self.net.now(); self.lans.len()];
        let mut longest = Duration::ZERO;
        while self.net.now() < end {
            self.net.advance(STEP);
            let now = self.net.now();
            for (i, last) in last.iter_mut().enumerate() {
                self.lans[i].pump(now);
                if i == 0 && now < free {
                    continue;
                }
                let Some(turn) = self.lans[i].next_turn(now) else {
                    continue;
                };
                if i == 0 {
                    free = now + rest;
                } else {
                    longest = longest.max(now - *last);
                    *last = now;
                }
                self.play(i, &turn.orders);
            }
        }
        for at in &last[1..] {
            longest = longest.max(end - *at);
        }
        longest
    }

    /// Machine `i`'s game closes without a word and starts again: a fresh
    /// `Lan` joins the host as `name`, loads, and plays on from a fresh
    /// world (it catches up from the first turn). What the new `Lan` heard
    /// on joining.
    fn restart(&mut self, i: usize, name: &str) -> Vec<NetEvent> {
        let net = self.net.clone();
        let mut again = lan(&net);
        join(&net, &mut again, name, &mut self.lans[0]).unwrap();
        let heard = again.poll();
        again.loaded(Ok(()));
        let old = std::mem::replace(&mut self.lans[i], again);
        net.cut(old.port().unwrap(), true);
        std::mem::forget(old);
        let (mut worlds, mut recorders) = machines(1);
        self.worlds[i] = worlds.pop().unwrap();
        self.recorders[i] = recorders.pop().unwrap();
        self.drills[i] = drill(4);
        heard
    }

    /// As [`Match::restart`], with the new `Lan` still building its world.
    fn restart_unloaded(&mut self, i: usize, name: &str) {
        let net = self.net.clone();
        let mut again = lan(&net);
        join(&net, &mut again, name, &mut self.lans[0]).unwrap();
        let old = std::mem::replace(&mut self.lans[i], again);
        net.cut(old.port().unwrap(), true);
        std::mem::forget(old);
        let (mut worlds, mut recorders) = machines(1);
        self.worlds[i] = worlds.pop().unwrap();
        self.recorders[i] = recorders.pop().unwrap();
        self.drills[i] = drill(4);
    }

    /// Long enough to play `turns` turns with time to spare.
    fn turns(turns: u32) -> Duration {
        TURN * turns * 2 + Duration::from_secs(2)
    }

    fn ticks(&self) -> Vec<u32> {
        self.worlds.iter().map(gc_sim::World::tick_count).collect()
    }

    /// Let the last hashes reach the host, on a network that loses nothing.
    fn settle(&mut self) {
        self.net.set_loss(0);
        settle(&self.net, &mut self.lans.iter_mut().collect::<Vec<_>>());
    }

    fn same_worlds(&self) -> bool {
        let hash = self.worlds[0].state_hash();
        self.worlds.iter().all(|w| w.state_hash() == hash)
    }

    /// Every player's regiments made it into the match.
    fn every_army_raised(&self) {
        for (p, &n) in self.peak.iter().enumerate() {
            assert_eq!(n, 20, "player {p}");
        }
    }

    fn desyncs(&mut self) -> Vec<u32> {
        self.lans
            .iter_mut()
            .flat_map(gc_net::Lan::match_events)
            .filter_map(|e| match e {
                MatchEvent::Desync { tick } => Some(tick),
                _ => None,
            })
            .collect()
    }
}

fn notice(events: &[MatchEvent], text: &str) -> bool {
    events
        .iter()
        .any(|e| matches!(e, MatchEvent::Notice(t) if t == text))
}

#[test]
fn three_machines_play_in_lockstep_through_lost_late_and_doubled_packets() {
    let net = MemoryNet::new(SEED);
    let mut host = lan(&net);
    host.host(&profile("Mario"), LobbySettings::default(), "")
        .unwrap();
    let mut alex = lan(&net);
    let mut sam = lan(&net);
    join(&net, &mut alex, "Alex", &mut host).unwrap();
    join(&net, &mut sam, "Sam", &mut host).unwrap();
    settle(&net, &mut [&mut host, &mut alex, &mut sam]);

    // Everyone sees everyone; the joiners get ready and pick teams.
    for l in [&alex, &sam, &host] {
        let names: Vec<&str> = l
            .lobby()
            .unwrap()
            .slots
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(names[..3], ["Mario", "Alex", "Sam"]);
    }
    host.edit_slot(3, SlotEdit::Kind(SlotKind::Ai));
    alex.edit_slot(1, SlotEdit::Team(0));
    // Alex can't touch Sam's slot.
    alex.edit_slot(2, SlotEdit::Team(0));
    for l in [&mut alex, &mut sam] {
        let me = l.lobby().unwrap().local_slot;
        l.edit_slot(me, SlotEdit::Ready(true));
    }
    settle(&net, &mut [&mut host, &mut alex, &mut sam]);
    let lobby = sam.lobby().unwrap();
    assert_eq!(lobby.slots[1].team, 0);
    assert_eq!(lobby.slots[2].team, 2);
    assert_eq!(lobby.slots[3].kind, SlotKind::Ai);

    let start = host.start_match().unwrap();
    assert_eq!(start.players.len(), 4);
    assert_eq!(start.seed, Some(SEED));
    settle(&net, &mut [&mut host, &mut alex, &mut sam]);
    let mut starts = Vec::new();
    for l in [&mut alex, &mut sam] {
        match l.poll().as_slice() {
            [NetEvent::Started(s)] => starts.push(s.clone()),
            other => panic!("{other:?}"),
        }
        assert_eq!(l.host_map().unwrap().map_hash, 7);
    }
    assert_eq!(starts[0].local_player, 1);
    assert_eq!(starts[1].local_player, 2);

    // A poor network: a packet in seven lost, one in twenty doubled, and
    // each taking 30 to 90 ms, so they overtake each other.
    net.set_loss(15);
    net.set_duplicate(5);
    net.set_latency(Duration::from_millis(30), Duration::from_millis(90));
    for l in [&mut host, &mut alex, &mut sam] {
        l.loaded(Ok(()));
    }

    // Host plays players 0 and 3 (the AI), Alex 1 and Sam 2.
    let mut m = Match::playing(
        &net,
        vec![host, alex, sam],
        vec![vec![0, 3], vec![1], vec![2]],
        4,
    );
    const TURNS: u32 = 300;
    m.run(&[], TURNS, Match::turns(TURNS));
    assert_eq!(m.ticks(), [TURNS; 3], "match stalled");
    m.settle();
    assert!(m.same_worlds());
    m.every_army_raised();
    assert!(TURNS.is_multiple_of(HASH_EVERY));
    assert_eq!(m.desyncs(), []);
    // Everyone heard what the delay came to.
    let delay = m.lans[0].input_delay().unwrap();
    for l in &m.lans {
        assert_eq!(l.input_delay(), Some(delay));
    }

    // Sam's recording of the network match, saved and loaded, plays back
    // to the same world.
    let replay = Replay::decode(&m.recorders[2].replay().encode()).unwrap();
    assert_eq!(replay.ticks, TURNS);
    let back = replay.verify().expect("the recording plays back");
    assert_eq!(back.state_hash(), m.worlds[2].state_hash());
    assert_eq!(m.recorders[0].replay().first_difference(&replay), None);
}

/// A host that looks only three times a second, but plays all that has come
/// due when it does, keeps the match at full speed.
#[test]
fn a_host_with_few_frames_slows_nobody() {
    let mut m = Match::start(&["Alex"], &[], OnDrop::Wait);
    m.run(&[], 60, Match::turns(60));
    let from = m.ticks();
    for _ in 0..30 {
        let frame = Duration::from_millis(330);
        m.run_busy(frame, frame);
        m.run(&[], u32::MAX, STEP);
    }
    let played = m.ticks()[1] - from[1];
    let real = (Duration::from_millis(331) * 30).as_millis() / TURN.as_millis();
    assert!(u128::from(played) + 5 >= real, "{played} of {real}");
}

/// The host's computer thinks for 0.9 s over one tick: nobody else sees it,
/// and the host is back with them at once.
#[test]
fn a_hitch_on_the_host_stops_nobody_else() {
    let mut m = Match::start(&["Alex", "Sam"], &[], OnDrop::Wait);
    m.run(&[], 60, Match::turns(60));
    let hitch = Duration::from_millis(900);
    let longest = m.run_busy(hitch, hitch);
    assert!(longest < Duration::from_millis(150), "{longest:?}");
    let ticks = m.ticks();
    assert!(ticks[1] >= ticks[0] + 15, "{ticks:?}");
    // The host's next look plays all it missed.
    let now = m.net.now();
    m.run(&[], ticks[1], Duration::from_millis(50));
    assert!(m.net.now() - now <= Duration::from_millis(50));
    assert!(m.ticks()[0] >= ticks[1], "{:?}", m.ticks());
    m.run(&[], 200, Match::turns(140));
    m.settle();
    assert_eq!(m.desyncs(), []);
    assert_eq!(m.ticks(), [200; 3]);
    assert!(m.same_worlds());
    m.every_army_raised();
}

/// A host that stops for good is waited for, and its players are told; it
/// carries on from there without a rush.
#[test]
fn a_host_that_stops_is_waited_for() {
    let mut m = Match::start(&["Alex"], &[], OnDrop::Wait);
    m.run(&[], 60, Match::turns(60));
    let stop = Duration::from_secs(20);
    m.run_busy(stop, stop);
    let ticks = m.ticks();
    assert!(ticks[1] <= ticks[0] + 25, "{ticks:?}");
    let told = m.lans[1].waiting();
    assert_eq!(told.as_deref(), Some("Waiting for the host's computer..."));
    m.run(&[], 160, Match::turns(100));
    assert_eq!(m.lans[1].waiting(), None);
    m.settle();
    assert_eq!(m.desyncs(), []);
    assert!(m.same_worlds());
}

/// A host too slow for the match sets everyone's pace, as its own orders
/// would otherwise come ever later.
#[test]
fn a_slow_host_is_not_left_behind() {
    let mut m = Match::start(&["Alex"], &[], OnDrop::Wait);
    m.run(&[], 60, Match::turns(60));
    m.run_busy(Duration::from_secs(10), TURN * 2);
    let ticks = m.ticks();
    assert!(ticks[1] <= ticks[0] + 12, "{ticks:?}");
    m.run(&[], 300, Match::turns(300));
    m.settle();
    assert_eq!(m.desyncs(), []);
    assert_eq!(m.ticks(), [300; 2]);
    assert!(m.same_worlds());
}

#[test]
fn the_delay_drops_on_a_fast_network() {
    let mut m = Match::start(&["Alex"], &[], OnDrop::Wait);
    assert_eq!(m.lans[0].input_delay(), Some(INPUT_DELAY));
    m.run(&[], 100, Match::turns(100));
    assert_eq!(m.ticks(), [100, 100]);
    assert_eq!(m.lans[0].input_delay(), Some(MIN_DELAY));
    m.settle();
    assert_eq!(m.lans[1].input_delay(), Some(MIN_DELAY));
    assert!(m.same_worlds());
    assert_eq!(m.desyncs(), []);
}

#[test]
fn a_long_but_steady_round_trip_needs_no_more_delay() {
    // A quarter of a second there and back (a far Tailscale relay): the
    // joiner's clock starts when the first turns arrive, so the trip is
    // behind it already, and the delay stays as short as it goes.
    let net = MemoryNet::new(SEED);
    net.set_latency(Duration::from_millis(120), Duration::from_millis(130));
    let mut m = Match::on(&net, &["Alex"], &[], OnDrop::Wait);
    m.run(&[], 300, Match::turns(300));
    assert_eq!(m.ticks(), [300, 300]);
    assert_eq!(m.lans[0].input_delay(), Some(MIN_DELAY));
    m.settle();
    assert!(m.same_worlds());
    assert_eq!(m.desyncs(), []);
}

#[test]
fn the_delay_follows_an_uneven_spell_up_and_back_down() {
    let mut m = Match::start(&["Alex"], &[], OnDrop::Wait);
    m.run(&[], 100, Match::turns(100));
    assert_eq!(m.lans[0].input_delay(), Some(MIN_DELAY));

    // Packets taking anything from 20 to 250 ms: a few turns of delay.
    m.net
        .set_latency(Duration::from_millis(20), Duration::from_millis(250));
    m.run(&[], 300, Match::turns(200));
    let slow = m.lans[0].input_delay().unwrap();
    assert!(slow >= 3, "{slow}");
    assert_eq!(m.ticks(), [300, 300]);

    // Fast again: back down, a turn at a time.
    m.net
        .set_latency(Duration::from_millis(1), Duration::from_millis(1));
    m.run(&[], 600, Match::turns(300));
    assert_eq!(m.ticks(), [600, 600]);
    assert_eq!(m.lans[0].input_delay(), Some(MIN_DELAY));
    m.settle();
    assert_eq!(m.lans[1].input_delay(), Some(MIN_DELAY));
    assert!(m.same_worlds());
    assert_eq!(m.desyncs(), []);
}

#[test]
fn the_match_waits_for_a_player_who_drops() {
    let mut m = Match::start(&["Alex", "Sam"], &[], OnDrop::Wait);
    m.run(&[], 100, Match::turns(100));
    assert_eq!(m.ticks(), [100; 3]);

    // Alex's Wi-Fi goes: after a few quiet seconds the host pauses.
    m.run(
        &[1],
        u32::MAX,
        gc_net::PLAYER_TIMEOUT + Duration::from_millis(500),
    );
    let paused_at = m.ticks();
    assert!(m.lans[0].paused_for_player());
    let waiting = m.lans[0].waiting().unwrap();
    assert!(waiting.starts_with("Paused: waiting for Alex"), "{waiting}");
    let sam_sees = m.lans[2].waiting().unwrap();
    assert!(
        sam_sees.starts_with("Paused: waiting for Alex"),
        "{sam_sees}"
    );
    m.run(&[1], u32::MAX, Duration::from_millis(300));
    assert_eq!(m.ticks()[0], paused_at[0], "the host played on");

    // Alex comes back: everyone carries on, in step.
    let target = paused_at[0] + 100;
    m.run(&[], target, Match::turns(200));
    assert_eq!(m.ticks(), [target; 3]);
    assert!(!m.lans[0].paused_for_player());
    assert_eq!(m.lans[2].waiting(), None);

    // Sam goes for good, and the host carries on without them.
    m.run(
        &[2],
        u32::MAX,
        gc_net::PLAYER_TIMEOUT + Duration::from_millis(500),
    );
    assert!(m.lans[0].paused_for_player());
    m.lans[0].carry_on();
    let target = m.ticks()[0] + 50;
    m.run(&[2], target, Match::turns(50));
    assert_eq!(&m.ticks()[..2], [target; 2]);
    m.settle();
    assert_eq!(m.worlds[0].state_hash(), m.worlds[1].state_hash());
    let notices: Vec<MatchEvent> = m.lans[1].match_events();
    assert!(notice(&notices, "Carrying on without Sam."), "{notices:?}");
    assert!(
        !notices
            .iter()
            .any(|e| matches!(e, MatchEvent::Desync { .. }))
    );
    assert_eq!(m.desyncs(), []);
}

/// A machine building a big map sends nothing for a long while: neither side
/// gives up on the other until the time allowed for loading is over.
#[test]
fn a_slow_loader_is_not_dropped() {
    for on_drop in [OnDrop::CarryOn, OnDrop::Wait] {
        let mut m = Match::unloaded(&MemoryNet::new(SEED), &["Alex"], &[], on_drop);
        // Alex says nothing while the host is ready.
        m.lans[0].loaded(Ok(()));
        m.run(&[1], 1, Duration::from_secs(20));
        assert_eq!(m.ticks()[0], 0, "the host started without Alex");
        assert!(
            m.lans[0].waiting().unwrap().contains("Alex"),
            "{:?}",
            m.lans[0].waiting()
        );
        m.lans[1].loaded(Ok(()));
        m.run(&[], 20, Match::turns(20));
        assert_eq!(m.ticks(), [20; 2], "{on_drop:?}");
    }

    // The host is the slow one, and Alex waits for it.
    let mut m = Match::unloaded(&MemoryNet::new(SEED), &["Alex"], &[], OnDrop::CarryOn);
    m.lans[1].loaded(Ok(()));
    m.run(&[0], 1, Duration::from_secs(20));
    m.lans[0].loaded(Ok(()));
    m.run(&[], 20, Match::turns(20));
    assert_eq!(m.ticks(), [20; 2]);

    // Past the limit the host plays on without them.
    let mut m = Match::unloaded(&MemoryNet::new(SEED), &["Alex"], &[], OnDrop::CarryOn);
    m.lans[0].loaded(Ok(()));
    m.run(&[1], 1, gc_net::LOAD_TIMEOUT + Duration::from_secs(1));
    let events = m.lans[0].match_events();
    assert!(
        notice(&events, "Alex took too long to load.") || notice(&events, "Alex lost connection."),
        "{events:?}"
    );
}

#[test]
fn a_rejoiner_has_time_to_load_too() {
    let mut m = Match::start(&["Alex"], &[], OnDrop::CarryOn);
    m.run(&[], 30, Match::turns(30));
    // Alex's game closes; the host notices and carries on.
    let quiet = gc_net::PLAYER_TIMEOUT + Duration::from_millis(500);
    m.run(&[1], u32::MAX, quiet);
    m.lans[0].match_events();
    m.restart_unloaded(1, "Alex");
    // Ten seconds of the host alone: Alex's packets wait in the socket.
    pass(
        &m.net.clone(),
        &mut [&mut m.lans[0]],
        Duration::from_secs(10),
    );
    m.lans[1].loaded(Ok(()));
    let target = m.ticks()[0] + 30;
    m.run(&[], target, Match::turns(target));
    assert_eq!(m.ticks(), [target; 2]);
    let events = m.lans[0].match_events();
    assert!(!notice(&events, "Alex lost connection."), "{events:?}");
}

/// A machine that is loading has a minute before it is given up on, but a
/// game that closed while loading does not hold its player's place that long.
#[test]
fn a_game_closed_while_loading_can_rejoin_at_once() {
    let quiet = gc_net::PLAYER_TIMEOUT + Duration::from_millis(500);
    // As the match starts.
    let mut m = Match::unloaded(&MemoryNet::new(SEED), &["Alex"], &[], OnDrop::CarryOn);
    m.lans[0].loaded(Ok(()));
    m.run(&[1], 1, quiet);
    m.restart_unloaded(1, "Alex");
    m.lans[1].loaded(Ok(()));
    m.run(&[], 30, Match::turns(30));
    assert_eq!(m.ticks(), [30; 2]);

    // And while loading a rejoin.
    m.run(&[1], u32::MAX, quiet);
    m.restart_unloaded(1, "Alex");
    m.run(&[1], u32::MAX, quiet);
    m.restart_unloaded(1, "Alex");
    m.lans[1].loaded(Ok(()));
    let target = m.ticks()[0] + 30;
    m.run(&[], target, Match::turns(target));
    assert_eq!(m.ticks(), [target; 2]);
    assert!(m.same_worlds());
}

/// A joiner's words are passed on to everyone, so a long reason for not
/// loading is cut short, and one sent after loading is ignored.
#[test]
fn an_oversized_word_from_a_joiner_does_not_stop_the_match() {
    // As long as a message holds: the notice made of it would not fit one.
    let long = "é".repeat(545);
    let mut m = Match::unloaded(
        &MemoryNet::new(SEED),
        &["Alex", "Sam"],
        &[],
        OnDrop::CarryOn,
    );
    m.lans[0].loaded(Ok(()));
    m.lans[2].loaded(Ok(()));
    m.lans[1].loaded(Err(long.clone()));
    m.run(&[1], 50, Match::turns(50));
    assert_eq!(m.ticks()[0], 50);
    assert_eq!(m.ticks()[2], 50);
    let events = m.lans[2].match_events();
    let told = events.iter().find_map(|e| match e {
        MatchEvent::Notice(t) if t.starts_with("Alex could not start: ") => Some(t),
        _ => None,
    });
    assert!(told.unwrap().len() < 250, "{events:?}");

    // Once loaded, the same message changes nothing.
    let mut m = Match::start(&["Alex", "Sam"], &[], OnDrop::CarryOn);
    m.run(&[], 30, Match::turns(30));
    m.lans[1].loaded(Err(long));
    m.run(&[], 80, Match::turns(50));
    assert_eq!(m.ticks(), [80; 3]);
}

#[test]
fn carry_on_plays_through_a_drop() {
    let mut m = Match::start(&["Alex"], &[2], OnDrop::CarryOn);
    m.run(&[], 50, Match::turns(50));
    let before = m.ticks()[0];
    let quiet = gc_net::PLAYER_TIMEOUT + Duration::from_millis(500);
    m.run(&[1], u32::MAX, quiet);
    assert!(!m.lans[0].paused_for_player());
    // The host never stopped: it played nearly every turn of that time.
    let played = m.ticks()[0] - before;
    let all = (quiet.as_millis() / TURN.as_millis()) as u32;
    assert!(played * 10 >= all * 9, "{played} of {all}");
    let events = m.lans[0].match_events();
    assert!(notice(&events, "Alex lost connection."), "{events:?}");
}

#[test]
fn a_joiner_cannot_use_the_sandbox_on_everyone() {
    let mut m = Match::start(&["Alex"], &[], OnDrop::Wait);
    m.run(&[], 20, Match::turns(20));
    let units = m.worlds[0].units().to_vec();
    // A tampered client tries every command only the host may send: take
    // the host's army off the field, retune a unit for everyone, raise more
    // troops and claim a deployment zone.
    let mut stats = units[0];
    stats.melee_damage += 50;
    let at = FxVec2::from_ints(128, 128);
    let mut cheats: Vec<Command> = m.worlds[1]
        .regiments
        .iter()
        .filter(|r| r.owner == 0)
        .map(|r| Command::RemoveRegiment { regiment: r.handle })
        .collect();
    cheats.push(Command::TuneUnit { unit: 0, stats });
    cheats.extend((0..10).map(|_| Command::SpawnRegiment {
        unit: 0,
        position: at,
        facing: Angle(0),
    }));
    cheats.push(Command::DeployZone {
        center: at,
        radius: Fx::from_int(200),
    });
    m.lans[1].submit(
        cheats
            .into_iter()
            .map(|command| PlayerCommand { player: 0, command }),
    );
    m.run(&[], 100, Match::turns(100));
    assert_eq!(m.ticks(), [100, 100]);
    m.settle();
    assert!(m.same_worlds());
    for w in &m.worlds {
        for p in 0..2u8 {
            let n = w.regiments.iter().filter(|r| r.owner == p).count();
            assert_eq!(n, 20, "player {p}");
        }
        assert_eq!(w.units(), units.as_slice());
        assert!(!w.deploying());
    }
    assert_eq!(m.desyncs(), []);
}

#[test]
fn a_desync_is_found_and_reported_everywhere() {
    let mut m = Match::start(&["Alex"], &[], OnDrop::Wait);
    m.run(&[], 40, Match::turns(40));
    // Something only Alex's machine does: an extra tick of its own.
    m.recorders[1].tick(&mut m.worlds[1], &[]);
    m.run(&[], 100, Match::turns(100));
    m.settle();
    let found = m.desyncs();
    // The host and Alex both hear, at the first hash after the split.
    assert_eq!(found, [50, 50], "{found:?}");
    // Their recordings, the desync reports, show where they parted.
    let (host, alex) = (m.recorders[0].replay(), m.recorders[1].replay());
    assert_eq!(host.first_difference(alex), Some(50));
}

#[test]
fn a_player_whose_game_restarts_rejoins_and_catches_up() {
    let mut m = Match::start(&["Alex", "Sam"], &[], OnDrop::Wait);
    m.run(&[], 300, Match::turns(300));

    // Alex's game closes without a goodbye: the host pauses for them.
    m.run(
        &[1],
        u32::MAX,
        gc_net::PLAYER_TIMEOUT + Duration::from_millis(500),
    );
    assert!(m.lans[0].paused_for_player());

    // A stranger still can't join the match.
    let net = m.net.clone();
    let err = join(&net, &mut lan(&net), "Kim", &mut m.lans[0]).unwrap_err();
    assert_eq!(
        err,
        NetError::Refused("That game has already started.".into())
    );

    // Alex starts the game again and joins: they get the match's start and
    // every turn so far, and the match carries on.
    match m.restart(1, "Alex").as_slice() {
        [NetEvent::Started(s)] => assert_eq!(s.local_player, 1),
        other => panic!("{other:?}"),
    }
    assert!(!m.lans[0].paused_for_player());

    let target = m.ticks()[0] + 200;
    m.run(&[], target, Match::turns(500));
    assert_eq!(m.ticks(), [target; 3]);
    m.settle();
    assert!(m.same_worlds());
    let events = m.lans[2].match_events();
    assert!(
        notice(&events, "Alex rejoined and is catching up."),
        "{events:?}"
    );
    assert_eq!(m.desyncs(), []);
}

#[test]
fn a_rejoiner_out_of_sync_again_is_reported_again() {
    let mut m = Match::start(&["Alex", "Sam"], &[], OnDrop::Wait);
    m.run(&[], 40, Match::turns(40));
    // Alex's machine goes its own way, and everyone hears.
    m.recorders[1].tick(&mut m.worlds[1], &[]);
    m.run(&[], 100, Match::turns(100));
    m.settle();
    assert_eq!(m.desyncs(), [50, 50, 50]);

    // Alex's game closes and starts again, and goes its own way again
    // replaying the match.
    m.run(
        &[1],
        u32::MAX,
        gc_net::PLAYER_TIMEOUT + Duration::from_millis(500),
    );
    m.restart(1, "Alex");
    m.recorders[1].tick(&mut m.worlds[1], &[]);
    let target = m.ticks()[0] + 100;
    m.run(&[], target, Match::turns(300));
    m.settle();
    let sam = m.lans[2].match_events();
    assert!(
        notice(&sam, "Alex is out of sync with the host (turn 10)."),
        "{sam:?}"
    );
    // The host and Alex's new game hear too (Alex's saves a report).
    let found = m.desyncs();
    assert_eq!(found, [10, 10], "{found:?}");
}

#[test]
fn a_host_leaving_as_a_rejoin_starts_says_so() {
    // A match with no orders yet, so the host's whole answer to a rejoin
    // and its goodbye fit in one packet.
    let net = MemoryNet::new(SEED);
    let mut host = lan(&net);
    let settings = LobbySettings {
        on_drop: OnDrop::Wait,
        ..LobbySettings::default()
    };
    host.host(&profile("Mario"), settings, "").unwrap();
    let mut old = lan(&net);
    join(&net, &mut old, "Alex", &mut host).unwrap();
    old.edit_slot(1, SlotEdit::Ready(true));
    settle(&net, &mut [&mut host, &mut old]);
    host.start_match().unwrap();
    settle(&net, &mut [&mut host, &mut old]);
    assert!(matches!(old.poll().as_slice(), [NetEvent::Started(_)]));
    host.loaded(Ok(()));
    old.loaded(Ok(()));
    settle(&net, &mut [&mut host, &mut old]);
    // Alex's game closes without a word.
    net.cut(old.port().unwrap(), true);
    std::mem::forget(old);
    pass(
        &net,
        &mut [&mut host],
        gc_net::PLAYER_TIMEOUT + Duration::from_millis(500),
    );
    assert!(host.paused_for_player());
    // Alex's restarted game asks for its place back; the host gives it,
    // then leaves before Alex's machine has looked at the answer.
    let mut alex = lan(&net);
    alex.start_join(&profile("Alex"), &address(&host), "")
        .unwrap();
    while host.paused_for_player() {
        net.advance(STEP);
        host.pump(net.now());
        if host.paused_for_player() {
            assert!(alex.joining().is_none());
        }
    }
    host.leave();
    net.advance(Duration::from_millis(20));
    let err = alex.joining().unwrap().unwrap_err();
    assert_eq!(err, NetError::Refused("The host left the match.".into()));
    // The next session on this machine starts with nothing left over
    // (the notice that came with the start, say).
    alex.host(&profile("Alex"), LobbySettings::default(), "")
        .unwrap();
    assert_eq!(alex.match_events(), []);
    assert!(alex.poll().is_empty());
}

#[test]
fn six_machines_play_in_lockstep() {
    let joiners = ["Alex", "Sam", "Kai", "Jo", "Ren"];
    let net = MemoryNet::new(SEED);
    net.set_latency(Duration::from_millis(2), Duration::from_millis(20));
    net.set_loss(5);
    let mut m = Match::on(&net, &joiners, &[], OnDrop::Wait);
    assert_eq!(m.lans.len(), MAX_PLAYERS);
    const TURNS: u32 = 200;
    m.run(&[], TURNS, Match::turns(TURNS));
    assert_eq!(m.ticks(), [TURNS; MAX_PLAYERS], "match stalled");
    m.settle();
    assert!(m.same_worlds());
    m.every_army_raised();
    assert_eq!(m.desyncs(), []);
}

#[test]
fn garbage_and_forged_packets_change_nothing() {
    let mut m = Match::start(&["Alex"], &[], OnDrop::Wait);
    m.run(&[], 40, Match::turns(40));
    let at = |port| SocketAddr::from(([127, 0, 0, 1], port));
    let host = at(m.lans[0].port().unwrap());
    let alex = at(m.lans[1].port().unwrap());
    let stranger = at(9999);
    let kinds = [
        Kind::Query,
        Kind::Beacon,
        Kind::Link,
        Kind::WrongProtocol,
        Kind::Hi,
        Kind::KeyReply,
    ];
    let mut rng = 0x1234_5678_9abc_def0u64;
    for round in 0..200usize {
        let mut packet: Vec<u8> = (0..(round * 7) % 1400)
            .map(|_| {
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                rng as u8
            })
            .collect();
        // Half of them pass the header check: the right magic, protocol and
        // a kind of packet, with garbage after.
        if round % 2 == 0 && packet.len() >= HEADER_LEN {
            let mut w = Writer::new();
            header(&mut w, kinds[round / 2 % kinds.len()]);
            packet[..HEADER_LEN].copy_from_slice(&w.buf);
        }
        // To each side, from a stranger and forged as from the other side.
        m.net.inject(&packet, stranger, host);
        m.net.inject(&packet, alex, host);
        m.net.inject(&packet, stranger, alex);
        m.net.inject(&packet, host, alex);
        m.run(&[], u32::MAX, STEP * 3);
    }
    let target = m.ticks()[0] + 100;
    m.run(&[], target, Match::turns(100));
    assert_eq!(m.ticks(), [target; 2]);
    m.settle();
    assert!(m.same_worlds());
    assert_eq!(m.desyncs(), []);
    assert!(!m.lans[0].paused_for_player());
}

#[test]
fn the_same_network_plays_out_the_same_way() {
    let play = || {
        let net = MemoryNet::new(99);
        net.set_latency(Duration::from_millis(5), Duration::from_millis(60));
        net.set_loss(10);
        let began = net.now();
        let mut m = Match::on(&net, &["Alex"], &[], OnDrop::Wait);
        m.run(&[], 150, Match::turns(150));
        (
            net.now() - began,
            m.lans[0].input_delay(),
            m.worlds[0].state_hash(),
        )
    };
    assert_eq!(play(), play());
}

#[test]
fn joiners_are_refused_when_full_or_on_different_data() {
    let net = MemoryNet::new(SEED);
    let mut host = lan(&net);
    host.host(&profile("Mario"), LobbySettings::default(), "")
        .unwrap();
    for slot in 1..MAX_PLAYERS {
        host.edit_slot(slot, SlotEdit::Kind(SlotKind::Ai));
    }
    let mut late = lan(&net);
    let err = join(&net, &mut late, "Late", &mut host).unwrap_err();
    assert_eq!(err, NetError::Refused("That lobby is full.".into()));
    assert!(late.lobby().is_none());

    host.edit_slot(MAX_PLAYERS - 1, SlotEdit::Kind(SlotKind::Open));
    let mut odd = lan_as(
        &net,
        Identity {
            data_hash: 1,
            ..id("test")
        },
    );
    let err = join(&net, &mut odd, "Odd", &mut host).unwrap_err();
    assert!(err.to_string().contains("game data differs"), "{err}");
    // Builds that differ only in commit play by the same rules, so their
    // data must match too.
    let mut retuned = lan_as(
        &net,
        Identity {
            data_hash: 1,
            ..id("test (other commit)")
        },
    );
    let err = join(&net, &mut retuned, "Retuned", &mut host).unwrap_err();
    assert!(err.to_string().contains("game data differs"), "{err}");

    // A different build is let in, and the lobby says who differs.
    let mut old = lan_as(&net, id("0.0.9"));
    join(&net, &mut old, "Old", &mut host).unwrap();
    settle(&net, &mut [&mut host, &mut old]);
    let why = host.lobby().unwrap().start_blocker().unwrap();
    assert_eq!(why, "Old is on 0.0.9, host is on test");
}

#[test]
fn leaving_and_being_removed() {
    let net = MemoryNet::new(SEED);
    let mut host = lan(&net);
    host.host(&profile("Mario"), LobbySettings::default(), "")
        .unwrap();
    let mut alex = lan(&net);
    join(&net, &mut alex, "Alex", &mut host).unwrap();
    settle(&net, &mut [&mut host, &mut alex]);
    assert_eq!(host.lobby().unwrap().slots[1].name, "Alex");

    // Alex leaves: the slot opens again.
    alex.leave();
    settle(&net, &mut [&mut host, &mut alex]);
    assert_eq!(host.lobby().unwrap().slots[1].kind, SlotKind::Open);

    // Back in, then the host gives the place to an AI.
    join(&net, &mut alex, "Alex", &mut host).unwrap();
    settle(&net, &mut [&mut host, &mut alex]);
    host.edit_slot(1, SlotEdit::Kind(SlotKind::Ai));
    settle(&net, &mut [&mut host, &mut alex]);
    let events = alex.poll();
    assert!(
        matches!(events.as_slice(), [NetEvent::Left(why)] if why.contains("gave your place")),
        "{events:?}"
    );
    assert!(alex.lobby().is_none());

    // The host closing the lobby sends everyone back.
    let mut sam = lan(&net);
    join(&net, &mut sam, "Sam", &mut host).unwrap();
    host.leave();
    settle(&net, &mut [&mut sam]);
    assert!(matches!(sam.poll().as_slice(), [NetEvent::Left(_)]));
}

#[test]
fn a_host_that_goes_quiet_is_given_up_on() {
    let net = MemoryNet::new(SEED);
    let mut host = lan(&net);
    host.host(&profile("Mario"), LobbySettings::default(), "")
        .unwrap();
    let mut alex = lan(&net);
    join(&net, &mut alex, "Alex", &mut host).unwrap();
    // The host's machine stops answering, without a goodbye.
    net.cut(host.port().unwrap(), true);
    pass(
        &net,
        &mut [&mut alex],
        gc_net::HOST_TIMEOUT - Duration::from_millis(500),
    );
    assert!(alex.lobby().is_some(), "gave up too soon");
    pass(&net, &mut [&mut alex], Duration::from_secs(1));
    assert!(matches!(alex.poll().as_slice(), [NetEvent::Left(_)]));
    assert!(alex.lobby().is_none());
}

/// Look for games on the Join screen until one hosted by `name` shows up.
fn find(net: &MemoryNet, finder: &mut Lan, name: &str, host: &mut Lan) -> DiscoveredGame {
    let give_up = net.now() + Duration::from_secs(3);
    loop {
        net.advance(STEP);
        host.pump(net.now());
        if let Some(g) = finder.discovered().iter().find(|g| g.host == name) {
            return g.clone();
        }
        assert!(net.now() < give_up, "no game found");
    }
}

#[test]
fn the_join_screen_finds_a_hosted_game() {
    let net = MemoryNet::new(SEED);
    let mut host = lan(&net);
    host.host(&profile("Mario"), LobbySettings::default(), "")
        .unwrap();
    let mut finder = lan(&net);
    let g = find(&net, &mut finder, "Mario", &mut host);
    assert_eq!(g.players, 1);
    assert_eq!(g.version, "test");
    join_with(&net, &mut finder, "Alex", &g.address, "", &mut host).unwrap();
    assert_eq!(finder.lobby().unwrap().slots[0].name, "Mario");
}

#[test]
fn the_join_screen_asks_again_at_once_after_leaving() {
    let net = MemoryNet::new(SEED);
    let mut host = lan(&net);
    host.host(&profile("Mario"), LobbySettings::default(), "")
        .unwrap();
    let mut finder = lan(&net);
    find(&net, &mut finder, "Mario", &mut host);
    // A join the host turns away at once, say, and back to the Join card:
    // the search starts afresh without waiting for the next round.
    finder.leave();
    let began = net.now();
    find(&net, &mut finder, "Mario", &mut host);
    assert!(net.now() - began < Duration::from_millis(100));
}

#[test]
fn a_match_against_the_computer_closes_the_lobby() {
    let net = MemoryNet::new(SEED);
    let mut host = lan(&net);
    host.host(&profile("Mario"), LobbySettings::default(), "")
        .unwrap();
    host.edit_slot(1, SlotEdit::Kind(SlotKind::Ai));
    let start = host.start_match().unwrap();
    assert_eq!(start.seed, None);
    // Nobody can join a lobby that will never start.
    assert!(host.lobby().is_none());
    assert_eq!(host.port(), None);
    let mut finder = lan(&net);
    let end = net.now() + Duration::from_millis(1500);
    while net.now() < end {
        net.advance(STEP);
        host.pump(net.now());
        assert!(finder.discovered().is_empty());
    }
}

#[test]
fn nobody_answering_is_a_clear_error() {
    let net = MemoryNet::new(SEED);
    let mut alex = lan(&net);
    // A port nothing listens on.
    alex.start_join(&profile("Alex"), "127.0.0.1:9", "")
        .unwrap();
    let began = net.now();
    let err = loop {
        net.advance(STEP);
        if let Some(done) = alex.joining() {
            break done.unwrap_err();
        }
    };
    assert!(err.to_string().contains("No answer"), "{err}");
    assert!(net.now() - began > gc_net::JOIN_TIMEOUT);
}

#[test]
fn a_password_keeps_strangers_out() {
    let net = MemoryNet::new(SEED);
    let mut host = lan(&net);
    host.host(&profile("Mario"), LobbySettings::default(), "moles")
        .unwrap();
    let target = address(&host);
    let mut alex = lan(&net);
    let err = join_with(&net, &mut alex, "Alex", &target, "", &mut host).unwrap_err();
    assert!(err.to_string().contains("needs a password"), "{err}");
    let err = join_with(&net, &mut alex, "Alex", &target, "voles", &mut host).unwrap_err();
    assert_eq!(err, NetError::Refused("Wrong password.".into()));
    join_with(&net, &mut alex, "Alex", &target, "moles", &mut host).unwrap();
    settle(&net, &mut [&mut host, &mut alex]);
    assert_eq!(host.lobby().unwrap().slots[1].name, "Alex");

    // The Join list says a password is needed.
    let mut finder = lan(&net);
    assert!(find(&net, &mut finder, "Mario", &mut host).locked);

    // A password where none is set is caught too.
    let mut open = lan(&net);
    open.host(&profile("Sam"), LobbySettings::default(), "")
        .unwrap();
    let mut late = lan(&net);
    let target = address(&open);
    let err = join_with(&net, &mut late, "Late", &target, "moles", &mut open).unwrap_err();
    assert!(err.to_string().contains("no password"), "{err}");

    // Five wrong guesses from one address in a minute, and it gets no more
    // tries, not even with the right password...
    drop(host);
    let mut host = lan(&net);
    host.host(&profile("Mario"), LobbySettings::default(), "moles")
        .unwrap();
    let mut guesser = lan(&net);
    let target = address(&host);
    for _ in 0..5 {
        let err = join_with(&net, &mut guesser, "Guess", &target, "voles", &mut host).unwrap_err();
        assert_eq!(err, NetError::Refused("Wrong password.".into()));
    }
    let err = join_with(&net, &mut guesser, "Guess", &target, "moles", &mut host).unwrap_err();
    assert!(err.to_string().starts_with("No answer"), "{err}");
    // ...until the minute is up.
    pass(&net, &mut [&mut host], Duration::from_secs(60));
    join_with(&net, &mut guesser, "Guess", &target, "moles", &mut host).unwrap();
}

#[test]
fn friends_join_with_a_code() {
    let net = MemoryNet::new(SEED);
    let mut host = lan(&net);
    host.host(&profile("Mario"), LobbySettings::default(), "")
        .unwrap();
    // The lobby shows a code for this machine's network address (when it
    // has one); here, a code for this machine itself.
    // Its Copy button copies the first code shown.
    if let Some((invite, copied)) = host.invite() {
        assert!(
            invite.starts_with("Join code ") || invite.starts_with("Tailscale code "),
            "{invite}"
        );
        assert!(
            invite.contains(&format!(" {copied} ")),
            "{copied} in {invite}"
        );
    }
    let code =
        gc_net::joincode::encode(std::net::Ipv4Addr::LOCALHOST, host.port().unwrap()).unwrap();
    let mut alex = lan(&net);
    join_with(&net, &mut alex, "Alex", &code.to_lowercase(), "", &mut host).unwrap();
    settle(&net, &mut [&mut host, &mut alex]);
    assert_eq!(host.lobby().unwrap().slots[1].name, "Alex");
}

#[test]
fn nothing_readable_crosses_the_network() {
    let net = MemoryNet::new(SEED);
    // A listener between the two sees every packet the joiner sends.
    let mut host = lan(&net);
    host.host(&profile("Mario"), LobbySettings::default(), "")
        .unwrap();
    let relay = net.bind(0).unwrap();
    let host_addr: SocketAddr = address(&host).parse().unwrap();
    let mut seen: Vec<Vec<u8>> = Vec::new();
    let mut alex = lan(&net);
    let target = relay.local_addr().unwrap().to_string();
    alex.start_join(&profile("Zanzibar"), &target, "").unwrap();
    let mut joiner = None;
    let mut buf = [0u8; 2048];
    let joined = loop {
        net.advance(STEP);
        host.pump(net.now());
        // Pass packets both ways, keeping a copy.
        while let Ok((n, from)) = relay.recv_from(&mut buf) {
            seen.push(buf[..n].to_vec());
            if from == host_addr {
                if let Some(j) = joiner {
                    relay.send_to(&buf[..n], j).unwrap();
                }
            } else {
                joiner = Some(from);
                relay.send_to(&buf[..n], host_addr).unwrap();
            }
        }
        if let Some(done) = alex.joining() {
            break done;
        }
    };
    joined.unwrap();
    assert!(seen.len() > 2);
    // The host only knows the relay, but the name made it through, sealed.
    let lobby = host.lobby().unwrap();
    assert_eq!(lobby.slots[1].name, "Zanzibar");
    let found = |needle: &[u8]| {
        seen.iter()
            .any(|p| p.windows(needle.len()).any(|w| w == needle))
    };
    assert!(!found(b"Zanzibar"), "a name crossed in the clear");
    assert!(!found(b"Mario"), "the lobby crossed in the clear");
}

// Desync reports reach back as far as the host compares hashes.
const _: () = assert!(gc_replay::SYSTEM_TRAIL >= gc_net::HASHES_KEPT);

/// The match kit's tests: Mario (host) and Alex on team 0, Sam on team 1.
fn kit_match() -> Match {
    Match::teamed(
        &MemoryNet::new(SEED),
        &["Alex", "Sam"],
        &[],
        OnDrop::Wait,
        &[0, 0, 1],
    )
}

fn chats(events: &[MatchEvent]) -> Vec<(String, bool, String)> {
    events
        .iter()
        .filter_map(|e| match e {
            MatchEvent::Chat {
                from, team, text, ..
            } => Some((from.clone(), *team, text.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn chat_goes_to_the_team_or_to_everyone() {
    let mut m = kit_match();
    m.run(&[], 20, Match::turns(20));
    for l in &mut m.lans {
        l.match_events();
    }
    m.lans[1].chat(true, "  flank left\n");
    m.lans[2].chat(false, "gg");
    m.lans[0].chat(true, "on it");
    m.run(&[], u32::MAX, Duration::from_millis(500));
    let line = |from: &str, team, text: &str| (from.to_string(), team, text.to_string());
    let host = chats(&m.lans[0].match_events());
    assert!(host.contains(&line("Alex", true, "flank left")), "{host:?}");
    assert!(host.contains(&line("Sam", false, "gg")), "{host:?}");
    assert!(host.contains(&line("Mario", true, "on it")), "{host:?}");
    let alex = chats(&m.lans[1].match_events());
    assert_eq!(alex.len(), 3, "{alex:?}");
    let sam = chats(&m.lans[2].match_events());
    assert_eq!(
        sam,
        [line("Sam", false, "gg")],
        "team lines stay in the team"
    );

    // A flood is cut to a few lines; empty lines go nowhere.
    m.run(&[], u32::MAX, kit::CHAT_WINDOW);
    for i in 0..9 {
        m.lans[2].chat(false, &format!("spam {i}"));
    }
    m.lans[2].chat(false, "   ");
    m.run(&[], u32::MAX, Duration::from_millis(500));
    let host = chats(&m.lans[0].match_events());
    assert_eq!(host.len(), gc_net::kit::CHAT_BURST, "{host:?}");
}

#[test]
fn pings_reach_allies_only() {
    let mut m = kit_match();
    m.run(&[], 20, Match::turns(20));
    for l in &mut m.lans {
        l.match_events();
    }
    m.lans[1].ping(PingKind::Attack, [40.5, 100.25]);
    m.run(&[], u32::MAX, Duration::from_millis(500));
    let pings = |events: Vec<MatchEvent>| -> Vec<(String, PingKind, [f32; 2])> {
        events
            .into_iter()
            .filter_map(|e| match e {
                MatchEvent::Ping { from, kind, at, .. } => Some((from, kind, at)),
                _ => None,
            })
            .collect()
    };
    let attack = ("Alex".to_string(), PingKind::Attack, [40.5, 100.25]);
    assert_eq!(
        pings(m.lans[0].match_events()),
        std::slice::from_ref(&attack)
    );
    assert_eq!(pings(m.lans[1].match_events()), [attack]);
    assert_eq!(pings(m.lans[2].match_events()), []);
}

/// Alex and a computer player against Mario (the host) and Sam: the host's
/// computer player hears of Alex's ping though Mario doesn't see it, and
/// its answer goes to Alex alone.
#[test]
fn a_computer_ally_hears_a_ping_and_answers_its_own_side() {
    const COMPUTER: u8 = 3;
    let net = MemoryNet::new(SEED);
    let mut m = Match::teamed(&net, &["Alex", "Sam"], &[3], OnDrop::Wait, &[0, 1, 0, 1]);
    m.run(&[], 20, Match::turns(20));
    for l in &mut m.lans {
        l.match_events();
    }
    let place = [40.5, 100.25];
    m.lans[1].ping(PingKind::Defend, place);
    m.run(&[], u32::MAX, Duration::from_millis(500));
    let called = MatchEvent::Called {
        player: 1,
        kind: PingKind::Defend,
        at: place,
    };
    assert_eq!(m.lans[0].match_events(), [called]);
    m.lans[1].match_events();

    let coming = Some((PingKind::OnMyWay, place));
    m.lans[0].speak(COMPUTER, "On my way with 6 regiments.", coming);
    // Nothing is said in a person's name, or by nobody.
    m.lans[0].speak(1, "I am Alex", coming);
    m.lans[0].speak(9, "Boo", coming);
    m.run(&[], u32::MAX, Duration::from_millis(500));
    let heard = m.lans[1].match_events();
    assert!(
        matches!(
            heard.as_slice(),
            [
                MatchEvent::Chat { player: COMPUTER, team: true, text, .. },
                MatchEvent::Ping { player: COMPUTER, kind: PingKind::OnMyWay, .. },
            ] if text == "On my way with 6 regiments."
        ),
        "{heard:?}"
    );
    assert_eq!(m.lans[0].match_events(), [], "the enemy's host");
    assert_eq!(m.lans[2].match_events(), [], "the enemy");
}

#[test]
fn a_pause_stops_everyone_and_each_player_has_three() {
    let mut m = kit_match();
    m.run(&[], 100, Match::turns(100));
    assert_eq!(m.ticks(), [100; 3]);
    m.lans[1].toggle_pause();
    m.run(&[], u32::MAX, Duration::from_millis(500));
    let held = m.ticks();
    let sam = m.lans[2].hold().unwrap();
    assert_eq!((sam.who.as_str(), sam.can_resume), ("Alex", false));
    assert_eq!(m.lans[0].hold().unwrap().who, "Alex");
    assert_eq!(m.lans[1].pauses_left(), Some(2));
    // Sam can't carry on yet; Alex can.
    m.lans[2].toggle_pause();
    m.run(&[], u32::MAX, Duration::from_secs(2));
    assert_eq!(m.ticks(), held, "the match stood still");
    m.lans[1].toggle_pause();
    let target = held[0] + 100;
    m.run(&[], target, Match::turns(100));
    assert_eq!(m.ticks(), [target; 3]);
    assert_eq!(m.lans[2].hold(), None);

    // After a while anyone may carry on.
    m.lans[1].toggle_pause();
    m.run(
        &[],
        u32::MAX,
        kit::RESUME_AFTER + Duration::from_millis(500),
    );
    assert!(m.lans[2].hold().unwrap().can_resume);
    m.lans[2].toggle_pause();
    m.run(&[], u32::MAX, Duration::from_millis(500));
    assert_eq!(m.lans[0].hold(), None);

    // A pause runs out by itself.
    m.lans[1].toggle_pause();
    m.run(&[], u32::MAX, kit::PAUSE_LONGEST + Duration::from_secs(1));
    assert_eq!(m.lans[1].hold(), None);
    assert_eq!(m.lans[1].pauses_left(), Some(0));
    assert!(notice(
        &m.lans[2].match_events(),
        "The pause ran out: carrying on."
    ));

    // A fourth is refused.
    m.lans[1].toggle_pause();
    m.run(&[], u32::MAX, Duration::from_millis(500));
    assert_eq!(m.lans[0].hold(), None);
    assert!(notice(
        &m.lans[1].match_events(),
        "You have no pauses left in this match."
    ));
    let target = m.ticks()[0] + 50;
    m.run(&[], target, Match::turns(50));
    m.settle();
    assert!(m.same_worlds());
    assert_eq!(m.desyncs(), []);
}

#[test]
fn a_team_surrenders_when_every_human_on_it_says_yes() {
    let mut m = kit_match();
    m.run(&[], 50, Match::turns(50));
    // Alex calls a vote; Mario says no.
    m.lans[1].surrender(true);
    m.run(&[], u32::MAX, Duration::from_millis(500));
    let vote = m.lans[0].surrender_vote().unwrap();
    assert_eq!((vote.by.as_str(), vote.yes, vote.needed), ("Alex", 1, 2));
    assert!(!vote.voted);
    assert!(m.lans[1].surrender_vote().unwrap().voted);
    assert_eq!(m.lans[2].surrender_vote(), None, "the enemy doesn't see it");
    m.lans[0].surrender(false);
    m.run(&[], u32::MAX, Duration::from_millis(500));
    assert_eq!(m.lans[1].surrender_vote(), None);
    assert!(notice(
        &m.lans[1].match_events(),
        "Mario voted not to surrender."
    ));
    // Alex must wait to call another.
    m.lans[1].surrender(true);
    m.run(&[], u32::MAX, Duration::from_millis(500));
    assert_eq!(m.lans[0].surrender_vote(), None);
    assert!(
        m.lans[1]
            .match_events()
            .iter()
            .any(|e| matches!(e, MatchEvent::Notice(t) if t.starts_with("You can call another")))
    );

    // Sam is a team of one: their vote passes at once, and every world
    // has Sam concede on the same turn.
    m.lans[2].surrender(true);
    let target = m.ticks()[0] + 50;
    m.run(&[], target, Match::turns(50));
    m.settle();
    assert!(m.worlds.iter().all(|w| w.has_conceded(2)));
    assert!(
        m.worlds
            .iter()
            .all(|w| !w.has_conceded(0) && !w.has_conceded(1))
    );
    assert!(m.same_worlds());
    assert!(notice(&m.lans[1].match_events(), "Sam surrendered."));
    // Once surrendered, a team calls no more votes.
    m.lans[2].surrender(true);
    m.run(&[], u32::MAX, Duration::from_millis(300));
    assert_eq!(m.lans[2].surrender_vote(), None);

    // Mario calls, Alex agrees: both concede.
    m.lans[0].surrender(true);
    m.run(&[], u32::MAX, Duration::from_millis(300));
    m.lans[1].surrender(true);
    let target = m.ticks()[0] + 50;
    m.run(&[], target, Match::turns(50));
    m.settle();
    assert!(
        m.worlds
            .iter()
            .all(|w| w.has_conceded(0) && w.has_conceded(1))
    );
    assert!(m.same_worlds());
    assert_eq!(m.desyncs(), []);
}

#[test]
fn every_yes_reaches_the_whole_team() {
    // Mario, Alex and Sam against Kit: a vote needs three yeses.
    let mut m = Match::teamed(
        &MemoryNet::new(SEED),
        &["Alex", "Sam", "Kit"],
        &[],
        OnDrop::Wait,
        &[0, 0, 0, 1],
    );
    m.run(&[], 50, Match::turns(50));
    m.lans[1].surrender(true);
    m.run(&[], u32::MAX, Duration::from_millis(300));
    m.lans[2].surrender(true);
    m.run(&[], u32::MAX, Duration::from_millis(300));
    for i in 0..3 {
        let vote = m.lans[i].surrender_vote().unwrap();
        assert_eq!((vote.yes, vote.needed), (2, 3), "player {i}");
        assert_eq!(vote.voted, i != 0, "player {i}");
    }
    assert!(m.worlds.iter().all(|w| !w.has_conceded(1)));
}

#[test]
fn a_dropped_player_still_has_a_say_in_the_vote() {
    // Alex and Sam are a team of joiners; Mario is on the other side.
    let mut m = Match::teamed(
        &MemoryNet::new(SEED),
        &["Alex", "Sam"],
        &[],
        OnDrop::Wait,
        &[1, 0, 0],
    );
    m.run(&[], 50, Match::turns(50));
    m.lans[1].surrender(true);
    m.run(&[], u32::MAX, Duration::from_millis(300));
    assert!(m.lans[2].surrender_vote().is_some());
    // Both drop while Sam hasn't answered: Sam's yes isn't taken for
    // granted, whoever drops first.
    let quiet = gc_net::PLAYER_TIMEOUT + Duration::from_millis(500);
    m.run(&[1, 2], u32::MAX, quiet);
    m.run(&[], u32::MAX, Duration::from_secs(2));
    let target = m.ticks()[0] + 20;
    m.run(&[], target, Match::turns(20));
    m.settle();
    assert!(
        m.worlds
            .iter()
            .all(|w| !w.has_conceded(1) && !w.has_conceded(2))
    );
    // The vote is still open, waiting on Sam.
    let vote = m.lans[2].surrender_vote().unwrap();
    assert_eq!((vote.yes, vote.needed, vote.voted), (1, 2, false));
    assert!(!notice(
        &m.lans[0].match_events(),
        "Alex and Sam surrendered."
    ));
}

#[test]
fn the_host_knows_which_sides_nobody_commands() {
    let mut m = Match::start(&["Alex", "Sam"], &[], OnDrop::Wait);
    m.run(&[], 100, Match::turns(100));
    assert_eq!(m.lans[0].uncommanded(), []);
    // Only the host keeps count.
    assert_eq!(m.lans[1].uncommanded(), []);

    // While the match waits for Alex, their side is still theirs.
    m.run(
        &[1],
        u32::MAX,
        gc_net::PLAYER_TIMEOUT + Duration::from_millis(500),
    );
    assert!(m.lans[0].paused_for_player());
    assert_eq!(m.lans[0].uncommanded(), []);
    // Once the host carries on without them, nobody commands it.
    m.lans[0].carry_on();
    assert_eq!(m.lans[0].uncommanded(), [1]);
    m.run(&[1], 160, Match::turns(60));

    // Alex's game restarts and they join again: still nobody's until their
    // machine has replayed the match up to where it stood when they came
    // back.
    m.restart(1, "Alex");
    assert_eq!(m.lans[0].uncommanded(), [1]);
    let back = m.ticks()[0];
    // Halfway through the replay, still catching up.
    m.run(&[], back / 2, Match::turns(back));
    assert!(m.worlds[1].tick_count() < back);
    assert_eq!(m.lans[0].uncommanded(), [1]);
    // Alex's game shows how far it has caught up; Sam's shows nothing.
    let (done, total) = m.lans[1].rejoin_progress().expect("catching up");
    assert_eq!(done, m.worlds[1].tick_count());
    assert!(total >= back, "{total} of {back}");
    assert_eq!(m.lans[2].rejoin_progress(), None);
    m.run(&[], back + 80, Match::turns(back + 80));
    m.settle();
    assert_eq!(m.lans[0].uncommanded(), []);
    assert_eq!(m.lans[1].rejoin_progress(), None);
    assert!(m.same_worlds());
    assert_eq!(m.desyncs(), []);
}

/// docs/46 section 8: a client that is replaying the match to catch up
/// steers a world seconds old, so the host drops its `Steer`, `Strike` and
/// `Guard` until it has caught up, and plays them after.
#[test]
fn the_host_drops_first_person_orders_from_a_catching_up_client() {
    let regiment = RegimentHandle {
        index: 3,
        generation: 1,
    };
    let first_person = |seq: u8| {
        [
            Command::Steer {
                regiment,
                move_heading: Angle(100),
                face: Angle(200),
                gait: Gait::Walk,
                seq,
            },
            Command::Strike {
                regiment,
                aim: Angle(5),
                power: Power::Light,
            },
            Command::Guard { regiment, up: true },
        ]
        .map(|command| PlayerCommand { player: 1, command })
    };
    let count = |m: &Match| -> usize {
        m.recorders[0]
            .replay()
            .turns
            .iter()
            .flat_map(|(_, cs)| cs)
            .filter(|c| {
                c.player == 1
                    && matches!(
                        c.command,
                        Command::Steer { .. } | Command::Strike { .. } | Command::Guard { .. }
                    )
            })
            .count()
    };
    let mut m = Match::start(&["Alex"], &[], OnDrop::Wait);
    m.run(&[], 200, Match::turns(200));
    m.run(
        &[1],
        u32::MAX,
        gc_net::PLAYER_TIMEOUT + Duration::from_millis(500),
    );
    m.lans[0].carry_on();
    m.restart(1, "Alex");
    let back = m.ticks()[0];
    // Alex steers at once, while the host is still sending the history.
    m.lans[1].submit(first_person(1));
    m.run(&[], back / 2, Match::turns(back));
    assert!(m.worlds[1].tick_count() < back, "still catching up");
    m.run(&[], back + 120, Match::turns(back + 120));
    assert_eq!(m.lans[1].rejoin_progress(), None);
    assert_eq!(count(&m), 0, "dropped while catching up");
    // Caught up, the same orders go through.
    m.lans[1].submit(first_person(2));
    let target = m.ticks()[0] + 60;
    m.run(&[], target, Match::turns(60));
    assert_eq!(count(&m), 3, "played once caught up");
}

/// Play both sides online: once round 1 has its verdict the host takes
/// everyone back to the lobby with the sides swapped, and round 2 starts
/// from it like any match.
#[test]
fn the_host_takes_everyone_on_to_round_two_with_the_sides_swapped() {
    use gc_ui::lobby::{ATTACKING_TEAM, DEFENDING_TEAM, GameMode};
    let net = MemoryNet::new(SEED);
    let mut host = lan(&net);
    let settings = LobbySettings {
        mode: GameMode::Siege,
        map: 0,
        play_both: true,
        ..LobbySettings::default()
    };
    host.host(&profile("Mario"), settings, "").unwrap();
    let mut alex = lan(&net);
    let mut sam = lan(&net);
    join(&net, &mut alex, "Alex", &mut host).unwrap();
    join(&net, &mut sam, "Sam", &mut host).unwrap();
    settle(&net, &mut [&mut host, &mut alex, &mut sam]);
    // Mario attacks; Alex and Sam defend.
    host.edit_slot(0, SlotEdit::Team(ATTACKING_TEAM));
    alex.edit_slot(1, SlotEdit::Team(DEFENDING_TEAM));
    sam.edit_slot(2, SlotEdit::Team(DEFENDING_TEAM));
    alex.edit_slot(1, SlotEdit::Ready(true));
    sam.edit_slot(2, SlotEdit::Ready(true));
    settle(&net, &mut [&mut host, &mut alex, &mut sam]);
    let start = host.start_match().unwrap();
    assert_eq!(start.seed, Some(SEED), "{start:?}");
    settle(&net, &mut [&mut host, &mut alex, &mut sam]);
    assert!(alex.in_match() && sam.in_match());
    alex.poll();
    sam.poll();

    // Only the host can, and only in a match.
    let mut round_two = host.lobby().unwrap().settings.clone();
    let one = gc_ui::lobby::RoundOne {
        keep: Some(432),
        attackers: 0b001,
        players: 3,
    };
    round_two.begin_round_two(one);
    assert!(!alex.next_round(round_two.clone()));
    // Sam drops out during the match: the computer takes their place.
    sam.leave();
    settle(&net, &mut [&mut host, &mut alex]);
    assert!(host.next_round(round_two.clone()));
    assert!(!host.in_match());
    assert!(!host.next_round(round_two.clone()));
    settle(&net, &mut [&mut host, &mut alex]);

    assert!(!alex.in_match());
    assert!(alex.match_events().contains(&MatchEvent::Reopened));
    let lobby = alex.lobby().unwrap();
    assert_eq!(lobby.settings.round(), 2);
    assert_eq!(lobby.settings.first_round, Some(one));
    let teams: Vec<u8> = lobby.slots[..3].iter().map(|s| s.team).collect();
    assert_eq!(teams, [DEFENDING_TEAM, ATTACKING_TEAM, ATTACKING_TEAM]);
    assert_eq!(lobby.slots[1].name, "Alex");
    assert!(!lobby.slots[1].ready, "everyone says again they are ready");
    assert_eq!(lobby.slots[2].kind, SlotKind::Ai);

    // Round 2 starts like any match.
    alex.edit_slot(1, SlotEdit::Ready(true));
    settle(&net, &mut [&mut host, &mut alex]);
    let start = host.start_match().unwrap();
    assert_eq!(start.settings.round(), 2);
    settle(&net, &mut [&mut host, &mut alex]);
    let started = alex.poll();
    assert!(
        matches!(started.as_slice(), [NetEvent::Started(s)] if s.settings.round() == 2 && s.local_player == 1),
        "{started:?}"
    );
}

/// Play both sides on one machine: round 2's lobby is round 1's players in
/// their places, the host's faction and army kept, every side swapped.
#[test]
fn round_two_on_one_machine_keeps_the_players_and_swaps_their_sides() {
    use gc_ui::lobby::{ATTACKING_TEAM, DEFENDING_TEAM, Faction, GameMode, RoundOne, Slot};
    let net = MemoryNet::new(SEED);
    let mut host = lan(&net);
    let mut me = Slot::open(0);
    me.kind = SlotKind::Human;
    me.faction = Faction::CarrionConcord;
    me.team = ATTACKING_TEAM;
    me.army = vec![3, 4];
    let mut ai = Slot::open(1);
    ai.kind = SlotKind::Ai;
    ai.faction = Faction::Brood;
    ai.team = DEFENDING_TEAM;
    let mut settings = LobbySettings {
        mode: GameMode::Siege,
        map: 0,
        play_both: true,
        ..LobbySettings::default()
    };
    settings.begin_round_two(RoundOne {
        keep: None,
        attackers: 0b01,
        players: 2,
    });
    host.host_next_round(&profile("Mario"), settings, &[me, ai])
        .unwrap();
    let lobby = host.lobby().unwrap();
    assert_eq!(lobby.settings.round(), 2);
    let s = &lobby.slots;
    assert_eq!(
        (s[0].kind, s[0].faction, s[0].team),
        (SlotKind::Human, Faction::CarrionConcord, DEFENDING_TEAM)
    );
    assert_eq!(s[0].army, [3, 4]);
    assert_eq!(
        (s[1].kind, s[1].faction, s[1].team),
        (SlotKind::Ai, Faction::Brood, ATTACKING_TEAM)
    );
    assert_eq!(s[2].kind, SlotKind::Open);
}

/// Everyone leaves a match of Mario (the host), Alex and Sam; then `host` of
/// them goes on with it from their own recording. Only that machine is in
/// the match returned, its world played to where it stopped.
fn left_and_resumed(host: usize) -> Match {
    let mut m = Match::start(&["Alex", "Sam"], &[], OnDrop::Wait);
    m.run(&[], 203, Match::turns(203));
    m.net.set_loss(0);
    let replay = m.recorders[host].replay().clone();
    let start = m.starts[host].clone();
    for l in m.lans.iter_mut().rev() {
        l.leave();
    }
    let mut turns: Vec<_> = (0..replay.ticks)
        .map(|t| replay.commands_at(t).to_vec())
        .collect();
    // Played on alone for a turn, with more orders in it than a message
    // holds.
    let said: Vec<_> = turns.iter().flatten().cloned().collect();
    turns.push(said.iter().cycle().take(300).cloned().collect());
    let mut lan = lan(&m.net);
    lan.resume(&profile(NAMES[host]), &start, turns.clone(), "")
        .unwrap();
    lan.loaded(Ok(()));
    let (mut worlds, mut recorders) = machines(1);
    for t in &turns {
        recorders[0].tick(&mut worlds[0], t);
    }
    m.lans = vec![lan];
    (m.worlds, m.recorders) = (std::mem::take(&mut worlds), std::mem::take(&mut recorders));
    m.drills = vec![drill(4)];
    m.mine = vec![vec![host as u8]];
    m
}

const NAMES: [&str; 3] = ["Mario", "Alex", "Sam"];

impl Match {
    /// `name` joins the match gone on with, as player `player`.
    fn come_back(&mut self, name: &str, player: u8) {
        let mut l = lan(&self.net);
        join(&self.net, &mut l, name, &mut self.lans[0]).unwrap();
        match l.poll().as_slice() {
            [NetEvent::Started(s)] => assert_eq!(s.local_player, usize::from(player)),
            other => panic!("{other:?}"),
        }
        l.loaded(Ok(()));
        let (worlds, recorders) = machines(1);
        self.lans.push(l);
        self.worlds.extend(worlds);
        self.recorders.extend(recorders);
        self.drills.push(drill(4));
        self.mine.push(vec![player]);
    }
}

#[test]
fn a_match_everyone_left_is_gone_on_with_by_whoever_hosts_it() {
    // Alex, who only joined it, hosts it now.
    let mut m = left_and_resumed(1);
    let net = m.net.clone();
    // It stands just after where it stopped, where hashes are compared.
    m.run(&[], u32::MAX, Duration::from_secs(5));
    assert_eq!(m.ticks(), [210]);
    assert!(m.lans[0].paused_for_player());
    assert!(m.lans[0].uncommanded().is_empty(), "nobody is stood in for");
    let waiting = m.lans[0].waiting().unwrap();
    assert!(waiting.contains("waiting for Mario, Sam"), "{waiting}");
    assert_eq!(m.lans[0].match_events(), []);

    // It is listed as whose game it is now.
    let listed = find(&net, &mut lan(&net), "Alex", &mut m.lans[0]);
    assert!(listed.saved);

    // Someone else has no place in it.
    let err = join(&net, &mut lan(&net), "Kim", &mut m.lans[0]).unwrap_err();
    assert!(
        matches!(&err, NetError::Refused(why) if why.contains("Mario, Sam")),
        "{err:?}"
    );

    m.come_back("Mario", 0);
    m.run(&[], u32::MAX, Duration::from_secs(5));
    assert_eq!(m.ticks()[0], 210, "Sam is still missing");
    assert!(m.lans[1].waiting().unwrap().contains("waiting for Sam"));
    assert_eq!(m.lans[1].rejoin_progress(), None, "it has caught up");

    // Sam plays under another name these days: only their place is left.
    m.come_back("Samwise", 2);
    m.run(&[], 230, Match::turns(100));
    for lan in &m.lans[1..] {
        assert_eq!(lan.rejoin_progress(), None, "nothing left to catch up");
    }
    m.run(&[], 500, Match::turns(500));
    assert!(!m.lans[0].paused_for_player());
    assert_eq!(m.ticks(), [500; 3]);
    m.settle();
    assert!(m.same_worlds());
    let events = m.lans[1].match_events();
    assert!(notice(&events, "Everyone is here: the match goes on."));
    assert_eq!(m.desyncs(), []);

    // The host's chat goes out under their own name.
    m.lans[0].chat(false, "hello again");
    m.settle();
    let heard = m.lans[2].match_events();
    assert!(
        heard
            .iter()
            .any(|e| matches!(e, MatchEvent::Chat { player: 1, from, .. } if from == "Alex")),
        "{heard:?}"
    );
}

#[test]
fn a_match_gone_on_with_can_carry_on_without_someone() {
    let mut m = left_and_resumed(0);
    m.come_back("Alex", 1);
    m.run(&[], u32::MAX, Duration::from_secs(5));
    assert_eq!(m.ticks()[0], 210);
    m.lans[0].carry_on();
    m.run(&[], 400, Match::turns(200));
    assert_eq!(m.ticks(), [400; 2]);
    assert_eq!(m.lans[0].uncommanded(), [2], "the computer has Sam's side");
    // Sam can still come, as after a crash.
    m.come_back("Sam", 2);
    m.run(&[], 700, Match::turns(700));
    m.settle();
    assert!(m.same_worlds());
    assert_eq!(m.lans[0].uncommanded(), []);
    assert_eq!(m.desyncs(), []);
}

#[test]
fn a_saved_match_waits_through_a_lost_connection_and_nobody_gives_up_for_the_absent() {
    let mut m = left_and_resumed(1);
    m.come_back("Mario", 0);
    m.run(&[], u32::MAX, Duration::from_secs(5));
    m.lans[1].surrender(true);
    m.run(&[], u32::MAX, Duration::from_secs(1));
    assert!(m.lans[1].surrender_vote().is_none());
    let events = m.lans[1].match_events();
    assert!(notice(
        &events,
        "You can't surrender before everyone is back."
    ));

    // Mario's connection fails for longer than a player may be quiet.
    m.run(&[1], u32::MAX, Duration::from_secs(8));
    let waiting = m.lans[0].waiting().unwrap();
    assert!(waiting.contains("Mario, Sam"), "{waiting}");
    m.run(&[], u32::MAX, Duration::from_secs(5));
    assert!(m.lans[0].waiting().unwrap().contains("waiting for Sam"));
    m.come_back("Sam", 2);
    m.run(&[], 400, Match::turns(400));
    m.settle();
    assert_eq!(m.ticks(), [400; 3]);
    assert!(m.same_worlds());
}

/// Whoever hosts a match gone on with keeps their place in the lobby it
/// ends in, and a place whose player never came is the computer's.
#[test]
fn round_two_of_a_match_gone_on_with_knows_its_host() {
    let mut m = left_and_resumed(1);
    m.come_back("Sam", 2);
    m.run(&[], u32::MAX, Duration::from_secs(5));
    m.lans[0].carry_on();
    m.run(&[], 300, Match::turns(200));
    let settings = m.lans[0].lobby().unwrap().settings.clone();
    assert!(m.lans[0].next_round(settings));
    m.settle();
    let lobby = m.lans[0].lobby().unwrap();
    let kinds: Vec<_> = (lobby.slots[..3].iter())
        .map(|s| (s.kind, s.ready))
        .collect();
    assert_eq!(kinds[0].0, SlotKind::Ai);
    assert_eq!(
        kinds[1..],
        [(SlotKind::Human, true), (SlotKind::Human, false)]
    );
    m.lans[0].edit_slot(1, SlotEdit::Team(4));
    assert_eq!(m.lans[0].lobby().unwrap().slots[1].team, 4);
}

#[test]
fn the_pass_takes_a_place_back_from_anywhere() {
    let mut m = Match::start(&["Alex", "Sam"], &[], OnDrop::Wait);
    m.run(&[], 100, Match::turns(100));
    let pass = m.lans[1].pass().expect("sent with the start");
    assert_ne!(Some(pass), m.lans[2].pass());
    // Alex's machine has another address and another name now, and the old
    // connection has not timed out yet.
    let net = m.net.clone();
    let target = address(&m.lans[0]);
    let join_as = |name: &str, pass: u128, host: &mut Lan| {
        let mut l = lan(&net);
        let me = Profile {
            pass,
            ..profile(name)
        };
        l.start_join(&me, &target, "").unwrap();
        loop {
            net.advance(STEP);
            host.pump(net.now());
            if let Some(done) = l.joining() {
                return done.map(|()| l);
            }
        }
    };
    assert!(join_as("Al", pass ^ 1, &mut m.lans[0]).is_err());
    let mut back = join_as("Al", pass, &mut m.lans[0]).unwrap();
    match back.poll().as_slice() {
        [NetEvent::Started(s)] => assert_eq!(s.local_player, 1),
        other => panic!("{other:?}"),
    }
}

#[test]
fn out_of_range_sender_ids_in_match_kit_messages_are_ignored() {
    use gc_net::crypt::{Cipher, KeyPair};
    use gc_net::link::Link;
    use gc_net::proto::{Msg, NOBODY};
    use gc_ui::lobby::Slot;

    let net = MemoryNet::new(SEED);
    let host_sock = net.bind(0).unwrap();
    let host_addr = host_sock.local_addr().unwrap();
    let target = format!("127.0.0.1:{}", host_addr.port());

    let mut client = lan(&net);
    client.start_join(&profile("Alex"), &target, "").unwrap();

    // Complete key exchange with the client as a crafted host.
    let mut buf = [0u8; 2048];
    let mut link = None;
    let mut client_addr = None;
    for _ in 0..200 {
        net.advance(STEP);
        client.pump(net.now());
        if let Ok((n, from)) = host_sock.recv_from(&mut buf)
            && n == HEADER_LEN + 32
            && buf[HEADER_LEN - 1] == Kind::Hi as u8
        {
            let theirs: [u8; 32] = buf[HEADER_LEN..HEADER_LEN + 32].try_into().unwrap();
            let mine = KeyPair::new().unwrap();
            let cipher = Cipher::new(&mine, theirs, true, "").unwrap();
            let mut l = Link::new(net.now());
            l.secure(cipher);
            let mut w = Writer::new();
            header(&mut w, Kind::KeyReply);
            w.buf.extend_from_slice(&mine.public);
            host_sock.send_to(&w.buf, from).unwrap();
            link = Some(l);
            client_addr = Some(from);
            break;
        }
    }
    let mut link = link.expect("client sent Hi");
    let client_addr = client_addr.unwrap();

    // Send Msg::Start with two players (indices 0 and 1).
    let mut host_slot = Slot::open(0);
    host_slot.name = "Host".into();
    let mut guest_slot = Slot::open(1);
    guest_slot.name = "Alex".into();
    link.send(&Msg::Start {
        map_hash: 7,
        settings: LobbySettings::default(),
        players: vec![host_slot, guest_slot],
        you: 1,
        input_delay: 1,
        pass: 0,
        id: 1,
    });
    let mut send_and_pump = |link: &mut Link, client: &mut Lan| {
        let now = net.now();
        let pkt = link.packet(now);
        host_sock.send_to(&pkt, client_addr).unwrap();
        for _ in 0..5 {
            net.advance(STEP);
            client.pump(net.now());
            while let Ok((n, _)) = host_sock.recv_from(&mut buf) {
                let _ = link.receive(&buf[..n], net.now());
            }
        }
    };
    send_and_pump(&mut link, &mut client);
    assert!(
        matches!(client.poll().as_slice(), [NetEvent::Started(_)]),
        "client did not enter match"
    );

    // Out-of-range Said and Pinged (including u8::MAX) must neither panic nor emit events.
    link.send(&Msg::Said {
        from: u8::MAX,
        team: false,
        text: "hi".into(),
    });
    link.send(&Msg::Said {
        from: 2,
        team: true,
        text: "oob".into(),
    });
    link.send(&Msg::Pinged {
        from: u8::MAX,
        kind: PingKind::Attack as u8,
        x: 16,
        y: 16,
    });
    link.send(&Msg::Pinged {
        from: 2,
        kind: PingKind::Attack as u8,
        x: 32,
        y: 32,
    });
    // Out-of-range non-NOBODY Vote and Hold must be ignored.
    link.send(&Msg::Vote {
        by: 2,
        yes: 1,
        needed: 2,
        seconds: 30,
    });
    link.send(&Msg::Hold {
        who: 2,
        seconds: 60,
        yours: 0,
    });
    send_and_pump(&mut link, &mut client);

    assert_eq!(client.match_events(), []);
    assert_eq!(client.surrender_vote(), None);
    assert_eq!(client.hold(), None);
    assert_eq!(client.pauses_left(), Some(kit::PAUSES_EACH));

    // Valid in-range messages continue to work, and NOBODY still clears Vote and Hold.
    link.send(&Msg::Said {
        from: 0,
        team: false,
        text: "hello".into(),
    });
    link.send(&Msg::Pinged {
        from: 0,
        kind: PingKind::Attack as u8,
        x: 16,
        y: 32,
    });
    link.send(&Msg::Vote {
        by: 0,
        yes: 0b01,
        needed: 2,
        seconds: 30,
    });
    link.send(&Msg::Hold {
        who: 0,
        seconds: 60,
        yours: 2,
    });
    send_and_pump(&mut link, &mut client);

    let events = client.match_events();
    assert_eq!(events.len(), 2, "{events:?}");
    assert!(matches!(
        &events[0],
        MatchEvent::Chat {
            player: 0,
            from,
            team: false,
            text,
        } if from == "Host" && text == "hello"
    ));
    assert!(matches!(
        &events[1],
        MatchEvent::Ping {
            player: 0,
            from,
            kind: PingKind::Attack,
            ..
        } if from == "Host"
    ));
    assert_eq!(client.surrender_vote().unwrap().by, "Host");
    assert_eq!(client.hold().unwrap().who, "Host");
    assert_eq!(client.pauses_left(), Some(2));

    // Out-of-range non-NOBODY Vote/Hold must not clobber existing active Vote/Hold.
    link.send(&Msg::Vote {
        by: 2,
        yes: 0,
        needed: 1,
        seconds: 10,
    });
    link.send(&Msg::Hold {
        who: 2,
        seconds: 10,
        yours: 0,
    });
    send_and_pump(&mut link, &mut client);
    assert_eq!(client.surrender_vote().unwrap().by, "Host");
    assert_eq!(client.hold().unwrap().who, "Host");
    assert_eq!(client.pauses_left(), Some(2));

    // NOBODY clears active Vote and Hold.
    link.send(&Msg::Vote {
        by: NOBODY,
        yes: 0,
        needed: 0,
        seconds: 0,
    });
    link.send(&Msg::Hold {
        who: NOBODY,
        seconds: 0,
        yours: 2,
    });
    send_and_pump(&mut link, &mut client);
    assert_eq!(client.surrender_vote(), None);
    assert_eq!(client.hold(), None);
}
