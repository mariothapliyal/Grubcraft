//! The screen an army is picked on.

use gc_data::army;

use crate::draw::{Rect, fit};
use crate::lobby::{GameMode, MAX_ARMY, Network, SlotEdit, army_points, thousands};
use crate::menu::{Menu, MenuAction, Screen, centered};
use crate::portraits;
use crate::ui::{ButtonStyle, Ui, theme};

/// "3 regiments, 1,400 of 4,000 points", or "4 regiments and a hero, ..."
/// for `army` (entries as [`gc_data::army`] has them).
pub(super) fn army_summary(army: &[u16], spent: u32, budget: u32) -> String {
    let heroes = army.iter().filter(|&&e| army::level(e) > 0).count();
    let regiments = army.len() - heroes;
    let heroes = match heroes {
        0 => String::new(),
        1 => " and a hero".to_string(),
        n => format!(" and {n} heroes"),
    };
    let s = if regiments == 1 { "" } else { "s" };
    format!(
        "{regiments} regiment{s}{heroes}, {} of {} points",
        thousands(spent),
        thousands(budget)
    )
}

impl<N: Network> Menu<N> {
    /// Spend the lobby's points budget on your faction's regiments
    /// (docs/06-game-modes.md, "Field Battle"). The army lives in your lobby
    /// slot, so the host raises exactly it when the battle starts.
    pub(super) fn army_screen(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let Some(lobby) = self.net.lobby().cloned() else {
            self.go(ui, Screen::Play);
            return MenuAction::None;
        };
        if lobby.settings.mode != GameMode::FieldBattle {
            self.go(ui, Screen::Lobby);
            return MenuAction::None;
        }
        let Some(me) = lobby.slots.get(lobby.local_slot) else {
            self.go(ui, Screen::Play);
            return MenuAction::None;
        };
        let budget = lobby.settings.budget.points();
        // Edits go from the army as this screen last left it, not as the
        // lobby shows it: a joiner's lobby only catches up when the host
        // echoes the edit, and a second click before then would be lost.
        let mut army = self.army_draft.take().unwrap_or_else(|| me.army.clone());
        let k = (ui.screen.1 as f32 / 720.0).clamp(0.72, 1.0);
        let sp = |n: i32| (n as f32 * k).round() as i32;
        let panel = centered(ui.screen, 900, sp(600));
        ui.panel(panel);
        ui.header(
            panel,
            "Army",
            &fit(
                &format!(
                    "{}, {} points: add regiments, then press Done.",
                    me.faction.name(),
                    thousands(lobby.settings.budget.points())
                ),
                1,
                480,
            ),
        );

        // One row per regiment type of your faction (in two columns): cost,
        // and how many. Types that cost nothing are not for Field Battles.
        let spent = army_points(&self.roster, &army);
        let mut changed = false;
        let row_h = sp(36);
        let top = panel.y + sp(64);
        let col_w = (panel.w - 48 - 16) / 2;
        let mine: Vec<usize> = (0..self.roster.len())
            .filter(|&u| self.roster[u].faction == me.faction && self.roster[u].points > 0)
            .collect();
        let per_col = mine.len().div_ceil(2);
        let mut y = top;
        for (n, &u) in mine.iter().enumerate() {
            let unit = &self.roster[u];
            let (col, line) = (n / per_col.max(1), n % per_col.max(1));
            let row_y = top + line as i32 * (row_h + sp(6));
            let row = Rect::new(
                panel.x + 24 + col as i32 * (col_w + 16),
                row_y,
                col_w,
                row_h,
            );
            y = y.max(row_y + row_h + sp(6));
            ui.draw.rect(row, theme::CLOTH);
            let text_y = row.y + (row.h - 16) / 2;
            let mut name_x = row.x + 10;
            if let Some(cell) = portraits::cell(&unit.name) {
                let at = Rect::new(row.x + 1, row.y + 1, row.h - 2, row.h - 2);
                portraits::plated(&mut ui.draw, at, cell, portraits::LIT);
                name_x = at.right() + 8;
            }
            ui.label(
                name_x,
                text_y,
                1,
                theme::INK,
                &fit(&unit.name, 1, row.x + 196 - name_x),
            );
            let btn = row_h - 12;
            let plus = Rect::new(row.right() - 6 - btn, row.y + 6, btn, btn);
            let count_r = Rect::new(plus.x - 56, row.y, 56, row.h);
            let minus = Rect::new(count_r.x - btn, row.y + 6, btn, btn);
            if unit.hero {
                // A hero is bought once, at a level: + raises it, - lowers
                // it, and at level 1 sends him home.
                let at = army.iter().position(|&e| usize::from(army::unit(e)) == u);
                let level = at.map_or(0, |k| army::level(army[k]).max(1));
                let now = at.map_or(0, |k| army::points(army[k], unit.points));
                let next = army::hero_points(unit.points, level + 1);
                let shown = if level == 0 { unit.points } else { now };
                ui.label(
                    row.x + 200,
                    text_y,
                    1,
                    theme::INK_MUTED,
                    &format!("{} points", thousands(shown)),
                );
                let label = if level == 0 {
                    "-".to_string()
                } else {
                    format!("Lv {level}")
                };
                ui.label_centered(count_r, 1, theme::INK, &label);
                if ui.button(minus, "-", ButtonStyle::Normal, level > 0)
                    && let Some(k) = at
                {
                    if level <= 1 {
                        army.remove(k);
                    } else {
                        army[k] = army::entry(u as u16, level - 1);
                    }
                    changed = true;
                }
                let heroes = army.iter().filter(|&&e| army::level(e) > 0).count();
                let fits = match at {
                    Some(_) => level < army::MAX_LEVEL && spent - now + next <= budget,
                    None => {
                        heroes < army::MAX_HEROES
                            && spent + unit.points <= budget
                            && army.len() < MAX_ARMY
                    }
                };
                if ui.button(plus, "+", ButtonStyle::Normal, fits) {
                    match at {
                        Some(k) => army[k] = army::entry(u as u16, level + 1),
                        // Heroes lead the list, in roster order: the first
                        // is the army's general.
                        None => {
                            let k = army
                                .iter()
                                .position(|&e| {
                                    army::level(e) == 0 || usize::from(army::unit(e)) > u
                                })
                                .unwrap_or(army.len());
                            army.insert(k, army::entry(u as u16, 1));
                        }
                    }
                    changed = true;
                }
                continue;
            }
            ui.label(
                row.x + 200,
                text_y,
                1,
                theme::INK_MUTED,
                &format!("{} points", thousands(unit.points)),
            );
            let count = army.iter().filter(|&&a| a as usize == u).count();
            ui.label_centered(count_r, 1, theme::INK, &count.to_string());
            if ui.button(minus, "-", ButtonStyle::Normal, count > 0) {
                if let Some(at) = army.iter().rposition(|&a| a as usize == u) {
                    army.remove(at);
                }
                changed = true;
            }
            let fits = spent + unit.points <= budget && army.len() < MAX_ARMY;
            if ui.button(plus, "+", ButtonStyle::Normal, fits) {
                // Kept grouped by type, in roster order, after the heroes.
                let at = army
                    .iter()
                    .position(|&a| army::level(a) == 0 && a as usize > u)
                    .unwrap_or(army.len());
                army.insert(at, u as u16);
                changed = true;
            }
        }

        let summary_y = y + sp(8);
        if army.is_empty() {
            ui.label(
                panel.x + 24,
                summary_y,
                1,
                theme::INK_MUTED,
                "No regiments chosen: the Balanced mix will be picked for you.",
            );
        } else {
            let color = if spent > budget {
                theme::BAD_INK
            } else {
                theme::INK
            };
            ui.label(
                panel.x + 24,
                summary_y,
                1,
                color,
                &army_summary(&army, spent, budget),
            );
            if spent > budget {
                ui.label(
                    panel.x + 24,
                    summary_y + 22,
                    1,
                    theme::BAD_INK,
                    "Over budget: the regiments lowest on the list will stay at home.",
                );
            }
        }

        let btn_y = panel.bottom() - 52;
        if ui.button(
            Rect::new(panel.x + 24 + 148, btn_y, 180, 44),
            "Pick for me",
            ButtonStyle::Normal,
            !army.is_empty(),
        ) {
            army.clear();
            changed = true;
        }
        let back = ui.button(
            Rect::new(panel.x + 24, btn_y, 140, 44),
            "Back",
            ButtonStyle::Normal,
            true,
        );
        let done = ui.button(
            Rect::new(panel.right() - 24 - 160, btn_y - 4, 160, 48),
            "Done",
            ButtonStyle::Primary,
            true,
        ) || back;
        if changed {
            self.net
                .edit_slot(lobby.local_slot, SlotEdit::Army(army.clone()));
        }
        if done || escape {
            self.go(ui, Screen::Lobby);
        } else {
            self.army_draft = Some(army);
        }
        MenuAction::None
    }
}
