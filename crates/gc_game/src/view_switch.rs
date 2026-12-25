//! The switch at the top of the hero view: Map, First person, Third person,
//! with the one in use lit and, on the others, the key that goes there; and
//! the card of what the keys do, which puts itself away once it has been
//! read (docs/46, "Swapping views").

use gc_ui::draw::{LINE_H, text_height, text_width};
use gc_ui::icons::{self, Icon};
use gc_ui::ui::theme;
use gc_ui::{DrawList, Rect};

/// The three views, left to right: what each is called and the key that
/// goes there from the others.
const VIEWS: [(Icon, &str, &str); 3] = [
    (Icon::Map, "Map", "F6"),
    (Icon::Eye, "First person", "V"),
    (Icon::Helmet, "Third person", "V"),
];

/// How far down the screen the switch stands.
pub const TOP: i32 = 10;
pub const HEIGHT: i32 = 26;
const GAP: i32 = 4;
const ICON: i32 = 16;
const PAD: i32 = 7;

/// How long the card of keys stands open, in seconds with the view up, until
/// H has been pressed.
const CARD_SECS: f32 = 25.0;

/// The card of keys: open at first, then away until H asks for it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Card {
    seen: f32,
    /// What H last said; it wins over the clock.
    chosen: Option<bool>,
}

impl Card {
    /// The hero view was up for `dt` seconds more.
    pub fn step(&mut self, dt: f32) {
        self.seen += dt;
    }

    pub fn open(&self) -> bool {
        self.chosen.unwrap_or(self.seen < CARD_SECS)
    }

    /// H: put it away, or get it back.
    pub fn toggle(&mut self) {
        self.chosen = Some(!self.open());
    }
}

/// How wide a chip is: with its key, so that nothing moves when another
/// lights up.
fn width(word: &str, key: &str) -> i32 {
    PAD + ICON + 5 + text_width(word, 1) + 7 + key_width(key) + PAD - 2
}

fn key_width(key: &str) -> i32 {
    text_width(key, 1) + 8
}

/// Where the three chips are on a screen `screen_w` wide.
pub fn chips(screen_w: i32) -> [Rect; 3] {
    let widths = VIEWS.map(|(_, word, key)| width(word, key));
    let all = widths.iter().sum::<i32>() + 2 * GAP;
    let mut x = (screen_w - all) / 2;
    widths.map(|w| {
        let r = Rect::new(x, TOP, w, HEIGHT);
        x += w + GAP;
        r
    })
}

/// Draw the switch with first or `third` person lit.
pub fn draw(draw: &mut DrawList, screen_w: i32, third: bool) {
    let lit = if third { 2 } else { 1 };
    let chips = chips(screen_w);
    let [first, _, last] = chips;
    let back = Rect::new(first.x - 4, TOP - 4, last.right() - first.x + 8, HEIGHT + 8);
    draw.shadow(back, 3);
    draw.boxed(back, theme::GROUND, 2);
    for (i, (r, (icon, word, key))) in chips.into_iter().zip(VIEWS).enumerate() {
        let on = i == lit;
        draw.boxed(r, if on { theme::CHOSEN } else { theme::CLOTH }, 2);
        let ink = if on { theme::LINEN } else { theme::INK };
        let y = r.y + (r.h - ICON) / 2;
        icons::icon(draw, Rect::new(r.x + PAD, y, ICON, ICON), icon, ink);
        let ty = r.y + (r.h - text_height(1)) / 2;
        let x = r.x + PAD + ICON + 5;
        if on {
            draw.border(r, 2, theme::GOLD);
            draw.text_bold(x, ty, 1, ink, word);
        } else {
            draw.text(x, ty, 1, ink, word);
            key_cap(draw, x + text_width(word, 1) + 7, r, key);
        }
    }
}

/// A key's cap at `x` in the chip `r`.
fn key_cap(draw: &mut DrawList, x: i32, r: Rect, key: &str) {
    let cap = Rect::new(x, r.y + (r.h - LINE_H) / 2 - 1, key_width(key), LINE_H + 2);
    draw.boxed(cap, theme::FIELD, 1);
    draw.text_centered(cap, 1, theme::GOLD, key);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_stands_in_the_middle_and_fits_the_smallest_screen() {
        // 1280 wide at the largest UI scale.
        for w in [682, 1280, 2560] {
            let [a, b, c] = chips(w);
            assert!(a.x >= 4 && c.right() <= w - 4, "{w}: {a:?} {c:?}");
            assert!(a.right() < b.x && b.right() < c.x);
            assert!((a.x - (w - c.right())).abs() <= 1, "in the middle");
        }
    }

    #[test]
    fn the_card_of_keys_puts_itself_away_and_h_brings_it_back() {
        let mut card = Card::default();
        assert!(card.open());
        card.step(CARD_SECS - 1.0);
        assert!(card.open());
        card.step(2.0);
        assert!(!card.open());
        card.toggle();
        card.step(100.0);
        assert!(card.open(), "it stays while it is wanted");
        card.toggle();
        assert!(!card.open());
        let mut early = Card::default();
        early.toggle();
        assert!(!early.open(), "H puts it away at once");
    }
}
