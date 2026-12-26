//! The battle HUD's glue: describe the match to `gc_ui::hud`, and carry out
//! what it reports. Docs: docs/08-ui-ux.md#screen-layout-1080p-reference.

use crate::conquest_card::short_words;
use crate::map_live::MapState;
use crate::{MatchKind, UnitTable, roster};
use gc_platform::logln;
use gc_sim::events::Event;
use gc_sim::formation::GroupOrder;
use gc_sim::gates::GateMode;
use gc_sim::{MoraleState, PlayerId, RegimentHandle, StructureHandle};
use gc_ui::DrawList;
use gc_ui::Icon;
use gc_ui::alerts::{Alert, AlertData, AlertKind};
use gc_ui::conquest::{QUEUE_SLOTS, QueueItem, StructurePanel, TipLine, TipsCard, TopBar, Tuning};
use gc_ui::hero::{HeroAbility, HeroPanel};
use gc_ui::hud::{
    Card, CardState, DeployStatus, GRID_SLOTS, GridSlot, HERO_SLOT_FIRST, HandOverButton,
    HelpScroll, HoverCard, Hud, HudData, HudEvent, HudInput, MapRing, MinimapData, Selection,
    ShapeChip, SlotState, Stats, StatusStrip,
};
use gc_ui::match_kit::{KitData, PauseBanner, PingMark, VoteBanner, Wheel};
use gc_ui::news::{Feed, NewsEvent, NewsView, Objective};
use gc_ui::orders::{self, Order as UiOrder, Orders, Wait};
use gc_ui::placer::{PlaceLater, PlacePicker, PlaceRow, PlaceSide};
use gc_ui::powers::{POWER_KEYS, PowerButton};
use gc_ui::ui::theme;
use glam::{Vec2, Vec3};

use crate::conquest_card::Action;
use crate::ledger::Ledger;
use crate::objectives::ThroneSeen;
use crate::past::Winding;
use crate::selection;
use crate::standard_ui::regiment_notes;
use crate::tracks::Eyes;
use crate::{Running, from_fx_vec, fx_vec, sounds};
use gc_match::battle::party_name;

/// A plain move to `p`: the units choose their own facing and frontage.
pub fn move_order(p: Vec2) -> GroupOrder {
    GroupOrder {
        target: fx_vec(p),
        facing: None,
        width: None,
        brigade: 0,
    }
}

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

/// Slots of the command grid, row by row (docs/08-ui-ux.md#screen-layout-1080p-reference).
pub const SLOT_MOVE: usize = 0;
pub const SLOT_ATTACK: usize = 1;
/// Advance (A): attack-move. Shares its slot with a hero's first ability,
/// which wins while a hero is shown.
pub const SLOT_ADVANCE: usize = 4;
/// Burn (E): set the woods beside each selected regiment alight.
pub const SLOT_BURN: usize = 2;
/// Hold (S): stand fast, sharing its slot with a hero's ultimate, which
/// wins while a hero is shown; and Run (D).
pub const SLOT_HOLD: usize = 5;
pub const SLOT_RUN: usize = 6;
pub const SLOT_FORMATION: usize = 3;
/// Brace (Z) for spears, Skirmish for regiments that shoot, sharing the
/// slot; and Fall back (V).
pub const SLOT_BRACE: usize = 8;
/// Torches (X): light the selection's torches or put them out.
pub const SLOT_TORCHES: usize = 9;
/// Plant stakes (C), in Conquest.
pub const SLOT_PLANT: usize = 10;
pub const SLOT_FALL_BACK: usize = 11;
/// Where the mouse is for panels that don't have it: off the screen.
const NOWHERE: (i32, i32) = (-1, -1);
const LABELS: [&str; GRID_SLOTS] = [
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
const ICONS: [Icon; GRID_SLOTS] = [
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
const TIPS: [&str; GRID_SLOTS] = [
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

/// The tooltip of the Plant stakes order (Conquest spearmen and archers).
const PLANT_TIP: &str = "Plant stakes: spearmen and archers stand 10 s to hammer a free line of stakes a tile in front. Moving or fighting calls it off.";

/// An alert stays this long (in sim ticks, so a paused game keeps it) after
/// the last time it happened.
const NOTE_LIFE: u32 = 12 * gc_sim::TICKS_PER_SECOND;
/// More quads than one order tab or one veteran's chevrons take.
const MARK_QUADS: usize = 80;
/// ... and is drawn filled for this long after it first happened.
const NOTE_FRESH: u32 = 2 * gc_sim::TICKS_PER_SECOND;
/// Events of one kind this close (in tiles) are one alert.
const NOTE_MERGE_TILES: f32 = 20.0;
const MAX_NOTES: usize = 8;
/// Ping alerts' ids start here, clear of the ordinary alerts' (a click on a
/// ping's edge badge looks at the ping).
const PING_ALERT_BASE: u32 = 1 << 20;
/// A ping's edge badge is drawn filled for this long (ms).
const PING_FRESH_MS: u64 = 2_000;

/// Something that happened to your side, remembered for a few seconds so an
/// arrow can point at it and Space can jump to it.
#[derive(Clone, Copy, Debug)]
struct Note {
    id: u32,
    kind: AlertKind,
    /// Where, in tiles.
    at: Vec2,
    /// Sim ticks when it first happened and when it last did.
    born: u32,
    last: u32,
}

/// Whether `kind` tells of something finished at home rather than a danger.
fn finished(kind: AlertKind) -> bool {
    matches!(kind, AlertKind::Built | AlertKind::Trained)
}

#[derive(Clone, Copy)]
struct Readout {
    tick: u32,
    side: PlayerId,
    top: TopBar,
    idle_workers: Option<u32>,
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
    hud: Hud,
    pub draw: DrawList,
    /// Mouse events collected since the last frame (position is filled in
    /// when the HUD runs).
    input: HudInput,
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
    tips_open: bool,
    /// The Conquest card's slot names and prices, kept for their room.
    card_labels: [String; GRID_SLOTS],
    card_details: [String; GRID_SLOTS],
    card_tips: [String; GRID_SLOTS],
    /// The faction power buttons' names and second lines, likewise.
    power_names: [String; POWER_KEYS.len()],
    power_details: [String; POWER_KEYS.len()],
    /// A button went down on the bar (or the minimap drag), so its release
    /// is the bar's, wherever the mouse is by then.
    left_held: bool,
    right_held: bool,
    /// Indices of the selected regiments, sorted; scratch for each frame.
    picked: Vec<u32>,
    /// The plates over regiments, likewise.
    plates: Vec<gc_ui::plates::Plate>,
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
    drop_told: bool,
    /// Conquest's top bar and idle-worker count, and the tick and side
    /// they were read for: they only change on a tick.
    readout: Option<Readout>,
    /// Your regiment the mouse rests on, whose route shows like a selected
    /// one's.
    pub hover_own: Option<gc_sim::RegimentHandle>,
    cards: Vec<Card>,
    view: Vec<[f32; 2]>,
    events: Vec<HudEvent>,
    notes: Vec<Note>,
    next_note: u32,
    /// Whose regiments `notes` are about.
    watched_side: Option<PlayerId>,
    /// The tick the events were last read at.
    watched_tick: u32,
    alerts: Vec<Alert>,
    /// Dev preview of the hero panel (Shift+H); there are no heroes yet.
    hero_preview: bool,
    /// The Marshal's Scroll is open (H, F1 or the Help button).
    help: bool,
    /// The Place panel is open (the Place button, or B in the sandbox).
    pub placer: bool,
    /// The Place panel's tab: 0 the Field types, 1 all factions (the roster).
    pub place_tab: u8,
    /// The faction chip chosen on the roster tab, an index into
    /// `gc_ai::Faction::ALL`.
    pub place_faction: u8,
    /// The Place panel's rows for the tab, faction and table showing, built
    /// once ([`Running::place_body`]).
    place_body: std::cell::RefCell<Option<std::rc::Rc<PlaceBody>>>,
}

/// Seconds after a first click on Execute that a second one confirms it.
const EXECUTE_CONFIRM_SECONDS: f32 = 3.0;

/// An attack's ring on the minimap grows and fades this often.
const RING_BEAT_MS: u64 = 1200;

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
    fn latest_note(&self) -> Option<Note> {
        (self.notes.iter())
            .max_by_key(|n| (!finished(n.kind), n.last))
            .copied()
    }
}

/// Hand a frame of UI quads to the renderer.
pub fn upload_ui(
    renderer: &mut gc_render::Renderer,
    buf: &mut Vec<gc_render::UiQuad>,
    draw: &DrawList,
    scale: f32,
) {
    buf.clear();
    if crate::dev_views::bare() {
        renderer.set_ui(buf, scale);
        return;
    }
    if let Some(picture) = &draw.live {
        renderer.set_ui_picture(picture.id, &picture.rgba);
    }
    buf.extend(draw.quads.iter().map(|q| gc_render::UiQuad {
        pos: q.pos,
        size: q.size,
        glyph: q.glyph,
        color: q.color,
    }));
    renderer.set_ui(buf, scale);
}

/// What building `s` tunes now, if it is a tuning building.
pub(crate) fn tuning_of(
    world: &gc_sim::World,
    table: &crate::buildings::Table,
    s: &gc_sim::StructureView,
) -> Option<Tuning> {
    let (resource, _) = table.stats.get(usize::from(s.building))?.tunes?;
    let economy = world.economy()?;
    let (mut nodes, mut harmony) = (0usize, 0);
    for n in (economy.nodes()).filter(|n| n.tuner == Some(s.handle)) {
        nodes += 1;
        harmony = harmony.max(n.harmony);
    }
    Some(Tuning {
        vein: resource == gc_sim::Resource::Marrow,
        nodes: nodes.min(usize::from(u8::MAX)) as u8,
        per_minute: economy.tuned_per_minute(s.handle),
        harmony,
    })
}

// The top bar's Resonance meter tops out where the simulation's does.
const _: () = assert!(gc_ui::conquest::RESONANCE_FULL == gc_sim::chords::MAX_RESONANCE);
// So does its Honor meter.
const _: () = assert!(gc_ui::conquest::HONOR_FULL == gc_sim::honor::MAX_HONOR);
// And its Tithe meter.
const _: () = assert!(gc_ui::conquest::TITHE_FULL == gc_sim::tithe::MAX_TITHE);

impl Running {
    /// The mode, for the top bar's status strip.
    fn mode_label(&self) -> &'static str {
        if self.watching.is_some() {
            "Replay"
        } else if self.battle.is_none() && self.online.is_none() {
            "Sandbox"
        } else if self.world.siege_view().is_some() {
            "Siege"
        } else if self.conquest_match() {
            "Conquest"
        } else {
            "Field Battle"
        }
    }

    /// Open or close the Marshal's Scroll.
    pub fn toggle_help(&mut self) {
        self.hud.help = !self.hud.help;
        self.sandbox.dirty = true;
    }

    /// F1: closes the scroll if it is open, else the next idle worker while
    /// there is one, else opens the scroll.
    pub fn f1_key(&mut self) {
        // With the scroll open, F1 closes it like the scroll's own hint says.
        let idle = !self.hud.help
            && self.conquest_match()
            && self.watching.is_none()
            && self.idle_workers(self.sandbox.side).next().is_some();
        if idle {
            self.next_idle_worker();
        } else {
            self.toggle_help();
        }
    }

    /// The selected regiments as one panel: the banner's name, numbers
    /// and picture. `None` with nothing selected.
    fn selection_info(&self, side: PlayerId) -> Option<(String, Selection<'static>)> {
        let mut n = 0u16;
        let (mut models, mut max_models, mut morale) = (0u32, 0u32, 0u32);
        let (mut hp, mut breakable) = ((0u32, 0u32), 0u32);
        let (mut break_at, mut rank) = (0, 0);
        let mut state = CardState::Steady;
        let (mut unit, mut same, mut icon, mut same_icon) = (None, true, Icon::Sword, true);
        let mut color = crate::color_of(&self.parties, side);
        let mut ground = "";
        let mut stats_chips = None;
        let (mut general, mut first) = (false, None);
        let (mut orders, mut why, mut queued) = (Orders::None, 0u16, 0u8);
        let led = self
            .world
            .generals()
            .find(|g| g.party == side && g.fell.is_none())
            .map(|g| g.regiment);
        for h in self.focused() {
            let Some(r) = self.world.regiments.get(h).filter(|r| r.owner == side) else {
                continue;
            };
            let stats = &self.units.stats[r.unit as usize];
            let this = troop_icon(stats);
            if n == 0 {
                (unit, icon, first) = (Some(r.unit), this, Some(h));
                color = crate::color_of(&self.parties, r.owner);
                ground = standing_word(&self.world, &r);
            } else {
                // Shown only when every selected regiment shares it.
                if standing_word(&self.world, &r) != ground {
                    ground = "";
                }
                same &= unit == Some(r.unit);
                same_icon &= icon == this;
            }
            if let Some(f) = self.world.regiments.feedback(h) {
                orders = orders.with(Orders::One(
                    order_shown(&self.world, h, f.doing),
                    f.waiting.map(wait_of),
                ));
                // The reasons of those who waver, together.
                if r.morale != MoraleState::Steady {
                    why |= f.why;
                }
            }
            queued = r.queued;
            n += 1;
            general |= led == Some(h);
            models += u32::from(r.models);
            max_models += u32::from(stats.models);
            let (left, full) = health(&self.world, h);
            hp = (hp.0 + left, hp.1 + full);
            // Those that never break have no morale to average in.
            if !never_routs(&self.world, &self.units.stats, h) {
                morale += u32::from(r.morale_points);
                breakable += 1;
            }
            (break_at, rank) = (r.break_at, r.rank);
            let tenths = |v| (crate::fx_to_f32(v) * 10.0).round() as i32;
            let speed = tenths(stats.speed);
            stats_chips = Some(Stats {
                attack: u16::from(stats.melee_attack),
                damage_more: (gc_sim::veterancy::rank_damage_percent(r.rank) - 100) as u16,
                defence: i32::from(stats.melee_defence),
                defence_more: stats.melee_defence_in(r.formation, true, r.still)
                    - i32::from(stats.melee_defence),
                range: tenths(stats.range),
                speed,
                speed_more: speed * (r.formation.pace_percent() - 100) / 100,
            });
            // The worst of them: routing over wavering over steady.
            state = state.max(card_state(r.morale));
        }
        if n == 0 {
            return None;
        }
        let name = match unit {
            Some(u) if same => self.units.name(u).to_string(),
            _ => format!("{n} regiments"),
        };
        let name = if self.focused_type().is_some() {
            format!("{name} ({n} of {})", self.selected.regiments().len())
        } else {
            name
        };
        let selection = Selection {
            name: "",
            color,
            icon: if same_icon { icon } else { Icon::Flag },
            picture: unit.filter(|_| same).and_then(|u| self.units.picture(u)),
            regiments: n,
            models,
            max_models,
            hp,
            morale: (morale / breakable.max(1)) as u8,
            never_routs: breakable == 0,
            break_at: if n == 1 { break_at } else { 0 },
            rank: if n == 1 { rank } else { 0 },
            state,
            formation: match self.selection_formation() {
                Some(Some(f)) => f.name(),
                _ => "",
            },
            ground,
            general,
            mercenary: first.filter(|_| n == 1).and_then(|h| self.mercenary_of(h)),
            orders,
            // A queue is shown for one regiment only.
            queued: if n == 1 { queued } else { 0 },
            why,
            shapes: &[],
            stats: stats_chips.filter(|_| n == 1),
            abilities: unit
                .filter(|_| n == 1)
                .map_or(&[], |u| abilities_of(self.units.name(u))),
            // Filled in where the panel is built, which holds the line.
            research: "",
            notes: &[],
        };
        Some((name, selection))
    }

    /// `side`'s idle workers. A worker that only builds (the Choir's Tuner)
    /// has nothing to gather, so standing about is not idling.
    pub(crate) fn idle_workers(
        &self,
        side: PlayerId,
    ) -> impl Iterator<Item = gc_sim::RegimentHandle> + '_ {
        (self.world.idle_workers(side)).filter(|&h| !self.world.builds_only(h))
    }

    /// Whether the mouse may rest on something in the world for a card or
    /// tooltip: a match is on, nothing is over it, and no drag, placing or
    /// menu has hold of it.
    fn can_hover_world(&self) -> bool {
        self.match_started
            && !self.menu_open
            && self.input.cursor.is_some()
            && self.input.left_down.is_none()
            && !self.sandbox.placing
            && !self.hud_wants_mouse()
    }

    /// The creep camp or dropped item under the mouse, for its tooltip: a
    /// name for the thing (a new one restarts the delay), its title and its
    /// lines. Items only where the viewer sees; camps are known from the
    /// start.
    fn camp_or_item_under_cursor(&self) -> Option<(u64, String, Vec<String>)> {
        const CAMP: u64 = 1 << 63;
        const ITEM: u64 = 1 << 62;
        const HAMLET: u64 = 1 << 61;
        const HOLDING: u64 = 1 << 55;
        const SITE: u64 = 1 << 60;
        const TITAN: u64 = 1 << 59;
        const LAST_SEEN: u64 = 1 << 57;
        const STANDARD: u64 = 1 << 58;
        const VILLAGER: u64 = 1 << 56;
        const PLEA: u64 = 1 << 52;
        if !self.can_hover_world() {
            return None;
        }
        let p = self.ground_under_cursor()?;
        let items: Vec<_> = self.world.items_on_ground().collect();
        let seen = |at: Vec2| {
            self.reveal_all
                || self
                    .fog
                    .sees_tile((at.x.floor() as i32, at.y.floor() as i32))
        };
        let item = crate::camp_marks::nearest(
            items
                .iter()
                .enumerate()
                .map(|(i, d)| (i, crate::from_fx_vec(d.at)))
                .filter(|&(_, at)| seen(at)),
            p,
            crate::camp_marks::HOVER_TILES,
        );
        if let Some(i) = item {
            let d = items[i];
            let (title, lines) = crate::camp_marks::item_tip(d.item)?;
            let at = crate::from_fx_vec(d.at);
            return Some((
                ITEM | u64::from(d.item) << 32 | (at.x as u64) << 16 | at.y as u64,
                title,
                lines,
            ));
        }
        if let Some((id, title, lines)) = self.last_seen_tip(p) {
            return Some((LAST_SEEN | u64::from(id), title, lines));
        }
        if let Some((k, title, lines)) = self.holding_tip(p) {
            return Some((HOLDING | k as u64, title, lines));
        }
        if let Some((id, name, lines)) = self.villager_tip(p) {
            return Some((VILLAGER | id, name, lines));
        }
        if let Some((title, lines)) = self.plea_tip(p) {
            return Some((PLEA, title, lines));
        }
        if let Some(k) = crate::hamlet_marks::hamlet_at(self.hamlet_memory.marks(), p) {
            let (title, lines) = self.hamlet_tip(k)?;
            return Some((HAMLET | k as u64, title, lines));
        }
        let site = self.site_at(p);
        if let Some(k) = site
            && let Some((title, lines)) = self.site_tip(k)
        {
            return Some((SITE | k as u64, title, lines));
        }
        if let Some((id, title, lines)) = self.titan_tip_at(p) {
            return Some((TITAN | id, title, lines));
        }
        if let Some((id, title, lines)) = self.standard_tip_at(p) {
            return Some((STANDARD | id, title, lines));
        }
        if let Some(tip) = self.node_tip(p, &seen) {
            return Some(tip);
        }
        let camps = self.camp_memory.views();
        let i = crate::camp_marks::camp_at(camps, p)?;
        let c = camps[i];
        let master = c
            .master
            .and_then(|m| self.parties.get(usize::from(m)))
            .map(|party| party.name.as_str());
        let (title, mut lines) = crate::camp_marks::camp_tip(&c, master);
        // A relic barrow's site has no tooltip of its own: its camp's says
        // what it is.
        let barrow = site.and_then(|k| self.world.sites().get(k));
        if barrow.is_some_and(|s| s.setup.kind == gc_sim::sites::SiteKind::Barrow) {
            lines.push(crate::site_marks::barrow_line().to_string());
        }
        Some((CAMP | i as u64, title, lines))
    }

    /// The seep or vein at `p`: what it is, what it gives and how to get it.
    fn node_tip(&self, p: Vec2, seen: &dyn Fn(Vec2) -> bool) -> Option<(u64, String, Vec<String>)> {
        const NODE: u64 = 1 << 54;
        const REACH: f32 = 2.5;
        let n = (self.world.economy()?.nodes())
            .filter(|n| seen(crate::from_fx_vec(n.at)))
            .find(|n| crate::from_fx_vec(n.at).distance(p) < REACH)?;
        let (title, for_what) = match (n.resource, n.temporary) {
            (gc_sim::Resource::Grub, true) => {
                ("Spilled Grub", "Grub pays for everything you build.")
            }
            (gc_sim::Resource::Grub, _) => ("Grub seep", "Grub pays for everything you build."),
            (gc_sim::Resource::Marrow, _) => (
                "Marrow vein",
                "Marrow pays for tiers, elite troops, heroes and research.",
            ),
        };
        let left = match n.left {
            0 => "Nearly dry: only dregs are left".to_string(),
            left => format!("{left} of {} left, {} at work", n.full, n.workers),
        };
        let mut lines = vec![for_what.to_string(), left];
        if self.idle_workers(self.sandbox.side).next().is_some() {
            lines.push("Select workers and right-click it to gather".to_string());
        }
        Some((NODE | u64::from(n.index), title.to_string(), lines))
    }

    /// The tracks on the ground under the mouse, for their tooltip: the
    /// last thing asked, after regiments, buildings and everything else.
    fn tracks_under_cursor(&self) -> Option<(u64, String, Vec<String>)> {
        const TRACKS: u64 = 1 << 53;
        if !self.can_hover_world()
            || self.hud.armed.is_some()
            || self.pick_building(|_| true).is_some()
        {
            return None;
        }
        let p = self.ground_under_cursor()?;
        let tile = (p.x.floor() as i32, p.y.floor() as i32);
        let eyes = Eyes::new(&self.world, &self.fog, self.sandbox.side, self.reveal_all);
        let (title, lines) =
            (self.tracks).tip(tile, self.world.tick_count(), |tile| eyes.see(tile))?;
        let id = TRACKS | (tile.1 as u64) << 16 | tile.0 as u64;
        Some((id, title, lines))
    }

    /// The regiment in the world the mouse is over, and whether it is an
    /// enemy's: a visible enemy block first, else one of yours. `None` over
    /// the HUD, while dragging a box, or off the window.
    fn world_hover(&self) -> Option<(gc_sim::RegimentHandle, bool)> {
        if !self.can_hover_world() {
            return None;
        }
        let side = self.sandbox.side;
        // A block that holds the cursor wins, yours or not; only then the
        // looser pickers.
        let under = self.regiment_containing_cursor();
        let enemy_of = |h: gc_sim::RegimentHandle| {
            // A hamlet's guards are no enemy while it is not Hostile.
            (self.world.regiments.get(h))
                .is_some_and(|r| self.world.stances().fights(side, 0, r.owner, r.band))
        };
        if let Some(h) = under {
            return Some((h, enemy_of(h)));
        }
        (self.enemy_under_cursor().map(|h| (h, enemy_of(h))))
            .or_else(|| self.own_regiment_at_cursor(4.0).map(|h| (h, false)))
    }

    /// The screen in UI pixels, as the menus see it.
    pub fn ui_screen(&self) -> ((i32, i32), f32) {
        let scale = self.ui_scale();
        let size = self.window.inner_size();
        let screen = (
            (size.width as f32 / scale) as i32,
            (size.height as f32 / scale) as i32,
        );
        (screen, scale)
    }

    /// The cursor in UI pixels; off-screen when the mouse has left the window.
    pub fn ui_cursor(&self) -> (i32, i32) {
        let scale = self.ui_scale();
        self.input.cursor.map_or(NOWHERE, |c| {
            ((c.x as f32 / scale) as i32, (c.y as f32 / scale) as i32)
        })
    }

    /// Whether the HUD is drawn this frame (rather than the guide, the
    /// menu or nothing).
    pub fn hud_drawn(&self) -> bool {
        self.guide.is_none()
            && !self.report_up()
            && !self.menu_open
            && self.match_started
            && self.showroom.is_none()
            // First person with the mouse grabbed draws its own screen.
            && !self.look_grabbed
    }

    /// The islands that stand whatever is selected, as shares of the window,
    /// for leaving out what is under them; none when the HUD is not drawn.
    /// (The tray may go before this frame is drawn.)
    pub(crate) fn sure_islands(&self) -> Vec<[f32; 4]> {
        if self.scroll_covers() {
            return vec![[0.0, 0.0, 1.0, 1.0]];
        }
        if !self.hud_drawn() {
            return Vec::new();
        }
        let ((w, h), _) = self.ui_screen();
        let layout = gc_ui::hud::HudLayout::new((w, h));
        [layout.map_island, layout.grid_island]
            .map(|r| {
                let [w, h] = [w.max(1) as f32, h.max(1) as f32];
                [
                    r.x as f32 / w,
                    r.y as f32 / h,
                    r.right() as f32 / w,
                    r.bottom() as f32 / h,
                ]
            })
            .to_vec()
    }

    /// Whether a mouse click now belongs to the HUD, not the battlefield.
    pub fn hud_wants_mouse(&self) -> bool {
        self.match_started
            && !self.menu_open
            && self.hud.wants(self.ui_screen().0, self.ui_cursor())
    }

    /// Draw the HUD over the battle and carry out what was clicked.
    pub fn run_hud(&mut self) {
        let (screen, scale) = self.ui_screen();
        let cursor = self.ui_cursor();
        let side = self.sandbox.side;
        let map = self.heightmap.tiles as f32;
        self.selected
            .retain(|&h| self.world.regiments.get(h).is_some());
        self.drop_stale_power();
        self.drop_stale_cast();
        // A building stays selected while it stands and is ours.
        let structures = self.world.structures();
        self.selected
            .retain_structures(|&h| structures.and_then(|s| s.owner(h)) == Some(side));
        let tick = self.world.tick_count();
        if self
            .hud
            .readout
            .is_none_or(|r| (r.tick, r.side) != (tick, side))
        {
            // Workers are Conquest's own, and a replay gives nobody orders.
            let workers = self.conquest_match() && self.watching.is_none();
            self.hud.readout = self.top_bar().map(|top| Readout {
                tick,
                side,
                top,
                idle_workers: workers.then(|| self.idle_workers(side).count() as u32),
            });
        }

        // The hamlet panel closes when the selection changes under it.
        self.tend_parley();
        self.tend_rob();
        self.tend_company();
        let now_ms = self.now_ms();
        let hover = self.world_hover();
        // Not a regiment, then maybe a creep camp or an item.
        let thing = if hover.is_none() {
            self.camp_or_item_under_cursor()
                .or_else(|| self.tracks_under_cursor())
        } else {
            None
        };
        self.hud.hover_own = hover
            .filter(|&(_, enemy)| !enemy)
            .map(|(h, _)| h)
            .filter(|&h| {
                (self.world.regiments.get(h)).is_some_and(|r| r.owner == self.sandbox.side)
            });
        // A replay shows what happened to nobody in particular.
        if self.watching.is_some() {
            self.hud.notes.clear();
        }
        let picked_structure = self.picked_structure();
        let focused = self.focused();
        if self.conquest_match() && !focused.iter().any(|&h| self.is_worker(h)) {
            self.set_build_menu(false);
            if matches!(
                self.hud.armed,
                Some(Armed::Clear | Armed::Fell | Armed::Dump)
            ) {
                self.hud.armed = None;
            }
        }
        // The parley panel, and its four buttons' answers.
        self.refresh_parley();
        let parley_open = self.parley.as_ref().map(|p| p.hamlet);
        let mut card_labels = std::mem::take(&mut self.hud.card_labels);
        let mut card_details = std::mem::take(&mut self.hud.card_details);
        let mut card_tips = std::mem::take(&mut self.hud.card_tips);
        let mut card_held = Default::default();
        let card = (self.conquest_card()).map(|c| {
            let states = self.describe_card(
                &c,
                &mut card_labels,
                &mut card_details,
                &mut card_tips,
                &mut card_held,
            );
            (c, states)
        });
        let mut power_names = std::mem::take(&mut self.hud.power_names);
        let mut power_details = std::mem::take(&mut self.hud.power_details);
        let (power_states, powers_shown) =
            self.describe_powers(&mut power_names, &mut power_details);
        let camera = self.active_camera();
        let (view_proj, plane) = (camera.view_proj(), camera.ground_plane());

        // The rubber band of a left-drag that will box select on release
        // (not one that places, builds or carries out an armed order).
        let band = self
            .selection_box()
            .filter(|_| {
                (self.hud.armed.is_none() || self.hud_wants_mouse())
                    && !self.sandbox.placing
                    && !self.sandbox.building_tool
            })
            .map(|(lo, hi)| {
                let (x0, y0) = ((lo.x / scale) as i32, (lo.y / scale) as i32);
                let (x1, y1) = ((hi.x / scale) as i32, (hi.y / scale) as i32);
                gc_ui::Rect::new(x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
            });

        let narrowed = self.focused_type().is_some();
        let group_tabs = self.group_tabs();
        let army_button = self.army_offered();
        let selection = (!self.selected.regiments().is_empty())
            .then(|| self.selection_info(side))
            .flatten();
        // Army shapes to choose from (the tray shows them for two or more
        // regiments); none for a replay, which plays its recorded orders.
        let shape_chips: Vec<ShapeChip> = if self.watching.is_none() && selection.is_some() {
            let on = self.army_shapes.choice;
            (self.army_shapes.chips().into_iter())
                .map(|c| ShapeChip {
                    label: c.label(),
                    tip: c.tip(),
                    on: c == on,
                })
                .collect()
        } else {
            Vec::new()
        };
        let handover = self.handover_text(side);
        let ransom = self.ransom_text(side);
        let (recruit, execute) = self.captor_texts(side);
        let dismiss = self.dismiss_text(side);
        let beacon = self.beacon_button();
        // The online match kit: the pause and the team's surrender vote as
        // the host tells them, the live pings and where they are on screen.
        let in_net_match = self.online.as_ref().is_some_and(|o| o.ended.is_none());
        let (hold, vote, pauses_left, catch_up) = if in_net_match {
            let lan = self.menu.network();
            let catch_up =
                (lan.rejoin_progress()).map(|(done, total)| gc_ui::match_kit::CatchUpBanner {
                    rejoining: true,
                    done,
                    total,
                });
            (
                lan.hold(),
                lan.surrender_vote(),
                lan.pauses_left(),
                catch_up,
            )
        } else {
            let winding = (self.watching.as_ref()).and_then(|w| w.winding.as_ref());
            (None, None, None, winding.map(Winding::banner))
        };
        self.draw_map(parley_open);
        self.talk.tidy_pings(now_ms);
        let ping_ground = |p: &crate::talk::LivePing| {
            Vec3::new(p.at[0], self.heightmap.height_at(p.at[0], p.at[1]), p.at[1])
        };
        let ping_marks: Vec<PingMark> = (self.talk.pings.iter())
            .map(|p| PingMark {
                id: p.id,
                from: &p.from,
                color: p.color,
                choice: p.choice,
                at_tiles: p.at,
                at_screen: project_ahead(view_proj, ping_ground(p), screen),
                age_ms: now_ms.saturating_sub(p.born_ms),
            })
            .collect();
        let ping_alerts: Vec<Alert> = (self.talk.pings.iter())
            .map(|p| Alert {
                id: PING_ALERT_BASE + p.id,
                kind: AlertKind::Ping,
                at: project(view_proj, ping_ground(p), screen),
                fresh: now_ms.saturating_sub(p.born_ms) <= PING_FRESH_MS,
            })
            .collect();
        let vote_banner = vote.as_ref().map(|v| VoteBanner {
            by: &v.by,
            yes: v.yes,
            needed: v.needed,
            secs: v.left.as_secs_f32().ceil() as u32,
            voted: v.voted,
        });
        let voting = vote_banner.is_some();
        let field = gc_ui::hud::HudLayout::new(screen).field;
        // The world shows down to the screen's foot, between the islands:
        // what stands over regiments may stand there too.
        let open = gc_ui::Rect::new(field.x, field.y, field.w, screen.1 - field.y);
        let pause_banner = hold.as_ref().map(|h| PauseBanner {
            who: &h.who,
            secs: h.left.as_secs_f32().ceil() as u32,
            can_resume: h.can_resume,
            pauses_left,
        });
        let wheel = self.talk.ping_press.map(|p| Wheel {
            press: p.screen,
            mouse: cursor,
            screen_h: screen.1,
        });
        let help_notes = if self.hud.help {
            self.help_notes()
        } else {
            Vec::new()
        };
        let place = self.place_text();
        let place_view = place.as_ref().map(PlaceText::view);
        let placing = self.sandbox.placing && !self.sandbox.building_tool;
        let mode = self.mode_label();
        let sandbox_tools = self.sandbox_tools();
        let side_name = party_name(&self.parties, side);
        let speed = format!("{}x", crate::SPEEDS[self.speed]);
        let gauge = self.river_watch.chip();
        let sky = sky_word(&self.world, gauge);
        let season = season_word(&self.world);
        let net = self.net_chip();
        let status = StatusStrip {
            net: net.as_ref().map(|(text, color)| (text.as_str(), *color)),
            mode,
            side: &side_name,
            side_color: crate::color_of(&self.parties, side),
            speed: &speed,
            paused: self.paused,
            clock_secs: Some(tick / gc_sim::TICKS_PER_SECOND),
            sky: &sky,
            season,
        };
        let conquest = self.conquest_match();
        let plantable = conquest && !self.plantable().is_empty();
        // One thing over a regiment: its plate, or else (where the setting
        // gives it none) the order tab over a selected banner, where the
        // field has room, and veterans' chevrons (above the tab).
        let mut picked = std::mem::take(&mut self.hud.picked);
        picked.clear();
        picked.extend(self.selected.regiments().iter().map(|h| h.index));
        picked.sort_unstable();
        let mut plates = std::mem::take(&mut self.hud.plates);
        let hovered = hover.map(|(h, _)| h);
        self.unit_plates(view_proj, screen, open, hovered, &picked, &mut plates);
        self.last_seen_plates(view_proj, screen, open, &mut plates);
        self.hud.picked = picked;
        let bare =
            |h: gc_sim::RegimentHandle| plates.binary_search_by_key(&h.index, |p| p.id).is_err();
        let mut tabs: Vec<(gc_sim::RegimentHandle, gc_ui::Rect, UiOrder)> = Vec::new();
        let mut chevrons: Vec<([i32; 2], u8)> = Vec::new();
        if self.ride.is_none() {
            for &h in self.selected.regiments().iter().filter(|&&h| bare(h)) {
                let (Some(r), Some(f)) = (
                    self.world.regiments.get(h),
                    self.world.regiments.feedback(h),
                ) else {
                    continue;
                };
                let Some([x, y]) = project_ahead(view_proj, self.banner_top(&r), screen) else {
                    continue;
                };
                let tab = gc_ui::Rect::new(x as i32 - 9, y as i32 - 18, 18, 18);
                if open.intersect(tab) == Some(tab) {
                    tabs.push((h, tab, order_shown(&self.world, h, f.doing)));
                }
            }
            for r in self.world.regiments.iter() {
                if r.rank == 0
                    || !bare(r.handle)
                    || !(r.owner == side || self.reveal_all || self.world.sees(side, r.handle))
                {
                    continue;
                }
                let Some([x, y]) = project_ahead(view_proj, self.banner_top(&r), screen) else {
                    continue;
                };
                let bottom = tabs
                    .iter()
                    .find(|t| t.0 == r.handle)
                    .map_or(y as i32, |t| t.1.y - 2);
                let stack = gc_ui::Rect::new(
                    x as i32 - 7,
                    bottom - 5 * i32::from(r.rank),
                    15,
                    5 * i32::from(r.rank) + 1,
                );
                if open.intersect(stack) == Some(stack) {
                    chevrons.push(([x as i32, bottom], r.rank));
                }
            }
        }
        let bubbles = self.bubbles(view_proj, self.view_focus().0, screen);
        let ability_tips = self.hero_selected().map(|h| self.ability_tips(h));
        let rob = self.rob_answer();
        let company = self.company_card();
        let company_title = hover.and_then(|(h, _)| self.company_hover_title(h));
        // A dam of yours: its reservoir lines.
        let dam_lines = self.dam_lines();
        // How far gone the selected wall tile is.
        let wear = picked_structure
            .and_then(|h| self.world.structures()?.get(h))
            .and_then(|s| {
                let own = s.owner == self.sandbox.side;
                let grown = self.buildings.is_grown(s.building);
                crate::wall_hold::wear_words(s.wear, own, grown)
            });
        // What a selected building of yours trains.
        let makes = picked_structure
            .and_then(|h| self.world.structures()?.get(h))
            .filter(|s| s.owner == self.sandbox.side)
            .map(|s| {
                let names: Vec<&str> = (self.trains(s.building))
                    .map(|u| self.units.name(u))
                    .collect();
                names.join(", ")
            })
            .unwrap_or_default();
        // What your selected building studies.
        let studying = self.picked_structure().and_then(|h| {
            let s = self.world.structures()?.get(h)?;
            let (item, percent) = self.studying(h)?;
            (s.owner == self.sandbox.side).then(|| (self.study_title(item), percent))
        });
        // What a lone regiment's side has studied.
        let lone = match self.focused().as_slice() {
            &[h] => self.world.regiments.get(h),
            _ => None,
        };
        let studied = lone
            .filter(|r| r.owner == self.sandbox.side)
            .map(|r| studied_by(&self.world, &self.data, r))
            .unwrap_or_default();
        let lone_notes = lone
            .map(|r| regiment_notes(&self.world, &self.units, &r))
            .unwrap_or_default();
        // The hero that F6 would play from its own eye.
        let playable = (self.hero_selected()).filter(|_| {
            self.menu.settings().hero_view && !self.in_person() && self.watching.is_none()
        });
        let hud = &mut self.hud;
        // A power being aimed needs no selection, unless it shifts one (see
        // `drop_stale_power`).
        if self.selected.regiments().is_empty()
            && !matches!(
                hud.armed,
                Some(Armed::Power(_) | Armed::Rumour(_) | Armed::Council(_))
            )
        {
            hud.armed = None;
        }
        hud.cards.clear();
        let picked = |h: gc_sim::RegimentHandle| hud.picked.binary_search(&h.index).is_ok();
        // The tray shows the selection, or else the group last recalled; a
        // selected building shows its own panel instead.
        let (shown, title): (&[_], _) = match self.last_group_key {
            _ if picked_structure.is_some() => (&[], String::new()),
            _ if !self.selected.regiments().is_empty() => (
                self.selected.regiments(),
                format!("Selected ({})", self.selected.regiments().len()),
            ),
            Some((n, _)) => (
                &self.control_groups[n],
                format!("Group {}", (n + 9) % 10 + 1),
            ),
            None => (&[], String::new()),
        };
        for &h in shown {
            let Some(r) = self.world.regiments.get(h) else {
                continue;
            };
            if r.owner != side {
                continue;
            }
            hud.cards.push(Card {
                id: h.index,
                name: self.units.name(r.unit).to_string(),
                color: crate::color_of(&self.parties, r.owner),
                models: r.models,
                max_models: self.units.stats[r.unit as usize].models,
                hp: health(&self.world, h),
                morale: r.morale_points,
                never_routs: never_routs(&self.world, &self.units.stats, h),
                break_at: r.break_at,
                rank: r.rank,
                state: card_state(r.morale),
                engaged: r.engaged,
                selected: picked(h) && (!narrowed || focused.contains(&h)),
                order: self
                    .world
                    .regiments
                    .feedback(h)
                    .map_or(UiOrder::Holding, |f| order_shown(&self.world, h, f.doing)),
            });
        }
        hud.view.clear();
        // The minimap's outline is the ground the camera in use shows.
        hud.view.extend(view_outline(view_proj, plane, map));

        let hero = if hud.hero_preview {
            Some(preview_hero(crate::color_of(&self.parties, side)))
        } else {
            match focused.as_slice() {
                &[h] => hero_panel(&self.world, h, &self.units.names, |p| {
                    crate::color_of(&self.parties, p)
                })
                .map(|panel| HeroPanel {
                    view: playable == Some(h),
                    ..panel
                }),
                // The hero that fell in first person stays on the panel,
                // with its revive timer, until it stands again.
                [] => self.fx.fallen.and_then(|(player, unit)| {
                    fallen_panel(&self.world, player, unit, &self.units.names, |p| {
                        crate::color_of(&self.parties, p)
                    })
                }),
                _ => None,
            }
        };
        let ability_status: [String; 2] = match &hero {
            Some(h) => h.abilities.map(|a| a.status()),
            None => Default::default(),
        };
        // A replay plays its recorded orders and nobody else's.
        let has_orders = !self.selected.regiments().is_empty() && self.watching.is_none();
        let ready = |on: bool| if on { SlotState::Ready } else { SlotState::Off };
        let mut grid: [GridSlot; GRID_SLOTS] = std::array::from_fn(|i| GridSlot {
            label: LABELS[i],
            icon: ICONS[i],
            tip: TIPS[i],
            ..GridSlot::default()
        });
        grid[SLOT_MOVE].state = ready(has_orders);
        grid[SLOT_ATTACK].state = ready(has_orders);
        grid[SLOT_ADVANCE].state = ready(has_orders);
        grid[SLOT_FORMATION].state = ready(has_orders);
        let has_spears = focused.iter().any(|&h| {
            self.world
                .regiments
                .get(h)
                .is_some_and(|r| self.units.stats[r.unit as usize].reach)
        });
        let has_bows = focused.iter().any(|&h| {
            self.world
                .regiments
                .get(h)
                .is_some_and(|r| self.units.stats[r.unit as usize].can_skirmish())
        });
        grid[SLOT_BRACE].state = ready(has_orders && (has_spears || has_bows));
        if has_bows && !has_spears {
            grid[SLOT_BRACE].label = "Skirmish";
            grid[SLOT_BRACE].icon = Icon::Bow;
        }
        grid[SLOT_HOLD].state = ready(has_orders);
        grid[SLOT_RUN].state = ready(has_orders && !self.world.deploying());
        grid[SLOT_FALL_BACK].state = ready(has_orders);
        grid[SLOT_TORCHES].state = ready(has_orders);
        if conquest {
            let slot = &mut grid[SLOT_PLANT];
            slot.label = "Stakes";
            slot.icon = Icon::Hammer;
            slot.tip = PLANT_TIP;
            slot.state = ready(has_orders && plantable);
        }
        grid[SLOT_BURN].state = ready(has_orders && !self.world.deploying());
        if grid[SLOT_BURN].state == SlotState::Ready && !self.world.weather_lets_fire() {
            grid[SLOT_BURN].state = SlotState::Blocked;
            grid[SLOT_BURN].why = "Too wet to burn: the ground must dry first";
        }
        // A hero's two abilities take the A and S slots (docs/44).
        if let Some(h) = hero
            .as_ref()
            .filter(|h| h.abilities.iter().any(|a| !a.short.is_empty()))
        {
            for (i, a) in h.abilities.iter().enumerate() {
                let slot = &mut grid[HERO_SLOT_FIRST + i];
                slot.label = a.short;
                slot.icon = if i == 1 { Icon::Ultimate } else { Icon::Skill };
                slot.tip = (ability_tips.as_ref())
                    .map_or("A hero ability. Needs a rank to use.", |t| t[i]);
                slot.detail = &ability_status[i];
                slot.state =
                    ready(a.usable() && h.revive_secs.is_none() && self.watching.is_none());
            }
        }
        match hud.armed {
            Some(Armed::Move) => grid[SLOT_MOVE].state = SlotState::Armed,
            Some(Armed::Attack) => grid[SLOT_ATTACK].state = SlotState::Armed,
            Some(Armed::AttackMove) => grid[SLOT_ADVANCE].state = SlotState::Armed,
            Some(Armed::Cast(slot)) => {
                grid[HERO_SLOT_FIRST + usize::from(slot)].state = SlotState::Armed;
            }
            Some(
                Armed::Lay(_)
                | Armed::Wall(..)
                | Armed::Clear
                | Armed::Fell
                | Armed::Dump
                | Armed::Power(_)
                | Armed::Rumour(_)
                | Armed::Council(_),
            )
            | None => {}
        }
        if let Some(Some(f)) = self.shown_formation {
            grid[SLOT_FORMATION].detail = f.name();
        }
        // Conquest's card goes over the battle grid, or takes all of it.
        if let Some((card, states)) = card {
            for (i, slot) in grid.iter_mut().enumerate() {
                if let Some(action) = card.slots[i] {
                    let (icon, look) = card_look(card.slots[i]);
                    // A building's or its upgrade's own blurb, else the fixed line.
                    let blurb = match card.slots[i] {
                        Some(Action::Lay(b) | Action::Upgrade(b)) => {
                            self.blurb_book.get(self.buildings.name(b))
                        }
                        _ => None,
                    };
                    let mut tip = blurb.map_or(look, String::as_str);
                    // What was worked out for this very button comes first.
                    if !card_tips[i].is_empty() {
                        tip = &card_tips[i];
                    }
                    if let Some(Action::Lay(b)) = card.slots[i]
                        && self.buildings.is_wall(b)
                    {
                        tip = if self.buildings.is_bridge(b) {
                            BRIDGE_TIP
                        } else if self.buildings.is_dam(b) {
                            DAM_TIP
                        } else if self.buildings.is_fieldwork(b) {
                            match self.buildings.stats[usize::from(b)].role {
                                gc_sim::structures::Role::Stakes => STAKES_TIP,
                                gc_sim::structures::Role::Bank => BANK_TIP,
                                gc_sim::structures::Role::Channel => CHANNEL_TIP,
                                _ => BARRICADE_TIP,
                            }
                        } else {
                            wall_tip(self.buildings.stats[usize::from(b)].flags)
                        };
                    }
                    if let Some(Action::Lay(b)) = card.slots[i]
                        && self.buildings.is_trap(b)
                    {
                        tip = TRAP_TIP;
                    }
                    if let Some(Action::Upgrade(b)) = card.slots[i]
                        && self.buildings.is_gate(b)
                    {
                        tip = GATEHOUSE_TIP;
                    }
                    let (price, detail) = if action.priced() {
                        (card_details[i].as_str(), "")
                    } else {
                        ("", card_details[i].as_str())
                    };
                    let picture = match action {
                        Action::Lay(b) | Action::Upgrade(b) | Action::RaiseWall(b) => {
                            gc_ui::portraits::cell(self.buildings.name(b))
                        }
                        Action::Train(u) | Action::Evolve(u) => self.units.picture(u),
                        _ => None,
                    };
                    *slot = GridSlot {
                        label: &card_labels[i],
                        detail,
                        price,
                        state: states[i],
                        icon,
                        picture,
                        tip,
                        short: card_held[i].short,
                        lock: card_held[i]
                            .lock
                            .filter(|_| states[i] == SlotState::Blocked),
                        why: &card_held[i].why,
                    };
                } else if card.whole {
                    *slot = GridSlot::default();
                }
            }
        }

        // A button that means nothing for the selection is not shown; a
        // hero's ability that is waiting still is.
        let abilities =
            (hero.as_ref()).is_some_and(|h| h.abilities.iter().any(|a| !a.short.is_empty()));
        for (i, slot) in grid.iter_mut().enumerate() {
            let waiting =
                abilities && (HERO_SLOT_FIRST..HERO_SLOT_FIRST + ability_status.len()).contains(&i);
            if slot.state == SlotState::Off && !waiting {
                *slot = GridSlot::default();
            }
        }

        let power_buttons: [PowerButton; POWER_KEYS.len()] = std::array::from_fn(|i| PowerButton {
            name: &power_names[i],
            detail: &power_details[i],
            state: power_states[i],
        });
        hud.alerts.clear();
        if !hud.notes.is_empty() {
            hud.alerts.extend(hud.notes.iter().map(|n| Alert {
                id: n.id,
                kind: n.kind,
                at: project(view_proj, Vec3::new(n.at.x, plane, n.at.y), screen),
                fresh: tick.saturating_sub(n.born) <= NOTE_FRESH,
            }));
        }
        hud.alerts.extend_from_slice(&ping_alerts);

        // Conquest's own: the stores, the idle workers and the selected building.
        let mut queue = [QueueItem {
            name: "",
            progress: 0,
        }; QUEUE_SLOTS];
        let mut queued = 0;
        if let Some(p) = self.world.production() {
            let buildings = self.selected.structures();
            let lengths: Vec<usize> = buildings.iter().map(|&h| p.queue_of(h).len()).collect();
            for (b, i) in selection::side_by_side(&lengths, QUEUE_SLOTS) {
                let h = buildings[b];
                queue[queued] = QueueItem {
                    name: (self.units.names)
                        .get(usize::from(p.queue_of(h)[i]))
                        .map_or("", String::as_str),
                    progress: self.world.queue_percent(h, i).unwrap_or(0),
                };
                queued += 1;
            }
        }
        let many = self.selected.structures().len();
        let picked_name = picked_structure
            .and_then(|h| self.world.structures()?.get(h))
            .map(|s| match many {
                0 | 1 => self.buildings.name(s.building).to_string(),
                _ => format!("{many} x {}", self.buildings.name(s.building)),
            })
            .unwrap_or_default();
        // Tips: on the building being placed, else on the selected one when
        // its info button is on.
        let laying = match hud.armed {
            Some(Armed::Lay(b) | Armed::Wall(b, _)) => Some(self.buildings.name(b)),
            _ => None,
        };
        let selected = picked_structure
            .and_then(|h| self.world.structures()?.get(h))
            // Tips are for your own buildings.
            .filter(|s| s.owner == self.sandbox.side)
            .map(|s| self.buildings.name(s.building));
        let tips_open = selected
            .filter(|n| self.tip_book.contains_key(*n))
            .map(|_| hud.tips_open);
        let tip_name = laying.or(selected.filter(|_| hud.tips_open));
        let tip_lines: Vec<TipLine> =
            tip_name
                .and_then(|n| self.tip_book.get(n))
                .map_or_else(Vec::new, |tips| {
                    tips.iter()
                        .map(|(icon, text)| TipLine { icon: *icon, text })
                        .collect()
                });
        let structure = picked_structure
            .and_then(|h| self.world.structures()?.get(h))
            .map(|s| {
                let mine = s.owner == self.sandbox.side;
                let mine_up = mine && s.finished();
                StructurePanel {
                    name: &picked_name,
                    color: crate::color_of(&self.parties, s.owner),
                    hp: s.hp,
                    max_hp: s.max_hp,
                    building: (!s.finished()).then_some(s.built_percent),
                    upgrading: s
                        .upgrading
                        .map(|(to, percent)| (self.buildings.name(to), percent)),
                    studying: studying.as_ref().map(|(name, p)| (name.as_str(), *p)),
                    makes: &makes,
                    queue: &queue[..queued],
                    // Your own finished ones only: a foundation grows none, and
                    // an enemy's larvae are not yours to count.
                    larvae: mine_up
                        .then(|| self.world.larvae_in(s.handle))
                        .flatten()
                        .map(|n| (n, gc_sim::larvae::LARVA_CAP)),
                    // Your own finished living buildings regrow on your veins.
                    rooted: mine.then(|| self.world.rooted(s.handle)).flatten(),
                    // Your own finished Choir buildings need a field of power.
                    powered: mine_up.then(|| self.world.powered(s.handle)).flatten(),
                    // Your own finished Resonators and Siphons tune nodes.
                    tuning: mine_up
                        .then(|| tuning_of(&self.world, &self.buildings, &s))
                        .flatten(),
                    // Your own tower told to shoot a regiment first.
                    shooting: mine_up
                        .then(|| self.world.structures()?.focus_of(s.handle))
                        .flatten()
                        .and_then(|h| self.world.regiments.get(h))
                        .map(|r| self.units.name(r.unit)),
                    // Your own gate: how it is set, and whether it is open.
                    gate: mine
                        .then_some(s.gate)
                        .flatten()
                        .map(|m| (crate::conquest_card::gate_line(m), gate_now(s.open))),
                    wear: wear.as_ref().map(|(head, line)| (*head, line.as_str())),
                    dam: dam_lines
                        .as_ref()
                        .filter(|_| mine)
                        .map(|(level, line, note)| gc_ui::conquest::DamPanel {
                            level: *level,
                            line,
                            note: note.as_deref(),
                        }),
                    tips_open,
                }
            });

        let mut input = std::mem::take(&mut hud.input);
        // The open log lies over the HUD: what is under it has no mouse, but
        // a map being dragged keeps it.
        let log_has_mouse =
            hud.news.log_open() && hud.news.wants(cursor) && !hud.hud.dragging_map();
        input.mouse = if log_has_mouse { NOWHERE } else { cursor };
        input.shift = self.input.shift;
        input.alt = self.input.alt;
        input.now_ms = now_ms;
        hud.draw.clear();
        // Drawn first, so the bar and panels stay on top of it.
        if let Some(r) = band {
            hud.draw.rect(r, [120, 255, 140, 36]);
            hud.draw.border(r, 1, [170, 255, 180, 230]);
        }
        let over_field = hud.draw.quads.len();
        // The regiment the mouse rests on: its card, after the delay.
        let hovered = hover.and_then(|(h, _)| self.world.regiments.get(h));
        let hover_studied = hovered
            .map(|r| studied_by(&self.world, &self.data, r))
            .unwrap_or_default();
        let hover_notes = hovered
            .map(|r| regiment_notes(&self.world, &self.units, &r))
            .unwrap_or_default();
        let hover_card = hover.and_then(|(h, enemy)| {
            let r = self.world.regiments.get(h)?;
            let f = self.world.regiments.feedback(h)?;
            let stats = &self.units.stats[r.unit as usize];
            Some(HoverCard {
                id: u64::from(h.index) << 32 | u64::from(h.generation),
                name: company_title.as_deref().unwrap_or(self.units.name(r.unit)),
                enemy,
                models: r.models,
                max_models: stats.models,
                hp: health(&self.world, h),
                never_routs: never_routs(&self.world, &self.units.stats, h),
                order: order_shown(&self.world, h, f.doing),
                waiting: f.waiting.map(wait_of),
                queued: r.queued,
                state: card_state(r.morale),
                why: f.why,
                studied: &hover_studied,
                notes: &hover_notes,
            })
        });
        // A hamlet's parley buttons go over the grid's first row.
        let parley = self.parley_cache.as_ref();
        if let Some(c) = parley {
            Running::parley_grid(&c.answers, &mut grid);
        }
        // A lost caravan's Rob button takes the first slot.
        if let Some(a) = &rob {
            Running::rob_grid(a, &mut grid);
        }
        // A company's Hire or Outbid chip takes it too, with its card.
        if let Some((_, a)) = &company {
            Running::rob_grid(a, &mut grid);
        }
        let panel = (parley.and_then(|c| c.panel.as_ref())).or(company.as_ref().map(|c| &c.0));
        if hud.hud.parley.as_ref() != panel {
            hud.hud.parley = panel.cloned();
        }
        hud.hud.bubbles = bubbles;
        hud.events.clear();
        // Attacks going on, as rings on the map.
        let beat = (now_ms % RING_BEAT_MS) as f32 / RING_BEAT_MS as f32;
        let rings: Vec<MapRing> = (hud.notes.iter())
            .filter(|n| matches!(n.kind, AlertKind::Attack | AlertKind::Ambush))
            .filter(|n| tick.saturating_sub(n.last) <= NOTE_FRESH)
            .map(|n| MapRing {
                at: n.at.to_array(),
                color: gc_ui::ui::theme::BAD_INK,
                beat,
            })
            .collect();
        // The tutorial rings a button by what it says.
        let coach_buttons: Vec<String> = match self.coach.tutorial {
            Some(_) => (grid.iter())
                .map(|s| match s.state {
                    SlotState::Off => String::new(),
                    _ => s.label.to_string(),
                })
                .collect(),
            None => Vec::new(),
        };
        let data = HudData {
            groups: gc_ui::group_bar::GroupBar {
                army_button,
                tabs: &group_tabs,
            },
            grid: &grid,
            status,
            selection: selection.as_ref().map(|(name, s)| Selection {
                name,
                shapes: &shape_chips,
                research: &studied,
                notes: &lone_notes,
                ..*s
            }),
            help: hud.help.then_some(HelpScroll {
                notes: &help_notes,
                sandbox_tools,
            }),
            picker: place_view.as_ref().map(|v| v.picker(hud.placer, placing)),
            handover: handover.as_ref().map(|(label, tip, lit)| HandOverButton {
                label,
                tip,
                lit: *lit,
            }),
            ransom: ransom.as_ref().map(|(label, tip, lit)| HandOverButton {
                label,
                tip,
                lit: *lit,
            }),
            recruit: recruit.as_ref().map(|(label, tip, lit)| HandOverButton {
                label,
                tip,
                lit: *lit,
            }),
            execute: execute.as_ref().map(|(label, tip, lit)| HandOverButton {
                label,
                tip,
                lit: *lit,
            }),
            dismiss: dismiss.as_ref().map(|(label, tip, lit)| HandOverButton {
                label,
                tip,
                lit: *lit,
            }),
            beacon: beacon.map(|tip| HandOverButton {
                label: "Light the beacon",
                tip,
                lit: true,
            }),
            hero,
            minimap: MinimapData {
                map_tiles: map,
                picture: hud.map.shown(),
                view: &hud.view,
                rings: &rings,
                large: hud.big_map.then(|| hud.news.banner_foot()),
                armed: matches!(
                    hud.armed,
                    Some(
                        Armed::Move
                            | Armed::Attack
                            | Armed::AttackMove
                            | Armed::Power(_)
                            | Armed::Cast(_)
                            | Armed::Council(_)
                    )
                ),
            },
            cards: &hud.cards,
            structure,
            tips: (!tip_lines.is_empty()).then_some(TipsCard {
                title: tip_name.unwrap_or_default(),
                lines: &tip_lines,
                closable: laying.is_none(),
            }),
            top: hud.readout.map(|r| r.top),
            tray_title: &title,
            powers: &power_buttons[..powers_shown],
            // Nobody deploys in a replay.
            deployment: self
                .world
                .deploy_zone(side)
                .filter(|_| self.watching.is_none())
                .map(|_| DeployStatus {
                    seconds_left: self
                        .world
                        .deploy_ticks_left()
                        .div_ceil(gc_sim::TICKS_PER_SECOND),
                    ready: self.world.deploy_ready(side),
                }),
            alerts: AlertData {
                alerts: &hud.alerts,
                idle_workers: hud.readout.and_then(|r| r.idle_workers),
                news: hud.news.over(),
            },
            kit: KitData {
                map_tiles: map,
                chat: &self.talk.lines,
                chat_box: Some(&self.talk.chat_box).filter(|b| b.is_open()),
                pings: &ping_marks,
                vote: vote_banner,
                pause: pause_banner,
                catch_up,
                wheel,
            },
        };
        hud.hud
            .frame(&mut hud.draw, screen, input, &data, &mut hud.events);
        if let Some((id, title, lines)) = &thing {
            let tip = gc_ui::hud::WorldTip {
                id: *id,
                title,
                lines,
            };
            hud.hud
                .world_tip(&mut hud.draw, screen, cursor, now_ms, &tip);
        } else {
            hud.hud
                .hover_card(&mut hud.draw, screen, cursor, now_ms, hover_card.as_ref());
        }
        self.hud.card_labels = card_labels;
        self.hud.card_details = card_details;
        self.hud.card_tips = card_tips;
        self.hud.power_names = power_names;
        self.hud.power_details = power_details;
        // What to click for a power being aimed, else the ride's way out.
        let hint = (self.power_hint())
            .or_else(|| self.council_hint())
            .or_else(|| self.rumour_hint())
            .or_else(|| self.ride_hint())
            .or_else(|| self.place_hint())
            .or_else(|| self.clearing_hint())
            .or_else(|| self.wall_hint())
            .or_else(|| self.plans_hint())
            .or_else(|| self.man_hint())
            .or_else(|| self.mend_hint())
            .or_else(|| self.climb_hint());
        let hint = hint.map(|text| self.draw_hint(screen, &text, 0));
        let big_map = self.hud.hud.big_map();
        let coach = self.draw_coach(screen, big_map, coach_buttons);
        let hud_has_mouse = !log_has_mouse && self.hud.hud.wants(screen, cursor);
        let council_input = HudInput {
            mouse: if log_has_mouse || hud_has_mouse {
                NOWHERE
            } else {
                cursor
            },
            ..input
        };
        let before = self.hud.draw.quads.len();
        let siege = self.draw_siege_panel(screen, council_input);
        // Under the rest of the HUD (the help, the large map, hover cards),
        // which takes the mouse where it covers the panel.
        self.hud.draw.tuck(before, over_field);
        self.hud.council.draw_tip(&mut self.hud.draw);
        let vote = voting.then(|| gc_ui::match_kit::vote_rects(field).0);
        let mut avoid: Vec<gc_ui::Rect> = self.hud.covered().collect();
        avoid.extend([hint, coach, siege, vote].into_iter().flatten());
        let news_input = HudInput {
            mouse: if hud_has_mouse { NOWHERE } else { cursor },
            ..input
        };
        self.run_news(screen, news_input, &avoid, big_map, over_field);
        // What stands over regiments goes under all of that, in the room it
        // leaves: a crowd loses marks, never a tooltip.
        let draw = &mut self.hud.draw;
        let before = draw.quads.len();
        let room = |draw: &DrawList| gc_ui::draw::MAX_QUADS - draw.quads.len();
        let left = room(draw);
        gc_ui::plates::draw(draw, &mut plates, open, self.hud.hud.islands(), left);
        // Over each selected regiment's banner: what it is doing.
        for &(_, tab, order) in &tabs {
            if room(draw) >= MARK_QUADS {
                orders::draw_tab(draw, tab, order);
            }
        }
        for &([x, y], rank) in &chevrons {
            if room(draw) >= MARK_QUADS {
                // Ink under gold, so they read on grass and sky alike.
                gc_ui::hud::draw_chevrons(draw, x + 1, y + 1, rank, gc_ui::ui::theme::EDGE);
                gc_ui::hud::draw_chevrons(draw, x, y, rank, gc_ui::ui::theme::WELD_HI);
            }
        }
        let marks = draw.tuck(before, 0);
        self.hud.plates = plates;
        // A Siege's title, lower left, clear of the minimap and the
        // button over it.
        let foot = (self.hud.hud.islands().iter())
            .filter(|r| r.x < screen.0 / 3 && r.y > screen.1 / 2)
            .map(|r| r.y)
            .min()
            .unwrap_or(screen.1 * 88 / 100);
        let draw = &mut self.hud.draw;
        let before = draw.quads.len();
        self.titles.draw(draw, screen, foot - 68);
        // Over the plates and under all of the HUD, its tooltips above all.
        draw.tuck(before, marks);
        let asked = self.hud.draw.quads.len() + self.hud.draw.dropped;
        self.hud.quad_peak = self.hud.quad_peak.max(asked);
        if self.hud.draw.dropped > 0 && !self.hud.drop_told {
            self.hud.drop_told = true;
            logln!(
                "grubcraft: the HUD had no room for {} of {asked} quads",
                self.hud.draw.dropped
            );
        }
        upload_ui(
            &mut self.renderer,
            &mut self.ui_quads,
            &self.hud.draw,
            scale,
        );
        // The islands are opaque, down to a pixel past their foot.
        self.renderer.set_covered(
            self.hud
                .hud
                .islands()
                .iter()
                .map(|r| [r.x, r.y, r.right(), r.bottom() + 1].map(|v| v as f32)),
        );

        let events = std::mem::take(&mut self.hud.events);
        for e in &events {
            self.apply_hud_event(*e);
        }
        self.hud.events = events;
    }

    /// Draw the news feed, the banners and the refusal line, under the HUD's
    /// own quads from `over_field` on so that tooltips and cards stay on top
    /// (the open log goes over them), and carry out what was clicked.
    fn run_news(
        &mut self,
        screen: (i32, i32),
        input: HudInput,
        avoid: &[gc_ui::Rect],
        big_map: Option<gc_ui::Rect>,
        over_field: usize,
    ) {
        let objectives = self.objectives();
        self.hear_countdown(&objectives);
        let replay = self.replay_line();
        let view = NewsView {
            screen,
            powers: self.offered_powers().count(),
            avoid,
            big_map,
            objectives: &objectives,
            replay: replay.as_deref(),
        };
        let before = self.hud.draw.quads.len();
        let mut events = Vec::new();
        (self.hud.news).frame(&mut self.hud.draw, input, view, &mut events);
        if !self.hud.news.log_open() {
            self.hud.draw.tuck(before, over_field);
        }
        for e in events {
            match e {
                NewsEvent::Jump([x, z]) => self.look_at(Vec2::new(x, z)),
                NewsEvent::Report => self.open_post_game(),
            }
        }
    }

    /// The sound of a banner's clock coming to 60, 30 and 10 seconds.
    pub(crate) fn hear_countdown(&mut self, objectives: &[Objective]) {
        if self.hud.news.countdown(objectives) && !self.catching_up() {
            self.ui_sound(sounds::UiSound::Countdown);
        }
    }

    /// A line of help, centred just above the bar and the control groups, on
    /// two lines where the window is too narrow for one. `row` 0 is the line
    /// just above the bar, 1 the one above that. Returns where it stands.
    pub(crate) fn draw_hint(&mut self, screen: (i32, i32), text: &str, row: i32) -> gc_ui::Rect {
        use gc_ui::draw::{text_width, wrap};
        let (h, pad) = (gc_ui::draw::LINE_H, 8);
        let lines = wrap(text, 1, screen.0 - 4 * pad);
        let w = lines.iter().map(|l| text_width(l, 1)).max().unwrap_or(0) + 2 * pad;
        let tall = h * lines.len() as i32 + pad;
        let x = (screen.0 - w) / 2;
        let foot = (self.hud.hud.group_bar())
            .filter(|bar| bar.x < x + w && bar.right() > x)
            .map_or(screen.1, |bar| bar.y)
            // Never down among the islands.
            .min(screen.1 - gc_ui::hud::BAR_HEIGHT);
        let panel = gc_ui::Rect::new(x, foot - tall - 2 * pad - row * (h + 3 * pad), w, tall);
        let draw = &mut self.hud.draw;
        draw.shadow(panel, 3);
        draw.boxed(panel, gc_ui::ui::theme::GROUND, 2);
        for (i, line) in lines.iter().enumerate() {
            let y = panel.y + pad / 2 + h * i as i32;
            draw.text(panel.x + pad, y, 1, gc_ui::ui::theme::INK, line);
        }
        panel
    }

    /// The line about the replay on show.
    pub(crate) fn replay_line(&self) -> Option<String> {
        let w = self.watching.as_ref()?;
        let tick = self.world.tick_count();
        let clock = gc_ai::lens::clock;
        let mut line = if w.over(tick) {
            format!(
                "Replay of {}, over at {}. {{Report}}: report, Esc: menu",
                w.title,
                clock(tick)
            )
        } else {
            format!(
                "Replay of {}, {} of {}",
                w.title,
                clock(tick),
                clock(w.replay.ticks)
            )
        };
        if let Some(at) = w.diverged_at {
            line.push_str(&format!(". Plays differently from {} on", clock(at)));
        }
        Some(line)
    }

    /// The top bar's word on the network: the delay orders wait, or that
    /// this machine has fallen out of step.
    fn net_chip(&self) -> Option<(String, gc_ui::Color)> {
        let o = self.online.as_ref().filter(|o| o.ended.is_none())?;
        if o.desync.is_some() {
            return Some(("out of sync".into(), theme::BAD_INK));
        }
        let turns = self.menu.network().input_delay()?;
        let ms = turns * gc_net::TURN.as_millis() as u32;
        let color = match ms {
            0..=150 => theme::GOOD_INK,
            151..=300 => theme::WAVER_INK,
            _ => theme::BAD_INK,
        };
        Some((format!("{ms} ms"), color))
    }

    fn apply_hud_event(&mut self, event: HudEvent) {
        match event {
            HudEvent::Jump([x, z]) => self.look_at(Vec2::new(x, z)),
            HudEvent::Centre(id) => {
                if let Some(p) = self
                    .own_regiment(id)
                    .and_then(|h| self.world.regiments.position(h))
                {
                    self.look_at(from_fx_vec(p));
                }
            }
            HudEvent::Select { id, add } => {
                let Some(h) = self.own_regiment(id) else {
                    return;
                };
                if add {
                    self.selected.toggle(h);
                } else {
                    self.selected.select_only(h);
                }
                self.ui_sound(sounds::UiSound::Select);
            }
            HudEvent::Command(slot) => self.grid_press(slot),
            HudEvent::HeroView => self.toggle_take_command(),
            HudEvent::Group(n) => self.recall_group(n),
            HudEvent::Army => self.select_whole_army(),
            HudEvent::Power(slot) => self.power_press(slot),
            HudEvent::Alert(id) if id >= PING_ALERT_BASE => {
                let ping = (self.talk.pings.iter()).find(|p| PING_ALERT_BASE + p.id == id);
                if let Some([x, z]) = ping.map(|p| p.at) {
                    self.look_at(Vec2::new(x, z));
                }
            }
            HudEvent::SurrenderVote(yes) => self.menu.net().surrender(yes),
            HudEvent::Alert(id) => {
                if let Some(n) = self.hud.notes.iter().find(|n| n.id == id) {
                    self.look_at(n.at);
                }
            }
            HudEvent::IdleWorker => self.next_idle_worker(),
            HudEvent::ToggleHelp => self.toggle_help(),
            HudEvent::ToggleTips => self.hud.tips_open = !self.hud.tips_open,
            HudEvent::OpenGuide => self.open_guide(),
            HudEvent::TogglePlacer => self.toggle_placer(),
            HudEvent::PlaceUnit(i) => self.place_unit(i),
            HudEvent::PlaceSide(i) => self.set_side(i as PlayerId),
            HudEvent::PlaceTab(i) => self.place_tab_to(i),
            HudEvent::PlaceFaction(i) => self.place_faction_to(i),
            HudEvent::ArmyShape(i) => self.pick_army_shape(i),
            HudEvent::HandOver => self.hand_over_next(),
            HudEvent::Ransom => self.ransom_next(),
            HudEvent::Recruit => self.recruit_next(),
            HudEvent::Execute => self.execute_fullest(),
            HudEvent::Dismiss => self.dismiss_selected(),
            HudEvent::LightBeacon => self.light_beacon(),
            // The queue gives back its last regiment, whichever is clicked.
            HudEvent::Unqueue(_) => self.untrain(),
            HudEvent::Ready => {
                self.human_orders.push(gc_sim::PlayerCommand {
                    player: self.sandbox.side,
                    command: gc_sim::Command::Ready,
                });
                self.ui_sound(sounds::UiSound::Select);
            }
            HudEvent::Order([x, z]) => self.map_order(Vec2::new(x, z)),
            HudEvent::MapAim([x, z]) => {
                self.hud.map_aim = Some(Vec2::new(x, z));
                self.finish_armed_order();
                self.hud.map_aim = None;
            }
            HudEvent::MapPing([x, z]) => {
                self.hud.map_aim = Some(Vec2::new(x, z));
                self.begin_ping();
                self.finish_ping();
                self.hud.map_aim = None;
            }
            HudEvent::ToggleBigMap => self.hud.big_map = !self.hud.big_map,
        }
    }

    /// A right click on a map at `at` (tiles): what it means on the ground.
    fn map_order(&mut self, at: Vec2) {
        if self.watching.is_some() || self.selected.is_nothing() {
            return;
        }
        // As on the field, it puts an aimed order down.
        let aimed = self.hud.armed.is_some_and(Armed::put_down_by_right_click);
        self.hud.armed = None;
        if !aimed {
            self.hud.map_aim = Some(at);
            self.right_click_order(None, Some(at));
            self.hud.map_aim = None;
        }
    }

    /// A grid button clicked or its key pressed. Slots whose orders the
    /// simulation doesn't have yet do nothing.
    pub fn grid_press(&mut self, slot: usize) {
        if self.watching.is_some() || self.sandbox.placing || self.card_press(slot) {
            return;
        }
        self.battle_press(slot);
    }

    /// The allies `side` could hand its army to: same team, still in it.
    fn allies_of(&self, side: PlayerId) -> Vec<PlayerId> {
        (0..self.parties.len() as PlayerId)
            .filter(|&p| p != side && !self.world.hostile(side, p) && !self.world.is_out(p))
            .collect()
    }

    /// The Hand over button's label, tooltip and whether the army is with
    /// an ally now; `None` when there is nobody to hand it to.
    fn handover_text(&self, side: PlayerId) -> Option<(String, String, bool)> {
        if self.watching.is_some() {
            return None;
        }
        let allies = self.allies_of(side);
        let with = self.world.stances().commander(side);
        if allies.is_empty() && with == side {
            return None;
        }
        let next = self.next_commander(side, &allies);
        let name = |p| party_name(&self.parties, p);
        let tip = if next == side {
            format!("Your army is with {}. Click to take it back.", name(with))
        } else if with == side {
            format!(
                "Give your whole army to {}, who then commands it. Click again to cycle, and once more to take it back.",
                name(next)
            )
        } else {
            format!(
                "Your army is with {}. Click to pass it to {}.",
                name(with),
                name(next)
            )
        };
        let label = if with == side {
            "Hand over".to_string()
        } else {
            format!("With {}", name(with))
        };
        Some((label, tip, with != side))
    }

    /// The next lot of `side`'s soldiers an enemy holds prisoner (see
    /// `gc_sim::prisoners`): who holds it, its unit, and its price and size.
    fn next_ransom(&self, side: PlayerId) -> Option<(PlayerId, u16, (u32, u32, u16))> {
        let held = (self.world.prisoners_held().iter()).find(|h| h.owner == side)?;
        let price = self.world.ransom_price(side, held.captor, held.unit)?;
        Some((held.captor, held.unit, price))
    }

    /// The Ransom button's label, tooltip and whether `side` can pay;
    /// `None` while no enemy holds any of their soldiers.
    fn ransom_text(&self, side: PlayerId) -> Option<(String, String, bool)> {
        if self.watching.is_some() {
            return None;
        }
        let (from, unit, (grub, marrow, lot)) = self.next_ransom(side)?;
        let held: u32 = (self.world.prisoners_held().iter())
            .filter(|h| h.owner == side)
            .map(|h| u32::from(h.soldiers))
            .sum();
        let name = self
            .units
            .names
            .get(usize::from(unit))
            .map_or("soldiers", String::as_str);
        let cost = if marrow > 0 {
            format!("{grub} Grub and {marrow} Marrow")
        } else {
            format!("{grub} Grub")
        };
        let tip = format!(
            "{} holds {held} of your soldiers prisoner, and they work for them. Click to buy back {lot} {name} for {cost}, paid to {}: they come out at your main building with their rank. Needs the supply for one regiment.",
            party_name(&self.parties, from),
            party_name(&self.parties, from)
        );
        let can = self
            .world
            .bank(side)
            .is_some_and(|b| b.grub >= grub && b.marrow >= marrow)
            && self.world.can_take_back(side, unit);
        Some((format!("Ransom {held}"), tip, can))
    }

    /// The Ransom button: buy back the next lot.
    fn ransom_next(&mut self) {
        let side = self.sandbox.side;
        let Some((from, unit, (grub, marrow, _))) = self.next_ransom(side) else {
            return;
        };
        if self.watching.is_some() {
            return;
        }
        let have = self.world.bank(side).map(|b| [b.grub, b.marrow]);
        if let Some(why) = have.and_then(|have| short_words(have, [grub, marrow])) {
            return self.refuse(why);
        }
        self.human_orders.push(gc_sim::PlayerCommand {
            player: side,
            command: gc_sim::Command::Ransom { from, unit },
        });
        self.ui_sound(sounds::UiSound::Move);
    }

    /// The next lot of prisoners `side` holds: whose, its unit, and its
    /// recruiting price and size.
    fn next_recruit(&self, side: PlayerId) -> Option<(PlayerId, u16, (u32, u32, u16))> {
        let held = (self.world.prisoners_held().iter()).find(|h| h.captor == side)?;
        let price = self.world.recruit_price(side, held.owner, held.unit)?;
        Some((held.owner, held.unit, price))
    }

    /// `side`'s stockade holding the most prisoners (the first of those
    /// equal), and how many it holds.
    fn fullest_stockade(&self, side: PlayerId) -> Option<(gc_sim::StructureHandle, u32)> {
        let held = self.world.prisoners_held();
        let mut best: Option<(gc_sim::StructureHandle, u32)> = None;
        for h in held.iter().filter(|h| h.captor == side) {
            let n: u32 = (held.iter())
                .filter(|g| g.captor == side && g.stockade == h.stockade)
                .map(|g| u32::from(g.soldiers))
                .sum();
            if best.is_none_or(|(_, m)| n > m) {
                best = Some((h.stockade, n));
            }
        }
        best
    }

    /// The Recruit and Execute buttons' labels, tooltips and whether each
    /// can be clicked; `None` while `side` holds no prisoners.
    #[allow(clippy::type_complexity)]
    fn captor_texts(
        &self,
        side: PlayerId,
    ) -> (
        Option<(String, String, bool)>,
        Option<(String, String, bool)>,
    ) {
        if self.watching.is_some() {
            return (None, None);
        }
        let Some((from, unit, (grub, marrow, lot))) = self.next_recruit(side) else {
            return (None, None);
        };
        let held: u32 = (self.world.prisoners_held().iter())
            .filter(|h| h.captor == side)
            .map(|h| u32::from(h.soldiers))
            .sum();
        let name = self
            .units
            .names
            .get(usize::from(unit))
            .map_or("soldiers", String::as_str);
        let cost = if marrow > 0 {
            format!("{grub} Grub and {marrow} Marrow")
        } else {
            format!("{grub} Grub")
        };
        let tip = format!(
            "You hold {held} prisoners, and they work for you. Click to take {lot} of {}'s {name} into your army for {cost}: they stand up at the stockade with their rank, at half their morale, and are never reinforced. Needs the supply for one regiment.",
            party_name(&self.parties, from)
        );
        let can = self
            .world
            .bank(side)
            .is_some_and(|b| b.grub >= grub && b.marrow >= marrow)
            && self.world.room_for(side, unit);
        let recruit = Some((format!("Recruit {lot}"), tip, can));
        let armed = self
            .execute_armed
            .is_some_and(|until| self.puppets.time() < until);
        let execute = self.fullest_stockade(side).map(|(_, n)| {
            (
                if armed {
                    format!("Sure? Execute {n}")
                } else {
                    format!("Execute {n}")
                },
                format!(
                    "Put the {n} prisoners at your fullest stockade to death (click twice). Their owners can never ransom them, and from then on their regiments never give themselves up to you: they fight to the last."
                ),
                true,
            )
        });
        (recruit, execute)
    }

    /// The Recruit button: take the next lot of prisoners into the army.
    fn recruit_next(&mut self) {
        let side = self.sandbox.side;
        let Some((from, unit, (grub, marrow, _))) = self.next_recruit(side) else {
            return;
        };
        if self.watching.is_some() {
            return;
        }
        let have = self.world.bank(side).map(|b| [b.grub, b.marrow]);
        if let Some(why) = have.and_then(|have| short_words(have, [grub, marrow])) {
            return self.refuse(why);
        }
        self.human_orders.push(gc_sim::PlayerCommand {
            player: side,
            command: gc_sim::Command::Recruit { from, unit },
        });
        self.ui_sound(sounds::UiSound::Move);
    }

    /// The Execute button: put the prisoners at the fullest stockade to
    /// death, on a second click within [`EXECUTE_CONFIRM_SECONDS`].
    fn execute_fullest(&mut self) {
        let side = self.sandbox.side;
        let Some((stockade, _)) = self.fullest_stockade(side) else {
            return;
        };
        if self.watching.is_some() {
            return;
        }
        // It can't be undone: the first click only asks.
        let now = self.puppets.time();
        if !self.execute_armed.is_some_and(|until| now < until) {
            self.execute_armed = Some(now + EXECUTE_CONFIRM_SECONDS);
            self.ui_sound(sounds::UiSound::Move);
            return;
        }
        self.execute_armed = None;
        self.human_orders.push(gc_sim::PlayerCommand {
            player: side,
            command: gc_sim::Command::Execute { stockade },
        });
        self.ui_sound(sounds::UiSound::Move);
    }

    /// Who a click on Hand over gives the army to: the first ally, then each
    /// next one, then back to `side` itself.
    fn next_commander(&self, side: PlayerId, allies: &[PlayerId]) -> PlayerId {
        let with = self.world.stances().commander(side);
        if with == side {
            return allies.first().copied().unwrap_or(side);
        }
        let next = allies.iter().position(|&a| a == with).map(|i| i + 1);
        next.and_then(|i| allies.get(i)).copied().unwrap_or(side)
    }

    /// The Hand over button: pass the army to the next ally, or take it back.
    fn hand_over_next(&mut self) {
        if self.watching.is_some() {
            return;
        }
        let side = self.sandbox.side;
        let to = self.next_commander(side, &self.allies_of(side));
        self.human_orders.push(gc_sim::PlayerCommand {
            player: side,
            command: gc_sim::Command::HandOver { to },
        });
        self.ui_sound(sounds::UiSound::Move);
        let msg = if to == side {
            "You command your army again".to_string()
        } else {
            format!("Your army now answers to {}", party_name(&self.parties, to))
        };
        self.tell(msg);
    }

    /// A battle grid slot: Move, Attack, Formation, Brace or Fall back.
    pub fn battle_press(&mut self, slot: usize) {
        if self.watching.is_some() || self.sandbox.placing || self.selected.regiments().is_empty() {
            return;
        }
        // A hero shown owns these slots for its abilities.
        if matches!(slot, SLOT_ADVANCE | SLOT_HOLD) {
            if let Some(h) = self.hero_selected() {
                return self.hero_press(h, (slot - HERO_SLOT_FIRST) as u8);
            }
            if self.hud.hero_shown() {
                self.refuse("A made-up hero, to show the panel: it casts nothing".into());
                return;
            }
        }
        match slot {
            SLOT_MOVE | SLOT_ATTACK | SLOT_ADVANCE => {
                let want = match slot {
                    SLOT_MOVE => Armed::Move,
                    SLOT_ATTACK => Armed::Attack,
                    _ => Armed::AttackMove,
                };
                // Pressing it again puts it down.
                self.hud.armed = (self.hud.armed != Some(want)).then_some(want);
            }
            SLOT_FORMATION => self.cycle_formation(),
            SLOT_BRACE => self.toggle_brace(),
            SLOT_HOLD => self.toggle_hold(),
            SLOT_RUN => self.run(),
            SLOT_TORCHES => self.toggle_torches(),
            SLOT_BURN => self.burn_woods(),
            SLOT_PLANT => self.plant_stakes(),
            SLOT_FALL_BACK => self.fall_back(),
            _ => {}
        }
    }

    /// The click after Q, W or A: send the selection there, or at the enemy there.
    pub fn finish_armed_order(&mut self) {
        let Some(armed) = self.hud.armed else {
            return;
        };
        let shift = self.input.shift;
        // A click that finds nothing to attack keeps the order armed.
        match armed {
            Armed::Lay(b) => return self.finish_laying(b),
            Armed::Wall(b, _) => return self.finish_walling(b),
            Armed::Clear | Armed::Fell => return self.finish_clearing(),
            Armed::Dump => return self.finish_dumping(),
            Armed::Power(power) => return self.finish_power(power),
            Armed::Council(_) => return self.finish_council(),
            Armed::Cast(ability) => return self.finish_cast(ability),
            Armed::Rumour(k) => return self.finish_rumour(usize::from(k)),
            Armed::Move => match self.ground_under_cursor() {
                Some(p) => self.issue_march(move_order(p), false, shift),
                None => return,
            },
            Armed::AttackMove => match self.ground_under_cursor() {
                Some(p) => self.issue_march(move_order(p), true, shift),
                None => return,
            },
            // An enemy there is attacked; open ground is advanced on.
            Armed::Attack => match (self.enemy_under_cursor(), self.ground_under_cursor()) {
                (Some(target), _) => {
                    // A hamlet's guard that is not Hostile to you asks to be
                    // clicked twice, the cost said first.
                    if !self.confirm_attack(target) {
                        return;
                    }
                    self.issue_attack(target, shift);
                }
                (None, Some(p)) => self.issue_march(move_order(p), true, shift),
                (None, None) => return,
            },
        }
        // With Shift held the order stays armed, to queue the next one.
        if !shift {
            self.hud.armed = None;
        }
    }

    fn own_regiment(&self, id: u32) -> Option<gc_sim::RegimentHandle> {
        self.world
            .regiments
            .iter()
            .find(|r| r.handle.index == id && r.owner == self.sandbox.side)
            .map(|r| r.handle)
    }

    /// Milliseconds since the game started, on the clock the HUD uses.
    pub fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// Conquest's top bar for the side you command, on a field with an
    /// economy while the HUD is up.
    pub fn top_bar(&self) -> Option<TopBar> {
        if !self.match_started || self.showroom.is_some() {
            return None;
        }
        let b = self.world.bank(self.sandbox.side)?;
        let tick = self.world.tick_count();
        let [grub_rate, marrow_rate] = self.chronicle.income_rate(self.sandbox.side, tick);
        Some(TopBar {
            grub: b.grub,
            marrow: b.marrow,
            grub_rate,
            marrow_rate,
            supply_used: b.supply_used,
            supply_cap: b.supply_cap,
            upkeep_percent: b.upkeep_percent(),
            larvae: b.larvae,
            larva_room: b.larva_room,
            resonance: b.resonance,
            chords: b.chords,
            honor: (self.world.meter(self.sandbox.side) == gc_sim::Meter::Honor).then_some(b.honor),
            tithe: (self.world.meter(self.sandbox.side) == gc_sim::Meter::Tithe).then_some(b.tithe),
            walled: self.world.walled_town(self.sandbox.side),
            clock_secs: self.world.tick_count() / gc_sim::TICKS_PER_SECOND,
        })
    }

    /// The selected building: only while no regiment is selected.
    pub fn picked_structure(&self) -> Option<StructureHandle> {
        self.selected.structure()
    }

    /// F1: select the next idle worker and look at it.
    pub fn next_idle_worker(&mut self) {
        if !self.conquest_match() || self.watching.is_some() {
            return;
        }
        let idle: Vec<gc_sim::RegimentHandle> = self.idle_workers(self.sandbox.side).collect();
        let Some(&h) = idle
            .iter()
            .find(|h| self.idle_from.is_some_and(|from| h.index > from))
            .or_else(|| idle.first())
        else {
            return;
        };
        self.idle_from = Some(h.index);
        self.selected.select_only(h);
        if let Some(p) = self.world.regiments.position(h) {
            self.look_at(from_fx_vec(p));
        }
        self.ui_sound(sounds::UiSound::Select);
    }

    /// Space: look at the latest alert.
    pub fn jump_to_alert(&mut self) {
        if let Some(n) = self.hud.latest_note() {
            self.look_at(n.at);
        }
    }

    /// The line shown while riding with a regiment.
    fn ride_hint(&self) -> Option<String> {
        let ride = self.ride.as_ref()?;
        let name = (self.world.regiments.get(ride.regiment))
            .map_or("the regiment", |r| self.units.name(r.unit));
        if ride.camera.is_in_person() {
            return Some(format!(
                "Hero view: {name} - Tab takes the mouse back, F6 goes to the map"
            ));
        }
        Some(format!("Riding with {name} - {{Ride}} or Esc to return"))
    }

    /// Whether the Place panel and button are on offer: wherever B puts down
    /// regiments, which is the sandbox only.
    pub fn can_place(&self) -> bool {
        self.sandbox_tools() && self.watching.is_none()
    }

    /// The Place button, or B turning placing on: open or close the panel.
    pub fn toggle_placer(&mut self) {
        if !self.can_place() {
            return;
        }
        self.hud.placer = !self.hud.placer;
        self.sandbox.dirty = true;
    }

    /// The tab showing: 0 the Field types, 1 all factions.
    fn place_tab(&self) -> usize {
        usize::from(self.hud.place_tab.min(1))
    }

    /// The faction chosen on the roster tab.
    fn place_faction(&self) -> gc_ai::Faction {
        gc_ai::Faction::ALL[usize::from(self.hud.place_faction).min(gc_ai::Faction::ALL.len() - 1)]
    }

    /// The roster's table (`roster`) or the Field types', whichever slot
    /// `use_play` left it in.
    fn table(&self, roster: bool) -> &UnitTable {
        if roster == self.play.roster_table() {
            &self.units
        } else {
            &self.other_units
        }
    }

    /// The Place panel's rows: every Field type, or the chosen faction's
    /// placeable roster troops. Rebuilt only when the tab, faction or table
    /// changes, or the sandbox tunes a troop shown.
    fn place_body(&self) -> std::rc::Rc<PlaceBody> {
        let roster = self.place_tab() == 1;
        let faction = if roster {
            self.place_faction()
        } else {
            gc_ai::Faction::ALL[0]
        };
        let key = (roster, faction, self.play);
        let mut cache = self.hud.place_body.borrow_mut();
        if let Some(body) = cache.as_ref() {
            let table = self.table(roster);
            let fresh = body.key == key
                && body
                    .ids
                    .iter()
                    .zip(&body.stats)
                    .all(|(&i, s)| table.stats[i] == *s);
            if fresh {
                return body.clone();
            }
        }
        let body = std::rc::Rc::new(if roster {
            self.roster_body(key, faction)
        } else {
            self.field_body(key)
        });
        *cache = Some(body.clone());
        body
    }

    /// The Field types, one row each.
    fn field_body(&self, key: PlaceKey) -> PlaceBody {
        let table = self.table(false);
        let ids: Vec<usize> = (0..table.stats.len()).collect();
        let rows = ids
            .iter()
            .map(|&i| place_row(table, i, format!("{} points", table.points[i])))
            .collect();
        PlaceBody {
            key,
            stats: ids.iter().map(|&i| table.stats[i]).collect(),
            ids,
            rows,
            later: Vec::new(),
            chips: Vec::new(),
            reason: "",
        }
    }

    /// `faction`'s placeable roster troops, what the sandbox leaves out, and
    /// the chips to choose among the factions.
    fn roster_body(&self, key: PlaceKey, faction: gc_ai::Faction) -> PlaceBody {
        let table = self.table(true);
        let units = self.data.conquest_units;
        let ids = roster::placeable(units, faction);
        let rows = ids
            .iter()
            .map(|&i| place_row(table, i, roster::cost_text(&units[i])))
            .collect();
        let (count, names) = roster::left_out_names(units, faction);
        PlaceBody {
            key,
            stats: ids.iter().map(|&i| table.stats[i]).collect(),
            ids,
            rows,
            later: (count > 0)
                .then(|| (faction.name(), faction_dye(faction), count, names))
                .into_iter()
                .collect(),
            chips: (gc_ai::Faction::ALL.iter())
                .map(|&f| (roster::short_name(f), faction_dye(f)))
                .collect(),
            reason: PLACE_REASON_ROSTER,
        }
    }

    /// A tab of the Place panel: show that table's troops.
    fn place_tab_to(&mut self, tab: usize) {
        if self.can_place() {
            self.hud.place_tab = tab.min(1) as u8;
            self.sandbox.dirty = true;
            self.ui_sound(sounds::UiSound::Select);
        }
    }

    /// A faction chip of the roster tab.
    fn place_faction_to(&mut self, i: usize) {
        if self.can_place() && i < gc_ai::Faction::ALL.len() {
            self.hud.place_faction = i as u8;
            self.sandbox.dirty = true;
            self.ui_sound(sounds::UiSound::Select);
        }
    }

    /// Start the sandbox again on the roster table (`roster`) or the Field
    /// types, with the same side to command. The field is cleared: the two
    /// tables number their troops differently, so one world cannot hold both.
    fn restart_sandbox(&mut self, roster: bool) {
        let (side, faction, yaw) = (self.sandbox.side, self.hud.place_faction, self.camera.yaw);
        self.start_match_now(MatchKind::Sandbox { roster });
        self.sandbox.side = side;
        self.hud.place_faction = faction;
        self.camera.yaw = yaw;
        self.tell(if roster {
            "Sandbox started again on the roster table: troops of every faction. The field is clear."
        } else {
            "Sandbox started again on the Field types. The field is clear."
        }
        .into());
    }

    /// A row of the Place panel: choose that type and arm placing. A troop
    /// of the table the sandbox is not running on restarts it on that one.
    fn place_unit(&mut self, i: usize) {
        if !self.can_place() {
            return;
        }
        let want_roster = self.place_tab() == 1;
        let Some(&unit) = self.place_body().ids.get(i) else {
            return;
        };
        if want_roster != self.play.roster_table() {
            self.restart_sandbox(want_roster);
        }
        if unit >= self.units.stats.len() {
            return;
        }
        self.sandbox.unit = unit as gc_sim::UnitId;
        self.sandbox.placing = true;
        self.sandbox.building_tool = false;
        self.hud.armed = None;
        self.sandbox.dirty = true;
        self.ui_sound(sounds::UiSound::Select);
    }

    /// "Placing Yari Ashigaru for Red", under the cursor while placing.
    fn place_hint(&self) -> Option<String> {
        (self.can_place() && self.sandbox.placing && !self.sandbox.building_tool).then(|| {
            format!(
                "Placing {} for {} - click the field to place - {{BuildMenu}} or Esc to stop",
                self.units.names[self.sandbox.unit as usize],
                party_name(&self.parties, self.sandbox.side)
            )
        })
    }

    /// The words of the Place panel, owned so the HUD can borrow them for a
    /// frame; `None` where the panel is not on offer.
    fn place_text(&self) -> Option<PlaceText> {
        if !self.can_place() {
            return None;
        }
        if !self.hud.placer {
            return Some(PlaceText::default());
        }
        let tab = self.place_tab();
        let body = self.place_body();
        let sides = (0..self.parties.len() as PlayerId)
            .map(|side| {
                (
                    party_name(&self.parties, side),
                    crate::color_of(&self.parties, side),
                )
            })
            .collect();
        // Whether the table showing is the one the sandbox runs on.
        let in_play = (tab == 1) == self.play.roster_table();
        let current = if in_play {
            (body.ids.iter())
                .position(|&i| i == self.sandbox.unit as usize)
                .unwrap_or(usize::MAX)
        } else {
            usize::MAX
        };
        Some(PlaceText {
            body: Some(body),
            sides,
            tabs: &PLACE_TABS,
            tab,
            chip: usize::from(self.hud.place_faction),
            current,
            side: self.sandbox.side as usize,
        })
    }

    /// Look at `p`: a short way glides there, a long one cuts.
    pub fn look_at(&mut self, p: Vec2) {
        let smooth = self.menu.settings().smooth_camera;
        self.camera_mut();
        if self.hands.glide.look_at(&mut self.camera, p, smooth) {
            let height = self
                .heightmap
                .height_at(self.camera.focus.x, self.camera.focus.y);
            self.camera.focus_height = height;
        }
    }
}

/// What a Place panel body was built for: roster tab or not, the faction,
/// and which regiment types are in play.
type PlaceKey = (bool, gc_ai::Faction, crate::Play);

/// The Place panel's tab-dependent words, built once and shared by frames.
struct PlaceBody {
    key: PlaceKey,
    /// The stats of the troops in `ids` as the rows were built, to see a
    /// tuned one.
    stats: Vec<gc_sim::UnitStats>,
    /// The rows as indices into the table they belong to.
    ids: Vec<usize>,
    /// Name, second line, faction and picture of each placeable type.
    rows: Vec<(String, String, &'static str, Icon)>,
    /// Faction, its dye, how many troops and their names.
    later: Vec<(&'static str, [u8; 3], usize, String)>,
    /// The roster tab's faction chips.
    chips: Vec<(&'static str, [u8; 3])>,
    /// Why the greyed troops are greyed.
    reason: &'static str,
}

/// One row of the Place panel for type `i` of `table`, with its `cost` words.
fn place_row(table: &UnitTable, i: usize, cost: String) -> (String, String, &'static str, Icon) {
    let s = &table.stats[i];
    let speed = s.speed.raw() as f32 / 65536.0;
    let men = if s.models == 1 { "soldier" } else { "soldiers" };
    (
        table.names[i].clone(),
        format!("{} {men}  {speed:.1} tiles/s  {cost}", s.models),
        table.factions[i].name(),
        troop_icon(s),
    )
}

/// The Place panel's words for one frame; the default is a closed panel.
#[derive(Default)]
struct PlaceText {
    body: Option<std::rc::Rc<PlaceBody>>,
    sides: Vec<(String, [u8; 3])>,
    /// The tabs on offer (none outside the sandbox), and which is showing.
    tabs: &'static [&'static str],
    tab: usize,
    chip: usize,
    current: usize,
    side: usize,
}

/// The Place panel's tabs.
const PLACE_TABS: [&str; 2] = ["Field types", "All factions"];

/// Why the roster's workers and caravan are greyed.
const PLACE_REASON_ROSTER: &str = "Not regiments to fight with: workers gather and build, a caravan hauls Grub. Both need Conquest's economy.";

/// [`PlaceText`] as the HUD borrows it.
struct PlaceView<'a> {
    rows: Vec<PlaceRow<'a>>,
    sides: Vec<PlaceSide<'a>>,
    later: Vec<PlaceLater<'a>>,
    chips: Vec<PlaceSide<'a>>,
    tabs: &'a [&'a str],
    tab: usize,
    chip: usize,
    reason: &'a str,
    current: usize,
    side: usize,
}

impl PlaceText {
    fn view(&self) -> PlaceView<'_> {
        let (rows, later, chips, reason) = self
            .body
            .as_deref()
            .map_or((&[][..], &[][..], &[][..], ""), |b| {
                (&b.rows[..], &b.later[..], &b.chips[..], b.reason)
            });
        PlaceView {
            rows: rows
                .iter()
                .map(|(name, detail, faction, icon)| PlaceRow {
                    name,
                    detail,
                    faction,
                    icon: *icon,
                })
                .collect(),
            sides: (self.sides.iter())
                .map(|(name, color)| PlaceSide {
                    name,
                    color: *color,
                })
                .collect(),
            later: later
                .iter()
                .map(|(faction, color, count, names)| PlaceLater {
                    faction,
                    color: *color,
                    count: *count,
                    names,
                })
                .collect(),
            chips: chips
                .iter()
                .map(|(name, color)| PlaceSide {
                    name,
                    color: *color,
                })
                .collect(),
            tabs: self.tabs,
            tab: self.tab,
            chip: self.chip,
            reason,
            current: self.current,
            side: self.side,
        }
    }
}

impl PlaceView<'_> {
    fn picker(&self, open: bool, placing: bool) -> PlacePicker<'_> {
        PlacePicker {
            open,
            placing,
            rows: &self.rows,
            current: self.current,
            sides: &self.sides,
            side: self.side,
            reason: self.reason,
            later: &self.later,
            tabs: self.tabs,
            tab: self.tab,
            chips: &self.chips,
            chip: self.chip,
        }
    }
}

/// A faction's colour on the Place panel: one each.
fn faction_dye(f: gc_ai::Faction) -> [u8; 3] {
    let [r, g, b, _] = match f {
        gc_ai::Faction::EmberClans => gc_ui::ui::theme::MADDER,
        gc_ai::Faction::Brood => gc_ui::ui::theme::WODE,
        gc_ai::Faction::Choir => gc_ui::ui::theme::WOAD,
        gc_ai::Faction::CarrionConcord => [112, 84, 120, 255],
    };
    [r, g, b]
}

/// What the simulation says a regiment is doing, as the UI's order.
pub(crate) fn order_of(d: gc_sim::Doing) -> UiOrder {
    use gc_sim::Doing;
    match d {
        Doing::Holding => UiOrder::Holding,
        Doing::Marching => UiOrder::Marching,
        Doing::ForcedMarch => UiOrder::ForcedMarch,
        Doing::Attacking => UiOrder::Attacking,
        Doing::Advancing => UiOrder::Advancing,
        Doing::Fighting => UiOrder::Fighting,
        Doing::Braced => UiOrder::Braced,
        Doing::FallingBack => UiOrder::FallingBack,
        Doing::Running => UiOrder::Running,
        Doing::StandingFast => UiOrder::StandingFast,
        Doing::Skirmishing => UiOrder::Skirmishing,
        Doing::AtTheRun => UiOrder::AtTheRun,
    }
}

/// What regiment `h` says it is doing: the simulation's `doing`, or for a
/// worker with nothing more urgent, the job it has or that it has none.
pub(crate) fn order_shown(
    world: &gc_sim::World,
    h: RegimentHandle,
    doing: gc_sim::Doing,
) -> UiOrder {
    use gc_sim::Doing;
    let order = order_of(doing);
    let free = matches!(
        doing,
        Doing::Holding
            | Doing::Marching
            | Doing::ForcedMarch
            | Doing::AtTheRun
            | Doing::StandingFast
    );
    if !free || !world.is_worker(h) {
        return order;
    }
    if world.clearing_of(h).is_some() {
        return UiOrder::Clearing;
    }
    if let Some(s) = world.building_target(h)
        && let Some(v) = world.structures().and_then(|all| all.get(s))
    {
        return if v.finished() && v.upgrading.is_none() {
            UiOrder::Repairing
        } else {
            UiOrder::Building
        };
    }
    if world.works_plans(h) {
        return UiOrder::Building;
    }
    if let Some(node) = world.gathers_at(h)
        && let Some(n) = (world.economy()).and_then(|e| e.nodes().find(|n| n.index == node))
    {
        return match n.resource {
            gc_sim::Resource::Grub => UiOrder::GatheringGrub,
            gc_sim::Resource::Marrow => UiOrder::GatheringMarrow,
        };
    }
    let owner = world.regiments.get(h).map(|r| r.owner);
    if doing == Doing::Holding && owner.is_some_and(|p| world.idle_workers(p).any(|w| w == h)) {
        return UiOrder::Idle;
    }
    order
}

/// A regiment's morale as the UI's three states; a shattered one is routing.
pub(crate) fn card_state(m: MoraleState) -> CardState {
    match m {
        MoraleState::Steady => CardState::Steady,
        MoraleState::Wavering => CardState::Wavering,
        MoraleState::Routing | MoraleState::Shattered => CardState::Routing,
    }
}

/// What the simulation says holds a regiment up, as the UI's wait (a
/// cocoon with its whole seconds left).
fn wait_of(w: gc_sim::Waiting) -> Wait {
    use gc_sim::Waiting;
    match w {
        Waiting::Pinned => Wait::Pinned,
        Waiting::DrivenBack => Wait::DrivenBack,
        Waiting::Reforming => Wait::Reforming,
        Waiting::FilingThrough => Wait::FilingThrough,
        Waiting::Trapped => Wait::Trapped,
        Waiting::Cocooned(ticks) => {
            Wait::Cocooned(crate::faction_powers::cooling_secs(u32::from(ticks)) as u16)
        }
        Waiting::Winded => Wait::Winded,
        Waiting::Reinforcing => Wait::Reinforcing,
        Waiting::ShortToReinforce => Wait::ShortToReinforce,
    }
}

/// The picture for a troop: a bow, a spear or a sword by how it fights.
pub(crate) fn troop_icon(s: &gc_sim::UnitStats) -> Icon {
    if s.range.raw() > 0 {
        Icon::Bow
    } else if s.reach {
        Icon::Spear
    } else {
        Icon::Sword
    }
}

/// The season, and what it does, for the top bar
/// (docs/32-changing-land.md, "Seasons"); empty with no seasons.
fn season_word(world: &gc_sim::World) -> &'static str {
    world.season().map_or("", |s| s.season.chip())
}

/// What the sky does to the fight now, for the top bar: empty in clear
/// daylight, else what cuts sight and range (and slows the march), e.g.
/// "Fog: sight 40%" or "Night: sight 45%", and whether rain has turned
/// ground to mud (docs/32-changing-land.md).
/// `gauge` is the worst river the viewer sees, if one is out of the
/// ordinary ([`crate::river_watch::RiverWatch::chip`]): it tells the river
/// on a map with rivers.
fn sky_word(world: &gc_sim::World, gauge: Option<&str>) -> String {
    let air = world.air();
    let mud = world.terrain().soaked() > 0;
    // (On its own, and after the rest.)
    let river: Option<(String, String)> = if world.flood().closed() {
        Some(("Fords flooded".into(), "fords flooded".into()))
    } else if let Some(g) = gauge {
        Some((crate::river_watch::capitalised(g), g.to_owned()))
    } else if world.terrain().rise() > 0 {
        Some(("River high".into(), "river high".into()))
    } else if world.flood().exposed() {
        Some(("Low water: summer fords".into(), "low water".into()))
    } else {
        None
    };
    if air == gc_sim::Air::CLEAR {
        return match river {
            Some((alone, _)) if mud => format!("{alone}, mud"),
            Some((alone, _)) => alone,
            None if mud => "Mud by the water".to_string(),
            None => String::new(),
        };
    }
    let weather = world.weather();
    let falling = match weather.kind {
        _ if weather.strength == 0 => None,
        gc_sim::WeatherKind::Clear => None,
        gc_sim::WeatherKind::Rain => Some("Rain"),
        gc_sim::WeatherKind::Snow => Some("Snow"),
        gc_sim::WeatherKind::Fog => Some("Fog"),
    };
    let dark = world.daylight().dark();
    let name = match (falling, dark) {
        (Some(w), _) if air.dark => format!("{w} in the dark"),
        (Some(w), true) => format!("{w} at night"),
        (Some(w), false) => w.to_string(),
        (None, _) if air.dark => "Dark".to_string(),
        (None, _) => "Night".to_string(),
    };
    let mut word = format!("{name}: sight {}%", air.sight_percent);
    if air.march_percent < 100 {
        word += &format!(", march {}%", air.march_percent);
    }
    if let Some((_, after)) = river {
        word += ", ";
        word += &after;
    }
    if mud {
        word += ", mud";
    }
    word
}

/// What its torches, the dark or the ground do to regiment `r`, in a few
/// words for the selection panel (docs/32-changing-land.md, stage 3b).
fn standing_word(world: &gc_sim::World, r: &gc_sim::RegimentView) -> &'static str {
    let dark = world.air().dark;
    match ground_word(world, r.position) {
        _ if world.swept(r.handle) => "Swept by the flood: losing men",
        _ if dark && r.torches => "Torches lit: seen from afar",
        "" if dark => "In the dark: unseen from afar",
        "" if r.in_town => "In its walled town: stands firmer, its wounded mend",
        word => word,
    }
}

/// What the ground at `p` does to a regiment, in a few words for the selection panel (capitalised, as it stands on its own line): the readable side
/// of docs/32-changing-land.md, "Reading the ground". Empty on plain ground.
fn ground_word(world: &gc_sim::World, p: gc_fixed::FxVec2) -> &'static str {
    let terrain = world.terrain();
    let rivers = world.flood().rivers();
    let (x, y) = (p.x.floor_int(), p.y.floor_int());
    if rivers.on_floodplain(x, y) && rivers.shuts(x, y) {
        "In deep flood water: hurt every second, get to high ground"
    } else if terrain.wet(p) {
        if terrain.height(p) >= i32::from(terrain.tile_level(x, y)) {
            // Dry land the water has risen over.
            "In flood water: slow, no charges"
        } else if terrain.snagged(p) {
            "In a ford snagged with logs: slower still, no charges"
        } else if terrain.deep(p) {
            "In a river that is up: slower still, no charges"
        } else {
            "In a ford: slow, no charges"
        }
    } else if terrain.rubbled(p) {
        "In rubble: slow, no charges"
    } else if terrain.soft(p) {
        "In mud: slow, no charges"
    } else if terrain.cover(p) == gc_sim::Cover::Wood {
        "In woods: slower"
    } else if terrain.on_slope(p) {
        "On a slope: slower uphill"
    } else {
        ""
    }
}

/// Whether a gate is open right now, for its card.
fn gate_now(open: bool) -> &'static str {
    if open {
        "Open right now"
    } else {
        "Shut right now"
    }
}

/// The tooltip of a wall on the build menu (it replaces a building's).
const WALL_TIP: &str = "Draw this wall: click its start, then click each end or bend, a tile at a time. Right-click ends it. Ends snap to cliffs; Shift locks 15-degree steps, no snap. B plans a blueprint; O draws a ring with gate and tower spots. The worker clears trees in its way first; red tiles are left out.";
/// The Light Curtain's and the Resin Ridge's tips say what is different.
const WALL_TIP_PASS: &str = "Draw this wall: click its start, then each end or bend. Your own troops walk through it; it drops when power fails. Right-click ends it. Ends snap to cliffs; Shift stops that. B plans a blueprint; O draws a ring. Trees in its way are cleared first; red tiles are left out.";
const WALL_TIP_GROWN: &str = "Draw this wall: click its start, then each end or bend. It grows on its own along your root-veins, with no Gnawer; red tiles (off the veins, rock, trees) are left out. Right-click ends it. Ends snap to cliffs; Shift stops that. O draws a ring.";

/// The build-menu tooltip of a bridge.
const DAM_TIP: &str = "Dam: drawn straight across a river with a ford. Holds a reservoir that drowns the fords and low ground upstream; open the spillway ({ArmyShape}) to send a flood downstream. Breaks if a tile over the river falls.";
const BRIDGE_TIP: &str = "Draw a bridge across a river: press on the near bank and drag to the far bank for a gentle curve, or click each bank for a straight one. [ and ] pick narrow, standard or wide. A worker builds it out from the bank, a tile at a time, and anyone can cross it. Troops on a tile that falls drop into the river. Right-click ends it.";

/// The build-menu tooltip of a hidden trap.
const TRAP_TIP: &str = "A hidden trap, laid like any building on one tile. Only you can see it. The first enemy regiment to walk onto it springs it, and it is gone. Nothing can be built on it. See the guide for what this one does.";

/// The build-menu tooltips of the field works.
const STAKES_TIP: &str = "Draw a line of stakes at any angle: click its start, then each end or bend. Cheap and quick. Anyone walks through at half pace, but nobody charges through: enemy riders and beasts are stopped dead. Spearmen and archers can plant a free line ({Slot11}). Right-click ends it.";
const BARRICADE_TIP: &str = "Draw a barricade like a wall: click its start, then each end or bend. Nobody walks through. Your troops within 2 tiles take less from arrows and blows. Right-click ends it.";
const BANK_TIP: &str = "Draw an earth bank like a wall: click its start, then each end or bend. Anyone walks over it. From high ground to high ground it holds a flood half a tile deep off the land behind it. Right-click ends it.";
const CHANNEL_TIP: &str = "Draw a channel like a wall: click its start, then each end or bend. It fills from a river or lake beside it, and nobody crosses it full. Draw two lines so nothing slips through. Right-click ends it.";

/// The build-menu tooltip for the wall `flags` describe.
fn wall_tip(flags: u16) -> &'static str {
    use gc_sim::structures::{GROWN, PASS};
    if flags & PASS != 0 {
        WALL_TIP_PASS
    } else if flags & GROWN != 0 {
        WALL_TIP_GROWN
    } else {
        WALL_TIP
    }
}

/// The tooltip of a gate's upgrade button.
const GATEHOUSE_TIP: &str = "Raise the gate to a gatehouse: foot and archers can man its top in two ranks. It goes up on its own, and the door keeps working.";

/// The picture and tooltip line of a Conquest card slot.
fn card_look(action: Option<Action>) -> (Icon, &'static str) {
    match action {
        Some(Action::OpenBuild) => (Icon::Hammer, "Open the build menu for your workers."),
        Some(Action::MoreBuildings) => (
            Icon::Hammer,
            "Show the rest of the buildings your workers can lay; press again to go back.",
        ),
        Some(Action::Clear) => (
            Icon::Hammer,
            "Workers clear scrub, woods and thicket, each faction its own way (the worker's guide entry says how). Felled timber can pay a little Grub. Drag over the ground, or click one tile. Cleared ground no longer hides troops or slows them. Drag over debris jammed against a bridge to pull it out a piece at a time (4 s a mass point, 1 Grub of timber a piece).",
        ),
        Some(Action::Fell) => (
            Icon::Hammer,
            "Clear bank woods and thicket by felling them into the river: no timber, half as long again, and each tile drops a log (thicket: two) that rides the current and strikes troops wading below. Tiles away from the water are cleared as usual.",
        ),
        Some(Action::Dump) => (
            Icon::Hammer,
            "A worker walks to the river and spends 6 seconds tipping in a raft (12 Grub, paid as it goes in). It rides the current, strikes troops wading where it passes, grounds on fords in quiet water and jams on or strikes the piers of bridges downstream. At most 16 of your pieces on the water at once.",
        ),
        Some(Action::WorkPlans) => (
            Icon::Hammer,
            "Selected workers build the walls you have planned (the faint blue tiles), nearest first, paying for each as they go and waiting while you can't. Right-click a planned tile to do the same. Any other order stops them.",
        ),
        // A building's own line is its blurb (see the card's loop above).
        Some(Action::Lay(_)) => (Icon::Hammer, ""),
        Some(Action::Train(_)) => (Icon::Flag, "Train this regiment at the building."),
        Some(Action::Upgrade(_)) => (Icon::Ultimate, "Raise the building to its next tier."),
        Some(Action::RaiseWall(_)) => (
            Icon::Ultimate,
            "Raise the whole joined stretch of this wall a level. The stretch is paid now; builders then raise it a tile at a time (a grown wall grows by itself). U does the same.",
        ),
        Some(Action::SetGate(mode)) => (
            match mode {
                GateMode::Auto => Icon::Flag,
                GateMode::Locked => Icon::FallBack,
                GateMode::Open => Icon::Move,
            },
            crate::conquest_card::gate_line(mode),
        ),
        // Its own line is the card's tip (see the card's loop above).
        Some(Action::Evolve(_)) => (Icon::Ultimate, ""),
        // Its own line is the card's tip (see the card's loop above).
        Some(Action::Spillway) => (Icon::Flag, ""),
        // Its own line is the card's tip (see the card's loop above).
        Some(Action::LeaveWall) => (Icon::FallBack, ""),
        // Its own line is the card's tip (see the card's loop above).
        Some(Action::Research(_)) => (Icon::Book, ""),
        Some(Action::CallOff) => (
            Icon::FallBack,
            "Call it off and get a part of the cost back.",
        ),
        None => (Icon::None, ""),
    }
}

/// The abilities the troop `name` has that work, each a name and its rule,
/// from the rosters (heroes' are buttons of their own).
pub(crate) fn abilities_of(name: &str) -> &'static [(&'static str, &'static str)] {
    static TROOPS: std::sync::OnceLock<TroopAbilities> = std::sync::OnceLock::new();
    let troops = TROOPS.get_or_init(|| {
        (crate::viewer::CATALOG.iter())
            .filter(|c| !c.kind.starts_with("Hero"))
            .map(|c| {
                let built = (c.abilities.iter())
                    .filter(|a| a.1 != PLANNED)
                    .map(|a| (a.0, a.2))
                    .collect();
                (c.name, built)
            })
            .collect()
    });
    troops.get(name).map_or(&[], Vec::as_slice)
}

/// Each troop's working abilities, by its name.
type TroopAbilities = std::collections::HashMap<&'static str, Vec<(&'static str, &'static str)>>;

/// How the catalog marks an ability no rule does yet.
const PLANNED: &str = "Planned, not in the game yet";

/// Seconds a revive has left from the ticks the front of its queue has, or
/// the "not under way" mark when nothing counts down yet.
pub(crate) fn revive_secs_of(ticks_left: Option<u32>) -> u32 {
    match ticks_left {
        Some(t) => t.div_ceil(gc_sim::TICKS_PER_SECOND).max(1),
        None => gc_ui::hero::NO_REVIVE,
    }
}

/// The panel for `player`'s hero of type `unit` while it lies dead: its name,
/// level and abilities (none usable), and a revive timer from the training
/// queue that holds it (`NO_REVIVE` until one is queued: a revive is bought
/// at a building, in Conquest). `None` for a hero that stands.
pub(crate) fn fallen_panel<'a>(
    world: &gc_sim::World,
    player: gc_sim::PlayerId,
    unit: gc_sim::UnitId,
    names: &'a [String],
    color: impl Fn(gc_sim::PlayerId) -> [u8; 3],
) -> Option<HeroPanel<'a>> {
    let hero = world
        .heroes()
        .find(|h| h.owner == player && h.unit == unit && h.dead())?;
    let ticks_left = world.production().and_then(|production| {
        let structures = world.structures()?;
        structures
            .iter()
            .filter(|b| b.owner == player)
            .find_map(|b| {
                let k = production
                    .queue_of(b.handle)
                    .iter()
                    .position(|&q| q == unit)?;
                Some(production.ticks_left(b.handle, k))
            })
    });
    let xp = match hero.next_level_xp() {
        Some(next) => {
            let from = hero.level_start_xp();
            (hero.xp.saturating_sub(from)) as f32 / (next - from).max(1) as f32
        }
        None => 1.0,
    };
    Some(HeroPanel {
        name: names.get(usize::from(hero.unit))?,
        role: "hero",
        color: color(hero.owner),
        level: hero.level,
        hp: 0,
        max_hp: 0,
        xp,
        abilities: [0, 1].map(|slot| {
            let a = hero.ability(slot);
            HeroAbility {
                short: a.map_or("", |a| a.short),
                rank: gc_sim::abilities::rank(slot, hero.level),
                max_rank: gc_sim::abilities::rank(slot, u8::MAX),
                passive: a.is_some_and(|a| a.passive),
                cooldown_secs: 0,
                sweep: 0.0,
            }
        }),
        items: hero_items(hero),
        revive_secs: Some(revive_secs_of(ticks_left.flatten())),
        view: false,
    })
}

/// The items `hero` carries, as the panel shows them.
pub(crate) fn hero_items(
    hero: &gc_sim::heroes::Hero,
) -> [Option<gc_ui::hero::HeroItem<'static>>; 3] {
    hero.items.map(|slot| crate::camp_marks::item_card(slot?))
}

/// The panel for regiment `h`, if it is a hero.
pub(crate) fn hero_panel<'a>(
    world: &gc_sim::World,
    h: gc_sim::RegimentHandle,
    names: &'a [String],
    color: impl Fn(gc_sim::PlayerId) -> [u8; 3],
) -> Option<HeroPanel<'a>> {
    let hero = world.hero_of(h)?;
    let (hp, max_hp) = world.health_of(h)?;
    let xp = match hero.next_level_xp() {
        Some(next) => {
            let from = hero.level_start_xp();
            (hero.xp.saturating_sub(from)) as f32 / (next - from).max(1) as f32
        }
        None => 1.0,
    };
    Some(HeroPanel {
        name: names.get(usize::from(hero.unit))?,
        role: "hero",
        color: color(hero.owner),
        level: hero.level,
        hp,
        max_hp,
        xp,
        abilities: [0, 1].map(|slot| {
            let a = hero.ability(slot);
            HeroAbility {
                short: a.map_or("", |a| a.short),
                rank: gc_sim::abilities::rank(slot, hero.level),
                max_rank: gc_sim::abilities::rank(slot, u8::MAX),
                passive: a.is_some_and(|a| a.passive),
                cooldown_secs: crate::faction_powers::cooling_secs(
                    hero.cooling(slot, world.tick_count()),
                ),
                // The sim keeps the cooldown in ticks, so the sweep is exact
                // (the whole seconds are only the label's).
                sweep: gc_ui::hero::sweep_of(
                    hero.cooling(slot, world.tick_count()),
                    a.map_or(0, |a| u32::from(a.cooldown_secs) * gc_sim::TICKS_PER_SECOND),
                ),
            }
        }),
        items: hero_items(hero),
        revive_secs: None,
        view: false,
    })
}

/// A made-up Daimyo for looking at the panel and the grid it feeds: level 3,
/// wounded, one ability cooling down (docs/17-unit-rosters.md).
fn preview_hero(color: [u8; 3]) -> HeroPanel<'static> {
    let ability = |short, rank, passive, cooldown_secs| HeroAbility {
        short,
        rank,
        max_rank: 3,
        passive,
        cooldown_secs,
        sweep: if cooldown_secs > 0 { 0.4 } else { 0.0 },
    };
    HeroPanel {
        name: "The Daimyo",
        role: "Commander",
        color,
        level: 3,
        hp: 212,
        max_hp: 340,
        xp: 0.4,
        abilities: [
            ability("Rally", 2, false, 12),
            ability("Banner", 0, false, 0),
        ],
        items: [
            Some(gc_ui::hero::HeroItem {
                name: "Gutworm Charm",
                hp: 45,
                ..Default::default()
            }),
            None,
            None,
        ],
        revive_secs: None,
        view: false,
    }
}

/// Where the world point `p` appears on a screen of `screen` UI pixels;
/// `None` when it is behind the camera.
pub(crate) fn project_ahead(
    view_proj: glam::Mat4,
    p: Vec3,
    screen: (i32, i32),
) -> Option<[f32; 2]> {
    let clip = view_proj * p.extend(1.0);
    (clip.w > 1e-4).then(|| to_screen(Vec2::new(clip.x, clip.y) / clip.w, screen))
}

/// Where the ground point `p` appears on a screen of `screen` UI pixels, which
/// may be far outside it. A point behind the camera lands far off on the side
/// it is on, which dividing by its negative depth would turn about, so an
/// arrow to it points the right way.
pub(crate) fn project(view_proj: glam::Mat4, p: Vec3, screen: (i32, i32)) -> [f32; 2] {
    let clip = view_proj * p.extend(1.0);
    let ndc = if clip.w > 1e-4 {
        Vec2::new(clip.x, clip.y) / clip.w
    } else {
        Vec2::new(clip.x, clip.y).normalize_or(Vec2::NEG_Y) * 1000.0
    };
    to_screen(ndc, screen)
}

/// Normalised device coordinates as UI pixels.
fn to_screen(ndc: Vec2, screen: (i32, i32)) -> [f32; 2] {
    [
        (ndc.x * 0.5 + 0.5) * screen.0 as f32,
        (0.5 - ndc.y * 0.5) * screen.1 as f32,
    ]
}

/// Where the four screen corners look at the ground, in tiles, clamped to
/// the map, through the camera with this `view_proj`. The ground is taken as
/// flat at height `plane`.
/// How far out the minimap outline puts a screen corner that looks at the
/// sky, in tiles: about what a low camera shows clearly.
const SKY_OUTLINE_TILES: f32 = 120.0;

fn view_outline(view_proj: glam::Mat4, plane: f32, map: f32) -> [[f32; 2]; 4] {
    let inv = view_proj.inverse();
    [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)].map(|(x, y)| {
        let (origin, dir) = crate::camera::unproject(inv, Vec2::new(x, y));
        let hit: Vec3 = if dir.y < -1e-4 {
            origin + dir * ((plane - origin.y) / dir.y)
        } else {
            // Looking at the sky (riding, the top corners do): a little way
            // out along the ray's heading instead.
            origin + Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero() * SKY_OUTLINE_TILES
        };
        [hit.x.clamp(0.0, map), hit.z.clamp(0.0, map)]
    })
}

/// Regiment `h`'s hit points left and at full strength.
pub(crate) fn health(world: &gc_sim::World, h: gc_sim::RegimentHandle) -> (u32, u32) {
    world.health_of(h).unwrap_or_default()
}

/// What `r`'s side has studied, in one line; empty for a worker, whom it
/// hardly serves.
fn studied_by(world: &gc_sim::World, data: &gc_data::GameData, r: gc_sim::RegimentView) -> String {
    let unit = data.conquest_units.get(usize::from(r.unit));
    (world.research())
        .filter(|_| unit.is_some_and(|u| !u.worker()))
        .map(|k| crate::research_words::lore_line(k.lore(r.owner)))
        .unwrap_or_default()
}

/// Whether regiment `h` never breaks: a hero, or a troop with no morale to
/// lose (the simulation's morale 0).
fn never_routs(
    world: &gc_sim::World,
    stats: &[gc_sim::UnitStats],
    h: gc_sim::RegimentHandle,
) -> bool {
    world.hero_of(h).is_some()
        || (world.regiments.get(h)).is_some_and(|r| stats[r.unit as usize].morale == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_troop_card_names_its_working_abilities_and_no_planned_one() {
        let data = crate::data::load();
        let units = crate::conquest::unit_stats(&data);
        let mut with = 0;
        for (u, stats) in data.conquest_units.iter().zip(&units) {
            if u.hero() {
                assert!(abilities_of(u.name()).is_empty(), "{}", u.name());
                continue;
            }
            // Every troop whose ability works by itself has it named.
            // The `TARGETS` bits say what it is, not what it does.
            let works = stats.tricks & !gc_sim::tricks::TARGETS;
            assert!(
                works == 0 || !abilities_of(u.name()).is_empty(),
                "{}",
                u.name()
            );
            with += usize::from(!abilities_of(u.name()).is_empty());
        }
        assert!(with > 20, "{with}");
        // The catalog still marks a planned ability the way it is read.
        assert!(
            (crate::viewer::CATALOG.iter()).any(|c| c.abilities.iter().any(|a| a.1 == PLANNED))
        );
    }
    use crate::camera::RtsCamera;

    /// The mouse leaving the window lets go of its buttons and keeps the
    /// armed order; a menu opening drops both.
    #[test]
    fn an_armed_order_outlives_the_mouse_leaving_the_window() {
        let mut hud = HudState {
            armed: Some(Armed::Attack),
            left_held: true,
            right_held: true,
            ..HudState::default()
        };
        hud.release_buttons();
        assert!(matches!(hud.armed, Some(Armed::Attack)));
        assert!(!hud.left_held && !hud.right_held);
        hud.reset();
        assert!(hud.armed.is_none());
    }

    #[test]
    fn a_revive_timer_counts_whole_seconds_up_and_says_when_it_is_not_running() {
        assert_eq!(revive_secs_of(Some(1)), 1);
        assert_eq!(revive_secs_of(Some(20)), 1);
        assert_eq!(revive_secs_of(Some(21)), 2);
        assert_eq!(
            revive_secs_of(Some(0)),
            1,
            "never shows 0:00 while it counts"
        );
        assert_eq!(revive_secs_of(None), gc_ui::hero::NO_REVIVE);
    }

    /// The raft's tooltip and hint quote the sim's numbers.
    #[test]
    fn the_raft_text_quotes_the_sims_numbers() {
        use gc_sim::rivers::debris::{DUMP_SECONDS, RAFT_GRUB, SHARE};
        let tip = card_look(Some(Action::Dump)).1;
        assert!(tip.contains(&format!("{DUMP_SECONDS} seconds")), "{tip}");
        assert!(tip.contains(&format!("({RAFT_GRUB} Grub")), "{tip}");
        assert!(tip.contains(&format!("At most {SHARE} ")), "{tip}");
        assert!(crate::clearing::DUMP_WHERE.contains(&format!("({RAFT_GRUB} Grub")));
        assert!(crate::clearing::SHARE_USED.contains(&format!("have {SHARE} ")));
    }

    /// The Clear tooltip quotes the sim's numbers for pulling out jams.
    #[test]
    fn the_clear_text_quotes_the_jam_numbers() {
        use gc_sim::rivers::debris::piers::{UNJAM_GRUB, UNJAM_SECONDS};
        let tip = card_look(Some(Action::Clear)).1;
        assert!(
            tip.contains(&format!(
                "({UNJAM_SECONDS} s a mass point, {UNJAM_GRUB} Grub"
            )),
            "{tip}"
        );
    }

    #[test]
    fn the_uis_reason_bits_are_the_simulations() {
        use gc_sim::morale as m;
        use gc_ui::orders::why;
        for (ui, sim) in [
            (why::FLANK, m::WHY_FLANK),
            (why::REAR, m::WHY_REAR),
            (why::PINNED, m::WHY_PINNED),
            (why::OUTNUMBERED, m::WHY_OUTNUMBERED),
            (why::LOSSES, m::WHY_LOSSES),
            (why::BLOODIED, m::WHY_BLOODIED),
            (why::ALLY_BROKE, m::WHY_ALLY_BROKE),
            (why::GENERAL, m::WHY_GENERAL),
            (why::AMBUSH, m::WHY_AMBUSH),
            (why::FIRE, m::WHY_FIRE),
            (why::WATER, m::WHY_WATER),
            (why::CHAMPION, m::WHY_CHAMPION),
            (why::HERO, m::WHY_HERO),
            (why::GROUND, m::WHY_GROUND),
            (why::TERROR, m::WHY_TERROR),
        ] {
            assert_eq!(ui, sim);
        }
    }

    #[test]
    fn the_focus_is_the_middle_of_the_screen_and_far_ground_is_off_it() {
        let cam = RtsCamera::new(512.0, Vec2::new(100.0, 100.0));
        let screen = (1280, 760);
        let at = |x: f32, z: f32| project(cam.view_proj(), Vec3::new(x, 0.0, z), screen);
        let mid = at(100.0, 100.0);
        assert!(
            (mid[0] - 640.0).abs() < 1.0 && (mid[1] - 380.0).abs() < 1.0,
            "{mid:?}"
        );
        // Along +x the view is to the right of the middle, along -x to the left.
        assert!(at(300.0, 100.0)[0] > 1280.0);
        assert!(at(-100.0, 100.0)[0] < 0.0);
        // Far behind the camera still lands on a definite side, not NaN.
        let behind = at(100.0, 100.0 + 5000.0);
        assert!(behind.iter().all(|v| v.is_finite()));
        assert!(behind[1] > screen.1 as f32, "{behind:?} is not below");
    }

    #[test]
    fn repeats_nearby_are_one_alert_and_an_ambush_explains_its_losses() {
        let mut h = HudState::default();
        let a = Vec2::new(50.0, 50.0);
        h.note(AlertKind::Attack, a, 0);
        h.note(AlertKind::Attack, a + Vec2::splat(5.0), 500);
        assert_eq!(h.notes.len(), 1, "same fight");
        assert_eq!(h.notes[0].last, 500);
        assert_eq!(h.notes[0].born, 0, "still the old alert");
        h.note(AlertKind::Attack, Vec2::new(300.0, 300.0), 600);
        assert_eq!(h.notes.len(), 2, "another fight");
        h.note(AlertKind::Ambush, a, 700);
        assert!(
            !h.notes
                .iter()
                .any(|n| n.kind == AlertKind::Attack && n.at.distance(a) < 20.0),
            "the ambush replaces the losses it caused"
        );
        h.note(AlertKind::Attack, a, 800);
        assert_eq!(
            h.notes.iter().filter(|n| n.at.distance(a) < 20.0).count(),
            1
        );
        assert_eq!(h.latest_note().unwrap().kind, AlertKind::Ambush);
        assert_eq!(
            h.latest_note().unwrap().last,
            800,
            "the fight keeps it alive"
        );
    }

    #[test]
    fn only_the_newest_few_alerts_are_kept() {
        let mut h = HudState::default();
        for i in 0..MAX_NOTES + 3 {
            h.note(AlertKind::Rout, Vec2::new(i as f32 * 100.0, 0.0), i as u32);
        }
        assert_eq!(h.notes.len(), MAX_NOTES);
        assert_eq!(
            h.latest_note().unwrap().at.x,
            (MAX_NOTES + 2) as f32 * 100.0
        );
        // A thing finished neither takes a danger's place nor its jump.
        h.note(AlertKind::Trained, Vec2::ZERO, 500);
        h.note(AlertKind::Attack, Vec2::new(300.0, 300.0), 501);
        h.note(AlertKind::Built, Vec2::ZERO, 502);
        assert_eq!(h.latest_note().unwrap().kind, AlertKind::Attack);
        assert_eq!(h.notes.len(), MAX_NOTES);
        assert!(!h.notes.iter().any(|n| finished(n.kind)));
        let mut h = HudState::default();
        h.note(AlertKind::Built, Vec2::ZERO, 10);
        assert_eq!(h.latest_note().unwrap().kind, AlertKind::Built);
        h.note(AlertKind::Rout, Vec2::new(300.0, 300.0), 20);
        h.note(AlertKind::Trained, Vec2::ZERO, 30);
        assert_eq!(h.latest_note().unwrap().kind, AlertKind::Rout);
    }
}
