//! The Skirmish screen: a Conquest match against the computer from one
//! screen (docs/08-ui-ux.md#menus-and-lobby). It seats the players in a
//! practice lobby and starts it, so the match begins exactly as a lobby's
//! with the same choices would.

use super::{MapPreviewKey, Menu, MenuAction, Screen, Stack, centered, preview_key};
use crate::draw::{
    HEAD, HEADLET, LINE_H, MapPicture, PARTS, PICTURE_SIDE, Rect, fit, text_width, wrap,
};
use crate::lobby::{
    AI_LEVELS, COLORS, CONQUEST_MAPS, DEFAULT_CONQUEST_MAP, Faction, LobbySettings, LocalNetwork,
    MAX_PLAYERS, MapSize, MatchStart, Network, SHIPPED_CONQUEST_MAPS, SlotEdit, SlotKind,
    fresh_map_seed, made_map, map_code,
};
use crate::remember::{SkirmishMemory, hosted_default};
use crate::skin::{PLAIN, Part};
use crate::ui::{ButtonStyle, Ui, theme};

/// The shipped maps' sides in tiles, in the order of [`CONQUEST_MAPS`].
const SHIPPED_TILES: [u32; SHIPPED_CONQUEST_MAPS] = [128, 256];

/// The Conquest settings for map `choice` with `players` players, made
/// from `seed`: a made map takes the smallest size with room for them.
fn settings_for(choice: usize, players: usize, seed: u64) -> LobbySettings {
    let mut s = hosted_default();
    s.map_seed = seed;
    s.map = choice;
    s.map_size = (MapSize::ALL.into_iter())
        .find(|z| z.conquest_players() >= players)
        .unwrap_or(MapSize::Large);
    s
}

/// The most players `choice` holds, at any size.
fn room_on(choice: usize) -> usize {
    let mut s = settings_for(choice, MAX_PLAYERS, 0);
    s.map_size = MapSize::Large;
    s.max_players()
}

/// "448 tiles, up to 6" for a map tile.
fn map_facts(choice: usize, players: usize) -> String {
    let tiles = match SHIPPED_TILES.get(choice) {
        Some(&t) => t,
        None => settings_for(choice, players, 0).conquest_tiles(),
    };
    format!("{tiles} tiles, up to {}", room_on(choice))
}

/// The map remembered, or the default, if it has room; else the default.
fn chosen_map(memory: &SkirmishMemory, players: usize) -> usize {
    let at = (CONQUEST_MAPS.iter())
        .position(|&m| m == memory.map)
        .unwrap_or(DEFAULT_CONQUEST_MAP);
    if room_on(at) >= players {
        at
    } else {
        DEFAULT_CONQUEST_MAP
    }
}

/// The map grid's pictures. A frame shows one live picture, so they share
/// it, each in a part of its own.
pub(super) struct Thumbnails {
    rgba: Vec<u8>,
    /// Which map picture each part holds.
    holds: [Option<u64>; (PARTS * PARTS) as usize],
    /// The picture of them all, until a part changes.
    sheet: Option<MapPicture>,
}

const _: () = assert!(CONQUEST_MAPS.len() <= (PARTS * PARTS) as usize);

impl Default for Thumbnails {
    fn default() -> Self {
        Thumbnails {
            rgba: Vec::new(),
            holds: [None; (PARTS * PARTS) as usize],
            sheet: None,
        }
    }
}

impl Thumbnails {
    /// Hold `picture`, shrunk, in part `cell`.
    fn put(&mut self, cell: usize, picture: &MapPicture) {
        if self.holds[cell] == Some(picture.id) {
            return;
        }
        let (side, parts) = (PICTURE_SIDE as usize, PARTS as usize);
        self.rgba.resize(side * side * 4, 255);
        let part = side / parts;
        let corner = ((cell / parts) * side + cell % parts) * part * 4;
        for y in 0..part {
            for x in 0..part {
                // The mean of the pixels it stands for.
                let mut sum = [0u32; 4];
                for k in 0..parts * parts {
                    let at = (y * parts + k / parts) * side + x * parts + k % parts;
                    for (s, &v) in sum.iter_mut().zip(&picture.rgba[at * 4..at * 4 + 4]) {
                        *s += u32::from(v);
                    }
                }
                let to = corner + (y * side + x) * 4;
                for (v, s) in self.rgba[to..to + 4].iter_mut().zip(sum) {
                    *v = (s / (PARTS * PARTS)) as u8;
                }
            }
        }
        self.holds[cell] = Some(picture.id);
        self.sheet = None;
    }

    fn sheet(&mut self) -> &MapPicture {
        self.sheet
            .get_or_insert_with(|| MapPicture::new(self.rgba.clone()))
    }
}

impl<N: Network> Menu<N> {
    /// The match the Skirmish screen's choices make, through a practice
    /// lobby: `None` if the lobby would not start it.
    pub(super) fn skirmish_start(&self) -> Option<MatchStart> {
        let choice = &self.settings.skirmish;
        let (allies, opponents) = (usize::from(choice.allies), usize::from(choice.opponents));
        let players = 1 + allies + opponents;
        let settings = settings_for(chosen_map(choice, players), players, self.skirmish_seed);
        let me = self.profile();
        let mut lobby = LocalNetwork::new();
        lobby.host(&me, settings, "").ok()?;
        for i in 1..players {
            lobby.edit_slot(i, SlotEdit::Kind(SlotKind::Ai));
            let faction = Faction::ALL[(me.faction.index() + i) % Faction::ALL.len()];
            lobby.edit_slot(i, SlotEdit::Faction(faction));
            lobby.edit_slot(i, SlotEdit::Color((me.color + i as u8) % COLORS));
            // Allies are on your team. Against you, the computer players are
            // one team if you have allies, else everyone for themselves.
            let team = if i <= allies {
                0
            } else if allies > 0 {
                1
            } else {
                i as u8
            };
            lobby.edit_slot(i, SlotEdit::Team(team));
            lobby.edit_slot(i, SlotEdit::AiLevel(choice.level));
        }
        lobby.start_match().ok()
    }

    pub(super) fn skirmish_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let panel = centered(ui.screen, 1100, 690);
        ui.panel(panel);
        ui.header(
            panel,
            "Skirmish",
            "A Conquest match against the computer. Choose below, then begin.",
        );
        let tall = panel.h >= 600;
        let x = panel.x + 24;
        let w = panel.w - 48;
        let gap = 12;
        let mut y = panel.y + if tall { 56 } else { 44 };

        // Your faction: four cards in their dyes.
        let card_w = (w - 3 * gap) / 4;
        let card_h = if tall { 104 } else { 40 };
        for (i, &f) in Faction::ALL.iter().enumerate() {
            let r = Rect::new(x + i as i32 * (card_w + gap), y, card_w, card_h);
            let picked = self.settings.faction == f;
            if ui.row(r, picked) {
                self.settings.faction = f;
            }
            // Their crest, and beside it their name and how they play.
            let side = if tall { 76 } else { r.h - 4 };
            let crest = Rect::new(r.x + 8, r.y + (r.h - side) / 2, side, side);
            ui.draw.sprite(crest, Part::crest(f), PLAIN);
            let left = crest.right() + 6;
            let room = r.right() - 8 - left;
            let line = crate::primers::primer(f).tagline;
            let said = if tall {
                wrap(line, 1, room)
            } else {
                Vec::new()
            };
            let said = &said[..said.len().min(4)];
            let scale = if text_width(f.name(), HEAD) <= room {
                HEAD
            } else {
                HEADLET
            };
            let text_h = 21 + said.len() as i32 * LINE_H;
            let top = r.y + (r.h - text_h) / 2;
            let ink = if picked { theme::LINEN } else { theme::INK };
            ui.label(left, top, scale, theme::GOLD, &fit(f.name(), scale, room));
            for (k, part) in said.iter().enumerate() {
                ui.label(left, top + 21 + k as i32 * LINE_H, 1, ink, part);
            }
        }
        y += card_h + if tall { 14 } else { 8 };

        // Who plays.
        let row_h = if tall { 36 } else { 28 };
        let col_w = (w - 2 * gap) / 3;
        let mut st = Stack {
            x,
            y,
            w: col_w,
            gap: 0,
        };
        let memory = &mut self.settings.skirmish;
        memory.sanitize();
        let most = MAX_PLAYERS - 1;
        let counts: [&str; 5] = ["1", "2", "3", "4", "5"];
        let mut opponents = usize::from(memory.opponents) - 1;
        if ui.stepper(st.next(row_h), "Opponents", &mut opponents, &counts) {
            memory.opponents = opponents as u8 + 1;
        }
        st = Stack {
            x: x + col_w + gap,
            y,
            w: col_w,
            gap: 0,
        };
        let allied: [&str; 5] = ["None", "1", "2", "3", "4"];
        let allied = &allied[..most - usize::from(memory.opponents) + 1];
        let mut allies = usize::from(memory.allies).min(allied.len() - 1);
        ui.stepper(st.next(row_h), "Allies", &mut allies, allied);
        memory.allies = allies as u8;
        let mut level = usize::from(memory.level);
        let level_r = Rect::new(x + 2 * (col_w + gap), y, col_w, row_h);
        if ui.stepper(level_r, "Level", &mut level, &AI_LEVELS) {
            memory.level = level as u8;
        }
        y += row_h + 8;

        let players = 1 + usize::from(memory.opponents) + usize::from(memory.allies);
        let sides = if memory.allies > 0 {
            format!(
                "Your team of {} against {}.",
                1 + memory.allies,
                memory.opponents
            )
        } else if memory.opponents > 1 {
            format!("Free for all: you and {} others.", memory.opponents)
        } else {
            "You against one.".to_string()
        };
        let sides_w = text_width(&sides, 1);
        ui.section(x, y, w - sides_w - 12, "Map");
        ui.label_right(x + w, y, 1, theme::INK, &sides);
        y += LINE_H + 8;

        // The maps: six across, two down.
        let selected = chosen_map(&self.settings.skirmish, players);
        let across = 6;
        let down = CONQUEST_MAPS.len().div_ceil(across) as i32;
        let tile_w = (w - (across as i32 - 1) * 8) / across as i32;
        let text_h = if tall { 2 * LINE_H + 4 } else { LINE_H + 2 };
        let room = panel.bottom() - 64 - y;
        let pic = (room / down - text_h - 14).min(tile_w - 8).max(24);
        let mut missing = None;
        let seed = self.skirmish_seed;
        let key_of = |map: usize| preview_key(&settings_for(map, players, seed), players);
        for (i, &name) in CONQUEST_MAPS.iter().enumerate() {
            let (col, row) = ((i % across) as i32, (i / across) as i32);
            let r = Rect::new(
                x + col * (tile_w + 8),
                y + row * (pic + text_h + 14),
                tile_w,
                pic + text_h + 8,
            );
            let fits = room_on(i) >= players;
            if fits {
                if ui.row(r, i == selected) {
                    self.settings.skirmish.map = name.to_string();
                }
            } else {
                ui.reserve_ids(1);
                ui.draw.rect(r, theme::CLOTH_OFF);
            }
            let key = key_of(i);
            let picture = Rect::new(r.x + (r.w - pic) / 2, r.y + 4, pic, pic);
            // The chosen map is wanted first.
            if !self.draw_map_thumbnail(ui, picture, i, key) && (missing.is_none() || i == selected)
            {
                missing = Some(key);
            }
            let ink = if fits {
                theme::INK
            } else {
                theme::DISABLED_INK
            };
            let title = fit(name, 1, r.w - 8);
            let ty = picture.bottom() + 2;
            ui.label_centered(Rect::new(r.x, ty, r.w, LINE_H), 1, ink, &title);
            if tall {
                let facts = if fits {
                    map_facts(i, players)
                } else {
                    format!("Up to {} players", room_on(i))
                };
                let line = Rect::new(r.x, ty + LINE_H, r.w, LINE_H);
                ui.label_centered(line, 1, theme::INK_MUTED, &fit(&facts, 1, r.w - 4));
            }
        }
        // One map is made at a time: the next one without a picture, and
        // when all have one, the chosen map, so that Start finds it made.
        self.wanted_preview = Some(missing.unwrap_or_else(|| key_of(selected)));

        let back = Rect::new(panel.x + 24, panel.bottom() - 52, 140, 44);
        // Another land for every map made from a seed.
        let new = Rect::new(back.right() + 12, back.y, 120, back.h);
        if ui.button(new, "New map", ButtonStyle::Normal, true) {
            self.skirmish_seed = fresh_map_seed();
        }
        let go = Rect::new(panel.right() - 24 - 240, panel.bottom() - 56, 240, 48);
        let mut action = MenuAction::None;
        if ui.button(go, "Start", ButtonStyle::Primary, true) {
            self.settings.skirmish.map = CONQUEST_MAPS[selected].to_string();
            self.save_settings();
            match self.skirmish_start() {
                Some(start) => action = MenuAction::StartMatch(start),
                None => self.message = Some(("That match cannot start.".into(), true)),
            }
        }
        if let Some((text, _)) = &self.message {
            let room = go.x - new.right() - 32;
            ui.label(
                new.right() + 16,
                back.y + 14,
                1,
                theme::BAD_INK,
                &fit(text, 1, room),
            );
        } else if tall {
            // The land's code, to play it again or share it (Play with
            // friends takes one typed in).
            let note = if made_map(selected) {
                let size = settings_for(selected, players, seed).map_size.name();
                format!("{size} size, map code {}", map_code(seed))
            } else {
                "Destroy the enemy or hold the Titan's Heart.".to_string()
            };
            let room = go.x - new.right() - 32;
            ui.label(
                new.right() + 16,
                back.y + 14,
                1,
                theme::INK_MUTED,
                &fit(&note, 1, room),
            );
        }
        if ui.button(back, "Back", ButtonStyle::Normal, true) || escape {
            self.save_settings();
            self.go(ui, Screen::Main);
        }
        action
    }

    /// A small picture of map `key` in `r`, if the game has made it (kept in
    /// `cell` of the thumbnails); a grey box until then. Returns whether
    /// there was a picture.
    fn draw_map_thumbnail(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        cell: usize,
        key: MapPreviewKey,
    ) -> bool {
        let found = self.previews.iter().find(|p| p.key == key);
        let Some(p) = found else {
            ui.draw.rect(r, theme::FIELD_CLOTH);
            ui.draw.text_centered(r, 1, theme::DISABLED_INK, "...");
            ui.draw.border(r, 1, theme::EDGE);
            return false;
        };
        self.thumbnails.put(cell, &p.picture);
        ui.draw
            .picture_part(r, self.thumbnails.sheet(), cell as u32);
        // Where the sides start.
        for s in &p.starts {
            let x = r.x + (s[0] * r.w as f32) as i32;
            let y = r.y + (s[1] * r.h as f32) as i32;
            if r.inset(3).contains(x, y) {
                ui.draw
                    .rect(Rect::new(x - 3, y - 3, 6, 6), theme::FIELD_CLOTH);
                ui.draw.rect(Rect::new(x - 2, y - 2, 4, 4), theme::MADDER);
            }
        }
        ui.draw.border(r, 1, theme::EDGE);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_map_keeps_to_its_own_part_of_the_sheet() {
        let mut t = Thumbnails::default();
        t.put(0, &MapPicture::plain([10, 20, 30, 255]));
        t.put(6, &MapPicture::plain([90, 80, 70, 255]));
        let sheet = t.sheet().clone();
        let at = |x: usize, y: usize| &sheet.rgba[(y * PICTURE_SIDE as usize + x) * 4..][..3];
        assert_eq!(at(0, 0), [10, 20, 30]);
        assert_eq!(at(127, 127), [10, 20, 30]);
        // The third part of the second row.
        assert_eq!(at(256, 128), [90, 80, 70]);
        assert_eq!(at(383, 255), [90, 80, 70]);
        // Another picture makes a new sheet; the same one again doesn't.
        let other = MapPicture::plain([1, 1, 1, 255]);
        t.put(0, &other);
        let id = t.sheet().id;
        assert_ne!(id, sheet.id);
        t.put(0, &other);
        assert_eq!(t.sheet().id, id);
    }
}
