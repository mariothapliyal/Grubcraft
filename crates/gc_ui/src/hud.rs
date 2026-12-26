//! The in-battle HUD: the bottom bar with the minimap, the army tray and the
//! command grid, the alerts over the battlefield and, in Conquest, the top
//! bar.
//! Docs: docs/08-ui-ux.md#screen-layout-1080p-reference.
//!
//! The look is dark leather and iron: dark leather panels in worn bronze
//! frames, pale text, gold titles and metal buttons (docs/08-ui-ux.md#visual-style).
//!
//! Like the menus this knows nothing about the GPU or the simulation. Each
//! frame the game describes what to show ([`HudData`]) and what the mouse
//! did ([`HudInput`]); [`Hud::frame`] draws into a [`DrawList`] and returns
//! what the player asked for ([`HudEvent`]), which the game turns into
//! camera moves, selections and orders. Map positions are in tiles, with
//! north (smaller z) at the top of the minimap.

mod data;
mod minimap;
mod slots;
mod tips;
mod top_bar;
mod tray;

use std::borrow::Cow;

use crate::alerts;
use crate::conquest;
use crate::draw::{Color, DrawList, Rect, fit, mix, text_width, wrap};
use crate::group_bar;
use crate::hero;
use crate::match_kit;
use crate::placer;
use crate::powers;
use crate::skin::{PLAIN, Part};
use crate::ui::{Press, theme};

pub use data::{
    Card, CardState, DeployStatus, GridSlot, HandOverButton, HudData, HudEvent, HudInput,
    Mercenary, MinimapData, Selection, ShapeChip, SlotState, Stats, StatusStrip,
};
pub use minimap::MapRing;
pub(crate) use minimap::map_ring;
pub(crate) use slots::{label_lines, price_ink, slot_colors, slot_face};
use tips::Tip;
pub use tips::{HoverCard, WorldTip};
pub(crate) use tips::{tip_size, tip_title_and_lines};
pub use tray::draw_chevrons;
pub(crate) use tray::{draw_portrait, health_color, ink_on};

/// Height of the bottom bar, in UI pixels.
pub const BAR_HEIGHT: i32 = 168;
/// Height of the top bar (Conquest), in UI pixels.
pub const TOP_BAR_HEIGHT: i32 = 46;
const MARGIN: i32 = 8;
/// A mouse that rests on nothing.
const NOWHERE: (i32, i32) = (-1, -1);
/// The minimap's side on windows at least [`TALL`] UI pixels high.
const TALL_MINIMAP: i32 = 200;
const TALL: i32 = 900;
/// The large map's side, in hundredths of the window's height.
const BIG_MAP_PERCENT: i32 = 60;
/// Width kept free at the bar's right end for the command grid: room for
/// 9 characters a slot ("Formation").
const GRID_WIDTH: i32 = 348;
/// The command grid is 4 columns by 3 rows, row by row.
pub const GRID_COLS: usize = 4;
pub const GRID_ROWS: usize = 3;
pub const GRID_SLOTS: usize = GRID_COLS * GRID_ROWS;
/// A hero's two abilities take the G and H slots (docs/44).
pub const HERO_SLOT_FIRST: usize = 4;
pub const HERO_ABILITIES: usize = 2;
const GRID_GAP: i32 = 4;
/// The gap between two islands of the bottom of the screen.
const ISLAND_GAP: i32 = 6;
/// A button must be hovered this long before its tooltip shows, in ms.
pub const TOOLTIP_DELAY_MS: u64 = 350;
/// Where the pieces of the HUD sit on a screen of a given size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HudLayout {
    pub bar: Rect,
    /// The top bar: the status strip, the Help button and, in Conquest, the
    /// economy.
    pub top: Rect,
    /// The screen between the top bar, if any, and the bottom bar.
    pub field: Rect,
    pub minimap: Rect,
    /// The island under the minimap, with its frame.
    pub map_island: Rect,
    /// The island under the command grid.
    pub grid_island: Rect,
    /// The most the tray's island may take, between the other two.
    pub tray: Rect,
    /// Reserved for the command grid.
    pub grid: Rect,
}

/// Where button `i` of the command grid stands in the grid's rectangle
/// `r`, or `None` where the buttons would be too small to draw.
pub fn grid_cell(r: Rect, i: usize) -> Option<Rect> {
    let cell_w = (r.w - (GRID_COLS as i32 - 1) * GRID_GAP) / GRID_COLS as i32;
    let cell_h = (r.h - (GRID_ROWS as i32 - 1) * GRID_GAP) / GRID_ROWS as i32;
    let (col, row) = ((i % GRID_COLS) as i32, (i / GRID_COLS) as i32);
    (cell_w >= 24 && cell_h >= 24).then(|| {
        Rect::new(
            r.x + col * (cell_w + GRID_GAP),
            r.y + row * (cell_h + GRID_GAP),
            cell_w,
            cell_h,
        )
    })
}

impl HudLayout {
    pub fn new(screen: (i32, i32)) -> HudLayout {
        let (w, h) = screen;
        let bar = Rect::new(0, (h - BAR_HEIGHT).max(0), w, BAR_HEIGHT.min(h));
        let top = Rect::new(0, 0, w, TOP_BAR_HEIGHT.min(h));
        let field_y = top.bottom();
        let field = Rect::new(0, field_y, w, (bar.y - field_y).max(0));
        let side = bar.h - 2 * MARGIN;
        // On a tall window the map is larger and stands up out of the bar.
        let map = if h >= TALL {
            TALL_MINIMAP.max(side)
        } else {
            side
        };
        let minimap = Rect::new(bar.x + MARGIN, (h - MARGIN - map).max(0), map, map);
        let grid_w = GRID_WIDTH.min((w - minimap.right()) / 2).max(0);
        let grid = Rect::new(bar.right() - grid_w - MARGIN, bar.y + MARGIN, grid_w, side);
        // Flush with the screen's foot.
        let map_island = Rect::new(
            0,
            minimap.y - MARGIN,
            minimap.right() + MARGIN,
            map + 2 * MARGIN,
        );
        let grid_island = Rect::new(grid.x - MARGIN, bar.y, w - grid.x + MARGIN, bar.h);
        let tray_x = map_island.right() + ISLAND_GAP;
        let tray = Rect::new(
            tray_x,
            bar.y,
            (grid_island.x - ISLAND_GAP - tray_x).max(0),
            bar.h,
        );
        HudLayout {
            bar,
            top,
            field,
            minimap,
            map_island,
            grid_island,
            tray,
            grid,
        }
    }

    /// The foot of the hero's panel: the bar's top, or the minimap's where
    /// that stands higher.
    pub fn hero_foot(&self) -> i32 {
        if self.minimap.y < self.bar.y {
            self.minimap.y - 5
        } else {
            self.bar.y
        }
    }

    /// Where the large map opens: in the middle of the battlefield, under
    /// the `top` pixels of buttons and banners at the field's top. It gives
    /// up to a quarter of its side for them; with less room it covers them.
    pub fn big_map(&self, screen: (i32, i32), top: i32) -> Rect {
        let field = self.field;
        let full = (screen.1 * BIG_MAP_PERCENT / 100)
            .min(field.h - 2 * MARGIN)
            .min(field.w - 2 * MARGIN)
            .max(0);
        // Its frame is 5 pixels wide.
        let room = field.h - MARGIN - top - 5;
        let side = if top > 0 && room >= full * 3 / 4 {
            full.min(room)
        } else {
            full
        };
        Rect::new(
            field.x + (field.w - side) / 2,
            (field.y + (field.h - side) / 2)
                .max(field.y + top + 5)
                .min(field.bottom() - MARGIN - side),
            side,
            side,
        )
    }
}

/// The card's lines for a mercenary: its upkeep, then, when it is overdue, the
/// warning.
pub fn mercenary_lines(m: Mercenary) -> (String, Option<&'static str>) {
    let (grub, marrow) = m.upkeep;
    let cost = match (grub, marrow) {
        (0, 0) => "no upkeep".to_string(),
        (g, 0) => format!("upkeep {g} Grub a minute"),
        (0, m) => format!("upkeep {m} Marrow a minute"),
        (g, m) => format!("upkeep {g} Grub, {m} Marrow a minute"),
    };
    (
        format!("Mercenary: {cost}"),
        m.unpaid.then_some("Unpaid: leaves within a minute"),
    )
}

/// One key and what it does, for the Marshal's Scroll.
pub type HelpKey = (&'static str, &'static str);

/// The keys of the Marshal's Scroll, in groups. The last group's only work
/// where the sandbox's tools do (see [`help_groups`]).
pub const HELP_GROUPS: [(&str, &[HelpKey]); 3] = [
    (
        "Orders",
        &[
            ("L-click", "Select; twice or Ctrl: its type"),
            ("L-drag", "Box select; {WholeArmy}: whole army"),
            ("Tab", "Next type selected (Shift: back)"),
            ("R-click", "March or attack; Alt: column; twice: run"),
            ("R-drag", "Line; Alt: deep; Ctrl: a road"),
            (
                "{Slot1}, {Slot2}, {Slot5}",
                "Move, attack, advance; Shift queues",
            ),
            ("{Slot6}", "Workers clear land, then drag"),
            ("Wall", "Click twice to draw; Shift: 15 deg"),
            ("{Slot4} or {Slot8}", "Next formation (to Column, Wedge)"),
            ("{ArmyShape}", "Next army shape"),
            ("{SaveShape}", "Save this army's shape"),
            ("{Slot9}", "Brace spears; bows skirmish"),
            ("{Slot3}, {Slot10}", "Burn woods; torches at night"),
            ("{Slot6}, {Slot7}, {Slot12}", "Hold; run; fall back"),
            ("Ctrl+{Group1}-{Group9}", "Save a group (Alt: move into)"),
            ("{Group1}-{Group9}", "Recall a group"),
            ("{Alert}", "Jump to alert"),
            ("R, Wheel", "Turn a building you place"),
            (
                "{Slot1} {Slot2} {Slot3}",
                "Selected gate: Auto, Locked, Open",
            ),
            ("Esc", "Cancel, or menu"),
        ],
    ),
    (
        "View",
        &[
            ("{Pan}", "Pan the camera"),
            ("Minimap", "L: look; R: order"),
            ("{BigMap}", "Large map"),
            ("Wheel", "Zoom"),
            ("Alt+Mid", "Rotate the view"),
            (
                "{TurnLeft} {TurnRight} {ResetView}",
                "Turn the view; reset it",
            ),
            ("Shift+F2-5", "Saved view (Ctrl: save)"),
            ("{Ride}", "Ride a regiment"),
            ("F6", "Hero view; V first or third person"),
            ("{Director}", "Director camera"),
            ("{Pause}", "Pause"),
            ("- =", "Slower, faster (offline)"),
            ("{Mute}  {Music}", "Mute; music"),
            ("F11", "Dev overlay"),
            ("{Scroll} or {IdleWorker}", "This scroll"),
            ("{Guide}, {Report}", "Guide; match report"),
            ("{IdleWorker}", "Idle worker"),
            ("Enter", "Chat to team; Shift: all"),
            ("Alt+L-drag", "Ping, wheel; click: look"),
        ],
    ),
    (
        "Sandbox",
        &[
            ("Tab", "Next side (none selected)"),
            ("I", "Computer plays side"),
            ("{BuildMenu}", "Place panel: Field types or any faction"),
            ("[ ]", "Choose the type"),
            ("K", "Place buildings"),
            ("Del", "Remove under mouse"),
            ("Shift+Del", "Clear the field"),
            ("'", "Tune stats"),
            ("Shift+R", "Reload Field types"),
            ("Shift+V", "Show hidden"),
            ("Shift+H", "Hero preview"),
            ("\\", "Show blocked ground"),
            ("L", "AI lens"),
            ("F9", "Change the light"),
            ("F12", "Change the weather"),
            ("F10", "Tune the light"),
            ("C", "Credits"),
        ],
    ),
];

/// The groups to list: in a match, all but the Sandbox's, whose keys do
/// nothing there.
fn help_groups(sandbox_tools: bool) -> &'static [(&'static str, &'static [HelpKey])] {
    &HELP_GROUPS[..HELP_GROUPS.len() - usize::from(!sandbox_tools)]
}

/// The Marshal's Scroll, when it is open.
#[derive(Clone, Copy, Debug, Default)]
pub struct HelpScroll<'a> {
    /// Live lines under the keys: what the computer players are doing, the
    /// formation, what is being placed.
    pub notes: &'a [String],
    /// List the sandbox's tools and the developer's keys too.
    pub sandbox_tools: bool,
}

/// Widget ids for [`Press`]: a kind in the top byte, the widget's number below.
pub(crate) const WIDGET_READY: u32 = 1 << 24;
pub(crate) const WIDGET_IDLE: u32 = 2 << 24;
pub(crate) const WIDGET_ALERT: u32 = 5 << 24;
pub(crate) const WIDGET_QUEUE: u32 = 6 << 24;
pub(crate) const WIDGET_POWER: u32 = 7 << 24;
pub(crate) const WIDGET_HELP: u32 = 8 << 24;
pub(crate) const WIDGET_GUIDE: u32 = 9 << 24;
pub(crate) const WIDGET_PLACE: u32 = 10 << 24;
pub(crate) const WIDGET_PLACE_ROW: u32 = 11 << 24;
pub(crate) const WIDGET_PLACE_SIDE: u32 = 12 << 24;
pub(crate) const WIDGET_TIPS: u32 = 14 << 24;
pub(crate) const WIDGET_GROUP: u32 = 22 << 24;
/// The match kit's buttons (the surrender vote's Yes and No).
pub(crate) const WIDGET_KIT: u32 = 16 << 24;

#[derive(Default)]
pub struct Hud {
    /// A map is being dragged over: the large one (true) or the small.
    dragging: Option<bool>,
    /// Where the large map stood in the last draw.
    big_map: Option<Rect>,
    last_card_click: Option<(u32, u64)>,
    /// Which button the mouse went down on. Buttons fire on release, as the
    /// menus' do; the minimap, like a slider, follows the press.
    press: Press,
    /// The top bar, alert badges and buttons over the battlefield as last drawn.
    over: Vec<Rect>,
    /// The islands at the screen's foot, as last drawn.
    islands: Vec<Rect>,
    /// The prisoners' and beacon's panel under its chip is open.
    orders_open: bool,
    /// Where that chip and that panel were last drawn.
    orders_chip: Option<Rect>,
    orders_panel: Option<Rect>,
    /// Which of `over` are alert badges.
    badges: std::ops::Range<usize>,
    /// The control-group bar as last drawn.
    group_bar: Option<Rect>,
    /// The button the mouse rests on and since when (ms), for tooltips.
    hover: Option<(u32, u64)>,
    /// A tooltip to show once the mouse has rested long enough, this frame.
    tip: Option<Tip>,
    /// Where the tooltip was last drawn.
    tooltip: Option<Rect>,
    /// The regiment (or camp, or item) in the world the mouse rests on and
    /// since when (ms), for the hover card.
    world_hover: Option<(u64, u64)>,
    /// A selected hamlet's parley panel, which takes the army tray's place
    /// while it is set. The game sets and clears it each frame.
    pub parley: Option<crate::parley::ParleyPanel>,
    /// Words over people's heads in the world, under everything else. The
    /// game sets them each frame.
    pub bubbles: Vec<Bubble>,
}

/// A few words over somebody's head.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bubble {
    /// Where the bubble's tail points, in UI pixels.
    pub at: (i32, i32),
    pub text: Cow<'static, str>,
    /// A name rather than words: whoever is talking to you.
    pub name: bool,
}

/// Draw `b`'s words on a slip of linen over its point.
fn draw_bubble(draw: &mut DrawList, b: &Bubble) {
    let w = text_width(&b.text, 1) + 14;
    let (x, y) = (b.at.0 - w / 2, b.at.1 - LINE - 14);
    let slip = Rect::new(x, y, w, LINE + 6);
    draw.shade(slip.inset(-2), 5, theme::SHADOW);
    let linen = if b.name { theme::GOLD } else { BUBBLE };
    draw.fill(slip, 5, 0, linen);
    for n in 0..5 {
        draw.rect(
            Rect::new(b.at.0 - 4 + n, slip.bottom() + n, 9 - 2 * n, 1),
            linen,
        );
    }
    draw.text(x + 7, y + 3, 1, theme::EDGE, &b.text);
}

/// The linen of a [`Bubble`].
const BUBBLE: Color = [238, 226, 198, 236];

/// A tooltip's box: near-black leather in a thin bronze frame.
pub(crate) fn tip_frame(draw: &mut DrawList, r: Rect) {
    draw.plate(r, theme::GROUND);
}

/// A hero's item slots' tooltips use this and the slot.
const TIP_ITEM: u32 = 120;
/// The height of a line under the stat chips.
const LINE: i32 = 16;

/// Secondary text.
pub(crate) fn muted_ink() -> Color {
    theme::INK_MUTED
}

/// The ground of boxes set into a panel.
pub(crate) fn raised() -> Color {
    [46, 39, 34, 255]
}

pub(crate) fn rgb(c: [u8; 3]) -> Color {
    [c[0], c[1], c[2], 255]
}

/// A meter sunk in a dark track: `frac` of it filled in `color`, lit from
/// above.
pub(crate) fn ink_meter(draw: &mut DrawList, r: Rect, frac: f32, color: Color) {
    draw.fill(r, 2, 0, theme::EDGE);
    let inner = r.inset(if r.h > 6 { 2 } else { 1 });
    draw.rect(inner, [44, 38, 34, 255]);
    let w = (inner.w as f32 * frac.clamp(0.0, 1.0)).round() as i32;
    let w = if frac > 0.0 { w.max(1) } else { 0 };
    let bright = mix(color, [255, 255, 255, 255], 0.12);
    draw.gloss(Rect::new(inner.x, inner.y, w, inner.h), 1, bright);
}

/// Icons on buttons: pale bronze.
pub(crate) const ICON_METAL: Color = [226, 190, 132, 255];

impl Hud {
    /// Whether the mouse is dragging the view about on a map.
    pub fn dragging_map(&self) -> bool {
        self.dragging.is_some()
    }

    /// Where the large map is on the screen, while it is open.
    pub fn big_map(&self) -> Option<Rect> {
        self.big_map
    }

    /// Whether a click at `mouse` belongs to the HUD rather than the world.
    pub fn wants(&self, screen: (i32, i32), mouse: (i32, i32)) -> bool {
        let layout = HudLayout::new(screen);
        // What a UI scale leaves past the last whole pixel counts as it.
        let (x, y) = (mouse.0.min(screen.0 - 1), mouse.1.min(screen.1 - 1));
        self.dragging.is_some()
            || [layout.map_island, layout.grid_island]
                .iter()
                .chain(&self.islands)
                .chain(&self.over)
                .any(|r| r.contains(x, y))
    }

    /// The panels drawn over the battlefield by the last [`Hud::frame`]:
    /// all but the alert badges, which move about as the view does.
    pub fn covered(&self) -> impl Iterator<Item = Rect> + '_ {
        (self.over.iter().enumerate())
            .filter(|(i, _)| !self.badges.contains(i))
            .map(|(_, &r)| r)
    }

    /// The islands at the screen's foot the last [`Hud::frame`] drew: what
    /// hides the world there. Between and above them it shows.
    pub fn islands(&self) -> &[Rect] {
        &self.islands
    }

    /// Close the prisoners' and beacon's panel; whether it was open.
    pub fn close_orders(&mut self) -> bool {
        std::mem::take(&mut self.orders_open)
    }

    /// The control-group bar, if the last [`Hud::frame`] had one.
    pub fn group_bar(&self) -> Option<Rect> {
        self.group_bar
    }

    /// Forget what the mouse rests on. Call it on frames the HUD is not
    /// run (a guide or menu over it, or the HUD hidden), so a tooltip or
    /// hover card waits its full delay again when the HUD comes back.
    pub fn forget_hover(&mut self) {
        self.hover = None;
        self.world_hover = None;
    }

    /// Lay out and draw the bar, and report what was clicked.
    pub fn frame(
        &mut self,
        draw: &mut DrawList,
        screen: (i32, i32),
        input: HudInput,
        data: &HudData,
        events: &mut Vec<HudEvent>,
    ) {
        let layout = HudLayout::new(screen);
        self.tip = None;
        // What lies under the prisoners' panel has no mouse while the panel
        // has it, nor what lies under the large map while the map does.
        let on_panel = input;
        let away = |hidden: bool| HudInput {
            mouse: if hidden { NOWHERE } else { input.mouse },
            ..input
        };
        let (mx, my) = input.mouse;
        let panel = self.orders_panel.filter(|_| self.dragging.is_none());
        let on_maps = away(panel.is_some_and(|r| r.contains(mx, my)));
        let big_map = data.minimap.large.map(|banners| {
            let powers = (!data.powers.is_empty()).then_some(powers::ROW_BOTTOM);
            layout.big_map(screen, banners.max(powers.unwrap_or(0)))
        });
        self.big_map = big_map;
        let covered = big_map.is_some_and(|r| r.inset(-5).contains(mx, my));
        let input = away(covered || on_maps.mouse == NOWHERE);
        self.over.clear();
        self.islands.clear();
        for b in &self.bubbles {
            draw_bubble(draw, b);
        }
        self.islands.push(layout.map_island);
        self.islands.push(layout.grid_island);
        island(draw, layout.map_island);
        island(draw, layout.grid_island);
        let tray = self.tray(draw, &layout, input, data, events);
        self.islands.extend(tray);
        if let Some(deploy) = data.deployment {
            deploy_panel(draw, &mut self.press, layout.grid, input, deploy, events);
        } else {
            self.grid(draw, &layout, input, data.grid, events);
        }
        self.map(
            draw,
            layout.minimap,
            false,
            on_maps,
            &data.minimap,
            data.kit.pings,
            events,
        );
        self.top_bar(draw, &layout, input, data, events);
        // What stands on the bar's left end stands on the minimap where
        // that is taller than the bar.
        let tall = layout.minimap.y < layout.bar.y;
        powers::draw(
            draw,
            layout.field,
            input,
            &mut self.press,
            data.powers,
            &mut self.over,
            events,
        );
        // The group bar stands on the islands' line, past the tall minimap
        // and short of the idle-worker button. It keeps that place with no
        // tray under it, and with a hero's panel, which stands on it: the
        // first click of two on a tab brings them, and the second must find
        // the tab.
        let left = if tall { layout.map_island.right() } else { 0 };
        let right = (data.alerts.idle_workers).map_or(layout.field.right(), |_| {
            alerts::idle_button(layout.field).x
        });
        let (group_bar, bar_tip) = group_bar::draw(
            draw,
            (left, layout.bar.y, right),
            input,
            &mut self.press,
            &data.groups,
            &mut self.over,
            events,
        );
        if let Some(t) = bar_tip {
            self.tip = Some(t.into());
        }
        let over_bar = group_bar.map_or(layout.bar.y, |b| b.y);
        let foot = layout.hero_foot().min(over_bar);
        if let Some(h) = &data.hero {
            hero::draw(draw, foot, h, &mut self.over);
            if h.view
                && let Some(r) = hero::view_button(foot)
            {
                self.hero_view_button(draw, r, input, events);
            }
            if let Some((slot, anchor)) = hero::item_under(foot, input.mouse) {
                self.tip = Some(match h.items[slot] {
                    Some(item) => Tip {
                        id: TIP_ITEM + slot as u32,
                        anchor,
                        name: item.name.to_string(),
                        key: String::new(),
                        text: item.effect_text(),
                        note: String::new(),
                    },
                    None => Tip {
                        id: TIP_ITEM + slot as u32,
                        anchor,
                        name: "Empty item slot".to_string(),
                        key: String::new(),
                        text: "Creep camps drop items. Walk the hero over one to take it."
                            .to_string(),
                        note: String::new(),
                    },
                });
            }
        }
        let first_badge = self.over.len();
        let panel = data.hero.as_ref().and_then(|h| hero::panel(foot, h.view));
        let powers = data.powers.len();
        let solid: Vec<Rect> = (powers::buttons_rect(layout.field, powers).into_iter())
            .chain(data.alerts.news.iter().copied())
            .chain([layout.map_island])
            .chain(group_bar)
            .chain(panel)
            .collect();
        alerts::draw(
            draw,
            layout.field,
            &solid,
            input,
            &mut self.press,
            data.alerts,
            &mut self.over,
            events,
        );
        let idle_button = usize::from(data.alerts.idle_workers.is_some());
        self.badges = first_badge..self.over.len() - idle_button;
        // The chat stands over the hero's panel and the group bar, not on them.
        self.group_bar = group_bar;
        let mut chat_field = layout.field;
        let top = data
            .hero
            .map_or(over_bar, |h| hero::panel_top(foot, h.view));
        chat_field.h = (top - chat_field.y).max(0);
        if tall {
            let past = layout.minimap.right() + MARGIN;
            chat_field.w = (chat_field.right() - past).max(0);
            chat_field.x = past;
        }
        let kit_tip = match_kit::draw(
            draw,
            layout.field,
            chat_field,
            input,
            &mut self.press,
            &data.kit,
            &mut self.over,
            events,
        );
        if let Some(t) = kit_tip {
            self.tip = Some(t.into());
        }
        let place_tip = (data.picker.as_ref()).and_then(|picker| {
            placer::draw(
                draw,
                layout.field,
                input,
                &mut self.press,
                picker,
                &mut self.over,
                events,
            )
        });
        if let Some(t) = place_tip {
            self.tip = Some(Tip {
                id: t.id,
                anchor: t.anchor,
                name: t.name,
                key: t.key,
                text: t.text,
                note: String::new(),
            });
        }
        if let Some(card) = &data.tips {
            conquest::draw_tips(
                draw,
                &mut self.press,
                layout.field,
                (layout.tray.x, over_bar),
                input,
                card,
                &mut self.over,
                events,
            );
        }
        if let Some(r) = big_map {
            self.over.push(r.inset(-5));
            self.map(
                draw,
                r,
                true,
                on_maps,
                &data.minimap,
                data.kit.pings,
                events,
            );
        } else if self.dragging == Some(true) {
            self.dragging = None;
        }
        if let Some(scroll) = &data.help {
            let top = if data.powers.is_empty() {
                8
            } else {
                powers::ROW_BOTTOM
            };
            if let Some(r) = draw_scroll(draw, layout.field, top, scroll) {
                self.over.push(r);
            }
        }
        self.orders_panel = self.draw_orders(draw, screen, on_panel, data, events);
        self.finish_tooltip(draw, screen, input);
        self.press.end_frame(input.left_released);
    }
}

/// The ground of one island at the screen's foot: leather under a bronze
/// edge, with a soft shadow.
fn island(draw: &mut DrawList, r: Rect) {
    // A pixel past its foot, for UI scales that do not divide the window's
    // height.
    let r = Rect::new(r.x, r.y, r.w, r.h + 1);
    draw.shade(r, 14, [0, 0, 0, 170]);
    draw.leather(r, 0, theme::LEATHER);
    draw.inner(r, 26, [0, 0, 0, 110]);
    // The frame's foot is under the screen's.
    draw.frame(Rect::new(r.x - 1, r.y, r.w + 2, r.h + 8), Part::Tip, PLAIN);
}

/// The Marshal's Scroll: the keys in groups, then live notes. Drawn at the
/// right of `field`, `top` pixels down. Returns its rectangle.
fn draw_scroll(draw: &mut DrawList, field: Rect, top: i32, scroll: &HelpScroll) -> Option<Rect> {
    const PAD: i32 = 18;
    const ROW: i32 = 17;
    const GAP: i32 = 22;
    let groups = help_groups(scroll.sandbox_tools);
    let widths: Vec<(i32, i32)> = groups
        .iter()
        .map(|(_, keys)| {
            let k = keys.iter().map(|(k, _)| text_width(k, 1)).max();
            let d = keys.iter().map(|(_, d)| text_width(d, 1)).max();
            // A gap after the key, and a heading may be the widest thing.
            (k.unwrap_or(0) + 10, d.unwrap_or(0) + 2)
        })
        .collect();
    let col_w: Vec<i32> = widths.iter().map(|(k, d)| k + d).collect();
    let avail = field.w - 16;
    // As many columns as fit: three, two or one.
    let columns = [3usize, 2, 1]
        .into_iter()
        .find(|&c| {
            let rows_w = (0..c)
                .map(|i| {
                    (i..groups.len())
                        .step_by(c)
                        .map(|g| col_w[g])
                        .max()
                        .unwrap_or(0)
                })
                .sum::<i32>();
            rows_w + (c as i32 - 1) * GAP + 2 * PAD <= avail
        })
        .unwrap_or(1);
    let column_w: Vec<i32> = (0..columns)
        .map(|i| {
            (i..groups.len())
                .step_by(columns)
                .map(|g| col_w[g])
                .max()
                .unwrap_or(0)
        })
        .collect();
    let inner_w = column_w.iter().sum::<i32>() + (columns as i32 - 1) * GAP;
    let w = (inner_w + 2 * PAD).min(avail);
    if w < 120 {
        return None;
    }
    // Leave the idle-worker button's corner clear.
    let room = field.h - top - 8 - 44;
    let r = Rect::new(field.right() - 8 - w, field.y + top, w, room.max(0));
    // The tallest column decides the height: its groups stacked.
    let heights: Vec<i32> = (0..columns)
        .map(|i| {
            (i..groups.len())
                .step_by(columns)
                .map(|g| 24 + groups[g].1.len() as i32 * ROW)
                .sum()
        })
        .collect();
    let keys_h = heights.iter().copied().max().unwrap_or(0);
    // The keys come first; the notes get what room is left.
    let spare = room - (2 * PAD + 26 + keys_h + 4) - 24;
    let fits = (spare / 16).clamp(0, 8) as usize;
    let notes: Vec<String> = scroll
        .notes
        .iter()
        .flat_map(|n| wrap(n, 1, inner_w))
        .take(fits)
        .collect();
    let notes_h = if notes.is_empty() {
        0
    } else {
        24 + notes.len() as i32 * 16
    };
    let h = (2 * PAD + 26 + keys_h + notes_h + 4).min(room);
    if h < 80 {
        return None;
    }
    let r = Rect::new(r.x, r.y, w, h);
    draw.plate(r, theme::GROUND);
    let x0 = r.x + PAD;
    let mut y = r.y + PAD - 4;
    draw.text_bold(x0, y, 1, theme::GOLD, "THE MARSHAL'S SCROLL");
    let hint = "{Scroll} or {IdleWorker} closes";
    draw.text(
        r.right() - PAD - text_width(hint, 1),
        y,
        1,
        muted_ink(),
        hint,
    );
    y += 26;
    let limit = r.bottom() - PAD - notes_h;
    let mut col_x = x0;
    for (c, cw) in column_w.iter().enumerate() {
        let mut cy = y;
        for g in (c..groups.len()).step_by(columns) {
            let (name, keys) = groups[g];
            draw.text_bold(col_x, cy, 1, theme::WOAD_INK, name);
            draw.rect(Rect::new(col_x, cy + 17, *cw, 1), theme::LINE);
            cy += 24;
            for (key, what) in keys {
                if cy + 16 > limit {
                    break;
                }
                draw.text_bold(col_x, cy, 1, theme::GOLD, key);
                draw.text(col_x + widths[g].0, cy, 1, theme::INK, what);
                cy += ROW;
            }
        }
        col_x += cw + GAP;
    }
    if !notes.is_empty() {
        let mut ny = r.bottom() - PAD - notes_h + 4;
        draw.text_bold(x0, ny, 1, theme::WOAD_INK, "Now");
        draw.rect(Rect::new(x0, ny + 17, inner_w, 1), theme::LINE);
        ny += 24;
        for line in &notes {
            draw.text(x0, ny, 1, theme::INK, line);
            ny += 16;
        }
    }
    Some(r)
}

/// The deployment phase, where the command grid will be: time left, what
/// to do, and the Ready button.
fn deploy_panel(
    draw: &mut DrawList,
    press: &mut Press,
    r: Rect,
    input: HudInput,
    deploy: DeployStatus,
    events: &mut Vec<HudEvent>,
) {
    let inner = r.inset(8);
    // The Ready button shows on any screen; the words only where they fit.
    if inner.w < 48 {
        return;
    }
    draw.boxed(r, raised(), 2);
    draw.outline(r, 3, 3, theme::WELD);
    let left = format!(
        "{}:{:02} left",
        deploy.seconds_left / 60,
        deploy.seconds_left % 60
    );
    draw.text_bold(
        inner.x,
        inner.y,
        1,
        theme::GOLD,
        &fit("DEPLOYMENT", 1, inner.w),
    );
    draw.text(
        inner.x,
        inner.y + 20,
        1,
        theme::INK,
        &fit(&left, 1, inner.w),
    );
    let hint = if deploy.ready {
        "Waiting for the others."
    } else {
        "Right-drag to place."
    };
    draw.text(
        inner.x,
        inner.y + 40,
        1,
        muted_ink(),
        &fit(hint, 1, inner.w),
    );
    let button = Rect::new(inner.x, inner.bottom() - 44, inner.w, 44);
    if deploy.ready {
        draw.boxed(button, theme::LINE, 2);
        draw.text_centered(button, 1, theme::GOOD_INK, "Ready");
        return;
    }
    let hot = button.contains(input.mouse.0, input.mouse.1);
    let (clicked, down) = press.widget(
        WIDGET_READY,
        button,
        input.mouse,
        input.left_pressed,
        input.left_released,
    );
    let fill = if hot {
        theme::PRIMARY_HOT
    } else {
        theme::PRIMARY
    };
    let fill = if down { theme::PRIMARY_DOWN } else { fill };
    draw.plaque(button, fill, true, hot && !down, true);
    let scale = if inner.w >= text_width("Ready", 2) + 8 {
        2
    } else {
        1
    };
    draw.text_centered(button, scale, theme::LINEN, "Ready");
    if clicked {
        events.push(HudEvent::Ready);
    }
}

pub(crate) fn luma(c: [u8; 3]) -> u32 {
    (u32::from(c[0]) * 3 + u32::from(c[1]) * 6 + u32::from(c[2])) / 10
}

/// The box in a map's corner that opens or closes the large one.
pub fn map_button(r: Rect) -> Rect {
    Rect::new(r.right() - 20, r.y + 2, 18, 18)
}

#[cfg(test)]
mod tests;
