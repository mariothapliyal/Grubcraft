//! The war council's buttons in a Siege (docs/48-siege.md, "The war
//! council"): a column of the side's four great moves. The game says what
//! each is called, what its second line says and whether it can be called;
//! this draws them and tells which was clicked. As with the faction powers
//! ([`crate::powers`]), one that can't be called now is dim but still
//! clicks, so the game can say why.

use crate::draw::{DrawList, Rect, fit, text_width, wrap};
use crate::hud::{
    HudInput, SlotState, muted_ink, slot_colors, slot_face, tip_frame, tip_size,
    tip_title_and_lines,
};
use crate::icons::{Icon, icon};
use crate::ui::{Press, theme};

/// The least width of a button, its height with its price under its name
/// and with both on one line, and the gap under it.
pub const BUTTON_W: i32 = 236;
const BUTTON_H: i32 = 40;
const SMALL_H: i32 = 26;
const GAP: i32 = 3;
/// The side of the picture by a price, and the room between its two parts.
const COIN: i32 = 13;
const COIN_GAP: i32 = 7;
/// How wide the box that says what a move does is.
const TIP_W: i32 = 250;

/// One move's button.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CouncilButton<'a> {
    pub name: &'a str,
    /// Its price in Grub and Marrow, and whether each is short.
    pub price: [u32; 2],
    pub short: [bool; 2],
    /// Why it can't be called now, in the price's place; empty for none.
    pub detail: &'a str,
    /// What it does, shown while the mouse rests on it.
    pub tip: &'a str,
    pub icon: Icon,
    pub state: SlotState,
    /// How much of its rest is still to go, 0 to 1.
    pub resting: f32,
}

fn button_h(small: bool) -> i32 {
    if small { SMALL_H } else { BUTTON_H }
}

/// How tall a column of `n` buttons is, `small` for one line a button.
pub fn height(n: usize, small: bool) -> i32 {
    n as i32 * (button_h(small) + GAP)
}

/// How wide a price is drawn.
fn price_width(price: [u32; 2]) -> i32 {
    let one = |n: u32| COIN + 3 + text_width(&n.to_string(), 1);
    one(price[0]) + COIN_GAP + one(price[1])
}

/// A button's price, each part by its own picture and in its own colour,
/// red where it is short, and quiet on a button that can't be pressed.
fn draw_price(draw: &mut DrawList, (mut x, y): (i32, i32), b: &CouncilButton, hot: bool) {
    let kinds = [(Icon::Grub, theme::GRUB), (Icon::Marrow, theme::MARROW)];
    for (k, (pic, own)) in kinds.into_iter().enumerate() {
        icon(draw, Rect::new(x, y + 1, COIN, COIN), pic, own);
        let n = b.price[k].to_string();
        let ink = match (b.short[k], hot) {
            (true, _) => theme::BAD_INK,
            (_, true) => theme::LINEN,
            _ => own,
        };
        draw.text(x + COIN + 3, y, 1, ink, &n);
        x += COIN + 3 + text_width(&n, 1) + COIN_GAP;
    }
}

/// The buttons, with what the mouse went down on and where they were drawn.
#[derive(Debug, Default)]
pub struct Council {
    press: Press,
    over: Vec<Rect>,
}

impl Council {
    /// Whether the mouse at `mouse` is on a button as last drawn.
    pub fn wants(&self, mouse: (i32, i32)) -> bool {
        self.over.iter().any(|r| r.contains(mouse.0, mouse.1))
    }

    /// Nothing is drawn this frame.
    pub fn hide(&mut self) {
        self.over.clear();
        self.press = Press::default();
    }

    /// Draw `buttons` down from (`x`, `y`), `w` wide: the one clicked, if
    /// any.
    pub fn frame(
        &mut self,
        draw: &mut DrawList,
        (x, y, w): (i32, i32, i32),
        small: bool,
        input: HudInput,
        buttons: &[CouncilButton],
    ) -> Option<usize> {
        self.over.clear();
        let mut called = None;
        let mut tip = None;
        for (i, b) in buttons.iter().enumerate() {
            let r = Rect::new(x, y + height(i, small), w, button_h(small));
            let over = r.contains(input.mouse.0, input.mouse.1);
            let (clicked, down) = self.press.widget(
                i as u32,
                r,
                input.mouse,
                input.left_pressed,
                input.left_released,
            );
            if clicked {
                called = Some(i);
            }
            if over {
                tip = Some((r, b.name, b.tip));
            }
            let hot = over && b.state == SlotState::Ready;
            let (_, text) = slot_colors(b.state, hot);
            slot_face(draw, r, b.state, hot, down);
            let pic = r.h - if small { 8 } else { 14 };
            let pic = Rect::new(r.x + 6, r.y + (r.h - pic) / 2, pic, pic);
            icon(draw, pic, b.icon, text);
            let (left, right) = (pic.right() + 7, r.right() - 7);
            let wide = if b.detail.is_empty() {
                price_width(b.price)
            } else {
                text_width(b.detail, 1)
            };
            // The price stands under the name, or at the line's end.
            let (under, room) = if small {
                let x = (right - wide).max(left);
                ((x, r.y + 5), x - left - 6)
            } else {
                ((left, r.y + 20), right - left)
            };
            draw.text(left, r.y + 5, 1, text, &fit(b.name, 1, room));
            if b.detail.is_empty() {
                draw_price(draw, under, b, hot);
            } else {
                let ink = match b.state {
                    SlotState::Armed => theme::LINEN,
                    _ => muted_ink(),
                };
                let detail = fit(b.detail, 1, right - under.0);
                draw.text(under.0, under.1, 1, ink, &detail);
            }
            // While it rests, a thread of gold along its foot fills up.
            let rest = b.resting.clamp(0.0, 1.0);
            if rest > 0.0 {
                let track = Rect::new(r.x + 5, r.bottom() - 5, r.w - 10, 2);
                draw.meter(track, 1.0 - rest, theme::WELD, theme::EDGE);
            }
            self.over.push(r);
        }
        self.press.end_frame(input.left_released);
        if let Some((r, title, text)) = tip.filter(|t| !t.2.is_empty()) {
            let lines = wrap(text, 1, TIP_W);
            let wide = lines.iter().map(|l| text_width(l, 1)).max().unwrap_or(0);
            let (w, h) = tip_size(wide.max(text_width(title, 1) + 8), lines.len() + 1);
            let card = Rect::new((r.x - w - 8).max(0), r.y, w, h);
            tip_frame(draw, card);
            tip_title_and_lines(draw, card, title, &lines);
        }
        called
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(state: SlotState) -> CouncilButton<'static> {
        CouncilButton {
            name: "Bombardment",
            price: [3500, 400],
            short: [false; 2],
            detail: "",
            tip: "Stones fall on a circle of ground.",
            icon: Icon::Fire,
            state,
            resting: 0.0,
        }
    }

    #[test]
    fn a_button_clicks_even_when_it_cant_be_called_and_takes_the_mouse() {
        let buttons = [button(SlotState::Ready), button(SlotState::Blocked)];
        let mut council = Council::default();
        for i in 0..2 {
            let mut d = DrawList::default();
            let mouse = (110, 55 + height(i, false));
            let click = HudInput {
                mouse,
                left_pressed: true,
                left_released: true,
                ..HudInput::default()
            };
            assert_eq!(
                council.frame(&mut d, (100, 50, BUTTON_W), false, click, &buttons),
                Some(i)
            );
            assert!(council.wants(mouse) && !council.wants((90, 55)));
        }
        council.hide();
        assert!(!council.wants((110, 55)));
    }

    #[test]
    fn a_name_and_a_price_fit_on_one_line() {
        let room = BUTTON_W - 6 - (SMALL_H - 8) - 7 - 7;
        let name = text_width("Great assault", 1).max(text_width("Bombardment", 1));
        assert!(name + 6 + price_width([3500, 400]) <= room);
    }
}
