//! The online match kit in the game (docs/11-networking.md, "The match kit"):
//! what the keys and the mouse do for chat, pings, pause and surrender.
//! `gc_ui::match_kit` draws it and `talk` keeps the chat lines and live
//! pings; this is the glue to `gc_net::Lan` and to the battle.
//!
//! Allied computer players hear the pings and answer (docs/18-ai.md, "AI
//! allies"): in a network match by way of its host, where they think, and
//! in a match on this machine alone right here.
//!
//! Keys: Enter chats to the team, Shift+Enter to everyone (Tab switches while
//! typing, Enter sends, Esc closes); Alt+left-click pings "Look here" and
//! Alt+left-drag opens the ping wheel; P pauses and carries on; the Esc
//! menu's Surrender asks the team to give up.

use gc_ai::{Ask, Call, Sign, Word};
use gc_match::battle::party_name;
use gc_sim::{Command, PlayerCommand, PlayerId};
use gc_ui::SurrenderItem;
use gc_ui::match_kit::{ChatAction, ChatKey, PingKind, Wheel};
use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

use crate::talk::PingPress;
use crate::{Running, color_of};

/// What to say when a ping is tried and nobody would hear it.
const NOBODY_HEARS: &str = "Pings are for allies, and you have none here.";
/// The same in a Field Battle: its commanders have one army and one fight.
const NO_FIELD_ALLIES: &str = "Computer allies answer pings in Conquest and Siege only.";

impl Running {
    /// Whether the chat box is open: every key then goes to it.
    pub fn chat_is_open(&self) -> bool {
        self.talk.chat_box.is_open()
    }

    /// Enter (`team`) or Shift+Enter (everyone): open the chat box, in a
    /// network battle that is still on.
    pub fn open_chat(&mut self, team: bool) {
        if self.online.as_ref().is_none_or(|o| o.ended.is_some()) {
            return;
        }
        self.talk.chat_box.open(team);
        // Keys held down as the box opens would otherwise never be let go.
        self.input.arrows = [false; 4];
        self.input.turn = [false; 2];
    }

    /// A key while the chat box is open. Nothing else sees it.
    pub fn chat_key(&mut self, event: &KeyEvent) {
        if event.state != ElementState::Pressed {
            return;
        }
        let named = match event.physical_key {
            PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter) if !event.repeat => {
                Some(ChatKey::Enter)
            }
            PhysicalKey::Code(KeyCode::Escape) if !event.repeat => Some(ChatKey::Escape),
            PhysicalKey::Code(KeyCode::Tab) if !event.repeat => Some(ChatKey::Tab),
            PhysicalKey::Code(KeyCode::Backspace) => Some(ChatKey::Backspace),
            _ => None,
        };
        let mut keys: Vec<ChatKey> = Vec::new();
        match named {
            Some(k) => keys.push(k),
            // Typed text, as the menu's boxes get it, but not Ctrl or Cmd
            // chords.
            None if !self.input.command => {
                if let Some(text) = &event.text {
                    keys.extend(text.chars().map(ChatKey::Char));
                }
            }
            None => {}
        }
        for key in keys {
            if let ChatAction::Send { team, text } = self.talk.chat_box.key(key) {
                self.menu.net().chat(team, &text);
            }
        }
    }

    /// Whether anyone would hear a ping of this player's, or why not. (In a
    /// network match it goes out whoever is there: on a machine alone every
    /// other side is a computer's.)
    fn pings_heard(&self) -> Result<(), &'static str> {
        match &self.online {
            Some(o) if o.ended.is_none() => return Ok(()),
            Some(_) => return Err(NOBODY_HEARS),
            None => {}
        }
        let side = self.sandbox.side;
        let gone = |p| self.world.has_conceded(p) || self.world.is_out(p);
        let ally = (0..self.parties.len() as PlayerId)
            .any(|p| p != side && !self.world.hostile(side, p) && !gone(p));
        if self.watching.is_some() || self.battle.is_none() || !ally {
            Err(NOBODY_HEARS)
        } else if !self.conquest_match() {
            Err(NO_FIELD_ALLIES)
        } else {
            Ok(())
        }
    }

    /// Alt+left pressed on the battlefield: the start of a ping. It notes
    /// where, or says that there is nobody to ping.
    pub fn begin_ping(&mut self) {
        if let Err(why) = self.pings_heard() {
            self.refuse(why.into());
            return;
        }
        let Some(at) = self.ground_under_cursor() else {
            return;
        };
        let screen = self.ui_cursor();
        self.talk.ping_press = Some(PingPress {
            screen,
            at: at.to_array(),
        });
    }

    /// The left button came up after [`Running::begin_ping`]: send the ping
    /// the drag picked (a plain click is "Look here").
    pub fn finish_ping(&mut self) {
        let Some(press) = self.talk.ping_press.take() else {
            return;
        };
        let wheel = Wheel {
            press: press.screen,
            mouse: self.ui_cursor(),
            screen_h: self.ui_screen().0.1,
        };
        let choice = if self.input.cursor.is_some() {
            wheel.pick()
        } else {
            PingKind::Look
        };
        if self.online.is_some() {
            self.menu.net().ping(choice, press.at);
        } else {
            self.show_ping(self.sandbox.side, choice, press.at);
            self.call_allies(self.sandbox.side, choice, press.at);
        }
    }

    /// Who `player` is in the chat, and their colour there.
    fn speaker(&self, player: PlayerId) -> (String, [u8; 4]) {
        let [r, g, b] = color_of(&self.parties, player);
        (party_name(&self.parties, player), [r, g, b, 255])
    }

    fn show_ping(&mut self, from: PlayerId, kind: PingKind, at: [f32; 2]) {
        let (name, color) = self.speaker(from);
        let now = self.now_ms();
        self.talk.ping(name, color, kind, at, now);
    }

    /// Player `from` pinged `at`: the computer players here on their side
    /// hear it. (Only the host of a network match has any.)
    pub(crate) fn call_allies(&mut self, from: PlayerId, kind: PingKind, at: [f32; 2]) {
        let ask = match kind {
            PingKind::Look => Ask::Look,
            PingKind::Attack => Ask::Attack,
            PingKind::Defend | PingKind::Danger => Ask::Help,
            PingKind::OnMyWay => return,
        };
        let at = at.into();
        let call = Call { from, ask, at };
        if !self.thread.hear(call) {
            self.minds.hear(&self.world, call);
        }
    }

    /// Pass on what the computer players here have told their allies: to
    /// everyone on their side in a network match, or on this screen.
    pub(crate) fn hear_allies(&mut self) {
        let mut words = self.thread.words();
        words.append(&mut self.minds.words());
        for Word { from, line, sign } in words {
            let ping = sign.map(|(sign, at)| {
                let kind = match sign {
                    Sign::OnMyWay => PingKind::OnMyWay,
                    Sign::Attack => PingKind::Attack,
                };
                (kind, at.to_array())
            });
            if self.online.is_some() {
                self.menu.net().speak(from, &line, ping);
            } else if self.watching.is_none() && !self.world.hostile(self.sandbox.side, from) {
                let (name, color) = self.speaker(from);
                let now = self.now_ms();
                self.talk.hear(name, color, true, line, now);
                if let Some((kind, at)) = ping {
                    self.show_ping(from, kind, at);
                }
            }
        }
    }

    /// P in a network battle: pause, or carry on (the host's rules decide
    /// whether that is allowed; the banner says who paused).
    pub fn pause_key(&mut self) {
        if self.online.as_ref().is_some_and(|o| o.ended.is_none()) {
            self.menu.net().toggle_pause();
        }
    }

    /// The Esc menu's Surrender item for this match.
    pub fn surrender_offer(&self) -> SurrenderItem {
        let Some(battle) = &self.battle else {
            return SurrenderItem::Hidden;
        };
        if self.watching.is_some() {
            SurrenderItem::Hidden
        } else if self.world.deploying() {
            SurrenderItem::Off("The armies are still deploying: nobody can surrender yet.")
        } else if self.world.verdict().is_some() || battle.outcome.is_some() {
            SurrenderItem::Off("The battle is already decided.")
        } else if self.world.has_conceded(self.sandbox.side) {
            SurrenderItem::Off("Your side has already surrendered.")
        } else {
            SurrenderItem::Ready
        }
    }

    /// The Esc menu's Surrender, confirmed. In a network battle that calls
    /// the team's vote (or votes yes in one that is open); offline every
    /// party on the player's side concedes at once.
    pub fn surrender_now(&mut self) {
        if self.surrender_offer() != SurrenderItem::Ready {
            return;
        }
        if self.online.is_some() {
            self.menu.net().surrender(true);
        } else {
            let side = self.sandbox.side;
            for party in 0..self.parties.len() as PlayerId {
                if party == side || !self.world.hostile(side, party) {
                    self.human_orders.push(PlayerCommand {
                        player: party,
                        command: Command::Concede,
                    });
                }
            }
        }
        self.close_menu();
    }
}
