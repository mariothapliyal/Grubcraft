//! The Conquest pieces of the HUD: the top bar with the economy and the
//! clock, the gathering spots and buildings on the minimap, and a selected
//! building's panel in the army tray.
//! Docs: docs/08-ui-ux.md#screen-layout-1080p-reference.
//!
//! Like the rest of the HUD this is plain data in, quads out: the game
//! describes what to show and [`Hud::frame`](crate::hud::Hud::frame) calls
//! these to draw it.

use std::fmt::Write as _;

use crate::draw::{Color, DrawList, LINE_H, Rect, SMALL, fit, text_width, wrap};
use crate::hud::{
    HudEvent, HudInput, WIDGET_QUEUE, WIDGET_TIPS, draw_portrait, health_color, ink_meter,
    label_lines, muted_ink, raised,
};
use crate::icons::{self, Icon};
use crate::lobby::thousands;
use crate::match_kit::KitTip;
use crate::portraits;
use crate::ui::{Press, theme};

/// Room between the items of the top bar, and where they are many.
const TOP_GAP: i32 = 24;
const TOP_GAP_TIGHT: i32 = 14;
/// A Grub gathering spot on the minimap: a warm gold.
pub const GRUB_NODE: [u8; 3] = bare(theme::GRUB);
/// A Marrow gathering spot on the minimap: bone white.
pub const MARROW_NODE: [u8; 3] = bare(theme::MARROW);

const fn bare([r, g, b, _]: Color) -> [u8; 3] {
    [r, g, b]
}
/// How many queue slots the tray shows.
pub const QUEUE_SLOTS: usize = 5;
pub(crate) const QUEUE_SLOT_MAX_W: i32 = 64;
/// Width of the building's card in the tray.
pub(crate) const STRUCT_CARD_W: i32 = 232;
pub(crate) const CARD_GAP: i32 = 4;

/// The economy and the clock, for the bar across the top of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct TopBar {
    pub grub: u32,
    pub marrow: u32,
    /// What came in over the last minute.
    pub grub_rate: u32,
    pub marrow_rate: u32,
    pub supply_used: u32,
    pub supply_cap: u32,
    /// Percent of gathered Grub kept (100 = no upkeep).
    pub upkeep_percent: u32,
    /// Brood: larvae ready and how many the Hives and Hatchery Pits hold.
    /// Shown only when the room is above 0.
    pub larvae: u32,
    pub larva_room: u32,
    /// Choir: the Resonance meter (0 to 100) and the chords charging it.
    /// Shown only while either is above 0.
    pub resonance: u32,
    pub chords: u32,
    /// Clans: the Honor meter (0 to 100), shown whenever there is one: a
    /// side whose meter is Honor shows it even at 0.
    pub honor: Option<u32>,
    /// Concord: the Tithe meter (0 to 250), shown the same way.
    pub tithe: Option<u32>,
    /// Its walls close round its main building: a walled town (see
    /// `gc_sim::towns`).
    pub walled: bool,
    /// Match time.
    pub clock_secs: u32,
}

/// What a creep camp is doing, for its marker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CampMood {
    Asleep,
    Awake,
    /// Walking home, or at home healing.
    Home,
}

impl CampMood {
    /// The marker's colour, on the minimap and the field alike: dim while
    /// the camp sleeps, red awake, amber walking home.
    pub fn color(self) -> [u8; 3] {
        match self {
            CampMood::Asleep => [120, 110, 90],
            CampMood::Awake => [215, 60, 45],
            CampMood::Home => [225, 160, 40],
        }
    }
}

/// One unit in a building's training queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueueItem<'a> {
    pub name: &'a str,
    /// Percent trained. The front one trains, and so does every unit that
    /// hatches (all at once); the others show 0.
    pub progress: u8,
}

/// A selected building, for the army tray.
#[derive(Clone, Copy, Debug)]
pub struct StructurePanel<'a> {
    pub name: &'a str,
    pub color: [u8; 3],
    pub hp: u32,
    pub max_hp: u32,
    /// Under construction: percent built (None once finished).
    pub building: Option<u8>,
    /// Its tier upgrade: what it becomes and percent done.
    pub upgrading: Option<(&'a str, u8)>,
    /// What a building of yours studies, and percent done.
    pub studying: Option<(&'a str, u8)>,
    /// What it makes ("Grubling, Spearman"); empty for one that trains
    /// nothing, which has no queue slots.
    pub makes: &'a str,
    /// Its training queue, front first (at most 5 are shown).
    pub queue: &'a [QueueItem<'a>],
    /// Larvae ready here and the most it holds (None for a building with none).
    pub larvae: Option<(u8, u8)>,
    /// A living building of yours: whether it stands on your linked
    /// root-veins, where it regrows (None for any other building).
    pub rooted: Option<bool>,
    /// A Choir building of yours that needs power: whether a field of
    /// power reaches it (None for any other building).
    pub powered: Option<bool>,
    /// A building of yours that tunes seeps or veins (None for any other).
    pub tuning: Option<Tuning>,
    /// A tower of yours told to shoot a regiment first: that regiment's name
    /// (None for any other building, or a tower choosing for itself).
    pub shooting: Option<&'a str>,
    /// A gate of yours: a line on how it is set, and one on whether it is
    /// open right now (None for any other building).
    pub gate: Option<(&'a str, &'a str)>,
    /// A worn wall tile: how far gone it is, and what that means (None for
    /// a sound one, or any other building). Drawn beside the card.
    pub wear: Option<(&'a str, &'a str)>,
    /// A dam of yours: its reservoir (None for any other building).
    pub dam: Option<DamPanel<'a>>,
    /// Whether it has tips, and whether they are showing: draws the info
    /// button on its card (None for a building with no tips).
    pub tips_open: Option<bool>,
}

/// A dam's reservoir, on its building card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamPanel<'a> {
    /// How full the reservoir is, 0 to 1 (None while the dam isn't holding).
    pub level: Option<f32>,
    /// The reservoir line: "Reservoir 72%, full in about 40 s", or why it
    /// is not holding.
    pub line: &'a str,
    /// A second line, such as "Spillway open".
    pub note: Option<&'a str>,
}

/// One tip of a [`TipsCard`]: a small picture and a sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TipLine<'a> {
    pub icon: Icon,
    pub text: &'a str,
}

/// Succinct tips on a building, as a card over the field beside the tray:
/// shown while a building is being placed and when its info button is on.
#[derive(Clone, Copy, Debug)]
pub struct TipsCard<'a> {
    pub title: &'a str,
    pub lines: &'a [TipLine<'a>],
    /// Draw a close box (the card was opened by hand, not by placing).
    pub closable: bool,
}

/// Width of the tips card.
const TIPS_W: i32 = 400;
/// Room beside a worn wall's card for what it says.
const WEAR_W: i32 = 280;
/// Room the info button takes at the right of the building's card.
const INFO_W: i32 = 26;

/// What a tuning building (a Resonator or Siphon) is working.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tuning {
    /// It tunes Marrow veins, not Grub seeps.
    pub vein: bool,
    /// How many nodes it tunes now (a tuner works at most one).
    pub nodes: u8,
    /// What they yield together, a minute, at the match tempo (before any
    /// upkeep cut to Grub).
    pub per_minute: u32,
    /// How many percent more its seeps yield under a chord (0 for none).
    pub harmony: u8,
}

impl Tuning {
    /// The panel's line about it.
    fn line(self) -> String {
        let (node, what) = if self.vein {
            ("vein", "Marrow")
        } else {
            ("seep", "Grub")
        };
        let chord = match self.harmony {
            0 => String::new(),
            h => format!(" (chord +{h}%)"),
        };
        match self.nodes {
            0 => format!("No {node} in reach"),
            // A tuner works one node.
            _ => format!(
                "Tuning a {node}: about {} {what} a minute{chord}",
                self.per_minute
            ),
        }
    }
}

/// The Resonance meter's top (the simulation's `MAX_RESONANCE`).
pub const RESONANCE_FULL: u32 = 100;
/// The Honor meter's top (the simulation's `MAX_HONOR`).
pub const HONOR_FULL: u32 = 100;
/// The Tithe meter's top (the simulation's `MAX_TITHE`).
pub const TITHE_FULL: u32 = 250;

/// A building that needs power, with none.
const UNPOWERED: &str = "Unpowered: stopped until a field of power reaches it";

/// Match time as "14:32", or "1:02:05" from the first hour.
pub fn clock(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// A label in muted ink and its value after it, if both fit before `limit`.
/// Returns where the next item goes (`None` when it does not fit).
fn top_item(
    draw: &mut DrawList,
    x: i32,
    y: i32,
    limit: i32,
    label: &str,
    value: &str,
    color: Color,
) -> Option<i32> {
    let vx = x + text_width(label, 1) + 8;
    let end = vx + text_width(value, 1);
    if end > limit {
        return None;
    }
    draw.text(x, y, 1, muted_ink(), label);
    draw.text_bold(vx, y, 1, color, value);
    Some(end)
}

/// Grub, Marrow or Supply: its picture, how much there is of it, and under
/// that its name.
#[derive(Clone)]
struct Stock {
    icon: Icon,
    color: Color,
    value: String,
    value_color: Color,
    /// "+210" a minute, or nothing.
    more: String,
    name: &'static str,
    /// What it is for, after its name where there is room.
    purpose: &'static str,
}

/// The side of a stock's picture.
const STOCK_ICON: i32 = 28;

impl Stock {
    /// Draw it at `x`, with its purpose if `roomy`. Returns where it ends,
    /// or `None` when that is past `area`.
    fn draw(&self, draw: &mut DrawList, x: i32, area: Rect, roomy: bool) -> Option<i32> {
        let left = x + STOCK_ICON + 6;
        let more_x = left + text_width(&self.value, 1) + 6;
        let name_w = text_width(self.name, SMALL);
        let mut end = more_x - 6 + text_width(&self.more, SMALL);
        if !self.more.is_empty() {
            end += 6;
        }
        end = end.max(left + name_w);
        if roomy {
            end = end.max(left + name_w + 5 + text_width(self.purpose, SMALL));
        }
        if end > area.right() {
            return None;
        }
        let y = area.y + (area.h - 31) / 2;
        let at = Rect::new(
            x,
            area.y + (area.h - STOCK_ICON) / 2,
            STOCK_ICON,
            STOCK_ICON,
        );
        icons::icon(draw, at, self.icon, self.color);
        draw.text_bold(left, y, 1, self.value_color, &self.value);
        draw.text(more_x, y + 3, SMALL, theme::GOOD_INK, &self.more);
        draw.text(left, y + 17, SMALL, self.color, self.name);
        if roomy {
            let x = left + name_w + 5;
            draw.text(x, y + 17, SMALL, muted_ink(), self.purpose);
        }
        Some(end)
    }
}

/// The three stocks at the top left, and what their tooltips say.
pub(crate) const STOCK_TIPS: [(&str, &str); 3] = [
    (
        "Grub",
        "The golden food that wells up from the fallen Titan. Every building, worker and \
         regiment costs some. It comes from seeps, the amber pools on the ground and the \
         gold dots on the small map.",
    ),
    (
        "Marrow",
        "What is left inside the Titan's bones. Rare: it pays for the next tier, elite \
         troops, heroes and most research. It comes from veins, the bones that stand out \
         of the ground and the white diamonds on the small map. You need none at tier 1.",
    ),
    (
        "Supply",
        "How many mouths you have, and how many you can feed. At the limit nothing more \
         can be trained: build more housing to raise it.",
    ),
];

/// One item of the top bar, drawn at an x; where it ends, if it fit.
type TopItem = Box<dyn Fn(&mut DrawList, i32) -> Option<i32>>;

/// Draw the economy along the top bar's `area`: Grub, Marrow and Supply as
/// pictures with numbers, then the faction meters. Items that do not fit
/// before the status chips are left out.
/// Hands back where the three stocks stand.
pub(crate) fn draw_resources(draw: &mut DrawList, area: Rect, t: &TopBar) -> Vec<Rect> {
    let mut stocks = Vec::new();
    let mut probe = DrawList::default();
    let fits = |gap, roomy, probe: &mut DrawList| {
        resources_end(probe, far(area), t, gap, roomy, &mut Vec::new()) <= area.right()
    };
    let (gap, roomy) = if fits(TOP_GAP, true, &mut probe) {
        (TOP_GAP, true)
    } else if fits(TOP_GAP, false, &mut probe) {
        (TOP_GAP, false)
    } else {
        (TOP_GAP_TIGHT, false)
    };
    resources_end(draw, area, t, gap, roomy, &mut stocks);
    stocks
}

/// `area` with room for anything, to measure with.
fn far(area: Rect) -> Rect {
    Rect::new(area.x, area.y, 1 << 14, area.h)
}

/// How wide the whole economy is at its closest.
pub(crate) fn resources_width(t: &TopBar) -> i32 {
    let area = far(Rect::new(0, 0, 0, 40));
    let mut probe = DrawList::default();
    resources_end(&mut probe, area, t, TOP_GAP_TIGHT, false, &mut Vec::new())
}

/// Draw the items that fit with `gap` between them; where the last ends.
/// Each stock's place is added to `stocks`.
fn resources_end(
    draw: &mut DrawList,
    area: Rect,
    t: &TopBar,
    gap: i32,
    roomy: bool,
    stocks: &mut Vec<Rect>,
) -> i32 {
    let y = area.y + (area.h - 16) / 2;
    let limit = area.right();
    let ink = theme::INK;
    let mut x = area.x;
    let supply_color = if t.supply_used >= t.supply_cap && t.supply_used > 0 {
        theme::BAD_INK
    } else {
        theme::LINEN
    };
    let rate = |n: u32| match n {
        0 => String::new(),
        n => format!("+{} a min", thousands(n)),
    };
    let three = [
        Stock {
            icon: Icon::Grub,
            color: theme::GRUB,
            value: thousands(t.grub),
            value_color: theme::LINEN,
            more: rate(t.grub_rate),
            name: "Grub",
            purpose: "pays for everything",
        },
        Stock {
            icon: Icon::Marrow,
            color: theme::MARROW,
            value: thousands(t.marrow),
            value_color: theme::LINEN,
            more: rate(t.marrow_rate),
            name: "Marrow",
            purpose: "rare, for elites and tiers",
        },
        Stock {
            icon: Icon::Supply,
            color: theme::WOAD_INK,
            value: format!("{}/{}", t.supply_used, t.supply_cap),
            value_color: supply_color,
            more: String::new(),
            name: "Supply",
            purpose: "army room",
        },
    ];
    let mut items: Vec<TopItem> = Vec::new();
    if t.larva_room > 0 {
        let larvae = format!("{}/{}", t.larvae, t.larva_room);
        let color = if t.larvae == 0 { theme::BAD_INK } else { ink };
        items.push(Box::new(move |d, x| {
            top_item(d, x, y, limit, "Larvae", &larvae, color)
        }));
    }
    if t.resonance > 0 || t.chords > 0 {
        let color = if t.resonance >= RESONANCE_FULL {
            theme::GOOD_INK
        } else {
            ink
        };
        let value = format!("{}/{}", t.resonance, RESONANCE_FULL);
        items.push(Box::new(move |d, x| {
            top_item(d, x, y, limit, "Resonance", &value, color)
        }));
        if t.chords > 0 {
            let chords = t.chords.to_string();
            items.push(Box::new(move |d, x| {
                top_item(d, x, y, limit, "Chords", &chords, ink)
            }));
        }
    }
    if let Some(honor) = t.honor {
        let color = if honor >= HONOR_FULL {
            theme::GOOD_INK
        } else {
            ink
        };
        let value = format!("{honor}/{HONOR_FULL}");
        items.push(Box::new(move |d, x| {
            top_item(d, x, y, limit, "Honor", &value, color)
        }));
    }
    if let Some(tithe) = t.tithe {
        let color = if tithe >= TITHE_FULL {
            theme::GOOD_INK
        } else {
            ink
        };
        let value = format!("{tithe}/{TITHE_FULL}");
        items.push(Box::new(move |d, x| {
            top_item(d, x, y, limit, "Tithe", &value, color)
        }));
    }
    if t.walled {
        // Where room is short the word says it alone.
        let label = if gap == TOP_GAP { "Town" } else { "" };
        items.push(Box::new(move |d, x| {
            top_item(d, x, y, limit, label, "Walled", theme::GOOD_INK)
        }));
    }
    if t.upkeep_percent < 100 {
        let value = format!("{}%", t.upkeep_percent);
        items.push(Box::new(move |d, x| {
            top_item(d, x, y, limit, "Upkeep", &value, theme::BAD_INK)
        }));
    }
    let mut end = area.x;
    for stock in three {
        let Some(e) = stock.draw(draw, x, area, roomy) else {
            return end;
        };
        stocks.push(Rect::new(x, area.y, e - x, area.h));
        (end, x) = (e, e + gap);
    }
    for item in items {
        match item(draw, x) {
            Some(e) => (end, x) = (e, e + gap),
            None => break,
        }
    }
    end
}

/// A gathering spot's colour, on the minimap and the field alike: gold
/// for Grub, bone white for Marrow, dimmed once it has run dry.
pub fn node_color(marrow: bool, dry: bool) -> [u8; 3] {
    let base = if marrow { MARROW_NODE } else { GRUB_NODE };
    if dry {
        base.map(|c| (u16::from(c) * 9 / 20) as u8)
    } else {
        base
    }
}

/// The tooltip id of the first queue slot.
const TIP_QUEUE: u32 = 160;

/// Whether a building's panel has queue slots.
fn has_queue(s: &StructurePanel) -> bool {
    !s.makes.is_empty() || !s.queue.is_empty()
}

/// How wide a building's panel is in the tray.
pub(crate) fn structure_width(s: &StructurePanel) -> i32 {
    let slots = QUEUE_SLOTS as i32 * (QUEUE_SLOT_MAX_W + CARD_GAP);
    let beside = match s.wear {
        _ if has_queue(s) => slots,
        Some(_) => WEAR_W,
        None => 0,
    };
    STRUCT_CARD_W + beside
}

/// A selected building in the tray row `row`: its card, then the queue slots.
/// Hands back the tooltip of the filled slot under the mouse.
pub(crate) fn draw_structure(
    draw: &mut DrawList,
    press: &mut Press,
    row: Rect,
    input: HudInput,
    s: &StructurePanel,
    events: &mut Vec<HudEvent>,
) -> Option<KitTip> {
    let queues = has_queue(s);
    let card_w = if queues { row.w / 2 } else { row.w };
    let card = Rect::new(row.x, row.y, STRUCT_CARD_W.min(card_w), row.h.min(126));
    draw_structure_card(draw, card, s);
    if let Some(open) = s.tips_open {
        let r = Rect::new(
            card.right() - INFO_W - 2,
            card.y + 4,
            INFO_W - 2,
            INFO_W - 2,
        );
        let (clicked, held) = press.widget(
            WIDGET_TIPS,
            r,
            input.mouse,
            input.left_pressed,
            input.left_released,
        );
        if clicked {
            events.push(HudEvent::ToggleTips);
        }
        let lit = open || held || r.contains(input.mouse.0, input.mouse.1);
        draw.boxed(r, if lit { theme::WELD } else { theme::GROUND }, 2);
        let ink = if lit { theme::EDGE } else { theme::INK };
        icons::icon(draw, r.inset(2), Icon::Info, ink);
    }

    let left = card.right() + CARD_GAP;
    // Walls have no queue, so what a worn one says has the room.
    if let Some((head, text)) = s.wear.filter(|_| !queues) {
        draw.text_bold(left, row.y + 4, 1, theme::MADDER, head);
        let lines = wrap(text, 1, (row.right() - left).max(0));
        for (i, line) in lines.iter().enumerate() {
            let y = row.y + 4 + LINE_H * (i as i32 + 1);
            if y + LINE_H > row.bottom() {
                break;
            }
            draw.text(left, y, 1, muted_ink(), line);
        }
    }
    let gaps = (QUEUE_SLOTS as i32 - 1) * CARD_GAP;
    let slot_w = ((row.right() - left - gaps) / QUEUE_SLOTS as i32).min(QUEUE_SLOT_MAX_W);
    if slot_w < 24 || !queues {
        return None;
    }
    let slot_h = slot_w.min(row.h);
    if !s.makes.is_empty() {
        let y = row.y + slot_h + 8;
        for (i, line) in wrap(&format!("Makes: {}", s.makes), 1, row.right() - left)
            .iter()
            .take(((row.bottom() - y) / LINE_H).max(0) as usize)
            .enumerate()
        {
            draw.text(left, y + LINE_H * i as i32, 1, muted_ink(), line);
        }
    }
    let mut tip = None;
    for i in 0..QUEUE_SLOTS {
        let rect = Rect::new(left + i as i32 * (slot_w + CARD_GAP), row.y, slot_w, slot_h);
        let Some(item) = s.queue.get(i) else {
            draw.boxed(rect, theme::GROUND, 2);
            continue;
        };
        // Only the last of the queue can be taken off, whichever is clicked.
        let last = i + 1 == s.queue.len();
        let hot = rect.contains(input.mouse.0, input.mouse.1);
        let (clicked, _) = press.widget(
            WIDGET_QUEUE + i as u32,
            rect,
            input.mouse,
            input.left_pressed,
            input.left_released,
        );
        if clicked {
            events.push(HudEvent::Unqueue(i));
        }
        let inner = rect.inset(4);
        if let Some(cell) = portraits::cell(item.name) {
            portraits::framed(draw, rect, cell, s.color);
        } else {
            draw.boxed(rect, theme::LINE, 2);
            for (k, line) in label_lines(item.name, inner.w).iter().enumerate() {
                draw.text(inner.x, inner.y + 14 * k as i32, 1, theme::INK, line);
            }
        }
        if i == 0 || item.progress > 0 {
            let bar = Rect::new(inner.x, inner.bottom() - 8, inner.w, 8);
            ink_meter(
                draw,
                bar,
                f32::from(item.progress.min(100)) / 100.0,
                theme::WELD,
            );
        }
        if last {
            let x = Rect::new(rect.right() - 13, rect.y + 1, 12, 12);
            draw.rect(x, theme::MADDER);
            icons::icon(draw, x, Icon::Cross, theme::LINEN);
        }
        if hot {
            draw.border(rect, 2, theme::WELD);
            tip = Some(KitTip {
                id: TIP_QUEUE + i as u32,
                anchor: rect,
                name: item.name.to_string(),
                key: String::new(),
                text: "Click to take the last one off the queue, for all it cost.".into(),
            });
        }
    }
    tip
}

/// The building's own card: portrait, name, hit points and what it is doing.
fn draw_structure_card(draw: &mut DrawList, r: Rect, s: &StructurePanel) {
    draw.boxed(r, theme::LINE, 2);
    let inner = r.inset(5);
    let side = inner.h.min(56);
    let portrait = Rect::new(inner.x, inner.y, side, side);
    draw_portrait(draw, portrait, s.color, s.name, 2);
    let x = portrait.right() + 6;
    let room = inner.right() - x;
    let button = if s.tips_open.is_some() { INFO_W } else { 0 };
    let name_room = (room - button).max(8);
    draw.text_bold(x, inner.y, 1, theme::INK, &fit(s.name, 1, name_room));
    let hp = s.hp as f32 / s.max_hp.max(1) as f32;
    ink_meter(
        draw,
        Rect::new(x, inner.y + 20, (inner.right() - x).max(0), 10),
        hp,
        health_color(hp),
    );
    let mut numbers = format!("{}/{}", s.hp, s.max_hp);
    if let Some((held, cap)) = s.larvae {
        let _ = write!(numbers, "  Larvae {held}/{cap}");
    }
    draw.text(x, inner.y + 34, 1, muted_ink(), &fit(&numbers, 1, room));

    let state = if let Some(done) = s.building {
        Some((format!("Building {}%", done.min(100)), theme::WOAD_INK))
    } else if let Some((to, done)) = s.upgrading {
        Some((
            format!("Upgrading to {to} {}%", done.min(100)),
            theme::WOAD_INK,
        ))
    } else if let Some(on) = s.rooted {
        Some(if on {
            ("On root-veins".to_string(), theme::GOOD_INK)
        } else {
            ("Cut off: no regrowth".to_string(), theme::BAD_INK)
        })
    } else {
        s.powered.map(|on| {
            if on {
                ("Powered".to_string(), theme::GOOD_INK)
            } else {
                (UNPOWERED.to_string(), theme::BAD_INK)
            }
        })
    };
    // What it is doing, then what it tunes (once it stands), each wrapped
    // to the card and cut off where the card ends.
    let tuning = s.tuning.filter(|_| s.building.is_none()).map(|t| {
        let color = if t.nodes == 0 {
            muted_ink()
        } else {
            theme::INK
        };
        (t.line(), color)
    });
    let studying = s.studying.map(|(what, done)| {
        (
            format!("Studying {what} {}%", done.min(100)),
            theme::WOAD_INK,
        )
    });
    let shooting = s
        .shooting
        .filter(|_| s.building.is_none())
        .map(|name| (format!("Shooting: {name}"), theme::INK));
    let gate = s.gate.into_iter().flat_map(|(mode, now)| {
        [
            (mode.to_string(), theme::INK),
            (now.to_string(), muted_ink()),
        ]
    });
    let mut y = portrait.bottom() + 6;
    let dam = s.dam.into_iter().flat_map(|d| {
        let line = (d.line.to_string(), theme::INK);
        let note = d.note.map(|n| (n.to_string(), muted_ink()));
        [Some(line), note].into_iter().flatten()
    });
    if let Some(level) = s.dam.and_then(|d| d.level)
        && y + 8 <= inner.bottom()
    {
        ink_meter(
            draw,
            Rect::new(inner.x, y, inner.w, 8),
            level.clamp(0.0, 1.0),
            theme::WOAD_INK,
        );
        y += 12;
    }
    for (text, color) in (state.into_iter())
        .chain(studying)
        .chain(tuning)
        .chain(shooting)
        .chain(gate)
        .chain(dam)
    {
        for line in wrap(&text, 1, inner.w) {
            if y + LINE_H > inner.bottom() {
                return;
            }
            draw.text(inner.x, y, 1, color, &line);
            y += LINE_H;
        }
    }
}

/// The tips card with its foot over `foot` and its left edge at `left`,
/// `field` being the screen between the bars. Its rectangle goes into `over`
/// so clicks on it stay off the world; a close box (when `closable`) sends
/// [`HudEvent::ToggleTips`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_tips(
    draw: &mut DrawList,
    press: &mut Press,
    field: Rect,
    (left, foot): (i32, i32),
    input: HudInput,
    card: &TipsCard,
    over: &mut Vec<Rect>,
    events: &mut Vec<HudEvent>,
) {
    const PAD: i32 = 10;
    const ICON: i32 = 24;
    let w = TIPS_W.min(field.w - 8);
    let text_x = PAD + ICON + 8;
    let room = w - text_x - PAD;
    let wrapped: Vec<Vec<String>> = card.lines.iter().map(|l| wrap(l.text, 1, room)).collect();
    let body: i32 = wrapped
        .iter()
        .map(|w| (w.len() as i32 * LINE_H).max(ICON) + 8)
        .sum();
    let h = PAD + 22 + body + PAD - 4;
    let r = Rect::new(left, (foot - h - 8).max(field.y + 4), w, h);
    over.push(r);
    draw.shadow(r, 3);
    draw.boxed(r, raised(), 2);
    draw.border(r.inset(3), 1, theme::WELD);
    let head = format!("{} - tips", card.title);
    draw.text_bold(
        r.x + PAD,
        r.y + PAD - 1,
        1,
        theme::MADDER_INK,
        &fit(&head, 1, w - 2 * PAD - 20),
    );
    if card.closable {
        let x = Rect::new(r.right() - 24, r.y + 6, 18, 18);
        let (clicked, held) = press.widget(
            WIDGET_TIPS + 1,
            x,
            input.mouse,
            input.left_pressed,
            input.left_released,
        );
        if clicked {
            events.push(HudEvent::ToggleTips);
        }
        let lit = held || x.contains(input.mouse.0, input.mouse.1);
        draw.boxed(x, if lit { theme::WELD } else { theme::GROUND }, 1);
        let ink = if lit { theme::EDGE } else { theme::INK };
        icons::icon(draw, x.inset(3), Icon::Cross, ink);
    }
    let mut y = r.y + PAD + 22;
    for (line, lines) in card.lines.iter().zip(&wrapped) {
        let row_h = (lines.len() as i32 * LINE_H).max(ICON);
        icons::icon(
            draw,
            Rect::new(r.x + PAD, y + (row_h - ICON) / 2, ICON, ICON),
            line.icon,
            theme::WOAD_INK,
        );
        let top = y + (row_h - lines.len() as i32 * LINE_H) / 2;
        for (i, text) in lines.iter().enumerate() {
            draw.text(r.x + text_x, top + i as i32 * LINE_H, 1, theme::INK, text);
        }
        y += row_h + 8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tuning_building_says_what_it_tunes() {
        let line = |vein, nodes, per_minute| {
            Tuning {
                vein,
                nodes,
                per_minute,
                harmony: 0,
            }
            .line()
        };
        assert_eq!(line(false, 0, 0), "No seep in reach");
        assert_eq!(line(true, 0, 0), "No vein in reach");
        assert_eq!(
            line(false, 1, 109),
            "Tuning a seep: about 109 Grub a minute"
        );
        assert_eq!(line(true, 1, 40), "Tuning a vein: about 40 Marrow a minute");
    }

    #[test]
    fn a_chord_adds_its_bonus_to_the_tuning_line() {
        let line = |nodes, harmony| {
            Tuning {
                vein: false,
                nodes,
                per_minute: 130,
                harmony,
            }
            .line()
        };
        assert_eq!(
            line(1, 30),
            "Tuning a seep: about 130 Grub a minute (chord +30%)"
        );
        assert_eq!(
            line(1, 10),
            "Tuning a seep: about 130 Grub a minute (chord +10%)"
        );
        assert_eq!(line(1, 0), "Tuning a seep: about 130 Grub a minute");
        // Nothing tuned, nothing to sing over.
        assert_eq!(line(0, 30), "No seep in reach");
    }

    #[test]
    fn the_tips_card_stays_on_the_field_and_reserves_its_clicks() {
        let field = Rect::new(0, 40, 1280, 600);
        let tray = Rect::new(150, 650, 700, 120);
        let lines = [
            TipLine {
                icon: Icon::Grub,
                text: "Build it beside a seep so workers walk less and Grub flows faster.",
            },
            TipLine {
                icon: Icon::Hammer,
                text: "Short tip.",
            },
        ];
        let card = TipsCard {
            title: "Pustule",
            lines: &lines,
            closable: true,
        };
        let mut draw = DrawList::default();
        let (mut over, mut events) = (Vec::new(), Vec::new());
        let mut press = Press::default();
        let input = HudInput::default();
        draw_tips(
            &mut draw,
            &mut press,
            field,
            (tray.x, tray.y),
            input,
            &card,
            &mut over,
            &mut events,
        );
        assert_eq!(over.len(), 1);
        let r = over[0];
        assert!(r.bottom() <= tray.y && r.y >= field.y && r.x == tray.x);
        assert!(!draw.quads.is_empty() && events.is_empty());
    }

    #[test]
    fn long_lines_wrap_at_spaces_to_the_card() {
        let lines = wrap(UNPOWERED, 1, 224);
        assert!(lines.len() >= 2 && lines.iter().all(|l| text_width(l, 1) <= 224));
        assert_eq!(lines.join(" "), UNPOWERED);
        assert_eq!(wrap("Powered", 1, 224), ["Powered"]);
    }

    #[test]
    fn the_clock_shows_hours_only_when_there_are_some() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(65), "1:05");
        assert_eq!(clock(14 * 60 + 32), "14:32");
        assert_eq!(clock(3599), "59:59");
        assert_eq!(clock(3600 + 2 * 60 + 5), "1:02:05");
    }
}
