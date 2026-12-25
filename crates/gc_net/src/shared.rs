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

/// A [`Lan`] that talks to the others by itself during a match.
pub struct Shared {
    lan: Arc<Mutex<Lan>>,
    pumping: Option<JoinHandle<()>>,
    /// What the menus last saw of the lobby (they borrow it, and the `Lan`
    /// can't be lent out from behind its lock).
    lobby: Option<LobbyState>,
    invite: Option<(String, String)>,
    games: Vec<DiscoveredGame>,
}

fn lock(lan: &Mutex<Lan>) -> MutexGuard<'_, Lan> {
    lan.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Pump `lan` until its match is over or the game lets go of it.
fn keep_pumping(lan: &Weak<Mutex<Lan>>) {
    while let Some(lan) = lan.upgrade() {
        {
            let mut lan = lock(&lan);
            if !lan.in_match() {
                return;
            }
            lan.pump(Instant::now());
        }
        drop(lan);
        std::thread::sleep(PUMP_EVERY);
    }
}

impl Shared {
    pub fn new(lan: Lan) -> Shared {
        Shared {
            lan: Arc::new(Mutex::new(lan)),
            pumping: None,
            lobby: None,
            invite: None,
            games: Vec::new(),
        }
    }

    fn lan(&self) -> MutexGuard<'_, Lan> {
        lock(&self.lan)
    }

    /// Do `what` to the lobby, and take note of how it stands afterwards.
    fn change<T>(&mut self, what: impl FnOnce(&mut Lan) -> T) -> T {
        let mut lan = lock(&self.lan);
        let done = what(&mut lan);
        let playing = lan.in_match();
        // (During a match it stays as it was, and nobody looks.)
        if !playing || self.lobby.is_none() {
            self.lobby = lan.lobby().cloned();
            self.invite = (lan.invite()).map(|(text, code)| (text.into(), code.into()));
        }
        drop(lan);
        if playing {
            self.keep_going();
        }
        done
    }

    /// A match is on: see that its thread runs. (Without one, if the system
    /// won't give any, the game's own pumping does as it did before.)
    fn keep_going(&mut self) {
        if self.pumping.as_ref().is_none_or(JoinHandle::is_finished) {
            let lan = Arc::downgrade(&self.lan);
            self.pumping = std::thread::Builder::new()
                .name("network".into())
                .spawn(move || keep_pumping(&lan))
                .ok();
        }
    }

    /// See [`Lan::pump`]. Once a frame still, so that what has come in is
    /// in this frame.
    pub fn pump(&mut self, now: Instant) {
        self.change(|lan| lan.pump(now));
    }

    /// See [`Lan::in_match`].
    pub fn in_match(&self) -> bool {
        self.lan().in_match()
    }

    /// See [`Lan::is_host`].
    pub fn is_host(&self) -> bool {
        self.lan().is_host()
    }

    /// See [`Lan::host_map`].
    pub fn host_map(&self) -> Option<HostMap> {
        self.lan().host_map()
    }

    /// See [`Lan::loaded`].
    pub fn loaded(&mut self, result: Result<(), String>) {
        self.lan().loaded(result);
    }

    /// See [`Lan::waiting`].
    pub fn waiting(&self) -> Option<String> {
        self.lan().waiting()
    }

    /// See [`Lan::status`].
    pub fn status(&self) -> Option<String> {
        self.lan().status()
    }

    /// See [`Lan::submit`].
    pub fn submit(&mut self, commands: impl IntoIterator<Item = PlayerCommand>) {
        self.lan().submit(commands);
    }

    /// See [`Lan::next_turn`].
    pub fn next_turn(&mut self, now: Instant) -> Option<Turn> {
        self.lan().next_turn(now)
    }

    /// See [`Lan::catching_up`].
    pub fn catching_up(&self) -> bool {
        self.lan().catching_up()
    }

    /// See [`Lan::rejoin_progress`].
    pub fn rejoin_progress(&self) -> Option<(u32, u32)> {
        self.lan().rejoin_progress()
    }

    /// See [`Lan::input_delay`].
    pub fn input_delay(&self) -> Option<u32> {
        self.lan().input_delay()
    }

    /// See [`Lan::paused_for_player`].
    pub fn paused_for_player(&self) -> bool {
        self.lan().paused_for_player()
    }

    /// See [`Lan::carry_on`].
    pub fn carry_on(&mut self) {
        self.lan().carry_on();
    }

    /// See [`Lan::uncommanded`].
    pub fn uncommanded(&self) -> Vec<PlayerId> {
        self.lan().uncommanded()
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

    /// See [`Lan::announce`].
    pub fn announce(&mut self, text: String) {
        self.lan().announce(text);
    }

    /// See [`Lan::record_hash`].
    pub fn record_hash(&mut self, tick: u32, hash: u64) {
        self.lan().record_hash(tick, hash);
    }

    /// See [`Lan::match_events`].
    pub fn match_events(&mut self) -> Vec<MatchEvent> {
        self.lan().match_events()
    }

    /// See [`Lan::chat`].
    pub fn chat(&mut self, team: bool, text: &str) {
        self.lan().chat(team, text);
    }

    /// See [`Lan::ping`].
    pub fn ping(&mut self, kind: PingKind, at: [f32; 2]) {
        self.lan().ping(kind, at);
    }

    /// See [`Lan::speak`].
    pub fn speak(&mut self, from: PlayerId, text: &str, ping: Option<(PingKind, [f32; 2])>) {
        self.lan().speak(from, text, ping);
    }

    /// See [`Lan::surrender`].
    pub fn surrender(&mut self, yes: bool) {
        self.lan().surrender(yes);
    }

    /// See [`Lan::toggle_pause`].
    pub fn toggle_pause(&mut self) {
        self.lan().toggle_pause();
    }

    /// See [`Lan::hold`].
    pub fn hold(&self) -> Option<HoldView> {
        self.lan().hold()
    }

    /// See [`Lan::pauses_left`].
    pub fn pauses_left(&self) -> Option<u8> {
        self.lan().pauses_left()
    }

    /// See [`Lan::surrender_vote`].
    pub fn surrender_vote(&self) -> Option<VoteView> {
        self.lan().surrender_vote()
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
        self.games = lock(&self.lan).discovered().to_vec();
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
        self.lan().leave();
    }
}
