//! Faction power buttons (Conquest): a short row over the battlefield, just
//! under the top bar's faction meter (Resonance or Honor). Docs: docs/08-ui-ux.md#screen-layout-1080p-reference.
//!
//! The game says what each button is called, what its second line says
//! (the price, or why it can't be used now) and whether it can be pressed;
//! this draws the row and reports which one was clicked. A button that is
//! [`SlotState::Blocked`] is dim but still clicks, so the game can say why.

use crate::draw::{DrawList, Rect, fit, text_width};
use crate::hud::{HudEvent, HudInput, SlotState, WIDGET_POWER, muted_ink, slot_colors, slot_face};
use crate::keys::{self, Action};
use crate::ui::{Press, theme};

/// The default key of each button, first to last; the player's own are
/// [`crate::keys`]'s.
pub const POWER_KEYS: [&str; 4] = ["F2", "F3", "F4", "F5"];
/// Wide enough for "Banner of the Ancestors" beside its key.
const BUTTON_W: i32 = 216;
const BUTTON_H: i32 = 42;
const GAP: i32 = 4;
const MARGIN: i32 = 8;
/// How far the row of buttons reaches down from the field's top, with a
/// gap under it: text drawn there goes below this.
pub const ROW_BOTTOM: i32 = MARGIN + BUTTON_H + GAP;
/// The row starts this far in from the screen's left edge, clear of an
/// alert badge on it.
const INDENT: i32 = 40;

/// One power's button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PowerButton<'a> {
    pub name: &'a str,
    /// The second line: its price, or why it can't be used now.
    pub detail: &'a str,
    pub state: SlotState,
}

/// How wide a button is: narrower where a full row would leave the `field`.
fn button_width(field: Rect) -> i32 {
    BUTTON_W.min((field.w - INDENT) / POWER_KEYS.len() as i32 - GAP)
}

/// Where a row of `n` buttons ends, from the `field`'s left edge.
pub(crate) fn row_right(field: Rect, n: usize) -> i32 {
    INDENT + n as i32 * (button_width(field) + GAP)
}

/// The buttons alone, without the indent before them.
pub(crate) fn buttons_rect(field: Rect, n: usize) -> Option<Rect> {
    row_rect(field, n).map(|r| Rect::new(r.x + INDENT, r.y, r.w - INDENT, r.h))
}

/// The ground a row of `n` buttons takes, if there are any.
pub fn row_rect(field: Rect, n: usize) -> Option<Rect> {
    (n > 0).then(|| Rect::new(field.x, field.y, row_right(field, n), ROW_BOTTOM))
}

/// Where button `i` sits: a row from the `field`'s top-left corner.
pub(crate) fn button_rect(field: Rect, i: usize) -> Rect {
    let w = button_width(field);
    Rect::new(
        field.x + INDENT + i as i32 * (w + GAP),
        field.y + MARGIN,
        w,
        BUTTON_H,
    )
}

/// Draw the buttons (at most [`POWER_KEYS`]' length), report a click as
/// [`HudEvent::Power`], and note in `over` each rectangle that now takes
/// the mouse from the battlefield. `field` is the screen between the bars.
pub(crate) fn draw(
    draw: &mut DrawList,
    field: Rect,
    input: HudInput,
    press: &mut Press,
    buttons: &[PowerButton],
    over: &mut Vec<Rect>,
    events: &mut Vec<HudEvent>,
) {
    for (i, b) in buttons.iter().take(POWER_KEYS.len()).enumerate() {
        let r = button_rect(field, i);
        let hot = b.state == SlotState::Ready && r.contains(input.mouse.0, input.mouse.1);
        let (clicked, _) = press.widget(
            WIDGET_POWER + i as u32,
            r,
            input.mouse,
            b.state != SlotState::Off && input.left_pressed,
            input.left_released,
        );
        if clicked && b.state != SlotState::Off {
            events.push(HudEvent::Power(i));
        }
        let (_, text) = slot_colors(b.state, hot);
        slot_face(draw, r, b.state, hot, false);
        let inner = r.inset(5);
        let key = &*keys::label(Action::power(i));
        let key_color = if b.state == SlotState::Off || b.state == SlotState::Blocked {
            muted_ink()
        } else {
            theme::GOLD
        };
        draw.text(inner.x, inner.y, 1, key_color, key);
        let x = inner.x + text_width(key, 1) + 8;
        draw.text(x, inner.y, 1, text, &fit(b.name, 1, inner.right() - x));
        draw.text(
            inner.x,
            inner.y + 16,
            1,
            muted_ink(),
            &fit(b.detail, 1, inner.w),
        );
        over.push(r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELD: Rect = Rect::new(0, 26, 1280, 566);

    fn click_at(r: Rect) -> HudInput {
        HudInput {
            mouse: (r.x + 5, r.y + 5),
            left_pressed: true,
            left_released: true,
            ..HudInput::default()
        }
    }

    fn frame(buttons: &[PowerButton], input: HudInput) -> (Vec<HudEvent>, Vec<Rect>, DrawList) {
        let (mut d, mut over, mut events) = (DrawList::default(), Vec::new(), Vec::new());
        let mut press = Press::default();
        draw(
            &mut d,
            FIELD,
            input,
            &mut press,
            buttons,
            &mut over,
            &mut events,
        );
        (events, over, d)
    }

    #[test]
    fn text_below_the_row_clears_the_buttons() {
        assert!(FIELD.y + ROW_BOTTOM > button_rect(FIELD, 0).bottom());
    }

    fn button(state: SlotState) -> PowerButton<'static> {
        PowerButton {
            name: "Overclock",
            detail: "20 Resonance",
            state,
        }
    }

    #[test]
    fn buttons_sit_in_a_row_under_the_top_bar() {
        let (a, b) = (button_rect(FIELD, 0), button_rect(FIELD, 1));
        assert!(a.y >= FIELD.y && a.y == b.y);
        assert!(a.right() < b.x, "side by side with a gap");
        assert!(a.x > 0 && b.right() < FIELD.right());
        // A full row fits the smallest screen too.
        let small = Rect::new(0, 36, 853, 276);
        assert!(button_rect(small, POWER_KEYS.len() - 1).right() < small.right());
    }

    #[test]
    fn a_ready_or_blocked_button_clicks_and_an_off_one_does_not() {
        let buttons = [
            button(SlotState::Ready),
            button(SlotState::Blocked),
            button(SlotState::Off),
        ];
        for (i, want) in [
            (0, vec![HudEvent::Power(0)]),
            (1, vec![HudEvent::Power(1)]),
            (2, vec![]),
        ] {
            let (events, _, _) = frame(&buttons, click_at(button_rect(FIELD, i)));
            assert_eq!(events, want, "button {i}");
        }
        // Not on the press alone.
        let mut press_only = click_at(button_rect(FIELD, 0));
        press_only.left_released = false;
        assert!(frame(&buttons, press_only).0.is_empty());
    }

    #[test]
    fn the_buttons_take_the_mouse_from_the_battlefield() {
        let buttons = [button(SlotState::Ready), button(SlotState::Ready)];
        let (_, over, _) = frame(&buttons, HudInput::default());
        assert_eq!(over, [button_rect(FIELD, 0), button_rect(FIELD, 1)]);
        assert!(frame(&[], HudInput::default()).1.is_empty());
    }

    #[test]
    fn a_button_says_its_key_name_and_second_line_and_armed_stands_out() {
        let ready = frame(&[button(SlotState::Ready)], HudInput::default()).2;
        let armed = frame(&[button(SlotState::Armed)], HudInput::default()).2;
        let blocked = frame(&[button(SlotState::Blocked)], HudInput::default()).2;
        // The button, and a quad a letter of "F2", "Overclock"
        // and "20 Resonance".
        let letters = "F2Overclock20Resonance".len();
        assert!(ready.quads.len() > letters, "{}", ready.quads.len());
        let has = |d: &DrawList, c| d.quads.iter().any(|q| q.color == c);
        assert!(has(&armed, theme::LINEN) && !has(&ready, theme::LINEN));
        let (dim, _) = slot_colors(SlotState::Blocked, false);
        assert!(has(&blocked, dim) && !has(&ready, dim));
        assert!(has(&ready, theme::INK) && !has(&blocked, theme::INK));
    }

    #[test]
    fn the_longest_power_name_fits_its_button_whole() {
        let long = PowerButton {
            name: "Banner of the Ancestors",
            detail: "Needs 35 Honor",
            state: SlotState::Ready,
        };
        let (a, b) = (
            frame(&[long], HudInput::default()).2,
            frame(&[PowerButton { name: "", ..long }], HudInput::default()).2,
        );
        assert_eq!(
            a.quads.len() - b.quads.len(),
            "Banner of the Ancestors"
                .chars()
                .filter(|c| *c != ' ')
                .count()
        );
    }

    #[test]
    fn only_as_many_buttons_as_there_are_keys_are_drawn() {
        let many = [button(SlotState::Ready); 6];
        let (_, over, _) = frame(&many, HudInput::default());
        assert_eq!(over.len(), POWER_KEYS.len());
    }
}
