//! The Settings screen, in pages. Every field of [`Settings`] is a row on a
//! page or is listed in [`FILE_ONLY`] (a test holds that), and each row has
//! a line of help that shows under the pointer.

use super::{Menu, MenuAction, Screen, Stack, centered};
use crate::draw::{LINE_H, Rect, fit, text_width, wrap};
use crate::keys::{Action, FIXED, Group, fixed_use};
use crate::lobby::{COLORS, Faction, Network, team_color};
use crate::settings::{
    EYE_FOVS, FRAME_CAPS, GraphicsPreset, LOOK_SPEEDS, PAN_SPEEDS, PlateShow, Settings, UI_SCALES,
};
use crate::ui::{ButtonStyle, Ui, theme};

/// A page of the Settings screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Graphics,
    Sound,
    Interface,
    Controls,
    Accessibility,
}

impl Page {
    pub const ALL: [Page; 5] = [
        Page::Graphics,
        Page::Sound,
        Page::Interface,
        Page::Controls,
        Page::Accessibility,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Page::Graphics => "Graphics",
            Page::Sound => "Sound",
            Page::Interface => "Interface",
            Page::Controls => "Controls",
            Page::Accessibility => "Accessibility",
        }
    }
}

/// The Controls page's list of keys.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct KeysPage {
    /// The tab shown: a [`Group`], or past them the fixed keys.
    tab: usize,
    /// The action waiting for a key.
    pub(super) capture: Option<Action>,
    /// The key pressed for it, when other actions have that key.
    clash: Option<&'static str>,
    /// The last key pressed can't carry an action.
    refused: bool,
    /// The last key given out, when the game had a use for it.
    taken: Option<&'static str>,
}

/// One row: its page, the [`Settings`] field it sets, its label and its help.
pub struct Row {
    pub page: Page,
    pub field: &'static str,
    pub label: &'static str,
    pub help: &'static str,
}

const fn row(page: Page, field: &'static str, label: &'static str, help: &'static str) -> Row {
    Row {
        page,
        field,
        label,
        help,
    }
}

/// Every row, in the order each page shows them.
pub const ROWS: [Row; 32] = [
    row(
        Page::Graphics,
        "graphics",
        "Graphics",
        "How hard the graphics card works, and how much it draws.",
    ),
    row(
        Page::Graphics,
        "fullscreen",
        "Fullscreen",
        "Borderless over the whole screen. Alt+Enter also switches it (Ctrl+Cmd+F on a Mac).",
    ),
    row(
        Page::Graphics,
        "vsync",
        "V-sync",
        "Waits for the screen before showing a frame, so pictures do not tear.",
    ),
    row(
        Page::Graphics,
        "frame_cap",
        "Frame cap",
        "The most frames a second. A lower cap keeps a laptop cooler.",
    ),
    row(
        Page::Graphics,
        "clarity",
        "Clarity: plain light, no grain",
        "Plain light for competitive play: no vignette, grain or colour grading.",
    ),
    row(
        Page::Graphics,
        "tilt_shift",
        "Tilt-shift: soft top and bottom",
        "Softens the top and bottom of the view, like a table of miniatures.",
    ),
    row(
        Page::Graphics,
        "full_blood",
        "Full blood: heavier wounds",
        "Draws wounds heavier and darker.",
    ),
    row(
        Page::Sound,
        "volume_master",
        "Master",
        "The loudness of everything.",
    ),
    row(
        Page::Sound,
        "volume_music",
        "Music",
        "The loudness of the music.",
    ),
    row(
        Page::Sound,
        "volume_effects",
        "Effects",
        "Battle, building and weather sounds.",
    ),
    row(
        Page::Sound,
        "volume_voices",
        "Unit voices",
        "What your troops and heroes say.",
    ),
    row(
        Page::Sound,
        "volume_ui",
        "Interface",
        "Clicks, chimes and alerts.",
    ),
    row(
        Page::Interface,
        "player_name",
        "Your name",
        "The name other players see.",
    ),
    row(
        Page::Interface,
        "player_color",
        "Colour",
        "Your colour in a lobby and against the computer.",
    ),
    row(
        Page::Interface,
        "faction",
        "Faction",
        "The faction a lobby and Skirmish start you with.",
    ),
    row(
        Page::Interface,
        "ui_scale",
        "UI scale",
        "The size of text and buttons.",
    ),
    row(
        Page::Interface,
        "unit_plates",
        "Unit plates",
        "When regiments show their strength overhead. Holding Alt always shows them.",
    ),
    row(
        Page::Interface,
        "hints",
        "Contextual hints",
        "A line of advice when something is being missed, in your first few matches.",
    ),
    row(
        Page::Interface,
        "check_for_updates",
        "Check for updates",
        "Looks for a newer version on the main menu. Takes effect next launch.",
    ),
    row(
        Page::Controls,
        "smooth_camera",
        "Smooth camera",
        "The camera eases into its pans and zooms.",
    ),
    row(
        Page::Controls,
        "pan_speed",
        "Camera pan speed",
        "How fast keys and screen edges move the view.",
    ),
    row(
        Page::Controls,
        "edge_scroll",
        "Edge scrolling",
        "Move the view with the mouse at the edge of the window.",
    ),
    row(
        Page::Controls,
        "hero_view",
        "Hero view (F6)",
        "F6 plays the selected hero; V swaps first and third person.",
    ),
    row(
        Page::Controls,
        "look_speed",
        "Look speed",
        "How fast the mouse turns a hero's eyes.",
    ),
    row(
        Page::Controls,
        "look_invert_y",
        "Invert look",
        "Mouse up looks down in first person.",
    ),
    row(
        Page::Controls,
        "eye_fov",
        "Field of view",
        "How wide a hero sees in first person.",
    ),
    row(
        Page::Controls,
        "guard_toggle",
        "Guard: press to toggle",
        "The right button switches guard on and off instead of being held.",
    ),
    row(
        Page::Controls,
        "sprint_toggle",
        "Sprint: press to toggle",
        "Shift switches sprint on and off instead of being held.",
    ),
    row(
        Page::Accessibility,
        "larger_text",
        "Larger text",
        "Draws the whole interface a quarter bigger.",
    ),
    row(
        Page::Accessibility,
        "colorblind_palette",
        "Colour-blind team palette",
        "Team colours that stay apart with red-green colour blindness.",
    ),
    row(
        Page::Accessibility,
        "high_contrast_banners",
        "High-contrast banners",
        "A white and ink edge on banners and minimap dots.",
    ),
    row(
        Page::Accessibility,
        "reduced_shake",
        "Reduced screen shake",
        "Less camera shake and head movement.",
    ),
];

/// Fields with no row: what the game keeps for itself, and the keys, which
/// have their own list on the Controls page.
pub const FILE_ONLY: [&str; 6] = [
    "last_game",
    "last_pass",
    "hint_matches",
    "skirmish",
    "host",
    "keys",
];

/// Put the field named `field` back to its default.
fn reset(s: &mut Settings, field: &str) {
    let d = Settings::default();
    match field {
        "graphics" => s.graphics = d.graphics,
        "fullscreen" => s.fullscreen = d.fullscreen,
        "vsync" => s.vsync = d.vsync,
        "frame_cap" => s.frame_cap = d.frame_cap,
        "clarity" => s.clarity = d.clarity,
        "tilt_shift" => s.tilt_shift = d.tilt_shift,
        "full_blood" => s.full_blood = d.full_blood,
        "volume_master" => s.volume_master = d.volume_master,
        "volume_music" => s.volume_music = d.volume_music,
        "volume_effects" => s.volume_effects = d.volume_effects,
        "volume_voices" => s.volume_voices = d.volume_voices,
        "volume_ui" => s.volume_ui = d.volume_ui,
        "player_name" => s.player_name = d.player_name,
        "player_color" => s.player_color = d.player_color,
        "faction" => s.faction = d.faction,
        "ui_scale" => s.ui_scale = d.ui_scale,
        "hints" => s.hints = d.hints,
        "unit_plates" => s.unit_plates = d.unit_plates,
        "check_for_updates" => s.check_for_updates = d.check_for_updates,
        "smooth_camera" => s.smooth_camera = d.smooth_camera,
        "pan_speed" => s.pan_speed = d.pan_speed,
        "edge_scroll" => s.edge_scroll = d.edge_scroll,
        "hero_view" => s.hero_view = d.hero_view,
        "look_speed" => s.look_speed = d.look_speed,
        "look_invert_y" => s.look_invert_y = d.look_invert_y,
        "eye_fov" => s.eye_fov = d.eye_fov,
        "guard_toggle" => s.guard_toggle = d.guard_toggle,
        "sprint_toggle" => s.sprint_toggle = d.sprint_toggle,
        "larger_text" => s.larger_text = d.larger_text,
        "colorblind_palette" => s.colorblind_palette = d.colorblind_palette,
        "high_contrast_banners" => s.high_contrast_banners = d.high_contrast_banners,
        "reduced_shake" => s.reduced_shake = d.reduced_shake,
        _ => {}
    }
}

/// A stepper over numbers, shown with `name`.
fn steps<T: Copy + PartialEq>(
    ui: &mut Ui,
    r: Rect,
    label: &str,
    value: &mut T,
    all: &[T],
    name: impl Fn(T) -> String,
) {
    let names: Vec<String> = all.iter().map(|&v| name(v)).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut at = all.iter().position(|v| v == value).unwrap_or(0);
    if ui.stepper(r, label, &mut at, &refs) {
        *value = all[at];
    }
}

impl KeysPage {
    /// Wait for a key for `action`, or for none, forgetting what was said.
    fn wait_for(&mut self, action: Option<Action>) {
        *self = KeysPage {
            tab: self.tab,
            capture: action,
            ..KeysPage::default()
        };
    }
}

impl<N: Network> Menu<N> {
    pub(super) fn settings_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let k = (ui.screen.1 as f32 / 720.0).clamp(0.62, 1.0);
        let sp = |n: i32| (n as f32 * k).round() as i32;
        let panel = centered(ui.screen, 880, sp(660));
        ui.panel(panel);
        ui.header(panel, "Settings", "Changes are saved when you go back.");
        let before = self.settings.clone();
        // Esc leaves a key as it was, and the page open.
        let escape = if escape && self.keys_page.capture.is_some() {
            self.keys_page.wait_for(None);
            false
        } else {
            escape
        };
        let status = self.graphics.clone();

        // The pages' tabs.
        let top = panel.y + sp(56).max(44);
        let tab_w = (panel.w - 48 - 4 * 8) / 5;
        for (i, p) in Page::ALL.into_iter().enumerate() {
            let r = Rect::new(panel.x + 24 + i as i32 * (tab_w + 8), top, tab_w, sp(36));
            if ui.row(r, self.page == p) && self.page != p {
                self.page = p;
                self.keys_page.wait_for(None);
                // The new page's widgets are not the old one's.
                ui.reset();
            }
            ui.label_centered(r, 1, theme::INK, p.name());
        }

        let row_h = sp(32).max(22);
        // The Controls page keeps its right side for the key bindings.
        let w = if self.page == Page::Controls {
            (panel.w - 72) / 2
        } else {
            (panel.w - 48).min(560)
        };
        let mut st = Stack {
            x: panel.x + 24,
            y: top + sp(48),
            w,
            gap: sp(6),
        };
        let mouse = ui.input.mouse;
        let mut help = None;
        let page = self.page;
        for row in ROWS.iter().filter(|r| r.page == page) {
            let r = st.next(row_h);
            if r.contains(mouse.0, mouse.1) {
                help = Some(row.help);
            }
            self.setting_row(ui, r, row);
        }

        if page == Page::Controls {
            let x = panel.x + 48 + w;
            self.keys_panel(ui, Rect::new(x, top + sp(48), w, 0), sp(28).max(20));
        }

        let back = Rect::new(panel.x + 24, panel.bottom() - 52, 140, 44);
        let reset_r = Rect::new(panel.right() - 24 - 200, back.y, 200, 44);
        let note_x = panel.x + 24;
        let room = panel.w - 48;
        if let Some(help) = help {
            ui.label(note_x, back.y - 24, 1, theme::INK, &fit(help, 1, room));
        } else if page == Page::Graphics {
            let cost = fit(self.settings.graphics.describe(), 1, room);
            ui.label(note_x, back.y - 24, 1, theme::INK_MUTED, &cost);
            if let Some(held) = &status.held {
                let held = fit(held, 1, room);
                ui.label(note_x, back.y - 42, 1, theme::BAD_INK, &held);
            }
        }
        if ui.button(reset_r, "Reset this page", ButtonStyle::Normal, true) {
            for row in ROWS.iter().filter(|r| r.page == page) {
                reset(&mut self.settings, row.field);
            }
        }
        let done = ui.button(back, "Back", ButtonStyle::Primary, true);
        let action = if self.settings != before {
            MenuAction::SettingsChanged
        } else {
            MenuAction::None
        };
        if done || escape {
            self.save_settings();
            self.go(ui, Screen::Main);
        }
        action
    }

    /// The keys, group by group, in the column `at` with rows `row_h`
    /// high: click one, then press its new key.
    fn keys_panel(&mut self, ui: &mut Ui, at: Rect, row_h: i32) {
        let Rect { x, y, w, .. } = at;
        ui.section(x, y, w, "KEYS");
        let tabs = Group::ALL.len() + 1;
        let tab_w = (w - (tabs as i32 - 1) * 4) / tabs as i32;
        for i in 0..tabs {
            let r = Rect::new(x + i as i32 * (tab_w + 4), y + 20, tab_w, row_h);
            if ui.row(r, self.keys_page.tab == i) && self.keys_page.tab != i {
                self.keys_page = KeysPage {
                    tab: i,
                    ..KeysPage::default()
                };
                ui.reset();
            }
            let name = Group::ALL.get(i).map_or("Fixed", |g| g.name());
            ui.label_centered(r, 1, theme::INK, &fit(name, 1, tab_w));
        }
        let top = y + 20 + row_h + 8;

        // A key pressed for the action waiting for one.
        if let (Some(action), Some(pressed)) = (self.keys_page.capture, ui.input.key) {
            let pressed = pressed.filter(|key| action.may_go_on(key));
            let moves = |key: &&str| {
                let keys = &self.settings.keys;
                keys.key(action) != *key && !keys.clashes(action, key).is_empty()
            };
            self.keys_page.refused = pressed.is_none();
            self.keys_page.clash = pressed.filter(moves);
            if let (Some(key), None) = (pressed, self.keys_page.clash) {
                self.settings.keys.bind(action, key);
                self.keys_page.wait_for(None);
                self.keys_page.taken = fixed_use(key).map(|_| key);
            }
        }

        let Some(&group) = Group::ALL.get(self.keys_page.tab) else {
            for (i, (key, does)) in FIXED.iter().enumerate() {
                let at = top + i as i32 * (LINE_H + 6);
                ui.label(x, at, 1, theme::INK, key);
                ui.label(x + 130, at, 1, theme::INK_MUTED, &fit(does, 1, w - 130));
            }
            return;
        };
        let actions: Vec<Action> = (Action::ALL.iter().copied())
            .filter(|a| a.group() == group)
            .collect();
        let half = actions.len().div_ceil(2);
        let col = (w - 8) / 2;
        for (i, &a) in actions.iter().enumerate() {
            let r = Rect::new(
                x + (i / half) as i32 * (col + 8),
                top + (i % half) as i32 * (row_h + 3),
                col,
                row_h,
            );
            let waiting = self.keys_page.capture == Some(a);
            if ui.row(r, waiting) {
                self.keys_page.wait_for(Some(a));
            }
            let key = if waiting {
                "...".into()
            } else {
                self.settings.keys.label(a)
            };
            let key_w = text_width(&key, 1);
            let text_y = r.y + (r.h - LINE_H) / 2;
            let name = fit(a.name(), 1, col - key_w - 18);
            ui.label(r.x + 6, text_y, 1, theme::INK, &name);
            ui.label(r.right() - 6 - key_w, text_y, 1, theme::MADDER_INK, &key);
        }

        let mut below = top + half as i32 * (row_h + 3) + 8;
        let words = match (self.keys_page.capture, self.keys_page.clash) {
            (Some(a), Some(key)) => {
                let keys = &self.settings.keys;
                let others = keys.clashes(a, key);
                let others: Vec<_> = others.iter().map(|b| b.name()).collect();
                let others = others.join(" and ");
                let key = keys.key_label(key);
                let a = a.name();
                format!("{key} is already {others}. Swap gives {others} the key {a} had.")
            }
            (Some(a), None) if self.keys_page.refused => format!(
                "Nothing can be put on that key. Press another for {}.",
                a.name()
            ),
            (Some(a), None) => format!("Press a key for {}. Esc leaves it as it was.", a.name()),
            (None, _) => match self.keys_page.taken.map(|key| (key, fixed_use(key))) {
                // The arrows still pan.
                Some((key, Some("panning the map"))) => format!(
                    "{} no longer pans the map.",
                    self.settings.keys.key_label(key)
                ),
                Some((key, Some(was))) => format!(
                    "{} was the key for {was}, which has none now.",
                    self.settings.keys.key_label(key)
                ),
                _ => "Click an action, then press its new key.".into(),
            },
        };
        let ink = if self.keys_page.clash.is_some() || self.keys_page.refused {
            theme::BAD_INK
        } else {
            theme::INK_MUTED
        };
        for line in wrap(&words, 1, w) {
            ui.label(x, below, 1, ink, &line);
            below += LINE_H;
        }
        below += 6;
        if let (Some(action), Some(key)) = (self.keys_page.capture, self.keys_page.clash) {
            let swap = Rect::new(x, below, col, row_h + 4);
            let cancel = Rect::new(x + col + 8, below, col, row_h + 4);
            let swapped = ui.button(swap, "Swap", ButtonStyle::Primary, true);
            let cancelled = ui.button(cancel, "Cancel", ButtonStyle::Normal, true);
            if swapped {
                self.settings.keys.bind(action, key);
            }
            if swapped || cancelled {
                self.keys_page.wait_for(None);
            }
        } else {
            ui.reserve_ids(2);
            let r = Rect::new(x, below, w, row_h + 4);
            let changed = !self.settings.keys.is_default();
            if ui.button(r, "Reset keys to defaults", ButtonStyle::Normal, changed) {
                self.settings.keys.reset();
                self.keys_page.wait_for(None);
            }
        }
        crate::keys::show(&self.settings.keys);
    }

    /// Draw and handle one row in `r`.
    fn setting_row(&mut self, ui: &mut Ui, r: Rect, row: &Row) {
        let label = row.label;
        let ultra = self.graphics.ultra_offered;
        let percent = |v: u16| format!("{v}%");
        let s = &mut self.settings;
        match row.field {
            "graphics" => {
                let choices = GraphicsPreset::menu_choices(s.graphics, ultra);
                steps(ui, r, label, &mut s.graphics, choices, |g| g.name().into());
            }
            "fullscreen" => _ = ui.toggle(r, label, &mut s.fullscreen),
            "vsync" => _ = ui.toggle(r, label, &mut s.vsync),
            "frame_cap" => steps(ui, r, label, &mut s.frame_cap, &FRAME_CAPS, |c| {
                if c == 0 {
                    "No cap".into()
                } else {
                    format!("{c} fps")
                }
            }),
            "clarity" => _ = ui.toggle(r, label, &mut s.clarity),
            "tilt_shift" => _ = ui.toggle(r, label, &mut s.tilt_shift),
            "full_blood" => _ = ui.toggle(r, label, &mut s.full_blood),
            "volume_master" => _ = ui.slider(r, label, &mut s.volume_master),
            "volume_music" => _ = ui.slider(r, label, &mut s.volume_music),
            "volume_effects" => _ = ui.slider(r, label, &mut s.volume_effects),
            "volume_voices" => _ = ui.slider(r, label, &mut s.volume_voices),
            "volume_ui" => _ = ui.slider(r, label, &mut s.volume_ui),
            "player_name" => {
                ui.label(r.x, r.y + (r.h - 16) / 2, 1, theme::INK, label);
                let field = Rect::new(r.x + 150, r.y, r.w - 150, r.h);
                ui.text_field(field, &mut s.player_name, 16, "");
                crate::lobby::cut_name(&mut s.player_name);
            }
            "player_color" => {
                ui.label(r.x, r.y + (r.h - 16) / 2, 1, theme::INK, label);
                let cb = s.colorblind_palette;
                for i in 0..COLORS {
                    let sq = Rect::new(r.x + 150 + i32::from(i) * (r.h + 8), r.y, r.h, r.h);
                    let (_, [cr, cg, cb]) = team_color(i, cb);
                    if ui.swatch(sq, [cr, cg, cb, 255], true) {
                        s.player_color = i;
                    }
                    if s.player_color == i {
                        ui.draw.outline(sq.inset(-3), 5, 4, theme::WELD_HI);
                    }
                }
            }
            "faction" => steps(ui, r, label, &mut s.faction, &Faction::ALL, |f| {
                f.name().into()
            }),
            "ui_scale" => steps(ui, r, label, &mut s.ui_scale, &UI_SCALES, percent),
            "hints" => _ = ui.toggle(r, label, &mut s.hints),
            "unit_plates" => steps(ui, r, label, &mut s.unit_plates, &PlateShow::ALL, |p| {
                p.name().into()
            }),
            "check_for_updates" => _ = ui.toggle(r, label, &mut s.check_for_updates),
            "smooth_camera" => _ = ui.toggle(r, label, &mut s.smooth_camera),
            "pan_speed" => steps(ui, r, label, &mut s.pan_speed, &PAN_SPEEDS, percent),
            "edge_scroll" => _ = ui.toggle(r, label, &mut s.edge_scroll),
            "hero_view" => _ = ui.toggle(r, label, &mut s.hero_view),
            "look_speed" => steps(ui, r, label, &mut s.look_speed, &LOOK_SPEEDS, percent),
            "look_invert_y" => _ = ui.toggle(r, label, &mut s.look_invert_y),
            "eye_fov" => steps(ui, r, label, &mut s.eye_fov, &EYE_FOVS, |v| {
                format!("{v} degrees")
            }),
            "guard_toggle" => _ = ui.toggle(r, label, &mut s.guard_toggle),
            "sprint_toggle" => _ = ui.toggle(r, label, &mut s.sprint_toggle),
            "larger_text" => _ = ui.toggle(r, label, &mut s.larger_text),
            "colorblind_palette" => _ = ui.toggle(r, label, &mut s.colorblind_palette),
            "high_contrast_banners" => _ = ui.toggle(r, label, &mut s.high_contrast_banners),
            "reduced_shake" => _ = ui.toggle(r, label, &mut s.reduced_shake),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of [`Settings`]'s fields, read from how it is saved.
    fn fields() -> Vec<String> {
        let text = ron::ser::to_string_pretty(&Settings::default(), Default::default()).unwrap();
        (text.lines())
            .filter(|l| l.starts_with("    ") && !l.starts_with("     "))
            .filter_map(|l| l.trim().split_once(':').map(|(name, _)| name.to_string()))
            .collect()
    }

    #[test]
    fn every_setting_is_on_a_page_or_listed_as_file_only() {
        let fields = fields();
        assert!(fields.len() > 30, "{fields:?}");
        for f in &fields {
            let rows = ROWS.iter().filter(|r| r.field == f).count();
            let file = usize::from(FILE_ONLY.contains(&f.as_str()));
            assert_eq!(rows + file, 1, "{f}");
        }
        for r in &ROWS {
            assert!(fields.iter().any(|f| f == r.field), "{}", r.field);
            assert!(!r.label.is_empty() && !r.help.is_empty());
        }
    }

    #[test]
    fn resetting_every_page_gives_the_defaults() {
        let mut s = Settings {
            graphics: GraphicsPreset::High,
            fullscreen: true,
            vsync: false,
            frame_cap: 0,
            clarity: true,
            tilt_shift: true,
            full_blood: true,
            volume_master: 1,
            volume_music: 2,
            volume_effects: 3,
            volume_voices: 4,
            volume_ui: 5,
            player_name: "Alex".into(),
            player_color: 3,
            faction: Faction::Choir,
            ui_scale: 150,
            hints: false,
            unit_plates: PlateShow::OnAlt,
            check_for_updates: false,
            smooth_camera: false,
            pan_speed: 200,
            edge_scroll: false,
            hero_view: true,
            look_speed: 300,
            look_invert_y: true,
            eye_fov: 100,
            guard_toggle: true,
            sprint_toggle: true,
            larger_text: true,
            colorblind_palette: true,
            high_contrast_banners: true,
            reduced_shake: true,
            ..Settings::default()
        };
        for r in &ROWS {
            reset(&mut s, r.field);
        }
        assert_eq!(s, Settings::default());
    }
}
