//! The online lobby's screen.

use crate::draw::{LINE_H, Rect, fit, text_width, wrap};
use crate::lobby::{
    AI_LEVELS, Budget, Faction, FogSetting, GameMode, LobbySettings, MAX_PLAYERS, MapSize, Network,
    OnDrop, SiegeClock, SiegeFortress, SlotEdit, SlotKind, Tempo, TimeOfDay, Victory,
    WeatherSetting, YearSetting, army_points, fresh_map_seed, map_code, maps_for, team_color,
    thousands,
};
use crate::menu::army_page::army_summary;
use crate::menu::{Menu, MenuAction, Screen, centered, preview_key};
use crate::omens::OmenSetting;
use crate::remember::HostMemory;
use crate::ui::{ButtonStyle, Ui, theme};

/// One team for each lobby slot.
const TEAM_NAMES: [&str; MAX_PLAYERS] =
    ["Team 1", "Team 2", "Team 3", "Team 4", "Team 5", "Team 6"];

/// A Siege's teams: the attackers, then every other team defends.
const SIEGE_TEAM_NAMES: [&str; MAX_PLAYERS] = [
    "Attackers",
    "Defenders",
    "Defenders",
    "Defenders",
    "Defenders",
    "Defenders",
];

/// The team names a lobby shows for `mode`.
pub(super) fn team_names(mode: GameMode) -> &'static [&'static str; MAX_PLAYERS] {
    if mode == GameMode::Siege {
        &SIEGE_TEAM_NAMES
    } else {
        &TEAM_NAMES
    }
}

/// The faction and team steppers of a lobby row: wide enough for every name
/// between their arrows (36 pixels each).
pub(super) const FACTION_W: i32 = 180;

pub(super) const TEAM_W: i32 = 140;

/// "Off", "On" or "On: round 2": what the lobby says of Play both sides.
fn both_sides_name(settings: &LobbySettings) -> &'static str {
    match (settings.play_both, settings.round()) {
        (false, _) => "Off",
        (true, 2) => "On: round 2",
        (true, _) => "On",
    }
}

/// The match's rules in one line, for a guest.
fn rules_summary(s: &LobbySettings) -> String {
    let mut parts = vec![s.mode.name().to_string(), s.map_name().to_string()];
    if s.has_map_size() {
        parts.push(format!("{} map", s.map_size.name()));
    }
    let on_off = |on: bool| if on { "on" } else { "off" };
    match s.mode {
        GameMode::Conquest => {
            parts.push(format!("Tempo: {}", s.tempo.name()));
            parts.push(format!("Victory: {}", s.victory.name()));
            parts.push(format!("Seasons: {}", s.seasons.name()));
            parts.push(format!("Titan Events: {}", on_off(s.titan_events)));
            parts.push(format!("Gut Fog: {}", s.gut_fog.name()));
            if s.omen != OmenSetting::None {
                parts.push(format!("Omen: {}", s.omen.name()));
            }
        }
        GameMode::FieldBattle => {
            parts.push(format!("Points: {}", thousands(s.budget.points())));
            parts.push(format!(
                "Champions before AI battles: {}",
                on_off(s.champions)
            ));
        }
        GameMode::Siege => {
            parts.push(format!("Clock: {}", s.siege_clock.name()));
            if crate::lobby::story_map(s.map).is_none() {
                parts.push(format!("Fortress: {}", s.siege_fortress.name()));
            }
            parts.push(format!("Play both sides: {}", both_sides_name(s)));
        }
    }
    parts.push(format!("On drop: {}", s.on_drop.name()));
    parts.join(" · ")
}

/// Width of the lobby's "Time of day" stepper.
const TIME_OF_DAY_W: i32 = 264;

/// How wide the time of day and the weather are, at most, when the lobby's
/// map strip is a single row and they share it with the map code.
const SKY_NARROW_W: i32 = 200;

/// Width of the lobby's box for the map code.
const CODE_BOX_W: i32 = 180;

/// The lowest a player's row gets, in pixels: a button and its edges.
pub(super) const LEAST_ROW: i32 = 32;

/// How tall the lobby's player rows are and how big the map picture is
/// (its side in pixels, 0 for none), on a screen `screen_h` tall at scale
/// `k`. The picture gets 96 pixels (scaled) when there is room; the rows
/// give up a little height first, then the picture gets smaller, and on a
/// short screen the picture goes and only the map code row remains, with
/// rows as low as [`LEAST_ROW`].
pub(super) fn lobby_sizes(screen_h: i32, k: f32) -> (i32, i32) {
    let sp = |n: i32| (n as f32 * k).round() as i32;
    let avail = screen_h - 24;
    // Everything but the rows and the map strip: header, settings, gaps
    // and the footer.
    let fixed = sp(64 + 36 + 20 + 4) + 124;
    let (full_row, min_row, gap) = (sp(56), sp(48), sp(6));
    let total = |row: i32, strip: i32| fixed + strip + MAX_PLAYERS as i32 * (row + gap);
    let code_row = sp(36);
    // The tallest rows that fit under a strip `strip` tall.
    let rows_for = |strip: i32, least: i32| {
        let over = (total(full_row, strip) - avail).max(0);
        let give = (over + MAX_PLAYERS as i32 - 1) / MAX_PLAYERS as i32;
        (full_row - give).max(least)
    };
    let want = sp(96);
    let row = rows_for(want, min_row);
    let side = want - (total(row, want) - avail).max(0);
    if side >= sp(64) {
        (row, side)
    } else {
        (rows_for(code_row, LEAST_ROW), 0)
    }
}

impl<N: Network> Menu<N> {
    pub(super) fn lobby_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let Some(lobby) = self.net.lobby().cloned() else {
            self.go(ui, Screen::Play);
            return MenuAction::None;
        };
        let Some(me) = lobby.slots.get(lobby.local_slot) else {
            self.go(ui, Screen::Play);
            return MenuAction::None;
        };
        if lobby.is_host {
            self.remember_lobby();
        }
        let k = (ui.screen.1 as f32 / 720.0).clamp(0.72, 1.0);
        let sp = |n: i32| (n as f32 * k).round() as i32;
        // Header and settings, the map's picture and code, one row per lobby
        // slot, then the footer (three lines of text and the buttons, which
        // keep a fixed pixel size).
        let (row_h, preview_side) = lobby_sizes(ui.screen.1, k);
        let strip_h = preview_side.max(sp(36));
        let row_gap = sp(6);
        let rows_h = MAX_PLAYERS as i32 * (row_h + row_gap);
        let panel = centered(
            ui.screen,
            880,
            sp(64 + 36 + 20 + 4) + strip_h + rows_h + 124,
        );
        ui.panel(panel);
        ui.header(panel, "Lobby", "");
        // Match settings: the host edits, everyone sees.
        let mut settings = lobby.settings.clone();
        let col_w = (panel.w - 48 - 36) / 4;
        let y = panel.y + sp(64);
        let slot_rect = |i: i32| Rect::new(panel.x + 24 + i * (col_w + 12), y, col_w, sp(36));
        // How big the map is has no room in the four columns: it sits in
        // the header, between the title and the build, clear of them
        // (a shipped Conquest map has its own size, and no Size).
        let sized = settings.has_map_size();
        const HEADING: &str = "Match rules";
        ui.label(panel.x + 164, panel.y + 24, 1, theme::MADDER_INK, HEADING);
        let after = panel.x + 164 + text_width(HEADING, 1) + 12;
        let conquest = settings.mode == GameMode::Conquest;
        let size_w = if conquest { 164 } else { 200 };
        let size_r = Rect::new(after, panel.y + 14, size_w, sp(36));
        let omen_x = if sized { size_r.right() + 12 } else { after };
        let omen_r = Rect::new(omen_x, size_r.y, 205, size_r.h);
        // The header's right end: the host (whom the rows below show too,
        // so not in a Conquest match, which has its Omen there) and the
        // build, as much of it as there is room for.
        let mut build = format!("Build {}", lobby.host_version);
        if !conquest {
            // A joiner isn't told whose the lobby is: the first in it hosts,
            // but after a saved match that somebody else went on with.
            let host = if lobby.is_host {
                lobby.slots.get(lobby.local_slot)
            } else {
                lobby.slots.iter().find(|s| s.kind == SlotKind::Human)
            };
            build = format!("Host: {}   {build}", host.map_or("", |s| s.name.as_str()));
        }
        let from = if conquest { omen_r } else { size_r }.right() + 12;
        let end = panel.right() - 24;
        let build = fit(&build, 1, end - from);
        ui.label_right(end, panel.y + 24, 1, theme::INK_MUTED, &build);
        // The footer, after Leave: a Field Battle has Army, then whether
        // champions may duel before a battle with a computer player. A
        // Conquest match has no Army, and which victories count and how
        // fast its seasons turn take the room.
        let start = Rect::new(panel.right() - 24 - 200, panel.bottom() - 56, 200, 48);
        let footer = |x: i32, w: i32| {
            let w = w.min(start.x - 8 - (panel.x + x));
            Rect::new(panel.x + x, panel.bottom() - 52, w, 44)
        };
        // A Conquest match has four settings there, in two rows of two
        // half-height steppers: Victory and Seasons over Titan Events and
        // Gut Fog.
        let half_w = 234.min((start.x - 8 - (panel.x + 172) - 8) / 2);
        let half = |col: i32, row: i32| {
            Rect::new(
                panel.x + 172 + col * (half_w + 8),
                panel.bottom() - 52 + row * 23,
                half_w,
                21,
            )
        };
        let (victory_r, champions_r) = if settings.mode == GameMode::Conquest {
            (half(0, 0), half(1, 0))
        } else {
            (footer(172, 0), footer(24 + 148 + 140 + 12, 320))
        };
        let (titan_r, fog_r) = (half(0, 1), half(1, 1));
        // A Siege has no Army or Victory there: the room after Leave holds
        // the Fortress, on a map without its own works.
        let fortress_r = footer(172, 140);
        let fortress =
            settings.mode == GameMode::Siege && crate::lobby::story_map(settings.map).is_none();
        const CHAMPIONS: &str = "Champions before AI battles";
        let mut changed = false;
        if lobby.is_host {
            let mut map = settings.map;
            // Only the map's name: its column is too narrow for "Map: " and
            // the longer names too.
            if ui.stepper(slot_rect(0), "", &mut map, maps_for(settings.mode)) {
                settings.map = map;
                changed = true;
            }
            let mode_names = GameMode::ALL.map(GameMode::name);
            let mut mode = GameMode::ALL
                .iter()
                .position(|&m| m == settings.mode)
                .unwrap_or(0);
            if ui.stepper(slot_rect(1), "Mode", &mut mode, &mode_names) {
                settings.set_mode(GameMode::ALL[mode]);
                changed = true;
            }
            // Tempo is for Conquest; a Field Battle has a points budget and
            // a Siege a clock (its war chest replaces the starting stores).
            if settings.mode == GameMode::Siege {
                let names = SiegeClock::ALL.map(SiegeClock::name);
                let mut at = SiegeClock::ALL
                    .iter()
                    .position(|&c| c == settings.siege_clock)
                    .unwrap_or(0);
                if ui.stepper(slot_rect(2), "Clock", &mut at, &names) {
                    settings.siege_clock = SiegeClock::ALL[at];
                    changed = true;
                }
            } else if settings.mode == GameMode::FieldBattle {
                let names = Budget::ALL.map(|b| thousands(b.points()));
                let names = names.each_ref().map(String::as_str);
                let mut budget = Budget::ALL
                    .iter()
                    .position(|&b| b == settings.budget)
                    .unwrap_or(0);
                if ui.stepper(slot_rect(2), "Points", &mut budget, &names) {
                    settings.budget = Budget::ALL[budget];
                    changed = true;
                }
            } else {
                let tempo_names: Vec<&str> = Tempo::ALL.iter().map(|t| t.name()).collect();
                let mut tempo = Tempo::ALL
                    .iter()
                    .position(|&t| t == settings.tempo)
                    .unwrap_or(0);
                if ui.stepper(slot_rect(2), "Tempo", &mut tempo, &tempo_names) {
                    settings.tempo = Tempo::ALL[tempo];
                    changed = true;
                }
            }
            let drop_names: Vec<&str> = OnDrop::ALL.iter().map(|d| d.name()).collect();
            let mut on_drop = OnDrop::ALL
                .iter()
                .position(|&d| d == settings.on_drop)
                .unwrap_or(0);
            if ui.stepper(slot_rect(3), "On drop", &mut on_drop, &drop_names) {
                settings.on_drop = OnDrop::ALL[on_drop];
                changed = true;
            }
            if fortress {
                let names = SiegeFortress::ALL.map(SiegeFortress::name);
                let mut at = SiegeFortress::ALL
                    .iter()
                    .position(|&f| f == settings.siege_fortress)
                    .unwrap_or(0);
                if ui.stepper(fortress_r, "Fortress", &mut at, &names) {
                    settings.siege_fortress = SiegeFortress::ALL[at];
                    changed = true;
                }
            }
            if settings.mode == GameMode::Conquest {
                let names: Vec<&str> = Victory::ALL.iter().map(|v| v.name()).collect();
                let mut victory = Victory::ALL
                    .iter()
                    .position(|&v| v == settings.victory)
                    .unwrap_or(0);
                if ui.stepper(victory_r, "Victory", &mut victory, &names) {
                    settings.victory = Victory::ALL[victory];
                    changed = true;
                }
            }
            if sized {
                let names = MapSize::ALL.map(MapSize::name);
                let mut size = MapSize::ALL
                    .iter()
                    .position(|&z| z == settings.map_size)
                    .unwrap_or(0);
                if ui.stepper(size_r, "Size", &mut size, &names) {
                    settings.map_size = MapSize::ALL[size];
                    changed = true;
                }
            }
            if settings.mode == GameMode::Conquest {
                let names = YearSetting::ALL.map(YearSetting::name);
                let mut at = YearSetting::ALL
                    .iter()
                    .position(|&y| y == settings.seasons)
                    .unwrap_or(0);
                if ui.stepper(champions_r, "Seasons", &mut at, &names) {
                    settings.seasons = YearSetting::ALL[at];
                    changed = true;
                }
                let names = OmenSetting::ALL.map(OmenSetting::name);
                let mut at = OmenSetting::ALL
                    .iter()
                    .position(|&o| o == settings.omen)
                    .unwrap_or(0);
                if ui.stepper(omen_r, "Omen", &mut at, &names) {
                    settings.omen = OmenSetting::ALL[at];
                    changed = true;
                }
                let mut on = usize::from(!settings.titan_events);
                if ui.stepper(titan_r, "Titan Events", &mut on, &["On", "Off"]) {
                    settings.titan_events = on == 0;
                    changed = true;
                }
                let names = FogSetting::ALL.map(FogSetting::name);
                let mut at = FogSetting::ALL
                    .iter()
                    .position(|&f| f == settings.gut_fog)
                    .unwrap_or(0);
                if ui.stepper(fog_r, "Gut Fog", &mut at, &names) {
                    settings.gut_fog = FogSetting::ALL[at];
                    changed = true;
                }
            } else if settings.mode == GameMode::Siege {
                // A Siege has no champions' duels: the room holds Play both
                // sides, and says when round 2 is on.
                let mut on = usize::from(settings.play_both);
                let label = if settings.round() == 2 {
                    "Both sides, round 2"
                } else {
                    "Play both sides"
                };
                if ui.stepper(champions_r, label, &mut on, &["Off", "On"]) {
                    settings.play_both = on == 1;
                    changed = true;
                }
            } else {
                changed |= ui.toggle(champions_r, CHAMPIONS, &mut settings.champions);
            }
        } else {
            // Guests read the rules as one summary.
            let room = panel.w - 48;
            let row = Rect::new(panel.x + 24, y, room, sp(36));
            for (i, line) in wrap(&rules_summary(&settings), 1, room)
                .iter()
                .take(2)
                .enumerate()
            {
                ui.label(row.x, row.y + i as i32 * LINE_H + 2, 1, theme::INK, line);
            }
        }

        // The map: its picture (when there is room), its name and its code.
        // The host can ask for a new map or type in a code; everyone sees
        // the code.
        let strip = Rect::new(panel.x + 24, y + sp(36) + sp(10), panel.w - 48, strip_h);
        let (mut x, mut w) = (strip.x, strip.w);
        if preview_side > 0 {
            let occupied = lobby.slots.iter().filter(|s| s.occupied()).count();
            let picture = Rect::new(strip.x, strip.y, preview_side, preview_side);
            let key = preview_key(&settings, occupied);
            self.draw_map_preview(ui, picture, key);
            (x, w) = (strip.x + preview_side + 16, strip.w - preview_side - 16);
            let name = settings.map_name();
            // The time of day has the name row's right end.
            let sky = if strip_h >= 2 * sp(36) + sp(4) {
                TIME_OF_DAY_W
            } else {
                2 * SKY_NARROW_W + 8
            };
            // Big letters, or small ones for a name too long for them
            // ("Measured: Random").
            let name_room = (w - sky - 16).max(0);
            if text_width(name, 2) <= name_room {
                ui.label(x, strip.y, 2, theme::INK, name);
            } else {
                ui.label(x, strip.y + 4, 1, theme::INK, &fit(name, 1, name_room));
            }
            // The red squares on the picture, said once, if there is room
            // over the map code's row.
            if strip.y + 38 + 14 <= strip.bottom() - sp(36) {
                // An Omen says what it does in the place of that.
                let omen = settings.omen_in_play().brief();
                let hint = if !omen.is_empty() {
                    omen
                } else if crate::lobby::story_map(settings.map).is_some()
                    && settings.mode == GameMode::Siege
                {
                    "The map sets the camps and the keep."
                } else {
                    "Red squares are the start positions."
                };
                ui.label(x, strip.y + 38, 1, theme::INK_MUTED, hint);
                // A launch map or a Siege map says what it is, in the rows
                // above the map code that have room for it.
                if let Some(blurb) = crate::lobby::map_blurb(settings.mode, settings.map) {
                    let top = strip.y + 58;
                    let rows = ((strip.bottom() - sp(36) - top) / 16).max(0) as usize;
                    let room = (w - sky - 16).max(64);
                    for (k, line) in wrap(blurb, 1, room).iter().take(rows).enumerate() {
                        ui.label(x, top + 16 * k as i32, 1, theme::INK_MUTED, line);
                    }
                }
            }
        }
        // The light the match is played in: the host picks, everyone sees.
        // Two rows: the time of day over the weather at the strip's right
        // end, the weather on the map code's row. One row (a short screen,
        // no picture): both narrower, side by side at the code row's end.
        let two_rows = strip_h >= 2 * sp(36) + sp(4);
        let field_x = x + text_width("Map code", 1) + 8;
        let code_end = field_x + CODE_BOX_W + 8 + 52 + 8 + 96;
        let sky_w = if two_rows {
            TIME_OF_DAY_W
        } else {
            SKY_NARROW_W.min((strip.right() - code_end) / 2 - 8)
        };
        let time_r = Rect::new(strip.right() - sky_w, strip.y, sky_w, sp(36));
        let weather_r = if two_rows {
            Rect::new(time_r.x, strip.bottom() - sp(36), sky_w, sp(36))
        } else {
            Rect::new(time_r.x - sky_w - 8, strip.y, sky_w, sp(36))
        };
        // Short labels when narrow: the values say what they are.
        let (time_label, weather_label) = if two_rows {
            ("Time of day", "Weather")
        } else {
            ("", "Sky")
        };
        // A map code note takes the code row's right end while it shows,
        // over the steppers that share that row. A note about another map
        // (New map was pressed under it last frame) is gone: the code box
        // below would drop it before drawing, and the steppers must show.
        if self.code_for != Some(settings.map_seed) {
            self.code_note = None;
        }
        let noting = lobby.is_host && self.code_note.is_some();
        if noting && !two_rows {
        } else if lobby.is_host {
            let names = TimeOfDay::ALL.map(TimeOfDay::name);
            let mut at = TimeOfDay::ALL
                .iter()
                .position(|&t| t == settings.time_of_day)
                .unwrap_or(0);
            if ui.stepper(time_r, time_label, &mut at, &names) {
                settings.time_of_day = TimeOfDay::ALL[at];
                changed = true;
            }
        } else {
            let text = format!("Time of day: {}", settings.time_of_day.name());
            ui.label_centered(time_r, 1, theme::INK, &text);
        }
        if noting {
        } else if lobby.is_host {
            let names = WeatherSetting::ALL.map(WeatherSetting::name);
            let mut at = WeatherSetting::ALL
                .iter()
                .position(|&t| t == settings.weather)
                .unwrap_or(0);
            if ui.stepper(weather_r, weather_label, &mut at, &names) {
                settings.weather = WeatherSetting::ALL[at];
                changed = true;
            }
        } else {
            let text = format!("Weather: {}", settings.weather.name());
            ui.label_centered(weather_r, 1, theme::INK, &text);
        }
        let code_r = Rect::new(x, strip.bottom() - sp(36), w, sp(36));
        let text_y = code_r.y + (code_r.h - 16) / 2;
        ui.label(code_r.x, text_y, 1, theme::INK_MUTED, "Map code");
        if lobby.is_host {
            let field = Rect::new(field_x, code_r.y, CODE_BOX_W, code_r.h);
            let use_r = Rect::new(field.right() + 8, code_r.y, 52, code_r.h);
            let new_r = Rect::new(use_r.right() + 8, code_r.y, 96, code_r.h);
            if let Some(seed) = self.code_box(ui, field, use_r, settings.map_seed) {
                settings.map_seed = seed;
                changed = true;
            }
            if ui.button(new_r, "New map", ButtonStyle::Normal, true) {
                settings.map_seed = fresh_map_seed();
                changed = true;
            }
            if let Some(note) = self.code_note {
                let note_x = new_r.right() + 12;
                // The row's right end is the note's while it shows.
                let end = code_r.right();
                ui.label(
                    note_x,
                    text_y,
                    1,
                    theme::BAD_INK,
                    &fit(note, 1, end - note_x),
                );
            }
        } else {
            let code = map_code(settings.map_seed);
            let scale = if code_r.h >= 32 { 2 } else { 1 };
            let code_y = code_r.y + (code_r.h - 16 * scale) / 2;
            ui.label(field_x, code_y, scale, theme::INK, &code);
        }
        if changed {
            self.net.edit_settings(settings);
        }

        // Player rows.
        let rows_top = strip.bottom() + sp(10);
        for (i, slot) in lobby.slots.iter().enumerate() {
            let row = Rect::new(
                panel.x + 24,
                rows_top + i as i32 * (row_h + row_gap),
                panel.w - 48,
                row_h,
            );
            ui.draw.rect(row, theme::CLOTH);
            let is_me = i == lobby.local_slot;
            let swatch_sz = row_h - 16;
            let swatch = Rect::new(row.x + 8, row.y + 8, swatch_sz, swatch_sz);
            let [r, g, b] = team_color(slot.color, self.settings.colorblind_palette).1;
            let editable =
                slot.occupied() && (is_me || (lobby.is_host && slot.kind == SlotKind::Ai));
            if !slot.occupied() {
                ui.draw.rect(swatch, theme::CLOTH_OFF);
            } else if ui.swatch(swatch, [r, g, b, 255], editable) {
                self.net.edit_slot(i, SlotEdit::Color(slot.color + 1));
            }
            let text_y = row.y + (row.h - 16) / 2;
            let name_x = swatch.right() + 12;
            if !slot.occupied() {
                ui.label(name_x, text_y, 1, theme::DISABLED_INK, "Open slot");
                if lobby.is_host
                    && ui.button(
                        Rect::new(row.right() - 148, row.y + 8, 140, row_h - 16),
                        "Add AI",
                        ButtonStyle::Normal,
                        true,
                    )
                {
                    self.net.edit_slot(i, SlotEdit::Kind(SlotKind::Ai));
                }
                continue;
            }
            let you = if is_me { " (you)" } else { "" };
            ui.label(
                name_x,
                text_y,
                1,
                theme::INK,
                &fit(&format!("{}{you}", slot.name), 1, row.x + 242 - name_x),
            );
            let ctl_h = row_h - 16;
            let faction_r = Rect::new(row.x + 250, row.y + 8, FACTION_W, ctl_h);
            let team_r = Rect::new(faction_r.right() + 8, row.y + 8, TEAM_W, ctl_h);
            let status_r = Rect::new(
                team_r.right() + 8,
                row.y + 8,
                row.right() - team_r.right() - 16,
                ctl_h,
            );
            if editable {
                let names: Vec<&str> = Faction::ALL.iter().map(|f| f.name()).collect();
                let mut fi = slot.faction.index();
                if ui.stepper(faction_r, "", &mut fi, &names) {
                    self.net.edit_slot(i, SlotEdit::Faction(Faction::ALL[fi]));
                }
                let mut ti = slot.team as usize;
                if ui.stepper(team_r, "", &mut ti, team_names(lobby.settings.mode)) {
                    self.net.edit_slot(i, SlotEdit::Team(ti as u8));
                }
            } else {
                ui.label_centered(faction_r, 1, theme::INK, slot.faction.name());
                let team = team_names(lobby.settings.mode)[usize::from(slot.team) % MAX_PLAYERS];
                ui.label_centered(team_r, 1, theme::INK, team);
            }
            match slot.kind {
                SlotKind::Ai if lobby.is_host => {
                    // How well it plays, and a way to send it home.
                    let remove_w = 80;
                    let level_r =
                        Rect::new(status_r.x, status_r.y, status_r.w - remove_w - 8, ctl_h);
                    let remove_r =
                        Rect::new(status_r.right() - remove_w, status_r.y, remove_w, ctl_h);
                    let mut level = slot.ai_level as usize;
                    if ui.stepper(level_r, "", &mut level, &AI_LEVELS) {
                        self.net.edit_slot(i, SlotEdit::AiLevel(level as u8));
                    }
                    if ui.button(remove_r, "Remove", ButtonStyle::Normal, true) {
                        self.net.edit_slot(i, SlotEdit::Kind(SlotKind::Open));
                    }
                }
                SlotKind::Human if is_me && !lobby.is_host => {
                    let mut ready = slot.ready;
                    if ui.toggle(status_r, "Ready", &mut ready) {
                        self.net.edit_slot(i, SlotEdit::Ready(ready));
                    }
                }
                _ => {
                    let (text, color) = if slot.kind == SlotKind::Human && is_me && lobby.is_host {
                        ("Host", theme::MADDER_INK)
                    } else if slot.kind == SlotKind::Ai {
                        (
                            AI_LEVELS[slot.ai_level as usize % AI_LEVELS.len()],
                            theme::INK_MUTED,
                        )
                    } else if slot.ready {
                        ("Ready", theme::GOOD_INK)
                    } else {
                        ("Not ready", theme::INK_MUTED)
                    };
                    ui.label_centered(status_r, 1, color, text);
                }
            }
        }

        // Footer: why we can't start, plus the faction hint for you.
        let mut hint = format!(
            "{}: {} to play.",
            me.faction.name(),
            crate::lobby::faction_difficulty(me.faction)
        );
        let field_battle = lobby.settings.mode == GameMode::FieldBattle;
        let mut hint_color = theme::INK_MUTED;
        if field_battle {
            let budget = lobby.settings.budget.points();
            let spent = army_points(&self.roster, &me.army);
            hint += &if me.army.is_empty() {
                "   Army: picked for you (Army to build your own).".to_string()
            } else if spent > budget {
                hint_color = theme::BAD_INK;
                format!(
                    "   Army over budget: {}.",
                    army_summary(&me.army, spent, budget)
                )
            } else {
                format!("   Army: {}.", army_summary(&me.army, spent, budget))
            };
        }
        let footer_y = rows_top + rows_h + sp(4);
        ui.label(panel.x + 24, footer_y, 1, hint_color, &hint);
        let blocker = lobby.start_blocker();
        let mismatch = !lobby.version_mismatches().is_empty();
        let todo = if lobby.is_host {
            "Pick the map and rules, add computer players, then press Start."
        } else {
            "Pick your faction and colour, then tick Ready."
        };
        ui.label(panel.x + 24, footer_y + 22, 1, theme::INK, todo);
        // Why Start is greyed out, right beside it. Or why Start just
        // failed, until a live reason comes up to say why it is greyed out.
        if blocker.is_some() {
            self.message = None;
        }
        let (why, color) = match (&self.message, &blocker) {
            (Some((text, _)), _) => (text.as_str(), theme::BAD_INK),
            (None, Some(why)) if mismatch => (why.as_str(), theme::BAD_INK),
            (None, Some(why)) => (why.as_str(), theme::INK),
            (None, None) => ("Everyone is ready.", theme::GOOD_INK),
        };
        let why = fit(why, 1, panel.w - 48 - text_width(todo, 1) - 24);
        ui.label_right(panel.right() - 24, footer_y + 22, 1, color, &why);
        let mut action = MenuAction::None;
        if let Some((invite, code)) = self.net.invite() {
            // A Copy button for the code, so the host can paste it to
            // friends, then the codes and addresses.
            let copy = Rect::new(panel.x + 24, footer_y + 41, 64, 22);
            let label = match self.copied {
                None => "Copy",
                Some(true) => "Copied",
                Some(false) => "Failed",
            };
            if ui.button(copy, label, ButtonStyle::Normal, true) {
                action = MenuAction::Copy(code.to_string());
            }
            let x = copy.right() + 8;
            let room = panel.right() - 24 - x;
            ui.label(x, footer_y + 44, 1, theme::INK_MUTED, &fit(invite, 1, room));
        }
        let btn_y = panel.bottom() - 52;
        let leave = ui.button(
            Rect::new(panel.x + 24, btn_y, 140, 44),
            "Leave",
            ButtonStyle::Normal,
            true,
        );
        if field_battle
            && ui.button(
                Rect::new(panel.x + 24 + 148, btn_y, 140, 44),
                "Army",
                ButtonStyle::Normal,
                true,
            )
        {
            self.go(ui, Screen::Army);
        }
        if lobby.is_host && ui.button(start, "Start", ButtonStyle::Primary, blocker.is_none()) {
            match self.net.start_match() {
                Ok(start) => action = MenuAction::StartMatch(start),
                Err(e) => self.message = Some((e.to_string(), true)),
            }
        }
        if leave || escape {
            self.net.leave();
            self.go(ui, Screen::Play);
        }
        action
    }

    /// Keep the hosted lobby's rules and computer players for next time.
    fn remember_lobby(&mut self) {
        // (Not a Siege's second round, which is the first's with the sides
        // swapped and its land played.)
        let lobby = (self.net.lobby()).filter(|l| l.settings.first_round.is_none());
        let Some(memory) = lobby.map(HostMemory::of) else {
            return;
        };
        if self.settings.host.as_ref() != Some(&memory) {
            self.host = memory.rules.settings();
            self.settings.host = Some(memory);
            self.save_settings();
        }
    }
}
