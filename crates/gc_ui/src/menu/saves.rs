//! Saved matches: every match that was left before its end, to go on with
//! alone or, for one played with friends, together again.

use std::path::PathBuf;

use super::{Menu, MenuAction, Screen, centered};
use crate::draw::{Rect, fit};
use crate::lobby::Network;
use crate::ui::{ButtonStyle, Ui, theme};

/// A match that can be gone on with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedMatch {
    /// Its recording, which goes on with it.
    pub path: PathBuf,
    /// "Conquest, 23:40": the mode and how far it got.
    pub label: String,
    /// "Red (Mario) v Blue (AI 2)".
    pub title: String,
    /// "Hollow Lung, Today 6:09 pm".
    pub detail: String,
    /// The other people who played it.
    pub friends: Vec<String>,
}

/// The saved matches on offer, and where the screen is.
#[derive(Default)]
pub(super) struct Shelf {
    /// Newest first.
    matches: Vec<SavedMatch>,
    /// The one the main menu's Continue goes on with.
    next: Option<usize>,
    pub(super) page: usize,
    /// What friends must type to come back, if anything.
    password: String,
}

impl Shelf {
    /// The match of the main menu's Continue.
    pub(super) fn next(&self) -> Option<&SavedMatch> {
        self.matches.get(self.next?)
    }

    /// Whether the screen has more to offer than Continue does.
    pub(super) fn more(&self) -> bool {
        self.matches.len() > usize::from(self.next.is_some())
    }
}

const ROW_BUTTON_W: i32 = 164;

/// The buttons that turn the pages of a list in `panel`, beside its Back
/// button: the page to show next.
pub(super) fn pager(ui: &mut Ui, panel: Rect, btn_y: i32, page: usize, pages: usize) -> usize {
    if pages < 2 {
        return page;
    }
    let at = |i: i32| Rect::new(panel.x + 24 + 148 + i * 108, btn_y, 100, 44);
    let newer = ui.button(at(0), "Newer", ButtonStyle::Normal, page > 0);
    let of = format!("{} of {pages}", page + 1);
    ui.label_centered(at(1), 1, theme::INK_MUTED, &of);
    let older = ui.button(at(2), "Older", ButtonStyle::Normal, page + 1 < pages);
    page + usize::from(older) - usize::from(newer)
}

impl<N: Network> Menu<N> {
    /// The matches that can be gone on with, newest first, and which of them
    /// the main menu offers itself. Set every frame the menu is open.
    pub fn set_saves<'a>(
        &mut self,
        matches: impl Iterator<Item = &'a SavedMatch> + Clone,
        next: Option<usize>,
    ) {
        if !self.saves.matches.iter().eq(matches.clone()) {
            self.saves.matches = matches.cloned().collect();
        }
        self.saves.next = next;
    }

    /// The password typed for friends who come back to a saved match.
    pub fn saves_password(&self) -> &str {
        &self.saves.password
    }

    pub(super) fn saves_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let k = (ui.screen.1 as f32 / 720.0).clamp(0.72, 1.0);
        let sp = |n: i32| (n as f32 * k).round() as i32;
        let panel = centered(ui.screen, 860, sp(560));
        ui.panel(panel);
        ui.header(
            panel,
            "Saved matches",
            "Matches left before their end. Go on with any of them from where it stopped.",
        );
        // Two lines of text on the smallest screens too.
        let row_h = sp(60).max(52);
        let top = panel.y + sp(64);
        let btn_y = panel.bottom() - 52;
        let bottom = btn_y - 44;
        let per_page = ((bottom - top) / (row_h + sp(8))).max(1) as usize;
        let pages = self.saves.matches.len().div_ceil(per_page).max(1);
        let page = self.saves.page.min(pages - 1);
        let mut action = MenuAction::None;
        if self.saves.matches.is_empty() {
            let middle = Rect::new(panel.x + 24, top, panel.w - 48, (bottom - top) / 2);
            let text = "No saved matches. Leave one before its end and it will be here.";
            ui.label_centered(middle, 1, theme::INK_MUTED, text);
        }
        let shown = (self.saves.matches.iter())
            .skip(page * per_page)
            .take(per_page);
        let mut y = top;
        for saved in shown {
            let row = Rect::new(panel.x + 24, y, panel.w - 48, row_h);
            ui.draw.rect(row, theme::CLOTH);
            let mut right = row.right() - 12;
            let mut button = |ui: &mut Ui, label: &str| {
                let r = Rect::new(right - ROW_BUTTON_W, row.y + 8, ROW_BUTTON_W, row_h - 16);
                right = r.x - 8;
                ui.button(r, label, ButtonStyle::Normal, true)
            };
            let alone = if saved.friends.is_empty() {
                "Continue"
            } else {
                "Alone"
            };
            let mut go = None;
            if button(ui, alone) {
                go = Some(false);
            }
            if !saved.friends.is_empty() && button(ui, "With friends") {
                go = Some(true);
            }
            if let Some(online) = go {
                action = MenuAction::Continue {
                    path: saved.path.clone(),
                    online,
                };
            }
            let room = (right - row.x - 16).max(64);
            let title = fit(&saved.title, 1, room);
            ui.label(row.x + 12, row.y + 10, 1, theme::INK, &title);
            let detail = fit(&format!("{}, {}", saved.label, saved.detail), 1, room);
            let at = row.y + row_h - 26;
            ui.label(row.x + 12, at, 1, theme::INK_MUTED, &detail);
            y += row_h + sp(8);
        }
        let with_friends = self.saves.matches.iter().any(|m| !m.friends.is_empty());
        let note = match &self.message {
            Some((why, _)) => Some((theme::BAD_INK, why.as_str())),
            None if with_friends => Some((
                theme::INK_MUTED,
                "With friends: you host, and they join you as in any game, by the names they had. Alone, the computer plays for them.",
            )),
            None => None,
        };
        if let Some((ink, text)) = note {
            let line = fit(text, 1, (panel.w - 48).max(64));
            ui.label(panel.x + 24, btn_y - 28, 1, ink, &line);
        }
        self.saves.page = pager(ui, panel, btn_y, page, pages);
        if with_friends {
            let r = Rect::new(panel.right() - 24 - 280, btn_y + 4, 280, 36);
            let hint = "Password for friends (optional)";
            ui.text_field(r, &mut self.saves.password, 24, hint);
        }
        let back = Rect::new(panel.x + 24, btn_y, 140, 44);
        if ui.button(back, "Back", ButtonStyle::Normal, true) || escape {
            self.go(ui, Screen::Main);
        }
        action
    }
}
