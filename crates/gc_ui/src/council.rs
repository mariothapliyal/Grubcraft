//! The war council's buttons in a Siege (docs/48-siege.md, "The war
//! council"): a column of the side's four great moves. The game says what
//! each is called, what its second line says and whether it can be called;
//! this draws them and tells which was clicked. As with the faction powers
//! ([`crate::powers`]), one that can't be called now is dim but still
//! clicks, so the game can say why.

use crate::draw::{DrawList, LINE_H, Rect, fit, text_width, wrap};
use crate::hud::{HudInput, SlotState, muted_ink, slot_colors};
use crate::icons::{Icon, icon};
use crate::ui::{Press, theme};

/// The least width of a button, its height, and the gap under it.
pub const BUTTON_W: i32 = 208;
const BUTTON_H: i32 = 34;
const GAP: i32 = 3;
/// How wide the box that says what a move does is.
const TIP_W: i32 = 250;

/// One move's button.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CouncilButton<'a> {
    pub name: &'a str,
    /// The second line: its price, or why it can't be called now.
    pub detail: &'a str,
    /// What it does, shown while the mouse rests on it.
    pub tip: &'a str,
    pub icon: Icon,
    pub state: SlotState,
    /// How much of its rest is still to go, 0 to 1.
    pub resting: f32,
}

/// How tall a column of `n` buttons is.
pub fn height(n: usize) -> i32 {
    n as i32 * (BUTTON_H + GAP)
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
        input: HudInput,
        buttons: &[CouncilButton],
    ) -> Option<usize> {
        self.over.clear();
        let mut called = None;
        let mut tip = None;
        for (i, b) in buttons.iter().enumerate() {
            let r = Rect::new(x, y + height(i), w, BUTTON_H);
            let over = r.contains(input.mouse.0, input.mouse.1);
            let (clicked, _) = self.press.widget(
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
                tip = Some((r, b.tip));
            }
            let (back, edge, text) = slot_colors(b.state, over && b.state == SlotState::Ready);
            draw.rect(r, back);
            // What is left of its rest drains away along the button.
            let left = (b.resting.clamp(0.0, 1.0) * r.w as f32) as i32;
            if left > 0 {
                draw.rect(Rect::new(r.x, r.y, left, r.h), theme::SHADOW);
            }
            draw.border(r, 2, edge);
            let (pic, words) = r.inset(4).split_left(26);
            icon(draw, pic, b.icon, text);
            let words = Rect::new(words.x + 5, words.y, words.w - 5, words.h);
            draw.text(words.x, words.y - 1, 1, text, &fit(b.name, 1, words.w));
            let detail = fit(b.detail, 1, words.w);
            draw.text(words.x, words.y + 12, 1, muted_ink(), &detail);
            self.over.push(r);
        }
        self.press.end_frame(input.left_released);
        if let Some((r, text)) = tip.filter(|t| !t.1.is_empty()) {
            let lines = wrap(text, 1, TIP_W - 16);
            let w = lines.iter().map(|l| text_width(l, 1)).max().unwrap_or(0) + 16;
            let h = lines.len() as i32 * LINE_H + 10;
            let card = Rect::new((r.x - w - 8).max(0), r.y, w, h);
            draw.shadow(card, 3);
            draw.boxed(card, theme::LINEN, 2);
            for (k, line) in lines.iter().enumerate() {
                let y = card.y + 5 + k as i32 * LINE_H;
                draw.text(card.x + 8, y, 1, theme::INK, line);
            }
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
            detail: "3500 Grub 400 Marrow",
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
            let mouse = (110, 55 + height(i));
            let click = HudInput {
                mouse,
                left_pressed: true,
                left_released: true,
                ..HudInput::default()
            };
            assert_eq!(
                council.frame(&mut d, (100, 50, BUTTON_W), click, &buttons),
                Some(i)
            );
            assert!(council.wants(mouse) && !council.wants((90, 55)));
        }
        council.hide();
        assert!(!council.wants((110, 55)));
    }

    #[test]
    fn a_name_and_a_price_fit_their_button() {
        for text in ["Townsfolk to arms", "3500 Grub 400 Marrow"] {
            assert!(text_width(text, 1) <= BUTTON_W - 8 - 26 - 5, "{text}");
        }
    }
}
