//! The screen a game is set up on, and practice.

use crate::draw::{Rect, fit, wrap};
use crate::lobby::{
    COLORS, Faction, GameMode, LobbySettings, MapSize, MatchStart, Network, SiegeClock,
    SiegeFortress, Slot, SlotKind, Tempo, TimeOfDay, Victory, WeatherSetting, YearSetting,
    fresh_map_seed, maps_for,
};
use crate::menu::{Menu, MenuAction, Screen, Stack, centered, preview_key};
use crate::ui::{ButtonStyle, Ui, theme};

impl<N: Network> Menu<N> {
    pub(super) fn play_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let k = (ui.screen.1 as f32 / 720.0).clamp(0.72, 1.0);
        let sp = |n: i32| (n as f32 * k).round() as i32;
        // Six host rows (map, map code, mode, tempo, victory, password),
        // then the Host and Back buttons, which keep a fixed pixel size. A
        // Siege on a map without its own works has a seventh, its Fortress.
        let fortress =
            self.host.mode == GameMode::Siege && crate::lobby::story_map(self.host.map).is_none();
        let rows = 6 + i32::from(fortress);
        let panel = centered(ui.screen, 880, sp(64 + 74 + rows * 48 + 8) + 124);
        ui.panel(panel);
        ui.header(
            panel,
            "Play with friends",
            "Host a game, or join one on your network.",
        );
        let card_w = (panel.w - 72) / 2;
        let top = panel.y + sp(64);

        // Host card.
        let mut s = Stack {
            x: panel.x + 24,
            y: top,
            w: card_w,
            gap: sp(12),
        };
        ui.label(s.x, s.y, 2, theme::MADDER_INK, "Host a game");
        s.skip(sp(40));
        let hint_y = s.y;
        s.skip(sp(34));
        // The map, a button for another one like it, and the map's code
        // (to type in one a friend shared).
        let map_row = s.next(sp(36));
        let new_w = 96;
        let mut map = self.host.map;
        let map_r = Rect::new(map_row.x, map_row.y, map_row.w - new_w - 8, map_row.h);
        if ui.stepper(map_r, "Map", &mut map, maps_for(self.host.mode)) {
            self.host.map = map;
        }
        let new_r = Rect::new(map_row.right() - new_w, map_row.y, new_w, map_row.h);
        if ui.button(new_r, "New map", ButtonStyle::Normal, true) {
            self.host.map_seed = fresh_map_seed();
        }
        let code_row = s.next(sp(36));
        let use_w = 64;
        let field = Rect::new(code_row.x, code_row.y, code_row.w - use_w - 8, code_row.h);
        let use_r = Rect::new(code_row.right() - use_w, code_row.y, use_w, code_row.h);
        if let Some(seed) = self.code_box(ui, field, use_r, self.host.map_seed) {
            self.host.map_seed = seed;
        }
        let (hint, hint_color) = match self.code_note {
            Some(note) => (note, theme::BAD_INK),
            None => (
                "Friends on your Wi-Fi see it automatically.",
                theme::INK_MUTED,
            ),
        };
        ui.label(s.x, hint_y, 1, hint_color, hint);
        // The map's picture sits beside the three rows below it (mode,
        // tempo and victory); the password has the card's full width under
        // them.
        let pv = 3 * sp(36) + 2 * sp(12);
        let preview_r = Rect::new(s.x + card_w - pv, s.y, pv, pv);
        s.w = card_w - pv - 12;
        let mode_names = GameMode::ALL.map(GameMode::name);
        let mut mode = GameMode::ALL
            .iter()
            .position(|&m| m == self.host.mode)
            .unwrap_or(0);
        if ui.stepper(s.next(sp(36)), "Mode", &mut mode, &mode_names) {
            self.host.set_mode(GameMode::ALL[mode]);
        }
        // A Siege has a clock where the others have a tempo, and its war
        // chest and holdings settle the victory: no Victory row.
        if self.host.mode == GameMode::Siege {
            let names = SiegeClock::ALL.map(SiegeClock::name);
            let mut at = SiegeClock::ALL
                .iter()
                .position(|&c| c == self.host.siege_clock)
                .unwrap_or(0);
            if ui.stepper(s.next(sp(36)), "Siege clock", &mut at, &names) {
                self.host.siege_clock = SiegeClock::ALL[at];
            }
            // The fortress is laid on a map without its own works.
            if fortress {
                let names = SiegeFortress::ALL.map(SiegeFortress::name);
                let mut at = SiegeFortress::ALL
                    .iter()
                    .position(|&f| f == self.host.siege_fortress)
                    .unwrap_or(0);
                if ui.stepper(s.next(sp(36)), "Fortress", &mut at, &names) {
                    self.host.siege_fortress = SiegeFortress::ALL[at];
                }
            }
            let mut both = usize::from(self.host.play_both);
            if ui.stepper(s.next(sp(36)), "Play both sides", &mut both, &["Off", "On"]) {
                self.host.play_both = both == 1;
            }
        } else {
            let tempo_names: Vec<&str> = Tempo::ALL.iter().map(|t| t.name()).collect();
            let mut tempo = Tempo::ALL
                .iter()
                .position(|&t| t == self.host.tempo)
                .unwrap_or(0);
            if ui.stepper(s.next(sp(36)), "Tempo", &mut tempo, &tempo_names) {
                self.host.tempo = Tempo::ALL[tempo];
            }
            let victory_names: Vec<&str> = Victory::ALL.iter().map(|v| v.name()).collect();
            let mut victory = Victory::ALL
                .iter()
                .position(|&v| v == self.host.victory)
                .unwrap_or(0);
            if ui.stepper(s.next(sp(36)), "Victory", &mut victory, &victory_names) {
                self.host.victory = Victory::ALL[victory];
            }
        }
        s.w = card_w;
        let mut password = std::mem::take(&mut self.host_password);
        ui.text_field(s.next(sp(36)), &mut password, 24, "Password (optional)");
        self.host_password = password;
        // A Field Battle map is made for the players in it; the card can't
        // know yet, so it shows the size two players get.
        let key = preview_key(&self.host, 2);
        self.draw_map_preview(ui, preview_r, key);
        s.skip(sp(8));
        let host_btn = Rect::new(s.x, panel.bottom() - sp(64) - 60, card_w, 52);
        if ui.button(host_btn, "Host", ButtonStyle::Primary, true) {
            let me = self.profile();
            match self.net.host(&me, self.host.clone(), &self.host_password) {
                Ok(()) => {
                    // The computer players of the last lobby take their
                    // places again.
                    if let Some(memory) = &self.settings.host {
                        memory.seat(&mut self.net);
                    }
                    self.go(ui, Screen::Lobby);
                }
                Err(e) => self.message = Some((e.to_string(), true)),
            }
        }

        // Join card.
        let mut s = Stack {
            x: panel.x + 48 + card_w,
            y: top,
            w: card_w,
            gap: sp(12),
        };
        ui.label(s.x, s.y, 2, theme::MADDER_INK, "Join a game");
        s.skip(sp(40));
        ui.label(s.x, s.y, 1, theme::INK_MUTED, "Games on your network:");
        s.skip(sp(24));
        let list = Rect::new(s.x, s.y, s.w, sp(112));
        ui.draw.rect(list, theme::FIELD_CLOTH);
        ui.draw.border(list, 2, theme::EDGE);
        let games: Vec<_> = self.net.discovered().to_vec();
        if games.is_empty() {
            ui.label_centered(list, 1, theme::DISABLED_INK, "No games found yet");
        }
        const LISTED: usize = 3;
        for (i, g) in games.iter().take(LISTED).enumerate() {
            let row = Rect::new(
                list.x + 4,
                list.y + 4 + i as i32 * sp(34),
                list.w - 8,
                sp(30),
            );
            if ui.row(
                row,
                self.selected_game.as_deref() == Some(g.address.as_str()),
            ) {
                self.selected_game = Some(g.address.clone());
            }
            let text = format!(
                "{}  {}  {}/{}{}{}",
                g.host,
                g.map,
                g.players,
                g.max_players,
                if g.saved {
                    "  (saved match)"
                } else if g.playing {
                    "  (in progress)"
                } else {
                    ""
                },
                if g.locked { "  (password)" } else { "" }
            );
            let ty = row.y + (row.h - 16) / 2;
            ui.label(row.x + 8, ty, 1, theme::INK, &fit(&text, 1, row.w - 96));
            if !crate::lobby::plays_with(&g.version, &self.version) {
                ui.label_right(row.right() - 8, ty, 1, theme::BAD_INK, &g.version);
            }
        }
        // Games come and go while the player types: the fields below keep
        // the same ids whatever the list shows.
        ui.reserve_ids(LISTED - games.len().min(LISTED));
        s.y = list.bottom() + sp(14);
        let mut address = std::mem::take(&mut self.address);
        if ui.text_field(s.next(sp(36)), &mut address, 40, "Address or join code") {
            self.selected_game = None;
        }
        self.address = address;
        let mut password = std::mem::take(&mut self.join_password);
        ui.text_field(
            s.next(sp(36)),
            &mut password,
            24,
            "Password, if the host set one",
        );
        self.join_password = password;
        let join_btn = Rect::new(s.x, panel.bottom() - sp(64) - 60, card_w, 52);
        // A game that has gone, or fallen off the rows shown, is no longer
        // picked: it would come back unseen if it reappeared.
        let shown = |a: &String| games.iter().take(LISTED).any(|g| &g.address == a);
        if self.selected_game.as_ref().is_some_and(|a| !shown(a)) {
            self.selected_game = None;
        }
        // A game listed without a password is joined without one, whatever
        // is left in the box.
        let picked = self
            .selected_game
            .as_ref()
            .and_then(|a| games.iter().find(|g| &g.address == a));
        let (target, password) = match picked {
            Some(g) if !g.locked => (g.address.clone(), ""),
            Some(g) => (g.address.clone(), self.join_password.as_str()),
            None => (self.address.trim().to_string(), self.join_password.as_str()),
        };
        // After a crash or a restart: back to the last game joined, without
        // finding it again (its password, if any, still goes in the box).
        let last = self.settings.last_game.clone();
        let (join_btn, rejoin_btn) = if last.is_empty() {
            (join_btn, None)
        } else {
            let half = (join_btn.w - 12) / 2;
            (
                Rect::new(join_btn.x, join_btn.y, half, join_btn.h),
                Some(Rect::new(
                    join_btn.right() - half,
                    join_btn.y,
                    half,
                    join_btn.h,
                )),
            )
        };
        // The footer's error box takes these hints' places while it shows.
        if self.message.is_none() {
            if target.is_empty() {
                let hint = "Pick a game above, or type its address.";
                for (i, line) in wrap(hint, 1, join_btn.w).iter().take(2).enumerate() {
                    let y = join_btn.bottom() + 8 + i as i32 * 16;
                    ui.label(join_btn.x, y, 1, theme::INK_MUTED, line);
                }
            }
            if let Some(r) = rejoin_btn {
                let to = fit(&last, 1, r.w);
                ui.label(r.x, r.bottom() + 8, 1, theme::INK_MUTED, &to);
            }
        }
        let mut join_to = None;
        if ui.button(join_btn, "Join", ButtonStyle::Normal, !target.is_empty()) {
            join_to = Some((target, password.to_string()));
        }
        if let Some(r) = rejoin_btn
            && ui.button(r, "Rejoin", ButtonStyle::Normal, true)
        {
            join_to = Some((last.clone(), self.join_password.clone()));
        }
        if let Some((target, password)) = join_to {
            let mut me = self.profile();
            if self.settings.last_game == target {
                // For the host it came from only.
                me.pass = u128::from_str_radix(&self.settings.last_pass, 16).unwrap_or(0);
            }
            match self.net.join(&me, &target, &password) {
                Ok(()) => {
                    if self.settings.last_game != target {
                        self.settings.last_game = target;
                        self.settings.last_pass.clear();
                        self.save_settings();
                    }
                    self.go(ui, Screen::Lobby);
                }
                Err(e) => self.message = Some((e.to_string(), true)),
            }
        }

        // Footer: Back, and beside it why hosting or joining failed, on a
        // light box of its own clear of the Host and Join buttons.
        let back = Rect::new(panel.x + 24, panel.bottom() - 52, 140, 44);
        if let Some((text, is_error)) = &self.message {
            let color = if *is_error {
                theme::BAD_INK
            } else {
                theme::GOOD_INK
            };
            let note = Rect::new(
                back.right() + 16,
                back.y,
                panel.right() - 24 - back.right() - 16,
                back.h,
            );
            ui.draw.rect(note, theme::FIELD_CLOTH);
            ui.draw.border(note, 1, color);
            let room = note.w - 16;
            // Two lines at most, broken at spaces.
            let mut lines = wrap(text, 1, room);
            if lines.len() > 2 {
                lines[1] = fit(&lines[1..].join(" "), 1, room);
                lines.truncate(2);
            }
            let top = note.y + (note.h - lines.len() as i32 * 18 + 2) / 2;
            for (i, line) in lines.iter().enumerate() {
                ui.label(note.x + 8, top + i as i32 * 18, 1, color, line);
            }
        }
        if ui.button(back, "Back", ButtonStyle::Normal, true) || escape {
            self.go(ui, Screen::Main);
        }
        MenuAction::None
    }

    /// A one-on-one Conquest match for practice: this player as `faction`
    /// against a computer player at `ai_level`, on Ribcage Pass (The Four
    /// Teeth for the Concord) in clear
    /// noon light (so a lesson is the same every time).
    pub(super) fn practice_start(
        &self,
        faction: Faction,
        foe: Faction,
        ai_level: u8,
    ) -> MatchStart {
        let mut settings = LobbySettings::default();
        settings.set_mode(GameMode::Conquest);
        // The Concord's caravans need a hamlet to trade with: The Four Teeth
        // has them, Ribcage Pass does not.
        settings.map = usize::from(faction == Faction::CarrionConcord);
        settings.map_size = MapSize::Small;
        settings.time_of_day = TimeOfDay::Noon;
        settings.weather = WeatherSetting::Fair;
        settings.seasons = YearSetting::Off;
        settings.titan_events = false;
        let mut me = Slot::open(0);
        me.kind = SlotKind::Human;
        me.name.clone_from(&self.settings.player_name);
        me.faction = faction;
        me.color = self.settings.player_color % COLORS;
        me.team = 0;
        me.ready = true;
        me.version.clone_from(&self.version);
        let mut ai = Slot::open(1);
        ai.kind = SlotKind::Ai;
        ai.name = "Computer".into();
        ai.faction = foe;
        ai.color = (me.color + 1) % COLORS;
        ai.team = 1;
        ai.ready = true;
        ai.version.clone_from(&self.version);
        ai.ai_level = ai_level;
        MatchStart {
            settings,
            players: vec![me, ai],
            local_player: 0,
            seed: None,
            id: 0,
        }
    }

    /// One more match has been started, for the contextual hints that end
    /// after the first few ([`crate::settings::HINT_MATCHES`]); saved at once.
    pub fn count_match_for_hints(&mut self) {
        self.settings.hint_matches = self.settings.hint_matches.saturating_add(1);
        self.save_settings();
    }
}
