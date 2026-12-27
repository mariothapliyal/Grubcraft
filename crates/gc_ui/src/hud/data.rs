//! What the HUD is told each frame, and what it tells back.

use crate::alerts::AlertData;
use crate::conquest::{StructurePanel, TipsCard, TopBar};
use crate::draw::{Color, MapPicture};
use crate::group_bar::GroupBar;
use crate::hero::HeroPanel;
use crate::hud::minimap::MapRing;
use crate::hud::{GRID_SLOTS, HelpScroll};
use crate::icons::Icon;
use crate::match_kit::KitData;
use crate::orders::{Order, Orders};
use crate::placer::PlacePicker;
use crate::powers::PowerButton;
use crate::ui::theme;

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
    /// one takes two lines (see [`super::label_lines`]), or is cut to one when
    /// there is a `detail`.
    pub label: &'a str,
    /// A second line, e.g. the current formation.
    pub detail: &'a str,
    /// What it costs ("180/40"): in the top corner, in the picture's place.
    pub price: &'a str,
    pub state: SlotState,
    /// The mark on the button.
    pub icon: Icon,
    /// The portrait cell of what it builds or trains ([`crate::portraits::cell`]),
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
    /// ([`crate::portraits::cell`]).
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
    /// A side's You / Computer switch in the Place panel: hand that side to
    /// the computer (`true`, again for its next level) or take it back.
    PlaceControl(usize, bool),
    /// The Place panel's Fight / Pause button.
    PlaceFight,
    /// The Place panel's Clear field button.
    PlaceClear,
    /// Regiments a click is to put down, from the Place panel.
    PlaceCount(usize),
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
