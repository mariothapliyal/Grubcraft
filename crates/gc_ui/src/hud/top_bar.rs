//! The bar along the top.

use crate::conquest::STOCK_TIPS;
use crate::draw::{Color, DrawList, Rect, fit, text_width};
use crate::hud::data::{HudData, HudEvent, HudInput, SlotState, StatusStrip};
use crate::hud::slots::{order_chips, orders_name, slot_face};
use crate::hud::tips::Tip;
use crate::hud::{
    Hud, HudLayout, ICON_METAL, MARGIN, WIDGET_GUIDE, WIDGET_HELP, WIDGET_PLACE, muted_ink, rgb,
};
use crate::icons::Icon;
use crate::skin::Fade;
use crate::ui::theme;
use crate::{conquest, hero, icons};

const WIDGET_HANDOVER: u32 = 15 << 24;

const WIDGET_DISMISS: u32 = 20 << 24;

const WIDGET_ORDERS: u32 = 24 << 24;

const WIDGET_HERO_VIEW: u32 = 25 << 24;

/// Widget id of the Help button's tooltip; grid slots use their index.
const TIP_HELP: u32 = 100;

const TIP_GUIDE: u32 = 101;

const TIP_PLACE: u32 = 102;

const TIP_HANDOVER: u32 = 103;

const TIP_DISMISS: u32 = 107;

const TIP_SKY: u32 = 174;

const TIP_SEASON: u32 = 175;

const TIP_ORDERS: u32 = 176;

const TIP_HERO_VIEW: u32 = 177;

const TIP_STOCK: u32 = 190;

/// A square chip with its picture alone.
const ICON_CHIP_W: i32 = 28;

/// How many steps the top bar's chips can say less by.
const TIGHTEST: u8 = 5;

/// A button of the top bar: `(down, hot, lit)`.
fn top_chip(draw: &mut DrawList, r: Rect, state: (bool, bool, bool), icon: Icon, word: &str) {
    let (down, hot, lit) = state;
    let ink = match (lit, hot) {
        (false, _) => muted_ink(),
        (_, true) => theme::LINEN,
        _ => theme::INK,
    };
    let state = if lit {
        SlotState::Ready
    } else {
        SlotState::Off
    };
    slot_face(draw, r, state, hot && lit, down);
    let x = if word.is_empty() {
        r.x + (r.w - 16) / 2
    } else {
        r.x + 6
    };
    let metal = if lit { ICON_METAL } else { muted_ink() };
    icons::icon(draw, Rect::new(x, r.y + 4, 16, 16), icon, metal);
    if !word.is_empty() {
        draw.text_bold(r.x + 25, r.y + (r.h - 16) / 2, 1, ink, word);
    }
}

/// How wide a weld button is with its picture and `label`, or its picture
/// alone.
fn worded(label: &str, words: bool) -> i32 {
    if words {
        34 + text_width(label, 1)
    } else {
        ICON_CHIP_W
    }
}

fn status_width(icon: Icon, text: &str) -> i32 {
    match (icon, text.is_empty()) {
        (Icon::None, _) => 16 + text_width(text, 1),
        (_, true) => ICON_CHIP_W,
        _ => 32 + text_width(text, 1),
    }
}

/// "Autumn: harvest", or "Autumn" where room is short.
fn season_text(season: &str, tight: u8) -> &str {
    match season.split_once(':') {
        Some((short, _)) if tight >= 1 => short,
        _ => season,
    }
}

/// The most a side's name takes of the top bar where room is short.
const SHORT_SIDE_W: i32 = 90;

fn mode_text(st: &StatusStrip, tight: u8) -> String {
    match (st.side.is_empty(), tight >= 3) {
        (true, _) => st.mode.to_string(),
        (false, true) if tight == TIGHTEST => fit(st.side, 1, SHORT_SIDE_W * 2 / 3),
        (false, true) => fit(st.side, 1, SHORT_SIDE_W),
        (false, false) => format!("{}: {}", st.mode, st.side),
    }
}

/// How wide the top bar's chips are, each with its gap, saying as much as
/// `tight` lets them.
fn chips_width(data: &HudData, tight: u8) -> i32 {
    const GAP: i32 = 6;
    let st = data.status;
    let button = |name: &str| {
        if tight < 2 {
            48 + text_width(name, 1)
        } else {
            ICON_CHIP_W
        }
    };
    let mut widths = vec![button("Help"), button("Guide")];
    if data.picker.is_some() {
        widths.push(button("Place"));
    }
    if let Some(h) = data.handover {
        widths.push(worded(h.label, tight < TIGHTEST - 1));
    }
    if let Some(h) = data.dismiss {
        widths.push(worded(h.label, tight < TIGHTEST));
    }
    let orders = order_chips(data);
    if !orders.is_empty() {
        widths.push(worded(orders_name(&orders).0, tight < TIGHTEST));
    }
    if let Some(secs) = st.clock_secs {
        widths.push(status_width(Icon::None, &conquest::clock(secs)));
    }
    if let Some((text, _)) = st.net {
        widths.push(status_width(Icon::Flag, text));
    }
    if !st.season.is_empty() {
        widths.push(status_width(Icon::None, season_text(st.season, tight)));
    }
    if !st.sky.is_empty() {
        widths.push(ICON_CHIP_W);
    }
    if st.paused {
        widths.push(status_width(Icon::Pause, "paused"));
    } else if !st.speed.is_empty() {
        widths.push(status_width(Icon::Play, st.speed));
    }
    if !st.mode.is_empty() {
        widths.push(36 + text_width(&mode_text(&st, tight), 1));
    }
    widths.iter().map(|w| w + GAP).sum()
}

/// A bar of worn bronze between two dark lines, along `r`.
fn metal_edge(draw: &mut DrawList, r: Rect) {
    draw.rect(r, theme::EDGE);
    draw.iron(
        Rect::new(r.x, r.y + 1, r.w, r.h - 2),
        0,
        [214, 150, 84, 255],
    );
}

impl Hud {
    /// The top bar: the economy (Conquest), then the status chips and the
    /// Help button from the right.
    pub(super) fn top_bar(
        &mut self,
        draw: &mut DrawList,
        layout: &HudLayout,
        input: HudInput,
        data: &HudData,
        events: &mut Vec<HudEvent>,
    ) {
        let bar = layout.top;
        self.over.push(bar);
        let under = Rect::new(0, bar.bottom(), bar.w, 10);
        draw.fade(under, Fade::Down, [0, 0, 0, 170]);
        draw.leather(bar, 0, theme::LEATHER);
        metal_edge(draw, Rect::new(0, bar.bottom() - 4, bar.w, 4));
        let band = Rect::new(0, 0, bar.w, bar.h - 4);
        let chip_h = 24;
        let chip_y = band.y + (band.h - chip_h) / 2;
        let text_y = chip_y + (chip_h - 16) / 2;
        let mut right = bar.right() - MARGIN;
        let gap = 6;

        let st = data.status;
        let orders = order_chips(data);
        let econ = data.top.as_ref().map_or(0, conquest::resources_width);
        // The economy comes first: the chips say less, one after another,
        // until it has its room.
        let tight = (0..TIGHTEST)
            .find(|&t| chips_width(data, t) + econ + 2 * MARGIN <= bar.w)
            .unwrap_or(TIGHTEST);
        let words = tight < 2;

        // Help: always the right-most, then Guide, then Place (Sandbox).
        let mut buttons = vec![
            (
                WIDGET_HELP,
                TIP_HELP,
                Icon::Help,
                "Help",
                "{Scroll} or {IdleWorker}",
                data.help.is_some(),
                HudEvent::ToggleHelp,
                "Open or close the Marshal's Scroll, the list of keys.",
            ),
            (
                WIDGET_GUIDE,
                TIP_GUIDE,
                Icon::Book,
                "Guide",
                "{Guide}",
                false,
                HudEvent::OpenGuide,
                "Every building and troop: its role, stats and upgrades.",
            ),
        ];
        if let Some(picker) = &data.picker {
            buttons.push((
                WIDGET_PLACE,
                TIP_PLACE,
                Icon::Flag,
                "Place",
                "{BuildMenu}",
                picker.open || picker.placing,
                HudEvent::TogglePlacer,
                "Choose a troop type and a side, then click the field to put down regiments.",
            ));
        }
        for (widget, tip, icon, name, key, lit, event, text) in buttons {
            let w = if words {
                34 + text_width(name, 1) + 14
            } else {
                ICON_CHIP_W
            };
            let r = Rect::new(right - w, chip_y, w, chip_h);
            right = r.x - gap;
            let hot = self.top_button(
                draw,
                r,
                widget,
                input,
                lit,
                true,
                icon,
                if words { name } else { "" },
                &event,
                events,
            );
            // Open, the panel itself is the explanation (and sits just below).
            let open = widget == WIDGET_HELP && data.help.is_some()
                || widget == WIDGET_PLACE && data.picker.as_ref().is_some_and(|p| p.open);
            if hot && !open {
                self.tip = Some(Tip {
                    id: tip,
                    anchor: r,
                    name: name.into(),
                    key: key.into(),
                    text: text.into(),
                    note: String::new(),
                });
            }
        }

        // Hand over (with allies), then Dismiss.
        for (chip, widget, tip, name, event) in [
            (
                data.handover,
                WIDGET_HANDOVER,
                TIP_HANDOVER,
                "Hand over",
                HudEvent::HandOver,
            ),
            (
                data.dismiss,
                WIDGET_DISMISS,
                TIP_DISMISS,
                "Dismiss",
                HudEvent::Dismiss,
            ),
        ] {
            let Some(h) = chip else {
                continue;
            };
            // Handing over goes to its picture a step before dismissing.
            let step = TIGHTEST - u8::from(widget == WIDGET_HANDOVER);
            let word = if tight < step { h.label } else { "" };
            let w = worded(word, tight < step);
            let r = Rect::new(right - w, chip_y, w, chip_h);
            right = r.x - gap;
            let lit = h.lit || widget == WIDGET_HANDOVER;
            let hot = self.top_button(
                draw,
                r,
                widget,
                input,
                h.lit,
                lit,
                Icon::Flag,
                word,
                &event,
                events,
            );
            if hot {
                self.tip = Some(Tip {
                    id: tip,
                    anchor: r,
                    name: name.into(),
                    key: String::new(),
                    text: h.tip.to_string(),
                    note: String::new(),
                });
            }
        }

        // The prisoners' and the beacon's buttons, behind one chip.
        self.orders_chip = None;
        if orders.is_empty() {
            self.orders_open = false;
        } else {
            let (name, icon) = orders_name(&orders);
            let words = tight < TIGHTEST;
            let w = worded(name, words);
            let r = Rect::new(right - w, chip_y, w, chip_h);
            right = r.x - gap;
            let hot = r.contains(input.mouse.0, input.mouse.1);
            let (clicked, down) = self.press.widget(
                WIDGET_ORDERS,
                r,
                input.mouse,
                input.left_pressed,
                input.left_released,
            );
            if clicked {
                self.orders_open = !self.orders_open;
            }
            let lit = orders.iter().any(|o| o.0.lit);
            top_chip(
                draw,
                r,
                (down, hot || self.orders_open, lit),
                icon,
                if words { name } else { "" },
            );
            if hot && !self.orders_open {
                self.tip = Some(Tip {
                    id: TIP_ORDERS,
                    anchor: r,
                    name: name.into(),
                    key: String::new(),
                    text: "Open the buttons for this.".into(),
                    note: String::new(),
                });
            }
            self.orders_chip = Some(r);
        }

        // Status chips, from the right.
        let mut tips = Vec::new();
        let chip = |draw: &mut DrawList, right: &mut i32, icon: Icon, text: &str, dye: Color| {
            let w = status_width(icon, text);
            let r = Rect::new(*right - w, chip_y, w, chip_h);
            draw.sunk(r, false);
            let mut x = r.x + 8;
            if icon != Icon::None {
                icons::icon(draw, Rect::new(x - 2, r.y + 4, 16, 16), icon, dye);
                x += 16;
            }
            if !text.is_empty() {
                draw.text_bold(x, text_y, 1, theme::INK, text);
            }
            *right = r.x - gap;
            r
        };
        if let Some(secs) = st.clock_secs {
            chip(
                draw,
                &mut right,
                Icon::None,
                &conquest::clock(secs),
                theme::INK,
            );
        }
        if let Some((text, color)) = st.net {
            chip(draw, &mut right, Icon::Flag, text, color);
        }
        if !st.season.is_empty() {
            let text = season_text(st.season, tight);
            let r = chip(draw, &mut right, Icon::None, text, theme::INK);
            tips.push((r, TIP_SEASON, "Season", st.season));
        }
        if !st.sky.is_empty() {
            let r = chip(draw, &mut right, Icon::Cloud, "", theme::WOAD_INK);
            tips.push((r, TIP_SKY, "Weather", st.sky));
        }
        if !st.speed.is_empty() || st.paused {
            let (icon, text, dye) = if st.paused {
                (Icon::Pause, "paused", theme::BAD_INK)
            } else {
                (Icon::Play, st.speed, theme::WOAD_INK)
            };
            chip(draw, &mut right, icon, text, dye);
        }
        if !st.mode.is_empty() {
            let text = mode_text(&st, tight);
            let w = 8 + 14 + 6 + text_width(&text, 1) + 8;
            let r = Rect::new(right - w, chip_y, w, chip_h);
            draw.sunk(r, false);
            let swatch = Rect::new(r.x + 8, r.y + 5, 14, 14);
            draw.gloss(swatch, 3, rgb(st.side_color));
            draw.text_bold(swatch.right() + 6, text_y, 1, theme::INK, &text);
            right = r.x - gap;
        }
        for (r, id, name, text) in tips {
            if r.contains(input.mouse.0, input.mouse.1) {
                self.tip = Some(Tip {
                    id,
                    anchor: r,
                    name: name.into(),
                    key: String::new(),
                    text: text.into(),
                    note: String::new(),
                });
            }
        }

        if let Some(t) = &data.top {
            let area = Rect::new(MARGIN, band.y, (right - MARGIN).max(0), band.h);
            let stocks = conquest::draw_resources(draw, area, t);
            for (i, (r, (name, text))) in stocks.into_iter().zip(STOCK_TIPS).enumerate() {
                if r.contains(input.mouse.0, input.mouse.1) {
                    let rate = [t.grub_rate, t.marrow_rate].get(i).copied();
                    self.tip = Some(Tip {
                        id: TIP_STOCK + i as u32,
                        anchor: r,
                        name: name.into(),
                        key: String::new(),
                        text: text.into(),
                        note: rate.map_or(String::new(), |n| format!("+{n} in the last minute")),
                    });
                }
            }
        }
    }

    /// The Hero view button on the hero's panel.
    pub(super) fn hero_view_button(
        &mut self,
        draw: &mut DrawList,
        r: Rect,
        input: HudInput,
        events: &mut Vec<HudEvent>,
    ) {
        self.over.push(r);
        let (clicked, down) = self.press.widget(
            WIDGET_HERO_VIEW,
            r,
            input.mouse,
            input.left_pressed,
            input.left_released,
        );
        if clicked {
            events.push(HudEvent::HeroView);
        }
        let hot = r.contains(input.mouse.0, input.mouse.1);
        hero::draw_view_button(draw, r, down, hot);
        if hot {
            self.tip = Some(Tip {
                id: TIP_HERO_VIEW,
                anchor: r,
                name: "Hero view".to_string(),
                key: "F6".to_string(),
                text: "See and fight as this hero. In it, V changes between first and third \
                       person, and F6 comes back to the map."
                    .to_string(),
                note: String::new(),
            });
        }
    }

    /// One weld button of the top bar: its click, and whether the mouse is
    /// on it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn top_button(
        &mut self,
        draw: &mut DrawList,
        r: Rect,
        widget: u32,
        input: HudInput,
        open: bool,
        lit: bool,
        icon: Icon,
        word: &str,
        event: &HudEvent,
        events: &mut Vec<HudEvent>,
    ) -> bool {
        let hot = r.contains(input.mouse.0, input.mouse.1);
        let (clicked, down) = self.press.widget(
            widget,
            r,
            input.mouse,
            input.left_pressed,
            input.left_released,
        );
        if clicked {
            events.push(*event);
        }
        top_chip(draw, r, (down, hot || open, lit), icon, word);
        hot
    }
}
