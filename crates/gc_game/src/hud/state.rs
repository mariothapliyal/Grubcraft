//! What the HUD remembers between frames.

use gc_sim::PlayerId;
use gc_sim::events::Event;
use gc_ui::alerts::{Alert, AlertKind};
use gc_ui::conquest::TopBar;
use gc_ui::hud::{Card, GRID_SLOTS, Hud, HudEvent, HudInput};
use gc_ui::news::Feed;
use gc_ui::powers::POWER_KEYS;
use gc_ui::{DrawList, Icon};
use glam::Vec2;

use crate::from_fx_vec;
use crate::hud::finished;
use crate::hud::place_units::PlaceBody;
use crate::ledger::Ledger;
use crate::map_live::MapState;
use crate::objectives::ThroneSeen;

/// An order that waits for the click that completes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Armed {
    Move,
    Attack,
    /// Advance (A): march there, fighting any enemy met on the way.
    AttackMove,
    /// Conquest: where a worker lays this building.
    Lay(gc_sim::BuildingId),
    /// Conquest: a wall of this building, drawn by clicking its start and
    /// then each place it bends or ends. The tile is the last click (the
    /// tile the wall goes on from), once there is one.
    Wall(gc_sim::BuildingId, Option<(i32, i32)>),
    /// Conquest: the ground a worker clears, chosen by a left-drag.
    Clear,
    /// Conquest: the ground a worker clears, felling the bank woods into
    /// the river (the Clans' Fell in), chosen by a left-drag.
    Fell,
    /// Conquest: the river tile a worker tips a raft into.
    Dump,
    /// Conquest: the target of this faction power (its place in the
    /// powers table).
    Power(u8),
    /// Conquest: the point or enemy regiment the selected hero casts its
    /// ability at (0 basic, 1 ultimate; docs/44).
    Cast(u8),
    /// Conquest: the ground a rumour from this hamlet (its number) is
    /// bought for, chosen by a left-click.
    Rumour(u8),
    /// A Siege: the place this move of the war council (its number) is
    /// called at.
    Council(u8),
}

impl Armed {
    /// Whether a right click only puts it down, ordering nothing.
    pub fn put_down_by_right_click(self) -> bool {
        matches!(
            self,
            Armed::Power(_) | Armed::Wall(..) | Armed::Rumour(_) | Armed::Council(_)
        )
    }
}

pub(super) const LABELS: [&str; GRID_SLOTS] = [
    "Move",
    "Attack",
    "Burn",
    "Formation",
    "Advance",
    "Hold",
    "Run",
    // F: free since a hero's ultimate went on S (its key is R's twin).
    "",
    "Brace",
    "Torches",
    "Stakes",
    "Fall back",
];

/// The picture on each battle slot.
pub(super) const ICONS: [Icon; GRID_SLOTS] = [
    Icon::Move,
    Icon::Attack,
    Icon::Fire,
    Icon::Formation,
    Icon::Attack,
    Icon::Hold,
    Icon::Run,
    Icon::None,
    Icon::Brace,
    Icon::Torch,
    Icon::Hammer,
    Icon::FallBack,
];

/// One line on each battle slot's tooltip.
pub(super) const TIPS: [&str; GRID_SLOTS] = [
    "March the selected regiments to a spot. Then click the ground. Shift queues it after their other orders.",
    "Send the selection against an enemy. Then click the enemy (or open ground, to advance there). Shift queues it.",
    "Set the woods or scrub beside the selection alight. The fire spreads with the wind and burns anyone in it; rain puts it out. Debris jammed against a bridge burns too, if it is nearer: a mass point burns off every 3 s, but the timber deck above burns with it.",
    "Change the formation: Line, Tight, Loose, Shield wall (shields), Column, Wedge (cavalry).",
    "March to a spot, but stop and fight any enemy met on the way, then march on. Then click the ground. Shift queues it.",
    "Stand fast: halt and fight only what reaches you, giving ground at half the pace; no chasing. Any order lifts it; press again to stand down.",
    "Run where they are going: half again as fast for up to 8 s, then winded for 10 s (slower, weaker blows). Double right-click runs too.",
    "",
    "Spears and pikes brace against a charge; archers and other shooters skirmish, stepping back from melee to shoot again. Press again to stop.",
    "Light torches at night: seen from afar, but they see further and can't be ambushed out of the dark. Press again to put them out.",
    "In Conquest, spearmen and archers plant a line of stakes in front of them.",
    "Back out of the fight in good order, taking one parting blow.",
];

/// An alert stays this long (in sim ticks, so a paused game keeps it) after
/// the last time it happened.
const NOTE_LIFE: u32 = 12 * gc_sim::TICKS_PER_SECOND;

/// Events of one kind this close (in tiles) are one alert.
const NOTE_MERGE_TILES: f32 = 20.0;

pub(super) const MAX_NOTES: usize = 8;

/// Something that happened to your side, remembered for a few seconds so an
/// arrow can point at it and Space can jump to it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Note {
    pub(super) id: u32,
    pub(super) kind: AlertKind,
    /// Where, in tiles.
    pub(super) at: Vec2,
    /// Sim ticks when it first happened and when it last did.
    pub(super) born: u32,
    pub(super) last: u32,
}

#[derive(Clone, Copy)]
pub(super) struct Readout {
    pub(super) tick: u32,
    pub(super) side: PlayerId,
    pub(super) top: TopBar,
    pub(super) idle_workers: Option<u32>,
}

/// Everything the HUD keeps between frames.
#[derive(Default)]
pub struct HudState {
    /// Whether your wall's first gap has been told of.
    pub(crate) gap_told: bool,
    /// The news feed, the objective banners and the refusal line.
    pub(crate) news: Feed,
    /// The war council's buttons, in a Siege.
    pub(crate) council: gc_ui::council::Council,
    /// What this side has finished, to tell of the next.
    pub(crate) ledger: Ledger,
    pub(crate) throne: ThroneSeen,
    pub(super) hud: Hud,
    pub draw: DrawList,
    /// Mouse events collected since the last frame (position is filled in
    /// when the HUD runs).
    pub(super) input: HudInput,
    /// Q, W or A was pressed: the next left click says where to go or whom to
    /// attack.
    pub armed: Option<Armed>,
    /// Conquest: the wall as it would be drawn now, worked out once a
    /// frame for both its ghost and its hint.
    pub wall_preview: Option<crate::ring_tool::Piece>,
    /// Conquest: what the wall tool is set to (blueprints, the ring), and
    /// the ring as it would be ordered now.
    pub wall_mode: crate::wall_tool::WallMode,
    pub ring_preview: Option<crate::wall_tool::RingPreview>,
    /// Conquest: the wall tool drags a curve: the points so far, and the
    /// curve as it would be ordered now.
    pub wall_drag: Option<crate::drawn_tool::Drag>,
    pub drag_preview: Option<crate::wall_tool::DragPreview>,
    /// Conquest: the reservoir of the dam being drawn, as it would be now.
    pub dam_flood: Option<crate::wall_tool::DamFlood>,
    /// Conquest: the workers' build menu is open on the grid.
    pub build_menu: bool,
    /// Conquest: the build menu shows its second page (a faction with more
    /// buildings than the grid has slots).
    pub build_page: bool,
    /// Conquest: the selected building's tips are showing (its info button
    /// is on). Kept between selections and matches.
    pub(super) tips_open: bool,
    /// The Conquest card's slot names and prices, kept for their room.
    pub(super) card_labels: [String; GRID_SLOTS],
    pub(super) card_details: [String; GRID_SLOTS],
    pub(super) card_tips: [String; GRID_SLOTS],
    /// The faction power buttons' names and second lines, likewise.
    pub(super) power_names: [String; POWER_KEYS.len()],
    pub(super) power_details: [String; POWER_KEYS.len()],
    /// A button went down on the bar (or the minimap drag), so its release
    /// is the bar's, wherever the mouse is by then.
    pub(super) left_held: bool,
    pub(super) right_held: bool,
    /// Indices of the selected regiments, sorted; scratch for each frame.
    pub(super) picked: Vec<u32>,
    /// The plates over regiments, likewise.
    pub(super) plates: Vec<gc_ui::plates::Plate>,
    /// Which regiments shot or were shot at lately.
    pub(crate) under_fire: crate::plates::UnderFire,
    pub(crate) map: MapState,
    /// The large map is open over the battlefield.
    pub(crate) big_map: bool,
    /// The spot a click on a map points at, while it is carried out.
    pub(crate) map_aim: Option<Vec2>,
    /// The most quads a frame of the HUD has asked for this match.
    pub(crate) quad_peak: usize,
    /// Dropped quads have been logged.
    pub(super) drop_told: bool,
    /// Conquest's top bar and idle-worker count, and the tick and side
    /// they were read for: they only change on a tick.
    pub(super) readout: Option<Readout>,
    /// Your regiment the mouse rests on, whose route shows like a selected
    /// one's.
    pub hover_own: Option<gc_sim::RegimentHandle>,
    pub(super) cards: Vec<Card>,
    pub(super) view: Vec<[f32; 2]>,
    pub(super) events: Vec<HudEvent>,
    pub(super) notes: Vec<Note>,
    pub(super) next_note: u32,
    /// Whose regiments `notes` are about.
    pub(super) watched_side: Option<PlayerId>,
    /// The tick the events were last read at.
    pub(super) watched_tick: u32,
    pub(super) alerts: Vec<Alert>,
    /// Dev preview of the hero panel (Shift+H); there are no heroes yet.
    pub(super) hero_preview: bool,
    /// The Marshal's Scroll is open (H, F1 or the Help button).
    pub(super) help: bool,
    /// The Place panel is open (the Place button, or B in the sandbox).
    pub placer: bool,
    /// The Place panel's tab: 0 the Field types, 1 all factions (the roster).
    pub place_tab: u8,
    /// The faction chip chosen on the roster tab, an index into
    /// `gc_ai::Faction::ALL`.
    pub place_faction: u8,
    /// The Place panel's rows for the tab, faction and table showing, built
    /// once ([`Running::place_body`]).
    pub(super) place_body: std::cell::RefCell<Option<std::rc::Rc<PlaceBody>>>,
}

impl HudState {
    pub fn press_left(&mut self) {
        self.input.left_pressed = true;
        self.left_held = true;
    }

    pub fn release_left(&mut self) {
        self.input.left_released = true;
        self.left_held = false;
    }

    pub fn left_captured(&self) -> bool {
        self.left_held
    }

    pub fn press_right(&mut self) {
        self.input.right_pressed = true;
        self.right_held = true;
    }

    pub fn release_right(&mut self) {
        self.right_held = false;
    }

    pub fn right_captured(&self) -> bool {
        self.right_held
    }

    /// Whether the made-up hero is on show (Shift+H; see `preview_hero`).
    pub fn hero_shown(&self) -> bool {
        self.hero_preview
    }

    pub fn help_open(&self) -> bool {
        self.help
    }

    pub fn toggle_hero_preview(&mut self) {
        self.hero_preview = !self.hero_preview;
    }

    /// A new match: what the old one's top bar read is stale.
    pub fn forget_readout(&mut self) {
        self.readout = None;
        self.under_fire = Default::default();
    }

    /// Forget any half-finished click and the armed order, e.g. when a menu
    /// opens over the bar.
    pub fn reset(&mut self) {
        self.release_buttons();
        self.armed = None;
    }

    /// Let go of the mouse buttons, e.g. when the cursor leaves the window,
    /// where their release is never heard. An armed order stays armed: the
    /// mouse touches the edge all the time, scrolling there.
    pub fn release_buttons(&mut self) {
        self.hud = Hud::default();
        self.news.hide();
        self.council.hide();
        self.input = HudInput::default();
        self.left_held = false;
        self.right_held = false;
    }

    /// The HUD is not run this frame (a guide or menu over it, or the HUD
    /// hidden): forget what the mouse rests on, so a tooltip or hover card
    /// waits its full delay again when the HUD comes back.
    pub fn forget_hover(&mut self) {
        self.hud.forget_hover();
        self.news.hide();
        self.hover_own = None;
    }

    pub fn wants(&self, screen: (i32, i32), mouse: (i32, i32)) -> bool {
        self.hud.wants(screen, mouse) || self.news.wants(mouse) || self.council.wants(mouse)
    }

    /// The islands at the screen's foot, as last drawn.
    pub(crate) fn islands(&self) -> &[gc_ui::Rect] {
        self.hud.islands()
    }

    /// Close the prisoners' and beacon's panel; whether it was open.
    pub(crate) fn close_orders(&mut self) -> bool {
        self.hud.close_orders()
    }

    /// The HUD's panels over the battlefield, as last drawn.
    pub(crate) fn covered(&self) -> impl Iterator<Item = gc_ui::Rect> + '_ {
        self.hud.covered()
    }

    /// A new match: none of the last one's news, nor anything to compare
    /// this one's holdings with.
    pub fn forget_news(&mut self) {
        self.news = Feed::default();
        self.ledger = Ledger::default();
        self.gap_told = false;
        self.throne = ThroneSeen::default();
    }

    /// Remember that `kind` happened at `at` (tiles). A repeat of one that
    /// is still showing nearby only keeps it alive.
    pub fn note(&mut self, kind: AlertKind, at: Vec2, tick: u32) {
        let near = |n: &Note| n.at.distance(at) <= NOTE_MERGE_TILES;
        // An ambush explains the losses it causes.
        if kind == AlertKind::Attack
            && let Some(n) = self
                .notes
                .iter_mut()
                .find(|n| n.kind == AlertKind::Ambush && near(n))
        {
            n.last = tick;
            return;
        }
        if kind == AlertKind::Ambush {
            self.notes
                .retain(|n| n.kind != AlertKind::Attack || !near(n));
        }
        if let Some(n) = self.notes.iter_mut().find(|n| n.kind == kind && near(n)) {
            n.at = at;
            n.last = tick;
            return;
        }
        if self.notes.len() >= MAX_NOTES {
            // A thing finished gives way to a danger, and never takes one's
            // place.
            let spare = self.notes.iter().position(|n| finished(n.kind));
            if spare.is_none() && finished(kind) {
                return;
            }
            self.notes.remove(spare.unwrap_or(0));
        }
        self.next_note += 1;
        self.notes.push(Note {
            id: self.next_note,
            kind,
            at,
            born: tick,
            last: tick,
        });
    }

    /// Notice your regiments losing men or breaking, and your buildings
    /// struck, from what the simulation told of the last tick (`events`).
    /// Called once a sim tick.
    pub fn watch(&mut self, world: &gc_sim::World, side: PlayerId, events: &[Event]) {
        let tick = world.tick_count();
        // A new side, or a new world (its clock starts over): forget the old.
        if self.watched_side != Some(side) || tick < self.watched_tick {
            self.watched_side = Some(side);
            self.notes.clear();
        }
        self.watched_tick = tick;
        self.under_fire.watch(events, tick);
        self.notes
            .retain(|n| tick.saturating_sub(n.last) <= NOTE_LIFE);
        for e in events {
            // A building of ours under attack points where it stands.
            if let Event::Struck { structure, .. } = *e {
                let ours = (world.structures().and_then(|all| all.get(structure)))
                    .filter(|b| b.owner == side);
                if let Some(b) = ours {
                    let at = crate::buildings::centre_of(b.tile, b.width, b.depth);
                    self.note(AlertKind::Attack, at, tick);
                }
                continue;
            }
            let (regiment, kind) = match *e {
                Event::Losses { regiment, .. } => (regiment, AlertKind::Attack),
                Event::Morale { regiment, from, to } if to.broken() && !from.broken() => {
                    (regiment, AlertKind::Rout)
                }
                _ => continue,
            };
            let Some(r) = world.regiments.get(regiment).filter(|r| r.owner == side) else {
                continue;
            };
            // A regiment already running has its own alert.
            if kind == AlertKind::Attack && r.morale.broken() {
                continue;
            }
            self.note(kind, from_fx_vec(r.position), tick);
        }
    }

    /// The danger that came most recently, else the thing finished last.
    pub(super) fn latest_note(&self) -> Option<Note> {
        (self.notes.iter())
            .max_by_key(|n| (!finished(n.kind), n.last))
            .copied()
    }
}
