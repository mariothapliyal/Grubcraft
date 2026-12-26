//! The HUD's words and pictures for orders, the sky, the ground and heroes.

use gc_sim::gates::GateMode;
use gc_sim::{MoraleState, RegimentHandle};
use gc_ui::Icon;
use gc_ui::hero::{HeroAbility, HeroPanel};
use gc_ui::hud::{CardState, GRID_SLOTS};
use gc_ui::orders::{Order as UiOrder, Wait};

use crate::conquest_card::Action;

/// The word on each battle slot.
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

/// A faction's colour on the Place panel: one each.
pub(super) fn faction_dye(f: gc_ai::Faction) -> [u8; 3] {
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
pub(super) fn wait_of(w: gc_sim::Waiting) -> Wait {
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
pub(super) fn season_word(world: &gc_sim::World) -> &'static str {
    world.season().map_or("", |s| s.season.chip())
}

/// What the sky does to the fight now, for the top bar: empty in clear
/// daylight, else what cuts sight and range (and slows the march), e.g.
/// "Fog: sight 40%" or "Night: sight 45%", and whether rain has turned
/// ground to mud (docs/32-changing-land.md).
/// `gauge` is the worst river the viewer sees, if one is out of the
/// ordinary ([`crate::river_watch::RiverWatch::chip`]): it tells the river
/// on a map with rivers.
pub(super) fn sky_word(world: &gc_sim::World, gauge: Option<&str>) -> String {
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
pub(super) fn standing_word(world: &gc_sim::World, r: &gc_sim::RegimentView) -> &'static str {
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
pub(super) fn gate_now(open: bool) -> &'static str {
    if open {
        "Open right now"
    } else {
        "Shut right now"
    }
}

/// The build-menu tooltips of a dam and a bridge.
pub(super) const DAM_TIP: &str = "Dam: drawn straight across a river with a ford. Holds a reservoir that drowns the fords and low ground upstream; open the spillway ({ArmyShape}) to send a flood downstream. Breaks if a tile over the river falls.";
pub(super) const BRIDGE_TIP: &str = "Draw a bridge across a river: press on the near bank and drag to the far bank for a gentle curve, or click each bank for a straight one. [ and ] pick narrow, standard or wide. A worker builds it out from the bank, a tile at a time, and anyone can cross it. Troops on a tile that falls drop into the river. Right-click ends it.";

/// The build-menu tooltip of a hidden trap.
pub(super) const TRAP_TIP: &str = "A hidden trap, laid like any building on one tile. Only you can see it. The first enemy regiment to walk onto it springs it, and it is gone. Nothing can be built on it. See the guide for what this one does.";

/// The build-menu tooltips of the field works.
pub(super) const STAKES_TIP: &str = "Draw a line of stakes at any angle: click its start, then each end or bend. Cheap and quick. Anyone walks through at half pace, but nobody charges through: enemy riders and beasts are stopped dead. Spearmen and archers can plant a free line ({Slot11}). Right-click ends it.";
pub(super) const BARRICADE_TIP: &str = "Draw a barricade like a wall: click its start, then each end or bend. Nobody walks through. Your troops within 2 tiles take less from arrows and blows. Right-click ends it.";
pub(super) const BANK_TIP: &str = "Draw an earth bank like a wall: click its start, then each end or bend. Anyone walks over it. From high ground to high ground it holds a flood half a tile deep off the land behind it. Right-click ends it.";
pub(super) const CHANNEL_TIP: &str = "Draw a channel like a wall: click its start, then each end or bend. It fills from a river or lake beside it, and nobody crosses it full. Draw two lines so nothing slips through. Right-click ends it.";

/// The tooltip of a gate's upgrade button.
pub(super) const GATEHOUSE_TIP: &str = "Raise the gate to a gatehouse: foot and archers can man its top in two ranks. It goes up on its own, and the door keeps working.";

/// The tooltip of a wall on the build menu (it replaces a building's).
const WALL_TIP: &str = "Draw this wall: click its start, then click each end or bend, a tile at a time. Right-click ends it. Ends snap to cliffs; Shift locks 15-degree steps, no snap. B plans a blueprint; O draws a ring with gate and tower spots. The worker clears trees in its way first; red tiles are left out.";

/// The Light Curtain's and the Resin Ridge's tips say what is different.
const WALL_TIP_PASS: &str = "Draw this wall: click its start, then each end or bend. Your own troops walk through it; it drops when power fails. Right-click ends it. Ends snap to cliffs; Shift stops that. B plans a blueprint; O draws a ring. Trees in its way are cleared first; red tiles are left out.";

const WALL_TIP_GROWN: &str = "Draw this wall: click its start, then each end or bend. It grows on its own along your root-veins, with no Gnawer; red tiles (off the veins, rock, trees) are left out. Right-click ends it. Ends snap to cliffs; Shift stops that. O draws a ring.";

/// The build-menu tooltip for the wall `flags` describe.
pub(super) fn wall_tip(flags: u16) -> &'static str {
    use gc_sim::structures::{GROWN, PASS};
    if flags & PASS != 0 {
        WALL_TIP_PASS
    } else if flags & GROWN != 0 {
        WALL_TIP_GROWN
    } else {
        WALL_TIP
    }
}

/// The picture and tooltip line of a Conquest card slot.
pub(super) fn card_look(action: Option<Action>) -> (Icon, &'static str) {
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
        // A building's own line is its blurb (see the card's loop in `Running::run_hud`).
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
        // Its own line is the card's tip (see the card's loop in `Running::run_hud`).
        Some(Action::Evolve(_)) => (Icon::Ultimate, ""),
        // Its own line is the card's tip (see the card's loop in `Running::run_hud`).
        Some(Action::Spillway) => (Icon::Flag, ""),
        // Its own line is the card's tip (see the card's loop in `Running::run_hud`).
        Some(Action::LeaveWall) => (Icon::FallBack, ""),
        // Its own line is the card's tip (see the card's loop in `Running::run_hud`).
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
pub(super) const PLANNED: &str = "Planned, not in the game yet";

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
pub(super) fn preview_hero(color: [u8; 3]) -> HeroPanel<'static> {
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

/// What `r`'s side has studied, in one line; empty for a worker, whom it
/// hardly serves.
pub(super) fn studied_by(
    world: &gc_sim::World,
    data: &gc_data::GameData,
    r: gc_sim::RegimentView,
) -> String {
    let unit = data.conquest_units.get(usize::from(r.unit));
    (world.research())
        .filter(|_| unit.is_some_and(|u| !u.worker()))
        .map(|k| crate::research_words::lore_line(k.lore(r.owner)))
        .unwrap_or_default()
}

/// Whether regiment `h` never breaks: a hero, or a troop with no morale to
/// lose (the simulation's morale 0).
pub(super) fn never_routs(
    world: &gc_sim::World,
    stats: &[gc_sim::UnitStats],
    h: gc_sim::RegimentHandle,
) -> bool {
    world.hero_of(h).is_some()
        || (world.regiments.get(h)).is_some_and(|r| stats[r.unit as usize].morale == 0)
}
