//! The buttons beside the war scroll (docs/54-war-scroll.md). The scroll
//! itself is a picture the renderer hangs under them.

use crate::draw::{Rect, fit, text_width};
use crate::ui::{ButtonStyle, Ui, theme};

const BUTTON_W: i32 = 172;
const BUTTON_H: i32 = 34;
const GAP: i32 = 8;
const EDGE: i32 = 16;

/// What the buttons need to know.
#[derive(Clone, Debug, Default)]
pub struct ScrollPanel {
    /// The scroll is finished, and can be saved.
    pub finished: bool,
    /// It is being saved.
    pub saving: bool,
    /// It has been saved: the button says so.
    pub saved: bool,
    /// A line under the buttons: how the painting goes, or where the
    /// picture was saved.
    pub line: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollEvent {
    #[default]
    None,
    Save,
    Report,
    Back,
    MainMenu,
}

/// Where the buttons are, from the top: save, report, back, menu; and the
/// line's place over them.
pub fn layout(screen: (i32, i32)) -> ([Rect; 4], Rect) {
    let x = screen.0 - EDGE - BUTTON_W;
    let top = screen.1 - EDGE - 4 * BUTTON_H - 3 * GAP;
    let buttons = std::array::from_fn(|i| {
        Rect::new(x, top + i as i32 * (BUTTON_H + GAP), BUTTON_W, BUTTON_H)
    });
    let line = Rect::new(x - 8, top - 10 - 3 * 16, BUTTON_W + 8 + EDGE - 4, 3 * 16);
    (buttons, line)
}

/// How much of the window's right side the buttons take, in UI pixels.
pub const SIDE: i32 = BUTTON_W + 2 * EDGE;

/// Draw the buttons and say which was clicked.
pub fn frame(panel: &ScrollPanel, ui: &mut Ui) -> ScrollEvent {
    let ([save, report, back, menu], line) = layout(ui.screen);
    let mut event = ScrollEvent::None;
    if ui.input.escape {
        event = ScrollEvent::Back;
    }
    for (k, words) in crate::draw::wrap(&panel.line, 1, line.w - 8)
        .iter()
        .take(3)
        .enumerate()
    {
        let words = fit(words, 1, line.w - 8);
        let x = line.right() - 4 - text_width(&words, 1);
        ui.label(x, line.y + k as i32 * 16, 1, theme::LINEN, &words);
    }
    let label = match (panel.saving, panel.saved) {
        (true, _) => "Saving...",
        (_, true) => "Saved",
        _ => "Save picture",
    };
    let can = panel.finished && !panel.saving && !panel.saved;
    if ui.button(save, label, ButtonStyle::Primary, can) {
        event = ScrollEvent::Save;
    }
    if ui.button(report, "Match report", ButtonStyle::Normal, true) {
        event = ScrollEvent::Report;
    }
    if ui.button(back, "Back to the field", ButtonStyle::Normal, true) {
        event = ScrollEvent::Back;
    }
    if ui.button(menu, "Main menu", ButtonStyle::Normal, true) {
        event = ScrollEvent::MainMenu;
    }
    event
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::UiInput;

    fn click(panel: &ScrollPanel, at: Rect) -> ScrollEvent {
        let mut ui = Ui::new();
        let mouse = (at.x + at.w / 2, at.y + at.h / 2);
        let mut event = ScrollEvent::None;
        for (pressed, released) in [(false, false), (true, false), (false, true)] {
            let input = UiInput {
                mouse,
                pressed,
                released,
                ..UiInput::default()
            };
            ui.begin_frame(input, (1280, 720));
            event = frame(panel, &mut ui);
            ui.end_frame();
        }
        event
    }

    #[test]
    fn each_button_does_what_it_says() {
        let ([save, report, back, menu], _) = layout((1280, 720));
        let done = ScrollPanel {
            finished: true,
            ..ScrollPanel::default()
        };
        assert_eq!(click(&done, save), ScrollEvent::Save);
        assert_eq!(click(&done, report), ScrollEvent::Report);
        assert_eq!(click(&done, back), ScrollEvent::Back);
        assert_eq!(click(&done, menu), ScrollEvent::MainMenu);
        // Not before the paint is dry, nor twice.
        let wet = ScrollPanel::default();
        assert_eq!(click(&wet, save), ScrollEvent::None);
        let kept = ScrollPanel {
            saved: true,
            ..done
        };
        assert_eq!(click(&kept, save), ScrollEvent::None);
    }

    #[test]
    fn the_buttons_fit_every_window() {
        for screen in [(800, 600), (1024, 768), (1280, 720), (1920, 1080)] {
            let (buttons, line) = layout(screen);
            for r in buttons.into_iter().chain([line]) {
                assert!(r.x >= 0 && r.y >= 0 && r.right() <= screen.0 && r.bottom() <= screen.1);
            }
            for label in [
                "Save picture",
                "Match report",
                "Back to the field",
                "Main menu",
            ] {
                assert!(text_width(label, 1) <= BUTTON_W - 16, "{label}");
            }
        }
    }
}
