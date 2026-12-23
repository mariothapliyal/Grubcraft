//! The card over the main menu at the first launch (no settings file yet):
//! three ways to begin. It shows once (docs/08-ui-ux.md#onboarding).

use super::{Menu, MenuAction, Screen, Stack, centered};
use crate::draw::{LINE_H, Rect, wrap};
use crate::lobby::{Faction, Network};
use crate::ui::{ButtonStyle, Ui, theme};

/// What the card says above its buttons.
const WORDS: &str =
    "Command regiments in battles across the body of a fallen Titan. Where do you want to start?";

impl<N: Network> Menu<N> {
    pub(super) fn welcome_card(&mut self, ui: &mut Ui, escape: bool) -> MenuAction {
        let panel = centered(ui.screen, 520, 360);
        ui.panel(panel);
        ui.header(panel, "Welcome", "");
        let w = panel.w - 64;
        let mut y = panel.y + 56;
        for line in wrap(WORDS, 1, w) {
            ui.label(panel.x + 32, y, 1, theme::INK, &line);
            y += LINE_H;
        }
        let mut st = Stack {
            x: panel.x + 32,
            y: y + 20,
            w,
            gap: 14,
        };
        let mut action = MenuAction::None;
        let mut done = escape;
        let learn = st.next(52);
        if ui.button(
            learn,
            "Learn to play (10 minutes)",
            ButtonStyle::Primary,
            true,
        ) {
            let setup = self.practice_start(Faction::EmberClans, Faction::EmberClans, 0);
            action = MenuAction::StartTutorial(setup);
            done = true;
        }
        if ui.button(
            st.next(52),
            "Play against the computer",
            ButtonStyle::Normal,
            true,
        ) {
            self.go(ui, Screen::Skirmish);
            done = true;
        }
        if ui.button(
            st.next(52),
            "I know what I'm doing",
            ButtonStyle::Normal,
            true,
        ) {
            done = true;
        }
        if done {
            self.welcome = false;
            ui.reset();
        }
        let note = "The tutorial is also under Learn in the main menu.";
        let at = Rect::new(panel.x, panel.bottom() - 36, panel.w, LINE_H);
        ui.label_centered(at, 1, theme::INK_MUTED, note);
        action
    }
}
