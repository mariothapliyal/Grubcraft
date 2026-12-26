//! [`Shared`]: the game's hold on its [`Lan`], with a thread that keeps the
//! network going during a match.
//!
//! The game asks for turns and sends orders once a frame. Were the network
//! only looked at then too, a frame that takes a second on the host would
//! stop everyone for a second, and one of three on a joiner would lose it
//! the match. So for as long as a match lasts a small thread pumps the
//! `Lan`: packets are answered, and the host's turns come due on the clock,
//! whatever the game is busy with.
//!
//! Each call here takes the `Lan` for its own length only, and a pump lasts
//! microseconds, so neither side waits for the other.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gc_platform::awake::Awake;
use gc_sim::{PlayerCommand, PlayerId};
use gc_ui::lobby::{
    DiscoveredGame, LobbySettings, LobbyState, MatchStart, NetError, NetEvent, Network, Profile,
    Slot, SlotEdit,
};

use crate::kit::{HoldView, PingKind, VoteView};
use crate::lan::{HostMap, Lan, MatchEvent, Turn};

/// How long the thread rests between looks at the network: a small part of
/// a turn, so a packet or a turn that has come due hardly waits.
const PUMP_EVERY: Duration = Duration::from_millis(4);

/// How long the thread goes on for a game that hasn't looked at the network.
/// A frame can take seconds (the first ones do, while the graphics driver
/// gets ready); a game gone for longer has hung. Then the thread falls
/// silent, and the others do as they do for any machine they have lost.
const HUNG_AFTER: Duration = Duration::from_secs(10);

/// The `Lan`, and when the game last looked at it.
struct Held {
    lan: Lan,
    looked: Instant,
}

/// A [`Lan`] that talks to the others by itself during a match.
pub struct Shared {
    held: Arc<Mutex<Held>>,
    hung_after: Duration,
    pumping: Option<JoinHandle<()>>,
    /// What the menus last saw of the lobby (they borrow it, and the `Lan`
    /// can't be lent out from behind its lock).
    lobby: Option<LobbyState>,
    invite: Option<(String, String)>,
    games: Vec<DiscoveredGame>,
    /// Held in a lobby and a match: the others soon give up on a machine that
    /// answers late, whether its window is seen or not.
    awake: Option<Awake>,
}

fn lock(held: &Mutex<Held>) -> MutexGuard<'_, Held> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Pump until the match is over or the game lets go of it, but not for a
/// game that has hung.
fn keep_pumping(held: &Weak<Mutex<Held>>, hung_after: Duration) {
    while let Some(held) = held.upgrade() {
        {
            let mut held = lock(&held);
            if !held.lan.in_match() {
                return;
            }
            let now = Instant::now();
            if now.saturating_duration_since(held.looked) < hung_after {
                held.lan.pump(now);
            }
        }
        drop(held);
        std::thread::sleep(PUMP_EVERY);
    }
}

impl Shared {
    pub fn new(lan: Lan) -> Shared {
        Shared {
            held: Arc::new(Mutex::new(Held {
                lan,
                looked: Instant::now(),
            })),
            hung_after: HUNG_AFTER,
            pumping: None,
            lobby: None,
            invite: None,
            games: Vec::new(),
            awake: None,
        }
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        lock(&self.held)
    }

    /// Do `what` to the lobby, and take note of how it stands afterwards.
    fn change<T>(&mut self, what: impl FnOnce(&mut Lan) -> T) -> T {
        let mut held = lock(&self.held);
        let lan = &mut held.lan;
        let done = what(lan);
        let playing = lan.in_match();
        // (During a match it stays as it was, and nobody looks.)
        if !playing || self.lobby.is_none() {
            self.lobby = lan.lobby().cloned();
            self.invite = (lan.invite()).map(|(text, code)| (text.into(), code.into()));
        }
        held.looked = Instant::now();
        drop(held);
        if !playing && self.lobby.is_none() {
            self.awake = None;
        } else if self.awake.is_none() {
            self.awake = Some(Awake::hold("a game over the network"));
        }
        if playing {
            self.keep_going();
        }
        done
    }

    /// A match is on: see that its thread runs. (Without one, if the system
    /// won't give any, the game's own pumping does as it did before.)
    fn keep_going(&mut self) {
        if self.pumping.as_ref().is_none_or(JoinHandle::is_finished) {
            let held = Arc::downgrade(&self.held);
            let hung_after = self.hung_after;
            self.pumping = std::thread::Builder::new()
                .name("network".into())
                .spawn(move || keep_pumping(&held, hung_after))
                .ok();
        }
    }

    /// See [`Lan::pump`]. Once a frame still, so that what has come in is
    /// in this frame, and the others know that the game goes on. By the
    /// clock as it is now, like the thread's: a frame's own time can be
    /// seconds old, and would have just heard from someone seconds ago.
    pub fn pump(&mut self) {
        self.change(|lan| lan.pump(Instant::now()));
    }

    /// See [`Lan::in_match`].
    pub fn in_match(&self) -> bool {
        self.held().lan.in_match()
    }

    /// See [`Lan::is_host`].
    pub fn is_host(&self) -> bool {
        self.held().lan.is_host()
    }

    /// See [`Lan::host_map`].
    pub fn host_map(&self) -> Option<HostMap> {
        self.held().lan.host_map()
    }

    /// See [`Lan::loaded`].
    pub fn loaded(&mut self, result: Result<(), String>) {
        self.held().lan.loaded(result);
    }

    /// See [`Lan::waiting`].
    pub fn waiting(&self) -> Option<String> {
        self.held().lan.waiting()
    }

    /// See [`Lan::status`].
    pub fn status(&self) -> Option<String> {
        self.held().lan.status()
    }

    /// See [`Lan::submit`].
    pub fn submit(&mut self, commands: impl IntoIterator<Item = PlayerCommand>) {
        self.held().lan.submit(commands);
    }

    /// See [`Lan::next_turn`]; by the clock as it is now, as for
    /// [`Shared::pump`].
    pub fn next_turn(&mut self) -> Option<Turn> {
        self.held().lan.next_turn(Instant::now())
    }

    /// See [`Lan::catching_up`].
    pub fn catching_up(&self) -> bool {
        self.held().lan.catching_up()
    }

    /// See [`Lan::rejoin_progress`].
    pub fn rejoin_progress(&self) -> Option<(u32, u32)> {
        self.held().lan.rejoin_progress()
    }

    /// See [`Lan::input_delay`].
    pub fn input_delay(&self) -> Option<u32> {
        self.held().lan.input_delay()
    }

    /// See [`Lan::paused_for_player`].
    pub fn paused_for_player(&self) -> bool {
        self.held().lan.paused_for_player()
    }

    /// See [`Lan::carry_on`].
    pub fn carry_on(&mut self) {
        self.held().lan.carry_on();
    }

    /// See [`Lan::uncommanded`].
    pub fn uncommanded(&self) -> Vec<PlayerId> {
        self.held().lan.uncommanded()
    }

    /// See [`Lan::next_round`].
    pub fn next_round(&mut self, settings: LobbySettings) -> bool {
        self.change(|lan| lan.next_round(settings))
    }

    /// See [`Lan::host_next_round`].
    pub fn host_next_round(
        &mut self,
        me: &Profile,
        settings: LobbySettings,
        players: &[Slot],
    ) -> Result<(), NetError> {
        self.change(|lan| lan.host_next_round(me, settings, players))
    }

    /// See [`Lan::resume`].
    pub fn resume(
        &mut self,
        me: &Profile,
        start: &MatchStart,
        turns: Vec<Vec<PlayerCommand>>,
        password: &str,
    ) -> Result<(), NetError> {
        self.change(|lan| lan.resume(me, start, turns, password))
    }

    /// See [`Lan::announce`].
    pub fn announce(&mut self, text: String) {
        self.held().lan.announce(text);
    }

    /// See [`Lan::record_hash`].
    pub fn record_hash(&mut self, tick: u32, hash: u64) {
        self.held().lan.record_hash(tick, hash);
    }

    /// See [`Lan::match_events`].
    pub fn match_events(&mut self) -> Vec<MatchEvent> {
        self.held().lan.match_events()
    }

    /// See [`Lan::chat`].
    pub fn chat(&mut self, team: bool, text: &str) {
        self.held().lan.chat(team, text);
    }

    /// See [`Lan::ping`].
    pub fn ping(&mut self, kind: PingKind, at: [f32; 2]) {
        self.held().lan.ping(kind, at);
    }

    /// See [`Lan::speak`].
    pub fn speak(&mut self, from: PlayerId, text: &str, ping: Option<(PingKind, [f32; 2])>) {
        self.held().lan.speak(from, text, ping);
    }

    /// See [`Lan::surrender`].
    pub fn surrender(&mut self, yes: bool) {
        self.held().lan.surrender(yes);
    }

    /// See [`Lan::toggle_pause`].
    pub fn toggle_pause(&mut self) {
        self.held().lan.toggle_pause();
    }

    /// See [`Lan::hold`].
    pub fn hold(&self) -> Option<HoldView> {
        self.held().lan.hold()
    }

    /// See [`Lan::pauses_left`].
    pub fn pauses_left(&self) -> Option<u8> {
        self.held().lan.pauses_left()
    }

    /// See [`Lan::surrender_vote`].
    pub fn surrender_vote(&self) -> Option<VoteView> {
        self.held().lan.surrender_vote()
    }
}

impl Network for Shared {
    fn host(
        &mut self,
        me: &Profile,
        settings: LobbySettings,
        password: &str,
    ) -> Result<(), NetError> {
        self.change(|lan| lan.host(me, settings, password))
    }

    fn discovered(&mut self) -> &[DiscoveredGame] {
        self.games = lock(&self.held).lan.discovered().to_vec();
        &self.games
    }

    fn join(&mut self, me: &Profile, target: &str, password: &str) -> Result<(), NetError> {
        self.change(|lan| lan.join(me, target, password))
    }

    fn invite(&self) -> Option<(&str, &str)> {
        (self.invite.as_ref()).map(|(text, code)| (text.as_str(), code.as_str()))
    }

    fn lobby(&self) -> Option<&LobbyState> {
        self.lobby.as_ref()
    }

    fn edit_slot(&mut self, slot: usize, edit: SlotEdit) {
        self.change(|lan| lan.edit_slot(slot, edit));
    }

    fn edit_settings(&mut self, settings: LobbySettings) {
        self.change(|lan| lan.edit_settings(settings));
    }

    fn start_match(&mut self) -> Result<MatchStart, NetError> {
        self.change(Lan::start_match)
    }

    fn pass(&self) -> Option<u128> {
        self.held().lan.pass()
    }

    fn leave(&mut self) {
        self.change(Lan::leave);
    }

    fn poll(&mut self) -> Vec<NetEvent> {
        self.change(Lan::poll)
    }
}

impl Drop for Shared {
    /// Quitting says goodbye now, not whenever the thread lets go.
    fn drop(&mut self) {
        self.held().lan.leave();
    }
}

#[cfg(test)]
mod tests {
    use gc_ui::lobby::{Faction, OnDrop};

    use super::*;
    use crate::Identity;

    fn lan() -> Lan {
        Lan::new(Identity {
            version: "test".into(),
            data_hash: 42,
            map_hash: |_, _| 7,
        })
    }

    fn profile(name: &str) -> Profile {
        Profile {
            name: name.into(),
            color: 0,
            faction: Faction::EmberClans,
            version: "test".into(),
            pass: 0,
        }
    }

    /// Look again and again until `done`, on the wall clock.
    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while !done() {
            assert!(Instant::now() < deadline, "never {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// A host and a joiner in a match that both have loaded, on real UDP.
    /// The host's thread gives its game up for hung after `hung_after`.
    fn playing(hung_after: Duration) -> (Shared, Shared) {
        let settings = LobbySettings {
            on_drop: OnDrop::Wait,
            ..LobbySettings::default()
        };
        let mut host = lan();
        host.host(&profile("Sam"), settings, "").unwrap();
        let target = format!("127.0.0.1:{}", host.port().unwrap());
        let mut host = Shared::new(host);
        host.hung_after = hung_after;
        let mut alex = Shared::new(lan());
        std::thread::scope(|s| {
            let joining = s.spawn(|| alex.join(&profile("Alex"), &target, ""));
            until("joined", || {
                host.poll();
                joining.is_finished()
            });
            joining.join().unwrap()
        })
        .unwrap();
        alex.edit_slot(1, SlotEdit::Ready(true));
        until("ready", || {
            host.poll();
            alex.poll();
            host.start_match().is_ok()
        });
        until("started", || {
            alex.poll();
            alex.in_match()
        });
        host.loaded(Ok(()));
        alex.loaded(Ok(()));
        (host, alex)
    }

    /// A joiner gets its turns though the host's game never looks, and
    /// again once the host has been back and gone; and hears it leave.
    #[test]
    fn turns_come_while_the_hosts_game_is_busy() {
        let (mut host, mut alex) = playing(HUNG_AFTER);
        let mut turns = 0;
        for busy in 1..=2 {
            until("played", || {
                turns += u32::from(alex.next_turn().is_some());
                turns >= 15 * busy
            });
            while host.next_turn().is_some() {}
        }
        drop(host);
        until("left", || !alex.in_match());
    }

    /// A hung game is lost to the others as if its machine were, and found
    /// again if it goes on after all.
    #[test]
    fn a_hung_game_falls_silent() {
        let (mut host, alex) = playing(Duration::from_millis(100));
        let lost = |alex: &Shared| (alex.waiting()).is_some_and(|w| w.starts_with("Lost contact"));
        until("played", || {
            host.pump();
            host.next_turn();
            alex.rejoin_progress().is_none() && alex.waiting().is_none()
        });
        until("lost", || lost(&alex));
        until("found", || {
            host.pump();
            !lost(&alex)
        });
    }
}
