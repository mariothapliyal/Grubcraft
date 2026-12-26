//! The order grid's buttons: pictures, prices, locks and keys.

use crate::draw::{Color, DrawList, Rect, fit, mix, text_width};
use crate::hud::data::{GridSlot, HandOverButton, HudData, HudEvent, HudInput, SlotState};
use crate::hud::tips::Tip;
use crate::hud::{
    GRID_SLOTS, HERO_ABILITIES, HERO_SLOT_FIRST, Hud, HudLayout, ICON_METAL, TOP_BAR_HEIGHT,
    grid_cell, island, muted_ink,
};
use crate::icons::Icon;
use crate::keys::Action;
use crate::skin::{Fade, PLAIN, Part};
use crate::ui::theme;
use crate::{icons, keys, portraits};

/// The key text of a grid slot's tooltip: the grid key, and for a hero's
/// ability also its key from the hero's eye (F6: 1 and 2, docs/46).
pub(super) fn slot_key_text(i: usize, icon: Icon) -> String {
    let hero = (HERO_SLOT_FIRST..HERO_SLOT_FIRST + HERO_ABILITIES).contains(&i)
        && matches!(icon, Icon::Skill | Icon::Ultimate);
    if hero {
        let key = keys::label(Action::slot(i));
        format!("{key} or {} in F6 view", i - HERO_SLOT_FIRST + 1)
    } else {
        keys::label(Action::slot(i))
    }
}

const WIDGET_SLOT: u32 = 3 << 24;

const WIDGET_RANSOM: u32 = 17 << 24;

const WIDGET_RECRUIT: u32 = 18 << 24;

const WIDGET_EXECUTE: u32 = 19 << 24;

const WIDGET_BEACON: u32 = 21 << 24;

const TIP_RANSOM: u32 = 104;

const TIP_RECRUIT: u32 = 105;

const TIP_EXECUTE: u32 = 106;

const TIP_BEACON: u32 = 108;

/// A button's background and text colours: dim while it can't be used, lit
/// under the mouse (`hot`) and bronze while it waits for a click.
pub(crate) fn slot_colors(state: SlotState, hot: bool) -> (Color, Color) {
    match state {
        SlotState::Off | SlotState::Blocked => (theme::CLOTH_OFF, muted_ink()),
        SlotState::Ready if hot => (theme::CLOTH_HOT, theme::LINEN),
        SlotState::Ready => (theme::CLOTH, theme::INK),
        SlotState::Armed => (theme::CHOSEN, theme::LINEN),
    }
}

/// A command button's sunk face and metal frame.
pub(crate) fn slot_face(draw: &mut DrawList, r: Rect, state: SlotState, hot: bool, down: bool) {
    let (mut back, _) = slot_colors(state, hot);
    if down {
        back = mix(back, theme::EDGE, 0.35);
    }
    if state == SlotState::Armed {
        draw.shade(r, 8, [255, 176, 84, 130]);
    }
    draw.leather(r.inset(2), 3, back);
    if hot || state == SlotState::Armed {
        draw.fade(r.inset(2), Fade::Up, [255, 168, 80, 60]);
    }
    let (part, tint) = match state {
        SlotState::Armed => (Part::SlotGold, PLAIN),
        SlotState::Ready if hot => (Part::SlotGold, PLAIN),
        SlotState::Ready => (Part::SlotHot, PLAIN),
        _ => (Part::Slot, [170, 170, 170, 255]),
    };
    draw.frame(r, part, tint);
}

/// A button that builds, trains or hires: the portrait down its left side,
/// dimmed when the button can't be pressed, with the key, the price and the
/// name over it on patches of the button's own colour.
fn pictured_slot(
    draw: &mut DrawList,
    cell: Rect,
    slot: &GridSlot,
    picture: u16,
    (key, key_ink): (&str, Color),
    (back, text): (Color, Color),
) {
    let lit = slot.state != SlotState::Off;
    let tint = if lit {
        portraits::LIT
    } else {
        portraits::DIMMED
    };
    // A name of two lines stands clear of the picture, which gives up room
    // for it, down to a size that still reads.
    let inner = cell.inset(3);
    let two = |width: i32| {
        if slot.detail.is_empty() {
            label_lines(slot.label, width)
        } else {
            vec![fit(slot.label, 1, width), fit(slot.detail, 1, width)]
        }
    };
    let full = cell.h - 4;
    let mut lines = two(inner.w - 2);
    let mut side = full;
    if lines.len() == 2 {
        let widest = |l: &[String]| l.iter().map(|l| text_width(l, 1)).max().unwrap_or(0);
        if cell.w - 6 - widest(&lines) < PICTURE_MIN {
            lines = two(cell.w - 6 - PICTURE_MIN);
        }
        side = (cell.w - 6 - widest(&lines)).clamp(PICTURE_MIN.min(full), full);
    }
    let at = Rect::new(cell.x + 2, cell.y + 2, side, side);
    portraits::plated(draw, at, picture, tint);
    let edge = Rect::new(at.right() - side / 3, at.y, side / 3, side);
    draw.fade(edge, Fade::Left, back);
    let top = inner.y - 2;
    portraits::caption(draw, (inner.x + 1, top), key, key_ink, back);
    // Clear of the border at both ends.
    let mut right = |t: &str, y: i32| {
        let x = inner.right() - 1 - text_width(t, 1);
        portraits::caption(draw, (x, y), t, text, back);
    };
    let first = inner.bottom() - 14 * lines.len() as i32 - 1;
    for (k, line) in lines.iter().enumerate() {
        right(line, first + 14 * k as i32);
    }
    let mut x = inner.right() - 1 - text_width(slot.price, 1);
    for (part, ink) in price_parts(slot.price, slot.short, text, slot.state == SlotState::Off) {
        portraits::caption(draw, (x, top), part, ink, back);
        x += text_width(part, 1);
    }
}

/// The smallest a button's picture gets to make room for its name.
const PICTURE_MIN: i32 = 24;

/// The ink of one part of a price: red where it is `short`, else `over`,
/// else its `own`.
pub(crate) fn price_ink(short: bool, over: Option<Color>, own: Color) -> Color {
    if short {
        theme::BAD_INK
    } else {
        over.unwrap_or(own)
    }
}

/// A price ("180/40") cut into its Grub and its Marrow, what is short of
/// either in red, and all of it in `ink` on a button that is `off`.
pub(super) fn price_parts(
    price: &str,
    short: [bool; 2],
    ink: Color,
    off: bool,
) -> Vec<(&str, Color)> {
    let pick = |short, own| price_ink(short, off.then_some(ink), own);
    match price.find('/') {
        _ if price.is_empty() => Vec::new(),
        Some(at) => vec![
            (&price[..at], pick(short[0], theme::GRUB)),
            (&price[at..=at], ink),
            (&price[at + 1..], pick(short[1], theme::MARROW)),
        ],
        None => vec![(price, pick(short[0], theme::GRUB))],
    }
}

/// A price in words: "180 Grub, 40 Marrow".
fn price_words(price: &str) -> String {
    match price.split_once('/') {
        Some((grub, marrow)) => format!("{grub} Grub, {marrow} Marrow"),
        None if price.bytes().all(|b| b.is_ascii_digit()) => format!("{price} Grub"),
        None => price.to_string(),
    }
}

/// The badge on a blocked button, its top left corner at `at`: the tier it
/// needs ("T2"), or a lock.
fn lock_badge(draw: &mut DrawList, at: (i32, i32), lock: u8) {
    let tier = if lock == 0 {
        String::new()
    } else {
        format!("T{lock}")
    };
    let w = (text_width(&tier, 1) + 4).max(14);
    let r = Rect::new(at.0, at.1, w, 14);
    draw.fill(r, 3, 0, theme::EDGE);
    if tier.is_empty() {
        icons::icon(draw, r.inset(1), Icon::Lock, theme::WELD);
    } else {
        draw.text(r.x + 2, r.y - 1, 1, theme::LINEN, &tier);
    }
}

/// A slot's name in at most two lines of `width` pixels: whole where it
/// fits, breaking at a space or a hyphen, or else (without its "The") inside
/// a word too long for a line. With no room for that either it loses what
/// follows an "of" ("Sanctum of Echoes") or the words before its last
/// ("Workshop" of "Ember Workshop"), as those say most of what it is.
pub(crate) fn label_lines(name: &str, width: i32) -> Vec<String> {
    let fits = |t: &str| text_width(t, 1) <= width;
    // Of `name` cut in two at each of `cuts`, with `mark` at the end of the
    // first line, the pair whose wider line is the narrowest.
    let best = |name: &str, cuts: &mut dyn Iterator<Item = usize>, mark: &str| {
        cuts.map(|at| {
            let (a, b) = name.split_at(at);
            [format!("{}{mark}", a.trim_end()), b.to_string()]
        })
        .filter(|lines| lines.iter().all(|l| fits(l)))
        .min_by_key(|[a, b]| text_width(a, 1).max(text_width(b, 1)))
        .map(Vec::from)
    };
    let mut name = name.trim();
    loop {
        if fits(name) {
            return vec![name.to_string()];
        }
        let mut gaps = name.match_indices([' ', '-']).map(|(at, _)| at + 1);
        if let Some(lines) = best(name, &mut gaps, "") {
            return lines;
        }
        if let Some(rest) = name.strip_prefix("The ") {
            name = rest;
            continue;
        }
        let long = name.split([' ', '-']).find(|w| !fits(w));
        if let Some((word, at)) = long.and_then(|w| Some((w, name.find(w)?)))
            && let Some(lines) = best(name, &mut syllables(word).map(|i| at + i), "-")
        {
            return lines;
        }
        let head = name.split_once(" of ").map(|(head, _)| head);
        match head.or_else(|| name.split_once([' ', '-']).map(|(_, rest)| rest)) {
            Some(shorter) => name = shorter,
            None => return vec![fit(name, 1, width)],
        }
    }
}

/// Where `word` may be broken by a hyphen: before a consonant (or a pair
/// that sounds as one) with a vowel after it, not at either end.
fn syllables(word: &str) -> impl Iterator<Item = usize> {
    let vowel = |b: Option<&u8>| b.is_some_and(|b| b"aeiouy".contains(b));
    (2..word.len().saturating_sub(2)).filter(move |&i| {
        let rest = &word.as_bytes()[i..];
        let pair = rest.get(1) == Some(&b'h') && b"cpstw".contains(&rest[0]);
        let split_pair = rest[0] == b'h' && b"cpstw".contains(&word.as_bytes()[i - 1]);
        let onset = if pair { 2 } else { 1 };
        rest[0].is_ascii_lowercase()
            && !vowel(rest.first())
            && !split_pair
            && vowel(rest.get(onset))
    })
}

type OrderChip<'a> = (HandOverButton<'a>, u32, u32, &'static str, HudEvent);

/// The buttons behind the prisoners' chip that are there now.
pub(super) fn order_chips<'a>(data: &HudData<'a>) -> Vec<OrderChip<'a>> {
    [
        (
            data.ransom,
            WIDGET_RANSOM,
            TIP_RANSOM,
            "Ransom",
            HudEvent::Ransom,
        ),
        (
            data.recruit,
            WIDGET_RECRUIT,
            TIP_RECRUIT,
            "Recruit",
            HudEvent::Recruit,
        ),
        (
            data.execute,
            WIDGET_EXECUTE,
            TIP_EXECUTE,
            "Execute",
            HudEvent::Execute,
        ),
        (
            data.beacon,
            WIDGET_BEACON,
            TIP_BEACON,
            "Light the beacon",
            HudEvent::LightBeacon,
        ),
    ]
    .into_iter()
    .filter_map(|(h, widget, tip, name, event)| Some((h?, widget, tip, name, event)))
    .collect()
}

/// What the chip over `orders` is called, and its picture.
pub(super) fn orders_name(orders: &[OrderChip]) -> (&'static str, Icon) {
    if orders.iter().all(|o| o.1 == WIDGET_BEACON) {
        ("Beacon", Icon::Torch)
    } else {
        ("Prisoners", Icon::Spear)
    }
}

impl Hud {
    /// The panel under the prisoners' chip: its buttons, one under another.
    /// Hands back where it stands, if it is open.
    pub(super) fn draw_orders(
        &mut self,
        draw: &mut DrawList,
        screen: (i32, i32),
        input: HudInput,
        data: &HudData,
        events: &mut Vec<HudEvent>,
    ) -> Option<Rect> {
        let chip = self.orders_chip.filter(|_| self.orders_open)?;
        let chips = order_chips(data);
        let w = 16
            + (chips.iter())
                .map(|c| 34 + text_width(c.0.label, 1))
                .max()
                .unwrap_or(0);
        let h = 16 + chips.len() as i32 * 30 - 6;
        let x = (chip.right() - w).clamp(4, (screen.0 - w - 4).max(4));
        let r = Rect::new(x, TOP_BAR_HEIGHT + 2, w, h);
        // A click anywhere else puts it away.
        if input.left_pressed
            && !r.contains(input.mouse.0, input.mouse.1)
            && !chip.contains(input.mouse.0, input.mouse.1)
        {
            self.orders_open = false;
            return None;
        }
        island(draw, r);
        self.over.push(r);
        for (i, (h, widget, tip, name, event)) in chips.into_iter().enumerate() {
            let b = Rect::new(r.x + 8, r.y + 10 + i as i32 * 30, r.w - 16, 24);
            let hot = self.top_button(
                draw,
                b,
                widget,
                input,
                false,
                h.lit,
                Icon::Flag,
                h.label,
                &event,
                events,
            );
            if hot {
                self.tip = Some(Tip {
                    id: tip,
                    anchor: b,
                    name: name.into(),
                    key: String::new(),
                    text: h.tip.to_string(),
                    note: String::new(),
                });
            }
        }
        Some(r)
    }

    pub(super) fn grid(
        &mut self,
        draw: &mut DrawList,
        layout: &HudLayout,
        input: HudInput,
        slots: &[GridSlot; GRID_SLOTS],
        events: &mut Vec<HudEvent>,
    ) {
        for (i, slot) in slots.iter().enumerate() {
            let Some(cell) = grid_cell(layout.grid, i) else {
                return;
            };
            let on = slot.state != SlotState::Off;
            // A slot that means nothing for the selection is bare.
            if !on && slot.label.is_empty() {
                draw.fill(cell.inset(1), 3, 0, [12, 11, 11, 150]);
                draw.outline(cell.inset(1), 3, 2, [70, 62, 52, 130]);
                continue;
            }
            let over = cell.contains(input.mouse.0, input.mouse.1);
            let hot = slot.state == SlotState::Ready && over;
            let (clicked, down) = self.press.widget(
                WIDGET_SLOT + i as u32,
                cell,
                input.mouse,
                on && input.left_pressed,
                input.left_released,
            );
            // A slot that went off between the press and the release is no click.
            if clicked && on {
                events.push(HudEvent::Command(i));
            }
            if over && !slot.label.is_empty() {
                self.tip = Some(Tip {
                    id: i as u32,
                    anchor: cell,
                    name: slot.label.to_string(),
                    key: slot_key_text(i, slot.icon),
                    text: slot.tip.to_string(),
                    note: match slot.state {
                        SlotState::Off => "Not available now".to_string(),
                        _ if !slot.why.is_empty() => slot.why.to_string(),
                        _ if slot.price.is_empty() => slot.detail.to_string(),
                        _ => price_words(slot.price),
                    },
                });
            }
            // A blocked button keeps its ink: what is short, or its badge,
            // says why.
            let (back, text) = match slot.state {
                SlotState::Blocked => (theme::CLOTH_OFF, theme::INK),
                state => slot_colors(state, hot),
            };
            slot_face(draw, cell, slot.state, hot, down && on);
            let inner = cell.inset(3);
            let key = &*keys::cell_label(Action::slot(i));
            let key_ink = if on { theme::GOLD } else { text };
            if let Some(picture) = slot.picture {
                pictured_slot(draw, cell, slot, picture, (key, key_ink), (back, text));
                if let Some(lock) = slot.lock {
                    lock_badge(draw, (cell.x + 3, cell.bottom() - 17), lock);
                }
                continue;
            }
            // By the key: the name fills the rows below.
            if let Some(lock) = slot.lock {
                lock_badge(draw, (inner.x + 12, cell.y + 3), lock);
            }
            draw.text(inner.x, inner.y - 2, 1, key_ink, key);
            let middle = |t: &str| inner.x + (inner.w - text_width(t, 1)) / 2;
            let lines = if slot.detail.is_empty() {
                // Clear of the border at both ends.
                label_lines(slot.label, inner.w - 2)
            } else {
                vec![fit(slot.label, 1, inner.w), fit(slot.detail, 1, inner.w)]
            };
            if slot.price.is_empty() && lines.len() == 1 {
                // The picture over the name.
                let side = (inner.h - 16).min(30);
                let mid = Rect::new(inner.x + (inner.w - side) / 2, inner.y, side, side);
                let metal = match slot.state {
                    SlotState::Off | SlotState::Blocked => muted_ink(),
                    _ if hot => theme::WELD_HI,
                    SlotState::Armed => theme::LINEN,
                    SlotState::Ready => ICON_METAL,
                };
                icons::icon(draw, mid, slot.icon, metal);
                draw.text(middle(&lines[0]), inner.bottom() - 16, 1, text, &lines[0]);
                continue;
            }
            // The price, or a small picture, across from the key; under it
            // one line or two.
            if slot.price.is_empty() {
                let corner = Rect::new(inner.right() - 16, inner.y, 16, 16);
                icons::icon(draw, corner, slot.icon, ICON_METAL);
            } else {
                let x = inner.right() - text_width(slot.price, 1);
                let mut x = x;
                for (part, ink) in
                    price_parts(slot.price, slot.short, text, slot.state == SlotState::Off)
                {
                    draw.text(x, inner.y - 2, 1, ink, part);
                    x += text_width(part, 1);
                }
            }
            let top = inner.y + if lines.len() == 1 { 19 } else { 12 };
            for (k, line) in lines.iter().enumerate() {
                draw.text(middle(line), top + 14 * k as i32, 1, text, line);
            }
        }
    }
}
