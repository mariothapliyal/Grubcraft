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

use std::borrow::Cow;

use crate::alerts::{self, AlertData};
use crate::conquest::{self, STOCK_TIPS, StructurePanel, TipsCard, TopBar};
use crate::draw::{Color, DrawList, MapPicture, Rect, fit, mix, text_height, text_width, wrap};
use crate::group_bar::{self, GroupBar};
use crate::hero::{self, HeroPanel};
use crate::icons::{self, Icon};
use crate::keys::{self, Action};
use crate::match_kit::{self, KitData, KitTip};
use crate::orders::{self, Order, Orders, Wait};
use crate::placer::{self, PlacePicker};
use crate::portraits;
use crate::powers::{self, PowerButton};
use crate::skin::{Fade, PLAIN, Part};
use crate::ui::{Press, theme};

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
const CARD_MIN_W: i32 = 48;
const CARD_MAX_W: i32 = 84;
const CARD_GAP: i32 = 4;
/// The command grid is 4 columns by 3 rows, row by row.
pub const GRID_COLS: usize = 4;
pub const GRID_ROWS: usize = 3;
pub const GRID_SLOTS: usize = GRID_COLS * GRID_ROWS;
/// The key text of a grid slot's tooltip: the grid key, and for a hero's
/// ability also its key from the hero's eye (F6: 1 and 2, docs/46).
fn slot_key_text(i: usize, icon: Icon) -> String {
    let hero = (HERO_SLOT_FIRST..HERO_SLOT_FIRST + HERO_ABILITIES).contains(&i)
        && matches!(icon, Icon::Skill | Icon::Ultimate);
    if hero {
        let key = keys::label(Action::slot(i));
        format!("{key} or {} in F6 view", i - HERO_SLOT_FIRST + 1)
    } else {
        keys::label(Action::slot(i))
    }
}

/// A hero's two abilities take the A and S slots (docs/44).
pub const HERO_SLOT_FIRST: usize = 4;
pub const HERO_ABILITIES: usize = 2;
const GRID_GAP: i32 = 4;
/// The gap between two islands of the bottom of the screen.
const ISLAND_GAP: i32 = 6;
/// Room inside the tray's island at each side and above and below what it
/// holds.
const TRAY_SIDE: i32 = 10;
const TRAY_TOP: i32 = 18;
const TRAY_FOOT: i32 = 8;
/// A lone selection's panel: banner, name, bars and orders.
const SELECTION_W: i32 = 340;
/// The four stat chips beside it, two by two.
const CHIP_W: i32 = 100;
const CHIP_H: i32 = 46;
const CHIPS_W: i32 = 2 * CHIP_W + 6;
/// The narrowest card of the two-row tray.
const SMALL_CARD_W: i32 = 36;
/// The parley panel's width in the tray.
const PARLEY_W: i32 = 520;
/// A button must be hovered this long before its tooltip shows, in ms.
pub const TOOLTIP_DELAY_MS: u64 = 350;
/// Two clicks on a card within this long are a double-click.
const DOUBLE_CLICK_MS: u64 = 400;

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

/// A ring on the minimap where something happens now: it grows and fades.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapRing {
    /// Map position, in tiles.
    pub at: [f32; 2],
    pub color: Color,
    /// How far through its beat it is, 0 to 1.
    pub beat: f32,
}

pub struct MinimapData<'a> {
    /// Side of the map, in tiles.
    pub map_tiles: f32,
    /// The ground, the fog and everything standing on it.
    pub picture: &'a MapPicture,
    /// The ground the camera sees, as a polygon in tiles, clamped to the map
    /// (empty draws nothing).
    pub view: &'a [[f32; 2]],
    /// Attacks going on.
    pub rings: &'a [MapRing],
    /// The large map is open over the battlefield, under this many pixels of
    /// banners at the field's top.
    pub large: Option<i32>,
    /// An aimed order waits for a click: a left click on the map gives it.
    pub armed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum CardState {
    #[default]
    Steady,
    Wavering,
    Routing,
}

impl CardState {
    /// The colour of its meter.
    pub fn bar(self) -> Color {
        match self {
            CardState::Steady => theme::WOAD,
            CardState::Wavering => theme::WELD,
            CardState::Routing => theme::MADDER,
        }
    }

    /// The colour of its words: paler than the bar, to be read.
    pub fn ink(self) -> Color {
        match self {
            CardState::Steady => theme::WOAD_INK,
            CardState::Wavering => theme::WAVER_INK,
            CardState::Routing => theme::BAD_INK,
        }
    }

    /// The morale bar's label.
    pub fn label(self) -> &'static str {
        match self {
            CardState::Steady => "Morale",
            CardState::Wavering => "Wavering",
            CardState::Routing => "Routing",
        }
    }

    /// The state as one lower-case word.
    pub fn word(self) -> &'static str {
        match self {
            CardState::Steady => "steady",
            CardState::Wavering => "wavering",
            CardState::Routing => "routing",
        }
    }
}

/// One regiment's card in the army tray.
#[derive(Clone, Debug, Default)]
pub struct Card {
    /// The game's name for this regiment, handed back in events.
    pub id: u32,
    pub name: String,
    pub color: [u8; 3],
    pub models: u16,
    pub max_models: u16,
    /// Hit points left and at full strength: the health bar.
    pub hp: (u32, u32),
    /// Morale points, 0 to 100.
    pub morale: u8,
    /// It never breaks, so it has no morale bar.
    pub never_routs: bool,
    /// Its breaking point, percent of full strength, marked on the health
    /// bar; 0 or 100 for none.
    pub break_at: u8,
    /// Its veteran rank, 0 to 3, shown as chevrons.
    pub rank: u8,
    pub state: CardState,
    pub engaged: bool,
    pub selected: bool,
    /// What it is doing, shown as a small picture on the card.
    pub order: Order,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SlotState {
    /// Not available now (no selection, or the game can't do it yet).
    #[default]
    Off,
    Ready,
    /// Waiting for the click that says where.
    Armed,
    /// Shown dim like [`SlotState::Off`], but a click still comes through,
    /// so the game can say why it can't (too poor, tier too low).
    Blocked,
}

/// One button of the command grid.
#[derive(Clone, Debug, Default)]
pub struct GridSlot<'a> {
    /// The button's readable name ("Formation", "Ember Workshop"). A long
    /// one takes two lines (see [`label_lines`]), or is cut to one when
    /// there is a `detail`.
    pub label: &'a str,
    /// A second line, e.g. the current formation.
    pub detail: &'a str,
    /// What it costs ("180/40"): in the top corner, in the picture's place.
    pub price: &'a str,
    pub state: SlotState,
    /// The mark on the button.
    pub icon: Icon,
    /// The portrait cell of what it builds or trains ([`portraits::cell`]),
    /// shown in the mark's place.
    pub picture: Option<u16>,
    /// One line for the tooltip; empty gives the name and key alone.
    pub tip: &'a str,
    /// Whether the side is short of the price's Grub and of its Marrow:
    /// each is then written in madder.
    pub short: [bool; 2],
    /// A badge on a [`SlotState::Blocked`] button: the tier it needs, or a
    /// lock (0).
    pub lock: Option<u8>,
    /// Why it can't be had now, for the tooltip's last line in the price's
    /// place ("You have 95 of 150 Grub"); empty says nothing.
    pub why: &'a str,
}

/// What the selected regiments are, for the selection panel in the tray.
#[derive(Clone, Copy, Debug, Default)]
pub struct Selection<'a> {
    /// The regiment's name, or "3 regiments" for a mixed selection.
    pub name: &'a str,
    /// The side's colour: the banner's cloth.
    pub color: [u8; 3],
    /// The mark of their troops on the banner.
    pub icon: Icon,
    /// The portrait cell of their type, when they are all one
    /// ([`portraits::cell`]).
    pub picture: Option<u16>,
    /// How many regiments are selected.
    pub regiments: u16,
    /// Soldiers standing and soldiers at full strength, summed.
    pub models: u32,
    pub max_models: u32,
    /// Hit points left and at full strength, summed: the health bar.
    pub hp: (u32, u32),
    /// Morale points, 0 to 100 (the mean of those that can break).
    pub morale: u8,
    /// None of them ever breaks, so there is no morale bar.
    pub never_routs: bool,
    /// One regiment's breaking point, percent of full strength, marked on
    /// the health bar; 0 for none (several regiments, or one that can
    /// break at any strength).
    pub break_at: u8,
    /// One regiment's veteran rank, 0 to 3, shown as chevrons on the
    /// banner; 0 for several regiments.
    pub rank: u8,
    pub state: CardState,
    /// The formation they stand in; empty when it varies or is not known.
    pub formation: &'a str,
    /// What the ground does to them ("In mud: slow, no charges"); empty on
    /// plain ground.
    pub ground: &'a str,
    /// The side's general rides with one of them (docs/37-commander.md).
    pub general: bool,
    /// What they are doing, and what holds them up.
    pub orders: Orders,
    /// Orders queued behind the current one, for a lone regiment.
    pub queued: u8,
    /// Why they waver, as `orders::why` bits (the shaken ones' together).
    pub why: u16,
    /// The army shapes to choose from, as a row of chips along the tray's top
    /// edge. Empty for none, and the row only shows for two or more
    /// regiments.
    pub shapes: &'a [ShapeChip<'a>],
    /// A regiment alone that is hired from a hamlet: what its contract is.
    pub mercenary: Option<Mercenary>,
    /// A regiment alone: its stat chips.
    pub stats: Option<Stats>,
    /// A regiment alone: the abilities that work for it, each a name and
    /// its rule.
    pub abilities: &'a [(&'a str, &'a str)],
    /// A regiment alone: what its side has studied, in one line; empty for
    /// nothing.
    pub research: &'a str,
    /// A regiment alone: what it carries, how it stands and its side's
    /// trophies, a line each.
    pub notes: &'a [String],
}

/// One regiment's fighting numbers and what is added to them now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub attack: u16,
    /// Extra damage from veterancy, in percent.
    pub damage_more: u16,
    pub defence: i32,
    pub defence_more: i32,
    /// Shooting range in tenths of a tile; 0 for none.
    pub range: i32,
    /// Speed in tenths of a tile a second.
    pub speed: i32,
    pub speed_more: i32,
}

/// A hired regiment's contract, for its card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mercenary {
    /// What it costs each minute, in Grub and Marrow (none for a hero hired
    /// for a while).
    pub upkeep: (u32, u32),
    /// Its last upkeep went unpaid: it leaves within a minute unless paid.
    pub unpaid: bool,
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

/// One army shape to choose from: a preset, or a shape you saved.
#[derive(Clone, Copy, Debug, Default)]
pub struct ShapeChip<'a> {
    /// "Line", "Mine 2" ...
    pub label: &'a str,
    /// One line on what it does, for the tooltip.
    pub tip: &'a str,
    /// This is the shape group orders use now.
    pub on: bool,
}

/// The top bar's status strip: what you are playing and how fast.
#[derive(Clone, Copy, Debug, Default)]
pub struct StatusStrip<'a> {
    /// "Sandbox", "Field Battle", "Replay" ...
    pub mode: &'a str,
    /// The side commanded, e.g. "Red".
    pub side: &'a str,
    pub side_color: [u8; 3],
    /// "1x", "0.5x" ...
    pub speed: &'a str,
    pub paused: bool,
    /// Match time.
    pub clock_secs: Option<u32>,
    /// What the weather or the dark does to the fight, e.g. "Fog: sight
    /// 40%"; empty in clear daylight.
    pub sky: &'a str,
    /// The season of a Conquest match with seasons, e.g. "Autumn:
    /// harvest"; empty without.
    pub season: &'a str,
    /// A network match's word on the connection, and its colour.
    pub net: Option<(&'a str, Color)>,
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
            ("T", "Tune stats"),
            ("Shift+R", "Reload Field types"),
            ("Shift+V", "Show hidden"),
            ("Shift+H", "Hero preview"),
            ("G", "Show blocked ground"),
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

pub struct HudData<'a> {
    pub grid: &'a [GridSlot<'a>; GRID_SLOTS],
    /// The top bar's mode, side, speed and clock.
    pub status: StatusStrip<'a>,
    /// The selected regiments, for the panel in the tray.
    pub selection: Option<Selection<'a>>,
    /// The Marshal's Scroll; `None` while it is closed.
    pub help: Option<HelpScroll<'a>>,
    /// The selected hero, once there are heroes (docs/05-combat.md#heroes).
    pub hero: Option<HeroPanel<'a>>,
    pub minimap: MinimapData<'a>,
    pub cards: &'a [Card],
    /// Shown above the cards, e.g. "Selected" or "Group 2".
    pub tray_title: &'a str,
    /// While the armies deploy (docs/06-game-modes.md).
    pub deployment: Option<DeployStatus>,
    pub alerts: AlertData<'a>,
    /// The economy and the clock across the top of the screen (Conquest).
    pub top: Option<TopBar>,
    /// A selected building: its card and queue replace the regiment cards.
    pub structure: Option<StructurePanel<'a>>,
    /// The faction powers you can use (Conquest), as a row of buttons over
    /// the battlefield; none draws nothing.
    pub powers: &'a [PowerButton<'a>],
    /// The Place panel and its top-bar button (Sandbox); `None` hides both.
    pub picker: Option<PlacePicker<'a>>,
    /// Tips on the building being placed or selected (Conquest); `None`
    /// draws nothing.
    pub tips: Option<TipsCard<'a>>,
    /// The Hand over button (Field Battle and Conquest with allies); `None`
    /// hides it.
    pub handover: Option<HandOverButton<'a>>,
    /// The Ransom button (Conquest, while an enemy holds some of your
    /// soldiers prisoner); `None` hides it. `lit` when you can pay.
    pub ransom: Option<HandOverButton<'a>>,
    /// The Recruit button (Conquest, while you hold prisoners): take the
    /// next lot into your army. `lit` when you can pay.
    pub recruit: Option<HandOverButton<'a>>,
    /// The Execute button (Conquest, while you hold prisoners): put those
    /// at your fullest stockade to death. Always lit.
    pub execute: Option<HandOverButton<'a>>,
    /// The Dismiss button (Conquest, while one of your mercenaries is
    /// selected): send it away. `lit` when it may go now (not in a fight).
    pub dismiss: Option<HandOverButton<'a>>,
    /// The Light the beacon button (a Siege, while a defender may light a
    /// beacon): `lit` when this player may light one now.
    pub beacon: Option<HandOverButton<'a>>,
    /// The control-group bar and the whole-army button.
    pub groups: GroupBar<'a>,
    /// The online match kit: chat, pings, the surrender vote and the pause
    /// banner. Default draws nothing.
    pub kit: KitData<'a>,
}

/// The top bar's Hand over button: who your army answers to now.
#[derive(Clone, Copy, Debug, Default)]
pub struct HandOverButton<'a> {
    /// The button's text: "Hand over", or "With <ally>" while the army is away.
    pub label: &'a str,
    /// What a click does next, for the tooltip.
    pub tip: &'a str,
    /// Your army is with an ally now.
    pub lit: bool,
}

/// The deployment phase, as this player sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeployStatus {
    /// Until the battle starts whatever happens.
    pub seconds_left: u32,
    /// This player has pressed Ready.
    pub ready: bool,
}

/// Widget ids for [`Press`]: a kind in the top byte, the widget's number below.
pub(crate) const WIDGET_READY: u32 = 1 << 24;
pub(crate) const WIDGET_IDLE: u32 = 2 << 24;
const WIDGET_SLOT: u32 = 3 << 24;
const WIDGET_CARD: u32 = 4 << 24;
pub(crate) const WIDGET_ALERT: u32 = 5 << 24;
pub(crate) const WIDGET_QUEUE: u32 = 6 << 24;
pub(crate) const WIDGET_POWER: u32 = 7 << 24;
pub(crate) const WIDGET_HELP: u32 = 8 << 24;
pub(crate) const WIDGET_GUIDE: u32 = 9 << 24;
pub(crate) const WIDGET_PLACE: u32 = 10 << 24;
pub(crate) const WIDGET_PLACE_ROW: u32 = 11 << 24;
pub(crate) const WIDGET_PLACE_SIDE: u32 = 12 << 24;
const WIDGET_SHAPE: u32 = 13 << 24;
pub(crate) const WIDGET_TIPS: u32 = 14 << 24;
const WIDGET_HANDOVER: u32 = 15 << 24;
const WIDGET_RANSOM: u32 = 17 << 24;
const WIDGET_RECRUIT: u32 = 18 << 24;
const WIDGET_EXECUTE: u32 = 19 << 24;
const WIDGET_DISMISS: u32 = 20 << 24;
const WIDGET_BEACON: u32 = 21 << 24;
const WIDGET_ORDERS: u32 = 24 << 24;
const WIDGET_HERO_VIEW: u32 = 25 << 24;
pub(crate) const WIDGET_GROUP: u32 = 22 << 24;
const WIDGET_MAP: u32 = 23 << 24;
/// The match kit's buttons (the surrender vote's Yes and No).
pub(crate) const WIDGET_KIT: u32 = 16 << 24;

/// What the mouse did since the last frame, in UI pixels.
#[derive(Clone, Copy, Debug, Default)]
pub struct HudInput {
    pub mouse: (i32, i32),
    pub left_pressed: bool,
    pub left_released: bool,
    pub right_pressed: bool,
    /// Shift is held.
    pub shift: bool,
    /// Alt is held.
    pub alt: bool,
    /// Milliseconds on any steady clock, for double-clicks.
    pub now_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HudEvent {
    /// Move the camera to this map position, in tiles.
    Jump([f32; 2]),
    /// Right click on a map: order the selection to this position (tiles).
    Order([f32; 2]),
    /// A left click on a map with an aimed order armed: give it there.
    MapAim([f32; 2]),
    /// Alt and a click on a map: ping there.
    MapPing([f32; 2]),
    /// The map's corner button: open or close the large map.
    ToggleBigMap,
    /// Select this regiment; with `add`, toggle it in the selection.
    Select { id: u32, add: bool },
    /// Move the camera to this regiment.
    Centre(u32),
    /// A command grid button was clicked (its index, row by row).
    Command(usize),
    /// Done deploying.
    Ready,
    /// An alert badge was clicked (the [`Alert::id`](crate::alerts::Alert::id) it carries).
    Alert(u32),
    /// The idle-worker button was clicked.
    IdleWorker,
    /// Take this unit (its index in the queue) out of the selected building's
    /// training queue.
    Unqueue(usize),
    /// A faction power's button was clicked (its place in
    /// [`HudData::powers`]).
    Power(usize),
    /// The `? Help` button was clicked: open or close the Marshal's Scroll.
    ToggleHelp,
    /// The Guide button was clicked: open the Guide.
    OpenGuide,
    /// The Place button (or the panel's close box) was clicked: open or close
    /// the Place panel.
    TogglePlacer,
    /// A troop row of the Place panel was clicked (its place in
    /// [`PlacePicker::rows`]): choose the type and arm placing.
    PlaceUnit(usize),
    /// A side of the Place panel was clicked (its place in
    /// [`PlacePicker::sides`]): place for, and command, that side.
    PlaceSide(usize),
    /// A tab of the Place panel was clicked (its place in
    /// [`PlacePicker::tabs`]): show that table's troops.
    PlaceTab(usize),
    /// A faction chip of the Place panel's roster tab was clicked (its place
    /// in [`PlacePicker::chips`]).
    PlaceFaction(usize),
    /// The info button of a selected building (or its tips card's close
    /// box) was clicked: show or hide the building's tips.
    ToggleTips,
    /// An army shape chip of the selection panel was clicked (its place in
    /// [`Selection::shapes`]).
    ArmyShape(usize),
    /// The Hand over button was clicked: pass your army to the next ally, or
    /// take it back after the last.
    HandOver,
    /// Ransom the next lot of your soldiers held prisoner.
    Ransom,
    /// Recruit the next lot of the prisoners you hold.
    Recruit,
    /// Put to death the prisoners at your fullest stockade.
    Execute,
    /// Dismiss the selected mercenaries.
    Dismiss,
    /// Light the Siege beacon the player may light.
    LightBeacon,
    /// A control group's tab was clicked (its key, 0 to 9).
    Group(usize),
    /// The whole-army button was clicked.
    Army,
    /// The Hero view button on the hero's panel was clicked.
    HeroView,
    /// The surrender vote banner's Yes (`true`) or No was clicked.
    SurrenderVote(bool),
}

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

/// A regiment in the world under the mouse, for the hover card.
#[derive(Clone, Copy, Debug)]
pub struct HoverCard<'a> {
    /// The game's name for this regiment; a new one restarts the delay.
    pub id: u64,
    pub name: &'a str,
    /// Not yours.
    pub enemy: bool,
    pub models: u16,
    pub max_models: u16,
    /// Hit points left and at full strength.
    pub hp: (u32, u32),
    /// It never breaks, so there is no morale to tell.
    pub never_routs: bool,
    pub order: Order,
    pub waiting: Option<Wait>,
    /// Orders queued behind its current one.
    pub queued: u8,
    pub state: CardState,
    /// Why it wavers, as `orders::why` bits.
    pub why: u16,
    /// What its side has studied ("Studied: weapons 2"), or nothing.
    pub studied: &'a str,
    /// What it carries, how it stands and its side's trophies, a line each.
    pub notes: &'a [String],
}

/// A thing in the world under the mouse that is not a regiment (a creep
/// camp, an item on the ground), for its tooltip.
#[derive(Clone, Copy, Debug)]
pub struct WorldTip<'a> {
    /// The game's name for this thing; a new one restarts the delay.
    pub id: u64,
    pub title: &'a str,
    pub lines: &'a [String],
}

/// Padding and row height of a tooltip's box.
const TIP_PAD: i32 = 9;
const TIP_ROW: i32 = 18;

/// Whether the mouse has rested on `id` for [`TOOLTIP_DELAY_MS`]; `seen`
/// remembers what it rests on and since when (ms).
fn rested<T: PartialEq + Copy>(seen: &mut Option<(T, u64)>, id: T, now_ms: u64) -> bool {
    let since = match *seen {
        Some((was, since)) if was == id => since,
        _ => {
            *seen = Some((id, now_ms));
            now_ms
        }
    };
    now_ms.wrapping_sub(since) >= TOOLTIP_DELAY_MS
}

/// The size of a tooltip box for `lines` rows up to `width` pixels long.
pub(crate) fn tip_size(width: i32, lines: usize) -> (i32, i32) {
    (
        width + 2 * TIP_PAD,
        lines as i32 * TIP_ROW + 2 * TIP_PAD - 2,
    )
}

/// A tooltip's box: near-black leather in a thin bronze frame.
pub(crate) fn tip_frame(draw: &mut DrawList, r: Rect) {
    draw.plate(r, theme::GROUND);
}

/// Where a `w` by `h` tooltip goes beside the mouse: right of it, left of
/// it near the screen's right edge, always wholly on the screen.
fn tip_beside_mouse(screen: (i32, i32), mouse: (i32, i32), w: i32, h: i32) -> Rect {
    let x = if mouse.0 + 16 + w + 4 > screen.0 {
        mouse.0 - 12 - w
    } else {
        mouse.0 + 16
    };
    let x = x.clamp(4, (screen.0 - w - 4).max(4));
    let y = (mouse.1 + 18).clamp(4, (screen.1 - h - 4).max(4));
    Rect::new(x, y, w, h)
}

/// A tooltip's bold title and, under it, `body` in ink, one line each, in
/// the frame `r`. Returns the y of the last line drawn.
pub(crate) fn tip_title_and_lines(
    draw: &mut DrawList,
    r: Rect,
    title: &str,
    body: &[String],
) -> i32 {
    let mut ty = r.y + TIP_PAD - 1;
    draw.text_bold(r.x + TIP_PAD, ty, 1, theme::GOLD, title);
    for line in body {
        ty += TIP_ROW;
        draw.text(r.x + TIP_PAD, ty, 1, theme::INK, line);
    }
    ty
}

/// "40 of 60 soldiers".
fn soldiers_text(models: u32, max_models: u32) -> String {
    format!("{models} of {max_models} soldiers")
}

/// How much of a regiment is left, in words: its soldiers, or for a single
/// body (a ram, a monster, a hero) its hit points, since "1 of 1" says
/// nothing until it dies.
fn strength_text(models: u32, max_models: u32, hp: (u32, u32)) -> String {
    if max_models == 1 {
        format!("{} of {} hit points", hp.0, hp.1)
    } else {
        soldiers_text(models, max_models)
    }
}

/// The health bar's fill: hit points left of those at full strength.
fn health_frac((left, full): (u32, u32)) -> f32 {
    left as f32 / full.max(1) as f32
}

/// Widget id of the Help button's tooltip; grid slots use their index.
const TIP_HELP: u32 = 100;
const TIP_MAP: u32 = 120;
const TIP_GUIDE: u32 = 101;
const TIP_PLACE: u32 = 102;
const TIP_HANDOVER: u32 = 103;
const TIP_RANSOM: u32 = 104;
const TIP_RECRUIT: u32 = 105;
const TIP_EXECUTE: u32 = 106;
const TIP_DISMISS: u32 = 107;
const TIP_BEACON: u32 = 108;
/// A hero's item slots' tooltips use this and the slot.
const TIP_ITEM: u32 = 120;
/// Army shape chips' tooltips use this and their place.
const TIP_SHAPE: u32 = 110;
const TIP_STAT: u32 = 170;
const TIP_SKY: u32 = 174;
const TIP_SEASON: u32 = 175;
const TIP_ORDERS: u32 = 176;
const TIP_HERO_VIEW: u32 = 177;
const TIP_STOCK: u32 = 190;
const TIP_ABILITY: u32 = 180;
/// The height of a line under the stat chips.
const LINE: i32 = 16;

/// What a tooltip says, about the button `id` at `anchor`.
#[derive(Clone, Debug)]
struct Tip {
    id: u32,
    anchor: Rect,
    name: String,
    key: String,
    text: String,
    note: String,
}

impl From<KitTip> for Tip {
    fn from(t: KitTip) -> Tip {
        Tip {
            id: t.id,
            anchor: t.anchor,
            name: t.name,
            key: t.key,
            text: t.text,
            note: String::new(),
        }
    }
}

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
fn price_parts(price: &str, short: [bool; 2], ink: Color, off: bool) -> Vec<(&str, Color)> {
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

/// A tick on health bar `r` at the breaking point, `percent` of full
/// strength (docs/05, "Morale"): the regiment can't rout above it. Nothing
/// for 0 or 100.
fn break_mark(draw: &mut DrawList, r: Rect, percent: u8) {
    if percent == 0 || percent >= 100 {
        return;
    }
    let inner = r.inset(2);
    let x = inner.x + inner.w * i32::from(percent) / 100;
    draw.rect(Rect::new(x - 1, r.y - 1, 3, r.h + 2), theme::EDGE);
    draw.rect(Rect::new(x, r.y - 1, 1, r.h + 2), theme::LINEN);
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

    /// Where the tooltip was drawn this frame, if there is one.
    pub fn tooltip_rect(&self) -> Option<Rect> {
        self.tooltip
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

    /// Show the tooltip a button asked for once the mouse has rested on it
    /// for [`TOOLTIP_DELAY_MS`]; forget the rest when it moves away.
    fn finish_tooltip(&mut self, draw: &mut DrawList, screen: (i32, i32), input: HudInput) {
        self.tooltip = None;
        let Some(tip) = self.tip.take() else {
            self.hover = None;
            return;
        };
        if !rested(&mut self.hover, tip.id, input.now_ms) {
            return;
        }
        const WRAP: i32 = 240;
        const PAD: i32 = TIP_PAD;
        let body: Vec<String> = if tip.text.is_empty() {
            Vec::new()
        } else {
            wrap(&tip.text, 1, WRAP)
        };
        let head = if tip.key.is_empty() {
            tip.name.clone()
        } else {
            format!("{}  [{}]", tip.name, tip.key)
        };
        let widest = body
            .iter()
            .map(String::as_str)
            .chain([head.as_str(), tip.note.as_str()])
            .map(|l| text_width(l, 1))
            .max()
            .unwrap_or(0);
        let lines = 1 + body.len() + usize::from(!tip.note.is_empty());
        let (w, h) = tip_size(widest, lines);
        // Above the button; below it when there is no room above; always
        // wholly on the screen.
        let mut y = tip.anchor.y - h - 6;
        if y < 4 {
            y = tip.anchor.bottom() + 6;
        }
        let x = (tip.anchor.right() - w).clamp(4, (screen.0 - w - 4).max(4));
        let y = y.clamp(4, (screen.1 - h - 4).max(4));
        let r = Rect::new(x, y, w, h);
        tip_frame(draw, r);
        let mut ty = tip_title_and_lines(draw, r, &tip.name, &body);
        if !tip.key.is_empty() {
            let key = format!("[{}]", tip.key);
            draw.text(
                r.right() - PAD - text_width(&key, 1),
                r.y + PAD - 1,
                1,
                theme::WOAD_INK,
                &key,
            );
        }
        if !tip.note.is_empty() {
            ty += TIP_ROW;
            draw.text(r.x + PAD, ty, 1, muted_ink(), &tip.note);
        }
        self.tooltip = Some(r);
    }

    /// The card for the regiment in the world under the mouse, once the
    /// mouse has rested on it for [`TOOLTIP_DELAY_MS`]. Call it after
    /// [`Hud::frame`] with `None` whenever the mouse is over the HUD, a menu
    /// or nothing. Returns where the card was drawn.
    pub fn hover_card(
        &mut self,
        draw: &mut DrawList,
        screen: (i32, i32),
        mouse: (i32, i32),
        now_ms: u64,
        card: Option<&HoverCard>,
    ) -> Option<Rect> {
        let Some(c) = card else {
            self.world_hover = None;
            return None;
        };
        if !rested(&mut self.world_hover, c.id, now_ms) {
            return None;
        }
        const PAD: i32 = TIP_PAD;
        const ROW: i32 = TIP_ROW;
        let title = if c.enemy {
            format!("{} (enemy)", c.name)
        } else {
            c.name.to_string()
        };
        let count = strength_text(c.models.into(), c.max_models.into(), c.hp);
        let doing = orders::order_text(c.order, c.waiting, c.queued);
        let morale = if c.never_routs {
            "Never routs".to_string()
        } else {
            format!("Morale: {}", c.state.word())
        };
        let why = if c.state == CardState::Steady {
            None
        } else {
            orders::why_text(c.why)
        };
        let widest = [
            text_width(&title, 1),
            text_width(&count, 1),
            text_width(&doing, 1) + 18,
            text_width(&morale, 1),
            why.as_ref().map_or(0, |w| text_width(w, 1)),
            text_width(c.studied, 1),
        ]
        .into_iter()
        .chain(c.notes.iter().map(|n| text_width(n, 1)))
        .max()
        .unwrap_or(1);
        let lines =
            4 + i32::from(why.is_some()) + i32::from(!c.studied.is_empty()) + c.notes.len() as i32;
        let (w, h) = tip_size(widest, lines as usize);
        let r = tip_beside_mouse(screen, mouse, w, h);
        tip_frame(draw, r);
        let (tx, mut ty) = (r.x + PAD, r.y + PAD - 1);
        draw.text_bold(tx, ty, 1, theme::GOLD, &title);
        ty += ROW;
        draw.text(tx, ty, 1, theme::INK, &count);
        ty += ROW;
        icons::icon(
            draw,
            Rect::new(tx, ty - 1, 14, 14),
            c.order.icon(),
            theme::INK,
        );
        draw.text_bold(tx + 18, ty, 1, theme::INK, &doing);
        ty += ROW;
        draw.text(tx, ty, 1, c.state.ink(), &morale);
        if let Some(why) = why {
            ty += ROW;
            draw.text(tx, ty, 1, muted_ink(), &why);
        }
        if !c.studied.is_empty() {
            ty += ROW;
            draw.text(tx, ty, 1, theme::WOAD_INK, c.studied);
        }
        for note in c.notes {
            ty += ROW;
            draw.text(tx, ty, 1, theme::INK, note);
        }
        Some(r)
    }

    /// The tooltip for a camp or item in the world under the mouse, once the
    /// mouse has rested on it for [`TOOLTIP_DELAY_MS`]. Call it after
    /// [`Hud::frame`] in place of [`Hud::hover_card`] when the mouse is on
    /// one. Returns where it was drawn.
    pub fn world_tip(
        &mut self,
        draw: &mut DrawList,
        screen: (i32, i32),
        mouse: (i32, i32),
        now_ms: u64,
        tip: &WorldTip,
    ) -> Option<Rect> {
        if !rested(&mut self.world_hover, tip.id, now_ms) {
            return None;
        }
        const WRAP: i32 = 272;
        let body: Vec<String> = tip.lines.iter().flat_map(|l| wrap(l, 1, WRAP)).collect();
        let widest = body
            .iter()
            .map(String::as_str)
            .chain([tip.title])
            .map(|l| text_width(l, 1))
            .max()
            .unwrap_or(0);
        let (w, h) = tip_size(widest, 1 + body.len());
        let r = tip_beside_mouse(screen, mouse, w, h);
        tip_frame(draw, r);
        tip_title_and_lines(draw, r, tip.title, &body);
        Some(r)
    }

    /// The top bar: the economy (Conquest), then the status chips and the
    /// Help button from the right.
    fn top_bar(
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
    fn hero_view_button(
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
    fn top_button(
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

    /// The panel under the prisoners' chip: its buttons, one under another.
    /// Hands back where it stands, if it is open.
    fn draw_orders(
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

    fn grid(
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

    /// One map, small or large, in `r`: its clicks, its picture, what moves
    /// on it and its corner button.
    #[allow(clippy::too_many_arguments)]
    fn map(
        &mut self,
        draw: &mut DrawList,
        r: Rect,
        large: bool,
        input: HudInput,
        m: &MinimapData,
        pings: &[match_kit::PingMark],
        events: &mut Vec<HudEvent>,
    ) {
        let (mx, my) = input.mouse;
        let button = map_button(r);
        let at = |r: Rect| -> [f32; 2] {
            let u = ((mx - r.x) as f32 / r.w as f32).clamp(0.0, 1.0);
            let v = ((my - r.y) as f32 / r.h as f32).clamp(0.0, 1.0);
            [u * m.map_tiles, v * m.map_tiles]
        };
        let on_button = button.contains(mx, my);
        let on_map = r.contains(mx, my) && !on_button;
        if input.left_pressed && on_map {
            if input.alt {
                events.push(HudEvent::MapPing(at(r)));
            } else if m.armed {
                events.push(HudEvent::MapAim(at(r)));
            } else {
                self.dragging = Some(large);
            }
        } else if input.right_pressed && on_map && self.dragging.is_none() {
            events.push(HudEvent::Order(at(r)));
        }
        if self.dragging == Some(large) {
            events.push(HudEvent::Jump(at(r)));
            if input.left_released {
                self.dragging = None;
            }
        }
        let widget = WIDGET_MAP + u32::from(large);
        let (clicked, down) = self.press.widget(
            widget,
            button,
            input.mouse,
            input.left_pressed,
            input.left_released,
        );
        if clicked {
            events.push(HudEvent::ToggleBigMap);
        }

        if large {
            draw.shade(r, 40, [0, 0, 0, 220]);
        }
        draw.rect(r.inset(-3), theme::EDGE);
        draw.picture(r, m.picture);
        draw.inner(r, 22, [0, 0, 0, 120]);

        let to_screen = |p: [f32; 2]| -> (i32, i32) {
            (
                r.x + (p[0] / m.map_tiles * r.w as f32) as i32,
                r.y + (p[1] / m.map_tiles * r.h as f32) as i32,
            )
        };
        for ring in m.rings {
            map_ring(draw, r, to_screen(ring.at), ring.beat, ring.color);
        }
        for p in pings {
            match_kit::map_mark(draw, r, m.map_tiles, p, input.now_ms);
        }
        // The camera's ground: a white outline with a dark edge.
        for (shift, color) in [(1, theme::EDGE), (0, [255, 250, 230, 255])] {
            for (i, &a) in m.view.iter().enumerate() {
                let b = m.view[(i + 1) % m.view.len()];
                let (a, b) = (to_screen(a), to_screen(b));
                line(
                    draw,
                    r,
                    (a.0 + shift, a.1 + shift),
                    (b.0 + shift, b.1 + shift),
                    color,
                );
            }
        }
        draw.frame(r.inset(-6), Part::Map, PLAIN);

        let hot = button.contains(mx, my);
        slot_face(draw, button, SlotState::Ready, hot, down);
        let mark = if large { "x" } else { "+" };
        draw.text_centered(button, 1, theme::LINEN, mark);
        if hot {
            let (name, text) = if large {
                ("Close the large map", "Esc closes it too.")
            } else {
                ("Large map", "Opens the map over the battlefield.")
            };
            self.tip = Some(Tip {
                id: TIP_MAP + u32::from(large),
                anchor: button,
                name: name.to_string(),
                key: keys::label(Action::BigMap),
                text: text.to_string(),
                note: String::new(),
            });
        }
    }

    /// The army shape chips along `strip`: one button each, the chosen one lit.
    fn shape_chips(
        &mut self,
        draw: &mut DrawList,
        strip: Rect,
        input: HudInput,
        chips: &[ShapeChip],
        events: &mut Vec<HudEvent>,
    ) {
        let (label_x, rects) = shape_chip_rects(strip, chips);
        if let Some(x) = label_x {
            draw.text_bold(
                x,
                strip.y + (strip.h - text_height(1)) / 2,
                1,
                theme::GOLD,
                SHAPE_LABEL,
            );
        }
        for (i, (chip, &rect)) in chips.iter().zip(&rects).enumerate() {
            let over = rect.contains(input.mouse.0, input.mouse.1);
            let (clicked, down) = self.press.widget(
                WIDGET_SHAPE + i as u32,
                rect,
                input.mouse,
                input.left_pressed,
                input.left_released,
            );
            if clicked {
                events.push(HudEvent::ArmyShape(i));
            }
            if over {
                self.tip = Some(Tip {
                    id: TIP_SHAPE + i as u32,
                    anchor: rect,
                    name: format!("Army shape: {}", chip.label),
                    key: "O".to_string(),
                    text: chip.tip.to_string(),
                    note: SHAPE_NOTE.to_string(),
                });
            }
            let state = if chip.on {
                SlotState::Armed
            } else {
                SlotState::Ready
            };
            let (_, text) = slot_colors(state, over);
            slot_face(draw, rect, state, over, down);
            if chip.on {
                let x = rect.x + (rect.w - text_width(chip.label, 1)) / 2;
                draw.text_bold(
                    x,
                    rect.y + (rect.h - text_height(1)) / 2,
                    1,
                    text,
                    chip.label,
                );
            } else {
                draw.text_centered(rect, 1, text, chip.label);
            }
        }
    }

    /// The tray's island, as wide as what it holds; `None` with nothing to
    /// hold.
    fn tray(
        &mut self,
        draw: &mut DrawList,
        layout: &HudLayout,
        input: HudInput,
        data: &HudData,
        events: &mut Vec<HudEvent>,
    ) -> Option<Rect> {
        let max = layout.tray;
        let room = max.w - 2 * TRAY_SIDE;
        if room < CARD_MIN_W {
            return None;
        }
        let height = max.h - TRAY_TOP - TRAY_FOOT;
        let shapes = data
            .selection
            .filter(|s| data.cards.len() > 1 && !s.shapes.is_empty());
        let shapes = shapes.filter(|_| data.structure.is_none() && self.parley.is_none());
        let want = if self.parley.is_some() {
            PARLEY_W
        } else if let Some(s) = &data.structure {
            conquest::structure_width(s).max(text_width(data.tray_title, 1))
        } else {
            tray_plan(room, height, data, shapes.is_some()).width
        };
        if want <= 0 {
            return None;
        }
        let chips = shapes.map_or(0, |s| shape_chips_width(s.shapes));
        let w = want.max(chips).min(room);
        let r = Rect::new(max.x, max.y, w + 2 * TRAY_SIDE, max.h);
        island(draw, r);
        let mut inner = Rect::new(r.x + TRAY_SIDE, r.y + TRAY_TOP, w, height);
        if let Some(p) = &self.parley {
            crate::parley::draw(draw, r, p);
            return Some(r);
        }
        if let Some(sel) = shapes {
            let strip = Rect::new(inner.x, inner.y, inner.w, SHAPE_CHIP_H);
            self.shape_chips(draw, strip, input, sel.shapes, events);
            let used = SHAPE_CHIP_H + 4;
            inner = Rect::new(inner.x, inner.y + used, inner.w, inner.h - used);
        }
        if let Some(s) = &data.structure {
            draw.text_bold(inner.x, inner.y - 2, 1, theme::GOLD, data.tray_title);
            let row = Rect::new(inner.x, inner.y + 18, inner.w, inner.h - 18);
            if let Some(t) = conquest::draw_structure(draw, &mut self.press, row, input, s, events)
            {
                self.tip = Some(t.into());
            }
            return Some(r);
        }
        let plan = tray_plan(room, height, data, shapes.is_some());
        let mut cards_x = inner.x;
        if let Some(sel) = &data.selection {
            let panel = Rect::new(inner.x, inner.y, plan.selection.min(inner.w), inner.h);
            // With the chips beside it, what it can do and what it has
            // studied go under them; else they are lines of the panel.
            let under = plan.chips;
            let in_panel = Selection {
                abilities: if under { &[] } else { sel.abilities },
                research: if under { "" } else { sel.research },
                ..*sel
            };
            draw_selection(draw, panel, &in_panel);
            if let Some(stats) = sel.stats.filter(|_| under) {
                let x = panel.right() + 8;
                self.stat_chips(draw, x, inner.y, input, &stats);
                let foot = Rect::new(x, inner.y + 2 * (CHIP_H + 6), inner.right() - x, LINE);
                self.kit_lines(draw, foot, input, sel);
            }
            cards_x = panel.right() + 10;
        }
        let Some(cards) = plan.cards else {
            return Some(r);
        };
        draw.text_bold(cards_x, inner.y - 2, 1, theme::GOLD, data.tray_title);
        for (i, card) in data.cards.iter().take(cards.shown).enumerate() {
            let (col, line) = ((i % cards.cols) as i32, (i / cards.cols) as i32);
            let rect = Rect::new(
                cards_x + col * (cards.w + CARD_GAP),
                inner.y + 18 + line * (cards.h + CARD_GAP),
                cards.w,
                cards.h,
            );
            let hot = rect.contains(input.mouse.0, input.mouse.1);
            let (clicked, _) = self.press.widget(
                WIDGET_CARD + i as u32,
                rect,
                input.mouse,
                input.left_pressed,
                input.left_released,
            );
            if clicked {
                let double = self.last_card_click.is_some_and(|(id, at)| {
                    id == card.id && input.now_ms.wrapping_sub(at) < DOUBLE_CLICK_MS
                });
                self.last_card_click = Some((card.id, input.now_ms));
                // The first click of a double-click already selected it.
                events.push(if double {
                    HudEvent::Centre(card.id)
                } else {
                    HudEvent::Select {
                        id: card.id,
                        add: input.shift,
                    }
                });
            }
            if cards.small {
                draw_small_card(draw, rect, card, hot);
            } else {
                draw_card(draw, rect, card, hot);
            }
        }
        if cards.shown < data.cards.len() {
            let more = format!("+{}", data.cards.len() - cards.shown);
            let x = inner.right() - text_width(&more, 1);
            draw.text_bold(x.max(cards_x), inner.y - 2, 1, theme::WOAD_INK, &more);
        }
        Some(r)
    }

    /// The abilities of a lone regiment, each with its rule as a tooltip,
    /// and what it has studied, a line each from the top of `at`.
    fn kit_lines(&mut self, draw: &mut DrawList, at: Rect, input: HudInput, s: &Selection) {
        let mut y = at.y;
        let mut x = at.x;
        for (i, &(name, rule)) in s.abilities.iter().enumerate() {
            let comma = if i + 1 < s.abilities.len() { "," } else { "" };
            let word = format!("{name}{comma}");
            let width = text_width(&word, 1);
            if x + width > at.right() {
                draw.text(x, y, 1, muted_ink(), &fit("...", 1, at.right() - x));
                break;
            }
            draw.text_bold(x, y, 1, theme::WOAD_INK, &word);
            let r = Rect::new(x, y - 2, text_width(name, 1), LINE);
            if r.contains(input.mouse.0, input.mouse.1) {
                self.tip = Some(Tip {
                    id: TIP_ABILITY + i as u32,
                    anchor: r,
                    name: name.into(),
                    key: String::new(),
                    text: rule.into(),
                    note: String::new(),
                });
            }
            x += width + 8;
        }
        if !s.abilities.is_empty() {
            y += LINE;
        }
        if !s.research.is_empty() {
            let line = fit(s.research, 1, at.w);
            draw.text(at.x, y, 1, theme::INK, &line);
        }
    }

    /// Attack, defence, range and speed, two by two from (`x`, `y`), with
    /// what the veterancy and the formation add.
    fn stat_chips(&mut self, draw: &mut DrawList, x: i32, y: i32, input: HudInput, s: &Stats) {
        let tiles = |tenths: i32| format!("{}.{}", tenths / 10, (tenths % 10).abs());
        let signed = |v: i32| match v {
            0 => String::new(),
            v => format!("{v:+}"),
        };
        let speed_more = match s.speed_more {
            0 => String::new(),
            v => format!("{}{}", if v < 0 { "-" } else { "+" }, tiles(v.abs())),
        };
        let chips = [
            (
                "Attack",
                s.attack.to_string(),
                match s.damage_more {
                    0 => String::new(),
                    p => format!("+{p}% dmg"),
                },
                "Melee skill, against the enemy's defence. A veteran's blows and arrows also \
                 do more damage.",
                0,
            ),
            (
                "Defence",
                s.defence.to_string(),
                signed(s.defence_more),
                "Melee defence to the front, with what the formation adds or costs.",
                s.defence_more,
            ),
            (
                "Range",
                if s.range == 0 {
                    "none".to_string()
                } else {
                    tiles(s.range)
                },
                String::new(),
                "How far they shoot, in tiles.",
                0,
            ),
            (
                "Speed",
                tiles(s.speed),
                speed_more,
                "Marching speed in tiles a second, with what the formation adds or costs.",
                s.speed_more,
            ),
        ];
        for (i, (label, value, more, tip, sign)) in chips.into_iter().enumerate() {
            let r = Rect::new(
                x + (i as i32 % 2) * (CHIP_W + 6),
                y + (i as i32 / 2) * (CHIP_H + 6),
                CHIP_W,
                CHIP_H,
            );
            draw.boxed(r, raised(), 1);
            draw.text(r.x + 7, r.y + 5, 1, muted_ink(), label);
            draw.text_bold(r.x + 7, r.y + 24, 1, theme::LINEN, &value);
            let ink = if sign < 0 {
                theme::BAD_INK
            } else {
                theme::GOOD_INK
            };
            let at = r.x + 7 + text_width(&value, 1) + 6;
            draw.text(at, r.y + 24, 1, ink, &fit(&more, 1, r.right() - 3 - at));
            if r.contains(input.mouse.0, input.mouse.1) {
                self.tip = Some(Tip {
                    id: TIP_STAT + i as u32,
                    anchor: r,
                    name: label.into(),
                    key: String::new(),
                    text: tip.into(),
                    note: String::new(),
                });
            }
        }
    }
}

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

type OrderChip<'a> = (HandOverButton<'a>, u32, u32, &'static str, HudEvent);

/// The buttons behind the prisoners' chip that are there now.
fn order_chips<'a>(data: &HudData<'a>) -> Vec<OrderChip<'a>> {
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
fn orders_name(orders: &[OrderChip]) -> (&'static str, Icon) {
    if orders.iter().all(|o| o.1 == WIDGET_BEACON) {
        ("Beacon", Icon::Torch)
    } else {
        ("Prisoners", Icon::Spear)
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

/// How the cards stand in the tray.
#[derive(Clone, Copy, Debug, PartialEq)]
struct CardRows {
    w: i32,
    h: i32,
    cols: usize,
    shown: usize,
    /// Two rows of small cards: portrait and bars alone.
    small: bool,
}

/// `n` cards in at most `width` by `height`: one row of full cards while
/// they fit, else two rows of small ones, the rest left to a "+N".
fn card_rows(width: i32, height: i32, n: usize) -> Option<CardRows> {
    let count = n as i32;
    if n == 0 || width < SMALL_CARD_W {
        return None;
    }
    if count * (CARD_MIN_W + CARD_GAP) - CARD_GAP <= width {
        let w = ((width + CARD_GAP) / count - CARD_GAP).min(64);
        return Some(CardRows {
            w,
            h: height.min(CARD_MAX_W * 3 / 2),
            cols: n,
            shown: n,
            small: false,
        });
    }
    let half = (count + 1) / 2;
    let w = ((width + CARD_GAP) / half - CARD_GAP).clamp(SMALL_CARD_W, CARD_MIN_W);
    let cols = half.min((width + CARD_GAP) / (w + CARD_GAP)).max(1) as usize;
    Some(CardRows {
        w,
        h: (height - CARD_GAP) / 2,
        cols,
        shown: n.min(cols * 2),
        small: true,
    })
}

/// What the tray holds of the selection and the cards, and how wide that is.
struct TrayPlan {
    width: i32,
    selection: i32,
    chips: bool,
    cards: Option<CardRows>,
}

fn tray_plan(room: i32, height: i32, data: &HudData, shapes: bool) -> TrayPlan {
    let show_cards = !data.cards.is_empty() && (data.selection.is_none() || data.cards.len() > 1);
    let height = height - if shapes { SHAPE_CHIP_H + 4 } else { 0 } - 18;
    let mut plan = TrayPlan {
        width: 0,
        selection: 0,
        chips: false,
        cards: None,
    };
    if let Some(sel) = &data.selection {
        let many = data.cards.len() > 8;
        plan.selection = match show_cards {
            true if many => 250.min(room * 45 / 100),
            true => 300.min(room * 45 / 100),
            false => SELECTION_W.min(room),
        };
        plan.width = plan.selection;
        if !show_cards && sel.stats.is_some() && plan.selection + 8 + CHIPS_W <= room {
            plan.chips = true;
            // As wide as the lines under the chips need, while there is room.
            let beside = kit_width(sel).clamp(CHIPS_W, room - plan.selection - 8);
            plan.width += 8 + beside;
        }
    }
    if show_cards {
        let gap = if data.selection.is_some() { 10 } else { 0 };
        plan.cards = card_rows(room - plan.selection - gap, height, data.cards.len());
        if let Some(c) = plan.cards {
            let more = format!("  +{}", data.cards.len() - c.shown);
            let title = text_width(data.tray_title, 1) + text_width(&more, 1);
            let cards = c.cols as i32 * (c.w + CARD_GAP) - CARD_GAP;
            plan.width += gap + cards.max(title);
        }
    }
    plan
}

/// How wide the ability names and the research line want to be.
fn kit_width(s: &Selection) -> i32 {
    let names: i32 = (s.abilities.iter())
        .map(|&(name, _)| text_width(name, 1) + text_width(",", 1) + 8)
        .sum();
    names.max(text_width(s.research, 1))
}

/// How wide the army shape chips are with their label.
fn shape_chips_width(chips: &[ShapeChip]) -> i32 {
    let each: i32 = chips.iter().map(|c| text_width(c.label, 1) + 16).sum();
    text_width(SHAPE_LABEL, 1) + 10 + each
}

/// A card of the two-row tray: the portrait over its two bars.
fn draw_small_card(draw: &mut DrawList, r: Rect, c: &Card, hot: bool) {
    let back = if hot { theme::CLOTH_HOT } else { raised() };
    if c.selected {
        draw.shade(r, 7, [255, 176, 84, 120]);
    }
    draw.boxed(r, back, 1);
    if c.selected {
        draw.outline(r, 3, 4, theme::WELD);
    }
    let inner = r.inset(3);
    let portrait = Rect::new(inner.x, inner.y, inner.w, inner.h - 11);
    draw_portrait(draw, portrait, c.color, &c.name, 1);
    if c.engaged {
        draw.border(portrait.inset(2), 2, theme::MADDER);
    }
    if c.state != CardState::Steady {
        let tab = Rect::new(portrait.right() - 11, portrait.y + 1, 10, 14);
        draw.rect(tab, c.state.bar());
        draw.border(tab, 1, theme::EDGE);
        draw.text_centered(tab, 1, theme::EDGE, "!");
    }
    let health = health_frac(c.hp);
    let bar = Rect::new(inner.x, portrait.bottom() + 1, inner.w, 5);
    ink_meter(draw, bar, health, health_color(health));
    break_mark(draw, bar, c.break_at);
    if !c.never_routs {
        let bar = Rect::new(inner.x, bar.bottom(), inner.w, 5);
        ink_meter(draw, bar, f32::from(c.morale) / 100.0, c.state.bar());
    }
}

/// Height of the army shape chips' row.
const SHAPE_CHIP_H: i32 = 20;
const SHAPE_LABEL: &str = "Army shape";
/// Under every army shape's tooltip: what ordering regiments together
/// does (docs/42).
const SHAPE_NOTE: &str = "Regiments ordered together march as one body: they form up on the way, \
     take narrow ground in turn and arrive together.";

/// Where the army shape chips sit along `strip`, and where the "Army shape"
/// label goes, if there is room for it. Tries the roomy way first, then
/// drops the label, then squeezes the chips; chips that still do not fit
/// are left off the end.
fn shape_chip_rects(strip: Rect, chips: &[ShapeChip]) -> (Option<i32>, Vec<Rect>) {
    const GAP: i32 = 4;
    let mut out = (None, Vec::new());
    for (label, pad) in [(true, 6), (false, 6), (false, 3)] {
        let mut x = strip.x;
        let label_x = label.then_some(x);
        if label {
            x += text_width(SHAPE_LABEL, 1) + 10;
        }
        let mut rects = Vec::with_capacity(chips.len());
        for chip in chips {
            let w = text_width(chip.label, 1) + 2 * pad;
            if x + w > strip.right() {
                break;
            }
            rects.push(Rect::new(x, strip.y, w, strip.h));
            x += w + GAP;
        }
        let all = rects.len() == chips.len();
        if all || pad == 3 {
            out = (label_x, rects);
        }
        if all {
            break;
        }
    }
    out
}

/// A veteran's `rank` (0 to 3) as chevrons, point up, centred on `cx` and
/// stacked upward from `bottom`: each 12 pixels wide and 5 tall, 5 apart.
pub fn draw_chevrons(draw: &mut DrawList, cx: i32, bottom: i32, rank: u8, color: Color) {
    for n in 0..i32::from(rank.min(3)) {
        let y = bottom - 5 * (n + 1);
        for step in 0..6 {
            // Each arm: a 2 by 2 pixel step down and out from the point.
            draw.rect(Rect::new(cx - 1 - step, y + step * 4 / 6, 2, 2), color);
            draw.rect(Rect::new(cx - 1 + step, y + step * 4 / 6, 2, 2), color);
        }
    }
}

/// A pennant: `fill` cloth with a swallowtail point, outlined in ink.
fn banner(draw: &mut DrawList, r: Rect, fill: Color) {
    let shape = |draw: &mut DrawList, r: Rect, color: Color| {
        let tail = (r.w * 2 / 3).min(r.h / 2);
        draw.rect(Rect::new(r.x, r.y, r.w, r.h - tail), color);
        for t in 0..tail {
            let half = r.w * (tail - t) / (2 * tail);
            let cx = r.x + r.w / 2;
            draw.rect(
                Rect::new(cx - half, r.y + r.h - tail + t, half * 2, 1),
                color,
            );
        }
    };
    shape(draw, r, theme::EDGE);
    shape(draw, r.inset(1), theme::BRONZE);
    shape(draw, r.inset(3), fill);
    draw.fade(r.inset(3), Fade::Left, [0, 0, 0, 90]);
}

/// The selection panel: a banner in the side's colour with the unit's
/// picture, its name and numbers, and bars for health and morale.
fn draw_selection(draw: &mut DrawList, r: Rect, s: &Selection) {
    let banner_rect = Rect::new(r.x, r.y, 50, r.h.min(124));
    banner(draw, banner_rect, rgb(s.color));
    let ink = ink_on(s.color);
    // The banner carries their portrait over their troops' mark, or the mark
    // alone for a mixed selection.
    let (mark, chevrons) = if let Some(cell) = s.picture {
        let side = banner_rect.w - 4;
        let at = Rect::new(banner_rect.x + 2, banner_rect.y + 6, side, side);
        portraits::framed(draw, at, cell, s.color);
        (Rect::new(banner_rect.x + 11, at.bottom() + 6, 28, 22), 92)
    } else {
        (Rect::new(banner_rect.x + 7, banner_rect.y + 10, 36, 36), 61)
    };
    icons::icon(draw, mark, s.icon, ink);
    draw_chevrons(
        draw,
        banner_rect.x + 25,
        banner_rect.y + chevrons,
        s.rank,
        ink,
    );
    let x = banner_rect.right() + 12;
    let w = (r.right() - x).max(0);
    if w < 80 {
        return;
    }
    let mut y = r.y;
    // The name big when it fits, otherwise at normal size.
    if text_width(s.name, 2) <= w {
        draw.text_bold(x, y, 2, theme::LINEN, s.name);
        y += 34;
    } else {
        draw.text_bold(x, y + 8, 1, theme::INK, &fit(s.name, 1, w));
        y += 34;
    }
    let count = if s.regiments > 1 {
        format!("{} regiments, {} soldiers", s.regiments, s.models)
    } else if s.rank > 0 {
        // The rank first, so a narrow panel cuts the count instead.
        format!(
            "Veteran rank {}, {}",
            s.rank,
            strength_text(s.models, s.max_models, s.hp)
        )
    } else {
        strength_text(s.models, s.max_models, s.hp)
    };
    draw.text(x, y - 4, 1, muted_ink(), &fit(&count, 1, w));
    y += 20;

    // Room for the longest word a bar is labelled with, and for "100%".
    let label_w = text_width("Wavering", 1) + 14;
    let pct_w = text_width("100%", 1) + 10;
    let bar_x = x + label_w;
    let bar_w = (w - label_w - pct_w).max(20);
    let health = health_frac(s.hp);
    let bars = [
        ("Health", health, health_color(health), s.break_at),
        (
            s.state.label(),
            f32::from(s.morale) / 100.0,
            s.state.bar(),
            0,
        ),
    ];
    let shown = if s.never_routs { 1 } else { 2 };
    for &(label, frac, color, mark) in &bars[..shown] {
        draw.text_bold(x, y - 3, 1, theme::INK, label);
        let bar = Rect::new(bar_x, y, bar_w, 12);
        ink_meter(draw, bar, frac, color);
        break_mark(draw, bar, mark);
        let pct = format!("{}%", (frac * 100.0).round() as i32);
        draw.text(bar_x + bar_w + 8, y - 3, 1, muted_ink(), &pct);
        y += 22;
    }
    if s.never_routs {
        draw.text(x, y - 3, 1, muted_ink(), "Never routs");
        y += 16;
    }
    // What they are doing, what holds them up, and the rest a line each
    // while the tray has room, what matters most first.
    let mut line = |color: Color, bold: bool, icon: Option<Icon>, text: &str| {
        if y + 14 > r.bottom() {
            return;
        }
        let mut x = x;
        if let Some(icon) = icon {
            icons::icon(draw, Rect::new(x, y - 1, 14, 14), icon, color);
            x += 18;
        }
        let text = fit(text, 1, r.right() - x);
        if bold {
            draw.text_bold(x, y, 1, color, &text);
        } else {
            draw.text(x, y, 1, color, &text);
        }
        y += 16;
    };
    if let Some((icon, text)) = s.orders.shown(s.queued) {
        let ink = if s.state == CardState::Routing {
            theme::BAD_INK
        } else {
            theme::INK
        };
        line(ink, true, Some(icon), &text);
    }
    if s.state != CardState::Steady
        && let Some(why) = orders::why_text(s.why)
    {
        line(s.state.ink(), false, None, &why);
    }
    for note in s.notes {
        line(theme::WOAD_INK, true, None, note);
    }
    if s.general {
        let text = "Your general rides here: guard him";
        line(theme::MADDER_INK, true, None, text);
    }
    if let Some(m) = s.mercenary {
        let (cost, warning) = mercenary_lines(m);
        if let Some(warning) = warning {
            line(theme::MADDER_INK, true, None, warning);
        }
        line(theme::INK, false, None, &cost);
    }
    if !s.abilities.is_empty() {
        let names: Vec<&str> = s.abilities.iter().map(|a| a.0).collect();
        line(theme::WOAD_INK, true, None, &names.join(", "));
    }
    if !s.research.is_empty() {
        line(theme::INK, false, None, s.research);
    }
    if !s.formation.is_empty() {
        let text = format!("Formation: {}", s.formation);
        line(muted_ink(), false, None, &text);
    }
    // What the ground does to them, under it.
    if !s.ground.is_empty() {
        line(muted_ink(), false, None, s.ground);
    }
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

fn draw_card(draw: &mut DrawList, r: Rect, c: &Card, hot: bool) {
    let back = if hot { theme::CLOTH_HOT } else { raised() };
    if c.selected {
        draw.shade(r, 7, [255, 176, 84, 120]);
    }
    draw.boxed(r, back, 1);
    if c.selected {
        draw.outline(r, 3, 4, theme::WELD);
    }
    let inner = r.inset(5);

    // The portrait, and under it the name, two bars and the count.
    let under = 1 + 16 + 8 + 7 + 14;
    let side = inner.w.min(inner.h - under).max(0);
    let portrait = Rect::new(inner.x, inner.y, inner.w, side);
    draw_portrait(draw, portrait, c.color, &c.name, 2);
    // A madder ring while it fights, a linen line inside the frame so that
    // it shows against a red side's too.
    if c.engaged {
        draw.border(portrait.inset(3), 1, theme::LINEN);
        draw.border(portrait.inset(4), 2, theme::MADDER);
    }
    // What it is doing, in the portrait's top left corner; a shaken one
    // gets an "!" in the opposite corner.
    orders::draw_tab(
        draw,
        Rect::new(portrait.x + 2, portrait.y + 2, 14, 14),
        c.order,
    );
    if c.state == CardState::Wavering {
        let tab = Rect::new(portrait.right() - 14, portrait.y + 2, 12, 14);
        draw.rect(tab, theme::WELD);
        draw.border(tab, 1, theme::EDGE);
        draw.text_centered(tab, 1, theme::EDGE, "!");
    }
    let mut y = portrait.bottom() + 1;
    draw.text(inner.x, y, 1, theme::INK, &fit(&c.name, 1, inner.w));
    y += 16;

    // Health, then morale, then how many there are.
    let health = health_frac(c.hp);
    let bar = Rect::new(inner.x, y, inner.w, 7);
    ink_meter(draw, bar, health, health_color(health));
    break_mark(draw, bar, c.break_at);
    y += 8;
    if !c.never_routs {
        let bar = Rect::new(inner.x, y, inner.w, 7);
        ink_meter(draw, bar, f32::from(c.morale) / 100.0, c.state.bar());
    }
    y += 7;
    if c.state == CardState::Routing {
        let label = Rect::new(portrait.x, portrait.bottom() - 18, portrait.w, 16);
        draw.rect(label, theme::EDGE);
        draw.text_centered(label, 1, theme::LINEN, "ROUT");
    }
    // A veteran's chevrons, in the portrait's bottom right corner (over
    // the ROUT label, if it is running).
    if c.rank > 0 {
        let bottom = if c.state == CardState::Routing {
            portrait.bottom() - 19
        } else {
            portrait.bottom() - 6
        };
        let ink = if portraits::cell(&c.name).is_some() {
            // A dark patch, so the chevrons read over the picture.
            let tall = 5 * i32::from(c.rank.min(3)) + 5;
            let patch = Rect::new(portrait.right() - 20, bottom - tall + 2, 17, tall);
            draw.rect(patch, theme::EDGE);
            theme::LINEN
        } else {
            ink_on(c.color)
        };
        draw_chevrons(draw, portrait.right() - 10, bottom, c.rank, ink);
    }
    let count = c.models.to_string();
    draw.text(
        inner.right() - text_width(&count, 1),
        y,
        1,
        muted_ink(),
        &count,
    );
}

/// Ink that reads on colour `c`: dark on a light one, pale on a dark one.
pub(crate) fn ink_on(c: [u8; 3]) -> Color {
    if luma(c) > 140 {
        theme::EDGE
    } else {
        theme::LINEN
    }
}

pub(crate) fn luma(c: [u8; 3]) -> u32 {
    (u32::from(c[0]) * 3 + u32::from(c[1]) * 6 + u32::from(c[2])) / 10
}

/// The picture of `name` in `r`, framed in its side's colour. A name with
/// no picture gets a team-coloured square with its first letter on it, in an
/// ink frame, the letter dark on a light colour.
pub(crate) fn draw_portrait(draw: &mut DrawList, r: Rect, color: [u8; 3], name: &str, scale: i32) {
    if let Some(cell) = portraits::cell(name) {
        portraits::framed(draw, r, cell, color);
        return;
    }
    draw.rect(r, rgb(color));
    if let Some(initial) = name.trim_start_matches("The ").chars().next() {
        let ink = ink_on(color);
        draw.text_centered(r, scale, ink, &initial.to_string());
    }
    draw.border(r, 2, theme::EDGE);
}

/// Green for a healthy meter, red once `frac` drops under about
/// a third.
pub(crate) fn health_color(frac: f32) -> Color {
    if frac < 0.35 {
        [206, 62, 40, 255]
    } else {
        [112, 160, 62, 255]
    }
}

/// The box in a map's corner that opens or closes the large one.
pub fn map_button(r: Rect) -> Rect {
    Rect::new(r.right() - 20, r.y + 2, 18, 18)
}

/// A ring round `at` on a map filling `r`, `beat` of the way through growing
/// and fading.
pub(crate) fn map_ring(draw: &mut DrawList, r: Rect, at: (i32, i32), beat: f32, color: Color) {
    let inner = r.inset(2);
    let radius = 3.0 + 11.0 * beat.clamp(0.0, 1.0);
    let alpha = (f32::from(color[3]) * (1.0 - 0.75 * beat)) as u8;
    let color = [color[0], color[1], color[2], alpha];
    for k in 0..16 {
        let a = k as f32 / 16.0 * std::f32::consts::TAU;
        let x = at.0 + (radius * a.cos()).round() as i32;
        let y = at.1 + (radius * a.sin()).round() as i32;
        if inner.contains(x, y) && inner.contains(x + 1, y + 1) {
            draw.rect(Rect::new(x, y, 2, 2), color);
        }
    }
}

/// A line 2 pixels thick from `a` to `b`, kept inside `clip`: a square
/// every other pixel, those side by side drawn as one.
fn line(draw: &mut DrawList, clip: Rect, a: (i32, i32), b: (i32, i32), color: Color) {
    let clip = clip.inset(2);
    let span = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
    let mut run: Option<Rect> = None;
    for s in (0..=span).step_by(2) {
        let x = a.0 + (b.0 - a.0) * s / span;
        let y = a.1 + (b.1 - a.1) * s / span;
        if !(clip.contains(x, y) && clip.contains(x + 1, y + 1)) {
            continue;
        }
        let next = Rect::new(x, y, 2, 2);
        run = Some(match run {
            Some(r) if r.y == y && r.h == 2 && (r.right() >= x && r.x <= x + 2) => {
                Rect::new(r.x.min(x), y, r.right().max(x + 2) - r.x.min(x), 2)
            }
            Some(r) if r.x == x && r.w == 2 && (r.bottom() >= y && r.y <= y + 2) => {
                Rect::new(x, r.y.min(y), 2, r.bottom().max(y + 2) - r.y.min(y))
            }
            Some(r) => {
                draw.rect(r, color);
                next
            }
            None => next,
        });
    }
    if let Some(r) = run {
        draw.rect(r, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alerts::{Alert, AlertKind};
    use crate::conquest::{QUEUE_SLOT_MAX_W, QueueItem, STRUCT_CARD_W, TipLine};
    use crate::draw::{LIVE_PICTURE, SOLID};

    const SCREEN: (i32, i32) = (1280, 760);

    fn terrain() -> MapPicture {
        MapPicture::plain([40, 90, 40, 255])
    }

    fn card(id: u32) -> Card {
        Card {
            id,
            name: "Spearmen".into(),
            color: [200, 60, 50],
            models: 40,
            max_models: 60,
            hp: (400, 600),
            morale: 80,
            never_routs: false,
            ..Card::default()
        }
    }

    /// The Conquest extras a test may add to a frame.
    #[derive(Default)]
    struct Extras<'a> {
        top: Option<TopBar>,
        structure: Option<StructurePanel<'a>>,
        large: Option<i32>,
        armed: bool,
        view: &'a [[f32; 2]],
        rings: &'a [MapRing],
        hero: Option<HeroPanel<'a>>,
        powers: &'a [PowerButton<'a>],
        picker: Option<PlacePicker<'a>>,
        tips: Option<TipsCard<'a>>,
        handover: Option<HandOverButton<'a>>,
        ransom: Option<HandOverButton<'a>>,
        recruit: Option<HandOverButton<'a>>,
        execute: Option<HandOverButton<'a>>,
        dismiss: Option<HandOverButton<'a>>,
        beacon: Option<HandOverButton<'a>>,
        selection: Option<Selection<'a>>,
        kit: KitData<'a>,
        alerts: &'a [Alert],
        groups: GroupBar<'a>,
        grid: Option<[GridSlot<'a>; GRID_SLOTS]>,
        help: Option<HelpScroll<'a>>,
        status: Option<StatusStrip<'a>>,
    }

    fn run(hud: &mut Hud, input: HudInput, cards: &[Card]) -> (Vec<HudEvent>, DrawList) {
        run_with(hud, input, cards, Extras::default())
    }

    fn run_with(
        hud: &mut Hud,
        input: HudInput,
        cards: &[Card],
        extras: Extras,
    ) -> (Vec<HudEvent>, DrawList) {
        run_on(SCREEN, hud, input, cards, extras)
    }

    fn run_on(
        screen: (i32, i32),
        hud: &mut Hud,
        input: HudInput,
        cards: &[Card],
        extras: Extras,
    ) -> (Vec<HudEvent>, DrawList) {
        let t = terrain();
        let grid = extras.grid.unwrap_or_else(|| {
            std::array::from_fn(|i| GridSlot {
                label: "Move",
                detail: "",
                state: match i {
                    0 => SlotState::Ready,
                    2 => SlotState::Blocked,
                    _ => SlotState::Off,
                },
                ..GridSlot::default()
            })
        });
        let data = HudData {
            grid: &grid,
            status: extras.status.unwrap_or_default(),
            selection: extras.selection,
            help: extras.help,
            minimap: MinimapData {
                map_tiles: 256.0,
                picture: &t,
                view: extras.view,
                rings: extras.rings,
                large: extras.large,
                armed: extras.armed,
            },
            cards,
            tray_title: "Selected",
            deployment: None,
            alerts: AlertData {
                alerts: extras.alerts,
                idle_workers: None,
                news: &[],
            },
            groups: extras.groups,
            kit: extras.kit,
            hero: extras.hero,
            top: extras.top,
            structure: extras.structure,
            powers: extras.powers,
            picker: extras.picker,
            tips: extras.tips,
            handover: extras.handover,
            ransom: extras.ransom,
            recruit: extras.recruit,
            execute: extras.execute,
            dismiss: extras.dismiss,
            beacon: extras.beacon,
        };
        let mut draw = DrawList::default();
        let mut events = Vec::new();
        hud.frame(&mut draw, screen, input, &data, &mut events);
        (events, draw)
    }

    fn vote_extras() -> Extras<'static> {
        Extras {
            kit: KitData {
                vote: Some(crate::match_kit::VoteBanner {
                    by: "Ana",
                    yes: 1,
                    needed: 2,
                    secs: 23,
                    voted: false,
                }),
                ..KitData::default()
            },
            ..Extras::default()
        }
    }

    #[test]
    fn the_surrender_vote_buttons_send_their_answers_and_keep_the_click() {
        let field = HudLayout::new(SCREEN).field;
        let (panel, yes, no) = crate::match_kit::vote_rects(field);
        for (button, answer) in [(yes, true), (no, false)] {
            let mut hud = Hud::default();
            let at = (button.x + 5, button.y + 5);
            let press = HudInput {
                mouse: at,
                left_pressed: true,
                ..HudInput::default()
            };
            run_with(&mut hud, press, &[], vote_extras());
            let release = HudInput {
                mouse: at,
                left_released: true,
                ..HudInput::default()
            };
            let (events, _) = run_with(&mut hud, release, &[], vote_extras());
            assert_eq!(events, vec![HudEvent::SurrenderVote(answer)]);
        }
        // The banner takes the mouse from the battlefield; elsewhere it is the world's.
        let mut hud = Hud::default();
        run_with(&mut hud, HudInput::default(), &[], vote_extras());
        assert!(hud.wants(SCREEN, (panel.x + 4, panel.y + 4)));
        assert!(!hud.wants(SCREEN, (panel.x + 4, panel.bottom() + 100)));
    }

    #[test]
    fn the_vote_buttons_have_tooltips_after_the_delay_and_no_empty_key_brackets() {
        let field = HudLayout::new(SCREEN).field;
        let (_, yes, _) = crate::match_kit::vote_rects(field);
        let mut hud = Hud::default();
        let at = HudInput {
            mouse: (yes.x + 5, yes.y + 5),
            ..HudInput::default()
        };
        run_with(&mut hud, at, &[], vote_extras());
        assert!(hud.tooltip_rect().is_none(), "not at once");
        let later = HudInput {
            now_ms: TOOLTIP_DELAY_MS + 10,
            ..at
        };
        let (_, d) = run_with(&mut hud, later, &[], vote_extras());
        let tip = hud.tooltip_rect().expect("shown after the delay");
        assert!(tip.right() <= SCREEN.0 && tip.bottom() <= SCREEN.1);
        // The card's title row has the name and no "[]".
        let title: String = d
            .quads
            .iter()
            .filter(|q| {
                q.glyph != crate::draw::SOLID
                    && i32::from(q.pos[1]) < tip.y + TIP_PAD + 4
                    && tip.contains(i32::from(q.pos[0]), i32::from(q.pos[1]))
            })
            .filter_map(crate::draw::Quad::ch)
            .collect();
        // (The bold name is drawn twice.)
        assert_eq!(title, "VoteyesVoteyes");
    }

    #[test]
    fn a_ping_off_screen_gets_an_edge_badge_that_reports_its_id() {
        let l = HudLayout::new(SCREEN);
        let alerts = [Alert {
            id: 1 << 20,
            kind: AlertKind::Ping,
            at: [-600.0, l.field.y as f32 + 200.0],
            fresh: true,
        }];
        let extras = || Extras {
            alerts: &alerts,
            ..Extras::default()
        };
        let (_, d) = run_with(&mut Hud::default(), HudInput::default(), &[], extras());
        let badge = d.quads.iter().find(|q| q.ch() == Some('P'));
        let badge = badge.expect("a P badge on the left edge");
        assert!(i32::from(badge.pos[0]) < 40);
        let mid = (i32::from(badge.pos[0]) + 3, i32::from(badge.pos[1]) + 3);
        let click = HudInput {
            mouse: mid,
            left_pressed: true,
            left_released: true,
            ..HudInput::default()
        };
        let (events, _) = run_with(&mut Hud::default(), click, &[], extras());
        assert_eq!(events, vec![HudEvent::Alert(1 << 20)]);
    }

    #[test]
    fn the_beacon_button_shows_only_when_a_beacon_may_be_lit_and_sends_its_event() {
        let click = |at: (i32, i32)| HudInput {
            mouse: at,
            left_pressed: true,
            left_released: true,
            ..HudInput::default()
        };
        let may = || Extras {
            beacon: Some(HandOverButton {
                label: "Light the beacon",
                tip: "Light the beacon you hold.",
                lit: true,
            }),
            ..Extras::default()
        };
        let mut hud = Hud::default();
        run_with(&mut hud, HudInput::default(), &[], may());
        let chip = hud.orders_chip.expect("behind its chip");
        let (events, _) = run_with(&mut hud, click((chip.x + 4, chip.y + 4)), &[], may());
        assert!(events.is_empty(), "the chip only opens");
        let at = (chip.right() - 20, TOP_BAR_HEIGHT + 2 + 20);
        assert!(hud.wants(SCREEN, at));
        let (events, _) = run_with(&mut hud, click(at), &[], may());
        assert_eq!(events, vec![HudEvent::LightBeacon]);
        // A click elsewhere puts the panel away, and none is left without one.
        run_with(&mut hud, click((10, 300)), &[], may());
        assert!(!hud.close_orders());
        run_with(&mut hud, HudInput::default(), &[], Extras::default());
        assert_eq!(hud.orders_chip, None);
    }

    #[test]
    fn the_hand_over_button_shows_only_with_allies_and_sends_its_event() {
        // It sits where Place would, left of the Guide button.
        let click = HudInput {
            mouse: (SCREEN.0 - 260 + 10, 12),
            left_pressed: true,
            left_released: true,
            ..HudInput::default()
        };
        let with_ally = Extras {
            handover: Some(HandOverButton {
                label: "Hand over",
                tip: "Give your army to an ally.",
                lit: false,
            }),
            ..Extras::default()
        };
        let (events, _) = run_with(&mut Hud::default(), click, &[], with_ally);
        assert_eq!(events, vec![HudEvent::HandOver]);
        let (events, _) = run_with(&mut Hud::default(), click, &[], Extras::default());
        assert!(events.is_empty());
    }

    #[test]
    fn the_place_button_shows_only_in_the_sandbox_and_opens_the_panel() {
        let place = (SCREEN.0 - 260 + 10, 12);
        let click = HudInput {
            mouse: place,
            left_pressed: true,
            left_released: true,
            ..HudInput::default()
        };
        let sandbox = Extras {
            picker: Some(PlacePicker::default()),
            ..Extras::default()
        };
        let (events, _) = run_with(&mut Hud::default(), click, &[], sandbox);
        assert_eq!(events, vec![HudEvent::TogglePlacer]);
        let (events, _) = run(&mut Hud::default(), click, &[]);
        assert!(events.is_empty(), "no picker, no button");
    }

    #[test]
    fn an_open_place_panel_keeps_the_mouse_and_a_row_click_reaches_the_game() {
        use crate::placer::{PlaceRow, panel_rect};
        let rows = [PlaceRow {
            name: "Yari Ashigaru",
            ..PlaceRow::default()
        }; 2];
        let picker = PlacePicker {
            open: true,
            rows: &rows,
            ..PlacePicker::default()
        };
        let field = HudLayout::new(SCREEN).field;
        let panel = panel_rect(field, &picker).unwrap();
        let mut hud = Hud::default();
        let extras = || Extras {
            picker: Some(picker),
            ..Extras::default()
        };
        let at = |x, y| HudInput {
            mouse: (x, y),
            ..HudInput::default()
        };
        run_with(&mut hud, at(panel.x + 20, panel.y + 20), &[], extras());
        assert!(hud.wants(SCREEN, (panel.x + 20, panel.y + 20)));
        let row = (panel.x + 60, panel.y + 14 + 26 + 34 + 20);
        let click = HudInput {
            mouse: row,
            left_pressed: true,
            left_released: true,
            ..HudInput::default()
        };
        let (events, _) = run_with(&mut Hud::default(), click, &[], extras());
        assert_eq!(events, vec![HudEvent::PlaceUnit(0)]);
    }

    #[test]
    fn the_ready_button_ends_your_deployment() {
        let l = HudLayout::new(SCREEN);
        let button = (l.grid.x + l.grid.w / 2, l.grid.bottom() - 20);
        let t = terrain();
        let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot::default());
        let frame = |ready, input| {
            let data = HudData {
                grid: &grid,
                status: StatusStrip::default(),
                selection: None,
                help: None,
                minimap: MinimapData {
                    map_tiles: 256.0,
                    picture: &t,
                    view: &[],
                    rings: &[],
                    large: None,
                    armed: false,
                },
                cards: &[],
                tray_title: "",
                deployment: Some(DeployStatus {
                    seconds_left: 87,
                    ready,
                }),
                alerts: AlertData::default(),
                groups: GroupBar::default(),
                kit: KitData::default(),
                hero: None,
                top: None,
                structure: None,
                powers: &[],
                picker: None,
                tips: None,
                handover: None,
                ransom: None,
                recruit: None,
                execute: None,
                dismiss: None,
                beacon: None,
            };
            let (mut draw, mut events) = (DrawList::default(), Vec::new());
            Hud::default().frame(&mut draw, SCREEN, input, &data, &mut events);
            events
        };
        let click = HudInput {
            mouse: button,
            left_pressed: true,
            left_released: true,
            ..HudInput::default()
        };
        assert_eq!(frame(false, click), vec![HudEvent::Ready]);
        assert!(frame(true, click).is_empty(), "already ready");
        assert!(Hud::default().wants(SCREEN, button));
    }

    #[test]
    fn hud_buttons_fire_on_release_over_the_same_button() {
        let l = HudLayout::new(SCREEN);
        let ready = (l.grid.x + l.grid.w / 2, l.grid.bottom() - 20);
        let t = terrain();
        let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot::default());
        let mut hud = Hud::default();
        let mut frame = |input| {
            let data = HudData {
                grid: &grid,
                status: StatusStrip::default(),
                selection: None,
                help: None,
                minimap: MinimapData {
                    map_tiles: 256.0,
                    picture: &t,
                    view: &[],
                    rings: &[],
                    large: None,
                    armed: false,
                },
                cards: &[],
                tray_title: "",
                deployment: Some(DeployStatus {
                    seconds_left: 87,
                    ready: false,
                }),
                alerts: AlertData::default(),
                groups: GroupBar::default(),
                kit: KitData::default(),
                hero: None,
                top: None,
                structure: None,
                powers: &[],
                picker: None,
                tips: None,
                handover: None,
                ransom: None,
                recruit: None,
                execute: None,
                dismiss: None,
                beacon: None,
            };
            let (mut draw, mut events) = (DrawList::default(), Vec::new());
            hud.frame(&mut draw, SCREEN, input, &data, &mut events);
            events
        };
        let at = |mouse, left_pressed, left_released| HudInput {
            mouse,
            left_pressed,
            left_released,
            ..HudInput::default()
        };
        assert!(frame(at(ready, true, false)).is_empty(), "not on press");
        assert!(frame(at(ready, false, false)).is_empty(), "nor while held");
        assert_eq!(frame(at(ready, false, true)), vec![HudEvent::Ready]);
        // Pressed on Ready, released elsewhere: no click, and the next
        // release over Ready is not one either.
        frame(at(ready, true, false));
        assert!(frame(at((5, 5), false, true)).is_empty());
        assert!(frame(at(ready, false, true)).is_empty());
        // Pressed elsewhere, released over Ready.
        frame(at((5, 5), true, false));
        assert!(frame(at(ready, false, true)).is_empty());
    }

    #[test]
    fn a_grid_button_fires_on_release_not_press() {
        let mut hud = Hud::default();
        let l = HudLayout::new(SCREEN);
        let spot = (l.grid.x + 6, l.grid.y + 6);
        let at = |left_pressed, left_released| HudInput {
            mouse: spot,
            left_pressed,
            left_released,
            ..HudInput::default()
        };
        let (ev, _) = run(&mut hud, at(true, false), &[]);
        assert!(ev.is_empty());
        let (ev, _) = run(&mut hud, at(false, true), &[]);
        assert_eq!(ev, vec![HudEvent::Command(0)]);
    }

    #[test]
    fn the_hero_panel_takes_the_mouse_from_the_battlefield() {
        let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot::default());
        let t = terrain();
        let hero = HeroPanel {
            name: "The Daimyo",
            role: "Commander",
            color: [200, 60, 50],
            level: 1,
            hp: 10,
            max_hp: 10,
            xp: 0.0,
            abilities: Default::default(),
            items: [None; 3],
            revive_secs: None,
            view: false,
        };
        let data = HudData {
            grid: &grid,
            status: StatusStrip::default(),
            selection: None,
            help: None,
            hero: Some(hero),
            minimap: MinimapData {
                map_tiles: 256.0,
                picture: &t,
                view: &[],
                rings: &[],
                large: None,
                armed: false,
            },
            cards: &[],
            tray_title: "",
            deployment: None,
            alerts: AlertData::default(),
            groups: GroupBar::default(),
            kit: KitData::default(),
            top: None,
            structure: None,
            powers: &[],
            picker: None,
            tips: None,
            handover: None,
            ransom: None,
            recruit: None,
            execute: None,
            dismiss: None,
            beacon: None,
        };
        let l = HudLayout::new(SCREEN);
        let over_panel = (30, l.bar.y - 40);
        let mut hud = Hud::default();
        assert!(!hud.wants(SCREEN, over_panel), "no panel drawn yet");
        let (mut draw, mut events) = (DrawList::default(), Vec::new());
        hud.frame(&mut draw, SCREEN, HudInput::default(), &data, &mut events);
        assert!(hud.wants(SCREEN, over_panel));
        assert!(
            !hud.wants(SCREEN, (600, l.bar.y - 40)),
            "the field beside it"
        );
    }

    #[test]
    fn layout_pieces_do_not_overlap_and_stay_on_screen() {
        for screen in [(1280, 760), (1920, 1080), (1024, 600)] {
            let l = HudLayout::new(screen);
            for r in [l.minimap, l.tray, l.grid] {
                assert!(r.x >= 0 && r.bottom() <= screen.1 && r.right() <= screen.0);
                // A tall window's minimap stands up out of the bar.
                assert!(l.bar.contains(r.x, r.y) || (r == l.minimap && screen.1 >= 900));
            }
            assert!(l.minimap.right() <= l.tray.x);
            assert!(l.tray.right() <= l.grid.x);
        }
    }

    #[test]
    fn minimap_click_jumps_to_that_spot() {
        let mut hud = Hud::default();
        let l = HudLayout::new(SCREEN);
        let mid = (l.minimap.x + l.minimap.w / 2, l.minimap.y + l.minimap.h / 2);
        let (ev, _) = run(
            &mut hud,
            HudInput {
                mouse: mid,
                left_pressed: true,
                ..HudInput::default()
            },
            &[],
        );
        let [x, z] = match ev[0] {
            HudEvent::Jump(p) => p,
            e => panic!("{e:?}"),
        };
        assert!((x - 128.0).abs() < 2.0 && (z - 128.0).abs() < 2.0);
        assert!(hud.wants(SCREEN, (0, 0)));
    }

    #[test]
    fn dragging_follows_the_mouse_off_the_minimap_until_release() {
        let mut hud = Hud::default();
        let l = HudLayout::new(SCREEN);
        let at = |mouse| HudInput {
            mouse,
            ..HudInput::default()
        };
        run(
            &mut hud,
            HudInput {
                left_pressed: true,
                ..at((l.minimap.x + 4, l.minimap.y + 4))
            },
            &[],
        );
        // Far above the bar: the jump is clamped to the map's edge.
        let (ev, _) = run(&mut hud, at((l.minimap.x + 4, 0)), &[]);
        assert_eq!(
            ev,
            vec![HudEvent::Jump([256.0 * 4.0 / l.minimap.w as f32, 0.0])]
        );
        let field = (0, TOP_BAR_HEIGHT + 20);
        assert!(hud.wants(SCREEN, field));
        run(
            &mut hud,
            HudInput {
                left_released: true,
                ..at(field)
            },
            &[],
        );
        assert!(!hud.wants(SCREEN, field));
    }

    #[test]
    fn right_click_on_the_minimap_orders() {
        let mut hud = Hud::default();
        let l = HudLayout::new(SCREEN);
        let (ev, _) = run(
            &mut hud,
            HudInput {
                mouse: (l.minimap.x + 1, l.minimap.y + 1),
                right_pressed: true,
                ..HudInput::default()
            },
            &[],
        );
        assert!(matches!(ev[..], [HudEvent::Order(_)]));
    }

    #[test]
    fn clicks_outside_the_bar_are_the_worlds() {
        let hud = Hud::default();
        assert!(hud.wants(SCREEN, (10, SCREEN.1 - 5)));
        assert!(!hud.wants(SCREEN, (10, 10)));
    }

    #[test]
    fn clicking_a_card_selects_and_double_click_centres() {
        let mut hud = Hud::default();
        let l = HudLayout::new(SCREEN);
        let cards = [card(7), card(9)];
        let click = |ms, shift| HudInput {
            mouse: (l.tray.x + 20, l.tray.y + 40),
            left_pressed: true,
            left_released: true,
            shift,
            now_ms: ms,
            ..HudInput::default()
        };
        let (ev, _) = run(&mut hud, click(1000, false), &cards);
        assert_eq!(ev, vec![HudEvent::Select { id: 7, add: false }]);
        let (ev, _) = run(&mut hud, click(1200, true), &cards);
        assert_eq!(ev, vec![HudEvent::Centre(7)]);
        // Too slow to be a double-click.
        let (ev, _) = run(&mut hud, click(2000, false), &cards);
        assert_eq!(ev.len(), 1);
    }

    #[test]
    fn a_crowd_of_cards_shrinks_then_shows_a_count() {
        let two = card_rows(600, 120, 2).unwrap();
        assert!(!two.small && two.shown == 2);
        let army = card_rows(520, 120, 40).unwrap();
        assert!(army.small && army.cols * 2 == army.shown && army.shown < 40);
        assert!(army.cols as i32 * (army.w + CARD_GAP) - CARD_GAP <= 520);
        assert_eq!(card_rows(10, 120, 5), None);
    }

    /// Everything drawn as text, a space where the glyphs leave a gap.
    fn words(d: &DrawList) -> String {
        let mut s = String::new();
        let mut last: Option<(u16, u16)> = None;
        for q in d.quads.iter().filter(|q| q.glyph != SOLID) {
            let Some(ch) = q.ch() else {
                continue;
            };
            if let Some((end, y)) = last
                && (q.pos[1] != y || q.pos[0] > end + 1)
            {
                s.push(' ');
            }
            s.push(ch);
            last = Some((q.pos[0] + q.size[0], q.pos[1]));
        }
        s
    }

    fn lone() -> Selection<'static> {
        Selection {
            name: "Grub Spearmen",
            regiments: 1,
            models: 40,
            max_models: 40,
            stats: Some(Stats {
                attack: 30,
                defence: 45,
                defence_more: 10,
                speed: 35,
                ..Stats::default()
            }),
            ..Selection::default()
        }
    }

    #[test]
    fn the_islands_fit_side_by_side_and_the_gaps_are_the_worlds() {
        for screen in [(1280, 720), (1920, 1080)] {
            let layout = HudLayout::new(screen);
            for (n, selected) in [(0, false), (1, true), (7, true), (40, true)] {
                let cards: Vec<Card> = (0..n).map(card).collect();
                let extras = Extras {
                    selection: selected.then(lone),
                    ..Extras::default()
                };
                let mut hud = Hud::default();
                let (_, d) = run_on(screen, &mut hud, HudInput::default(), &cards, extras);
                let islands = hud.islands().to_vec();
                assert_eq!(
                    islands.len(),
                    2 + usize::from(selected),
                    "{n} on {screen:?}"
                );
                for (i, a) in islands.iter().enumerate() {
                    for b in &islands[i + 1..] {
                        assert_eq!(a.intersect(*b), None, "{n} on {screen:?}");
                    }
                    assert!(a.x >= 0 && a.right() <= screen.0);
                }
                let foot = screen.1 - 4;
                let free = layout.grid_island.x - 4;
                if let Some(tray) = islands.get(2) {
                    assert!(tray.right() <= layout.tray.right());
                    if n <= 1 {
                        assert!(tray.right() < free, "no wider than its content");
                        assert!(!hud.wants(screen, (free, foot)), "a gap is the world's");
                    }
                    assert!(hud.wants(screen, (tray.x + 4, foot)));
                } else {
                    let middle = (screen.0 / 2, foot);
                    assert!(!hud.wants(screen, middle), "nothing selected, no tray");
                    assert!(d.quads.iter().all(|q| {
                        let x = i32::from(q.pos[0]);
                        q.is_soft()
                            || i32::from(q.pos[1]) < layout.bar.y - 40
                            || x < layout.map_island.right() + 8
                            || x >= layout.grid_island.x - 8
                    }));
                }
                if n == 40 {
                    assert!(words(&d).contains('+'), "the rest are counted");
                }
            }
        }
    }

    fn all_chips() -> Extras<'static> {
        let chip = |label| {
            Some(HandOverButton {
                label,
                tip: "",
                lit: true,
            })
        };
        Extras {
            handover: chip("With Green"),
            ransom: chip("Ransom (120 Grub)"),
            recruit: chip("Recruit 12"),
            execute: chip("Execute 12"),
            dismiss: chip("Dismiss"),
            beacon: chip("Light the beacon"),
            top: Some(TopBar {
                grub: 24_500,
                marrow: 1_250,
                supply_used: 180,
                supply_cap: 200,
                upkeep_percent: 70,
                tithe: Some(250),
                walled: true,
                ..TopBar::default()
            }),
            ..Extras::default()
        }
    }

    #[test]
    fn the_economy_fits_at_1280_whatever_the_faction_the_name_and_the_chips() {
        let base = all_chips().top.unwrap();
        let none = TopBar {
            tithe: None,
            ..base
        };
        let meters = [
            base,
            TopBar {
                honor: Some(100),
                ..none
            },
            TopBar {
                larvae: 12,
                larva_room: 24,
                ..none
            },
            TopBar {
                resonance: 100,
                chords: 12,
                ..none
            },
        ];
        for top in meters {
            for net in [None, Some(("out of sync", theme::BAD_INK))] {
                let extras = Extras {
                    top: Some(top),
                    status: Some(StatusStrip {
                        mode: "Conquest",
                        side: "Wilhelmina the Unready (Player)",
                        speed: "1.5x",
                        clock_secs: Some(35_999),
                        sky: "Fog: sight 40%, mud by the water",
                        season: "Autumn: harvest",
                        net,
                        ..StatusStrip::default()
                    }),
                    ..all_chips()
                };
                let mut hud = Hud::default();
                let (_, d) = run_on((1280, 720), &mut hud, HudInput::default(), &[], extras);
                let text = words(&d);
                // The last item there is, so all before it too.
                assert!(text.contains("70%"), "{top:?}: {text}");
            }
        }
    }

    #[test]
    fn a_group_tab_stays_under_the_mouse_when_its_click_brings_the_tray() {
        let tabs = [group_bar::GroupTab {
            key: 1,
            icon: Icon::Sword,
            picture: None,
            count: 7,
            buildings: false,
            health: 1.0,
            fighting: false,
            army: false,
            lit: false,
        }];
        for screen in [(1280, 720), (1920, 1080)] {
            let place = |selection| {
                let extras = Extras {
                    selection,
                    groups: GroupBar {
                        army_button: true,
                        tabs: &tabs,
                    },
                    ..Extras::default()
                };
                let mut hud = Hud::default();
                run_on(screen, &mut hud, HudInput::default(), &[card(0)], extras);
                (hud.islands().len(), hud.group_bar().expect("tabs"))
            };
            let mut none = Hud::default();
            let extras = Extras {
                groups: GroupBar {
                    army_button: true,
                    tabs: &tabs,
                },
                ..Extras::default()
            };
            run_on(screen, &mut none, HudInput::default(), &[], extras);
            assert_eq!(none.islands().len(), 2);
            assert_eq!((3, none.group_bar().unwrap()), place(Some(lone())));

            // A lone hero brings its panel too, which stands on the tabs.
            let extras = Extras {
                selection: Some(lone()),
                hero: Some(HeroPanel {
                    name: "The Daimyo",
                    role: "Commander",
                    color: [200, 60, 50],
                    level: 1,
                    hp: 10,
                    max_hp: 10,
                    xp: 0.0,
                    abilities: Default::default(),
                    items: [None; 3],
                    revive_secs: None,
                    view: false,
                }),
                groups: GroupBar {
                    army_button: true,
                    tabs: &tabs,
                },
                ..Extras::default()
            };
            let mut hero = Hud::default();
            run_on(screen, &mut hero, HudInput::default(), &[card(0)], extras);
            let bar = hero.group_bar().unwrap();
            assert_eq!(none.group_bar().unwrap(), bar);
            let cell = hero::item_cell(HudLayout::new(screen).hero_foot().min(bar.y), 0);
            assert!(cell.bottom() < bar.y);
            assert!(
                hero.over.iter().any(|r| r.contains(cell.x, cell.y)),
                "the panel is there"
            );
        }
    }

    #[test]
    fn the_prisoners_panel_keeps_its_clicks_from_what_is_under_it() {
        let screen = (960, 540);
        let powers = ["One", "Two", "Three", "Four"].map(|name| PowerButton {
            name,
            detail: "",
            state: SlotState::Ready,
        });
        let extras = || Extras {
            powers: &powers,
            ..all_chips()
        };
        let mut hud = Hud::default();
        run_on(screen, &mut hud, HudInput::default(), &[], extras());
        hud.orders_open = true;
        run_on(screen, &mut hud, HudInput::default(), &[], extras());
        let panel = hud.orders_panel.expect("open");
        let field = HudLayout::new(screen).field;
        let shared = (0..powers.len())
            .find_map(|i| powers::button_rect(field, i).intersect(panel))
            .expect("the panel hangs over a power");
        let mut fired = Vec::new();
        for y in shared.y..shared.bottom() {
            for (left_pressed, left_released) in [(true, false), (false, true)] {
                let input = HudInput {
                    mouse: (shared.x + shared.w / 2, y),
                    left_pressed,
                    left_released,
                    ..HudInput::default()
                };
                fired.extend(run_on(screen, &mut hud, input, &[], extras()).0);
            }
        }
        assert!(fired.contains(&HudEvent::Ransom), "{fired:?}");
        assert!(!fired.iter().any(|e| matches!(e, HudEvent::Power(_))));
        assert!(hud.orders_open);
    }

    #[test]
    fn the_hero_view_button_stands_on_the_panel_and_says_so() {
        let screen = (1280, 720);
        let hero = |view| Extras {
            hero: Some(HeroPanel {
                view,
                name: "The Daimyo",
                role: "hero",
                color: [200, 60, 50],
                level: 3,
                hp: 212,
                max_hp: 340,
                xp: 0.4,
                abilities: Default::default(),
                items: [None; 3],
                revive_secs: None,
            }),
            ..Extras::default()
        };
        let foot = HudLayout::new(screen).hero_foot();
        let r = hero::view_button(foot).expect("there is room");
        assert!(hero::panel_top(foot, true) == r.y && hero::panel_top(foot, false) > r.bottom());
        let click = |hud: &mut Hud, view| {
            let mut fired = Vec::new();
            for (left_pressed, left_released) in [(true, false), (false, true)] {
                let input = HudInput {
                    mouse: (r.x + 20, r.y + 10),
                    left_pressed,
                    left_released,
                    ..HudInput::default()
                };
                fired.extend(run_on(screen, hud, input, &[], hero(view)).0);
            }
            fired
        };
        let mut hud = Hud::default();
        assert_eq!(click(&mut hud, true), vec![HudEvent::HeroView]);
        assert!(!click(&mut Hud::default(), false).contains(&HudEvent::HeroView));
    }

    #[test]
    fn the_economy_is_whole_at_1280_with_every_chip_on() {
        let t = terrain();
        let grid = std::array::from_fn(|_| GridSlot::default());
        let extras = all_chips();
        let data = HudData {
            grid: &grid,
            status: StatusStrip {
                mode: "Conquest",
                side: "Red",
                speed: "1x",
                clock_secs: Some(3900),
                sky: "Fog: sight 40%, mud by the water",
                season: "Autumn: harvest",
                ..StatusStrip::default()
            },
            selection: None,
            help: None,
            minimap: MinimapData {
                map_tiles: 256.0,
                picture: &t,
                view: &[],
                rings: &[],
                large: None,
                armed: false,
            },
            cards: &[],
            tray_title: "",
            deployment: None,
            alerts: AlertData {
                alerts: &[],
                idle_workers: None,
                news: &[],
            },
            groups: GroupBar::default(),
            kit: KitData::default(),
            hero: None,
            top: extras.top,
            structure: None,
            powers: &[],
            picker: None,
            tips: None,
            handover: extras.handover,
            ransom: extras.ransom,
            recruit: extras.recruit,
            execute: extras.execute,
            dismiss: extras.dismiss,
            beacon: extras.beacon,
        };
        let mut hud = Hud::default();
        let mut d = DrawList::default();
        hud.frame(
            &mut d,
            (1280, 720),
            HudInput::default(),
            &data,
            &mut Vec::new(),
        );
        let text = words(&d);
        for want in ["24,500", "1,250", "180/200", "250/250", "Walled", "70%"] {
            assert!(text.contains(want), "{want} is missing from {text}");
        }
        // The prisoners' buttons come with their chip.
        assert!(!text.contains("Execute"));
        let chip = hud.orders_chip.expect("one chip");
        let at = (chip.x + 4, chip.y + 4);
        let mut events = Vec::new();
        for (left_pressed, left_released) in [(true, false), (false, true), (false, false)] {
            let input = HudInput {
                mouse: at,
                left_pressed,
                left_released,
                ..HudInput::default()
            };
            d.clear();
            hud.frame(&mut d, (1280, 720), input, &data, &mut events);
        }
        for want in ["Execute 12", "Recruit 12", "Ransom", "Light the beacon"] {
            assert!(words(&d).contains(want), "{want}");
        }
        assert!(hud.close_orders());
    }

    /// The Scroll, a full tray and grid, and a tooltip. The plates over
    /// regiments take what these leave of the list.
    #[test]
    fn a_full_hud_with_the_scroll_open_leaves_room_for_plates() {
        let mut hud = Hud::default();
        let cards: Vec<Card> = (0..40).map(card).collect();
        let mut notes = vec!["A line of what the computer players are up to now".to_string(); 12];
        notes.push("Placing Yari Ashigaru for Red, 28 soldiers".into());
        let mut quads = 0;
        for now_ms in [0, 5000] {
            let extras = Extras {
                help: Some(HelpScroll {
                    notes: &notes,
                    sandbox_tools: true,
                }),
                grid: Some(std::array::from_fn(|_| GridSlot {
                    label: "The Weeping Colossus",
                    price: "300/100",
                    state: SlotState::Blocked,
                    icon: Icon::Sword,
                    tip: "A long line about what this one does, and when it is worth it.",
                    lock: Some(2),
                    ..GridSlot::default()
                })),
                ..Extras::default()
            };
            let input = HudInput {
                mouse: {
                    let r = HudLayout::new((1920, 1080)).grid;
                    (r.x + 10, r.y + 10)
                },
                now_ms,
                ..HudInput::default()
            };
            quads = run_on((1920, 1080), &mut hud, input, &cards, extras)
                .1
                .quads
                .len();
        }
        assert!(quads < crate::draw::MAX_QUADS - 3500, "{quads}");
    }

    #[test]
    fn a_full_hud_with_the_large_map_stays_far_under_the_quad_cap() {
        let mut hud = Hud::default();
        let cards: Vec<Card> = (0..40).map(card).collect();
        let rings: Vec<MapRing> = (0..24)
            .map(|i| MapRing {
                at: [(i * 9) as f32, 100.0],
                color: theme::MADDER,
                beat: 0.3,
            })
            .collect();
        let extras = Extras {
            large: Some(0),
            rings: &rings,
            view: &[[10.0, 10.0], [240.0, 20.0], [250.0, 230.0], [5.0, 240.0]],
            ..Extras::default()
        };
        let (_, draw) = run_on((1920, 1080), &mut hud, HudInput::default(), &cards, extras);
        assert_eq!(draw.dropped, 0);
        assert!(
            draw.quads.len() < crate::draw::MAX_QUADS / 2,
            "{}",
            draw.quads.len()
        );
        assert_eq!(
            draw.quads
                .iter()
                .filter(|q| q.glyph == LIVE_PICTURE)
                .count(),
            2
        );
    }

    #[test]
    fn a_tall_window_has_a_larger_minimap_and_the_field_keeps_its_clicks() {
        assert_eq!(HudLayout::new((1280, 720)).minimap.w, BAR_HEIGHT - 16);
        let l = HudLayout::new((1920, 1080));
        assert_eq!((l.minimap.w, l.minimap.bottom()), (200, 1080 - 8));
        assert!(l.tray.x >= l.minimap.right() && l.minimap.y < l.bar.y);
        let big = l.big_map((1920, 1080), 0);
        assert_eq!(big.w, 648);
        assert_eq!(l.field.intersect(big), Some(big));
        // Clear of the power buttons, and inside the field without room.
        let small = HudLayout::new((1280, 720));
        let under = small.big_map((1280, 720), powers::ROW_BOTTOM);
        assert!(
            under.y - 5 >= small.field.y + powers::ROW_BOTTOM,
            "{under:?}"
        );
        assert_eq!(small.field.intersect(under), Some(under));
        let least = HudLayout::new((853, 480));
        let under = least.big_map((853, 480), powers::ROW_BOTTOM);
        assert_eq!(least.field.intersect(under), Some(under));
        assert!(under.y - 5 >= least.field.y + powers::ROW_BOTTOM);
        // Without room for a map of three quarters it covers what is there.
        assert_eq!(least.big_map((853, 480), 100), least.big_map((853, 480), 0));
        let mut hud = Hud::default();
        run_on(
            (1920, 1080),
            &mut hud,
            HudInput::default(),
            &[],
            Extras::default(),
        );
        assert!(hud.wants((1920, 1080), (20, l.minimap.y + 4)));
        assert!(!hud.wants((1920, 1080), (big.x + 4, big.y + 4)));
    }

    /// One frame of clicks at `mouse` with the large map open or not.
    fn map_click(
        mouse: (i32, i32),
        right: bool,
        edit: fn(&mut HudInput),
        extras: Extras,
    ) -> Vec<HudEvent> {
        let mut input = HudInput {
            mouse,
            left_pressed: !right,
            right_pressed: right,
            ..HudInput::default()
        };
        edit(&mut input);
        run_with(&mut Hud::default(), input, &[], extras).0
    }

    #[test]
    fn clicks_on_a_map_move_aim_order_and_ping() {
        let l = HudLayout::new(SCREEN);
        for large in [false, true] {
            let r = if large {
                l.big_map(SCREEN, 0)
            } else {
                l.minimap
            };
            let mid = (r.x + r.w / 2, r.y + r.h / 2);
            let with = |armed| Extras {
                large: large.then_some(0),
                armed,
                ..Extras::default()
            };
            let near = |p: [f32; 2]| (p[0] - 128.0).abs() < 3.0 && (p[1] - 128.0).abs() < 3.0;
            let ev = map_click(mid, false, |_| {}, with(false));
            assert!(matches!(ev[..], [HudEvent::Jump(p)] if near(p)), "{ev:?}");
            let ev = map_click(mid, false, |_| {}, with(true));
            assert!(matches!(ev[..], [HudEvent::MapAim(p)] if near(p)), "{ev:?}");
            let ev = map_click(mid, false, |i| i.alt = true, with(true));
            assert!(
                matches!(ev[..], [HudEvent::MapPing(p)] if near(p)),
                "{ev:?}"
            );
            // Right click orders (the game reads Shift and what is selected,
            // so a building's rally goes the same way), armed or not.
            for armed in [false, true] {
                let ev = map_click(mid, true, |i| i.shift = true, with(armed));
                assert!(matches!(ev[..], [HudEvent::Order(p)] if near(p)), "{ev:?}");
            }
        }
    }

    #[test]
    fn a_click_on_the_large_map_reaches_nothing_under_it() {
        let lines = [TipLine {
            icon: Icon::Hammer,
            text: "One thing to do after another, at some length, to fill the card up.",
        }; 5];
        let click = |x: i32, y: i32, large: bool| {
            let tips = TipsCard {
                title: "Ember",
                lines: &lines,
                closable: true,
            };
            let extras = Extras {
                large: large.then_some(0),
                tips: Some(tips),
                ..Extras::default()
            };
            map_click((x, y), false, |i| i.left_released = true, extras)
        };
        let big = HudLayout::new(SCREEN).big_map(SCREEN, 0);
        // Where the tips card's close button lies under the map.
        let (x, y) = ((big.y..big.bottom()).step_by(4))
            .flat_map(|y| (big.x..big.right()).step_by(4).map(move |x| (x, y)))
            .find(|&(x, y)| click(x, y, false) == [HudEvent::ToggleTips])
            .expect("the card reaches under the map");
        let ev = click(x, y, true);
        assert!(matches!(ev[..], [HudEvent::Jump(_)]), "{ev:?}");
    }

    #[test]
    fn the_corner_button_opens_and_closes_the_large_map_and_moves_nothing() {
        let l = HudLayout::new(SCREEN);
        for large in [false, true] {
            let r = if large {
                l.big_map(SCREEN, 0)
            } else {
                l.minimap
            };
            let b = map_button(r);
            let ev = map_click(
                (b.x + 4, b.y + 4),
                false,
                |i| i.left_released = true,
                Extras {
                    large: large.then_some(0),
                    ..Extras::default()
                },
            );
            assert_eq!(ev, vec![HudEvent::ToggleBigMap]);
        }
    }

    #[test]
    fn only_a_ready_or_blocked_button_reports_a_click() {
        let mut hud = Hud::default();
        let l = HudLayout::new(SCREEN);
        let cell_w = (l.grid.w - 3 * GRID_GAP) / GRID_COLS as i32;
        let cell_h = (l.grid.h - 2 * GRID_GAP) / GRID_ROWS as i32;
        let at = |col: i32, row: i32| HudInput {
            mouse: (
                l.grid.x + 6 + col * (cell_w + GRID_GAP),
                l.grid.y + 6 + row * (cell_h + GRID_GAP),
            ),
            left_pressed: true,
            left_released: true,
            ..HudInput::default()
        };
        let (ev, _) = run(&mut hud, at(0, 0), &[]);
        assert_eq!(ev, vec![HudEvent::Command(0)]);
        // The next slot is off in this test, and clicks on it do nothing.
        let (ev, _) = run(&mut hud, at(1, 0), &[]);
        assert!(ev.is_empty());
        let (ev, _) = run(&mut hud, at(3, 2), &[]);
        assert!(ev.is_empty());
        // A blocked one looks off but still reports, so the game can say why.
        let (ev, _) = run(&mut hud, at(2, 0), &[]);
        assert_eq!(ev, vec![HudEvent::Command(2)]);
    }

    #[test]
    fn a_blocked_button_says_what_is_short_and_an_off_one_without_a_name_is_bare() {
        let mut hud = Hud::default();
        let quads = |hud: &mut Hud, slot: GridSlot<'static>| {
            let extras = Extras {
                grid: Some(std::array::from_fn(|i| match i {
                    0 => slot.clone(),
                    _ => GridSlot::default(),
                })),
                ..Extras::default()
            };
            run_with(hud, HudInput::default(), &[], extras).1.quads
        };
        let slot = |state| GridSlot {
            label: "Farmstead",
            price: "150/20",
            state,
            ..GridSlot::default()
        };
        let ready = quads(&mut hud, slot(SlotState::Ready));
        let off = quads(&mut hud, slot(SlotState::Off));
        let blocked = quads(&mut hud, slot(SlotState::Blocked));
        let short = quads(
            &mut hud,
            GridSlot {
                short: [true, false],
                ..slot(SlotState::Blocked)
            },
        );
        let locked = quads(
            &mut hud,
            GridSlot {
                lock: Some(2),
                ..slot(SlotState::Blocked)
            },
        );
        for (a, b) in [(&ready, &off), (&blocked, &off), (&blocked, &ready)] {
            assert_ne!(a, b);
        }
        assert_ne!(blocked, short);
        assert_ne!(blocked, locked);
        // Only the Grub is short, so the Marrow keeps its colour.
        let inks = price_parts("150/20", [true, false], theme::INK, false);
        assert_eq!(
            inks,
            [
                ("150", theme::BAD_INK),
                ("/", theme::INK),
                ("20", theme::MARROW)
            ]
        );
        // A bare slot draws its faint edge and nothing else.
        let bare = quads(&mut hud, GridSlot::default());
        assert!(bare.len() < off.len());
    }

    /// Every name a slot can carry, from the rosters: buildings, troops and
    /// heroes.
    fn roster_names() -> Vec<String> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/rosters");
        let mut names = Vec::new();
        for file in std::fs::read_dir(dir).expect("rosters") {
            let text = std::fs::read_to_string(file.expect("a roster").path()).expect("text");
            // An entry of a list, not of something inside one.
            names.extend((text.lines()).filter_map(|l| {
                let l = (l.strip_prefix("            name: \""))
                    .or_else(|| l.strip_prefix("                name: \""))?;
                Some(l.split_once('"')?.0.to_string())
            }));
        }
        assert!(names.len() > 100, "{}", names.len());
        names
    }

    #[test]
    fn every_name_shows_whole_on_a_grid_button() {
        let cell = (GRID_WIDTH - 3 * GRID_GAP) / GRID_COLS as i32 - 8;
        for name in roster_names() {
            let lines = label_lines(&name, cell);
            assert!(lines.len() <= 2 && lines.iter().all(|l| text_width(l, 1) <= cell));
            let letters = |t: &str| t.replace([' ', '-'], "");
            // The upgrades with a longer name than this are called by their
            // tier on the grid, and a power has a wider button of its own.
            let elsewhere = ["Great ", "Braced ", "Stone-Footed ", "Debt ", "Banner of"];
            if !elsewhere.iter().any(|e| name.starts_with(e)) {
                assert_eq!(letters(&lines.concat()), letters(&name), "{lines:?}");
            }
        }
        for (name, want) in [
            ("Granary", vec!["Granary"]),
            ("Outpost Hall", vec!["Outpost", "Hall"]),
            ("Ember Workshop", vec!["Ember", "Workshop"]),
            ("Vault of Names", vec!["Vault of", "Names"]),
            ("Ember Rocket Cart", vec!["Ember", "Rocket Cart"]),
            ("The Queen-in-Waiting", vec!["The Queen-", "in-Waiting"]),
            ("Gravewardens", vec!["Grave-", "wardens"]),
        ] {
            assert_eq!(label_lines(name, cell), want);
        }
    }

    #[test]
    fn a_name_with_no_room_keeps_its_main_word_and_never_ends_in_dots() {
        // A narrower button than the smallest window has.
        let cell = 55;
        for (name, want) in [
            ("Watchtower", vec!["Watch-", "tower"]),
            ("Ember Workshop", vec!["Work-", "shop"]),
            ("Sanctum of Echoes", vec!["Sanctum"]),
            ("The Undertaker", vec!["Under-", "taker"]),
        ] {
            assert_eq!(label_lines(name, cell), want);
        }
        for name in roster_names() {
            let lines = label_lines(&name, cell);
            assert!(lines.iter().all(|l| !l.ends_with("..")), "{lines:?}");
        }
    }

    #[test]
    fn a_priced_button_has_key_price_and_name_apart() {
        for state in [SlotState::Ready, SlotState::Blocked, SlotState::Off] {
            let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot {
                label: "Ember Workshop",
                price: "1200/300",
                state,
                icon: Icon::Hammer,
                ..GridSlot::default()
            });
            let mut hud = Hud::default();
            let (mut d, layout) = (DrawList::default(), HudLayout::new(SCREEN));
            hud.grid(&mut d, &layout, HudInput::default(), &grid, &mut Vec::new());
            // The first cell's text, line by line.
            let r = layout.grid;
            let cell = Rect::new(r.x, r.y, (r.w - 9) / 4, (r.h - 8) / 3);
            let mut lines: Vec<(u16, String, i32)> = Vec::new();
            for q in &d.quads {
                let (x, y) = (i32::from(q.pos[0]), i32::from(q.pos[1]));
                let Some(ch) = q.ch().filter(|_| cell.contains(x, y)) else {
                    continue;
                };
                let right = x + i32::from(q.size[0]);
                assert!(right <= cell.right() - 2 && y + 16 <= cell.bottom());
                match lines.iter_mut().find(|l| l.0 == q.pos[1]) {
                    Some(l) => {
                        assert!(x >= l.2, "{ch} is over what is before it");
                        l.1.push(ch);
                        l.2 = right;
                    }
                    None => lines.push((q.pos[1], ch.to_string(), right)),
                }
            }
            let words: Vec<&str> = lines.iter().map(|l| l.1.as_str()).collect();
            assert_eq!(words, ["Q1200/300", "Ember", "Workshop"]);
        }
    }

    #[test]
    fn text_on_a_greyed_button_is_readable() {
        // The contrast ratio of two colours, as web pages are held to: 4.5
        // for text, 3 for large text and pictures.
        let light = |c: Color| {
            let l = |v: u8| (f32::from(v) / 255.0).powf(2.2);
            0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2]) + 0.05
        };
        let (back, text) = slot_colors(SlotState::Blocked, false);
        let contrast = light(text) / light(back);
        assert!(contrast > 4.4, "{contrast}");
        assert_ne!(back, slot_colors(SlotState::Ready, false).0);
    }

    #[test]
    fn with_nothing_selected_there_is_no_tray() {
        let mut hud = Hud::default();
        let (_, draw) = run(&mut hud, HudInput::default(), &[]);
        assert!(draw.quads.len() > 10);
        assert_eq!(hud.islands().len(), 2);
    }

    fn top_bar() -> TopBar {
        TopBar {
            grub_rate: 0,
            marrow_rate: 0,
            grub: 1240,
            marrow: 185,
            supply_used: 64,
            supply_cap: 90,
            upkeep_percent: 100,
            larvae: 0,
            larva_room: 0,
            resonance: 0,
            chords: 0,
            honor: None,
            tithe: None,
            walled: false,
            clock_secs: 14 * 60 + 32,
        }
    }

    /// How many glyphs of `colour` sit inside the top bar.
    fn in_top_bar(draw: &DrawList, colour: Color) -> usize {
        draw.quads
            .iter()
            .filter(|q| {
                i32::from(q.pos[1]) < TOP_BAR_HEIGHT && q.color == colour && q.glyph != SOLID
            })
            .count()
    }

    /// Values are drawn bold, which is the glyph twice.
    fn bold(text: &str) -> usize {
        2 * text.len()
    }

    /// The top bar's ink text: labels in muted ink, values in ink.
    fn text_quads(d: &DrawList) -> usize {
        in_top_bar(d, theme::INK) + in_top_bar(d, muted_ink())
    }

    fn with_top(top: TopBar) -> Extras<'static> {
        Extras {
            top: Some(top),
            ..Extras::default()
        }
    }

    #[test]
    fn the_top_bar_is_always_there_but_the_economy_only_when_given() {
        let mouse = (400, 5);
        let mut hud = Hud::default();
        let (_, plain) = run(&mut hud, HudInput::default(), &[]);
        assert!(
            plain
                .quads
                .iter()
                .any(|q| q.pos == [0, 0] && q.size == [SCREEN.0 as u16, TOP_BAR_HEIGHT as u16])
        );
        assert!(hud.wants(SCREEN, mouse));
        assert!(hud.wants(SCREEN, (0, TOP_BAR_HEIGHT - 1)));
        assert!(!hud.wants(SCREEN, (400, TOP_BAR_HEIGHT + 4)), "the field");

        let (_, rich) = run_with(&mut hud, HudInput::default(), &[], with_top(top_bar()));
        assert!(
            text_quads(&rich) > text_quads(&plain),
            "Grub, Marrow, Supply"
        );
        assert!(hud.wants(SCREEN, mouse));
    }

    #[test]
    fn supply_at_the_cap_turns_red() {
        let mut hud = Hud::default();
        let mut bar = |top| run_with(&mut hud, HudInput::default(), &[], with_top(top)).1;
        let roomy = bar(top_bar());
        assert_eq!(in_top_bar(&roomy, theme::BAD_INK), 0);
        let full = bar(TopBar {
            supply_used: 90,
            ..top_bar()
        });
        assert_eq!(in_top_bar(&full, theme::BAD_INK), bold("90/90"));
        let taxed = bar(TopBar {
            upkeep_percent: 80,
            ..top_bar()
        });
        assert_eq!(in_top_bar(&taxed, theme::BAD_INK), bold("80%"));
    }

    #[test]
    fn larvae_show_in_the_top_bar_only_with_room_for_them() {
        let mut hud = Hud::default();
        let mut bar = |top| run_with(&mut hud, HudInput::default(), &[], with_top(top)).1;
        let plain = bar(top_bar());
        let brood = bar(TopBar {
            larvae: 2,
            larva_room: 6,
            ..top_bar()
        });
        assert_eq!(
            text_quads(&brood),
            text_quads(&plain) + "Larvae".len() + bold("2/6")
        );
        // None ready: the count turns red.
        let empty = bar(TopBar {
            larvae: 0,
            larva_room: 3,
            ..top_bar()
        });
        assert_eq!(in_top_bar(&empty, theme::BAD_INK), bold("0/3"));
        assert_eq!(in_top_bar(&plain, theme::BAD_INK), 0);
    }

    #[test]
    fn resonance_shows_in_the_top_bar_only_with_a_chord_or_a_charge() {
        let mut hud = Hud::default();
        let mut bar = |top| run_with(&mut hud, HudInput::default(), &[], with_top(top)).1;
        let plain = bar(top_bar());
        let choir = bar(TopBar {
            resonance: 37,
            chords: 2,
            ..top_bar()
        });
        assert_eq!(
            text_quads(&choir),
            text_quads(&plain) + "Resonance".len() + bold("37/100") + "Chords".len() + bold("2")
        );
        // A charge left with no chord standing still shows, without a count.
        let spent = bar(TopBar {
            resonance: 5,
            ..top_bar()
        });
        assert_eq!(
            text_quads(&spent),
            text_quads(&plain) + "Resonance".len() + bold("5/100")
        );
        // A full meter turns green.
        let full = bar(TopBar {
            resonance: 100,
            chords: 1,
            ..top_bar()
        });
        assert_eq!(in_top_bar(&full, theme::GOOD_INK), bold("100/100"));
        assert_eq!(in_top_bar(&plain, theme::GOOD_INK), 0);
    }

    #[test]
    fn honor_shows_in_the_top_bar_for_a_side_with_the_meter_even_at_zero() {
        let mut hud = Hud::default();
        let mut bar = |top| run_with(&mut hud, HudInput::default(), &[], with_top(top)).1;
        let plain = bar(top_bar());
        let clans = bar(TopBar {
            honor: Some(40),
            ..top_bar()
        });
        assert_eq!(
            text_quads(&clans),
            text_quads(&plain) + "Honor".len() + bold("40/100")
        );
        let empty = bar(TopBar {
            honor: Some(0),
            ..top_bar()
        });
        assert_eq!(
            text_quads(&empty),
            text_quads(&plain) + "Honor".len() + bold("0/100")
        );
        // A full meter turns green.
        let full = bar(TopBar {
            honor: Some(100),
            ..top_bar()
        });
        assert_eq!(in_top_bar(&full, theme::GOOD_INK), bold("100/100"));
        assert_eq!(in_top_bar(&clans, theme::GOOD_INK), 0);
    }

    #[test]
    fn tithe_shows_in_the_top_bar_for_a_side_with_the_meter_even_at_zero() {
        let mut hud = Hud::default();
        let mut bar = |top| run_with(&mut hud, HudInput::default(), &[], with_top(top)).1;
        let plain = bar(top_bar());
        let concord = bar(TopBar {
            tithe: Some(40),
            ..top_bar()
        });
        assert_eq!(
            text_quads(&concord),
            text_quads(&plain) + "Tithe".len() + bold("40/250")
        );
        let empty = bar(TopBar {
            tithe: Some(0),
            ..top_bar()
        });
        assert_eq!(
            text_quads(&empty),
            text_quads(&plain) + "Tithe".len() + bold("0/250")
        );
        // A full meter turns green.
        let full = bar(TopBar {
            tithe: Some(250),
            ..top_bar()
        });
        assert_eq!(in_top_bar(&full, theme::GOOD_INK), bold("250/250"));
        assert_eq!(in_top_bar(&concord, theme::GOOD_INK), 0);
    }

    /// A frame with the mouse at `mouse` and the clock at `now_ms`.
    fn hover(hud: &mut Hud, mouse: (i32, i32), now_ms: u64) -> DrawList {
        let input = HudInput {
            mouse,
            now_ms,
            ..HudInput::default()
        };
        run(hud, input, &[]).1
    }

    #[test]
    fn a_hero_abilitys_tooltip_names_its_first_person_key() {
        assert_eq!(slot_key_text(4, Icon::Skill), "A or 1 in F6 view");
        assert_eq!(slot_key_text(5, Icon::Ultimate), "S or 2 in F6 view");
        assert_eq!(slot_key_text(4, Icon::Flag), "A");
        assert_eq!(slot_key_text(0, Icon::Skill), "Q");
        assert!(
            slot_key_text(5, Icon::Ultimate).len() <= 20,
            "a short key hint"
        );
    }

    #[test]
    fn a_tooltip_waits_for_the_mouse_to_rest_then_names_the_button() {
        let mut hud = Hud::default();
        let l = HudLayout::new(SCREEN);
        // The Move button (slot 0), whose label is "Move".
        let spot = (l.grid.x + 10, l.grid.y + 10);
        hover(&mut hud, spot, 1_000);
        assert!(hud.tooltip_rect().is_none(), "not at once");
        hover(&mut hud, spot, 1_000 + TOOLTIP_DELAY_MS - 1);
        assert!(hud.tooltip_rect().is_none(), "not yet");
        let draw = hover(&mut hud, spot, 1_000 + TOOLTIP_DELAY_MS);
        let tip = hud.tooltip_rect().expect("shown after the delay");
        assert!(tip.x >= 0 && tip.y >= 0 && tip.right() <= SCREEN.0 && tip.bottom() <= SCREEN.1);
        assert!(
            !tip.contains(spot.0, spot.1) || tip.y < l.grid.y,
            "clear of the button"
        );
        // The key in brackets is drawn, in the tooltip's heading colour.
        assert!(
            draw.quads.windows(3).any(|w| w[0].ch() == Some('[')
                && w[1].ch() == Some('Q')
                && w[2].ch() == Some(']'))
        );
        // Moving to another button starts the wait again.
        let other = (l.grid.x + l.grid.w - 10, l.grid.y + 10);
        hover(&mut hud, other, 5_000);
        assert!(hud.tooltip_rect().is_none());
        // Off the buttons: gone.
        hover(&mut hud, (400, 100), 6_000);
        hover(&mut hud, (400, 100), 9_000);
        assert!(hud.tooltip_rect().is_none());
    }

    #[test]
    fn a_tooltip_waits_again_after_the_hud_was_away() {
        let mut hud = Hud::default();
        let l = HudLayout::new(SCREEN);
        let spot = (l.grid.x + 10, l.grid.y + 10);
        hover(&mut hud, spot, 1_000);
        // The HUD is not run for a while (a menu over it), and the mouse
        // is still on the same button when it comes back.
        hud.forget_hover();
        let back = 1_000 + 10 * TOOLTIP_DELAY_MS;
        hover(&mut hud, spot, back);
        assert!(hud.tooltip_rect().is_none(), "not at once");
        hover(&mut hud, spot, back + TOOLTIP_DELAY_MS);
        assert!(hud.tooltip_rect().is_some());
    }

    #[test]
    fn a_hover_card_waits_again_after_the_hud_was_away() {
        let card = hover_of(7);
        let mut hud = Hud::default();
        let mut draw = DrawList::default();
        let mouse = (400, 100);
        hud.hover_card(&mut draw, SCREEN, mouse, 1_000, Some(&card));
        hud.forget_hover();
        let back = 1_000 + 10 * TOOLTIP_DELAY_MS;
        let card_at = |hud: &mut Hud, draw: &mut DrawList, now| {
            hud.hover_card(draw, SCREEN, mouse, now, Some(&card))
        };
        assert!(card_at(&mut hud, &mut draw, back).is_none(), "not at once");
        assert!(card_at(&mut hud, &mut draw, back + TOOLTIP_DELAY_MS).is_some());
    }

    #[test]
    fn a_tooltip_at_a_screen_corner_stays_on_the_screen() {
        for screen in [(1280, 760), (640, 400), (1920, 1080)] {
            let l = HudLayout::new(screen);
            let t = terrain();
            let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot {
                label: "Fall back",
                tip: "Back out of the fight in good order, taking one parting blow.",
                state: SlotState::Ready,
                ..GridSlot::default()
            });
            let mut hud = Hud::default();
            for now in [0, TOOLTIP_DELAY_MS + 1] {
                let data = HudData {
                    grid: &grid,
                    status: StatusStrip::default(),
                    selection: None,
                    help: None,
                    hero: None,
                    minimap: MinimapData {
                        map_tiles: 256.0,
                        picture: &t,
                        view: &[],
                        rings: &[],
                        large: None,
                        armed: false,
                    },
                    cards: &[],
                    tray_title: "",
                    deployment: None,
                    alerts: AlertData::default(),
                    groups: GroupBar::default(),
                    kit: KitData::default(),
                    top: None,
                    structure: None,
                    powers: &[],
                    picker: None,
                    tips: None,
                    handover: None,
                    ransom: None,
                    recruit: None,
                    execute: None,
                    dismiss: None,
                    beacon: None,
                };
                let input = HudInput {
                    // The last button, in the bar's bottom-right corner.
                    mouse: (l.grid.right() - 4, l.grid.bottom() - 4),
                    now_ms: now,
                    ..HudInput::default()
                };
                let (mut draw, mut events) = (DrawList::default(), Vec::new());
                hud.frame(&mut draw, screen, input, &data, &mut events);
            }
            let tip = hud.tooltip_rect().expect("a tooltip");
            assert!(
                tip.x >= 0 && tip.y >= 0 && tip.right() <= screen.0 && tip.bottom() <= screen.1,
                "{tip:?} on {screen:?}"
            );
        }
    }

    #[test]
    fn the_help_button_reports_a_click_and_the_scroll_takes_the_mouse() {
        let mut hud = Hud::default();
        // The button is the right-most thing in the top bar.
        let button = (SCREEN.0 - 30, TOP_BAR_HEIGHT / 2 - 4);
        let click = HudInput {
            mouse: button,
            left_pressed: true,
            left_released: true,
            ..HudInput::default()
        };
        let (ev, _) = run(&mut hud, click, &[]);
        assert_eq!(ev, vec![HudEvent::ToggleHelp]);

        let field_spot = (SCREEN.0 - 100, 150);
        assert!(!hud.wants(SCREEN, field_spot), "scroll closed: the world's");
        let mut data_with_scroll = |notes: &[String]| {
            let t = terrain();
            let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot::default());
            let data = HudData {
                grid: &grid,
                status: StatusStrip::default(),
                selection: None,
                help: Some(HelpScroll {
                    notes,
                    sandbox_tools: true,
                }),
                hero: None,
                minimap: MinimapData {
                    map_tiles: 256.0,
                    picture: &t,
                    view: &[],
                    rings: &[],
                    large: None,
                    armed: false,
                },
                cards: &[],
                tray_title: "",
                deployment: None,
                alerts: AlertData::default(),
                groups: GroupBar::default(),
                kit: KitData::default(),
                top: None,
                structure: None,
                powers: &[],
                picker: None,
                tips: None,
                handover: None,
                ransom: None,
                recruit: None,
                execute: None,
                dismiss: None,
                beacon: None,
            };
            let (mut draw, mut events) = (DrawList::default(), Vec::new());
            hud.frame(&mut draw, SCREEN, HudInput::default(), &data, &mut events);
            draw
        };
        let notes = ["SANDBOX, commanding red (player 1)".to_string()];
        let open = data_with_scroll(&notes);
        assert!(
            hud.wants(SCREEN, field_spot),
            "scroll open: it takes clicks"
        );
        assert!(!hud.wants(SCREEN, (20, 300)), "the field beside it");
        // The title and every group heading are on it.
        assert!(drew(&open, "THE MARSHAL'S SCROLL"));
        for (name, keys) in HELP_GROUPS {
            assert!(drew(&open, name), "{name}");
            for (key, what) in keys {
                let (key, what) = (keys::fill(key), keys::fill(what));
                assert!(
                    drew(&open, key.trim()) && drew(&open, &what),
                    "{key} {what}"
                );
            }
        }
        assert!(drew(&open, "commanding red"), "the live notes");
    }

    #[test]
    fn a_match_lists_no_sandbox_or_developer_key() {
        let keys = |tools| -> Vec<&str> {
            (help_groups(tools).iter())
                .flat_map(|(_, keys)| *keys)
                .map(|&(k, _)| k)
                .collect()
        };
        let (all, in_match) = (keys(true), keys(false));
        for key in [
            "I",
            "{BuildMenu}",
            "K",
            "T",
            "L",
            "G",
            "F9",
            "F10",
            "F12",
            "C",
            "Shift+V",
        ] {
            assert!(all.contains(&key), "{key}");
            assert!(!in_match.contains(&key), "{key}");
        }
        // Tab steps through a selection's types in a match, and nothing
        // else; its next side is the sandbox's.
        let tab = |tools| -> Vec<&str> {
            (help_groups(tools).iter())
                .flat_map(|(_, keys)| *keys)
                .filter(|(k, _)| *k == "Tab")
                .map(|&(_, what)| what)
                .collect()
        };
        assert_eq!(tab(false), ["Next type selected (Shift: back)"]);
        assert_eq!(tab(true).len(), 2);
        // The clock and sound keys still work against the computer.
        for key in ["{Pause}", "- =", "{Mute}  {Music}", "F11"] {
            assert!(in_match.contains(&key), "{key}");
        }
    }

    #[test]
    fn help_lists_every_key_once_per_group_and_fits_a_720p_field() {
        for (name, keys) in HELP_GROUPS {
            let mut seen = std::collections::HashSet::new();
            assert!(
                keys.iter().all(|(k, _)| seen.insert(*k)),
                "{name} repeats a key"
            );
        }
        // At 1280x720 the scroll leaves the bar and top bar alone.
        let mut hud = Hud::default();
        let t = terrain();
        let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot::default());
        let data = HudData {
            grid: &grid,
            status: StatusStrip::default(),
            selection: None,
            help: Some(HelpScroll {
                sandbox_tools: true,
                ..HelpScroll::default()
            }),
            hero: None,
            minimap: MinimapData {
                map_tiles: 256.0,
                picture: &t,
                view: &[],
                rings: &[],
                large: None,
                armed: false,
            },
            cards: &[],
            tray_title: "",
            deployment: None,
            alerts: AlertData::default(),
            groups: GroupBar::default(),
            kit: KitData::default(),
            top: None,
            structure: None,
            powers: &[],
            picker: None,
            tips: None,
            handover: None,
            ransom: None,
            recruit: None,
            execute: None,
            dismiss: None,
            beacon: None,
        };
        let screen = (1280, 720);
        let (mut draw, mut events) = (DrawList::default(), Vec::new());
        hud.frame(&mut draw, screen, HudInput::default(), &data, &mut events);
        let l = HudLayout::new(screen);
        let scroll = hud
            .over
            .iter()
            .copied()
            .find(|r| r.w > 400 && r.y >= l.top.bottom());
        let scroll = scroll.expect("the scroll");
        assert!(scroll.bottom() <= l.bar.y && scroll.right() <= screen.0 && scroll.x >= 0);
    }

    #[test]
    fn a_mercenary_card_says_its_upkeep_and_warns_when_unpaid() {
        let paid = Mercenary {
            upkeep: (22, 0),
            unpaid: false,
        };
        let (cost, warning) = mercenary_lines(paid);
        assert_eq!(cost, "Mercenary: upkeep 22 Grub a minute");
        assert_eq!(warning, None);
        let late = Mercenary {
            upkeep: (52, 30),
            unpaid: true,
        };
        let (cost, warning) = mercenary_lines(late);
        assert_eq!(cost, "Mercenary: upkeep 52 Grub, 30 Marrow a minute");
        assert_eq!(warning, Some("Unpaid: leaves within a minute"));
        assert_eq!(
            mercenary_lines(Mercenary::default()).0,
            "Mercenary: no upkeep"
        );
        let sel = Selection {
            mercenary: Some(late),
            ..selection()
        };
        let plain = with_selection(Some(selection()), &[]);
        let hired = with_selection(Some(sel), &[]);
        assert!(hired.quads.len() > plain.quads.len());
    }

    fn selection<'a>() -> Selection<'a> {
        Selection {
            name: "Yari Ashigaru",
            color: [200, 60, 50],
            icon: Icon::Spear,
            regiments: 1,
            models: 40,
            max_models: 60,
            hp: (400, 600),
            morale: 80,
            never_routs: false,
            break_at: 40,
            state: CardState::Steady,
            formation: "Line",
            ground: "In mud: slow, no charges",
            general: false,
            shapes: &[],
            ..Selection::default()
        }
    }

    /// A frame with `selection` and `cards`; its quads.
    fn with_selection(sel: Option<Selection>, cards: &[Card]) -> DrawList {
        let t = terrain();
        let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|_| GridSlot::default());
        let data = HudData {
            grid: &grid,
            status: StatusStrip::default(),
            selection: sel,
            help: None,
            hero: None,
            minimap: MinimapData {
                map_tiles: 256.0,
                picture: &t,
                view: &[],
                rings: &[],
                large: None,
                armed: false,
            },
            cards,
            tray_title: "Selected",
            deployment: None,
            alerts: AlertData::default(),
            groups: GroupBar::default(),
            kit: KitData::default(),
            top: None,
            structure: None,
            powers: &[],
            picker: None,
            tips: None,
            handover: None,
            ransom: None,
            recruit: None,
            execute: None,
            dismiss: None,
            beacon: None,
        };
        let (mut draw, mut events) = (DrawList::default(), Vec::new());
        Hud::default().frame(&mut draw, SCREEN, HudInput::default(), &data, &mut events);
        draw
    }

    #[test]
    fn a_selection_shows_a_banner_in_the_sides_colour_with_its_name_and_count() {
        let tray = HudLayout::new(SCREEN).tray;
        let none = with_selection(None, &[]);
        let one = with_selection(Some(selection()), &[card(1)]);
        let in_tray = |d: &DrawList, c: Color| {
            d.quads
                .iter()
                .filter(|q| {
                    q.glyph == SOLID
                        && q.color == c
                        && tray.contains(i32::from(q.pos[0]), i32::from(q.pos[1]))
                })
                .count()
        };
        let side = rgb([200, 60, 50]);
        assert_eq!(in_tray(&none, side), 0);
        assert!(
            in_tray(&one, side) > 5,
            "the banner's cloth is in the side's colour"
        );
        assert!(drew(&one, "Yari") && drew(&one, "Ashigaru"));
        assert!(drew(&one, "40of60soldiers"));
        assert!(drew(&one, "Health") && drew(&one, "Morale") && drew(&one, "Formation:Line"));
        // What the ground does to them, when it does something.
        assert!(drew(&one, "Inmud:slow,nocharges"));
        // A mixed selection counts regiments and soldiers.
        let many = Selection {
            name: "3 regiments",
            regiments: 3,
            models: 120,
            ..selection()
        };
        let d = with_selection(Some(many), &[card(1), card(2), card(3)]);
        assert!(drew(&d, "3regiments,120soldiers"));
        // Routing says so on the morale bar's label.
        let broken = Selection {
            state: CardState::Routing,
            ..selection()
        };
        assert!(drew(&with_selection(Some(broken), &[card(1)]), "Routing"));
        // A single body that never routs: its hit points, and no morale.
        let hero = Selection {
            name: "The Daimyo",
            models: 1,
            max_models: 1,
            hp: (300, 340),
            never_routs: true,
            ..selection()
        };
        let d = with_selection(Some(hero), &[card(1)]);
        assert!(drew(&d, "300of340hitpoints") && drew(&d, "88%"));
        assert!(drew(&d, "Neverrouts") && !drew(&d, "Morale"));
    }

    /// Whether `d` drew `text` (spaces ignored) as a run of glyphs.
    fn drew(d: &DrawList, text: &str) -> bool {
        let g: Vec<Option<char>> = text.chars().filter(|c| *c != ' ').map(Some).collect();
        d.quads
            .windows(g.len())
            .any(|w| w.iter().map(crate::draw::Quad::ch).eq(g.iter().copied()))
    }

    #[test]
    fn the_panel_says_what_the_regiment_is_doing_and_why_it_wavers() {
        let base = Selection {
            orders: Orders::One(Order::Marching, None),
            ..selection()
        };
        let d = with_selection(Some(base), &[card(1)]);
        assert!(drew(&d, "Marching") && !drew(&d, "Why:"));
        let waiting = Selection {
            orders: Orders::One(Order::Marching, Some(Wait::Reforming)),
            ..base
        };
        let d = with_selection(Some(waiting), &[card(1)]);
        assert!(drew(&d, "Marching(re-formingranks)"));
        let mixed = Selection {
            orders: Orders::Mixed,
            regiments: 3,
            ..base
        };
        assert!(drew(
            &with_selection(Some(mixed), &[card(1)]),
            "Mixedorders"
        ));
        // Steady regiments give no reasons, wavering ones give two at most.
        let steady = Selection {
            why: orders::why::FLANK,
            ..base
        };
        assert!(!drew(&with_selection(Some(steady), &[card(1)]), "Why:"));
        let shaken = Selection {
            state: CardState::Wavering,
            why: orders::why::FIRE | orders::why::FLANK | orders::why::OUTNUMBERED,
            ..base
        };
        let d = with_selection(Some(shaken), &[card(1)]);
        assert!(drew(&d, "Why:flanked,outnumbered") && !drew(&d, "burning"));
    }

    #[test]
    fn a_card_carries_a_small_order_picture_and_a_wavering_mark() {
        let plain = with_selection(None, &[card(1)]);
        let doing = Card {
            order: Order::Fighting,
            ..card(1)
        };
        let with_icon = with_selection(None, std::slice::from_ref(&doing));
        assert!(
            with_icon.quads != plain.quads,
            "the picture follows the order"
        );
        let shaken = Card {
            state: CardState::Wavering,
            ..doing
        };
        let d = with_selection(None, &[shaken]);
        assert!(drew(&d, "!"));
        assert!(!drew(&with_icon, "!"));
    }

    fn hover_of(id: u64) -> HoverCard<'static> {
        HoverCard {
            id,
            name: "Yari Ashigaru",
            enemy: false,
            models: 40,
            max_models: 60,
            hp: (400, 600),
            never_routs: false,
            order: Order::Fighting,
            waiting: Some(Wait::Pinned),
            queued: 0,
            state: CardState::Wavering,
            why: orders::why::REAR | orders::why::FLANK | orders::why::FIRE,
            studied: "",
            notes: &[],
        }
    }

    /// A single body tells its hit points, on the panel and the hover card;
    /// one that never routs says so where the morale was.
    #[test]
    fn a_single_body_tells_its_hit_points() {
        assert_eq!(strength_text(1, 1, (412, 800)), "412 of 800 hit points");
        assert_eq!(strength_text(40, 60, (412, 800)), "40 of 60 soldiers");
        assert!((health_frac((412, 800)) - 0.515).abs() < 1e-3);
        let mut hud = Hud::default();
        let mut draw = DrawList::default();
        let c = HoverCard {
            models: 1,
            max_models: 1,
            hp: (412, 800),
            never_routs: true,
            ..hover_of(7)
        };
        hud.hover_card(&mut draw, SCREEN, (300, 300), 1000, Some(&c));
        let later = 1000 + TOOLTIP_DELAY_MS;
        hud.hover_card(&mut draw, SCREEN, (300, 300), later, Some(&c));
        assert!(drew(&draw, "412of800hitpoints") && drew(&draw, "Neverrouts"));
        assert!(!drew(&draw, "Morale"));
    }

    #[test]
    fn the_hover_card_waits_then_lists_the_order_morale_and_reasons() {
        let mut hud = Hud::default();
        let mut draw = DrawList::default();
        let c = hover_of(7);
        assert!(
            hud.hover_card(&mut draw, SCREEN, (300, 300), 1000, Some(&c))
                .is_none(),
            "not at once"
        );
        let later = 1000 + TOOLTIP_DELAY_MS;
        let r = hud
            .hover_card(&mut draw, SCREEN, (300, 300), later, Some(&c))
            .expect("shown after the delay");
        assert!(r.x >= 0 && r.y >= 0 && r.right() <= SCREEN.0 && r.bottom() <= SCREEN.1);
        assert!(drew(&draw, "YariAshigaru") && !drew(&draw, "(enemy)"));
        assert!(drew(&draw, "40of60soldiers"));
        assert!(drew(&draw, "Fighting(pinned)"));
        assert!(drew(&draw, "Morale:wavering"));
        assert!(drew(&draw, "Why:rearattack,flanked"));
        // A different regiment starts the wait again.
        let mut draw = DrawList::default();
        let other = hover_of(8);
        assert!(
            hud.hover_card(&mut draw, SCREEN, (300, 300), later + 10, Some(&other))
                .is_none()
        );
        // So does leaving, and an enemy is marked as one.
        assert!(
            hud.hover_card(&mut draw, SCREEN, (300, 300), later + 20, None)
                .is_none()
        );
        let foe = HoverCard {
            enemy: true,
            state: CardState::Steady,
            studied: "Studied: armour 1",
            notes: &[],
            ..other
        };
        let t = later + 20;
        hud.hover_card(&mut draw, SCREEN, (300, 300), t, Some(&foe));
        let mut draw = DrawList::default();
        hud.hover_card(&mut draw, SCREEN, (300, 300), t + 400, Some(&foe));
        assert!(drew(&draw, "(enemy)") && drew(&draw, "Morale:steady"));
        assert!(drew(&draw, "Studied:armour1"));
        assert!(
            !drew(&draw, "Why:"),
            "a steady regiment has nothing to explain"
        );
    }

    #[test]
    fn the_hover_card_stays_on_the_screen_at_the_corner() {
        let mut hud = Hud::default();
        let mut draw = DrawList::default();
        let c = hover_of(1);
        hud.hover_card(&mut draw, SCREEN, (SCREEN.0 - 2, SCREEN.1 - 2), 0, Some(&c));
        let r = hud
            .hover_card(
                &mut draw,
                SCREEN,
                (SCREEN.0 - 2, SCREEN.1 - 2),
                TOOLTIP_DELAY_MS,
                Some(&c),
            )
            .expect("shown");
        assert!(r.x >= 0 && r.y >= 0 && r.right() <= SCREEN.0 && r.bottom() <= SCREEN.1);
    }

    const NAMES: [&str; 8] = [
        "Line", "Deep", "Hammer", "Square", "Plain", "Mine 1", "Mine 2", "Mine 3",
    ];

    fn chips(count: usize, on: usize) -> Vec<ShapeChip<'static>> {
        NAMES[..count]
            .iter()
            .enumerate()
            .map(|(i, &label)| ShapeChip {
                label,
                tip: "A tip.",
                on: i == on,
            })
            .collect()
    }

    fn army<'a>(shapes: &'a [ShapeChip<'a>]) -> Selection<'a> {
        Selection {
            regiments: 3,
            name: "3 regiments",
            shapes,
            ..selection()
        }
    }

    #[test]
    fn the_army_shape_chips_fit_the_tray_without_covering_the_cards() {
        let all = chips(8, 0);
        for screen in [(1280, 720), (1920, 1080)] {
            let l = HudLayout::new(screen);
            let strip = Rect::new(l.tray.x + 8, l.tray.y + 8, l.tray.w - 16, SHAPE_CHIP_H);
            let (label, rects) = shape_chip_rects(strip, &all);
            assert_eq!(rects.len(), 8, "every chip fits at {screen:?}");
            assert!(label.is_some(), "and the label too");
            for (i, r) in rects.iter().enumerate() {
                assert!(r.x >= strip.x && r.right() <= strip.right());
                assert!(r.y == strip.y && r.bottom() <= l.tray.bottom());
                assert!(rects[i + 1..].iter().all(|o| o.x >= r.right()));
            }
        }
        // A cramped tray (UI scale 150% at 1280 wide) keeps what fits.
        let strip = Rect::new(0, 0, 300, SHAPE_CHIP_H);
        let (_, rects) = shape_chip_rects(strip, &all);
        assert!(rects.len() >= 5 && rects.iter().all(|r| r.right() <= 300));
    }

    #[test]
    fn clicking_an_army_shape_chip_sends_its_place_and_the_row_needs_two_regiments() {
        let shapes = chips(6, 1);
        let l = HudLayout::new(SCREEN);
        let mut hud = Hud::default();
        let extras = Extras {
            selection: Some(army(&shapes)),
            ..Extras::default()
        };
        run_with(
            &mut hud,
            HudInput::default(),
            &[card(1), card(2), card(3)],
            extras,
        );
        let tray = hud.islands()[2];
        let strip = Rect::new(
            tray.x + TRAY_SIDE,
            tray.y + TRAY_TOP,
            tray.w - 2 * TRAY_SIDE,
            SHAPE_CHIP_H,
        );
        assert!(tray.right() <= l.tray.right());
        let (_, rects) = shape_chip_rects(strip, &shapes);
        let at = rects[2];
        let click = HudInput {
            mouse: (at.x + 3, at.y + 3),
            left_pressed: true,
            left_released: true,
            ..HudInput::default()
        };
        let extras = |selection| Extras {
            selection: Some(selection),
            ..Extras::default()
        };
        let cards = [card(1), card(2), card(3)];
        let (ev, _) = run_with(&mut Hud::default(), click, &cards, extras(army(&shapes)));
        assert_eq!(ev, vec![HudEvent::ArmyShape(2)]);
        // Nor does Tab putting one regiment of the three in focus hide it.
        let focused = Selection {
            regiments: 1,
            ..army(&shapes)
        };
        let (ev, _) = run_with(&mut Hud::default(), click, &cards, extras(focused));
        assert_eq!(ev, vec![HudEvent::ArmyShape(2)]);
        // One regiment has no row: the same spot is not a chip.
        let one = Selection {
            regiments: 1,
            ..army(&shapes)
        };
        let (ev, _) = run_with(&mut Hud::default(), click, &cards[..1], extras(one));
        assert!(ev.is_empty());
        // The chosen chip is gold.
        let (_, d) = run_with(
            &mut Hud::default(),
            HudInput::default(),
            &cards,
            extras(army(&shapes)),
        );
        let lit = rects[1];
        assert!(
            d.quads.iter().any(|q| q.color == theme::CHOSEN
                && lit.contains(i32::from(q.pos[0]), i32::from(q.pos[1])))
        );
    }

    #[test]
    fn a_hero_items_tooltip_names_it_and_its_effect_after_the_delay() {
        use crate::hero::HeroItem;
        let hero = HeroPanel {
            name: "The Daimyo",
            role: "Commander",
            color: [200, 60, 50],
            level: 1,
            hp: 10,
            max_hp: 10,
            xp: 0.0,
            abilities: Default::default(),
            items: [
                Some(HeroItem {
                    name: "Bone Whetstone",
                    melee_percent: 15,
                    ..HeroItem::default()
                }),
                None,
                None,
            ],
            revive_secs: None,
            view: false,
        };
        let l = HudLayout::new(SCREEN);
        let cell = hero::item_cell(l.bar.y, 0);
        let mouse = (cell.x + 3, cell.y + 3);
        let at = |now_ms| HudInput {
            mouse,
            now_ms,
            ..HudInput::default()
        };
        let mut hud = Hud::default();
        let go = |hud: &mut Hud, now_ms| {
            run_with(
                hud,
                at(now_ms),
                &[],
                Extras {
                    hero: Some(hero),
                    ..Extras::default()
                },
            )
            .1
        };
        let first = go(&mut hud, 1000);
        assert!(!drew(&first, "+15%meleedamage"), "not at once");
        let later = go(&mut hud, 1000 + TOOLTIP_DELAY_MS + 10);
        assert!(drew(&later, "BoneWhetstone") && drew(&later, "+15%meleedamage"));
    }

    #[test]
    fn a_world_tip_waits_for_the_mouse_to_rest_then_shows_its_lines() {
        let lines = ["3 creeps, loot 40 Grub / 10 Marrow".to_string()];
        let tip = WorldTip {
            id: 1 << 63,
            title: "Creep camp",
            lines: &lines,
        };
        let mut hud = Hud::default();
        let mut draw = DrawList::default();
        assert!(
            hud.world_tip(&mut draw, SCREEN, (300, 300), 0, &tip)
                .is_none()
        );
        let r = hud
            .world_tip(&mut draw, SCREEN, (300, 300), TOOLTIP_DELAY_MS + 1, &tip)
            .expect("shown after the delay");
        assert!(r.x >= 0 && r.right() <= SCREEN.0 && r.bottom() <= SCREEN.1);
        assert!(drew(&draw, "Creepcamp") && drew(&draw, "3creeps,loot40"));
    }

    fn queue<'a>() -> [QueueItem<'a>; 2] {
        [
            QueueItem {
                name: "Spearmen",
                progress: 40,
            },
            QueueItem {
                name: "Archers",
                progress: 0,
            },
        ]
    }

    fn panel<'a>(queue: &'a [QueueItem<'a>]) -> Extras<'a> {
        Extras {
            structure: Some(StructurePanel {
                name: "Clan Hall",
                color: [30, 120, 200],
                hp: 900,
                max_hp: 1200,
                building: None,
                upgrading: Some(("Clan Keep", 25)),
                studying: None,
                makes: "Levy",
                queue,
                larvae: None,
                rooted: None,
                powered: None,
                tuning: None,
                shooting: None,
                gate: None,
                wear: None,
                dam: None,
                tips_open: None,
            }),
            ..Extras::default()
        }
    }

    /// A point inside queue slot `i` of the tray.
    fn queue_slot(i: i32) -> (i32, i32) {
        let row = HudLayout::new(SCREEN).tray.inset(6);
        let step = QUEUE_SLOT_MAX_W + conquest::CARD_GAP;
        (
            row.x + STRUCT_CARD_W + conquest::CARD_GAP + 10 + i * step,
            row.y + 20 + 10,
        )
    }

    #[test]
    fn a_selected_building_replaces_the_cards_with_its_queue() {
        let items = queue();
        let cards = [card(7)];
        let blue = rgb([30, 120, 200]);
        let (_, with_cards) = run(&mut Hud::default(), HudInput::default(), &cards);
        let (_, with_panel) = run_with(
            &mut Hud::default(),
            HudInput::default(),
            &cards,
            panel(&items),
        );
        assert!(!with_cards.quads.iter().any(|q| q.color == blue));
        assert!(with_panel.quads.iter().any(|q| q.color == blue));
        // The regiment's red portrait is gone.
        let red = rgb([200, 60, 50]);
        assert!(with_cards.quads.iter().any(|q| q.color == red));
        assert!(!with_panel.quads.iter().any(|q| q.color == red));
        // A click where the card was selects nothing now.
        let l = HudLayout::new(SCREEN);
        let click = HudInput {
            mouse: (l.tray.x + 20, l.tray.y + 40),
            left_pressed: true,
            left_released: true,
            ..HudInput::default()
        };
        let (ev, _) = run_with(&mut Hud::default(), click, &cards, panel(&items));
        assert!(ev.is_empty(), "{ev:?}");
    }

    #[test]
    fn clicking_a_filled_queue_slot_unqueues_it_and_an_empty_one_does_nothing() {
        let items = queue();
        let mut hud = Hud::default();
        let at = |mouse, left_pressed, left_released| HudInput {
            mouse,
            left_pressed,
            left_released,
            ..HudInput::default()
        };
        let mut frame = |input| run_with(&mut hud, input, &[], panel(&items)).0;
        // Fires on the release, not the press.
        assert!(frame(at(queue_slot(1), true, false)).is_empty());
        assert_eq!(
            frame(at(queue_slot(1), false, true)),
            vec![HudEvent::Unqueue(1)]
        );
        assert_eq!(
            frame(at(queue_slot(0), true, true)),
            vec![HudEvent::Unqueue(0)]
        );
        // Empty slots do nothing.
        assert!(frame(at(queue_slot(2), true, true)).is_empty());
        assert!(frame(at(queue_slot(4), true, true)).is_empty());
        // Pressed on one slot, let go over another: no click.
        frame(at(queue_slot(0), true, false));
        assert!(frame(at(queue_slot(1), false, true)).is_empty());
    }

    #[test]
    fn a_queue_slot_under_the_mouse_says_whom_it_trains() {
        let items = ["Yari Ashigaru", "Yumi Ashigaru"].map(|name| QueueItem { name, progress: 0 });
        let mut hud = Hud::default();
        let mut at = |now_ms| {
            let input = HudInput {
                mouse: queue_slot(1),
                now_ms,
                ..HudInput::default()
            };
            run_with(&mut hud, input, &[], panel(&items)).1
        };
        assert!(!drew(&at(1000), "YumiAshigaru"));
        assert!(drew(&at(1000 + TOOLTIP_DELAY_MS + 10), "YumiAshigaru"));
    }

    #[test]
    fn a_power_button_reports_its_click_and_takes_the_mouse() {
        let buttons = [PowerButton {
            name: "Overclock",
            detail: "20 Resonance",
            state: SlotState::Ready,
        }];
        let extras = || Extras {
            powers: &buttons,
            ..Extras::default()
        };
        let mut hud = Hud::default();
        let top = Some(TopBar::default());
        let field = HudLayout::new(SCREEN).field;
        let spot = (field.x + 60, field.y + 20);
        let click = HudInput {
            mouse: spot,
            left_pressed: true,
            left_released: true,
            ..HudInput::default()
        };
        assert!(!hud.wants(SCREEN, spot), "nothing drawn yet");
        let with_top = || Extras { top, ..extras() };
        let (events, _) = run_with(&mut hud, click, &[], with_top());
        assert_eq!(events, vec![HudEvent::Power(0)]);
        assert!(hud.wants(SCREEN, spot));
        // No powers, no button, and the click is the battlefield's.
        let (events, _) = run_with(&mut hud, click, &[], Extras::default());
        assert!(events.is_empty());
        assert!(!hud.wants(SCREEN, spot));
    }

    #[test]
    fn text_keeps_to_its_place_at_every_scale() {
        use crate::hero::{HeroAbility, HeroItem};
        use crate::match_kit::{ChatLine, LineKind};
        let cards: Vec<Card> = (0..30).map(card).collect();
        let queue = ["Grave-Tide Wardens", "Undertaker", "Boar Riders"]
            .map(|name| QueueItem { name, progress: 40 });
        let chat: Vec<ChatLine> = (0..6)
            .map(|_| ChatLine {
                kind: LineKind::All,
                from: "Marshal Ana of the Marrow".into(),
                color: [200, 60, 50, 255],
                text: "push the left ridge before their second wave comes through the ford".into(),
                born_ms: 0,
            })
            .collect();
        let powers = [
            ("Banner of the Ancestors", "Needs 25 Honor"),
            ("War Horn", "125 s"),
        ]
        .map(|(name, detail)| PowerButton {
            name,
            detail,
            state: SlotState::Ready,
        });
        let ability = |short, rank| HeroAbility {
            short,
            rank,
            max_rank: 3,
            passive: false,
            cooldown_secs: 88,
            sweep: 0.0,
        };
        let hero = HeroPanel {
            name: "The Queen-in-Waiting",
            role: "Commander",
            color: [200, 60, 50],
            level: 3,
            hp: 212,
            max_hp: 340,
            xp: 0.4,
            abilities: [ability("Rally", 2), ability("Banner", 0)],
            items: [Some(HeroItem::default()), None, None],
            revive_secs: None,
            view: true,
        };
        // A hired regiment with everything there is to say about it.
        let hired = Selection {
            name: "Grave-Tide Wardens",
            regiments: 1,
            state: CardState::Wavering,
            why: u16::MAX,
            queued: 2,
            formation: "Shield wall",
            ground: "In the ford: slow, and no charge",
            mercenary: Some(Mercenary {
                upkeep: (40, 8),
                unpaid: true,
            }),
            ..Selection::default()
        };
        let common = || Extras {
            top: Some(TopBar::default()),
            powers: &powers,
            kit: KitData {
                chat: &chat,
                ..KitData::default()
            },
            ..Extras::default()
        };
        // The same with portraits: each window takes the next names of the
        // atlas for its cards and its grid.
        let named = |line: &'static str| line.split('\t').next().unwrap();
        let mut names = crate::portraits::LIST.lines().map(named).cycle();
        let pictured_queue =
            ["Yari Ashigaru", "The Queen-in-Waiting"].map(|name| QueueItem { name, progress: 40 });
        for screen in crate::text_check::screens() {
            let one = Extras {
                selection: Some(hired),
                ..common()
            };
            let hall = Extras {
                hero: Some(hero),
                structure: panel(&queue).structure,
                ..common()
            };
            let grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|i| {
                let label = names.next().unwrap();
                GridSlot {
                    label,
                    detail: if i == 3 { "120/40 a minute" } else { "" },
                    price: if i == 3 { "" } else { "400/250" },
                    state: [SlotState::Ready, SlotState::Blocked, SlotState::Off][i % 3],
                    picture: crate::portraits::cell(label),
                    ..GridSlot::default()
                }
            });
            let groups = [1, 40, 100].map(|count| group_bar::GroupTab {
                key: count % 10,
                icon: Icon::Spear,
                picture: grid[0].picture,
                count,
                buildings: false,
                health: 0.5,
                fighting: false,
                army: true,
                lit: false,
            });
            let army: Vec<Card> = (grid.iter().enumerate())
                .map(|(i, slot)| Card {
                    name: slot.label.into(),
                    rank: 3,
                    engaged: i % 2 == 0,
                    state: [CardState::Wavering, CardState::Routing][i % 2],
                    ..card(i as u32)
                })
                .collect();
            let pictured = |structure| Extras {
                hero: Some(HeroPanel {
                    name: "The Daimyo",
                    revive_secs: Some(75),
                    view: false,
                    ..hero
                }),
                structure,
                groups: GroupBar {
                    army_button: true,
                    tabs: &groups,
                },
                grid: Some(grid.clone()),
                ..common()
            };
            for (what, cards, extras) in [
                ("an army", &cards[..], common()),
                ("six regiments", &cards[..6], common()),
                ("a hired regiment", &cards[..1], one),
                ("a building and a hero", &[], hall),
                ("a pictured army", &army, pictured(None)),
                (
                    "a pictured building",
                    &[],
                    pictured(panel(&pictured_queue).structure),
                ),
            ] {
                let input = HudInput::default();
                let (_, d) = run_on(screen, &mut Hud::default(), input, cards, extras);
                crate::text_check::text_keeps_to_its_place(what, &d, screen);
            }
        }
    }
}
